/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{
    AllSettings, EffectivePasswordRecovery, EmailRegisterRequest, LoginCandidate, LoginRequest,
    LoginResponse, LoginSelectResponse, LoginSettings, LoginTotpChallengeResponse,
    LoginTotpVerifyRequest, MobileRegisterRequest, RegisterUserRequest, RegistrationSettings,
    ResetPasswordRequest, SendCodeRequest, SendSmsCodeRequest, SiteSettings, User,
};
use crate::services::email::EmailService;
use crate::time_system::DbTs;
use crate::AppState;
use axum::{
    extract::{ConnectInfo, Query, State},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use chrono::{Duration, Utc};
use hmac::{Hmac, Mac};
use rand::Rng;
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// 验证码最大错误尝试次数（超过即作废）
const MAX_CODE_ATTEMPTS: i64 = 3;
/// OAuth state 有效期（秒）
const OAUTH_STATE_TTL_SECS: i64 = 600;
const USER_WITH_LEVEL_SQL: &str = "SELECT u.*, ul.name as level_name, ul.id as level_id, ul.allow_view_log_details, ul.invoice_enabled, ul.invoice_mode, ul.invoice_config, ul.marketing_enabled, ul.commission_ratio, ul.team_enabled FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key";

/// 常量时间字符串比较，避免时序旁路
fn ct_eq_str(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.as_bytes()
        .iter()
        .zip(b.as_bytes().iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

/// 指定 timedisplay 下「今日」UTC 半开区间，供 TIMESTAMPTZ 列范围查询。
fn today_bounds_db_ts(timedisplay: &str) -> (DbTs, DbTs) {
    let day = crate::time_system::local_day_bounds_utc(Utc::now(), timedisplay);
    (DbTs::from_utc(day.start_utc), DbTs::from_utc(day.end_utc))
}

fn site_timedisplay(settings: &crate::models::AllSettings) -> &str {
    let t = settings.site.default_timezone.trim();
    if t.is_empty() {
        crate::time_system::DEFAULT_TIMEDISPLAY
    } else {
        t
    }
}

/// 新用户个人时区：合法浏览器 IANA，否则 timesystem UTC。
fn new_user_timezone(requested: Option<&str>) -> String {
    requested
        .and_then(crate::time_system::try_iana_timezone_name)
        .unwrap_or_else(|| crate::time_system::TIMESYSTEM_TZ.to_string())
}

pub fn get_base_url_from_req(headers: &axum::http::HeaderMap, fallback: &str) -> String {
    crate::relay::vendor_callback::infer_base_url_with_fallback(headers, fallback)
}

/// 归一化 Origin 字符串：补齐 https://，去除尾部斜杠，仅提取合法的 scheme://host[:port]
pub fn normalize_origin(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let with_scheme = if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        format!("https://{}", trimmed)
    } else {
        trimmed.to_string()
    };
    if let Ok(parsed) = reqwest::Url::parse(&with_scheme) {
        let scheme = parsed.scheme();
        if (scheme == "http" || scheme == "https")
            && parsed.username().is_empty()
            && parsed.password().is_none()
        {
            if let Some(host) = parsed.host_str() {
                return match parsed.port() {
                    Some(port) => format!("{}://{}:{}", scheme, host, port),
                    None => format!("{}://{}", scheme, host),
                };
            }
        }
    }
    String::new()
}

fn origin_host(raw: &str) -> Option<String> {
    let norm = normalize_origin(raw);
    if norm.is_empty() {
        return None;
    }
    reqwest::Url::parse(&norm)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
}

/// 严格比对候选 Origin 与受信任源：主机名与端口必须一致，且严禁将受信任的 https 源降级为 http
pub fn origin_matches_trusted(candidate: &str, trusted_raw: &str) -> bool {
    let cand_norm = normalize_origin(candidate);
    let trust_norm = normalize_origin(trusted_raw);
    if cand_norm.is_empty() || trust_norm.is_empty() {
        return false;
    }
    let (Ok(cand_url), Ok(trust_url)) = (
        reqwest::Url::parse(&cand_norm),
        reqwest::Url::parse(&trust_norm),
    ) else {
        return false;
    };
    let (Some(ch), Some(th)) = (cand_url.host_str(), trust_url.host_str()) else {
        return false;
    };
    if !ch.eq_ignore_ascii_case(th) || cand_url.port() != trust_url.port() {
        return false;
    }
    cand_url.scheme() == trust_url.scheme()
        || (trust_url.scheme() == "http"
            && cand_url.scheme() == "https"
            && cand_url.port().is_none()
            && trust_url.port().is_none())
}

static VERIFIED_CONSOLE_ORIGINS: std::sync::LazyLock<dashmap::DashSet<String>> =
    std::sync::LazyLock::new(dashmap::DashSet::new);

/// 记录已通过管理员 JWT 鉴权的控制台受信 Origin，供多域名微信 OAuth 回调安全校验
pub fn note_verified_console_origin(headers: &axum::http::HeaderMap) {
    let base = get_base_url_from_req(headers, "");
    let norm = normalize_origin(&base);
    if !norm.is_empty() && !VERIFIED_CONSOLE_ORIGINS.contains(&norm) {
        if VERIFIED_CONSOLE_ORIGINS.len() > 128 {
            VERIFIED_CONSOLE_ORIGINS.clear();
        }
        VERIFIED_CONSOLE_ORIGINS.insert(norm);
    }
}

pub(crate) fn is_trusted_oauth_origin_with_site(
    candidate: &str,
    req_base: &str,
    base_url: &str,
    callback_domain: Option<&str>,
    site: Option<&SiteSettings>,
) -> bool {
    let matches_trusted = |trusted: &str| origin_matches_trusted(candidate, trusted);
    matches_trusted(req_base)
        || matches_trusted(base_url)
        || callback_domain.is_some_and(matches_trusted)
        || site.is_some_and(|s| {
            (!s.logo_title_url.trim().is_empty() && matches_trusted(&s.logo_title_url))
                || (!s.login_title_url.trim().is_empty() && matches_trusted(&s.login_title_url))
        })
        || VERIFIED_CONSOLE_ORIGINS
            .iter()
            .any(|entry| matches_trusted(entry.key()))
        || std::env::var("PUBLIC_FRONTEND_URL")
            .ok()
            .is_some_and(|v| matches_trusted(&v))
        || std::env::var("PUBLIC_API_URL")
            .ok()
            .is_some_and(|v| matches_trusted(&v))
        || std::env::var("CORS_ORIGINS").ok().is_some_and(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "*")
                .any(matches_trusted)
        })
}

/// 校验客户端传入的 OAuth return origin 是否属于受信任的站点域名（防 Open Redirect 劫持一次性登录兑换码）
#[cfg(test)]
pub fn resolve_trusted_oauth_origin(
    raw_origin: Option<&str>,
    req_base: &str,
    base_url: &str,
    callback_domain: Option<&str>,
) -> Option<String> {
    resolve_trusted_oauth_origin_with_site(raw_origin, req_base, base_url, callback_domain, None)
}

pub(crate) fn resolve_trusted_oauth_origin_with_site(
    raw_origin: Option<&str>,
    req_base: &str,
    base_url: &str,
    callback_domain: Option<&str>,
    site: Option<&SiteSettings>,
) -> Option<String> {
    let candidate = normalize_origin(raw_origin?);
    if candidate.is_empty() {
        return None;
    }
    if is_trusted_oauth_origin_with_site(&candidate, req_base, base_url, callback_domain, site) {
        Some(candidate)
    } else {
        tracing::warn!(
            "[OAuth] 拦截不受信任的跨站 origin 重定向请求: candidate={}, req_base={}",
            candidate,
            req_base
        );
        None
    }
}

/// OAuth 回调出口二次强校验 state 中携带的回跳 origin：若不属于当前回调站点或受信配置域名则直接拒绝
pub(crate) fn verify_callback_return_origin(
    state_origin: Option<&str>,
    req_base: &str,
    base_url: &str,
    callback_domain: Option<&str>,
    site: Option<&SiteSettings>,
) -> AppResult<Option<String>> {
    let Some(raw) = state_origin.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let candidate = normalize_origin(raw);
    if candidate.is_empty()
        || !is_trusted_oauth_origin_with_site(&candidate, req_base, base_url, callback_domain, site)
    {
        tracing::warn!(
            "[OAuth] 回调阶段阻断不受信任的 state_origin: raw={}, req_base={}",
            raw,
            req_base
        );
        return Err(AppError::BadRequest(
            "OAuth 回调来源校验失败，请重新发起授权".to_string(),
        ));
    }
    Ok(Some(candidate))
}

#[cfg(feature = "commercial_plugins")]
async fn verified_merchant_oauth_origin(pool: &sqlx::PgPool, raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(raw) = raw else { return Ok(None) };
    let candidate = normalize_origin(raw);
    let Ok(url) = reqwest::Url::parse(&candidate) else { return Ok(None) };
    if url.scheme() != "https" || url.port().is_some() { return Ok(None); }
    let Some(host) = url.host_str() else { return Ok(None) };
    if crate::api::plugins::merchant_center::domains::normalize_domain(host).is_err() { return Ok(None); }
    if crate::api::plugins::merchant_center::domains::tls_allowed(pool, host).await? {
        Ok(Some(candidate))
    } else {
        Ok(None)
    }
}

#[cfg(feature = "commercial_plugins")]
async fn requested_merchant_oauth_origin(pool: &sqlx::PgPool, headers: &axum::http::HeaderMap, peer: std::net::SocketAddr, raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(candidate) = verified_merchant_oauth_origin(pool, raw).await? else { return Ok(None) };
    let host = reqwest::Url::parse(&candidate).ok().and_then(|url| url.host_str().map(str::to_string));
    if host == crate::api::plugins::merchant_center::signup::registration_host(headers, peer) {
        Ok(Some(candidate))
    } else {
        Ok(None)
    }
}

async fn verify_callback_origin_with_merchant(
    state: &AppState, state_origin: Option<&str>, req_base: &str, base_url: &str,
    callback_domain: Option<&str>, site: Option<&SiteSettings>,
) -> AppResult<Option<String>> {
    let result = verify_callback_return_origin(state_origin, req_base, base_url, callback_domain, site);
    #[cfg(feature = "commercial_plugins")]
    if result.is_err() {
        if let Some(origin) = verified_merchant_oauth_origin(&state.db.pool, state_origin).await? { return Ok(Some(origin)); }
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = state;
    result
}

pub(crate) fn sanitize_user_for_client(user: &mut User) {
    if is_placeholder_email(&user.email) {
        user.email = String::new();
    }
    user.register_source = None;
    user.register_ip = None;
    user.register_ip_region = None;
    user.last_active_ip = None;
    user.last_active_ip_region = None;
    user.admin_remark = None;
    user.remark = None;
    user.user_type = None;
    user.referral_history = None;
    user.model_discounts = None;
    user.invoice_mode = None;
    user.invoice_config = None;
    user.totp_secret = None;
    user.totp_backup_codes = None;
    user.notification_preferences = crate::services::notification::sanitize_notification_preferences_json(
        user.notification_preferences.as_deref(),
    );
}

/// 校验用户提交的 6 位 TOTP 动态码或一次性备用恢复码（若命中恢复码则自动从库中核销剔除）
pub(crate) async fn verify_user_totp_or_backup_code(
    state: &Arc<AppState>,
    user: &User,
    raw_code: &str,
) -> AppResult<bool> {
    let code = raw_code.trim();
    if code.is_empty() || user.totp_enabled <= 0 {
        return Ok(false);
    }

    let mut decrypt_err: Option<AppError> = None;
    if let Some(stored_secret) = user.totp_secret.as_deref().filter(|s| !s.trim().is_empty()) {
        match auth::totp::decrypt_totp_secret(stored_secret, &state.config.jwt_secret) {
            Ok(plain_secret) => {
                let now_unix = auth::totp::current_unix_secs();
                if auth::totp::verify_totp_code(&user.id, &plain_secret, code, now_unix) {
                    return Ok(true);
                }
            }
            // 解密异常时不阻断下方不依赖加密密钥的一次性备用恢复码核销
            Err(e) => decrypt_err = Some(e),
        }
    }

    if let Some(hashed_json) = user
        .totp_backup_codes
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        if let Some(updated_json) = auth::totp::verify_and_consume_backup_code(hashed_json, code) {
            let res = sqlx::query(&state.db.format_query(
                "UPDATE users SET totp_backup_codes = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND totp_backup_codes = ?",
            ))
            .bind(&updated_json)
            .bind(&user.id)
            .bind(hashed_json)
            .execute(&state.db.pool)
            .await?;
            return Ok(res.rows_affected() == 1);
        }
    }

    if let Some(err) = decrypt_err {
        return Err(err);
    }
    Ok(false)
}

/// 读取登录安全配置（单键点查 `login_settings`，避免全表配置反序列化）
pub(crate) async fn load_login_settings(state: &AppState) -> AppResult<crate::models::LoginSettings> {
    crate::api::settings::get_setting::<crate::models::LoginSettings>(
        state,
        "login_settings",
        crate::api::settings::default_login_settings(),
    )
    .await
}

/// 统一校验 6 位动态码或备用恢复代码（带 `totp_act` 防爆破锁；通过后立即刷新 Sudo 免验窗口）
pub(crate) async fn verify_totp_code_with_lock(
    state: &Arc<AppState>,
    user: &crate::models::User,
    code: &str,
) -> AppResult<()> {
    let lock_key = format!("totp_act:{}", user.id);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;
    if !verify_user_totp_or_backup_code(state, user, code).await? {
        let msg = state.rate_limiter.record_login_failure(
            &lock_key,
            "两步验证动态口令或备用恢复代码错误，请核对后重试",
        );
        return Err(AppError::BadRequest(msg));
    }
    state.rate_limiter.clear_login_failures(&lock_key);
    auth::totp::grant_totp_sudo_session(&user.id);
    Ok(())
}

/// 2FA 校验与 Sudo 提权共享核心：
/// - 在 Sudo 免验窗口内直接放行；
/// - 用户已绑定 2FA (`totp_enabled == 1`) 时强制校验 6 位动态口令/备用码，失败计入防爆破锁；
/// - 用户未绑定但 `enforce_mode == true` 时硬拦截并返回 `ACTION_REQUIRE_TOTP_SETUP:`；
/// - 否则直接放行。
async fn verify_totp_guard_core(
    state: &Arc<AppState>,
    user_id: &str,
    supplied_code: Option<&str>,
    enforce_mode: bool,
) -> AppResult<()> {
    if auth::totp::is_in_totp_sudo_session(user_id) {
        return Ok(());
    }

    let user: Option<crate::models::User> = sqlx::query_as(
        &state.db.format_query("SELECT * FROM users WHERE id = ?"),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(user) = user else {
        return Err(AppError::NotFound("User not found".to_string()));
    };

    if user.totp_enabled == 1 {
        let code = supplied_code.unwrap_or("").trim();
        if code.is_empty() {
            return Err(AppError::Forbidden(
                "ACTION_REQUIRE_TOTP:当前操作受两步验证保护，请输入 6 位动态验证码或备用代码".to_string(),
            ));
        }
        verify_totp_code_with_lock(state, &user, code).await
    } else if enforce_mode {
        Err(AppError::Forbidden(
            "ACTION_REQUIRE_TOTP_SETUP:当前系统安全策略要求强制开启两步验证，您必须先绑定 2FA 才可继续操作".to_string(),
        ))
    } else {
        Ok(())
    }
}

/// 针对受控业务操作进行 2FA 安全门禁核验（免验窗口内零查库直通）
pub async fn check_totp_action_guard(
    state: &Arc<AppState>,
    user_id: &str,
    action: &str,
    supplied_code: Option<&str>,
) -> AppResult<()> {
    if auth::totp::is_in_totp_sudo_session(user_id) {
        return Ok(());
    }
    let login_settings = load_login_settings(state).await?;
    if !login_settings.is_totp_action_enforced(action) {
        return Ok(());
    }
    verify_totp_guard_core(
        state,
        user_id,
        supplied_code,
        login_settings.is_totp_enforce_mode(),
    )
    .await
}

/// 针对「读取/复制 API 密钥明文」的高危取密接口进行无条件 2FA 门禁核验（免验窗口内零查库直通）：
/// - 站点关闭两步验证总开关时直接放行；
/// - 站点开启 2FA 时：只要用户已绑定 2FA 或站点开启强制 2FA（`totp_policy = enforce`），一律必须先过 2FA（含免验窗口）；
/// - 未强制且用户未绑定 2FA 时允许直接复制。
pub async fn check_totp_secret_read_guard(
    state: &Arc<AppState>,
    user_id: &str,
    supplied_code: Option<&str>,
) -> AppResult<()> {
    if auth::totp::is_in_totp_sudo_session(user_id) {
        return Ok(());
    }
    let login_settings = load_login_settings(state).await?;
    if !login_settings.enable_totp {
        return Ok(());
    }
    verify_totp_guard_core(
        state,
        user_id,
        supplied_code,
        login_settings.is_totp_enforce_mode(),
    )
    .await
}

/// 统一从 `X-Totp-Code` 请求头（优先）或可选 JSON 字段借用提取两步验证码（零堆分配）
pub fn extract_totp_code<'a>(
    headers: &'a axum::http::HeaderMap,
    body_code: Option<&'a str>,
) -> Option<&'a str> {
    headers
        .get("x-totp-code")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| body_code.map(str::trim).filter(|s| !s.is_empty()))
}

/// 从 `X-Admin-Password` 请求头借用提取管理员密码（零堆分配，保留合法首尾空格）
pub fn extract_admin_password(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers
        .get("x-admin-password")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
}

/// 管理员高危操作与取密双模守卫（2FA 优先 + 登录密码自动兜底 + 可配置免验期）：
/// - 处于 Sudo 免验期（`totp_sudo_minutes`）直接放行；
/// - 已绑定 2FA (`totp_enabled == 1`) 强制验证 6 位动态码或备用恢复代码（不可降级用密码绕过）；
/// - 未绑定 2FA：开启 `enforce_admin_totp` 时硬拦截引导绑定；否则自动校验当前管理员登录密码；
/// - 任一方式验证通过即刷新免验窗口。
pub async fn check_admin_sensitive_guard(
    state: &Arc<AppState>,
    user_id: &str,
    headers: &axum::http::HeaderMap,
    body_totp: Option<&str>,
) -> AppResult<()> {
    if auth::totp::is_in_totp_sudo_session(user_id) {
        return Ok(());
    }

    let user: Option<crate::models::User> =
        sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
            .bind(user_id)
            .fetch_optional(&state.db.pool)
            .await?;
    let Some(user) = user else {
        return Err(AppError::NotFound("User not found".to_string()));
    };

    if user.totp_enabled == 1 {
        let code = extract_totp_code(headers, body_totp).unwrap_or("");
        if code.is_empty() {
            return Err(AppError::Forbidden(
                "ACTION_REQUIRE_TOTP:当前操作受两步验证保护，请输入 6 位动态验证码或备用恢复代码".to_string(),
            ));
        }
        return verify_totp_code_with_lock(state, &user, code).await;
    }

    let login_settings = load_login_settings(state).await?;
    auth::totp::set_totp_sudo_window_minutes(login_settings.effective_totp_sudo_minutes());
    if login_settings.enforce_admin_totp {
        return Err(AppError::Forbidden(
            "ACTION_REQUIRE_TOTP_SETUP:当前系统安全策略要求管理员必须先绑定两步验证 (2FA) 才可继续操作".to_string(),
        ));
    }

    let Some(pwd) = extract_admin_password(headers) else {
        return Err(AppError::Forbidden(
            "ACTION_REQUIRE_ADMIN_PASSWORD:您尚未启用两步验证 (2FA)，请输入当前管理员登录密码完成安全确认".to_string(),
        ));
    };
    let lock_key = format!("pwd_verify:{}", user_id);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;
    if !auth::verify_password(pwd, &user.password_hash)? {
        let msg = state
            .rate_limiter
            .record_login_failure(&lock_key, "管理员登录密码错误，请核对后重试");
        return Err(AppError::BadRequest(msg));
    }
    state.rate_limiter.clear_login_failures(&lock_key);
    auth::totp::grant_totp_sudo_session(user_id);
    Ok(())
}

/// 用户登录 — 支持用户名/邮箱/手机号 + 密码（复用同一接口）
#[cfg(feature = "commercial_plugins")]
async fn begin_password_login_guard(
    state: &AppState, headers: &axum::http::HeaderMap, peer: std::net::SocketAddr, user: &User, merchant: Option<i64>,
) -> AppResult<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = crate::api::plugins::merchant_center::signup::begin_login_guard(&state.db.pool, headers, peer, None, &user.id, merchant).await?;
    let (password_hash, role): (String, String) = sqlx::query_as("SELECT password_hash, role FROM users WHERE id = $1").bind(&user.id).fetch_one(&mut *tx).await?;
    if password_hash != user.password_hash || role != user.role { return Err(AppError::Conflict("账号凭证或权限已改变，请重新登录".into())); }
    Ok(tx)
}

/// 统一构建普通用户渐进锁定的多标识键列表并清理（账号密码登录成功 / 找回密码 / 管理员改密 / OAuth 登录）
pub(crate) fn clear_user_login_lockouts(
    state: &AppState,
    uid: &str,
    username: &str,
    email: Option<&str>,
    mobile: Option<&str>,
    extra_identifier: Option<&str>,
    client_ip: Option<&str>,
) {
    let mut keys = Vec::with_capacity(6);
    let uid = uid.trim();
    if !uid.is_empty() {
        keys.push(format!("uid:{uid}"));
        keys.push(format!("alias:{uid}"));
    }
    let username = username.trim();
    if !username.is_empty() {
        keys.push(format!("alias:{username}"));
    }
    if let Some(email) = email.map(str::trim).filter(|e| auth::contact::is_real_email(e)) {
        keys.push(format!("alias:{email}"));
    }
    if let Some(mobile) = mobile.map(str::trim).filter(|m| !m.is_empty()) {
        let canonical = auth::contact::canonical_mobile_lenient(mobile);
        if !canonical.is_empty() {
            keys.push(format!("alias:{canonical}"));
        }
        if canonical != mobile {
            keys.push(format!("alias:{mobile}"));
        }
    }
    if let Some(extra) = extra_identifier.map(str::trim).filter(|s| !s.is_empty()) {
        keys.push(format!("alias:{extra}"));
    }
    state
        .rate_limiter
        .clear_user_login_for_account(&keys, client_ip);
}

fn normalize_user_login_alias_key(plan_mode: SiteLoginMode, identifier: &str) -> String {
    if plan_mode == SiteLoginMode::Mobile {
        let canonical = auth::contact::canonical_mobile_lenient(identifier);
        if !canonical.is_empty() {
            return format!("alias:{canonical}");
        }
    }
    format!("alias:{}", identifier.trim().to_lowercase())
}

/// 构造普通用户登录渐进锁定 HTTP 429 响应（附 `Retry-After` 头与结构化倒计时字段）
fn user_login_lockout_response(
    lock: &crate::middleware::rate_limit::UserLoginLockInfo,
) -> Response {
    let mut body = serde_json::json!({
        "error": {
            "message": lock.message,
            "type": "api_error",
            "code": "429",
            "error_code": "LOGIN_LOCKED",
            "scope": lock.scope.as_str(),
            "retry_after_secs": lock.retry_after_secs,
            "lock_level": lock.lock_level,
            "failed_attempts": lock.failed_attempts,
        }
    });
    if let Some(next_secs) = lock.next_lock_secs {
        body["error"]["next_lock_secs"] = serde_json::json!(next_secs);
    }
    let mut resp = (axum::http::StatusCode::TOO_MANY_REQUESTS, Json(body)).into_response();
    if let Ok(val) = axum::http::HeaderValue::from_str(&lock.retry_after_secs.to_string()) {
        resp.headers_mut()
            .insert(axum::http::header::RETRY_AFTER, val);
    }
    resp
}

/// 将普通用户登录失败判定转为结构化 HTTP 响应（未锁定返回原状态码与剩余次数，触发锁定自动切 429）
fn user_login_failure_response(
    status: axum::http::StatusCode,
    outcome: crate::middleware::rate_limit::UserLoginFailureOutcome,
) -> Response {
    match outcome {
        crate::middleware::rate_limit::UserLoginFailureOutcome::Locked(lock) => {
            user_login_lockout_response(&lock)
        }
        crate::middleware::rate_limit::UserLoginFailureOutcome::Retryable {
            message,
            failed_attempts,
            remaining_attempts,
            next_lock_secs,
        } => {
            let body = serde_json::json!({
                "error": {
                    "message": message,
                    "type": "api_error",
                    "code": status.as_u16().to_string(),
                    "failed_attempts": failed_attempts,
                    "remaining_attempts": remaining_attempts,
                    "next_lock_secs": next_lock_secs,
                }
            });
            (status, Json(body)).into_response()
        }
    }
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<LoginRequest>,
) -> Response {
    let client_ip = extract_client_ip(&headers, &addr);
    let settings = match get_all_settings(&state).await {
        Ok(settings) => {
            if let Err(err) = ensure_user_portal_open(&settings.site) {
                return err.into_response();
            }
            if let Err(err) = check_ip_blacklist(&settings.site, &client_ip) {
                return err.into_response();
            }
            settings
        }
        Err(err) => return err.into_response(),
    };
    let identifier = request.username.trim();
    if identifier.is_empty() || request.password.is_empty() {
        return AppError::BadRequest("账号和密码不能为空".into()).into_response();
    }
    let plan = match resolve_site_login_plan(
        request.login_type.as_deref(),
        identifier,
        &settings.login,
        &settings.registration,
    ) {
        Ok(plan) => plan,
        Err(err) => return err.into_response(),
    };
    if let Err(lock) = state.rate_limiter.check_user_login_ip_lock(&client_ip) {
        return user_login_lockout_response(&lock);
    }
    if !state.rate_limiter.check_login_ip(&client_ip, 30) {
        return AppError::Forbidden("登录尝试过于频繁，请稍后再试".into()).into_response();
    }
    let alias_lock_key = normalize_user_login_alias_key(plan.mode, identifier);
    if let Err(lock) = state
        .rate_limiter
        .check_user_login_account_lock(&alias_lock_key)
    {
        return user_login_lockout_response(&lock);
    }
    let result = (async {
        let selected_uid = request
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut users = load_site_login_users(&state, identifier, plan).await?;
        // 公开用户登录口先剔除管理员再核验密码，消除账号存在性与密码预言机
        users.retain(|u| u.role != "admin");
        if users.is_empty() {
            if plan.mode == SiteLoginMode::Username
                && identifier.contains('@')
                && !settings.login.enable_email_login
            {
                return Err(AppError::Forbidden("邮箱登录未开启".into()));
            }
            let msg = site_login_not_found_message(
                plan.mode,
                identifier,
                settings.login.enable_email_login,
            );
            let outcome = state.rate_limiter.record_user_login_failure(
                &client_ip,
                Some(&alias_lock_key),
                msg,
            );
            return Ok(user_login_failure_response(
                axum::http::StatusCode::UNAUTHORIZED,
                outcome,
            ));
        }

        let mut password_matches = Vec::new();
        let mut verified_any = false;
        let mut locked_info: Option<crate::middleware::rate_limit::UserLoginLockInfo> = None;
        for user in &users {
            let uid_lock_key = format!("uid:{}", user.uid);
            if let Err(lock) = state
                .rate_limiter
                .check_user_login_account_lock(&uid_lock_key)
            {
                if locked_info
                    .as_ref()
                    .is_none_or(|prev| lock.retry_after_secs > prev.retry_after_secs)
                {
                    locked_info = Some(lock);
                }
                continue;
            }
            verified_any = true;
            if auth::verify_password(&request.password, &user.password_hash)? {
                password_matches.push(user.clone());
            }
        }
        if password_matches.is_empty() {
            // 全部候选账号均已处于锁定期（本次未执行任何密码核验）：直接回返既有锁定，绝不叠加或越级
            if !verified_any {
                if let Some(lock) = locked_info {
                    return Ok(user_login_lockout_response(&lock));
                }
            }
            // 只要存在未锁定的候选账号并实际执行了密码核验且失败，就必须记入渐进失败，
            // 防止共享邮箱/手机场景下利用其中一个已锁定账号无限绕过其余同邮箱账号的渐进锁定
            let account_lock_key = if users.len() == 1 {
                format!("uid:{}", users[0].uid)
            } else {
                alias_lock_key.clone()
            };
            let outcome = state.rate_limiter.record_user_login_failure(
                &client_ip,
                Some(&account_lock_key),
                "密码错误",
            );
            let final_outcome = match (outcome, locked_info) {
                (
                    crate::middleware::rate_limit::UserLoginFailureOutcome::Locked(a),
                    Some(b),
                ) if b.retry_after_secs > a.retry_after_secs => {
                    crate::middleware::rate_limit::UserLoginFailureOutcome::Locked(b)
                }
                (other, _) => other,
            };
            return Ok(user_login_failure_response(
                axum::http::StatusCode::UNAUTHORIZED,
                final_outcome,
            ));
        }

        let active_matches: Vec<User> = password_matches
            .into_iter()
            .filter(|u| u.is_active != 0)
            .collect();
        if active_matches.is_empty() {
            let outcome = state
                .rate_limiter
                .record_user_login_failure(&client_ip, None, "账号已被禁用");
            return Ok(user_login_failure_response(
                axum::http::StatusCode::FORBIDDEN,
                outcome,
            ));
        }

        #[cfg(feature = "commercial_plugins")]
        let merchant = crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, None).await?;
        #[cfg(feature = "commercial_plugins")]
        let active_matches = crate::api::plugins::merchant_center::signup::filter_login_users(&state.db.pool, merchant, active_matches).await?;

        let mut user = if let Some(uid) = selected_uid {
            let Some(matched) = active_matches.into_iter().find(|u| u.uid == uid) else {
                let account_lock_key = if users.len() == 1 {
                    format!("uid:{}", users[0].uid)
                } else {
                    alias_lock_key.clone()
                };
                let outcome = state.rate_limiter.record_user_login_failure(
                    &client_ip,
                    Some(&account_lock_key),
                    "密码错误",
                );
                return Ok(user_login_failure_response(
                    axum::http::StatusCode::UNAUTHORIZED,
                    outcome,
                ));
            };
            matched
        } else if active_matches.len() == 1 {
            active_matches.into_iter().next().unwrap()
        } else {
            let candidates = active_matches.iter().map(LoginCandidate::from).collect();
            return Ok(Json(LoginSelectResponse {
                need_select: true,
                candidates,
            })
            .into_response());
        };

        #[cfg(feature = "commercial_plugins")]
        let mut login_guard = begin_password_login_guard(&state, &headers, addr, &user, merchant).await?;
        clear_user_login_lockouts(
            &state,
            &user.uid,
            &user.username,
            Some(&user.email),
            user.mobile.as_deref(),
            Some(identifier),
            Some(&client_ip),
        );
        note_last_active_ip(&state, &user.id, &client_ip);

        if user.password_hash.starts_with("$2y$") || user.password_hash.starts_with("$2b$") {
            let new_hash = auth::hash_password(&request.password)?;
            let sql = state.db.format_query("UPDATE users SET password_hash = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?");
            let query = sqlx::query(&sql)
            .bind(&new_hash)
            .bind(&user.id);
            #[cfg(feature = "commercial_plugins")]
            query.execute(&mut *login_guard).await?;
            #[cfg(not(feature = "commercial_plugins"))]
            query.execute(&state.db.pool).await?;
        }

        if settings.login.is_totp_action_enforced("login") && user.totp_enabled == 1 {
            let totp_ticket =
                auth::totp::issue_totp_login_ticket(&user.id, &user.uid, &user.username, false);
            return Ok(Json(LoginTotpChallengeResponse {
                require_totp: true,
                totp_ticket,
                uid: user.uid,
                username: user.username,
            })
            .into_response());
        }

        sanitize_user_for_client(&mut user);

        let token = auth::create_token(
            &user.id,
            &user.username,
            &user.role,
            &state.config.jwt_secret,
        )?;
        #[cfg(feature = "commercial_plugins")]
        login_guard.commit().await?;

        Ok(Json(LoginResponse { token, user, admin_path: None }).into_response())
    })
    .await;

    match result {
        Ok(resp) => resp,
        Err(err) => err.into_response(),
    }
}

/// 常量时间比对请求头或入口参数传入的后台入口路径与配置中的 `admin_path`
pub(crate) fn admin_entry_matches(configured_path: &str, provided_header: Option<&str>) -> bool {
    let expected = crate::auth::normalize_admin_path(configured_path);
    let provided = provided_header
        .map(|s| s.trim().trim_matches('/'))
        .unwrap_or("");
    if provided.is_empty() {
        return false;
    }
    let h_expected = Sha256::digest(expected.as_bytes());
    let h_provided = Sha256::digest(provided.as_bytes());
    h_expected
        .iter()
        .zip(h_provided.iter())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

async fn load_site_settings_for_admin_entry(state: &AppState) -> crate::models::SiteSettings {
    crate::api::settings::get_setting(
        state,
        "site_settings",
        crate::api::settings::default_site_settings(),
    )
    .await
    .unwrap_or_else(|_| crate::api::settings::default_site_settings())
}

pub async fn admin_login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<LoginRequest>,
) -> Response {
    let client_ip = extract_client_ip(&headers, &addr);
    let site_settings = load_site_settings_for_admin_entry(&state).await;
    // 管理后台登录不受注册/用户端 IP 黑名单限制（防止误将自身出口 IP 加入黑名单导致锁死后台）
    if let Err(lock_msg) = state.rate_limiter.check_login_lock(&client_ip) {
        return AppError::Forbidden(lock_msg).into_response();
    }
    if !state.rate_limiter.check_login_ip(&client_ip, 30) {
        return AppError::Forbidden("登录尝试过于频繁，请稍后再试".into()).into_response();
    }
    let provided_entry = headers.get("x-admin-entry").and_then(|v| v.to_str().ok());
    if !admin_entry_matches(&site_settings.admin_path, provided_entry) {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    }
    if let Err(lock_msg) = state.rate_limiter.check_account_lock(&request.username) {
        return AppError::Forbidden(lock_msg).into_response();
    }
    let result = (async {
        let identifier = request.username.trim();
        let mut user: User =
            if let Some(found) = load_user_by_username_or_uid(&state, identifier).await? {
                found
            } else {
                let by_email = load_users_with_level_email(&state, identifier).await?;
                let admins: Vec<User> = by_email
                    .iter()
                    .filter(|u| u.role == "admin")
                    .cloned()
                    .collect();
                match admins.len() {
                    0 => {
                        if by_email.is_empty() {
                            let msg = state
                                .rate_limiter
                                .record_login_failure(&client_ip, "账号或密码错误");
                            return Err(AppError::AuthFailed(msg));
                        }
                        by_email
                            .into_iter()
                            .next()
                            .expect("non-empty email matches")
                    }
                    1 => {
                        let mut admins = admins;
                        admins.remove(0)
                    }
                    _ => {
                        let msg = state
                            .rate_limiter
                            .record_login_failure(&client_ip, "账号或密码错误");
                        return Err(AppError::AuthFailed(msg));
                    }
                }
            };

        if user.role != "admin" {
            let msg = state
                .rate_limiter
                .record_login_failure(&client_ip, "账号或密码错误");
            return Err(AppError::AuthFailed(msg));
        }

        let uid_lock_key = format!("uid:{}", user.uid);
        if let Err(lock_msg) = state.rate_limiter.check_account_lock(&uid_lock_key) {
            return Err(AppError::Forbidden(lock_msg));
        }

        if !auth::verify_password(&request.password, &user.password_hash)? {
            state.rate_limiter.record_account_failure(identifier);
            state.rate_limiter.record_account_failure(&uid_lock_key);
            let msg = state
                .rate_limiter
                .record_login_failure(&client_ip, "账号或密码错误");
            return Err(AppError::AuthFailed(msg));
        }

        if user.is_active == 0 {
            let msg = state
                .rate_limiter
                .record_login_failure(&client_ip, "账号已被禁用");
            return Err(AppError::Forbidden(msg));
        }

        #[cfg(feature = "commercial_plugins")]
        let merchant = {
            let merchant = crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, None).await?;
            crate::api::plugins::merchant_center::signup::enforce_login_user(&state.db.pool, merchant, &user.id).await?;
            merchant
        };
        #[cfg(feature = "commercial_plugins")]
        let mut login_guard = begin_password_login_guard(&state, &headers, addr, &user, merchant).await?;

        // 登录成功，重置失败与锁定记录（覆盖用户名 / UID / 真实邮箱多标识键）
        state.rate_limiter.clear_login_failures(&client_ip);
        state.rate_limiter.clear_account_failures(identifier);
        state.rate_limiter.clear_account_failures(&user.username);
        state.rate_limiter.clear_account_failures(&user.uid);
        state.rate_limiter.clear_account_failures(&uid_lock_key);
        if auth::contact::is_real_email(&user.email) {
            state.rate_limiter.clear_account_failures(&user.email);
        }
        note_last_active_ip(&state, &user.id, &client_ip);

        // 如果是bcrypt哈希，自动升级为Argon2
        if user.password_hash.starts_with("$2y$") || user.password_hash.starts_with("$2b$") {
            let new_hash = auth::hash_password(&request.password)?;
            let sql = state.db.format_query("UPDATE users SET password_hash = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?");
            let query = sqlx::query(&sql)
            .bind(&new_hash)
            .bind(&user.id);
            #[cfg(feature = "commercial_plugins")]
            query.execute(&mut *login_guard).await?;
            #[cfg(not(feature = "commercial_plugins"))]
            query.execute(&state.db.pool).await?;
        }

        // 只要管理员已启用 2FA，后台登录一律执行独立第 2 步动态口令校验（不受用户端开关限制）
        if user.totp_enabled == 1 {
            let totp_ticket =
                auth::totp::issue_totp_login_ticket(&user.id, &user.uid, &user.username, true);
            return Ok(Json(LoginTotpChallengeResponse {
                require_totp: true,
                totp_ticket,
                uid: user.uid,
                username: user.username,
            })
            .into_response());
        }

        crate::admin_permission::hydrate_user_admin_permissions(&state, &mut user).await?;
        sanitize_user_for_client(&mut user);

        let token = auth::create_admin_token(
            &user.id,
            &user.username,
            &user.role,
            &site_settings.admin_path,
            &state.config.jwt_secret,
        )?;
        #[cfg(feature = "commercial_plugins")]
        login_guard.commit().await?;

        Ok(Json(LoginResponse { token, user, admin_path: None }).into_response())
    })
    .await;

    match result {
        Ok(resp) => resp,
        Err(err) => err.into_response(),
    }
}

/// 用户端登录二次验证（拒绝管理端签发的 TOTP 票据）
pub async fn login_totp(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<LoginTotpVerifyRequest>,
) -> Response {
    login_totp_inner(state, addr, headers, request, false).await
}

/// 管理端登录二次验证（先校验 `X-Admin-Entry` 匹配再核验，拒绝用户端 TOTP 票据）
pub async fn admin_login_totp(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<LoginTotpVerifyRequest>,
) -> Response {
    login_totp_inner(state, addr, headers, request, true).await
}

async fn login_totp_inner(
    state: Arc<AppState>,
    addr: std::net::SocketAddr,
    headers: axum::http::HeaderMap,
    request: LoginTotpVerifyRequest,
    expect_admin: bool,
) -> Response {
    let client_ip = extract_client_ip(&headers, &addr);
    let site_settings = load_site_settings_for_admin_entry(&state).await;
    if !expect_admin {
        if let Err(err) = ensure_user_portal_open(&site_settings) {
            return err.into_response();
        }
        if let Err(err) = check_ip_blacklist(&site_settings, &client_ip) {
            return err.into_response();
        }
    }
    if let Err(lock_msg) = state.rate_limiter.check_login_lock(&client_ip) {
        return AppError::Forbidden(lock_msg).into_response();
    }
    if !state.rate_limiter.check_login_ip(&client_ip, 30) {
        return AppError::Forbidden("验证尝试过于频繁，请稍后再试".into()).into_response();
    }
    if expect_admin {
        let provided_entry = headers.get("x-admin-entry").and_then(|v| v.to_str().ok());
        if !admin_entry_matches(&site_settings.admin_path, provided_entry) {
            return axum::http::StatusCode::NOT_FOUND.into_response();
        }
    }

    let result: AppResult<Response> = (async {
        let ticket = request.totp_ticket.trim();
        let code = request.code.trim();
        if ticket.is_empty() || code.is_empty() {
            return Err(AppError::BadRequest("两步验证码不能为空".into()));
        }

        let Some((pending, ticket_exhausted)) = auth::totp::reserve_totp_ticket_attempt(ticket) else {
            return Err(AppError::AuthFailed(
                "两步验证会话已过期或错误次数过多，请返回重新登录".into(),
            ));
        };
        if pending.is_admin_portal != expect_admin {
            return Err(AppError::AuthFailed(
                "两步验证会话已过期，请返回重新登录".into(),
            ));
        }

        let uid_lock_key = format!("uid:{}", pending.uid);
        if let Err(lock_msg) = state.rate_limiter.check_account_lock(&uid_lock_key) {
            return Err(AppError::Forbidden(lock_msg));
        }
        if let Err(lock_msg) = state.rate_limiter.check_account_lock(&pending.username) {
            return Err(AppError::Forbidden(lock_msg));
        }

        let Some(mut user) = load_user_with_level(&state, "u.id = ?", &pending.user_id).await?
        else {
            let _ = auth::totp::consume_totp_login_ticket(ticket);
            return Err(AppError::NotFound("账号不存在".into()));
        };

        if user.is_active == 0 {
            let _ = auth::totp::consume_totp_login_ticket(ticket);
            return Err(AppError::Forbidden("账号已被禁用".into()));
        }
        if pending.is_admin_portal && user.role != "admin" {
            let _ = auth::totp::consume_totp_login_ticket(ticket);
            return Err(AppError::Forbidden(
                "Access denied: Not an administrator".into(),
            ));
        }
        if !pending.is_admin_portal && user.role == "admin" {
            let _ = auth::totp::consume_totp_login_ticket(ticket);
            return Err(AppError::Forbidden(
                "不支持登录用户".into(),
            ));
        }

        if user.totp_enabled != 1 {
            let _ = auth::totp::consume_totp_login_ticket(ticket);
            return Err(AppError::AuthFailed(
                "两步验证状态已变更，请返回重新登录".into(),
            ));
        }

        let totp_lock_key = format!("totp_act:{}", user.id);
        state
            .rate_limiter
            .check_login_lock(&totp_lock_key)
            .map_err(AppError::TooManyRequests)?;

        let verified = verify_user_totp_or_backup_code(&state, &user, code).await?;
        if !verified {
            if ticket_exhausted {
                let _ = auth::totp::consume_totp_login_ticket(ticket);
            }
            let _ = state
                .rate_limiter
                .record_login_failure(&totp_lock_key, "两步验证码或恢复码错误");
            state.rate_limiter.record_account_failure(&uid_lock_key);
            state.rate_limiter.record_account_failure(&pending.username);
            let msg = state
                .rate_limiter
                .record_login_failure(&client_ip, "两步验证码或恢复码错误，请核对后重试");
            if ticket_exhausted {
                return Err(AppError::AuthFailed(
                    "两步验证错误次数过多，请返回重新登录".into(),
                ));
            }
            return Err(AppError::AuthFailed(msg));
        }

        if auth::totp::consume_totp_login_ticket(ticket).is_none() {
            return Err(AppError::AuthFailed(
                "两步验证会话已过期，请返回重新登录".into(),
            ));
        }
        auth::totp::grant_totp_sudo_session(&user.id);
        state.rate_limiter.clear_login_failures(&totp_lock_key);
        state.rate_limiter.clear_login_failures(&client_ip);
        state.rate_limiter.clear_account_failures(&user.username);
        state.rate_limiter.clear_account_failures(&user.uid);
        state.rate_limiter.clear_account_failures(&uid_lock_key);
        note_last_active_ip(&state, &user.id, &client_ip);

        if user.role == "admin" {
            crate::admin_permission::hydrate_user_admin_permissions(&state, &mut user).await?;
        }
        sanitize_user_for_client(&mut user);

        let token = if user.role == "admin" {
            auth::create_admin_token(
                &user.id,
                &user.username,
                &user.role,
                &site_settings.admin_path,
                &state.config.jwt_secret,
            )?
        } else {
            auth::create_token(
                &user.id,
                &user.username,
                &user.role,
                &state.config.jwt_secret,
            )?
        };

        Ok(Json(LoginResponse { token, user, admin_path: None }).into_response())
    })
    .await;

    match result {
        Ok(resp) => resp,
        Err(err) => err.into_response(),
    }
}

#[derive(Debug, serde::Serialize)]
pub struct AdminInitStatusResponse {
    pub initialized: bool,
    /// 仅在系统尚未初始化超管账号时下发管理端 API 前缀，初始化完成后恒省略
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_api_prefix: Option<String>,
    /// 仅在系统尚未初始化超管账号时下发 6 位随机后台入口，初始化完成后恒省略（零泄密）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_path: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct InitAdminRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub timezone: Option<String>,
}

pub async fn admin_init_status(
    State(state): State<Arc<AppState>>,
    #[cfg(feature = "commercial_plugins")] ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    #[cfg(feature = "commercial_plugins")] headers: axum::http::HeaderMap,
) -> AppResult<Json<AdminInitStatusResponse>> {
    let initialized: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE role = 'admin')")
            .fetch_one(&state.db.pool)
            .await?;

    let expose_prefix = !initialized;
    #[cfg(feature = "commercial_plugins")]
    let expose_prefix = expose_prefix && crate::api::plugins::merchant_center::signup::login_domain_merchant(
        &state.db.pool, &headers, addr, None,
    ).await?.is_none();
    let (admin_api_prefix, admin_path) = if !expose_prefix {
        (None, None)
    } else {
        let path = crate::api::settings::ensure_initial_admin_path(&state).await?;
        (Some(state.current_admin_api_prefix().to_string()), Some(path))
    };

    Ok(Json(AdminInitStatusResponse {
        initialized,
        admin_api_prefix,
        admin_path,
    }))
}

pub async fn init_admin(
    State(state): State<Arc<AppState>>,
    Json(request): Json<InitAdminRequest>,
) -> Response {
    let result: AppResult<Json<LoginResponse>> = (async {
        let already_initialized: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'admin')",
        )
        .fetch_one(&state.db.pool)
        .await?;

        if already_initialized {
            return Err(AppError::Forbidden("系统已初始化管理员账号，无法重复初始化".to_string()));
        }

        let username = request.username.trim();
        if username.is_empty() {
            return Err(AppError::BadRequest("管理员用户名不能为空".to_string()));
        }
        auth::validate_password(&request.password)?;

        let password_hash = auth::hash_password(&request.password)?;
        let id = uuid::Uuid::new_v4().to_string();
        let uid = state.db.generate_unique_uid().await?;
        let now = DbTs::now();

        let mut tx = state.db.pool.begin().await?;
        // 事务级咨询锁串行化首次管理员初始化，根除并发抢注多超管 TOCTOU
        sqlx::query("SELECT pg_advisory_xact_lock(741952801)")
            .execute(&mut *tx)
            .await?;
        let exists_count: i64 = sqlx::query_scalar(
            &state.db.format_query("SELECT COUNT(*) FROM users WHERE role = 'admin'"),
        )
        .fetch_one(&mut *tx)
        .await?;
        if exists_count > 0 {
            return Err(AppError::Forbidden("系统已初始化管理员账号，无法重复初始化".to_string()));
        }

        sqlx::query(
            &state.db.format_query(r#"INSERT INTO users (id, uid, username, email, password_hash, role, balance, user_group, is_active, register_source, created_at, updated_at)
               VALUES (?, ?, ?, ?, ?, 'admin', 100.0, 'default', 1, ?, ?, ?)"#)
        )
        .bind(&id)
        .bind(&uid)
        .bind(username)
        .bind(format!("{}@tokensbyte.local", username))
        .bind(&password_hash)
        .bind(crate::models::user::REGISTER_SOURCE_SYSTEM_ADD)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        let mut user: User = sqlx::query_as(
            &state.db.format_query("SELECT u.*, ul.name as level_name, ul.id as level_id, ul.allow_view_log_details, ul.invoice_enabled, ul.invoice_mode, ul.invoice_config, ul.marketing_enabled, ul.commission_ratio, ul.team_enabled FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?")
        )
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;

        crate::api::settings::apply_initial_site_timezone(&state, request.timezone.as_deref())
            .await?;
        let admin_path = crate::api::settings::ensure_initial_admin_path(&state).await?;
        crate::admin_permission::hydrate_user_admin_permissions(&state, &mut user).await?;
        sanitize_user_for_client(&mut user);

        let token = auth::create_admin_token(
            &user.id,
            &user.username,
            &user.role,
            &admin_path,
            &state.config.jwt_secret,
        )?;

        tracing::info!("Initial admin user '{}' (UID: {}) created successfully.", username, uid);

        Ok(Json(LoginResponse { token, user, admin_path: Some(admin_path) }))
    }).await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteRegMethod {
    Username,
    Email,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct InviteRegConfigResponse {
    pub allow_username_reg: bool,
    pub allow_email_reg: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct InviteConfigQuery {
    pub aff: Option<String>,
}

pub(crate) fn eval_invite_reg_flags(
    marketing_enabled: i64,
    invite_allow_username_reg: i64,
    invite_allow_email_reg: i64,
) -> InviteRegConfigResponse {
    if marketing_enabled != 1 {
        return InviteRegConfigResponse::default();
    }
    InviteRegConfigResponse {
        allow_username_reg: invite_allow_username_reg == 1,
        allow_email_reg: invite_allow_email_reg == 1,
    }
}

async fn load_invite_reg_config(
    state: &Arc<AppState>,
    raw_aff: Option<&str>,
) -> AppResult<InviteRegConfigResponse> {
    let Some(aff) = raw_aff.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(InviteRegConfigResponse::default());
    };
    let row: Option<(i64, i64, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT ul.marketing_enabled, ul.invite_allow_username_reg, ul.invite_allow_email_reg \
         FROM users u \
         JOIN user_levels ul ON u.user_group = ul.group_key \
         WHERE u.uid = ? AND u.is_active = 1 \
         LIMIT 1",
    ))
    .bind(aff)
    .fetch_optional(&state.db.pool)
    .await?;

    Ok(match row {
        Some((mkt, allow_u, allow_e)) => eval_invite_reg_flags(mkt, allow_u, allow_e),
        None => InviteRegConfigResponse::default(),
    })
}

async fn is_invite_reg_method_allowed(
    state: &Arc<AppState>,
    raw_aff: Option<&str>,
    method: InviteRegMethod,
) -> AppResult<bool> {
    let cfg = load_invite_reg_config(state, raw_aff).await?;
    Ok(match method {
        InviteRegMethod::Username => cfg.allow_username_reg,
        InviteRegMethod::Email => cfg.allow_email_reg,
    })
}

/// 计算注册归因候选邀请码顺序：
/// - 常规开放注册（`global_enabled = true`）：仅按 `aff` 归因，缺省则为官网自然注册；
/// - 仅靠邀请专属注册放行（`global_enabled = false`）：优先尝试 `aff`（保留 1 天归因锁 / 3 天窗口），
///   若调用方漏传 `aff` 或传入无效/未启用 `aff`，强制回退至放行门禁所用的 `invite_aff`，杜绝借专属链接绕过全局关停却生成无归因官网账号。
pub(crate) fn effective_register_aff_candidates<'a>(
    global_enabled: bool,
    aff: Option<&'a str>,
    invite_aff: Option<&'a str>,
) -> [Option<&'a str>; 2] {
    let primary = aff.map(str::trim).filter(|s| !s.is_empty());
    if global_enabled {
        return [primary, None];
    }
    let fallback = invite_aff
        .map(str::trim)
        .filter(|s| !s.is_empty() && Some(*s) != primary);
    match primary {
        Some(_) => [primary, fallback],
        None => [fallback, None],
    }
}

async fn resolve_inviter_id_for_register_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    global_enabled: bool,
    aff: Option<&str>,
    invite_aff: Option<&str>,
) -> AppResult<Option<String>> {
    let query = if global_enabled {
        "SELECT id FROM users WHERE uid = ?"
    } else {
        "SELECT id FROM users WHERE uid = ? AND is_active = 1"
    };
    for code in effective_register_aff_candidates(global_enabled, aff, invite_aff)
        .into_iter()
        .flatten()
    {
        let inviter_id: Option<String> = sqlx::query_scalar(&db.format_query(query))
            .bind(code)
            .fetch_optional(&mut **tx)
            .await?;
        if inviter_id.is_some() {
            return Ok(inviter_id);
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OAuthRegProvider {
    Wechat,
    Google,
}

/// 校验 OAuth 注册门禁：
/// - 显式携带 `intent=register`（注册页发起或多账号继续注册）：必须开启对应 OAuth 注册开关；
/// - 登录页发起但该三方身份尚未绑定任何现有账号（`has_existing_account = false`）：必须开启对应 OAuth 注册开关才允许自动建号；
/// - 已绑定账号的老用户在登录页扫码/授权（`has_existing_account = true` 且非 `register` 意图）始终正常放行登录。
/// 卡池模式门禁：禁止用户端登录、注册、找回与 OAuth 认证入口
pub(crate) fn ensure_user_portal_open(site: &crate::models::SiteSettings) -> AppResult<()> {
    if site.is_card_pool_mode() {
        return Err(AppError::Forbidden(
            "站点当前处于卡池模式，用户端未开放访问".to_string(),
        ));
    }
    Ok(())
}

/// 站点模式与关站维护注册门禁（覆盖所有注册方式、邀请专属链接与 OAuth 新建号）
pub(crate) fn ensure_registration_allowed(site: &crate::models::SiteSettings) -> AppResult<()> {
    ensure_user_portal_open(site)?;
    if site.is_maintenance_mode() {
        return Err(AppError::Forbidden(
            "站点当前处于关站维护模式，暂不支持新用户注册".to_string(),
        ));
    }
    Ok(())
}

/// 站点模式与关站维护找回密码门禁（覆盖邮箱、手机与 2FA 全部找回方式）
pub(crate) fn ensure_password_recovery_allowed(
    site: &crate::models::SiteSettings,
) -> AppResult<()> {
    ensure_user_portal_open(site)?;
    if site.is_maintenance_mode() {
        return Err(AppError::Forbidden(
            "站点当前处于关站维护模式，暂不支持找回密码".to_string(),
        ));
    }
    Ok(())
}

/// 统一 OAuth 注册门禁：先核验站点卡池模式与关站维护开关，再复用注册开关校验
fn ensure_oauth_registration_allowed(
    site: &crate::models::SiteSettings,
    reg: &RegistrationSettings,
    provider: OAuthRegProvider,
    intent: Option<&str>,
    has_existing_account: bool,
) -> AppResult<()> {
    ensure_user_portal_open(site)?;
    let is_register_intent = matches!(intent, Some("register" | "merchant_register"));
    if is_register_intent || !has_existing_account {
        ensure_registration_allowed(site)?;
    }
    check_oauth_registration_gate(reg, provider, intent, has_existing_account)
}

pub(crate) fn check_oauth_registration_gate(
    reg: &RegistrationSettings,
    provider: OAuthRegProvider,
    intent: Option<&str>,
    has_existing_account: bool,
) -> AppResult<()> {
    let is_register_intent = matches!(intent, Some("register" | "merchant_register"));
    if !is_register_intent && has_existing_account {
        return Ok(());
    }
    match provider {
        OAuthRegProvider::Wechat if !reg.enable_wechat_registration => Err(AppError::Forbidden(
            if is_register_intent {
                "微信注册未开启".to_string()
            } else {
                "该微信未绑定账号，且当前站点未开启微信注册；如已有账号请先登录后在个人中心绑定"
                    .to_string()
            },
        )),
        OAuthRegProvider::Google if !reg.enable_google_registration => Err(AppError::Forbidden(
            if is_register_intent {
                "谷歌注册未开启".to_string()
            } else {
                "该谷歌账号未绑定用户，且当前站点未开启谷歌注册；如已有账号请先登录后在个人中心绑定"
                    .to_string()
            },
        )),
        _ => Ok(()),
    }
}

/// 查询邀请专属注册链接所对应邀请人等级允许的注册方式
pub async fn get_invite_reg_config(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(query): axum::extract::Query<InviteConfigQuery>,
) -> AppResult<Json<InviteRegConfigResponse>> {
    let raw_ip = extract_client_ip(&headers, &addr);
    let site_settings = load_site_settings_for_admin_entry(&state).await;
    ensure_user_portal_open(&site_settings)?;
    check_ip_blacklist(&site_settings, &raw_ip)?;
    if site_settings.is_maintenance_mode() {
        return Ok(Json(InviteRegConfigResponse {
            allow_username_reg: false,
            allow_email_reg: false,
        }));
    }
    if !state.rate_limiter.check_login_ip(&raw_ip, 60) {
        return Err(AppError::TooManyRequests(
            "请求过于频繁，请稍后再试".to_string(),
        ));
    }
    let cfg = load_invite_reg_config(&state, query.aff.as_deref()).await?;
    Ok(Json(cfg))
}

#[cfg(test)]
async fn resolve_regular_signup_rewards(
    db: &crate::db::Database, settings: &AllSettings, referred_by: Option<&str>, raw_ip: &str,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> AppResult<(f64, f64, String, Option<InviteAssignedLevel>)> {
    let mut gift_amount = 0.0;
    let mut inviter_reward = 0.0;
    let mut marketing_override = false;
    let mut gift_remark = "注册赠送".to_string();
    let mut invite_assigned_level: Option<InviteAssignedLevel> = None;

    if let Some(inv_id) = referred_by {
        lock_key_tx(tx, db, &format!("invite:{inv_id}")).await?;
        let inviter_group: Option<String> = sqlx::query_scalar(&db.format_query("SELECT user_group FROM users WHERE id = ?"))
            .bind(inv_id)
            .fetch_optional(&mut **tx)
            .await?;

        if let Some(group) = inviter_group {
            use sqlx::Row;
            let level_row_opt = sqlx::query(&db.format_query("SELECT marketing_enabled, invite_reward_inviter, invite_reward_invitee, daily_invite_limit, invite_target_group_key, invite_target_duration_mode, invite_target_duration_days, invite_target_duration_hours FROM user_levels WHERE group_key = ?"))
                .bind(&group)
                .fetch_optional(&mut **tx)
                .await?;

            if let Some(row) = level_row_opt {
                let enabled: i64 = row.try_get::<i64, _>("marketing_enabled")
                    .unwrap_or_else(|_| row.try_get::<i64, _>("marketing_enabled").unwrap_or(0));

                if enabled == 1 {
                    marketing_override = true;
                    invite_assigned_level = extract_invite_assigned_level_tx(db, tx, &row).await?;

                    let invitee_rew: f64 = row.try_get::<f64, _>("invite_reward_invitee").unwrap_or(0.0);
                    let inviter_rew: f64 = row.try_get::<f64, _>("invite_reward_inviter").unwrap_or(0.0);
                    let limit: i64 = row.try_get::<i64, _>("daily_invite_limit")
                        .unwrap_or_else(|_| row.try_get::<i64, _>("daily_invite_limit").unwrap_or(10));

                    gift_amount = invitee_rew;
                    gift_remark = "走专属链接注册特权赠送".to_string();

                    let mut can_reward = true;
                    if limit > 0 {
                        let (day_start, day_end) = today_bounds_db_ts(site_timedisplay(settings));
                        let today_count: i64 = sqlx::query_scalar(&db.format_query(
                            "SELECT COUNT(*) FROM users WHERE referred_by = ? AND created_at >= ?::timestamptz AND created_at < ?::timestamptz"
                        ))
                        .bind(inv_id)
                        .bind(&day_start)
                        .bind(&day_end)
                        .fetch_one(&mut **tx)
                        .await?;

                        if today_count >= limit {
                            can_reward = false;
                            gift_amount = 0.0;
                        }
                    }

                    if can_reward {
                        inviter_reward = inviter_rew;
                    }
                }
            }
        }
    }

    if !marketing_override && settings.marketing.enable_registration_gift {
        gift_amount =
            resolve_registration_gift_tx(tx, db, &settings.marketing, raw_ip)
                .await?;
    }
    Ok((gift_amount, inviter_reward, gift_remark, invite_assigned_level))
}

pub async fn register(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<RegisterUserRequest>,
) -> Response {
    let result = (async {
        let settings = get_all_settings(&state).await?;
        ensure_registration_allowed(&settings.site)?;
        if !settings.registration.enable_username_registration
            && !is_invite_reg_method_allowed(
                &state,
                request.invite_aff.as_deref(),
                InviteRegMethod::Username,
            )
            .await?
        {
            return Err(AppError::Forbidden("Username registration is disabled".to_string()));
        }
        #[cfg(feature = "commercial_plugins")]
        crate::api::plugins::merchant_center::signup::preflight_signup_gate(&state.db.pool, &headers, addr, request.merchant_code.as_deref(), request.aff.as_deref()).await?;
        let timezone = new_user_timezone(request.timezone.as_deref());

        // IP 黑名单与防刷检查
        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        check_ip_rate_limit(&state, &settings, &raw_ip).await?;

        // 用户名合规校验
        let username = request.username.trim();
        validate_username(username, true)?;
        auth::validate_password(&request.password)?;

        // 公开用户名注册不得写入未验证邮箱，否则可被用于邮箱找回接管
        let random_suffix: String = (0..8)
            .map(|_| rand::thread_rng().gen_range(0..10).to_string())
            .collect();
        let actual_email = format!("u_{}@tokensbyte.local", random_suffix);

        let exists: bool = sqlx::query_scalar(
            &state.db.format_query(
                "SELECT EXISTS(SELECT 1 FROM users WHERE username = ? OR (LOWER(email) = LOWER(?) AND LOWER(email) NOT LIKE '%@tokensbyte.local'))",
            ),
        )
        .bind(username)
        .bind(username)
        .fetch_one(&state.db.pool)
        .await?;

        if exists {
            return Err(AppError::Forbidden("请更换用户名尝试".to_string()));
        }

        let password_hash = auth::hash_password(&request.password)?;
        let user_id = uuid::Uuid::new_v4().to_string();
        let uid = state.db.generate_unique_uid().await.map_err(AppError::from)?;

        let mut tx = state.db.pool.begin().await?;
        #[cfg(feature = "commercial_plugins")]
        crate::api::plugins::merchant_center::signup::lock_signup_domains(&mut tx).await?;

        let referred_by = resolve_inviter_id_for_register_tx(
            &mut tx,
            &state.db,
            settings.registration.enable_username_registration,
            request.aff.as_deref(),
            request.invite_aff.as_deref(),
        )
        .await?;
        if !settings.registration.enable_username_registration && referred_by.is_none() {
            return Err(AppError::Forbidden("Username registration is disabled".to_string()));
        }

        #[cfg(feature = "commercial_plugins")]
        let merchant_signup = crate::api::plugins::merchant_center::signup::resolve_signup_terms(&mut tx, &headers, addr, request.merchant_code.as_deref(), referred_by.as_deref()).await?;
        #[cfg(feature = "commercial_plugins")]
        let merchant_id = merchant_signup.as_ref().map_or(0, |(id, _)| *id);
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_id: i64 = 0;
        let initial_balance = if merchant_id == 0 { state.config.default_user_quota } else { 0.0 };
        let mut gift_amount = 0.0;
        let mut inviter_reward = 0.0;
        let mut marketing_override = false;
        let mut gift_remark = "注册赠送".to_string();
        let mut invite_assigned_level: Option<InviteAssignedLevel> = None;

        if merchant_id == 0 {
        if let Some(ref inv_id) = referred_by {
            lock_key_tx(&mut tx, &state.db, &format!("invite:{inv_id}")).await?;
            let inviter_group: Option<String> = sqlx::query_scalar(&state.db.format_query("SELECT user_group FROM users WHERE id = ?"))
                .bind(inv_id)
                .fetch_optional(&mut *tx)
                .await?;

            if let Some(group) = inviter_group {
                use sqlx::Row;
                let level_row_opt = sqlx::query(&state.db.format_query("SELECT marketing_enabled, invite_reward_inviter, invite_reward_invitee, daily_invite_limit, invite_target_group_key, invite_target_duration_mode, invite_target_duration_days, invite_target_duration_hours FROM user_levels WHERE group_key = ?"))
                    .bind(&group)
                    .fetch_optional(&mut *tx)
                    .await?;

                if let Some(row) = level_row_opt {
                    let enabled: i64 = row.try_get::<i64, _>("marketing_enabled")
                        .unwrap_or_else(|_| row.try_get::<i64, _>("marketing_enabled").unwrap_or(0));

                    if enabled == 1 {
                        marketing_override = true;
                        invite_assigned_level = extract_invite_assigned_level_tx(&state.db, &mut tx, &row).await?;

                        let invitee_rew: f64 = row.try_get::<f64, _>("invite_reward_invitee").unwrap_or(0.0);
                        let inviter_rew: f64 = row.try_get::<f64, _>("invite_reward_inviter").unwrap_or(0.0);
                        let limit: i64 = row.try_get::<i64, _>("daily_invite_limit")
                            .unwrap_or_else(|_| row.try_get::<i64, _>("daily_invite_limit").unwrap_or(10));

                        gift_amount = invitee_rew;
                        gift_remark = "走专属链接注册特权赠送".to_string();

                        let mut can_reward = true;
                        if limit > 0 {
                            let (day_start, day_end) = today_bounds_db_ts(site_timedisplay(&settings));
                            let today_count: i64 = sqlx::query_scalar(&state.db.format_query(
                                "SELECT COUNT(*) FROM users WHERE referred_by = ? AND created_at >= ?::timestamptz AND created_at < ?::timestamptz"
                            ))
                            .bind(inv_id)
                            .bind(&day_start)
                            .bind(&day_end)
                            .fetch_one(&mut *tx)
                            .await?;

                            if today_count >= limit {
                                can_reward = false;
                                gift_amount = 0.0;
                            }
                        }

                        if can_reward {
                            inviter_reward = inviter_rew;
                        }
                    }
                }
            }
        }

        if marketing_override && (gift_amount > 0.0 || inviter_reward > 0.0) {
            if has_ip_claimed_registration_gift_tx(&mut tx, &state.db, &settings.marketing, &raw_ip)
                .await?
            {
                gift_amount = 0.0;
                inviter_reward = 0.0;
            }
        } else if !marketing_override && settings.marketing.enable_registration_gift {
            gift_amount =
                resolve_registration_gift_tx(&mut tx, &state.db, &settings.marketing, &raw_ip)
                    .await?;
        }
        }
        #[cfg(feature = "commercial_plugins")]
        if let Some((_, terms)) = merchant_signup.as_ref() {
            gift_amount = terms.gift_amount;
            gift_remark = "商户注册赠送".to_string();
        }

        // 用户名注册：遵循站点安全 IP 防刷规则
        enforce_ip_rate_limit_tx(&mut tx, &state.db, &settings, &raw_ip).await?;

        // 查询默认注册等级（若邀请人开启专属推广且指定了目标等级，则直接分配至该指定等级）
        let fallback_default_group: String = sqlx::query_scalar(&state.db.format_query(
            "SELECT group_key FROM user_levels WHERE is_default = 1 LIMIT 1"
        ))
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_else(|| "default".to_string());
        let default_group: String = invite_assigned_level
            .as_ref()
            .map(|a| a.target_group.clone())
            .unwrap_or_else(|| fallback_default_group.clone());
        #[cfg(feature = "commercial_plugins")]
        let default_group = merchant_signup.as_ref().map_or(default_group, |(_, terms)| terms.user_group.clone());

        let referral_history = if let Some(ref inviter_id) = referred_by {
            let now = crate::time_system::utc_naive_string();
            let display_name = state.db.get_user_display_name(inviter_id).await;
            Some(format!("[{}] 通过 {} 邀请注册\n", now, display_name))
        } else {
            None
        };
        let user_type = resolve_registered_user_type_tx(
            &state.db,
            &mut tx,
            referred_by.as_deref(),
            request.team.as_deref(),
        )
        .await?;
        let register_source = crate::models::user::resolve_self_register_source(
            crate::models::user::RegisterAuthChannel::Username,
            user_type == crate::models::user::USER_TYPE_SELF_DEV,
        );

        sqlx::query(
            &state.db.format_query(r#"INSERT INTO users (id, uid, username, email, password_hash, role, balance, gift_balance, is_active, referred_by, register_ip, user_group, user_type, register_source, referral_history, timezone)
               VALUES (?, ?, ?, ?, ?, 'user', ?, ?, 1, ?, ?, ?, ?, ?, ?, ?)"#)
        )
        .bind(&user_id)
        .bind(&uid)
        .bind(username)
        .bind(&actual_email)
        .bind(&password_hash)
        .bind(initial_balance)
        .bind(gift_amount)
        .bind(&referred_by)
        .bind(&raw_ip)
        .bind(&default_group)
        .bind(user_type)
        .bind(register_source)
        .bind(&referral_history)
        .bind(&timezone)
        .execute(&mut *tx)
        .await?;

        #[cfg(feature = "commercial_plugins")]
        if merchant_id != 0 {
            sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = $2")
                .bind(merchant_id).bind(&user_id).execute(&mut *tx).await?;
        }

        apply_invite_assigned_level_tx(
            &state.db,
            &mut tx,
            &user_id,
            referred_by.as_deref(),
            &fallback_default_group,
            invite_assigned_level.as_ref(),
        )
        .await?;

        if gift_amount > 0.0 {
            let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
            sqlx::query(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'gift', ?, 'gift', ?)"))
                .bind(&user_id)
                .bind(gift_amount)
                .bind(&gift_remark)
                .bind(&gift_order_no)
                .execute(&mut *tx)
                .await?;
        }

        if inviter_reward > 0.0 {
            if let Some(ref inv_id) = referred_by {
                sqlx::query(&state.db.format_query("UPDATE users SET gift_balance = gift_balance + ? WHERE id = ?"))
                    .bind(inviter_reward)
                    .bind(inv_id)
                    .execute(&mut *tx)
                    .await?;

                let invite_order_no = crate::api::plugins::finance::generate_gift_order_no();
                sqlx::query(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'commission', '邀请成功奖励', 'gift', ?)"))
                    .bind(inv_id)
                    .bind(inviter_reward)
                    .bind(&invite_order_no)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        tx.commit().await?;

        // 团队邀请码：注册后自动加入团队
        if let Some(ref team_code) = request.team {
            if merchant_id == 0 && !team_code.trim().is_empty() {
                #[cfg(all(feature = "commercial_plugins", plugin_team_marketing))]
                let _ = crate::api::plugins::team_marketing::add_user_to_team_by_invite_code(&state, &user_id, team_code.trim()).await;
            }
        }

        let mut user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
            .bind(&user_id)
            .fetch_one(&state.db.pool)
            .await?;

        note_last_active_ip(&state, &user.id, &raw_ip);
        sanitize_user_for_client(&mut user);
        let token = auth::create_token(&user.id, &user.username, &user.role, &state.config.jwt_secret)?;

        Ok(Json(LoginResponse { token, user, admin_path: None }))
    }).await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

/// 发送邮箱验证码（公开：仅注册 / 找回密码；登录用户：绑定邮箱）
pub async fn send_code(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SendCodeRequest>,
) -> Response {
    let result: AppResult<Json<serde_json::Value>> = (async {
        let settings = get_all_settings(&state).await?;
        let purpose = request.purpose.as_str();
        let claims = validate_code_purpose_and_auth(
            &state,
            &headers,
            purpose,
            CodeChannel::Email,
        )
        .await?;

        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;

        #[cfg(feature = "commercial_plugins")]
        let mut settings = settings;
        #[cfg(feature = "commercial_plugins")]
        if purpose == "register" {
            if let Some(name) = crate::api::plugins::merchant_center::brand::registration_sender_name(
                &state.db.pool, &headers, addr,
            ).await? {
                settings.smtp.from_name = name;
            }
        }

        dispatch_email_code(
            &state,
            &settings,
            &raw_ip,
            &request.email,
            purpose,
            CodeDispatchAuth {
                user_id: claims.as_ref().map(|c| c.sub.as_str()),
                invite_aff: request.invite_aff.as_deref(),
                rebind_ticket: request.rebind_ticket.as_deref(),
            },
        )
        .await?;
        Ok(Json(serde_json::json!({ "success": true })))
    })
    .await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

fn ensure_sms_purpose_enabled(settings: &AllSettings, purpose: &str) -> AppResult<()> {
    if purpose == "register" {
        ensure_registration_allowed(&settings.site)?;
        if !settings.registration.enable_mobile_registration {
            return Err(AppError::Forbidden("手机号注册未开启".to_string()));
        }
    } else if purpose == "reset_password" {
        ensure_password_recovery_allowed(&settings.site)?;
        let recovery = settings
            .login
            .effective_password_recovery(settings.registration.enable_password_recovery);
        if !recovery.any_enabled() {
            return Err(AppError::Forbidden("找回密码功能未开启".to_string()));
        }
        if !recovery.mobile {
            return Err(AppError::Forbidden("手机号找回密码未开启".to_string()));
        }
    }
    Ok(())
}

/// 发送短信验证码（公开：仅注册 / 找回密码；登录用户：绑定新手机或第 2 步换绑新手机）
pub async fn send_sms_code(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SendSmsCodeRequest>,
) -> Response {
    let result: AppResult<Json<serde_json::Value>> = (async {
        let settings = get_all_settings(&state).await?;
        let purpose = request.purpose.as_str();
        let claims = validate_code_purpose_and_auth(
            &state,
            &headers,
            purpose,
            CodeChannel::Sms,
        )
        .await?;

        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        ensure_sms_purpose_enabled(&settings, purpose)?;

        let mobile = auth::contact::normalize_mobile(
            &request.mobile,
            settings.registration.allow_international_mobile,
        )?;
        dispatch_sms_code(
            &state,
            &settings,
            &raw_ip,
            &mobile,
            purpose,
            CodeDispatchAuth {
                user_id: claims.as_ref().map(|c| c.sub.as_str()),
                invite_aff: None,
                rebind_ticket: request.rebind_ticket.as_deref(),
            },
        )
        .await?;
        Ok(Json(serde_json::json!({ "success": true })))
    })
    .await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

#[derive(Default, Clone, Copy)]
pub(crate) struct CodeDispatchAuth<'a> {
    pub user_id: Option<&'a str>,
    pub invite_aff: Option<&'a str>,
    pub rebind_ticket: Option<&'a str>,
}

/// 邮箱发码公共流程（公开发码与登录后绑定/换绑发码共用）：先关停未开启功能，再执行格式校验、换绑门禁、原子冷却、多维配额、落库与发送
pub(crate) async fn dispatch_email_code(
    state: &Arc<AppState>,
    settings: &AllSettings,
    client_ip: &str,
    email: &str,
    purpose: &str,
    auth_ctx: CodeDispatchAuth<'_>,
) -> AppResult<()> {
    // 优先校验功能开关：未开启的功能直接 403 关闭接口服务，避免继续格式/存在性校验
    if purpose == "register" {
        ensure_registration_allowed(&settings.site)?;
        if !settings.registration.enable_email_registration
            && !is_invite_reg_method_allowed(state, auth_ctx.invite_aff, InviteRegMethod::Email)
                .await?
        {
            return Err(AppError::Forbidden("邮箱注册未开启".to_string()));
        }
    } else if purpose == "reset_password" {
        ensure_password_recovery_allowed(&settings.site)?;
        let recovery = settings
            .login
            .effective_password_recovery(settings.registration.enable_password_recovery);
        if !recovery.any_enabled() {
            return Err(AppError::Forbidden("找回密码功能未开启".to_string()));
        }
        if !recovery.email {
            return Err(AppError::Forbidden("邮箱找回密码未开启".to_string()));
        }
    }

    let email_norm = auth::contact::canonical_email(email);
    let email = email_norm.as_str();
    if email.is_empty() {
        return Err(AppError::BadRequest("邮箱不能为空".to_string()));
    }

    // 仅新邮箱注册与绑定新邮箱执行严格防刷字符限制；存量已绑定邮箱（找回密码/原邮箱换绑/取密）仅验基础语法，避免开启严格模式后锁死旧邮箱
    if matches!(purpose, "register" | "bind_email") {
        validate_email(&settings.registration, email)?;
    } else {
        validate_email_syntax(email)?;
    }
    if is_placeholder_email(email) {
        return Err(AppError::BadRequest("无效的邮箱地址".to_string()));
    }

    let mut verified_rebind_ticket_id: Option<String> = None;

    if purpose == "register" {
        enforce_registration_email_whitelist(&settings.registration, email)?;
        check_ip_rate_limit(state, settings, client_ip).await?;
        let email_limit =
            auth::contact::normalize_limit(settings.registration.max_accounts_per_email);
        let occ = auth::contact::email_occupancy(state, email, None, email_limit).await?;
        if occ.at_limit() {
            return Err(occ.at_limit_error("邮箱"));
        }
    } else if purpose == "bind_email" {
        let uid = auth_ctx.user_id.ok_or(AppError::Unauthorized)?;
        let current_email: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT email FROM users WHERE id = ?"),
        )
        .bind(uid)
        .fetch_optional(&state.db.pool)
        .await?;
        let Some(current_raw) = current_email else {
            return Err(AppError::Unauthorized);
        };
        let current_norm = auth::contact::canonical_email(&current_raw);
        if auth::contact::is_real_email(&current_norm) {
            if current_norm == email {
                return Err(AppError::BadRequest(
                    "新邮箱不能与当前已绑定邮箱相同".to_string(),
                ));
            }
            let ticket = auth_ctx
                .rebind_ticket
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::BadRequest("换绑邮箱请先完成原邮箱安全验证".to_string())
                })?;
            let ticket_id = verify_rebind_ticket(state, ticket, uid, "email", &current_norm)?;
            verified_rebind_ticket_id = Some(ticket_id);
        }
        enforce_registration_email_whitelist(&settings.registration, email)?;
        let email_limit =
            auth::contact::normalize_limit(settings.registration.max_accounts_per_email);
        let occ = auth::contact::email_occupancy(state, email, Some(uid), email_limit).await?;
        if occ.at_limit() {
            return Err(occ.at_limit_error("邮箱"));
        }
    } else if purpose == "reset_password" {
        // 仅向已真实绑定该邮箱的非管理员账号发送找回验证码，禁止任意邮箱刷码或探测管理员邮箱
        if !email_is_bound_for_recovery(state, email).await? {
            return Err(AppError::BadRequest(
                "该邮箱未绑定账号，无法找回密码".to_string(),
            ));
        }
    } else if purpose == "token_secret" {
        let uid = auth_ctx.user_id.ok_or(AppError::Unauthorized)?;
        let current_email: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT email FROM users WHERE id = ?"),
        )
        .bind(uid)
        .fetch_optional(&state.db.pool)
        .await?;
        let current_norm = auth::contact::canonical_email(current_email.as_deref().unwrap_or(""));
        if !auth::contact::is_real_email(&current_norm) || current_norm != email {
            return Err(AppError::BadRequest(
                "当前账号尚未绑定可用于验证的邮箱".to_string(),
            ));
        }
    } else if purpose != "rebind_old_email" {
        return Err(AppError::BadRequest("Invalid purpose".to_string()));
    }

    if settings.smtp.host.trim().is_empty() || settings.smtp.from_address.trim().is_empty() {
        return Err(AppError::BadRequest("邮箱通知未配置".to_string()));
    }
    let email_service = EmailService::new(&settings.smtp)?;

    let email_lower = email.to_lowercase();
    let target_key = code_send_key(purpose, &email_lower);
    state
        .rate_limiter
        .acquire_code_send_cooldown(&target_key, 60)
        .map_err(AppError::BadRequest)?;

    let send_res: AppResult<()> = (async {
        check_code_send_cooldown(state, email, "", purpose).await?;
        if let Some(uid) = auth_ctx.user_id {
            state
                .rate_limiter
                .check_user_code_send(uid)
                .map_err(AppError::TooManyRequests)?;
        }
        if let Some(ref ticket_id) = verified_rebind_ticket_id {
            state
                .rate_limiter
                .check_rebind_ticket_send(ticket_id)
                .map_err(AppError::TooManyRequests)?;
        }
        state
            .rate_limiter
            .check_code_send_raw_target(&format!("email:{email_lower}"))
            .map_err(AppError::TooManyRequests)?;
        state
            .rate_limiter
            .check_code_send(client_ip, &target_key)
            .map_err(AppError::TooManyRequests)?;

        let code = generate_code();
        save_verification_code(state, email, "", &code, purpose).await?;

        if let Err(err) = email_service
            .send_verification_code(email, &code, purpose)
            .await
        {
            let _ =
                sqlx::query(&state.db.format_query(
                    "DELETE FROM verification_codes WHERE email = ? AND purpose = ?",
                ))
                .bind(email)
                .bind(purpose)
                .execute(&state.db.pool)
                .await;
            return Err(err);
        }
        Ok(())
    })
    .await;

    if send_res.is_err() {
        state.rate_limiter.release_code_send_cooldown(&target_key);
    }
    send_res
}

/// 短信发码公共流程；`mobile` 须已由调用方规范化
pub(crate) async fn dispatch_sms_code(
    state: &Arc<AppState>,
    settings: &AllSettings,
    client_ip: &str,
    mobile: &str,
    purpose: &str,
    auth_ctx: CodeDispatchAuth<'_>,
) -> AppResult<()> {
    ensure_sms_purpose_enabled(settings, purpose)?;

    let mobile = mobile.trim();
    if mobile.is_empty() {
        return Err(AppError::BadRequest("手机号不能为空".to_string()));
    }

    let mut verified_rebind_ticket_id: Option<String> = None;

    if purpose == "register" {
        check_ip_rate_limit(state, settings, client_ip).await?;
        let mobile_limit =
            auth::contact::normalize_limit(settings.registration.max_accounts_per_mobile);
        let occ = auth::contact::mobile_occupancy(state, mobile, None, mobile_limit).await?;
        if occ.at_limit() {
            return Err(occ.at_limit_error("手机号"));
        }
    } else if purpose == "bind_mobile" {
        let uid = auth_ctx.user_id.ok_or(AppError::Unauthorized)?;
        let user_row: Option<(Option<String>,)> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT mobile FROM users WHERE id = ?"),
        )
        .bind(uid)
        .fetch_optional(&state.db.pool)
        .await?;
        let Some((current_mobile,)) = user_row else {
            return Err(AppError::Unauthorized);
        };
        let current_norm = current_mobile
            .as_deref()
            .map(auth::contact::canonical_mobile_lenient)
            .unwrap_or_default();
        if !current_norm.is_empty() {
            if current_norm == mobile {
                return Err(AppError::BadRequest(
                    "新手机号不能与当前已绑定手机号相同".to_string(),
                ));
            }
            let ticket = auth_ctx
                .rebind_ticket
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::BadRequest("换绑手机号请先完成原手机号安全验证".to_string())
                })?;
            let ticket_id = verify_rebind_ticket(state, ticket, uid, "mobile", &current_norm)?;
            verified_rebind_ticket_id = Some(ticket_id);
        }
        let mobile_limit =
            auth::contact::normalize_limit(settings.registration.max_accounts_per_mobile);
        let occ = auth::contact::mobile_occupancy(state, mobile, Some(uid), mobile_limit).await?;
        if occ.at_limit() {
            return Err(occ.at_limit_error("手机号"));
        }
    } else if purpose == "reset_password" {
        if !mobile_is_bound_for_recovery(state, mobile).await? {
            return Err(AppError::BadRequest(
                "该手机号未绑定账号，无法找回密码".to_string(),
            ));
        }
    } else if purpose == "token_secret" {
        let uid = auth_ctx.user_id.ok_or(AppError::Unauthorized)?;
        let current_mobile: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT mobile FROM users WHERE id = ?"),
        )
        .bind(uid)
        .fetch_optional(&state.db.pool)
        .await?
        .flatten();
        let current_norm = current_mobile
            .as_deref()
            .map(auth::contact::canonical_mobile_lenient)
            .unwrap_or_default();
        if current_norm.is_empty() || current_norm != mobile {
            return Err(AppError::BadRequest(
                "当前账号尚未绑定可用于验证的手机号".to_string(),
            ));
        }
    } else if purpose != "rebind_old_mobile" {
        return Err(AppError::BadRequest("Invalid purpose".to_string()));
    }

    let sms_settings = settings
        .sms
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("短信通知未配置".to_string()))?;
    if !sms_settings.credentials_configured() {
        return Err(AppError::BadRequest("短信通知未配置".to_string()));
    }

    let target_key = code_send_key(purpose, mobile);
    state
        .rate_limiter
        .acquire_code_send_cooldown(&target_key, 60)
        .map_err(AppError::BadRequest)?;

    let send_res: AppResult<()> = (async {
        check_code_send_cooldown(state, "", mobile, purpose).await?;
        if let Some(uid) = auth_ctx.user_id {
            state
                .rate_limiter
                .check_user_code_send(uid)
                .map_err(AppError::TooManyRequests)?;
        }
        if let Some(ref ticket_id) = verified_rebind_ticket_id {
            state
                .rate_limiter
                .check_rebind_ticket_send(ticket_id)
                .map_err(AppError::TooManyRequests)?;
        }
        state
            .rate_limiter
            .check_code_send_raw_target(&format!("sms:{mobile}"))
            .map_err(AppError::TooManyRequests)?;
        state
            .rate_limiter
            .check_code_send(client_ip, &target_key)
            .map_err(AppError::TooManyRequests)?;

        let code = generate_code();
        save_verification_code(state, "", mobile, &code, purpose).await?;

        let sms_service = crate::services::sms::SmsService::new(sms_settings);
        if let Err(err) = sms_service.send_verification_code(mobile, &code).await {
            let _ =
                sqlx::query(&state.db.format_query(
                    "DELETE FROM verification_codes WHERE phone = ? AND purpose = ?",
                ))
                .bind(mobile)
                .bind(purpose)
                .execute(&state.db.pool)
                .await;
            return Err(err);
        }
        Ok(())
    })
    .await;

    if send_res.is_err() {
        state.rate_limiter.release_code_send_cooldown(&target_key);
    }
    send_res
}

/// 邮箱注册
pub async fn register_email(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<EmailRegisterRequest>,
) -> Response {
    let result = (async {
        let settings = get_all_settings(&state).await?;
        ensure_registration_allowed(&settings.site)?;
        if !settings.registration.enable_email_registration
            && !is_invite_reg_method_allowed(
                &state,
                request.invite_aff.as_deref(),
                InviteRegMethod::Email,
            )
            .await?
        {
            return Err(AppError::Forbidden("邮箱注册未开启".to_string()));
        }
        #[cfg(feature = "commercial_plugins")]
        crate::api::plugins::merchant_center::signup::preflight_signup_gate(&state.db.pool, &headers, addr, request.merchant_code.as_deref(), request.aff.as_deref()).await?;
        let timezone = new_user_timezone(request.timezone.as_deref());

        // 邮箱校验（含域名白名单，仅新注册）
        let email_norm = auth::contact::canonical_email(&request.email);
        let email = email_norm.as_str();
        validate_email(&settings.registration, email)?;
        enforce_registration_email_whitelist(&settings.registration, email)?;
        auth::validate_password(&request.password)?;

        // IP 黑名单与防刷
        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        check_ip_rate_limit(&state, &settings, &raw_ip).await?;

        verify_email_code(&state, email, &request.code, "register", false).await?;

        let email_limit = auth::contact::normalize_limit(settings.registration.max_accounts_per_email);
        let occ = auth::contact::email_occupancy(&state, email, None, email_limit).await?;
        auth::contact::gate_shared_contact(occ, request.confirm_new_account, "邮箱")?;

        let user_id = uuid::Uuid::new_v4().to_string();
        let uid = state.db.generate_unique_uid().await.map_err(AppError::from)?;
        let username = generate_unique_username(&state, email).await?;
        let password_hash = auth::hash_password(&request.password)?;

        let mut tx = state.db.pool.begin().await?;
        #[cfg(feature = "commercial_plugins")]
        crate::api::plugins::merchant_center::signup::lock_signup_domains(&mut tx).await?;
        auth::contact::assert_email_slot_tx(
            &mut tx,
            &state.db,
            email,
            None,
            email_limit,
        )
        .await?;
        enforce_ip_rate_limit_tx(&mut tx, &state.db, &settings, &raw_ip).await?;
        #[cfg(feature = "commercial_plugins")]
        consume_registration_code_tx(&mut tx, email, &request.code, true).await?;
        #[cfg(not(feature = "commercial_plugins"))]
        consume_email_code_tx(&mut tx, &state.db, email, &request.code, "register").await?;

        let mut referred_by: Option<String> = None;
        let mut self_invite_blocked = false;
        let inviter_id = resolve_inviter_id_for_register_tx(
            &mut tx,
            &state.db,
            settings.registration.enable_email_registration,
            request.aff.as_deref(),
            request.invite_aff.as_deref(),
        )
        .await?;
        if !settings.registration.enable_email_registration && inviter_id.is_none() {
            return Err(AppError::Forbidden("邮箱注册未开启".to_string()));
        }
        if let Some(inv_id) = inviter_id {
            if is_same_contact_self_invite_tx(
                &mut tx,
                &state.db,
                &inv_id,
                Some(email),
                None,
                None,
                None,
            )
            .await?
            {
                self_invite_blocked = true;
            } else {
                referred_by = Some(inv_id);
            }
        }

        #[cfg(feature = "commercial_plugins")]
        let merchant_signup = crate::api::plugins::merchant_center::signup::resolve_signup_terms(&mut tx, &headers, addr, request.merchant_code.as_deref(), referred_by.as_deref()).await?;
        #[cfg(feature = "commercial_plugins")]
        let merchant_id = merchant_signup.as_ref().map_or(0, |(id, _)| *id);
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_id: i64 = 0;
        let initial_balance = if merchant_id == 0 { state.config.default_user_quota } else { 0.0 };
        let mut gift_amount = 0.0;
        let mut inviter_reward = 0.0;
        let mut marketing_override = false;
        let mut gift_remark = "注册赠送".to_string();
        let mut invite_assigned_level: Option<InviteAssignedLevel> = None;

        if merchant_id == 0 {
        if let Some(ref inv_id) = referred_by {
            lock_key_tx(&mut tx, &state.db, &format!("invite:{inv_id}")).await?;
            let inviter_group: Option<String> = sqlx::query_scalar(&state.db.format_query("SELECT user_group FROM users WHERE id = ?"))
                .bind(inv_id)
                .fetch_optional(&mut *tx)
                .await?;

            if let Some(group) = inviter_group {
                use sqlx::Row;
                let level_row_opt = sqlx::query(&state.db.format_query("SELECT marketing_enabled, invite_reward_inviter, invite_reward_invitee, daily_invite_limit, invite_target_group_key, invite_target_duration_mode, invite_target_duration_days, invite_target_duration_hours FROM user_levels WHERE group_key = ?"))
                    .bind(&group)
                    .fetch_optional(&mut *tx)
                    .await?;

                if let Some(row) = level_row_opt {
                    let enabled: i64 = row.try_get::<i64, _>("marketing_enabled")
                        .unwrap_or_else(|_| row.try_get::<i64, _>("marketing_enabled").unwrap_or(0));

                    if enabled == 1 {
                        marketing_override = true;
                        invite_assigned_level = extract_invite_assigned_level_tx(&state.db, &mut tx, &row).await?;

                        let invitee_rew: f64 = row.try_get::<f64, _>("invite_reward_invitee").unwrap_or(0.0);
                        let inviter_rew: f64 = row.try_get::<f64, _>("invite_reward_inviter").unwrap_or(0.0);
                        let limit: i64 = row.try_get::<i64, _>("daily_invite_limit")
                            .unwrap_or_else(|_| row.try_get::<i64, _>("daily_invite_limit").unwrap_or(10));

                        gift_amount = invitee_rew;
                        gift_remark = "走专属链接注册特权赠送".to_string();

                        let mut can_reward = true;
                        if limit > 0 {
                            let (day_start, day_end) = today_bounds_db_ts(site_timedisplay(&settings));
                            let today_count: i64 = sqlx::query_scalar(&state.db.format_query(
                                "SELECT COUNT(*) FROM users WHERE referred_by = ? AND created_at >= ?::timestamptz AND created_at < ?::timestamptz"
                            ))
                            .bind(inv_id)
                            .bind(&day_start)
                            .bind(&day_end)
                            .fetch_one(&mut *tx)
                            .await?;

                            if today_count >= limit {
                                can_reward = false;
                                gift_amount = 0.0;
                            }
                        }

                        if can_reward {
                            inviter_reward = inviter_rew;
                        }
                    }
                }
            }
        }

        if marketing_override && (gift_amount > 0.0 || inviter_reward > 0.0) {
            if has_ip_claimed_registration_gift_tx(&mut tx, &state.db, &settings.marketing, &raw_ip)
                .await?
            {
                gift_amount = 0.0;
                inviter_reward = 0.0;
            }
        } else if !marketing_override
            && !self_invite_blocked
            && settings.marketing.enable_registration_gift
        {
            gift_amount =
                resolve_registration_gift_tx(&mut tx, &state.db, &settings.marketing, &raw_ip)
                    .await?;
        }
        }
        #[cfg(feature = "commercial_plugins")]
        if let Some((_, terms)) = merchant_signup.as_ref() {
            gift_amount = terms.gift_amount;
            gift_remark = "商户注册赠送".to_string();
        }

        let reward_kind = if marketing_override {
            "invite"
        } else {
            "registration"
        };
        let first_claim = try_claim_identity_gift_tx(
            &mut tx,
            &state.db,
            "email",
            email,
            &user_id,
            reward_kind,
        )
        .await?;
        if !first_claim || self_invite_blocked {
            gift_amount = 0.0;
            inviter_reward = 0.0;
        }

        // 查询默认注册等级（若邀请人开启专属推广且指定了目标等级，则直接分配至该指定等级）
        let fallback_default_group: String = sqlx::query_scalar(&state.db.format_query(
            "SELECT group_key FROM user_levels WHERE is_default = 1 LIMIT 1"
        ))
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_else(|| "default".to_string());
        let default_group: String = invite_assigned_level
            .as_ref()
            .map(|a| a.target_group.clone())
            .unwrap_or_else(|| fallback_default_group.clone());
        #[cfg(feature = "commercial_plugins")]
        let default_group = merchant_signup.as_ref().map_or(default_group, |(_, terms)| terms.user_group.clone());

        let referral_history = if let Some(ref inviter_id) = referred_by {
            let now = crate::time_system::utc_naive_string();
            let display_name = state.db.get_user_display_name(inviter_id).await;
            Some(format!("[{}] 通过 {} 邀请注册\n", now, display_name))
        } else {
            None
        };
        let user_type = resolve_registered_user_type_tx(
            &state.db,
            &mut tx,
            referred_by.as_deref(),
            request.team.as_deref(),
        )
        .await?;
        let register_source = crate::models::user::resolve_self_register_source(
            crate::models::user::RegisterAuthChannel::Email,
            user_type == crate::models::user::USER_TYPE_SELF_DEV,
        );

        sqlx::query(
            &state.db.format_query(r#"INSERT INTO users (id, uid, username, email, password_hash, role, balance, gift_balance, is_active, referred_by, register_ip, user_group, user_type, register_source, referral_history, timezone)
               VALUES (?, ?, ?, ?, ?, 'user', ?, ?, 1, ?, ?, ?, ?, ?, ?, ?)"#)
        )
        .bind(&user_id).bind(&uid).bind(&username).bind(email)
        .bind(&password_hash).bind(initial_balance).bind(gift_amount).bind(&referred_by).bind(&raw_ip)
        .bind(&default_group).bind(user_type).bind(register_source).bind(&referral_history).bind(&timezone)
        .execute(&mut *tx)
        .await?;

        #[cfg(feature = "commercial_plugins")]
        if merchant_id != 0 {
            sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = $2")
                .bind(merchant_id).bind(&user_id).execute(&mut *tx).await?;
        }

        apply_invite_assigned_level_tx(
            &state.db,
            &mut tx,
            &user_id,
            referred_by.as_deref(),
            &fallback_default_group,
            invite_assigned_level.as_ref(),
        )
        .await?;

        if gift_amount > 0.0 {
            let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
            sqlx::query(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'gift', ?, 'gift', ?)"))
                .bind(&user_id)
                .bind(gift_amount)
                .bind(&gift_remark)
                .bind(&gift_order_no)
                .execute(&mut *tx)
                .await?;
        }

        if inviter_reward > 0.0 {
            if let Some(ref inv_id) = referred_by {
                sqlx::query(&state.db.format_query("UPDATE users SET gift_balance = gift_balance + ? WHERE id = ?"))
                    .bind(inviter_reward)
                    .bind(inv_id)
                    .execute(&mut *tx)
                    .await?;

                let invite_order_no = crate::api::plugins::finance::generate_gift_order_no();
                sqlx::query(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'commission', '邀请成功奖励', 'gift', ?)"))
                    .bind(inv_id)
                    .bind(inviter_reward)
                    .bind(&invite_order_no)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        tx.commit().await?;

        // 团队邀请码：注册后自动加入团队
        if let Some(ref team_code) = request.team {
            if merchant_id == 0 && !team_code.trim().is_empty() {
                #[cfg(all(feature = "commercial_plugins", plugin_team_marketing))]
                let _ = crate::api::plugins::team_marketing::add_user_to_team_by_invite_code(&state, &user_id, team_code.trim()).await;
            }
        }

        let mut user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
            .bind(&user_id)
            .fetch_one(&state.db.pool)
            .await?;

        note_last_active_ip(&state, &user.id, &raw_ip);
        sanitize_user_for_client(&mut user);
        let token = auth::create_token(&user.id, &user.username, &user.role, &state.config.jwt_secret)?;

        Ok(Json(LoginResponse { token, user, admin_path: None }))
    }).await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

/// 手机号注册
pub async fn register_mobile(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<MobileRegisterRequest>,
) -> Response {
    let result = (async {
        let settings = get_all_settings(&state).await?;
        ensure_registration_allowed(&settings.site)?;
        if !settings.registration.enable_mobile_registration {
            return Err(AppError::Forbidden("手机号注册未开启".to_string()));
        }
        #[cfg(feature = "commercial_plugins")]
        crate::api::plugins::merchant_center::signup::preflight_signup_gate(&state.db.pool, &headers, addr, request.merchant_code.as_deref(), request.aff.as_deref()).await?;
        let timezone = new_user_timezone(request.timezone.as_deref());

        // IP 提取与黑名单校验
        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        check_ip_rate_limit(&state, &settings, &raw_ip).await?;

        let mobile = auth::contact::normalize_mobile(
            &request.mobile,
            settings.registration.allow_international_mobile,
        )?;
        auth::validate_password(&request.password)?;

        // 验证短信验证码
        verify_sms_code(&state, &mobile, &request.code, "register", false).await?;

        let mobile_limit = auth::contact::normalize_limit(settings.registration.max_accounts_per_mobile);
        let occ = auth::contact::mobile_occupancy(&state, &mobile, None, mobile_limit).await?;
        auth::contact::gate_shared_contact(occ, request.confirm_new_account, "手机号")?;

        let user_id = uuid::Uuid::new_v4().to_string();
        let uid = state.db.generate_unique_uid().await.map_err(AppError::from)?;
        let base_username = format!("m_{}", &mobile[mobile.len().saturating_sub(4)..]);
        // 确保用户名唯一
        let username = ensure_unique_username(&state, &base_username).await?;
        let password_hash = auth::hash_password(&request.password)?;
        let placeholder_email = format!("m_{}@tokensbyte.local", uid);

        let mut tx = state.db.pool.begin().await?;
        #[cfg(feature = "commercial_plugins")]
        crate::api::plugins::merchant_center::signup::lock_signup_domains(&mut tx).await?;
        auth::contact::assert_mobile_slot_tx(
            &mut tx,
            &state.db,
            &mobile,
            None,
            mobile_limit,
        )
        .await?;
        enforce_ip_rate_limit_tx(&mut tx, &state.db, &settings, &raw_ip).await?;
        #[cfg(feature = "commercial_plugins")]
        consume_registration_code_tx(&mut tx, &mobile, &request.code, false).await?;
        #[cfg(not(feature = "commercial_plugins"))]
        consume_sms_code_tx(&mut tx, &state.db, &mobile, &request.code, "register").await?;

        let mut referred_by: Option<String> = None;
        let mut self_invite_blocked = false;
        if let Some(ref aff_code) = request.aff {
            let aff_code = aff_code.trim();
            if !aff_code.is_empty() {
                let inviter_id: Option<String> =
                    sqlx::query_scalar(&state.db.format_query("SELECT id FROM users WHERE uid = ?"))
                        .bind(aff_code)
                        .fetch_optional(&mut *tx)
                        .await?;
                if let Some(inv_id) = inviter_id {
                    if is_same_contact_self_invite_tx(
                        &mut tx,
                        &state.db,
                        &inv_id,
                        None,
                        Some(&mobile),
                        None,
                        None,
                    )
                    .await?
                    {
                        self_invite_blocked = true;
                    } else {
                        referred_by = Some(inv_id);
                    }
                }
            }
        }

        #[cfg(feature = "commercial_plugins")]
        let merchant_signup = crate::api::plugins::merchant_center::signup::resolve_signup_terms(&mut tx, &headers, addr, request.merchant_code.as_deref(), referred_by.as_deref()).await?;
        #[cfg(feature = "commercial_plugins")]
        let merchant_id = merchant_signup.as_ref().map_or(0, |(id, _)| *id);
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_id: i64 = 0;
        let initial_balance = if merchant_id == 0 { state.config.default_user_quota } else { 0.0 };
        let mut gift_amount = 0.0;
        let mut inviter_reward = 0.0;
        let mut marketing_override = false;
        let mut gift_remark = "注册赠送".to_string();
        let mut invite_assigned_level: Option<InviteAssignedLevel> = None;

        if merchant_id == 0 {
        if let Some(ref inv_id) = referred_by {
            lock_key_tx(&mut tx, &state.db, &format!("invite:{inv_id}")).await?;
            let inviter_group: Option<String> = sqlx::query_scalar(&state.db.format_query("SELECT user_group FROM users WHERE id = ?"))
                .bind(inv_id)
                .fetch_optional(&mut *tx)
                .await?;

            if let Some(group) = inviter_group {
                use sqlx::Row;
                let level_row_opt = sqlx::query(&state.db.format_query("SELECT marketing_enabled, invite_reward_inviter, invite_reward_invitee, daily_invite_limit, invite_target_group_key, invite_target_duration_mode, invite_target_duration_days, invite_target_duration_hours FROM user_levels WHERE group_key = ?"))
                    .bind(&group)
                    .fetch_optional(&mut *tx)
                    .await?;

                if let Some(row) = level_row_opt {
                    let enabled: i64 = row.try_get::<i64, _>("marketing_enabled")
                        .unwrap_or_else(|_| row.try_get::<i64, _>("marketing_enabled").unwrap_or(0));

                    if enabled == 1 {
                        marketing_override = true;
                        invite_assigned_level = extract_invite_assigned_level_tx(&state.db, &mut tx, &row).await?;

                        let invitee_rew: f64 = row.try_get::<f64, _>("invite_reward_invitee").unwrap_or(0.0);
                        let inviter_rew: f64 = row.try_get::<f64, _>("invite_reward_inviter").unwrap_or(0.0);
                        let limit: i64 = row.try_get::<i64, _>("daily_invite_limit")
                            .unwrap_or_else(|_| row.try_get::<i64, _>("daily_invite_limit").unwrap_or(10));

                        gift_amount = invitee_rew;
                        gift_remark = "走专属链接注册特权赠送".to_string();

                        let mut can_reward = true;
                        if limit > 0 {
                            let (day_start, day_end) = today_bounds_db_ts(site_timedisplay(&settings));
                            let today_count: i64 = sqlx::query_scalar(&state.db.format_query(
                                "SELECT COUNT(*) FROM users WHERE referred_by = ? AND created_at >= ?::timestamptz AND created_at < ?::timestamptz"
                            ))
                            .bind(inv_id)
                            .bind(&day_start)
                            .bind(&day_end)
                            .fetch_one(&mut *tx)
                            .await?;

                            if today_count >= limit {
                                can_reward = false;
                                gift_amount = 0.0;
                            }
                        }

                        if can_reward {
                            inviter_reward = inviter_rew;
                        }
                    }
                }
            }
        }

        if marketing_override && (gift_amount > 0.0 || inviter_reward > 0.0) {
            if has_ip_claimed_registration_gift_tx(&mut tx, &state.db, &settings.marketing, &raw_ip)
                .await?
            {
                gift_amount = 0.0;
                inviter_reward = 0.0;
            }
        } else if !marketing_override
            && !self_invite_blocked
            && settings.marketing.enable_registration_gift
        {
            gift_amount =
                resolve_registration_gift_tx(&mut tx, &state.db, &settings.marketing, &raw_ip)
                    .await?;
        }
        }
        #[cfg(feature = "commercial_plugins")]
        if let Some((_, terms)) = merchant_signup.as_ref() {
            gift_amount = terms.gift_amount;
            gift_remark = "商户注册赠送".to_string();
        }

        let reward_kind = if marketing_override {
            "invite"
        } else {
            "registration"
        };
        let first_claim = try_claim_identity_gift_tx(
            &mut tx,
            &state.db,
            "mobile",
            &mobile,
            &user_id,
            reward_kind,
        )
        .await?;
        if !first_claim || self_invite_blocked {
            gift_amount = 0.0;
            inviter_reward = 0.0;
        }

        // 查询默认注册等级（若邀请人开启专属推广且指定了目标等级，则直接分配至该指定等级）
        let fallback_default_group: String = sqlx::query_scalar(&state.db.format_query(
            "SELECT group_key FROM user_levels WHERE is_default = 1 LIMIT 1"
        ))
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_else(|| "default".to_string());
        let default_group: String = invite_assigned_level
            .as_ref()
            .map(|a| a.target_group.clone())
            .unwrap_or_else(|| fallback_default_group.clone());
        #[cfg(feature = "commercial_plugins")]
        let default_group = merchant_signup.as_ref().map_or(default_group, |(_, terms)| terms.user_group.clone());

        let referral_history = if let Some(ref inviter_id) = referred_by {
            let now = crate::time_system::utc_naive_string();
            let display_name = state.db.get_user_display_name(inviter_id).await;
            Some(format!("[{}] 通过 {} 邀请注册\n", now, display_name))
        } else {
            None
        };
        let user_type = resolve_registered_user_type_tx(
            &state.db,
            &mut tx,
            referred_by.as_deref(),
            request.team.as_deref(),
        )
        .await?;
        let register_source = crate::models::user::resolve_self_register_source(
            crate::models::user::RegisterAuthChannel::Mobile,
            user_type == crate::models::user::USER_TYPE_SELF_DEV,
        );

        sqlx::query(
            &state.db.format_query(r#"INSERT INTO users (id, uid, username, email, mobile, password_hash, role, balance, gift_balance, is_active, referred_by, register_ip, user_group, user_type, register_source, referral_history, timezone)
               VALUES (?, ?, ?, ?, ?, ?, 'user', ?, ?, 1, ?, ?, ?, ?, ?, ?, ?)"#)
        )
        .bind(&user_id).bind(&uid).bind(&username).bind(&placeholder_email)
        .bind(&mobile).bind(&password_hash).bind(initial_balance).bind(gift_amount)
        .bind(&referred_by).bind(&raw_ip)
        .bind(&default_group).bind(user_type).bind(register_source).bind(&referral_history).bind(&timezone)
        .execute(&mut *tx).await?;

        #[cfg(feature = "commercial_plugins")]
        if merchant_id != 0 {
            sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = $2")
                .bind(merchant_id).bind(&user_id).execute(&mut *tx).await?;
        }

        apply_invite_assigned_level_tx(
            &state.db,
            &mut tx,
            &user_id,
            referred_by.as_deref(),
            &fallback_default_group,
            invite_assigned_level.as_ref(),
        )
        .await?;

        if gift_amount > 0.0 {
            let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
            sqlx::query(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'gift', ?, 'gift', ?)"))
                .bind(&user_id).bind(gift_amount).bind(&gift_remark).bind(&gift_order_no)
                .execute(&mut *tx).await?;
        }

        if inviter_reward > 0.0 {
            if let Some(ref inv_id) = referred_by {
                sqlx::query(&state.db.format_query("UPDATE users SET gift_balance = gift_balance + ? WHERE id = ?"))
                    .bind(inviter_reward)
                    .bind(inv_id)
                    .execute(&mut *tx)
                    .await?;

                let invite_order_no = crate::api::plugins::finance::generate_gift_order_no();
                sqlx::query(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'commission', '邀请成功奖励', 'gift', ?)"))
                    .bind(inv_id)
                    .bind(inviter_reward)
                    .bind(&invite_order_no)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        tx.commit().await?;

        // 团队邀请码：注册后自动加入团队
        if let Some(ref team_code) = request.team {
            if merchant_id == 0 && !team_code.trim().is_empty() {
                #[cfg(all(feature = "commercial_plugins", plugin_team_marketing))]
                let _ = crate::api::plugins::team_marketing::add_user_to_team_by_invite_code(&state, &user_id, team_code.trim()).await;
            }
        }

        let mut user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
            .bind(&user_id).fetch_one(&state.db.pool).await?;

        note_last_active_ip(&state, &user.id, &raw_ip);
        sanitize_user_for_client(&mut user);
        let token = auth::create_token(&user.id, &user.username, &user.role, &state.config.jwt_secret)?;
        Ok(Json(LoginResponse { token, user, admin_path: None }))
    }).await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordRecoveryChannel {
    Email,
    Mobile,
    Totp,
}

/// 校验找回密码请求通道与站点细粒度开关（未开启的功能一律 403 关闭接口服务）
pub(crate) fn resolve_reset_password_channel(
    request: &ResetPasswordRequest,
    recovery: EffectivePasswordRecovery,
) -> AppResult<PasswordRecoveryChannel> {
    if !recovery.any_enabled() {
        return Err(AppError::Forbidden("找回密码功能未开启".to_string()));
    }

    let has_email = request
        .email
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_mobile = request
        .mobile
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_account = request
        .account
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    let channel = match request
        .method
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some("email") => {
            if !has_email || has_mobile || has_account {
                return Err(AppError::BadRequest(
                    "邮箱找回密码仅需提供邮箱地址".to_string(),
                ));
            }
            PasswordRecoveryChannel::Email
        }
        Some("mobile") => {
            if !has_mobile || has_email || has_account {
                return Err(AppError::BadRequest(
                    "手机号找回密码仅需提供手机号".to_string(),
                ));
            }
            PasswordRecoveryChannel::Mobile
        }
        Some("totp") => {
            if !has_account || has_email || has_mobile {
                return Err(AppError::BadRequest(
                    "两步验证找回密码仅需提供账号标识".to_string(),
                ));
            }
            PasswordRecoveryChannel::Totp
        }
        Some(_) => {
            return Err(AppError::BadRequest("不支持的找回密码方式".to_string()));
        }
        None => {
            let count = (has_email as u8) + (has_mobile as u8) + (has_account as u8);
            if count == 0 {
                return Err(AppError::BadRequest(
                    "请提供找回密码所需的账号、邮箱或手机号".to_string(),
                ));
            }
            if count > 1 {
                return Err(AppError::BadRequest(
                    "单次重置密码仅支持指定一种找回方式".to_string(),
                ));
            }
            if has_email {
                PasswordRecoveryChannel::Email
            } else if has_mobile {
                PasswordRecoveryChannel::Mobile
            } else {
                PasswordRecoveryChannel::Totp
            }
        }
    };

    match channel {
        PasswordRecoveryChannel::Email if !recovery.email => {
            Err(AppError::Forbidden("邮箱找回密码未开启".to_string()))
        }
        PasswordRecoveryChannel::Mobile if !recovery.mobile => {
            Err(AppError::Forbidden("手机号找回密码未开启".to_string()))
        }
        PasswordRecoveryChannel::Totp if !recovery.totp => Err(AppError::Forbidden(
            "两步验证 (2FA) 找回密码未开启".to_string(),
        )),
        _ => Ok(channel),
    }
}

pub(crate) fn looks_like_mobile_identifier(raw: &str) -> bool {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '(' | ')'))
        .collect();
    if let Some(digits) = cleaned.strip_prefix('+') {
        (8..=15).contains(&digits.len())
            && !digits.starts_with('0')
            && digits.bytes().all(|b| b.is_ascii_digit())
    } else {
        (11..=15).contains(&cleaned.len()) && cleaned.bytes().all(|b| b.is_ascii_digit())
    }
}

/// 按账号标识（优先用户名/UID，未命中再回退真实邮箱/手机号）查询非管理员候选账号，供 2FA 找回密码使用
async fn find_totp_recovery_users(state: &Arc<AppState>, account: &str) -> AppResult<Vec<User>> {
    let mut users: Vec<User> = Vec::new();
    let by_name_or_uid: Vec<User> = if account.contains('@') {
        sqlx::query_as(&state.db.format_query(
            "SELECT * FROM users WHERE (username = ? OR LOWER(username) = LOWER(?) OR uid = ?) AND role != 'admin'",
        ))
        .bind(account)
        .bind(account)
        .bind(account)
        .fetch_all(&state.db.pool)
        .await?
    } else {
        sqlx::query_as(&state.db.format_query(
            "SELECT * FROM users WHERE (username = ? OR uid = ?) AND role != 'admin'",
        ))
        .bind(account)
        .bind(account)
        .fetch_all(&state.db.pool)
        .await?
    };
    for u in by_name_or_uid {
        push_unique_user(&mut users, u);
    }
    if !users.is_empty() {
        return Ok(users);
    }

    if account.contains('@') {
        let email_norm = auth::contact::canonical_email(account);
        if !is_placeholder_email(&email_norm) {
            let by_email: Vec<User> = sqlx::query_as(&state.db.format_query(
                "SELECT * FROM users WHERE LOWER(email) = LOWER(?) AND LOWER(email) NOT LIKE ? AND role != 'admin' ORDER BY created_at ASC, uid ASC",
            ))
            .bind(&email_norm)
            .bind("%@tokensbyte.local")
            .fetch_all(&state.db.pool)
            .await?;
            for u in by_email {
                push_unique_user(&mut users, u);
            }
        }
    } else if looks_like_mobile_identifier(account) {
        let mobile_norm = auth::contact::canonical_mobile_lenient(account);
        if !mobile_norm.is_empty() {
            let by_mobile: Vec<User> = sqlx::query_as(&state.db.format_query(
                "SELECT * FROM users WHERE mobile = ? AND COALESCE(mobile, '') != '' AND role != 'admin' ORDER BY created_at ASC, uid ASC",
            ))
            .bind(&mobile_norm)
            .fetch_all(&state.db.pool)
            .await?;
            for u in by_mobile {
                push_unique_user(&mut users, u);
            }
        }
    }

    Ok(users)
}

pub async fn reset_password(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(request): Json<ResetPasswordRequest>,
) -> Response {
    let result = (async {
        let settings = get_all_settings(&state).await?;
        ensure_password_recovery_allowed(&settings.site)?;
        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        if !state.rate_limiter.check_login_ip(&raw_ip, 30) {
            return Err(AppError::Forbidden(
                "请求过于频繁，请稍后再试".to_string(),
            ));
        }

        let recovery = settings
            .login
            .effective_password_recovery(settings.registration.enable_password_recovery);
        let channel = resolve_reset_password_channel(&request, recovery)?;

        auth::validate_password(&request.new_password)?;

        let password_hash = auth::hash_password(&request.new_password)?;
        let selected_uid = request
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        // 先验码（不消耗）再判断 UID 归属，避免无码探测某邮箱/手机绑定了哪些 UID
        let result = match channel {
            PasswordRecoveryChannel::Email => {
                let raw_email = request.email.as_deref().unwrap_or_default();
                let email_norm = auth::contact::canonical_email(raw_email);
                let email = email_norm.as_str();
                if email.is_empty() || is_placeholder_email(email) {
                    return Err(AppError::BadRequest(
                        "该邮箱未绑定账号，无法找回密码".to_string(),
                    ));
                }
                let candidates = auth::contact::list_email_candidates(&state, email).await?;
                if candidates.is_empty() {
                    return Err(AppError::BadRequest(
                        "该邮箱未绑定账号，无法找回密码".to_string(),
                    ));
                }
                verify_email_code(&state, email, &request.code, "reset_password", false).await?;
                let target_uid = match (selected_uid, candidates.len()) {
                    (Some(uid), _) => {
                        if candidates.iter().any(|c| c.uid == uid) {
                            uid.to_string()
                        } else {
                            return Err(AppError::BadRequest(
                                "所选账号与该邮箱不匹配".to_string(),
                            ));
                        }
                    }
                    (None, 1) => candidates[0].uid.clone(),
                    (None, _) => {
                        return Err(auth::contact::account_select_error(candidates, "邮箱"));
                    }
                };
                verify_email_code(&state, email, &request.code, "reset_password", true).await?;
                sqlx::query_as::<_, (String, String, String, String, Option<String>)>(
                    &state.db.format_query(
                        "UPDATE users SET password_hash = ?, password_changed_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE uid = ? AND LOWER(email) = LOWER(?) AND role != 'admin' RETURNING id, uid, username, email, mobile",
                    ),
                )
                .bind(&password_hash)
                .bind(&target_uid)
                .bind(email)
                .fetch_optional(&state.db.pool)
                .await?
            }
            PasswordRecoveryChannel::Mobile => {
                let raw_mobile = request.mobile.as_deref().unwrap_or_default();
                if raw_mobile.trim().is_empty() {
                    return Err(AppError::BadRequest(
                        "该手机号未绑定账号，无法找回密码".to_string(),
                    ));
                }
                let mobile = auth::contact::normalize_mobile(
                    raw_mobile,
                    settings.registration.allow_international_mobile,
                )?;
                let mobile = mobile.as_str();
                let candidates = auth::contact::list_mobile_candidates(&state, mobile).await?;
                if candidates.is_empty() {
                    return Err(AppError::BadRequest(
                        "该手机号未绑定账号，无法找回密码".to_string(),
                    ));
                }
                verify_sms_code(&state, mobile, &request.code, "reset_password", false).await?;
                let target_uid = match (selected_uid, candidates.len()) {
                    (Some(uid), _) => {
                        if candidates.iter().any(|c| c.uid == uid) {
                            uid.to_string()
                        } else {
                            return Err(AppError::BadRequest(
                                "所选账号与该手机号不匹配".to_string(),
                            ));
                        }
                    }
                    (None, 1) => candidates[0].uid.clone(),
                    (None, _) => {
                        return Err(auth::contact::account_select_error(candidates, "手机号"));
                    }
                };
                verify_sms_code(&state, mobile, &request.code, "reset_password", true).await?;
                sqlx::query_as::<_, (String, String, String, String, Option<String>)>(
                    &state.db.format_query(
                        "UPDATE users SET password_hash = ?, password_changed_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE uid = ? AND mobile = ? AND role != 'admin' RETURNING id, uid, username, email, mobile",
                    ),
                )
                .bind(&password_hash)
                .bind(&target_uid)
                .bind(mobile)
                .fetch_optional(&state.db.pool)
                .await?
            }
            PasswordRecoveryChannel::Totp => {
                let account = request.account.as_deref().unwrap_or_default().trim();
                let code = request.code.trim();
                if code.is_empty() {
                    return Err(AppError::BadRequest(
                        "请输入 6 位动态验证码或备用恢复代码".to_string(),
                    ));
                }

                let ip_lock_key = format!("reset_totp_ip:{raw_ip}");
                let acc_lock_key = format!("reset_totp_acc:{}", account.to_ascii_lowercase());
                state
                    .rate_limiter
                    .check_login_lock(&ip_lock_key)
                    .map_err(AppError::Forbidden)?;
                state
                    .rate_limiter
                    .check_account_lock(&acc_lock_key)
                    .map_err(AppError::Forbidden)?;

                let users = find_totp_recovery_users(&state, account).await?;
                if users.len() > 1 {
                    // 严禁在无码阶段泄露该邮箱/手机号绑定的候选 UID 列表，引导直接输入验证器上的用户名或 UID
                    return Err(AppError::BadRequest(
                        "该邮箱或手机号绑定了多个账号，请输入身份验证器中显示的用户名或 UID 找回密码"
                            .to_string(),
                    ));
                }

                const GENERIC_TOTP_RECOVERY_ERR: &str =
                    "账号未启用两步验证或动态验证码/恢复代码错误，请核对后重试";
                let Some(user) = users.into_iter().next() else {
                    state.rate_limiter.record_account_failure(&acc_lock_key);
                    let msg = state
                        .rate_limiter
                        .record_login_failure(&ip_lock_key, GENERIC_TOTP_RECOVERY_ERR);
                    return Err(AppError::BadRequest(msg));
                };

                // 仅允许活跃普通用户且已绑定并启用 2FA (totp_enabled == 1；暂停态 2 不可用) 自助找回
                if user.is_active == 0 || user.totp_enabled != 1 {
                    state.rate_limiter.record_account_failure(&acc_lock_key);
                    let msg = state
                        .rate_limiter
                        .record_login_failure(&ip_lock_key, GENERIC_TOTP_RECOVERY_ERR);
                    return Err(AppError::BadRequest(msg));
                }

                let totp_lock_key = format!("totp_act:{}", user.id);
                let uid_lock_key = format!("reset_totp_uid:{}", user.uid);
                state
                    .rate_limiter
                    .check_login_lock(&totp_lock_key)
                    .map_err(AppError::TooManyRequests)?;
                state
                    .rate_limiter
                    .check_account_lock(&uid_lock_key)
                    .map_err(AppError::Forbidden)?;

                if !verify_user_totp_or_backup_code(&state, &user, code).await? {
                    let _ = state
                        .rate_limiter
                        .record_login_failure(&totp_lock_key, GENERIC_TOTP_RECOVERY_ERR);
                    state.rate_limiter.record_account_failure(&acc_lock_key);
                    state.rate_limiter.record_account_failure(&uid_lock_key);
                    let msg = state
                        .rate_limiter
                        .record_login_failure(&ip_lock_key, GENERIC_TOTP_RECOVERY_ERR);
                    return Err(AppError::BadRequest(msg));
                }

                state.rate_limiter.clear_login_failures(&totp_lock_key);
                state.rate_limiter.clear_login_failures(&ip_lock_key);
                state.rate_limiter.clear_account_failures(&acc_lock_key);
                state.rate_limiter.clear_account_failures(&uid_lock_key);

                sqlx::query_as::<_, (String, String, String, String, Option<String>)>(
                    &state.db.format_query(
                        "UPDATE users SET password_hash = ?, password_changed_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND role != 'admin' AND is_active != 0 AND totp_enabled = 1 RETURNING id, uid, username, email, mobile",
                    ),
                )
                .bind(&password_hash)
                .bind(&user.id)
                .fetch_optional(&state.db.pool)
                .await?
            }
        };

        let Some((reset_user_id, reset_uid, reset_username, reset_email, reset_mobile)) = result
        else {
            return Err(AppError::NotFound("User not found".to_string()));
        };
        auth::totp::revoke_totp_sudo_session(&reset_user_id);
        clear_user_login_lockouts(
            &state,
            &reset_uid,
            &reset_username,
            Some(&reset_email),
            reset_mobile.as_deref(),
            None,
            Some(&raw_ip),
        );

        Ok(Json(serde_json::json!({ "success": true })))
    }).await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

// ======================== OAuth 回调 ========================

#[derive(Debug, serde::Deserialize)]
pub struct OAuthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// 从 Cookie 头解析指定 key（与前端 inviteTracking 双存储中的 cookie 对应）
fn parse_cookie_value(cookie_header: &str, key: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix(key) {
            if let Some(val) = rest.strip_prefix('=') {
                let decoded = urlencoding_decode(val);
                if !decoded.is_empty() {
                    return Some(decoded);
                }
            }
        }
    }
    None
}

fn urlencoding_decode(s: &str) -> String {
    // 轻量 percent-decode，避免为单场景引入依赖
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Ok(h), Ok(l)) = (
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 2]).unwrap_or(""), 16),
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 2..i + 3]).unwrap_or(""), 16),
            ) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 前端 3 天邀请 cookie 名（与 frontend/src/utils/inviteTracking.ts 一致）
const COOKIE_AFF: &str = "tokensbyte_affiliate_code";
const COOKIE_TEAM: &str = "tokensbyte_team_invite";
const COOKIE_MERCHANT: &str = "tokensbyte_merchant_code";
/// OAuth 浏览器会话防伪 Nonce Cookie（防跨会话 Login CSRF 与预签发 state 注入）
const COOKIE_OAUTH_NONCE: &str = "tokensbyte_oauth_nonce";

static OAUTH_STATE_BROWSER_NONCES: std::sync::LazyLock<
    dashmap::DashMap<String, (String, std::time::Instant)>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

pub(crate) fn extract_oauth_browser_nonce(headers: &axum::http::HeaderMap) -> Option<String> {
    let cookie = headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    parse_cookie_value(cookie, COOKIE_OAUTH_NONCE).filter(|v| {
        v.len() >= 16 && v.len() <= 64 && v.chars().all(|c| c.is_ascii_hexdigit())
    })
}

pub(crate) fn ensure_oauth_browser_nonce(headers: &axum::http::HeaderMap) -> (String, String) {
    let nonce = extract_oauth_browser_nonce(headers)
        .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
    let is_https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
        || headers
            .get(axum::http::header::ORIGIN)
            .or_else(|| headers.get(axum::http::header::REFERER))
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| s.trim().starts_with("https://"));
    let secure_attr = if is_https { "; Secure" } else { "" };
    let set_cookie = format!(
        "{COOKIE_OAUTH_NONCE}={nonce}; Path=/; HttpOnly; SameSite=Lax{secure_attr}; Max-Age={OAUTH_STATE_TTL_SECS}"
    );
    (nonce, set_cookie)
}

pub(crate) fn attach_oauth_nonce_cookie(mut resp: Response, set_cookie: &str) -> Response {
    if let Ok(val) = axum::http::HeaderValue::from_str(set_cookie) {
        resp.headers_mut()
            .append(axum::http::header::SET_COOKIE, val);
    }
    resp
}

pub(crate) fn bind_state_browser_nonce(state: &str, browser_nonce: &str) {
    let now = std::time::Instant::now();
    let expires = now + std::time::Duration::from_secs((OAUTH_STATE_TTL_SECS + 60) as u64);
    if OAUTH_STATE_BROWSER_NONCES.len() > 2048 {
        OAUTH_STATE_BROWSER_NONCES.retain(|_, (_, exp)| *exp > now);
    }
    OAUTH_STATE_BROWSER_NONCES.insert(state.to_string(), (browser_nonce.to_string(), expires));
}

pub(crate) fn verify_callback_browser_nonce(
    headers: &axum::http::HeaderMap,
    state: &str,
    req_base: &str,
    return_origin: Option<&str>,
) -> AppResult<Option<String>> {
    let Some((_, (expected_nonce, exp))) = OAUTH_STATE_BROWSER_NONCES.remove(state) else {
        return Err(AppError::BadRequest("OAuth 会话已失效，请重新发起授权".to_string()));
    };
    if std::time::Instant::now() > exp {
        return Err(AppError::BadRequest(
            "OAuth state 已过期，请重新发起授权".to_string(),
        ));
    }
    let same_host = match return_origin.filter(|s| !s.is_empty()) {
        Some(orig) => origin_host(orig) == origin_host(req_base),
        None => true,
    };
    if same_host {
        let cookie_nonce = extract_oauth_browser_nonce(headers);
        let is_iframe_callback = headers
            .get("sec-fetch-dest")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("iframe"));
        if !(is_iframe_callback && cookie_nonce.is_none())
            && cookie_nonce.as_deref() != Some(expected_nonce.as_str())
        {
            tracing::warn!(
                "[OAuth] 回调阶段阻断跨会话 CSRF 请求: req_base={}, cookie_present={}",
                req_base,
                cookie_nonce.is_some()
            );
            return Err(AppError::BadRequest(
                "OAuth 会话校验失败，请重新发起授权".to_string(),
            ));
        }
    }
    Ok(Some(expected_nonce))
}

/// 微信 OAuth 回调统一出口：当处于 WxLogin 内嵌二维码 iframe（self_redirect=true）时通过 postMessage
/// 通知父窗口在同源上下文跳转，彻底避免跨域名无用户手势顶层重定向被浏览器拦截；顶层直接打开时回退 location.replace。
/// 同步按已校验受信的回跳源下发 `Content-Security-Policy: frame-ancestors`，仅放行本站与本次受信源嵌入。
pub(crate) fn wechat_oauth_callback_response(redirect_url: &str) -> Response {
    let safe_url = serde_json::to_string(redirect_url)
        .unwrap_or_else(|_| "\"/login\"".to_string())
        .replace("</", "<\\/");
    let origin = (redirect_url.starts_with("http://") || redirect_url.starts_with("https://"))
        .then(|| normalize_origin(redirect_url))
        .filter(|o| !o.is_empty());
    let csp = match origin {
        Some(o) => format!("frame-ancestors 'self' {o}"),
        None => "frame-ancestors 'self'".to_string(),
    };
    (
        [(axum::http::header::CONTENT_SECURITY_POLICY, csp)],
        axum::response::Html(format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"></head><body style=\"margin:0;background:transparent\"><script>(function(){{var u={safe_url};try{{if(window.parent&&window.parent!==window){{window.parent.postMessage({{type:\"tokensbyte:wechat-oauth\",url:u}},new URL(u,location.origin).origin);return;}}}}catch(e){{}}location.replace(u);}})();</script></body></html>"
        )),
    )
        .into_response()
}

/// 构造 OAuth 浏览器跳转/回调失败时的前端回跳地址（仅拼接已校验受信的 origin，避免开放重定向与裸 JSON 报错页）
pub(crate) fn oauth_error_redirect_url(
    verified_origin: Option<&str>,
    is_register: bool,
    provider_type: Option<&str>,
    err: &AppError,
) -> String {
    let msg = match err {
        AppError::AuthFailed(_)
        | AppError::Forbidden(_)
        | AppError::PaymentRequired(_)
        | AppError::NotFound(_)
        | AppError::BadRequest(_)
        | AppError::Conflict(_)
        | AppError::TooManyRequests(_) => err.message(),
        AppError::ConflictDetails(m, _, _) => m.clone(),
        other => {
            tracing::warn!("[OAuth] 授权流程异常: {}", other);
            "授权服务异常，请稍后重试".to_string()
        }
    };
    let path = if is_register { "/register" } else { "/login" };
    let base = verified_origin
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .map(|o| o.trim_end_matches('/'))
        .unwrap_or("");
    let encoded = urlencoding::encode(&msg);
    match provider_type {
        Some(t) if !t.is_empty() => format!("{base}{path}?oauth_error={encoded}&type={t}"),
        _ => format!("{base}{path}?oauth_error={encoded}"),
    }
}

fn invite_codes_from_headers(headers: &axum::http::HeaderMap) -> (Option<String>, Option<String>) {
    let cookie = headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let aff = parse_cookie_value(cookie, COOKIE_AFF);
    let team = parse_cookie_value(cookie, COOKIE_TEAM);
    (aff, team)
}

fn pick_nonempty_param(
    params: &std::collections::HashMap<String, String>,
    key: &str,
) -> Option<String> {
    params
        .get(key)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// query 优先，其次 cookie（用于发起 OAuth 时写入 state）
fn invite_from_query_or_cookie(
    headers: &axum::http::HeaderMap,
    params: &std::collections::HashMap<String, String>,
) -> (Option<String>, Option<String>) {
    let (c_aff, c_team) = invite_codes_from_headers(headers);
    (
        pick_nonempty_param(params, "aff").or(c_aff),
        pick_nonempty_param(params, "team").or(c_team),
    )
}

fn merchant_from_query_or_cookie(headers: &axum::http::HeaderMap, params: &std::collections::HashMap<String, String>) -> Option<String> {
    let cookie = headers.get(axum::http::header::COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("");
    pick_nonempty_param(params, "mc").or_else(|| parse_cookie_value(cookie, COOKIE_MERCHANT))
        .filter(|value| value.len() <= 128 && value.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'))
}

/// 邀请与中继载荷：hex(aff + '\n' + team + '\n' + timezone + '\n' + origin [+ '\n' + intent])，全空时为 "-"（避免 `_` 破坏 state 分段）
fn encode_invite_payload_with_intent(
    aff: Option<&str>,
    team: Option<&str>,
    timezone: Option<&str>,
    origin: Option<&str>,
    intent: Option<&str>,
    merchant: Option<&str>,
) -> String {
    let a = aff.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("");
    let t = team.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("");
    let z = timezone
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    let o = origin
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_origin)
        .unwrap_or_default();
    let i = intent
        .map(str::trim)
        .filter(|s| matches!(*s, "register" | "merchant_register"))
        .unwrap_or("");
    let m = merchant.filter(|value| value.len() <= 128 && value.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')).unwrap_or("");
    if a.is_empty() && t.is_empty() && z.is_empty() && o.is_empty() && i.is_empty() && m.is_empty() {
        return "-".to_string();
    }
    if !m.is_empty() {
        hex::encode(format!("{a}\n{t}\n{z}\n{o}\n{i}\n{m}"))
    } else if i.is_empty() {
        hex::encode(format!("{a}\n{t}\n{z}\n{o}"))
    } else {
        hex::encode(format!("{a}\n{t}\n{z}\n{o}\n{i}"))
    }
}

fn decode_invite_payload_with_intent(
    raw: &str,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    if raw.is_empty() || raw == "-" {
        return (None, None, None, None, None, None);
    }
    let Ok(bytes) = hex::decode(raw) else {
        return (None, None, None, None, None, None);
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return (None, None, None, None, None, None);
    };
    let mut parts = text.splitn(6, '\n');
    let a = parts.next().unwrap_or("").trim();
    let t = parts.next().unwrap_or("").trim();
    let z = parts.next().unwrap_or("").trim();
    let o = parts.next().unwrap_or("").trim();
    let i = parts.next().unwrap_or("").trim();
    let m = parts.next().unwrap_or("").trim();
    let opt = |s: &str| (!s.is_empty()).then(|| s.to_string());
    (opt(a), opt(t), opt(z), opt(o), opt(i), opt(m))
}

#[derive(Clone, Debug)]
struct InviteAssignedLevel {
    target_group: String,
    duration_mode: String,
    duration_days: i64,
    duration_hours: i64,
}

async fn extract_invite_assigned_level_tx(
    db: &crate::db::Database,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &sqlx::postgres::PgRow,
) -> AppResult<Option<InviteAssignedLevel>> {
    use sqlx::Row;
    let raw_target_group: String = row
        .try_get::<String, _>("invite_target_group_key")
        .unwrap_or_default();
    let target_group_trimmed = raw_target_group.trim();
    if target_group_trimmed.is_empty() {
        return Ok(None);
    }
    let target_exists: bool = sqlx::query_scalar(
        &db.format_query("SELECT EXISTS(SELECT 1 FROM user_levels WHERE group_key = ?)"),
    )
    .bind(target_group_trimmed)
    .fetch_one(&mut **tx)
    .await?;
    if !target_exists {
        return Ok(None);
    }
    let duration_mode: String = row
        .try_get::<String, _>("invite_target_duration_mode")
        .unwrap_or_else(|_| "permanent".to_string());
    let duration_days: i64 = row
        .try_get::<i64, _>("invite_target_duration_days")
        .unwrap_or(0)
        .max(0);
    let duration_hours: i64 = row
        .try_get::<i64, _>("invite_target_duration_hours")
        .unwrap_or(0)
        .max(0);
    Ok(Some(InviteAssignedLevel {
        target_group: target_group_trimmed.to_string(),
        duration_mode,
        duration_days,
        duration_hours,
    }))
}

async fn apply_invite_assigned_level_tx(
    db: &crate::db::Database,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    inviter_id: Option<&str>,
    fallback_default_group: &str,
    assigned: Option<&InviteAssignedLevel>,
) -> AppResult<()> {
    let Some(assigned) = assigned else {
        return Ok(());
    };
    let mode = assigned.duration_mode.trim();
    let (expires_at, remark) = match mode {
        "days" if assigned.duration_days > 0 => (
            Some(chrono::Utc::now() + chrono::Duration::days(assigned.duration_days)),
            format!(
                "通过邀请链接注册，自动分配专属等级（有效期 {} 天）",
                assigned.duration_days
            ),
        ),
        "hours" if assigned.duration_hours > 0 => (
            Some(chrono::Utc::now() + chrono::Duration::hours(assigned.duration_hours)),
            format!(
                "通过邀请链接注册，自动分配专属等级（有效期 {} 小时）",
                assigned.duration_hours
            ),
        ),
        _ => (
            None,
            "通过邀请链接注册，自动分配专属等级（永久有效）".to_string(),
        ),
    };

    if let Some(exp) = expires_at {
        sqlx::query(&db.format_query(
            "UPDATE users SET invite_level_target_group = ?, invite_level_expires_at = ?, invite_level_reverted = 0 WHERE id = ?",
        ))
        .bind(&assigned.target_group)
        .bind(exp)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    }

    let _ = crate::api::users::record_user_level_log_tx(
        db,
        tx,
        user_id,
        fallback_default_group,
        &assigned.target_group,
        "系统自动",
        inviter_id.unwrap_or(""),
        "marketing",
        &remark,
    )
    .await;

    Ok(())
}

/// 注册时判定客户类型：通过有效邀请链接（专属/主题推广推荐人或推广团队邀请码）注册为 `self_dev`（自拓），直接注册为 `official`（官网）
async fn resolve_registered_user_type_tx(
    db: &crate::db::Database,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    referred_by: Option<&str>,
    team_invite_code: Option<&str>,
) -> AppResult<&'static str> {
    if referred_by.is_some_and(|s| !s.trim().is_empty()) {
        return Ok(crate::models::user::USER_TYPE_SELF_DEV);
    }
    if let Some(code) = team_invite_code.map(str::trim).filter(|s| !s.is_empty()) {
        let valid_team: bool = sqlx::query_scalar(
            &db.format_query("SELECT EXISTS(SELECT 1 FROM marketing_teams WHERE invite_code = ?)"),
        )
        .bind(code)
        .fetch_one(&mut **tx)
        .await?;
        if valid_team {
            return Ok(crate::models::user::USER_TYPE_SELF_DEV);
        }
    }
    Ok(crate::models::user::USER_TYPE_OFFICIAL)
}

struct OAuthInviteResolution {
    referred_by: Option<String>,
    user_type: &'static str,
    gift_amount: f64,
    gift_remark: String,
    inviter_reward: f64,
    marketing_override: bool,
    self_invite_blocked: bool,
    referral_history: Option<String>,
    team: Option<String>,
    assigned_level: Option<InviteAssignedLevel>,
}

#[cfg(feature = "commercial_plugins")]
async fn merchant_oauth_invite(state: &Arc<AppState>, referred_by: Option<String>, gift_amount: f64, self_invite_blocked: bool, tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> AppResult<OAuthInviteResolution> {
    let referral_history = if let Some(ref inviter_id) = referred_by {
        let now = crate::time_system::utc_naive_string();
        let display_name = state.db.get_user_display_name(inviter_id).await;
        Some(format!("[{}] 通过 {} 邀请注册\n", now, display_name))
    } else { None };
    let user_type = resolve_registered_user_type_tx(&state.db, tx, referred_by.as_deref(), None).await?;
    Ok(OAuthInviteResolution { referred_by, user_type, gift_amount, gift_remark: "商户注册赠送".into(), inviter_reward: 0.0, marketing_override: false, self_invite_blocked, referral_history, team: None, assigned_level: None })
}

/// OAuth 自动注册时解析邀请来源：state 优先，cookie 兜底。
async fn resolve_oauth_invite_source(
    db: &crate::db::Database,
    headers: &axum::http::HeaderMap,
    state_aff: Option<String>,
    state_team: Option<String>,
    new_email: Option<&str>,
    new_wechat_id: Option<&str>,
    new_google_id: Option<&str>,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> AppResult<(Option<String>, Option<String>, bool)> {
    let (cookie_aff, cookie_team) = invite_codes_from_headers(headers);
    let aff = state_aff.filter(|s| !s.trim().is_empty()).or(cookie_aff);
    let team = state_team.filter(|s| !s.trim().is_empty()).or(cookie_team);

    let mut referred_by: Option<String> = None;
    let mut self_invite_blocked = false;
    if let Some(ref aff_code) = aff {
        let inviter_id: Option<String> =
            sqlx::query_scalar(&db.format_query("SELECT id FROM users WHERE uid = ?"))
                .bind(aff_code.trim())
                .fetch_optional(&mut **tx)
                .await?;
        if let Some(inv_id) = inviter_id {
            if (new_email.is_some() || new_wechat_id.is_some() || new_google_id.is_some()) && is_same_contact_self_invite_tx(
                tx,
                db,
                &inv_id,
                new_email,
                None,
                new_wechat_id,
                new_google_id,
            )
            .await?
            {
                self_invite_blocked = true;
            } else {
                referred_by = Some(inv_id);
            }
        }
    }
    Ok((referred_by, team, self_invite_blocked))
}

async fn resolve_oauth_invite(
    state: &Arc<AppState>,
    settings: &AllSettings,
    referred_by: Option<String>,
    team: Option<String>,
    raw_ip: &str,
    self_invite_blocked: bool,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> AppResult<OAuthInviteResolution> {
    let mut gift_amount = 0.0;
    let mut inviter_reward = 0.0;
    let mut marketing_override = false;
    let mut gift_remark = "注册赠送".to_string();
    let mut assigned_level: Option<InviteAssignedLevel> = None;

    if let Some(ref inv_id) = referred_by {
        lock_key_tx(tx, &state.db, &format!("invite:{inv_id}")).await?;
        let inviter_group: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT user_group FROM users WHERE id = ?"),
        )
        .bind(inv_id)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some(group) = inviter_group {
            use sqlx::Row;
            let level_row_opt = sqlx::query(&state.db.format_query(
                "SELECT marketing_enabled, invite_reward_inviter, invite_reward_invitee, daily_invite_limit, invite_target_group_key, invite_target_duration_mode, invite_target_duration_days, invite_target_duration_hours FROM user_levels WHERE group_key = ?",
            ))
            .bind(&group)
            .fetch_optional(&mut **tx)
            .await?;

            if let Some(row) = level_row_opt {
                let enabled: i64 =
                    row.try_get::<i64, _>("marketing_enabled")
                        .unwrap_or_else(|_| {
                            row.try_get::<i64, _>("marketing_enabled").unwrap_or(0)
                        });

                if enabled == 1 {
                    marketing_override = true;
                    assigned_level = extract_invite_assigned_level_tx(&state.db, tx, &row).await?;

                    let invitee_rew: f64 = row
                        .try_get::<f64, _>("invite_reward_invitee")
                        .unwrap_or(0.0);
                    let inviter_rew: f64 = row
                        .try_get::<f64, _>("invite_reward_inviter")
                        .unwrap_or(0.0);
                    let limit: i64 = row.try_get::<i64, _>("daily_invite_limit").unwrap_or(10);

                    gift_amount = invitee_rew;
                    gift_remark = "走专属链接注册特权赠送".to_string();

                    let mut can_reward = true;
                    if limit > 0 {
                        let (day_start, day_end) = today_bounds_db_ts(site_timedisplay(settings));
                        let today_count: i64 = sqlx::query_scalar(&state.db.format_query(
                            "SELECT COUNT(*) FROM users WHERE referred_by = ? AND created_at >= ?::timestamptz AND created_at < ?::timestamptz",
                        ))
                        .bind(inv_id)
                        .bind(&day_start)
                        .bind(&day_end)
                        .fetch_one(&mut **tx)
                        .await?;

                        if today_count >= limit {
                            can_reward = false;
                            gift_amount = 0.0;
                        }
                    }

                    if can_reward {
                        inviter_reward = inviter_rew;
                    }
                }
            }
        }
    }

    if marketing_override && (gift_amount > 0.0 || inviter_reward > 0.0) {
        if has_ip_claimed_registration_gift_tx(tx, &state.db, &settings.marketing, raw_ip).await? {
            gift_amount = 0.0;
            inviter_reward = 0.0;
        }
    } else if !marketing_override
        && !self_invite_blocked
        && settings.marketing.enable_registration_gift
    {
        gift_amount =
            resolve_registration_gift_tx(tx, &state.db, &settings.marketing, raw_ip).await?;
    }

    let referral_history = if let Some(ref inviter_id) = referred_by {
        let now = crate::time_system::utc_naive_string();
        let display_name = state.db.get_user_display_name(inviter_id).await;
        Some(format!("[{}] 通过 {} 邀请注册\n", now, display_name))
    } else {
        None
    };
    let user_type = resolve_registered_user_type_tx(
        &state.db,
        tx,
        referred_by.as_deref(),
        team.as_deref(),
    )
    .await?;

    Ok(OAuthInviteResolution {
        referred_by,
        user_type,
        gift_amount,
        gift_remark,
        inviter_reward,
        marketing_override,
        self_invite_blocked,
        referral_history,
        team,
        assigned_level,
    })
}

async fn credit_inviter_reward_tx(
    state: &Arc<AppState>,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    invite: &OAuthInviteResolution,
) -> AppResult<()> {
    if invite.inviter_reward > 0.0 {
        if let Some(ref inv_id) = invite.referred_by {
            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE users SET gift_balance = gift_balance + ? WHERE id = ?"),
            )
            .bind(invite.inviter_reward)
            .bind(inv_id)
            .execute(&mut **tx)
            .await?;

            let invite_order_no = crate::api::plugins::finance::generate_gift_order_no();
            sqlx::query(&state.db.format_query(
                "INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'commission', '邀请成功奖励', 'gift', ?)",
            ))
            .bind(inv_id)
            .bind(invite.inviter_reward)
            .bind(&invite_order_no)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

async fn finalize_oauth_invite_side_effects(
    state: &Arc<AppState>,
    user_id: &str,
    invite: &OAuthInviteResolution,
) -> AppResult<()> {
    #[cfg(not(all(feature = "commercial_plugins", plugin_team_marketing)))]
    let _ = (state, user_id);
    if let Some(ref team_code) = invite.team {
        if !team_code.trim().is_empty() {
            #[cfg(all(feature = "commercial_plugins", plugin_team_marketing))]
            let _ = crate::api::plugins::team_marketing::add_user_to_team_by_invite_code(
                state,
                user_id,
                team_code.trim(),
            )
            .await;
        }
    }
    Ok(())
}

#[derive(Clone)]
struct WechatPendingSession {
    wechat_id: String,
    openid: String,
    nickname: Option<String>,
    headimgurl: Option<String>,
    aff: Option<String>,
    team: Option<String>,
    timezone: Option<String>,
    browser_nonce: Option<String>,
    #[cfg(feature = "commercial_plugins")]
    merchant_code: Option<String>,
    #[cfg(feature = "commercial_plugins")]
    merchant_origin: Option<String>,
}

#[cfg(feature = "commercial_plugins")]
async fn begin_wechat_login_guard(
    state: &AppState, headers: &axum::http::HeaderMap, peer: std::net::SocketAddr,
    session: &WechatPendingSession, user: &User, merchant: Option<i64>,
) -> AppResult<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = crate::api::plugins::merchant_center::signup::begin_login_guard(&state.db.pool, headers, peer, session.merchant_origin.as_deref(), &user.id, merchant).await?;
    let (wechat, role): (Option<String>, String) = sqlx::query_as("SELECT wechat_id, role FROM users WHERE id = $1").bind(&user.id).fetch_one(&mut *tx).await?;
    if wechat.as_deref() != Some(session.wechat_id.as_str()) || role != user.role { return Err(AppError::Conflict("微信账号关联或权限已改变，请重试".into())); }
    Ok(tx)
}

static WECHAT_OAUTH_SESSIONS: std::sync::LazyLock<
    dashmap::DashMap<String, (WechatPendingSession, std::time::Instant)>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

fn issue_wechat_session_code(session: WechatPendingSession) -> String {
    let code = uuid::Uuid::new_v4().simple().to_string();
    let now = std::time::Instant::now();
    let expires = now + std::time::Duration::from_secs(300);
    WECHAT_OAUTH_SESSIONS.retain(|_, (_, exp)| *exp > now);
    WECHAT_OAUTH_SESSIONS.insert(code.clone(), (session, expires));
    code
}

fn consume_wechat_session_code(code: &str) -> AppResult<()> {
    let Some((_, (_, expires))) = WECHAT_OAUTH_SESSIONS.remove(code) else {
        return Err(AppError::AuthFailed("微信授权已使用，请重新扫码".into()));
    };
    if std::time::Instant::now() > expires {
        return Err(AppError::AuthFailed("微信授权已过期，请重新扫码".into()));
    }
    Ok(())
}

async fn create_wechat_user(
    state: &Arc<AppState>,
    settings: &AllSettings,
    headers: &axum::http::HeaderMap,
    session: &WechatPendingSession,
    raw_ip: &str,
    _peer: std::net::SocketAddr,
    registration_ticket: Option<&str>,
) -> AppResult<User> {
    if !settings.registration.enable_wechat_registration {
        return Err(AppError::Forbidden("微信注册未开启".to_string()));
    }
    check_ip_rate_limit(state, settings, raw_ip).await?;
    let wechat_limit =
        auth::contact::normalize_limit(settings.registration.max_accounts_per_wechat);
    let mut tx = state.db.pool.begin().await?;
    #[cfg(feature = "commercial_plugins")]
    crate::api::plugins::merchant_center::signup::lock_signup_domains(&mut tx).await?;
    let (referred_by, team, self_invite_blocked) = resolve_oauth_invite_source(
        &state.db,
        headers,
        session.aff.clone(),
        session.team.clone(),
        None, Some(&session.wechat_id), None,
        &mut tx,
    )
    .await?;
    #[cfg(feature = "commercial_plugins")]
    let merchant_signup = crate::api::plugins::merchant_center::signup::resolve_oauth_signup_terms(
        &mut tx, headers, _peer, session.merchant_origin.as_deref(), session.merchant_code.as_deref(), referred_by.as_deref(),
    ).await?;
    auth::contact::assert_wechat_slot_tx(
        &mut tx,
        &state.db,
        &session.wechat_id,
        None,
        wechat_limit,
    )
    .await?;
    enforce_ip_rate_limit_tx(&mut tx, &state.db, settings, raw_ip).await?;
    #[cfg(feature = "commercial_plugins")]
    let mut invite = if let Some((_, terms)) = merchant_signup.as_ref() {
        merchant_oauth_invite(state, referred_by, terms.gift_amount, self_invite_blocked, &mut tx).await?
    } else { resolve_oauth_invite(state, settings, referred_by, team, raw_ip, self_invite_blocked, &mut tx).await? };
    #[cfg(not(feature = "commercial_plugins"))]
    let mut invite = resolve_oauth_invite(state, settings, referred_by, team, raw_ip, self_invite_blocked, &mut tx).await?;
    let user_id = uuid::Uuid::new_v4().to_string();
    let reward_kind = if invite.marketing_override {
        "invite"
    } else {
        "registration"
    };
    let first_claim = try_claim_identity_gift_tx(
        &mut tx,
        &state.db,
        "wechat",
        &session.wechat_id,
        &user_id,
        reward_kind,
    )
    .await?;
    if !first_claim || invite.self_invite_blocked {
        invite.gift_amount = 0.0;
        invite.inviter_reward = 0.0;
    }
    let uid = state.db.generate_unique_uid().await.map_err(AppError::from)?;
    let fallback_nick: String = session.openid.chars().take(8).collect();
    let nickname = crate::models::user::sanitize_oauth_nickname(session.nickname.as_deref())
        .or_else(|| crate::models::user::sanitize_oauth_nickname(Some(&fallback_nick)));
    let rand_str: String = (0..8)
        .map(|_| {
            let idx = rand::thread_rng().gen_range(0..36);
            if idx < 10 {
                (b'0' + idx) as char
            } else {
                (b'a' + (idx - 10)) as char
            }
        })
        .collect();
    let base_username = format!("wx_{}", rand_str);
    let username = ensure_unique_username(state, &base_username).await?;
    let placeholder_email = format!("wx_{}@tokensbyte.local", uid);
    let password_hash = auth::hash_password(&uuid::Uuid::new_v4().to_string())?;

    let fallback_default_group: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT group_key FROM user_levels WHERE is_default = 1 LIMIT 1"),
    )
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or_else(|| "default".to_string());
    let default_group: String = invite
        .assigned_level
        .as_ref()
        .map(|a| a.target_group.clone())
        .unwrap_or_else(|| fallback_default_group.clone());

    #[cfg(feature = "commercial_plugins")]
    let default_group = merchant_signup.as_ref().map_or(default_group, |(_, terms)| terms.user_group.clone());

    #[cfg(feature = "commercial_plugins")]
    let initial_balance = if merchant_signup.is_some() { 0.0 } else { state.config.default_user_quota };
    #[cfg(not(feature = "commercial_plugins"))]
    let initial_balance = state.config.default_user_quota;
    let timezone = new_user_timezone(session.timezone.as_deref());
    let register_source = crate::models::user::resolve_self_register_source(
        crate::models::user::RegisterAuthChannel::Wechat,
        invite.user_type == crate::models::user::USER_TYPE_SELF_DEV,
    );
    sqlx::query(&state.db.format_query(
        r#"INSERT INTO users (id, uid, username, email, password_hash, nickname, wechat_id, wechat_name, role, balance, gift_balance, is_active, referred_by, user_group, user_type, register_source, referral_history, timezone, register_ip)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'user', ?, ?, 1, ?, ?, ?, ?, ?, ?, ?)"#,
    ))
    .bind(&user_id)
    .bind(&uid)
    .bind(&username)
    .bind(&placeholder_email)
    .bind(&password_hash)
    .bind(&nickname)
    .bind(&session.wechat_id)
    .bind(&session.nickname)
    .bind(initial_balance)
    .bind(invite.gift_amount)
    .bind(&invite.referred_by)
    .bind(&default_group)
    .bind(invite.user_type)
    .bind(register_source)
    .bind(&invite.referral_history)
    .bind(&timezone)
    .bind(raw_ip)
    .execute(&mut *tx)
    .await?;

    #[cfg(feature = "commercial_plugins")]
    if let Some((merchant_id, _)) = merchant_signup.as_ref() {
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = $2").bind(merchant_id).bind(&user_id).execute(&mut *tx).await?;
    }

    apply_invite_assigned_level_tx(
        &state.db,
        &mut tx,
        &user_id,
        invite.referred_by.as_deref(),
        &fallback_default_group,
        invite.assigned_level.as_ref(),
    )
    .await?;

    if invite.gift_amount > 0.0 {
        let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
        sqlx::query(&state.db.format_query(
            "INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'gift', ?, 'gift', ?)",
        ))
        .bind(&user_id)
        .bind(invite.gift_amount)
        .bind(&invite.gift_remark)
        .bind(&gift_order_no)
        .execute(&mut *tx)
        .await?;
    }

    credit_inviter_reward_tx(state, &mut tx, &invite).await?;
    if let Some(ticket) = registration_ticket { consume_wechat_session_code(ticket)?; }
    tx.commit().await?;

    finalize_oauth_invite_side_effects(state, &user_id, &invite).await?;
    crate::api::users::spawn_oauth_avatar_import(state, &user_id, session.headimgurl.as_deref());

    let query = format!("{USER_WITH_LEVEL_SQL} WHERE u.id = ?");
    Ok(sqlx::query_as(&state.db.format_query(&query))
        .bind(&user_id)
        .fetch_one(&state.db.pool)
        .await?)
}

/// 微信 OAuth — 获取授权 URL 并重定向（兼容旧流程）
pub async fn oauth_wechat(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let mut verified_origin: Option<String> = None;
    let intent = pick_nonempty_param(&params, "intent");
    let is_register = matches!(intent.as_deref(), Some("register" | "merchant_register"));

    let result = (async {
        let settings = get_all_settings(&state).await?;
        ensure_user_portal_open(&settings.site)?;
        let raw_ip = extract_client_ip(&headers, &peer);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        let req_base_url = get_base_url_from_req(&headers, &state.config.base_url);
        let callback_base = settings
            .wechat_oauth
            .as_ref()
            .map(|w| w.callback_domain.trim())
            .unwrap_or("");
        let redirect_base = if !callback_base.is_empty() {
            normalize_origin(callback_base)
        } else {
            req_base_url.clone()
        };
        #[cfg(feature = "commercial_plugins")]
        let merchant_origin = requested_merchant_oauth_origin(&state.db.pool, &headers, peer, params.get("origin").map(String::as_str)).await?;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_origin: Option<String> = { let _ = peer; None };
        let return_origin = merchant_origin.or_else(|| resolve_trusted_oauth_origin_with_site(
            params.get("origin").map(|s| s.as_str()).filter(|s| !s.is_empty()),
            &req_base_url,
            &state.config.base_url,
            Some(callback_base),
            Some(&settings.site),
        ))
        .or_else(|| (redirect_base != req_base_url).then(|| req_base_url.clone()));
        verified_origin = return_origin.clone();

        if !settings.login.enable_wechat_login {
            return Err(AppError::Forbidden("微信登录未开启".to_string()));
        }
        let wechat = settings
            .wechat_oauth
            .ok_or_else(|| AppError::BadRequest("微信授权登录未配置".to_string()))?;
        if wechat.app_id.is_empty() {
            return Err(AppError::BadRequest("微信授权登录未配置".to_string()));
        }
        let redirect_uri = format!("{}/api/v1/auth/oauth/wechat/callback", redirect_base);
        let (aff, team) = invite_from_query_or_cookie(&headers, &params);
        let timezone = pick_nonempty_param(&params, "timezone");
        if is_register {
            ensure_oauth_registration_allowed(
                &settings.site,
                &settings.registration,
                OAuthRegProvider::Wechat,
                intent.as_deref(),
                false,
            )?;
        }
        let merchant = merchant_from_query_or_cookie(&headers, &params);
        let state_val = generate_oauth_state_with_merchant(
            &state.config.jwt_secret,
            "wechat",
            aff.as_deref(),
            team.as_deref(),
            timezone.as_deref(),
            return_origin.as_deref(),
            intent.as_deref(),
            merchant.as_deref(),
        );
        let (_browser_nonce, set_nonce_cookie) = ensure_oauth_browser_nonce(&headers);
        bind_state_browser_nonce(&state_val, &_browser_nonce);
        let url = crate::services::oauth::OAuthService::wechat_auth_url(
            &wechat.app_id,
            &redirect_uri,
            &state_val,
        );
        Ok::<_, AppError>((url, set_nonce_cookie))
    })
    .await;
    match result {
        Ok((url, set_cookie)) => {
            attach_oauth_nonce_cookie(Redirect::temporary(&url).into_response(), &set_cookie)
        }
        Err(err) => Redirect::temporary(&oauth_error_redirect_url(
            verified_origin.as_deref(),
            is_register,
            None,
            &err,
        ))
        .into_response(),
    }
}

/// 微信 OAuth 回调 — 自动注册/登录（支持多账号选择与注册绑定确认）
pub async fn oauth_wechat_callback(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Query(query): Query<OAuthCallbackQuery>,
) -> Response {
    let mut redirect_origin: Option<String> = None;
    let mut is_register = false;

    let result = (async {
        // CSRF 防护：校验 state，并取出嵌入的邀请参数、意图与中继源
        let state_param = query.state.as_deref().unwrap_or("");
        let Some((state_aff, state_team, state_tz, state_origin, state_intent, state_merchant)) =
            verify_oauth_state_with_merchant(&state.config.jwt_secret, "wechat", state_param)
        else {
            return Err(AppError::BadRequest(
                if query.error.as_deref().is_some_and(|err| !err.trim().is_empty()) {
                    "微信授权已取消或被拒绝".to_string()
                } else {
                    "OAuth state 验证失败，请重新发起授权".to_string()
                },
            ));
        };
        #[cfg(not(feature = "commercial_plugins"))]
        let _ = &state_merchant;
        is_register = matches!(state_intent.as_deref(), Some("register" | "merchant_register"));

        let settings = get_all_settings(&state).await?;
        ensure_user_portal_open(&settings.site)?;
        let req_base_url = get_base_url_from_req(&headers, &state.config.base_url);
        let callback_base = settings
            .wechat_oauth
            .as_ref()
            .map(|w| w.callback_domain.trim())
            .unwrap_or("");
        let verified_origin = verify_callback_origin_with_merchant(
            &state,
            state_origin.as_deref(),
            &req_base_url,
            &state.config.base_url,
            Some(callback_base),
            Some(&settings.site),
        ).await?;
        redirect_origin = verified_origin.clone();

        let code = match query.code {
            Some(code) if !code.trim().is_empty() => code,
            _ => {
                return Err(AppError::BadRequest(
                    if query.error.as_deref().is_some_and(|err| !err.trim().is_empty()) {
                        "微信授权已取消或被拒绝".to_string()
                    } else {
                        "缺少 code 参数".to_string()
                    },
                ));
            }
        };
        if !settings.login.enable_wechat_login {
            return Err(AppError::Forbidden("微信登录未开启".to_string()));
        }
        let wechat = settings
            .wechat_oauth
            .as_ref()
            .ok_or_else(|| AppError::BadRequest("微信授权未配置".to_string()))?;

        let browser_nonce = verify_callback_browser_nonce(
            &headers,
            state_param,
            &req_base_url,
            verified_origin.as_deref(),
        )?;

        let info = crate::services::oauth::OAuthService::wechat_exchange(
            &wechat.app_id, &wechat.app_secret, &code
        ).await?;

        let wechat_identifier = info.unionid.as_deref().unwrap_or(&info.openid).to_string();
        let fallback_identifier = &info.openid;

        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;

        // 统一更新已绑定普通账号的微信标识（兼容旧 openid 升级为 unionid）与最新微信昵称
        sqlx::query(&state.db.format_query(
            "UPDATE users SET wechat_id = ?, wechat_name = ? WHERE (wechat_id = ? OR wechat_id = ?) AND role != 'admin'",
        ))
        .bind(&wechat_identifier)
        .bind(&info.nickname)
        .bind(&wechat_identifier)
        .bind(fallback_identifier)
        .execute(&state.db.pool)
        .await?;

        let existing_users = load_users_with_level_wechat(&state, &wechat_identifier).await?;
        let session = WechatPendingSession {
            wechat_id: wechat_identifier.clone(),
            openid: info.openid.clone(),
            nickname: info.nickname.clone(),
            headimgurl: info.headimgurl.clone(),
            aff: state_aff,
            team: state_team,
            timezone: state_tz,
            browser_nonce: browser_nonce.clone(),
            #[cfg(feature = "commercial_plugins")]
            merchant_code: state_merchant,
            #[cfg(feature = "commercial_plugins")]
            merchant_origin: verified_origin.clone(),
        };
        let base_prefix = verified_origin
            .filter(|o| !o.is_empty())
            .map(|b| b.trim_end_matches('/').to_string())
            .unwrap_or_default();

        ensure_oauth_registration_allowed(
            &settings.site,
            &settings.registration,
            OAuthRegProvider::Wechat,
            state_intent.as_deref(),
            !existing_users.is_empty(),
        )?;

        let merchant_return = state_intent.as_deref() == Some("merchant_register");
        let return_suffix = if merchant_return { "&redirect=%2Fmerchant-center" } else { "" };
        if matches!(state_intent.as_deref(), Some("register" | "merchant_register")) && !existing_users.is_empty() {
            let ticket = issue_wechat_session_code(session);
            return Ok::<_, AppError>(format!(
                "{}/register?wechat_ticket={}{}",
                base_prefix, ticket, return_suffix
            ));
        }

        let user = if existing_users.is_empty() {
            create_wechat_user(&state, &settings, &headers, &session, &raw_ip, addr, None).await?
        } else {
            let mut active_users: Vec<User> = existing_users
                .into_iter()
                .filter(|u| u.is_active != 0)
                .collect();
            if active_users.is_empty() {
                return Err(AppError::Forbidden("账号已被禁用".to_string()));
            }
            active_users.retain(|u| u.role != "admin");
            if active_users.is_empty() {
                return Err(AppError::Forbidden("不支持登录用户".to_string()));
            }
            #[cfg(feature = "commercial_plugins")]
            let mut active_users = {
                let merchant = crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, session.merchant_origin.as_deref()).await?;
                crate::api::plugins::merchant_center::signup::filter_login_users(&state.db.pool, merchant, active_users).await?
            };
            if active_users.len() > 1 {
                let ticket = issue_wechat_session_code(session);
                return Ok::<_, AppError>(format!(
                    "{}/login?code={}&type=wechat{}",
                    base_prefix, ticket, return_suffix
                ));
            }
            active_users.remove(0)
        };

        #[cfg(feature = "commercial_plugins")]
        let login_guard = {
            let merchant = crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, session.merchant_origin.as_deref()).await?;
            begin_wechat_login_guard(&state, &headers, addr, &session, &user, merchant).await?
        };
        note_last_active_ip(&state, &user.id, &raw_ip);
        let token = auth::create_token(&user.id, &user.username, &user.role, &state.config.jwt_secret)?;
        #[cfg(feature = "commercial_plugins")]
        login_guard.commit().await?;
        // 重定向到前端，附带一次性兑换码（避免 JWT 出现在 URL）
        let code = issue_login_code_with_nonce(&state, token, browser_nonce)?;
        let redirect_url = format!("{}/login?code={}&type=wechat{}", base_prefix, code, return_suffix);
        Ok::<_, AppError>(redirect_url)
    }).await;

    match result {
        Ok(url) => wechat_oauth_callback_response(&url),
        Err(err) => wechat_oauth_callback_response(&oauth_error_redirect_url(
            redirect_origin.as_deref(),
            is_register,
            Some("wechat"),
            &err,
        )),
    }
}

async fn fetch_user_by_google_id(
    state: &Arc<AppState>,
    google_id: &str,
) -> AppResult<Option<User>> {
    Ok(sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM users WHERE google_id = ?"),
    )
    .bind(google_id)
    .fetch_optional(&state.db.pool)
    .await?)
}

async fn google_ids_for_verified_email(
    state: &Arc<AppState>,
    email: &str,
) -> AppResult<Vec<String>> {
    let email = auth::contact::canonical_email(email);
    if !auth::contact::is_real_email(&email) {
        return Ok(Vec::new());
    }
    let rows: Vec<Option<String>> = sqlx::query_scalar(&state.db.format_query(
        "SELECT google_id FROM users WHERE LOWER(email) = LOWER(?) AND LOWER(email) NOT LIKE ? AND google_id IS NOT NULL AND BTRIM(google_id) <> ''",
    ))
    .bind(&email)
    .bind("%@tokensbyte.local")
    .fetch_all(&state.db.pool)
    .await?;
    Ok(rows.into_iter().flatten().collect())
}

/// 先按谷歌 id，再按 `email:` 键，最后才在「恰好一个已绑谷歌的同邮箱账号」上回访。
/// 没有谷歌绑定的老账号不会被认领。多个谷歌账号共用该邮箱时拒绝猜测。
async fn google_login_identity(
    state: &Arc<AppState>,
    info: &crate::services::oauth::GoogleUserInfo,
) -> AppResult<(Option<User>, String)> {
    use crate::services::oauth::{
        google_email_key, google_real_id, plan_google_login, GoogleLoginPlan,
    };

    let real_id = google_real_id(info);
    let email_key = info.verified_email().map(|email| google_email_key(&email));
    let real_id_exists = if let Some(id) = &real_id {
        fetch_user_by_google_id(state, id).await?.is_some()
    } else {
        false
    };
    let email_key_exists = if let Some(key) = &email_key {
        fetch_user_by_google_id(state, key).await?.is_some()
    } else {
        false
    };
    let linked = if let Some(email) = info.verified_email() {
        google_ids_for_verified_email(state, &email).await?
    } else {
        Vec::new()
    };
    match plan_google_login(info, real_id_exists, email_key_exists, &linked) {
        GoogleLoginPlan::Use { lookup, store } => {
            let user = fetch_user_by_google_id(state, &lookup)
                .await?
                .ok_or_else(|| AppError::Internal("谷歌账号匹配失败".to_string()))?;
            Ok((Some(user), store))
        }
        GoogleLoginPlan::Create { store } => Ok((None, store)),
        GoogleLoginPlan::Ambiguous => Err(AppError::BadRequest(
            "该邮箱已绑定多个谷歌账号，请重新授权并允许提供账号标识".to_string(),
        )),
        GoogleLoginPlan::Missing => Err(AppError::BadRequest(
            "谷歌未返回已验证邮箱或账号标识".to_string(),
        )),
    }
}

/// 占位邮箱才接受谷歌邮箱。已绑定的真实邮箱不覆盖。
pub(crate) fn unbound_email_from_google(
    current_email: &str,
    incoming: Option<&str>,
) -> Option<String> {
    if !is_placeholder_email(current_email) {
        return None;
    }
    let email = incoming?.trim();
    if !auth::contact::is_real_email(email) {
        return None;
    }
    Some(email.to_string())
}

pub(crate) async fn google_email_to_apply(
    state: &Arc<AppState>,
    registration: &RegistrationSettings,
    current_email: &str,
    incoming: Option<&str>,
    exclude_user_id: Option<&str>,
    apply_whitelist: bool,
) -> AppResult<Option<String>> {
    let Some(email) = unbound_email_from_google(current_email, incoming) else {
        return Ok(None);
    };
    if apply_whitelist
        && registration.email_whitelist_enabled
        && enforce_registration_email_whitelist(registration, &email).is_err()
    {
        return Ok(None);
    }
    let limit = auth::contact::normalize_limit(registration.max_accounts_per_email);
    let occ = auth::contact::email_occupancy(state, &email, exclude_user_id, limit).await?;
    if occ.at_limit() {
        return Ok(None);
    }
    Ok(Some(auth::contact::canonical_email(&email)))
}

/// 谷歌 OAuth — 获取授权 URL 并重定向
pub async fn oauth_google(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let mut verified_origin: Option<String> = None;
    let intent = pick_nonempty_param(&params, "intent");
    let is_register = matches!(intent.as_deref(), Some("register" | "merchant_register"));

    let result = (async {
        let settings = get_all_settings(&state).await?;
        ensure_user_portal_open(&settings.site)?;
        let raw_ip = extract_client_ip(&headers, &peer);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        let req_base_url = get_base_url_from_req(&headers, &state.config.base_url);
        #[cfg(feature = "commercial_plugins")]
        let merchant_origin = requested_merchant_oauth_origin(&state.db.pool, &headers, peer, params.get("origin").map(String::as_str)).await?;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_origin: Option<String> = { let _ = peer; None };
        let return_origin = merchant_origin.or_else(|| resolve_trusted_oauth_origin_with_site(
            params.get("origin").map(|s| s.as_str()).filter(|s| !s.is_empty()),
            &req_base_url,
            &state.config.base_url,
            None,
            Some(&settings.site),
        ));
        verified_origin = return_origin.clone();

        if !settings.login.enable_google_login {
            return Err(AppError::Forbidden("谷歌登录未开启".to_string()));
        }
        let google = settings
            .google_oauth
            .ok_or_else(|| AppError::BadRequest("谷歌授权登录未配置".to_string()))?;
        if google.client_id.trim().is_empty() || google.client_secret.trim().is_empty() {
            return Err(AppError::BadRequest("谷歌授权登录未配置".to_string()));
        }

        let redirect_uri = format!("{}/api/v1/auth/oauth/google/callback", req_base_url);
        let (aff, team) = invite_from_query_or_cookie(&headers, &params);
        let timezone = pick_nonempty_param(&params, "timezone");
        if is_register {
            ensure_oauth_registration_allowed(
                &settings.site,
                &settings.registration,
                OAuthRegProvider::Google,
                intent.as_deref(),
                false,
            )?;
        }
        let merchant = merchant_from_query_or_cookie(&headers, &params);
        let state_val = generate_oauth_state_with_merchant(
            &state.config.jwt_secret,
            "google",
            aff.as_deref(),
            team.as_deref(),
            timezone.as_deref(),
            return_origin.as_deref(),
            intent.as_deref(),
            merchant.as_deref(),
        );
        let (_browser_nonce, set_nonce_cookie) = ensure_oauth_browser_nonce(&headers);
        bind_state_browser_nonce(&state_val, &_browser_nonce);
        let url = crate::services::oauth::OAuthService::google_auth_url(
            &google.client_id,
            &redirect_uri,
            &state_val,
        );
        Ok::<_, AppError>((url, set_nonce_cookie))
    })
    .await;

    match result {
        Ok((url, set_cookie)) => {
            attach_oauth_nonce_cookie(Redirect::temporary(&url).into_response(), &set_cookie)
        }
        Err(err) => Redirect::temporary(&oauth_error_redirect_url(
            verified_origin.as_deref(),
            is_register,
            None,
            &err,
        ))
        .into_response(),
    }
}

/// 谷歌 OAuth 回调 — 自动注册/登录
pub async fn oauth_google_callback(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Query(query): Query<OAuthCallbackQuery>,
) -> Response {
    let mut redirect_origin: Option<String> = None;
    let mut is_register = false;

    let result = (async {
        // CSRF 防护：校验 state，并取出嵌入的邀请参数、意图与中继源
        let state_param = query.state.as_deref().unwrap_or("");
        let Some((state_aff, state_team, state_tz, state_origin, state_intent, state_merchant)) =
            verify_oauth_state_with_merchant(&state.config.jwt_secret, "google", state_param)
        else {
            return Err(AppError::BadRequest(
                if query.error.as_deref().is_some_and(|err| !err.trim().is_empty()) {
                    "谷歌授权已取消或被拒绝".to_string()
                } else {
                    "OAuth state 验证失败，请重新发起授权".to_string()
                },
            ));
        };
        #[cfg(not(feature = "commercial_plugins"))]
        let _ = &state_merchant;
        is_register = matches!(state_intent.as_deref(), Some("register" | "merchant_register"));

        let settings = get_all_settings(&state).await?;
        ensure_user_portal_open(&settings.site)?;
        let req_base_url = get_base_url_from_req(&headers, &state.config.base_url);
        let verified_origin = verify_callback_origin_with_merchant(
            &state,
            state_origin.as_deref(),
            &req_base_url,
            &state.config.base_url,
            None,
            Some(&settings.site),
        ).await?;
        redirect_origin = verified_origin.clone();

        let code = match query.code {
            Some(code) if !code.trim().is_empty() => code,
            _ => {
                return Err(AppError::BadRequest(
                    if query.error.as_deref().is_some_and(|err| !err.trim().is_empty()) {
                        "谷歌授权已取消或被拒绝".to_string()
                    } else {
                        "缺少 code 参数".to_string()
                    },
                ));
            }
        };
        if !settings.login.enable_google_login {
            return Err(AppError::Forbidden("谷歌登录未开启".to_string()));
        }
        let google = settings
            .google_oauth
            .as_ref()
            .ok_or_else(|| AppError::BadRequest("谷歌授权未配置".to_string()))?;

        let browser_nonce = verify_callback_browser_nonce(
            &headers,
            state_param,
            &req_base_url,
            verified_origin.as_deref(),
        )?;
        let redirect_uri = format!("{}/api/v1/auth/oauth/google/callback", req_base_url);

        let info = crate::services::oauth::OAuthService::google_exchange(
            &google.client_id, &google.client_secret, &code, &redirect_uri,
        ).await?;

        let (existing, google_id) = google_login_identity(&state, &info).await?;
        ensure_oauth_registration_allowed(
            &settings.site,
            &settings.registration,
            OAuthRegProvider::Google,
            state_intent.as_deref(),
            existing.is_some(),
        )?;
        let google_display_name = info.name.clone().or_else(|| info.email.clone());
        let verified_email = info.verified_email();

        let raw_ip = extract_client_ip(&headers, &addr);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        let user = if let Some(mut u) = existing {
            if u.role == "admin" {
                return Err(AppError::Forbidden("不支持登录用户".to_string()));
            }
            if u.is_active == 0 {
                return Err(AppError::Forbidden("账号已被禁用".to_string()));
            }
            #[cfg(feature = "commercial_plugins")]
            let merchant = {
                let merchant = crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, verified_origin.as_deref()).await?;
                crate::api::plugins::merchant_center::signup::enforce_login_user(&state.db.pool, merchant, &u.id).await?;
                merchant
            };
            let bind_email = google_email_to_apply(
                &state,
                &settings.registration,
                &u.email,
                verified_email.as_deref(),
                Some(&u.id),
                true,
            )
            .await?;
            #[cfg(feature = "commercial_plugins")]
            let mut identity_tx = crate::api::plugins::merchant_center::signup::begin_login_guard(&state.db.pool, &headers, addr, verified_origin.as_deref(), &u.id, merchant).await?;
            #[cfg(not(feature = "commercial_plugins"))]
            let mut identity_tx = state.db.pool.begin().await?;
            let google_changed = u.google_id.as_deref() != Some(google_id.as_str());
            if bind_email.is_some() || google_changed {
                sqlx::query(&state.db.format_query(
                    "UPDATE users SET google_id = ?, google_name = ?, email = COALESCE(?, email), updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                ))
                .bind(&google_id)
                .bind(&google_display_name)
                .bind(&bind_email)
                .bind(&u.id)
                .execute(&mut *identity_tx)
                .await?;
                let _ = try_claim_identity_gift_tx(
                    &mut identity_tx,
                    &state.db,
                    "google",
                    &google_id,
                    &u.id,
                    "bind",
                )
                .await?;
                if let Some(ref em) = bind_email {
                    let _ = try_claim_identity_gift_tx(
                        &mut identity_tx,
                        &state.db,
                        "email",
                        em,
                        &u.id,
                        "bind",
                    )
                    .await?;
                }
                if let Some(email) = bind_email {
                    u.email = email;
                }
                u.google_id = Some(google_id.clone());
            } else {
                sqlx::query(&state.db.format_query("UPDATE users SET google_name = ? WHERE id = ?"))
                    .bind(&google_display_name).bind(&u.id).execute(&mut *identity_tx).await?;
            }
            identity_tx.commit().await?;
            u
        } else {
            check_ip_rate_limit(&state, &settings, &raw_ip).await?;
            let mut tx = state.db.pool.begin().await?;
            #[cfg(feature = "commercial_plugins")]
            crate::api::plugins::merchant_center::signup::lock_signup_domains(&mut tx).await?;
            let (referred_by, team, self_invite_blocked) = resolve_oauth_invite_source(
                &state.db,
                &headers,
                state_aff,
                state_team,
                verified_email.as_deref(), None, Some(&google_id),
                &mut tx,
            )
            .await?;
            #[cfg(feature = "commercial_plugins")]
            let merchant_signup = crate::api::plugins::merchant_center::signup::resolve_oauth_signup_terms(
                &mut tx, &headers, addr, verified_origin.as_deref(), state_merchant.as_deref(), referred_by.as_deref(),
            ).await?;
            enforce_ip_rate_limit_tx(&mut tx, &state.db, &settings, &raw_ip).await?;
            #[cfg(feature = "commercial_plugins")]
            let mut invite = if let Some((_, terms)) = merchant_signup.as_ref() {
                merchant_oauth_invite(&state, referred_by, terms.gift_amount, self_invite_blocked, &mut tx).await?
            } else { resolve_oauth_invite(&state, &settings, referred_by, team, &raw_ip, self_invite_blocked, &mut tx).await? };
            #[cfg(not(feature = "commercial_plugins"))]
            let mut invite = resolve_oauth_invite(&state, &settings, referred_by, team, &raw_ip, self_invite_blocked, &mut tx).await?;
            let user_id = uuid::Uuid::new_v4().to_string();
            let uid = state.db.generate_unique_uid().await.map_err(AppError::from)?;
            let id_prefix: String = info.id.chars().take(8).collect();
            let fallback_name = if id_prefix.is_empty() {
                verified_email.clone().unwrap_or_default()
            } else {
                id_prefix
            };
            let raw_name = info.name.as_deref().unwrap_or(&fallback_name);
            let mut clean_name: String = raw_name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if clean_name.is_empty() {
                clean_name = "google_user".to_string();
            }
            while clean_name.len() < 5 {
                clean_name.push_str(&rand::thread_rng().gen_range(0..10).to_string());
            }
            let username = ensure_unique_username(&state, &clean_name).await?;
            let password_hash = auth::hash_password(&uuid::Uuid::new_v4().to_string())?;
            let actual_email = google_email_to_apply(
                &state,
                &settings.registration,
                "",
                verified_email.as_deref(),
                None,
                true,
            )
            .await?
            .unwrap_or_else(|| format!("g_{}@tokensbyte.local", uid));
            let reward_kind = if invite.marketing_override {
                "invite"
            } else {
                "registration"
            };
            let google_first = try_claim_identity_gift_tx(
                &mut tx,
                &state.db,
                "google",
                &google_id,
                &user_id,
                reward_kind,
            )
            .await?;
            let email_claim_key = verified_email.as_deref().unwrap_or(&actual_email);
            let email_first = try_claim_identity_gift_tx(
                &mut tx,
                &state.db,
                "email",
                email_claim_key,
                &user_id,
                reward_kind,
            )
            .await?;
            if !(google_first && email_first) || invite.self_invite_blocked {
                invite.gift_amount = 0.0;
                invite.inviter_reward = 0.0;
            }

            // 查询默认注册等级（若邀请人开启专属推广且指定了目标等级，则直接分配至该指定等级）
            let fallback_default_group: String = sqlx::query_scalar(&state.db.format_query(
                "SELECT group_key FROM user_levels WHERE is_default = 1 LIMIT 1"
            ))
            .fetch_optional(&state.db.pool)
            .await?
            .unwrap_or_else(|| "default".to_string());
            let default_group: String = invite
                .assigned_level
                .as_ref()
                .map(|a| a.target_group.clone())
                .unwrap_or_else(|| fallback_default_group.clone());

            #[cfg(feature = "commercial_plugins")]
            let default_group = merchant_signup.as_ref().map_or(default_group, |(_, terms)| terms.user_group.clone());
            #[cfg(feature = "commercial_plugins")]
            let initial_balance = if merchant_signup.is_some() { 0.0 } else { state.config.default_user_quota };
            #[cfg(not(feature = "commercial_plugins"))]
            let initial_balance = state.config.default_user_quota;

            let timezone = new_user_timezone(state_tz.as_deref());
            let oauth_nickname = crate::models::user::sanitize_oauth_nickname(Some(raw_name));
            let register_source = crate::models::user::resolve_self_register_source(
                crate::models::user::RegisterAuthChannel::Google,
                invite.user_type == crate::models::user::USER_TYPE_SELF_DEV,
            );
            sqlx::query(
                &state.db.format_query(r#"INSERT INTO users (id, uid, username, email, password_hash, nickname, google_id, google_name, role, balance, gift_balance, is_active, referred_by, user_group, user_type, register_source, referral_history, timezone, register_ip)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'user', ?, ?, 1, ?, ?, ?, ?, ?, ?, ?)"#)
            )
            .bind(&user_id).bind(&uid).bind(&username).bind(&actual_email)
            .bind(&password_hash).bind(&oauth_nickname).bind(&google_id).bind(&google_display_name)
            .bind(initial_balance).bind(invite.gift_amount)
            .bind(&invite.referred_by)
            .bind(&default_group)
            .bind(invite.user_type)
            .bind(register_source)
            .bind(&invite.referral_history)
            .bind(&timezone)
            .bind(&raw_ip)
            .execute(&mut *tx).await?;

            #[cfg(feature = "commercial_plugins")]
            if let Some((merchant_id, _)) = merchant_signup.as_ref() {
                sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = $2").bind(merchant_id).bind(&user_id).execute(&mut *tx).await?;
            }

            apply_invite_assigned_level_tx(
                &state.db,
                &mut tx,
                &user_id,
                invite.referred_by.as_deref(),
                &fallback_default_group,
                invite.assigned_level.as_ref(),
            )
            .await?;

            if invite.gift_amount > 0.0 {
                let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
                sqlx::query(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, 'gift', ?, 'gift', ?)"))
                    .bind(&user_id).bind(invite.gift_amount).bind(&invite.gift_remark).bind(&gift_order_no)
                    .execute(&mut *tx).await?;
            }

            credit_inviter_reward_tx(&state, &mut tx, &invite).await?;
            tx.commit().await?;

            finalize_oauth_invite_side_effects(&state, &user_id, &invite).await?;
            crate::api::users::spawn_oauth_avatar_import(&state, &user_id, info.picture.as_deref());

            sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
                .bind(&user_id).fetch_one(&state.db.pool).await?
        };

        #[cfg(feature = "commercial_plugins")]
        {
            let merchant = crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, verified_origin.as_deref()).await?;
            crate::api::plugins::merchant_center::signup::enforce_login_user(&state.db.pool, merchant, &user.id).await?;
        }
        note_last_active_ip(&state, &user.id, &extract_client_ip(&headers, &addr));
        let token = auth::create_token(&user.id, &user.username, &user.role, &state.config.jwt_secret)?;
        let code = issue_login_code_with_nonce(&state, token, browser_nonce)?;
        let mut redirect_url = if let Some(ref base) = verified_origin.filter(|o| !o.is_empty()) {
            format!("{}/login?code={}&type=google", base.trim_end_matches('/'), code)
        } else {
            format!("/login?code={}&type=google", code)
        };
        if state_intent.as_deref() == Some("merchant_register") { redirect_url.push_str("&redirect=%2Fmerchant-center"); }
        Ok::<_, AppError>(redirect_url)
    }).await;

    match result {
        Ok(url) => Redirect::temporary(&url).into_response(),
        Err(err) => Redirect::temporary(&oauth_error_redirect_url(
            redirect_origin.as_deref(),
            is_register,
            None,
            &err,
        ))
        .into_response(),
    }
}

// ======================== 内部工具函数 ========================

async fn load_user_by_username_or_uid(
    state: &Arc<AppState>,
    identifier: &str,
) -> AppResult<Option<User>> {
    if identifier.len() == 10 && identifier.chars().all(|c| c.is_ascii_digit()) {
        if let Some(u) = load_user_with_level(state, "u.uid = ?", identifier).await? {
            return Ok(Some(u));
        }
    }
    if let Some(u) = load_user_with_level(state, "u.username = ?", identifier).await? {
        return Ok(Some(u));
    }
    load_user_with_level(state, "u.uid = ?", identifier).await
}

async fn load_user_with_level(
    state: &Arc<AppState>,
    where_sql: &str,
    value: &str,
) -> AppResult<Option<User>> {
    let query = format!("{USER_WITH_LEVEL_SQL} WHERE {where_sql}");
    Ok(sqlx::query_as(&state.db.format_query(&query))
        .bind(value)
        .fetch_optional(&state.db.pool)
        .await?)
}

async fn load_users_with_level_email(state: &Arc<AppState>, email: &str) -> AppResult<Vec<User>> {
    let email = auth::contact::canonical_email(email);
    if !auth::contact::is_real_email(&email) {
        return Ok(Vec::new());
    }
    let query = format!(
        "{USER_WITH_LEVEL_SQL} WHERE LOWER(u.email) = LOWER(?) AND LOWER(u.email) NOT LIKE ? ORDER BY u.created_at ASC, u.uid ASC"
    );
    Ok(sqlx::query_as(&state.db.format_query(&query))
        .bind(&email)
        .bind("%@tokensbyte.local")
        .fetch_all(&state.db.pool)
        .await?)
}

async fn load_users_with_level_mobile(state: &Arc<AppState>, mobile: &str) -> AppResult<Vec<User>> {
    let mobile = auth::contact::canonical_mobile_lenient(mobile);
    if !auth::contact::is_real_mobile(&mobile) {
        return Ok(Vec::new());
    }
    let query = format!(
        "{USER_WITH_LEVEL_SQL} WHERE u.mobile = ? AND COALESCE(u.mobile, '') != '' ORDER BY u.created_at ASC, u.uid ASC"
    );
    Ok(sqlx::query_as(&state.db.format_query(&query))
        .bind(&mobile)
        .fetch_all(&state.db.pool)
        .await?)
}

async fn load_users_with_level_wechat(
    state: &Arc<AppState>,
    wechat_id: &str,
) -> AppResult<Vec<User>> {
    if !auth::contact::is_real_wechat(wechat_id) {
        return Ok(Vec::new());
    }
    let query = format!(
        "{USER_WITH_LEVEL_SQL} WHERE u.wechat_id = ? AND COALESCE(u.wechat_id, '') != '' ORDER BY u.created_at ASC, u.uid ASC"
    );
    Ok(sqlx::query_as(&state.db.format_query(&query))
        .bind(wechat_id)
        .fetch_all(&state.db.pool)
        .await?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SiteLoginMode {
    Username,
    Email,
    Mobile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SiteLoginPlan {
    pub mode: SiteLoginMode,
    pub lookup_username_or_uid: bool,
    pub lookup_email: bool,
    pub lookup_mobile: bool,
}

pub(crate) fn resolve_site_login_plan(
    login_type: Option<&str>,
    identifier: &str,
    login_settings: &LoginSettings,
    reg_settings: &RegistrationSettings,
) -> AppResult<SiteLoginPlan> {
    let mode = match login_type.map(str::trim) {
        None | Some("") | Some("username") => SiteLoginMode::Username,
        Some("email") => SiteLoginMode::Email,
        Some("mobile") => SiteLoginMode::Mobile,
        Some(_) => return Err(AppError::BadRequest("不支持的登录方式".into())),
    };
    match mode {
        SiteLoginMode::Mobile => {
            if !login_settings.enable_mobile_login {
                return Err(AppError::Forbidden("手机号登录未开启".into()));
            }
            Ok(SiteLoginPlan {
                mode,
                lookup_username_or_uid: false,
                lookup_email: false,
                lookup_mobile: true,
            })
        }
        SiteLoginMode::Email => {
            if !login_settings.enable_email_login {
                return Err(AppError::Forbidden("邮箱登录未开启".into()));
            }
            Ok(SiteLoginPlan {
                mode,
                lookup_username_or_uid: false,
                lookup_email: true,
                lookup_mobile: false,
            })
        }
        SiteLoginMode::Username => {
            let username_login_enabled =
                login_settings.enable_username_login || reg_settings.enable_username_registration;
            let is_email_input = identifier.contains('@');
            let lookup_email = login_settings.enable_email_login && is_email_input;
            if !username_login_enabled && !lookup_email {
                if is_email_input && !login_settings.enable_email_login {
                    return Err(AppError::Forbidden("邮箱登录未开启".into()));
                }
                return Err(AppError::Forbidden("用户名登录未开启".into()));
            }
            Ok(SiteLoginPlan {
                mode,
                lookup_username_or_uid: username_login_enabled,
                lookup_email,
                lookup_mobile: false,
            })
        }
    }
}

pub(crate) fn site_login_not_found_message(
    mode: SiteLoginMode,
    identifier: &str,
    enable_email_login: bool,
) -> &'static str {
    match mode {
        SiteLoginMode::Email => "未找到该邮箱对应的账号",
        SiteLoginMode::Mobile => "未找到该手机号对应的账号",
        SiteLoginMode::Username => {
            if enable_email_login && identifier.contains('@') {
                "未找到该邮箱对应的账号"
            } else if enable_email_login {
                "未找到此账号，请检查用户名、邮箱或UID"
            } else {
                "未找到此账号，请检查用户名或UID"
            }
        }
    }
}

fn push_unique_user(users: &mut Vec<User>, candidate: User) {
    if !users.iter().any(|u| u.id == candidate.id) {
        users.push(candidate);
    }
}

async fn load_site_login_users(
    state: &Arc<AppState>,
    identifier: &str,
    plan: SiteLoginPlan,
) -> AppResult<Vec<User>> {
    let mut users = Vec::new();
    if plan.lookup_username_or_uid {
        if let Some(user) = load_user_with_level(state, "u.username = ?", identifier).await? {
            push_unique_user(&mut users, user);
        } else if identifier.contains('@') {
            if let Some(user) =
                load_user_with_level(state, "LOWER(u.username) = LOWER(?)", identifier).await?
            {
                push_unique_user(&mut users, user);
            }
        }
        if let Some(user) = load_user_with_level(state, "u.uid = ?", identifier).await? {
            push_unique_user(&mut users, user);
        }
    }
    if plan.lookup_email {
        for user in load_users_with_level_email(state, identifier).await? {
            push_unique_user(&mut users, user);
        }
    }
    if plan.lookup_mobile {
        for user in load_users_with_level_mobile(state, identifier).await? {
            push_unique_user(&mut users, user);
        }
    }
    Ok(users)
}

async fn get_all_settings(state: &Arc<AppState>) -> AppResult<AllSettings> {
    crate::api::settings::load_all_settings(state).await
}

/// 用户名合规校验：仅限英文字母和数字，至少6个字符，并且包含敏感词过滤
pub(crate) fn validate_username(username: &str, is_register: bool) -> AppResult<()> {
    let name = username.trim();

    if name.len() < 5 {
        return Err(AppError::BadRequest(
            "用户名长度不能少于 5 个字符".to_string(),
        ));
    }
    if name.len() > 48 {
        return Err(AppError::BadRequest(
            "正确输入用户名限制为 48 字".to_string(),
        ));
    }

    if name.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest("用户名不能为纯数字".to_string()));
    }

    // 支持英文字母、数字、下划线，或合规邮箱格式（放开 '@'、'.'、'-'）
    let is_valid = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '.' | '-'));
    if !is_valid
        || (name.contains('@')
            && (!name.contains('.') || name.starts_with('@') || name.ends_with('@')))
    {
        return Err(AppError::BadRequest(
            "用户名只能包含英文字母、数字、下划线或合规邮箱地址".to_string(),
        ));
    }

    if is_register {
        // 包含即拒绝的敏感词/保留字（模糊匹配）
        const CONTAINS_RESERVED: &[&str] = &[
            "admin",
            "root",
            "system",
            "superadmin",
            "moderator",
            "support",
            "official",
            "anonymous",
            "tokensbyte",
            "security",
            "noreply",
            "select",
            "update",
            "delete",
            "insert",
            "drop",
            "database",
        ];

        // 精确匹配的保留字（较短的词，防止模糊匹配误伤正常单词）
        const EXACT_RESERVED: &[&str] = &[
            "sys",
            "super",
            "master",
            "operator",
            "mod",
            "staff",
            "help",
            "service",
            "test",
            "tester",
            "testing",
            "demo",
            "guest",
            "nobody",
            "null",
            "undefined",
            "api",
            "www",
            "mail",
            "ftp",
            "smtp",
            "pop",
            "imap",
            "dns",
            "ns",
            "server",
            "db",
            "mysql",
            "postgres",
            "redis",
            "mongo",
            "nginx",
            "apache",
            "proxy",
            "bot",
            "robot",
            "crawler",
            "spider",
            "info",
            "ceo",
            "cto",
            "cfo",
            "coo",
            "token",
        ];

        let lower = name.to_lowercase();

        for &word in CONTAINS_RESERVED {
            if lower.contains(word) {
                return Err(AppError::BadRequest(
                    "此用户名已被保留，无法使用".to_string(),
                ));
            }
        }

        for &word in EXACT_RESERVED {
            if lower == word {
                return Err(AppError::BadRequest(
                    "此用户名已被保留，无法使用".to_string(),
                ));
            }
        }
    }

    Ok(())
}

/// 生成 6 位数字验证码
fn generate_code() -> String {
    let mut rng = rand::thread_rng();
    (0..6).map(|_| rng.gen_range(0..10).to_string()).collect()
}

#[derive(Clone, Copy)]
enum CodeChannel {
    Email,
    Sms,
}

/// 占位邮箱（用户名/手机/OAuth 注册产生），不可用于找回密码
pub(crate) fn is_placeholder_email(email: &str) -> bool {
    let email = email.trim();
    email.is_empty() || email.to_ascii_lowercase().ends_with("@tokensbyte.local")
}

fn validate_code_purpose(purpose: &str, channel: CodeChannel) -> AppResult<()> {
    let allowed = match channel {
        CodeChannel::Email => matches!(purpose, "register" | "reset_password" | "bind_email"),
        CodeChannel::Sms => matches!(purpose, "register" | "reset_password" | "bind_mobile"),
    };
    if !allowed {
        return Err(AppError::BadRequest("无效的验证码用途".to_string()));
    }
    Ok(())
}

fn extract_bearer_claims(
    headers: &axum::http::HeaderMap,
    jwt_secret: &str,
) -> AppResult<auth::Claims> {
    let auth_header = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized)?;
    let token = auth_header
        .strip_prefix("Bearer ")
        .or_else(|| auth_header.strip_prefix("bearer "))
        .map(str::trim)
        .ok_or_else(|| AppError::Unauthorized)?;
    auth::validate_token(token, jwt_secret).map_err(|_| AppError::Unauthorized)
}

async fn validate_code_purpose_and_auth(
    state: &Arc<AppState>,
    headers: &axum::http::HeaderMap,
    purpose: &str,
    channel: CodeChannel,
) -> AppResult<Option<auth::Claims>> {
    validate_code_purpose(purpose, channel)?;
    if matches!(purpose, "bind_email" | "bind_mobile") {
        let claims = extract_bearer_claims(headers, &state.config.jwt_secret)?;
        // 统一数据库验活（核验账号启用态与改密失效时间），并禁止代入或团队只读视角触发绑定发码
        if claims.team_view_scope().is_some() || claims.imp_by.is_some() {
            return Err(AppError::Forbidden("当前会话模式不可执行绑定操作".to_string()));
        }
        if !crate::middleware::verify_claims_active(state, &claims)
            .await
            .unwrap_or(false)
        {
            return Err(AppError::Unauthorized);
        }
        return Ok(Some(claims));
    }
    Ok(None)
}

fn code_send_key(purpose: &str, target: &str) -> String {
    format!("{purpose}:{target}")
}

async fn lock_key_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    key: &str,
) -> AppResult<()> {
    sqlx::query(&db.format_query("SELECT pg_advisory_xact_lock(hashtext(?))"))
        .bind(key)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn configured_ip_daily_limit(reg: &RegistrationSettings) -> Option<i64> {
    if !reg.ip_rate_limit_enabled {
        return None;
    }
    Some(reg.ip_daily_limit.max(1))
}

fn configured_ip_window_limit(reg: &RegistrationSettings) -> Option<(i64, i64)> {
    if !reg.ip_rate_limit_enabled || reg.ip_window_days < 1 || reg.ip_window_limit < 1 {
        return None;
    }
    Some((reg.ip_window_days.clamp(1, 3650), reg.ip_window_limit))
}

async fn enforce_ip_rate_limit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    settings: &AllSettings,
    ip: &str,
) -> AppResult<()> {
    if let Some(limit) = configured_ip_daily_limit(&settings.registration) {
        enforce_ip_daily_limit_tx(tx, db, settings, ip, limit).await?;
    }
    if let Some((days, window_limit)) = configured_ip_window_limit(&settings.registration) {
        enforce_ip_window_limit_tx(tx, db, settings, ip, days, window_limit).await?;
    }
    Ok(())
}

async fn enforce_ip_daily_limit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    settings: &AllSettings,
    ip: &str,
    limit: i64,
) -> AppResult<()> {
    if registration_ip_whitelisted(&settings.site, ip) {
        return Ok(());
    }
    lock_key_tx(tx, db, &format!("ip_reg:{ip}")).await?;
    let (day_start, day_end) = today_bounds_db_ts(site_timedisplay(settings));
    let sql = "SELECT COUNT(*) FROM users WHERE register_ip = ? AND role = 'user' AND created_at >= ?::timestamptz AND created_at < ?::timestamptz";
    let count: i64 = sqlx::query_scalar(&db.format_query(sql))
        .bind(ip)
        .bind(&day_start)
        .bind(&day_end)
        .fetch_one(&mut **tx)
        .await?;

    if count >= limit {
        return Err(AppError::Forbidden(format!(
            "当日注册次数已达上限 ({limit})",
        )));
    }
    Ok(())
}

async fn enforce_ip_window_limit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    settings: &AllSettings,
    ip: &str,
    days: i64,
    limit: i64,
) -> AppResult<()> {
    if registration_ip_whitelisted(&settings.site, ip) {
        return Ok(());
    }
    lock_key_tx(tx, db, &format!("ip_reg:{ip}")).await?;
    let window_start = DbTs::from_utc(Utc::now() - Duration::days(days));
    let sql = "SELECT COUNT(*) FROM users WHERE register_ip = ? AND role = 'user' AND created_at >= ?::timestamptz";
    let count: i64 = sqlx::query_scalar(&db.format_query(sql))
        .bind(ip)
        .bind(&window_start)
        .fetch_one(&mut **tx)
        .await?;

    if count >= limit {
        return Err(AppError::Forbidden(format!(
            "{days} 天内注册次数已达上限 ({limit})",
        )));
    }
    Ok(())
}

async fn check_code_send_cooldown(
    state: &Arc<AppState>,
    email: &str,
    phone: &str,
    purpose: &str,
) -> AppResult<()> {
    let since = DbTs::from_utc(Utc::now() - Duration::seconds(60));
    let count: i64 = if !email.is_empty() {
        let email = auth::contact::canonical_email(email);
        sqlx::query_scalar(&state.db.format_query(
            "SELECT COUNT(*) FROM verification_codes WHERE LOWER(email) = LOWER(?) AND purpose = ? AND created_at >= ?::timestamptz",
        ))
        .bind(&email)
        .bind(purpose)
        .bind(&since)
        .fetch_one(&state.db.pool)
        .await?
    } else {
        let phone = auth::contact::canonical_mobile_lenient(phone);
        sqlx::query_scalar(&state.db.format_query(
            "SELECT COUNT(*) FROM verification_codes WHERE phone = ? AND purpose = ? AND created_at >= ?::timestamptz",
        ))
        .bind(&phone)
        .bind(purpose)
        .bind(&since)
        .fetch_one(&state.db.pool)
        .await?
    };
    if count > 0 {
        return Err(AppError::BadRequest(
            "验证码发送过于频繁，请稍后再试".to_string(),
        ));
    }
    Ok(())
}

async fn email_is_bound_for_recovery(state: &Arc<AppState>, email: &str) -> AppResult<bool> {
    let email = auth::contact::canonical_email(email);
    if is_placeholder_email(&email) {
        return Ok(false);
    }
    let count: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM users WHERE LOWER(email) = LOWER(?) AND LOWER(email) NOT LIKE ? AND role != 'admin'",
    ))
    .bind(&email)
    .bind("%@tokensbyte.local")
    .fetch_one(&state.db.pool)
    .await?;
    Ok(count >= 1)
}

async fn mobile_is_bound_for_recovery(state: &Arc<AppState>, mobile: &str) -> AppResult<bool> {
    let mobile = auth::contact::canonical_mobile_lenient(mobile);
    if mobile.is_empty() {
        return Ok(false);
    }
    let count: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM users WHERE mobile = ? AND COALESCE(mobile, '') != '' AND role != 'admin'",
    ))
    .bind(&mobile)
    .fetch_one(&state.db.pool)
    .await?;
    Ok(count >= 1)
}

/// 保存验证码到数据库（先清理同目标同用途旧码；有效期见 VERIFICATION_CODE_EXPIRY_MINUTES）
async fn save_verification_code(
    state: &Arc<AppState>,
    email: &str,
    phone: &str,
    code: &str,
    purpose: &str,
) -> AppResult<()> {
    let email = auth::contact::canonical_email(email);
    let phone = auth::contact::canonical_mobile_lenient(phone);
    if !email.is_empty() {
        sqlx::query(
            &state
                .db
                .format_query("DELETE FROM verification_codes WHERE LOWER(email) = LOWER(?) AND purpose = ?"),
        )
        .bind(&email)
        .bind(purpose)
        .execute(&state.db.pool)
        .await?;
    } else if !phone.is_empty() {
        sqlx::query(
            &state
                .db
                .format_query("DELETE FROM verification_codes WHERE phone = ? AND purpose = ?"),
        )
        .bind(&phone)
        .bind(purpose)
        .execute(&state.db.pool)
        .await?;
    }

    let expires_at = DbTs::from_utc(
        Utc::now()
            + Duration::minutes(crate::models::verification::VERIFICATION_CODE_EXPIRY_MINUTES),
    );
    sqlx::query(
        &state.db.format_query(
            "INSERT INTO verification_codes (email, phone, code, purpose, expires_at, attempts) VALUES (?, ?, ?, ?, ?, 0)",
        ),
    )
    .bind(&email)
    .bind(&phone)
    .bind(code)
    .bind(purpose)
    .bind(&expires_at)
    .execute(&state.db.pool)
    .await?;
    Ok(())
}

/// 校验并消费邮箱验证码（pub 版本供 user.rs 调用）
pub async fn verify_email_code_pub(
    state: &Arc<AppState>,
    email: &str,
    code: &str,
    purpose: &str,
) -> AppResult<()> {
    verify_email_code(state, email, code, purpose, true).await
}

/// 预检邮箱验证码（不消费，供换绑/预校验使用）
pub async fn peek_email_code_pub(
    state: &Arc<AppState>,
    email: &str,
    code: &str,
    purpose: &str,
) -> AppResult<()> {
    verify_email_code(state, email, code, purpose, false).await
}

/// 校验并消费短信验证码（pub 版本供 user.rs 调用）
pub async fn verify_sms_code_pub(
    state: &Arc<AppState>,
    phone: &str,
    code: &str,
    purpose: &str,
) -> AppResult<()> {
    verify_sms_code(state, phone, code, purpose, true).await
}

/// 预检短信验证码（不消费，供换绑/预校验使用）
pub async fn peek_sms_code_pub(
    state: &Arc<AppState>,
    phone: &str,
    code: &str,
    purpose: &str,
) -> AppResult<()> {
    verify_sms_code(state, phone, code, purpose, false).await
}

/// 校验邮箱验证码（失败累计 attempts，超过上限立即失效）
#[cfg(feature = "commercial_plugins")]
async fn consume_registration_code_tx(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, contact: &str, code: &str, email: bool) -> AppResult<()> {
    let query = if email {
        "SELECT id, code, COALESCE(attempts, 0) FROM verification_codes WHERE LOWER(email) = LOWER($1) AND purpose = 'register' AND expires_at > clock_timestamp() ORDER BY created_at DESC LIMIT 1 FOR UPDATE"
    } else {
        "SELECT id, code, COALESCE(attempts, 0) FROM verification_codes WHERE phone = $1 AND purpose = 'register' AND expires_at > clock_timestamp() ORDER BY created_at DESC LIMIT 1 FOR UPDATE"
    };
    let row: Option<(i64, String, i64)> = sqlx::query_as(query).bind(contact).fetch_optional(&mut **tx).await?;
    let Some((id, stored, attempts)) = row else { return Err(AppError::BadRequest("验证码无效或已过期".into())); };
    if attempts >= MAX_CODE_ATTEMPTS || !ct_eq_str(&stored, code) { return Err(AppError::BadRequest("验证码无效或已过期".into())); }
    let deleted = sqlx::query("DELETE FROM verification_codes WHERE id = $1 AND COALESCE(attempts, 0) < $2 AND expires_at > clock_timestamp()")
        .bind(id).bind(MAX_CODE_ATTEMPTS).execute(&mut **tx).await?;
    if deleted.rows_affected() != 1 { return Err(AppError::BadRequest("验证码无效或已过期".into())); }
    Ok(())
}

/// 校验邮箱验证码（行锁串行化 + 条件累计 attempts，超过上限立即失效，核销强校验 rows_affected == 1）
async fn verify_email_code(
    state: &Arc<AppState>,
    email: &str,
    code: &str,
    purpose: &str,
    consume: bool,
) -> AppResult<()> {
    let email = auth::contact::canonical_email(email);
    let lock_key = format!("code_verify:email:{purpose}:{email}");
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    let mut tx = state.db.pool.begin().await?;
    let row: Option<(i64, String, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, code, COALESCE(attempts, 0) FROM verification_codes \
             WHERE LOWER(email) = LOWER(?) AND purpose = ? AND expires_at > NOW() \
             ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
    ))
    .bind(&email)
    .bind(purpose)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((id, stored_code, attempts)) = row else {
        let exists: Option<(i64,)> = sqlx::query_as(&state.db.format_query(
            "SELECT 1::bigint FROM verification_codes WHERE LOWER(email) = LOWER(?) AND purpose = ? LIMIT 1",
        ))
        .bind(&email)
        .bind(purpose)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        let _ = state
            .rate_limiter
            .record_login_failure(&lock_key, "邮箱验证码无效");
        if exists.is_some() {
            return Err(AppError::BadRequest("邮箱验证码已过期".to_string()));
        }
        return Err(AppError::BadRequest("邮箱验证码无效".to_string()));
    };

    if attempts >= MAX_CODE_ATTEMPTS {
        sqlx::query(
            &state
                .db
                .format_query("DELETE FROM verification_codes WHERE id = ?"),
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        let _ = state
            .rate_limiter
            .record_login_failure(&lock_key, "验证码尝试次数过多，请重新获取");
        return Err(AppError::BadRequest(
            "验证码尝试次数过多，请重新获取".to_string(),
        ));
    }

    if !ct_eq_str(&stored_code, code) {
        let new_attempts: i64 = sqlx::query_scalar(
            &state.db.format_query(
                "UPDATE verification_codes SET attempts = COALESCE(attempts, 0) + 1 \
                 WHERE id = ? AND COALESCE(attempts, 0) < ? RETURNING attempts",
            ),
        )
        .bind(id)
        .bind(MAX_CODE_ATTEMPTS)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or(MAX_CODE_ATTEMPTS);
        if new_attempts >= MAX_CODE_ATTEMPTS {
            sqlx::query(
                &state
                    .db
                    .format_query("DELETE FROM verification_codes WHERE id = ?"),
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            let _ = state
                .rate_limiter
                .record_login_failure(&lock_key, "验证码尝试次数过多，请重新获取");
            return Err(AppError::BadRequest(
                "验证码尝试次数过多，请重新获取".to_string(),
            ));
        }
        tx.commit().await?;
        let _ = state
            .rate_limiter
            .record_login_failure(&lock_key, "邮箱验证码无效");
        return Err(AppError::BadRequest("邮箱验证码无效".to_string()));
    }

    if consume {
        let res = sqlx::query(
            &state.db.format_query(
                "DELETE FROM verification_codes WHERE id = ? AND COALESCE(attempts, 0) < ? AND expires_at > NOW()",
            ),
        )
        .bind(id)
        .bind(MAX_CODE_ATTEMPTS)
        .execute(&mut *tx)
        .await?;
        let affected = res.rows_affected();
        tx.commit().await?;
        if affected != 1 {
            return Err(AppError::BadRequest("邮箱验证码已失效或已被使用".to_string()));
        }
    } else {
        tx.commit().await?;
    }
    state.rate_limiter.clear_login_failures(&lock_key);
    Ok(())
}

/// 在调用方事务内二次原子核销邮箱验证码（强校验 rows_affected == 1）
#[cfg(not(feature = "commercial_plugins"))]
async fn consume_email_code_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    email: &str,
    code: &str,
    purpose: &str,
) -> AppResult<()> {
    let email = auth::contact::canonical_email(email);
    let row: Option<(i64, String)> = sqlx::query_as(&db.format_query(
        "SELECT id, code FROM verification_codes \
             WHERE LOWER(email) = LOWER(?) AND purpose = ? AND expires_at > NOW() AND COALESCE(attempts, 0) < ? \
             ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
    ))
    .bind(&email)
    .bind(purpose)
    .bind(MAX_CODE_ATTEMPTS)
    .fetch_optional(&mut **tx)
    .await?;

    let Some((id, stored_code)) = row else {
        return Err(AppError::BadRequest("邮箱验证码已失效或已被使用".to_string()));
    };
    if !ct_eq_str(&stored_code, code) {
        return Err(AppError::BadRequest("邮箱验证码无效".to_string()));
    }
    let res = sqlx::query(&db.format_query(
        "DELETE FROM verification_codes WHERE id = ? AND COALESCE(attempts, 0) < ? AND expires_at > NOW()",
    ))
    .bind(id)
    .bind(MAX_CODE_ATTEMPTS)
    .execute(&mut **tx)
    .await?;
    if res.rows_affected() != 1 {
        return Err(AppError::BadRequest("邮箱验证码已失效或已被使用".to_string()));
    }
    Ok(())
}

/// 校验短信验证码（行锁串行化 + 条件累计 attempts，超过上限立即失效，核销强校验 rows_affected == 1）
async fn verify_sms_code(
    state: &Arc<AppState>,
    phone: &str,
    code: &str,
    purpose: &str,
    consume: bool,
) -> AppResult<()> {
    let phone = auth::contact::canonical_mobile_lenient(phone);
    let lock_key = format!("code_verify:sms:{purpose}:{phone}");
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    let mut tx = state.db.pool.begin().await?;
    let row: Option<(i64, String, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, code, COALESCE(attempts, 0) FROM verification_codes \
             WHERE phone = ? AND purpose = ? AND expires_at > NOW() \
             ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
    ))
    .bind(&phone)
    .bind(purpose)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((id, stored_code, attempts)) = row else {
        let exists: Option<(i64,)> = sqlx::query_as(&state.db.format_query(
            "SELECT 1::bigint FROM verification_codes WHERE phone = ? AND purpose = ? LIMIT 1",
        ))
        .bind(&phone)
        .bind(purpose)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        let _ = state
            .rate_limiter
            .record_login_failure(&lock_key, "短信验证码无效");
        if exists.is_some() {
            return Err(AppError::BadRequest("短信验证码已过期".to_string()));
        }
        return Err(AppError::BadRequest("短信验证码无效".to_string()));
    };

    if attempts >= MAX_CODE_ATTEMPTS {
        sqlx::query(
            &state
                .db
                .format_query("DELETE FROM verification_codes WHERE id = ?"),
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        let _ = state
            .rate_limiter
            .record_login_failure(&lock_key, "验证码尝试次数过多，请重新获取");
        return Err(AppError::BadRequest(
            "验证码尝试次数过多，请重新获取".to_string(),
        ));
    }

    if !ct_eq_str(&stored_code, code) {
        let new_attempts: i64 = sqlx::query_scalar(
            &state.db.format_query(
                "UPDATE verification_codes SET attempts = COALESCE(attempts, 0) + 1 \
                 WHERE id = ? AND COALESCE(attempts, 0) < ? RETURNING attempts",
            ),
        )
        .bind(id)
        .bind(MAX_CODE_ATTEMPTS)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or(MAX_CODE_ATTEMPTS);
        if new_attempts >= MAX_CODE_ATTEMPTS {
            sqlx::query(
                &state
                    .db
                    .format_query("DELETE FROM verification_codes WHERE id = ?"),
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            let _ = state
                .rate_limiter
                .record_login_failure(&lock_key, "验证码尝试次数过多，请重新获取");
            return Err(AppError::BadRequest(
                "验证码尝试次数过多，请重新获取".to_string(),
            ));
        }
        tx.commit().await?;
        let _ = state
            .rate_limiter
            .record_login_failure(&lock_key, "短信验证码无效");
        return Err(AppError::BadRequest("短信验证码无效".to_string()));
    }

    if consume {
        let res = sqlx::query(
            &state.db.format_query(
                "DELETE FROM verification_codes WHERE id = ? AND COALESCE(attempts, 0) < ? AND expires_at > NOW()",
            ),
        )
        .bind(id)
        .bind(MAX_CODE_ATTEMPTS)
        .execute(&mut *tx)
        .await?;
        let affected = res.rows_affected();
        tx.commit().await?;
        if affected != 1 {
            return Err(AppError::BadRequest("短信验证码已失效或已被使用".to_string()));
        }
    } else {
        tx.commit().await?;
    }
    state.rate_limiter.clear_login_failures(&lock_key);
    Ok(())
}

/// 在调用方事务内二次原子核销短信验证码（强校验 rows_affected == 1）
#[cfg(not(feature = "commercial_plugins"))]
async fn consume_sms_code_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    phone: &str,
    code: &str,
    purpose: &str,
) -> AppResult<()> {
    let phone = auth::contact::canonical_mobile_lenient(phone);
    let row: Option<(i64, String)> = sqlx::query_as(&db.format_query(
        "SELECT id, code FROM verification_codes \
             WHERE phone = ? AND purpose = ? AND expires_at > NOW() AND COALESCE(attempts, 0) < ? \
             ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
    ))
    .bind(&phone)
    .bind(purpose)
    .bind(MAX_CODE_ATTEMPTS)
    .fetch_optional(&mut **tx)
    .await?;

    let Some((id, stored_code)) = row else {
        return Err(AppError::BadRequest("短信验证码已失效或已被使用".to_string()));
    };
    if !ct_eq_str(&stored_code, code) {
        return Err(AppError::BadRequest("短信验证码无效".to_string()));
    }
    let res = sqlx::query(&db.format_query(
        "DELETE FROM verification_codes WHERE id = ? AND COALESCE(attempts, 0) < ? AND expires_at > NOW()",
    ))
    .bind(id)
    .bind(MAX_CODE_ATTEMPTS)
    .execute(&mut **tx)
    .await?;
    if res.rows_affected() != 1 {
        return Err(AppError::BadRequest("短信验证码已失效或已被使用".to_string()));
    }
    Ok(())
}

struct ActiveIpSeenState {
    ip: String,
    region_resolved: bool,
    checked_at: std::time::Instant,
}

static LAST_ACTIVE_IP_SEEN: std::sync::LazyLock<dashmap::DashMap<String, ActiveIpSeenState>> =
    std::sync::LazyLock::new(dashmap::DashMap::new);

/// 同一用户两次落库 `last_active_ip` 的最小间隔。该字段仅用于超管查看展示，无需逐请求精确；
/// 动态代理池大客户每个请求出口 IP 都不同时，不节流会逐请求 UPDATE users 同一行，与预扣 `FOR UPDATE` 争抢行锁。
const LAST_ACTIVE_IP_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

/// 记下用户最近一次出现的客户端 IP 及其归属地（同一 IP 已解析归属后不重复写库，IP 变化也至多每 60 秒写一次）。
pub(crate) fn note_last_active_ip(state: &Arc<AppState>, user_id: &str, ip: &str) {
    let ip = ip.trim();
    if user_id.is_empty() || ip.is_empty() {
        return;
    }
    let now = std::time::Instant::now();
    if let Some(prev) = LAST_ACTIVE_IP_SEEN.get(user_id) {
        if now.duration_since(prev.checked_at) < LAST_ACTIVE_IP_MIN_INTERVAL
            || (prev.ip == ip && prev.region_resolved)
        {
            return;
        }
    }
    LAST_ACTIVE_IP_SEEN.insert(
        user_id.to_string(),
        ActiveIpSeenState {
            ip: ip.to_string(),
            region_resolved: false,
            checked_at: now,
        },
    );
    let state = Arc::clone(state);
    let user_id = user_id.to_string();
    let ip = ip.to_string();
    tokio::spawn(async move {
        let result = sqlx::query(&state.db.format_query(
            "UPDATE users SET last_active_ip = ?, \
             last_active_ip_region = CASE WHEN last_active_ip = ? THEN last_active_ip_region ELSE '' END \
             WHERE id = ? AND last_active_ip <> ?",
        ))
        .bind(&ip)
        .bind(&ip)
        .bind(&user_id)
        .bind(&ip)
        .execute(&state.db.pool)
        .await;
        if let Err(err) = result {
            tracing::warn!("记录最后活跃 IP 失败 user={user_id}: {err}");
            LAST_ACTIVE_IP_SEEN.remove(&user_id);
            return;
        }

        if let Some(region) =
            crate::services::ipbot::resolve_persistable_region(&state.http_client, &ip, false).await
        {
            let region_res = sqlx::query(&state.db.format_query(
                "UPDATE users SET \
                 last_active_ip_region = CASE WHEN last_active_ip = ? THEN ? ELSE last_active_ip_region END, \
                 register_ip_region = CASE WHEN BTRIM(COALESCE(register_ip, '')) = ? AND BTRIM(COALESCE(register_ip_region, '')) = '' THEN ? ELSE register_ip_region END \
                 WHERE id = ? AND ( \
                     (last_active_ip = ? AND COALESCE(last_active_ip_region, '') <> ?) \
                     OR (BTRIM(COALESCE(register_ip, '')) = ? AND BTRIM(COALESCE(register_ip_region, '')) = '') \
                 )",
            ))
            .bind(&ip)
            .bind(&region)
            .bind(&ip)
            .bind(&region)
            .bind(&user_id)
            .bind(&ip)
            .bind(&region)
            .bind(&ip)
            .execute(&state.db.pool)
            .await;

            if region_res.is_ok() {
                LAST_ACTIVE_IP_SEEN.insert(
                    user_id,
                    ActiveIpSeenState {
                        ip,
                        region_resolved: true,
                        checked_at: std::time::Instant::now(),
                    },
                );
            }
        }
    });
}

/// 异步解析并持久化新创建用户的注册 IP 归属地。
pub(crate) fn note_register_ip_region(state: &Arc<AppState>, user_id: &str, ip: &str) {
    let ip = ip.trim();
    if user_id.is_empty() || ip.is_empty() {
        return;
    }
    let state = Arc::clone(state);
    let user_id = user_id.to_string();
    let ip = ip.to_string();
    tokio::spawn(async move {
        if let Some(region) =
            crate::services::ipbot::resolve_persistable_region(&state.http_client, &ip, false).await
        {
            let _ = sqlx::query(&state.db.format_query(
                "UPDATE users SET register_ip_region = ? \
                 WHERE id = ? AND BTRIM(COALESCE(register_ip, '')) = ?",
            ))
            .bind(&region)
            .bind(&user_id)
            .bind(&ip)
            .execute(&state.db.pool)
            .await;
        }
    });
}

fn header_ip<'a>(headers: &'a axum::http::HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.parse::<std::net::IpAddr>().is_ok())
}

fn forwarded_ips(headers: &axum::http::HeaderMap) -> Vec<&str> {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.parse::<std::net::IpAddr>().is_ok())
                .collect()
        })
        .unwrap_or_default()
}

/// 判定是否为公网 IP（非私网、非回环、非链路本地、非广播/未指定）
fn is_public_ip(raw: &str) -> bool {
    let Ok(ip) = raw.parse::<std::net::IpAddr>() else {
        return false;
    };
    match to_canonical_ip(ip) {
        std::net::IpAddr::V4(v4) => {
            !v4.is_loopback()
                && !v4.is_unspecified()
                && !v4.is_link_local()
                && !v4.is_broadcast()
                && !v4.is_private()
                && !v4.is_multicast()
                && v4.octets()[0] != 0
                // 排除 RFC 6598 CGNAT (100.64.0.0/10)
                && !(v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64)
        }
        std::net::IpAddr::V6(v6) => {
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && !v6.is_unicast_link_local()
                && (v6.octets()[0] & 0xfe != 0xfc)
        }
    }
}

/// 判定是否为局域网/内网环境可用的有效客户端 IP（排除 127.0.0.1、0.0.0.0、链路本地等纯回环或无效地址）
fn is_usable_lan_ip(raw: &str) -> bool {
    let Ok(ip) = raw.parse::<std::net::IpAddr>() else {
        return false;
    };
    match to_canonical_ip(ip) {
        std::net::IpAddr::V4(v4) => {
            !v4.is_loopback() && !v4.is_unspecified() && !v4.is_link_local() && !v4.is_broadcast()
        }
        std::net::IpAddr::V6(v6) => {
            !v6.is_loopback() && !v6.is_unspecified() && !v6.is_unicast_link_local()
        }
    }
}

fn trust_cf_connecting_ip() -> bool {
    std::env::var("TRUST_CF_CONNECTING_IP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// 从请求头中提取客户端 IP：
/// 1. 显式开启 TRUST_CF_CONNECTING_IP=true 时才信任 CF-Connecting-IP（且必须为合法公网 IP）；
/// 2. 公网生产环境第一优先：从右向左遍历 X-Forwarded-For，自动跳过内部容器/反代私网跳板，取最右侧的真实公网 IP
///    （既杜绝客户端伪造 X-Forwarded-For 左侧，也防止反代仅追加 X-Forwarded-For 而未覆写 X-Real-IP 时客户端伪造 X-Real-IP）；
/// 3. 次优先：无公网 X-Forwarded-For 时再采纳公网 X-Real-IP（兼容仅配置 X-Real-IP 的反代）；
/// 4. 纯内网办公/局域网私有化环境（全链路无公网 IP）：X-Forwarded-For 最左侧即原始发起端客户端；否则回退至可用的 X-Real-IP；
/// 5. 极端兜底回退。
pub(crate) fn parse_client_ip_from_headers(headers: &axum::http::HeaderMap) -> Option<&str> {
    if trust_cf_connecting_ip() {
        let cf = header_ip(headers, "cf-connecting-ip");
        if cf.is_some_and(is_public_ip) {
            return cf;
        }
    }

    let real = header_ip(headers, "x-real-ip");
    let forwarded = forwarded_ips(headers);

    // 1. 公网优先：从右向左寻找 X-Forwarded-For 中首个公网 IP（跳过内部反代/容器跳板，且阻断未覆写 X-Real-IP 时的请求头伪造）
    if let Some(ip) = forwarded.iter().rev().copied().find(|s| is_public_ip(s)) {
        return Some(ip);
    }

    // 2. 次优先：无公网 X-Forwarded-For 时采纳公网 X-Real-IP
    if let Some(ip) = real.filter(|s| is_public_ip(s)) {
        return Some(ip);
    }

    // 3. 纯内网办公/局域网私有化环境（全链路无公网 IP）：
    // 取 X-Forwarded-For 最左侧的原始局域网客户端；否则回退至可用的 X-Real-IP
    if let Some(ip) = forwarded.iter().copied().find(|s| is_usable_lan_ip(s)) {
        return Some(ip);
    }
    if let Some(ip) = real.filter(|s| is_usable_lan_ip(s)) {
        return Some(ip);
    }

    // 4. 极端兜底
    real.or_else(|| forwarded.last().copied())
}

/// 提取客户端 IP：当直连对端为本地/私网反代（或开启 CF 信任）时解析反代头，公网直连时使用 socket IP 防伪造。
pub(crate) fn extract_client_ip(
    headers: &axum::http::HeaderMap,
    addr: &std::net::SocketAddr,
) -> String {
    let peer_ip = to_canonical_ip(addr.ip());
    if is_public_ip(&peer_ip.to_string()) && !trust_cf_connecting_ip() {
        return peer_ip.to_string();
    }
    parse_client_ip_from_headers(headers)
        .and_then(|s| s.parse::<std::net::IpAddr>().ok())
        .map(to_canonical_ip)
        .unwrap_or(peer_ip)
        .to_string()
}

/// 签发一次性登录兑换码（默认 60 秒有效），避免 JWT 出现在 URL，并绑定当前浏览器会话防伪 Nonce。
pub(crate) fn issue_login_code_with_nonce(
    state: &AppState,
    jwt: String,
    browser_nonce: Option<String>,
) -> AppResult<String> {
    let Some(browser_nonce) = browser_nonce.filter(|s| !s.is_empty()) else {
        return Err(AppError::BadRequest("OAuth 会话已失效，请重新发起授权".to_string()));
    };
    let code = uuid::Uuid::new_v4().simple().to_string();
    let now = std::time::Instant::now();
    let expires = now + std::time::Duration::from_secs(60);
    state.login_codes.insert(code.clone(), (jwt, expires, browser_nonce));
    // 顺带清理少量过期项，避免无限增长
    if state.login_codes.len() > 2048 {
        state.login_codes.retain(|_, (_, exp, _)| *exp > now);
    }
    Ok(code)
}

#[derive(Debug, serde::Deserialize)]
pub struct ExchangeLoginCodeRequest {
    pub code: String,
    #[serde(default)]
    pub uid: Option<String>,
    #[serde(default)]
    pub intent: Option<String>,
    #[serde(default)]
    pub confirm_new_account: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct ExchangeLoginCodeResponse {
    pub token: String,
}

/// 用一次性 code 换取 JWT（支持微信多账号选择与注册确认）
pub async fn exchange_login_code(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(req): Json<ExchangeLoginCodeRequest>,
) -> Response {
    let code = req.code.trim();
    if code.is_empty() {
        return AppError::BadRequest("兑换码不能为空".into()).into_response();
    }
    if let Some(entry) = WECHAT_OAUTH_SESSIONS.get(code).map(|r| r.clone()) {
        let (session, exp) = entry;
        if std::time::Instant::now() > exp {
            WECHAT_OAUTH_SESSIONS.remove(code);
            return AppError::AuthFailed("微信授权已过期，请重新扫码".into()).into_response();
        }
        if let Some(expected_nonce) = session.browser_nonce.as_deref() {
            let cookie_nonce = extract_oauth_browser_nonce(&headers);
            if cookie_nonce
                .as_deref()
                .is_none_or(|c| !ct_eq_str(c, expected_nonce))
            {
                return AppError::AuthFailed("授权会话与当前浏览器不匹配，请重新扫码".into())
                    .into_response();
            }
        }
        let result = (async {
            let settings = get_all_settings(&state).await?;
            ensure_user_portal_open(&settings.site)?;
            if !settings.login.enable_wechat_login {
                WECHAT_OAUTH_SESSIONS.remove(code);
                return Err(AppError::Forbidden("微信登录未开启".to_string()));
            }
            let raw_ip = extract_client_ip(&headers, &addr);
            check_ip_blacklist(&settings.site, &raw_ip)?;

            if req.intent.as_deref() == Some("register") {
                if let Err(err) = ensure_oauth_registration_allowed(
                    &settings.site,
                    &settings.registration,
                    OAuthRegProvider::Wechat,
                    req.intent.as_deref(),
                    false,
                ) {
                    WECHAT_OAUTH_SESSIONS.remove(code);
                    return Err(err);
                }
                let wechat_limit = auth::contact::normalize_limit(
                    settings.registration.max_accounts_per_wechat,
                );
                let occ = auth::contact::wechat_occupancy(
                    &state,
                    &session.wechat_id,
                    None,
                    wechat_limit,
                )
                .await?;
                auth::contact::gate_shared_contact(occ, req.confirm_new_account, "微信")?;

                check_ip_rate_limit(&state, &settings, &raw_ip).await?;
                #[cfg(not(feature = "commercial_plugins"))]
                consume_wechat_session_code(code)?;
                let mut user =
                    create_wechat_user(&state, &settings, &headers, &session, &raw_ip, addr, if cfg!(feature = "commercial_plugins") { Some(code) } else { None }).await?;
                if user.role == "admin" {
                    crate::admin_permission::hydrate_user_admin_permissions(&state, &mut user)
                        .await?;
                }
                sanitize_user_for_client(&mut user);
                note_last_active_ip(&state, &user.id, &raw_ip);
                let token = auth::create_token(
                    &user.id,
                    &user.username,
                    &user.role,
                    &state.config.jwt_secret,
                )?;
                return Ok::<Response, AppError>(
                    Json(LoginResponse { token, user, admin_path: None }).into_response(),
                );
            }

            let users = load_users_with_level_wechat(&state, &session.wechat_id).await?;
            let active_matches: Vec<User> =
                users.into_iter().filter(|u| u.is_active != 0).collect();
            if active_matches.is_empty() {
                WECHAT_OAUTH_SESSIONS.remove(code);
                return Err(AppError::Forbidden("账号已被禁用".to_string()));
            }
            #[cfg(feature = "commercial_plugins")]
            let merchant = crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, session.merchant_origin.as_deref()).await?;
            #[cfg(feature = "commercial_plugins")]
            let active_matches = crate::api::plugins::merchant_center::signup::filter_login_users(&state.db.pool, merchant, active_matches).await?;
            let non_admin_matches: Vec<User> = active_matches
                .iter()
                .filter(|u| u.role != "admin")
                .cloned()
                .collect();
            if non_admin_matches.is_empty() {
                WECHAT_OAUTH_SESSIONS.remove(code);
                return Err(AppError::Forbidden("不支持登录用户".to_string()));
            }
            let selected_uid = req
                .uid
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let mut user = if let Some(uid) = selected_uid {
                non_admin_matches
                    .into_iter()
                    .find(|u| u.uid == uid)
                    .ok_or_else(|| {
                        if active_matches.iter().any(|u| u.uid == uid && u.role == "admin") {
                            AppError::Forbidden("不支持登录用户".to_string())
                        } else {
                            AppError::BadRequest("所选账号与该微信不匹配".to_string())
                        }
                    })?
            } else if non_admin_matches.len() == 1 {
                let mut matches = non_admin_matches;
                matches.remove(0)
            } else {
                let candidates = non_admin_matches.iter().map(LoginCandidate::from).collect();
                return Ok(Json(LoginSelectResponse {
                    need_select: true,
                    candidates,
                })
                .into_response());
            };

            #[cfg(feature = "commercial_plugins")]
            let login_guard = begin_wechat_login_guard(&state, &headers, addr, &session, &user, merchant).await?;
            consume_wechat_session_code(code)?;
            clear_user_login_lockouts(
                &state,
                &user.uid,
                &user.username,
                Some(&user.email),
                user.mobile.as_deref(),
                None,
                Some(&raw_ip),
            );
            if settings.login.is_totp_action_enforced("login") && user.totp_enabled == 1 {
                #[cfg(feature = "commercial_plugins")]
                login_guard.commit().await?;
                let totp_ticket =
                    auth::totp::issue_totp_login_ticket(&user.id, &user.uid, &user.username, false);
                return Ok(Json(LoginTotpChallengeResponse {
                    require_totp: true,
                    totp_ticket,
                    uid: user.uid,
                    username: user.username,
                })
                .into_response());
            }
            if user.role == "admin" {
                crate::admin_permission::hydrate_user_admin_permissions(&state, &mut user).await?;
            }
            sanitize_user_for_client(&mut user);
            note_last_active_ip(&state, &user.id, &raw_ip);
            let token = auth::create_token(
                &user.id,
                &user.username,
                &user.role,
                &state.config.jwt_secret,
            )?;
            #[cfg(feature = "commercial_plugins")]
            login_guard.commit().await?;
            Ok(Json(LoginResponse { token, user, admin_path: None }).into_response())
        })
        .await;
        return match result {
            Ok(resp) => resp,
            Err(err) => err.into_response(),
        };
    }
    let site_settings = load_site_settings_for_admin_entry(&state).await;
    if let Err(err) = ensure_user_portal_open(&site_settings) {
        return err.into_response();
    }
    let Some((_, (jwt, exp, expected_nonce))) = state.login_codes.remove(code) else {
        return AppError::AuthFailed("登录兑换码无效或已使用".into()).into_response();
    };
    if std::time::Instant::now() > exp {
        return AppError::AuthFailed("登录兑换码已过期".into()).into_response();
    }
    let cookie_nonce = extract_oauth_browser_nonce(&headers);
    if cookie_nonce.as_deref().is_none_or(|c| !ct_eq_str(c, &expected_nonce)) {
        return AppError::AuthFailed("登录会话与当前浏览器不匹配，请重新登录".into())
            .into_response();
    }
    #[cfg(feature = "commercial_plugins")]
    {
        let claims = match auth::validate_token(&jwt, &state.config.jwt_secret) {
            Ok(claims) => claims,
            Err(err) => return err.into_response(),
        };
        let merchant = match crate::api::plugins::merchant_center::signup::login_domain_merchant(&state.db.pool, &headers, addr, None).await {
            Ok(merchant) => merchant,
            Err(err) => return err.into_response(),
        };
        let checked: AppResult<()> = async {
            let mut tx = crate::api::plugins::merchant_center::signup::begin_login_guard(&state.db.pool, &headers, addr, None, &claims.sub, merchant).await?;
            let role: String = sqlx::query_scalar("SELECT role FROM users WHERE id = $1").bind(&claims.sub).fetch_one(&mut *tx).await?;
            if role != claims.role { return Err(AppError::Conflict("账号权限已改变，请重新登录".into())); }
            tx.commit().await?;
            Ok(())
        }.await;
        if let Err(err) = checked { return err.into_response(); }
    }
    let settings = match get_all_settings(&state).await {
        Ok(s) => s,
        Err(err) => return err.into_response(),
    };
    let raw_ip = extract_client_ip(&headers, &addr);
    if let Err(err) = check_ip_blacklist(&settings.site, &raw_ip) {
        return err.into_response();
    }
    let claims = match auth::validate_token(&jwt, &state.config.jwt_secret) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    if claims.role == "admin" {
        return AppError::Forbidden("不支持登录用户".into()).into_response();
    }
    let user_row: Option<(String, String, String, Option<String>, i64, i64)> = match sqlx::query_as(&state.db.format_query(
        "SELECT uid, username, email, mobile, COALESCE(is_active, 1), COALESCE(totp_enabled, 0) FROM users WHERE id = ?",
    ))
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(row) => row,
        Err(err) => return AppError::from(err).into_response(),
    };
    let Some((uid, username, email, mobile, is_active, totp_enabled)) = user_row else {
        return AppError::NotFound("账号不存在".into()).into_response();
    };
    if is_active == 0 {
        return AppError::Forbidden("账号已被禁用".into()).into_response();
    }
    clear_user_login_lockouts(
        &state,
        &uid,
        &username,
        Some(&email),
        mobile.as_deref(),
        None,
        Some(&raw_ip),
    );
    if settings.login.is_totp_action_enforced("login") && totp_enabled == 1 {
        let totp_ticket =
            auth::totp::issue_totp_login_ticket(&claims.sub, &uid, &username, false);
        return Json(LoginTotpChallengeResponse {
            require_totp: true,
            totp_ticket,
            uid,
            username,
        })
        .into_response();
    }
    Json(ExchangeLoginCodeResponse { token: jwt }).into_response()
}

fn to_canonical_ip(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                std::net::IpAddr::V4(v4)
            } else {
                std::net::IpAddr::V6(v6)
            }
        }
        v4 => v4,
    }
}

/// 计算客户端 IP 在规则列表中命中的最大掩码长度（单 IP 为 32/128，CIDR 为 prefix_len），用于最长掩码匹配（LPM）
fn best_matching_prefix_len(client_ip: &str, entries: &[String]) -> Option<u8> {
    let parsed_ip: std::net::IpAddr = client_ip.trim().parse().ok()?;
    let client_ip_addr = to_canonical_ip(parsed_ip);
    entries
        .iter()
        .filter_map(|raw_item| {
            let item_str = raw_item.trim();
            if item_str.is_empty() {
                return None;
            }
            if let Some((ip_part, mask_part)) = item_str.split_once('/') {
                let net_ip: std::net::IpAddr = ip_part.trim().parse().ok()?;
                let prefix_len: u8 = mask_part.trim().parse().ok()?;
                let canonical_net = to_canonical_ip(net_ip);
                let effective_prefix = match (net_ip, canonical_net) {
                    (std::net::IpAddr::V6(_), std::net::IpAddr::V4(_)) => {
                        prefix_len.checked_sub(96)?
                    }
                    _ => prefix_len,
                };
                if ip_in_cidr(client_ip_addr, canonical_net, effective_prefix) {
                    Some(effective_prefix)
                } else {
                    None
                }
            } else {
                let listed: std::net::IpAddr = item_str.parse().ok()?;
                let canonical_listed = to_canonical_ip(listed);
                if client_ip_addr == canonical_listed {
                    Some(match client_ip_addr {
                        std::net::IpAddr::V4(_) => 32,
                        std::net::IpAddr::V6(_) => 128,
                    })
                } else {
                    None
                }
            }
        })
        .max()
}

/// 注册 IP 白名单：命中后不受黑名单与注册次数限制；若同时命中更精确的黑名单规则（LPM），以更精确的黑名单规则为准
pub(crate) fn registration_ip_whitelisted(site_settings: &SiteSettings, client_ip: &str) -> bool {
    if !site_settings.ip_whitelist_enabled || site_settings.ip_whitelist.is_empty() {
        return false;
    }
    let Some(wp) = best_matching_prefix_len(client_ip, &site_settings.ip_whitelist) else {
        return false;
    };
    if site_settings.ip_blacklist_enabled && !site_settings.ip_blacklist.is_empty() {
        if let Some(bp) = best_matching_prefix_len(client_ip, &site_settings.ip_blacklist) {
            if bp > wp {
                return false;
            }
        }
    }
    true
}

/// 检查 IP 是否在站点 IP 黑名单中（支持单 IP 及 CIDR 网段，遵循最长掩码匹配 LPM）
pub(crate) fn check_ip_blacklist(site_settings: &SiteSettings, client_ip: &str) -> AppResult<()> {
    if !site_settings.ip_blacklist_enabled || site_settings.ip_blacklist.is_empty() {
        return Ok(());
    }
    let Some(bp) = best_matching_prefix_len(client_ip, &site_settings.ip_blacklist) else {
        return Ok(());
    };
    if site_settings.ip_whitelist_enabled && !site_settings.ip_whitelist.is_empty() {
        if let Some(wp) = best_matching_prefix_len(client_ip, &site_settings.ip_whitelist) {
            if wp >= bp {
                return Ok(());
            }
        }
    }
    Err(AppError::Forbidden("当前 IP 已被限制".to_string()))
}

fn ip_in_cidr(ip: std::net::IpAddr, net_ip: std::net::IpAddr, prefix_len: u8) -> bool {
    match (ip, net_ip) {
        (std::net::IpAddr::V4(ip4), std::net::IpAddr::V4(net4)) => {
            if prefix_len > 32 {
                return false;
            }
            if prefix_len == 0 {
                return true;
            }
            let mask = u32::MAX.checked_shl(32 - prefix_len as u32).unwrap_or(0);
            (u32::from(ip4) & mask) == (u32::from(net4) & mask)
        }
        (std::net::IpAddr::V6(ip6), std::net::IpAddr::V6(net6)) => {
            if prefix_len > 128 {
                return false;
            }
            if prefix_len == 0 {
                return true;
            }
            let mask = u128::MAX.checked_shl(128 - prefix_len as u32).unwrap_or(0);
            (u128::from(ip6) & mask) == (u128::from(net6) & mask)
        }
        _ => false,
    }
}

/// 站点安全 IP 周期限制预检
async fn check_ip_window_rate_limit(
    state: &Arc<AppState>,
    settings: &AllSettings,
    ip: &str,
    days: i64,
    limit: i64,
) -> AppResult<()> {
    if registration_ip_whitelisted(&settings.site, ip) {
        return Ok(());
    }
    let window_start = DbTs::from_utc(Utc::now() - Duration::days(days));
    let sql = "SELECT COUNT(*) FROM users WHERE register_ip = ? AND role = 'user' AND created_at >= ?::timestamptz";
    let count: i64 = sqlx::query_scalar(&state.db.format_query(sql))
        .bind(ip)
        .bind(&window_start)
        .fetch_one(&state.db.pool)
        .await?;

    if count >= limit {
        return Err(AppError::Forbidden(format!(
            "{days} 天内注册次数已达上限 ({limit})"
        )));
    }
    Ok(())
}

/// IP 注册防刷：统一统计并拦截该 IP 下全部新建普通用户（用户名、邮箱、手机号、微信、Google）。
async fn check_ip_rate_limit(
    state: &Arc<AppState>,
    settings: &AllSettings,
    ip: &str,
) -> AppResult<()> {
    let reg = &settings.registration;
    let Some(daily_limit) = configured_ip_daily_limit(reg) else {
        return Ok(());
    };
    if registration_ip_whitelisted(&settings.site, ip) {
        return Ok(());
    }
    let (day_start, day_end) = today_bounds_db_ts(site_timedisplay(settings));
    let sql = "SELECT COUNT(*) FROM users WHERE register_ip = ? AND role = 'user' AND created_at >= ?::timestamptz AND created_at < ?::timestamptz";
    let count: i64 = sqlx::query_scalar(&state.db.format_query(sql))
        .bind(ip)
        .bind(&day_start)
        .bind(&day_end)
        .fetch_one(&state.db.pool)
        .await?;

    if count >= daily_limit {
        return Err(AppError::Forbidden(format!(
            "当日注册次数已达上限 ({})",
            daily_limit
        )));
    }

    if let Some((days, window_limit)) = configured_ip_window_limit(reg) {
        check_ip_window_rate_limit(state, settings, ip, days, window_limit).await?;
    }
    Ok(())
}

/// 基础邮箱语法校验（不施加严格防刷字符限制，供存量已绑定邮箱的找回密码/原邮箱换绑/取密使用）
pub(crate) fn validate_email_syntax(email: &str) -> AppResult<()> {
    let email = email.trim();
    if email.is_empty()
        || email.len() > 254
        || email.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(AppError::BadRequest("邮箱格式不正确".to_string()));
    }
    let parts: Vec<&str> = email.split('@').collect();
    if parts.len() != 2 {
        return Err(AppError::BadRequest("邮箱格式不正确".to_string()));
    }
    let local = parts[0];
    let domain = parts[1];
    if local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.starts_with('-')
        || domain.ends_with('-')
        || domain.contains("..")
    {
        return Err(AppError::BadRequest("邮箱格式不正确".to_string()));
    }
    Ok(())
}

/// 邮箱格式与防刷校验（用于新邮箱注册与绑定新邮箱；不看域名白名单）。
pub(crate) fn validate_email(reg: &RegistrationSettings, email: &str) -> AppResult<()> {
    let email = email.trim();
    validate_email_syntax(email)?;
    let local = email.split('@').next().unwrap_or("");

    if reg.email_validation_strict {
        if local.len() > 25 {
            return Err(AppError::BadRequest("邮箱地址过长".to_string()));
        }
        if !local.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(AppError::BadRequest(
                "邮箱地址仅允许数字、字母和下划线".to_string(),
            ));
        }
    }
    Ok(())
}

/// 匹配单条邮箱白名单规则（支持纯域名 `qq.com`、带 `@` 域名 `@qq.com`、子域通配 `*.edu.cn` 以及指定完整邮箱 `user@example.com`）
fn email_matches_whitelist_rule(email: &str, domain: &str, rule: &str) -> bool {
    let r = rule.trim();
    if r.is_empty() {
        return false;
    }
    if let Some(stripped) = r.strip_prefix('@') {
        let rule_domain = stripped.trim();
        return !rule_domain.is_empty() && domain.eq_ignore_ascii_case(rule_domain);
    }
    if r.contains('@') {
        return email.eq_ignore_ascii_case(r);
    }
    if let Some(suffix) = r.strip_prefix("*.") {
        let suffix = suffix.trim();
        if suffix.is_empty() || domain.len() <= suffix.len() {
            return false;
        }
        let dot_suffix = format!(".{}", suffix);
        return domain
            .to_ascii_lowercase()
            .ends_with(&dot_suffix.to_ascii_lowercase());
    }
    domain.eq_ignore_ascii_case(r)
}

/// 域名/邮箱白名单与 `+` 别名防刷（用于新邮箱注册与绑定新邮箱）。
/// 开关关闭时不按白名单拦截域名，但始终禁止 `+` 号子地址别名绕过同邮箱绑定上限；开关打开且名单为空时，没有任何域名可通过。
pub(crate) fn enforce_registration_email_whitelist(
    reg: &RegistrationSettings,
    email: &str,
) -> AppResult<()> {
    let email_trimmed = email.trim();
    let mut split = email_trimmed.splitn(2, '@');
    let local = split.next().unwrap_or("").trim();
    let domain = split.next().unwrap_or("").trim();
    if local.contains('+') {
        return Err(AppError::BadRequest(
            "不支持使用 + 号别名邮箱注册或绑定".to_string(),
        ));
    }
    if !reg.email_whitelist_enabled {
        return Ok(());
    }
    if domain.is_empty()
        || !reg
            .email_whitelist
            .iter()
            .any(|d| email_matches_whitelist_rule(email_trimmed, domain, d))
    {
        return Err(AppError::BadRequest(format!(
            "不支持 @{} 域名的邮箱注册",
            domain
        )));
    }
    Ok(())
}

/// 在事务内原子登记真实身份（邮箱/手机号/微信/Google）首次领奖或绑定记录。
/// 返回 `Ok(true)` 表示该真实身份历史首次登记（允许发放新客/受邀赠金）；
/// 返回 `Ok(false)` 表示该身份历史已存在于 `registration_gift_claims`（允许正常建号，但禁止发放新客及拉新奖励）。
pub(crate) async fn try_claim_identity_gift_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    identity_type: &str,
    raw_key: &str,
    user_id: &str,
    reward_kind: &str,
) -> AppResult<bool> {
    let key = match identity_type {
        "email" => {
            if !auth::contact::is_real_email(raw_key) {
                return Ok(true);
            }
            auth::contact::canonical_email(raw_key)
        }
        "mobile" => auth::contact::canonical_mobile_lenient(raw_key),
        "wechat" | "google" => raw_key.trim().to_string(),
        _ => return Ok(false),
    };
    if key.is_empty() {
        return Ok(true);
    }
    let res = sqlx::query(&db.format_query(
        "INSERT INTO registration_gift_claims (identity_type, identity_key, user_id, reward_kind) \
         VALUES (?, ?, ?, ?) ON CONFLICT (identity_type, identity_key) DO NOTHING",
    ))
    .bind(identity_type)
    .bind(&key)
    .bind(user_id)
    .bind(reward_kind)
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// 校验邀请人与当前新注册账号是否共享任一非空真实联系方式（防同人大小号互邀刷奖）
async fn is_same_contact_self_invite_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    inviter_id: &str,
    new_email: Option<&str>,
    new_mobile: Option<&str>,
    new_wechat_id: Option<&str>,
    new_google_id: Option<&str>,
) -> AppResult<bool> {
    let row: Option<(String, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as(&db.format_query(
            "SELECT COALESCE(email, ''), mobile, wechat_id, google_id FROM users WHERE id = ?",
        ))
        .bind(inviter_id)
        .fetch_optional(&mut **tx)
        .await?;
    let Some((inv_email, inv_mobile, inv_wechat, inv_google)) = row else {
        return Ok(false);
    };
    if let Some(ne) = new_email.filter(|e| auth::contact::is_real_email(e)) {
        if auth::contact::is_real_email(&inv_email)
            && auth::contact::canonical_email(&inv_email) == auth::contact::canonical_email(ne)
        {
            return Ok(true);
        }
    }
    if let Some(nm) = new_mobile.filter(|m| auth::contact::is_real_mobile(m)) {
        if let Some(im) = inv_mobile.as_deref().filter(|m| auth::contact::is_real_mobile(m)) {
            if auth::contact::canonical_mobile_lenient(im)
                == auth::contact::canonical_mobile_lenient(nm)
            {
                return Ok(true);
            }
        }
    }
    if let Some(nw) = new_wechat_id.map(str::trim).filter(|w| !w.is_empty()) {
        if let Some(iw) = inv_wechat.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
            if iw == nw {
                return Ok(true);
            }
        }
    }
    if let Some(ng) = new_google_id.map(str::trim).filter(|g| !g.is_empty()) {
        if let Some(ig) = inv_google.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
            if ig == ng {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// 检查当前客户端 IP 在唯一领奖窗口期内是否已领取过注册/受邀赠金
async fn has_ip_claimed_registration_gift_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    marketing: &crate::models::MarketingSettings,
    raw_ip: &str,
) -> AppResult<bool> {
    let ip = raw_ip.trim();
    if !marketing.gift_unique_ip || ip.is_empty() {
        return Ok(false);
    }
    let hours = if marketing.gift_unique_ip_hours > 0 {
        marketing.gift_unique_ip_hours
    } else {
        48
    };
    let window_start = DbTs::from_utc(Utc::now() - Duration::hours(hours));
    lock_key_tx(tx, db, &format!("ip_gift:{ip}")).await?;
    let already_gifted: bool = sqlx::query_scalar(&db.format_query(
        "SELECT EXISTS(SELECT 1 FROM users u JOIN recharge_records r ON r.user_id = u.id WHERE u.register_ip = ? AND u.created_at >= ?::timestamptz AND r.recharge_type IN ('gift', 'registration') AND r.amount > 0)",
    ))
    .bind(ip)
    .bind(&window_start)
    .fetch_one(&mut **tx)
    .await?;
    Ok(already_gifted)
}

/// 按营销配置与同 IP 去重规则解析本次注册赠送金额
async fn resolve_registration_gift_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &crate::db::Database,
    marketing: &crate::models::MarketingSettings,
    raw_ip: &str,
) -> AppResult<f64> {
    if !marketing.enable_registration_gift {
        return Ok(0.0);
    }
    if has_ip_claimed_registration_gift_tx(tx, db, marketing, raw_ip).await? {
        return Ok(0.0);
    }
    Ok(calc_gift_amount(marketing))
}

/// 计算注册赠送金额
fn calc_gift_amount(marketing: &crate::models::MarketingSettings) -> f64 {
    if !marketing.enable_registration_gift {
        return 0.0;
    }
    if marketing.gift_mode == "random" {
        const RANDOM_GIFT_SCALE: f64 = 1_000.0;
        let min = (marketing.min_amount.max(0.0) * RANDOM_GIFT_SCALE).round() as i64;
        let max = (marketing.max_amount.max(0.0) * RANDOM_GIFT_SCALE).round() as i64;
        let milli = if max > min {
            rand::thread_rng().gen_range(min..=max)
        } else {
            min
        };
        crate::money::round_money(milli as f64 / RANDOM_GIFT_SCALE)
    } else {
        crate::money::round_money(marketing.fixed_amount.max(0.0))
    }
}

/// 从邮箱前缀生成唯一用户名
async fn generate_unique_username(state: &Arc<AppState>, email: &str) -> AppResult<String> {
    let mut base = email.split('@').next().unwrap_or("user").to_string();
    // 过滤掉非字母数字和下划线的字符，确保合规
    base.retain(|c| c.is_ascii_alphanumeric() || c == '_');
    if base.is_empty() {
        base = "user".to_string();
    }
    if base.len() > 40 {
        base.truncate(40);
    }
    // 保证至少5位
    while base.len() < 5 {
        base.push_str(&rand::thread_rng().gen_range(0..10).to_string());
    }
    ensure_unique_username(state, &base).await
}

/// 确保用户名唯一（存在则追加随机后缀）
async fn ensure_unique_username(state: &Arc<AppState>, base: &str) -> AppResult<String> {
    let base_truncated: String = base.chars().take(40).collect();
    let mut current = base_truncated.clone();
    loop {
        let exists: bool = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT EXISTS(SELECT 1 FROM users WHERE username = ?)"),
        )
        .bind(&current)
        .fetch_one(&state.db.pool)
        .await?;
        if !exists {
            return Ok(current);
        }
        let suffix: String = (0..4)
            .map(|_| rand::thread_rng().gen_range(0..10).to_string())
            .collect();
        // 恢复下划线拼接
        current = format!("{}_{}", base_truncated, suffix);
    }
}

static CONSUMED_OAUTH_STATES: std::sync::LazyLock<
    dashmap::DashMap<String, std::time::Instant>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

/// 一次性消费 OAuth state（防重放攻击）；首次消费返回 true，重复消费返回 false
fn consume_oauth_state_once(state: &str) -> bool {
    let now = std::time::Instant::now();
    if CONSUMED_OAUTH_STATES.len() > 4096 {
        CONSUMED_OAUTH_STATES.retain(|_, exp| *exp > now);
    }
    let ttl = std::time::Duration::from_secs((OAUTH_STATE_TTL_SECS + 60) as u64);
    match CONSUMED_OAUTH_STATES.entry(state.to_string()) {
        dashmap::mapref::entry::Entry::Occupied(mut occ) => {
            if *occ.get() > now {
                false
            } else {
                occ.insert(now + ttl);
                true
            }
        }
        dashmap::mapref::entry::Entry::Vacant(vac) => {
            vac.insert(now + ttl);
            true
        }
    }
}

/// 生成 OAuth CSRF 防伪 state（HMAC 签名 + 随机 nonce，可嵌入邀请参数）
/// 格式: {provider}_{unix_timestamp}_{nonce6}_{invite_hex_or_-}_{hmac_hex16}
#[cfg(test)]
pub(crate) fn generate_oauth_state(
    secret: &str,
    provider: &str,
    aff: Option<&str>,
    team: Option<&str>,
    timezone: Option<&str>,
    origin: Option<&str>,
) -> String {
    generate_oauth_state_with_intent(secret, provider, aff, team, timezone, origin, None)
}

#[cfg(test)]
pub(crate) fn generate_oauth_state_with_intent(
    secret: &str,
    provider: &str,
    aff: Option<&str>,
    team: Option<&str>,
    timezone: Option<&str>,
    origin: Option<&str>,
    intent: Option<&str>,
) -> String {
    generate_oauth_state_with_merchant(secret, provider, aff, team, timezone, origin, intent, None)
}

fn generate_oauth_state_with_merchant(
    secret: &str, provider: &str, aff: Option<&str>, team: Option<&str>, timezone: Option<&str>,
    origin: Option<&str>, intent: Option<&str>, merchant: Option<&str>,
) -> String {
    let ts = Utc::now().timestamp();
    let nonce = format!("{:06x}", rand::thread_rng().gen::<u32>() & 0x00ff_ffff);
    let invite = encode_invite_payload_with_intent(aff, team, timezone, origin, intent, merchant);
    let payload = format!("oauth:{}:{}:{}:{}", provider, ts, nonce, invite);
    type HmacSha256 = Hmac<Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC key length is always valid");
    mac.update(payload.as_bytes());
    let sig = hex::encode(mac.finalize().into_bytes());
    format!("{}_{}_{}_{}_{}", provider, ts, nonce, invite, &sig[..16])
}

/// 校验登录 OAuth state；成功返回 (aff, team, timezone, origin)。兼容旧版三段/四段式 state。
#[cfg(test)]
pub(crate) fn verify_oauth_state(
    secret: &str,
    expected_provider: &str,
    state: &str,
) -> Option<(
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
)> {
    let (aff, team, tz, origin, _) =
        verify_oauth_state_with_intent(secret, expected_provider, state)?;
    Some((aff, team, tz, origin))
}

#[cfg(test)]
pub(crate) fn verify_oauth_state_with_intent(
    secret: &str,
    expected_provider: &str,
    state: &str,
) -> Option<(
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
)> {
    let (aff, team, tz, origin, intent, _) = verify_oauth_state_with_merchant(secret, expected_provider, state)?;
    Some((aff, team, tz, origin, intent))
}

fn verify_oauth_state_with_merchant(
    secret: &str, expected_provider: &str, state: &str,
) -> Option<(Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>)> {
    let parts: Vec<&str> = state.split('_').collect();
    let (provider, ts_str, nonce_opt, invite, sig) = match parts.as_slice() {
        [p, ts, s] if s.len() == 16 => (*p, *ts, None, "-", *s), // 旧三段格式
        [p, ts, inv, s] if s.len() == 16 => (*p, *ts, None, *inv, *s), // 旧四段格式
        [p, ts, n, inv, s] if s.len() == 16 && !n.is_empty() => (*p, *ts, Some(*n), *inv, *s),
        _ => return None,
    };
    if provider != expected_provider {
        return None;
    }
    let Ok(ts) = ts_str.parse::<i64>() else {
        return None;
    };
    let now = Utc::now().timestamp();
    if ts > now + 30 || now - ts > OAUTH_STATE_TTL_SECS {
        return None;
    }
    let payload = if let Some(nonce) = nonce_opt {
        format!("oauth:{}:{}:{}:{}", provider, ts, nonce, invite)
    } else if invite == "-" && parts.len() == 3 {
        // 旧格式签名载荷
        format!("oauth:{}:{}", provider, ts)
    } else {
        format!("oauth:{}:{}:{}", provider, ts, invite)
    };
    type HmacSha256 = Hmac<Sha256>;
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return None;
    };
    mac.update(payload.as_bytes());
    let expected_sig = hex::encode(mac.finalize().into_bytes());
    if !ct_eq_str(sig, &expected_sig[..16]) {
        return None;
    }
    if !consume_oauth_state_once(state) {
        return None;
    }
    Some(decode_invite_payload_with_intent(invite))
}

/// 生成绑定/验证场景的 OAuth state
/// 格式: {action}_{provider}_{user_id}_{ts}_{nonce6}_{origin_hex_or_-}_{hmac16}
pub(crate) fn generate_oauth_bind_state(
    secret: &str,
    action: &str,
    provider: &str,
    user_id: &str,
    origin: Option<&str>,
) -> String {
    let ts = Utc::now().timestamp();
    let nonce = format!("{:06x}", rand::thread_rng().gen::<u32>() & 0x00ff_ffff);
    let norm_origin = origin
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_origin)
        .unwrap_or_default();
    let origin_hex = if norm_origin.is_empty() {
        "-".to_string()
    } else {
        hex::encode(norm_origin.as_bytes())
    };
    let payload = format!(
        "oauth:{}:{}:{}:{}:{}:{}",
        action, provider, user_id, ts, nonce, origin_hex
    );
    type HmacSha256 = Hmac<Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC key length is always valid");
    mac.update(payload.as_bytes());
    let sig = hex::encode(mac.finalize().into_bytes());
    format!(
        "{}_{}_{}_{}_{}_{}_{}",
        action,
        provider,
        user_id,
        ts,
        nonce,
        origin_hex,
        &sig[..16]
    )
}

/// 校验绑定/验证 OAuth state，成功返回 (action, provider, user_id, origin)
pub(crate) fn verify_oauth_bind_state(
    secret: &str,
    state: &str,
) -> Option<(String, String, String, Option<String>)> {
    for action in ["bind", "verify"] {
        for provider in ["wechat", "google"] {
            let prefix = format!("{}_{}_", action, provider);
            let Some(rest) = state.strip_prefix(&prefix) else {
                continue;
            };
            let parts: Vec<&str> = rest.split('_').collect();
            let (user_id, ts_str, nonce_opt, origin_hex, sig) = match parts.as_slice() {
                [u, ts, s] if s.len() == 16 => (*u, *ts, None, "-", *s),
                [u, ts, orig, s] if s.len() == 16 => (*u, *ts, None, *orig, *s),
                [u, ts, n, orig, s] if s.len() == 16 && !n.is_empty() => {
                    (*u, *ts, Some(*n), *orig, *s)
                }
                _ => continue,
            };
            if user_id.is_empty() || sig.len() != 16 {
                continue;
            }
            let Ok(ts) = ts_str.parse::<i64>() else {
                continue;
            };
            let now = Utc::now().timestamp();
            if ts > now + 30 || now - ts > OAUTH_STATE_TTL_SECS {
                continue;
            }
            let payload = if let Some(nonce) = nonce_opt {
                format!(
                    "oauth:{}:{}:{}:{}:{}:{}",
                    action, provider, user_id, ts, nonce, origin_hex
                )
            } else if origin_hex == "-" && parts.len() == 3 {
                format!("oauth:{}:{}:{}:{}", action, provider, user_id, ts)
            } else {
                format!("oauth:{}:{}:{}:{}:{}", action, provider, user_id, ts, origin_hex)
            };
            type HmacSha256 = Hmac<Sha256>;
            let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
                continue;
            };
            mac.update(payload.as_bytes());
            let expected_sig = hex::encode(mac.finalize().into_bytes());
            if !ct_eq_str(sig, &expected_sig[..16]) {
                continue;
            }
            if !consume_oauth_state_once(state) {
                return None;
            }
            let origin = if origin_hex.is_empty() || origin_hex == "-" {
                None
            } else {
                hex::decode(origin_hex).ok().and_then(|b| String::from_utf8(b).ok())
            };
            return Some((
                action.to_string(),
                provider.to_string(),
                user_id.to_string(),
                origin,
            ));
        }
    }
    None
}

/// 手机号/邮箱换绑第 1 步安全验证通过后签发的短时凭证有效期（10 分钟）
pub(crate) const REBIND_TICKET_TTL_SECS: i64 = 10 * 60;

/// 生成换绑第 1 步 HMAC-SHA256 短时凭证，返回 `(ticket, ticket_id)`
pub(crate) fn generate_rebind_ticket(
    secret: &str,
    channel: &str,
    user_id: &str,
    old_contact: &str,
) -> (String, String) {
    let ts = Utc::now().timestamp();
    let nonce = format!("{:08x}", rand::thread_rng().gen::<u32>());
    let user_hex = hex::encode(user_id.as_bytes());
    let contact_hex = hex::encode(old_contact.as_bytes());
    let payload = format!("rebind_v1:{channel}:{user_hex}:{contact_hex}:{ts}:{nonce}");
    type HmacSha256 = Hmac<Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC key length is always valid");
    mac.update(payload.as_bytes());
    let sig = hex::encode(mac.finalize().into_bytes());
    let ticket = format!(
        "rb1.{channel}.{user_hex}.{contact_hex}.{ts}.{nonce}.{}",
        &sig[..32]
    );
    let ticket_id = format!("{channel}:{user_id}:{ts}:{nonce}");
    (ticket, ticket_id)
}

/// 纯函数校验换绑凭证签名、归属用户、渠道、当前已绑定号码/邮箱快照与 10 分钟有效期，成功返回 `ticket_id`
pub(crate) fn verify_rebind_ticket_hmac(
    secret: &str,
    ticket: &str,
    expected_user_id: &str,
    expected_channel: &str,
    expected_old_contact: &str,
) -> AppResult<String> {
    let parts: Vec<&str> = ticket.trim().split('.').collect();
    let ["rb1", channel, user_hex, contact_hex, ts_str, nonce, sig] = parts.as_slice() else {
        return Err(AppError::BadRequest(
            "原账号验证凭证无效，请重新验证".to_string(),
        ));
    };
    if *channel != expected_channel || sig.len() != 32 || nonce.is_empty() {
        return Err(AppError::BadRequest(
            "原账号验证凭证无效，请重新验证".to_string(),
        ));
    }
    let Ok(ts) = ts_str.parse::<i64>() else {
        return Err(AppError::BadRequest(
            "原账号验证凭证无效，请重新验证".to_string(),
        ));
    };
    let now = Utc::now().timestamp();
    if ts > now + 30 || now - ts > REBIND_TICKET_TTL_SECS {
        return Err(AppError::BadRequest(
            "原账号安全验证已超时（有效期 10 分钟），请重新验证".to_string(),
        ));
    }
    let payload = format!("rebind_v1:{channel}:{user_hex}:{contact_hex}:{ts}:{nonce}");
    type HmacSha256 = Hmac<Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC key length is always valid");
    mac.update(payload.as_bytes());
    let expected_sig = hex::encode(mac.finalize().into_bytes());
    if !ct_eq_str(sig, &expected_sig[..32]) {
        return Err(AppError::BadRequest(
            "原账号验证凭证签名无效，请重新验证".to_string(),
        ));
    }
    let decoded_uid = hex::decode(user_hex)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    if !ct_eq_str(&decoded_uid, expected_user_id) {
        return Err(AppError::BadRequest(
            "原账号验证凭证与当前登录账号不匹配，请重新验证".to_string(),
        ));
    }
    let decoded_contact = hex::decode(contact_hex)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    if !ct_eq_str(&decoded_contact, expected_old_contact) {
        return Err(AppError::BadRequest(
            "原账号绑定信息已发生变更，请重新验证".to_string(),
        ));
    }
    Ok(format!("{channel}:{expected_user_id}:{ts}:{nonce}"))
}

/// 综合校验换绑凭证（HMAC 签名 + TTL + 原绑定快照 + 内存单次作废表）
pub(crate) fn verify_rebind_ticket(
    state: &Arc<AppState>,
    ticket: &str,
    expected_user_id: &str,
    expected_channel: &str,
    expected_old_contact: &str,
) -> AppResult<String> {
    let ticket_id = verify_rebind_ticket_hmac(
        &state.config.jwt_secret,
        ticket,
        expected_user_id,
        expected_channel,
        expected_old_contact,
    )?;
    state
        .rate_limiter
        .check_rebind_ticket_not_consumed(&ticket_id)
        .map_err(AppError::BadRequest)?;
    Ok(ticket_id)
}

/// 公开接口：为前端扫码登录签发 HMAC OAuth state（禁止前端自造；可嵌入 aff/team/origin，并下发浏览器会话防伪 Cookie）
pub async fn oauth_state(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let result = (async {
        let provider = params.get("provider").map(|s| s.as_str()).unwrap_or("");
        if provider != "wechat" && provider != "google" {
            return Err(AppError::BadRequest(
                "provider 仅支持 wechat 或 google".to_string(),
            ));
        }
        let settings = get_all_settings(&state).await?;
        ensure_user_portal_open(&settings.site)?;
        let raw_ip = extract_client_ip(&headers, &peer);
        check_ip_blacklist(&settings.site, &raw_ip)?;
        if provider == "wechat" && !settings.login.enable_wechat_login {
            return Err(AppError::Forbidden("微信登录未开启".to_string()));
        }
        if provider == "google" && !settings.login.enable_google_login {
            return Err(AppError::Forbidden("谷歌登录未开启".to_string()));
        }
        let callback_domain = if provider == "wechat" {
            settings
                .wechat_oauth
                .as_ref()
                .map(|w| w.callback_domain.as_str())
        } else {
            None
        };
        let aff = pick_nonempty_param(&params, "aff");
        let team = pick_nonempty_param(&params, "team");
        let timezone = pick_nonempty_param(&params, "timezone");
        let intent = pick_nonempty_param(&params, "intent");
        if matches!(intent.as_deref(), Some("register" | "merchant_register")) {
            let reg_provider = if provider == "wechat" {
                OAuthRegProvider::Wechat
            } else {
                OAuthRegProvider::Google
            };
            ensure_oauth_registration_allowed(
                &settings.site,
                &settings.registration,
                reg_provider,
                Some("register"),
                false,
            )?;
        }
        let req_base = get_base_url_from_req(&headers, &state.config.base_url);
        #[cfg(feature = "commercial_plugins")]
        let merchant_origin = requested_merchant_oauth_origin(&state.db.pool, &headers, peer, params.get("origin").map(String::as_str)).await?;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_origin: Option<String> = { let _ = peer; None };
        let origin = merchant_origin.or_else(|| resolve_trusted_oauth_origin_with_site(
            params.get("origin").map(|s| s.as_str()).filter(|s| !s.is_empty()),
            &req_base,
            &state.config.base_url,
            callback_domain,
            Some(&settings.site),
        ))
        .unwrap_or(req_base);
        let merchant = merchant_from_query_or_cookie(&headers, &params);
        let state_val = generate_oauth_state_with_merchant(
            &state.config.jwt_secret,
            provider,
            aff.as_deref(),
            team.as_deref(),
            timezone.as_deref(),
            Some(&origin),
            intent.as_deref(),
            merchant.as_deref(),
        );
        let (_browser_nonce, set_nonce_cookie) = ensure_oauth_browser_nonce(&headers);
        bind_state_browser_nonce(&state_val, &_browser_nonce);
        Ok::<_, AppError>((state_val, set_nonce_cookie))
    })
    .await;

    match result {
        Ok((state_val, set_cookie)) => attach_oauth_nonce_cookie(
            Json(serde_json::json!({ "state": state_val })).into_response(),
            &set_cookie,
        ),
        Err(err) => err.into_response(),
    }
}

#[cfg(test)]
mod registration_ip_list_tests {
    use super::{check_ip_blacklist, registration_ip_whitelisted};
    use crate::api::settings::default_site_settings;
    use crate::models::SiteSettings;

    fn site(
        blacklist: &[&str],
        whitelist: &[&str],
        black_on: bool,
        white_on: bool,
    ) -> SiteSettings {
        let mut settings = default_site_settings();
        settings.ip_blacklist_enabled = black_on;
        settings.ip_blacklist = blacklist.iter().map(|s| (*s).to_string()).collect();
        settings.ip_whitelist_enabled = white_on;
        settings.ip_whitelist = whitelist.iter().map(|s| (*s).to_string()).collect();
        settings
    }

    #[test]
    fn whitelist_exact_and_cidr_skip_blacklist() {
        let settings = site(
            &["10.0.0.0/8", "1.2.3.4"],
            &["10.1.2.3", "192.168.1.0/24"],
            true,
            true,
        );
        assert!(check_ip_blacklist(&settings, "10.1.2.3").is_ok());
        assert!(check_ip_blacklist(&settings, "192.168.1.50").is_ok());
        assert!(check_ip_blacklist(&settings, "10.9.9.9").is_err());
        assert!(check_ip_blacklist(&settings, "1.2.3.4").is_err());
    }

    #[test]
    fn whitelist_off_does_not_exempt() {
        let settings = site(&["10.0.0.8"], &["10.0.0.8"], true, false);
        assert!(check_ip_blacklist(&settings, "10.0.0.8").is_err());
    }

    #[test]
    fn builtin_whitelist_opens_last_octet_only() {
        let settings = crate::api::settings::default_site_settings();
        assert!(registration_ip_whitelisted(&settings, "10.0.0.8"));
        assert!(registration_ip_whitelisted(&settings, "192.168.1.8"));
        assert!(registration_ip_whitelisted(&settings, "172.16.0.8"));
        assert!(registration_ip_whitelisted(&settings, "127.0.0.1"));
        assert!(registration_ip_whitelisted(&settings, "127.0.0.8"));
        assert!(!registration_ip_whitelisted(&settings, "10.0.1.1"));
        assert!(!registration_ip_whitelisted(&settings, "192.168.2.1"));
        assert!(!registration_ip_whitelisted(&settings, "172.16.1.1"));
        assert!(!registration_ip_whitelisted(&settings, "127.0.1.1"));
    }

    #[test]
    fn empty_whitelist_does_not_exempt() {
        let mut settings = crate::api::settings::default_site_settings();
        settings.ip_whitelist_enabled = true;
        settings.ip_whitelist.clear();
        assert!(!registration_ip_whitelisted(&settings, "192.168.1.20"));
        settings.ip_whitelist_enabled = false;
        assert!(!registration_ip_whitelisted(&settings, "10.0.0.8"));
    }

    #[test]
    fn disabled_whitelist_with_entries_stays_off() {
        let settings = site(&[], &["10.0.0.8"], false, false);
        assert!(!registration_ip_whitelisted(&settings, "10.0.0.8"));
    }

    #[test]
    fn mapped_ipv6_matches_v4_whitelist() {
        let settings = site(&[], &["127.0.0.1"], false, true);
        assert!(registration_ip_whitelisted(&settings, "::ffff:127.0.0.1"));
        assert!(!registration_ip_whitelisted(&settings, "10.0.0.1"));
    }

    #[test]
    fn more_specific_blacklist_overrides_broader_whitelist() {
        // 白名单放行 192.168.1.0/24，但黑名单单独封禁 192.168.1.50（/32 > /24）
        let settings = site(&["192.168.1.50"], &["192.168.1.0/24"], true, true);
        assert!(!registration_ip_whitelisted(&settings, "192.168.1.50"));
        assert!(check_ip_blacklist(&settings, "192.168.1.50").is_err());
        assert!(registration_ip_whitelisted(&settings, "192.168.1.8"));
        assert!(check_ip_blacklist(&settings, "192.168.1.8").is_ok());
    }

    #[test]
    fn ip_rate_limit_strictly_follows_security_switch() {
        use super::{configured_ip_daily_limit, configured_ip_window_limit};
        use crate::models::RegistrationSettings;

        let mut reg = RegistrationSettings::default();
        assert!(reg.ip_rate_limit_enabled);
        assert_eq!(configured_ip_daily_limit(&reg), Some(3));
        assert_eq!(configured_ip_window_limit(&reg), Some((30, 10)));

        reg.ip_rate_limit_enabled = false;
        assert_eq!(configured_ip_daily_limit(&reg), None);
        assert_eq!(configured_ip_window_limit(&reg), None);

        reg.ip_rate_limit_enabled = true;
        reg.ip_daily_limit = 8;
        reg.ip_window_days = 30;
        reg.ip_window_limit = 50;
        assert_eq!(configured_ip_daily_limit(&reg), Some(8));
        assert_eq!(configured_ip_window_limit(&reg), Some((30, 50)));
    }
}

#[cfg(test)]
mod email_whitelist_tests {
    use super::{enforce_registration_email_whitelist, validate_email};
    use crate::models::RegistrationSettings;

    fn whitelist_on(domains: &[&str]) -> RegistrationSettings {
        RegistrationSettings {
            email_whitelist_enabled: true,
            email_whitelist: domains.iter().map(|s| (*s).to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn registration_rejects_domain_outside_list() {
        let reg = whitelist_on(&["qq.com", "163.com"]);
        assert!(enforce_registration_email_whitelist(&reg, "a@gmail.com").is_err());
        assert!(enforce_registration_email_whitelist(&reg, "a@qq.com").is_ok());
        assert!(enforce_registration_email_whitelist(&reg, "a@QQ.COM").is_ok());
    }

    #[test]
    fn existing_account_mail_ignores_whitelist() {
        let reg = whitelist_on(&["qq.com"]);
        assert!(validate_email(&reg, "old.user@gmail.com").is_ok());
    }

    #[test]
    fn google_email_binds_only_when_account_email_is_placeholder() {
        use super::unbound_email_from_google;
        assert_eq!(
            unbound_email_from_google("", Some("User@gmail.com")).as_deref(),
            Some("User@gmail.com")
        );
        assert_eq!(
            unbound_email_from_google("g_1@tokensbyte.local", Some("User@gmail.com")).as_deref(),
            Some("User@gmail.com")
        );
        assert_eq!(
            unbound_email_from_google("kept@qq.com", Some("User@gmail.com")).as_deref(),
            None
        );
        assert_eq!(unbound_email_from_google("", None).as_deref(), None);
        assert_eq!(
            unbound_email_from_google("", Some("g_9@tokensbyte.local")).as_deref(),
            None
        );
    }

    #[test]
    fn disabled_allows_any_domain_empty_list_blocks() {
        let mut reg = whitelist_on(&["qq.com"]);
        reg.email_whitelist_enabled = false;
        assert!(enforce_registration_email_whitelist(&reg, "a@gmail.com").is_ok());
        reg.email_whitelist_enabled = true;
        reg.email_whitelist.clear();
        assert!(enforce_registration_email_whitelist(&reg, "a@gmail.com").is_err());
    }

    #[test]
    fn supports_at_prefix_wildcard_and_exact_email() {
        let reg = whitelist_on(&["@163.com", "*.edu.cn", "vip@custom.org"]);
        assert!(enforce_registration_email_whitelist(&reg, "user@163.com").is_ok());
        assert!(enforce_registration_email_whitelist(&reg, "stu@tsinghua.edu.cn").is_ok());
        assert!(enforce_registration_email_whitelist(&reg, "stu@edu.cn").is_err());
        assert!(enforce_registration_email_whitelist(&reg, "VIP@custom.org").is_ok());
        assert!(enforce_registration_email_whitelist(&reg, "other@custom.org").is_err());
    }

    #[test]
    fn rejects_plus_alias_and_malformed_emails() {
        let mut reg = whitelist_on(&["gmail.com", "qq.com"]);
        assert!(enforce_registration_email_whitelist(&reg, "user+1@gmail.com").is_err());
        reg.email_whitelist_enabled = false;
        assert!(enforce_registration_email_whitelist(&reg, "user+tag@qq.com").is_err());

        assert!(validate_email(&reg, "@qq.com").is_err());
        assert!(validate_email(&reg, "user@").is_err());
        assert!(validate_email(&reg, "user@localhost").is_err());
        assert!(validate_email(&reg, "a@b@qq.com").is_err());
        assert!(validate_email(&reg, "user name@qq.com").is_err());
    }
}

#[cfg(test)]
mod client_ip_header_tests {
    use super::parse_client_ip_from_headers;
    use axum::http::{HeaderMap, HeaderName, HeaderValue};

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn inner_nginx_docker_hop_does_not_hide_visitor() {
        let h = headers(&[
            ("x-real-ip", "172.18.0.1"),
            ("x-forwarded-for", "203.0.113.8, 172.18.0.1"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("203.0.113.8"));
    }

    #[test]
    fn mapped_docker_hop_is_skipped() {
        let h = headers(&[
            ("x-real-ip", "::ffff:172.18.0.1"),
            ("x-forwarded-for", "203.0.113.8, ::ffff:172.18.0.1"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("203.0.113.8"));
    }

    #[test]
    fn public_x_real_ip_wins_over_spoofed_leftmost() {
        let h = headers(&[
            ("x-real-ip", "203.0.113.8"),
            ("x-forwarded-for", "1.2.3.4, 203.0.113.8"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("203.0.113.8"));
    }

    #[test]
    fn office_lan_behind_docker_hop_is_kept() {
        let h = headers(&[
            ("x-real-ip", "172.18.0.1"),
            ("x-forwarded-for", "192.168.1.20, 172.18.0.1"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("192.168.1.20"));
    }

    #[test]
    fn xff_rightmost_ignores_client_spoof() {
        let h = headers(&[("x-forwarded-for", "1.2.3.4, 203.0.113.9")]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("203.0.113.9"));
    }

    #[test]
    fn single_proxy_office_ip_stays() {
        let h = headers(&[("x-real-ip", "10.0.0.8")]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("10.0.0.8"));
    }

    #[test]
    fn untrusted_cf_header_does_not_override_real_ip() {
        let h = headers(&[
            ("cf-connecting-ip", "10.0.0.1"),
            ("x-real-ip", "203.0.113.8"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("203.0.113.8"));
    }

    #[test]
    fn docker_192_bridge_hop_extracts_real_public_ip() {
        let h = headers(&[
            ("x-real-ip", "192.168.96.1"),
            ("x-forwarded-for", "198.51.100.84, 192.168.96.1"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("198.51.100.84"));
    }

    #[test]
    fn docker_10_bridge_hop_extracts_real_public_ip() {
        let h = headers(&[
            ("x-real-ip", "10.0.0.1"),
            ("x-forwarded-for", "198.51.100.84, 10.0.0.1"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("198.51.100.84"));
    }

    #[test]
    fn spoofed_x_real_ip_cannot_override_proxy_appended_xff() {
        let h = headers(&[
            ("x-real-ip", "8.8.8.8"),
            ("x-forwarded-for", "1.2.3.4, 203.0.113.9, 172.18.0.1"),
        ]);
        assert_eq!(parse_client_ip_from_headers(&h), Some("203.0.113.9"));
    }
}

#[cfg(test)]
mod regular_signup_rewards_tests {
    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn registration_code_must_remain_valid_after_transaction_wait() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql("CREATE TEMP TABLE verification_codes (id BIGSERIAL PRIMARY KEY, email TEXT, phone TEXT, code TEXT, purpose TEXT, attempts BIGINT, created_at TIMESTAMPTZ DEFAULT now(), expires_at TIMESTAMPTZ) ON COMMIT DROP; INSERT INTO verification_codes (email, phone, code, purpose, attempts, expires_at) VALUES ('expiry@example.test', '', '123456', 'register', 0, clock_timestamp() + INTERVAL '1 second'), ('', '13800138000', '123456', 'register', 0, clock_timestamp() + INTERVAL '1 second')").execute(&mut *tx).await.unwrap();
        sqlx::query("SELECT pg_sleep(1.1)").execute(&mut *tx).await.unwrap();
        assert!(super::consume_registration_code_tx(&mut tx, "expiry@example.test", "123456", true).await.is_err());
        assert!(super::consume_registration_code_tx(&mut tx, "13800138000", "123456", false).await.is_err());
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM verification_codes").fetch_one(&mut *tx).await.unwrap();
        assert_eq!(count, 2);
    }

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_SIGNUP_HTTP_TEST_URL"]
    async fn migrated_signup_http_resolves_domain_code_and_inviter() {
        let url = std::env::var("MERCHANT_SIGNUP_HTTP_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_signup_http_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        sqlx::query("INSERT INTO settings (key, value) VALUES ('registration_settings', $1), ('marketing_settings', $2) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value")
            .bind(r#"{"enable_username_registration":true,"enable_email_registration":true,"enable_mobile_registration":true,"ip_rate_limit_enabled":false}"#)
            .bind(r#"{"enable_registration_gift":true,"gift_unique_ip":false,"gift_mode":"fixed","fixed_amount":2.0}"#).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO settings (key, value) VALUES ('login_settings', '{\"enable_username_login\":true,\"enable_email_login\":true,\"enable_mobile_login\":true,\"enable_wechat_login\":true,\"enable_google_login\":true}'), ('google_oauth', '{\"client_id\":\"test-client\",\"client_secret\":\"test-secret\"}') ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO user_levels (name, group_key) VALUES ('Merchant', 'merchant') ON CONFLICT (group_key) DO NOTHING").execute(&pool).await.unwrap();
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO plugin_configs (plugin_name, config_key, config_value) VALUES ('merchant_center', 'merchant_settings', $1) ON CONFLICT (plugin_name, config_key) DO UPDATE SET config_value = EXCLUDED.config_value")
            .bind(r#"{"user_group":"merchant","signup_gift":0.75}"#).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id) VALUES ('signup-owner-a', '912001', 'signup_owner_a', 'ownera@signup.test', 'unused', 0), ('signup-owner-b', '912002', 'signup_owner_b', 'ownerb@signup.test', 'unused', 0)").execute(&pool).await.unwrap();
        let a: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status) VALUES ('signup-owner-a', 'SIGNUPA', 'A', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let b: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status) VALUES ('signup-owner-b', 'SIGNUPB', 'B', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id) VALUES ('signup-inviter', '912003', 'signup_inviter', 'inviter@signup.test', 'unused', $1)").bind(a).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_domains (merchant_id, domain, verify_token, status) VALUES ($1, 'merchant-a.test', 'verified-test', 1)").bind(a).execute(&pool).await.unwrap();
        let service_pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).after_connect(|conn, _| Box::pin(async move {
            sqlx::query("SET default_transaction_isolation TO 'repeatable read'").execute(conn).await?; Ok(())
        })).connect(&url).await.unwrap();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: service_pool },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: "signup-test".into(), encryption_key: String::new(), default_user_quota: 3.0, register_enabled: true, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let app = crate::api::build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api/v1/auth", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut users_barrier = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE users IN ACCESS EXCLUSIVE MODE").execute(&mut *users_barrier).await.unwrap();
        let request = client.post(format!("{base}/register")).header(reqwest::header::HOST, "late-signup.test").json(&serde_json::json!({"username":"latebuyer", "password":"validpassword"}));
        let registration = tokio::spawn(async move { request.send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT EXISTS(SELECT 1 FROM users WHERE username%')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        let mut domain_writer = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('merchant_domain_ownership', 0))").execute(&mut *domain_writer).await.unwrap();
        sqlx::query("INSERT INTO mc_domains (merchant_id, domain, verify_token, status) VALUES ($1, 'late-signup.test', 'verified-test', 1)").bind(a).execute(&mut *domain_writer).await.unwrap();
        users_barrier.commit().await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared(hashtextextended%')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        domain_writer.commit().await.unwrap();
        assert_eq!(registration.await.unwrap(), reqwest::StatusCode::OK);
        let late: (i64, f64, f64, String) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE username = 'latebuyer'").fetch_one(&pool).await.unwrap();
        assert_eq!(late, (a, 0.0, 0.75, "merchant".into()));
        super::save_verification_code(&state, "late@signup.test", "", "123456", "register").await.unwrap();
        super::save_verification_code(&state, "", "13800138001", "123456", "register").await.unwrap();
        for (path, host, body, column, contact) in [
            ("register-email", "late-email.test", serde_json::json!({"email":"late@signup.test", "code":"123456", "password":"validpassword"}), "email", "late@signup.test"),
            ("register-mobile", "late-mobile.test", serde_json::json!({"mobile":"13800138001", "code":"123456", "password":"validpassword"}), "mobile", "13800138001"),
        ] {
            let mut users_barrier = pool.begin().await.unwrap();
            sqlx::query("LOCK TABLE users IN ACCESS EXCLUSIVE MODE").execute(&mut *users_barrier).await.unwrap();
            let request = client.post(format!("{base}/{path}")).header(reqwest::header::HOST, host).json(&body);
            let registration = tokio::spawn(async move { request.send().await.unwrap().status() });
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT COUNT(*) FROM users WHERE%')").fetch_one(&pool).await.unwrap();
                    if waiting { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.unwrap();
            let mut domain_writer = pool.begin().await.unwrap();
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('merchant_domain_ownership', 0))").execute(&mut *domain_writer).await.unwrap();
            sqlx::query("INSERT INTO mc_domains (merchant_id, domain, verify_token, status) VALUES ($1, $2, 'verified-test', 1)").bind(a).bind(host).execute(&mut *domain_writer).await.unwrap();
            users_barrier.commit().await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared(hashtextextended%')").fetch_one(&pool).await.unwrap();
                    if waiting { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.unwrap();
            domain_writer.commit().await.unwrap();
            assert_eq!(registration.await.unwrap(), reqwest::StatusCode::OK, "{path}");
            let user: (i64, f64, f64, String) = sqlx::query_as(&format!("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE {column} = $1")).bind(contact).fetch_one(&pool).await.unwrap();
            assert_eq!(user, (a, 0.0, 0.75, "merchant".into()));
        }
        super::save_verification_code(&state, "retry@signup.test", "", "123456", "register").await.unwrap();
        super::save_verification_code(&state, "", "13800138002", "123456", "register").await.unwrap();
        for (path, body, email, phone) in [
            ("register-email", serde_json::json!({"email":"retry@signup.test", "code":"123456", "password":"validpassword"}), "retry@signup.test", ""),
            ("register-mobile", serde_json::json!({"mobile":"13800138002", "code":"123456", "password":"validpassword"}), "", "13800138002"),
        ] {
            let mut users_barrier = pool.begin().await.unwrap();
            sqlx::query("LOCK TABLE users IN ACCESS EXCLUSIVE MODE").execute(&mut *users_barrier).await.unwrap();
            let request = client.post(format!("{base}/{path}")).header(reqwest::header::HOST, "merchant-a.test").json(&body);
            let registration = tokio::spawn(async move { request.send().await.unwrap().status() });
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT COUNT(*) FROM users WHERE%')").fetch_one(&pool).await.unwrap();
                    if waiting { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.unwrap();
            let mut merchant_writer = pool.begin().await.unwrap();
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('merchant_domain_ownership', 0))").execute(&mut *merchant_writer).await.unwrap();
            sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = $1").bind(a).execute(&mut *merchant_writer).await.unwrap();
            users_barrier.commit().await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared(hashtextextended%')").fetch_one(&pool).await.unwrap();
                    if waiting { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.unwrap();
            merchant_writer.commit().await.unwrap();
            assert_eq!(registration.await.unwrap(), reqwest::StatusCode::FORBIDDEN, "{path}");
            if !email.is_empty() { super::verify_email_code(&state, email, "123456", "register", false).await.unwrap(); }
            if !phone.is_empty() { super::verify_sms_code(&state, phone, "123456", "register", false).await.unwrap(); }
            sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(a).execute(&pool).await.unwrap();
            assert_eq!(client.post(format!("{base}/{path}")).header(reqwest::header::HOST, "merchant-a.test").json(&body).send().await.unwrap().status(), reqwest::StatusCode::OK);
        }
        super::save_verification_code(&state, "once@signup.test", "", "123456", "register").await.unwrap();
        let once = serde_json::json!({"email":"once@signup.test", "code":"123456", "password":"validpassword"});
        let (first, second) = tokio::join!(client.post(format!("{base}/register-email")).header(reqwest::header::HOST, "merchant-a.test").json(&once).send(), client.post(format!("{base}/register-email")).header(reqwest::header::HOST, "merchant-a.test").json(&once).send());
        assert_eq!([first.unwrap().status(), second.unwrap().status()].into_iter().filter(|status| *status == reqwest::StatusCode::OK).count(), 1);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE email = 'once@signup.test'").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
        super::save_verification_code(&state, "rollback@signup.test", "", "123456", "register").await.unwrap();
        sqlx::raw_sql("CREATE FUNCTION reject_signup_after_code_test() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.email = 'rollback@signup.test' THEN RAISE EXCEPTION 'injected'; END IF; RETURN NEW; END $$; CREATE TRIGGER reject_signup_after_code_test BEFORE INSERT ON users FOR EACH ROW EXECUTE FUNCTION reject_signup_after_code_test()").execute(&pool).await.unwrap();
        let rollback = serde_json::json!({"email":"rollback@signup.test", "code":"123456", "password":"validpassword"});
        assert!(!client.post(format!("{base}/register-email")).header(reqwest::header::HOST, "merchant-a.test").json(&rollback).send().await.unwrap().status().is_success());
        super::verify_email_code(&state, "rollback@signup.test", "123456", "register", false).await.unwrap();
        sqlx::raw_sql("DROP TRIGGER reject_signup_after_code_test ON users; DROP FUNCTION reject_signup_after_code_test()").execute(&pool).await.unwrap();
        assert_eq!(client.post(format!("{base}/register-email")).header(reqwest::header::HOST, "merchant-a.test").json(&rollback).send().await.unwrap().status(), reqwest::StatusCode::OK);
        let ticket = super::issue_wechat_session_code(super::WechatPendingSession {
            wechat_id: "wechat-register-retry".into(), openid: "openid-retry".into(), nickname: None, headimgurl: None,
            aff: None, team: None, timezone: None, browser_nonce: None, merchant_code: Some("SIGNUPA".into()), merchant_origin: None,
        });
        let wechat = serde_json::json!({"code":ticket, "intent":"register", "confirm_new_account":true});
        sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = $1").bind(a).execute(&pool).await.unwrap();
        assert_eq!(client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&wechat).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(a).execute(&pool).await.unwrap();
        sqlx::raw_sql("CREATE FUNCTION reject_wechat_registration_test() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.wechat_id = 'wechat-register-retry' THEN RAISE EXCEPTION 'injected'; END IF; RETURN NEW; END $$; CREATE TRIGGER reject_wechat_registration_test BEFORE INSERT ON users FOR EACH ROW EXECUTE FUNCTION reject_wechat_registration_test()").execute(&pool).await.unwrap();
        assert!(!client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&wechat).send().await.unwrap().status().is_success());
        sqlx::raw_sql("DROP TRIGGER reject_wechat_registration_test ON users; DROP FUNCTION reject_wechat_registration_test()").execute(&pool).await.unwrap();
        let (first, second) = tokio::join!(client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&wechat).send(), client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&wechat).send());
        assert_eq!([first.unwrap().status(), second.unwrap().status()].into_iter().filter(|status| *status == reqwest::StatusCode::OK).count(), 1);
        let wechat_users: Vec<(i64, f64, String)> = sqlx::query_as("SELECT merchant_id, gift_balance, user_group FROM users WHERE wechat_id = 'wechat-register-retry'").fetch_all(&pool).await.unwrap();
        assert_eq!(wechat_users, vec![(a, 0.75, "merchant".into())]);
        server.abort();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() }, config: state.config.clone(),
            http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api/v1/auth", listener.local_addr().unwrap());
        let app = crate::api::build_router(state.clone());
        let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
        if let Ok(coordination) = std::env::var("MERCHANT_SIGNUP_BROWSER_STATE") {
            sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role) VALUES ('browser-admin', '919994', 'browser_admin', 'browser-admin@signup.test', 'unused', 'admin')").execute(&pool).await.unwrap();
            sqlx::query("UPDATE mc_merchants SET site_name = 'Merchant Browser Store', logo_url = '/merchant-browser-logo.svg' WHERE id = $1").bind(a).execute(&pool).await.unwrap();
            assert!(coordination.starts_with("/tmp/merchant-signup-browser-") && !coordination.contains(".."));
            let origin = base.strip_suffix("/api/v1/auth").unwrap();
            std::fs::write(&coordination, serde_json::json!({"base":origin}).to_string()).unwrap();
            let result = tokio::time::timeout(std::time::Duration::from_secs(60), async {
                loop {
                    if let Ok(value) = std::fs::read_to_string(&coordination) {
                        if value == "failed" || serde_json::from_str::<serde_json::Value>(&value).ok().is_some_and(|data| data["status"] == "success") { break value; }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }).await.expect("browser signup test timed out");
            let browser_result: serde_json::Value = serde_json::from_str(&result).expect("browser failed");
            let browser_state = browser_result["google_state"].as_str().unwrap();
            let browser_claims = super::verify_oauth_state_with_merchant(&state.config.jwt_secret, "google", browser_state).unwrap();
            assert_eq!(browser_claims.0.as_deref(), Some("912003"));
            assert_eq!(browser_claims.5.as_deref(), Some("SIGNUPB"));
            let no_redirect = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).build().unwrap();
            let domain_response = no_redirect.get(format!("{base}/oauth/google?origin=https%3A%2F%2Fmerchant-a.test&mc=SIGNUPB&aff=912003")).header(reqwest::header::HOST, "merchant-a.test").send().await.unwrap();
            assert!(domain_response.status().is_redirection());
            let target = reqwest::Url::parse(domain_response.headers().get(reqwest::header::LOCATION).unwrap().to_str().unwrap()).unwrap();
            let domain_state = target.query_pairs().find(|(key, _)| key == "state").unwrap().1.into_owned();
            let domain_claims = super::verify_oauth_state_with_merchant(&state.config.jwt_secret, "google", &domain_state).unwrap();
            assert_eq!(domain_claims.0.as_deref(), Some("912003"));
            assert_eq!(domain_claims.3.as_deref(), Some("https://merchant-a.test"));
            assert_eq!(domain_claims.5.as_deref(), Some("SIGNUPB"));
            let mismatched_response = no_redirect.get(format!("{base}/oauth/google?origin=https%3A%2F%2Fmerchant-a.test&mc=SIGNUPB&aff=912003")).header(reqwest::header::HOST, "platform.test").send().await.unwrap();
            assert!(mismatched_response.status().is_redirection());
            let target = reqwest::Url::parse(mismatched_response.headers().get(reqwest::header::LOCATION).unwrap().to_str().unwrap()).unwrap();
            let mismatched_state = target.query_pairs().find(|(key, _)| key == "state").unwrap().1.into_owned();
            let mismatched_claims = super::verify_oauth_state_with_merchant(&state.config.jwt_secret, "google", &mismatched_state).unwrap();
            assert_ne!(mismatched_claims.3.as_deref(), Some("https://merchant-a.test"));
            let mut tampered = browser_state.as_bytes().to_vec();
            let last = tampered.len() - 1; tampered[last] = if tampered[last] == b'0' { b'1' } else { b'0' };
            let tampered = String::from_utf8(tampered).unwrap();
            for rejected_state in [&tampered, &domain_state] {
                let response = no_redirect.get(format!("{base}/oauth/google/callback")).header(reqwest::header::HOST, "platform.test").query(&[("code", "unused"), ("state", rejected_state.as_str())]).send().await.unwrap();
                assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
                assert!(response.text().await.unwrap().contains("OAuth state 验证失败"));
            }
            for (username, expected, inviter) in [("browsermerchantbuyer", a, None), ("browserdomainbuyer", a, Some("signup-inviter")), ("browsercodebuyer", b, Some("signup-inviter")), ("browserinvitebuyer", a, Some("signup-inviter"))] {
                let browser_user: (i64, f64, f64, String, Option<String>) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group, referred_by FROM users WHERE username = $1").bind(username).fetch_one(&pool).await.unwrap();
                assert_eq!(browser_user, (expected, 0.0, 0.75, "merchant".into(), inviter.map(str::to_owned)), "{username}");
            }
        }
        for (host, username, code, inviter, expected) in [
            ("merchant-a.test", "domainbuyer", Some("SIGNUPB"), Some("912003"), a),
            ("platform.test", "codebuyer", Some("SIGNUPB"), Some("912003"), b),
            ("platform.test", "invitebuyer", None, Some("912003"), a),
            ("platform.test", "directbuyer", None, None, 0),
        ] {
            let response = client.post(format!("{base}/register")).header(reqwest::header::HOST, host).json(&serde_json::json!({"username": username, "password": "validpassword", "merchant_code": code, "aff": inviter})).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK, "{username}");
            let row: (i64, f64, f64, String) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE username = $1").bind(username).fetch_one(&pool).await.unwrap();
            if expected == 0 { assert_eq!(row, (0, 3.0, 2.0, "default".into())); }
            else { assert_eq!(row, (expected, 0.0, 0.75, "merchant".into())); }
        }
        sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = $1").bind(a).execute(&pool).await.unwrap();
        let response = client.post(format!("{base}/register")).header(reqwest::header::HOST, "merchant-a.test").json(&serde_json::json!({"username":"suspendedbuyer", "password":"validpassword", "merchant_code":"SIGNUPB"})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username = 'suspendedbuyer'").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 0);
        super::save_verification_code(&state, "buyer@signup.test", "", "123456", "register").await.unwrap();
        super::save_verification_code(&state, "", "13800138000", "123456", "register").await.unwrap();
        let email = serde_json::json!({"email":"buyer@signup.test", "code":"123456", "password":"validpassword", "merchant_code":"SIGNUPB"});
        let mobile = serde_json::json!({"mobile":"13800138000", "code":"123456", "password":"validpassword", "merchant_code":"SIGNUPB"});
        for (path, body) in [("register-email", &email), ("register-mobile", &mobile)] {
            let response = client.post(format!("{base}/{path}")).header(reqwest::header::HOST, "merchant-a.test").json(body).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        }
        super::verify_email_code(&state, "buyer@signup.test", "123456", "register", false).await.unwrap();
        super::verify_sms_code(&state, "13800138000", "123456", "register", false).await.unwrap();
        sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(a).execute(&pool).await.unwrap();
        for (path, body) in [("register-email", &email), ("register-mobile", &mobile)] {
            let response = client.post(format!("{base}/{path}")).header(reqwest::header::HOST, "merchant-a.test").json(body).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK, "{path}");
        }
        let contacts: Vec<(i64, f64, f64, String)> = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE email = 'buyer@signup.test' OR mobile = '13800138000' ORDER BY uid").fetch_all(&pool).await.unwrap();
        assert_eq!(contacts, vec![(a, 0.0, 0.75, "merchant".into()), (a, 0.0, 0.75, "merchant".into())]);
        sqlx::query("UPDATE user_levels SET marketing_enabled = 1, invite_reward_inviter = 4, invite_reward_invitee = 3 WHERE group_key = 'merchant'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE users SET user_group = 'merchant' WHERE id = 'signup-inviter'").execute(&pool).await.unwrap();
        let inviter_before: (f64, f64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT COUNT(*) FROM recharge_records WHERE user_id = 'signup-inviter') FROM users WHERE id = 'signup-inviter'").fetch_one(&pool).await.unwrap();
        for (path, contact, code, aff, expected) in [
            ("register-email", "code-only@signup.test", Some("SIGNUPB"), None, b),
            ("register-mobile", "13800138011", None, Some("912003"), a),
            ("register-email", "code-priority@signup.test", Some("SIGNUPB"), Some("912003"), b),
            ("register-mobile", "13800138012", Some("SIGNUPB"), Some("912003"), b),
        ] {
            let is_email = path == "register-email";
            super::save_verification_code(&state, if is_email { contact } else { "" }, if is_email { "" } else { contact }, "654321", "register").await.unwrap();
            let mut body = serde_json::json!({"code":"654321", "password":"validpassword", "merchant_code":code, "aff":aff});
            body[if is_email { "email" } else { "mobile" }] = contact.into();
            let response = client.post(format!("{base}/{path}")).header(reqwest::header::HOST, "platform.test").json(&body).send().await.unwrap();
            let status = response.status(); let text = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{path} {text}");
            let column = if is_email { "email" } else { "mobile" };
            let row: (i64, f64, f64, String, Option<String>) = sqlx::query_as(&format!("SELECT merchant_id, balance, gift_balance, user_group, referred_by FROM users WHERE {column} = $1")).bind(contact).fetch_one(&pool).await.unwrap();
            assert_eq!(row, (expected, 0.0, 0.75, "merchant".into(), aff.map(|_| "signup-inviter".into())));
        }
        let inviter_after: (f64, f64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT COUNT(*) FROM recharge_records WHERE user_id = 'signup-inviter') FROM users WHERE id = 'signup-inviter'").fetch_one(&pool).await.unwrap();
        assert_eq!(inviter_after, inviter_before);
        sqlx::query("INSERT INTO mc_domains (merchant_id, domain, verify_token, status) VALUES ($1, 'merchant-b.test', 'verified-test', 1)").bind(b).execute(&pool).await.unwrap();
        Box::pin(exercise_domain_password_login(&pool, &client, &base)).await;
        Box::pin(exercise_shared_contact_login(&pool, &state, &client, &base)).await;
        Box::pin(exercise_admin_signup_http(&pool, &state, a, b)).await;
        server.abort();
    }

    #[cfg(feature = "commercial_plugins")]
    async fn exercise_domain_password_login(pool: &sqlx::PgPool, client: &reqwest::Client, base: &str) {
        for (host, username, expected) in [
            ("merchant-a.test", "domainbuyer", reqwest::StatusCode::OK),
            ("merchant-a.test", "codebuyer", reqwest::StatusCode::FORBIDDEN),
            ("merchant-a.test", "directbuyer", reqwest::StatusCode::FORBIDDEN),
            ("merchant-b.test", "domainbuyer", reqwest::StatusCode::FORBIDDEN),
            ("platform.test", "codebuyer", reqwest::StatusCode::OK),
            ("platform.test", "directbuyer", reqwest::StatusCode::OK),
        ] {
            let response = client.post(format!("{base}/login")).header(reqwest::header::HOST, host).json(&serde_json::json!({"username":username,"password":"validpassword"})).send().await.unwrap();
            assert_eq!(response.status(), expected, "{host} {username}");
            if expected == reqwest::StatusCode::OK {
                let result: serde_json::Value = response.json().await.unwrap();
                assert_eq!(result["user"]["username"], username);
            }
        }
        let old_hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE username = 'domainbuyer'").fetch_one(pool).await.unwrap();
        for password_change in [false, true] {
            let mut writer = pool.begin().await.unwrap();
            if password_change {
                let replacement = crate::auth::hash_password("changedpassword").unwrap();
                sqlx::query("UPDATE users SET password_hash = $1 WHERE username = 'domainbuyer'").bind(replacement).execute(&mut *writer).await.unwrap();
            } else {
                sqlx::query("UPDATE users SET is_active = 0 WHERE username = 'domainbuyer'").execute(&mut *writer).await.unwrap();
            }
            let request = client.post(format!("{base}/login")).header(reqwest::header::HOST, "merchant-a.test").json(&serde_json::json!({"username":"domainbuyer","password":"validpassword"}));
            let login = tokio::spawn(async move { request.send().await.unwrap().status() });
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT merchant_id, is_active FROM users WHERE id = $1 FOR UPDATE%')").fetch_one(pool).await.unwrap();
                    if waiting { break; }
                    if login.is_finished() { panic!("password login did not lock the user"); }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.unwrap();
            writer.commit().await.unwrap();
            assert_eq!(login.await.unwrap(), if password_change { reqwest::StatusCode::CONFLICT } else { reqwest::StatusCode::FORBIDDEN });
            sqlx::query("UPDATE users SET is_active = 1, password_hash = $1 WHERE username = 'domainbuyer'").bind(&old_hash).execute(pool).await.unwrap();
        }
        let legacy_hash = bcrypt::hash("validpassword", 4).unwrap();
        sqlx::query("UPDATE users SET password_hash = $1 WHERE username = 'domainbuyer'").bind(legacy_hash).execute(pool).await.unwrap();
        let response = client.post(format!("{base}/login")).header(reqwest::header::HOST, "merchant-a.test").json(&serde_json::json!({"username":"domainbuyer","password":"validpassword"})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let migrated: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE username = 'domainbuyer'").fetch_one(pool).await.unwrap();
        assert!(migrated.starts_with("$argon2"));
    }

    #[cfg(feature = "commercial_plugins")]
    async fn exercise_shared_contact_login(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, client: &reqwest::Client, base: &str) {
        sqlx::query("UPDATE users SET email = 'shared@signup.test', mobile = '13900139000' WHERE username IN ('domainbuyer', 'codebuyer', 'directbuyer')").execute(pool).await.unwrap();
        let code_uid: String = sqlx::query_scalar("SELECT uid FROM users WHERE username = 'codebuyer'").fetch_one(pool).await.unwrap();
        for (login_type, identifier) in [("email", "shared@signup.test"), ("mobile", "13900139000")] {
        let body = serde_json::json!({"login_type":login_type, "username":identifier, "password":"validpassword"});
        for (host, username) in [("merchant-a.test", "domainbuyer"), ("merchant-b.test", "codebuyer")] {
            let response = client.post(format!("{base}/login")).header(reqwest::header::HOST, host).json(&body).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK);
            let result: serde_json::Value = response.json().await.unwrap();
            assert_eq!(result["user"]["username"], username);
            assert!(result.get("candidates").is_none());
        }
        let response = client.post(format!("{base}/login")).header(reqwest::header::HOST, "platform.test").json(&body).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let result: serde_json::Value = response.json().await.unwrap();
        assert_eq!(result["need_select"], true);
        assert_eq!(result["candidates"].as_array().unwrap().len(), 3);
        let selected = serde_json::json!({"login_type":login_type, "username":identifier, "password":"validpassword", "uid":code_uid});
        let response = client.post(format!("{base}/login")).header(reqwest::header::HOST, "merchant-a.test").json(&selected).send().await.unwrap();
        assert_ne!(response.status(), reqwest::StatusCode::OK);
        let response = client.post(format!("{base}/login")).header(reqwest::header::HOST, "platform.test").json(&selected).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let result: serde_json::Value = response.json().await.unwrap();
        assert_eq!(result["user"]["username"], "codebuyer");
        }
        sqlx::query("UPDATE users SET wechat_id = 'wechat-lock-test' WHERE username = 'directbuyer'").execute(pool).await.unwrap();
        let ticket = super::issue_wechat_session_code(super::WechatPendingSession {
            wechat_id: "wechat-lock-test".into(), openid: "openid".into(), nickname: None, headimgurl: None,
            aff: None, team: None, timezone: None, browser_nonce: None, merchant_code: None, merchant_origin: None,
        });
        let mut disable = pool.begin().await.unwrap();
        sqlx::query("UPDATE users SET is_active = 0 WHERE username = 'directbuyer'").execute(&mut *disable).await.unwrap();
        let body = serde_json::json!({"code":ticket});
        let request = client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&body);
        let exchange = tokio::spawn(async move { request.send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT merchant_id, is_active FROM users WHERE id = $1 FOR UPDATE%')").fetch_one(pool).await.unwrap();
                if waiting { break; }
                if exchange.is_finished() { panic!("wechat exchange did not lock the selected user"); }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        disable.commit().await.unwrap();
        assert_eq!(exchange.await.unwrap(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE users SET is_active = 1 WHERE username = 'directbuyer'").execute(pool).await.unwrap();
        assert_eq!(client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&body).send().await.unwrap().status(), reqwest::StatusCode::OK);
        let ticket = super::issue_wechat_session_code(super::WechatPendingSession {
            wechat_id: "wechat-lock-test".into(), openid: "openid".into(), nickname: None, headimgurl: None,
            aff: None, team: None, timezone: None, browser_nonce: None, merchant_code: None, merchant_origin: None,
        });
        let mut unlink = pool.begin().await.unwrap();
        sqlx::query("UPDATE users SET wechat_id = NULL WHERE username = 'directbuyer'").execute(&mut *unlink).await.unwrap();
        let body = serde_json::json!({"code":ticket});
        let request = client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&body);
        let exchange = tokio::spawn(async move { request.send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT merchant_id, is_active FROM users WHERE id = $1 FOR UPDATE%')").fetch_one(pool).await.unwrap();
                if waiting { break; }
                if exchange.is_finished() { panic!("wechat exchange did not lock the selected user"); }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        unlink.commit().await.unwrap();
        assert_eq!(exchange.await.unwrap(), reqwest::StatusCode::CONFLICT);
        sqlx::query("UPDATE users SET wechat_id = 'wechat-lock-test' WHERE username = 'directbuyer'").execute(pool).await.unwrap();
        let ticket = super::issue_wechat_session_code(super::WechatPendingSession {
            wechat_id: "wechat-lock-test".into(), openid: "openid".into(), nickname: None, headimgurl: None,
            aff: None, team: None, timezone: None, browser_nonce: None, merchant_code: None, merchant_origin: None,
        });
        let mut role_change = pool.begin().await.unwrap();
        sqlx::query("UPDATE users SET role = 'admin' WHERE username = 'directbuyer'").execute(&mut *role_change).await.unwrap();
        let body = serde_json::json!({"code":ticket});
        let request = client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test").json(&body);
        let exchange = tokio::spawn(async move { request.send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT merchant_id, is_active FROM users WHERE id = $1 FOR UPDATE%')").fetch_one(pool).await.unwrap();
                if waiting { break; }
                if exchange.is_finished() { panic!("wechat exchange did not lock the selected user"); }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        role_change.commit().await.unwrap();
        assert_eq!(exchange.await.unwrap(), reqwest::StatusCode::CONFLICT);
        sqlx::query("UPDATE users SET role = 'user' WHERE username = 'directbuyer'").execute(pool).await.unwrap();
        let user_id: String = sqlx::query_scalar("SELECT id FROM users WHERE username = 'directbuyer'").fetch_one(pool).await.unwrap();
        let jwt = crate::auth::create_token(&user_id, "directbuyer", "user", &state.config.jwt_secret).unwrap();
        let nonce = "0123456789abcdef0123456789abcdef";
        let code = super::issue_login_code_with_nonce(state, jwt, Some(nonce.into())).unwrap();
        let mut disable = pool.begin().await.unwrap();
        sqlx::query("UPDATE users SET is_active = 0 WHERE id = $1").bind(&user_id).execute(&mut *disable).await.unwrap();
        let request = client.post(format!("{base}/exchange-login-code")).header(reqwest::header::HOST, "platform.test")
            .header(reqwest::header::COOKIE, format!("tokensbyte_oauth_nonce={nonce}")).json(&serde_json::json!({"code":code}));
        let exchange = tokio::spawn(async move { request.send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT merchant_id, is_active FROM users WHERE id = $1 FOR UPDATE%')").fetch_one(pool).await.unwrap();
                if waiting { break; }
                if exchange.is_finished() { panic!("login code exchange did not lock the selected user"); }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        disable.commit().await.unwrap();
        assert_eq!(exchange.await.unwrap(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE users SET is_active = 1 WHERE id = $1").bind(&user_id).execute(pool).await.unwrap();
    }

    #[cfg(feature = "commercial_plugins")]
    async fn exercise_admin_signup_http(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, a: i64, b: i64) {
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role) VALUES ('signup-admin', '912004', 'signup_admin', 'admin@signup.test', 'unused', 'admin')").execute(pool).await.unwrap();
        let token = crate::auth::create_token("signup-admin", "signup_admin", "admin", "signup-test").unwrap();
        let app = crate::api::build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}{}/users", state.config.admin_api_prefix);
        let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let legacy_hash = bcrypt::hash("validpassword", 4).unwrap();
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = 'signup-admin'").bind(legacy_hash).execute(pool).await.unwrap();
        let admin_login = url.replace("/users", "/auth/login");
        let response = client.post(admin_login).header("x-admin-entry", "admin1688").header(reqwest::header::HOST, "platform.test").json(&serde_json::json!({"username":"signup_admin", "password":"validpassword"})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let migrated: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = 'signup-admin'").fetch_one(pool).await.unwrap();
        assert!(migrated.starts_with("$argon2"));
        let body = serde_json::json!({"username":"adminbuyer", "password":"validpassword", "merchant_code":"SIGNUPB", "expected_merchant_id":a.to_string(), "balance":2.0, "gift_balance":0.5});
        let response = client.post(&url).header(reqwest::header::HOST, "merchant-a.test").json(&body).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::UNAUTHORIZED);
        let response = client.post(&url).header(reqwest::header::HOST, "merchant-a.test").bearer_auth(&token).json(&body).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{}", response.text().await.unwrap());
        let row: (i64, f64, f64, String) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE username = 'adminbuyer'").fetch_one(pool).await.unwrap();
        assert_eq!(row, (a, 2.0, 0.5, "merchant".into()));
        let mismatch = serde_json::json!({"username":"adminmismatch", "password":"validpassword", "merchant_code":"SIGNUPB", "expected_merchant_id":a.to_string()});
        let response = client.post(&url).header(reqwest::header::HOST, "platform.test").bearer_auth(&token).json(&mismatch).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
        let group: i64 = sqlx::query_scalar("INSERT INTO admin_groups (name) VALUES ('signup-test-group') RETURNING id").fetch_one(pool).await.unwrap();
        let elevated = serde_json::json!({"username":"adminmerchant", "password":"validpassword", "merchant_code":"SIGNUPB", "role":"admin", "admin_group_id":group});
        let response = client.post(&url).header(reqwest::header::HOST, "platform.test").bearer_auth(&token).json(&elevated).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        let direct = serde_json::json!({"username":"admindirect", "password":"validpassword"});
        let response = client.post(&url).header(reqwest::header::HOST, "platform.test").bearer_auth(&token).json(&direct).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{}", response.text().await.unwrap());
        let direct_merchant: i64 = sqlx::query_scalar("SELECT merchant_id FROM users WHERE username = 'admindirect'").fetch_one(pool).await.unwrap();
        assert_eq!(direct_merchant, 0);
        let forbidden: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE username IN ('adminmismatch', 'adminmerchant')").fetch_one(pool).await.unwrap();
        assert_eq!(forbidden, 0);
        let scoped_group: i64 = sqlx::query_scalar("INSERT INTO admin_groups (name, permissions) VALUES ('signup-scoped', $1) RETURNING id")
            .bind(r#"{"view":["users.list"],"edit":["users.list"]}"#).fetch_one(pool).await.unwrap();
        sqlx::query("UPDATE users SET admin_group_id = $1 WHERE id = 'signup-admin'").bind(scoped_group).execute(pool).await.unwrap();
        let scoped_body = serde_json::json!({"username":"scopedmerchant", "password":"validpassword", "merchant_code":"SIGNUPB", "expected_merchant_id":b.to_string()});
        let response = client.post(&url).header(reqwest::header::HOST, "platform.test").bearer_auth(&token).json(&scoped_body).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{}", response.text().await.unwrap());
        let scoped_merchant: i64 = sqlx::query_scalar("SELECT merchant_id FROM users WHERE username = 'scopedmerchant'").fetch_one(pool).await.unwrap();
        assert_eq!(scoped_merchant, b);
        for (host, body) in [
            ("platform.test", serde_json::json!({"username":"revokedexpected", "password":"validpassword", "merchant_code":"SIGNUPA", "expected_merchant_id":a.to_string()})),
            ("platform.test", serde_json::json!({"username":"revokedcode", "password":"validpassword", "merchant_code":"SIGNUPB"})),
            ("merchant-a.test", serde_json::json!({"username":"revokeddomain", "password":"validpassword"})),
            ("platform.test", serde_json::json!({"username":"revokedinvite", "password":"validpassword", "aff":"912003"})),
        ] {
            sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2")
                .bind(r#"{"view":["users.list"],"edit":["users.list"]}"#).bind(scoped_group).execute(pool).await.unwrap();
            let mut revoke = pool.begin().await.unwrap();
            sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2")
                .bind(r#"{"view":["users.list"],"edit":[]}"#).bind(scoped_group).execute(&mut *revoke).await.unwrap();
            let username = body["username"].as_str().unwrap().to_owned();
            let request = client.post(&url).header(reqwest::header::HOST, host).bearer_auth(&token).json(&body);
            let creating = tokio::spawn(async move { request.send().await.unwrap().status() });
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                loop {
                    let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT permissions FROM admin_groups WHERE id = $1 FOR SHARE%')").fetch_one(pool).await.unwrap();
                    if waiting { break; }
                    if creating.is_finished() { panic!("merchant account creation did not wait for permission lock"); }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.unwrap();
            revoke.commit().await.unwrap();
            assert_eq!(creating.await.unwrap(), reqwest::StatusCode::FORBIDDEN);
            let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username = $1").bind(username).fetch_one(pool).await.unwrap();
            assert_eq!(count, 0);
        }
        sqlx::query("UPDATE users SET admin_group_id = NULL WHERE id = 'signup-admin'").execute(pool).await.unwrap();
        assert_ne!(a, b);
        let merchant_base = format!("http://{addr}/api/v1/merchant-center");
        let merchant_admin_base = url.replace("/users", "/merchant-center/admin");
        sqlx::query("UPDATE mc_merchants SET profit_available = 5 WHERE id = $1").bind(a).execute(pool).await.unwrap();
        let owner = crate::auth::create_token("signup-owner-a", "signup_owner_a", "user", "signup-test").unwrap();
        let other_owner = crate::auth::create_token("signup-owner-b", "signup_owner_b", "user", "signup-test").unwrap();
        let request = serde_json::json!({"request_key":"test-withdrawal", "amount":2.0, "account_info":"test-account"});
        let response = client.post(format!("{merchant_base}/withdrawals")).json(&request).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::UNAUTHORIZED);
        let response = client.post(format!("{merchant_base}/withdrawals")).bearer_auth(&owner).json(&request).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.headers().get(reqwest::header::CACHE_CONTROL).unwrap(), "private, no-store");
        let first_id = response.json::<serde_json::Value>().await.unwrap()["id"].as_str().unwrap().to_owned();
        let response = client.post(format!("{merchant_base}/withdrawals")).bearer_auth(&owner).json(&request).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let id = response.json::<serde_json::Value>().await.unwrap()["id"].as_str().unwrap().to_owned();
        assert_eq!(id, first_id);
        let changed = serde_json::json!({"request_key":"test-withdrawal", "amount":3.0, "account_info":"test-account"});
        let response = client.post(format!("{merchant_base}/withdrawals")).bearer_auth(&owner).json(&changed).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
        let response = client.get(format!("{merchant_base}/withdrawals")).bearer_auth(&other_owner).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert!(response.json::<Vec<serde_json::Value>>().await.unwrap().is_empty());
        let decision = serde_json::json!({"status":1, "admin_remark":"paid"});
        let response = client.put(format!("{merchant_admin_base}/withdrawals/{id}")).bearer_auth(&owner).json(&decision).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role, admin_group_id) VALUES ('signup-limited-admin', '912005', 'signup_limited_admin', 'limited@signup.test', 'unused', 'admin', $1)").bind(group).execute(pool).await.unwrap();
        let limited = crate::auth::create_token("signup-limited-admin", "signup_limited_admin", "admin", "signup-test").unwrap();
        for path in ["admin/merchants", "admin/withdrawals", "admin/profits"] {
            let response = client.get(format!("{merchant_base}/{path}")).bearer_auth(&limited).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
        }
        let response = client.put(format!("{merchant_admin_base}/withdrawals/{id}")).bearer_auth(&limited).json(&decision).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE users SET role = 'admin', admin_group_id = $1 WHERE id = 'signup-owner-b'").bind(group).execute(pool).await.unwrap();
        sqlx::query("UPDATE mc_merchants SET profit_available = 2 WHERE id = $1").bind(b).execute(pool).await.unwrap();
        let admin_owner = crate::auth::create_token("signup-owner-b", "signup_owner_b", "admin", "signup-test").unwrap();
        let own_request = serde_json::json!({"request_key":"owner-self-service", "amount":1.0, "account_info":"own-account"});
        let response = client.post(format!("{merchant_base}/withdrawals")).bearer_auth(&admin_owner).json(&own_request).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{}", response.text().await.unwrap());
        sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2").bind(r#"{"view":["plugin:merchant_center"],"edit":[]}"#).bind(group).execute(pool).await.unwrap();
        for path in ["admin/merchants", "admin/withdrawals", "admin/profits"] {
            let response = client.get(format!("{merchant_base}/{path}")).bearer_auth(&limited).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK, "{path}");
        }
        Box::pin(exercise_admin_list_revocation(pool, &client, &merchant_base, &limited, group)).await;
        let response = client.get(format!("{merchant_admin_base}/profits?snapshot=true")).bearer_auth(&limited).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let snapshot = response.json::<serde_json::Value>().await.unwrap()["revision"].as_str().unwrap().to_owned();
        sqlx::query("UPDATE admin_groups SET permissions = '{}' WHERE id = $1").bind(group).execute(pool).await.unwrap();
        let response = client.get(format!("{merchant_admin_base}/profits")).bearer_auth(&limited).query(&[("revision", &snapshot)]).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        let response = client.put(format!("{merchant_admin_base}/withdrawals/{id}")).bearer_auth(&limited).json(&decision).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2").bind(r#"{"view":["plugin:merchant_center"],"edit":["plugin:merchant_center"]}"#).bind(group).execute(pool).await.unwrap();
        let mut authorized_tx = pool.begin().await.unwrap();
        crate::admin_permission::lock_plugin_permission(&mut authorized_tx, "signup-limited-admin", "plugin:merchant_center", true).await.unwrap();
        let mut revoke = Box::pin(sqlx::query("UPDATE admin_groups SET permissions = '{}' WHERE id = $1").bind(group).execute(pool));
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut revoke).await.is_err());
        authorized_tx.commit().await.unwrap();
        revoke.await.unwrap();
        sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2").bind(r#"{"view":["plugin:merchant_center"],"edit":["plugin:merchant_center"]}"#).bind(group).execute(pool).await.unwrap();
        let race_request = serde_json::json!({"request_key":"revoke-race", "amount":1.0, "account_info":"test-account"});
        let response = client.post(format!("{merchant_base}/withdrawals")).bearer_auth(&owner).json(&race_request).send().await.unwrap();
        let race_id = response.json::<serde_json::Value>().await.unwrap()["id"].as_str().unwrap().to_owned();
        let mut revocation = pool.begin().await.unwrap();
        sqlx::query("UPDATE admin_groups SET permissions = '{}' WHERE id = $1").bind(group).execute(&mut *revocation).await.unwrap();
        let race_url = format!("{merchant_admin_base}/withdrawals/{race_id}");
        let mut processing = Box::pin(client.put(&race_url).bearer_auth(&limited).json(&decision).send());
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut processing).await.is_err());
        let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%SELECT permissions FROM admin_groups%FOR SHARE%'").fetch_one(pool).await.unwrap();
        assert_eq!(waiting, 1);
        revocation.commit().await.unwrap();
        assert_eq!(processing.await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        let pending_status: i64 = sqlx::query_scalar("SELECT status FROM mc_withdrawals WHERE id = $1").bind(race_id.parse::<i64>().unwrap()).fetch_one(pool).await.unwrap();
        assert_eq!(pending_status, 0);
        let reject = serde_json::json!({"status":2, "admin_remark":"restore"});
        assert_eq!(client.put(&race_url).bearer_auth(&token).json(&reject).send().await.unwrap().status(), reqwest::StatusCode::OK);
        sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2").bind(r#"{"view":["plugin:merchant_center"],"edit":["plugin:merchant_center"]}"#).bind(group).execute(pool).await.unwrap();
        let response = client.put(format!("{merchant_admin_base}/withdrawals/{id}")).bearer_auth(&limited).json(&decision).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{}", response.text().await.unwrap());
        for _ in 0..2 {
            let response = client.put(format!("{merchant_admin_base}/withdrawals/{id}")).bearer_auth(&token).json(&decision).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK, "{}", response.text().await.unwrap());
        }
        let amounts: (f64, f64, i64) = sqlx::query_as("SELECT profit_available, profit_withdrawn, (SELECT count(*) FROM mc_withdrawals WHERE merchant_id = $1) FROM mc_merchants WHERE id = $1").bind(a).fetch_one(pool).await.unwrap();
        assert_eq!(amounts, (3.0, 2.0, 2));
        server.abort();
    }

    #[cfg(feature = "commercial_plugins")]
    async fn exercise_admin_list_revocation(pool: &sqlx::PgPool, client: &reqwest::Client, base: &str, token: &str, group: i64) {
        let mut blocker = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE mc_merchants IN ACCESS EXCLUSIVE MODE").execute(&mut *blocker).await.unwrap();
        let url = format!("{base}/admin/merchants");
        let mut request = Box::pin(client.get(&url).bearer_auth(token).send());
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut request).await.is_err());
        let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%FROM mc_merchants m JOIN users u%'").fetch_one(pool).await.unwrap();
        assert_eq!(waiting, 1);
        let mut revocation = Box::pin(sqlx::query("UPDATE admin_groups SET permissions = '{}' WHERE id = $1").bind(group).execute(pool));
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut revocation).await.is_err());
        blocker.commit().await.unwrap();
        let status = request.await.unwrap().status();
        assert!(matches!(status, reqwest::StatusCode::OK | reqwest::StatusCode::FORBIDDEN));
        revocation.await.unwrap();
        assert_eq!(client.get(&url).bearer_auth(token).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2").bind(r#"{"view":["plugin:merchant_center"],"edit":[]}"#).bind(group).execute(pool).await.unwrap();
    }

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires a disposable schema-only database in MERCHANT_TEST_FULL_SCHEMA_URL"]
    async fn username_registration_preserves_platform_and_applies_merchant_terms() {
        let url = std::env::var("MERCHANT_TEST_FULL_SCHEMA_URL").expect("set a disposable schema-only database URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        let name: String = sqlx::query_scalar("SELECT current_database()").fetch_one(&pool).await.unwrap();
        assert!(name.starts_with("merchant_goal_signup_full_"), "test requires a disposable database");
        sqlx::query("INSERT INTO settings (key, value) VALUES ('registration_settings', $1), ('marketing_settings', $2)")
            .bind(r#"{"enable_username_registration":true,"enable_email_registration":true,"enable_mobile_registration":true,"ip_rate_limit_enabled":false}"#)
            .bind(r#"{"enable_registration_gift":true,"gift_unique_ip":false,"gift_mode":"fixed","fixed_amount":2.0}"#)
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO user_levels (name, group_key, is_default) VALUES ('Default', 'default', 1)").execute(&pool).await.unwrap();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: "isolated-test-secret".into(), encryption_key: String::new(), default_user_quota: 3.0, register_enabled: true, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let peer = "203.0.113.5:1234".parse().unwrap();
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(axum::http::header::HOST, "platform.example".parse().unwrap());
        let input = serde_json::from_value(serde_json::json!({"username":"normaluser", "password":"validpassword"})).unwrap();
        let response = super::register(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(input)).await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let owner: (String, String, i64, f64, f64, String) = sqlx::query_as("SELECT id, uid, merchant_id, balance, gift_balance, user_group FROM users WHERE username = 'normaluser'").fetch_one(&pool).await.unwrap();
        assert_eq!((owner.2, owner.3, owner.4, owner.5.as_str()), (0, 3.0, 2.0, "default"));
        let gifts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recharge_records WHERE user_id = $1 AND recharge_type = 'gift' AND amount = 2.0").bind(&owner.0).fetch_one(&pool).await.unwrap();
        assert_eq!(gifts, 1);
        let merchant_id: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status) VALUES ($1, 'MERCHANT', 'Merchant', 1) RETURNING id").bind(&owner.0).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO plugins (name, title, is_enabled) VALUES ('merchant_center', 'Merchant', 1)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO user_levels (name, group_key) VALUES ('Merchant', 'merchant')").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO plugin_configs (plugin_name, config_key, config_value) VALUES ('merchant_center', 'merchant_settings', $1)")
            .bind(r#"{"user_group":"merchant","signup_gift":0.75}"#).execute(&pool).await.unwrap();
        sqlx::query("UPDATE user_levels SET marketing_enabled = 1, invite_reward_inviter = 9, invite_reward_invitee = 4, daily_invite_limit = 0, invite_target_group_key = 'default' WHERE group_key = 'default'").execute(&pool).await.unwrap();
        let input = serde_json::from_value(serde_json::json!({"username":"merchantuser", "password":"validpassword", "merchant_code":"MERCHANT", "aff":owner.1.clone()})).unwrap();
        let response = super::register(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(input)).await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let merchant: (i64, f64, f64, String, Option<String>) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group, referred_by FROM users WHERE username = 'merchantuser'").fetch_one(&pool).await.unwrap();
        assert_eq!(merchant, (merchant_id, 0.0, 0.75, "merchant".into(), Some(owner.0.clone())));
        let owner_gift: f64 = sqlx::query_scalar("SELECT gift_balance FROM users WHERE id = $1").bind(&owner.0).fetch_one(&pool).await.unwrap();
        assert_eq!(owner_gift, 2.0);
        sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        let input = serde_json::from_value(serde_json::json!({"username":"suspendedcode", "password":"validpassword", "merchant_code":"MERCHANT", "aff":owner.1.clone()})).unwrap();
        let response = super::register(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(input)).await;
        assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
        let created: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username = 'suspendedcode'").fetch_one(&pool).await.unwrap();
        assert_eq!(created, 0);
        let owner_gift: f64 = sqlx::query_scalar("SELECT gift_balance FROM users WHERE id = $1").bind(&owner.0).fetch_one(&pool).await.unwrap();
        assert_eq!(owner_gift, 2.0);
        sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        let input = serde_json::from_value(serde_json::json!({"username":"normalinvite", "password":"validpassword", "aff":owner.1.clone()})).unwrap();
        let response = super::register(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(input)).await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let direct: (i64, f64) = sqlx::query_as("SELECT merchant_id, gift_balance FROM users WHERE username = 'normalinvite'").fetch_one(&pool).await.unwrap();
        assert_eq!(direct, (0, 4.0));
        let owner_gift: f64 = sqlx::query_scalar("SELECT gift_balance FROM users WHERE id = $1").bind(&owner.0).fetch_one(&pool).await.unwrap();
        assert_eq!(owner_gift, 11.0);
        let first = serde_json::from_value(serde_json::json!({"username":"concurrentone", "password":"validpassword", "aff":owner.1.clone()})).unwrap();
        let second = serde_json::from_value(serde_json::json!({"username":"concurrenttwo", "password":"validpassword", "aff":owner.1.clone()})).unwrap();
        let (first, second) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(
                super::register(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(first)),
                super::register(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(second)),
            )
        }).await.unwrap();
        assert_eq!((first.status(), second.status()), (axum::http::StatusCode::OK, axum::http::StatusCode::OK));
        let owner_gift: f64 = sqlx::query_scalar("SELECT gift_balance FROM users WHERE id = $1").bind(&owner.0).fetch_one(&pool).await.unwrap();
        assert_eq!(owner_gift, 29.0);
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role) VALUES ('admin-test', '9999999999', 'admin_test', 'admin@tokensbyte.local', 'unused', 'admin')").execute(&pool).await.unwrap();
        let ctx = crate::admin_permission::load_admin_context(&state, "admin-test").await.unwrap();
        let claims = crate::auth::Claims { sub: "admin-test".into(), username: "admin_test".into(), role: "admin".into(), exp: usize::MAX, iat: 0, imp_by: None, team_view_team_id: None, team_view_by: None, admin_entry_hash: None };
        let input = serde_json::from_value(serde_json::json!({"username":"manualmerchant", "password":"validpassword", "merchant_code":"MERCHANT", "expected_merchant_id":merchant_id.to_string()})).unwrap();
        let created = crate::api::users::create_user(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Extension(claims.clone()), axum::Extension(ctx.clone()), axum::Json(input)).await.unwrap().0;
        let created_row: (i64, f64, f64, String) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE id = $1").bind(&created.id).fetch_one(&pool).await.unwrap();
        assert_eq!(created_row, (merchant_id, 0.0, 0.0, "merchant".into()));
        let input = serde_json::from_value(serde_json::json!({"username":"manualexplicit", "password":"validpassword", "merchant_code":"MERCHANT", "balance":4.0, "gift_balance":1.25, "user_group":"default"})).unwrap();
        let explicit = crate::api::users::create_user(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Extension(claims.clone()), axum::Extension(ctx.clone()), axum::Json(input)).await.unwrap().0;
        let explicit_row: (i64, f64, f64, String) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE id = $1").bind(&explicit.id).fetch_one(&pool).await.unwrap();
        assert_eq!(explicit_row, (merchant_id, 4.0, 1.25, "default".into()));
        let manual_records: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recharge_records WHERE user_id = $1 AND recharge_type = 'manual'").bind(&explicit.id).fetch_one(&pool).await.unwrap();
        assert_eq!(manual_records, 2);
        let input = serde_json::from_value(serde_json::json!({"username":"staleowner", "password":"validpassword", "merchant_code":"INVALID", "expected_merchant_id":merchant_id.to_string()})).unwrap();
        let rejected = crate::api::users::create_user(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Extension(claims.clone()), axum::Extension(ctx.clone()), axum::Json(input)).await;
        assert!(matches!(rejected, Err(crate::error::AppError::Conflict(_))));
        let stale_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username = 'staleowner'").fetch_one(&pool).await.unwrap();
        assert_eq!(stale_count, 0);
        let group_id: i64 = sqlx::query_scalar("INSERT INTO admin_groups (name) VALUES ('Test') RETURNING id").fetch_one(&pool).await.unwrap();
        let input = serde_json::from_value(serde_json::json!({"username":"merchantadmin", "password":"validpassword", "merchant_code":"MERCHANT", "role":"admin", "admin_group_id":group_id})).unwrap();
        let rejected = crate::api::users::create_user(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Extension(claims), axum::Extension(ctx), axum::Json(input)).await;
        assert!(matches!(rejected, Err(crate::error::AppError::Forbidden(_))));
        super::save_verification_code(&state, "buyer@example.com", "", "123456", "register").await.unwrap();
        sqlx::query("UPDATE plugins SET is_enabled = 0 WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
        let email_json = serde_json::json!({"email":"buyer@example.com", "code":"123456", "password":"validpassword", "merchant_code":"MERCHANT"});
        let response = super::register_email(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(serde_json::from_value(email_json.clone()).unwrap())).await;
        assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
        super::verify_email_code(&state, "buyer@example.com", "123456", "register", false).await.unwrap();
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        let response = super::register_email(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(serde_json::from_value(email_json.clone()).unwrap())).await;
        assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
        super::verify_email_code(&state, "buyer@example.com", "123456", "register", false).await.unwrap();
        sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        let response = super::register_email(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(serde_json::from_value(email_json).unwrap())).await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let email_user: (i64, f64, f64, String) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE email = 'buyer@example.com'").fetch_one(&pool).await.unwrap();
        assert_eq!(email_user, (merchant_id, 0.0, 0.75, "merchant".into()));
        super::save_verification_code(&state, "", "13800138000", "123456", "register").await.unwrap();
        let mobile_json = serde_json::json!({"mobile":"13800138000", "code":"123456", "password":"validpassword", "merchant_code":"MERCHANT"});
        sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        let response = super::register_mobile(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(serde_json::from_value(mobile_json.clone()).unwrap())).await;
        assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
        super::verify_sms_code(&state, "13800138000", "123456", "register", false).await.unwrap();
        sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        let response = super::register_mobile(axum::extract::State(state.clone()), axum::extract::ConnectInfo(peer), headers.clone(), axum::Json(serde_json::from_value(mobile_json).unwrap())).await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let mobile_user: (i64, f64, f64, String) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group FROM users WHERE mobile = '13800138000'").fetch_one(&pool).await.unwrap();
        assert_eq!(mobile_user, (merchant_id, 0.0, 0.75, "merchant".into()));
        let merchant_gifts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recharge_records r JOIN users u ON u.id = r.user_id WHERE u.merchant_id = $1 AND r.recharge_type = 'gift' AND r.amount = 0.75").bind(merchant_id).fetch_one(&pool).await.unwrap();
        assert_eq!(merchant_gifts, 3);
        let settings = crate::api::settings::load_all_settings(&state).await.unwrap();
        let session = super::WechatPendingSession {
            wechat_id: "wechat-merchant".into(), openid: "openid-merchant".into(), nickname: None, headimgurl: None,
            aff: Some(owner.1), team: Some("platform-team".into()), timezone: None, browser_nonce: None,
            merchant_code: Some("MERCHANT".into()), merchant_origin: None,
        };
        sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        assert!(matches!(super::create_wechat_user(&state, &settings, &headers, &session, "203.0.113.5", peer, None).await, Err(crate::error::AppError::Forbidden(_))));
        let wechat_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE wechat_id = 'wechat-merchant'").fetch_one(&pool).await.unwrap();
        assert_eq!(wechat_count, 0);
        sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(merchant_id).execute(&pool).await.unwrap();
        let wechat = super::create_wechat_user(&state, &settings, &headers, &session, "203.0.113.5", peer, None).await.unwrap();
        let wechat_user: (i64, f64, f64, String, Option<String>) = sqlx::query_as("SELECT merchant_id, balance, gift_balance, user_group, referred_by FROM users WHERE id = $1").bind(&wechat.id).fetch_one(&pool).await.unwrap();
        assert_eq!(wechat_user, (merchant_id, 0.0, 0.75, "merchant".into(), Some(owner.0.clone())));
        let wechat_gifts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recharge_records WHERE user_id = $1 AND recharge_type = 'gift' AND amount = 0.75").bind(&wechat.id).fetch_one(&pool).await.unwrap();
        assert_eq!(wechat_gifts, 1);
        let owner_gift: f64 = sqlx::query_scalar("SELECT gift_balance FROM users WHERE id = $1").bind(&owner.0).fetch_one(&pool).await.unwrap();
        assert_eq!(owner_gift, 29.0);
        pool.close().await;
    }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn platform_gift_invite_reward_and_daily_limit_are_preserved() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let db = crate::db::Database { pool };
        let mut tx = db.pool.begin().await.unwrap();
        sqlx::query("CREATE TEMP TABLE users (id TEXT PRIMARY KEY, user_group TEXT, referred_by TEXT, created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP) ON COMMIT DROP").execute(&mut *tx).await.unwrap();
        sqlx::query("CREATE TEMP TABLE user_levels (group_key TEXT PRIMARY KEY, marketing_enabled BIGINT, invite_reward_inviter DOUBLE PRECISION, invite_reward_invitee DOUBLE PRECISION, daily_invite_limit BIGINT, invite_target_group_key TEXT, invite_target_duration_mode TEXT, invite_target_duration_days BIGINT, invite_target_duration_hours BIGINT) ON COMMIT DROP").execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO users (id, user_group) VALUES ('inviter', 'source')").execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO user_levels VALUES ('source', 1, 1.2, 0.7, 1, 'target', 'permanent', 0, 0), ('target', 0, 0, 0, 0, '', 'permanent', 0, 0)").execute(&mut *tx).await.unwrap();
        let mut settings: crate::models::AllSettings = serde_json::from_value(serde_json::json!({})).unwrap();
        settings.marketing.enable_registration_gift = true;
        settings.marketing.gift_unique_ip = false;
        settings.marketing.gift_mode = "fixed".into();
        settings.marketing.fixed_amount = 0.4;
        let fallback = super::resolve_regular_signup_rewards(&db, &settings, None, "", &mut tx).await.unwrap();
        assert_eq!((fallback.0, fallback.1, fallback.2.as_str()), (0.4, 0.0, "注册赠送"));
        assert!(fallback.3.is_none());
        let invite = super::resolve_regular_signup_rewards(&db, &settings, Some("inviter"), "", &mut tx).await.unwrap();
        assert_eq!((invite.0, invite.1, invite.2.as_str()), (0.7, 1.2, "走专属链接注册特权赠送"));
        assert_eq!(invite.3.unwrap().target_group, "target");
        sqlx::query("INSERT INTO users (id, referred_by) VALUES ('existing', 'inviter')").execute(&mut *tx).await.unwrap();
        let limited = super::resolve_regular_signup_rewards(&db, &settings, Some("inviter"), "", &mut tx).await.unwrap();
        assert_eq!((limited.0, limited.1), (0.0, 0.0));
        assert_eq!(limited.3.unwrap().target_group, "target");
        tx.rollback().await.unwrap();
    }
}

#[cfg(test)]
mod oauth_multidomain_state_tests {
    use super::{
        bind_state_browser_nonce, generate_oauth_bind_state, generate_oauth_state,
        generate_rebind_ticket, normalize_origin, resolve_trusted_oauth_origin,
        verify_callback_browser_nonce, verify_callback_return_origin, verify_oauth_bind_state,
        verify_oauth_state, verify_rebind_ticket_hmac, COOKIE_OAUTH_NONCE,
    };

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn oauth_invite_source_preserves_state_and_cookie_priority() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let db = crate::db::Database { pool };
        let mut tx = db.pool.begin().await.unwrap();
        sqlx::query("CREATE TEMP TABLE users (id TEXT PRIMARY KEY, uid TEXT NOT NULL) ON COMMIT DROP").execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO users VALUES ('from-state', 'STATE'), ('from-cookie', 'COOKIE')").execute(&mut *tx).await.unwrap();
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(axum::http::header::COOKIE, "tokensbyte_affiliate_code=COOKIE; tokensbyte_team_invite=cookie-team".parse().unwrap());
        let from_state = super::resolve_oauth_invite_source(&db, &headers, Some(" STATE ".into()), Some("state-team".into()), None, None, None, &mut tx).await.unwrap();
        assert_eq!(from_state, (Some("from-state".into()), Some("state-team".into()), false));
        let from_cookie = super::resolve_oauth_invite_source(&db, &headers, Some(" ".into()), None, None, None, None, &mut tx).await.unwrap();
        assert_eq!(from_cookie, (Some("from-cookie".into()), Some("cookie-team".into()), false));
        let unknown = super::resolve_oauth_invite_source(&db, &headers, Some("UNKNOWN".into()), None, None, None, None, &mut tx).await.unwrap();
        assert_eq!(unknown, (None, Some("cookie-team".into()), false));
        tx.rollback().await.unwrap();
    }

    #[test]
    fn wechat_confirmation_code_has_one_concurrent_winner() {
        let session = super::WechatPendingSession {
            wechat_id: "wechat".into(), openid: "openid".into(), nickname: None, headimgurl: None,
            aff: None, team: None, timezone: None, browser_nonce: None,
            #[cfg(feature = "commercial_plugins")]
            merchant_code: None,
            #[cfg(feature = "commercial_plugins")]
            merchant_origin: None,
        };
        let code = super::issue_wechat_session_code(session);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let handles: Vec<_> = (0..8).map(|_| {
            let code = code.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || { barrier.wait(); super::consume_wechat_session_code(&code).is_ok() })
        }).collect();
        assert_eq!(handles.into_iter().map(|handle| handle.join().unwrap()).filter(|won| *won).count(), 1);
    }

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn merchant_oauth_origin_requires_active_domain_and_matching_request_host() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        sqlx::query("CREATE TEMP TABLE mc_merchants (id BIGINT PRIMARY KEY, status BIGINT NOT NULL)").execute(&pool).await.unwrap();
        sqlx::query("CREATE TEMP TABLE mc_domains (domain TEXT PRIMARY KEY, merchant_id BIGINT NOT NULL, status BIGINT NOT NULL)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_merchants VALUES (1, 1), (2, 2)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_domains VALUES ('a.example.com', 1, 1), ('b.example.com', 1, 1), ('off.example.com', 2, 1)").execute(&pool).await.unwrap();
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(axum::http::header::HOST, "a.example.com".parse().unwrap());
        let peer = "203.0.113.9:1234".parse().unwrap();
        assert_eq!(super::requested_merchant_oauth_origin(&pool, &headers, peer, Some("https://a.example.com")).await.unwrap().as_deref(), Some("https://a.example.com"));
        assert!(super::requested_merchant_oauth_origin(&pool, &headers, peer, Some("https://b.example.com")).await.unwrap().is_none());
        assert!(super::requested_merchant_oauth_origin(&pool, &headers, peer, Some("http://a.example.com")).await.unwrap().is_none());
        assert!(super::requested_merchant_oauth_origin(&pool, &headers, peer, Some("https://a.example.com:8443")).await.unwrap().is_none());
        assert!(super::verified_merchant_oauth_origin(&pool, Some("https://off.example.com")).await.unwrap().is_none());
        sqlx::query("UPDATE mc_domains SET status = 2 WHERE domain = 'a.example.com'").execute(&pool).await.unwrap();
        assert!(super::verified_merchant_oauth_origin(&pool, Some("https://a.example.com")).await.unwrap().is_none());
    }

    #[test]
    fn test_rebind_ticket_hmac_sign_and_verify() {
        let secret = "test_jwt_secret_1234567890abcdef";
        let uid = "user-uuid-001";
        let (ticket, ticket_id) = generate_rebind_ticket(secret, "mobile", uid, "13800138000");
        let verified_id =
            verify_rebind_ticket_hmac(secret, &ticket, uid, "mobile", "13800138000").unwrap();
        assert_eq!(verified_id, ticket_id);

        // 跨渠道复用拦截
        assert!(verify_rebind_ticket_hmac(secret, &ticket, uid, "email", "13800138000").is_err());
        // 跨用户复用拦截
        assert!(
            verify_rebind_ticket_hmac(secret, &ticket, "other-user", "mobile", "13800138000")
                .is_err()
        );
        // 原绑定号码变更后自动失效
        assert!(verify_rebind_ticket_hmac(secret, &ticket, uid, "mobile", "13900001111").is_err());
        // 篡改签名拦截
        let replacement = if ticket.ends_with('0') { '1' } else { '0' };
        let tampered = format!("{}{replacement}", &ticket[..ticket.len() - 1]);
        assert!(
            verify_rebind_ticket_hmac(secret, &tampered, uid, "mobile", "13800138000").is_err()
        );
    }

    #[test]
    fn test_normalize_origin() {
        assert_eq!(normalize_origin("old.com"), "https://old.com");
        assert_eq!(normalize_origin("https://new.com/"), "https://new.com");
        assert_eq!(normalize_origin("http://127.0.0.1:3000/"), "http://127.0.0.1:3000");
        assert_eq!(normalize_origin("   "), "");
    }

    #[test]
    fn test_oauth_state_with_origin_relay() {
        let secret = "test_jwt_secret_1234567890abcdef";
        let state = generate_oauth_state(
            secret,
            "wechat",
            Some("aff123"),
            Some("team456"),
            Some("Asia/Shanghai"),
            Some("https://new.com"),
        );
        let (aff, team, tz, origin) = verify_oauth_state(secret, "wechat", &state).unwrap();
        assert_eq!(aff.as_deref(), Some("aff123"));
        assert_eq!(team.as_deref(), Some("team456"));
        assert_eq!(tz.as_deref(), Some("Asia/Shanghai"));
        assert_eq!(origin.as_deref(), Some("https://new.com"));
        // 一次性消费：重复使用相同 state 必须拒绝（防重放）
        assert!(verify_oauth_state(secret, "wechat", &state).is_none());
    }

    #[test]
    fn merchant_code_is_signed_and_old_payload_remains_compatible() {
        let secret = "test_jwt_secret_1234567890abcdef";
        let state = super::generate_oauth_state_with_merchant(secret, "wechat", Some("aff"), None, None, Some("https://example.com"), Some("register"), Some("MC123"));
        let mut tampered = state.clone().into_bytes();
        let last = tampered.len() - 1;
        tampered[last] = if tampered[last] == b'0' { b'1' } else { b'0' };
        assert!(super::verify_oauth_state_with_merchant(secret, "wechat", std::str::from_utf8(&tampered).unwrap()).is_none());
        let (aff, _, _, origin, intent, merchant) = super::verify_oauth_state_with_merchant(secret, "wechat", &state).unwrap();
        assert_eq!(aff.as_deref(), Some("aff"));
        assert_eq!(origin.as_deref(), Some("https://example.com"));
        assert_eq!(intent.as_deref(), Some("register"));
        assert_eq!(merchant.as_deref(), Some("MC123"));
        assert!(super::verify_oauth_state_with_merchant(secret, "wechat", &state).is_none());
    }

    #[test]
    fn merchant_registration_return_is_signed_and_allowlisted() {
        let secret = "test_jwt_secret_1234567890abcdef";
        let state = super::generate_oauth_state_with_merchant(secret, "google", None, None, None, None, Some("merchant_register"), None);
        let (_, _, _, _, intent, _) = super::verify_oauth_state_with_merchant(secret, "google", &state).unwrap();
        assert_eq!(intent.as_deref(), Some("merchant_register"));
        let state = super::generate_oauth_state_with_merchant(secret, "google", None, None, None, None, Some("https://evil.example"), None);
        let (_, _, _, _, intent, _) = super::verify_oauth_state_with_merchant(secret, "google", &state).unwrap();
        assert_eq!(intent, None);
    }

    #[test]
    fn test_oauth_state_without_origin_fallback() {
        let secret = "test_jwt_secret_1234567890abcdef";
        let state = generate_oauth_state(secret, "wechat", None, None, None, None);
        let (aff, team, tz, origin) = verify_oauth_state(secret, "wechat", &state).unwrap();
        assert_eq!(aff, None);
        assert_eq!(team, None);
        assert_eq!(tz, None);
        assert_eq!(origin, None);
    }

    #[test]
    fn test_oauth_bind_state_with_origin() {
        let secret = "test_jwt_secret_1234567890abcdef";
        let uid = "018f3a8b-1111-7777-8888-999999999999";
        let state = generate_oauth_bind_state(secret, "bind", "wechat", uid, Some("https://new.com"));
        let (action, provider, user_id, origin) =
            verify_oauth_bind_state(secret, &state).unwrap();
        assert_eq!(action, "bind");
        assert_eq!(provider, "wechat");
        assert_eq!(user_id, uid);
        assert_eq!(origin.as_deref(), Some("https://new.com"));
        // 绑定 state 同样严格单次有效
        assert!(verify_oauth_bind_state(secret, &state).is_none());
    }

    #[test]
    fn test_trusted_origin_blocks_spoofed_domain_port_and_scheme_downgrade() {
        let req_base = "https://console.example.com";
        let cfg_base = "https://console.example.com";
        assert_eq!(
            resolve_trusted_oauth_origin(
                Some("https://console.example.com"),
                req_base,
                cfg_base,
                None,
            )
            .as_deref(),
            Some("https://console.example.com")
        );
        // 拦截开放重定向至第三方恶意域名
        assert!(resolve_trusted_oauth_origin(
            Some("https://evil.com"),
            req_base,
            cfg_base,
            None,
        )
        .is_none());
        // 拦截同域非受信端口篡改
        assert!(resolve_trusted_oauth_origin(
            Some("https://console.example.com:8443"),
            req_base,
            cfg_base,
            None,
        )
        .is_none());
        // 拦截 HTTPS 降级为 HTTP
        assert!(resolve_trusted_oauth_origin(
            Some("http://console.example.com"),
            req_base,
            cfg_base,
            None,
        )
        .is_none());
        // 回调出口二次校验同样拒绝非受信 origin
        assert!(verify_callback_return_origin(
            Some("https://evil.com"),
            req_base,
            cfg_base,
            None,
            None,
        )
        .is_err());
    }

    #[test]
    fn test_callback_browser_nonce_prevents_csrf() {
        let state = "google_1710000000_abcdef_-_0123456789abcdef";
        let nonce = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
        bind_state_browser_nonce(state, nonce);

        // 无 Cookie 的跨会话请求（同源回调）必须拦截
        let empty_headers = axum::http::HeaderMap::new();
        assert!(verify_callback_browser_nonce(
            &empty_headers,
            "unknown-state",
            "https://console.example.com",
            Some("https://console.example.com"),
        ).is_err());
        assert!(verify_callback_browser_nonce(
            &empty_headers,
            state,
            "https://console.example.com",
            Some("https://console.example.com"),
        )
        .is_err());

        // 绑定后携带正确 Cookie 的请求放行
        bind_state_browser_nonce(state, nonce);
        let mut valid_headers = axum::http::HeaderMap::new();
        valid_headers.insert(
            axum::http::header::COOKIE,
            format!("{COOKIE_OAUTH_NONCE}={nonce}").parse().unwrap(),
        );
        assert_eq!(
            verify_callback_browser_nonce(
                &valid_headers,
                state,
                "https://console.example.com",
                Some("https://console.example.com"),
            )
            .unwrap()
            .as_deref(),
            Some(nonce)
        );

        // 微信 WxLogin self_redirect=true 在 iframe 内回调时因 SameSite=Lax 未携带 Cookie：
        // 返回 expected_nonce 交由父窗口同源 /auth/exchange-login-code 强校验；若携带了错误 Cookie 仍拦截
        bind_state_browser_nonce(state, nonce);
        let mut iframe_headers = axum::http::HeaderMap::new();
        iframe_headers.insert("sec-fetch-dest", "iframe".parse().unwrap());
        assert_eq!(
            verify_callback_browser_nonce(
                &iframe_headers,
                state,
                "https://console.example.com",
                Some("https://console.example.com"),
            )
            .unwrap()
            .as_deref(),
            Some(nonce)
        );

        bind_state_browser_nonce(state, nonce);
        iframe_headers.insert(
            axum::http::header::COOKIE,
            format!("{COOKIE_OAUTH_NONCE}=00000000000000000000000000000000")
                .parse()
                .unwrap(),
        );
        assert!(verify_callback_browser_nonce(
            &iframe_headers,
            state,
            "https://console.example.com",
            Some("https://console.example.com"),
        )
        .is_err());
    }
}

#[cfg(test)]
mod site_login_plan_tests {
    use super::{
        resolve_site_login_plan, site_login_not_found_message, SiteLoginMode, SiteLoginPlan,
    };
    use crate::models::{LoginSettings, RegistrationSettings};

    fn settings(
        username_login: bool,
        username_reg: bool,
        email_login: bool,
        mobile_login: bool,
    ) -> (LoginSettings, RegistrationSettings) {
        (
            LoginSettings {
                enable_username_login: username_login,
                enable_mobile_login: mobile_login,
                enable_email_login: email_login,
                enable_wechat_login: false,
                enable_google_login: false,
                enable_totp: true,
                enable_totp_banner: false,
                totp_policy: "silent".to_string(),
                totp_enforced_actions: vec!["login".to_string()],
                ..LoginSettings::default()
            },
            RegistrationSettings {
                enable_username_registration: username_reg,
                ..RegistrationSettings::default()
            },
        )
    }

    #[test]
    fn username_tab_supports_email_when_email_login_enabled() {
        let (login, reg) = settings(true, false, true, false);
        assert_eq!(
            resolve_site_login_plan(Some("username"), "user@example.com", &login, &reg).unwrap(),
            SiteLoginPlan {
                mode: SiteLoginMode::Username,
                lookup_username_or_uid: true,
                lookup_email: true,
                lookup_mobile: false,
            }
        );
        assert_eq!(
            resolve_site_login_plan(Some("username"), "alice", &login, &reg).unwrap(),
            SiteLoginPlan {
                mode: SiteLoginMode::Username,
                lookup_username_or_uid: true,
                lookup_email: false,
                lookup_mobile: false,
            }
        );
        assert_eq!(
            site_login_not_found_message(SiteLoginMode::Username, "user@example.com", true),
            "未找到该邮箱对应的账号"
        );
        assert_eq!(
            site_login_not_found_message(SiteLoginMode::Username, "alice", true),
            "未找到此账号，请检查用户名、邮箱或UID"
        );
    }

    #[test]
    fn username_tab_blocks_email_lookup_when_email_login_disabled() {
        let (login, reg) = settings(true, false, false, false);
        assert_eq!(
            resolve_site_login_plan(Some("username"), "user@example.com", &login, &reg).unwrap(),
            SiteLoginPlan {
                mode: SiteLoginMode::Username,
                lookup_username_or_uid: true,
                lookup_email: false,
                lookup_mobile: false,
            }
        );
        assert!(resolve_site_login_plan(Some("email"), "user@example.com", &login, &reg).is_err());
        assert_eq!(
            site_login_not_found_message(SiteLoginMode::Username, "alice", false),
            "未找到此账号，请检查用户名或UID"
        );
    }

    #[test]
    fn standalone_email_tab_preserved_when_enabled() {
        let (login, reg) = settings(true, false, true, false);
        assert_eq!(
            resolve_site_login_plan(Some("email"), "user@example.com", &login, &reg).unwrap(),
            SiteLoginPlan {
                mode: SiteLoginMode::Email,
                lookup_username_or_uid: false,
                lookup_email: true,
                lookup_mobile: false,
            }
        );
    }

    #[test]
    fn disabled_username_login_rejects_username_unless_email_enabled() {
        let (login_email_only, reg) = settings(false, false, true, false);
        assert!(
            resolve_site_login_plan(Some("username"), "alice", &login_email_only, &reg).is_err()
        );
        assert_eq!(
            resolve_site_login_plan(None, "user@example.com", &login_email_only, &reg).unwrap(),
            SiteLoginPlan {
                mode: SiteLoginMode::Username,
                lookup_username_or_uid: false,
                lookup_email: true,
                lookup_mobile: false,
            }
        );

        let (all_off, reg_off) = settings(false, false, false, false);
        assert!(resolve_site_login_plan(Some("username"), "alice", &all_off, &reg_off).is_err());
        assert!(
            resolve_site_login_plan(Some("username"), "user@example.com", &all_off, &reg_off)
                .is_err()
        );
    }

    #[test]
    fn calc_gift_amount_supports_decimal_random_and_defaults_unique_ip() {
        let def = crate::models::MarketingSettings::default();
        assert!(def.gift_unique_ip);
        assert_eq!(def.gift_unique_ip_hours, 48);

        let parsed: crate::models::MarketingSettings =
            serde_json::from_str(r#"{"enable_registration_gift":true,"gift_mode":"random","min_amount":0.1,"max_amount":0.3}"#).unwrap();
        assert!(parsed.gift_unique_ip);
        assert_eq!(parsed.gift_unique_ip_hours, 48);
        for _ in 0..20 {
            let amt = super::calc_gift_amount(&parsed);
            assert!((0.1..=0.3).contains(&amt), "unexpected gift amount: {amt}");
            assert!(
                ((amt * 1_000.0).round() - amt * 1_000.0).abs() < 1e-6,
                "random gift amount should have at most 3 decimal places: {amt}"
            );
        }
    }

    #[test]
    fn eval_invite_reg_flags_requires_marketing_enabled() {
        assert_eq!(
            super::eval_invite_reg_flags(0, 1, 1),
            super::InviteRegConfigResponse {
                allow_username_reg: false,
                allow_email_reg: false,
            }
        );
        assert_eq!(
            super::eval_invite_reg_flags(1, 1, 0),
            super::InviteRegConfigResponse {
                allow_username_reg: true,
                allow_email_reg: false,
            }
        );
        assert_eq!(
            super::eval_invite_reg_flags(1, 0, 1),
            super::InviteRegConfigResponse {
                allow_username_reg: false,
                allow_email_reg: true,
            }
        );
        assert_eq!(
            super::eval_invite_reg_flags(1, 1, 1),
            super::InviteRegConfigResponse {
                allow_username_reg: true,
                allow_email_reg: true,
            }
        );
    }

    #[test]
    fn register_user_request_ignores_privileged_wallet_and_role_fields() {
        let parsed: crate::models::RegisterUserRequest = serde_json::from_str(
            r#"{
                "username": "alice01",
                "password": "Password123!",
                "aff": "1000000001",
                "invite_aff": "1000000002",
                "team": "TEAM99",
                "timezone": "Asia/Shanghai",
                "balance": 999999.0,
                "gift_balance": 888888.0,
                "role": "admin",
                "admin_group_id": 1,
                "user_group": "vip",
                "referred_by": "root"
            }"#,
        )
        .unwrap();
        assert_eq!(parsed.username, "alice01");
        assert_eq!(parsed.password, "Password123!");
        assert_eq!(parsed.aff.as_deref(), Some("1000000001"));
        assert_eq!(parsed.invite_aff.as_deref(), Some("1000000002"));
        assert_eq!(parsed.team.as_deref(), Some("TEAM99"));
        assert_eq!(parsed.timezone.as_deref(), Some("Asia/Shanghai"));
    }

    #[test]
    fn effective_register_aff_candidates_enforces_invite_aff_fallback_when_global_closed() {
        // 全局开放时：仅按 aff 归因，不自动拿 invite_aff 兜底，缺省即为官网自然注册
        assert_eq!(
            super::effective_register_aff_candidates(true, None, Some("1000000002")),
            [None, None]
        );
        assert_eq!(
            super::effective_register_aff_candidates(
                true,
                Some(" 1000000001 "),
                Some("1000000002")
            ),
            [Some("1000000001"), None]
        );

        // 全局关闭、仅靠邀请专属注册放行时：
        // 1) 调用方同时传了 1 天锁定的 aff 与当前链接 invite_aff：优先尝试 aff，无效再回退 invite_aff
        assert_eq!(
            super::effective_register_aff_candidates(false, Some("1000000001"), Some("1000000002")),
            [Some("1000000001"), Some("1000000002")]
        );
        // 2) 调用方故意漏传 aff 或传空白字符串企图洗白为官网账号：强制使用 invite_aff 归因
        assert_eq!(
            super::effective_register_aff_candidates(false, None, Some(" 1000000002 ")),
            [Some("1000000002"), None]
        );
        assert_eq!(
            super::effective_register_aff_candidates(false, Some("   "), Some("1000000002")),
            [Some("1000000002"), None]
        );
        // 3) aff 与 invite_aff 相同则去重只查一次
        assert_eq!(
            super::effective_register_aff_candidates(false, Some("1000000002"), Some("1000000002")),
            [Some("1000000002"), None]
        );
    }

    #[test]
    fn oauth_registration_gate_allows_existing_login_but_blocks_new_signups_when_closed() {
        let closed = RegistrationSettings::default();
        assert!(!closed.enable_wechat_registration);
        assert!(!closed.enable_google_registration);

        // 关闭注册时：已绑定老用户在登录页正常放行
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Wechat,
            None,
            true
        )
        .is_ok());
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Google,
            None,
            true
        )
        .is_ok());

        // 关闭注册时：未绑定三方身份在登录页试图自动建号 -> 拦截
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Wechat,
            None,
            false
        )
        .is_err());
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Google,
            None,
            false
        )
        .is_err());

        // 关闭注册时：显式携带 intent=register（即便已有绑定账号试图走一微信多号新建）-> 拦截
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Wechat,
            Some("register"),
            true
        )
        .is_err());
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Google,
            Some("register"),
            true
        )
        .is_err());

        // 开启注册时：全部放行
        let opened = RegistrationSettings {
            enable_wechat_registration: true,
            enable_google_registration: true,
            ..RegistrationSettings::default()
        };
        assert!(super::check_oauth_registration_gate(
            &opened,
            super::OAuthRegProvider::Wechat,
            None,
            false
        )
        .is_ok());
        assert!(super::check_oauth_registration_gate(
            &opened,
            super::OAuthRegProvider::Wechat,
            Some("register"),
            true
        )
        .is_ok());
        assert!(super::check_oauth_registration_gate(
            &opened,
            super::OAuthRegProvider::Google,
            Some("register"),
            false
        )
        .is_ok());
    }

    #[test]
    fn oauth_error_redirect_url_formats_safe_frontend_target() {
        let forbidden = crate::error::AppError::Forbidden(
            "该谷歌账号未绑定用户，且当前站点未开启谷歌注册".to_string(),
        );
        let url = super::oauth_error_redirect_url(
            Some("https://app.example.com/"),
            false,
            None,
            &forbidden,
        );
        assert!(url.starts_with("https://app.example.com/login?oauth_error="));
        assert!(url.contains("%E8%AF%A5%E8%B0%B7%E6%AD%8C"));

        let reg_url = super::oauth_error_redirect_url(
            None,
            true,
            Some("wechat"),
            &crate::error::AppError::Forbidden("微信注册未开启".to_string()),
        );
        assert!(reg_url.starts_with("/register?oauth_error="));
        assert!(reg_url.ends_with("&type=wechat"));

        let internal = crate::error::AppError::Internal("secret db stack trace".to_string());
        let sanitized = super::oauth_error_redirect_url(None, false, None, &internal);
        assert!(sanitized.starts_with("/login?oauth_error="));
        assert!(!sanitized.contains("secret"));
    }

    #[test]
    fn admin_entry_header_requires_exact_configured_path() {
        assert!(super::admin_entry_matches("", Some("admin1688")));
        assert!(super::admin_entry_matches("/ops99/", Some(" /ops99 ")));
        assert!(!super::admin_entry_matches("ops99", None));
        assert!(!super::admin_entry_matches("ops99", Some("")));
        assert!(!super::admin_entry_matches("ops99", Some("admin1688")));
    }

    #[test]
    fn admin_init_status_response_only_exposes_prefix_when_uninitialized() {
        let init_done = super::AdminInitStatusResponse {
            initialized: true,
            admin_api_prefix: None,
            admin_path: None,
        };
        let done_val = serde_json::to_value(&init_done).unwrap();
        assert_eq!(done_val["initialized"], true);
        assert!(!done_val.as_object().unwrap().contains_key("admin_api_prefix"));
        assert!(!done_val.as_object().unwrap().contains_key("admin_path"));

        let fresh = super::AdminInitStatusResponse {
            initialized: false,
            admin_api_prefix: Some("/api/_k7m2p9x4/v1".to_string()),
            admin_path: Some("k7m2p9".to_string()),
        };
        let fresh_val = serde_json::to_value(&fresh).unwrap();
        assert_eq!(fresh_val["initialized"], false);
        assert_eq!(fresh_val["admin_api_prefix"], "/api/_k7m2p9x4/v1");
        assert_eq!(fresh_val["admin_path"], "k7m2p9");
    }

    #[test]
    fn extract_totp_code_prefers_header_and_trims() {
        let mut headers = axum::http::HeaderMap::new();
        assert_eq!(super::extract_totp_code(&headers, Some(" 123456 ")), Some("123456"));
        assert_eq!(super::extract_totp_code(&headers, Some("   ")), None);

        headers.insert("x-totp-code", " 654321 ".parse().unwrap());
        assert_eq!(super::extract_totp_code(&headers, Some("111111")), Some("654321"));
    }

    #[test]
    fn extract_admin_password_prefers_header_and_keeps_raw_spaces() {
        let mut headers = axum::http::HeaderMap::new();
        assert_eq!(super::extract_admin_password(&headers), None);

        headers.insert("x-admin-password", "   ".parse().unwrap());
        assert_eq!(super::extract_admin_password(&headers), None);

        headers.insert("x-admin-password", " HdrPass1! ".parse().unwrap());
        assert_eq!(super::extract_admin_password(&headers), Some(" HdrPass1! "));
    }

    #[test]
    fn wechat_oauth_callback_response_sets_frame_ancestors_csp() {
        let cross = super::wechat_oauth_callback_response(
            "https://app.example.com/login?code=abc123&type=wechat",
        );
        assert_eq!(
            cross
                .headers()
                .get(axum::http::header::CONTENT_SECURITY_POLICY)
                .and_then(|v| v.to_str().ok()),
            Some("frame-ancestors 'self' https://app.example.com")
        );

        let same = super::wechat_oauth_callback_response("/login?code=abc123&type=wechat");
        assert_eq!(
            same.headers()
                .get(axum::http::header::CONTENT_SECURITY_POLICY)
                .and_then(|v| v.to_str().ok()),
            Some("frame-ancestors 'self'")
        );
    }

    #[test]
    fn resolve_reset_password_channel_enforces_per_method_gates_and_exclusivity() {
        use super::{resolve_reset_password_channel, PasswordRecoveryChannel};
        use crate::models::{EffectivePasswordRecovery, ResetPasswordRequest};

        let base_req = || ResetPasswordRequest {
            method: None,
            email: None,
            mobile: None,
            account: None,
            code: "123456".to_string(),
            new_password: "NewPassword123!".to_string(),
            uid: None,
        };

        // 全部关闭时任何通道一律 403 拦截
        let all_off = EffectivePasswordRecovery::default();
        let mut req = base_req();
        req.email = Some("user@example.com".to_string());
        assert!(matches!(
            resolve_reset_password_channel(&req, all_off),
            Err(crate::error::AppError::Forbidden(_))
        ));

        // 仅开启邮箱找回：放行邮箱，拒绝手机与 2FA
        let email_only = EffectivePasswordRecovery {
            email: true,
            mobile: false,
            totp: false,
        };
        assert_eq!(
            resolve_reset_password_channel(&req, email_only).unwrap(),
            PasswordRecoveryChannel::Email
        );
        let mut mobile_req = base_req();
        mobile_req.mobile = Some("13800138000".to_string());
        assert!(matches!(
            resolve_reset_password_channel(&mobile_req, email_only),
            Err(crate::error::AppError::Forbidden(_))
        ));
        let mut totp_req = base_req();
        totp_req.method = Some("totp".to_string());
        totp_req.account = Some("alice".to_string());
        assert!(matches!(
            resolve_reset_password_channel(&totp_req, email_only),
            Err(crate::error::AppError::Forbidden(_))
        ));

        // 仅开启 2FA 找回：放行 2FA（显式/隐式均支持），拒绝手机与邮箱
        let totp_only = EffectivePasswordRecovery {
            email: false,
            mobile: false,
            totp: true,
        };
        assert_eq!(
            resolve_reset_password_channel(&totp_req, totp_only).unwrap(),
            PasswordRecoveryChannel::Totp
        );
        totp_req.method = None;
        assert_eq!(
            resolve_reset_password_channel(&totp_req, totp_only).unwrap(),
            PasswordRecoveryChannel::Totp
        );
        assert!(matches!(
            resolve_reset_password_channel(&req, totp_only),
            Err(crate::error::AppError::Forbidden(_))
        ));

        // 混合字段或未知 method 均返回 400
        let all_on = EffectivePasswordRecovery {
            email: true,
            mobile: true,
            totp: true,
        };
        let mut mixed = base_req();
        mixed.email = Some("user@example.com".to_string());
        mixed.account = Some("alice".to_string());
        assert!(matches!(
            resolve_reset_password_channel(&mixed, all_on),
            Err(crate::error::AppError::BadRequest(_))
        ));
        let mut bad_method = base_req();
        bad_method.method = Some("sms".to_string());
        bad_method.mobile = Some("13800138000".to_string());
        assert!(matches!(
            resolve_reset_password_channel(&bad_method, all_on),
            Err(crate::error::AppError::BadRequest(_))
        ));
    }

    #[test]
    fn looks_like_mobile_identifier_distinguishes_phones_from_usernames() {
        assert!(super::looks_like_mobile_identifier("13800138000"));
        assert!(super::looks_like_mobile_identifier("+86 138-0013-8000"));
        assert!(super::looks_like_mobile_identifier("+1 415-555-2671"));
        assert!(!super::looks_like_mobile_identifier("alice01"));
        assert!(!super::looks_like_mobile_identifier("100001"));
        assert!(!super::looks_like_mobile_identifier("user@example.com"));
    }

    #[test]
    fn merchant_register_oauth_intent_is_gated_by_registration_flags() {
        let closed = RegistrationSettings::default();
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Wechat,
            Some("merchant_register"),
            true
        )
        .is_err());
        assert!(super::check_oauth_registration_gate(
            &closed,
            super::OAuthRegProvider::Google,
            Some("merchant_register"),
            true
        )
        .is_err());
    }

    #[test]
    fn email_strict_mode_blocks_new_registration_but_syntax_allows_legacy_recovery() {
        let strict = RegistrationSettings {
            email_validation_strict: true,
            ..RegistrationSettings::default()
        };
        assert!(super::validate_email(&strict, "john.doe@gmail.com").is_err());
        assert!(super::validate_email_syntax("john.doe@gmail.com").is_ok());
        assert!(super::validate_email_syntax("bad email@gmail.com").is_err());
    }

    #[tokio::test]
    async fn user_login_progressive_response_contract_emits_429_retry_after_and_401_details() {
        use crate::middleware::rate_limit::{
            UserLoginFailureOutcome, UserLoginLockInfo, UserLoginLockScope,
        };

        let retry_resp = super::user_login_failure_response(
            axum::http::StatusCode::UNAUTHORIZED,
            UserLoginFailureOutcome::Retryable {
                message: "密码错误（再错 1 次将锁定 1 分钟）".to_string(),
                failed_attempts: 4,
                remaining_attempts: 1,
                next_lock_secs: 60,
            },
        );
        assert_eq!(retry_resp.status(), axum::http::StatusCode::UNAUTHORIZED);
        let bytes = axum::body::to_bytes(retry_resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["error"]["code"], "401");
        assert_eq!(json["error"]["failed_attempts"], 4);
        assert_eq!(json["error"]["remaining_attempts"], 1);
        assert_eq!(json["error"]["next_lock_secs"], 60);

        let lock_resp = super::user_login_lockout_response(&UserLoginLockInfo {
            scope: UserLoginLockScope::Account,
            retry_after_secs: 300,
            lock_level: 2,
            failed_attempts: 6,
            next_lock_secs: Some(900),
            message: "密码连续错误 6 次，已锁定 5 分钟".to_string(),
        });
        assert_eq!(lock_resp.status(), axum::http::StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            lock_resp
                .headers()
                .get(axum::http::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()),
            Some("300")
        );
        let bytes = axum::body::to_bytes(lock_resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["error"]["code"], "429");
        assert_eq!(json["error"]["error_code"], "LOGIN_LOCKED");
        assert_eq!(json["error"]["scope"], "account");
        assert_eq!(json["error"]["retry_after_secs"], 300);
        assert_eq!(json["error"]["lock_level"], 2);
        assert_eq!(json["error"]["failed_attempts"], 6);
        assert_eq!(json["error"]["next_lock_secs"], 900);

        assert_eq!(
            super::normalize_user_login_alias_key(
                super::SiteLoginMode::Mobile,
                "+86 138-0013-8000"
            ),
            super::normalize_user_login_alias_key(super::SiteLoginMode::Mobile, "13800138000")
        );
    }

    #[test]
    fn site_mode_and_maintenance_auth_gates() {
        let mut reg = crate::api::settings::default_registration_settings();
        reg.enable_wechat_registration = true;
        reg.enable_google_registration = true;

        // 1. 常规正常运行模式：全部放行
        let normal = crate::api::settings::default_site_settings();
        assert!(super::ensure_user_portal_open(&normal).is_ok());
        assert!(super::ensure_registration_allowed(&normal).is_ok());
        assert!(super::ensure_password_recovery_allowed(&normal).is_ok());
        assert!(super::ensure_oauth_registration_allowed(
            &normal,
            &reg,
            super::OAuthRegProvider::Wechat,
            None,
            false,
        )
        .is_ok());

        // 2. 常规关站维护模式：允许老用户登录（含已绑定 OAuth 老账号），拦截注册/找回与新号 OAuth 自动建号
        let mut maint = normal.clone();
        maint.site_maintenance = true;
        assert!(super::ensure_user_portal_open(&maint).is_ok());
        assert!(super::ensure_registration_allowed(&maint).is_err());
        assert!(super::ensure_password_recovery_allowed(&maint).is_err());
        assert!(super::ensure_oauth_registration_allowed(
            &maint,
            &reg,
            super::OAuthRegProvider::Wechat,
            None,
            true,
        )
        .is_ok());
        assert!(super::ensure_oauth_registration_allowed(
            &maint,
            &reg,
            super::OAuthRegProvider::Wechat,
            None,
            false,
        )
        .is_err());
        assert!(super::ensure_oauth_registration_allowed(
            &maint,
            &reg,
            super::OAuthRegProvider::Google,
            Some("register"),
            true,
        )
        .is_err());

        // 3. 卡池模式：所有用户端登录/注册/找回与 OAuth（含老账号）全部拦截
        let mut card_pool = normal;
        card_pool.site_mode = crate::models::settings::SITE_MODE_CARD_POOL.to_string();
        assert!(super::ensure_user_portal_open(&card_pool).is_err());
        assert!(super::ensure_registration_allowed(&card_pool).is_err());
        assert!(super::ensure_password_recovery_allowed(&card_pool).is_err());
        assert!(super::ensure_oauth_registration_allowed(
            &card_pool,
            &reg,
            super::OAuthRegProvider::Wechat,
            None,
            true,
        )
        .is_err());
    }
}
