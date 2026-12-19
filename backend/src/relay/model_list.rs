/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! GET /v1/models, GET /v1/models/{model_id}, GET /v1beta/models, GET /v1beta/models/{model_id},
//! GET /api/v3/models, GET /api/v3/models/{model_id}, GET /anthropic/v1/models & GET /api/compatible/v1/models
//! 返回系统模型列表与单模型元数据，数据源为模型广场已启用的模型。
//! 响应格式兼容 OpenAI 标准、Anthropic Messages SDK（携带 `anthropic-version` 头时自动附带标准字段）与 Google Gemini 原生格式。

use crate::api::plugins::{
    marketplace_viewer_for_user_id, mp_admin_open_all, mp_enabled, mp_open_all_level_ids,
    mp_priority_mode, mp_visible_to_with_priority, parse_mp_level_ids, parse_mp_level_mode,
    parse_mp_model_priority_mode,
};
use crate::error::{AppError, AppResult};
use crate::models::{ApiToken, Channel};
use crate::relay::router::get_cached_active_channels;
use crate::AppState;
use axum::{
    extract::{Extension, Path, State},
    http::{HeaderMap, Uri},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

#[cfg(feature = "commercial_plugins")]
async fn merchant_model_ids(pool: &sqlx::PgPool, user_id: &str) -> AppResult<Option<std::collections::HashSet<String>>> {
    let merchant_id: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1")
        .bind(user_id).fetch_optional(pool).await?;
    match merchant_id {
        Some(0) => Ok(None),
        Some(id) if id > 0 => {
            Ok(Some(crate::api::plugins::manager::merchant_models_for_pool(pool, id, Some(user_id)).await?.into_keys().collect()))
        }
        _ => Err(crate::error::AppError::Forbidden("令牌所属用户不存在或商户归属无效".into())),
    }
}

/// 判定模型列表请求是否应返回 Google Gemini 原生格式（`{ "models": [{ "name": "models/..." }] }`）
pub fn is_gemini_models_request(uri: &Uri, headers: &HeaderMap) -> bool {
    uri.path().starts_with("/v1beta/")
        || headers.contains_key("x-goog-api-key")
        || uri
            .query()
            .is_some_and(|q| q.split('&').any(|pair| pair.starts_with("key=")))
}

/// 判定非 Gemini 请求是否来自 Anthropic SDK / Claude Code（携带 `anthropic-version` 请求头或走 `/anthropic/` 路由）
#[inline]
pub fn is_anthropic_models_request(uri: &Uri, headers: &HeaderMap) -> bool {
    !is_gemini_models_request(uri, headers)
        && (headers.contains_key("anthropic-version") || uri.path().starts_with("/anthropic/"))
}

struct VisibleModelEntry {
    model_id: String,
    display_name: String,
    description: Option<String>,
    owned_by: String,
    created: i64,
    created_rfc3339: String,
}

/// 构造单条 Google Gemini 原生模型描述对象
pub fn format_gemini_model_item(
    model_id: &str,
    display_name: &str,
    description: Option<&str>,
) -> Value {
    let bare_id = model_id.trim_start_matches("models/");
    let title = if display_name.trim().is_empty() {
        bare_id
    } else {
        display_name.trim()
    };
    json!({
        "name": format!("models/{}", bare_id),
        "baseModelId": bare_id,
        "displayName": title,
        "description": description.unwrap_or(""),
        "supportedGenerationMethods": [
            "generateContent",
            "streamGenerateContent"
        ]
    })
}

fn format_openai_or_anthropic_model_item(entry: &VisibleModelEntry, anthropic: bool) -> Value {
    if anthropic {
        let title = if entry.display_name.trim().is_empty() {
            entry.model_id.as_str()
        } else {
            entry.display_name.trim()
        };
        json!({
            "id": entry.model_id,
            "type": "model",
            "display_name": title,
            "created_at": entry.created_rfc3339,
            "object": "model",
            "created": entry.created,
            "owned_by": entry.owned_by,
        })
    } else {
        json!({
            "id": entry.model_id,
            "object": "model",
            "created": entry.created,
            "owned_by": entry.owned_by,
        })
    }
}

async fn resolve_visible_models(
    state: &Arc<AppState>,
    token: &ApiToken,
) -> AppResult<Vec<VisibleModelEntry>> {
    if token.id > 0 {
        let rate_key = format!("v1_token_models:{}", token.id);
        if !state.rate_limiter.check_heavy_query(&rate_key, 120) {
            return Err(AppError::TooManyRequests(
                "模型列表查询过于频繁，请稍后再试".into(),
            ));
        }
    }

    let team_perm = if token.team_id > 0 {
        Some(
            crate::relay::proxy::team_wallet::resolve_team_model_permission(
                state,
                token.team_id,
                &token.user_id,
            )
            .await?,
        )
    } else {
        None
    };
    let perm_user_id = team_perm
        .as_ref()
        .map(|p| p.owner_user_id.as_str())
        .unwrap_or(token.user_id.as_str());

    // 1. 获取权限归属用户（个人为调用者，团队为创建者）所属分组与等级
    let (user_group, level_id) =
        crate::relay::proxy::team_wallet::resolve_user_group_and_level_id(&state.db, perm_user_id)
            .await?;

    // 2. 获取站点活跃渠道（带内存缓存），并筛选当前权限归属用户可用的渠道
    let all_active_channels = get_cached_active_channels(&state.db).await?;
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&tz_name);

    let ug_str = format!("\"{}\"", user_group);
    let level_id_str = level_id.to_string();
    let level_str = format!("\"{}\"", level_id_str);

    let usable_channels: Vec<&Channel> = all_active_channels
        .iter()
        .filter(|c| {
            if !c.has_available_quota(&now_day, &now_week, &now_month)
                || !c.matches_user_group(&ug_str, &level_str)
            {
                return false;
            }
            let excludes = c.get_exclude_user_groups();
            !excludes.contains(&user_group) && !excludes.contains(&level_id_str)
        })
        .collect();

    if usable_channels.is_empty() {
        return Ok(Vec::new());
    }

    // 3. 统计可用渠道支持的模型范围（空模型渠道不作为通配渠道）
    let has_wildcard_channel = usable_channels.iter().any(|c| {
        let m = c.models.trim();
        m.contains("\"*\"")
    });

    let (supported_mids, supported_model_ids): (
        std::collections::HashSet<String>,
        std::collections::HashSet<String>,
    ) = if has_wildcard_channel {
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

    // 4. 读取模型广场配置（若开启则兼容特定用户等级的可见性限制；团队继承创建者显示权限）
    let (viewer, configs) =
        if crate::api::plugins::is_plugin_enabled(state, "model_marketplace").await {
            (
                Some(marketplace_viewer_for_user_id(state, perm_user_id).await),
                crate::api::plugins::load_plugin_configs_pub(state, "model_marketplace")
                    .await
                    .unwrap_or_default(),
            )
        } else {
            (None, std::collections::HashMap::new())
        };
    let display_mode = configs
        .get("mp_display_mode")
        .map(|s| s.as_str())
        .unwrap_or("blacklist");
    let is_blacklist = display_mode == "blacklist";
    let admin_open_all = mp_admin_open_all(&configs);
    let open_all_level_ids = mp_open_all_level_ids(&configs);
    let global_priority_mode = mp_priority_mode(&configs);

    // 5. 查询已激活且已上架的模型及其厂商信息（同步排除已关闭插件的 MediaKit 预置模型）
    let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
    let models_sql = format!(
        "SELECT * FROM models WHERE is_active = 1 AND is_listed = 1{volc_filter} ORDER BY sort_order DESC, id ASC"
    );
    let models: Vec<crate::models::Model> =
        sqlx::query_as(&state.db.format_query(&models_sql))
            .fetch_all(&state.db.pool)
            .await?;

    let providers: Vec<crate::models::ModelProvider> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_providers WHERE is_active = 1"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    // A merchant's API token can only advertise models that are currently in its resale pool.
    // Resolve this outside the shared marketplace cache and fail on database errors.
    #[cfg(feature = "commercial_plugins")]
    let merchant_models = merchant_model_ids(&state.db.pool, &token.user_id).await?;

    let mut entries: Vec<VisibleModelEntry> = Vec::new();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();

    for m in &models {
        #[cfg(feature = "commercial_plugins")]
        if merchant_models.as_ref().is_some_and(|listed| !listed.contains(&m.mid)) {
            continue;
        }
        // A. 渠道运行支撑性校验：必须有通配渠道，或渠道明确配置支持该 mid / model_id
        let channel_supported = has_wildcard_channel
            || supported_mids.contains(&m.mid)
            || supported_model_ids.contains(&m.model_id);
        if !channel_supported {
            continue;
        }

        if !token.is_model_allowed(&m.model_id)
            || team_perm
                .as_ref()
                .is_some_and(|p| !p.scope.is_model_allowed(&m.model_id))
        {
            continue;
        }

        if let Some(viewer) = viewer {
            let config_key = format!("mp_model_id_{}", m.id);
            let model_conf: Value = configs
                .get(&config_key)
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or_else(|| json!({}));
            let level_ids = parse_mp_level_ids(&model_conf);
            let level_mode = parse_mp_level_mode(&model_conf);
            let is_enabled = mp_enabled(&model_conf, is_blacklist);
            let model_priority =
                parse_mp_model_priority_mode(&model_conf).unwrap_or(global_priority_mode);
            if !mp_visible_to_with_priority(
                is_enabled,
                &level_ids,
                level_mode,
                viewer,
                admin_open_all,
                open_all_level_ids.as_deref(),
                model_priority,
            ) {
                continue;
            }
        }

        if !seen.insert(m.model_id.as_str()) {
            continue;
        }

        let owned_by = m
            .provider_id
            .and_then(|pid| providers.iter().find(|p| p.id == pid))
            .map(|p| p.name_en.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                m.provider_id
                    .and_then(|pid| providers.iter().find(|p| p.id == pid))
                    .map(|p| p.name.as_str())
            })
            .unwrap_or("system")
            .to_string();

        let created = parse_timestamp(&m.created_at);
        let created_rfc3339 = chrono::DateTime::<chrono::Utc>::from_timestamp(created, 0)
            .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string());

        entries.push(VisibleModelEntry {
            model_id: m.model_id.clone(),
            display_name: m.name.clone(),
            description: m.description.clone(),
            owned_by,
            created,
            created_rfc3339,
        });
    }

    Ok(entries)
}

