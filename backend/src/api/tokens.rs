/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{ApiToken, CreateTokenRequest, TokenListResponse, UpdateTokenRequest};
use crate::time_system::DbTs;
use crate::AppState;
use axum::{
    extract::{ConnectInfo, Extension, Path, Query, State},
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct ListTokensQuery {
    #[serde(default)]
    include_playground_2026: i64,
}

pub(crate) fn normalize_token_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("令牌名称不能为空".to_string()));
    }
    if trimmed.chars().count() > 24 {
        return Err(AppError::BadRequest(
            "令牌名称长度不能超过 24 个字符".to_string(),
        ));
    }
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^[\p{L}\p{N}\s_-]+$").unwrap());
    if !re.is_match(trimmed) {
        return Err(AppError::BadRequest("不支持标点符号".to_string()));
    }
    Ok(trimmed.to_string())
}

/// kid = 用户 UID 后 3 位 + 3 位随机数字
pub(crate) fn make_token_kid(user_uid: &str) -> String {
    let uid_suffix: String = user_uid
        .chars()
        .rev()
        .take(3)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let random_part: String = (0..3)
        .map(|_| (b'0' + rand::random::<u8>() % 10) as char)
        .collect();
    format!("{}{}", uid_suffix, random_part)
}

pub const DEDICATED_TOKEN_NAME: &str = "创作中心2026";

pub(crate) fn is_dedicated_token(name: &str, only_playground_2026: i64) -> bool {
    only_playground_2026 == 1 && name == DEDICATED_TOKEN_NAME
}

/// 移动端 App 专用令牌：由 `mobile_app` 插件按用户自动创建，不可删除、不可改配置，只能启用或禁用。
pub const MOBILE_APP_TOKEN_NAME: &str = "移动端APP";

pub(crate) fn is_mobile_app_token(name: &str, only_playground_2026: i64) -> bool {
    only_playground_2026 == 1 && name == MOBILE_APP_TOKEN_NAME
}

/// 保留旧版 MCP 令牌名称识别，供商户预扣时复核已授权的令牌作用域。
pub(crate) fn is_mcp_token(name: &str) -> bool {
    name == "MCP服务"
}

/// TKEAPI 模型源运营插件专用密钥：通过 `POST /api/open/v1/tokens` 传 `token_type = "model_source"` 创建，
/// 明文仅在创建或重置时返回一次，仅允许下游「TKEAPI模型源运营」插件出站中继携带专用头调用。
pub const MODEL_SOURCE_TOKEN_NAME: &str = "TKEAPI模型源";
pub const MODEL_SOURCE_RELAY_HEADER: &str = "x-tkeapi-model-source";
pub const TOKEN_TYPE_STANDARD: &str = "standard";
pub const TOKEN_TYPE_MODEL_SOURCE: &str = "model_source";

pub(crate) fn normalize_create_token_type(raw: Option<&str>) -> AppResult<&'static str> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some(TOKEN_TYPE_STANDARD) => Ok(TOKEN_TYPE_STANDARD),
        Some(TOKEN_TYPE_MODEL_SOURCE) => Ok(TOKEN_TYPE_MODEL_SOURCE),
        Some(other) => Err(AppError::BadRequest(format!(
            "不支持的密钥类型 '{other}'，仅支持 standard 或 model_source"
        ))),
    }
}

pub(crate) fn is_model_source_token(name: &str, only_playground_2026: i64, token_type: &str) -> bool {
    token_type == TOKEN_TYPE_MODEL_SOURCE
        || (only_playground_2026 == 1 && name == MODEL_SOURCE_TOKEN_NAME)
}

/// 系统自动维护的不可删除/不可改配置单把锁定令牌（创作中心2026、移动端APP）
pub(crate) fn is_locked_system_token(name: &str, only_playground_2026: i64) -> bool {
    is_dedicated_token(name, only_playground_2026)
        || is_mobile_app_token(name, only_playground_2026)
}

pub(crate) fn is_reserved_token_name(name: &str) -> bool {
    name == DEDICATED_TOKEN_NAME
        || name == MOBILE_APP_TOKEN_NAME
        || name == MODEL_SOURCE_TOKEN_NAME
}

/// 扫描并自动关闭超过 30 天未调用且未手动重新激活的外部通用令牌（`is_active = 1` -> `3`；创作中心与移动端App等受限令牌豁免），不刷新 `updated_at`
pub async fn disable_idle_api_tokens(state: &AppState) {
    let rows: Result<Vec<(i64, String)>, sqlx::Error> = sqlx::query_as(
        r#"UPDATE api_tokens
           SET is_active = $1
           WHERE is_active = $2
             AND COALESCE(only_playground, 0) = 0
             AND COALESCE(only_playground_2026, 0) = 0
             AND GREATEST(COALESCE(last_used_at, created_at), updated_at)
                 < CURRENT_TIMESTAMP - INTERVAL '30 days'
           RETURNING id, token_key"#,
    )
    .bind(crate::models::TOKEN_DISABLED_BY_INACTIVITY)
    .bind(crate::models::TOKEN_ACTIVE)
    .fetch_all(&state.db.pool)
    .await;

    match rows {
        Ok(changed) => {
            for (id, token_key) in &changed {
                state.quota_memory.invalidate_token(*id);
                crate::relay::relay_settings::invalidate_api_token_key(token_key);
            }
        }
        Err(e) => {
            tracing::warn!("[Tokens] 扫描关闭超 30 天未调用令牌失败: {}", e);
        }
    }
}

/// 网关运行期惰性收敛超 30 天未调用令牌：带 DB 时间条件原子 CAS，防止 60s 缓存滞后误关刚调用过的令牌
pub async fn try_lazy_disable_idle_token(state: &AppState, token: &ApiToken) -> bool {
    if token.is_playground_or_mobile_restricted() {
        return false;
    }
    if token.is_active == crate::models::TOKEN_DISABLED_BY_INACTIVITY {
        return true;
    }
    if token.is_active != crate::models::TOKEN_ACTIVE || !token.is_idle_expired() {
        return false;
    }
    crate::relay::relay_settings::invalidate_api_token_key(&token.token_key);
    let updated = sqlx::query(
        r#"UPDATE api_tokens
           SET is_active = $1
           WHERE id = $2
             AND is_active = $3
             AND COALESCE(only_playground, 0) = 0
             AND COALESCE(only_playground_2026, 0) = 0
             AND GREATEST(COALESCE(last_used_at, created_at), updated_at)
                 < CURRENT_TIMESTAMP - INTERVAL '30 days'"#,
    )
    .bind(crate::models::TOKEN_DISABLED_BY_INACTIVITY)
    .bind(token.id)
    .bind(crate::models::TOKEN_ACTIVE)
    .execute(&state.db.pool)
    .await;

    match updated {
        Ok(res) if res.rows_affected() > 0 => {
            state.quota_memory.invalidate_token(token.id);
            true
        }
        Ok(_) => false,
        Err(_) => true,
    }
}

/// 当网关放行请求且缓存 `last_used_at` 为空或距今超过 1 小时，异步合并刷新 `last_used_at`（覆盖 `/v1/models`、查余额、MCP 等只读/0 消费调用）
pub fn touch_token_last_used_if_stale(state: &AppState, token: &ApiToken) {
    if token.id <= 0 {
        return;
    }
    let stale = match token.last_used_at.as_ref().and_then(|ts| ts.to_utc()) {
        Some(last) => (chrono::Utc::now() - last).num_seconds() > 3600,
        None => true,
    };
    if !stale {
        return;
    }
    crate::relay::relay_settings::touch_api_token_cache_last_used(&token.token_key);
    let _ = state
        .billing_ingress
        .try_enqueue(crate::relay::billing_pipeline::ConsumeEvent {
            token_id: token.id,
            amount: 0.0,
            usage_count: 0,
            day: "_touch".to_string(),
            week: String::new(),
            month: String::new(),
        });
}

