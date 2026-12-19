/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{
    CreateUserRequest, LoginResponse, RechargeRequest, UpdateUserRequest, User, UserListResponse,
};
use crate::AppState;
use axum::{
    extract::{ConnectInfo, Path, Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

fn collect_kyc_list_statuses(
    rows: impl IntoIterator<Item = (String, String, String)>,
) -> HashMap<String, (Option<String>, Option<String>)> {
    let mut flags: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    for (user_id, kyc_type, status) in rows {
        if status == "none" || (kyc_type != "personal" && kyc_type != "enterprise") {
            continue;
        }
        let entry = flags.entry(user_id).or_insert((None, None));
        if kyc_type == "personal" {
            entry.0 = Some(status);
        } else {
            entry.1 = Some(status);
        }
    }
    flags
}

fn sync_user_remark(user: &mut User) {
    let admin_trimmed = user.admin_remark.as_deref().unwrap_or("").trim();
    if admin_trimmed.is_empty() {
        let referral_trimmed = user.remark.as_deref().unwrap_or("").trim();
        if !referral_trimmed.is_empty() {
            let synced = referral_trimmed.to_string();
            user.admin_remark = Some(synced.clone());
            user.remark = Some(synced);
        }
    } else if user.remark.as_deref().unwrap_or("").trim() != admin_trimmed {
        user.remark = Some(admin_trimmed.to_string());
    }
}

async fn attach_kyc_flags(state: &AppState, users: &mut [User]) -> AppResult<()> {
    if users.is_empty() {
        return Ok(());
    }
    // 直接扫描体量极小的有效 KYC 表并在内存匹配，免除数万 UUID 数组的分配与参数传输
    let rows: Vec<(String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT DISTINCT ON (user_id, kyc_type) user_id, kyc_type, status \
         FROM user_kyc \
         WHERE kyc_type IN ('personal', 'enterprise') AND status <> 'none' \
         ORDER BY user_id, kyc_type, COALESCE(submitted_at, updated_at) DESC, id DESC",
    ))
    .fetch_all(&state.db.pool)
    .await?;
    let flags = collect_kyc_list_statuses(rows);
    for user in users.iter_mut() {
        sync_user_remark(user);
        if let Some((personal, enterprise)) = flags.get(&user.id) {
            user.kyc_personal_status = personal.clone();
            user.kyc_enterprise_status = enterprise.clone();
            user.kyc_personal = personal.as_deref() == Some("approved");
            user.kyc_enterprise = enterprise.as_deref() == Some("approved");
        }
    }
    Ok(())
}

/// 无 users.list 查看权限时的跨模块选人白名单列（SQL 层物理不读 PII/余额/IP/备注，杜绝未来新增字段漏脱敏）
const USER_PICKER_SELECT: &str = "SELECT u.id, u.uid, u.username, ''::text AS email, ''::text AS password_hash, u.nickname, \
     NULL::text AS mobile, NULL::text AS wechat_id, NULL::text AS wechat_name, \
     NULL::text AS google_id, NULL::text AS google_name, u.role, \
     0.0::float8 AS balance, u.user_group, ul.name AS level_name, ul.id AS level_id, \
     u.is_active, NULL::text AS referred_by, u.created_at, u.updated_at";
const USER_FULL_SELECT: &str = "SELECT u.*, ul.name as level_name, ul.id as level_id";

pub async fn list_users(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Query(query): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> AppResult<Json<UserListResponse>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    let can_view_users = crate::admin_permission::can_view(&ctx, "users.list");
    let can_view_admins = crate::admin_permission::can_view(&ctx, "users.admins");

    let keyword = query
        .get("keyword")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut users: Vec<User> = if let Some(kw) = keyword {
        let like = format!("%{}%", kw);
        let limit = query.get("limit").and_then(|s| s.parse().ok()).unwrap_or(50_i64).clamp(1, 100);
        let (select, cond, bind_cnt) = if can_view_users {
            (USER_FULL_SELECT, "u.username LIKE ? OR u.uid LIKE ? OR u.email LIKE ? OR u.nickname LIKE ? OR COALESCE(u.mobile, '') LIKE ? OR COALESCE(u.wechat_id, '') LIKE ? OR COALESCE(u.wechat_name, '') LIKE ?", 7)
        } else {
            (USER_PICKER_SELECT, "u.username LIKE ? OR u.uid LIKE ? OR u.nickname LIKE ?", 3)
        };
        let sql = state.db.format_query(&format!(
            "{select} FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
             WHERE u.role = 'user' AND ({cond}) ORDER BY u.created_at DESC LIMIT ?"
        ));
        let mut q = sqlx::query_as::<_, User>(&sql);
        for _ in 0..bind_cnt { q = q.bind(&like); }
        q.bind(limit).fetch_all(&state.db.pool).await?
    } else {
        let (select, role_filter) = match (can_view_users, can_view_admins) {
            (true, true) => (USER_FULL_SELECT, ""),
            (true, false) => (USER_FULL_SELECT, " WHERE u.role = 'user'"),
            (false, true) => (USER_FULL_SELECT, " WHERE u.role = 'admin'"),
            (false, false) => (USER_PICKER_SELECT, " WHERE u.role = 'user'"),
        };
        sqlx::query_as(&state.db.format_query(&format!(
            "{select} FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key{role_filter} ORDER BY u.created_at DESC"
        )))
        .fetch_all(&state.db.pool)
        .await?
    };

    if can_view_users {
        attach_kyc_flags(&state, &mut users).await?;
    }
    for u in &mut users {
        u.notification_preferences =
            crate::services::notification::sanitize_notification_preferences_json(
                u.notification_preferences.as_deref(),
            );
    }

    let total = users.len() as i64;
    Ok(Json(UserListResponse { data: users, total }))
}

pub async fn create_user(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(request): Json<CreateUserRequest>,
) -> AppResult<Json<User>> {
    let operator_name = claims.username.clone();
    let register_ip = crate::api::auth::extract_client_ip(&headers, &addr);
    crate::api::auth::validate_username(&request.username, false)?;
    let mut actual_email = crate::auth::contact::canonical_email(&request.email);
    if actual_email.is_empty() {
        use rand::Rng;
        let random_suffix: String = (0..8)
            .map(|_| rand::thread_rng().gen_range(0..10).to_string())
            .collect();
        actual_email = format!("u_{}@tokensbyte.local", random_suffix);
    }

    let role = request.role.as_deref().unwrap_or("user");
    crate::admin_permission::require_edit(&ctx, crate::admin_permission::users_write_perm(role))?;
    crate::admin_permission::assert_can_assign_admin_group(
        &state,
        &ctx,
        request.admin_group_id,
        role,
    )
    .await?;

    let exists: bool = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT EXISTS(SELECT 1 FROM users WHERE username = ?)"),
    )
    .bind(&request.username)
    .fetch_one(&state.db.pool)
    .await?;

    if exists {
        return Err(AppError::Conflict("请更换用户名尝试".to_string()));
    }

    let password_hash = auth::hash_password(&request.password)?;
    let user_id = uuid::Uuid::new_v4().to_string();
    let uid = state
        .db
        .generate_unique_uid()
        .await
        .map_err(AppError::from)?;

    let default_user_group: String;
    let user_group = match request
        .user_group
        .as_deref()
        .or(request.group.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(g) => g,
        None => {
            default_user_group = sqlx::query_scalar(&state.db.format_query(
                "SELECT group_key FROM user_levels WHERE is_default = 1 ORDER BY id ASC LIMIT 1",
            ))
            .fetch_optional(&state.db.pool)
            .await?
            .unwrap_or_else(|| "default".to_string());
            &default_user_group
        }
    };
    let admin_group_id = request.admin_group_id;
    let mut referred_by = request.referred_by.clone().or(request.aff.clone());

    // Resolve referred_by to ID if it's a UID or Username
    if let Some(ref ref_val) = referred_by {
        if !ref_val.trim().is_empty() {
            if ref_val == &request.username {
                return Err(AppError::BadRequest("不能设置自己为推荐人".to_string()));
            }

            let resolved: Option<(String, String)> = sqlx::query_as(&state.db.format_query(
                "SELECT id, role FROM users WHERE id = ? OR uid = ? OR username = ? LIMIT 1",
            ))
            .bind(ref_val)
            .bind(ref_val)
            .bind(ref_val)
            .fetch_optional(&state.db.pool)
            .await?;

            if let Some((id, ref_role)) = resolved {
                if role == "user" && ref_role == "admin" {
                    return Err(AppError::BadRequest("上级推荐人不能是管理员".to_string()));
                }
                referred_by = Some(id);
            }
        }
    }

    let referral_history = if let Some(ref inviter_id) = referred_by {
        let now = crate::time_system::utc_naive_string();
        let display_name = state.db.get_user_display_name(inviter_id).await;
        Some(format!("[{}] 通过 {} 邀请注册\n", now, display_name))
    } else {
        None
    };

    let balance = request.balance.unwrap_or(0.0);
    let gift_balance = request.gift_balance.unwrap_or(0.0);
    if !balance.is_finite() || !gift_balance.is_finite() {
        return Err(AppError::BadRequest("账户余额数值无效".to_string()));
    }
    let nickname = match request.nickname.as_deref() {
        Some(raw) => crate::models::user::normalize_nickname(raw).map_err(AppError::BadRequest)?,
        None => None,
    };
    let mut first_name = None;
    let mut last_name = None;
    let mut birth_ym = None;
    crate::models::user::assign_profile_identity(
        &mut first_name,
        &mut last_name,
        &mut birth_ym,
        request.first_name,
        request.last_name,
        request.birth_ym,
    )
    .map_err(AppError::BadRequest)?;
    let pay_enabled = request.pay_enabled.unwrap_or(1);
    let user_type = match request.user_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => crate::models::user::normalize_user_type(raw).map_err(AppError::BadRequest)?,
        None => crate::models::user::USER_TYPE_OFFICIAL,
    };
    let settings = crate::api::settings::load_all_settings(&state).await?;

    let actual_mobile = request
        .mobile
        .as_deref()
        .map(crate::auth::contact::canonical_mobile_lenient)
        .filter(|s| !s.is_empty());
    let mut tx = state.db.pool.begin().await?;
    #[cfg(feature = "commercial_plugins")]
    {
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        crate::admin_permission::lock_plugin_permission(&mut tx, &claims.sub, crate::admin_permission::users_write_perm(role), true).await?;
    }
    #[cfg(feature = "commercial_plugins")]
    crate::api::plugins::merchant_center::signup::lock_signup_domains(&mut tx).await?;
    #[cfg(feature = "commercial_plugins")]
    let merchant_signup = crate::api::plugins::merchant_center::signup::resolve_signup_terms(&mut tx, &headers, addr, request.merchant_code.as_deref(), referred_by.as_deref()).await?;
    #[cfg(feature = "commercial_plugins")]
    if let Some(expected) = request.expected_merchant_id.as_deref() {
        let expected: i64 = expected.parse().map_err(|_| AppError::BadRequest("商户标识无效".into()))?;
        if expected <= 0 || merchant_signup.as_ref().map(|(id, _)| *id) != Some(expected) {
            return Err(AppError::Conflict("商户归属已变更或商户未启用".into()));
        }
    }
    #[cfg(not(feature = "commercial_plugins"))]
    if request.expected_merchant_id.is_some() { return Err(AppError::Forbidden("商户中心未启用".into())); }
    #[cfg(feature = "commercial_plugins")]
    if merchant_signup.is_some() && role != "user" { return Err(AppError::Forbidden("商户归属仅允许普通用户".into())); }
    #[cfg(feature = "commercial_plugins")]
    let user_group = if request.user_group.as_deref().or(request.group.as_deref()).is_some_and(|value| !value.trim().is_empty()) {
        user_group
    } else {
        merchant_signup.as_ref().map_or(user_group, |(_, terms)| terms.user_group.as_str())
    };
    crate::auth::contact::assert_email_slot_tx(
        &mut tx,
        &state.db,
        &actual_email,
        None,
        crate::auth::contact::normalize_limit(settings.registration.max_accounts_per_email),
    )
    .await?;
    if let Some(ref mobile) = actual_mobile {
        crate::auth::contact::assert_mobile_slot_tx(
            &mut tx,
            &state.db,
            mobile,
            None,
            crate::auth::contact::normalize_limit(settings.registration.max_accounts_per_mobile),
        )
        .await?;
    }
    let actual_wechat_id = request
        .wechat_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(ref wechat_id) = actual_wechat_id {
        crate::auth::contact::assert_wechat_slot_tx(
            &mut tx,
            &state.db,
            wechat_id,
            None,
            crate::auth::contact::normalize_limit(settings.registration.max_accounts_per_wechat),
        )
        .await?;
    }

    sqlx::query(
        &state.db.format_query(r#"INSERT INTO users (id, uid, username, email, mobile, wechat_id, password_hash, nickname, role, user_group, user_type, register_source, admin_group_id, balance, gift_balance, pay_enabled, is_active, referred_by, referral_history, register_ip, first_name, last_name, birth_ym)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?, ?, ?, ?)"#)
    )
    .bind(&user_id)
    .bind(&uid)
    .bind(&request.username)
    .bind(&actual_email)
    .bind(&actual_mobile)
    .bind(&actual_wechat_id)
    .bind(&password_hash)
    .bind(&nickname)
    .bind(role)
    .bind(user_group)
    .bind(user_type)
    .bind(crate::models::user::REGISTER_SOURCE_SYSTEM_ADD)
    .bind(admin_group_id)
    .bind(balance)
    .bind(gift_balance)
    .bind(pay_enabled)
    .bind(&referred_by)
    .bind(&referral_history)
    .bind(&register_ip)
    .bind(&first_name)
    .bind(&last_name)
    .bind(&birth_ym)
    .execute(&mut *tx)
    .await?;

    #[cfg(feature = "commercial_plugins")]
    if let Some((merchant_id, _)) = merchant_signup.as_ref() {
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = $2").bind(merchant_id).bind(&user_id).execute(&mut *tx).await?;
    }
    crate::api::user_teams::apply_quota_overrides(
        &state,
        &mut tx,
        &user_id,
        request.team_max_owned_override,
        request.team_max_joined_override,
        request.team_max_members_override,
        request.team_enabled_override,
    )
    .await?;

    if balance > 0.0 {
        sqlx::query(
            &state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type) VALUES (?, ?, 'manual', ?, ?, 'system')")
        )
        .bind(&user_id)
        .bind(balance)
        .bind("管理员创建用户-系统余额")
        .bind(&operator_name)
        .execute(&mut *tx)
        .await?;
    }

    if gift_balance > 0.0 {
        let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
        sqlx::query(
            &state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type, order_no) VALUES (?, ?, 'manual', ?, ?, 'gift', ?)")
        )
        .bind(&user_id)
        .bind(gift_balance)
        .bind("管理员创建用户-赠送余额")
        .bind(&operator_name)
        .bind(&gift_order_no)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    crate::api::auth::note_register_ip_region(&state, &user_id, &register_ip);

    let mut user: User = sqlx::query_as(&state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?"
    ))
    .bind(&user_id)
    .fetch_one(&state.db.pool)
    .await?;

    user.notification_preferences =
        crate::services::notification::sanitize_notification_preferences_json(
            user.notification_preferences.as_deref(),
        );
    Ok(Json(user))
}

