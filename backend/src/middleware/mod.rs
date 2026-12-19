/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

pub mod live_metrics;
pub mod rate_limit;
use std::sync::{Arc, LazyLock};

static IN_FLIGHT_SEMAPHORE: LazyLock<Arc<tokio::sync::Semaphore>> = LazyLock::new(|| {
    let limit = std::env::var("MAX_IN_FLIGHT_REQUESTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    Arc::new(tokio::sync::Semaphore::new(limit))
});

use axum::{
    extract::{Request, State},
    http::header,
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::auth;
use crate::error::AppError;
use crate::AppState;

/// API Key 脱敏：保留前8后4位，中间用 *** 替代（按字符边界截取，防多字节 UTF-8 越界 panic）
fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 12 {
        return "***".to_string();
    }
    let prefix: String = chars[..8].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{}***{}", prefix, suffix)
}

fn mcp_unauthorized(request: &Request, message: &str) -> Response {
    let mut resp = AppError::AuthFailed(message.to_string()).into_response();
    if request_path(request) == "/mcp" {
        let host = request
            .headers()
            .get("x-forwarded-host")
            .or_else(|| request.headers().get(header::HOST))
            .and_then(|v| v.to_str().ok())
            .unwrap_or("localhost");
        let host = host.split(',').next().unwrap_or(host).trim();
        let name = host.split(':').next().unwrap_or(host);
        let local = name == "localhost" || name == "127.0.0.1" || name == "[::1]";
        let https = request
            .headers()
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            == Some("https");
        let proto = if https || !local { "https" } else { "http" };
        let value = format!(
            "Bearer realm=\"mcp\", resource_metadata=\"{proto}://{host}/mcp/.well-known/oauth-protected-resource\""
        );
        if let Ok(header_value) = axum::http::HeaderValue::from_str(&value) {
            resp.headers_mut()
                .insert(header::WWW_AUTHENTICATE, header_value);
        }
    } else {
        resp.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            axum::http::HeaderValue::from_static("Bearer"),
        );
    }
    resp
}

fn request_path(request: &Request) -> String {
    request
        .extensions()
        .get::<axum::extract::OriginalUri>()
        .map(|uri| uri.path().to_string())
        .unwrap_or_else(|| request.uri().path().to_string())
}

fn auth_skip_error_log(path: &str) -> bool {
    path.ends_with("/balance")
        || path == "/v1/logs"
        || path == "/v1/task_logs"
        || path.ends_with("/models")
        || path.contains("/models/")
        || path.ends_with("/health")
        || path.ends_with("favicon.ico")
}

fn header_flag(request: &Request, name: &str) -> bool {
    matches!(
        request.headers().get(name).and_then(|v| v.to_str().ok()),
        Some("1" | "true")
    )
}

fn request_client_ip(request: &Request) -> String {
    let fallback = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
    let addr = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|info| info.0)
        .unwrap_or(fallback);
    crate::api::auth::extract_client_ip(request.headers(), &addr)
}

fn extract_url_authority(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    (!authority.is_empty()).then_some(authority)
}

fn is_loopback_authority(authority: &str) -> bool {
    let host_only = authority
        .strip_prefix("[::1]")
        .map(|_| "[::1]")
        .unwrap_or_else(|| authority.split(':').next().unwrap_or(""));
    matches!(host_only, "localhost" | "127.0.0.1" | "[::1]")
}

/// 判定请求是否具备合法的受信任 Web 浏览器环境上下文（防外部脚本单凭伪造请求头越权）
fn is_trusted_web_context(request: &Request) -> bool {
    let is_dev = matches!(
        std::env::var("APP_ENV")
            .unwrap_or_default()
            .to_lowercase()
            .as_str(),
        "development" | "dev"
    );

    // 1. 生产环境拦截非浏览器 UA 或明显外部命令行/SDK 客户端伪装
    if !is_dev {
        let ua = request
            .headers()
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !ua.contains("mozilla/")
            || ua.contains("curl/")
            || ua.contains("python-")
            || ua.contains("openai")
            || ua.contains("anthropic")
            || ua.contains("go-http-client")
            || ua.contains("postmanruntime")
            || ua.contains("apifox")
            || ua.contains("insomnia")
        {
            return false;
        }
    }

    // 2. 浏览器不可伪造的 Fetch Metadata 凭证：若存在且非同源/同站（如 cross-site / none），立即拒绝
    let fetch_site = request
        .headers()
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok());
    if let Some(site) = fetch_site {
        if site != "same-origin" && site != "same-site" {
            return false;
        }
    }

    // 3. 精确校验 Origin / Referer 的 URL Authority 是否与当前 Host、前端地址或本地回环地址匹配
    let host = request
        .headers()
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim();
    let host_is_local = is_loopback_authority(host);
    let front = std::env::var("PUBLIC_FRONTEND_URL").ok();
    let front_authority = front.as_deref().and_then(|f| {
        extract_url_authority(f).or_else(|| Some(f.trim()).filter(|s| !s.is_empty()))
    });
    for hdr in ["origin", "referer"] {
        if let Some(val) = request.headers().get(hdr).and_then(|v| v.to_str().ok()) {
            if let Some(auth) = extract_url_authority(val) {
                if (!host.is_empty() && auth.eq_ignore_ascii_case(host))
                    || (host_is_local && is_loopback_authority(auth))
                    || front_authority.is_some_and(|fa| auth.eq_ignore_ascii_case(fa))
                {
                    return true;
                }
            }
        }
    }

    if matches!(fetch_site, Some("same-origin" | "same-site")) {
        return true;
    }

    // 4. 开发环境宽松放行（避免本地无头测试受阻）
    is_dev
}

/// 精确路径段前缀匹配（`"/v1/files"` 仅命中 `"/v1/files"` 或 `"/v1/files/..."`，防误伤同前缀路由）。
#[inline]
fn has_path_prefix(path: &str, prefix: &str) -> bool {
    path == prefix || path.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/'))
}

/// TKEAPI 模型源专用令牌禁止访问的非模型中继路径（仅允许模型推理/异步任务中继与余额/模型列表查询，
/// 物理阻断下游分站越权读写或删除源站主账号的素材库、可灵扩展资产、火山素材与历史日志）。
#[inline]
fn is_model_source_disallowed_path(path: &str) -> bool {
    path == "/api"
        || ["/mcp", "/v1/files", "/kling", "/v1/plugin", "/v1/logs", "/v1/task_logs"]
            .iter()
            .any(|&p| has_path_prefix(path, p))
}

