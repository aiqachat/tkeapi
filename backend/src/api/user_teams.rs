/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 用户团队。与营销插件的 marketing_teams 无关。
//! 团队不再维护独立钱包：调用消费直扣团队创建者个人账户余额与可用卡券，
//! 并支持创建者按成员分配日/周/月调用限额；计价仍按调用成员本人等级。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::{
    auth,
    error::{AppError, AppResult},
    AppState,
};

/// 登录用户自己的团队。不能挂进管理员路由，否则用户端拉身份会被「Admin access required」拦住。
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/user-teams/context", get(get_context).post(set_context))
        .route("/user-teams", get(list_mine).post(create_team))
        .route("/user-teams/join-preview", get(join_preview))
        .route("/user-teams/join", post(join_team))
        .route("/user-teams/{id}", get(get_team))
        .route("/user-teams/{id}/rename", post(rename_team))
        .route("/user-teams/{id}/join-mode", post(update_join_mode))
        .route("/user-teams/{id}/invite", post(rotate_invite))
        .route("/user-teams/{id}/invite-member", post(invite_member))
        .route("/user-teams/{id}/invite-email", post(invite_email))
        .route("/user-teams/{id}/invite-user", post(invite_user))
        .route("/user-teams/{id}/invites/{invite_id}/resend", post(resend_invite))
        .route("/user-teams/{id}/invites/{invite_id}/cancel", post(cancel_invite))
        .route("/user-teams/{id}/requests/{request_id}/approve", post(approve_join_request))
        .route("/user-teams/{id}/requests/{request_id}/reject", post(reject_join_request))
        .route("/user-teams/invites/{id}/decline", post(decline_invite))
        .route("/user-teams/requests/{id}/cancel", post(cancel_my_join_request))
        .route("/user-teams/{id}/disband", post(disband_team))
        .route("/user-teams/{id}/leave", post(leave_team))
        .route("/user-teams/{id}/members/{user_id}/remove", post(remove_member))
        .route("/user-teams/{id}/members/{user_id}/quota", post(update_member_quota))
        .route("/user-teams/{id}/members/{user_id}/models", post(update_member_models))
        .route("/user-teams/{id}/members/{user_id}/view-session", post(create_member_view_session))
        .route("/user-teams/{id}/models", post(update_team_models))
        .route("/user-teams/{id}/available-models", get(get_team_available_models))
}

pub fn admin_router() -> Router<Arc<AppState>> {
    Router::new().route("/users/{id}/teams", get(admin_user_teams))
}

/// 公开预览路由（未登录场景在登录/注册页展示团队邀请摘要，严禁返回邮箱、UID、team_id 等敏感信息）
pub fn public_router() -> Router<Arc<AppState>> {
    Router::new().route("/user-teams/join-preview-public", get(join_preview_public))
}

#[derive(Debug, Clone)]
pub struct TeamLogView {
    pub team_id: i64,
    /// 创建者看该团队全部记录
    pub see_all: bool,
}

struct Limits {
    enabled: bool,
    max_owned: i64,
    max_joined: i64,
    /// 单团队总人数上限（含创建者）：-1 表示不限，1 表示仅创建者不可邀请其他成员
    max_members: i64,
}

#[derive(sqlx::FromRow)]
struct LimitsRow {
    team_enabled: Option<i64>,
    team_max_owned: Option<i64>,
    team_max_joined: Option<i64>,
    team_max_members: Option<i64>,
    team_max_owned_override: Option<i64>,
    team_max_joined_override: Option<i64>,
    team_max_members_override: Option<i64>,
    team_enabled_override: Option<i64>,
}

fn normalize_max_members(raw: i64) -> i64 {
    if raw < 0 {
        -1
    } else {
        raw.max(1)
    }
}

fn new_code() -> String {
    const CHARS: &[u8] = b"abcdefghijkmnopqrstuvwxyz23456789";
    (0..10)
        .map(|_| {
            let i = rand::random::<u8>() as usize % CHARS.len();
            CHARS[i] as char
        })
        .collect()
}

fn new_distinct_code(other: &str) -> String {
    loop {
        let code = new_code();
        if !code.eq_ignore_ascii_case(other) {
            return code;
        }
    }
}

async fn load_limits(state: &AppState, user_id: &str) -> AppResult<Limits> {
    let row: Option<LimitsRow> = sqlx::query_as(
        &state.db.format_query(
            "SELECT ul.team_enabled, ul.team_max_owned, ul.team_max_joined, ul.team_max_members, \
                    u.team_max_owned_override, u.team_max_joined_override, u.team_max_members_override, u.team_enabled_override \
             FROM users u \
             LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
             WHERE u.id = ?",
        ),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(r) = row else {
        return Err(AppError::NotFound("用户不存在".to_string()));
    };
    let enabled = match r.team_enabled_override {
        Some(v) => v == 1,
        None => r.team_enabled.unwrap_or(0) == 1,
    };
    let raw_members = r
        .team_max_members_override
        .unwrap_or_else(|| r.team_max_members.unwrap_or(10));
    Ok(Limits {
        enabled,
        max_owned: r.team_max_owned_override.unwrap_or(r.team_max_owned.unwrap_or(2)).max(0),
        max_joined: r.team_max_joined_override.unwrap_or(r.team_max_joined.unwrap_or(5)).max(0),
        max_members: normalize_max_members(raw_members),
    })
}

async fn count_owned(state: &AppState, user_id: &str) -> AppResult<i64> {
    let n: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM user_teams WHERE owner_user_id = ? AND status = 1",
    ))
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;
    Ok(n)
}

async fn count_joined(state: &AppState, user_id: &str) -> AppResult<i64> {
    let n: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM user_team_members WHERE user_id = ? AND role = 0 AND status = 1",
    ))
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;
    Ok(n)
}

/// 解析当前请求对应的团队视图：
/// 若为团队创建者「查看成员空间」只读会话，强制锁定到签发的团队并以普通成员视角（`see_all = false`）隔离数据，
/// 既不读取也不改动被查看成员在数据库中的 `users.current_team_id`。
pub async fn log_view_for_claims(
    state: &AppState,
    claims: &auth::Claims,
) -> AppResult<TeamLogView> {
    if let Some((team_id, _)) = claims.team_view_scope() {
        return Ok(TeamLogView {
            team_id,
            see_all: false,
        });
    }
    log_view(state, &claims.sub).await
}

/// 当前控制台身份。等级关闭或已不是成员时，把身份收回个人。
pub async fn log_view(state: &AppState, user_id: &str) -> AppResult<TeamLogView> {
    let current: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COALESCE(current_team_id, 0) FROM users WHERE id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?
    .unwrap_or(0);
    if current <= 0 {
        return Ok(TeamLogView { team_id: 0, see_all: false });
    }
    let limits = load_limits(state, user_id).await?;
    let member: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT m.role FROM user_team_members m \
         JOIN user_teams t ON t.id = m.team_id \
         WHERE m.team_id = ? AND m.user_id = ? AND m.status = 1 AND t.status = 1",
    ))
    .bind(current)
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(role) = member else {
        clear_context(state, user_id, current).await?;
        return Ok(TeamLogView { team_id: 0, see_all: false });
    };
    if !limits.enabled {
        clear_context(state, user_id, current).await?;
        return Ok(TeamLogView { team_id: 0, see_all: false });
    }
    Ok(TeamLogView {
        team_id: current,
        see_all: role == 1,
    })
}

async fn clear_context(state: &AppState, user_id: &str, team_id: i64) -> AppResult<()> {
    sqlx::query(&state.db.format_query(
        "UPDATE users SET current_team_id = 0 WHERE id = ? AND current_team_id = ?",
    ))
    .bind(user_id)
    .bind(team_id)
    .execute(&state.db.pool)
    .await?;
    sync_dedicated_token_team(state, user_id, 0).await?;
    Ok(())
}

async fn require_owner(state: &AppState, team_id: i64, user_id: &str) -> AppResult<()> {
    let ok: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM user_teams WHERE id = ? AND owner_user_id = ? AND status = 1)",
    ))
    .bind(team_id)
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await?;
    if !ok {
        return Err(AppError::Forbidden("只有团队创建者可以操作".to_string()));
    }
    Ok(())
}

/// 自动清理拒绝超过 3 天且未再次发送邀请的记录
async fn cleanup_expired_declined_invites(state: &AppState) {
    let _ = sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites \
         WHERE status = 2 AND updated_at < CURRENT_TIMESTAMP - INTERVAL '3 days'",
    ))
    .execute(&state.db.pool)
    .await;
}

#[derive(sqlx::FromRow)]
struct TeamMetaRow {
    name: String,
    owner_user_id: String,
    invite_code: String,
    invite_link_code: String,
    status: i64,
    join_approval: i64,
    link_join_approval: i64,
    model_limit_enabled: i64,
    allowed_models: String,
}

async fn team_row(state: &AppState, team_id: i64) -> AppResult<TeamMetaRow> {
    sqlx::query_as(&state.db.format_query(
        "SELECT name, owner_user_id, invite_code, COALESCE(invite_link_code, '') AS invite_link_code, status, \
                COALESCE(join_approval, 0) AS join_approval, COALESCE(link_join_approval, 0) AS link_join_approval, \
                COALESCE(model_limit_enabled, 0::BIGINT) AS model_limit_enabled, \
                COALESCE(allowed_models, '[]') AS allowed_models \
         FROM user_teams WHERE id = ?",
    ))
    .bind(team_id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("团队不存在".to_string()))
}

async fn ensure_team_link_code(
    state: &AppState,
    team_id: i64,
    invite_code: &str,
    current_link_code: &str,
) -> AppResult<String> {
    let trimmed = current_link_code.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(invite_code) {
        return Ok(trimmed.to_string());
    }
    let next = new_distinct_code(invite_code);
    sqlx::query(&state.db.format_query(
        "UPDATE user_teams SET invite_link_code = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND status = 1",
    ))
    .bind(&next)
    .bind(team_id)
    .execute(&state.db.pool)
    .await?;
    Ok(next)
}

#[allow(clippy::too_many_arguments)]
fn team_json(
    id: i64,
    name: &str,
    role: i64,
    invite_code: &str,
    invite_link_code: &str,
    join_approval: i64,
    link_join_approval: i64,
    members: i64,
    pending_request_count: i64,
) -> Value {
    json!({
        "id": id,
        "name": name,
        "role": if role == 1 { "owner" } else { "member" },
        "invite_code": invite_code,
        "invite_link_code": invite_link_code,
        "join_approval": join_approval,
        "link_join_approval": link_join_approval,
        "member_count": members,
        "pending_request_count": pending_request_count,
    })
}