/// 填充列表/详情的派生视图：当前周期有效已用额度 + `unavailable_reason`（开关开启但网关会拒绝的原因，
/// 欠费与零资金判定走 `money::user_available_funds` + 有效卡券/会员面值探测，与网关同一收口；仅展示用，读失败按正常处理）
pub(crate) async fn enrich_token_period_usage(state: &AppState, tokens: &mut [ApiToken], viewer_id: &str) {
    if tokens.is_empty() {
        return;
    }
    let mut idle_ids: Vec<i64> = Vec::new();
    for token in tokens.iter_mut() {
        // 仅归属人本人查看时顺带惰性停用闲置密钥，避免只读视角或跨账号查看产生写库副作用
        if token.user_id == viewer_id
            && token.is_active == crate::models::TOKEN_ACTIVE
            && token.is_idle_expired()
        {
            token.is_active = crate::models::TOKEN_DISABLED_BY_INACTIVITY;
            idle_ids.push(token.id);
            state.quota_memory.invalidate_token(token.id);
            crate::relay::relay_settings::invalidate_api_token_key(&token.token_key);
        }
    }
    if !idle_ids.is_empty() {
        let _ = sqlx::query(
            r#"UPDATE api_tokens
               SET is_active = $1
               WHERE id = ANY($2)
                 AND is_active = $3
                 AND COALESCE(only_playground, 0) = 0
                 AND COALESCE(only_playground_2026, 0) = 0
                 AND GREATEST(COALESCE(last_used_at, created_at), updated_at)
                     < CURRENT_TIMESTAMP - INTERVAL '30 days'"#,
        )
        .bind(crate::models::TOKEN_DISABLED_BY_INACTIVITY)
        .bind(&idle_ids)
        .bind(crate::models::TOKEN_ACTIVE)
        .execute(&state.db.pool)
        .await;
    }
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let team_ids: Vec<i64> = tokens
        .iter()
        .map(|t| t.team_id)
        .filter(|id| *id > 0)
        .collect::<std::collections::HashSet<i64>>()
        .into_iter()
        .collect();
    let mut team_info_map: std::collections::HashMap<i64, (String, i64)> =
        std::collections::HashMap::new();
    type MemberQuotaRow = (i64, String, i64, f64, f64, f64, f64, f64, f64, String, String, String);
    let mut member_quota_map: std::collections::HashMap<(i64, String), MemberQuotaRow> =
        std::collections::HashMap::new();
    if !team_ids.is_empty() {
        if let Ok(t_rows) = sqlx::query_as::<_, (i64, String, i64)>(
            "SELECT id, owner_user_id, status FROM user_teams WHERE id = ANY($1)",
        )
        .bind(&team_ids)
        .fetch_all(&state.db.pool)
        .await
        {
            for (tid, owner_id, t_status) in t_rows {
                team_info_map.insert(tid, (owner_id, t_status));
            }
        }
        if let Ok(m_rows) = sqlx::query_as::<_, MemberQuotaRow>(
            "SELECT team_id, user_id, role, \
                    daily_quota_limit, weekly_quota_limit, monthly_quota_limit, \
                    daily_quota_used, weekly_quota_used, monthly_quota_used, \
                    last_reset_day, last_reset_week, last_reset_month \
             FROM user_team_members \
             WHERE team_id = ANY($1) AND status = 1",
        )
        .bind(&team_ids)
        .fetch_all(&state.db.pool)
        .await
        {
            for row in m_rows {
                member_quota_map.insert((row.0, row.1.clone()), row);
            }
        }
    }

    let user_ids: Vec<String> = tokens
        .iter()
        .map(|t| t.user_id.as_str())
        .chain(team_info_map.values().map(|(owner_id, _)| owner_id.as_str()))
        .filter(|uid| !uid.is_empty())
        .collect::<std::collections::HashSet<&str>>()
        .into_iter()
        .map(str::to_string)
        .collect();
    let mut user_td_cache: std::collections::HashMap<String, String> =
        std::collections::HashMap::with_capacity(user_ids.len());
    #[cfg(feature = "commercial_plugins")]
    let mkt_enabled =
        crate::api::plugins::marketing_membership::billing::plugin_enabled(state).await;
    #[cfg(not(feature = "commercial_plugins"))]
    let mkt_enabled = false;

    let funds_rows: Result<Vec<(String, f64, f64, f64, Option<String>, bool, bool)>, sqlx::Error> =
        sqlx::query_as(
            r#"SELECT u.id,
                  COALESCE(u.balance, 0),
                  COALESCE(u.gift_balance, 0),
                  COALESCE(u.credit_limit, 0),
                  u.timezone,
                  EXISTS (
                      SELECT 1 FROM user_model_vouchers v
                      WHERE v.user_id = u.id AND v.status = 1 AND v.remaining > 0
                        AND (v.expires_at IS NULL OR v.expires_at > CURRENT_TIMESTAMP)
                  ),
                  EXISTS (
                      SELECT 1 FROM mkt_member_credits c
                      WHERE c.user_id = u.id AND c.status = 'active' AND c.remaining > 0
                        AND (c.expires_at IS NULL OR c.expires_at > CURRENT_TIMESTAMP)
                  )
           FROM users u
           WHERE u.id = ANY($1)"#,
        )
        .bind(&user_ids)
        .fetch_all(&state.db.pool)
        .await;

    let mut arrears_users: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut no_funds_users: std::collections::HashSet<String> = std::collections::HashSet::new();
    match funds_rows {
        Ok(rows) => {
            for (id, balance, gift_balance, credit_limit, raw_tz, has_voucher, raw_has_coupon) in
                rows
            {
                let td = crate::relay::relay_settings::put_cached_user_timedisplay(
                    &id,
                    raw_tz.as_deref(),
                );
                user_td_cache.insert(id.clone(), td.to_string());
                let avail = crate::money::user_available_funds(balance, gift_balance, credit_limit);
                let has_coupon = raw_has_coupon && mkt_enabled;
                if avail < 0.0 {
                    arrears_users.insert(id);
                } else if avail == 0.0 && !has_voucher && !has_coupon {
                    no_funds_users.insert(id);
                }
            }
        }
        Err(e) => {
            tracing::warn!("[Tokens] 读取令牌归属账户资金状态失败: {}", e);
        }
    }
    for token in tokens.iter_mut() {
        let tz = user_td_cache
            .get(&token.user_id)
            .map(|s| s.as_str())
            .unwrap_or(site_tz.as_ref());
        let (now_day, now_week, now_month) = crate::models::quota_period_keys(tz);
        token.fill_current_period_usage(&now_day, &now_week, &now_month);
        let team_info = if token.team_id > 0 {
            team_info_map.get(&token.team_id)
        } else {
            None
        };
        let member_row = if token.team_id > 0 {
            member_quota_map.get(&(token.team_id, token.user_id.clone()))
        } else {
            None
        };
        let (arrears, no_funds) = if token.team_id > 0 {
            let personal_arrears = arrears_users.contains(&token.user_id);
            if let Some((owner_id, t_status)) = team_info {
                let owner_arrears = arrears_users.contains(owner_id);
                let owner_no_funds = no_funds_users.contains(owner_id);
                (
                    personal_arrears || owner_arrears,
                    *t_status != 1 || member_row.is_none() || owner_no_funds,
                )
            } else {
                (personal_arrears, true)
            }
        } else {
            (
                arrears_users.contains(&token.user_id),
                no_funds_users.contains(&token.user_id),
            )
        };
        token.fill_unavailable_reason(arrears, no_funds, &now_day, &now_week, &now_month);
        if token.team_id > 0 && token.unavailable_reason.is_none() {
            if let (Some((owner_id, _)), Some(m)) = (team_info, member_row) {
                let owner_tz = user_td_cache
                    .get(owner_id)
                    .map(|s| s.as_str())
                    .unwrap_or(site_tz.as_ref());
                let (o_day, o_week, o_month) = crate::models::quota_period_keys(owner_tz);
                let d_used = if m.9 == o_day { m.6 } else { 0.0 };
                let w_used = if m.10 == o_week { m.7 } else { 0.0 };
                let m_used = if m.11 == o_month { m.8 } else { 0.0 };
                if m.3 >= 0.0 && d_used >= m.3 {
                    token.unavailable_reason = Some("quota_daily".to_string());
                } else if m.4 >= 0.0 && w_used >= m.4 {
                    token.unavailable_reason = Some("quota_weekly".to_string());
                } else if m.5 >= 0.0 && m_used >= m.5 {
                    token.unavailable_reason = Some("quota_monthly".to_string());
                }
            }
        }
        // 全站零明文列表红线：列表 / 编辑 / 重置响应一律仅下发控制台脱敏串，严禁批量暴露明文密钥；
        // 用户按需复制或查看单条明文时统一走受 JWT + 归属/空间校验 + 限流 + 2FA 保护的单条取密接口。
        token.token_key = auth::token_crypto::resolve_console_masked_token_key(token);
    }
}

pub async fn list_tokens(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<ListTokensQuery>,
) -> AppResult<Json<TokenListResponse>> {
    let scope = crate::api::user_teams::log_view_for_claims(&state, &claims).await?;
    let (sql, team_filter) = if scope.team_id > 0 && scope.see_all {
        (
            if query.include_playground_2026 == 1 {
                "SELECT * FROM api_tokens WHERE team_id = ? ORDER BY created_at DESC"
            } else {
                "SELECT * FROM api_tokens WHERE team_id = ? AND COALESCE(only_playground_2026, 0) = 0 ORDER BY created_at DESC"
            },
            true,
        )
    } else if scope.team_id > 0 {
        (
            if query.include_playground_2026 == 1 {
                "SELECT * FROM api_tokens WHERE user_id = ? AND team_id = ? ORDER BY created_at DESC"
            } else {
                "SELECT * FROM api_tokens WHERE user_id = ? AND team_id = ? AND COALESCE(only_playground_2026, 0) = 0 ORDER BY created_at DESC"
            },
            true,
        )
    } else if query.include_playground_2026 == 1 {
        (
            "SELECT * FROM api_tokens WHERE user_id = ? AND COALESCE(team_id, 0) = 0 ORDER BY created_at DESC",
            false,
        )
    } else {
        (
            "SELECT * FROM api_tokens WHERE user_id = ? AND COALESCE(team_id, 0) = 0 AND COALESCE(only_playground_2026, 0) = 0 ORDER BY created_at DESC",
            false,
        )
    };
    let formatted = state.db.format_query(sql);
    let mut q = sqlx::query_as::<_, ApiToken>(&formatted);
    if scope.team_id > 0 && scope.see_all {
        q = q.bind(scope.team_id);
    } else {
        q = q.bind(&claims.sub);
        if team_filter {
            q = q.bind(scope.team_id);
        }
    }
    let mut tokens: Vec<ApiToken> = q.fetch_all(&state.db.pool).await?;

    // 团队创建者只读视角（team_view_scope）传 owner_id，避免只读浏览触发成员闲置令牌写库副作用（列表明文已全站统一脱敏）
    let viewer_id = claims
        .team_view_scope()
        .map(|(_, owner_id)| owner_id)
        .unwrap_or(claims.sub.as_str());
    enrich_token_period_usage(&state, &mut tokens, viewer_id).await;
    let total = tokens.len() as i64;
    Ok(Json(TokenListResponse {
        data: tokens,
        total,
    }))
}

pub(crate) fn mask_token_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 12 {
        return "******".to_string();
    }
    let prefix: String = chars[..7].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}****{suffix}")
}

/// 控制台令牌列表脱敏格式（保留首 10 字符与尾 6 字符，与前端 `Tokens.tsx` 首尾展示位宽一致）
pub(crate) fn mask_token_key_for_console(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 16 {
        return mask_token_key(key);
    }
    let prefix: String = chars[..10].iter().collect();
    let suffix: String = chars[chars.len() - 6..].iter().collect();
    format!("{prefix}****************{suffix}")
}

#[inline]
pub(crate) fn normalize_binary_flag(val: i64) -> i64 {
    if val != 0 {
        1
    } else {
        0
    }
}

#[inline]
fn normalize_quota_cap(val: f64) -> f64 {
    if val < 0.0 {
        -1.0
    } else {
        val
    }
}

#[inline]
fn normalize_usage_cap(val: i64) -> i64 {
    if val < 0 {
        -1
    } else {
        val
    }
}

#[inline]
fn normalize_rate_cap(val: i64) -> i64 {
    if val <= 0 {
        0
    } else {
        val
    }
}

const MAX_ALLOWED_IPS_BYTES: usize = 4096;
const MAX_ALLOWED_IPS_ENTRIES: usize = 100;
const MAX_ALLOWED_IP_ENTRY_LEN: usize = 64;
const ALLOWED_IP_SEPARATORS: [char; 8] = [',', '，', ';', '；', '\n', '\r', ' ', '\t'];
const MAX_ALLOWED_MODELS_COUNT: usize = 500;
const MAX_ALLOWED_MODEL_LEN: usize = 128;
const MAX_ALLOWED_MODELS_JSON_BYTES: usize = 32 * 1024;

/// 解析合法 CIDR 网段（IPv4 掩码 `0..=32`，IPv6 掩码 `0..=128`）
fn parse_cidr(entry: &str) -> Option<(std::net::IpAddr, usize)> {
    let (net_str, prefix_str) = entry.split_once('/')?;
    let prefix_str = prefix_str.trim();
    if !prefix_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let net_addr = net_str.trim().parse::<std::net::IpAddr>().ok()?;
    let prefix_bits = prefix_str.parse::<usize>().ok()?;
    let max_bits = if net_addr.is_ipv4() { 32 } else { 128 };
    (prefix_bits <= max_bits).then_some((net_addr, prefix_bits))
}

/// 归一化 IP / CIDR 白名单输入：支持中英文逗号、分号、换行与空白分隔，去除首尾空白并过滤空项
#[cfg(test)]
fn normalize_token_allowed_ips(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return String::new();
    }
    trimmed
        .split(ALLOWED_IP_SEPARATORS)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(",")
}

/// 校验并归一化 IP / CIDR 白名单，限制格式合法性、总字节数、条目数与单条长度，防止大字段写入与鉴权期 CPU/内存放大
pub(crate) fn validate_and_normalize_allowed_ips(raw: &str) -> AppResult<String> {
    if raw.len() > MAX_ALLOWED_IPS_BYTES * 2 {
        return Err(AppError::BadRequest(format!(
            "IP 白名单内容过长，最多支持 {MAX_ALLOWED_IPS_BYTES} 字节"
        )));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Ok(String::new());
    }
    let mut entries: Vec<&str> = Vec::new();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for part in trimmed
        .split(ALLOWED_IP_SEPARATORS)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if part.len() > MAX_ALLOWED_IP_ENTRY_LEN {
            return Err(AppError::BadRequest(format!(
                "单条 IP / CIDR 白名单长度不能超过 {MAX_ALLOWED_IP_ENTRY_LEN} 字节"
            )));
        }
        if part != "*" && part.parse::<std::net::IpAddr>().is_err() && parse_cidr(part).is_none() {
            return Err(AppError::BadRequest(format!(
                "无效的 IP / CIDR 白名单规则：{part}"
            )));
        }
        if seen.insert(part) {
            if entries.len() >= MAX_ALLOWED_IPS_ENTRIES {
                return Err(AppError::BadRequest(format!(
                    "IP 白名单最多支持 {MAX_ALLOWED_IPS_ENTRIES} 条规则"
                )));
            }
            entries.push(part);
        }
    }
    let normalized = entries.join(",");
    if normalized.len() > MAX_ALLOWED_IPS_BYTES {
        return Err(AppError::BadRequest(format!(
            "IP 白名单内容过长，最多支持 {MAX_ALLOWED_IPS_BYTES} 字节"
        )));
    }
    Ok(normalized)
}