/// 仅对只读查询及异步任务取消放行额度检查；素材库 `/v1/files*` 的物理删除不得跳过额度/状态限制。
#[inline]
fn should_skip_quota_check(method: &axum::http::Method, path: &str) -> bool {
    *method == axum::http::Method::GET
        || (*method == axum::http::Method::DELETE && !has_path_prefix(path, "/v1/files"))
}

fn playground_allowed(token: &crate::models::ApiToken, request: &Request) -> bool {
    // TKEAPI 模型源专用密钥仅允许 TKEAPI 模型源运营插件出站中继携带专用头调用模型中继端点，禁止越界访问用户资产与日志
    if token.is_model_source() {
        if is_model_source_disallowed_path(request.uri().path()) {
            return false;
        }
        return header_flag(request, crate::api::tokens::MODEL_SOURCE_RELAY_HEADER);
    }
    let only_pg = token.only_playground == 1;
    let only_pg2026 = token.only_playground_2026 == 1;
    if !only_pg && !only_pg2026 {
        return true;
    }
    // 创作中心与移动端受限令牌禁止调用 /mcp 协议端点
    if request.uri().path().starts_with("/mcp") {
        return false;
    }
    let pg = header_flag(request, "x-playground");
    let pg2026 = header_flag(request, "x-playground-2026");
    let has_pg_flag = if only_pg && only_pg2026 {
        pg || pg2026
    } else if only_pg2026 {
        pg2026
    } else {
        pg
    };
    if !has_pg_flag {
        return false;
    }
    // 原生 App 没有浏览器同源上下文，凭 X-Playground-2026 请求头放行，但拦截跨站网页或外部 CLI/SDK 盗用
    if crate::api::tokens::is_mobile_app_token(&token.name, token.only_playground_2026) {
        if request
            .headers()
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|site| site == "cross-site")
        {
            return false;
        }
        let ua = request
            .headers()
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ua.contains("curl/")
            || ua.contains("python-")
            || ua.contains("openai")
            || ua.contains("anthropic")
            || ua.contains("go-http-client")
            || ua.contains("postmanruntime")
            || ua.contains("apifox")
            || ua.contains("insomnia")
        {
            return false;
        }
        return true;
    }

    // 来源防御：受限令牌必须由合法的 Web 演练场前端发起，防止外部命令行或脚本伪装
    is_trusted_web_context(request)
}

fn ip_whitelisted(token: &crate::models::ApiToken, request: &Request) -> bool {
    let trimmed = token.allowed_ips.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return true;
    }
    let ip = request_client_ip(request);
    crate::api::tokens::is_client_ip_allowed(trimmed, &ip)
}

async fn record_auth_error(
    state: &Arc<AppState>,
    skip_log: bool,
    user_id: &str,
    token_id: Option<i64>,
    team_id: i64,
    status: u16,
    path: &str,
    message: &str,
) {
    if skip_log {
        return;
    }
    let sql = state.db.format_query(
        "INSERT INTO logs (log_id, user_id, channel_id, token_id, team_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, status_code, endpoint, error_message, latency_ms, is_stream, upstream_url, action_type, is_completed) VALUES (?, ?, 0, ?, ?, 'unknown', 0, 0, 0, 0.0, ?, ?, ?, 0, 0, '', '', 1)"
    );
    let log_id = format!("log_{}", ulid::Ulid::new().to_string().to_lowercase());
    if sqlx::query(&sql)
        .bind(&log_id)
        .bind(user_id)
        .bind(token_id.unwrap_or(0))
        .bind(team_id.max(0))
        .bind(status as i64)
        .bind(path)
        .bind(message)
        .execute(&state.db.pool)
        .await
        .is_ok()
    {
        crate::relay::upstream_headers::note_request_log_id(&log_id);
    }
}

/// Public announcements also accept anonymous readers. Bearer sessions follow the normal auth checks.
pub async fn optional_auth_middleware(
    state: State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    if request.headers().contains_key(header::AUTHORIZATION) {
        return auth_middleware(state, request, next).await;
    }
    next.run(request).await
}

/// Extract user claims from JWT token in Authorization header
pub async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let auth_header = match request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        Some(h) => h,
        None => return AppError::Unauthorized.into_response(),
    };

    let token = match auth_header.strip_prefix("Bearer ") {
        Some(t) => t,
        None => return AppError::Unauthorized.into_response(),
    };

    let claims = match auth::validate_token(token, &state.config.jwt_secret) {
        Ok(c) => c,
        Err(_) => return AppError::Unauthorized.into_response(),
    };

    if claims.role == "admin" {
        crate::relay::vendor_callback::note_browser_origin(request.headers());
        crate::api::auth::note_verified_console_origin(request.headers());
    }

    // 团队创建者「查看成员空间」只读会话：强制实时校验归属关系 + 严格只读路由白名单
    if let Some((view_team_id, _)) = claims.team_view_scope() {
        if !is_valid_team_member_view(&state, &claims).await {
            return AppError::Unauthorized.into_response();
        }
        let req_path = request_path(&request);
        if !is_allowed_team_member_view_request(request.method(), &req_path, view_team_id) {
            return AppError::Forbidden("当前处于查看成员只读视角，不支持此操作".to_string())
                .into_response();
        }
        request.extensions_mut().insert(claims);
        return next.run(request).await;
    }

    // Verify user still exists, is active (or impersonated by an active admin), and token was issued after last password change
    match verify_claims_active(&state, &claims).await {
        Ok(true) => {
            if claims.imp_by.is_none() {
                let user_id = claims.sub.clone();
                let ip = request_client_ip(&request);
                crate::api::auth::note_last_active_ip(&state, &user_id, &ip);
            }
            request.extensions_mut().insert(claims);
            next.run(request).await
        }
        Ok(false) => AppError::Unauthorized.into_response(),
        Err(e) => {
            tracing::warn!("Database error in auth_middleware: {}", e);
            AppError::Internal("Database connection error".to_string()).into_response()
        }
    }
}

#[derive(serde::Deserialize, Default)]
struct SiteSessionPolicy {
    #[serde(default)]
    admin_path: String,
    #[serde(default)]
    site_mode: String,
}

fn parse_site_session_policy(raw: Option<&str>) -> SiteSessionPolicy {
    raw.and_then(|s| serde_json::from_str::<SiteSessionPolicy>(s).ok())
        .unwrap_or_default()
}