async fn list_for_user(state: &AppState, user_id: &str) -> AppResult<Value> {
    cleanup_expired_declined_invites(state).await;
    let limits = load_limits(state, user_id).await?;
    let owned_n = count_owned(state, user_id).await?;
    let joined_n = count_joined(state, user_id).await?;
    type UserTeamListRow = (i64, String, i64, String, String, i64, i64, i64, i64);
    let rows: Vec<UserTeamListRow> = sqlx::query_as(&state.db.format_query(
        "SELECT t.id, t.name, m.role, t.invite_code, COALESCE(t.invite_link_code, ''), \
                COALESCE(t.join_approval, 0), COALESCE(t.link_join_approval, 0), \
                (SELECT COUNT(*) FROM user_team_members mm WHERE mm.team_id = t.id AND mm.status = 1), \
                CASE WHEN m.role = 1 THEN ( \
                    SELECT COUNT(*) FROM user_team_invites r \
                    WHERE r.team_id = t.id AND r.kind = 'request' AND r.status = 1 \
                      AND NOT EXISTS ( \
                          SELECT 1 FROM user_team_members mm \
                          WHERE mm.team_id = t.id AND mm.user_id = r.target_user_id AND mm.status = 1 \
                      ) \
                ) ELSE 0::BIGINT END \
         FROM user_team_members m \
         JOIN user_teams t ON t.id = m.team_id \
         WHERE m.user_id = ? AND m.status = 1 AND t.status = 1 \
         ORDER BY m.role DESC, t.id DESC",
    ))
    .bind(user_id)
    .fetch_all(&state.db.pool)
    .await?;
    let teams: Vec<Value> = rows
        .iter()
        .map(|r| {
            let (code, link_code, approval, link_approval) = if r.2 == 1 {
                (r.3.as_str(), r.4.as_str(), r.5, r.6)
            } else {
                ("", "", 0, 0)
            };
            team_json(
                r.0,
                &r.1,
                r.2,
                code,
                link_code,
                approval,
                link_approval,
                r.7,
                r.8,
            )
        })
        .collect();
    let current: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COALESCE(current_team_id, 0) FROM users WHERE id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?
    .unwrap_or(0);
    #[derive(sqlx::FromRow, Default)]
    struct RawOverridesRow {
        team_max_owned_override: Option<i64>,
        team_max_joined_override: Option<i64>,
        team_max_members_override: Option<i64>,
        team_enabled_override: Option<i64>,
        team_enabled: Option<i64>,
    }
    let raw: RawOverridesRow = sqlx::query_as(&state.db.format_query(
        "SELECT u.team_max_owned_override, u.team_max_joined_override, u.team_max_members_override, \
                u.team_enabled_override, ul.team_enabled \
         FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?
    .unwrap_or_default();
    let invite_rows: Vec<(i64, i64, String, String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT i.id, i.team_id, t.name, i.code, \
                COALESCE(NULLIF(u.nickname, ''), NULLIF(u.username, ''), '团队创建者'), \
                i.updated_at::text \
         FROM user_team_invites i \
         JOIN user_teams t ON t.id = i.team_id \
         LEFT JOIN users u ON u.id = i.created_by \
         WHERE i.target_user_id = ? \
           AND i.kind = 'invite' \
           AND i.status = 1 \
           AND t.status = 1 \
           AND NOT EXISTS ( \
               SELECT 1 FROM user_team_members m \
               WHERE m.team_id = i.team_id AND m.user_id = ? AND m.status = 1 \
           ) \
         ORDER BY i.updated_at DESC, i.id DESC",
    ))
    .bind(user_id)
    .bind(user_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    let pending_invites: Vec<Value> = invite_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.0,
                "team_id": r.1,
                "team_name": r.2,
                "code": r.3,
                "inviter_name": r.4,
                "created_at": r.5,
            })
        })
        .collect();

    let outgoing_rows: Vec<(i64, i64, String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT i.id, i.team_id, t.name, \
                COALESCE(NULLIF(u.nickname, ''), NULLIF(u.username, ''), '团队创建者'), \
                i.updated_at::text \
         FROM user_team_invites i \
         JOIN user_teams t ON t.id = i.team_id \
         LEFT JOIN users u ON u.id = t.owner_user_id \
         WHERE i.target_user_id = ? \
           AND i.kind = 'request' \
           AND i.status = 1 \
           AND t.status = 1 \
           AND NOT EXISTS ( \
               SELECT 1 FROM user_team_members m \
               WHERE m.team_id = i.team_id AND m.user_id = ? AND m.status = 1 \
           ) \
         ORDER BY i.updated_at DESC, i.id DESC",
    ))
    .bind(user_id)
    .bind(user_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    let outgoing_requests: Vec<Value> = outgoing_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.0,
                "team_id": r.1,
                "team_name": r.2,
                "owner_name": r.3,
                "created_at": r.4,
            })
        })
        .collect();

    let incoming_rows: Vec<(i64, i64, String, String, String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT i.id, i.team_id, t.name, u.id, COALESCE(u.uid, ''), \
                COALESCE(NULLIF(u.nickname, ''), u.username), \
                i.updated_at::text \
         FROM user_team_invites i \
         JOIN user_teams t ON t.id = i.team_id \
         JOIN users u ON u.id = i.target_user_id \
         WHERE t.owner_user_id = ? \
           AND t.status = 1 \
           AND i.kind = 'request' \
           AND i.status = 1 \
           AND NOT EXISTS ( \
               SELECT 1 FROM user_team_members m \
               WHERE m.team_id = i.team_id AND m.user_id = i.target_user_id AND m.status = 1 \
           ) \
         ORDER BY i.updated_at DESC, i.id DESC",
    ))
    .bind(user_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    let incoming_join_requests: Vec<Value> = incoming_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.0,
                "team_id": r.1,
                "team_name": r.2,
                "user_id": r.3,
                "uid": r.4,
                "user_name": r.5,
                "created_at": r.6,
            })
        })
        .collect();

    Ok(json!({
        "team_enabled": limits.enabled,
        "level_team_enabled": raw.team_enabled.unwrap_or(0) == 1,
        "enabled_override": raw.team_enabled_override,
        "max_owned": limits.max_owned,
        "max_joined": limits.max_joined,
        "max_members": limits.max_members,
        "owned_override": raw.team_max_owned_override,
        "joined_override": raw.team_max_joined_override,
        "members_override": raw.team_max_members_override,
        "owned_count": owned_n,
        "joined_count": joined_n,
        "current_team_id": current,
        "teams": teams,
        "pending_invites": pending_invites,
        "outgoing_requests": outgoing_requests,
        "incoming_join_requests": incoming_join_requests,
    }))
}

async fn get_context(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Value>> {
    if let Some((view_team_id, _)) = claims.team_view_scope() {
        let row: Option<(String, i64)> = sqlx::query_as(&state.db.format_query(
            "SELECT t.name, \
                    (SELECT COUNT(*) FROM user_team_members mm WHERE mm.team_id = t.id AND mm.status = 1) \
             FROM user_teams t WHERE t.id = ? AND t.status = 1",
        ))
        .bind(view_team_id)
        .fetch_optional(&state.db.pool)
        .await?;
        let Some((name, member_count)) = row else {
            return Err(AppError::Unauthorized);
        };
        return Ok(Json(json!({
            "team_enabled": true,
            "current_team_id": view_team_id,
            "see_all": false,
            "team_view_readonly": true,
            "owned_count": 0,
            "joined_count": 1,
            "teams": [team_json(view_team_id, &name, 0, "", "", 0, 0, member_count, 0)],
            "pending_invites": [],
            "outgoing_requests": [],
            "incoming_join_requests": [],
        })));
    }
    let view = log_view(&state, &claims.sub).await?;
    let mut body = list_for_user(&state, &claims.sub).await?;
    if let Some(obj) = body.as_object_mut() {
        obj.insert("current_team_id".to_string(), json!(view.team_id));
        obj.insert("see_all".to_string(), json!(view.see_all));
    }
    Ok(Json(body))
}

#[derive(Deserialize)]
struct ContextBody {
    team_id: i64,
}

/// 切换个人/团队空间后同步对齐既有「创作中心2026」专用密钥的 team_id 并驱逐鉴权缓存，
/// 消除切换空间后、前端异步刷新 `/dedicated-token` 前短暂窗口内的旧归属误判（不触碰 is_active）。
async fn sync_dedicated_token_team(state: &AppState, user_id: &str, team_id: i64) -> AppResult<()> {
    let rows: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "UPDATE api_tokens SET team_id = ? \
         WHERE user_id = ? AND only_playground_2026 = 1 AND name = ? AND COALESCE(team_id, 0) <> ? \
         RETURNING id, token_key",
    ))
    .bind(team_id)
    .bind(user_id)
    .bind(crate::api::tokens::DEDICATED_TOKEN_NAME)
    .bind(team_id)
    .fetch_all(&state.db.pool)
    .await?;
    for (token_id, token_key) in rows {
        state.quota_memory.invalidate_token(token_id);
        crate::relay::relay_settings::invalidate_api_token_key(&token_key);
    }
    Ok(())
}

async fn set_context(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(body): Json<ContextBody>,
) -> AppResult<Json<Value>> {
    if body.team_id <= 0 {
        sqlx::query(&state.db.format_query(
            "UPDATE users SET current_team_id = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(&claims.sub)
        .execute(&state.db.pool)
        .await?;
        sync_dedicated_token_team(&state, &claims.sub, 0).await?;
        return get_context(State(state), Extension(claims)).await;
    }
    let limits = load_limits(&state, &claims.sub).await?;
    if !limits.enabled {
        return Err(AppError::Forbidden("当前等级未开启团队功能".to_string()));
    }
    let role: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT m.role FROM user_team_members m \
         JOIN user_teams t ON t.id = m.team_id \
         WHERE m.team_id = ? AND m.user_id = ? AND m.status = 1 AND t.status = 1",
    ))
    .bind(body.team_id)
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?;
    if role.is_none() {
        return Err(AppError::Forbidden("你不在这个团队里".to_string()));
    }
    sqlx::query(&state.db.format_query(
        "UPDATE users SET current_team_id = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(body.team_id)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;
    sync_dedicated_token_team(&state, &claims.sub, body.team_id).await?;
    get_context(State(state), Extension(claims)).await
}

async fn list_mine(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Value>> {
    Ok(Json(list_for_user(&state, &claims.sub).await?))
}

#[derive(Deserialize)]
struct CreateBody {
    name: String,
}

async fn create_team(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(body): Json<CreateBody>,
) -> AppResult<Json<Value>> {
    let limits = load_limits(&state, &claims.sub).await?;
    if !limits.enabled {
        return Err(AppError::Forbidden("当前等级未开启团队功能".to_string()));
    }
    // 创建团队须满足站点手机/邮箱强制绑定策略（管理员与仅提示策略豁免），防止未绑定账号自建单人团绕过绑定限制
    crate::api::tokens::ensure_system_token_bind_policy(&state, &claims.sub).await?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 32 {
        return Err(AppError::BadRequest("团队名称需要 1 到 32 个字".to_string()));
    }
    let code = new_code();
    let link_code = new_distinct_code(&code);
    let mut tx = state.db.pool.begin().await?;
    let locked_user: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM users WHERE id = ? FOR UPDATE",
    ))
    .bind(&claims.sub)
    .fetch_optional(&mut *tx)
    .await?;
    if locked_user.is_none() {
        return Err(AppError::NotFound("用户不存在".to_string()));
    }
    let owned_now: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM user_teams WHERE owner_user_id = ? AND status = 1",
    ))
    .bind(&claims.sub)
    .fetch_one(&mut *tx)
    .await?;
    if owned_now >= limits.max_owned {
        return Err(AppError::BadRequest(format!(
            "最多创建 {} 个团队",
            limits.max_owned
        )));
    }
    let id: i64 = sqlx::query_scalar(&state.db.format_query(
        "INSERT INTO user_teams (name, owner_user_id, invite_code, invite_link_code) VALUES (?, ?, ?, ?) RETURNING id",
    ))
    .bind(name)
    .bind(&claims.sub)
    .bind(&code)
    .bind(&link_code)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(&state.db.format_query(
        "INSERT INTO user_team_members (team_id, user_id, role, status) VALUES (?, ?, 1, 1)",
    ))
    .bind(id)
    .bind(&claims.sub)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "id": id,
        "name": name,
        "invite_code": code,
        "invite_link_code": link_code,
        "join_approval": 0,
        "link_join_approval": 0,
    })))
}

async fn rename_team(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(body): Json<CreateBody>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 32 {
        return Err(AppError::BadRequest("团队名称需要 1 到 32 个字".to_string()));
    }
    sqlx::query(&state.db.format_query(
        "UPDATE user_teams SET name = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND status = 1",
    ))
    .bind(name)
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({ "id": id, "name": name })))
}

