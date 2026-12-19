/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

mod policy;
mod route_map;

use policy::permission_key_allowed;
pub use policy::AdminGroupPermissionPolicy;
use route_map::{classify_admin_write, WriteDecision};

use std::sync::Arc;

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::User;
use crate::AppState;

#[derive(Clone)]
pub struct AdminContext {
    pub is_super_admin: bool,
    view: Vec<String>,
    edit: Vec<String>,
}

pub fn is_super_admin(role: &str, admin_group_id: Option<i64>) -> bool {
    role == "admin" && admin_group_id.is_none()
}

pub fn users_write_perm(role: &str) -> &'static str {
    if role == "admin" {
        "users.admins"
    } else {
        "users.list"
    }
}

pub(crate) async fn load_admin_context(
    state: &Arc<AppState>,
    user_id: &str,
) -> AppResult<AdminContext> {
    let row: Option<(String, Option<i64>, Option<String>)> =
        sqlx::query_as(&state.db.format_query(
            "SELECT u.role, u.admin_group_id, g.permissions \
             FROM users u LEFT JOIN admin_groups g ON g.id = u.admin_group_id \
             WHERE u.id = ?",
        ))
        .bind(user_id)
        .fetch_optional(&state.db.pool)
        .await?;

    let Some((role, admin_group_id, raw)) = row else {
        return Err(AppError::Unauthorized);
    };
    if role != "admin" {
        return Err(AppError::Forbidden("Admin access required".to_string()));
    }
    if admin_group_id.is_none() {
        return Ok(AdminContext {
            is_super_admin: true,
            view: vec![],
            edit: vec![],
        });
    }
    let policy = AdminGroupPermissionPolicy::parse(raw.as_deref());
    Ok(AdminContext {
        is_super_admin: false,
        view: policy.view,
        edit: policy.edit,
    })
}

/// 读权限判定（GET 接口字段级过滤用）；`|` 分隔任一满足即可
pub fn can_view(ctx: &AdminContext, perm_key: &str) -> bool {
    ctx.is_super_admin
        || perm_key
            .split('|')
            .any(|k| permission_key_allowed(&ctx.view, k))
}

