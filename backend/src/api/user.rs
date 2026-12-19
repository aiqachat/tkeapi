/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{
    BindEmailRequest, BindMobileRequest, ProfileUpdateRequest, RechargeRecord,
    SendCurrentBindCodeRequest, UnbindRequest, User, UserDiscountedModel,
    VerifyCurrentBindCodeRequest, WalletStats,
};
use crate::AppState;
use axum::{
    extract::{ConnectInfo, Extension, Path, Query, State},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use chrono::Datelike;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const PROFILE_USER_SQL: &str = "SELECT u.*, ul.name as level_name, ul.id as level_id, ul.allow_view_log_details, ul.invoice_enabled, ul.invoice_mode, ul.invoice_config, ul.marketing_enabled, ul.commission_ratio, ul.team_enabled FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?";

pub(crate) async fn load_profile_user(
    state: &Arc<AppState>,
    claims: &auth::Claims,
) -> AppResult<User> {
    let mut user: User = sqlx::query_as(&state.db.format_query(PROFILE_USER_SQL))
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    crate::api::auth::sanitize_user_for_client(&mut user);
    if let Some((view_team_id, _)) = claims.team_view_scope() {
        // 团队创建者「查看成员空间」只读视角：脱敏成员全部个人资产与隐私信息，仅保留空间展示身份
        user.email.clear();
        user.first_name = None;
        user.last_name = None;
        user.birth_ym = None;
        user.mobile = None;
        user.wechat_id = None;
        user.wechat_name = None;
        user.google_id = None;
        user.google_name = None;
        user.balance = 0.0;
        user.used_quota = 0.0;
        user.gift_balance = 0.0;
        user.gift_used_quota = 0.0;
        user.credit_limit = 0.0;
        user.commission_balance = 0.0;
        user.referred_by = None;
        user.notification_preferences = None;
        user.totp_enabled = 0;
        user.invoice_enabled = Some(0);
        user.marketing_enabled = Some(0);
        user.commission_ratio = None;
        user.team_max_owned_override = None;
        user.team_max_joined_override = None;
        user.team_max_members_override = None;
        user.team_enabled_override = None;
        user.current_team_id = view_team_id;
        user.team_enabled = Some(1);
        user.team_view_readonly = Some(true);
        return Ok(user);
    }
    crate::admin_permission::hydrate_user_admin_permissions(state, &mut user).await?;
    if claims.imp_by.is_some() {
        user.admin_impersonated = Some(true);
    }

    Ok(user)
}

/// 拒绝管理员后台代入会话（`imp_by`）执行账号凭据、2FA、联系方式换绑与资金划转等敏感操作
fn ensure_not_impersonated(claims: &auth::Claims) -> AppResult<()> {
    if claims.imp_by.is_some() {
        return Err(AppError::Forbidden(
            "管理员代入预览会话禁止执行账号安全与资金敏感操作".to_string(),
        ));
    }
    Ok(())
}

pub async fn get_profile(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<User>> {
    Ok(Json(load_profile_user(&state, &claims).await?))
}

pub async fn update_profile(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<ProfileUpdateRequest>,
) -> AppResult<Json<User>> {
    let mut user: User = sqlx::query_as(&state.db.format_query(PROFILE_USER_SQL))
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if let Some(ref nickname) = request.nickname {
        let valid_nickname =
            crate::models::user::validate_nickname(nickname).map_err(AppError::BadRequest)?;
        user.nickname = Some(valid_nickname);
    }
    crate::models::user::assign_profile_identity(
        &mut user.first_name,
        &mut user.last_name,
        &mut user.birth_ym,
        request.first_name,
        request.last_name,
        request.birth_ym,
    )
    .map_err(AppError::BadRequest)?;
    // 邮箱/手机/微信不得通过资料接口直接改写，必须走验证码绑定接口，防止未验证绑定被找回密码利用
    if request.email.is_some() || request.mobile.is_some() || request.wechat_id.is_some() {
        return Err(AppError::BadRequest(
            "请通过安全绑定流程修改邮箱、手机号或微信".to_string(),
        ));
    }
    if let Some(timezone) = request.timezone {
        let trimmed = timezone.trim();
        user.timezone = if trimmed.is_empty() {
            None
        } else {
            Some(
                crate::time_system::try_iana_timezone_name(trimmed)
                    .unwrap_or_else(|| trimmed.to_string()),
            )
        };
    }
    if let Some(ref language) = request.language {
        user.language =
            crate::models::user::normalize_user_language(language).map_err(AppError::BadRequest)?;
    }
    if let Some(prefs) = request.notification_preferences {
        let site_settings = crate::api::settings::load_all_settings(&state).await?;
        let merged = crate::services::notification::merge_user_prefs_json_with_site(
            user.notification_preferences.as_deref(),
            &prefs,
            Some(&site_settings.notification),
        )?;
        user.notification_preferences = Some(merged);
    }

    let mut password_changed = false;
    if let Some(password) = request.password {
        if !password.is_empty() {
            ensure_not_impersonated(&claims)?;
            if claims.role != "admin"
                && crate::api::settings::load_site_settings(&state)
                    .await?
                    .is_maintenance_mode()
            {
                return Err(AppError::Forbidden(
                    "站点当前处于关站维护模式，暂不支持修改密码".to_string(),
                ));
            }
            // 管理员与普通用户端 2FA 策略物理隔离：单键点查 login_settings，避免全量加载配置表
            let login_settings = crate::api::auth::load_login_settings(&state).await?;
            let (enforce_change_pwd, enforce_bind_totp) = if claims.role == "admin" {
                (true, login_settings.enforce_admin_totp)
            } else {
                (
                    login_settings.is_totp_action_enforced("change_password"),
                    login_settings.is_totp_enforce_mode(),
                )
            };

            if enforce_change_pwd {
                if user.totp_enabled == 1 {
                    if !auth::totp::is_in_totp_sudo_session(&user.id) {
                        let code = request
                            .totp_code
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or_default();
                        if code.is_empty() {
                            return Err(AppError::BadRequest(
                                "当前操作受两步验证保护，请输入 6 位动态验证码或备用恢复代码".to_string(),
                            ));
                        }
                        crate::api::auth::verify_totp_code_with_lock(&state, &user, code).await?;
                    }
                } else if enforce_bind_totp {
                    return Err(AppError::BadRequest(
                        "当前系统安全策略要求强制使用两步验证，您必须先绑定 2FA 验证器才可修改密码".to_string(),
                    ));
                }
            }

            auth::validate_password(&password)?;
            let lock_key = format!("pwd_verify:{}", claims.sub);
            state
                .rate_limiter
                .check_login_lock(&lock_key)
                .map_err(AppError::TooManyRequests)?;
            if let Some(old_password) = request.old_password {
                if !auth::verify_password(&old_password, &user.password_hash).unwrap_or(false) {
                    let msg = state
                        .rate_limiter
                        .record_login_failure(&lock_key, "原密码不正确");
                    return Err(AppError::BadRequest(msg));
                }
                state.rate_limiter.clear_login_failures(&lock_key);
            } else {
                return Err(AppError::BadRequest("修改密码需要验证原密码".to_string()));
            }
            user.password_hash = auth::hash_password(&password)?;
            password_changed = true;
        }
    }

    if password_changed {
        sqlx::query(&state.db.format_query(
            r#"UPDATE users SET email = ?, password_hash = ?, nickname = ?, mobile = ?, 
               wechat_id = ?, timezone = ?, language = ?, notification_preferences = ?, first_name = ?, last_name = ?, birth_ym = ?, password_changed_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP
               WHERE id = ?"#,
        ))
        .bind(&user.email)
        .bind(&user.password_hash)
        .bind(&user.nickname)
        .bind(&user.mobile)
        .bind(&user.wechat_id)
        .bind(&user.timezone)
        .bind(&user.language)
        .bind(&user.notification_preferences)
        .bind(&user.first_name)
        .bind(&user.last_name)
        .bind(&user.birth_ym)
        .bind(&user.id)
        .execute(&state.db.pool)
        .await?;
        auth::totp::revoke_totp_sudo_session(&user.id);
        crate::api::auth::clear_user_login_lockouts(
            &state,
            &user.uid,
            &user.username,
            Some(&user.email),
            user.mobile.as_deref(),
            None,
            None,
        );
    } else {
        sqlx::query(&state.db.format_query(
            r#"UPDATE users SET email = ?, password_hash = ?, nickname = ?, mobile = ?, 
               wechat_id = ?, timezone = ?, language = ?, notification_preferences = ?, first_name = ?, last_name = ?, birth_ym = ?, updated_at = CURRENT_TIMESTAMP
               WHERE id = ?"#,
        ))
        .bind(&user.email)
        .bind(&user.password_hash)
        .bind(&user.nickname)
        .bind(&user.mobile)
        .bind(&user.wechat_id)
        .bind(&user.timezone)
        .bind(&user.language)
        .bind(&user.notification_preferences)
        .bind(&user.first_name)
        .bind(&user.last_name)
        .bind(&user.birth_ym)
        .bind(&user.id)
        .execute(&state.db.pool)
        .await?;
    }

    crate::relay::relay_settings::put_cached_user_timedisplay(&user.id, user.timezone.as_deref());
    crate::api::auth::sanitize_user_for_client(&mut user);
    crate::admin_permission::hydrate_user_admin_permissions(&state, &mut user).await?;

    Ok(Json(user))
}

async fn load_avatar_owner(
    state: &Arc<AppState>,
    claims: &auth::Claims,
) -> AppResult<(String, String, Option<String>)> {
    sqlx::query_as(
        &state
            .db
            .format_query("SELECT id, uid, avatar FROM users WHERE id = ?"),
    )
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))
}

/// 用户上传自己的头像（客户端已裁成 1:1 小图）
pub async fn upload_avatar(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    multipart: axum::extract::Multipart,
) -> AppResult<Json<serde_json::Value>> {
    let (user_id, uid, old_avatar) = load_avatar_owner(&state, &claims).await?;
    let avatar =
        crate::api::users::store_user_avatar(&state, &user_id, &uid, old_avatar, multipart).await?;
    Ok(Json(serde_json::json!({ "avatar": avatar })))
}

/// 用户移除自己的头像
pub async fn remove_avatar(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    let (user_id, uid, old_avatar) = load_avatar_owner(&state, &claims).await?;
    crate::api::users::clear_user_avatar(&state, &user_id, &uid, old_avatar).await?;
    Ok(Json(serde_json::json!({ "avatar": null })))
}

async fn ensure_client_ip_allowed(
    state: &Arc<AppState>,
    headers: &axum::http::HeaderMap,
    addr: std::net::SocketAddr,
) -> AppResult<()> {
    let settings = crate::api::settings::load_all_settings(state).await?;
    let ip = crate::api::auth::extract_client_ip(headers, &addr);
    crate::api::auth::check_ip_blacklist(&settings.site, &ip)
}