/// 校验并序列化允许调用的模型白名单，限制条目数、单项长度与总 JSON 体积，防止数据库膨胀与令牌缓存 OOM
pub(crate) fn validate_and_serialize_allowed_models(models: Vec<String>) -> AppResult<String> {
    let mut cleaned: Vec<String> = Vec::with_capacity(models.len().min(MAX_ALLOWED_MODELS_COUNT));
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for raw in models {
        let item = raw.trim();
        if item.is_empty() {
            continue;
        }
        if item.chars().count() > MAX_ALLOWED_MODEL_LEN {
            return Err(AppError::BadRequest(format!(
                "允许模型名称长度不能超过 {MAX_ALLOWED_MODEL_LEN} 个字符"
            )));
        }
        let owned = item.to_string();
        if seen.insert(owned.clone()) {
            if cleaned.len() >= MAX_ALLOWED_MODELS_COUNT {
                return Err(AppError::BadRequest(format!(
                    "允许模型列表最多支持 {MAX_ALLOWED_MODELS_COUNT} 项"
                )));
            }
            cleaned.push(owned);
        }
    }
    let json = serde_json::to_string(&cleaned).unwrap_or_else(|_| "[]".to_string());
    if json.len() > MAX_ALLOWED_MODELS_JSON_BYTES {
        return Err(AppError::BadRequest(format!(
            "允许模型列表体积过大，最多支持 {} KB",
            MAX_ALLOWED_MODELS_JSON_BYTES / 1024
        )));
    }
    Ok(json)
}

fn canonical_ip(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => std::net::IpAddr::V4(v4),
            None => std::net::IpAddr::V6(v6),
        },
        v4 => v4,
    }
}

fn bytes_match_prefix(ip: &[u8], net: &[u8], prefix_bits: usize) -> bool {
    if prefix_bits > ip.len() * 8 || ip.len() != net.len() {
        return false;
    }
    let full_bytes = prefix_bits / 8;
    if ip[..full_bytes] != net[..full_bytes] {
        return false;
    }
    let rem_bits = prefix_bits % 8;
    if rem_bits > 0 {
        let mask = 0xFF_u8 << (8 - rem_bits);
        if (ip[full_bytes] & mask) != (net[full_bytes] & mask) {
            return false;
        }
    }
    true
}

/// 校验客户端 IP 是否命中白名单（留空、`[]` 或包含 `*` 表示不限制；支持精确 IP 与 IPv4/IPv6 CIDR 网段）
pub(crate) fn is_client_ip_allowed(allowed_ips: &str, client_ip: &str) -> bool {
    let trimmed = allowed_ips.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return true;
    }
    let client = client_ip.trim();
    let parsed_client = client.parse::<std::net::IpAddr>().ok().map(canonical_ip);
    trimmed
        .split(ALLOWED_IP_SEPARATORS)
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .any(|entry| {
            if entry == "*" || entry == client {
                return true;
            }
            let Some(client_addr) = parsed_client else {
                return false;
            };
            if let Ok(target_addr) = entry.parse::<std::net::IpAddr>() {
                return client_addr == canonical_ip(target_addr);
            }
            if let Some((net_addr, prefix_bits)) = parse_cidr(entry) {
                return match (client_addr, canonical_ip(net_addr)) {
                    (std::net::IpAddr::V4(c4), std::net::IpAddr::V4(n4)) => {
                        bytes_match_prefix(&c4.octets(), &n4.octets(), prefix_bits)
                    }
                    (std::net::IpAddr::V6(c6), std::net::IpAddr::V6(n6)) => {
                        bytes_match_prefix(&c6.octets(), &n6.octets(), prefix_bits)
                    }
                    _ => false,
                };
            }
            false
        })
}

async fn resolve_admin_context(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    admin_ctx: Option<Extension<crate::admin_permission::AdminContext>>,
) -> AppResult<crate::admin_permission::AdminContext> {
    match admin_ctx {
        Some(Extension(ctx)) => Ok(ctx),
        None => crate::admin_permission::load_admin_context(state, &claims.sub).await,
    }
}

async fn ensure_admin_can_operate_user_token(
    state: &Arc<AppState>,
    ctx: &crate::admin_permission::AdminContext,
    token_user_id: &str,
) -> AppResult<()> {
    crate::admin_permission::require_edit(ctx, "users.list|tokens")?;
    let target_row: Option<(String, Option<i64>)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT role, admin_group_id FROM users WHERE id = ?"),
    )
    .bind(token_user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some((target_role, target_gid)) = target_row {
        if crate::admin_permission::is_super_admin(&target_role, target_gid) && !ctx.is_super_admin {
            return Err(AppError::Forbidden(
                "仅超级管理员可操作超级管理员的密钥".to_string(),
            ));
        }
        if target_role == "admin" && !ctx.is_super_admin {
            crate::admin_permission::assert_can_assign_admin_group(
                state,
                ctx,
                target_gid,
                &target_role,
            )
            .await?;
        }
    }
    Ok(())
}

async fn authorize_token_write(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    token_user_id: &str,
    owner_of_team: bool,
    admin_ctx: Option<&crate::admin_permission::AdminContext>,
) -> AppResult<bool> {
    if token_user_id != claims.sub && !owner_of_team {
        match admin_ctx {
            Some(ctx) => ensure_admin_can_operate_user_token(state, ctx, token_user_id).await?,
            None => {
                return Err(AppError::Forbidden(
                    "Unauthorized access to token".to_string(),
                ));
            }
        }
    } else if let Some(ctx) = admin_ctx {
        crate::admin_permission::require_edit(ctx, "tokens")?;
    } else if claims.role == "admin" {
        crate::admin_permission::require_admin_edit(state, claims, "tokens").await?;
    }
    Ok(admin_ctx.is_some())
}

pub async fn list_all_tokens(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<TokenListResponse>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(&ctx, "users.list|tokens") {
        return Err(AppError::Forbidden("无密钥查看权限".to_string()));
    }
    let mut tokens: Vec<ApiToken> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM api_tokens ORDER BY created_at DESC"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    enrich_token_period_usage(&state, &mut tokens, &claims.sub).await;
    for token in &mut tokens {
        token.token_key = auth::token_crypto::resolve_open_api_masked_token_key(token);
    }
    let total = tokens.len() as i64;
    Ok(Json(TokenListResponse {
        data: tokens,
        total,
    }))
}

/// 用户令牌绑定及配额上限上下文（由单次查询产出，消除重复打表读放大）
pub struct TokenUserContext {
    pub uid: String,
    pub max_token_count: i64,
}

/// 校验用户是否满足令牌创建策略（手机/邮箱强制绑定策略 + 非欠费校验），并返回用户上下文；
/// 团队空间（`team_id > 0`）与管理员账号豁免手机/邮箱强制绑定校验。
pub async fn check_token_bind_policy(
    state: &AppState,
    user_id: &str,
    team_id: i64,
) -> AppResult<TokenUserContext> {
    check_token_bind_policy_with_options(state, user_id, team_id, false).await
}

/// 校验用户是否满足令牌创建策略（手机/邮箱强制绑定策略 + 非欠费校验），并返回用户上下文；
/// 团队空间（`team_id > 0`）、管理员账号以及卡池模式下的管理员代入操作豁免手机/邮箱强制绑定校验（仍保留欠费红线）。
async fn check_token_bind_policy_with_options(
    state: &AppState,
    user_id: &str,
    team_id: i64,
    skip_contact_bind: bool,
) -> AppResult<TokenUserContext> {
    let row: Option<(String, Option<i64>, String, Option<String>, f64, f64, String, i64)> =
        sqlx::query_as(&state.db.format_query(
            "SELECT u.role, u.admin_group_id, u.email, u.mobile, COALESCE(u.balance, 0), COALESCE(u.credit_limit, 0), \
             COALESCE(NULLIF(u.uid, ''), '000'), COALESCE(ul.max_token_count, 10) \
             FROM users u \
             LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
             WHERE u.id = ?",
        ))
        .bind(user_id)
        .fetch_optional(&state.db.pool)
        .await?;

    let Some((role, admin_group_id, email, mobile, balance, credit_limit, uid, max_token_count)) =
        row
    else {
        return Err(AppError::Unauthorized);
    };

    if crate::money::is_cash_in_arrears(balance, credit_limit) {
        return Err(AppError::Forbidden(
            "账户已欠费，请先充值结清欠款后再创建密钥".to_string(),
        ));
    }

    if !skip_contact_bind && role != "admin" && team_id <= 0 {
        let reg: crate::models::RegistrationSettings = sqlx::query_scalar::<_, String>(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'registration_settings'"),
        )
        .fetch_optional(&state.db.pool)
        .await?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_else(crate::api::settings::default_registration_settings);
        if reg.bind_policy_active() && !reg.is_prompt_enforcement()
            && reg.should_block_token_create(&email, mobile.as_deref())
        {
            return Err(AppError::BadRequest(reg.token_bind_block_message()));
        }
    }

    Ok(TokenUserContext {
        uid,
        max_token_count: if crate::admin_permission::is_super_admin(&role, admin_group_id) {
            i64::MAX
        } else {
            max_token_count
        },
    })
}

/// 强制绑定手机/邮箱的校验。不因暂时欠费拒绝。
/// 移动端与 MCP 专用令牌在创建时调用。创作中心2026 专用密钥创建时不调用，改在个人空间（`team_id = 0`）会扣费的请求进入预扣之前调用（团队空间豁免）。
/// 只提示、不拦截的策略以及管理员账号在这里直接通过。
pub async fn ensure_system_token_bind_policy(state: &AppState, user_id: &str) -> AppResult<()> {
    let row: Option<(String, String, Option<String>)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT role, email, mobile FROM users WHERE id = ?"),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((role, email, mobile)) = row else {
        return Err(AppError::Unauthorized);
    };

    if role != "admin" {
        let reg: crate::models::RegistrationSettings = sqlx::query_scalar::<_, String>(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'registration_settings'"),
        )
        .fetch_optional(&state.db.pool)
        .await?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_else(crate::api::settings::default_registration_settings);
        if reg.bind_policy_active()
            && !reg.is_prompt_enforcement()
            && reg.should_block_token_create(&email, mobile.as_deref())
        {
            return Err(AppError::BadRequest(reg.token_bind_block_message()));
        }
    }

    Ok(())
}

async fn is_user_allowed_for_hosting(state: &AppState, user_id: &str) -> AppResult<bool> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::api_hosting::is_user_allowed_for_hosting(state, user_id).await
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = (state, user_id);
        Ok(false)
    }
}

pub(crate) async fn create_token_for_user(
    state: &Arc<AppState>,
    user_id: &str,
    request: CreateTokenRequest,
    team_id: i64,
    check_totp_guard: bool,
) -> AppResult<ApiToken> {
    create_token_for_user_inner(state, user_id, request, team_id, check_totp_guard, false).await
}