async fn hydrate_and_persist_user_ip_regions(state: &AppState, user: &mut User) {
    let reg_ip = user
        .register_ip
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let active_ip_raw = user
        .last_active_ip
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let active_ip = if active_ip_raw.is_empty() && !reg_ip.is_empty() {
        user.last_active_ip = Some(reg_ip.clone());
        let _ = sqlx::query(&state.db.format_query(
            "UPDATE users SET last_active_ip = ? WHERE id = ? AND COALESCE(last_active_ip, '') = ''",
        ))
        .bind(&reg_ip)
        .bind(&user.id)
        .execute(&state.db.pool)
        .await;
        reg_ip.clone()
    } else {
        active_ip_raw
    };

    let need_reg = !reg_ip.is_empty()
        && user
            .register_ip_region
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty();
    let need_active = !active_ip.is_empty()
        && user
            .last_active_ip_region
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty();

    let mut pairs_to_save: Vec<(String, String)> = Vec::new();

    if need_reg {
        if let Some(region) =
            crate::services::ipbot::resolve_persistable_region(&state.http_client, &reg_ip, false)
                .await
        {
            user.register_ip_region = Some(region.clone());
            pairs_to_save.push((reg_ip.clone(), region));
        }
    }

    if need_active {
        let resolved_active = if active_ip == reg_ip {
            match user
                .register_ip_region
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(existing) => Some(existing.to_string()),
                None => crate::services::ipbot::resolve_persistable_region(
                    &state.http_client,
                    &active_ip,
                    false,
                )
                .await,
            }
        } else {
            crate::services::ipbot::resolve_persistable_region(
                &state.http_client,
                &active_ip,
                false,
            )
            .await
        };

        if let Some(region) = resolved_active {
            user.last_active_ip_region = Some(region.clone());
            if !pairs_to_save.iter().any(|(ip, _)| ip == &active_ip) {
                pairs_to_save.push((active_ip, region));
            }
        }
    }

    crate::services::ipbot::spawn_backfill_ip_regions(state.db.clone(), pairs_to_save);
}

pub async fn get_user(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    Path(id): Path<String>,
) -> AppResult<Json<User>> {
    let user_sql = state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ? OR u.uid = ?",
    );
    let (ctx_res, user_res) = tokio::join!(
        crate::admin_permission::load_admin_context(&state, &claims.sub),
        sqlx::query_as::<_, User>(&user_sql)
            .bind(&id)
            .bind(&id)
            .fetch_optional(&state.db.pool),
    );
    let ctx = ctx_res?;
    let mut user = user_res?.ok_or_else(|| AppError::NotFound("User not found".to_string()))?;
    if user.id != claims.sub
        && !crate::admin_permission::can_view(&ctx, crate::admin_permission::users_write_perm(&user.role))
    {
        return Err(AppError::Forbidden("无权查看该用户详情".to_string()));
    }
    sync_user_remark(&mut user);
    hydrate_and_persist_user_ip_regions(&state, &mut user).await;
    user.notification_preferences =
        crate::services::notification::sanitize_notification_preferences_json(
            user.notification_preferences.as_deref(),
        );

    Ok(Json(user))
}