async fn get_team(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    if let Some((view_team_id, _)) = claims.team_view_scope() {
        if id != view_team_id {
            return Err(AppError::Forbidden("无权查看其他团队".to_string()));
        }
    }
    cleanup_expired_declined_invites(&state).await;
    let role: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT role FROM user_team_members WHERE team_id = ? AND user_id = ? AND status = 1",
    ))
    .bind(id)
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(raw_role) = role else {
        return Err(AppError::Forbidden("你不在这个团队里".to_string()));
    };
    // 「查看成员空间」只读视角强制按普通成员视角展示，避免暴露创建者管理项与邀请码
    let role = if claims.team_view_scope().is_some() {
        0
    } else {
        raw_role
    };
    let team = team_row(&state, id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let link_code = if role == 1 {
        ensure_team_link_code(&state, id, &team.invite_code, &team.invite_link_code).await?
    } else {
        String::new()
    };
    let owner_td =
        crate::api::date_helper::resolve_user_timedisplay_name(&state.db, &team.owner_user_id).await;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&owner_td);
    #[derive(sqlx::FromRow)]
    struct MemberRow {
        user_id: String,
        uid: String,
        name: String,
        role: i64,
        daily_quota_limit: f64,
        weekly_quota_limit: f64,
        monthly_quota_limit: f64,
        daily_quota_used: f64,
        weekly_quota_used: f64,
        monthly_quota_used: f64,
        last_reset_day: String,
        last_reset_week: String,
        last_reset_month: String,
        model_limit_mode: i64,
        allowed_models: String,
    }
    let members: Vec<MemberRow> = sqlx::query_as(&state.db.format_query(
        "SELECT u.id AS user_id, u.uid, COALESCE(NULLIF(u.nickname, ''), u.username) AS name, m.role, \
                COALESCE(m.daily_quota_limit, -1.0) AS daily_quota_limit, \
                COALESCE(m.weekly_quota_limit, -1.0) AS weekly_quota_limit, \
                COALESCE(m.monthly_quota_limit, -1.0) AS monthly_quota_limit, \
                COALESCE(m.daily_quota_used, 0.0) AS daily_quota_used, \
                COALESCE(m.weekly_quota_used, 0.0) AS weekly_quota_used, \
                COALESCE(m.monthly_quota_used, 0.0) AS monthly_quota_used, \
                COALESCE(m.last_reset_day, '') AS last_reset_day, \
                COALESCE(m.last_reset_week, '') AS last_reset_week, \
                COALESCE(m.last_reset_month, '') AS last_reset_month, \
                COALESCE(m.model_limit_mode, 0::BIGINT) AS model_limit_mode, \
                COALESCE(m.allowed_models, '[]') AS allowed_models \
         FROM user_team_members m JOIN users u ON u.id = m.user_id \
         WHERE m.team_id = ? AND m.status = 1 ORDER BY m.role DESC, m.id ASC",
    ))
    .bind(id)
    .fetch_all(&state.db.pool)
    .await?;
    let smtp_ready = smtp_ready(&state).await;

    let (invited_users, join_requests) = if role == 1 {
        type InviteRow = (
            i64,
            String,
            String,
            String,
            String,
            String,
            i64,
            String,
            String,
            i64,
        );
        let inv_rows: Vec<InviteRow> = sqlx::query_as(&state.db.format_query(
            "SELECT i.id, i.target_user_id, COALESCE(u.uid, ''), \
                    COALESCE(NULLIF(u.nickname, ''), NULLIF(u.username, ''), NULLIF(i.email, ''), '站内用户'), \
                    i.email, i.channel, i.status, \
                    i.created_at::text, i.updated_at::text, \
                    GREATEST(0::BIGINT, CEIL(EXTRACT(EPOCH FROM ((i.updated_at + INTERVAL '3 days') - CURRENT_TIMESTAMP)) / 3600.0)::BIGINT) \
             FROM user_team_invites i \
             LEFT JOIN users u ON u.id = i.target_user_id \
             WHERE i.team_id = ? \
               AND i.kind = 'invite' \
               AND ( \
                   i.status = 1 \
                   OR (i.status = 2 AND i.updated_at >= CURRENT_TIMESTAMP - INTERVAL '3 days') \
                   OR (i.status = 3 AND EXISTS ( \
                       SELECT 1 FROM user_team_members m \
                       WHERE m.team_id = i.team_id AND m.user_id = i.target_user_id AND m.status = 1 \
                   )) \
               ) \
             ORDER BY CASE i.status WHEN 1 THEN 0 WHEN 2 THEN 1 ELSE 2 END, i.updated_at DESC, i.id DESC",
        ))
        .bind(id)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();

        let invited: Vec<Value> = inv_rows
            .into_iter()
            .map(|r| {
                let status_str = match r.6 {
                    1 => "pending",
                    2 => "declined",
                    _ => "joined",
                };
                json!({
                    "id": r.0,
                    "user_id": r.1,
                    "uid": r.2,
                    "name": r.3,
                    "email": r.4,
                    "channel": if r.5 == "email" { "email" } else { "uid" },
                    "status": status_str,
                    "created_at": r.7,
                    "updated_at": r.8,
                    "remain_hours": r.9,
                })
            })
            .collect();

        let req_rows: Vec<(i64, String, String, String, String, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT i.id, i.target_user_id, COALESCE(u.uid, ''), \
                    COALESCE(NULLIF(u.nickname, ''), u.username), \
                    i.channel, i.updated_at::text \
             FROM user_team_invites i \
             JOIN users u ON u.id = i.target_user_id \
             WHERE i.team_id = ? \
               AND i.kind = 'request' \
               AND i.status = 1 \
               AND NOT EXISTS ( \
                   SELECT 1 FROM user_team_members m \
                   WHERE m.team_id = i.team_id AND m.user_id = i.target_user_id AND m.status = 1 \
               ) \
             ORDER BY i.updated_at DESC, i.id DESC",
        ))
        .bind(id)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();

        let requests: Vec<Value> = req_rows
            .into_iter()
            .map(|r| {
                json!({
                    "id": r.0,
                    "user_id": r.1,
                    "uid": r.2,
                    "name": r.3,
                    "channel": if r.4 == "link" { "link" } else { "code" },
                    "created_at": r.5,
                })
            })
            .collect();

        (invited, requests)
    } else {
        (Vec::new(), Vec::new())
    };

    let owner_limits = load_limits(&state, &team.owner_user_id).await?;
    let team_allowed_models = if team.model_limit_enabled == 1 {
        crate::relay::proxy::team_wallet::parse_allowed_models_json(&team.allowed_models)
    } else {
        Vec::new()
    };
    let team_allowed_set: std::collections::HashSet<&str> = if team.model_limit_enabled == 1 {
        team_allowed_models.iter().map(String::as_str).collect()
    } else {
        std::collections::HashSet::new()
    };
    let owner_name = members
        .iter()
        .find(|m| m.role == 1)
        .map(|m| m.name.clone())
        .unwrap_or_default();

    Ok(Json(json!({
        "id": id,
        "name": team.name,
        "owner_name": owner_name,
        "role": if role == 1 { "owner" } else { "member" },
        "max_members": owner_limits.max_members,
        "invite_code": if role == 1 { team.invite_code } else { String::new() },
        "invite_link_code": link_code,
        "join_approval": if role == 1 { team.join_approval } else { 0 },
        "link_join_approval": if role == 1 { team.link_join_approval } else { 0 },
        "model_limit_enabled": team.model_limit_enabled,
        "allowed_models": team_allowed_models,
        "email_invite": role == 1 && smtp_ready,
        "invited_users": invited_users,
        "join_requests": join_requests,
        "members": members.into_iter().map(|m| {
            let day_used = if m.last_reset_day == now_day { crate::money::round_money(m.daily_quota_used) } else { 0.0 };
            let week_used = if m.last_reset_week == now_week { crate::money::round_money(m.weekly_quota_used) } else { 0.0 };
            let month_used = if m.last_reset_month == now_month { crate::money::round_money(m.monthly_quota_used) } else { 0.0 };
            let member_mode = if m.model_limit_mode == 1 { 1 } else { 0 };
            let mut member_models = if member_mode == 1 {
                crate::relay::proxy::team_wallet::parse_allowed_models_json(&m.allowed_models)
            } else {
                Vec::new()
            };
            if team.model_limit_enabled == 1 && member_mode == 1 {
                member_models.retain(|mid| team_allowed_set.contains(mid.as_str()));
            }
            json!({
                "user_id": m.user_id,
                "uid": m.uid,
                "name": m.name,
                "role": if m.role == 1 { "owner" } else { "member" },
                "daily_quota_limit": m.daily_quota_limit,
                "weekly_quota_limit": m.weekly_quota_limit,
                "monthly_quota_limit": m.monthly_quota_limit,
                "daily_quota_used": day_used,
                "weekly_quota_used": week_used,
                "monthly_quota_used": month_used,
                "model_limit_mode": member_mode,
                "allowed_models": member_models,
            })
        }).collect::<Vec<_>>(),
    })))
}

async fn load_smtp(state: &Arc<AppState>) -> AppResult<crate::models::settings::SMTPSettings> {
    crate::api::settings::get_setting(
        state,
        "smtp_settings",
        crate::api::settings::default_smtp_settings(),
    )
    .await
}

async fn smtp_ready(state: &Arc<AppState>) -> bool {
    match load_smtp(state).await {
        Ok(s) => !s.host.trim().is_empty() && !s.from_address.trim().is_empty(),
        Err(_) => false,
    }
}

fn sanitize_origin(origin: Option<&str>) -> Option<String> {
    let raw = origin?.trim().trim_end_matches('/');
    if !(raw.starts_with("http://") || raw.starts_with("https://")) || raw.len() > 160 {
        return None;
    }
    if raw
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '\\'))
    {
        return None;
    }
    Some(raw.to_string())
}

/// 原子激活或写入普通成员记录（保留既有周期额度上限与当期已用值，防退团重进洗白限额），在事务锁下校验团队人数上限并同步收敛邀请/申请状态。
async fn upsert_active_member(
    state: &AppState,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    team_id: i64,
    user_id: &str,
) -> AppResult<()> {
    let owner_id: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT owner_user_id FROM user_teams WHERE id = ? AND status = 1 FOR UPDATE",
    ))
    .bind(team_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(owner_id) = owner_id else {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    };
    let existing: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT status FROM user_team_members WHERE team_id = ? AND user_id = ? ORDER BY id DESC LIMIT 1",
    ))
    .bind(team_id)
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    if existing == Some(1) {
        return Err(AppError::BadRequest("已经在这个团队里".to_string()));
    }
    let owner_limits = load_limits(state, &owner_id).await?;
    if owner_limits.max_members >= 0 {
        if owner_limits.max_members <= 1 {
            return Err(AppError::BadRequest("该团队不可邀请其他成员".to_string()));
        }
        let active_count: i64 = sqlx::query_scalar(&state.db.format_query(
            "SELECT COUNT(*) FROM user_team_members WHERE team_id = ? AND status = 1",
        ))
        .bind(team_id)
        .fetch_one(&mut **tx)
        .await?;
        if active_count >= owner_limits.max_members {
            return Err(AppError::BadRequest(format!(
                "该团队人数已达上限（最多 {} 人）",
                owner_limits.max_members
            )));
        }
    }
    if existing.is_some() {
        sqlx::query(&state.db.format_query(
            "UPDATE user_team_members SET status = 1, role = 0 WHERE team_id = ? AND user_id = ?",
        ))
        .bind(team_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    } else {
        sqlx::query(&state.db.format_query(
            "INSERT INTO user_team_members (team_id, user_id, role, status) VALUES (?, ?, 0, 1)",
        ))
        .bind(team_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    }
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'request'",
    ))
    .bind(team_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(&state.db.format_query(
        "UPDATE user_team_invites \
         SET status = 3, updated_at = CURRENT_TIMESTAMP \
         WHERE id = ( \
             SELECT id FROM user_team_invites \
             WHERE team_id = ? AND target_user_id = ? AND kind = 'invite' \
             ORDER BY id DESC LIMIT 1 \
         )",
    ))
    .bind(team_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'invite' AND status <> 3",
    ))
    .bind(team_id)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(Deserialize)]
struct JoinModeBody {
    target: Option<String>,
    mode: Option<i64>,
    join_approval: Option<i64>,
    link_join_approval: Option<i64>,
}