/// 换绑第 1 步：向当前已绑定的手机号或邮箱发送安全验证码（目标强制取自数据库，防篡改与防刷）
pub async fn send_current_bind_code(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<SendCurrentBindCodeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    let settings = crate::api::settings::load_all_settings(&state).await?;
    let client_ip = crate::api::auth::extract_client_ip(&headers, &addr);
    crate::api::auth::check_ip_blacklist(&settings.site, &client_ip)?;

    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_one(&state.db.pool)
        .await?;

    match request.channel.trim() {
        "mobile" => {
            let old_mobile = user
                .mobile
                .as_deref()
                .map(crate::auth::contact::canonical_mobile_lenient)
                .filter(|m| !m.is_empty())
                .ok_or_else(|| AppError::BadRequest("当前账号尚未绑定手机号".to_string()))?;
            crate::api::auth::dispatch_sms_code(
                &state,
                &settings,
                &client_ip,
                &old_mobile,
                "rebind_old_mobile",
                crate::api::auth::CodeDispatchAuth {
                    user_id: Some(&claims.sub),
                    invite_aff: None,
                    rebind_ticket: None,
                },
            )
            .await?;
        }
        "email" => {
            let old_email = crate::auth::contact::canonical_email(&user.email);
            if !crate::auth::contact::is_real_email(&old_email) {
                return Err(AppError::BadRequest("当前账号尚未绑定邮箱".to_string()));
            }
            crate::api::auth::dispatch_email_code(
                &state,
                &settings,
                &client_ip,
                &old_email,
                "rebind_old_email",
                crate::api::auth::CodeDispatchAuth {
                    user_id: Some(&claims.sub),
                    invite_aff: None,
                    rebind_ticket: None,
                },
            )
            .await?;
        }
        _ => {
            return Err(AppError::BadRequest("不支持的验证渠道".to_string()));
        }
    }

    Ok(Json(serde_json::json!({ "success": true })))
}

/// 换绑第 1 步：核销原手机号/原邮箱验证码并签发 10 分钟有效的换绑安全凭证
pub async fn verify_current_bind_code(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<VerifyCurrentBindCodeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    ensure_client_ip_allowed(&state, &headers, addr).await?;
    let code = request.code.trim();
    if code.is_empty() {
        return Err(AppError::BadRequest("请输入验证码".to_string()));
    }

    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_one(&state.db.pool)
        .await?;

    let channel = request.channel.trim();
    let (rebind_ticket, _ticket_id) = match channel {
        "mobile" => {
            let old_mobile = user
                .mobile
                .as_deref()
                .map(crate::auth::contact::canonical_mobile_lenient)
                .filter(|m| !m.is_empty())
                .ok_or_else(|| AppError::BadRequest("当前账号尚未绑定手机号".to_string()))?;
            crate::api::auth::verify_sms_code_pub(&state, &old_mobile, code, "rebind_old_mobile")
                .await?;
            crate::api::auth::generate_rebind_ticket(
                &state.config.jwt_secret,
                "mobile",
                &claims.sub,
                &old_mobile,
            )
        }
        "email" => {
            let old_email = crate::auth::contact::canonical_email(&user.email);
            if !crate::auth::contact::is_real_email(&old_email) {
                return Err(AppError::BadRequest("当前账号尚未绑定邮箱".to_string()));
            }
            crate::api::auth::verify_email_code_pub(&state, &old_email, code, "rebind_old_email")
                .await?;
            crate::api::auth::generate_rebind_ticket(
                &state.config.jwt_secret,
                "email",
                &claims.sub,
                &old_email,
            )
        }
        _ => {
            return Err(AppError::BadRequest("不支持的验证渠道".to_string()));
        }
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "rebind_ticket": rebind_ticket,
        "expires_in": crate::api::auth::REBIND_TICKET_TTL_SECS,
    })))
}

/// 绑定/换绑手机号（已绑定手机号时强制校验第 1 步签发的 `rebind_ticket`）
pub async fn bind_mobile(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<BindMobileRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    ensure_client_ip_allowed(&state, &headers, addr).await?;
    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_one(&state.db.pool)
        .await?;

    let settings = crate::api::settings::load_all_settings(&state).await?;
    let mobile = crate::auth::contact::normalize_mobile(
        &request.mobile,
        settings.registration.allow_international_mobile,
    )?;
    let code = request.code.trim();
    if code.is_empty() {
        return Err(AppError::BadRequest("请输入验证码".to_string()));
    }

    let old_mobile_opt = user
        .mobile
        .as_deref()
        .map(crate::auth::contact::canonical_mobile_lenient)
        .filter(|m| !m.is_empty());
    if old_mobile_opt.as_deref() == Some(mobile.as_str()) {
        return Err(AppError::BadRequest(
            "新手机号不能与当前已绑定手机号相同".to_string(),
        ));
    }

    let verified_ticket_id = if let Some(ref old_mobile) = old_mobile_opt {
        let ticket = request
            .rebind_ticket
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::BadRequest("换绑手机号请先完成原手机号安全验证".to_string())
            })?;
        Some(crate::api::auth::verify_rebind_ticket(
            &state,
            ticket,
            &claims.sub,
            "mobile",
            old_mobile,
        )?)
    } else {
        None
    };

    // 预校验新手机验证码（暂不消费，避免新手机号撞数量上限导致新码白白作废）
    crate::api::auth::peek_sms_code_pub(&state, &mobile, code, "bind_mobile").await?;

    let limit =
        crate::auth::contact::normalize_limit(settings.registration.max_accounts_per_mobile);
    let mut tx = state.db.pool.begin().await?;

    // 行锁锁定当前用户记录，防止并发绑定/换绑竞态绕过原号核验
    let locked_mobile: (Option<String>,) = sqlx::query_as(
        &state
            .db
            .format_query("SELECT mobile FROM users WHERE id = ? FOR UPDATE"),
    )
    .bind(&claims.sub)
    .fetch_one(&mut *tx)
    .await?;
    let current_locked = locked_mobile
        .0
        .as_deref()
        .map(crate::auth::contact::canonical_mobile_lenient)
        .filter(|m| !m.is_empty());
    if current_locked != old_mobile_opt {
        return Err(AppError::BadRequest(
            "手机号绑定状态已发生变更，请刷新后重试".to_string(),
        ));
    }

    crate::auth::contact::assert_mobile_slot_tx(
        &mut tx,
        &state.db,
        &mobile,
        Some(&claims.sub),
        limit,
    )
    .await?;

    crate::api::auth::verify_sms_code_pub(&state, &mobile, code, "bind_mobile").await?;

    sqlx::query(
        &state.db.format_query(
            "UPDATE users SET mobile = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ),
    )
    .bind(&mobile)
    .bind(&claims.sub)
    .execute(&mut *tx)
    .await?;
    let _ = crate::api::auth::try_claim_identity_gift_tx(
        &mut tx,
        &state.db,
        "mobile",
        &mobile,
        &claims.sub,
        "bind",
    )
    .await?;
    tx.commit().await?;

    if let Some(ticket_id) = verified_ticket_id {
        state.rate_limiter.consume_rebind_ticket(&ticket_id);
    }

    Ok(Json(
        serde_json::json!({"success": true, "message": "手机号绑定成功"}),
    ))
}

/// 绑定/换绑邮箱（已绑定真实邮箱时强制校验第 1 步签发的 `rebind_ticket`）
pub async fn bind_email(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<BindEmailRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    ensure_client_ip_allowed(&state, &headers, addr).await?;
    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_one(&state.db.pool)
        .await?;

    let settings = crate::api::settings::load_all_settings(&state).await?;
    let email = crate::auth::contact::canonical_email(&request.email);
    if email.is_empty() {
        return Err(AppError::BadRequest("邮箱不能为空".to_string()));
    }
    if !crate::auth::contact::is_real_email(&email) {
        return Err(AppError::BadRequest("无效的邮箱地址".to_string()));
    }
    crate::api::auth::validate_email(&settings.registration, &email)?;
    crate::api::auth::enforce_registration_email_whitelist(&settings.registration, &email)?;
    let code = request.code.trim();
    if code.is_empty() {
        return Err(AppError::BadRequest("请输入验证码".to_string()));
    }

    let old_email = crate::auth::contact::canonical_email(&user.email);
    let has_old_email = crate::auth::contact::is_real_email(&old_email);
    if has_old_email && old_email == email {
        return Err(AppError::BadRequest(
            "新邮箱不能与当前已绑定邮箱相同".to_string(),
        ));
    }

    let verified_ticket_id = if has_old_email {
        let ticket = request
            .rebind_ticket
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("换绑邮箱请先完成原邮箱安全验证".to_string()))?;
        Some(crate::api::auth::verify_rebind_ticket(
            &state,
            ticket,
            &claims.sub,
            "email",
            &old_email,
        )?)
    } else {
        None
    };

    // 预校验新邮箱验证码（暂不消费，避免新邮箱撞数量上限导致新码白白作废）
    crate::api::auth::peek_email_code_pub(&state, &email, code, "bind_email").await?;

    let limit = crate::auth::contact::normalize_limit(settings.registration.max_accounts_per_email);
    let mut tx = state.db.pool.begin().await?;

    // 行锁锁定当前用户记录，防止并发绑定/换绑竞态绕过原邮箱核验
    let locked_email: (String,) = sqlx::query_as(
        &state
            .db
            .format_query("SELECT email FROM users WHERE id = ? FOR UPDATE"),
    )
    .bind(&claims.sub)
    .fetch_one(&mut *tx)
    .await?;
    let current_locked = crate::auth::contact::canonical_email(&locked_email.0);
    let current_has_real = crate::auth::contact::is_real_email(&current_locked);
    if current_has_real != has_old_email || (has_old_email && current_locked != old_email) {
        return Err(AppError::BadRequest(
            "邮箱绑定状态已发生变更，请刷新后重试".to_string(),
        ));
    }

    crate::auth::contact::assert_email_slot_tx(
        &mut tx,
        &state.db,
        &email,
        Some(&claims.sub),
        limit,
    )
    .await?;

    crate::api::auth::verify_email_code_pub(&state, &email, code, "bind_email").await?;

    sqlx::query(
        &state.db.format_query(
            "UPDATE users SET email = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ),
    )
    .bind(&email)
    .bind(&claims.sub)
    .execute(&mut *tx)
    .await?;
    let _ = crate::api::auth::try_claim_identity_gift_tx(
        &mut tx,
        &state.db,
        "email",
        &email,
        &claims.sub,
        "bind",
    )
    .await?;
    tx.commit().await?;

    if let Some(ticket_id) = verified_ticket_id {
        state.rate_limiter.consume_rebind_ticket(&ticket_id);
    }

    Ok(Json(
        serde_json::json!({"success": true, "message": "邮箱绑定成功"}),
    ))
}