async fn create_token_for_user_inner(
    state: &Arc<AppState>,
    user_id: &str,
    request: CreateTokenRequest,
    team_id: i64,
    check_totp_guard: bool,
    skip_contact_bind: bool,
) -> AppResult<ApiToken> {
    let token_type = normalize_create_token_type(request.token_type.as_deref())?;
    let is_model_source = token_type == TOKEN_TYPE_MODEL_SOURCE;
    if is_model_source && team_id > 0 {
        return Err(AppError::BadRequest(
            "团队空间不支持创建 model_source 类型密钥".to_string(),
        ));
    }
    let default_name = if is_model_source {
        MODEL_SOURCE_TOKEN_NAME
    } else {
        "default"
    };
    let name_val = normalize_token_name(
        request
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_name),
    )?;
    if name_val == DEDICATED_TOKEN_NAME {
        return Err(AppError::BadRequest(
            "创作中心2026 专用密钥由系统自动创建，不可手动新增".to_string(),
        ));
    }
    if name_val == MOBILE_APP_TOKEN_NAME {
        return Err(AppError::BadRequest(
            "移动端APP 专用令牌由系统自动创建，不可手动新增".to_string(),
        ));
    }
    if !is_model_source && name_val == MODEL_SOURCE_TOKEN_NAME {
        return Err(AppError::BadRequest(
            "如需创建 TKEAPI模型源 专用密钥，请将 token_type 设为 model_source".to_string(),
        ));
    }

    if check_totp_guard {
        // 创建令牌会在响应中一次性下发完整明文密钥，统一接入无条件 2FA 取密门禁（兼容 15 分钟 Sudo 免验窗口）
        crate::api::auth::check_totp_secret_read_guard(
            state,
            user_id,
            request.totp_code.as_deref(),
        )
        .await?;
    }

    let models_json = validate_and_serialize_allowed_models(
        request.allowed_models.unwrap_or_default(),
    )?;
    let allowed_ips =
        validate_and_normalize_allowed_ips(request.allowed_ips.as_deref().unwrap_or(""))?;
    let expires_at = crate::models::parse_token_expires_at(request.expires_at.as_deref())
        .map_err(AppError::BadRequest)?;

    // 管理员、团队空间（team_id > 0）与卡池模式管理员代入豁免绑定策略；个人空间普通用户按注册设置绑定策略硬拦截 + 欠费拦截（单次查询取齐上下文，防读放大）
    let user_ctx =
        check_token_bind_policy_with_options(state, user_id, team_id, skip_contact_bind).await?;

    let plain_token_key = auth::generate_api_key();
    let protected_key =
        auth::token_crypto::protect_api_token_key(&plain_token_key, &state.config.jwt_secret)?;
    let initial_active = normalize_binary_flag(request.is_active.unwrap_or(1));
    let (only_playground, only_playground_2026) = if is_model_source {
        (0_i64, 1_i64)
    } else {
        (
            normalize_binary_flag(request.only_playground.unwrap_or(0)),
            normalize_binary_flag(request.only_playground_2026.unwrap_or(0)),
        )
    };
    let high_availability = normalize_binary_flag(request.high_availability.unwrap_or(1));
    let kid = make_token_kid(&user_ctx.uid);

    // 按用户维度加事务级咨询锁，根除并发创建绕过 max_token_count 数量上限的 TOCTOU 竞态
    let mut tx = state.db.pool.begin().await?;
    sqlx::query(
        &state
            .db
            .format_query("SELECT pg_advisory_xact_lock(hashtext('api_token_create'), hashtext(?))"),
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    // 按作用域隔离统计数量：个人令牌（team_id = 0）与当前团队令牌互不挤占配额，仅豁免系统自动创建的创作中心2026与移动端APP单把令牌
    let current_count: i64 = if team_id > 0 {
        sqlx::query_scalar(
            &state.db.format_query(
                "SELECT COUNT(*) FROM api_tokens \
                 WHERE user_id = ? \
                   AND team_id = ? \
                   AND NOT (COALESCE(only_playground_2026, 0) = 1 AND name IN (?, ?))",
            ),
        )
        .bind(user_id)
        .bind(team_id)
        .bind(DEDICATED_TOKEN_NAME)
        .bind(MOBILE_APP_TOKEN_NAME)
        .fetch_one(&mut *tx)
        .await?
    } else {
        sqlx::query_scalar(
            &state.db.format_query(
                "SELECT COUNT(*) FROM api_tokens \
                 WHERE user_id = ? \
                   AND COALESCE(team_id, 0) = 0 \
                   AND NOT (COALESCE(only_playground_2026, 0) = 1 AND name IN (?, ?))",
            ),
        )
        .bind(user_id)
        .bind(DEDICATED_TOKEN_NAME)
        .bind(MOBILE_APP_TOKEN_NAME)
        .fetch_one(&mut *tx)
        .await?
    };

    if current_count >= user_ctx.max_token_count {
        return Err(AppError::BadRequest(format!(
            "已达到当前等级允许的最大密钥数量限制 ({})",
            user_ctx.max_token_count
        )));
    }

    let hosting_route_mode = request.hosting_route_mode.unwrap_or(0).clamp(0, 2);
    let hosting_route_id = if hosting_route_mode > 0 {
        if !is_user_allowed_for_hosting(state, user_id).await? {
            return Err(AppError::Forbidden(
                "上号API接口托管路由插件未开启或当前用户等级暂未开放".to_string(),
            ));
        }
        if let Some(rid) = request.hosting_route_id.filter(|&id| id > 0) {
            let owned: Option<i64> = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT id FROM hosting_routes WHERE id = ? AND user_id = ?"),
            )
            .bind(rid)
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?;
            if owned.is_none() {
                return Err(AppError::BadRequest("指定的托管智能路由组不存在或无权绑定".to_string()));
            }
            Some(rid)
        } else {
            None
        }
    } else {
        None
    };

    let quota_billing_mode = crate::models::channel_quota::normalize_quota_billing_mode(
        request.quota_billing_mode.unwrap_or(0),
    );
    let sql = r#"INSERT INTO api_tokens (user_id, token_key, token_key_enc, token_key_masked, kid, name, quota_limit, allowed_models, allowed_ips, expires_at, is_active, only_playground, only_playground_2026, token_type, high_availability, daily_quota_limit, weekly_quota_limit, monthly_quota_limit, quota_billing_mode, usage_limit, rps_limit, rpm_limit, team_id, hosting_route_mode, hosting_route_id)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#;

    let sql_pg = format!("{} RETURNING id", sql);
    let last_id: i64 = sqlx::query_scalar::<_, i64>(&state.db.format_query(&sql_pg))
        .bind(user_id)
        .bind(&protected_key.key_hash)
        .bind(&protected_key.key_enc)
        .bind(&protected_key.key_masked)
        .bind(&kid)
        .bind(&name_val)
        .bind(normalize_quota_cap(request.quota_limit.unwrap_or(-1.0)))
        .bind(&models_json)
        .bind(&allowed_ips)
        .bind(&expires_at)
        .bind(initial_active)
        .bind(only_playground)
        .bind(only_playground_2026)
        .bind(token_type)
        .bind(high_availability)
        .bind(normalize_quota_cap(
            request.daily_quota_limit.unwrap_or(-1.0),
        ))
        .bind(normalize_quota_cap(
            request.weekly_quota_limit.unwrap_or(-1.0),
        ))
        .bind(normalize_quota_cap(
            request.monthly_quota_limit.unwrap_or(-1.0),
        ))
        .bind(quota_billing_mode)
        .bind(normalize_usage_cap(request.usage_limit.unwrap_or(-1)))
        .bind(normalize_rate_cap(request.rps_limit.unwrap_or(0)))
        .bind(normalize_rate_cap(request.rpm_limit.unwrap_or(0)))
        .bind(team_id)
        .bind(hosting_route_mode)
        .bind(hosting_route_id)
        .fetch_one(&mut *tx)
        .await?;

    let mut token: ApiToken = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM api_tokens WHERE id = ?"),
    )
    .bind(last_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    enrich_token_period_usage(state, std::slice::from_mut(&mut token), user_id).await;
    // 新建令牌仅在本次创建响应中一次性返回明文（控制台与 Open API 通用），后续所有列表/编辑接口均只返回脱敏串
    token.token_key = plain_token_key;
    Ok(token)
}

/// 用户端创建 API 令牌（仅限本人工作空间；常规关站维护模式下拦截普通用户；卡池模式下允许已验活且具令牌写权限的管理员代入创建并走管理员自身安全守卫）
pub async fn create_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
    Json(request): Json<CreateTokenRequest>,
) -> AppResult<Response> {
    let site = crate::api::settings::load_site_settings(&state).await?;
    if site.is_maintenance_mode() && claims.role != "admin" {
        return Err(AppError::Forbidden(
            "站点当前处于关站维护模式，暂不支持创建新的令牌".to_string(),
        ));
    }
    let imp_admin = resolve_card_pool_impersonation_admin(&state, &claims, &site).await?;
    if let Some(admin_id) = imp_admin {
        crate::api::auth::check_admin_sensitive_guard(
            &state,
            admin_id,
            &headers,
            request.totp_code.as_deref(),
        )
        .await?;
        let team_id = crate::api::user_teams::token_team_id(&state, &claims.sub).await?;
        let token =
            create_token_for_user_inner(&state, &claims.sub, request, team_id, false, true).await?;
        return Ok(no_store_json_response(token));
    }
    if claims.role == "admin" {
        crate::admin_permission::require_admin_edit(&state, &claims, "tokens").await?;
    }
    let team_id = crate::api::user_teams::token_team_id(&state, &claims.sub).await?;
    let token = create_token_for_user_inner(&state, &claims.sub, request, team_id, true, false).await?;
    Ok(no_store_json_response(token))
}

/// 管理端创建 API 令牌（优先复用中间件注入的 `AdminContext` 校验 `tokens` 写权限）
pub async fn admin_create_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    admin_ctx: Option<Extension<crate::admin_permission::AdminContext>>,
    Json(request): Json<CreateTokenRequest>,
) -> AppResult<Response> {
    ensure_direct_user_secret_session(&claims)?;
    let ctx = resolve_admin_context(&state, &claims, admin_ctx).await?;
    crate::admin_permission::require_edit(&ctx, "tokens")?;
    let team_id = crate::api::user_teams::token_team_id(&state, &claims.sub).await?;
    let token = create_token_for_user(&state, &claims.sub, request, team_id, true).await?;
    Ok(no_store_json_response(token))
}

pub(crate) async fn apply_token_update(
    state: &Arc<AppState>,
    mut token: ApiToken,
    request: UpdateTokenRequest,
    viewer_id: &str,
) -> AppResult<ApiToken> {
    let id = token.id;
    let is_ms_token = token.is_model_source();
    if let Some(name) = request.name {
        let name_val = normalize_token_name(&name)?;
        let forbidden_name = if is_ms_token {
            name_val == DEDICATED_TOKEN_NAME || name_val == MOBILE_APP_TOKEN_NAME
        } else {
            is_reserved_token_name(&name_val)
        };
        if forbidden_name {
            return Err(AppError::BadRequest(format!(
                "{name_val} 为系统保留名称，不可用作其它密钥"
            )));
        }
        token.name = name_val;
    }
    if let Some(quota_limit) = request.quota_limit {
        token.quota_limit = normalize_quota_cap(quota_limit);
    }
    if let Some(models) = request.allowed_models {
        token.allowed_models = validate_and_serialize_allowed_models(models)?;
    }
    if let Some(ips) = request.allowed_ips {
        token.allowed_ips = validate_and_normalize_allowed_ips(&ips)?;
    }
    if let Some(expires_opt) = request.expires_at {
        token.expires_at = crate::models::parse_token_expires_at(expires_opt.as_deref())
            .map_err(AppError::BadRequest)?;
    }
    // 令牌开关只表达归属人意图，开/关均直接落库；账户禁用与欠费由网关运行期门禁拦截（403 / 402），不在此处阻止
    if let Some(active) = request.is_active {
        token.is_active = normalize_binary_flag(active);
    }
    // 模型源专用密钥不可被降级为通用令牌（锁定 only_playground=0, only_playground_2026=1, token_type='model_source'）
    if is_ms_token {
        token.only_playground = 0;
        token.only_playground_2026 = 1;
        token.token_type = TOKEN_TYPE_MODEL_SOURCE.to_string();
    } else {
        if let Some(only_playground) = request.only_playground {
            token.only_playground = normalize_binary_flag(only_playground);
        }
        if let Some(only_playground_2026) = request.only_playground_2026 {
            token.only_playground_2026 = normalize_binary_flag(only_playground_2026);
        }
    }
    if let Some(high_availability) = request.high_availability {
        token.high_availability = normalize_binary_flag(high_availability);
    }
    if let Some(daily) = request.daily_quota_limit {
        token.daily_quota_limit = normalize_quota_cap(daily);
    }
    if let Some(weekly) = request.weekly_quota_limit {
        token.weekly_quota_limit = normalize_quota_cap(weekly);
    }
    if let Some(monthly) = request.monthly_quota_limit {
        token.monthly_quota_limit = normalize_quota_cap(monthly);
    }
    if let Some(mode) = request.quota_billing_mode {
        token.quota_billing_mode = crate::models::channel_quota::normalize_quota_billing_mode(mode);
    }
    if let Some(usage_limit) = request.usage_limit {
        token.usage_limit = normalize_usage_cap(usage_limit);
    }
    if let Some(rps) = request.rps_limit {
        token.rps_limit = normalize_rate_cap(rps);
    }
    if let Some(rpm) = request.rpm_limit {
        token.rpm_limit = normalize_rate_cap(rpm);
    }
    if let Some(mode) = request.hosting_route_mode {
        let clamped = mode.clamp(0, 2);
        if clamped > 0
            && !is_user_allowed_for_hosting(state, &token.user_id).await?
        {
            return Err(AppError::Forbidden(
                "上号API接口托管路由插件未开启或当前用户等级暂未开放".to_string(),
            ));
        }
        token.hosting_route_mode = clamped;
        if token.hosting_route_mode == 0 {
            token.hosting_route_id = None;
        }
    }
    if let Some(route_opt) = request.hosting_route_id {
        if token.hosting_route_mode > 0 {
            if let Some(rid) = route_opt.filter(|&id| id > 0) {
                let owned: Option<i64> = sqlx::query_scalar(
                    &state
                        .db
                        .format_query("SELECT id FROM hosting_routes WHERE id = ? AND user_id = ?"),
                )
                .bind(rid)
                .bind(&token.user_id)
                .fetch_optional(&state.db.pool)
                .await?;
                if owned.is_none() {
                    return Err(AppError::BadRequest("指定的托管智能路由组不存在或无权绑定".to_string()));
                }
                token.hosting_route_id = Some(rid);
            } else {
                token.hosting_route_id = None;
            }
        } else {
            token.hosting_route_id = None;
        }
    }

    if token.kid.as_deref().unwrap_or("").is_empty() {
        let user_uid: String =
            sqlx::query_scalar(&state.db.format_query("SELECT uid FROM users WHERE id = ?"))
                .bind(&token.user_id)
                .fetch_one(&state.db.pool)
                .await
                .unwrap_or_else(|_| "000".to_string());
        token.kid = Some(make_token_kid(&user_uid));
    }

    sqlx::query(&state.db.format_query(
        r#"UPDATE api_tokens SET name = ?, quota_limit = ?, allowed_models = ?, allowed_ips = ?, 
           expires_at = ?, is_active = ?, kid = ?, only_playground = ?, only_playground_2026 = ?, high_availability = ?, 
           daily_quota_limit = ?, weekly_quota_limit = ?, monthly_quota_limit = ?, quota_billing_mode = ?, usage_limit = ?, 
           rps_limit = ?, rpm_limit = ?, hosting_route_mode = ?, hosting_route_id = ?, updated_at = CURRENT_TIMESTAMP
           WHERE id = ?"#,
    ))
    .bind(&token.name)
    .bind(token.quota_limit)
    .bind(&token.allowed_models)
    .bind(&token.allowed_ips)
    .bind(&token.expires_at)
    .bind(token.is_active)
    .bind(&token.kid)
    .bind(token.only_playground)
    .bind(token.only_playground_2026)
    .bind(token.high_availability)
    .bind(token.daily_quota_limit)
    .bind(token.weekly_quota_limit)
    .bind(token.monthly_quota_limit)
    .bind(token.quota_billing_mode)
    .bind(token.usage_limit)
    .bind(token.rps_limit)
    .bind(token.rpm_limit)
    .bind(token.hosting_route_mode)
    .bind(token.hosting_route_id)
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    // 令牌配置/限额已更新：丢弃内存限额 slot 与 RPS/RPM 限流器，下次请求从 DB 重新 hydrate
    token.updated_at = DbTs::now();
    state.quota_memory.invalidate_token(id);
    state.rate_limiter.invalidate_token(id);
    crate::relay::relay_settings::invalidate_api_token_key(&token.token_key);

    enrich_token_period_usage(state, std::slice::from_mut(&mut token), viewer_id).await;
    Ok(token)
}