async fn update_join_mode(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(body): Json<JoinModeBody>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    let team = team_row(&state, id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let cur_code_mode = team.join_approval;
    let cur_link_mode = team.link_join_approval;
    let norm = |v: i64| -> i64 { if v == 1 { 1 } else { 0 } };
    let target = body.target.as_deref().map(str::trim);
    let next_code_mode = match target {
        Some(t) if t.eq_ignore_ascii_case("code") => {
            body.mode.or(body.join_approval).map(norm).unwrap_or(cur_code_mode)
        }
        Some(t) if t.eq_ignore_ascii_case("link") => {
            body.join_approval.map(norm).unwrap_or(cur_code_mode)
        }
        _ => body.join_approval.map(norm).unwrap_or(cur_code_mode),
    };
    let next_link_mode = match target {
        Some(t) if t.eq_ignore_ascii_case("link") => {
            body.mode.or(body.link_join_approval).map(norm).unwrap_or(cur_link_mode)
        }
        Some(t) if t.eq_ignore_ascii_case("code") => {
            body.link_join_approval.map(norm).unwrap_or(cur_link_mode)
        }
        _ => body.link_join_approval.map(norm).unwrap_or(cur_link_mode),
    };
    sqlx::query(&state.db.format_query(
        "UPDATE user_teams \
         SET join_approval = ?, link_join_approval = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND status = 1",
    ))
    .bind(next_code_mode)
    .bind(next_link_mode)
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({
        "id": id,
        "join_approval": next_code_mode,
        "link_join_approval": next_link_mode,
    })))
}

#[derive(Deserialize, Default)]
struct RotateInviteBody {
    target: Option<String>,
}

async fn rotate_invite(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    body: Option<Json<RotateInviteBody>>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    let team = team_row(&state, id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let cur_code = team.invite_code;
    let cur_link = ensure_team_link_code(&state, id, &cur_code, &team.invite_link_code).await?;
    let target = body
        .as_ref()
        .and_then(|b| b.target.as_deref())
        .map(str::trim)
        .unwrap_or("link");
    let (next_code, next_link) = if target.eq_ignore_ascii_case("code") {
        (new_distinct_code(&cur_link), cur_link)
    } else {
        (cur_code.clone(), new_distinct_code(&cur_code))
    };
    sqlx::query(&state.db.format_query(
        "UPDATE user_teams \
         SET invite_code = ?, invite_link_code = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND status = 1",
    ))
    .bind(&next_code)
    .bind(&next_link)
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({
        "invite_code": next_code,
        "invite_link_code": next_link,
    })))
}

async fn send_member_invite_inner(
    state: &Arc<AppState>,
    team_id: i64,
    caller_id: &str,
    method: &str,
    target_raw: &str,
    origin: Option<&str>,
) -> AppResult<Value> {
    require_owner(state, team_id, caller_id).await?;
    cleanup_expired_declined_invites(state).await;
    let team = team_row(state, team_id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let owner_limits = load_limits(state, &team.owner_user_id).await?;
    if owner_limits.max_members >= 0 {
        if owner_limits.max_members <= 1 {
            return Err(AppError::BadRequest("当前等级不可邀请其他成员".to_string()));
        }
        let active_count: i64 = sqlx::query_scalar(&state.db.format_query(
            "SELECT COUNT(*) FROM user_team_members WHERE team_id = ? AND status = 1",
        ))
        .bind(team_id)
        .fetch_one(&state.db.pool)
        .await?;
        if active_count >= owner_limits.max_members {
            return Err(AppError::BadRequest(format!(
                "团队人数已达上限（{} / {}）",
                active_count, owner_limits.max_members
            )));
        }
    }
    let team_name = team.name;

    let is_auto = method.is_empty() || method.eq_ignore_ascii_case("auto");
    let is_email_input = if is_auto {
        target_raw.trim().contains('@')
    } else {
        method.eq_ignore_ascii_case("email")
    };
    let send_mail = if is_email_input {
        let ready = smtp_ready(state).await;
        if !is_auto && !ready {
            return Err(AppError::BadRequest(
                "站点暂未配置发信邮箱，请使用用户 UID 邀请".to_string(),
            ));
        }
        ready
    } else {
        false
    };

    let (target_id, target_name, target_uid, email_to_save) = if is_email_input {
        let email = target_raw.trim().to_lowercase();
        if !email.contains('@') || email.ends_with("@tokensbyte.local") {
            return Err(AppError::BadRequest("邮箱格式不正确".to_string()));
        }
        let found: Option<(String, String, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT id, COALESCE(NULLIF(nickname, ''), username), COALESCE(uid, '') \
             FROM users \
             WHERE lower(email) = ? AND role = 'user' AND COALESCE(is_active, 1) = 1 \
             LIMIT 1",
        ))
        .bind(&email)
        .fetch_optional(&state.db.pool)
        .await?;
        let Some((uid_db, name_db, short_uid)) = found else {
            return Err(AppError::BadRequest("该邮箱尚未注册站内可用账号".to_string()));
        };
        (uid_db, name_db, short_uid, email)
    } else {
        let raw = target_raw.trim();
        let cleaned = raw
            .strip_prefix("UID:")
            .or_else(|| raw.strip_prefix("uid:"))
            .or_else(|| raw.strip_prefix("UID"))
            .or_else(|| raw.strip_prefix("uid"))
            .or_else(|| raw.strip_prefix('#'))
            .unwrap_or(raw)
            .trim();
        if cleaned.is_empty() {
            return Err(AppError::BadRequest("请输入用户 UID".to_string()));
        }
        let found: Option<(String, String, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT id, COALESCE(NULLIF(nickname, ''), username), COALESCE(uid, '') \
             FROM users \
             WHERE (uid = ? OR lower(username) = lower(?)) AND role = 'user' AND COALESCE(is_active, 1) = 1 \
             ORDER BY CASE WHEN uid = ? THEN 0 ELSE 1 END \
             LIMIT 1",
        ))
        .bind(cleaned)
        .bind(raw)
        .bind(cleaned)
        .fetch_optional(&state.db.pool)
        .await?;
        let Some((uid_db, name_db, short_uid)) = found else {
            return Err(AppError::BadRequest("未找到该 UID 对应的站内用户".to_string()));
        };
        (uid_db, name_db, short_uid, String::new())
    };

    if target_id == caller_id {
        return Err(AppError::BadRequest("不能邀请自己".to_string()));
    }
    let already_in: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM user_team_members WHERE team_id = ? AND user_id = ? AND status = 1)",
    ))
    .bind(team_id)
    .bind(&target_id)
    .fetch_one(&state.db.pool)
    .await?;
    if already_in {
        return Err(AppError::BadRequest("该用户已经在此团队中".to_string()));
    }

    let channel = if send_mail { "email" } else { "uid" };

    // 若该用户正好已通过邀请码提交了待审加入申请，创建者主动邀请视为双方达成一致，若名额允许直接批准入团
    let has_pending_req: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'request' AND status = 1)",
    ))
    .bind(team_id)
    .bind(&target_id)
    .fetch_one(&state.db.pool)
    .await?;
    if has_pending_req {
        let target_limits = load_limits(state, &target_id).await?;
        if target_limits.enabled {
            let mut tx = state.db.pool.begin().await?;
            let _locked: Option<String> = sqlx::query_scalar(&state.db.format_query(
                "SELECT id FROM users WHERE id = ? FOR UPDATE",
            ))
            .bind(&target_id)
            .fetch_optional(&mut *tx)
            .await?;
            let joined_now: i64 = sqlx::query_scalar(&state.db.format_query(
                "SELECT COUNT(*) FROM user_team_members WHERE user_id = ? AND role = 0 AND status = 1",
            ))
            .bind(&target_id)
            .fetch_one(&mut *tx)
            .await?;
            if joined_now < target_limits.max_joined {
                let existing_inv: Option<i64> = sqlx::query_scalar(&state.db.format_query(
                    "SELECT id FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'invite' ORDER BY id DESC LIMIT 1",
                ))
                .bind(team_id)
                .bind(&target_id)
                .fetch_optional(&mut *tx)
                .await?;
                if existing_inv.is_none() {
                    sqlx::query(&state.db.format_query(
                        "INSERT INTO user_team_invites (team_id, code, email, target_user_id, kind, channel, status, created_by) \
                         VALUES (?, '', ?, ?, 'invite', ?, 3, ?)",
                    ))
                    .bind(team_id)
                    .bind(&email_to_save)
                    .bind(&target_id)
                    .bind(channel)
                    .bind(caller_id)
                    .execute(&mut *tx)
                    .await?;
                }
                upsert_active_member(state, &mut tx, team_id, &target_id).await?;
                tx.commit().await?;
                crate::relay::proxy::team_wallet::invalidate_member_quota(team_id, &target_id);
                return Ok(json!({
                    "success": true,
                    "auto_joined": true,
                    "target_name": target_name,
                    "target_uid": target_uid,
                }));
            }
        }
    }

    let code = new_code();
    if send_mail {
        let smtp = load_smtp(state).await?;
        let mailer = crate::services::email::EmailService::new(&smtp)?;
        let link = match sanitize_origin(origin) {
            Some(base) => format!("{base}/teams/join?code={code}"),
            None => format!("/teams/join?code={code}"),
        };
        mailer
            .send_team_invite(&email_to_save, &team_name, &link)
            .await?;
    }

    let existing_inv: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'invite' ORDER BY id DESC LIMIT 1",
    ))
    .bind(team_id)
    .bind(&target_id)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some(inv_id) = existing_inv {
        sqlx::query(&state.db.format_query(
            "UPDATE user_team_invites \
             SET code = ?, email = ?, channel = ?, status = 1, created_by = ?, \
                 created_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        ))
        .bind(&code)
        .bind(&email_to_save)
        .bind(channel)
        .bind(caller_id)
        .bind(inv_id)
        .execute(&state.db.pool)
        .await?;
        sqlx::query(&state.db.format_query(
            "DELETE FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'invite' AND id <> ?",
        ))
        .bind(team_id)
        .bind(&target_id)
        .bind(inv_id)
        .execute(&state.db.pool)
        .await?;
    } else {
        sqlx::query(&state.db.format_query(
            "INSERT INTO user_team_invites (team_id, code, email, target_user_id, kind, channel, status, created_by, created_at, updated_at) \
             VALUES (?, ?, ?, ?, 'invite', ?, 1, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        ))
        .bind(team_id)
        .bind(&code)
        .bind(&email_to_save)
        .bind(&target_id)
        .bind(channel)
        .bind(caller_id)
        .execute(&state.db.pool)
        .await?;
    }

    Ok(json!({
        "success": true,
        "auto_joined": false,
        "channel": channel,
        "target_name": target_name,
        "target_uid": target_uid,
    }))
}

#[derive(Deserialize)]
struct InviteMemberBody {
    #[serde(default)]
    method: String,
    target: String,
    origin: Option<String>,
}

async fn invite_member(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(body): Json<InviteMemberBody>,
) -> AppResult<Json<Value>> {
    let res = send_member_invite_inner(
        &state,
        id,
        &claims.sub,
        body.method.trim(),
        &body.target,
        body.origin.as_deref(),
    )
    .await?;
    Ok(Json(res))
}

#[derive(Deserialize)]
struct EmailBody {
    email: String,
    origin: Option<String>,
}

async fn invite_email(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(body): Json<EmailBody>,
) -> AppResult<Json<Value>> {
    let res = send_member_invite_inner(
        &state,
        id,
        &claims.sub,
        "email",
        &body.email,
        body.origin.as_deref(),
    )
    .await?;
    Ok(Json(res))
}

#[derive(Deserialize)]
struct InviteUserBody {
    identifier: String,
}

async fn invite_user(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(body): Json<InviteUserBody>,
) -> AppResult<Json<Value>> {
    let res = send_member_invite_inner(&state, id, &claims.sub, "uid", &body.identifier, None).await?;
    Ok(Json(res))
}

#[derive(Deserialize, Default)]
struct ResendInviteBody {
    origin: Option<String>,
}

async fn resend_invite(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, invite_id)): Path<(i64, i64)>,
    body: Option<Json<ResendInviteBody>>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    let row: Option<(String, String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT i.target_user_id, i.channel, i.email, COALESCE(u.uid, '') \
         FROM user_team_invites i \
         LEFT JOIN users u ON u.id = i.target_user_id \
         WHERE i.id = ? AND i.team_id = ? AND i.kind = 'invite'",
    ))
    .bind(invite_id)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some((_target_id, channel, email, uid)) = row else {
        return Err(AppError::NotFound("该邀请记录不存在或已过期清理".to_string()));
    };
    let origin = body.as_ref().and_then(|b| b.origin.as_deref());
    let use_email = channel == "email" && !email.trim().is_empty() && smtp_ready(&state).await;
    let res = if use_email {
        send_member_invite_inner(&state, id, &claims.sub, "email", &email, origin).await?
    } else {
        if uid.trim().is_empty() {
            return Err(AppError::BadRequest("无法定位受邀用户的 UID".to_string()));
        }
        send_member_invite_inner(&state, id, &claims.sub, "uid", &uid, origin).await?
    };
    Ok(Json(res))
}

