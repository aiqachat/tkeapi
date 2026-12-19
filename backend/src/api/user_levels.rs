/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::AppResult;
use crate::models::{
    CreateUserLevelRequest, UpdateUserLevelRequest, UserLevel, UserLevelListResponse,
};
use crate::AppState;
use axum::{
    extract::{Path, State},
    Json,
};
use sqlx::Row;
use std::sync::Arc;

pub fn normalize_invite_target_duration_mode(mode: &str) -> &'static str {
    match mode.trim() {
        "days" => "days",
        "hours" => "hours",
        _ => "permanent",
    }
}

/// 等级标志 ID 变更或等级删除时，级联同步/清理 marketing_settings 中的充值直升配置引用
async fn sync_marketing_recharge_level_key(
    db: &crate::db::Database,
    conn: &mut sqlx::PgConnection,
    old_key: &str,
    new_key: Option<&str>,
) -> Result<(), sqlx::Error> {
    let Some(raw) = sqlx::query_scalar::<_, String>(
        &db.format_query("SELECT value FROM settings WHERE key = 'marketing_settings'"),
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(());
    };
    let Ok(mut marketing) = serde_json::from_str::<crate::models::MarketingSettings>(&raw) else {
        return Ok(());
    };

    let mut changed = false;
    let mut next_allowed = Vec::with_capacity(marketing.recharge_upgrade_allowed_groups.len());
    for g in &marketing.recharge_upgrade_allowed_groups {
        let trimmed = g.trim();
        if trimmed == old_key {
            changed = true;
            if let Some(nk) = new_key {
                if !next_allowed.iter().any(|x| x == nk) {
                    next_allowed.push(nk.to_string());
                }
            }
        } else if !trimmed.is_empty() && !next_allowed.iter().any(|x| x == trimmed) {
            next_allowed.push(trimmed.to_string());
        }
    }
    marketing.recharge_upgrade_allowed_groups = next_allowed;

    let mut next_rules = Vec::with_capacity(marketing.recharge_upgrade_rules.len());
    for mut rule in marketing.recharge_upgrade_rules.drain(..) {
        if rule.target_group_key.trim() == old_key {
            changed = true;
            if let Some(nk) = new_key {
                rule.target_group_key = nk.to_string();
                next_rules.push(rule);
            }
        } else {
            next_rules.push(rule);
        }
    }
    marketing.recharge_upgrade_rules = next_rules;
    if new_key.is_none()
        && marketing.enable_recharge_level_upgrade
        && marketing.recharge_upgrade_rules.is_empty()
    {
        marketing.enable_recharge_level_upgrade = false;
        changed = true;
    }

    if !changed {
        return Ok(());
    }
    let json_val = serde_json::to_string(&marketing)
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    sqlx::query(&db.format_query(
        "UPDATE settings SET value = ?, updated_at = CURRENT_TIMESTAMP WHERE key = 'marketing_settings'",
    ))
    .bind(&json_val)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn list_user_levels(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<UserLevelListResponse>> {
    let levels: Vec<UserLevel> = sqlx::query_as(&state.db.format_query(
        "
        SELECT 
            ul.*, 
            (SELECT COUNT(*) FROM users u WHERE u.user_group = ul.group_key) as user_count 
        FROM user_levels ul 
        ORDER BY ul.sort_order DESC, ul.discount DESC
    ",
    ))
    .fetch_all(&state.db.pool)
    .await?;

    let total: i64 = sqlx::query_scalar(&state.db.format_query("SELECT COUNT(*) FROM user_levels"))
        .fetch_one(&state.db.pool)
        .await?;

    Ok(Json(UserLevelListResponse {
        data: levels,
        total,
    }))
}

pub async fn create_user_level(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateUserLevelRequest>,
) -> AppResult<Json<UserLevel>> {
    let group_key = req.group_key.trim();
    if group_key.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "等级标志 ID 不能为空".to_string(),
        ));
    }
    if !req.discount.is_finite() || req.discount <= 0.0 || req.discount > 1000.0 {
        return Err(crate::error::AppError::BadRequest(
            "计费倍率必须大于 0 且不超过 1000".to_string(),
        ));
    }

    let exists: bool = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT EXISTS(SELECT 1 FROM user_levels WHERE group_key = ?)"),
    )
    .bind(group_key)
    .fetch_one(&state.db.pool)
    .await?;

    if exists {
        return Err(crate::error::AppError::Conflict(
            "该等级标志 ID 已存在，请使用其他的标志".to_string(),
        ));
    }

    let invite_target_group_key = req
        .invite_target_group_key
        .as_deref()
        .map(str::trim)
        .unwrap_or("");
    if !invite_target_group_key.is_empty() && invite_target_group_key != group_key {
        let target_exists: bool = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT EXISTS(SELECT 1 FROM user_levels WHERE group_key = ?)"),
        )
        .bind(invite_target_group_key)
        .fetch_one(&state.db.pool)
        .await?;
        if !target_exists {
            return Err(crate::error::AppError::BadRequest(
                "指定的受邀注册目标用户等级不存在".to_string(),
            ));
        }
    }

    let invite_target_duration_mode = normalize_invite_target_duration_mode(
        req.invite_target_duration_mode
            .as_deref()
            .unwrap_or("permanent"),
    );
    let invite_target_duration_days = req.invite_target_duration_days.unwrap_or(0).max(0);
    let invite_target_duration_hours = req.invite_target_duration_hours.unwrap_or(0).max(0);

    // 如果设为默认，先清除其他默认
    if req.is_default.unwrap_or(0) == 1 {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET is_default = 0 WHERE is_default = 1"),
        )
        .execute(&state.db.pool)
        .await?;
    }

    let id = sqlx::query(
        &state.db.format_query(r#"INSERT INTO user_levels (name, group_key, discount, discount_type, commission_ratio, commission_basis, invite_reward_inviter, invite_reward_invitee, daily_invite_limit, marketing_enabled, invite_target_group_key, invite_target_duration_mode, invite_target_duration_days, invite_target_duration_hours, invite_allow_username_reg, invite_allow_email_reg, is_default, max_token_count, allow_view_log_details, description, sort_order, invoice_enabled, invoice_mode, invoice_config, commission_transfer_min, commission_transfer_max, purchasable, team_enabled, team_max_owned, team_max_joined, team_max_members)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
           RETURNING id"#)
    )
    .bind(req.name.trim())
    .bind(group_key)
    .bind(req.discount)
    .bind(crate::relay::proxy::normalize_stored_discount_type(
        req.discount_type.unwrap_or(0),
    ))
    .bind(req.commission_ratio.unwrap_or(0.0))
    .bind(crate::services::affiliate::normalize_commission_basis(
        req.commission_basis.as_deref().unwrap_or("consumption"),
    ))
    .bind(req.invite_reward_inviter.unwrap_or(0.0))
    .bind(req.invite_reward_invitee.unwrap_or(0.0))
    .bind(req.daily_invite_limit.unwrap_or(10))
    .bind(req.marketing_enabled.unwrap_or(0))
    .bind(invite_target_group_key)
    .bind(invite_target_duration_mode)
    .bind(invite_target_duration_days)
    .bind(invite_target_duration_hours)
    .bind(if req.invite_allow_username_reg.unwrap_or(0) == 1 { 1_i64 } else { 0_i64 })
    .bind(if req.invite_allow_email_reg.unwrap_or(0) == 1 { 1_i64 } else { 0_i64 })
    .bind(req.is_default.unwrap_or(0))
    .bind(req.max_token_count.unwrap_or(10))
    .bind(req.allow_view_log_details.unwrap_or(1))
    .bind(req.description.unwrap_or_default())
    .bind(req.sort_order.unwrap_or(0))
    .bind(req.invoice_enabled.unwrap_or(0))
    .bind(req.invoice_mode.as_deref().unwrap_or("international"))
    .bind(req.invoice_config.as_deref().unwrap_or("{}"))
    .bind(req.commission_transfer_min.unwrap_or(0.0))
    .bind(req.commission_transfer_max.unwrap_or(0.0))
    .bind(req.purchasable.unwrap_or(0))
    .bind(req.team_enabled.unwrap_or(0))
    .bind(req.team_max_owned.unwrap_or(2).max(0))
    .bind(req.team_max_joined.unwrap_or(5).max(0))
    .bind(req.team_max_members.unwrap_or(10).max(-1))
    .fetch_one(&state.db.pool)
    .await?
    .get::<i64, _>("id");

    let level = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM user_levels WHERE id = ?"),
    )
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;

    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(level))
}