/// 绑定/换绑微信 — 发起授权跳转
pub async fn bind_wechat(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<auth::Claims>,
) -> Response {
    let result = (async {
        ensure_not_impersonated(&claims)?;
        let settings = crate::api::settings::load_all_settings(&state).await?;
        if !settings.login.enable_wechat_login {
            return Err(AppError::Forbidden("微信登录未开启".to_string()));
        }
        let wechat = settings
            .wechat_oauth
            .ok_or_else(|| AppError::BadRequest("微信授权未配置".to_string()))?;
        let req_base_url =
            crate::api::auth::get_base_url_from_req(&headers, &state.config.base_url);
        let callback_base = wechat.callback_domain.trim();
        let redirect_base = if !callback_base.is_empty() {
            crate::api::auth::normalize_origin(callback_base)
        } else {
            req_base_url.clone()
        };
        let redirect_uri = format!("{}/api/v1/user/bind/wechat/callback", redirect_base);
        let return_origin = (redirect_base != req_base_url).then_some(req_base_url.as_str());
        let state_val = crate::api::auth::generate_oauth_bind_state(
            &state.config.jwt_secret,
            "bind",
            "wechat",
            &claims.sub,
            return_origin,
        );
        let (browser_nonce, set_nonce_cookie) =
            crate::api::auth::ensure_oauth_browser_nonce(&headers);
        crate::api::auth::bind_state_browser_nonce(&state_val, &browser_nonce);
        let url = crate::services::oauth::OAuthService::wechat_auth_url(
            &wechat.app_id,
            &redirect_uri,
            &state_val,
        );
        Ok::<_, AppError>((url, set_nonce_cookie))
    })
    .await;
    match result {
        Ok((url, set_cookie)) => crate::api::auth::attach_oauth_nonce_cookie(
            Redirect::temporary(&url).into_response(),
            &set_cookie,
        ),
        Err(err) => err.into_response(),
    }
}

/// 为前端扫码/跳转绑定签发 HMAC state 与授权地址（需登录，同时绑定浏览器会话防伪 Cookie）
pub async fn bind_oauth_state(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let result = (async {
        ensure_not_impersonated(&claims)?;
        let provider = query.get("provider").map(|s| s.as_str()).unwrap_or("");
        let action = query.get("action").map(|s| s.as_str()).unwrap_or("bind");
        if provider != "wechat" && provider != "google" {
            return Err(AppError::BadRequest(
                "provider 仅支持 wechat 或 google".to_string(),
            ));
        }
        if action != "bind" && action != "verify" {
            return Err(AppError::BadRequest(
                "action 仅支持 bind 或 verify".to_string(),
            ));
        }
        let settings = crate::api::settings::load_all_settings(&state).await?;
        let callback_domain = if provider == "wechat" {
            settings
                .wechat_oauth
                .as_ref()
                .map(|w| w.callback_domain.as_str())
        } else {
            None
        };
        let req_base = crate::api::auth::get_base_url_from_req(&headers, &state.config.base_url);
        let origin = crate::api::auth::resolve_trusted_oauth_origin_with_site(
            query.get("origin").map(|s| s.as_str()).filter(|s| !s.is_empty()),
            &req_base,
            &state.config.base_url,
            callback_domain,
            Some(&settings.site),
        )
        .unwrap_or_else(|| req_base.clone());
        let state_val = crate::api::auth::generate_oauth_bind_state(
            &state.config.jwt_secret,
            action,
            provider,
            &claims.sub,
            Some(&origin),
        );
        let auth_url = if provider == "google" {
            if !settings.login.enable_google_login {
                return Err(AppError::Forbidden("谷歌登录未开启".to_string()));
            }
            let google = settings
                .google_oauth
                .as_ref()
                .ok_or_else(|| AppError::BadRequest("谷歌授权未配置".to_string()))?;
            if google.client_id.trim().is_empty() || google.client_secret.trim().is_empty() {
                return Err(AppError::BadRequest("谷歌授权未配置".to_string()));
            }
            let redirect_uri = format!("{}/api/v1/user/bind/google/callback", req_base);
            Some(crate::services::oauth::OAuthService::google_auth_url(
                &google.client_id,
                &redirect_uri,
                &state_val,
            ))
        } else {
            None
        };
        let (browser_nonce, set_nonce_cookie) =
            crate::api::auth::ensure_oauth_browser_nonce(&headers);
        crate::api::auth::bind_state_browser_nonce(&state_val, &browser_nonce);
        let body = match auth_url {
            Some(url) => serde_json::json!({ "state": state_val, "url": url }),
            None => serde_json::json!({ "state": state_val }),
        };
        Ok::<_, AppError>((body, set_nonce_cookie))
    })
    .await;

    match result {
        Ok((body, set_cookie)) => crate::api::auth::attach_oauth_nonce_cookie(
            Json(body).into_response(),
            &set_cookie,
        ),
        Err(err) => err.into_response(),
    }
}

/// 微信绑定回调 — 统一处理验证旧微信 / 绑定新微信两种场景
/// state 必须为服务端 HMAC 签发：verify_wechat_{uid}_{ts}_{nonce}_{origin}_{sig} / bind_wechat_{uid}_{ts}_{nonce}_{origin}_{sig}
pub async fn bind_wechat_callback(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<crate::api::auth::OAuthCallbackQuery>,
) -> Response {
    let result = (async {
        let code = query.code.ok_or_else(|| AppError::BadRequest("缺少 code".to_string()))?;
        let state_str = query.state.unwrap_or_default();
        let (action, provider, user_id, origin) = crate::api::auth::verify_oauth_bind_state(
            &state.config.jwt_secret,
            &state_str,
        )
        .ok_or_else(|| AppError::BadRequest("OAuth state 验证失败，请重新发起授权".to_string()))?;
        if provider != "wechat" {
            return Err(AppError::BadRequest("无效的 state 参数".to_string()));
        }

        let settings = crate::api::settings::load_all_settings(&state).await?;
        if !settings.login.enable_wechat_login {
            return Err(AppError::Forbidden("微信登录未开启".to_string()));
        }
        let wechat = settings.wechat_oauth.ok_or_else(|| AppError::BadRequest("微信授权未配置".to_string()))?;
        let req_base_url =
            crate::api::auth::get_base_url_from_req(&headers, &state.config.base_url);
        let verified_origin = crate::api::auth::verify_callback_return_origin(
            origin.as_deref(),
            &req_base_url,
            &state.config.base_url,
            Some(wechat.callback_domain.trim()),
            Some(&settings.site),
        )?;
        crate::api::auth::verify_callback_browser_nonce(
            &headers,
            &state_str,
            &req_base_url,
            verified_origin.as_deref(),
        )?;

        let make_redirect = |param: &str| match verified_origin.as_deref().filter(|s| !s.is_empty()) {
            Some(base) => format!("{}/profile?wechat_action={param}", base.trim_end_matches('/')),
            None => format!("/profile?wechat_action={param}"),
        };

        let info = crate::services::oauth::OAuthService::wechat_exchange(&wechat.app_id, &wechat.app_secret, &code).await?;

        let wechat_identifier = info.unionid.as_deref().unwrap_or(&info.openid);
        let fallback_identifier = &info.openid;

        // ── 验证旧微信身份（换绑第一步） ───────────────────────
        if action == "verify" {
            let current_wechat: Option<String> = sqlx::query_scalar(
                &state.db.format_query("SELECT wechat_id FROM users WHERE id = ?")
            ).bind(&user_id).fetch_optional(&state.db.pool).await?.flatten();

            if current_wechat.as_deref() != Some(wechat_identifier) && current_wechat.as_deref() != Some(fallback_identifier) {
                return Ok(make_redirect("verify_failed"));
            }
            mark_oauth_rebind_verified(&user_id, "wechat");
            return Ok(make_redirect("verified"));
        }

        // ── 绑定新微信（首次绑定 / 换绑第二步） ─────────────────
        if action == "bind" {
            let current_wechat: Option<String> = sqlx::query_scalar(
                &state.db.format_query("SELECT wechat_id FROM users WHERE id = ?")
            ).bind(&user_id).fetch_optional(&state.db.pool).await?.flatten();
            let is_rebind = current_wechat.as_deref().is_some_and(|w| !w.trim().is_empty());
            if is_rebind && !has_oauth_rebind_verified(&user_id, "wechat") {
                return Ok(make_redirect("verify_failed"));
            }

            let mut tx = state.db.pool.begin().await?;
            if wechat_identifier != fallback_identifier {
                sqlx::query(&state.db.format_query(
                    "UPDATE users SET wechat_id = ?, wechat_name = ? WHERE wechat_id = ?",
                ))
                .bind(wechat_identifier)
                .bind(&info.nickname)
                .bind(fallback_identifier)
                .execute(&mut *tx)
                .await?;
            }
            let limit = crate::auth::contact::normalize_limit(
                settings.registration.max_accounts_per_wechat,
            );
            if crate::auth::contact::assert_wechat_slot_tx(
                &mut tx,
                &state.db,
                wechat_identifier,
                Some(&user_id),
                limit,
            )
            .await
            .is_err()
            {
                return Ok(make_redirect("bindconflict"));
            }
            if is_rebind && !consume_oauth_rebind_verified(&user_id, "wechat") {
                return Ok(make_redirect("verify_failed"));
            }
            sqlx::query(&state.db.format_query("UPDATE users SET wechat_id = ?, wechat_name = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"))
                .bind(wechat_identifier).bind(&info.nickname).bind(&user_id).execute(&mut *tx).await?;
            let _ = crate::api::auth::try_claim_identity_gift_tx(
                &mut tx,
                &state.db,
                "wechat",
                wechat_identifier,
                &user_id,
                "bind",
            )
            .await?;
            tx.commit().await?;
            return Ok(make_redirect("bindok"));
        }

        Err(AppError::BadRequest("无效的 state 参数".to_string()))
    }).await;
    match result {
        Ok(url) => crate::api::auth::wechat_oauth_callback_response(&url),
        Err(err) => err.into_response(),
    }
}