/// GET /v1/models | /v1beta/models | /api/v3/models | /anthropic/v1/models | /api/compatible/v1/models — 获取可用模型列表
pub async fn list_models(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    uri: Uri,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let gemini_format = is_gemini_models_request(&uri, &headers);
    let anthropic_format = is_anthropic_models_request(&uri, &headers);
    let entries = resolve_visible_models(&state, &token).await?;

    if gemini_format {
        let models: Vec<Value> = entries
            .iter()
            .map(|e| format_gemini_model_item(&e.model_id, &e.display_name, e.description.as_deref()))
            .collect();
        return Ok(Json(json!({ "models": models })));
    }

    let data: Vec<Value> = entries
        .iter()
        .map(|e| format_openai_or_anthropic_model_item(e, anthropic_format))
        .collect();
    if anthropic_format {
        let first_id = entries.first().map(|e| e.model_id.as_str());
        let last_id = entries.last().map(|e| e.model_id.as_str());
        return Ok(Json(json!({
            "object": "list",
            "data": data,
            "has_more": false,
            "first_id": first_id,
            "last_id": last_id,
        })));
    }

    Ok(Json(json!({
        "object": "list",
        "data": data,
    })))
}

/// GET /v1/models/{model_id} | /v1beta/models/{model_id} | /api/v3/models/{model_id} | /anthropic/v1/models/{model_id} — 查询单个可用模型详情（兼容 OpenAI / Anthropic / Google GenAI SDK）
pub async fn get_model(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Path(raw_model_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let target = raw_model_id.trim().trim_start_matches("models/").trim();
    if target.is_empty() {
        return Err(AppError::NotFound("Model not found".into()));
    }
    let gemini_format = is_gemini_models_request(&uri, &headers);
    let anthropic_format = is_anthropic_models_request(&uri, &headers);
    let entries = resolve_visible_models(&state, &token).await?;

    let Some(entry) = entries.iter().find(|e| {
        let bare = e.model_id.trim_start_matches("models/");
        e.model_id == target || bare == target
    }) else {
        return Err(AppError::NotFound(format!("Model '{}' not found", target)));
    };

    if gemini_format {
        return Ok(Json(format_gemini_model_item(
            &entry.model_id,
            &entry.display_name,
            entry.description.as_deref(),
        )));
    }

    Ok(Json(format_openai_or_anthropic_model_item(
        entry,
        anthropic_format,
    )))
}

/// 将数据库时间字符串解析为 Unix 时间戳（秒）
/// 支持多种格式，解析失败时返回 0
fn parse_timestamp(s: &str) -> i64 {
    // 尝试 ISO 8601 / PostgreSQL 默认格式
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f") {
        return dt.and_utc().timestamp();
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
        return dt.and_utc().timestamp();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return dt.timestamp();
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderMap, HeaderValue, Uri};

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires a disposable schema-only database in MERCHANT_TEST_FULL_SCHEMA_URL"]
    async fn merchant_model_list_http_uses_pricing_and_preserves_platform_models() {
        let url = std::env::var("MERCHANT_TEST_FULL_SCHEMA_URL").expect("set a disposable schema-only database URL");
        let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
        assert!(name.starts_with("merchant_goal_signup_full_"), "test requires a disposable database");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('owner-model', '900001', 'owner_model', 'owner@model.test', 'unused'), ('merchant-model', '900002', 'merchant_model', 'merchant@model.test', 'unused'), ('direct-model', '900003', 'direct_model', 'direct@model.test', 'unused')").execute(&pool).await.unwrap();
        let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('owner-model', 'MODELTEST', 'Model test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'merchant-model'").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO api_tokens (user_id, token_key) VALUES ('merchant-model', 'merchant-model-test-key'), ('direct-model', 'direct-model-test-key')").execute(&pool).await.unwrap();
        let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, is_active) VALUES ('model test', 'tokens', 'standard', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, is_active, is_listed) VALUES ('goodmid', 'good', 'good-model', $1, 1, 1), ('badmid', 'bad', 'bad-model', $1, 1, 1)").bind(rule).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('goodmid', 1, 1, 2), ('badmid', 1, 1, 0.5)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'goodmid', 1, 1), ($1, 'badmid', 0.5, 1)").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO channels (name, provider_type, base_url, api_key, status, models) VALUES ('model test', 'openai', 'https://example.invalid', 'unused', 1, '[\"*\"]')").execute(&pool).await.unwrap();
        let state = Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: "test".into(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let app = axum::Router::new().route("/models", axum::routing::get(list_models))
            .layer(axum::middleware::from_fn_with_state(state.clone(), crate::middleware::api_key_middleware)).with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(client.get(format!("{base}/models")).send().await.unwrap().status(), reqwest::StatusCode::UNAUTHORIZED);
        let response = client.get(format!("{base}/models")).bearer_auth("merchant-model-test-key").send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body: serde_json::Value = response.json().await.unwrap();
        let ids: Vec<&str> = body["data"].as_array().unwrap().iter().filter_map(|item| item["id"].as_str()).collect();
        assert!(ids.contains(&"good-model"));
        assert!(!ids.contains(&"bad-model"));
        let response = client.get(format!("{base}/models")).bearer_auth("direct-model-test-key").send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body: serde_json::Value = response.json().await.unwrap();
        let ids: Vec<&str> = body["data"].as_array().unwrap().iter().filter_map(|item| item["id"].as_str()).collect();
        assert!(ids.contains(&"good-model") && ids.contains(&"bad-model"));
        sqlx::query("UPDATE mc_merchant_models SET ratio = 1 WHERE model_mid = 'badmid'").execute(&pool).await.unwrap();
        let body: serde_json::Value = client.get(format!("{base}/models")).bearer_auth("merchant-model-test-key").send().await.unwrap().json().await.unwrap();
        let ids: Vec<&str> = body["data"].as_array().unwrap().iter().filter_map(|item| item["id"].as_str()).collect();
        assert!(ids.contains(&"bad-model"));
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('other-owner-model', '900004', 'other_owner_model', 'other@model.test', 'unused')").execute(&pool).await.unwrap();
        let other_merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('other-owner-model', 'OTHERTEST', 'Other merchant', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let mut ownership = pool.begin().await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'merchant-model'").bind(other_merchant).execute(&mut *ownership).await.unwrap();
        let body: serde_json::Value = client.get(format!("{base}/models")).bearer_auth("merchant-model-test-key").send().await.unwrap().json().await.unwrap();
        assert_eq!(body["data"].as_array().unwrap().len(), 2);
        ownership.commit().await.unwrap();
        let body: serde_json::Value = client.get(format!("{base}/models")).bearer_auth("merchant-model-test-key").send().await.unwrap().json().await.unwrap();
        assert!(body["data"].as_array().unwrap().is_empty());
        server.abort();
        pool.close().await;
    }

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn merchant_model_list_only_contains_enabled_pool_intersection() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        for statement in [
            "CREATE TEMP TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            "CREATE TEMP TABLE users (id TEXT PRIMARY KEY, merchant_id BIGINT NOT NULL)",
            "CREATE TEMP TABLE mc_merchants (id BIGINT PRIMARY KEY, status BIGINT NOT NULL, cost_discount FLOAT8 NOT NULL DEFAULT 1)",
            "CREATE TEMP TABLE mc_merchant_models (merchant_id BIGINT NOT NULL, model_mid TEXT NOT NULL, is_listed BIGINT NOT NULL, ratio FLOAT8 NOT NULL DEFAULT 1, sort_order BIGINT NOT NULL DEFAULT 0)",
            "CREATE TEMP TABLE mc_pool_models (model_mid TEXT PRIMARY KEY, is_enabled BIGINT NOT NULL, min_ratio FLOAT8 NOT NULL DEFAULT 1, max_ratio FLOAT8 NOT NULL DEFAULT 10)",
            "CREATE TEMP TABLE models (mid TEXT NOT NULL, is_active BIGINT NOT NULL, is_listed BIGINT NOT NULL, billing_rule_id BIGINT, id BIGSERIAL PRIMARY KEY, name TEXT NOT NULL DEFAULT 'model', model_id TEXT NOT NULL DEFAULT 'model', provider_id BIGINT, type_id BIGINT, api_provider_id BIGINT, group_ratios TEXT NOT NULL DEFAULT '{}', pre_deduction FLOAT8 NOT NULL DEFAULT 0, forward_rule_ids TEXT, enable_log_content BIGINT NOT NULL DEFAULT 0, site_discount FLOAT8 NOT NULL DEFAULT 1, site_discount_enabled BIGINT NOT NULL DEFAULT 0, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), updated_at TIMESTAMPTZ NOT NULL DEFAULT now())",
            "CREATE TEMP TABLE billing_rules (id BIGINT PRIMARY KEY, name TEXT NOT NULL DEFAULT '', is_active BIGINT NOT NULL, billing_type TEXT NOT NULL, billing_rule TEXT NOT NULL, extended_config TEXT NOT NULL DEFAULT '{}', pricing_tiers TEXT NOT NULL DEFAULT '[]', prompt_rate FLOAT8 NOT NULL DEFAULT 0, completion_rate FLOAT8 NOT NULL DEFAULT 0, cached_rate FLOAT8 NOT NULL DEFAULT 0, claude_cache_creation_rate FLOAT8 NOT NULL DEFAULT 0, claude_cache_read_rate FLOAT8 NOT NULL DEFAULT 0, fixed_rate FLOAT8 NOT NULL DEFAULT 0, duration_rate FLOAT8 NOT NULL DEFAULT 0)",
            "INSERT INTO billing_rules (id, is_active, billing_type, billing_rule) VALUES (1, 1, 'tokens', 'standard'), (2, 0, 'tokens', 'standard'), (3, 1, 'requests', 'video_quality')",
            "INSERT INTO billing_rules (id, is_active, billing_type, billing_rule, extended_config) VALUES (4, 1, 'duration', 'fal_ref_video', '{\"free_ref_tokens\":-1}')",
            "INSERT INTO models (mid, is_active, is_listed, billing_rule_id) VALUES ('visible', 1, 1, 1), ('hidden', 1, 1, 1), ('closed', 1, 1, 1), ('other', 1, 1, 1), ('duplicate', 1, 1, 1), ('duplicate', 1, 1, 1), ('inactive_rule', 1, 1, 2), ('bad_rule', 1, 1, 3), ('missing_rule', 1, 1, NULL), ('inactive_model', 0, 1, 1)",
            "INSERT INTO users VALUES ('platform', 0), ('a', 1), ('b', 2)",
            "INSERT INTO mc_merchants (id, status) VALUES (1, 1), (2, 1)",
            "INSERT INTO mc_merchant_models (merchant_id, model_mid, is_listed) VALUES (1, 'visible', 1), (1, 'hidden', 0), (1, 'closed', 1), (1, 'duplicate', 1), (1, 'inactive_rule', 1), (1, 'bad_rule', 1), (1, 'missing_rule', 1), (1, 'inactive_model', 1), (2, 'other', 1)",
            "INSERT INTO mc_pool_models (model_mid, is_enabled) VALUES ('visible', 1), ('hidden', 1), ('closed', 0), ('duplicate', 1), ('inactive_rule', 1), ('bad_rule', 1), ('missing_rule', 1), ('inactive_model', 1), ('other', 1)",
            "INSERT INTO models (mid, is_active, is_listed, billing_rule_id) VALUES ('bad_config', 1, 1, 4), ('bad_price', 1, 1, 1), ('floor', 1, 1, 1)",
            "UPDATE models SET site_discount = 1.2, site_discount_enabled = 1 WHERE mid = 'floor'",
            "INSERT INTO mc_merchant_models (merchant_id, model_mid, is_listed) VALUES (1, 'bad_config', 1), (1, 'bad_price', 1), (1, 'floor', 1)",
            "INSERT INTO mc_pool_models (model_mid, is_enabled, max_ratio) VALUES ('bad_config', 1, 10), ('bad_price', 1, 0.5), ('floor', 1, 1.1)",
            "UPDATE mc_merchant_models SET ratio = 0.5 WHERE model_mid = 'bad_price'",
        ] {
            sqlx::query(statement).execute(&pool).await.unwrap();
        }
        assert!(merchant_model_ids(&pool, "platform").await.unwrap().is_none());
        assert_eq!(merchant_model_ids(&pool, "a").await.unwrap().unwrap(), ["visible".to_string(), "floor".to_string()].into_iter().collect());
        sqlx::query("UPDATE billing_rules SET billing_type = 'requests', billing_rule = 'per_image', extended_config = '{\"image_ref_multiplier\":-1}' WHERE id = 1").execute(&pool).await.unwrap();
        assert!(merchant_model_ids(&pool, "a").await.unwrap().unwrap().is_empty());
        sqlx::query("UPDATE billing_rules SET extended_config = '{}' WHERE id = 1").execute(&pool).await.unwrap();
        assert_eq!(merchant_model_ids(&pool, "a").await.unwrap().unwrap(), ["visible".to_string(), "floor".to_string()].into_iter().collect());
        sqlx::query("UPDATE billing_rules SET billing_type = 'duration', billing_rule = 'video_seconds_io', pricing_tiers = $1 WHERE id = 1")
            .bind(r#"[{"resolution":"720p","rate":2,"input_rate":-1}]"#).execute(&pool).await.unwrap();
        assert!(merchant_model_ids(&pool, "a").await.unwrap().unwrap().is_empty());
        sqlx::query("UPDATE billing_rules SET pricing_tiers = $1 WHERE id = 1")
            .bind(r#"[{"resolution":"720p","rate":2,"input_rate":1}]"#).execute(&pool).await.unwrap();
        assert_eq!(merchant_model_ids(&pool, "a").await.unwrap().unwrap(), ["visible".to_string(), "floor".to_string()].into_iter().collect());
        sqlx::query("UPDATE billing_rules SET duration_rate = 'NaN'::float8 WHERE id = 1").execute(&pool).await.unwrap();
        assert!(merchant_model_ids(&pool, "a").await.unwrap().unwrap().is_empty());
        assert!(merchant_model_ids(&pool, "platform").await.unwrap().is_none());
        sqlx::query("UPDATE billing_rules SET duration_rate = 0 WHERE id = 1").execute(&pool).await.unwrap();
        assert!(crate::api::plugins::manager::merchant_models_for_pool(&pool, 1, Some("b")).await.unwrap().is_empty());
        sqlx::query("UPDATE models SET site_discount = 1 WHERE mid = 'floor'").execute(&pool).await.unwrap();
        assert_eq!(merchant_model_ids(&pool, "a").await.unwrap().unwrap(), ["visible".to_string(), "floor".to_string()].into_iter().collect());
        assert_eq!(merchant_model_ids(&pool, "b").await.unwrap().unwrap(), ["other".to_string()].into_iter().collect());
        assert!(merchant_model_ids(&pool, "missing").await.is_err());
        sqlx::query("UPDATE mc_merchants SET status = 2 WHERE id = 1").execute(&pool).await.unwrap();
        assert!(merchant_model_ids(&pool, "a").await.unwrap().unwrap().is_empty());
        sqlx::query("UPDATE mc_pool_models SET is_enabled = 0 WHERE model_mid = 'other'").execute(&pool).await.unwrap();
        assert!(merchant_model_ids(&pool, "b").await.unwrap().unwrap().is_empty());
    }

    #[test]
    fn test_is_gemini_models_request_by_path_and_headers() {
        // 1. 标准 OpenAI /v1/models（nest 后路径为 /models）+ Bearer 鉴权 -> false
        let uri_openai: Uri = "/models".parse().unwrap();
        let mut headers_openai = HeaderMap::new();
        headers_openai.insert(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer sk-test123"),
        );
        assert!(!is_gemini_models_request(&uri_openai, &headers_openai));

        // 2. 火山方舟 /api/v3/models + Bearer 鉴权 -> false
        let uri_ark: Uri = "/api/v3/models".parse().unwrap();
        assert!(!is_gemini_models_request(&uri_ark, &headers_openai));

        // 3. Google Gemini 原生路径 /v1beta/models（无论使用哪种鉴权头）-> true
        let uri_gemini: Uri = "/v1beta/models".parse().unwrap();
        assert!(is_gemini_models_request(&uri_gemini, &headers_openai));

        // 4. 客户端填入带 /v1 的 Base URL 并选择 Gemini 协议（请求 /v1/models 且携带 x-goog-api-key）-> true
        let mut headers_goog = HeaderMap::new();
        headers_goog.insert("x-goog-api-key", HeaderValue::from_static("sk-test123"));
        assert!(is_gemini_models_request(&uri_openai, &headers_goog));

        // 5. URL 查询参数携带 ?key=sk-test123 -> true
        let uri_query: Uri = "/models?key=sk-test123".parse().unwrap();
        assert!(is_gemini_models_request(&uri_query, &HeaderMap::new()));
    }

    #[test]
    fn test_format_gemini_model_item() {
        // 常规 model_id 自动补齐 models/ 前缀
        let item = format_gemini_model_item(
            "gemini-2.5-flash",
            "Gemini 2.5 Flash",
            Some("Google Gemini 2.5 Flash 模型"),
        );
        assert_eq!(item["name"], "models/gemini-2.5-flash");
        assert_eq!(item["baseModelId"], "gemini-2.5-flash");
        assert_eq!(item["displayName"], "Gemini 2.5 Flash");
        assert_eq!(item["description"], "Google Gemini 2.5 Flash 模型");
        assert_eq!(
            item["supportedGenerationMethods"],
            json!(["generateContent", "streamGenerateContent"])
        );

        // 若 model_id 已带 models/ 前缀则不重复拼接，且空 displayName 自动回退为 bare_id
        let item2 = format_gemini_model_item("models/gemini-2.5-pro", "  ", None);
        assert_eq!(item2["name"], "models/gemini-2.5-pro");
        assert_eq!(item2["baseModelId"], "gemini-2.5-pro");
        assert_eq!(item2["displayName"], "gemini-2.5-pro");
        assert_eq!(item2["description"], "");
    }

    #[test]
    fn test_is_anthropic_models_request_and_format() {
        let uri_v1: Uri = "/models".parse().unwrap();
        let uri_anth: Uri = "/anthropic/v1/models".parse().unwrap();
        let mut h_anth = HeaderMap::new();
        h_anth.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
        assert!(is_anthropic_models_request(&uri_v1, &h_anth));
        assert!(is_anthropic_models_request(&uri_anth, &HeaderMap::new()));
        assert!(!is_anthropic_models_request(&uri_v1, &HeaderMap::new()));

        let entry = VisibleModelEntry {
            model_id: "claude-sonnet-4-6".to_string(),
            display_name: "Claude Sonnet 4.6".to_string(),
            description: None,
            owned_by: "Anthropic".to_string(),
            created: 1_719_441_600,
            created_rfc3339: "2024-06-26T22:40:00Z".to_string(),
        };
        let anth_item = format_openai_or_anthropic_model_item(&entry, true);
        assert_eq!(anth_item["id"], "claude-sonnet-4-6");
        assert_eq!(anth_item["type"], "model");
        assert_eq!(anth_item["display_name"], "Claude Sonnet 4.6");
        assert_eq!(anth_item["created_at"], "2024-06-26T22:40:00Z");
        assert_eq!(anth_item["object"], "model");

        let oa_item = format_openai_or_anthropic_model_item(&entry, false);
        assert_eq!(oa_item["id"], "claude-sonnet-4-6");
        assert_eq!(oa_item["object"], "model");
        assert!(oa_item.get("type").is_none());
    }
}