#[inline]
fn is_card_pool_mode_str(site_mode: &str) -> bool {
    site_mode
        .trim()
        .eq_ignore_ascii_case(crate::models::settings::SITE_MODE_CARD_POOL)
}

/// 统一只读会话验活（SSOT）：校验普通/管理员账号活跃态、改密失效时间、后台安全地址绑定指纹、管理员代入会话、团队只读视角及卡池模式门禁
pub(crate) async fn verify_claims_active(
    state: &AppState,
    claims: &auth::Claims,
) -> Result<bool, sqlx::Error> {
    if claims.team_view_scope().is_some() {
        return Ok(is_valid_team_member_view(state, claims).await);
    }

    if claims.imp_by.is_some() {
        let target_exists: Option<i64> = sqlx::query_scalar(
            &state.db.format_query("SELECT 1::BIGINT FROM users WHERE id = ?"),
        )
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?;
        if target_exists.is_none() {
            return Ok(false);
        }
        return Ok(is_valid_admin_impersonation(state, claims).await);
    }

    if claims.role == "admin" {
        let admin_row: Option<(i64, Option<crate::time_system::DbTs>, String, Option<String>)> =
            sqlx::query_as(&state.db.format_query(
                "SELECT is_active, password_changed_at, role, \
                        (SELECT value FROM settings WHERE key = 'site_settings') \
                 FROM users WHERE id = ?",
            ))
            .bind(&claims.sub)
            .fetch_optional(&state.db.pool)
            .await?;
        let Some((active, password_changed_at, role, site_raw)) = admin_row else {
            return Ok(false);
        };
        let policy = parse_site_session_policy(site_raw.as_deref());
        return Ok(active != 0
            && role == "admin"
            && password_changed_at
                .and_then(|ts| ts.to_utc())
                .is_none_or(|utc| (claims.iat as i64) >= utc.timestamp())
            && auth::admin_entry_fingerprint_matches(
                claims.admin_entry_hash.as_deref(),
                &policy.admin_path,
                &state.config.jwt_secret,
            ));
    }

    let user_row: Option<(i64, Option<crate::time_system::DbTs>, Option<String>)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT is_active, password_changed_at, \
                    (SELECT value FROM settings WHERE key = 'site_settings') \
             FROM users WHERE id = ?",
        ),
    )
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((active, password_changed_at, site_raw)) = user_row else {
        return Ok(false);
    };
    let policy = parse_site_session_policy(site_raw.as_deref());
    // 卡池模式下立即吊销全部普通用户直连会话（仅保留管理员与后台代入会话）
    if is_card_pool_mode_str(&policy.site_mode) {
        return Ok(false);
    }

    Ok(active != 0
        && password_changed_at
            .and_then(|ts| ts.to_utc())
            .is_none_or(|utc| (claims.iat as i64) >= utc.timestamp()))
}