async fn cancel_invite(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, invite_id)): Path<(i64, i64)>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE id = ? AND team_id = ? AND kind = 'invite' AND status IN (1, 2)",
    ))
    .bind(invite_id)
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({ "success": true })))
}

async fn approve_join_request(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, request_id)): Path<(i64, i64)>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    let team = team_row(&state, id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let mut tx = state.db.pool.begin().await?;
    let target_user_id: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT target_user_id FROM user_team_invites \
         WHERE id = ? AND team_id = ? AND kind = 'request' AND status = 1 FOR UPDATE",
    ))
    .bind(request_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(target_user_id) = target_user_id else {
        return Err(AppError::NotFound("入团申请不存在或已处理".to_string()));
    };
    let locked_user: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM users WHERE id = ? AND COALESCE(is_active, 1) = 1 FOR UPDATE",
    ))
    .bind(&target_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if locked_user.is_none() {
        return Err(AppError::BadRequest("申请人账号不存在或已停用".to_string()));
    }
    let target_limits = load_limits(&state, &target_user_id).await?;
    if !target_limits.enabled {
        return Err(AppError::BadRequest("该用户当前等级未开启团队功能，无法加入".to_string()));
    }
    let joined_now: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM user_team_members WHERE user_id = ? AND role = 0 AND status = 1",
    ))
    .bind(&target_user_id)
    .fetch_one(&mut *tx)
    .await?;
    if joined_now >= target_limits.max_joined {
        return Err(AppError::BadRequest("该用户加入的团队数量已达上限".to_string()));
    }
    upsert_active_member(&state, &mut tx, id, &target_user_id).await?;
    tx.commit().await?;
    crate::relay::proxy::team_wallet::invalidate_member_quota(id, &target_user_id);
    Ok(Json(json!({ "success": true })))
}

async fn reject_join_request(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, request_id)): Path<(i64, i64)>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE id = ? AND team_id = ? AND kind = 'request' AND status = 1",
    ))
    .bind(request_id)
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({ "success": true })))
}

async fn decline_invite(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(invite_id): Path<i64>,
) -> AppResult<Json<Value>> {
    sqlx::query(&state.db.format_query(
        "UPDATE user_team_invites \
         SET status = 2, updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND target_user_id = ? AND kind = 'invite' AND status = 1",
    ))
    .bind(invite_id)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({ "success": true })))
}

async fn cancel_my_join_request(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(request_id): Path<i64>,
) -> AppResult<Json<Value>> {
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE id = ? AND target_user_id = ? AND kind = 'request' AND status = 1",
    ))
    .bind(request_id)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({ "success": true })))
}

#[derive(Deserialize)]
struct PreviewQuery {
    code: Option<String>,
}

async fn resolve_join_blocked_reason(state: &AppState, user_id: &str) -> AppResult<Option<String>> {
    let limits = load_limits(state, user_id).await?;
    if !limits.enabled {
        return Ok(Some("当前等级未开启团队功能".to_string()));
    }
    let joined_now = count_joined(state, user_id).await?;
    if joined_now >= limits.max_joined {
        return Ok(Some(format!("最多加入 {} 个团队", limits.max_joined)));
    }
    Ok(None)
}

async fn join_preview_public(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PreviewQuery>,
) -> AppResult<Json<Value>> {
    let code = query.code.unwrap_or_default().trim().to_lowercase();
    if code.is_empty() || code.len() > 64 {
        return Ok(Json(json!({
            "valid": false,
            "message": "邀请码或邀请链接已失效",
        })));
    }

    // 1. 匹配有效定向邀请（仅返回团队名、创建者昵称，不暴露受邀人邮箱或 UID）
    let direct: Option<(String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT t.name, \
                COALESCE(NULLIF(u.nickname, ''), NULLIF(u.username, ''), '团队创建者') \
         FROM user_team_invites i \
         JOIN user_teams t ON t.id = i.team_id \
         LEFT JOIN users u ON u.id = t.owner_user_id \
         WHERE lower(i.code) = ? AND i.kind = 'invite' AND i.status = 1 AND t.status = 1 \
         ORDER BY i.id DESC LIMIT 1",
    ))
    .bind(&code)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some((team_name, owner_name)) = direct {
        return Ok(Json(json!({
            "valid": true,
            "kind": "direct_invite",
            "team_name": team_name,
            "owner_name": owner_name,
            "join_approval": 0,
        })));
    }

    // 2. 匹配团队邀请码或邀请链接专属令牌
    type PublicTeamRow = (String, String, String, i64, i64, String);
    let public_team: Option<PublicTeamRow> = sqlx::query_as(&state.db.format_query(
        "SELECT t.name, t.invite_code, COALESCE(t.invite_link_code, ''), \
                COALESCE(t.join_approval, 0), COALESCE(t.link_join_approval, 0), \
                COALESCE(NULLIF(u.nickname, ''), NULLIF(u.username, ''), '团队创建者') \
         FROM user_teams t \
         LEFT JOIN users u ON u.id = t.owner_user_id \
         WHERE t.status = 1 \
           AND (lower(t.invite_code) = ? OR (t.invite_link_code <> '' AND lower(t.invite_link_code) = ?)) \
         LIMIT 1",
    ))
    .bind(&code)
    .bind(&code)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((
        team_name,
        team_invite_code,
        team_link_code,
        join_approval,
        link_join_approval,
        owner_name,
    )) = public_team
    else {
        return Ok(Json(json!({
            "valid": false,
            "message": "邀请码或邀请链接已失效",
        })));
    };

    let matched_link = !team_link_code.is_empty()
        && team_link_code.eq_ignore_ascii_case(&code)
        && !team_invite_code.eq_ignore_ascii_case(&code);
    let effective_approval = if matched_link {
        link_join_approval
    } else {
        join_approval
    };

    Ok(Json(json!({
        "valid": true,
        "kind": if matched_link { "team_link" } else { "team_code" },
        "team_name": team_name,
        "owner_name": owner_name,
        "join_approval": effective_approval,
    })))
}

async fn join_preview(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<PreviewQuery>,
) -> AppResult<Json<Value>> {
    let code = query.code.unwrap_or_default().trim().to_lowercase();
    if code.is_empty() {
        return Ok(Json(json!({ "valid": false, "message": "邀请码不能为空" })));
    }

    // 1. 先匹配创建者定向发送的专属邀请码（邮件或 UID 邀请）
    let direct: Option<(i64, i64, String, String, String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT i.id, t.id, t.name, t.owner_user_id, i.target_user_id, i.email, \
                COALESCE(NULLIF(u.nickname, ''), NULLIF(u.username, ''), '团队创建者') \
         FROM user_team_invites i \
         JOIN user_teams t ON t.id = i.team_id \
         LEFT JOIN users u ON u.id = t.owner_user_id \
         WHERE lower(i.code) = ? AND i.kind = 'invite' AND i.status = 1 AND t.status = 1 \
         ORDER BY i.id DESC LIMIT 1",
    ))
    .bind(&code)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some((invite_id, team_id, team_name, owner_id, target_uid, locked_email, owner_name)) = direct {
        if !target_uid.is_empty() && target_uid != claims.sub {
            return Ok(Json(json!({
                "valid": false,
                "account_mismatch": true,
                "message": "该专属邀请仅限被邀请账号本人使用",
            })));
        }
        if !locked_email.is_empty() {
            let mine: String = sqlx::query_scalar(&state.db.format_query(
                "SELECT lower(COALESCE(email, '')) FROM users WHERE id = ?",
            ))
            .bind(&claims.sub)
            .fetch_one(&state.db.pool)
            .await
            .unwrap_or_default();
            if mine != locked_email.trim().to_lowercase() {
                return Ok(Json(json!({
                    "valid": false,
                    "account_mismatch": true,
                    "message": "该邮件邀请仅限对应注册邮箱账号使用",
                })));
            }
        }
        let already_member: bool = sqlx::query_scalar(&state.db.format_query(
            "SELECT EXISTS(SELECT 1 FROM user_team_members WHERE team_id = ? AND user_id = ? AND status = 1)",
        ))
        .bind(team_id)
        .bind(&claims.sub)
        .fetch_one(&state.db.pool)
        .await?;
        let is_owner = owner_id == claims.sub;
        let blocked_reason = if !already_member && !is_owner {
            resolve_join_blocked_reason(&state, &claims.sub).await?
        } else {
            None
        };
        return Ok(Json(json!({
            "valid": true,
            "kind": "direct_invite",
            "invite_id": invite_id,
            "team_id": team_id,
            "team_name": team_name,
            "owner_name": owner_name,
            "join_approval": 0,
            "already_member": already_member,
            "is_owner": is_owner,
            "has_pending_request": false,
            "blocked_reason": blocked_reason,
        })));
    }

    // 2. 匹配团队邀请码（invite_code）或成员邀请链接专属令牌（invite_link_code），分别按各自审核配置判定
    type PreviewTeamRow = (i64, String, String, String, String, i64, i64, String);
    let public_team: Option<PreviewTeamRow> = sqlx::query_as(&state.db.format_query(
        "SELECT t.id, t.name, t.owner_user_id, t.invite_code, COALESCE(t.invite_link_code, ''), \
                COALESCE(t.join_approval, 0), COALESCE(t.link_join_approval, 0), \
                COALESCE(NULLIF(u.nickname, ''), NULLIF(u.username, ''), '团队创建者') \
         FROM user_teams t \
         LEFT JOIN users u ON u.id = t.owner_user_id \
         WHERE t.status = 1 \
           AND (lower(t.invite_code) = ? OR (t.invite_link_code <> '' AND lower(t.invite_link_code) = ?)) \
         LIMIT 1",
    ))
    .bind(&code)
    .bind(&code)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((
        team_id,
        team_name,
        owner_id,
        team_invite_code,
        team_link_code,
        join_approval,
        link_join_approval,
        owner_name,
    )) = public_team
    else {
        return Ok(Json(json!({
            "valid": false,
            "message": "邀请码或邀请链接已失效",
        })));
    };
    let matched_link = !team_link_code.is_empty()
        && team_link_code.eq_ignore_ascii_case(&code)
        && !team_invite_code.eq_ignore_ascii_case(&code);
    let effective_approval = if matched_link {
        link_join_approval
    } else {
        join_approval
    };
    let preview_kind = if matched_link { "team_link" } else { "team_code" };

    let (already_member, has_direct_invite, has_pending_request): (bool, bool, bool) = sqlx::query_as(&state.db.format_query(
        "SELECT \
            EXISTS(SELECT 1 FROM user_team_members WHERE team_id = ? AND user_id = ? AND status = 1), \
            EXISTS(SELECT 1 FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'invite' AND status = 1), \
            EXISTS(SELECT 1 FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'request' AND status = 1)",
    ))
    .bind(team_id)
    .bind(&claims.sub)
    .bind(team_id)
    .bind(&claims.sub)
    .bind(team_id)
    .bind(&claims.sub)
    .fetch_one(&state.db.pool)
    .await?;

    let is_owner = owner_id == claims.sub;
    let blocked_reason = if !already_member && !is_owner && !has_pending_request {
        resolve_join_blocked_reason(&state, &claims.sub).await?
    } else {
        None
    };

    Ok(Json(json!({
        "valid": true,
        "kind": preview_kind,
        "invite_id": 0,
        "team_id": team_id,
        "team_name": team_name,
        "owner_name": owner_name,
        "join_approval": if has_direct_invite { 0 } else { effective_approval },
        "already_member": already_member,
        "is_owner": is_owner,
        "has_pending_request": has_pending_request,
        "blocked_reason": blocked_reason,
    })))
}

#[derive(Deserialize)]
struct JoinBody {
    code: String,
}

