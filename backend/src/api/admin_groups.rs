/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::{AppError, AppResult};
use crate::models::{
    AdminGroup, AdminGroupListResponse, CreateAdminGroupRequest, UpdateAdminGroupRequest,
};
use crate::AppState;
use axum::{
    extract::{Extension, Path, State},
    response::{IntoResponse, Response},
    Json,
};
use std::sync::Arc;

pub async fn list_admin_groups(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
) -> Response {
    let result: AppResult<Json<AdminGroupListResponse>> = (async {
        crate::admin_permission::require_admin_view(
            &state,
            &claims,
            "admin_groups|users.admins",
            "无管理员等级查看权限",
        )
        .await?;
        let groups: Vec<AdminGroup> = sqlx::query_as(&state.db.format_query(
            "
            SELECT ag.*, (SELECT COUNT(*) FROM users u WHERE u.admin_group_id = ag.id) AS user_count
            FROM admin_groups ag
            ORDER BY ag.sort_order DESC, ag.id DESC
        ",
        ))
        .fetch_all(&state.db.pool)
        .await?;

        let total: i64 =
            sqlx::query_scalar(&state.db.format_query("SELECT COUNT(*) FROM admin_groups"))
                .fetch_one(&state.db.pool)
                .await?;

        Ok(Json(AdminGroupListResponse {
            data: groups,
            total,
        }))
    })
    .await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

pub async fn create_admin_group(
    State(state): State<Arc<AppState>>,
    Json(request): Json<CreateAdminGroupRequest>,
) -> Response {
    let result: AppResult<Json<serde_json::Value>> = (async {
        let trimmed_name = request.name.trim();
        if trimmed_name.is_empty() {
            return Err(AppError::BadRequest("管理员等级名称不能为空".to_string()));
        }
        let dup: bool = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT EXISTS(SELECT 1 FROM admin_groups WHERE name = ?)"),
        )
        .bind(trimmed_name)
        .fetch_one(&state.db.pool)
        .await?;
        if dup {
            return Err(AppError::BadRequest("管理员等级名称已存在".to_string()));
        }

        let permissions_json =
            crate::admin_permission::AdminGroupPermissionPolicy::from_view_and_edit(
                request.permissions.unwrap_or_default(),
                request.edit_permissions,
            )
            .to_json_string()?;

        sqlx::query(
            &state.db.format_query("INSERT INTO admin_groups (name, permissions, description, sort_order) VALUES (?, ?, ?, ?)")
        )
        .bind(trimmed_name)
        .bind(permissions_json)
        .bind(&request.description)
        .bind(request.sort_order.unwrap_or(0))
        .execute(&state.db.pool)
        .await?;

        Ok(Json(serde_json::json!({ "success": true })))
    }).await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

pub async fn update_admin_group(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(request): Json<UpdateAdminGroupRequest>,
) -> Response {
    let result: AppResult<Json<serde_json::Value>> = (async {
        let mut tx = state.db.pool.begin().await?;

        if let Some(name) = request.name {
            let trimmed_name = name.trim();
            if trimmed_name.is_empty() {
                return Err(AppError::BadRequest("管理员等级名称不能为空".to_string()));
            }
            let dup: bool = sqlx::query_scalar(
                &state.db.format_query(
                    "SELECT EXISTS(SELECT 1 FROM admin_groups WHERE name = ? AND id <> ?)",
                ),
            )
            .bind(trimmed_name)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if dup {
                return Err(AppError::BadRequest("管理员等级名称已存在".to_string()));
            }
            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE admin_groups SET name = ? WHERE id = ?"),
            )
            .bind(trimmed_name)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }

        if request.permissions.is_some() || request.edit_permissions.is_some() {
            let current_raw: Option<String> = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT permissions FROM admin_groups WHERE id = ?"),
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            let mut policy =
                crate::admin_permission::AdminGroupPermissionPolicy::parse(current_raw.as_deref());
            if let Some(view) = request.permissions {
                policy.view = view;
            }
            if let Some(edit) = request.edit_permissions {
                policy.edit = edit;
            }
            let p_json = policy.normalized().to_json_string()?;
            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE admin_groups SET permissions = ? WHERE id = ?"),
            )
            .bind(p_json)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }

        if let Some(description) = request.description {
            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE admin_groups SET description = ? WHERE id = ?"),
            )
            .bind(description)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }

        if let Some(sort_order) = request.sort_order {
            sqlx::query(
                &state
                    .db
                    .format_query("UPDATE admin_groups SET sort_order = ? WHERE id = ?"),
            )
            .bind(sort_order)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            &state.db.format_query(
                "UPDATE admin_groups SET updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ),
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Json(serde_json::json!({ "success": true })))
    })
    .await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}

pub async fn delete_admin_group(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Response {
    let result: AppResult<Json<serde_json::Value>> = (async {
        // Check if any users are using this group
        let count: i64 = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT COUNT(*) FROM users WHERE admin_group_id = ?"),
        )
        .bind(id)
        .fetch_one(&state.db.pool)
        .await?;

        if count > 0 {
            return Err(AppError::BadRequest(
                "该管理员等级下仍有绑定管理员，无法删除".to_string(),
            ));
        }

        sqlx::query(
            &state
                .db
                .format_query("DELETE FROM admin_groups WHERE id = ?"),
        )
        .bind(id)
        .execute(&state.db.pool)
        .await?;

        Ok(Json(serde_json::json!({ "success": true })))
    })
    .await;

    match result {
        Ok(json) => json.into_response(),
        Err(err) => err.into_response(),
    }
}