/// 校验管理员代入会话（`claims.imp_by`）的签发管理员是否仍处于启用状态、未改密失效且绑定当前后台安全地址
pub async fn is_valid_admin_impersonation(state: &AppState, claims: &auth::Claims) -> bool {
    let Some(admin_id) = claims.imp_by.as_deref().filter(|s| !s.is_empty()) else {
        return false;
    };
    sqlx::query_as::<_, (i64, Option<crate::time_system::DbTs>, Option<String>)>(
        &state.db.format_query(
            "SELECT is_active, password_changed_at, \
                    (SELECT value FROM settings WHERE key = 'site_settings') \
             FROM users WHERE id = ? AND role = 'admin'",
        ),
    )
    .bind(admin_id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten()
    .is_some_and(|(admin_active, admin_pwd_changed, site_raw)| {
        let policy = parse_site_session_policy(site_raw.as_deref());
        admin_active != 0
            && admin_pwd_changed
                .and_then(|ts| ts.to_utc())
                .is_none_or(|utc| (claims.iat as i64) >= utc.timestamp())
            && auth::admin_entry_fingerprint_matches(
                claims.admin_entry_hash.as_deref(),
                &policy.admin_path,
                &state.config.jwt_secret,
            )
    })
}

/// 校验团队创建者「查看成员空间」只读会话：
/// 1) 非卡池模式；
/// 2) 签发者仍启用、未改密且开启团队功能；
/// 3) 团队仍处于激活态且归属该签发者；
/// 4) 被查看成员仍在团队激活成员列表中且为普通用户。
pub async fn is_valid_team_member_view(state: &AppState, claims: &auth::Claims) -> bool {
    if claims.role != "user" || claims.imp_by.is_some() {
        return false;
    }
    let Some((team_id, owner_id)) = claims.team_view_scope() else {
        return false;
    };
    sqlx::query_as::<_, (i64, Option<crate::time_system::DbTs>, i64, Option<String>)>(
        &state.db.format_query(
            "SELECT owner.is_active, owner.password_changed_at, \
                    COALESCE(owner.team_enabled_override, ul.team_enabled, 0::BIGINT), \
                    (SELECT value FROM settings WHERE key = 'site_settings') \
             FROM users owner \
             LEFT JOIN user_levels ul ON owner.user_group = ul.group_key \
             JOIN user_teams t ON t.id = ? AND t.owner_user_id = owner.id AND t.status = 1 \
             JOIN user_team_members m ON m.team_id = t.id AND m.user_id = ? AND m.status = 1 \
             JOIN users target ON target.id = m.user_id AND target.role = 'user' \
             WHERE owner.id = ?",
        ),
    )
    .bind(team_id)
    .bind(&claims.sub)
    .bind(owner_id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten()
    .is_some_and(|(owner_active, owner_pwd_changed, team_enabled, site_raw)| {
        let policy = parse_site_session_policy(site_raw.as_deref());
        !is_card_pool_mode_str(&policy.site_mode)
            && owner_active != 0
            && team_enabled == 1
            && owner_pwd_changed
                .and_then(|ts| ts.to_utc())
                .is_none_or(|utc| (claims.iat as i64) >= utc.timestamp())
    })
}

/// 卡池模式：判定该公开页面路径在 Nginx 侧是否配置了 `error_page 418 = @portal_spa` 回落
fn is_card_pool_spa_fallback_path(path: &str) -> bool {
    if path.ends_with(".md") {
        return false;
    }
    matches!(
        path,
        "/portal-root"
            | "/portal-about"
            | "/portal-contact"
            | "/portal-devdocs"
            | "/portal-blog"
            | "/home"
            | "/home-pro"
            | "/docs"
            | "/models"
    ) || path.starts_with("/portal-lang/")
        || path.starts_with("/portal-devdocs/")
        || path.starts_with("/portal-blog/")
        || path.starts_with("/home/")
        || path.starts_with("/home-pro/")
        || path.starts_with("/docs/")
        || path.starts_with("/models/")
}

/// 卡池模式公开门户/SEO/静态页拦截：
/// - `/robots.txt` 与 `/portal-robots.txt` 输出 `Disallow: /` 阻止搜索引擎抓取；
/// - Nginx 配有 418 回落 `@portal_spa` 的页面返回 418，由前端 SPA 统一输出纯标准 404；
/// - 静态门户资源、`.md`、sitemap、llms、法律页与 manifest 直接返回标准 404（无站点品牌信息）。
pub async fn guard_card_pool_public(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let is_card_pool = crate::api::settings::load_site_settings(&state)
        .await
        .is_ok_and(|s| s.is_card_pool_mode());
    if !is_card_pool {
        return next.run(request).await;
    }
    let path = request_path(&request);
    if path == "/robots.txt" || path == "/portal-robots.txt" {
        return (
            axum::http::StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (header::CACHE_CONTROL, "private, no-store"),
            ],
            "User-agent: *\nDisallow: /\n",
        )
            .into_response();
    }
    let status = if is_card_pool_spa_fallback_path(&path) {
        axum::http::StatusCode::IM_A_TEAPOT
    } else {
        axum::http::StatusCode::NOT_FOUND
    };
    (status, [(header::CACHE_CONTROL, "private, no-store")]).into_response()
}

/// 卡池模式公开内容 API 拦截：
/// 仅放行已通过服务端验活的管理员会话与管理员代入会话（确保管理端文档浏览与代入用户控制台正常）；
/// 匿名及非授权请求直接返回空体 404，杜绝公开内容/插件列表/模型广场指纹暴露。
pub async fn guard_card_pool_public_api(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let is_card_pool = crate::api::settings::load_site_settings(&state)
        .await
        .is_ok_and(|s| s.is_card_pool_mode());
    if !is_card_pool {
        return next.run(request).await;
    }
    if crate::api::settings::resolve_active_claims_optional(&state, request.headers())
        .await
        .is_some()
    {
        return next.run(request).await;
    }
    (
        axum::http::StatusCode::NOT_FOUND,
        [(header::CACHE_CONTROL, "private, no-store")],
    )
        .into_response()
}

/// 团队创建者「查看成员空间」严格只读路由白名单：
/// 仅放行 GET/HEAD/OPTIONS 及两个无副作用的下载签名签发 POST 路由，物理隔离成员个人钱包/资料/其他团队及全部写操作。
pub(crate) fn is_allowed_team_member_view_request(
    method: &axum::http::Method,
    raw_path: &str,
    view_team_id: i64,
) -> bool {
    let stripped = raw_path
        .strip_prefix("/api/v1")
        .or_else(|| raw_path.strip_prefix("/api"))
        .unwrap_or(raw_path);
    let path = stripped.trim_end_matches('/');
    if *method == axum::http::Method::POST {
        return matches!(
            path,
            "/playground/download-sign" | "/playground-2026/download-sign"
        );
    }
    if !matches!(
        *method,
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    ) {
        return false;
    }
    if matches!(
        path,
        "/console/bootstrap"
            | "/announcements/public"
            | "/user/profile"
            | "/user-teams/context"
            | "/dashboard"
            | "/dashboard/models_30d"
            | "/metrics/live"
            | "/tokens"
            | "/logs"
            | "/task_logs"
            | "/playground/download-file"
            | "/plugins/playground_2026/playground-public-config"
            | "/playground-2026/health"
            | "/playground-2026/workflows"
            | "/playground-2026/assets"
            | "/playground-2026/outputs"
            | "/playground-2026/resources"
            | "/playground-2026/albums"
            | "/playground-2026/conversations"
            | "/playground-2026/storage-stats"
            | "/playground-2026/team-filter-options"
            | "/playground-2026/model-configs"
            | "/playground-2026/prefs"
            | "/playground-2026/skills"
            | "/playground-2026/skill-categories"
            | "/playground-2026/demo-image"
            | "/playground-2026/download-file"
            | "/plugins/file_library/overview"
            | "/plugins/file_library/files"
            | "/plugins/file_library/folders"
            | "/plugins/file_library/logs"
    ) {
        return true;
    }
    if let Some(rest) = path.strip_prefix("/plugins/file_library/files/") {
        if let Some(fid) = rest
            .strip_suffix("/content")
            .or_else(|| rest.strip_suffix("/download-url"))
            .or_else(|| rest.strip_suffix("/text-preview"))
        {
            return !fid.is_empty() && !fid.contains('/');
        }
        return false;
    }
    if let Some(tid_str) = path.strip_prefix("/user-teams/") {
        return tid_str.parse::<i64>().ok() == Some(view_team_id);
    }
    if let Some(rest) = path.strip_prefix("/logs/") {
        if let Some(id_seg) = rest.strip_suffix("/detail") {
            return !id_seg.is_empty() && !id_seg.contains('/');
        }
        return false;
    }
    if let Some(id_seg) = path.strip_prefix("/playground-2026/workflows/") {
        return !id_seg.is_empty() && !id_seg.contains('/');
    }
    if let Some(rest) = path.strip_prefix("/playground-2026/conversations/") {
        if let Some(id_seg) = rest.strip_suffix("/messages") {
            return !id_seg.is_empty() && !id_seg.contains('/');
        }
        return false;
    }
    false
}

/// Require admin role
pub async fn admin_middleware(request: Request, next: Next) -> Response {
    let claims = match request.extensions().get::<auth::Claims>() {
        Some(c) => c,
        None => return AppError::Unauthorized.into_response(),
    };

    if claims.role != "admin" {
        return AppError::Forbidden("Admin access required".to_string()).into_response();
    }

    next.run(request).await
}

/// 管理端写操作（POST/PUT/PATCH/DELETE）校验管理员等级 edit 权限。
/// 仅挂在 admin_routes / 插件 admin nest，不覆盖用户端、登录、回调、relay。
pub async fn admin_write_middleware(
    State(state): State<Arc<AppState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let method = request.method();
    if matches!(
        *method,
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    ) {
        return next.run(request).await;
    }

    let claims = match request.extensions().get::<auth::Claims>() {
        Some(c) => c.clone(),
        None => return AppError::Unauthorized.into_response(),
    };
    // 用户端账号不走等级 edit；管理员走用户端接口由 route_map 白名单放行
    if claims.role != "admin" {
        return next.run(request).await;
    }
    // nest 后 request.uri 会丢掉前缀，必须用原始路径才能命中 /plugins /assets 等 map
    let path = request
        .extensions()
        .get::<axum::extract::OriginalUri>()
        .map(|uri| uri.path().to_string())
        .unwrap_or_else(|| request.uri().path().to_string());
    match crate::admin_permission::enforce_admin_write(&state, &claims, &path).await {
        Ok(Some(ctx)) => {
            request.extensions_mut().insert(ctx);
            next.run(request).await
        }
        Ok(None) => next.run(request).await,
        Err(err) => err.into_response(),
    }
}

/// Normalize vendor-specific API auth formats to standard Authorization header
/// Supports: x-api-key / X-Api-Key (Anthropic & Volcengine)
///           x-goog-api-key (Google Gemini)
///           ?key=xxx query parameter (Google Gemini)
fn normalize_request_auth(request: &mut Request) {
    let has_non_empty_auth = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| !s.trim().is_empty());
    if !has_non_empty_auth {
        // 1. Try x-api-key or X-Api-Key (Anthropic & Volcengine)
        if let Some(key) = request
            .headers()
            .get("x-api-key")
            .or_else(|| request.headers().get("X-Api-Key"))
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            if let Ok(val) = format!("Bearer {}", key).parse() {
                request.headers_mut().insert(header::AUTHORIZATION, val);
                return;
            }
        }

        // 2. Try x-goog-api-key (Google Gemini)
        if let Some(key) = request
            .headers()
            .get("x-goog-api-key")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            if let Ok(val) = format!("Bearer {}", key).parse() {
                request.headers_mut().insert(header::AUTHORIZATION, val);
                return;
            }
        }

        // 3. Try ?key= query parameter (Google Gemini)
        if let Some(query) = request.uri().query() {
            for pair in query.split('&') {
                if let Some(key) = pair
                    .strip_prefix("key=")
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                {
                    if let Ok(val) = format!("Bearer {}", key).parse() {
                        request.headers_mut().insert(header::AUTHORIZATION, val);
                    }
                    break;
                }
            }
        }
    }
}