/// 列表纯启停切换：请求体只包含 `is_active`（0 或 1），不改名称、额度、模型、IP、有效期等其他配置。
fn is_pure_token_status_toggle(request: &UpdateTokenRequest) -> bool {
    request.is_active.is_some()
        && request.name.is_none()
        && request.quota_limit.is_none()
        && request.allowed_models.is_none()
        && request.allowed_ips.is_none()
        && request.rps_limit.is_none()
        && request.rpm_limit.is_none()
        && request.expires_at.is_none()
        && request.only_playground.is_none()
        && request.only_playground_2026.is_none()
        && request.high_availability.is_none()
        && request.daily_quota_limit.is_none()
        && request.weekly_quota_limit.is_none()
        && request.monthly_quota_limit.is_none()
        && request.quota_billing_mode.is_none()
        && request.usage_limit.is_none()
        && request.hosting_route_mode.is_none()
        && request.hosting_route_id.is_none()
}

/// 列表快捷禁用：请求体只有 `is_active = 0`，不改名称、额度、模型、IP、有效期等配置。
fn is_pure_token_disable(request: &UpdateTokenRequest) -> bool {
    request.is_active == Some(0) && is_pure_token_status_toggle(request)
}

/// 用户端更新 API 令牌（仅本人或团队创建者，无管理端跨用户越权分支）
pub async fn update_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    Json(request): Json<UpdateTokenRequest>,
) -> AppResult<Json<ApiToken>> {
    update_token_inner(state, claims, None, headers, id, request).await
}

/// 管理端更新 API 令牌（可操作授权范围的用户令牌并校验权限，复用中间件注入的 `AdminContext`）
pub async fn admin_update_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    admin_ctx: Option<Extension<crate::admin_permission::AdminContext>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    Json(request): Json<UpdateTokenRequest>,
) -> AppResult<Json<ApiToken>> {
    let ctx = resolve_admin_context(&state, &claims, admin_ctx).await?;
    update_token_inner(state, claims, Some(ctx), headers, id, request).await
}

async fn update_token_inner(
    state: Arc<AppState>,
    claims: auth::Claims,
    admin_ctx: Option<crate::admin_permission::AdminContext>,
    headers: axum::http::HeaderMap,
    id: i64,
    request: UpdateTokenRequest,
) -> AppResult<Json<ApiToken>> {
    let imp_admin = if admin_ctx.is_none() {
        let site = crate::api::settings::load_site_settings(&state).await?;
        if site.is_maintenance_mode()
            && claims.role != "admin"
            && !is_pure_token_status_toggle(&request)
        {
            return Err(AppError::Forbidden(
                "站点当前处于关站维护模式，仅支持启停已有令牌，暂不支持编辑令牌配置".to_string(),
            ));
        }
        if site.is_card_pool_mode() && claims.imp_by.is_some() {
            resolve_card_pool_impersonation_admin(&state, &claims, &site)
                .await?
                .map(str::to_string)
        } else {
            None
        }
    } else {
        None
    };
    // Verify ownership or admin
    let token: ApiToken = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM api_tokens WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Token not found".to_string()))?;

    let owner_of_team = crate::api::user_teams::caller_owns_token_team(&state, &claims.sub, token.team_id).await?;
    let is_admin = authorize_token_write(
        &state,
        &claims,
        &token.user_id,
        owner_of_team,
        admin_ctx.as_ref(),
    )
    .await?;
    if token.team_id > 0 {
        crate::api::user_teams::ensure_team_token_editable(
            &state,
            token.team_id,
            &token.user_id,
            is_admin,
            owner_of_team,
            request.is_active,
        )
        .await?;
    }

    // 系统自动创建的专用令牌：不可删除、不可改配置，只采纳启用/禁用开关
    let request = if (owner_of_team && token.user_id != claims.sub && !is_admin)
        || is_locked_system_token(&token.name, token.only_playground_2026)
    {
        UpdateTokenRequest {
            is_active: request.is_active,
            ..UpdateTokenRequest::default()
        }
    } else {
        // 列表开关仅禁用（只传 is_active = 0）不视为敏感变更，不要求 2FA；新建、修改、启用与删除仍校验
        if !is_pure_token_disable(&request) {
            if let Some(admin_id) = imp_admin.as_deref() {
                crate::api::auth::check_admin_sensitive_guard(
                    &state,
                    admin_id,
                    &headers,
                    request.totp_code.as_deref(),
                )
                .await?;
            } else {
                crate::api::auth::check_totp_action_guard(
                    &state,
                    &claims.sub,
                    "manage_tokens",
                    request.totp_code.as_deref(),
                )
                .await?;
            }
        }
        request
    };

    let token = apply_token_update(&state, token, request, &claims.sub).await?;
    Ok(Json(token))
}

pub(crate) async fn delete_token_record(
    state: &Arc<AppState>,
    token_id: i64,
    token_key: &str,
    token_name: &str,
    only_playground_2026: i64,
) -> AppResult<()> {
    if is_dedicated_token(token_name, only_playground_2026) {
        return Err(AppError::BadRequest(
            "创作中心2026 专用密钥不可删除".to_string(),
        ));
    }
    if is_mobile_app_token(token_name, only_playground_2026) {
        return Err(AppError::BadRequest(
            "移动端APP 专用令牌不可删除，可在列表中禁用".to_string(),
        ));
    }

    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *tx)
        .await?;
    // 预占与结算共用令牌行锁。取锁后再查预占，以读取等待期间已提交的记录。
    sqlx::query("SELECT id FROM api_tokens WHERE id = $1 FOR UPDATE")
        .bind(token_id)
        .execute(&mut *tx)
        .await?;
    let has_pending_reservation: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE token_id = $1)",
    )
    .bind(token_id)
    .fetch_one(&mut *tx)
    .await?;
    if has_pending_reservation {
        return Err(AppError::Conflict(
            "此令牌有待结算的商户额度预占，当前可禁用，结算后可删除".to_string(),
        ));
    }
    sqlx::query("DELETE FROM api_tokens WHERE id = $1")
        .bind(token_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    // 同步吊销绑定该令牌的 MCP OAuth 刷新会话，保证删除令牌后立即彻底失效
    let _ = sqlx::query(&state.db.format_query(
        "UPDATE mcp_oauth_refresh SET revoked = 1 WHERE token_id = ? AND revoked = 0",
    ))
    .bind(token_id)
    .execute(&state.db.pool)
    .await;

    // 丢弃内存限额 slot、RPS/RPM 限流器与鉴权缓存
    state.quota_memory.invalidate_token(token_id);
    state.rate_limiter.invalidate_token(token_id);
    crate::relay::relay_settings::invalidate_api_token_key(token_key);
    Ok(())
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct DeleteTokenQuery {
    #[serde(default)]
    pub totp_code: Option<String>,
}

/// 用户端删除 API 令牌（仅本人或团队创建者）
pub async fn delete_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    Query(query): Query<DeleteTokenQuery>,
) -> AppResult<Json<serde_json::Value>> {
    delete_token_inner(state, claims, None, headers, id, query).await
}

/// 管理端删除 API 令牌
pub async fn admin_delete_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    admin_ctx: Option<Extension<crate::admin_permission::AdminContext>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    Query(query): Query<DeleteTokenQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let ctx = resolve_admin_context(&state, &claims, admin_ctx).await?;
    delete_token_inner(state, claims, Some(ctx), headers, id, query).await
}