pub async fn update_user_level(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateUserLevelRequest>,
) -> AppResult<Json<UserLevel>> {
    let (old_group_key, old_is_default): (String, i64) = sqlx::query_as(
        &state
            .db
            .format_query("SELECT group_key, is_default FROM user_levels WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("未找到该用户等级".to_string()))?;

    if let Some(discount) = req.discount {
        if !discount.is_finite() || discount <= 0.0 || discount > 1000.0 {
            return Err(crate::error::AppError::BadRequest(
                "计费倍率必须大于 0 且不超过 1000".to_string(),
            ));
        }
    }

    let name_updated = req.name.is_some();
    if let Some(name) = &req.name {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET name = ? WHERE id = ?"),
        )
        .bind(name.trim())
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(raw_group_key) = &req.group_key {
        let group_key = raw_group_key.trim();
        if group_key.is_empty() {
            return Err(crate::error::AppError::BadRequest(
                "等级标志 ID 不能为空".to_string(),
            ));
        }
        if group_key != old_group_key {
            if old_group_key == "default" {
                return Err(crate::error::AppError::BadRequest(
                    "系统内置默认等级标识 default 不可修改".to_string(),
                ));
            }
            let exists: bool = sqlx::query_scalar(&state.db.format_query(
                "SELECT EXISTS(SELECT 1 FROM user_levels WHERE group_key = ? AND id != ?)",
            ))
            .bind(group_key)
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;

            if exists {
                return Err(crate::error::AppError::Conflict(
                    "该等级标志 ID 已存在，请使用其他的标志".to_string(),
                ));
            }

            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE user_levels SET group_key = ? WHERE id = ?"),
            )
            .bind(group_key)
            .bind(id)
            .execute(&state.db.pool)
            .await?;

            // 级联同步更新存量用户的 user_group，防止修改 group_key 后用户与等级解绑
            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE users SET user_group = ? WHERE user_group = ?"),
            )
            .bind(group_key)
            .bind(&old_group_key)
            .execute(&state.db.pool)
            .await?;

            // 级联同步更新受邀注册目标等级引用
            sqlx::query(&state.db.format_query(
                "UPDATE user_levels SET invite_target_group_key = ? WHERE invite_target_group_key = ?",
            ))
            .bind(group_key)
            .bind(&old_group_key)
            .execute(&state.db.pool)
            .await?;

            sqlx::query(&state.db.format_query(
                "UPDATE users SET invite_level_target_group = ? WHERE invite_level_target_group = ?",
            ))
            .bind(group_key)
            .bind(&old_group_key)
            .execute(&state.db.pool)
            .await?;

            // 级联同步更新营销管理「充值直升用户等级」引用
            let mut conn = state.db.pool.acquire().await?;
            sync_marketing_recharge_level_key(
                &state.db,
                &mut conn,
                &old_group_key,
                Some(group_key),
            )
            .await?;
        }
    }
    if let Some(discount) = req.discount {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET discount = ? WHERE id = ?"),
        )
        .bind(discount)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(discount_type) = req.discount_type {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET discount_type = ? WHERE id = ?"),
        )
        .bind(crate::relay::proxy::normalize_stored_discount_type(
            discount_type,
        ))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(description) = &req.description {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET description = ? WHERE id = ?"),
        )
        .bind(description)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(commission_ratio) = req.commission_ratio {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET commission_ratio = ? WHERE id = ?"),
        )
        .bind(commission_ratio)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(commission_basis) = &req.commission_basis {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET commission_basis = ? WHERE id = ?"),
        )
        .bind(crate::services::affiliate::normalize_commission_basis(
            commission_basis,
        ))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(commission_transfer_min) = req.commission_transfer_min {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET commission_transfer_min = ? WHERE id = ?"),
        )
        .bind(commission_transfer_min.max(0.0))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(commission_transfer_max) = req.commission_transfer_max {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET commission_transfer_max = ? WHERE id = ?"),
        )
        .bind(commission_transfer_max.max(0.0))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(invite_reward_inviter) = req.invite_reward_inviter {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET invite_reward_inviter = ? WHERE id = ?"),
        )
        .bind(invite_reward_inviter)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(invite_reward_invitee) = req.invite_reward_invitee {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET invite_reward_invitee = ? WHERE id = ?"),
        )
        .bind(invite_reward_invitee)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(daily_invite_limit) = req.daily_invite_limit {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET daily_invite_limit = ? WHERE id = ?"),
        )
        .bind(daily_invite_limit)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(marketing_enabled) = req.marketing_enabled {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET marketing_enabled = ? WHERE id = ?"),
        )
        .bind(marketing_enabled)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(ref raw_invite_target) = req.invite_target_group_key {
        let target_group_key = raw_invite_target.trim();
        if !target_group_key.is_empty() {
            let target_exists: bool = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT EXISTS(SELECT 1 FROM user_levels WHERE group_key = ?)"),
            )
            .bind(target_group_key)
            .fetch_one(&state.db.pool)
            .await?;
            if !target_exists {
                return Err(crate::error::AppError::BadRequest(
                    "指定的受邀注册目标用户等级不存在".to_string(),
                ));
            }
        }
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET invite_target_group_key = ? WHERE id = ?",
        ))
        .bind(target_group_key)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(ref raw_mode) = req.invite_target_duration_mode {
        let mode = normalize_invite_target_duration_mode(raw_mode);
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET invite_target_duration_mode = ? WHERE id = ?",
        ))
        .bind(mode)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(days) = req.invite_target_duration_days {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET invite_target_duration_days = ? WHERE id = ?",
        ))
        .bind(days.max(0))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(hours) = req.invite_target_duration_hours {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET invite_target_duration_hours = ? WHERE id = ?",
        ))
        .bind(hours.max(0))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(allow_username) = req.invite_allow_username_reg {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET invite_allow_username_reg = ? WHERE id = ?",
        ))
        .bind(if allow_username == 1 { 1_i64 } else { 0_i64 })
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(allow_email) = req.invite_allow_email_reg {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET invite_allow_email_reg = ? WHERE id = ?",
        ))
        .bind(if allow_email == 1 { 1_i64 } else { 0_i64 })
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(purchasable) = req.purchasable {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET purchasable = ? WHERE id = ?"),
        )
        .bind(if purchasable == 0 { 0 } else { 1 })
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(is_default) = req.is_default {
        if is_default == 1 {
            // 先清除所有默认
            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE user_levels SET is_default = 0 WHERE is_default = 1"),
            )
            .execute(&state.db.pool)
            .await?;
        }
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET is_default = ? WHERE id = ?"),
        )
        .bind(if is_default == 1 { 1 } else { 0 })
        .bind(id)
        .execute(&state.db.pool)
        .await?;

        // 若关闭了原本唯一的默认等级，自动兜底将 default 等级（或首个等级）恢复为默认，防止全系统无默认注册等级
        if is_default != 1 && old_is_default == 1 {
            let has_default: bool = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT EXISTS(SELECT 1 FROM user_levels WHERE is_default = 1)"),
            )
            .fetch_one(&state.db.pool)
            .await?;
            if !has_default {
                sqlx::query(&state.db.format_query(
                    "UPDATE user_levels SET is_default = 1 WHERE id = COALESCE( \
                        (SELECT id FROM user_levels WHERE group_key = 'default' LIMIT 1), \
                        (SELECT id FROM user_levels ORDER BY id ASC LIMIT 1) \
                    )",
                ))
                .execute(&state.db.pool)
                .await?;
            }
        }
    }
    if let Some(max_token_count) = req.max_token_count {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET max_token_count = ? WHERE id = ?"),
        )
        .bind(max_token_count)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(team_enabled) = req.team_enabled {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET team_enabled = ? WHERE id = ?",
        ))
        .bind(team_enabled)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(team_max_owned) = req.team_max_owned {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET team_max_owned = ? WHERE id = ?",
        ))
        .bind(team_max_owned.max(0))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(team_max_joined) = req.team_max_joined {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET team_max_joined = ? WHERE id = ?",
        ))
        .bind(team_max_joined.max(0))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(team_max_members) = req.team_max_members {
        sqlx::query(&state.db.format_query(
            "UPDATE user_levels SET team_max_members = ? WHERE id = ?",
        ))
        .bind(team_max_members.max(-1))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(allow_view_log_details) = req.allow_view_log_details {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET allow_view_log_details = ? WHERE id = ?"),
        )
        .bind(allow_view_log_details)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(sort_order) = req.sort_order {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET sort_order = ? WHERE id = ?"),
        )
        .bind(sort_order)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(invoice_enabled) = req.invoice_enabled {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET invoice_enabled = ? WHERE id = ?"),
        )
        .bind(invoice_enabled)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(ref invoice_mode) = req.invoice_mode {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET invoice_mode = ? WHERE id = ?"),
        )
        .bind(invoice_mode)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }
    if let Some(ref invoice_config) = req.invoice_config {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE user_levels SET invoice_config = ? WHERE id = ?"),
        )
        .bind(invoice_config)
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }

    sqlx::query(
        &state
            .db
            .format_query("UPDATE user_levels SET updated_at = CURRENT_TIMESTAMP WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    if name_updated {
        crate::api::plugins::tkeapi_model_source::resale::sync_all_managed_channels(&state).await;
    }

    let level = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM user_levels WHERE id = ?"),
    )
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;

    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(level))
}