pub(crate) fn policy_allows_view(raw: Option<&str>, perm_key: &str) -> bool {
    permission_key_allowed(&AdminGroupPermissionPolicy::parse(raw).view, perm_key)
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn lock_plugin_permission(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str, perm_key: &str, edit: bool,
) -> AppResult<()> {
    let row: Option<(String, Option<i64>)> = sqlx::query_as("SELECT role, admin_group_id FROM users WHERE id = $1 AND is_active = 1 FOR SHARE")
        .bind(user_id).fetch_optional(&mut **tx).await?;
    let Some((role, group)) = row else { return Err(AppError::Forbidden("需要有效的管理员权限".into())); };
    if role != "admin" { return Err(AppError::Forbidden("需要有效的管理员权限".into())); }
    let Some(group) = group else { return Ok(()); };
    let permissions: Option<Option<String>> = sqlx::query_scalar("SELECT permissions FROM admin_groups WHERE id = $1 FOR SHARE")
        .bind(group).fetch_optional(&mut **tx).await?;
    let Some(permissions) = permissions else { return Err(AppError::Forbidden("管理员等级不存在".into())); };
    let policy = AdminGroupPermissionPolicy::parse(permissions.as_deref());
    let context = AdminContext { is_super_admin: false, view: policy.view, edit: policy.edit };
    if edit { require_edit(&context, perm_key) } else if can_view(&context, perm_key) { Ok(()) } else { Err(AppError::Forbidden("无查看权限".into())) }
}

/// 编辑权限判定（敏感密钥回显过滤用）；`|` 分隔任一满足即可
pub fn can_edit(ctx: &AdminContext, perm_key: &str) -> bool {
    ctx.is_super_admin
        || perm_key
            .split('|')
            .any(|k| permission_key_allowed(&ctx.edit, k))
}

pub fn require_edit(ctx: &AdminContext, perm_key: &str) -> AppResult<()> {
    if ctx.is_super_admin
        || perm_key
            .split('|')
            .any(|k| permission_key_allowed(&ctx.edit, k))
    {
        Ok(())
    } else {
        Err(AppError::Forbidden("无编辑权限".to_string()))
    }
}

pub async fn require_admin_edit(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    perm_key: &str,
) -> AppResult<()> {
    require_edit(&load_admin_context(state, &claims.sub).await?, perm_key)
}

/// 管理端只读查看权限校验：加载管理员上下文并核验 `perm_key`（`|` 分隔任一即可）
pub async fn require_admin_view(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    perm_key: &str,
    denied_msg: &str,
) -> AppResult<()> {
    let ctx = load_admin_context(state, &claims.sub).await?;
    if !can_view(&ctx, perm_key) {
        return Err(AppError::Forbidden(denied_msg.to_string()));
    }
    Ok(())
}

pub async fn hydrate_user_admin_permissions(
    state: &Arc<AppState>,
    user: &mut User,
) -> AppResult<()> {
    if user.role != "admin" {
        user.permissions = None;
        user.edit_permissions = None;
        return Ok(());
    }
    if user.admin_group_id.is_none() {
        user.permissions = Some(vec![]);
        user.edit_permissions = Some(vec![]);
        return Ok(());
    }
    let raw: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT permissions FROM admin_groups WHERE id = ?"),
    )
    .bind(user.admin_group_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let policy = AdminGroupPermissionPolicy::parse(raw.as_deref());
    user.permissions = Some(policy.view);
    user.edit_permissions = Some(policy.edit);
    Ok(())
}

pub async fn assert_can_assign_admin_group(
    state: &Arc<AppState>,
    ctx: &AdminContext,
    admin_group_id: Option<i64>,
    target_role: &str,
) -> AppResult<()> {
    if target_role != "admin" {
        return Ok(());
    }
    let Some(gid) = admin_group_id else {
        return Err(AppError::BadRequest(
            "管理员必须指定管理员等级，不可设为超级管理员".to_string(),
        ));
    };
    let row: Option<(Option<String>,)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT permissions FROM admin_groups WHERE id = ?"),
    )
    .bind(gid)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some((raw_perms,)) = row else {
        return Err(AppError::BadRequest("管理员等级不存在".to_string()));
    };
    if !ctx.is_super_admin {
        let target_policy = AdminGroupPermissionPolicy::parse(raw_perms.as_deref());
        let exceeds_view = target_policy.view.iter().any(|k| !can_view(ctx, k));
        let exceeds_edit = target_policy.edit.iter().any(|k| !can_edit(ctx, k));
        if exceeds_view || exceeds_edit {
            return Err(AppError::Forbidden(
                "不可分配高于自身权限范围的管理员等级".to_string(),
            ));
        }
    }
    Ok(())
}

/// 创建后不可在 admin / user 之间切换；未传 role 视为不改。
pub fn assert_role_immutable(current_role: &str, new_role: Option<&str>) -> AppResult<()> {
    if new_role.is_some_and(|r| r != current_role) {
        return Err(AppError::BadRequest("用户角色不可修改".to_string()));
    }
    Ok(())
}

pub fn assert_super_admin_immutable(
    current_role: &str,
    current_group: Option<i64>,
    new_role: Option<&str>,
    new_admin_group_id: Option<Option<i64>>,
) -> AppResult<()> {
    if is_super_admin(current_role, current_group) {
        if new_role.is_some_and(|r| r != "admin") {
            return Err(AppError::BadRequest("超级管理员角色不可修改".to_string()));
        }
        if new_admin_group_id.is_some_and(|g| g.is_some()) {
            return Err(AppError::BadRequest("超级管理员等级不可修改".to_string()));
        }
        return Ok(());
    }
    if new_admin_group_id == Some(None) && current_role == "admin" {
        return Err(AppError::BadRequest(
            "不可将管理员设为超级管理员".to_string(),
        ));
    }
    Ok(())
}

pub async fn enforce_admin_write(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    path: &str,
) -> AppResult<Option<AdminContext>> {
    match classify_admin_write(path, crate::config::INTERNAL_ADMIN_API_PREFIX) {
        WriteDecision::Allow => Ok(None),
        WriteDecision::Require {
            perm_key,
            super_only,
        } => {
            let ctx = load_admin_context(state, &claims.sub).await?;
            if ctx.is_super_admin {
                return Ok(Some(ctx));
            }
            if super_only {
                return Err(AppError::Forbidden("仅超级管理员可执行此操作".to_string()));
            }
            if perm_key.is_empty() {
                tracing::warn!("admin write path missing permission map: {}", path);
                return Err(AppError::Forbidden("无编辑权限".to_string()));
            }
            require_edit(&ctx, &perm_key)?;
            Ok(Some(ctx))
        }
    }
}