pub async fn update_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(request): Json<UpdateUserRequest>,
) -> AppResult<Json<User>> {
    let operator_name = claims.username.clone();
    let operator_id = claims.sub.clone();
    let mut user: User = sqlx::query_as(&state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ? OR u.uid = ?"
    ))
    .bind(&id)
    .bind(&id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;
    sync_user_remark(&mut user);

    let was_super_admin = crate::admin_permission::is_super_admin(&user.role, user.admin_group_id);
    if was_super_admin && !ctx.is_super_admin {
        return Err(AppError::Forbidden(
            "仅超级管理员可修改超级管理员账户".to_string(),
        ));
    }
    let old_is_active = user.is_active;
    let old_username = user.username.clone();
    let old_admin_group_id = user.admin_group_id;
    let initial_balance = user.balance;
    let initial_gift_balance = user.gift_balance;
    let initial_credit_limit = user.credit_limit;
    // 记录旧等级信息，用于变更时写日志
    let old_user_group = user.user_group.clone();
    let old_user_type = user
        .user_type
        .clone()
        .unwrap_or_else(|| crate::models::user::USER_TYPE_OFFICIAL.to_string());
    let old_level_name: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COALESCE(name, ?) FROM user_levels WHERE group_key = ?"),
    )
    .bind(&old_user_group)
    .bind(&old_user_group)
    .fetch_optional(&state.db.pool)
    .await?
    .flatten()
    .unwrap_or_else(|| old_user_group.clone());

    crate::admin_permission::assert_role_immutable(&user.role, request.role.as_deref())?;
    crate::admin_permission::assert_super_admin_immutable(
        &user.role,
        user.admin_group_id,
        request.role.as_deref(),
        request.admin_group_id,
    )?;
    crate::admin_permission::require_edit(
        &ctx,
        crate::admin_permission::users_write_perm(&user.role),
    )?;
    if user.role == "admin" && !was_super_admin && !ctx.is_super_admin {
        crate::admin_permission::assert_can_assign_admin_group(
            &state,
            &ctx,
            old_admin_group_id,
            &user.role,
        )
        .await?;
    }

    let old_email = user.email.clone();
    let old_mobile = user.mobile.clone();
    let old_wechat_id = user.wechat_id.clone();
    if let Some(username) = request.username.filter(|u| u != &user.username) {
        crate::api::auth::validate_username(&username, false)?;
        user.username = username;
    }
    if let Some(email) = request.email {
        let email = crate::auth::contact::canonical_email(&email);
        if email.is_empty() || !crate::auth::contact::is_real_email(&email) {
            if crate::auth::contact::is_real_email(&user.email) {
                user.email = format!("u_{}@tokensbyte.local", user.uid);
            }
        } else {
            user.email = email;
        }
    }
    let mut password_changed = false;
    if let Some(password) = request.password {
        let trimmed = password.trim();
        if !trimmed.is_empty() {
            auth::validate_password(trimmed)?;
            user.password_hash = auth::hash_password(trimmed)?;
            password_changed = true;
        }
    }
    if let Some(ref nickname) = request.nickname {
        user.nickname =
            crate::models::user::normalize_nickname(nickname).map_err(AppError::BadRequest)?;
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
    if let Some(mobile) = request.mobile {
        let mobile = crate::auth::contact::canonical_mobile_lenient(&mobile);
        if mobile.is_empty() {
            user.mobile = None;
        } else {
            user.mobile = Some(mobile);
        }
    }
    if let Some(wechat_id) = request.wechat_id {
        let wechat_id = wechat_id.trim().to_string();
        let current = user.wechat_id.clone().unwrap_or_default();
        if wechat_id.is_empty() {
            user.wechat_id = None;
            user.wechat_name = None;
        } else {
            if wechat_id != current {
                user.wechat_name = None;
            }
            user.wechat_id = Some(wechat_id);
        }
    }
    if let Some(balance) = request.balance {
        if !balance.is_finite() {
            return Err(AppError::BadRequest("系统余额数值无效".to_string()));
        }
        user.balance = balance;
    }
    if let Some(gift_balance) = request.gift_balance {
        if !gift_balance.is_finite() {
            return Err(AppError::BadRequest("赠送余额数值无效".to_string()));
        }
        user.gift_balance = gift_balance;
    }
    if let Some(gift_used_quota) = request.gift_used_quota {
        if !gift_used_quota.is_finite() {
            return Err(AppError::BadRequest("已用赠送额度数值无效".to_string()));
        }
        user.gift_used_quota = gift_used_quota;
    }
    if let Some(user_group) = request.user_group {
        user.user_group = user_group;
    }
    if let Some(ref raw_user_type) = request.user_type {
        let trimmed = raw_user_type.trim();
        if !trimmed.is_empty() {
            let normalized = crate::models::user::normalize_user_type(trimmed)
                .map_err(AppError::BadRequest)?;
            user.user_type = Some(normalized.to_string());
        }
    }
    if let Some(is_active) = request.is_active {
        user.is_active = if is_active != 0 { 1 } else { 0 };
    }
    if let Some(admin_remark) = request.admin_remark {
        let trimmed = admin_remark.trim().to_string();
        user.admin_remark = Some(trimmed.clone());
        user.remark = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
    }
    if let Some(admin_group_opt) = request.admin_group_id {
        if !ctx.is_super_admin && user.id == claims.sub && admin_group_opt != user.admin_group_id {
            return Err(AppError::Forbidden(
                "非超级管理员不可修改自身管理员等级".to_string(),
            ));
        }
        user.admin_group_id = admin_group_opt;
    }
    if user.role != "admin" {
        user.admin_group_id = None;
    } else if !was_super_admin {
        crate::admin_permission::assert_can_assign_admin_group(
            &state,
            &ctx,
            user.admin_group_id,
            &user.role,
        )
        .await?;
    }
    // 用户模型单独折扣（兼容旧版纯数字与新版缓存读取/分分辨率/到期时间对象；新增或修改条目的到期时间不得早于站点当前时间；
    // 仅开启按分辨率折扣的 Seedance 2 允许新增/修改分分辨率折扣；仅含缓存读取计费项的聊天模型允许新增/修改缓存读取折扣）
    if let Some(ref md) = request.model_discounts {
        let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
        let current_dt = crate::models::site_now_naive(site_tz.as_ref());
        let normalized = crate::models::validate_and_normalize_user_model_discounts(
            md,
            user.model_discounts.as_deref(),
            Some(current_dt),
        )
        .map_err(AppError::BadRequest)?;
        if let Some(ref next_json) = normalized {
            let next_map = crate::models::parse_user_model_discounts(Some(next_json));
            let prev_map = crate::models::parse_user_model_discounts(user.model_discounts.as_deref());
            let changed_res_mids: Vec<String> = next_map
                .iter()
                .filter(|(mid, entry)| {
                    !entry.resolution_discounts.is_empty() && prev_map.get(*mid) != Some(*entry)
                })
                .map(|(mid, _)| mid.clone())
                .collect();
            let changed_cr_mids: Vec<String> = next_map
                .iter()
                .filter(|(mid, entry)| {
                    entry.cache_read_discount.is_some() && prev_map.get(*mid) != Some(*entry)
                })
                .map(|(mid, _)| mid.clone())
                .collect();
            if !changed_res_mids.is_empty() || !changed_cr_mids.is_empty() {
                let mut check_mids = changed_res_mids.clone();
                for mid in &changed_cr_mids {
                    if !check_mids.contains(mid) {
                        check_mids.push(mid.clone());
                    }
                }
                type CheckModelRow = (
                    String,
                    i64,
                    String,
                    String,
                    String,
                    String,
                    f64,
                    f64,
                    String,
                    String,
                );
                let rows: Vec<CheckModelRow> = sqlx::query_as(&state.db.format_query(
                    "SELECT COALESCE(m.mid, ''), COALESCE(m.global_discount_enabled, 0), \
                            COALESCE(m.discount_schedule, ''), COALESCE(t.name, ''), \
                            COALESCE(br.billing_type, ''), COALESCE(br.billing_rule, ''), \
                            COALESCE(br.cached_rate, 0.0), COALESCE(br.claude_cache_read_rate, 0.0), \
                            COALESCE(br.pricing_tiers, ''), COALESCE(br.extended_config, '') \
                     FROM models m \
                     LEFT JOIN model_types t ON m.type_id = t.id \
                     LEFT JOIN billing_rules br ON m.billing_rule_id = br.id \
                     WHERE m.mid = ANY(?) \
                     ORDER BY m.is_listed DESC, m.id DESC",
                ))
                .bind(&check_mids)
                .fetch_all(&state.db.pool)
                .await?;
                let mut model_map: std::collections::HashMap<String, (i64, String, String, bool)> =
                    std::collections::HashMap::with_capacity(rows.len());
                for (
                    mid,
                    global_en,
                    schedule,
                    type_name,
                    br_type,
                    br_rule,
                    cached_rate,
                    claude_cr_rate,
                    pricing_tiers,
                    ext_cfg,
                ) in rows
                {
                    let key = mid.trim().to_string();
                    if !key.is_empty() {
                        let is_chat_cr = (type_name.is_empty() || type_name.contains("聊天"))
                            && crate::relay::pricing::billing_rule_has_cache_read_fields(
                                &br_type,
                                &br_rule,
                                cached_rate,
                                claude_cr_rate,
                                &pricing_tiers,
                                &ext_cfg,
                            );
                        model_map
                            .entry(key)
                            .or_insert((global_en, schedule, br_rule, is_chat_cr));
                    }
                }
                for mid in &changed_res_mids {
                    let allowed =
                        model_map
                            .get(mid)
                            .is_some_and(|(global_en, schedule, br_rule, _)| {
                                br_rule.trim() == "seedance2.0"
                                    && crate::models::active_limited_resolution_discounts(
                                        *global_en,
                                        schedule,
                                        current_dt,
                                    )
                                    .is_some()
                            });
                    if !allowed {
                        return Err(AppError::BadRequest(
                            "仅已开启按分辨率折扣的 Seedance 2 模型才支持设置按分辨率用户折扣"
                                .to_string(),
                        ));
                    }
                }
                for mid in &changed_cr_mids {
                    let allowed = model_map.get(mid).is_some_and(|(_, _, _, is_chat_cr)| *is_chat_cr);
                    if !allowed {
                        return Err(AppError::BadRequest(
                            "仅含缓存读取计费项的聊天模型才支持设置缓存读取单独折扣".to_string(),
                        ));
                    }
                }
            }
        }
        user.model_discounts = normalized;
    }
    if let Some(timezone) = request.timezone {
        user.timezone = Some(timezone);
    }
    if let Some(ref language) = request.language {
        user.language =
            crate::models::user::normalize_user_language(language).map_err(AppError::BadRequest)?;
    }
    if let Some(credit_limit) = request.credit_limit {
        if !credit_limit.is_finite() || credit_limit < 0.0 {
            return Err(AppError::BadRequest("信控额度必须为非负有效数字".to_string()));
        }
        user.credit_limit = credit_limit;
    }
    if let Some(pay_enabled) = request.pay_enabled {
        user.pay_enabled = pay_enabled;
    }
    let old_referred_by = user.referred_by.clone();

    if let Some(referred_by) = request.referred_by {
        let mut new_ref = if referred_by.trim().is_empty() {
            None
        } else {
            Some(referred_by.clone())
        };

        // Resolve referred_by to ID if it's a UID or Username
        if let Some(ref ref_val) = new_ref {
            let resolved: Option<(String, String)> = sqlx::query_as(&state.db.format_query(
                "SELECT id, role FROM users WHERE id = ? OR uid = ? OR username = ? LIMIT 1",
            ))
            .bind(ref_val)
            .bind(ref_val)
            .bind(ref_val)
            .fetch_optional(&state.db.pool)
            .await?;

            if let Some((id, ref_role)) = resolved {
                if user.role == "user" && ref_role == "admin" {
                    return Err(AppError::BadRequest("上级推荐人不能是管理员".to_string()));
                }
                new_ref = Some(id);
            }
        }

        // 检查不能设置自己为推荐人
        if let Some(ref ref_id) = new_ref {
            if ref_id == &user.id || ref_id == &user.uid || ref_id == &user.username {
                return Err(AppError::BadRequest("不能设置自己为推荐人".to_string()));
            }
        }

        if old_referred_by != new_ref {
            let now = crate::time_system::utc_naive_string();
            let old_str = state
                .db
                .get_user_display_name(&old_referred_by.unwrap_or_else(|| "无".to_string()))
                .await;
            let new_str = state
                .db
                .get_user_display_name(&new_ref.clone().unwrap_or_else(|| "无".to_string()))
                .await;
            let msg = format!("[{}] 推荐人从 {} 变更为 {}\n", now, old_str, new_str);
            let mut hist = user.referral_history.clone().unwrap_or_default();
            hist.push_str(&msg);
            user.referral_history = Some(hist);
        }
        user.referred_by = new_ref;
    }

    let email_changed = crate::auth::contact::is_real_email(&user.email)
        && !user.email.eq_ignore_ascii_case(&old_email);
    let mobile_changed = user
        .mobile
        .as_deref()
        .is_some_and(|m| !m.is_empty() && Some(m) != old_mobile.as_deref());
    let wechat_changed = user
        .wechat_id
        .as_deref()
        .is_some_and(|w| !w.is_empty() && Some(w) != old_wechat_id.as_deref());
    let reg_settings = if email_changed || mobile_changed || wechat_changed {
        Some(crate::api::settings::load_all_settings(&state).await?.registration)
    } else {
        None
    };

    let funds_edited = request
        .balance
        .is_some_and(|v| (v - initial_balance).abs() > 1e-9)
        || request
            .gift_balance
            .is_some_and(|v| (v - initial_gift_balance).abs() > 1e-9)
        || request
            .credit_limit
            .is_some_and(|v| (v - initial_credit_limit).abs() > 1e-9);
    if funds_edited {
        crate::api::auth::check_admin_sensitive_guard(&state, &claims.sub, &headers, None)
            .await?;
    }

    let mut tx = state.db.pool.begin().await?;

    // 事务内行锁读取最新钱包快照，杜绝非金额字段编辑覆盖并发扣费/充值（TOCTOU）
    let (live_balance, live_gift_balance, live_gift_used_quota, live_credit_limit): (
        f64,
        f64,
        f64,
        f64,
    ) = sqlx::query_as(&state.db.format_query(
        "SELECT balance, gift_balance, gift_used_quota, credit_limit FROM users WHERE id = ? FOR UPDATE",
    ))
    .bind(&user.id)
    .fetch_one(&mut *tx)
    .await?;
    let old_balance = live_balance;
    let old_gift_balance = live_gift_balance;
    let old_credit_limit = live_credit_limit;
    user.balance = request.balance.unwrap_or(live_balance);
    user.gift_balance = request.gift_balance.unwrap_or(live_gift_balance);
    user.gift_used_quota = request.gift_used_quota.unwrap_or(live_gift_used_quota);
    user.credit_limit = request.credit_limit.unwrap_or(live_credit_limit);

    if let Some(ref reg) = reg_settings {
        if email_changed {
            crate::auth::contact::assert_email_slot_tx(
                &mut tx,
                &state.db,
                &user.email,
                Some(&user.id),
                crate::auth::contact::normalize_limit(reg.max_accounts_per_email),
            )
            .await?;
        }
        if let (true, Some(ref mobile)) = (mobile_changed, &user.mobile) {
            crate::auth::contact::assert_mobile_slot_tx(
                &mut tx,
                &state.db,
                mobile,
                Some(&user.id),
                crate::auth::contact::normalize_limit(reg.max_accounts_per_mobile),
            )
            .await?;
        }
        if let (true, Some(ref wechat_id)) = (wechat_changed, &user.wechat_id) {
            crate::auth::contact::assert_wechat_slot_tx(
                &mut tx,
                &state.db,
                wechat_id,
                Some(&user.id),
                crate::auth::contact::normalize_limit(reg.max_accounts_per_wechat),
            )
            .await?;
        }
    }

    let invalidate_sessions = password_changed
        || user.username != old_username
        || user.admin_group_id != old_admin_group_id
        || (old_is_active != 0 && user.is_active == 0);

    sqlx::query(
        &state.db.format_query(r#"UPDATE users SET username = ?, email = ?, password_hash = ?, 
           nickname = ?, mobile = ?, wechat_id = ?, wechat_name = ?,
           role = ?, admin_group_id = ?, balance = ?, gift_balance = ?, gift_used_quota = ?, user_group = ?, user_type = ?, is_active = ?, admin_remark = ?, remark = ?, referred_by = ?, referral_history = ?, model_discounts = ?, timezone = ?, language = ?, credit_limit = ?, pay_enabled = ?, first_name = ?, last_name = ?, birth_ym = ?,
           password_changed_at = CASE WHEN ? THEN CURRENT_TIMESTAMP ELSE password_changed_at END,
           updated_at = CURRENT_TIMESTAMP
           WHERE id = ?"#)
    )
    .bind(&user.username)
    .bind(&user.email)
    .bind(&user.password_hash)
    .bind(&user.nickname)
    .bind(&user.mobile)
    .bind(&user.wechat_id)
    .bind(&user.wechat_name)
    .bind(&user.role)
    .bind(user.admin_group_id)
    .bind(user.balance)
    .bind(user.gift_balance)
    .bind(user.gift_used_quota)
    .bind(&user.user_group)
    .bind(user.user_type.as_deref().unwrap_or(crate::models::user::USER_TYPE_OFFICIAL))
    .bind(user.is_active)
    .bind(&user.admin_remark)
    .bind(&user.remark)
    .bind(&user.referred_by)
    .bind(&user.referral_history)
    .bind(&user.model_discounts)
    .bind(&user.timezone)
    .bind(&user.language)
    .bind(user.credit_limit)
    .bind(user.pay_enabled)
    .bind(&user.first_name)
    .bind(&user.last_name)
    .bind(&user.birth_ym)
    .bind(invalidate_sessions)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;

    crate::api::user_teams::apply_quota_overrides(
        &state,
        &mut tx,
        &user.id,
        request.team_max_owned_override,
        request.team_max_joined_override,
        request.team_max_members_override,
        request.team_enabled_override,
    )
    .await?;

    // 系统钱包余额变动记录
    if (user.balance - old_balance).abs() > 1e-9 {
        let diff = user.balance - old_balance;
        let remark = if diff > 0.0 {
            "管理员调增系统余额"
        } else {
            "管理员调减系统余额"
        };
        sqlx::query(
            &state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type) VALUES (?, ?, 'manual', ?, ?, 'system')")
        )
        .bind(&user.id)
        .bind(diff)
        .bind(remark)
        .bind(&operator_name)
        .execute(&mut *tx)
        .await?;
    }

    // 赠送钱包余额变动记录
    if (user.gift_balance - old_gift_balance).abs() > 1e-9 {
        let diff = user.gift_balance - old_gift_balance;
        let remark = if diff > 0.0 {
            "管理员调增赠送余额"
        } else {
            "管理员调减赠送余额"
        };
        let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
        sqlx::query(
            &state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type, order_no) VALUES (?, ?, 'manual', ?, ?, 'gift', ?)")
        )
        .bind(&user.id)
        .bind(diff)
        .bind(remark)
        .bind(&operator_name)
        .bind(&gift_order_no)
        .execute(&mut *tx)
        .await?;
    }

    // 信控额度变动记录
    if (user.credit_limit - old_credit_limit).abs() > 1e-9 {
        let diff = user.credit_limit - old_credit_limit;
        let remark = if diff > 0.0 {
            "管理员调增信控额度"
        } else {
            "管理员调减信控额度"
        };
        sqlx::query(
            &state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type) VALUES (?, ?, 'manual', ?, ?, 'credit')")
        )
        .bind(&user.id)
        .bind(diff)
        .bind(remark)
        .bind(&operator_name)
        .execute(&mut *tx)
        .await?;
    }

    // 用户等级变更日志
    if user.user_group != old_user_group {
        let new_level_name: String = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT COALESCE(name, ?) FROM user_levels WHERE group_key = ?"),
        )
        .bind(&user.user_group)
        .bind(&user.user_group)
        .fetch_optional(&mut *tx)
        .await?
        .flatten()
        .unwrap_or_else(|| user.user_group.clone());

        sqlx::query(&state.db.format_query(
            "INSERT INTO user_level_logs (user_id, old_level, old_level_name, new_level, new_level_name, operator, operator_id, source) VALUES (?, ?, ?, ?, ?, ?, ?, 'admin')"
        ))
        .bind(&user.id)
        .bind(&old_user_group)
        .bind(&old_level_name)
        .bind(&user.user_group)
        .bind(&new_level_name)
        .bind(&operator_name)
        .bind(&operator_id)
        .execute(&mut *tx)
        .await?;
    }

    // 用户类型变更日志
    let current_user_type = user
        .user_type
        .as_deref()
        .unwrap_or(crate::models::user::USER_TYPE_OFFICIAL);
    if user.role == "user" && current_user_type != old_user_type {
        sqlx::query(&state.db.format_query(
            "INSERT INTO user_type_logs (user_id, old_type, new_type, operator, operator_id, source) VALUES (?, ?, ?, ?, ?, 'admin')",
        ))
        .bind(&user.id)
        .bind(&old_user_type)
        .bind(current_user_type)
        .bind(&operator_name)
        .bind(&operator_id)
        .execute(&mut *tx)
        .await?;
    }

    let balance_changed = (user.balance - old_balance).abs() > 1e-9
        || (user.gift_balance - old_gift_balance).abs() > 1e-9;

    let active_toggled = (user.is_active != 0) != (old_is_active != 0);
    if active_toggled {
        record_user_status_log_tx(
            &state.db,
            &mut tx,
            &user.id,
            old_is_active,
            user.is_active,
            &operator_name,
            &operator_id,
            "admin",
            "",
        )
        .await?;
        sync_users_tokens_active_tx(&mut tx, std::slice::from_ref(&user.id), user.is_active != 0)
            .await?;
    }

    tx.commit().await?;

    if password_changed {
        crate::api::auth::clear_user_login_lockouts(
            &state,
            &user.uid,
            &user.username,
            Some(&user.email),
            user.mobile.as_deref(),
            Some(&old_username),
            None,
        );
    }
    if invalidate_sessions {
        auth::totp::revoke_totp_sudo_session(&user.id);
    }
    crate::relay::relay_settings::put_cached_user_timedisplay(&user.id, user.timezone.as_deref());
    if active_toggled {
        invalidate_users_tokens_cache(&state, std::slice::from_ref(&user.id)).await?;
    }

    if balance_changed {
        crate::services::notification::spawn_low_balance_check(Arc::clone(&state), user.id.clone());
    }
    user.notification_preferences =
        crate::services::notification::sanitize_notification_preferences_json(
            user.notification_preferences.as_deref(),
        );

    Ok(Json(user))
}

/// 管理员替换用户头像：写站点存储 `users/{uid}/avatar/`，成功后删除旧头像对象
pub async fn upload_user_avatar(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    multipart: axum::extract::Multipart,
) -> AppResult<Json<serde_json::Value>> {
    let (user_id, uid, role, old_avatar): (String, String, String, Option<String>) =
        sqlx::query_as(
            &state
                .db
                .format_query("SELECT id, uid, role, avatar FROM users WHERE id = ? OR uid = ?"),
        )
        .bind(&id)
        .bind(&id)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;
    crate::admin_permission::require_edit(&ctx, crate::admin_permission::users_write_perm(&role))?;

    let avatar = store_user_avatar(&state, &user_id, &uid, old_avatar, multipart).await?;
    Ok(Json(serde_json::json!({ "avatar": avatar })))
}