async fn join_team(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(body): Json<JoinBody>,
) -> AppResult<Json<Value>> {
    let limits = load_limits(&state, &claims.sub).await?;
    if !limits.enabled {
        return Err(AppError::Forbidden("当前等级未开启团队功能".to_string()));
    }
    let code = body.code.trim().to_lowercase();
    if code.is_empty() {
        return Err(AppError::BadRequest("请输入邀请码".to_string()));
    }
    let mut tx = state.db.pool.begin().await?;
    let locked_user: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM users WHERE id = ? FOR UPDATE",
    ))
    .bind(&claims.sub)
    .fetch_optional(&mut *tx)
    .await?;
    if locked_user.is_none() {
        return Err(AppError::NotFound("用户不存在".to_string()));
    }
    let joined_now: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM user_team_members WHERE user_id = ? AND role = 0 AND status = 1",
    ))
    .bind(&claims.sub)
    .fetch_one(&mut *tx)
    .await?;
    if joined_now >= limits.max_joined {
        return Err(AppError::BadRequest(format!(
            "最多加入 {} 个团队",
            limits.max_joined
        )));
    }

    // 1. 先检查是否为创建者定向发出的邀请码（此类邀请已经过创建者发起，本人接受即直接入团）
    let direct_inv: Option<(i64, String, String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT t.id, t.name, t.owner_user_id, i.target_user_id, i.email \
         FROM user_team_invites i \
         JOIN user_teams t ON t.id = i.team_id \
         WHERE lower(i.code) = ? AND i.kind = 'invite' AND i.status = 1 AND t.status = 1 \
         ORDER BY i.id DESC LIMIT 1",
    ))
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some((team_id, name, owner_id, target_uid, locked_email)) = direct_inv {
        if owner_id == claims.sub {
            return Err(AppError::BadRequest("创建者不用再加入自己的团队".to_string()));
        }
        if !target_uid.is_empty() && target_uid != claims.sub {
            return Err(AppError::Forbidden("该邀请仅限被邀请用户本人接受".to_string()));
        }
        if !locked_email.is_empty() {
            let mine: String = sqlx::query_scalar(&state.db.format_query(
                "SELECT lower(COALESCE(email, '')) FROM users WHERE id = ?",
            ))
            .bind(&claims.sub)
            .fetch_one(&mut *tx)
            .await
            .unwrap_or_default();
            if mine != locked_email.trim().to_lowercase() {
                return Err(AppError::Forbidden("这个邀请只发给指定邮箱".to_string()));
            }
        }
        upsert_active_member(&state, &mut tx, team_id, &claims.sub).await?;
        tx.commit().await?;
        crate::relay::proxy::team_wallet::invalidate_member_quota(team_id, &claims.sub);
        return Ok(Json(json!({
            "id": team_id,
            "name": name,
            "joined": true,
            "status": "joined",
        })));
    }

    // 2. 匹配团队邀请码（join_approval）或成员邀请链接专属令牌（link_join_approval）
    type JoinPublicRow = (i64, String, String, String, String, i64, i64);
    let public_team: Option<JoinPublicRow> = sqlx::query_as(&state.db.format_query(
        "SELECT id, name, owner_user_id, invite_code, COALESCE(invite_link_code, ''), \
                COALESCE(join_approval, 0), COALESCE(link_join_approval, 0) \
         FROM user_teams \
         WHERE status = 1 \
           AND (lower(invite_code) = ? OR (invite_link_code <> '' AND lower(invite_link_code) = ?)) \
         LIMIT 1",
    ))
    .bind(&code)
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((
        team_id,
        name,
        owner_id,
        team_invite_code,
        team_link_code,
        join_approval,
        link_join_approval,
    )) = public_team
    else {
        return Err(AppError::BadRequest("邀请码或邀请链接无效".to_string()));
    };
    if owner_id == claims.sub {
        return Err(AppError::BadRequest("创建者不用再加入自己的团队".to_string()));
    }
    let already_member: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM user_team_members WHERE team_id = ? AND user_id = ? AND status = 1)",
    ))
    .bind(team_id)
    .bind(&claims.sub)
    .fetch_one(&mut *tx)
    .await?;
    if already_member {
        return Err(AppError::BadRequest("你已经在这个团队里".to_string()));
    }

    let matched_link = !team_link_code.is_empty()
        && team_link_code.eq_ignore_ascii_case(&code)
        && !team_invite_code.eq_ignore_ascii_case(&code);
    let (req_channel, effective_approval) = if matched_link {
        ("link", link_join_approval)
    } else {
        ("code", join_approval)
    };

    // 若创建者此前已主动向该用户发出过有效定向邀请，无需重复审核，直接入团
    let has_direct_invite: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'invite' AND status = 1)",
    ))
    .bind(team_id)
    .bind(&claims.sub)
    .fetch_one(&mut *tx)
    .await?;

    if effective_approval == 0 || has_direct_invite {
        upsert_active_member(&state, &mut tx, team_id, &claims.sub).await?;
        tx.commit().await?;
        crate::relay::proxy::team_wallet::invalidate_member_quota(team_id, &claims.sub);
        return Ok(Json(json!({
            "id": team_id,
            "name": name,
            "joined": true,
            "status": "joined",
        })));
    }

    // effective_approval == 1：先校验团队人数上限，未满时写入或刷新待创建者审核的入团申请
    let owner_limits = load_limits(&state, &owner_id).await?;
    if owner_limits.max_members >= 0 {
        if owner_limits.max_members <= 1 {
            return Err(AppError::BadRequest("该团队不可加入其他成员".to_string()));
        }
        let active_count: i64 = sqlx::query_scalar(&state.db.format_query(
            "SELECT COUNT(*) FROM user_team_members WHERE team_id = ? AND status = 1",
        ))
        .bind(team_id)
        .fetch_one(&mut *tx)
        .await?;
        if active_count >= owner_limits.max_members {
            return Err(AppError::BadRequest(format!(
                "该团队人数已满（最多 {} 人）",
                owner_limits.max_members
            )));
        }
    }
    let existing_req: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'request' ORDER BY id DESC LIMIT 1",
    ))
    .bind(team_id)
    .bind(&claims.sub)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(req_id) = existing_req {
        sqlx::query(&state.db.format_query(
            "UPDATE user_team_invites \
             SET status = 1, channel = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        ))
        .bind(req_channel)
        .bind(req_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(&state.db.format_query(
            "DELETE FROM user_team_invites WHERE team_id = ? AND target_user_id = ? AND kind = 'request' AND id <> ?",
        ))
        .bind(team_id)
        .bind(&claims.sub)
        .bind(req_id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(&state.db.format_query(
            "INSERT INTO user_team_invites (team_id, code, email, target_user_id, kind, channel, status, created_by, created_at, updated_at) \
             VALUES (?, '', '', ?, 'request', ?, 1, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        ))
        .bind(team_id)
        .bind(&claims.sub)
        .bind(req_channel)
        .bind(&claims.sub)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(Json(json!({
        "id": team_id,
        "name": name,
        "joined": false,
        "status": "pending_approval",
    })))
}

#[derive(Deserialize)]
struct UpdateMemberQuotaBody {
    daily_quota_limit: Option<f64>,
    weekly_quota_limit: Option<f64>,
    monthly_quota_limit: Option<f64>,
}

fn normalize_member_limit(val: Option<f64>, label: &str) -> AppResult<f64> {
    let Some(v) = val else {
        return Ok(-1.0);
    };
    if !v.is_finite() {
        return Err(AppError::BadRequest(format!("{label} 数值无效")));
    }
    if v < 0.0 {
        return Ok(-1.0);
    }
    Ok(crate::money::round_money(v))
}

async fn update_member_quota(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, user_id)): Path<(i64, String)>,
    Json(body): Json<UpdateMemberQuotaBody>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    let daily_limit = normalize_member_limit(body.daily_quota_limit, "日限额")?;
    let weekly_limit = normalize_member_limit(body.weekly_quota_limit, "周限额")?;
    let monthly_limit = normalize_member_limit(body.monthly_quota_limit, "月限额")?;
    let res = sqlx::query(&state.db.format_query(
        "UPDATE user_team_members \
         SET daily_quota_limit = ?, weekly_quota_limit = ?, monthly_quota_limit = ? \
         WHERE team_id = ? AND user_id = ? AND status = 1",
    ))
    .bind(daily_limit)
    .bind(weekly_limit)
    .bind(monthly_limit)
    .bind(id)
    .bind(&user_id)
    .execute(&state.db.pool)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("该成员不在当前团队中".to_string()));
    }
    crate::relay::proxy::team_wallet::invalidate_member_quota(id, &user_id);
    Ok(Json(json!({
        "success": true,
        "daily_quota_limit": daily_limit,
        "weekly_quota_limit": weekly_limit,
        "monthly_quota_limit": monthly_limit,
    })))
}

#[derive(Deserialize)]
struct UpdateTeamModelsBody {
    model_limit_enabled: i64,
    allowed_models: Option<Vec<String>>,
}

async fn update_team_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(body): Json<UpdateTeamModelsBody>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    let team = team_row(&state, id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let enabled = if body.model_limit_enabled == 1 { 1 } else { 0 };
    // 切换为「全部模型支持（不限模型）」时清空静态白名单，确保后续站点上架/更新新模型直接放行且无历史残留
    let next_models = if enabled == 1 {
        match body.allowed_models {
            Some(list) => crate::relay::proxy::team_wallet::normalize_allowed_models(&list),
            None => crate::relay::proxy::team_wallet::parse_allowed_models_json(&team.allowed_models),
        }
    } else {
        Vec::new()
    };
    let models_json = serde_json::to_string(&next_models).unwrap_or_else(|_| "[]".to_string());

    let mut tx = state.db.pool.begin().await?;
    sqlx::query(&state.db.format_query(
        "UPDATE user_teams \
         SET model_limit_enabled = ?, allowed_models = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND status = 1",
    ))
    .bind(enabled)
    .bind(&models_json)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    // 收敛历史 mode = 2 成员为跟随团队模型（0），并在开启团队模型限制时同步裁剪成员已选模型不越界
    sqlx::query(&state.db.format_query(
        "UPDATE user_team_members SET model_limit_mode = 0, allowed_models = '[]' \
         WHERE team_id = ? AND model_limit_mode <> 1 AND model_limit_mode <> 0",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?;

    if enabled == 1 {
        let team_set: std::collections::HashSet<&str> =
            next_models.iter().map(String::as_str).collect();
        let custom_rows: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT id, COALESCE(allowed_models, '[]') FROM user_team_members \
             WHERE team_id = ? AND model_limit_mode = 1",
        ))
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        for (member_row_id, raw_json) in custom_rows {
            let parsed = crate::relay::proxy::team_wallet::parse_allowed_models_json(&raw_json);
            let filtered: Vec<String> = parsed
                .iter()
                .filter(|m| team_set.contains(m.as_str()))
                .cloned()
                .collect();
            if filtered.len() != parsed.len() {
                let next_json =
                    serde_json::to_string(&filtered).unwrap_or_else(|_| "[]".to_string());
                sqlx::query(&state.db.format_query(
                    "UPDATE user_team_members SET allowed_models = ? WHERE id = ?",
                ))
                .bind(&next_json)
                .bind(member_row_id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;

    Ok(Json(json!({
        "success": true,
        "model_limit_enabled": enabled,
        "allowed_models": next_models,
    })))
}

#[derive(Deserialize)]
struct UpdateMemberModelsBody {
    model_limit_mode: i64,
    allowed_models: Option<Vec<String>>,
}

async fn update_member_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, user_id)): Path<(i64, String)>,
    Json(body): Json<UpdateMemberModelsBody>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    if !(0..=2).contains(&body.model_limit_mode) {
        return Err(AppError::BadRequest("成员模型权限模式无效".to_string()));
    }
    let team = team_row(&state, id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let existing: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT COALESCE(allowed_models, '[]') FROM user_team_members \
         WHERE team_id = ? AND user_id = ? AND status = 1",
    ))
    .bind(id)
    .bind(&user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(existing_json) = existing else {
        return Err(AppError::NotFound("该成员不在当前团队中".to_string()));
    };
    let save_mode = if body.model_limit_mode == 1 { 1 } else { 0 };
    let mut next_models = if save_mode == 1 {
        match &body.allowed_models {
            Some(list) => crate::relay::proxy::team_wallet::normalize_allowed_models(list),
            None => crate::relay::proxy::team_wallet::parse_allowed_models_json(&existing_json),
        }
    } else {
        Vec::new()
    };
    if save_mode == 1 && team.model_limit_enabled == 1 {
        let team_allowed =
            crate::relay::proxy::team_wallet::parse_allowed_models_json(&team.allowed_models);
        let team_set: std::collections::HashSet<&str> =
            team_allowed.iter().map(String::as_str).collect();
        if body.allowed_models.is_some()
            && next_models.iter().any(|m| !team_set.contains(m.as_str()))
        {
            return Err(AppError::BadRequest(
                "成员指定模型不能超出团队模型已选择的范围".to_string(),
            ));
        }
        next_models.retain(|m| team_set.contains(m.as_str()));
    }
    let models_json = serde_json::to_string(&next_models).unwrap_or_else(|_| "[]".to_string());
    sqlx::query(&state.db.format_query(
        "UPDATE user_team_members \
         SET model_limit_mode = ?, allowed_models = ? \
         WHERE team_id = ? AND user_id = ? AND status = 1",
    ))
    .bind(save_mode)
    .bind(&models_json)
    .bind(id)
    .bind(&user_id)
    .execute(&state.db.pool)
    .await?;
    Ok(Json(json!({
        "success": true,
        "model_limit_mode": save_mode,
        "allowed_models": next_models,
    })))
}

async fn get_team_available_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;

    let (user_group, level_id) =
        crate::relay::proxy::team_wallet::resolve_user_group_and_level_id(&state.db, &claims.sub)
            .await?;
    let ug_str = format!("\"{}\"", user_group);
    let level_id_str = level_id.to_string();
    let level_str = format!("\"{}\"", level_id_str);

    let all_active_channels =
        crate::relay::router::get_cached_active_channels(&state.db).await?;
    let usable_channels: Vec<&crate::models::Channel> = all_active_channels
        .iter()
        .filter(|c| {
            if !c.matches_user_group(&ug_str, &level_str) {
                return false;
            }
            let excludes = c.get_exclude_user_groups();
            !excludes.contains(&user_group) && !excludes.contains(&level_id_str)
        })
        .collect();

    let has_wildcard_channel = usable_channels
        .iter()
        .any(|c| c.models.trim().contains("\"*\""));
    let (supported_mids, supported_model_ids) = if has_wildcard_channel {
        (
            std::collections::HashSet::new(),
            std::collections::HashSet::new(),
        )
    } else {
        let mut mids = std::collections::HashSet::new();
        let mut model_ids = std::collections::HashSet::new();
        for c in &usable_channels {
            for m in c.get_models() {
                mids.insert(m.clone());
                model_ids.insert(m);
            }
            for key in c.get_model_mapping().keys() {
                model_ids.insert(key.clone());
            }
        }
        (mids, model_ids)
    };

    let is_pg2026_enabled =
        crate::api::plugins::is_plugin_enabled(&state, "playground_2026").await;
    let is_mp_enabled = crate::api::plugins::is_plugin_enabled(&state, "model_marketplace").await;
    let viewer =
        crate::api::plugins::marketplace_viewer_for_user_id(&state, &claims.sub).await;
    let mp_configs = if is_mp_enabled || is_pg2026_enabled {
        crate::api::plugins::load_plugin_configs_pub(&state, "model_marketplace")
            .await
            .unwrap_or_default()
    } else {
        std::collections::HashMap::new()
    };
    let is_blacklist = mp_configs
        .get("mp_display_mode")
        .map(String::as_str)
        .unwrap_or("blacklist")
        == "blacklist";
    let admin_open_all = crate::api::plugins::mp_admin_open_all(&mp_configs);
    let open_all_level_ids = crate::api::plugins::mp_open_all_level_ids(&mp_configs);
    let global_priority_mode = crate::api::plugins::mp_priority_mode(&mp_configs);

    let (pg2026_configs, pg2026_viewer) = if is_pg2026_enabled {
        let cfgs = crate::api::plugins::load_plugin_configs_pub(&state, "playground_2026")
            .await
            .unwrap_or_default();
        let pv =
            crate::api::plugins::manager::playground::load_pg2026_viewer(&state, &claims.sub).await;
        (cfgs, pv)
    } else {
        (std::collections::HashMap::new(), None)
    };
    #[cfg(feature = "plugin_volcengine_enhance")]
    let volc_enhance_on =
        crate::api::plugins::is_plugin_enabled(&state, "volcengine_enhance").await;

    #[derive(sqlx::FromRow)]
    struct AvailModelRow {
        id: i64,
        mid: String,
        library_mid: Option<String>,
        model_id: String,
        name: String,
        logo: Option<String>,
        type_name: String,
        provider_name: String,
        provider_logo: String,
    }
    let rows: Vec<AvailModelRow> = sqlx::query_as(&state.db.format_query(
        "SELECT m.id, m.mid, m.library_mid, m.model_id, m.name, m.logo, \
                COALESCE(mt.name, '') AS type_name, \
                COALESCE(mp.name, '') AS provider_name, \
                COALESCE(mp.logo, '') AS provider_logo \
         FROM models m \
         LEFT JOIN model_types mt ON m.type_id = mt.id \
         LEFT JOIN model_providers mp ON m.provider_id = mp.id \
         WHERE m.is_active = 1 AND m.is_listed = 1 \
         ORDER BY m.sort_order DESC, m.id ASC",
    ))
    .fetch_all(&state.db.pool)
    .await?;

    let mut out: Vec<Value> = Vec::new();
    let mut index_by_model_id: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();

    for r in rows {
        if r.model_id.trim().is_empty() {
            continue;
        }
        #[cfg(feature = "plugin_volcengine_enhance")]
        let is_volc_preset = crate::api::plugins::is_volc_preset_mid(&r.mid)
            || crate::api::plugins::is_volc_preset_mid(&r.model_id)
            || r.library_mid
                .as_deref()
                .is_some_and(crate::api::plugins::is_volc_preset_mid);
        #[cfg(feature = "plugin_volcengine_enhance")]
        if !volc_enhance_on && is_volc_preset {
            continue;
        }
        #[cfg(feature = "plugin_volcengine_enhance")]
        let include_pg_image_tool = is_pg2026_enabled
            && volc_enhance_on
            && (crate::api::plugins::is_image_tool_mid(&r.mid)
                || crate::api::plugins::is_image_tool_mid(&r.model_id)
                || r.library_mid
                    .as_deref()
                    .is_some_and(crate::api::plugins::is_image_tool_mid));
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        let include_pg_image_tool = false;
        #[cfg(feature = "plugin_volcengine_enhance")]
        let is_volc_mediakit = volc_enhance_on && is_volc_preset;
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        let is_volc_mediakit = false;

        let channel_supported = has_wildcard_channel
            || supported_mids.contains(&r.mid)
            || supported_model_ids.contains(&r.model_id)
            || r.library_mid
                .as_deref()
                .is_some_and(|lm| supported_mids.contains(lm));
        if !channel_supported && !include_pg_image_tool {
            continue;
        }

        let eval_mp_visible = || {
            let config_key = format!("mp_model_id_{}", r.id);
            let model_conf: Value = mp_configs
                .get(&config_key)
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or_else(|| json!({}));
            let level_ids = crate::api::plugins::parse_mp_level_ids(&model_conf);
            let level_mode = crate::api::plugins::parse_mp_level_mode(&model_conf);
            let is_enabled = crate::api::plugins::mp_enabled(&model_conf, is_blacklist);
            let model_priority =
                crate::api::plugins::parse_mp_model_priority_mode(&model_conf)
                    .unwrap_or(global_priority_mode);
            crate::api::plugins::mp_visible_to_with_priority(
                is_enabled,
                &level_ids,
                level_mode,
                viewer,
                admin_open_all,
                open_all_level_ids.as_deref(),
                model_priority,
            )
        };
        let mut mp_rule_cached: Option<bool> = None;
        let mut get_mp_rule = || *mp_rule_cached.get_or_insert_with(&eval_mp_visible);

        let mp_visible_for_api =
            !is_mp_enabled || include_pg_image_tool || is_volc_mediakit || get_mp_rule();

        let in_pg2026 = if !is_pg2026_enabled {
            false
        } else if include_pg_image_tool {
            true
        } else {
            crate::api::plugins::manager::playground::lookup_pg2026_model_config(
                &pg2026_configs,
                r.id,
                &r.mid,
            )
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .is_some_and(|pg_conf| {
                if !pg_conf
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    return false;
                }
                let display_mode =
                    crate::api::plugins::manager::playground::pg2026_parse_display_mode(&pg_conf);
                let mp_vis_for_pg = if display_mode
                    == crate::api::plugins::manager::playground::Pg2026DisplayMode::FollowMarketplace
                    && !is_volc_mediakit
                {
                    get_mp_rule()
                } else {
                    true
                };
                crate::api::plugins::manager::playground::pg2026_is_conf_visible_to_viewer(
                    &pg_conf,
                    is_volc_mediakit,
                    mp_vis_for_pg,
                    pg2026_viewer.as_ref(),
                )
            })
        };

        if !mp_visible_for_api && !in_pg2026 {
            continue;
        }

        let effective_logo = r
            .logo
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let p = r.provider_logo.trim();
                (!p.is_empty()).then_some(p)
            })
            .map(str::to_string);

        if let Some(&idx) = index_by_model_id.get(&r.model_id) {
            if let Some(obj) = out[idx].as_object_mut() {
                if in_pg2026 {
                    obj.insert("in_playground_2026".to_string(), json!(true));
                }
                let cur_empty = obj
                    .get("logo")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true);
                if cur_empty {
                    if let Some(ref lg) = effective_logo {
                        obj.insert("logo".to_string(), json!(lg));
                    }
                }
            }
            continue;
        }
        index_by_model_id.insert(r.model_id.clone(), out.len());
        out.push(json!({
            "model_id": r.model_id,
            "mid": r.mid,
            "name": r.name,
            "logo": effective_logo,
            "provider_logo": r.provider_logo,
            "type_name": r.type_name,
            "provider_name": r.provider_name,
            "in_playground_2026": in_pg2026,
        }));
    }

    Ok(Json(json!({ "models": out })))
}