pub async fn delete_user_level(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    // 禁止删除内置 default 等级或当前默认注册等级 (is_default = 1)
    let (group_key, is_default): (String, i64) = sqlx::query_as(
        &state
            .db
            .format_query("SELECT group_key, is_default FROM user_levels WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("未找到该用户等级".to_string()))?;

    if group_key == "default" || is_default == 1 {
        return Err(crate::error::AppError::BadRequest(
            "默认注册等级不可删除，请先将其他等级设为默认注册等级".to_string(),
        ));
    }

    let fallback_group: String = sqlx::query_scalar(&state.db.format_query(
        "SELECT group_key FROM user_levels WHERE id != ? AND (is_default = 1 OR group_key = 'default') ORDER BY is_default DESC, id ASC LIMIT 1",
    ))
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .unwrap_or_else(|| "default".to_string());

    let mut tx = state.db.pool.begin().await?;

    // 将被删等级下的存量用户自动迁移回默认等级，避免产生孤儿 user_group 导致折扣掩码失配
    sqlx::query(
        &state
            .db
            .format_query("UPDATE users SET user_group = ? WHERE user_group = ?"),
    )
    .bind(&fallback_group)
    .bind(&group_key)
    .execute(&mut *tx)
    .await?;

    // 若其他等级将受邀注册目标等级指向被删等级，自动清空恢复为跟随默认注册等级
    sqlx::query(&state.db.format_query(
        "UPDATE user_levels SET invite_target_group_key = '' WHERE invite_target_group_key = ?",
    ))
    .bind(&group_key)
    .execute(&mut *tx)
    .await?;

    sqlx::query(&state.db.format_query(
        "UPDATE users SET invite_level_reverted = 1 WHERE invite_level_target_group = ? AND invite_level_reverted = 0",
    ))
    .bind(&group_key)
    .execute(&mut *tx)
    .await?;

    sync_marketing_recharge_level_key(&state.db, &mut tx, &group_key, None).await?;

    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM user_levels WHERE id = ?"),
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    crate::api::plugins::tkeapi_model_source::resale::sync_all_managed_channels(&state).await;
    crate::relay::router::invalidate_channel_cache();
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(serde_json::json!({ "success": true })))
}

/// 定时巡检并回退已到期的受邀注册临时用户等级
pub async fn expire_invite_target_levels(state: &AppState) {
    let rows: Vec<String> = match sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM users \
         WHERE invite_level_reverted = 0 \
           AND invite_level_expires_at IS NOT NULL \
           AND invite_level_expires_at <= CURRENT_TIMESTAMP \
         ORDER BY invite_level_expires_at ASC, id ASC LIMIT 50",
    ))
    .fetch_all(&state.db.pool)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!("[InviteLevelExpiry] 查询到期受邀用户等级失败: {:?}", e);
            return;
        }
    };
    for user_id in rows {
        if let Err(e) = revert_one_invite_target_level(state, &user_id).await {
            tracing::warn!("[InviteLevelExpiry] 回退用户 {} 受邀等级失败: {:?}", user_id, e);
        }
    }
}