/// 写站点存储 `users/{uid}/avatar/` 并更新 `users.avatar`，成功后删除旧头像对象
pub(crate) async fn store_user_avatar(
    state: &Arc<AppState>,
    user_id: &str,
    uid: &str,
    old_avatar: Option<String>,
    mut multipart: axum::extract::Multipart,
) -> AppResult<String> {
    let store = crate::relay::tos_persist::load_system_object_store(state)
        .await
        .ok_or_else(|| {
            AppError::BadRequest(
                "上传头像需要先在「站点设置 → 数据库/存储 → 存储设置」中配置对象存储".to_string(),
            )
        })?;

    let mut file: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::BadRequest("读取上传内容失败".to_string()))?
    {
        if field.name() == Some("file") {
            let data = field
                .bytes()
                .await
                .map_err(|_| AppError::BadRequest("读取文件失败".to_string()))?;
            file = Some(data.to_vec());
        }
    }
    let data = file.ok_or_else(|| AppError::BadRequest("请选择要上传的头像图片".to_string()))?;
    if data.len() > AVATAR_MAX_BYTES {
        return Err(AppError::BadRequest("头像图片不能超过 1MB".to_string()));
    }
    let Some((mime, ext)) = sniff_image(&data) else {
        return Err(AppError::BadRequest(
            "头像仅支持 JPG、PNG、GIF 或 WebP 图片格式".to_string(),
        ));
    };
    save_user_avatar(state, &store, user_id, uid, old_avatar, data, mime, ext).await
}

const AVATAR_MAX_BYTES: usize = 1024 * 1024;

#[allow(clippy::too_many_arguments)]
async fn save_user_avatar(
    state: &Arc<AppState>,
    store: &crate::services::object_store::ObjectStore,
    user_id: &str,
    uid: &str,
    old_avatar: Option<String>,
    data: Vec<u8>,
    mime: &str,
    ext: &str,
) -> AppResult<String> {
    use crate::services::object_store::UserFolder;

    let object_key = store.user_key(
        uid,
        UserFolder::Avatar,
        &format!("avatar_{}.{}", chrono::Utc::now().timestamp_millis(), ext),
    );
    let avatar = store
        .upload_file(&object_key, data, mime, None)
        .await
        .map_err(|e| {
            tracing::warn!("用户头像上传失败 {}: {}", object_key, e);
            AppError::Internal("头像上传失败，请稍后重试".to_string())
        })?;

    sqlx::query(
        &state.db.format_query(
            "UPDATE users SET avatar = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ),
    )
    .bind(&avatar)
    .bind(user_id)
    .execute(&state.db.pool)
    .await?;

    if let Some(old_url) = old_avatar.filter(|u| !u.is_empty() && *u != avatar) {
        delete_old_avatar_from_site_stores(state, &old_url).await;
    }
    if let Err(e) = store
        .prune_user_folder(uid, UserFolder::Avatar, Some(&object_key))
        .await
    {
        tracing::warn!("用户 {} 旧头像目录清理失败: {}", uid, e);
    }

    Ok(avatar)
}

/// 三方登录/绑定带回的头像：用户还没有头像时后台导入，不阻塞登录跳转
pub(crate) fn spawn_oauth_avatar_import(
    state: &Arc<AppState>,
    user_id: &str,
    picture: Option<&str>,
) {
    let Some(url) = picture
        .map(str::trim)
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
    else {
        return;
    };
    let (state, user_id, url) = (state.clone(), user_id.to_string(), oauth_avatar_url(url));
    tokio::spawn(async move {
        if let Err(e) = import_oauth_avatar(&state, &user_id, &url).await {
            tracing::warn!("用户 {} 三方头像导入失败 {}: {}", user_id, url, e);
        }
    });
}

/// 谷歌头像默认 `=s96-c`，按头像统一尺寸取 256
fn oauth_avatar_url(url: &str) -> String {
    match url.rsplit_once("=s") {
        Some((base, size))
            if url.contains("googleusercontent.com")
                && size
                    .strip_suffix("-c")
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) =>
        {
            format!("{base}=s256-c")
        }
        _ => url.to_string(),
    }
}

pub(crate) fn sniff_image(data: &[u8]) -> Option<(&'static str, &'static str)> {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if data.starts_with(b"\x89PNG") {
        Some(("image/png", "png"))
    } else if data.starts_with(b"GIF8") {
        Some(("image/gif", "gif"))
    } else if data.len() > 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

async fn import_oauth_avatar(state: &Arc<AppState>, user_id: &str, url: &str) -> AppResult<()> {
    let row: Option<(String, Option<String>)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT uid, avatar FROM users WHERE id = ?"),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some((uid, avatar)) = row else {
        return Ok(());
    };
    if avatar.is_some_and(|a| !a.trim().is_empty()) {
        return Ok(());
    }

    if !crate::services::http_client::is_safe_outbound_url(url).await {
        return Err(AppError::BadRequest("不安全的三方头像地址".to_string()));
    }

    let Some(store) = crate::relay::tos_persist::load_system_object_store(state).await else {
        sqlx::query(&state.db.format_query(
            "UPDATE users SET avatar = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND (avatar IS NULL OR avatar = '')",
        ))
        .bind(url)
        .bind(user_id)
        .execute(&state.db.pool)
        .await?;
        return Ok(());
    };

    let data = crate::services::http_client::download_bytes(url)
        .await
        .map_err(AppError::Internal)?;
    if data.len() > AVATAR_MAX_BYTES {
        return Err(AppError::Internal("三方头像超过 1MB".to_string()));
    }
    let (mime, ext) =
        sniff_image(&data).ok_or_else(|| AppError::Internal("三方头像不是图片".to_string()))?;
    save_user_avatar(state, &store, user_id, &uid, None, data, mime, ext).await?;
    Ok(())
}

async fn delete_old_avatar_from_site_stores(state: &AppState, old_url: &str) {
    let Some(s) = crate::relay::tos_persist::load_storage_settings(state).await else {
        return;
    };
    for (_, store) in crate::services::object_store::ObjectStore::all_from_settings(&s) {
        if let Some(old_key) = store.extract_object_key(old_url) {
            if let Err(e) = store.delete_file(&old_key).await {
                tracing::warn!("旧头像删除失败 {}: {}", old_key, e);
            }
            break;
        }
    }
}

/// 清空 `users.avatar`，并尽力删除站点存储里的旧头像对象
pub(crate) async fn clear_user_avatar(
    state: &Arc<AppState>,
    user_id: &str,
    uid: &str,
    old_avatar: Option<String>,
) -> AppResult<()> {
    sqlx::query(&state.db.format_query(
        "UPDATE users SET avatar = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(user_id)
    .execute(&state.db.pool)
    .await?;

    if let Some(old_url) = old_avatar.filter(|u| !u.is_empty()) {
        delete_old_avatar_from_site_stores(state, &old_url).await;
    }
    if let Some(store) = crate::relay::tos_persist::load_system_object_store(state).await {
        if let Err(e) = store
            .prune_user_folder(uid, crate::services::object_store::UserFolder::Avatar, None)
            .await
        {
            tracing::warn!("用户 {} 头像目录清理失败: {}", uid, e);
        }
    }
    Ok(())
}

async fn spawn_object_deletes(
    state: &AppState,
    plugin: &str,
    rows: Vec<(String, String)>,
    label: &'static str,
    tasks: &mut Vec<tokio::task::JoinHandle<()>>,
) {
    if rows.is_empty() {
        return;
    }
    use crate::services::object_store::StoreKind;
    let all = crate::api::plugins::collect_object_stores(state, plugin).await;
    for (key, provider) in rows {
        let kind = StoreKind::parse(&provider);
        let stores: Vec<_> = all
            .iter()
            .filter(|s| StoreKind::parse(s.provider()) == kind)
            .cloned()
            .collect();
        if stores.is_empty() {
            continue;
        }
        tasks.push(tokio::spawn(async move {
            for store in stores {
                match store.delete_file(&key).await {
                    Ok(()) => tracing::info!("同步清理用户数据: {label} 文件删除成功: {key}"),
                    Err(e) => {
                        tracing::warn!("同步清理用户数据: {label} 文件删除失败: {key} - {e}")
                    }
                }
            }
        }));
    }
}

type UserCloudAssets = (
    Vec<(String, String, String)>,
    Vec<(String, String)>,
    Vec<(String, String)>,
);

async fn query_user_cloud_assets(state: &AppState, target_id: &str) -> UserCloudAssets {
    let assets: Vec<(String, String, String)> = sqlx::query_as::<_, (String, String, String)>(
        &state
            .db
            .format_query("SELECT file_url, plugin_ns, COALESCE(storage_provider, 'tos') FROM plugin_assets WHERE user_id = ?"),
    )
    .bind(target_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    let pg_assets: Vec<(String, String)> = sqlx::query_as::<_, (String, String)>(
        &state.db.format_query("SELECT tos_object_key, COALESCE(storage_provider, 'tos') FROM playground_assets WHERE user_id = ? AND tos_object_key IS NOT NULL AND tos_object_key != ''")
    )
    .bind(target_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    let mut pg2026_all: Vec<(String, String)> = sqlx::query_as::<_, (String, String)>(
        &state.db.format_query("SELECT tos_object_key, COALESCE(storage_provider, 'tos') FROM playground_2026_project_assets WHERE user_id = ? AND tos_object_key IS NOT NULL AND tos_object_key != ''")
    )
    .bind(target_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    let pg2026_lib: Vec<(String, String)> = sqlx::query_as::<_, (String, String)>(
        &state.db.format_query("SELECT tos_object_key, COALESCE(storage_provider, 'tos') FROM playground_2026_assets WHERE user_id = ? AND tos_object_key IS NOT NULL AND tos_object_key != ''")
    )
    .bind(target_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    pg2026_all.extend(pg2026_lib);

    (assets, pg_assets, pg2026_all)
}

async fn purge_user_cloud_objects(
    state: Arc<AppState>,
    target_uid: String,
    cloud_assets: UserCloudAssets,
) {
    let (assets, pg_assets, pg2026_all) = cloud_assets;
    if !assets.is_empty() || !pg_assets.is_empty() || !pg2026_all.is_empty() {
        // 并发生成 TOS 文件删除任务
        let mut delete_tasks = Vec::new();

        // 1. 处理 plugin_assets 关联的 TOS 文件删除 (包含国内版与国际版素材管理等插件)
        if !assets.is_empty() {
            // 缓存不同 plugin_ns 的 TosConfig，避免重复查库
            let mut stores = std::collections::HashMap::new();
            for ns in assets
                .iter()
                .map(|(_, ns, _)| ns.as_str())
                .collect::<std::collections::HashSet<_>>()
            {
                stores.insert(
                    ns.to_string(),
                    crate::api::plugins::collect_object_stores(&state, ns).await,
                );
            }

            for (file_url, plugin_ns, provider) in assets {
                let kind = crate::services::object_store::StoreKind::parse(&provider);
                let Some(list) = stores.get(&plugin_ns) else {
                    continue;
                };
                let matched = list
                    .iter()
                    .find(|s| {
                        crate::services::object_store::StoreKind::parse(s.provider()) == kind
                            && s.extract_object_key(&file_url).is_some()
                    })
                    .cloned()
                    .or_else(|| {
                        list.iter()
                            .find(|s| {
                                crate::services::object_store::StoreKind::parse(s.provider())
                                    == kind
                            })
                            .cloned()
                    });
                if let Some(tos_config) = matched {
                    if let Some(object_key) = tos_config.extract_object_key(&file_url) {
                        let task = tokio::spawn(async move {
                            match tos_config.delete_file(&object_key).await {
                                Ok(()) => {
                                    tracing::info!(
                                        "同步清理用户数据: plugin_assets 文件删除成功: {}",
                                        object_key
                                    );
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        "同步清理用户数据: plugin_assets 文件删除失败: {} - {}",
                                        object_key,
                                        e
                                    );
                                }
                            }
                        });
                        delete_tasks.push(task);
                    }
                }
            }
        }

        spawn_object_deletes(
            &state,
            "playground",
            pg_assets,
            "playground_assets",
            &mut delete_tasks,
        )
        .await;
        spawn_object_deletes(
            &state,
            "playground_2026",
            pg2026_all,
            "playground_2026_project_assets",
            &mut delete_tasks,
        )
        .await;

        // 超时保障机制：使用 tokio::time::timeout 给并发执行 of tasks 设置一个 30 秒的最大时间上限。
        // 即使云端网络异常卡死，接口也将在 30 秒内强制返回并继续主流程，绝不阻塞用户删除接口的正常响应。
        if !delete_tasks.is_empty() {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                futures::future::join_all(delete_tasks),
            )
            .await;
        }
    }

    if let Some(s) = crate::relay::tos_persist::load_storage_settings(&state).await {
        let stores = crate::services::object_store::ObjectStore::all_from_settings(&s);
        if !stores.is_empty() {
            let mut seen = std::collections::HashSet::new();
            let unique_stores: Vec<_> = stores
                .into_iter()
                .map(|(_, st)| st)
                .filter(|st| {
                    seen.insert(format!(
                        "{}:{}:{}:{}",
                        st.provider(),
                        st.public_endpoint_host(),
                        st.bucket(),
                        st.path_prefix()
                    ))
                })
                .collect();
            let prune_all = async {
                for store in unique_stores {
                    if let Err(e) = store
                        .prune_user_folder(
                            &target_uid,
                            crate::services::object_store::UserFolder::Avatar,
                            None,
                        )
                        .await
                    {
                        tracing::warn!(
                            "删除用户 {} 头像目录清理失败 (bucket={}): {}",
                            target_uid,
                            store.bucket(),
                            e
                        );
                    }
                }
            };
            if tokio::time::timeout(std::time::Duration::from_secs(10), prune_all)
                .await
                .is_err()
            {
                tracing::warn!("删除用户 {} 头像目录清理超时", target_uid);
            }
        }
    }
}

/// 管理员启用/禁用用户时，在事务内同步该用户名下令牌状态（三态隔离）：
/// - 禁用用户（`user_active = false`）：仅将当前启用（`is_active = 1`）的令牌自动置为系统连带禁用（`is_active = 2`），用户自己手动禁用的（`is_active = 0`）保持 `0` 不变；
/// - 解封用户（`user_active = true`）：仅将系统连带禁用（`is_active = 2`）的令牌恢复为启用（`is_active = 1`），用户手动禁用的（`is_active = 0`）绝不误开。
pub(crate) async fn sync_users_tokens_active_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_ids: &[String],
    user_active: bool,
) -> AppResult<()> {
    if user_ids.is_empty() {
        return Ok(());
    }
    let (from_state, to_state) = if user_active {
        (
            crate::models::TOKEN_DISABLED_BY_ACCOUNT,
            crate::models::TOKEN_ACTIVE,
        )
    } else {
        (
            crate::models::TOKEN_ACTIVE,
            crate::models::TOKEN_DISABLED_BY_ACCOUNT,
        )
    };
    sqlx::query(
        "UPDATE api_tokens SET is_active = $1, updated_at = CURRENT_TIMESTAMP WHERE user_id = ANY($2) AND is_active = $3",
    )
    .bind(to_state)
    .bind(user_ids)
    .bind(from_state)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// 事务提交后按用户精准驱逐其所有令牌的鉴权缓存与限额槽位，让网关立即回源校验最新状态（避免全局清空引发缓存雪崩）。
pub(crate) async fn invalidate_users_tokens_cache(
    state: &AppState,
    user_ids: &[String],
) -> AppResult<()> {
    if user_ids.is_empty() {
        return Ok(());
    }
    for uid in user_ids {
        crate::auth::totp::revoke_totp_sudo_session(uid);
    }
    let tokens: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, token_key FROM api_tokens WHERE user_id = ANY($1)")
            .bind(user_ids)
            .fetch_all(&state.db.pool)
            .await?;
    invalidate_changed_tokens_cache(state, &tokens);
    Ok(())
}

/// 事务提交后，精准失效受影响令牌的内存配额槽位与网关鉴权缓存（避免全局清空引发缓存雪崩）
fn invalidate_changed_tokens_cache(state: &AppState, changed_tokens: &[(i64, String)]) {
    for (token_id, token_key) in changed_tokens {
        state.quota_memory.invalidate_token(*token_id);
        crate::relay::relay_settings::invalidate_api_token_key(token_key);
    }
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn lock_user_lifecycle(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str, shared: bool) -> Result<(), sqlx::Error> {
    let query = if shared { "SELECT pg_advisory_xact_lock_shared(hashtextextended('merchant_user_lifecycle:' || $1, 0))" }
        else { "SELECT pg_advisory_xact_lock(hashtextextended('merchant_user_lifecycle:' || $1, 0))" };
    sqlx::query(query)
        .bind(user_id).execute(&mut **tx).await?;
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn reject_known_merchant_user_deletion<'e, E>(executor: E, target_id: &str) -> AppResult<()>
where E: sqlx::Executor<'e, Database = sqlx::Postgres> {
    let protected: bool = sqlx::query_scalar(
        "WITH source AS (SELECT id, merchant_id, billing_features, mc_quota_reservation_version, mc_image_ref_conflict, is_completed, user_id FROM logs WHERE user_id = $1 \
             UNION ALL SELECT id, merchant_id, billing_features, mc_quota_reservation_version, mc_image_ref_conflict, is_completed, user_id FROM logs_archive WHERE user_id = $1) \
         SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND merchant_id <> 0) \
             OR EXISTS (SELECT 1 FROM ark_endpoint_bindings b JOIN users u ON u.uid = b.user_uid WHERE u.id = $1) \
             OR EXISTS (SELECT 1 FROM mc_merchants WHERE owner_user_id = $1) \
             OR EXISTS (SELECT 1 FROM source l WHERE l.is_completed = 0 OR l.merchant_id <> 0 OR l.mc_quota_reservation_version <> 0 OR l.mc_image_ref_conflict <> 0 \
                 OR COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) \
                 OR EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = l.id) \
                 OR EXISTS (SELECT 1 FROM mc_profit_events e WHERE e.source_log_id = l.id) \
                 OR EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = l.id AND o.user_id = l.user_id)) \
             OR EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_profit_events WHERE source_user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_profit_user_confirmations WHERE user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_ark_task_review WHERE user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_ark_ownership_revocations WHERE user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_manual_refunds WHERE user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_usage_daily_contributions WHERE user_id = $1) \
             OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations WHERE user_id = $1)",
    ).bind(target_id).fetch_one(executor).await?;
    if protected { return Err(AppError::Conflict("用户存在未完成任务、方舟绑定、商户归属或账务凭证，请先核对并保留资金记录".into())); }
    Ok(())
}

async fn delete_user_db_records(state: &AppState, target_id: &str) -> AppResult<()> {
    // 使用事务，按外键依赖顺序逐层清理关联数据
    let mut tx = state.db.pool.begin().await?;
    #[cfg(feature = "commercial_plugins")]
    {
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        lock_user_lifecycle(&mut tx, target_id, false).await?;
        reject_known_merchant_user_deletion(&mut *tx, target_id).await?;
    }

    // 1. commissions 引用 recharge_records(id) 和 users(id)，必须最先删
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM commissions WHERE user_id = ? OR from_user_id = ?"),
    )
    .bind(target_id)
    .bind(target_id)
    .execute(&mut *tx)
    .await?;

    // 2. recharge_records 引用 users(id)
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM recharge_records WHERE user_id = ?"),
    )
    .bind(target_id)
    .execute(&mut *tx)
    .await?;

    // 3. api_tokens 引用 users(id)
    let deleted_tokens: Vec<(i64, String)> = sqlx::query_as(
        &state
            .db
            .format_query("DELETE FROM api_tokens WHERE user_id = ? RETURNING id, token_key"),
    )
    .bind(target_id)
    .fetch_all(&mut *tx)
    .await?;

    // 4. orders 引用 users(id)
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM orders WHERE user_id = ?"),
    )
    .bind(target_id)
    .execute(&mut *tx)
    .await?;

    // 5. plugin_assets 引用 users(id)
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM plugin_assets WHERE user_id = ?"),
    )
    .bind(target_id)
    .execute(&mut *tx)
    .await?;

    // 6. plugin_asset_groups 引用 users(id)
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM plugin_asset_groups WHERE user_id = ?"),
    )
    .bind(target_id)
    .execute(&mut *tx)
    .await?;

    // 7. 无外键但需清理的业务数据
    sqlx::query(&state.db.format_query("DELETE FROM logs WHERE user_id = ?"))
        .bind(target_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM plugin_api_logs WHERE user_id = ?"),
    )
    .bind(target_id)
    .execute(&mut *tx)
    .await?;
    // marketing 关联（无外键但需清理）
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM marketing_team_leaders WHERE user_id = ?"),
    )
    .bind(target_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM marketing_team_members WHERE user_id = ?"),
    )
    .bind(target_id)
    .execute(&mut *tx)
    .await?;

    // 8. 最终删除用户主记录（playground_projects / playground_assets 已有 ON DELETE CASCADE）
    sqlx::query(&state.db.format_query("DELETE FROM users WHERE id = ?"))
        .bind(target_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    invalidate_changed_tokens_cache(state, &deleted_tokens);
    Ok(())
}