async fn assert_no_inflight<'e, E>(state: &AppState, executor: E, team_id: i64) -> AppResult<()>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let n: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*) FROM logs WHERE team_id = ? AND team_id > 0 AND status_code IN (0, 200) AND is_completed = 0",
    ))
    .bind(team_id)
    .fetch_one(executor)
    .await?;
    if n > 0 {
        return Err(AppError::BadRequest("团队还有进行中的调用，等结束后再解散".to_string()));
    }
    Ok(())
}

#[derive(Deserialize, Default)]
struct DisbandTeamBody {
    /// 团队创作中心2026内容处理方式：`delete`（默认，异步硬删除）| `transfer`（归并复制到创建者主账号个人空间）
    #[serde(default)]
    content_action: Option<String>,
}

async fn disband_team(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    body: Option<Json<DisbandTeamBody>>,
) -> AppResult<Json<Value>> {
    let raw_action = body
        .and_then(|Json(b)| b.content_action)
        .unwrap_or_else(|| "delete".to_string());
    let content_action = match raw_action.trim() {
        "" | "delete" => "delete",
        "transfer" => "transfer",
        _ => {
            return Err(AppError::BadRequest(
                "无效的团队内容处理方式，仅支持 delete 或 transfer".to_string(),
            ));
        }
    };

    require_owner(&state, id, &claims.sub).await?;
    let mut tx = state.db.pool.begin().await?;
    let status: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT status FROM user_teams WHERE id = ? AND status = 1 FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if status.is_none() {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    assert_no_inflight(&state, &mut *tx, id).await?;

    // 若创建者选择将团队创作内容复制到主账号，在标记解散（status = 0）前于同一事务内原子迁移至个人空间（team_id = 0），
    // 防止后台已解散团队硬删协程发生竞态误删。
    #[cfg(feature = "commercial_plugins")]
    if content_action == "transfer" {
        crate::api::plugins::playground_2026::transfer_team_content_to_owner(
            &state,
            &mut tx,
            id,
            &claims.sub,
        )
        .await?;
    }

    sqlx::query(&state.db.format_query(
        "UPDATE user_teams SET status = 0, invite_code = '', invite_link_code = '', updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(&state.db.format_query(
        "UPDATE user_team_members SET status = 0 WHERE team_id = ?",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE team_id = ?",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(&state.db.format_query(
        "UPDATE users SET current_team_id = 0 WHERE current_team_id = ?",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    // 仅禁用团队普通密钥；每用户唯一的「创作中心2026」专用密钥归位个人空间（team_id = 0）且不改写用户原有启停开关
    let disabled_rows: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "UPDATE api_tokens SET is_active = 0, updated_at = CURRENT_TIMESTAMP \
         WHERE team_id = ? AND NOT (COALESCE(only_playground_2026, 0) = 1 AND name = ?) \
         RETURNING id, token_key",
    ))
    .bind(id)
    .bind(crate::api::tokens::DEDICATED_TOKEN_NAME)
    .fetch_all(&mut *tx)
    .await?;
    let rebound_rows: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "UPDATE api_tokens SET team_id = 0, updated_at = CURRENT_TIMESTAMP \
         WHERE team_id = ? AND COALESCE(only_playground_2026, 0) = 1 AND name = ? \
         RETURNING id, token_key",
    ))
    .bind(id)
    .bind(crate::api::tokens::DEDICATED_TOKEN_NAME)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    for (token_id, key) in disabled_rows.iter().chain(rebound_rows.iter()) {
        state.quota_memory.invalidate_token(*token_id);
        crate::relay::relay_settings::invalidate_api_token_key(key);
    }
    crate::relay::proxy::team_wallet::invalidate_team(id);
    // 异步分批硬删除该已解散团队残留的创作中心2026数据与云端文件（delete 清理全部内容；transfer 仅清理软删残留与成员收藏夹壳）
    #[cfg(feature = "commercial_plugins")]
    crate::api::plugins::playground_2026::spawn_purge_disbanded_team_content(state.clone());
    Ok(Json(json!({
        "success": true,
        "content_action": content_action,
    })))
}