/// 按 RFC 7235/6750 大小写不敏感提取 Bearer / Token 凭据
#[inline]
fn extract_relay_auth_token(auth_header: &str) -> Option<&str> {
    let trimmed = auth_header.trim();
    let (scheme, rest) = trimmed.split_once(char::is_whitespace)?;
    if scheme.eq_ignore_ascii_case("bearer") || scheme.eq_ignore_ascii_case("token") {
        let key = rest.trim();
        (!key.is_empty()).then_some(key)
    } else {
        None
    }
}

/// Extract API token (sk-xxx) for relay endpoints
pub async fn api_key_middleware(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let fut = crate::relay::upstream_headers::with_request_log_id_scope(
        api_key_middleware_inner(state, request, next),
    );
    #[cfg(feature = "commercial_plugins")]
    return crate::api::plugins::error_mapping::with_relay_error_scope(fut).await;
    #[cfg(not(feature = "commercial_plugins"))]
    fut.await
}

async fn api_key_middleware_inner(
    state: Arc<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    // 防托管接口递归死循环：凡携带托管出站防环头再次打回本站，立即拒绝
    if request
        .headers()
        .contains_key(crate::models::channel::HOSTING_HOP_HEADER)
    {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({
                "error": {
                    "message": "检测到托管接口循环递归调用，已被安全网关拦截",
                    "type": "invalid_request_error",
                    "code": "hosting_loop_detected"
                }
            })),
        )
            .into_response();
    }

    normalize_request_auth(&mut request);

    let path = request_path(&request);
    let skip_log = auth_skip_error_log(&path);
    let client_ip = request_client_ip(&request);

    let auth_header = match request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        Some(h) => h,
        None => {
            // 缺失认证头按来源 IP 限流，防无鉴权扫描灌爆 logs 表
            if !state.rate_limiter.record_relay_auth_invalid(&client_ip) {
                return AppError::TooManyRequests(
                    "Too many unauthorized requests from this IP, please retry later".to_string(),
                )
                .into_response();
            }
            if !skip_log {
                crate::relay_debug!("[Auth] {} | 缺少 Authorization 请求头", path);
            }
            record_auth_error(
                &state,
                skip_log,
                "unknown",
                None,
                0,
                401,
                &path,
                "Missing Authorization Header",
            )
            .await;
            return mcp_unauthorized(&request, "Missing Authorization Header");
        }
    };

    let api_key = match extract_relay_auth_token(auth_header) {
        Some(k) => k,
        None => {
            if !state.rate_limiter.record_relay_auth_invalid(&client_ip) {
                return AppError::TooManyRequests(
                    "Too many unauthorized requests from this IP, please retry later".to_string(),
                )
                .into_response();
            }
            crate::relay_debug!(
                "[Auth] {} | Bearer 格式错误, header={}",
                path,
                mask_key(auth_header)
            );
            record_auth_error(
                &state,
                skip_log,
                "unknown",
                None,
                0,
                401,
                &path,
                "Invalid Bearer Token Format",
            )
            .await;
            return mcp_unauthorized(&request, "Invalid Bearer Token Format");
        }
    };

    // 先无锁只读检查是否已因连续无效 Key 触发本分钟爆破熔断：
    // 正常 IP 直接走 lookup_api_token（单次哈希、绝不误杀冷缓存合法 Key）；
    // 已熔断 IP 仍放行命中正缓存的同 NAT 合法 Key，其余直接 429 挡在数据库之外。
    let lookup_res = if state.rate_limiter.is_relay_auth_ip_blocked(&client_ip) {
        let Some(cached) = crate::relay::relay_settings::lookup_cached_api_token(api_key) else {
            return AppError::TooManyRequests(
                "Too many invalid API key attempts from this IP, please retry later".to_string(),
            )
            .into_response();
        };
        Ok(Some(cached))
    } else {
        crate::relay::relay_settings::lookup_api_token(&state.db, api_key).await
    };

    // 门禁顺序：
    // 1. is_active == 1 且未超 30 天闲置且归属账户启用 → 放行
    // 2. is_active == 0（归属人手动禁用）→ 403 API key disabled
    // 3. 归属账户已禁用 或 is_active == 2（随账号封禁自动禁用）→ 403 Account disabled
    // 4. is_active == 3 或超 30 天未调用（闲置自动关闭）→ 403 提示需手动重新开启
    let token: crate::models::ApiToken = match lookup_res {
            Ok(Some(hit))
                if hit.token.is_active == crate::models::TOKEN_ACTIVE
                    && hit.owner_active
                    && !hit.token.is_idle_expired() =>
            {
                let t = hit.token;
                crate::relay_debug!(
                    "[Auth] {} | 令牌验证通过: key={}, token_id={}, user={}",
                    path,
                    mask_key(api_key),
                    t.id,
                    t.user_id
                );
                t
            }
            Ok(Some(hit)) if hit.token.is_active == crate::models::TOKEN_DISABLED_BY_USER => {
                let t = hit.token;
                crate::relay_debug!(
                    "[Auth] {} | 令牌已禁用: key={}, token_id={}, user={}",
                    path,
                    mask_key(api_key),
                    t.id,
                    t.user_id
                );
                record_auth_error(
                    &state,
                    skip_log,
                    &t.user_id,
                    Some(t.id),
                    t.team_id,
                    403,
                    &path,
                    "API key disabled",
                )
                .await;
                return AppError::Forbidden("API key disabled".to_string()).into_response();
            }
            Ok(Some(hit))
                if !hit.owner_active
                    || hit.token.is_active == crate::models::TOKEN_DISABLED_BY_ACCOUNT =>
            {
                let t = hit.token;
                crate::relay_debug!(
                    "[Auth] {} | 归属账户已禁用: key={}, token_id={}, user={}",
                    path,
                    mask_key(api_key),
                    t.id,
                    t.user_id
                );
                record_auth_error(
                    &state,
                    skip_log,
                    &t.user_id,
                    Some(t.id),
                    t.team_id,
                    403,
                    &path,
                    "Account disabled",
                )
                .await;
                return AppError::Forbidden("Account disabled".to_string()).into_response();
            }
            Ok(Some(hit)) => {
                let t = hit.token;
                if crate::api::tokens::try_lazy_disable_idle_token(&state, &t).await {
                    crate::relay_debug!(
                        "[Auth] {} | 令牌超30天闲置已自动关闭: key={}, token_id={}, user={}",
                        path,
                        mask_key(api_key),
                        t.id,
                        t.user_id
                    );
                    record_auth_error(
                        &state,
                        skip_log,
                        &t.user_id,
                        Some(t.id),
                        t.team_id,
                        403,
                        &path,
                        crate::models::TOKEN_INACTIVE_30D_ERROR_MSG,
                    )
                    .await;
                    return AppError::Forbidden(
                        crate::models::TOKEN_INACTIVE_30D_ERROR_MSG.to_string(),
                    )
                    .into_response();
                }
                t
            }
            Ok(None) => {
                state.rate_limiter.record_relay_auth_invalid(&client_ip);
                crate::relay_debug!("[Auth] {} | 无效 API Key: key={}", path, mask_key(api_key));
                record_auth_error(
                    &state,
                    skip_log,
                    "unknown",
                    None,
                    0,
                    401,
                    &path,
                    "Invalid API Key",
                )
                .await;
                return mcp_unauthorized(&request, "Invalid API Key");
            }
            Err(e) => return AppError::Internal(format!("Database error: {}", e)).into_response(),
        };

    if !playground_allowed(&token, &request) {
        let msg = if token.is_model_source() {
            "该令牌仅限 TKEAPI 模型源插件中继使用"
        } else if token.only_playground == 1 && token.only_playground_2026 == 1 {
            "该令牌仅能在创作中心或创作中心2026内使用"
        } else if token.only_playground_2026 == 1 {
            "该令牌仅能在创作中心2026内使用"
        } else {
            "该令牌仅能在创作中心内使用"
        };
        record_auth_error(
            &state,
            skip_log,
            &token.user_id,
            Some(token.id),
            token.team_id,
            403,
            &path,
            "This API key is restricted to Playground use only",
        )
        .await;
        return AppError::Forbidden(msg.to_string()).into_response();
    }

    // IP 白名单前置拦截：在过期/绑定策略/额度校验之前阻断非白名单来源，防止凭窃取 Key 探测令牌状态或放大查询
    if !ip_whitelisted(&token, &request) {
        let msg = format!("IP {} not whitelisted", client_ip);
        record_auth_error(
            &state,
            skip_log,
            &token.user_id,
            Some(token.id),
            token.team_id,
            403,
            &path,
            &msg,
        )
        .await;
        return AppError::Forbidden(msg).into_response();
    }

    if token.is_expired() {
        record_auth_error(
            &state,
            skip_log,
            &token.user_id,
            Some(token.id),
            token.team_id,
            403,
            &path,
            "API key expired",
        )
        .await;
        return AppError::Forbidden("API key expired".to_string()).into_response();
    }

    let mut refreshed_token = None;
    let skip_quota_check = should_skip_quota_check(request.method(), &path);
    // 创作中心专用密钥创建时不查绑定；个人空间（team_id = 0）会扣费的调用在预扣前拒绝，团队空间与查询/取消仍放行。
    if !skip_quota_check
        && token.team_id <= 0
        && crate::api::tokens::is_dedicated_token(&token.name, token.only_playground_2026)
    {
        if let Err(err) =
            crate::api::tokens::ensure_system_token_bind_policy(&state, &token.user_id).await
        {
            let msg = err.message();
            record_auth_error(
                &state,
                skip_log,
                &token.user_id,
                Some(token.id),
                token.team_id,
                403,
                &path,
                &msg,
            )
            .await;
            return AppError::Forbidden(msg).into_response();
        }
    }
    if !skip_quota_check && token.has_any_quota_limit() {
        let timedisplay =
            crate::api::date_helper::resolve_user_timedisplay_name(&state.db, &token.user_id).await;
        if let Err(e) = state.quota_memory.check_quota(&token, &timedisplay) {
            #[cfg(feature = "commercial_plugins")]
            let merchant_token = crate::relay::merchant_reservation::recheck_exhausted(&state.db, &token).await.ok().flatten();
            #[cfg(not(feature = "commercial_plugins"))]
            let merchant_token: Option<crate::models::ApiToken> = None;
            if let Some(current) = merchant_token.filter(|current| playground_allowed(current, &request)) {
                if !ip_whitelisted(&current, &request) {
                    let msg = format!("IP {} not whitelisted", client_ip);
                    record_auth_error(&state, skip_log, &current.user_id, Some(current.id), current.team_id, 403, &path, &msg).await;
                    return AppError::Forbidden(msg).into_response();
                }
                refreshed_token = Some(current);
            } else {
                let err_msg = e.to_string();
                record_auth_error(
                    &state,
                    skip_log,
                    &token.user_id,
                    Some(token.id),
                    token.team_id,
                    403,
                    &path,
                    &err_msg,
                )
                .await;
                return AppError::Forbidden(err_msg).into_response();
            }
        }
    }

    let token = refreshed_token.unwrap_or(token);

    if token.rps_limit > 0 && !state.rate_limiter.check_rps(token.id, token.rps_limit) {
        record_auth_error(
            &state,
            skip_log,
            &token.user_id,
            Some(token.id),
            token.team_id,
            429,
            &path,
            "RPS limit exceeded",
        )
        .await;
        return AppError::TooManyRequests("RPS limit exceeded".to_string()).into_response();
    }

    if token.rpm_limit > 0 && !state.rate_limiter.check_rpm(token.id, token.rpm_limit) {
        record_auth_error(
            &state,
            skip_log,
            &token.user_id,
            Some(token.id),
            token.team_id,
            429,
            &path,
            "RPM limit exceeded",
        )
        .await;
        return AppError::TooManyRequests("RPM limit exceeded".to_string()).into_response();
    }

    let in_flight_permit = match tokio::time::timeout(
        std::time::Duration::from_secs(3),
        IN_FLIGHT_SEMAPHORE.clone().acquire_owned(),
    )
    .await
    {
        Ok(Ok(p)) => p,
        _ => {
            record_auth_error(
                &state,
                skip_log,
                &token.user_id,
                Some(token.id),
                token.team_id,
                429,
                &path,
                "In-flight concurrency limit reached, anti-avalanche triggered",
            )
            .await;
            return AppError::TooManyRequests(
                "系统并发处理饱和，触发防雪崩保护，请稍后重试".to_string(),
            )
            .into_response();
        }
    };

    crate::api::auth::note_last_active_ip(&state, &token.user_id, &client_ip);
    crate::api::tokens::touch_token_last_used_if_stale(&state, &token);
    let (global_guard, user_guard) = live_metrics::begin_request(&token.user_id, token.id);
    let in_flight_guard = Arc::new(in_flight_permit);
    request.extensions_mut().insert(token);
    request
        .extensions_mut()
        .insert(Arc::clone(&in_flight_guard));
    let mut response = next.run(request).await;
    let task_guards = live_metrics::LiveMetricsTaskGuards::new(global_guard, user_guard);
    // SSE 的 extensions 随响应头发出即被释放：在途指标改随 Body 生命周期（流结束 / 客户端断开才归还）
    let is_event_stream = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.starts_with("text/event-stream"));
    #[cfg(feature = "commercial_plugins")]
    {
        let status = response.status().as_u16();
        if (400..600).contains(&status)
            && status != 499
            && !is_event_stream
            && !skip_log
            && !crate::api::plugins::error_mapping::is_relay_handled()
            && crate::api::plugins::error_mapping::is_relay_active()
        {
            let body_too_large = response
                .headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<usize>().ok())
                .is_some_and(|len| len > 64 * 1024);
            if !body_too_large {
                let (mut parts, body) = response.into_parts();
                match axum::body::to_bytes(body, 64 * 1024).await {
                    Ok(bytes) => {
                        let body_str = String::from_utf8_lossy(&bytes);
                        if let Some(rewritten) =
                            crate::api::plugins::error_mapping::process_relay_error(
                                &body_str,
                                &body_str,
                                status,
                                "",
                            )
                        {
                            if let Some(new_status) = rewritten
                                .status_code
                                .and_then(|c| axum::http::StatusCode::from_u16(c).ok())
                            {
                                parts.status = new_status;
                            }
                            parts.headers.remove(header::CONTENT_LENGTH);
                            crate::api::plugins::error_mapping::insert_mapping_header(
                                &mut parts.headers,
                                &rewritten.code,
                            );
                            response = Response::from_parts(
                                parts,
                                axum::body::Body::from(rewritten.text),
                            );
                        } else {
                            response = Response::from_parts(parts, axum::body::Body::from(bytes));
                        }
                    }
                    Err(_) => {
                        parts.headers.remove(header::CONTENT_LENGTH);
                        response =
                            Response::from_parts(parts, axum::body::Body::from("Upstream error"));
                    }
                }
            }
        }
    }
    if is_event_stream {
        use futures::StreamExt;
        let (parts, body) = response.into_parts();
        let body = body.into_data_stream().map(move |chunk| {
            let _ = &task_guards;
            chunk
        });
        response = Response::from_parts(parts, axum::body::Body::from_stream(body));
    } else {
        response.extensions_mut().insert(task_guards);
    }
    response.extensions_mut().insert(in_flight_guard);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Method;

    #[test]
    fn team_member_view_route_sandbox_allows_team_reads_and_blocks_mutations_or_personal() {
        // 放行团队空间内只读路由
        assert!(is_allowed_team_member_view_request(&Method::GET, "/api/v1/dashboard", 7));
        assert!(is_allowed_team_member_view_request(&Method::GET, "/api/v1/user-teams/context", 7));
        assert!(is_allowed_team_member_view_request(&Method::GET, "/api/v1/user-teams/7", 7));
        assert!(is_allowed_team_member_view_request(&Method::GET, "/api/v1/logs/123/detail", 7));
        assert!(is_allowed_team_member_view_request(&Method::GET, "/api/v1/plugins/playground_2026/playground-public-config", 7));
        assert!(is_allowed_team_member_view_request(&Method::GET, "/api/v1/playground-2026/workflows/99", 7));
        assert!(is_allowed_team_member_view_request(&Method::GET, "/api/v1/playground-2026/conversations/c1/messages", 7));
        assert!(is_allowed_team_member_view_request(&Method::POST, "/api/v1/playground/download-sign", 7));
        assert!(is_allowed_team_member_view_request(&Method::POST, "/api/v1/playground-2026/download-sign", 7));

        // 严格拦截所有写操作
        assert!(!is_allowed_team_member_view_request(&Method::POST, "/api/v1/user-teams/context", 7));
        assert!(!is_allowed_team_member_view_request(&Method::POST, "/api/v1/tokens", 7));
        assert!(!is_allowed_team_member_view_request(&Method::POST, "/api/v1/tokens/1/reveal", 7));
        assert!(!is_allowed_team_member_view_request(&Method::DELETE, "/api/v1/tokens/1", 7));
        assert!(!is_allowed_team_member_view_request(&Method::PUT, "/api/v1/user/profile", 7));
        assert!(!is_allowed_team_member_view_request(&Method::POST, "/api/v1/playground-2026/init-storage", 7));
        assert!(!is_allowed_team_member_view_request(&Method::POST, "/api/v1/playground-2026/workflows", 7));

        // 严格拦截其他团队与个人敏感路由
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/user-teams/8", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/user-teams", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/user/wallet", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/user/recharge_records", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/user/kyc", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/user/model-vouchers", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/plugins/playground_2026/storage-config", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/playground-2026/recover-by-log-id", 7));
        assert!(!is_allowed_team_member_view_request(&Method::GET, "/api/v1/playground-2026/admin/skills", 7));
    }

    #[test]
    fn relay_auth_token_extraction_is_case_insensitive_for_scheme() {
        assert_eq!(extract_relay_auth_token("Bearer sk-abc123"), Some("sk-abc123"));
        assert_eq!(extract_relay_auth_token("bearer sk-abc123"), Some("sk-abc123"));
        assert_eq!(extract_relay_auth_token("BEARER   sk-abc123  "), Some("sk-abc123"));
        assert_eq!(extract_relay_auth_token("Token sk-abc123"), Some("sk-abc123"));
        assert_eq!(extract_relay_auth_token("token sk-abc123"), Some("sk-abc123"));
        assert_eq!(extract_relay_auth_token("Bearer   "), None);
        assert_eq!(extract_relay_auth_token("Basic dXNlcjpwYXNz"), None);
        assert!(auth_skip_error_log("/v1/models"));
        assert!(auth_skip_error_log("/v1/models/gpt-4o"));
        assert!(auth_skip_error_log("/anthropic/v1/models"));
        assert!(auth_skip_error_log("/v1/balance"));
        assert!(!auth_skip_error_log("/v1/chat/completions"));
    }

    #[test]
    fn model_source_token_blocks_user_asset_and_log_paths_but_allows_model_relay() {
        // 严禁访问用户私有资产、扩展管理与日志查询
        assert!(is_model_source_disallowed_path("/mcp"));
        assert!(is_model_source_disallowed_path("/mcp/sse"));
        assert!(is_model_source_disallowed_path("/v1/files"));
        assert!(is_model_source_disallowed_path("/v1/files/file_123/content"));
        assert!(is_model_source_disallowed_path("/kling/ab12c/v1/general/custom-voices"));
        assert!(is_model_source_disallowed_path("/api"));
        assert!(is_model_source_disallowed_path("/v1/plugin/ab12c/assets"));
        assert!(is_model_source_disallowed_path("/v1/logs"));
        assert!(is_model_source_disallowed_path("/v1/task_logs"));

        // 放行全部标准大模型推理、异步任务、音频与余额/模型探测端点
        assert!(!is_model_source_disallowed_path("/v1/chat/completions"));
        assert!(!is_model_source_disallowed_path("/v1/videos/generations"));
        assert!(!is_model_source_disallowed_path("/v1/models"));
        assert!(!is_model_source_disallowed_path("/v1/balance"));
        assert!(!is_model_source_disallowed_path("/api/v3/contents/generations/tasks"));
        assert!(!is_model_source_disallowed_path("/api/v3/tts/create"));
        assert!(!is_model_source_disallowed_path(
            "/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming"
        ));
        assert!(!is_model_source_disallowed_path("/anthropic/v1/messages"));
    }

    #[test]
    fn file_library_delete_does_not_skip_quota_check() {
        assert!(should_skip_quota_check(&Method::GET, "/v1/videos/task_1"));
        assert!(should_skip_quota_check(&Method::DELETE, "/v1/videos/task_1"));
        assert!(should_skip_quota_check(&Method::GET, "/v1/files"));
        assert!(!should_skip_quota_check(&Method::DELETE, "/v1/files/file_123"));
        assert!(!should_skip_quota_check(&Method::DELETE, "/v1/files/folders/fld_1"));
        assert!(!should_skip_quota_check(&Method::POST, "/v1/files"));
    }

    #[test]
    fn relay_unauthorized_includes_www_authenticate_bearer() {
        let req = axum::http::Request::builder()
            .uri("/v2/generations")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = mcp_unauthorized(&req, "Invalid API Key");
        assert_eq!(resp.status(), axum::http::StatusCode::UNAUTHORIZED);
        assert_eq!(
            resp.headers().get(header::WWW_AUTHENTICATE).and_then(|v| v.to_str().ok()),
            Some("Bearer")
        );

        let mcp_req = axum::http::Request::builder()
            .uri("/mcp")
            .header(header::HOST, "api.example.com")
            .body(axum::body::Body::empty())
            .unwrap();
        let mcp_resp = mcp_unauthorized(&mcp_req, "Missing Authorization Header");
        assert_eq!(mcp_resp.status(), axum::http::StatusCode::UNAUTHORIZED);
        assert_eq!(
            mcp_resp.headers().get(header::WWW_AUTHENTICATE).and_then(|v| v.to_str().ok()),
            Some("Bearer realm=\"mcp\", resource_metadata=\"https://api.example.com/mcp/.well-known/oauth-protected-resource\"")
        );
    }

    #[test]
    fn card_pool_session_policy_and_spa_fallback_paths() {
        let policy = parse_site_session_policy(Some(
            r#"{"admin_path":"secret99","site_mode":"card_pool"}"#,
        ));
        assert_eq!(policy.admin_path, "secret99");
        assert!(is_card_pool_mode_str(&policy.site_mode));
        assert!(!is_card_pool_mode_str("normal"));
        assert!(!is_card_pool_mode_str(""));

        for path in [
            "/portal-root",
            "/portal-about",
            "/portal-lang/en/about",
            "/home",
            "/home-pro/blog/1",
            "/docs",
            "/docs/quick-start",
            "/models",
            "/models/gpt-4o",
        ] {
            assert!(
                is_card_pool_spa_fallback_path(path),
                "expected 418 SPA fallback for {path}"
            );
        }
        for path in [
            "/docs.md",
            "/models.md",
            "/sitemap.xml",
            "/llms.txt",
            "/portal/index.html",
            "/portal-pro/index.html",
            "/legal/terms",
            "/manifest.webmanifest",
            "/mcp",
        ] {
            assert!(
                !is_card_pool_spa_fallback_path(path),
                "expected direct 404 for {path}"
            );
        }
    }
}