pub async fn delete_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
) -> AppResult<Json<serde_json::Value>> {
    let target: Option<(String, String, String, Option<i64>)> =
        sqlx::query_as(&state.db.format_query(
            "SELECT id, uid, role, admin_group_id FROM users WHERE id = ? OR uid = ?",
        ))
        .bind(&id)
        .bind(&id)
        .fetch_optional(&state.db.pool)
        .await?;
    let (target_id, target_uid, role, gid) =
        target.ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    // 防止管理员删除自己
    if claims.sub == target_id {
        return Err(AppError::BadRequest(
            "不能删除当前登录的管理员账户".to_string(),
        ));
    }

    if crate::admin_permission::is_super_admin(&role, gid) {
        return Err(AppError::BadRequest("超级管理员不可删除".to_string()));
    }
    crate::admin_permission::require_edit(&ctx, crate::admin_permission::users_write_perm(&role))?;

    #[cfg(feature = "commercial_plugins")]
    reject_known_merchant_user_deletion(&state.db.pool, &target_id).await?;

    // 0. 在事务开启前，先查出该用户在 plugin_assets 与 playground_assets 中上传的全部云端文件，
    //    以进行同步且并发的物理清理，避免云端对象存储产生孤儿垃圾文件。
    //    注：不可在下面的数据库事务内执行网络 IO，以避免长时间占用数据库连接。
    let cloud_assets = query_user_cloud_assets(&state, &target_id).await;
    purge_user_cloud_objects(Arc::clone(&state), target_uid, cloud_assets).await;
    delete_user_db_records(&state, &target_id).await?;

    Ok(Json(serde_json::json!({ "success": true })))
}

#[derive(Debug, Deserialize)]
pub struct BatchUpdateUserStatusRequest {
    pub user_ids: Vec<String>,
    pub is_active: Option<i64>,
    pub pay_enabled: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct BatchDeleteUsersRequest {
    pub user_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct BatchUserOperationResponse {
    pub succeeded_ids: Vec<String>,
    pub failed_count: i64,
}

fn normalize_batch_user_ids(raw: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    raw.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect()
}

/// 管理后台：分批轻量更新普通用户状态（启用/禁用、支付开启/关闭）
pub async fn batch_update_user_status(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(req): Json<BatchUpdateUserStatusRequest>,
) -> AppResult<Json<BatchUserOperationResponse>> {
    crate::admin_permission::require_edit(&ctx, crate::admin_permission::users_write_perm("user"))?;
    if req.is_active.is_none() && req.pay_enabled.is_none() {
        return Err(AppError::BadRequest(
            "未指定需要批量更新的状态字段".to_string(),
        ));
    }
    if let Some(v) = req.is_active {
        if v != 0 && v != 1 {
            return Err(AppError::BadRequest("无效的用户启用状态".to_string()));
        }
    }
    if let Some(v) = req.pay_enabled {
        if v != 0 && v != 1 {
            return Err(AppError::BadRequest("无效的支付开关状态".to_string()));
        }
    }

    let ids = normalize_batch_user_ids(req.user_ids);
    if ids.is_empty() {
        return Ok(Json(BatchUserOperationResponse {
            succeeded_ids: Vec::new(),
            failed_count: 0,
        }));
    }
    if ids.len() > 50 {
        return Err(AppError::BadRequest(
            "单次分批更新最多支持 50 个用户".to_string(),
        ));
    }

    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let select_sql = state.db.format_query(&format!(
        "SELECT id, is_active FROM users WHERE role = 'user' AND id != ? AND (id IN ({placeholders}) OR uid IN ({placeholders})) ORDER BY id ASC"
    ));
    let mut select_q = sqlx::query_as::<_, (String, i64)>(&select_sql).bind(&claims.sub);
    for id in &ids {
        select_q = select_q.bind(id);
    }
    for id in &ids {
        select_q = select_q.bind(id);
    }
    let valid_rows: Vec<(String, i64)> = select_q.fetch_all(&state.db.pool).await?;
    let valid_ids: Vec<String> = valid_rows.iter().map(|(id, _)| id.clone()).collect();

    if !valid_ids.is_empty() {
        let toggled_ids: Vec<String> = if let Some(target_active) = req.is_active {
            valid_rows
                .iter()
                .filter(|(_, old_active)| (*old_active != 0) != (target_active != 0))
                .map(|(id, _)| id.clone())
                .collect()
        } else {
            Vec::new()
        };

        let mut tx = state.db.pool.begin().await?;
        sqlx::query(
            "UPDATE users SET \
             is_active = COALESCE($1, is_active), \
             pay_enabled = COALESCE($2, pay_enabled), \
             updated_at = CURRENT_TIMESTAMP \
             WHERE role = 'user' AND id = ANY($3)",
        )
        .bind(req.is_active)
        .bind(req.pay_enabled)
        .bind(&valid_ids)
        .execute(&mut *tx)
        .await?;

        if let Some(target_active) = req.is_active {
            for (id, old_active) in &valid_rows {
                record_user_status_log_tx(
                    &state.db,
                    &mut tx,
                    id,
                    *old_active,
                    target_active,
                    &claims.username,
                    &claims.sub,
                    "admin",
                    "",
                )
                .await?;
            }
            sync_users_tokens_active_tx(&mut tx, &toggled_ids, target_active != 0).await?;
        }

        tx.commit().await?;

        if !toggled_ids.is_empty() {
            invalidate_users_tokens_cache(&state, &toggled_ids).await?;
        }
    }

    let failed_count = (ids.len() as i64 - valid_ids.len() as i64).max(0);
    Ok(Json(BatchUserOperationResponse {
        succeeded_ids: valid_ids,
        failed_count,
    }))
}

/// 管理后台：分批安全删除普通用户（内部顺序执行单连接事务，云端文件异步后台清理）
pub async fn batch_delete_users(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(req): Json<BatchDeleteUsersRequest>,
) -> AppResult<Json<BatchUserOperationResponse>> {
    crate::admin_permission::require_edit(&ctx, crate::admin_permission::users_write_perm("user"))?;

    let ids = normalize_batch_user_ids(req.user_ids);
    if ids.is_empty() {
        return Ok(Json(BatchUserOperationResponse {
            succeeded_ids: Vec::new(),
            failed_count: 0,
        }));
    }
    if ids.len() > 20 {
        return Err(AppError::BadRequest(
            "单次分批删除最多支持 20 个用户".to_string(),
        ));
    }

    let mut succeeded_ids = Vec::with_capacity(ids.len());
    let mut failed_count: i64 = 0;

    for raw_id in ids {
        let target: Option<(String, String, String, Option<i64>)> =
            sqlx::query_as(&state.db.format_query(
                "SELECT id, uid, role, admin_group_id FROM users WHERE id = ? OR uid = ?",
            ))
            .bind(&raw_id)
            .bind(&raw_id)
            .fetch_optional(&state.db.pool)
            .await?;

        let Some((target_id, target_uid, role, gid)) = target else {
            failed_count += 1;
            continue;
        };

        if claims.sub == target_id
            || role != "user"
            || crate::admin_permission::is_super_admin(&role, gid)
        {
            failed_count += 1;
            continue;
        }

        let cloud_assets = query_user_cloud_assets(&state, &target_id).await;
        if let Err(e) = delete_user_db_records(&state, &target_id).await {
            tracing::warn!(
                "批量删除用户 {} ({}) 数据库记录失败: {}",
                target_uid,
                target_id,
                e
            );
            failed_count += 1;
            continue;
        }

        let state_bg = Arc::clone(&state);
        tokio::spawn(async move {
            purge_user_cloud_objects(state_bg, target_uid, cloud_assets).await;
        });

        succeeded_ids.push(target_id);
    }

    Ok(Json(BatchUserOperationResponse {
        succeeded_ids,
        failed_count,
    }))
}
pub async fn recharge_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(request): Json<RechargeRequest>,
) -> AppResult<Json<RechargeOutcome>> {
    if request.amount.is_nan() || request.amount.is_infinite() {
        return Err(AppError::BadRequest("无效的金额数值".to_string()));
    }
    let request_amount = crate::money::round_money(request.amount);

    crate::api::auth::check_admin_sensitive_guard(&state, &claims.sub, &headers, None)
        .await?;

    let operator_name = claims.username.clone();
    let mut tx = state.db.pool.begin().await?;

    let user: User = sqlx::query_as(&state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ? OR u.uid = ? FOR UPDATE OF u"
    ))
    .bind(&id)
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if crate::admin_permission::is_super_admin(&user.role, user.admin_group_id)
        && !ctx.is_super_admin
    {
        return Err(AppError::Forbidden(
            "仅超级管理员可调整超级管理员账户资金".to_string(),
        ));
    }
    crate::admin_permission::require_edit(
        &ctx,
        crate::admin_permission::users_write_perm(&user.role),
    )?;