static OAUTH_REBIND_VERIFIED: std::sync::LazyLock<
    dashmap::DashMap<(String, &'static str), std::time::Instant>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

const OAUTH_REBIND_TTL: std::time::Duration = std::time::Duration::from_secs(300);

fn mark_oauth_rebind_verified(user_id: &str, provider: &'static str) {
    let now = std::time::Instant::now();
    OAUTH_REBIND_VERIFIED.retain(|_, ts| now.duration_since(*ts) < OAUTH_REBIND_TTL);
    OAUTH_REBIND_VERIFIED.insert((user_id.to_string(), provider), now);
}

fn has_oauth_rebind_verified(user_id: &str, provider: &'static str) -> bool {
    if let Some(ts) = OAUTH_REBIND_VERIFIED.get(&(user_id.to_string(), provider)) {
        ts.elapsed() < OAUTH_REBIND_TTL
    } else {
        false
    }
}

fn consume_oauth_rebind_verified(user_id: &str, provider: &'static str) -> bool {
    if let Some((_, ts)) = OAUTH_REBIND_VERIFIED.remove(&(user_id.to_string(), provider)) {
        ts.elapsed() < OAUTH_REBIND_TTL
    } else {
        false
    }
}

/// 绑定/换绑谷歌 — 发起授权跳转
pub async fn bind_google(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let result = (async {
        ensure_not_impersonated(&claims)?;
        let settings = crate::api::settings::load_all_settings(&state).await?;
        if !settings.login.enable_google_login {
            return Err(AppError::Forbidden("谷歌登录未开启".to_string()));
        }
        let google = settings
            .google_oauth
            .ok_or_else(|| AppError::BadRequest("谷歌授权未配置".to_string()))?;
        if google.client_id.trim().is_empty() || google.client_secret.trim().is_empty() {
            return Err(AppError::BadRequest("谷歌授权未配置".to_string()));
        }
        let req_base_url =
            crate::api::auth::get_base_url_from_req(&headers, &state.config.base_url);
        let redirect_uri = format!("{}/api/v1/user/bind/google/callback", req_base_url);

        let action = query.get("action").map(|s| s.as_str()).unwrap_or("bind");
        let action = if action == "verify" { "verify" } else { "bind" };
        let return_origin = crate::api::auth::resolve_trusted_oauth_origin_with_site(
            query.get("origin").map(|s| s.as_str()).filter(|s| !s.is_empty()),
            &req_base_url,
            &state.config.base_url,
            None,
            Some(&settings.site),
        );
        let state_val = crate::api::auth::generate_oauth_bind_state(
            &state.config.jwt_secret,
            action,
            "google",
            &claims.sub,
            return_origin.as_deref(),
        );
        let (browser_nonce, set_nonce_cookie) =
            crate::api::auth::ensure_oauth_browser_nonce(&headers);
        crate::api::auth::bind_state_browser_nonce(&state_val, &browser_nonce);

        let url = crate::services::oauth::OAuthService::google_auth_url(
            &google.client_id,
            &redirect_uri,
            &state_val,
        );
        Ok::<_, AppError>((url, set_nonce_cookie))
    })
    .await;
    match result {
        Ok((url, set_cookie)) => crate::api::auth::attach_oauth_nonce_cookie(
            Redirect::temporary(&url).into_response(),
            &set_cookie,
        ),
        Err(err) => err.into_response(),
    }
}

/// 谷歌绑定回调 — 统一处理验证旧谷歌 / 绑定新谷歌两种场景
pub async fn bind_google_callback(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<crate::api::auth::OAuthCallbackQuery>,
) -> Response {
    let result = (async {
        let code = match query.code {
            Some(code) if !code.trim().is_empty() => code,
            _ => {
                return Err(AppError::BadRequest(
                    if query.error.as_deref().is_some_and(|err| !err.trim().is_empty()) {
                        "谷歌授权已取消或被拒绝".to_string()
                    } else {
                        "缺少 code".to_string()
                    },
                ));
            }
        };
        let state_str = query.state.unwrap_or_default();
        let (action, provider, user_id, origin) = crate::api::auth::verify_oauth_bind_state(
            &state.config.jwt_secret,
            &state_str,
        )
        .ok_or_else(|| AppError::BadRequest("OAuth state 验证失败，请重新发起授权".to_string()))?;
        if provider != "google" {
            return Err(AppError::BadRequest("无效的 state 参数".to_string()));
        }

        let settings = crate::api::settings::load_all_settings(&state).await?;
        if !settings.login.enable_google_login {
            return Err(AppError::Forbidden("谷歌登录未开启".to_string()));
        }
        let google = settings.google_oauth.ok_or_else(|| AppError::BadRequest("谷歌授权未配置".to_string()))?;
        let req_base_url = crate::api::auth::get_base_url_from_req(&headers, &state.config.base_url);
        let verified_origin = crate::api::auth::verify_callback_return_origin(
            origin.as_deref(),
            &req_base_url,
            &state.config.base_url,
            None,
            Some(&settings.site),
        )?;
        crate::api::auth::verify_callback_browser_nonce(
            &headers,
            &state_str,
            &req_base_url,
            verified_origin.as_deref(),
        )?;

        let make_redirect = |param: &str| match verified_origin.as_deref().filter(|s| !s.is_empty()) {
            Some(base) => format!("{}/profile?google_action={param}", base.trim_end_matches('/')),
            None => format!("/profile?google_action={param}"),
        };

        let redirect_uri = format!("{}/api/v1/user/bind/google/callback", req_base_url);
        let info = crate::services::oauth::OAuthService::google_exchange(&google.client_id, &google.client_secret, &code, &redirect_uri).await?;

        let google_display_name = info.name.clone().or_else(|| info.email.clone());
        let account: Option<(Option<String>, String)> = sqlx::query_as(
            &state.db.format_query("SELECT google_id, email FROM users WHERE id = ?"),
        )
        .bind(&user_id)
        .fetch_optional(&state.db.pool)
        .await?;
        let Some((current_google, current_email)) = account else {
            return Err(AppError::NotFound("用户不存在".to_string()));
        };

        if action == "verify" {
            if !crate::services::oauth::google_identity_matches(
                current_google.as_deref(),
                Some(&current_email),
                &info,
            ) {
                return Ok(make_redirect("verify_failed"));
            }
            mark_oauth_rebind_verified(&user_id, "google");
            return Ok(make_redirect("verified"));
        }

        if action == "bind" {
            let is_rebind = current_google.as_deref().is_some_and(|g| !g.trim().is_empty());
            if is_rebind && !has_oauth_rebind_verified(&user_id, "google") {
                return Ok(make_redirect("verify_failed"));
            }

            let Some(google_id) = crate::services::oauth::plan_google_bind(
                current_google.as_deref(),
                &current_email,
                &info,
            ) else {
                return Ok(make_redirect("verify_failed"));
            };
            let exists: bool = sqlx::query_scalar(&state.db.format_query("SELECT EXISTS(SELECT 1 FROM users WHERE google_id = ? AND id != ?)"))
                .bind(&google_id).bind(&user_id).fetch_one(&state.db.pool).await?;
            if exists {
                return Ok(make_redirect("bindconflict"));
            }
            if info.id.trim().is_empty() && google_id.starts_with("email:") {
                if let Some(email) = info.verified_email() {
                    let email_taken: bool = sqlx::query_scalar(&state.db.format_query(
                        "SELECT EXISTS(SELECT 1 FROM users WHERE LOWER(email) = LOWER(?) AND LOWER(email) NOT LIKE ? AND google_id IS NOT NULL AND BTRIM(google_id) <> '' AND id != ?)",
                    ))
                    .bind(&email)
                    .bind("%@tokensbyte.local")
                    .bind(&user_id)
                    .fetch_one(&state.db.pool)
                    .await?;
                    if email_taken {
                        return Ok(make_redirect("bindconflict"));
                    }
                }
            }
            if is_rebind && !consume_oauth_rebind_verified(&user_id, "google") {
                return Ok(make_redirect("verify_failed"));
            }

            let bind_email = crate::api::auth::google_email_to_apply(
                &state,
                &settings.registration,
                &current_email,
                info.verified_email().as_deref(),
                Some(&user_id),
                true,
            )
            .await?;
            let mut tx = state.db.pool.begin().await?;
            sqlx::query(&state.db.format_query(
                "UPDATE users SET google_id = ?, google_name = ?, email = COALESCE(?, email), updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ))
            .bind(&google_id)
            .bind(&google_display_name)
            .bind(&bind_email)
            .bind(&user_id)
            .execute(&mut *tx)
            .await?;
            let _ = crate::api::auth::try_claim_identity_gift_tx(
                &mut tx,
                &state.db,
                "google",
                &google_id,
                &user_id,
                "bind",
            )
            .await?;
            if let Some(ref em) = bind_email {
                let _ = crate::api::auth::try_claim_identity_gift_tx(
                    &mut tx,
                    &state.db,
                    "email",
                    em,
                    &user_id,
                    "bind",
                )
                .await?;
            }
            tx.commit().await?;

            return Ok(make_redirect("bindok"));
        }

        Err(AppError::BadRequest("无效的 state 参数".to_string()))
    }).await;
    match result {
        Ok(url) => Redirect::temporary(&url).into_response(),
        Err(err) => err.into_response(),
    }
}

/// 解绑第三方（需密码校验）
pub async fn unbind_third_party(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(bind_type): Path<String>,
    Json(request): Json<UnbindRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_one(&state.db.pool)
        .await?;

    let lock_key = format!("pwd_verify:{}", claims.sub);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    // 密码校验
    if !auth::verify_password(&request.password, &user.password_hash)? {
        let msg = state
            .rate_limiter
            .record_login_failure(&lock_key, "密码错误");
        return Err(AppError::AuthFailed(msg));
    }
    state.rate_limiter.clear_login_failures(&lock_key);

    match bind_type.as_str() {
        "wechat" => {
            // 解绑前确保历史身份已永久登记在 registration_gift_claims 中，且解绑时永久保留不删除
            let mut tx = state.db.pool.begin().await?;
            if let Some(ref wx_id) = user.wechat_id {
                let _ = crate::api::auth::try_claim_identity_gift_tx(
                    &mut tx,
                    &state.db,
                    "wechat",
                    wx_id,
                    &claims.sub,
                    "bind",
                )
                .await?;
            }
            sqlx::query(&state.db.format_query(
                "UPDATE users SET wechat_id = NULL, wechat_name = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ))
            .bind(&claims.sub)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Json(
                serde_json::json!({"success": true, "message": "微信已解绑"}),
            ))
        }
        "google" => {
            // 解绑前确保历史身份已永久登记在 registration_gift_claims 中，且解绑时永久保留不删除
            let mut tx = state.db.pool.begin().await?;
            if let Some(ref g_id) = user.google_id {
                let _ = crate::api::auth::try_claim_identity_gift_tx(
                    &mut tx,
                    &state.db,
                    "google",
                    g_id,
                    &claims.sub,
                    "bind",
                )
                .await?;
            }
            sqlx::query(&state.db.format_query(
                "UPDATE users SET google_id = NULL, google_name = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ))
            .bind(&claims.sub)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Json(
                serde_json::json!({"success": true, "message": "谷歌已解绑"}),
            ))
        }
        _ => Err(AppError::BadRequest("不支持的解绑类型".to_string())),
    }
}

async fn load_user_discounted_models(
    state: &AppState,
    raw_json: Option<&str>,
) -> AppResult<Vec<UserDiscountedModel>> {
    let parsed_map = crate::models::parse_user_model_discounts(raw_json);
    if parsed_map.is_empty() {
        return Ok(Vec::new());
    }
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let current_dt = crate::models::site_now_naive(site_tz.as_ref());

    let entries: Vec<(String, crate::models::UserModelDiscountEntry)> = parsed_map
        .into_iter()
        .filter(|(_, entry)| entry.is_active_at(current_dt))
        .collect();
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let keys: Vec<String> = entries.iter().map(|(k, _)| k.clone()).collect();

    #[derive(Clone)]
    struct ResolvedModelMeta {
        mid: String,
        name: String,
        model_id: String,
        delisted: bool,
        is_disabled: bool,
        site_discount_enabled: i64,
        site_discount: f64,
        cache_read_site_discount: f64,
        cache_read_site_discount_enabled: i64,
        global_discount_enabled: i64,
        global_discount: f64,
        discount_schedule: String,
        is_seedance2: bool,
        is_chat_cache_read: bool,
    }

    #[derive(sqlx::FromRow)]
    struct WalletModelMetaRow {
        mid: String,
        name: String,
        model_id: String,
        is_listed: i64,
        is_active: i64,
        site_discount_enabled: i64,
        site_discount: f64,
        cache_read_site_discount: f64,
        cache_read_site_discount_enabled: i64,
        global_discount_enabled: i64,
        global_discount: f64,
        discount_schedule: String,
        type_name: String,
        billing_type: String,
        billing_rule: String,
        cached_rate: f64,
        claude_cache_read_rate: f64,
        pricing_tiers: String,
        extended_config: String,
    }

    let to_meta = |r: WalletModelMetaRow, force_delisted: bool| -> ResolvedModelMeta {
        let is_chat_cache_read = (r.type_name.is_empty() || r.type_name.contains("聊天"))
            && crate::relay::pricing::billing_rule_has_cache_read_fields(
                &r.billing_type,
                &r.billing_rule,
                r.cached_rate,
                r.claude_cache_read_rate,
                &r.pricing_tiers,
                &r.extended_config,
            );
        ResolvedModelMeta {
            mid: r.mid.trim().to_string(),
            name: r.name.trim().to_string(),
            model_id: r.model_id.trim().to_string(),
            delisted: force_delisted || r.is_listed != 1,
            is_disabled: !force_delisted && r.is_listed == 1 && r.is_active == 0,
            site_discount_enabled: r.site_discount_enabled,
            site_discount: r.site_discount,
            cache_read_site_discount: r.cache_read_site_discount,
            cache_read_site_discount_enabled: r.cache_read_site_discount_enabled,
            global_discount_enabled: r.global_discount_enabled,
            global_discount: r.global_discount,
            discount_schedule: r.discount_schedule,
            is_seedance2: r.billing_rule.trim() == "seedance2.0",
            is_chat_cache_read,
        }
    };

    let listed_rows: Vec<WalletModelMetaRow> = sqlx::query_as(&state.db.format_query(
        "SELECT COALESCE(m.mid, '') AS mid, COALESCE(NULLIF(btrim(m.name), ''), m.model_id) AS name, \
                COALESCE(m.model_id, '') AS model_id, m.is_listed, m.is_active, \
                COALESCE(m.site_discount_enabled, 0) AS site_discount_enabled, \
                COALESCE(m.site_discount, 1.0) AS site_discount, \
                COALESCE(m.cache_read_site_discount, 1.0) AS cache_read_site_discount, \
                COALESCE(m.cache_read_site_discount_enabled, 0)::bigint AS cache_read_site_discount_enabled, \
                COALESCE(m.global_discount_enabled, 0) AS global_discount_enabled, \
                COALESCE(m.global_discount, 1.0) AS global_discount, \
                COALESCE(m.discount_schedule, '') AS discount_schedule, \
                COALESCE(t.name, '') AS type_name, \
                COALESCE(br.billing_type, '') AS billing_type, \
                COALESCE(br.billing_rule, '') AS billing_rule, \
                COALESCE(br.cached_rate, 0.0) AS cached_rate, \
                COALESCE(br.claude_cache_read_rate, 0.0) AS claude_cache_read_rate, \
                COALESCE(br.pricing_tiers, '') AS pricing_tiers, \
                COALESCE(br.extended_config, '') AS extended_config \
         FROM models m \
         LEFT JOIN model_types t ON m.type_id = t.id \
         LEFT JOIN billing_rules br ON m.billing_rule_id = br.id \
         WHERE (m.mid = ANY(?) OR m.model_id = ANY(?)) \
         ORDER BY m.is_listed DESC, m.sort_order DESC, m.id DESC",
    ))
    .bind(&keys)
    .bind(&keys)
    .fetch_all(&state.db.pool)
    .await?;

    let mut by_key: std::collections::HashMap<String, ResolvedModelMeta> =
        std::collections::HashMap::with_capacity(keys.len() * 2);

    for row in listed_rows {
        let meta = to_meta(row, false);
        if !meta.mid.is_empty() {
            by_key
                .entry(meta.mid.clone())
                .or_insert_with(|| meta.clone());
        }
        if !meta.model_id.is_empty() {
            by_key
                .entry(meta.model_id.clone())
                .or_insert_with(|| meta.clone());
        }
    }

    let missing_keys: Vec<String> = keys
        .iter()
        .filter(|k| !by_key.contains_key(*k))
        .cloned()
        .collect();

    if !missing_keys.is_empty() {
        let lib_rows: Vec<WalletModelMetaRow> = sqlx::query_as(&state.db.format_query(
            "SELECT COALESCE(m.mid, '') AS mid, COALESCE(NULLIF(btrim(m.name), ''), m.model_id) AS name, \
                    COALESCE(m.model_id, '') AS model_id, 0::bigint AS is_listed, 1::bigint AS is_active, \
                    COALESCE(m.site_discount_enabled, 0) AS site_discount_enabled, \
                    COALESCE(m.site_discount, 1.0) AS site_discount, \
                    COALESCE(m.cache_read_site_discount, 1.0) AS cache_read_site_discount, \
                    COALESCE(m.cache_read_site_discount_enabled, 0)::bigint AS cache_read_site_discount_enabled, \
                    COALESCE(m.global_discount_enabled, 0) AS global_discount_enabled, \
                    COALESCE(m.global_discount, 1.0) AS global_discount, \
                    COALESCE(m.discount_schedule, '') AS discount_schedule, \
                    COALESCE(t.name, '') AS type_name, \
                    COALESCE(br.billing_type, '') AS billing_type, \
                    COALESCE(br.billing_rule, '') AS billing_rule, \
                    COALESCE(br.cached_rate, 0.0) AS cached_rate, \
                    COALESCE(br.claude_cache_read_rate, 0.0) AS claude_cache_read_rate, \
                    COALESCE(br.pricing_tiers, '') AS pricing_tiers, \
                    COALESCE(br.extended_config, '') AS extended_config \
             FROM model_library m \
             LEFT JOIN model_types t ON m.type_id = t.id \
             LEFT JOIN billing_rules br ON m.billing_rule_id = br.id \
             WHERE m.mid = ANY(?) OR m.model_id = ANY(?) \
             ORDER BY m.sort_order DESC, m.id DESC",
        ))
        .bind(&missing_keys)
        .bind(&missing_keys)
        .fetch_all(&state.db.pool)
        .await?;

        for row in lib_rows {
            let meta = to_meta(row, true);
            if !meta.mid.is_empty() {
                by_key
                    .entry(meta.mid.clone())
                    .or_insert_with(|| meta.clone());
            }
            if !meta.model_id.is_empty() {
                by_key
                    .entry(meta.model_id.clone())
                    .or_insert_with(|| meta.clone());
            }
        }
    }

    let current_weekday = current_dt.weekday();
    let round3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut out = Vec::with_capacity(entries.len());
    for (raw_key, entry) in entries {
        let clean_end_at = entry
            .end_at
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        if let Some(meta) = by_key.get(&raw_key) {
            let (eff_site, _) = crate::models::effective_model_discounts_at_datetime(
                meta.site_discount,
                meta.global_discount,
                meta.site_discount_enabled,
                meta.global_discount_enabled,
                &meta.discount_schedule,
                current_dt,
                current_weekday,
                None,
            );
            let res_floors = if meta.is_seedance2 {
                crate::models::active_limited_resolution_site_floors(
                    meta.site_discount_enabled,
                    meta.site_discount,
                    meta.global_discount_enabled,
                    &meta.discount_schedule,
                    current_dt,
                )
            } else {
                None
            };
            let summary = entry.resolve_summary_with_floors(
                meta.is_seedance2,
                meta.site_discount_enabled,
                eff_site,
                res_floors.as_ref(),
                current_dt,
            );
            let eff_cache_site = if meta.cache_read_site_discount_enabled == 1 {
                crate::models::normalize_positive_discount(meta.cache_read_site_discount)
            } else {
                eff_site
            };
            let cr_summary = if meta.is_chat_cache_read {
                entry.resolve_cache_read_summary(
                    meta.site_discount_enabled,
                    eff_cache_site,
                    current_dt,
                    true,
                )
            } else {
                None
            };
            if summary.is_none() && cr_summary.is_none() {
                continue;
            }
            let (actual_discount, discount, limit, resolution_discounts) = match summary {
                Some(s) => {
                    let limit_val = round3(s.limit.unwrap_or(if eff_site > 0.0 {
                        eff_site
                    } else {
                        1.0
                    }));
                    (
                        round3(s.discount),
                        s.limited.then_some(round3(s.raw_discount)),
                        s.limited.then_some(limit_val),
                        s.resolution_discounts,
                    )
                }
                None => (0.0, None, None, None),
            };
            out.push(UserDiscountedModel {
                mid: if meta.mid.is_empty() {
                    raw_key.clone()
                } else {
                    meta.mid.clone()
                },
                name: if meta.name.is_empty() {
                    if meta.model_id.is_empty() {
                        raw_key
                    } else {
                        meta.model_id.clone()
                    }
                } else {
                    meta.name.clone()
                },
                model_id: if meta.model_id.is_empty() {
                    "-".to_string()
                } else {
                    meta.model_id.clone()
                },
                actual_discount,
                discount,
                limit,
                cache_read_discount: cr_summary.map(|(eff, _, _, _)| round3(eff)),
                cache_read_raw_discount: cr_summary
                    .and_then(|(_, raw, lim, _)| lim.then_some(round3(raw))),
                cache_read_limit: cr_summary
                    .and_then(|(_, _, lim, lf)| lim.then(|| round3(lf.unwrap_or(1.0)))),
                resolution_discounts,
                end_at: clean_end_at,
                delisted: meta.delisted,
                is_disabled: meta.is_disabled,
            });
        } else {
            let summary = entry.resolve_summary(
                !entry.resolution_discounts.is_empty(),
                0,
                1.0,
                current_dt,
            );
            let cr_summary = entry.resolve_cache_read_summary(0, 1.0, current_dt, true);
            if summary.is_none() && cr_summary.is_none() {
                continue;
            }
            out.push(UserDiscountedModel {
                mid: raw_key.clone(),
                name: raw_key,
                model_id: "-".to_string(),
                actual_discount: summary.as_ref().map_or(0.0, |s| round3(s.discount)),
                discount: None,
                limit: None,
                cache_read_discount: cr_summary.map(|(eff, _, _, _)| round3(eff)),
                cache_read_raw_discount: None,
                cache_read_limit: None,
                resolution_discounts: summary.and_then(|s| s.resolution_discounts),
                end_at: clean_end_at,
                delisted: true,
                is_disabled: false,
            });
        }
    }

    Ok(out)
}

pub async fn get_wallet_stats(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<WalletStats>> {
    Ok(Json(query_wallet_stats_for_user(&state, &claims.sub).await?))
}

pub(crate) async fn query_wallet_stats_for_user(
    state: &Arc<AppState>,
    user_id: &str,
) -> AppResult<WalletStats> {
    let (balance, gift_balance, credit_limit, used_quota, gift_used_quota, pay_enabled, model_discounts, merchant_id, created_at): (
        f64,
        f64,
        f64,
        f64,
        f64,
        i64,
        Option<String>,
        i64,
        chrono::DateTime<chrono::Utc>,
    ) = sqlx::query_as(&state.db.format_query(
        "SELECT balance, gift_balance, credit_limit, COALESCE(used_quota, 0.0), COALESCE(gift_used_quota, 0.0), pay_enabled, model_discounts, merchant_id, created_at FROM users WHERE id = ?",
    ))
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;

    // 平台账户双钱包分别累计。商户结算的 used_quota 已含赠送金，沿用终态流水拆出两种钱包的实扣。
    let (used_quota, gift_used_quota) = if merchant_id > 0 {
        let mut stats = crate::api::users::query_consumption_stats_batch(
            state, &[user_id.to_owned()], Some(&created_at.to_rfc3339()), None,
        ).await?;
        let spent = stats.remove(user_id).unwrap_or_default();
        (spent.system_cost, spent.gift_cost)
    } else {
        (used_quota, gift_used_quota)
    };
    let used_quota = crate::money::round_money(used_quota).max(0.0);
    let gift_used_quota = crate::money::round_money(gift_used_quota).max(0.0);
    let total_consumption = crate::money::round_money(used_quota + gift_used_quota).max(0.0);

    let affiliate_stats: (f64, i64) = sqlx::query_as(&state.db.format_query(
        r#"SELECT 
            commission_balance,
            (SELECT COUNT(*) FROM users WHERE referred_by = ?) as total_referred
           FROM users WHERE id = ?"#,
    ))
    .bind(user_id)
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;

    // 查询该用户等级的推广配置及生效折扣模式（未匹配等级回退默认等级，与 Relay 同源）
    let level_marketing: Option<(i64, f64, String, f64, f64, i64)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT COALESCE(ul.marketing_enabled, 0), COALESCE(ul.commission_ratio, 0), \
                    COALESCE(NULLIF(ul.commission_basis, ''), 'consumption'), \
                    COALESCE(ul.commission_transfer_min, 0)::float8, \
                    COALESCE(ul.commission_transfer_max, 0)::float8, \
                    COALESCE(ul.discount_type, (SELECT discount_type FROM user_levels WHERE is_default = 1 OR group_key = 'default' ORDER BY is_default DESC, id ASC LIMIT 1), 0)::bigint \
             FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?"
        )
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let (m, commission_ratio, basis, tmin, tmax, discount_type) =
        level_marketing.unwrap_or((0, 0.0, String::new(), 0.0, 0.0, 0));

    let discounted_models = if merchant_id == 0 && model_discounts.as_deref().is_some_and(|s| !s.trim().is_empty())
        && (crate::relay::proxy::normalize_discount_mask(discount_type)
            & crate::relay::proxy::DISC_USER_MODEL)
            != 0
    {
        load_user_discounted_models(state, model_discounts.as_deref()).await?
    } else {
        Vec::new()
    };
    let merchant_models = if merchant_id == 0 { None } else {
        #[cfg(feature = "commercial_plugins")]
        {
            let prices = crate::api::plugins::manager::merchant_models_for_pool(&state.db.pool, merchant_id, Some(user_id)).await?;
            let valid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id = $1 AND merchant_id = $2 AND is_active = 1)")
                .bind(user_id).bind(merchant_id).fetch_one(&state.db.pool).await?;
            if !valid { return Err(AppError::Conflict("用户商户归属已变更，请刷新".into())); }
            let mut models: Vec<_> = prices.into_iter().map(|(mid, price)| (price.sort_order,
                crate::models::user::MerchantWalletModel { mid, name: price.display_name, model_id: price.api_model_id, price_factor: price.ratio })).collect();
            models.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.mid.cmp(&b.1.mid)));
            Some(models.into_iter().map(|(_, model)| model).collect())
        }
        #[cfg(not(feature = "commercial_plugins"))]
        { Some(Vec::new()) }
    };

    #[cfg(feature = "commercial_plugins")]
    if merchant_id == 0 {
        let unchanged: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id = $1 AND merchant_id = 0 AND is_active = 1)")
            .bind(user_id).fetch_one(&state.db.pool).await?;
        if !unchanged { return Err(AppError::Conflict("用户商户归属已变更，请刷新".into())); }
    }

    Ok(WalletStats {
        balance: crate::money::round_money(balance),
        gift_balance: crate::money::round_money(gift_balance).max(0.0),
        credit_limit: crate::money::round_money(credit_limit).max(0.0),
        total_consumption,
        used_quota,
        gift_used_quota,
        commission_balance: crate::money::round_money(affiliate_stats.0).max(0.0),
        total_referred: affiliate_stats.1,
        marketing_enabled: merchant_id == 0 && m == 1,
        commission_ratio: if merchant_id == 0 { commission_ratio } else { 0.0 },
        commission_basis: crate::services::affiliate::normalize_commission_basis(&basis)
            .to_string(),
        commission_transfer_min: tmin.max(0.0),
        commission_transfer_max: tmax.max(0.0),
        pay_enabled: pay_enabled == 1,
        discounted_models,
        merchant_models,
    })
}

#[derive(Debug, Deserialize)]
pub struct TransferCommissionRequest {
    pub amount: f64,
}

pub async fn transfer_commission(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<TransferCommissionRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    if claims.role != "admin"
        && crate::api::settings::load_site_settings(&state)
            .await?
            .is_maintenance_mode()
    {
        return Err(AppError::Forbidden(
            "站点当前处于关站维护模式，暂不支持余额转入与充值操作".to_string(),
        ));
    }
    let user_id = &claims.sub;
    let mut tx = state.db.pool.begin().await?;

    let commission_balance: f64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT commission_balance FROM users WHERE id = ? FOR UPDATE"),
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    let limits: Option<(f64, f64)> = sqlx::query_as(&state.db.format_query(
        "SELECT COALESCE(ul.commission_transfer_min, 0), COALESCE(ul.commission_transfer_max, 0) \
         FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (transfer_min, transfer_max) = limits.unwrap_or((0.0, 0.0));
    if request.amount.is_nan() || request.amount.is_infinite() {
        return Err(AppError::BadRequest("请输入划转金额".to_string()));
    }
    let amount = match crate::services::affiliate::transfer_amount(
        request.amount,
        commission_balance,
        transfer_min,
        transfer_max,
    ) {
        Ok(amount) => amount,
        Err("below_min") => {
            return Err(AppError::BadRequest(format!(
                "单次最少划转 {}，且佣金钱包余额需达到该金额",
                crate::money::round_money(transfer_min)
            )));
        }
        Err("above_max") => {
            return Err(AppError::BadRequest(format!(
                "单次最多划转 {}",
                crate::money::round_money(transfer_max)
            )));
        }
        Err("over_balance") => {
            return Err(AppError::BadRequest(
                "划转金额不能超过佣金钱包余额".to_string(),
            ));
        }
        Err("conflict") => {
            return Err(AppError::BadRequest(
                "佣金钱包划转上限低于下限，请联系管理员".to_string(),
            ));
        }
        Err(_) => {
            return Err(AppError::BadRequest("请输入划转金额".to_string()));
        }
    };

    sqlx::query(&state.db.format_query(
        r#"UPDATE users SET 
            balance = ROUND((balance + ?)::numeric, 6)::double precision, 
            commission_balance = GREATEST(ROUND((commission_balance - ?)::numeric, 6)::double precision, 0), 
            updated_at = CURRENT_TIMESTAMP 
         WHERE id = ?"#,
    ))
    .bind(amount)
    .bind(amount)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        &state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark) VALUES (?, ?, 'transfer', ?)")
    ).bind(user_id).bind(amount).bind("佣金钱包划转到系统钱包")
    .execute(&mut *tx).await?;

    tx.commit().await?;

    Ok(Json(serde_json::json!({
        "success": true,
        "amount": amount
    })))
}

#[derive(Debug, Deserialize)]
pub struct AffiliateOverviewQuery {
    pub referral_page: Option<i64>,
    pub referral_page_size: Option<i64>,
    pub ledger_page: Option<i64>,
    pub ledger_page_size: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct AffiliateSummary {
    pub total_referred: i64,
    pub active_referred: i64,
    pub today_referred: i64,
    pub month_referred: i64,
    pub commission_clawback: f64,
    pub commission_net: f64,
    pub signup_reward: f64,
}

#[derive(Debug, Serialize)]
pub struct AffiliateReferral {
    pub uid: String,
    pub username: String,
    pub is_active: i64,
    pub created_at: String,
    pub recharge_total: f64,
    pub commission_net: f64,
}

#[derive(Debug, Serialize)]
pub struct AffiliateLedgerItem {
    pub id: i64,
    pub created_at: String,
    pub from_username: String,
    pub from_uid: String,
    pub source: String,
    pub ratio: f64,
    pub amount: f64,
    pub order_no: String,
}

#[derive(Debug, Serialize)]
pub struct AffiliatePage<T> {
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub items: Vec<T>,
}

#[derive(Debug, Serialize)]
pub struct AffiliateOverview {
    pub daily_invite_limit: i64,
    pub link_clicks: i64,
    pub summary: AffiliateSummary,
    pub referrals: AffiliatePage<AffiliateReferral>,
    pub ledger: AffiliatePage<AffiliateLedgerItem>,
}

#[derive(Debug, sqlx::FromRow)]
struct AffiliateReferralRow {
    uid: String,
    username: String,
    is_active: i64,
    created_at: crate::time_system::DbTs,
    recharge_total: f64,
    commission_net: f64,
}

#[derive(Debug, sqlx::FromRow)]
struct AffiliateLedgerRow {
    id: i64,
    amount: f64,
    ratio: f64,
    source_key: Option<String>,
    created_at: crate::time_system::DbTs,
    from_username: Option<String>,
    from_uid: Option<String>,
    order_no: Option<String>,
}

fn commission_source_kind(source_key: &str, amount: f64) -> &'static str {
    if source_key.starts_with("arkrefund:") || (amount < 0.0 && source_key.starts_with("ark")) {
        "refund"
    } else if source_key.starts_with("ark:") {
        "video"
    } else if source_key.starts_with("recharge:") {
        "recharge"
    } else if source_key.starts_with("log:") || source_key.starts_with("daycons:") {
        "consumption"
    } else if amount < 0.0 {
        "refund"
    } else {
        "other"
    }
}

fn empty_affiliate_overview() -> AffiliateOverview {
    AffiliateOverview {
        daily_invite_limit: 0,
        link_clicks: 0,
        summary: AffiliateSummary {
            total_referred: 0,
            active_referred: 0,
            today_referred: 0,
            month_referred: 0,
            commission_clawback: 0.0,
            commission_net: 0.0,
            signup_reward: 0.0,
        },
        referrals: AffiliatePage {
            total: 0,
            page: 1,
            page_size: 20,
            items: Vec::new(),
        },
        ledger: AffiliatePage {
            total: 0,
            page: 1,
            page_size: 20,
            items: Vec::new(),
        },
    }
}

fn page_params(page: Option<i64>, page_size: Option<i64>) -> (i64, i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    (page, page_size, offset)
}

/// 邀请返利统计。等级开启专属推广，或返利比例大于 0 时才返回明细。
pub async fn get_affiliate_overview(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<AffiliateOverviewQuery>,
) -> AppResult<Json<AffiliateOverview>> {
    let user_id = &claims.sub;
    let (referral_page, referral_page_size, referral_offset) =
        page_params(query.referral_page, query.referral_page_size);
    let (ledger_page, ledger_page_size, ledger_offset) =
        page_params(query.ledger_page, query.ledger_page_size);

    let uid: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT uid FROM users WHERE id = ?"),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(uid) = uid else {
        return Ok(Json(empty_affiliate_overview()));
    };

    let level: Option<(i64, f64, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT COALESCE(ul.marketing_enabled, 0)::bigint, COALESCE(ul.commission_ratio, 0)::float8, COALESCE(ul.daily_invite_limit, 0)::bigint FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some((marketing_flag, ratio, daily_limit)) = level else {
        return Ok(Json(empty_affiliate_overview()));
    };
    let marketing_enabled = marketing_flag == 1;
    let commission_ratio = ratio.max(0.0);
    if !marketing_enabled && commission_ratio <= 0.0 {
        return Ok(Json(empty_affiliate_overview()));
    }

    let timedisplay =
        crate::api::date_helper::resolve_user_timedisplay_name(&state.db, user_id).await;
    let tz: chrono_tz::Tz = timedisplay.parse().unwrap_or(chrono_tz::Asia::Shanghai);
    let now = chrono::Utc::now().with_timezone(&tz);
    let today = now.date_naive();
    let offset = now.format("%z").to_string();
    let stamp = |day: chrono::NaiveDate| format!("{} 00:00:00{}", day.format("%Y-%m-%d"), offset);
    let today_start = stamp(today);
    let tomorrow_start = stamp(today + chrono::Duration::days(1));
    let month_day =
        chrono::NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let month_start = stamp(month_day);

    let (total_referred, active_referred, today_referred, month_referred): (i64, i64, i64, i64) =
        sqlx::query_as(&state.db.format_query(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE is_active = 1), COUNT(*) FILTER (WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz), COUNT(*) FILTER (WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz) FROM users WHERE referred_by = ? OR referred_by = ?",
        ))
        .bind(&today_start)
        .bind(&tomorrow_start)
        .bind(&month_start)
        .bind(&tomorrow_start)
        .bind(user_id)
        .bind(&uid)
        .fetch_one(&state.db.pool)
        .await?;

    let (commission_clawback, commission_net): (f64, f64) = sqlx::query_as(&state.db.format_query(
        "SELECT \
            COALESCE(SUM(CASE WHEN amount < 0 THEN -amount ELSE 0 END), 0)::float8, \
            COALESCE(SUM(amount), 0)::float8 \
         FROM commissions WHERE user_id = ?",
    ))
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;

    let signup_reward: f64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COALESCE(SUM(amount), 0)::float8 FROM recharge_records WHERE user_id = ? AND recharge_type = 'commission'",
    ))
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;

    let link_clicks: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COALESCE(SUM(click_count), 0)::bigint FROM marketing_link_click_stats WHERE link_type = 'invite' AND promoter_uid = ?",
    ))
    .bind(&uid)
    .fetch_one(&state.db.pool)
    .await?;

    let paid_recharge = "amount > 0 AND COALESCE(wallet_type, 'system') = 'system' AND recharge_type NOT IN ('gift', 'registration', 'commission', 'redemption', 'redemption_refund', 'model_voucher', 'coupon_purchase', 'coupon_pack', 'coupon_subscription', 'ark_video_consume', 'ark_video_refund')";
    let referrals: Vec<AffiliateReferralRow> = sqlx::query_as(&state.db.format_query(&format!(
        "SELECT u.uid, u.username, u.is_active, u.created_at, \
            COALESCE((SELECT SUM(rr.amount) FROM recharge_records rr WHERE rr.user_id = u.id AND {paid_recharge}), 0)::float8 AS recharge_total, \
            COALESCE((SELECT SUM(c.amount) FROM commissions c WHERE c.user_id = ? AND c.from_user_id = u.id), 0)::float8 AS commission_net \
         FROM users u \
         WHERE u.referred_by = ? OR u.referred_by = ? \
         ORDER BY u.created_at DESC \
         LIMIT ? OFFSET ?"
    )))
    .bind(user_id)
    .bind(user_id)
    .bind(&uid)
    .bind(referral_page_size)
    .bind(referral_offset)
    .fetch_all(&state.db.pool)
    .await?;

    let ledger_rows: Vec<AffiliateLedgerRow> = sqlx::query_as(&state.db.format_query(
        "SELECT c.id, c.amount, c.ratio, c.source_key, c.created_at, fu.username AS from_username, fu.uid AS from_uid, rr.order_no \
         FROM commissions c \
         LEFT JOIN users fu ON fu.id = c.from_user_id \
         LEFT JOIN recharge_records rr ON rr.id = c.recharge_id \
         WHERE c.user_id = ? \
         ORDER BY c.created_at DESC, c.id DESC \
         LIMIT ? OFFSET ?",
    ))
    .bind(user_id)
    .bind(ledger_page_size)
    .bind(ledger_offset)
    .fetch_all(&state.db.pool)
    .await?;

    let ledger_total: i64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COUNT(*) FROM commissions WHERE user_id = ?"),
    )
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;

    let money = crate::money::round_money;
    Ok(Json(AffiliateOverview {
        daily_invite_limit: daily_limit,
        link_clicks,
        summary: AffiliateSummary {
            total_referred,
            active_referred,
            today_referred,
            month_referred,
            commission_clawback: money(commission_clawback),
            commission_net: money(commission_net),
            signup_reward: money(signup_reward),
        },
        referrals: AffiliatePage {
            total: total_referred,
            page: referral_page,
            page_size: referral_page_size,
            items: referrals
                .into_iter()
                .map(|row| AffiliateReferral {
                    uid: row.uid,
                    username: row.username,
                    is_active: row.is_active,
                    created_at: row.created_at.into_string(),
                    recharge_total: money(row.recharge_total),
                    commission_net: money(row.commission_net),
                })
                .collect(),
        },
        ledger: AffiliatePage {
            total: ledger_total,
            page: ledger_page,
            page_size: ledger_page_size,
            items: ledger_rows
                .into_iter()
                .map(|row| {
                    let key = row.source_key.unwrap_or_default();
                    AffiliateLedgerItem {
                        id: row.id,
                        created_at: row.created_at.into_string(),
                        from_username: row.from_username.unwrap_or_default(),
                        from_uid: row.from_uid.unwrap_or_default(),
                        source: commission_source_kind(&key, row.amount).to_string(),
                        ratio: row.ratio,
                        amount: money(row.amount),
                        order_no: row.order_no.unwrap_or_default(),
                    }
                })
                .collect(),
        },
    }))
}