async fn delete_token_inner(
    state: Arc<AppState>,
    claims: auth::Claims,
    admin_ctx: Option<crate::admin_permission::AdminContext>,
    headers: axum::http::HeaderMap,
    id: i64,
    query: DeleteTokenQuery,
) -> AppResult<Json<serde_json::Value>> {
    // Check ownership
    let row: (String, String, String, i64, i64) = sqlx::query_as(&state.db.format_query(
        "SELECT user_id, token_key, name, only_playground_2026, COALESCE(team_id, 0) FROM api_tokens WHERE id = ?",
    ))
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Token not found".to_string()))?;
    let (token_user_id, token_key, token_name, only_playground_2026, token_team_id) = row;

    let owner_of_team = crate::api::user_teams::caller_owns_token_team(&state, &claims.sub, token_team_id).await?;
    authorize_token_write(
        &state,
        &claims,
        &token_user_id,
        owner_of_team,
        admin_ctx.as_ref(),
    )
    .await?;

    if is_locked_system_token(&token_name, only_playground_2026) {
        return delete_token_record(&state, id, &token_key, &token_name, only_playground_2026)
            .await
            .map(|_| Json(serde_json::json!({ "success": true })));
    }

    // 用户手动删除普通 API 令牌时执行 2FA 门禁核验（卡池模式管理员代入态改为核验操作管理员本人安全守卫）
    let totp_code = headers
        .get("x-totp-code")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| query.totp_code.as_deref().filter(|s| !s.trim().is_empty()));
    let imp_admin = if admin_ctx.is_none() && claims.imp_by.is_some() {
        let site = crate::api::settings::load_site_settings(&state).await?;
        if site.is_card_pool_mode() {
            resolve_card_pool_impersonation_admin(&state, &claims, &site)
                .await?
                .map(str::to_string)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(admin_id) = imp_admin.as_deref() {
        crate::api::auth::check_admin_sensitive_guard(&state, admin_id, &headers, totp_code)
            .await?;
    } else {
        crate::api::auth::check_totp_action_guard(
            &state,
            &claims.sub,
            "manage_tokens",
            totp_code,
        )
        .await?;
    }

    delete_token_record(&state, id, &token_key, &token_name, only_playground_2026).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

const TOKEN_PLAIN_READ_MAX_PER_MIN: i64 = 20;
const TOKEN_PLAIN_READ_WINDOW_SECS: u64 = 60;

static TOKEN_PLAIN_READ_LIMITER: std::sync::LazyLock<
    dashmap::DashMap<String, (std::time::Instant, i64)>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

/// 单用户单条取密防批量拉取频控（固定 60 秒窗口最多 20 次）
pub(crate) fn check_token_plain_rate_limit(user_id: &str) -> AppResult<()> {
    let now = std::time::Instant::now();
    let window = std::time::Duration::from_secs(TOKEN_PLAIN_READ_WINDOW_SECS);
    if TOKEN_PLAIN_READ_LIMITER.len() > 4096 {
        TOKEN_PLAIN_READ_LIMITER.retain(|_, (started, _)| now.duration_since(*started) < window);
    }
    let mut entry = TOKEN_PLAIN_READ_LIMITER
        .entry(user_id.to_string())
        .or_insert((now, 0));
    if now.duration_since(entry.0) >= window {
        *entry = (now, 1);
        return Ok(());
    }
    if entry.1 >= TOKEN_PLAIN_READ_MAX_PER_MIN {
        return Err(AppError::TooManyRequests(
            "密钥明文读取过于频繁，请稍后再试".to_string(),
        ));
    }
    entry.1 += 1;
    Ok(())
}

/// 为包含明文 API 密钥的敏感响应附加禁止缓存头，避免浏览器/代理磁盘留痕
pub(crate) fn no_store_json_response<T: serde::Serialize>(payload: T) -> Response {
    let mut resp = Json(payload).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate, private"),
    );
    headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

/// 统一校验当前登录态属于用户本人直连会话（拒绝团队只读浏览会话 `team_view_scope` 与管理员后台代入会话 `imp_by`）
pub(crate) fn ensure_direct_user_secret_session(claims: &auth::Claims) -> AppResult<()> {
    if claims.team_view_scope().is_some() {
        return Err(AppError::Forbidden(
            "当前只读视角不支持读取或签发明文 API 令牌".to_string(),
        ));
    }
    if claims.imp_by.is_some() {
        return Err(AppError::Forbidden(
            "管理员代入视角不支持读取或签发用户明文 API 令牌".to_string(),
        ));
    }
    Ok(())
}

/// 校验并解析「卡池模式 + 合法管理员代入」会话：
/// - 团队只读视角一律禁止；
/// - 常规运营模式下管理员代入一律维持原有拒绝策略（防子管理员越权取密）；
/// - 仅在卡池模式（`site_mode == "card_pool"`）下，允许具备 `tokens` 编辑权限的签发管理员代入创建/查看/管理目标用户令牌，返回 `Ok(Some(admin_id))`；
/// - 非代入直连会话返回 `Ok(None)`。
async fn resolve_card_pool_impersonation_admin<'a>(
    state: &Arc<AppState>,
    claims: &'a auth::Claims,
    site: &crate::models::SiteSettings,
) -> AppResult<Option<&'a str>> {
    if claims.team_view_scope().is_some() {
        return Err(AppError::Forbidden(
            "当前只读视角不支持读取或签发明文 API 令牌".to_string(),
        ));
    }
    let Some(admin_id) = claims.imp_by.as_deref().filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if !site.is_card_pool_mode() {
        return Err(AppError::Forbidden(
            "管理员代入视角不支持读取或签发用户明文 API 令牌".to_string(),
        ));
    }
    let ctx = crate::admin_permission::load_admin_context(state, admin_id).await?;
    crate::admin_permission::require_edit(&ctx, "tokens")?;
    Ok(Some(admin_id))
}

/// 读取单条可还原明文的自有令牌：强校验会话合法性、限流、归属人一致（非本人统一回 404 防 ID 探测）、当前工作空间一致且非系统专用锁定令牌
async fn load_owned_plain_readable_token(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    id: i64,
    allow_card_pool_impersonation: bool,
) -> AppResult<ApiToken> {
    if !allow_card_pool_impersonation {
        ensure_direct_user_secret_session(claims)?;
    }
    check_token_plain_rate_limit(&claims.sub)?;

    let token: ApiToken = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM api_tokens WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Token not found".to_string()))?;

    if token.user_id != claims.sub {
        return Err(AppError::NotFound("Token not found".to_string()));
    }
    let scope = crate::api::user_teams::log_view_for_claims(state, claims).await?;
    if token.team_id != scope.team_id {
        return Err(AppError::Forbidden(
            "当前工作空间无权读取该密钥明文".to_string(),
        ));
    }
    if is_locked_system_token(&token.name, token.only_playground_2026) || token.is_model_source() {
        return Err(AppError::Forbidden(
            "专用密钥不支持查看明文，仅在创建或重置时返回一次".to_string(),
        ));
    }
    Ok(token)
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct PlainTokenRequest {
    #[serde(default)]
    pub totp_code: Option<String>,
}

const TOKEN_SECRET_PURPOSE: &str = "token_secret";

#[derive(Debug, Clone, PartialEq, Eq)]
enum SecretReadFactor {
    Totp,
    Sms(String),
    Email(String),
}

fn mask_secret_mobile(mobile: &str) -> String {
    let chars: Vec<char> = mobile.chars().collect();
    if chars.len() <= 4 {
        return "****".to_string();
    }
    let head = if chars.len() >= 7 { 3 } else { 1 };
    let tail = 4.min(chars.len() - head);
    let stars = chars.len() - head - tail;
    format!(
        "{}{}{}",
        chars[..head].iter().collect::<String>(),
        "*".repeat(stars.max(2)),
        chars[chars.len() - tail..].iter().collect::<String>()
    )
}

fn mask_secret_email(email: &str) -> String {
    let Some((name, domain)) = email.split_once('@') else {
        return "***".to_string();
    };
    let head: String = name.chars().take(1).collect();
    if head.is_empty() {
        format!("***@{domain}")
    } else {
        format!("{head}***@{domain}")
    }
}

/// 复制/展示明文的二次验证因子：已开 2FA 优先；否则已绑定且通道可用的手机号；再否则真实邮箱。
fn resolve_secret_read_factor(
    totp_enabled: i64,
    mobile: &str,
    email: &str,
    sms_ready: bool,
    email_ready: bool,
) -> Result<SecretReadFactor, &'static str> {
    if totp_enabled == 1 {
        return Ok(SecretReadFactor::Totp);
    }
    let mobile = mobile.trim();
    let email = email.trim();
    let has_mobile = !mobile.is_empty();
    let has_email = crate::auth::contact::is_real_email(email);
    if has_mobile && sms_ready {
        return Ok(SecretReadFactor::Sms(mobile.to_string()));
    }
    if has_email && email_ready {
        return Ok(SecretReadFactor::Email(email.to_string()));
    }
    if has_mobile || has_email {
        return Err("已绑定的手机号或邮箱验证通道未配置，请改绑两步验证或联系管理员开通通知");
    }
    Err("复制或查看 API 密钥前，请先绑定手机号、邮箱或两步验证")
}

#[inline]
fn is_in_token_secret_sudo(user_id: &str) -> bool {
    auth::totp::is_in_totp_sudo_session(user_id)
        || auth::totp::is_in_token_contact_sudo_session(user_id)
}

async fn resolve_user_secret_context(
    state: &Arc<AppState>,
    user_id: &str,
) -> AppResult<(crate::models::User, SecretReadFactor)> {
    let user: crate::models::User = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM users WHERE id = ?"),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if user.totp_enabled == 1 {
        return Ok((user, SecretReadFactor::Totp));
    }

    let rows: Vec<(String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT key, value FROM settings WHERE key IN ('login_settings', 'sms_settings', 'smtp_settings')",
    ))
    .fetch_all(&state.db.pool)
    .await?;
    let mut login = crate::api::settings::default_login_settings();
    let mut sms: Option<crate::models::SmsSettings> = None;
    let mut smtp = crate::api::settings::default_smtp_settings();
    for (k, v) in rows {
        match k.as_str() {
            "login_settings" => {
                if let Ok(parsed) = serde_json::from_str(&v) {
                    login = parsed;
                }
            }
            "sms_settings" => {
                if let Ok(mut parsed) = serde_json::from_str::<crate::models::SmsSettings>(&v) {
                    parsed.ensure_legacy_migrated();
                    sms = Some(parsed);
                }
            }
            "smtp_settings" => {
                if let Ok(parsed) = serde_json::from_str(&v) {
                    smtp = parsed;
                }
            }
            _ => {}
        }
    }

    auth::totp::set_totp_sudo_window_minutes(login.effective_totp_sudo_minutes());
    if user.role == "admin" && login.enforce_admin_totp {
        return Err(AppError::Forbidden(
            "ACTION_REQUIRE_TOTP_SETUP:当前系统安全策略要求管理员必须先绑定两步验证 (2FA) 才可继续操作"
                .to_string(),
        ));
    }
    if user.role != "admin" && login.enable_totp && login.is_totp_enforce_mode() {
        return Err(AppError::Forbidden(
            "ACTION_REQUIRE_TOTP_SETUP:当前系统安全策略要求强制开启两步验证，您必须先绑定 2FA 才可继续操作"
                .to_string(),
        ));
    }

    let sms_ready = sms.as_ref().is_some_and(|s| s.credentials_configured());
    let email_ready = !smtp.host.trim().is_empty() && !smtp.from_address.trim().is_empty();
    let mobile = user
        .mobile
        .as_deref()
        .map(crate::auth::contact::canonical_mobile_lenient)
        .unwrap_or_default();
    let email = crate::auth::contact::canonical_email(&user.email);
    let factor =
        resolve_secret_read_factor(user.totp_enabled, &mobile, &email, sms_ready, email_ready)
            .map_err(|msg| {
                if msg.starts_with("复制或查看") {
                    AppError::Forbidden(format!("ACTION_REQUIRE_BIND:{msg}"))
                } else {
                    AppError::BadRequest(msg.to_string())
                }
            })?;
    Ok((user, factor))
}

fn contact_challenge_error(factor: &SecretReadFactor) -> AppError {
    let (channel, masked) = match factor {
        SecretReadFactor::Sms(mobile) => ("sms", mask_secret_mobile(mobile)),
        SecretReadFactor::Email(email) => ("email", mask_secret_email(email)),
        SecretReadFactor::Totp => ("totp", String::new()),
    };
    AppError::Forbidden(format!(
        "ACTION_REQUIRE_CONTACT:{channel}:{masked}:请输入发送到已绑定{dest}的 6 位验证码",
        dest = if channel == "sms" { "手机号" } else { "邮箱" }
    ))
}