async fn deactivate_member_tokens(state: &AppState, team_id: i64, user_id: &str) -> AppResult<()> {
    // 仅停用该成员在该团队的普通密钥；其全局唯一的「创作中心2026」专用密钥归位个人空间（team_id = 0）且保持原有 is_active
    let disabled_rows: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "UPDATE api_tokens SET is_active = 0, updated_at = CURRENT_TIMESTAMP \
         WHERE team_id = ? AND user_id = ? AND NOT (COALESCE(only_playground_2026, 0) = 1 AND name = ?) \
         RETURNING id, token_key",
    ))
    .bind(team_id)
    .bind(user_id)
    .bind(crate::api::tokens::DEDICATED_TOKEN_NAME)
    .fetch_all(&state.db.pool)
    .await?;
    let rebound_rows: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "UPDATE api_tokens SET team_id = 0, updated_at = CURRENT_TIMESTAMP \
         WHERE team_id = ? AND user_id = ? AND COALESCE(only_playground_2026, 0) = 1 AND name = ? \
         RETURNING id, token_key",
    ))
    .bind(team_id)
    .bind(user_id)
    .bind(crate::api::tokens::DEDICATED_TOKEN_NAME)
    .fetch_all(&state.db.pool)
    .await?;
    sqlx::query(&state.db.format_query(
        "UPDATE users SET current_team_id = 0 WHERE id = ? AND current_team_id = ?",
    ))
    .bind(user_id)
    .bind(team_id)
    .execute(&state.db.pool)
    .await?;
    for (token_id, key) in disabled_rows.iter().chain(rebound_rows.iter()) {
        state.quota_memory.invalidate_token(*token_id);
        crate::relay::relay_settings::invalidate_api_token_key(key);
    }
    Ok(())
}

async fn leave_team(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let role: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT role FROM user_team_members WHERE team_id = ? AND user_id = ? AND status = 1",
    ))
    .bind(id)
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(role) = role else {
        return Err(AppError::BadRequest("你不在这个团队里".to_string()));
    };
    if role == 1 {
        return Err(AppError::BadRequest("创建者不能退出，请解散团队".to_string()));
    }
    sqlx::query(&state.db.format_query(
        "UPDATE user_team_members SET status = 0 WHERE team_id = ? AND user_id = ?",
    ))
    .bind(id)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE team_id = ? AND target_user_id = ?",
    ))
    .bind(id)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;
    deactivate_member_tokens(&state, id, &claims.sub).await?;
    crate::relay::proxy::team_wallet::invalidate_member_quota(id, &claims.sub);
    Ok(Json(json!({ "success": true })))
}

async fn remove_member(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, user_id)): Path<(i64, String)>,
) -> AppResult<Json<Value>> {
    require_owner(&state, id, &claims.sub).await?;
    if user_id == claims.sub {
        return Err(AppError::BadRequest("创建者不能移除自己".to_string()));
    }
    sqlx::query(&state.db.format_query(
        "UPDATE user_team_members SET status = 0 WHERE team_id = ? AND user_id = ? AND role = 0",
    ))
    .bind(id)
    .bind(&user_id)
    .execute(&state.db.pool)
    .await?;
    sqlx::query(&state.db.format_query(
        "DELETE FROM user_team_invites WHERE team_id = ? AND target_user_id = ?",
    ))
    .bind(id)
    .bind(&user_id)
    .execute(&state.db.pool)
    .await?;
    deactivate_member_tokens(&state, id, &user_id).await?;
    crate::relay::proxy::team_wallet::invalidate_member_quota(id, &user_id);
    Ok(Json(json!({ "success": true })))
}

/// 团队创建者签发「查看成员空间」只读视角会话令牌（严格锁定到该团队与该成员，不改动成员当前空间状态）
async fn create_member_view_session(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path((id, user_id)): Path<(i64, String)>,
) -> AppResult<Json<Value>> {
    if claims.team_view_scope().is_some() {
        return Err(AppError::Forbidden("当前视角不支持该操作".to_string()));
    }
    let limits = load_limits(&state, &claims.sub).await?;
    if !limits.enabled {
        return Err(AppError::Forbidden("当前等级未开启团队功能".to_string()));
    }
    require_owner(&state, id, &claims.sub).await?;
    if user_id == claims.sub {
        return Err(AppError::BadRequest("创建者本人无需查看自己".to_string()));
    }
    let team = team_row(&state, id).await?;
    if team.status != 1 {
        return Err(AppError::BadRequest("团队已解散".to_string()));
    }
    let target: Option<(String, String, String, String, String)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT u.id, u.uid, u.username, COALESCE(NULLIF(u.nickname, ''), u.username), u.role \
             FROM user_team_members m \
             JOIN users u ON u.id = m.user_id \
             WHERE m.team_id = ? AND m.user_id = ? AND m.status = 1",
        ),
    )
    .bind(id)
    .bind(&user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some((target_id, target_uid, target_username, target_name, target_role)) = target else {
        return Err(AppError::NotFound("该成员不在当前团队中".to_string()));
    };
    if target_role != "user" {
        return Err(AppError::Forbidden("仅支持查看普通成员空间".to_string()));
    }
    let token = auth::create_team_member_view_token(
        &target_id,
        &target_username,
        &target_role,
        id,
        &claims.sub,
        &state.config.jwt_secret,
    )?;
    Ok(Json(json!({
        "token": token,
        "team_id": id,
        "team_name": team.name,
        "member": {
            "user_id": target_id,
            "uid": target_uid,
            "name": target_name,
        },
    })))
}

pub async fn admin_user_teams(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_view(
        &state,
        &claims,
        "users.list|users.admins",
        "当前管理员组无用户团队查看权限",
    )
    .await?;
    let user_id: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM users WHERE id = ? OR uid = ? LIMIT 1",
    ))
    .bind(&id)
    .bind(&id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(user_id) = user_id else {
        return Err(AppError::NotFound("用户不存在".to_string()));
    };
    Ok(Json(list_for_user(&state, &user_id).await?))
}

pub async fn apply_quota_overrides(
    state: &AppState,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    owned: Option<Option<i64>>,
    joined: Option<Option<i64>>,
    members: Option<Option<i64>>,
    enabled: Option<Option<i64>>,
) -> AppResult<()> {
    if let Some(v) = owned {
        let v = v.filter(|n| *n >= 0);
        sqlx::query(&state.db.format_query(
            "UPDATE users SET team_max_owned_override = ? WHERE id = ?",
        ))
        .bind(v)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    }
    if let Some(v) = joined {
        let v = v.filter(|n| *n >= 0);
        sqlx::query(&state.db.format_query(
            "UPDATE users SET team_max_joined_override = ? WHERE id = ?",
        ))
        .bind(v)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    }
    if let Some(v) = members {
        let v = v.filter(|n| *n >= -1);
        sqlx::query(&state.db.format_query(
            "UPDATE users SET team_max_members_override = ? WHERE id = ?",
        ))
        .bind(v)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    }
    if let Some(v) = enabled {
        let v = v.filter(|n| *n == 0 || *n == 1);
        sqlx::query(&state.db.format_query(
            "UPDATE users SET team_enabled_override = ? WHERE id = ?",
        ))
        .bind(v)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// 令牌归属的团队。个人身份返回 0。
pub async fn token_team_id(state: &AppState, user_id: &str) -> AppResult<i64> {
    Ok(log_view(state, user_id).await?.team_id)
}

/// 创建者可以停用别人在自己团队里的密钥。
pub async fn caller_owns_token_team(state: &AppState, caller_id: &str, team_id: i64) -> AppResult<bool> {
    if team_id <= 0 {
        return Ok(false);
    }
    let ok: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM user_teams WHERE id = ? AND owner_user_id = ? AND status = 1)",
    ))
    .bind(team_id)
    .bind(caller_id)
    .fetch_one(&state.db.pool)
    .await?;
    Ok(ok)
}

/// 校验团队密钥修改与重新启用权限：
/// 1. 已解散团队或已退出/被移除成员的团队密钥，严禁任何人（含原归属人与创建者）重新启用；
/// 2. 普通成员操作本人团队密钥时，必须仍在团队中且团队处于启用状态；团队功能关闭时仅允许停用密钥。
pub async fn ensure_team_token_editable(
    state: &AppState,
    team_id: i64,
    token_user_id: &str,
    caller_is_admin: bool,
    caller_owns_team: bool,
    requested_is_active: Option<i64>,
) -> AppResult<()> {
    if team_id <= 0 {
        return Ok(());
    }
    let row: Option<(i64, bool, bool)> = sqlx::query_as(&state.db.format_query(
        "SELECT COALESCE(u.team_enabled_override, ul.team_enabled, 0::BIGINT), \
                EXISTS(SELECT 1 FROM user_teams t WHERE t.id = ? AND t.status = 1), \
                EXISTS(SELECT 1 FROM user_team_members m WHERE m.team_id = ? AND m.user_id = u.id AND m.status = 1) \
         FROM users u \
         LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         WHERE u.id = ?",
    ))
    .bind(team_id)
    .bind(team_id)
    .bind(token_user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((team_enabled, team_active, member_active)) = row else {
        return Err(AppError::NotFound("令牌归属用户不存在".to_string()));
    };
    let only_disabling = requested_is_active == Some(0);
    if !caller_is_admin && !caller_owns_team {
        if !team_active || !member_active {
            return Err(AppError::Forbidden("团队不可用或你已不在团队中".to_string()));
        }
        if team_enabled != 1 && !only_disabling {
            return Err(AppError::Forbidden("当前等级未开启团队功能".to_string()));
        }
    }
    if requested_is_active.is_some_and(|v| v != 0) {
        if !team_active {
            return Err(AppError::BadRequest("团队已解散，无法启用该团队密钥".to_string()));
        }
        if !member_active {
            return Err(AppError::BadRequest("该成员已不在团队中，无法启用其团队密钥".to_string()));
        }
        if team_enabled != 1 {
            return Err(AppError::Forbidden(
                "该成员当前等级未开启团队功能，无法启用团队密钥".to_string(),
            ));
        }
    }
    Ok(())
}