pub async fn list_recharge_records(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Vec<RechargeRecord>>> {
    let records: Vec<RechargeRecord> = sqlx::query_as(&state.db.format_query(
        "SELECT rr.id, rr.amount, rr.recharge_type, rr.remark, rr.wallet_type, rr.order_no, o.arts_channel, COALESCE(o.fee_amount, 0.0) AS fee_amount, rr.created_at FROM recharge_records rr LEFT JOIN orders o ON o.out_trade_no = rr.order_no AND o.payment_method = rr.recharge_type WHERE rr.user_id = ? ORDER BY rr.created_at DESC, rr.id DESC",
    ))
    .bind(&claims.sub)
    .fetch_all(&state.db.pool)
    .await?;

    Ok(Json(records))
}

#[derive(Debug, Serialize)]
pub struct TotpSetupResponse {
    pub secret: String,
    pub otpauth_url: String,
    pub account_label: String,
}

#[derive(Debug, Deserialize)]
pub struct TotpCodeRequest {
    pub code: String,
}

#[derive(Debug, Deserialize)]
pub struct TotpStatusToggleRequest {
    pub enabled: bool,
    #[serde(default)]
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct TotpEnableResponse {
    pub backup_codes: Vec<String>,
    pub backup_codes_remaining: i64,
}

/// 个人中心 — 第 1 步：生成待绑定的 TOTP 密钥与二维码 URI（暂存内存，验证通过后才落库）
pub async fn totp_setup(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<TotpSetupResponse>> {
    ensure_not_impersonated(&claims)?;
    if claims.role != "admin" {
        let login_settings = crate::api::auth::load_login_settings(&state).await?;
        if !login_settings.enable_totp {
            return Err(AppError::Forbidden("系统当前未开启两步验证功能".into()));
        }
    }

    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    if user.totp_enabled != 0 {
        return Err(AppError::BadRequest(
            "当前账号已绑定两步验证，如需更换验证器请先解绑".into(),
        ));
    }

    let site = crate::api::settings::get_setting::<crate::models::SiteSettings>(
        &state,
        "site_settings",
        crate::api::settings::default_site_settings(),
    )
    .await?;
    let secret = auth::totp::generate_totp_secret();
    let (otpauth_url, account_label) =
        auth::totp::build_otpauth_url(&site.name, &user.username, &user.uid, &secret);
    auth::totp::store_pending_totp_setup(&user.id, secret.clone());

    Ok(Json(TotpSetupResponse {
        secret,
        otpauth_url,
        account_label,
    }))
}

/// 个人中心 — 第 2 步：校验 6 位动态码，正式激活 TOTP 两步验证并生成 8 组一次性恢复码
pub async fn totp_enable(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<TotpCodeRequest>,
) -> AppResult<Json<TotpEnableResponse>> {
    ensure_not_impersonated(&claims)?;
    let login_settings = crate::api::auth::load_login_settings(&state).await?;
    if !login_settings.enable_totp && claims.role != "admin" {
        return Err(AppError::Forbidden("系统当前未开启两步验证功能".into()));
    }

    let lock_key = format!("totp_bind:{}", claims.sub);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    let Some(plain_secret) = auth::totp::get_pending_totp_setup(&claims.sub) else {
        return Err(AppError::BadRequest(
            "绑定会话已过期，请重新点击开启获取最新二维码".into(),
        ));
    };

    let code = request.code.trim();
    if !auth::totp::verify_totp_code(
        &claims.sub,
        &plain_secret,
        code,
        auth::totp::current_unix_secs(),
    ) {
        let msg = state
            .rate_limiter
            .record_login_failure(&lock_key, "6 位动态验证码错误，请确认手机时间准确后重试");
        return Err(AppError::BadRequest(msg));
    }

    let encrypted_secret = auth::totp::encrypt_totp_secret(&plain_secret, &state.config.jwt_secret)?;
    let (backup_codes, hashed_json) = auth::totp::generate_backup_codes();

    sqlx::query(&state.db.format_query(
        "UPDATE users SET totp_enabled = 1, totp_secret = ?, totp_backup_codes = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(&encrypted_secret)
    .bind(&hashed_json)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;

    auth::totp::remove_pending_totp_setup(&claims.sub);
    auth::totp::set_totp_sudo_window_minutes(login_settings.effective_totp_sudo_minutes());
    auth::totp::grant_totp_sudo_session(&claims.sub);
    state.rate_limiter.clear_login_failures(&lock_key);

    Ok(Json(TotpEnableResponse {
        backup_codes,
        backup_codes_remaining: auth::totp::BACKUP_CODES_COUNT as i64,
    }))
}

/// 个人中心 — 在已绑定验证器前提下暂停停用 (`totp_enabled = 2`) 或恢复启用 (`totp_enabled = 1`)
/// 暂停停用需验证 6 位动态码或恢复代码，但保留已绑定的 `totp_secret` 与 `totp_backup_codes`，下次恢复启用免重新扫码。
pub async fn totp_toggle_status(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<TotpStatusToggleRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    if user.totp_enabled == 0
        || user
            .totp_secret
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(AppError::BadRequest(
            "当前账号尚未绑定两步验证，请先点击启用完成扫码绑定".into(),
        ));
    }

    let login_settings = crate::api::auth::load_login_settings(&state).await?;

    if request.enabled {
        if !login_settings.enable_totp && claims.role != "admin" {
            return Err(AppError::Forbidden("系统当前未开启两步验证功能".into()));
        }
        sqlx::query(&state.db.format_query(
            "UPDATE users SET totp_enabled = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(&claims.sub)
        .execute(&state.db.pool)
        .await?;
        return Ok(Json(serde_json::json!({ "success": true, "totp_enabled": 1 })));
    }

    if claims.role == "admin" && login_settings.enforce_admin_totp {
        return Err(AppError::Forbidden(
            "系统已开启强制管理员两步验证，不允许暂停两步验证".into(),
        ));
    }
    if login_settings.is_totp_enforce_mode() {
        return Err(AppError::Forbidden(
            "系统当前处于强制两步验证模式，不允许暂停两步验证".into(),
        ));
    }

    // 暂停两步验证与彻底解绑同级：严禁复用 15 分钟 Sudo 免验窗口、不受 manage_totp 豁免，强制当次校验动态码/恢复码
    let lock_key = format!("totp_verify:{}", claims.sub);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    let verified =
        crate::api::auth::verify_user_totp_or_backup_code(&state, &user, &request.code).await?;
    if !verified {
        let msg = state
            .rate_limiter
            .record_login_failure(&lock_key, "两步验证码或备用恢复码错误");
        return Err(AppError::BadRequest(msg));
    }
    state.rate_limiter.clear_login_failures(&lock_key);

    sqlx::query(&state.db.format_query(
        "UPDATE users SET totp_enabled = 2, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;
    auth::totp::revoke_totp_sudo_session(&claims.sub);

    Ok(Json(serde_json::json!({ "success": true, "totp_enabled": 2 })))
}

/// 个人中心 — 彻底解绑 TOTP 两步验证（清空密钥与恢复码，支持输入当前 6 位动态码或未使用的备用恢复码）
pub async fn totp_disable(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<TotpCodeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_not_impersonated(&claims)?;
    let lock_key = format!("totp_verify:{}", claims.sub);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    if user.totp_enabled == 0 {
        return Err(AppError::BadRequest("当前账号尚未绑定两步验证".into()));
    }

    // 卸载两步验证属于最高敏感降级操作，禁止复用 15 分钟 Sudo 免验窗口，强制当次提交动态码或备用恢复码
    if request.code.trim().is_empty() {
        return Err(AppError::BadRequest(
            "关闭两步验证必须输入当前 6 位动态验证码或备用恢复代码".into(),
        ));
    }
    let act_lock_key = format!("totp_act:{}", claims.sub);
    state
        .rate_limiter
        .check_login_lock(&act_lock_key)
        .map_err(AppError::TooManyRequests)?;

    let verified =
        crate::api::auth::verify_user_totp_or_backup_code(&state, &user, &request.code).await?;
    if !verified {
        let _ = state
            .rate_limiter
            .record_login_failure(&act_lock_key, "两步验证码或备用恢复码错误");
        let msg = state
            .rate_limiter
            .record_login_failure(&lock_key, "两步验证码或备用恢复码错误");
        return Err(AppError::BadRequest(msg));
    }
    state.rate_limiter.clear_login_failures(&act_lock_key);
    state.rate_limiter.clear_login_failures(&lock_key);

    sqlx::query(&state.db.format_query(
        "UPDATE users SET totp_enabled = 0, totp_secret = NULL, totp_backup_codes = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;

    auth::totp::remove_pending_totp_setup(&claims.sub);
    auth::totp::revoke_totp_sudo_session(&claims.sub);

    Ok(Json(serde_json::json!({ "success": true })))
}

/// 个人中心 — 重新生成 8 组备用恢复码（需校验当前 6 位动态码或未使用的备用恢复码，旧恢复码立即作废）
pub async fn totp_regenerate_backup_codes(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(request): Json<TotpCodeRequest>,
) -> AppResult<Json<TotpEnableResponse>> {
    ensure_not_impersonated(&claims)?;
    let lock_key = format!("totp_verify:{}", claims.sub);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    let user: User = sqlx::query_as(&state.db.format_query("SELECT * FROM users WHERE id = ?"))
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    if user.totp_enabled == 0 {
        return Err(AppError::BadRequest("当前账号尚未绑定两步验证".into()));
    }

    // 重置备用恢复码严禁复用 15 分钟 Sudo 免验窗口（否则可借窗口无码生成新恢复码再绕过 totp_disable），强制当次验码
    let lock_key = format!("totp_verify:{}", claims.sub);
    state
        .rate_limiter
        .check_login_lock(&lock_key)
        .map_err(AppError::TooManyRequests)?;

    let verified =
        crate::api::auth::verify_user_totp_or_backup_code(&state, &user, &request.code).await?;
    if !verified {
        let msg = state
            .rate_limiter
            .record_login_failure(&lock_key, "两步验证码或备用恢复码错误");
        return Err(AppError::BadRequest(msg));
    }
    state.rate_limiter.clear_login_failures(&lock_key);

    let (backup_codes, hashed_json) = auth::totp::generate_backup_codes();
    sqlx::query(&state.db.format_query(
        "UPDATE users SET totp_backup_codes = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(&hashed_json)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;

    state.rate_limiter.clear_login_failures(&lock_key);

    Ok(Json(TotpEnableResponse {
        backup_codes,
        backup_codes_remaining: auth::totp::BACKUP_CODES_COUNT as i64,
    }))
}

#[derive(Debug, Deserialize)]
pub struct TestUserBotRequest {
    #[serde(default)]
    pub bot_platform: String,
    #[serde(default)]
    pub bot_webhook_url: String,
    #[serde(default)]
    pub bot_secret: String,
    #[serde(default)]
    pub bot_chat_id: String,
}

/// 用户端测试发送机器人通知（余额预警 / 定时账单汇总联通性验证）
pub async fn test_user_bot_notification(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(req): Json<TestUserBotRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let settings = crate::api::settings::load_all_settings(&state).await?;
    let notif = &settings.notification;
    if !notif.site_notification_enabled
        || (!notif.bot_balance_notification && !notif.bot_billing_digest_enabled)
    {
        return Err(AppError::BadRequest(
            "管理员暂未开启机器人通知功能".to_string(),
        ));
    }
    let (resolved_webhook_url, resolved_secret) = if crate::services::notification::is_masked_bot_value(
        &req.bot_webhook_url,
    ) || crate::services::notification::is_masked_bot_value(&req.bot_secret)
    {
        let existing_prefs: Option<Option<String>> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT notification_preferences FROM users WHERE id = ?"),
        )
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?;
        crate::services::notification::resolve_bot_credentials_for_test(
            existing_prefs.flatten().as_deref(),
            &req.bot_platform,
            &req.bot_webhook_url,
            &req.bot_secret,
        )
    } else {
        (
            req.bot_webhook_url.trim().to_string(),
            req.bot_secret.trim().to_string(),
        )
    };
    let (detected_platform, _) = crate::services::notification::validate_and_resolve_bot_endpoint(
        &req.bot_platform,
        &resolved_webhook_url,
        &req.bot_chat_id,
    )?;
    if !notif.is_bot_platform_enabled(&detected_platform) {
        return Err(AppError::BadRequest(
            "该机器人平台当前未开放".to_string(),
        ));
    }
    if resolved_secret.len() > 256 {
        return Err(AppError::BadRequest(
            "机器人加签密钥长度超出限制".to_string(),
        ));
    }
    let rl_key = format!("user_bot_test:{}", claims.sub);
    if !state.rate_limiter.check_heavy_query(&rl_key, 5) {
        return Err(AppError::TooManyRequests(
            "测试消息发送过于频繁，请每分钟最多尝试 5 次".to_string(),
        ));
    }

    let row: Option<(f64, f64)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT balance, gift_balance FROM users WHERE id = ?"),
    )
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?;
    let (balance, gift_balance) = row.unwrap_or((0.0, 0.0));

    let site_name = crate::services::notification::resolve_site_name(&settings);
    let balance_str = crate::money::format_money(balance + gift_balance);
    let threshold_str = crate::money::format_money(notif.low_balance_threshold);
    let tpl = if notif.low_balance_bot_template.trim().is_empty() {
        crate::models::default_low_balance_bot_template()
    } else {
        notif.low_balance_bot_template.clone()
    };
    let text = format!(
        "[测试通知]\n{}",
        crate::models::render_low_balance_template(&tpl, &site_name, &balance_str, &threshold_str)
    );

    crate::services::notification::send_bot_message(
        &req.bot_platform,
        &resolved_webhook_url,
        &resolved_secret,
        &req.bot_chat_id,
        &text,
    )
    .await?;

    Ok(Json(serde_json::json!({
        "success": true,
        "message": "机器人测试通知已发送，请前往对应群聊查看"
    })))
}

#[cfg(test)]
mod affiliate_overview_tests {
    use super::commission_source_kind;

    #[test]
    fn classifies_commission_sources() {
        assert_eq!(commission_source_kind("log:12", 1.0), "consumption");
        assert_eq!(
            commission_source_kind("daycons:u1:2026-10-03", 1.0),
            "consumption"
        );
        assert_eq!(
            commission_source_kind("daycons:inv:u1:2026-10-05", -1.0),
            "consumption"
        );
        assert_eq!(commission_source_kind("recharge:9", 1.0), "recharge");
        assert_eq!(commission_source_kind("ark:3", 1.0), "video");
        assert_eq!(commission_source_kind("arkrefund:4", -1.0), "refund");
        assert_eq!(commission_source_kind("manual", -0.5), "refund");
        assert_eq!(commission_source_kind("", 1.0), "other");
    }
}