    let remark = request
        .remark
        .unwrap_or_else(|| "Administrator Adjustment".to_string());
    let is_gift = request.wallet_type == "gift";
    let is_credit = request.wallet_type == "credit";

    if is_credit {
        // 信控额度操作
        let new_credit = crate::money::round_money(user.credit_limit + request_amount);
        if new_credit < 0.0 {
            return Err(AppError::BadRequest("信控额度不能为负数".to_string()));
        }
        sqlx::query(&state.db.format_query(
            "UPDATE users SET credit_limit = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(new_credit)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    } else if is_gift {
        // 赠送钱包操作：行锁内原子相对更新，避免与并发扣费覆盖丢账
        sqlx::query(&state.db.format_query(
            "UPDATE users SET gift_balance = ROUND((gift_balance + ?)::numeric, 6)::double precision, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(request_amount)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    } else {
        // 系统钱包操作：行锁内原子相对更新，避免与并发扣费覆盖丢账
        sqlx::query(&state.db.format_query(
            "UPDATE users SET balance = ROUND((balance + ?)::numeric, 6)::double precision, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(request_amount)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    }

    let recharge_type = "manual";
    let wallet_type = if is_credit {
        "credit"
    } else if is_gift {
        "gift"
    } else {
        "system"
    };
    let order_no = if is_gift {
        crate::api::plugins::finance::generate_gift_order_no()
    } else {
        crate::api::plugins::finance::generate_system_order_no()
    };
    let recharge_id: i64 = sqlx::query_scalar::<_, i64>(&state.db.format_query("INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type, order_no) VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id"))
        .bind(&user.id)
        .bind(request_amount)
        .bind(recharge_type)
        .bind(&remark)
        .bind(&operator_name)
        .bind(wallet_type)
        .bind(&order_no)
        .fetch_one(&mut *tx)
        .await?;

    let is_system = !is_gift && !is_credit;
    let mut commission_applied = 0.0;
    let commission_capped = false;
    let mut commission_from_wallet = 0.0;
    let mut commission_from_system = 0.0;
    if is_system && request_amount > 0.0 && request.apply_commission.unwrap_or(true) {
        match crate::services::affiliate::award_recharge_commission(
            &state.db,
            &mut tx,
            &user.id,
            recharge_id,
            request_amount,
        )
        .await
        {
            Ok(credited) => commission_applied = credited,
            Err(e) => {
                tracing::warn!(
                    "Failed to award commission for recharge {}: {}",
                    recharge_id,
                    e
                );
            }
        }
    }
    if is_system && request_amount < 0.0 {
        crate::services::affiliate::note_system_spend(
            &state.db,
            &mut tx,
            &user.id,
            -request_amount,
        )
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    }
    if is_system && request_amount < 0.0 && request.apply_commission.unwrap_or(false) {
        let system_order_no = crate::api::plugins::finance::generate_system_order_no();
        match crate::services::affiliate::clawback_admin_commission(
            &state.db,
            &mut tx,
            &user.id,
            recharge_id,
            -request_amount,
            &operator_name,
            &user.username,
            &system_order_no,
        )
        .await
        {
            Ok(cut) => {
                commission_from_wallet = cut.from_commission;
                commission_from_system = cut.from_system;
                commission_applied =
                    crate::money::round_money(-(cut.from_commission + cut.from_system));
            }
            Err(e) => {
                tracing::warn!(
                    "Failed to claw back commission for recharge {}: {}",
                    recharge_id,
                    e
                );
            }
        }
    }

    tx.commit().await?;

    // 扣减可能触发提醒；充值回升需清除本轮标记
    crate::services::notification::spawn_low_balance_check(Arc::clone(&state), user.id.clone());

    let updated_user: User = sqlx::query_as(&state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?"
    ))
    .bind(&user.id)
    .fetch_one(&state.db.pool)
    .await?;

    Ok(Json(RechargeOutcome {
        user: updated_user,
        commission_applied,
        commission_capped,
        commission_from_wallet,
        commission_from_system,
    }))
}

#[derive(Debug, Serialize)]
pub struct RechargeOutcome {
    #[serde(flatten)]
    pub user: User,
    pub commission_applied: f64,
    pub commission_capped: bool,
    /// 本次从上级佣金钱包扣回的正数。
    pub commission_from_wallet: f64,
    /// 本次从上级系统钱包扣回的正数。
    pub commission_from_system: f64,
}

#[derive(Debug, Deserialize)]
pub struct CommissionPreviewQuery {
    pub amount: f64,
}

#[derive(Debug, Serialize)]
pub struct CommissionPreviewResponse {
    pub eligible: bool,
    pub direction: String,
    pub inviter_username: String,
    pub inviter_uid: String,
    pub ratio: f64,
    pub basis: String,
    pub suggested: f64,
    pub inviter_commission_balance: f64,
    pub inviter_system_balance: f64,
    pub from_commission: f64,
    pub from_system: f64,
    pub actual: f64,
    pub default_apply: bool,
}

pub async fn preview_commission_adjust(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<CommissionPreviewQuery>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
) -> AppResult<Json<CommissionPreviewResponse>> {
    if query.amount.is_nan() || query.amount.is_infinite() {
        return Err(AppError::BadRequest("无效的金额数值".to_string()));
    }
    let user: User = sqlx::query_as(&state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ? OR u.uid = ?",
    ))
    .bind(&id)
    .bind(&id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if crate::admin_permission::is_super_admin(&user.role, user.admin_group_id)
        && !ctx.is_super_admin
    {
        return Err(AppError::Forbidden(
            "仅超级管理员可调整超级管理员账户资金".to_string(),
        ));
    }
    crate::admin_permission::require_edit(
        &ctx,
        crate::admin_permission::users_write_perm(&user.role),
    )?;

    let row: Option<(String, String, f64, f64, f64, String, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT inv.username, inv.uid, inv.commission_balance, inv.balance, ul.commission_ratio, COALESCE(NULLIF(ul.commission_basis, ''), 'consumption'), COALESCE(ul.marketing_enabled, 0)::bigint \
         FROM users u \
         JOIN users inv ON (inv.id = u.referred_by OR inv.uid = u.referred_by) \
         JOIN user_levels ul ON ul.group_key = inv.user_group \
         WHERE u.id = ? \
         ORDER BY CASE WHEN inv.id = u.referred_by THEN 0 ELSE 1 END \
         LIMIT 1",
    ))
    .bind(&user.id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((username, uid, commission_balance, system_balance, ratio, basis, marketing_enabled)) =
        row
    else {
        return Ok(Json(CommissionPreviewResponse {
            eligible: false,
            direction: "none".to_string(),
            inviter_username: String::new(),
            inviter_uid: String::new(),
            ratio: 0.0,
            basis: "consumption".to_string(),
            suggested: 0.0,
            inviter_commission_balance: 0.0,
            inviter_system_balance: 0.0,
            from_commission: 0.0,
            from_system: 0.0,
            actual: 0.0,
            default_apply: false,
        }));
    };
    if query.amount < 0.0 {
        let recorded = crate::services::affiliate::quote_recorded_clawback(
            &state.db,
            &user.id,
            -query.amount,
            &basis,
        )
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
        return Ok(Json(CommissionPreviewResponse {
            eligible: recorded.eligible,
            direction: if recorded.eligible {
                "clawback".to_string()
            } else {
                "none".to_string()
            },
            inviter_username: recorded.inviter_names,
            inviter_uid: uid,
            ratio,
            basis: crate::services::affiliate::normalize_commission_basis(&basis).to_string(),
            suggested: recorded.suggested,
            inviter_commission_balance: recorded.commission_balance,
            inviter_system_balance: recorded.system_balance,
            from_commission: recorded.from_commission,
            from_system: recorded.from_system,
            actual: recorded.actual,
            default_apply: recorded.default_apply,
        }));
    }
    let mut quote =
        crate::services::affiliate::quote_adjust(query.amount, ratio, &basis, commission_balance);
    if marketing_enabled != 1 {
        quote.eligible = false;
        quote.direction = "none";
        quote.suggested = 0.0;
        quote.actual = 0.0;
        quote.from_commission = 0.0;
        quote.from_system = 0.0;
        quote.default_apply = false;
    }
    Ok(Json(CommissionPreviewResponse {
        eligible: quote.eligible,
        direction: quote.direction.to_string(),
        inviter_username: username,
        inviter_uid: uid,
        ratio,
        basis: crate::services::affiliate::normalize_commission_basis(&basis).to_string(),
        suggested: quote.suggested,
        inviter_commission_balance: crate::money::round_money(commission_balance),
        inviter_system_balance: crate::money::round_money(system_balance),
        from_commission: quote.from_commission,
        from_system: quote.from_system,
        actual: quote.actual,
        default_apply: quote.default_apply,
    }))
}

#[derive(Debug, Deserialize)]
pub struct CommissionLedgerQuery {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CommissionLedgerItem {
    pub id: String,
    pub created_at: String,
    pub amount: f64,
    pub ratio: f64,
    pub source: String,
    pub source_label: String,
    pub from_username: String,
    pub from_uid: String,
}

#[derive(Debug, Serialize)]
pub struct CommissionLedgerResponse {
    pub commission_balance: f64,
    pub period_earned: f64,
    pub period_clawback: f64,
    pub period_transfer: f64,
    pub data: Vec<CommissionLedgerItem>,
}

fn commission_ledger_label(source_key: &str, amount: f64) -> (&'static str, &'static str) {
    if source_key.starts_with("adjustclaw:") || source_key.starts_with("claw:adjust:") {
        ("adjust", "余额调减扣回")
    } else if source_key.starts_with("claw:") {
        ("refund", "退款回冲")
    } else if source_key.starts_with("daycons:") || source_key.starts_with("log:") {
        ("consumption", "消费返佣")
    } else if source_key.starts_with("arkrefund:")
        || (amount < 0.0 && source_key.starts_with("ark:"))
    {
        ("refund", "退款回冲")
    } else if source_key.starts_with("ark:") {
        ("video", "视频返佣")
    } else if source_key.starts_with("recharge:") {
        ("recharge", "充值返佣")
    } else if amount < 0.0 {
        ("refund", "回冲")
    } else {
        ("other", "其他")
    }
}

fn append_ledger_range(
    sql: &mut String,
    binds: &mut Vec<String>,
    field: &str,
    start: Option<&str>,
    end: Option<&str>,
    tz: chrono_tz::Tz,
) {
    if let Some(start) = start.filter(|s| !s.trim().is_empty()) {
        crate::api::date_helper::push_timestamptz_bound(sql, binds, field, start, false, tz);
    }
    if let Some(end) = end.filter(|s| !s.trim().is_empty()) {
        crate::api::date_helper::push_timestamptz_bound(sql, binds, field, end, true, tz);
    }
}

/// 管理端钱包明细：佣金入账、回冲，以及划转到系统钱包的流出。
pub async fn list_user_commission_ledger(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<CommissionLedgerQuery>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
) -> AppResult<Json<CommissionLedgerResponse>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(&ctx, "users.list|users.admins|finance.recharges") {
        return Err(AppError::Forbidden("当前管理员组无用户佣金明细查看权限".to_string()));
    }
    let user_id: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM users WHERE id = ? OR uid = ? LIMIT 1"),
    )
    .bind(&id)
    .bind(&id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    let commission_balance: f64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT commission_balance FROM users WHERE id = ?"),
    )
    .bind(&user_id)
    .fetch_one(&state.db.pool)
    .await?;

    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let tz = crate::time_system::parse_timedisplay(&site_tz);
    let start = query.start_date.as_deref();
    let end = query.end_date.as_deref();

    let mut comm_where = " WHERE c.user_id = ?".to_string();
    let mut comm_binds = vec![user_id.clone()];
    append_ledger_range(
        &mut comm_where,
        &mut comm_binds,
        "c.created_at",
        start,
        end,
        tz,
    );

    let sum_sql = state.db.format_query(&format!(
        "SELECT COALESCE(SUM(CASE WHEN c.amount > 0 THEN c.amount ELSE 0 END), 0)::float8, \
         COALESCE(SUM(CASE WHEN c.amount < 0 THEN -c.amount ELSE 0 END), 0)::float8 \
         FROM commissions c{comm_where}"
    ));
    let mut sum_q = sqlx::query_as::<_, (f64, f64)>(&sum_sql);
    for val in &comm_binds {
        sum_q = sum_q.bind(val);
    }
    let (period_earned, period_clawback) = sum_q.fetch_one(&state.db.pool).await?;

    #[derive(sqlx::FromRow)]
    struct CommissionRow {
        id: i64,
        amount: f64,
        ratio: f64,
        source_key: Option<String>,
        created_at: crate::time_system::DbTs,
        from_username: Option<String>,
        from_uid: Option<String>,
    }
    let list_sql = state.db.format_query(&format!(
        "SELECT c.id, c.amount, c.ratio, c.source_key, c.created_at, fu.username AS from_username, fu.uid AS from_uid \
         FROM commissions c \
         LEFT JOIN users fu ON fu.id = c.from_user_id \
         {comm_where} \
         ORDER BY c.created_at DESC, c.id DESC \
         LIMIT 500"
    ));
    let mut list_q = sqlx::query_as::<_, CommissionRow>(&list_sql);
    for val in &comm_binds {
        list_q = list_q.bind(val);
    }
    let commission_rows = list_q.fetch_all(&state.db.pool).await?;

    let mut xfer_where = " WHERE rr.user_id = ? AND rr.recharge_type = 'transfer'".to_string();
    let mut xfer_binds = vec![user_id.clone()];
    append_ledger_range(
        &mut xfer_where,
        &mut xfer_binds,
        "rr.created_at",
        start,
        end,
        tz,
    );
    let xfer_sum_sql = state.db.format_query(&format!(
        "SELECT COALESCE(SUM(rr.amount), 0)::float8 FROM recharge_records rr{xfer_where}"
    ));
    let mut xfer_sum_q = sqlx::query_scalar::<_, f64>(&xfer_sum_sql);
    for val in &xfer_binds {
        xfer_sum_q = xfer_sum_q.bind(val);
    }
    let period_transfer = xfer_sum_q.fetch_one(&state.db.pool).await?;

    #[derive(sqlx::FromRow)]
    struct TransferRow {
        id: i64,
        amount: f64,
        created_at: crate::time_system::DbTs,
    }
    let xfer_sql = state.db.format_query(&format!(
        "SELECT rr.id, rr.amount, rr.created_at FROM recharge_records rr{xfer_where} \
         ORDER BY rr.created_at DESC, rr.id DESC LIMIT 500"
    ));
    let mut xfer_q = sqlx::query_as::<_, TransferRow>(&xfer_sql);
    for val in &xfer_binds {
        xfer_q = xfer_q.bind(val);
    }
    let transfer_rows = xfer_q.fetch_all(&state.db.pool).await?;

    let money = crate::money::round_money;
    let mut data: Vec<CommissionLedgerItem> = commission_rows
        .into_iter()
        .map(|row| {
            let key = row.source_key.unwrap_or_default();
            let (source, source_label) = commission_ledger_label(&key, row.amount);
            CommissionLedgerItem {
                id: format!("c:{}", row.id),
                created_at: row.created_at.into_string(),
                amount: money(row.amount),
                ratio: row.ratio,
                source: source.to_string(),
                source_label: source_label.to_string(),
                from_username: row.from_username.unwrap_or_default(),
                from_uid: row.from_uid.unwrap_or_default(),
            }
        })
        .collect();
    data.extend(transfer_rows.into_iter().map(|row| CommissionLedgerItem {
        id: format!("t:{}", row.id),
        created_at: row.created_at.into_string(),
        amount: money(-row.amount),
        ratio: 0.0,
        source: "transfer".to_string(),
        source_label: "划转到系统钱包".to_string(),
        from_username: String::new(),
        from_uid: String::new(),
    }));
    data.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    data.truncate(500);

    Ok(Json(CommissionLedgerResponse {
        commission_balance: money(commission_balance),
        period_earned: money(period_earned),
        period_clawback: money(period_clawback),
        period_transfer: money(period_transfer),
        data,
    }))
}

pub async fn impersonate_user(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Path(id): Path<String>,
) -> AppResult<Json<LoginResponse>> {
    // 防御纵深：路由层已有 auth + admin_middleware，handler 再强制校验管理员身份
    if claims.role != "admin" {
        return Err(AppError::Forbidden("Admin access required".to_string()));
    }
    crate::admin_permission::require_edit(&ctx, "users.list")?;

    let mut user: User = sqlx::query_as(&state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ? OR u.uid = ?"
    ))
    .bind(&id)
    .bind(&id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if user.role != "user" {
        return Err(AppError::Forbidden(
            "Only normal users can be impersonated".to_string(),
        ));
    }

    tracing::warn!(
        "[Impersonate] admin={} ({}) impersonating user={} ({}) active={}",
        claims.username,
        claims.sub,
        user.username,
        user.id,
        user.is_active
    );

    crate::api::auth::sanitize_user_for_client(&mut user);
    let token = auth::create_impersonate_token_with_entry(
        &user.id,
        &user.username,
        &user.role,
        &claims.sub,
        claims.admin_entry_hash.as_deref(),
        &state.config.jwt_secret,
    )?;

    Ok(Json(LoginResponse { token, user, admin_path: None }))
}

/// 管理后台：一键重置指定用户的两步验证（2FA / TOTP），用于用户丢失手机且遗失恢复码时的客服兜底
pub async fn reset_user_totp(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    if claims.role != "admin" {
        return Err(AppError::Forbidden("Admin access required".to_string()));
    }

    let user: User = sqlx::query_as(&state.db.format_query(
        "SELECT u.*, ul.name as level_name FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ? OR u.uid = ?",
    ))
    .bind(&id)
    .bind(&id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if crate::admin_permission::is_super_admin(&user.role, user.admin_group_id)
        && !ctx.is_super_admin
    {
        return Err(AppError::Forbidden(
            "仅超级管理员可重置超级管理员的两步验证".to_string(),
        ));
    }
    crate::admin_permission::require_edit(
        &ctx,
        crate::admin_permission::users_write_perm(&user.role),
    )?;
    if user.role == "admin" && !ctx.is_super_admin {
        crate::admin_permission::assert_can_assign_admin_group(
            &state,
            &ctx,
            user.admin_group_id,
            &user.role,
        )
        .await?;
    }

    sqlx::query(&state.db.format_query(
        "UPDATE users SET totp_enabled = 0, totp_secret = NULL, totp_backup_codes = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(&user.id)
    .execute(&state.db.pool)
    .await?;

    crate::auth::totp::remove_pending_totp_setup(&user.id);
    crate::auth::totp::revoke_totp_sudo_session(&user.id);

    tracing::warn!(
        "[AdminResetTotp] admin={} ({}) reset 2FA for user={} (UID: {})",
        claims.username,
        claims.sub,
        user.username,
        user.uid
    );

    Ok(Json(serde_json::json!({ "success": true })))
}

/// 账号激活/禁用实际翻转时，与 `users.is_active` 更新写在同一事务。状态未变直接返回。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_user_status_log_tx(
    db: &crate::db::Database,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    old_status: i64,
    new_status: i64,
    operator: &str,
    operator_id: &str,
    source: &str,
    remark: &str,
) -> Result<(), sqlx::Error> {
    let old_status = i64::from(old_status != 0);
    let new_status = i64::from(new_status != 0);
    if old_status == new_status {
        return Ok(());
    }
    sqlx::query(&db.format_query(
        "INSERT INTO user_status_logs (user_id, old_status, new_status, operator, operator_id, source, remark) VALUES (?, ?, ?, ?, ?, ?, ?)",
    ))
    .bind(user_id)
    .bind(old_status)
    .bind(new_status)
    .bind(operator)
    .bind(operator_id)
    .bind(source)
    .bind(remark)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// 在事务内写入一条用户等级变更历史日志（自动解析新旧等级名称）
#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_user_level_log_tx(
    db: &crate::db::Database,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    old_level: &str,
    new_level: &str,
    operator: &str,
    operator_id: &str,
    source: &str,
    remark: &str,
) -> Result<(), sqlx::Error> {
    let old_level_name: String = if old_level.is_empty() {
        String::new()
    } else {
        sqlx::query_scalar(
            &db.format_query("SELECT COALESCE(name, ?) FROM user_levels WHERE group_key = ?"),
        )
        .bind(old_level)
        .bind(old_level)
        .fetch_optional(&mut **tx)
        .await?
        .flatten()
        .unwrap_or_else(|| old_level.to_string())
    };
    let new_level_name: String = if new_level.is_empty() {
        String::new()
    } else if new_level == old_level {
        old_level_name.clone()
    } else {
        sqlx::query_scalar(
            &db.format_query("SELECT COALESCE(name, ?) FROM user_levels WHERE group_key = ?"),
        )
        .bind(new_level)
        .bind(new_level)
        .fetch_optional(&mut **tx)
        .await?
        .flatten()
        .unwrap_or_else(|| new_level.to_string())
    };

    sqlx::query(&db.format_query(
        "INSERT INTO user_level_logs (user_id, old_level, old_level_name, new_level, new_level_name, operator, operator_id, source, remark) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    ))
    .bind(user_id)
    .bind(old_level)
    .bind(&old_level_name)
    .bind(new_level)
    .bind(&new_level_name)
    .bind(operator)
    .bind(operator_id)
    .bind(source)
    .bind(remark)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// 查询用户等级变更历史（管理端可包含操作人，用户端脱敏）
pub(crate) async fn query_user_level_logs(
    db: &crate::db::Database,
    user_id: &str,
    include_operator: bool,
) -> AppResult<Vec<serde_json::Value>> {
    let logs = sqlx::query(
        &db.format_query(
            "SELECT id, old_level, old_level_name, new_level, new_level_name, operator, source, remark, created_at \
             FROM user_level_logs WHERE user_id = ? ORDER BY created_at DESC LIMIT 100",
        ),
    )
    .bind(user_id)
    .fetch_all(&db.pool)
    .await?;

    use sqlx::Row;
    Ok(logs
        .iter()
        .map(|row| {
            let mut obj = serde_json::json!({
                "id": row.get::<i64, _>("id"),
                "old_level": row.get::<String, _>("old_level"),
                "old_level_name": row.get::<String, _>("old_level_name"),
                "new_level": row.get::<String, _>("new_level"),
                "new_level_name": row.get::<String, _>("new_level_name"),
                "source": row.get::<String, _>("source"),
                "remark": row.get::<String, _>("remark"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at").to_rfc3339(),
            });
            if include_operator {
                obj["operator"] = serde_json::json!(row.get::<String, _>("operator"));
            }
            obj
        })
        .collect())
}

async fn resolve_admin_log_target_user(
    state: &Arc<AppState>,
    claims: &crate::auth::Claims,
    id: &str,
) -> AppResult<String> {
    crate::admin_permission::require_admin_view(state, claims, "users.list", "无用户查看权限")
        .await?;
    let real_user_id: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM users WHERE id = ? OR uid = ? LIMIT 1"),
    )
    .bind(id)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    Ok(real_user_id.unwrap_or_else(|| id.to_string()))
}

/// 管理员查询指定用户的等级变更历史
pub async fn get_user_level_logs(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let target_id = resolve_admin_log_target_user(&state, &claims, &id).await?;
    let data = query_user_level_logs(&state.db, &target_id, true).await?;

    Ok(Json(
        serde_json::json!({ "data": data, "total": data.len() }),
    ))
}

/// 管理员查询指定用户的用户类型变更历史
pub async fn get_user_type_logs(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let target_id = resolve_admin_log_target_user(&state, &claims, &id).await?;

    let logs = sqlx::query(
        &state.db.format_query(
            "SELECT id, old_type, new_type, operator, source, remark, created_at FROM user_type_logs WHERE user_id = ? ORDER BY created_at DESC LIMIT 100",
        ),
    )
    .bind(&target_id)
    .fetch_all(&state.db.pool)
    .await?;

    use sqlx::Row;
    let data: Vec<serde_json::Value> = logs
        .iter()
        .map(|row| {
            let old_type = row.get::<String, _>("old_type");
            let new_type = row.get::<String, _>("new_type");
            serde_json::json!({
                "id": row.get::<i64, _>("id"),
                "old_type": old_type,
                "old_type_name": crate::models::user::user_type_label(&old_type),
                "new_type": new_type,
                "new_type_name": crate::models::user::user_type_label(&new_type),
                "operator": row.get::<String, _>("operator"),
                "source": row.get::<String, _>("source"),
                "remark": row.get::<String, _>("remark"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at").to_rfc3339(),
            })
        })
        .collect();

    Ok(Json(
        serde_json::json!({ "data": data, "total": data.len() }),
    ))
}

/// 管理员查询指定用户的账号激活/禁用变更历史
pub async fn get_user_status_logs(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let target_id = resolve_admin_log_target_user(&state, &claims, &id).await?;

    let logs = sqlx::query(
        &state.db.format_query(
            "SELECT id, old_status, new_status, operator, source, remark, created_at FROM user_status_logs WHERE user_id = ? ORDER BY created_at DESC LIMIT 100",
        ),
    )
    .bind(&target_id)
    .fetch_all(&state.db.pool)
    .await?;

    use sqlx::Row;
    let data: Vec<serde_json::Value> = logs
        .iter()
        .map(|row| {
            serde_json::json!({
                "id": row.get::<i64, _>("id"),
                "old_status": row.get::<i64, _>("old_status"),
                "new_status": row.get::<i64, _>("new_status"),
                "operator": row.get::<String, _>("operator"),
                "source": row.get::<String, _>("source"),
                "remark": row.get::<String, _>("remark"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at").to_rfc3339(),
            })
        })
        .collect();

    Ok(Json(
        serde_json::json!({ "data": data, "total": data.len() }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct ConsumptionStatsBatchRequest {
    pub user_ids: Vec<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Serialize, Default, Clone)]
pub struct ConsumptionStatsBatchItem {
    pub system_cost: f64,
    pub gift_cost: f64,
    pub cash_credit_delta: f64,
}

#[derive(Debug, sqlx::FromRow)]
struct ConsumptionStatsBatchRawRow {
    user_id: String,
    system_cost: f64,
    gift_cost: f64,
}

#[derive(Debug, sqlx::FromRow)]
struct CashCreditDeltaRow {
    user_id: String,
    delta: f64,
}

/// 批量查询用户消费合计（系统钱包 / 赠送钱包）。
/// 历史天走 usage_daily_stats，今日及碎片段走 logs，与财务/明细口径一致。
pub async fn query_consumption_stats_batch(
    state: &AppState,
    user_ids: &[String],
    start_date: Option<&str>,
    end_date: Option<&str>,
) -> AppResult<HashMap<String, ConsumptionStatsBatchItem>> {
    if user_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let plan =
        crate::api::date_helper::plan_daily_stats_slices(&state.db, start_date, end_date).await;
    let (tz, slices) = (plan.tz, plan.slices);
    let realtime_slices = slices.realtime_slices();

    let mut result: HashMap<String, ConsumptionStatsBatchItem> = HashMap::new();
    let merge_row = |map: &mut HashMap<String, ConsumptionStatsBatchItem>,
                     row: ConsumptionStatsBatchRawRow| {
        let entry = map.entry(row.user_id).or_default();
        entry.system_cost += row.system_cost;
        entry.gift_cost += row.gift_cost;
    };

    if slices.has_history_days {
        let sql = format!(
            "SELECT user_id, \
                COALESCE(SUM(GREATEST(total_cost - total_pre_deduct_gift - COALESCE(total_pre_deduct_voucher, 0.0), 0.0)), 0.0) as system_cost, \
                COALESCE(SUM(total_pre_deduct_gift), 0.0) as gift_cost \
             FROM usage_daily_stats \
             WHERE user_id = ANY(?) AND {} \
             GROUP BY user_id",
            slices.history_cond("stat_date")
        );
        let formatted_sql = state.db.format_query(&sql);
        let rows = sqlx::query_as::<_, ConsumptionStatsBatchRawRow>(&formatted_sql)
            .bind(user_ids)
            .bind(slices.hist_start_date)
            .bind(slices.hist_end_date)
            .fetch_all(&state.db.pool)
            .await?;
        for row in rows {
            merge_row(&mut result, row);
        }
    }

    for r_slice in realtime_slices {
        let sql = format!(
            "SELECT user_id, \
                COALESCE(SUM(GREATEST(cost - pre_deduct_gift - COALESCE(pre_deduct_voucher, 0.0) - COALESCE(coupon_deduct, 0.0), 0.0)), 0.0) as system_cost, \
                COALESCE(SUM(pre_deduct_gift), 0.0) as gift_cost \
             FROM logs \
             WHERE user_id = ANY(?) AND COALESCE(team_id, 0) = 0 AND is_completed = 1 AND {} \
             GROUP BY user_id",
            r_slice.sql_cond("created_at")
        );
        let formatted_sql = state.db.format_query(&sql);
        let rows = sqlx::query_as::<_, ConsumptionStatsBatchRawRow>(&formatted_sql)
            .bind(user_ids)
            .bind(&r_slice.start)
            .bind(&r_slice.end)
            .fetch_all(&state.db.pool)
            .await?;
        for row in rows {
            merge_row(&mut result, row);
        }
    }

    if start_date.is_some() || end_date.is_some() {
        let mut rech_sql = String::from(
            "SELECT r.user_id, COALESCE(SUM(r.amount), 0.0) AS delta \
             FROM recharge_records r \
             INNER JOIN users u ON u.id = r.user_id \
             WHERE r.user_id = ANY(?) \
               AND COALESCE(u.balance, 0.0) + COALESCE(u.credit_limit, 0.0) < -0.0000005 \
               AND COALESCE(r.wallet_type, 'system') IN ('system', 'credit')",
        );
        let mut rech_binds = Vec::new();
        if let Some(s) = start_date.map(str::trim).filter(|s| !s.is_empty()) {
            crate::api::date_helper::push_timestamptz_bound(
                &mut rech_sql,
                &mut rech_binds,
                "r.created_at",
                s,
                false,
                tz,
            );
        }
        if let Some(e) = end_date.map(str::trim).filter(|s| !s.is_empty()) {
            crate::api::date_helper::push_timestamptz_bound(
                &mut rech_sql,
                &mut rech_binds,
                "r.created_at",
                e,
                true,
                tz,
            );
        }
        rech_sql.push_str(" GROUP BY r.user_id");
        let formatted_sql = state.db.format_query(&rech_sql);
        let mut query = sqlx::query_as::<_, CashCreditDeltaRow>(&formatted_sql).bind(user_ids);
        for bind in rech_binds {
            query = query.bind(bind);
        }
        let rows = query.fetch_all(&state.db.pool).await?;
        for row in rows {
            result.entry(row.user_id).or_default().cash_credit_delta += row.delta;
        }
    }

    Ok(result)
}

/// 管理后台：批量查询用户消费合计。
pub async fn get_consumption_stats_batch(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(req): Json<ConsumptionStatsBatchRequest>,
) -> AppResult<Json<HashMap<String, ConsumptionStatsBatchItem>>> {
    if !crate::admin_permission::can_view(&ctx, "users.list|users.admins|logs.api|finance.recharges")
    {
        return Err(AppError::Forbidden("当前管理员组无消费统计查看权限".to_string()));
    }
    let result = query_consumption_stats_batch(
        &state,
        &req.user_ids,
        req.start_date.as_deref(),
        req.end_date.as_deref(),
    )
    .await?;
    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
pub struct ContactBindQuery {
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Deserialize)]
pub struct PutContactBindRequest {
    pub kind: String,
    pub value: String,
    pub max_accounts: i64,
}

#[derive(Debug, Serialize)]
pub struct ContactBindResponse {
    pub kind: String,
    pub value: String,
    pub bound_count: i64,
    pub limit: i64,
    pub default_limit: i64,
    pub is_override: bool,
}

fn normalize_admin_contact(kind: &str, value: &str) -> AppResult<String> {
    let value = crate::auth::contact::canonical_contact_value(kind, value);
    if value.is_empty() {
        return Err(AppError::BadRequest("联系方式不能为空".to_string()));
    }
    if kind == "email" && !crate::auth::contact::is_real_email(&value) {
        return Err(AppError::BadRequest("占位邮箱不能设置绑定上限".to_string()));
    }
    Ok(value)
}

async fn load_contact_bind(
    state: &Arc<AppState>,
    kind: &str,
    value: &str,
) -> AppResult<ContactBindResponse> {
    let kind = crate::auth::contact::parse_contact_kind(kind)?;
    let value = normalize_admin_contact(kind, value)?;
    let settings = crate::api::settings::load_all_settings(state).await?;
    let default_limit = crate::auth::contact::normalize_limit(match kind {
        "email" => settings.registration.max_accounts_per_email,
        "wechat" => settings.registration.max_accounts_per_wechat,
        _ => settings.registration.max_accounts_per_mobile,
    });
    let occ = match kind {
        "email" => crate::auth::contact::email_occupancy(state, &value, None, default_limit).await?,
        "wechat" => {
            crate::auth::contact::wechat_occupancy(state, &value, None, default_limit).await?
        }
        _ => crate::auth::contact::mobile_occupancy(state, &value, None, default_limit).await?,
    };
    let is_override = crate::auth::contact::fetch_override_limit(state, kind, &value)
        .await?
        .is_some();
    Ok(ContactBindResponse {
        kind: kind.to_string(),
        value,
        bound_count: occ.bound_count,
        limit: occ.limit,
        default_limit,
        is_override,
    })
}

pub async fn get_contact_bind(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    axum::extract::Query(query): axum::extract::Query<ContactBindQuery>,
) -> AppResult<Json<ContactBindResponse>> {
    if !crate::admin_permission::can_view(&ctx, "users.list|users.admins") {
        return Err(AppError::Forbidden("当前管理员组无联系方式绑定查看权限".to_string()));
    }
    Ok(Json(
        load_contact_bind(&state, &query.kind, &query.value).await?,
    ))
}

pub async fn put_contact_bind(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(request): Json<PutContactBindRequest>,
) -> AppResult<Json<ContactBindResponse>> {
    crate::admin_permission::require_edit(&ctx, crate::admin_permission::users_write_perm("user"))?;
    let kind = crate::auth::contact::parse_contact_kind(&request.kind)?;
    let value = normalize_admin_contact(kind, &request.value)?;
    let snapshot = load_contact_bind(&state, kind, &value).await?;
    if request.max_accounts < snapshot.bound_count {
        return Err(AppError::BadRequest(format!(
            "该联系方式已绑定 {} 个账号，上限不能低于当前绑定数",
            snapshot.bound_count
        )));
    }
    crate::auth::contact::upsert_override_limit(&state, kind, &value, request.max_accounts).await?;
    Ok(Json(load_contact_bind(&state, kind, &value).await?))
}

pub async fn delete_contact_bind(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    axum::extract::Query(query): axum::extract::Query<ContactBindQuery>,
) -> AppResult<Json<ContactBindResponse>> {
    crate::admin_permission::require_edit(&ctx, crate::admin_permission::users_write_perm("user"))?;
    let kind = crate::auth::contact::parse_contact_kind(&query.kind)?;
    let value = normalize_admin_contact(kind, &query.value)?;
    crate::auth::contact::delete_override_limit(&state, kind, &value).await?;
    Ok(Json(load_contact_bind(&state, kind, &value).await?))
}

#[derive(Debug, Deserialize)]
pub struct IpbotHealthQuery {
    pub ip: String,
    #[serde(default)]
    pub refresh: bool,
}

#[derive(Debug, Deserialize)]
pub struct IpbotBatchRequest {
    #[serde(default)]
    pub ips: Vec<String>,
}

pub async fn get_ipbot_health(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Query(query): Query<IpbotHealthQuery>,
) -> AppResult<Json<crate::services::ipbot::IpbotHealthInfo>> {
    if !crate::admin_permission::can_view(&ctx, "users.list|users.admins|logs.api") {
        return Err(AppError::Forbidden("当前管理员组无 IP 归属查看权限".to_string()));
    }
    let trimmed = query.ip.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("IP 不能为空".to_string()));
    }
    let info =
        crate::services::ipbot::lookup_single(&state.http_client, trimmed, query.refresh).await;
    if let Some(region) = crate::services::ipbot::persistable_region_from_info(&info) {
        crate::services::ipbot::spawn_backfill_ip_regions(
            state.db.clone(),
            vec![(trimmed.to_string(), region)],
        );
    }
    Ok(Json(info))
}

pub async fn get_ipbot_health_batch(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(req): Json<IpbotBatchRequest>,
) -> AppResult<Json<HashMap<String, crate::services::ipbot::IpbotHealthInfo>>> {
    if !crate::admin_permission::can_view(&ctx, "users.list|users.admins|logs.api") {
        return Err(AppError::Forbidden("当前管理员组无 IP 归属查看权限".to_string()));
    }
    if req.ips.is_empty() {
        return Ok(Json(HashMap::new()));
    }
    let map = crate::services::ipbot::lookup_batch(&state.http_client, &req.ips).await;
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (key, info) in &map {
        if let Some(region) = crate::services::ipbot::persistable_region_from_info(info) {
            pairs.push((info.ip.clone(), region.clone()));
            if !key.eq_ignore_ascii_case(&info.ip) {
                pairs.push((key.clone(), region));
            }
        }
    }
    crate::services::ipbot::spawn_backfill_ip_regions(state.db.clone(), pairs);
    Ok(Json(map))
}

#[cfg(test)]
mod tests {
    use super::{
        collect_kyc_list_statuses, commission_ledger_label, normalize_batch_user_ids,
        oauth_avatar_url, sniff_image,
    };

    #[test]
    fn normalize_batch_user_ids_trims_and_deduplicates() {
        let ids = normalize_batch_user_ids(vec![
            " u1 ".into(),
            "".into(),
            "u2".into(),
            "u1".into(),
            "   ".into(),
            "u3".into(),
        ]);
        assert_eq!(ids, vec!["u1", "u2", "u3"]);
    }

    #[test]
    fn oauth_avatar_url_upsizes_google_only() {
        assert_eq!(
            oauth_avatar_url("https://lh3.googleusercontent.com/a/ABC=s96-c"),
            "https://lh3.googleusercontent.com/a/ABC=s256-c"
        );
        let wx = "https://thirdwx.qlogo.cn/mmopen/vi_32/xyz/132";
        assert_eq!(oauth_avatar_url(wx), wx);
        let other = "https://example.com/a=sbig-c";
        assert_eq!(oauth_avatar_url(other), other);
    }

    #[test]
    fn sniff_image_detects_common_formats() {
        assert_eq!(
            sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(("image/jpeg", "jpg"))
        );
        assert_eq!(
            sniff_image(b"\x89PNG\r\n\x1a\n"),
            Some(("image/png", "png"))
        );
        assert_eq!(
            sniff_image(b"RIFF\0\0\0\0WEBPVP8 "),
            Some(("image/webp", "webp"))
        );
        assert_eq!(sniff_image(b"<html>"), None);
    }

    #[test]
    fn commission_ledger_label_splits_adjust_and_sources() {
        assert_eq!(commission_ledger_label("adjustclaw:9", -5.0).0, "adjust");
        assert_eq!(commission_ledger_label("log:3", 1.2).0, "consumption");
        assert_eq!(
            commission_ledger_label("daycons:inv:u1:2026-10-05", 1.2).0,
            "consumption"
        );
        assert_eq!(
            commission_ledger_label("daycons:u1:2026-10-03", -1.0).0,
            "consumption"
        );
        assert_eq!(commission_ledger_label("recharge:4", 2.0).0, "recharge");
        assert_eq!(commission_ledger_label("ark:8", 1.0).0, "video");
        assert_eq!(commission_ledger_label("arkrefund:8", -1.0).0, "refund");
    }

    #[test]
    fn collect_kyc_list_statuses_keeps_pending_review() {
        let map = collect_kyc_list_statuses([
            ("u1".into(), "personal".into(), "pending".into()),
            ("u1".into(), "enterprise".into(), "approved".into()),
            ("u2".into(), "personal".into(), "none".into()),
            ("u3".into(), "other".into(), "pending".into()),
            ("u4".into(), "personal".into(), "rejected".into()),
        ]);
        assert_eq!(
            map.get("u1"),
            Some(&(Some("pending".into()), Some("approved".into())))
        );
        assert!(!map.contains_key("u2"));
        assert!(!map.contains_key("u3"));
        assert_eq!(map.get("u4"), Some(&(Some("rejected".into()), None)));
    }
}