/// 复制或展示 API 密钥明文：必须已绑定 2FA、手机号或邮箱，并完成对应二次验证。
/// 通过后写入站点免验窗口（默认 15 分钟），窗口内复制与展示不再重复验证。
async fn check_token_plaintext_guard(
    state: &Arc<AppState>,
    user_id: &str,
    supplied_code: Option<&str>,
) -> AppResult<()> {
    if is_in_token_secret_sudo(user_id) {
        return Ok(());
    }
    let (user, factor) = resolve_user_secret_context(state, user_id).await?;
    let code = supplied_code.unwrap_or("").trim();
    match factor {
        SecretReadFactor::Totp => {
            if code.is_empty() {
                return Err(AppError::Forbidden(
                    "ACTION_REQUIRE_TOTP:复制或查看 API 密钥需要两步验证，请输入 6 位动态验证码或备用代码"
                        .to_string(),
                ));
            }
            crate::api::auth::verify_totp_code_with_lock(state, &user, code).await
        }
        SecretReadFactor::Sms(mobile) => {
            if code.is_empty() {
                return Err(contact_challenge_error(&SecretReadFactor::Sms(mobile)));
            }
            crate::api::auth::verify_sms_code_pub(state, &mobile, code, TOKEN_SECRET_PURPOSE)
                .await?;
            auth::totp::grant_token_contact_sudo_session(user_id);
            Ok(())
        }
        SecretReadFactor::Email(email) => {
            if code.is_empty() {
                return Err(contact_challenge_error(&SecretReadFactor::Email(email)));
            }
            crate::api::auth::verify_email_code_pub(state, &email, code, TOKEN_SECRET_PURPOSE)
                .await?;
            auth::totp::grant_token_contact_sudo_session(user_id);
            Ok(())
        }
    }
}

async fn get_token_plain_inner(
    state: Arc<AppState>,
    claims: auth::Claims,
    headers: axum::http::HeaderMap,
    id: i64,
    body: Option<Json<PlainTokenRequest>>,
) -> AppResult<Response> {
    let site = crate::api::settings::load_site_settings(&state).await?;
    let imp_admin = resolve_card_pool_impersonation_admin(&state, &claims, &site).await?;
    let token = load_owned_plain_readable_token(&state, &claims, id, imp_admin.is_some()).await?;
    let body_code = body.and_then(|Json(b)| b.totp_code);
    let code = crate::api::auth::extract_totp_code(&headers, body_code.as_deref());
    if let Some(admin_id) = imp_admin {
        crate::api::auth::check_admin_sensitive_guard(&state, admin_id, &headers, code).await?;
    } else {
        check_token_plaintext_guard(&state, &claims.sub, code).await?;
    }
    let plain_key = auth::token_crypto::resolve_plain_token_key(&token, &state.config.jwt_secret)?;
    Ok(no_store_json_response(serde_json::json!({ "token_key": plain_key })))
}

/// 按需单条取密（复制 / 展示共用）：须已绑定 2FA、手机号或邮箱并完成二次验证；免验窗口内直接返回。
pub async fn get_token_plain(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    body: Option<Json<PlainTokenRequest>>,
) -> AppResult<Response> {
    get_token_plain_inner(state, claims, headers, id, body).await
}

/// 管理端按需单条取密，与用户端使用同一套二次验证。
pub async fn admin_get_token_plain(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    body: Option<Json<PlainTokenRequest>>,
) -> AppResult<Response> {
    get_token_plain_inner(state, claims, headers, id, body).await
}

/// 向当前账号已绑定的手机号或邮箱发送复制/展示密钥的验证码。已开启 2FA 时不发码。
pub async fn send_token_secret_code(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    ensure_direct_user_secret_session(&claims)?;
    if is_in_token_secret_sudo(&claims.sub) {
        return Ok(Json(serde_json::json!({ "satisfied": true })));
    }
    let (_, factor) = resolve_user_secret_context(&state, &claims.sub).await?;
    let (channel, target_value) = match factor {
        SecretReadFactor::Totp => {
            return Err(AppError::BadRequest(
                "当前账号已开启两步验证，请输入动态验证码".to_string(),
            ));
        }
        SecretReadFactor::Sms(mobile) => ("sms", mobile),
        SecretReadFactor::Email(email) => ("email", email),
    };
    let settings = crate::api::settings::load_all_settings(&state).await?;
    let client_ip = crate::api::auth::extract_client_ip(&headers, &addr);
    crate::api::auth::check_ip_blacklist(&settings.site, &client_ip)?;
    let auth_ctx = crate::api::auth::CodeDispatchAuth {
        user_id: Some(claims.sub.as_str()),
        invite_aff: None,
        rebind_ticket: None,
    };
    let masked = if channel == "sms" {
        crate::api::auth::dispatch_sms_code(
            &state,
            &settings,
            &client_ip,
            &target_value,
            TOKEN_SECRET_PURPOSE,
            auth_ctx,
        )
        .await?;
        mask_secret_mobile(&target_value)
    } else {
        crate::api::auth::dispatch_email_code(
            &state,
            &settings,
            &client_ip,
            &target_value,
            TOKEN_SECRET_PURPOSE,
            auth_ctx,
        )
        .await?;
        mask_secret_email(&target_value)
    };
    Ok(Json(serde_json::json!({
        "satisfied": false,
        "channel": channel,
        "target_masked": masked,
    })))
}

#[derive(serde::Deserialize)]
pub struct RevealTokenRequest {
    #[serde(default)]
    pub totp_code: Option<String>,
}

/// 展示完整密钥。与复制走同一套二次验证；卡池模式管理员代入态改为核验操作管理员本人安全守卫。
pub async fn reveal_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    Json(request): Json<RevealTokenRequest>,
) -> AppResult<Response> {
    let site = crate::api::settings::load_site_settings(&state).await?;
    let imp_admin = resolve_card_pool_impersonation_admin(&state, &claims, &site).await?;
    let token = load_owned_plain_readable_token(&state, &claims, id, imp_admin.is_some()).await?;
    let code = crate::api::auth::extract_totp_code(&headers, request.totp_code.as_deref());
    if let Some(admin_id) = imp_admin {
        crate::api::auth::check_admin_sensitive_guard(&state, admin_id, &headers, code).await?;
    } else {
        check_token_plaintext_guard(&state, &claims.sub, code).await?;
    }
    let plain_key =
        auth::token_crypto::resolve_plain_token_key(&token, &state.config.jwt_secret)?;
    Ok(no_store_json_response(serde_json::json!({
        "token_key": plain_key
    })))
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct ResetTokenUsageRequest {
    /// 可选：指定清空的单项维度：`total` | `daily` | `weekly` | `monthly` | `usage_count`（或 `count`）；
    /// 不传或传 `all` 时清空全部维度
    pub target: Option<String>,
    #[serde(default)]
    pub totp_code: Option<String>,
}

pub(crate) async fn reset_token_usage_record(
    state: &Arc<AppState>,
    token: &ApiToken,
    viewer_id: &str,
    target: &str,
) -> AppResult<ApiToken> {
    if is_locked_system_token(&token.name, token.only_playground_2026) {
        return Err(AppError::BadRequest("系统专用密钥不可修改".to_string()));
    }

    let update_sql = match target.trim() {
        "total" => {
            "UPDATE api_tokens SET quota_used = 0, mc_total_epoch = mc_total_epoch + 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
        }
        "daily" => {
            "UPDATE api_tokens SET daily_quota_used = 0, mc_daily_epoch = mc_daily_epoch + 1, last_reset_day = '', updated_at = CURRENT_TIMESTAMP WHERE id = ?"
        }
        "weekly" => {
            "UPDATE api_tokens SET weekly_quota_used = 0, mc_weekly_epoch = mc_weekly_epoch + 1, last_reset_week = '', updated_at = CURRENT_TIMESTAMP WHERE id = ?"
        }
        "monthly" => {
            "UPDATE api_tokens SET monthly_quota_used = 0, mc_monthly_epoch = mc_monthly_epoch + 1, last_reset_month = '', updated_at = CURRENT_TIMESTAMP WHERE id = ?"
        }
        "usage_count" | "count" => {
            "UPDATE api_tokens SET usage_used = 0, mc_usage_epoch = mc_usage_epoch + 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
        }
        "" | "all" => {
            r#"UPDATE api_tokens SET
               quota_used = 0,
               daily_quota_used = 0,
               weekly_quota_used = 0,
               monthly_quota_used = 0,
               mc_total_epoch = mc_total_epoch + 1,
               mc_daily_epoch = mc_daily_epoch + 1,
               mc_weekly_epoch = mc_weekly_epoch + 1,
               mc_monthly_epoch = mc_monthly_epoch + 1,
               mc_usage_epoch = mc_usage_epoch + 1,
               usage_used = 0,
               last_reset_day = '',
               last_reset_week = '',
               last_reset_month = '',
               updated_at = CURRENT_TIMESTAMP
               WHERE id = ?"#
        }
        other => {
            return Err(AppError::BadRequest(format!(
                "不支持的清空维度: {other}"
            )));
        }
    };

    sqlx::query(&state.db.format_query(update_sql))
        .bind(token.id)
        .execute(&state.db.pool)
        .await?;

    // DB 已清零：丢弃内存限额 slot，避免清零后仍按旧用量拦截
    state.quota_memory.invalidate_token(token.id);
    crate::relay::relay_settings::invalidate_api_token_key(&token.token_key);

    let mut updated: ApiToken = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM api_tokens WHERE id = ?"),
    )
    .bind(token.id)
    .fetch_one(&state.db.pool)
    .await?;

    enrich_token_period_usage(state, std::slice::from_mut(&mut updated), viewer_id).await;
    Ok(updated)
}

/// 原地轮换已有令牌的 `token_key`（支持常规密钥与 `model_source` 专用密钥，禁止重置创作中心2026/移动端APP系统内置单把密钥）：
/// - 保留原 `id`、`kid`、`name`、`token_type`、额度/限频/白名单配置、启停状态及历史调用日志关联；
/// - 立即失效旧密钥的额度、限频与网关鉴权缓存；
/// - 新生成的完整明文 `token_key` 仅在本次返回值中出现一次。
pub(crate) async fn rotate_token_key_record(
    state: &Arc<AppState>,
    token: &ApiToken,
    viewer_id: &str,
) -> AppResult<ApiToken> {
    if is_locked_system_token(&token.name, token.only_playground_2026) {
        return Err(AppError::BadRequest(
            "系统内置专用密钥不支持重置".to_string(),
        ));
    }

    let old_key = token.token_key.clone();
    let plain_key = auth::generate_api_key();
    let protected =
        auth::token_crypto::protect_api_token_key(&plain_key, &state.config.jwt_secret)?;

    sqlx::query(&state.db.format_query(
        "UPDATE api_tokens \
         SET token_key = ?, token_key_enc = ?, token_key_masked = ?, \
             updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?",
    ))
    .bind(&protected.key_hash)
    .bind(&protected.key_enc)
    .bind(&protected.key_masked)
    .bind(token.id)
    .execute(&state.db.pool)
    .await?;

    state.quota_memory.invalidate_token(token.id);
    state.rate_limiter.invalidate_token(token.id);
    crate::relay::relay_settings::invalidate_api_token_key(&old_key);

    let mut updated: ApiToken = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM api_tokens WHERE id = ?"),
    )
    .bind(token.id)
    .fetch_one(&state.db.pool)
    .await?;

    enrich_token_period_usage(state, std::slice::from_mut(&mut updated), viewer_id).await;
    updated.token_key = plain_key;
    Ok(updated)
}

/// 用户端清空本人令牌已用额度
pub async fn reset_token_usage(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    Query(query): Query<ResetTokenUsageRequest>,
    body: Option<Json<ResetTokenUsageRequest>>,
) -> AppResult<Json<ApiToken>> {
    reset_token_usage_inner(
        state,
        claims,
        headers,
        id,
        query,
        body.map(|Json(b)| b),
        None,
    )
    .await
}

/// 管理端清空令牌已用额度
pub async fn admin_reset_token_usage(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    admin_ctx: Option<Extension<crate::admin_permission::AdminContext>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<i64>,
    Query(query): Query<ResetTokenUsageRequest>,
    body: Option<Json<ResetTokenUsageRequest>>,
) -> AppResult<Json<ApiToken>> {
    let ctx = resolve_admin_context(&state, &claims, admin_ctx).await?;
    reset_token_usage_inner(
        state,
        claims,
        headers,
        id,
        query,
        body.map(|Json(b)| b),
        Some(ctx),
    )
    .await
}