async fn revert_one_invite_target_level(
    state: &AppState,
    user_id: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = state.db.pool.begin().await?;
    let row: Option<(String, String, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT user_group, invite_level_target_group, invite_level_reverted FROM users WHERE id = ? FOR UPDATE",
    ))
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((current_group, target_group, reverted)) = row else {
        tx.rollback().await?;
        return Ok(());
    };
    if reverted != 0 {
        tx.rollback().await?;
        return Ok(());
    }

    let fallback_group: String = sqlx::query_scalar(&state.db.format_query(
        "SELECT group_key FROM user_levels WHERE is_default = 1 OR group_key = 'default' ORDER BY is_default DESC, id ASC LIMIT 1",
    ))
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or_else(|| "default".to_string());

    if !target_group.is_empty() && current_group == target_group {
        let held_by_coupon: i64 = sqlx::query_scalar(&state.db.format_query(
            "SELECT COUNT(*) FROM mkt_member_orders \
             WHERE user_id = ? AND tier_applied = 1 AND tier_reverted = 0 AND tier_to = ? \
               AND (tier_expires_at IS NULL OR tier_expires_at > CURRENT_TIMESTAMP)",
        ))
        .bind(user_id)
        .bind(&target_group)
        .fetch_one(&mut *tx)
        .await
        .unwrap_or(0);

        if held_by_coupon == 0 && current_group != fallback_group {
            sqlx::query(&state.db.format_query(
                "UPDATE users SET user_group = ?, invite_level_reverted = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ))
            .bind(&fallback_group)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

            let _ = crate::api::users::record_user_level_log_tx(
                &state.db,
                &mut tx,
                user_id,
                &current_group,
                &fallback_group,
                "系统自动",
                "",
                "system",
                "受邀注册专属等级有效期届满，自动恢复默认注册等级",
            )
            .await;
            tx.commit().await?;
            return Ok(());
        }
    } else if !target_group.is_empty() {
        let _ = sqlx::query(&state.db.format_query(
            "UPDATE mkt_member_orders SET tier_from = ? \
             WHERE user_id = ? AND tier_applied = 1 AND tier_reverted = 0 AND tier_from = ?",
        ))
        .bind(&fallback_group)
        .bind(user_id)
        .bind(&target_group)
        .execute(&mut *tx)
        .await;
    }

    sqlx::query(&state.db.format_query(
        "UPDATE users SET invite_level_reverted = 1 WHERE id = ?",
    ))
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