async fn reset_token_usage_inner(
    state: Arc<AppState>,
    claims: auth::Claims,
    headers: axum::http::HeaderMap,
    id: i64,
    query: ResetTokenUsageRequest,
    body: Option<ResetTokenUsageRequest>,
    admin_ctx: Option<crate::admin_permission::AdminContext>,
) -> AppResult<Json<ApiToken>> {
    let imp_admin = if admin_ctx.is_none() {
        let site = crate::api::settings::load_site_settings(&state).await?;
        if site.is_maintenance_mode() && claims.role != "admin" {
            return Err(AppError::Forbidden(
                "站点当前处于关站维护模式，暂不支持修改或重置令牌用量".to_string(),
            ));
        }
        if site.is_card_pool_mode() && claims.imp_by.is_some() {
            resolve_card_pool_impersonation_admin(&state, &claims, &site)
                .await?
                .map(str::to_string)
        } else {
            None
        }
    } else {
        None
    };
    let token: ApiToken = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM api_tokens WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Token not found".to_string()))?;

    let is_admin = authorize_token_write(
        &state,
        &claims,
        &token.user_id,
        false,
        admin_ctx.as_ref(),
    )
    .await?;
    if token.team_id > 0 {
        let owner_of_team =
            crate::api::user_teams::caller_owns_token_team(&state, &claims.sub, token.team_id)
                .await?;
        crate::api::user_teams::ensure_team_token_editable(
            &state,
            token.team_id,
            &token.user_id,
            is_admin,
            owner_of_team,
            None,
        )
        .await?;
    }
    if is_locked_system_token(&token.name, token.only_playground_2026) {
        return Err(AppError::BadRequest("系统专用密钥不可修改".to_string()));
    }

    let body_req = body.unwrap_or_default();
    let target = body_req
        .target
        .or(query.target)
        .unwrap_or_else(|| "all".to_string());
    let totp_code = body_req
        .totp_code
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| query.totp_code.as_deref().filter(|s| !s.trim().is_empty()))
        .or_else(|| {
            headers
                .get("x-totp-code")
                .and_then(|v| v.to_str().ok())
                .filter(|s| !s.trim().is_empty())
        });
    if let Some(admin_id) = imp_admin.as_deref() {
        crate::api::auth::check_admin_sensitive_guard(&state, admin_id, &headers, totp_code)
            .await?;
    } else {
        crate::api::auth::check_totp_action_guard(&state, &claims.sub, "manage_tokens", totp_code)
            .await?;
    }

    let updated = reset_token_usage_record(&state, &token, &claims.sub, &target).await?;
    Ok(Json(updated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_read_factor_prefers_totp_then_ready_channel() {
        assert_eq!(
            resolve_secret_read_factor(1, "13800138000", "a@qq.com", true, true),
            Ok(SecretReadFactor::Totp)
        );
        assert_eq!(
            resolve_secret_read_factor(0, "13800138000", "a@qq.com", true, true),
            Ok(SecretReadFactor::Sms("13800138000".into()))
        );
        assert_eq!(
            resolve_secret_read_factor(0, "13800138000", "a@qq.com", false, true),
            Ok(SecretReadFactor::Email("a@qq.com".into()))
        );
        assert_eq!(
            resolve_secret_read_factor(0, "", "user@tokensbyte.local", false, true),
            Err("复制或查看 API 密钥前，请先绑定手机号、邮箱或两步验证")
        );
        assert_eq!(mask_secret_mobile("13800138000"), "138****8000");
        assert_eq!(mask_secret_email("user@qq.com"), "u***@qq.com");
    }

    #[test]
    fn pure_disable_is_not_a_sensitive_token_change() {
        let mut req = UpdateTokenRequest::default();
        req.is_active = Some(0);
        assert!(is_pure_token_disable(&req));

        req.is_active = Some(1);
        assert!(!is_pure_token_disable(&req));

        req.is_active = Some(0);
        req.name = Some("renamed".into());
        assert!(!is_pure_token_disable(&req));
    }

    #[test]
    fn normalize_allowed_ips_trims_and_unifies_separators() {
        assert_eq!(normalize_token_allowed_ips(""), "");
        assert_eq!(normalize_token_allowed_ips("   "), "");
        assert_eq!(normalize_token_allowed_ips("[]"), "");
        assert_eq!(
            normalize_token_allowed_ips(" 203.0.113.10 ， 10.0.0.0/8；\n192.168.1.1 ; "),
            "203.0.113.10,10.0.0.0/8,192.168.1.1"
        );
    }

    #[test]
    fn client_ip_whitelist_supports_exact_cidr_and_wildcard() {
        assert!(is_client_ip_allowed("", "203.0.113.99"));
        assert!(is_client_ip_allowed("   ", "203.0.113.99"));
        assert!(is_client_ip_allowed("[]", "203.0.113.99"));
        assert!(is_client_ip_allowed("10.0.0.1, *", "203.0.113.99"));
        assert!(is_client_ip_allowed("192.168.1.1 10.0.0.1", "10.0.0.1"));

        let rules = "203.0.113.10，10.0.0.0/8; 192.168.1.0/24; 2001:db8::/32";
        assert!(is_client_ip_allowed(rules, "203.0.113.10"));
        assert!(is_client_ip_allowed(rules, "::ffff:203.0.113.10"));
        assert!(is_client_ip_allowed(rules, "10.25.99.1"));
        assert!(is_client_ip_allowed(rules, "192.168.1.250"));
        assert!(!is_client_ip_allowed(rules, "192.168.2.1"));
        assert!(is_client_ip_allowed(rules, "2001:db8:abcd::1"));
        assert!(!is_client_ip_allowed(rules, "2001:db9::1"));
    }

    #[test]
    fn binary_flags_and_console_mask_are_consistent() {
        assert_eq!(normalize_binary_flag(0), 0);
        assert_eq!(normalize_binary_flag(1), 1);
        assert_eq!(normalize_binary_flag(2), 1);
        assert_eq!(normalize_binary_flag(-1), 1);

        let raw = "AbCdEfGhIj1234567890KlMnOpQrStUvWxYz987654";
        let console_masked = mask_token_key_for_console(raw);
        assert_eq!(
            console_masked,
            "AbCdEfGhIj****************987654"
        );
        // 开放接口二次调用 mask_token_key 仍截取真实首 7 尾 4，不产生星号截断错位
        assert_eq!(mask_token_key(&console_masked), "AbCdEfG****7654");
    }

    #[test]
    fn allowed_ips_and_models_validators_enforce_bounds() {
        assert_eq!(
            validate_and_normalize_allowed_ips(" 1.1.1.1 , 1.1.1.1 ; 10.0.0.0/8 ").unwrap(),
            "1.1.1.1,10.0.0.0/8"
        );
        assert_eq!(
            validate_and_normalize_allowed_ips("192.168.1.1 10.0.0.1\t2001:db8::/32 *").unwrap(),
            "192.168.1.1,10.0.0.1,2001:db8::/32,*"
        );
        for invalid in [
            "192.168.1.256",
            "10.0.0.0/33",
            "2001:db8::/129",
            "192.168.1.1:8080",
            "not-an-ip",
        ] {
            assert!(
                validate_and_normalize_allowed_ips(invalid).is_err(),
                "expected invalid rule to be rejected: {invalid}"
            );
        }
        let too_many_ips = (0..=MAX_ALLOWED_IPS_ENTRIES)
            .map(|i| format!("10.0.{}.{}", i / 256, i % 256))
            .collect::<Vec<_>>()
            .join(",");
        assert!(validate_and_normalize_allowed_ips(&too_many_ips).is_err());
        let huge_ip_str = "1".repeat(MAX_ALLOWED_IPS_BYTES * 2 + 1);
        assert!(validate_and_normalize_allowed_ips(&huge_ip_str).is_err());

        assert_eq!(
            validate_and_serialize_allowed_models(vec![
                " gpt-4o ".to_string(),
                "gpt-4o".to_string(),
                "".to_string(),
                "claude-sonnet".to_string(),
            ])
            .unwrap(),
            r#"["gpt-4o","claude-sonnet"]"#
        );
        let too_many_models: Vec<String> = (0..=MAX_ALLOWED_MODELS_COUNT)
            .map(|i| format!("m-{i}"))
            .collect();
        assert!(validate_and_serialize_allowed_models(too_many_models).is_err());
        let too_long_model = vec!["a".repeat(MAX_ALLOWED_MODEL_LEN + 1)];
        assert!(validate_and_serialize_allowed_models(too_long_model).is_err());
    }

    #[test]
    fn plain_token_rate_limit_and_no_store_headers_work() {
        let uid = "test-plain-rate-limit-user-unique";
        TOKEN_PLAIN_READ_LIMITER.remove(uid);
        for _ in 0..TOKEN_PLAIN_READ_MAX_PER_MIN {
            assert!(check_token_plain_rate_limit(uid).is_ok());
        }
        assert!(matches!(
            check_token_plain_rate_limit(uid),
            Err(AppError::TooManyRequests(_))
        ));
        TOKEN_PLAIN_READ_LIMITER.remove(uid);

        let resp = no_store_json_response(serde_json::json!({ "token_key": "sk-test" }));
        assert_eq!(
            resp.headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store, no-cache, must-revalidate, private")
        );
        assert_eq!(
            resp.headers()
                .get(header::PRAGMA)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );
        assert_eq!(
            resp.headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
    }

    #[test]
    fn direct_user_secret_session_rejects_impersonation_and_readonly_view() {
        let secret = "unit-test-secret";
        let normal_jwt = auth::create_token("u_100", "alice", "user", secret).unwrap();
        let normal_claims = auth::validate_token(&normal_jwt, secret).unwrap();
        assert!(ensure_direct_user_secret_session(&normal_claims).is_ok());

        let imp_jwt =
            auth::create_impersonate_token("u_100", "alice", "user", "admin_1", secret).unwrap();
        let imp_claims = auth::validate_token(&imp_jwt, secret).unwrap();
        assert!(matches!(
            ensure_direct_user_secret_session(&imp_claims),
            Err(AppError::Forbidden(_))
        ));

        let tv_jwt =
            auth::create_team_member_view_token("u_100", "alice", "user", 9, "owner_1", secret)
                .unwrap();
        let tv_claims = auth::validate_token(&tv_jwt, secret).unwrap();
        assert!(matches!(
            ensure_direct_user_secret_session(&tv_claims),
            Err(AppError::Forbidden(_))
        ));

        // 验证 Sudo 会话在管理端重置 2FA / 禁用账号调用 revoke_totp_sudo_session 后立即失效，
        // 且邮箱/短信取密专用免验窗口绝不污染全局 totp_sudo_session
        let sudo_uid = "test-sudo-revoke-user-unique";
        auth::totp::grant_token_contact_sudo_session(sudo_uid);
        assert!(auth::totp::is_in_token_contact_sudo_session(sudo_uid));
        assert!(!auth::totp::is_in_totp_sudo_session(sudo_uid));
        auth::totp::grant_totp_sudo_session(sudo_uid);
        assert!(auth::totp::is_in_totp_sudo_session(sudo_uid));
        auth::totp::revoke_totp_sudo_session(sudo_uid);
        assert!(!auth::totp::is_in_totp_sudo_session(sudo_uid));
        assert!(!auth::totp::is_in_token_contact_sudo_session(sudo_uid));
    }

    #[test]
    fn pure_token_status_toggle_distinguishes_toggle_from_edit() {
        let disable_req = UpdateTokenRequest {
            is_active: Some(0),
            ..UpdateTokenRequest::default()
        };
        assert!(is_pure_token_status_toggle(&disable_req));
        assert!(is_pure_token_disable(&disable_req));

        let enable_req = UpdateTokenRequest {
            is_active: Some(1),
            totp_code: Some("123456".to_string()),
            ..UpdateTokenRequest::default()
        };
        assert!(is_pure_token_status_toggle(&enable_req));
        assert!(!is_pure_token_disable(&enable_req));

        let edit_name_req = UpdateTokenRequest {
            is_active: Some(1),
            name: Some("renamed".to_string()),
            ..UpdateTokenRequest::default()
        };
        assert!(!is_pure_token_status_toggle(&edit_name_req));

        let edit_quota_req = UpdateTokenRequest {
            quota_limit: Some(100.0),
            ..UpdateTokenRequest::default()
        };
        assert!(!is_pure_token_status_toggle(&edit_quota_req));
    }
}
