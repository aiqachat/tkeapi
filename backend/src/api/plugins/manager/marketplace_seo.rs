/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型广场（Model Marketplace）SEO & GEO 渲染引擎：
//! 1. 规范双键路由 `/models/{mid}/{model_id}`（`mid` + `model_id` 组合唯一定位、历史链接 301 收敛、删除模型真实 404、等级受限模型 418 回退 SPA）；
//! 2. 服务端语义化 HTML 预渲染（动态 `<title>`、`description`、`canonical`、OpenGraph、Schema.org `SoftwareApplication` / `CollectionPage` + `BreadcrumbList` JSON-LD、`#mp-ssr-shell` 可爬取目录与规格表）；
//! 3. `/models.md`、`/models/{mid}/{model_id}.md` 与 `Accept: text/markdown` 纯净 GEO 语料直出；
//! 4. 向根路径 `/sitemap.xml`、`/robots.txt`、`/llms.txt`、`/llms-full.txt` 提供模型目录与规格索引。

use super::{
    load_plugin_configs,
    marketplace::{finalize_marketplace_cache, get_or_build_marketplace_internal_cache},
    marketplace_visibility::{mp_disabled_level_ids, mp_module_access_allowed, MarketplaceViewer},
};
use crate::{
    api::plugins::docs_api::seo::{
        accepts_markdown, build_cached_seo_response, build_ssr_theme_bootstrap_script,
        hreflang_for_code, load_frontend_shell, normalize_doc_lang, normalized_site_theme,
        permanent_redirect, render_themed_not_found_html, resolve_public_origin, SitemapEntry,
    },
    error::AppResult,
    models::{Plugin, SiteSettings},
    AppState,
};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Deserialize, Default)]
pub struct MarketplaceSeoQuery {
    pub model: Option<String>,
    pub mid: Option<String>,
    pub lang: Option<String>,
}

/// 判定 `model_marketplace` 是否对未登录访客完全公开可索引（插件启用 + 允许游客访问 + 等级不限）
pub async fn is_marketplace_publicly_indexable(state: &AppState) -> AppResult<bool> {
    let plugin: Option<Plugin> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM plugins WHERE name = 'model_marketplace' AND is_enabled = 1"),
    )
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(plugin) = plugin else {
        return Ok(false);
    };
    if plugin.allowed_levels.trim() != "all" {
        return Ok(false);
    }

    let configs = load_plugin_configs(state, "model_marketplace").await?;
    let allow_guest = configs
        .get("mp_allow_guest")
        .map(String::as_str)
        .unwrap_or("false")
        == "true";
    let allowed_admin_levels = configs
        .get("mp_allowed_admin_levels")
        .map(String::as_str)
        .unwrap_or("all");

    if !mp_module_access_allowed(
        MarketplaceViewer::guest(),
        None,
        allow_guest,
        &plugin.allowed_levels,
        allowed_admin_levels,
    ) {
        return Ok(false);
    }

    let disabled = mp_disabled_level_ids(&configs);
    if !disabled.is_empty() {
        let default_lid: Option<i64> = sqlx::query_scalar(&state.db.format_query(
            "SELECT id FROM user_levels WHERE is_default = 1 OR group_key = 'default' LIMIT 1",
        ))
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten();
        if let Some(lid) = default_lid {
            if disabled.contains(&lid) {
                return Ok(false);
            }
        }
    }

    Ok(true)
}

/// 提取模型分组或单模型的代表 `mid`（全局唯一 6 位编码，缺失时回退主键 `id`）
pub fn extract_canonical_mid(model: &Value) -> String {
    if let Some(mid) = model
        .get("mid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return mid.to_string();
    }
    if let Some(variants) = model.get("variants").and_then(Value::as_array) {
        for v in variants {
            if let Some(mid) = v
                .get("mid")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return mid.to_string();
            }
        }
    }
    model
        .get("id")
        .and_then(Value::as_i64)
        .filter(|&id| id > 0)
        .map(|id| id.to_string())
        .unwrap_or_default()
}

/// 提取模型分组或单模型的代表 API 调用 `model_id`（优先取首变体真实 `model_id`）
pub fn extract_canonical_call_model_id(model: &Value) -> String {
    if let Some(variants) = model.get("variants").and_then(Value::as_array) {
        if let Some(first) = variants.first() {
            if let Some(mid_str) = first
                .get("model_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return mid_str.to_string();
            }
        }
    }
    for key in ["model_id", "original_id", "name"] {
        if let Some(val) = model
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return val.to_string();
        }
    }
    "model".to_string()
}

/// 生成规范详情路径 `/models/{mid}/{model_id}`（保留多级 `/` 模型路径并对各段独立 URI 编码）
pub fn canonical_model_detail_path(model: &Value) -> String {
    let mid = extract_canonical_mid(model);
    let call_id = extract_canonical_call_model_id(model);
    let enc_mid = urlencoding::encode(mid.trim());
    let enc_model_segs: Vec<String> = call_id
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| urlencoding::encode(s).into_owned())
        .collect();
    if enc_mid.is_empty() {
        if enc_model_segs.is_empty() {
            "/models".to_string()
        } else {
            format!("/models/{}", enc_model_segs.join("/"))
        }
    } else if enc_model_segs.is_empty() {
        format!("/models/{enc_mid}")
    } else {
        format!("/models/{enc_mid}/{}", enc_model_segs.join("/"))
    }
}

fn decode_path_segments(raw_rest: &str) -> Vec<String> {
    raw_rest
        .trim_matches('/')
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            urlencoding::decode(s)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| s.to_string())
        })
        .collect()
}

fn value_matches_mid(v: &Value, target_lower: &str) -> bool {
    v.get("mid")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty() && s.eq_ignore_ascii_case(target_lower))
}

fn value_matches_id(v: &Value, target_lower: &str) -> bool {
    v.get("id")
        .and_then(Value::as_i64)
        .is_some_and(|id| id > 0 && id.to_string() == target_lower)
}

fn value_matches_model_key(v: &Value, target_lower: &str) -> bool {
    for field in ["model_id", "original_id", "name"] {
        if v.get(field)
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(|s| !s.is_empty() && s.eq_ignore_ascii_case(target_lower))
        {
            return true;
        }
    }
    false
}

fn group_matches_mid(group: &Value, target_lower: &str) -> bool {
    value_matches_mid(group, target_lower)
        || group
            .get("variants")
            .and_then(Value::as_array)
            .is_some_and(|vars| vars.iter().any(|v| value_matches_mid(v, target_lower)))
}

fn group_matches_id(group: &Value, target_lower: &str) -> bool {
    value_matches_id(group, target_lower)
        || group
            .get("variants")
            .and_then(Value::as_array)
            .is_some_and(|vars| vars.iter().any(|v| value_matches_id(v, target_lower)))
}

fn group_matches_model_key(group: &Value, target_lower: &str) -> bool {
    value_matches_model_key(group, target_lower)
        || group
            .get("variants")
            .and_then(Value::as_array)
            .is_some_and(|vars| vars.iter().any(|v| value_matches_model_key(v, target_lower)))
}

fn find_owning_group<'a>(grouped_models: &'a [Value], flat: &'a Value) -> &'a Value {
    let flat_id = flat.get("id").and_then(Value::as_i64).unwrap_or(0);
    let flat_mid = flat
        .get("mid")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    grouped_models
        .iter()
        .find(|g| {
            (flat_id > 0 && group_matches_id(g, &flat_id.to_string()))
                || (!flat_mid.is_empty() && group_matches_mid(g, &flat_mid))
        })
        .unwrap_or(flat)
}

/// 按 `mid + model_id` 双键组合解析目标模型分组：
/// 1. `mid` + `model_id` 同时精确命中（彻底消除同名/同调用 ID 跨分组歧义）；
/// 2. 首段 `mid` 精确命中（支持 `/models/:mid` 短链与改名后自动 301 修复）；
/// 3. 首段主键 `id` 精确命中；
/// 4. 尾段 `model_id` 或完整历史路径匹配（支持 `?model=` 旧外链及重建模型自动 301 自愈）。
pub fn resolve_group_by_route_segments<'a>(
    grouped_models: &'a [Value],
    flat_models: &'a [Value],
    segs: &[String],
) -> Option<&'a Value> {
    if segs.is_empty() {
        return None;
    }
    let first_lower = segs[0].trim().to_ascii_lowercase();
    let tail_lower = if segs.len() > 1 {
        segs[1..].join("/").trim().to_ascii_lowercase()
    } else {
        String::new()
    };
    let full_lower = segs.join("/").trim().to_ascii_lowercase();

    // Tier 1: mid + model_id 组合双键精确匹配
    if !first_lower.is_empty() && !tail_lower.is_empty() {
        if let Some(g) = grouped_models
            .iter()
            .find(|g| group_matches_mid(g, &first_lower) && group_matches_model_key(g, &tail_lower))
        {
            return Some(g);
        }
        if let Some(m) = flat_models
            .iter()
            .find(|m| value_matches_mid(m, &first_lower) && value_matches_model_key(m, &tail_lower))
        {
            return Some(find_owning_group(grouped_models, m));
        }
    }

    // Tier 2: 首段唯一 mid 精确匹配
    if !first_lower.is_empty() {
        if let Some(g) = grouped_models
            .iter()
            .find(|g| group_matches_mid(g, &first_lower))
        {
            return Some(g);
        }
        if let Some(m) = flat_models
            .iter()
            .find(|m| value_matches_mid(m, &first_lower))
        {
            return Some(find_owning_group(grouped_models, m));
        }
    }

    // Tier 3: 首段数据库主键 id 精确匹配
    if !first_lower.is_empty() && first_lower.chars().all(|c| c.is_ascii_digit()) {
        if let Some(g) = grouped_models
            .iter()
            .find(|g| group_matches_id(g, &first_lower))
        {
            return Some(g);
        }
        if let Some(m) = flat_models.iter().find(|m| value_matches_id(m, &first_lower)) {
            return Some(find_owning_group(grouped_models, m));
        }
    }

    // Tier 4: 尾段 model_id 自愈或完整旧路径匹配
    for candidate in [&tail_lower, &full_lower] {
        if candidate.is_empty() {
            continue;
        }
        if let Some(g) = grouped_models
            .iter()
            .find(|g| group_matches_model_key(g, candidate))
        {
            return Some(g);
        }
        if let Some(m) = flat_models
            .iter()
            .find(|m| value_matches_model_key(m, candidate))
        {
            return Some(find_owning_group(grouped_models, m));
        }
    }

    None
}

fn matches_any_internal_model(internal_models: &[Value], segs: &[String]) -> bool {
    if segs.is_empty() {
        return false;
    }
    let first_lower = segs[0].trim().to_ascii_lowercase();
    let tail_lower = if segs.len() > 1 {
        segs[1..].join("/").trim().to_ascii_lowercase()
    } else {
        String::new()
    };
    let full_lower = segs.join("/").trim().to_ascii_lowercase();
    internal_models.iter().any(|m| {
        (!first_lower.is_empty() && (value_matches_mid(m, &first_lower) || value_matches_id(m, &first_lower)))
            || (!tail_lower.is_empty() && value_matches_model_key(m, &tail_lower))
            || (!full_lower.is_empty() && value_matches_model_key(m, &full_lower))
    })
}

/// 历史兼容重定向：`/home/models`、`/home-pro/models` -> `/models`（保留查询参数）
pub async fn redirect_legacy_models_root(uri: axum::http::Uri) -> Response {
    let target = match uri.query() {
        Some(q) if !q.is_empty() => format!("/models?{q}"),
        _ => "/models".to_string(),
    };
    permanent_redirect(&target)
}

/// 历史兼容重定向：`/home/models/{*rest}`、`/home-pro/models/{*rest}`、`/home-pro/model/{mid}` -> `/models/...`
pub async fn redirect_legacy_models_rest(
    Path(rest): Path<String>,
    uri: axum::http::Uri,
) -> Response {
    let segs: Vec<String> = rest
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let dec = urlencoding::decode(s)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| s.to_string());
            urlencoding::encode(dec.trim()).into_owned()
        })
        .collect();
    let base = if segs.is_empty() {
        "/models".to_string()
    } else {
        format!("/models/{}", segs.join("/"))
    };
    let target = match uri.query() {
        Some(q) if !q.is_empty() => format!("{base}?{q}"),
        _ => base,
    };
    permanent_redirect(&target)
}

/// 路由入口：`GET /models`
pub async fn marketplace_entry_root(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<MarketplaceSeoQuery>,
) -> AppResult<Response> {
    serve_marketplace_request(&state, &headers, "", &query, false).await
}

/// 路由入口：`GET /models.md`
pub async fn marketplace_entry_root_md(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<MarketplaceSeoQuery>,
) -> AppResult<Response> {
    serve_marketplace_markdown(&state, &headers, "", &query, true).await
}

/// 路由入口：`GET /models/{*rest}`
pub async fn marketplace_entry_rest(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(rest): Path<String>,
    Query(query): Query<MarketplaceSeoQuery>,
) -> AppResult<Response> {
    let trimmed = rest.trim_matches('/');
    if trimmed.ends_with(".md") {
        return serve_marketplace_markdown(&state, &headers, trimmed, &query, true).await;
    }
    serve_marketplace_request(&state, &headers, &rest, &query, false).await
}

struct MarketplacePublicSnapshot {
    internal: Value,
    public_data: Value,
    site: SiteSettings,
    default_lang: &'static str,
    currency_code: String,
    currency_symbol: String,
}

async fn load_public_snapshot(state: &AppState) -> AppResult<Option<MarketplacePublicSnapshot>> {
    if !is_marketplace_publicly_indexable(state).await? {
        return Ok(None);
    }
    let configs = load_plugin_configs(state, "model_marketplace").await?;
    let internal = get_or_build_marketplace_internal_cache(state, &configs).await?;
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let public_data =
        finalize_marketplace_cache(&internal, MarketplaceViewer::guest(), site_tz.as_ref(), None);
    let site = crate::api::settings::get_setting(
        state,
        "site_settings",
        crate::api::settings::default_site_settings(),
    )
    .await?;
    let default_lang = normalize_doc_lang(&site.default_language).unwrap_or("zh");
    let currency = crate::api::settings::get_currency_settings(state).await;
    let currency_code = {
        let c = currency.default_currency.trim();
        if c.is_empty() {
            "CNY".to_string()
        } else {
            c.to_uppercase()
        }
    };
    let currency_symbol = {
        let s = currency.currency_symbol.trim();
        if s.is_empty() {
            "¥".to_string()
        } else {
            s.to_string()
        }
    };

    Ok(Some(MarketplacePublicSnapshot {
        internal,
        public_data,
        site,
        default_lang,
        currency_code,
        currency_symbol,
    }))
}

async fn serve_marketplace_request(
    state: &AppState,
    headers: &HeaderMap,
    raw_rest: &str,
    query: &MarketplaceSeoQuery,
    force_md: bool,
) -> AppResult<Response> {
    if force_md || accepts_markdown(headers) {
        return serve_marketplace_markdown(state, headers, raw_rest.trim_matches('/'), query, force_md)
            .await;
    }

    let Some(snap) = load_public_snapshot(state).await? else {
        // 插件需登录鉴权或已关闭：返回 418 由 Nginx @portal_spa 回退前端 SPA
        return Ok(StatusCode::IM_A_TEAPOT.into_response());
    };

    let has_extra_slash = raw_rest.ends_with('/') || raw_rest.contains("//");
    let trimmed = raw_rest.trim_matches('/');
    let empty_vec: Vec<Value> = Vec::new();
    let grouped_models = snap
        .public_data
        .get("grouped_models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    let flat_models = snap
        .public_data
        .get("models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    let internal_models = snap
        .internal
        .get("models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);

    let origin = resolve_public_origin(headers, state);
    let active_lang = query
        .lang
        .as_deref()
        .and_then(normalize_doc_lang)
        .unwrap_or(snap.default_lang);

    // 兼容历史 /models?model=xxx 或 ?mid=xxx 外链：命中后直接 301 收敛至 /models/{mid}/{model_id}
    if trimmed.is_empty() {
        if let Some(legacy_ref) = query
            .mid
            .as_deref()
            .or(query.model.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let segs = decode_path_segments(legacy_ref);
            if let Some(found) = resolve_group_by_route_segments(grouped_models, flat_models, &segs) {
                return Ok(permanent_redirect(&canonical_model_detail_path(found)));
            }
            if matches_any_internal_model(internal_models, &segs) {
                return Ok(StatusCode::IM_A_TEAPOT.into_response());
            }
        }
        if has_extra_slash {
            return Ok(permanent_redirect("/models"));
        }
        return render_marketplace_index_html(state, headers, &snap, &origin, active_lang).await;
    }

    let segs = decode_path_segments(trimmed);
    let Some(found_group) = resolve_group_by_route_segments(grouped_models, flat_models, &segs)
    else {
        // 若命中仅登录/VIP 等级可见的模型，返回 418 交由前端 SPA 带用户 Token 渲染，不泄露受限模型元数据
        if matches_any_internal_model(internal_models, &segs) {
            return Ok(StatusCode::IM_A_TEAPOT.into_response());
        }
        return Ok(render_marketplace_not_found_html(&snap.site, active_lang));
    };

    let canonical_path = canonical_model_detail_path(found_group);
    let encoded_req_path = {
        let enc: Vec<String> = trimmed
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let dec = urlencoding::decode(s)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| s.to_string());
                urlencoding::encode(dec.trim()).into_owned()
            })
            .collect();
        format!("/models/{}", enc.join("/"))
    };

    if has_extra_slash || encoded_req_path != canonical_path {
        return Ok(permanent_redirect(&canonical_path));
    }

    render_marketplace_detail_html(
        state,
        headers,
        &snap,
        found_group,
        &canonical_path,
        &origin,
        active_lang,
    )
    .await
}

async fn serve_marketplace_markdown(
    state: &AppState,
    headers: &HeaderMap,
    trimmed_rest: &str,
    query: &MarketplaceSeoQuery,
    has_md_ext: bool,
) -> AppResult<Response> {
    let Some(snap) = load_public_snapshot(state).await? else {
        return Ok((StatusCode::NOT_FOUND, "Model Marketplace is not publicly accessible\n")
            .into_response());
    };

    let origin = resolve_public_origin(headers, state);
    let active_lang = query
        .lang
        .as_deref()
        .and_then(normalize_doc_lang)
        .unwrap_or(snap.default_lang);
    let clean_rest = if has_md_ext {
        trimmed_rest.strip_suffix(".md").unwrap_or(trimmed_rest)
    } else {
        trimmed_rest
    }
    .trim_matches('/');

    let empty_vec: Vec<Value> = Vec::new();
    let grouped_models = snap
        .public_data
        .get("grouped_models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    let flat_models = snap
        .public_data
        .get("models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);

    if clean_rest.is_empty() {
        let body = render_marketplace_catalog_markdown(&snap, &origin, active_lang);
        let canonical_header = format!("<{}>; rel=\"canonical\"", abs_url(&origin, "/models"));
        return Ok(build_cached_seo_response(
            headers,
            "text/markdown; charset=utf-8",
            "public, max-age=60, stale-while-revalidate=300",
            !has_md_ext,
            Some(&canonical_header),
            body,
        ));
    }

    let segs = decode_path_segments(clean_rest);
    let Some(found_group) = resolve_group_by_route_segments(grouped_models, flat_models, &segs)
    else {
        return Ok((StatusCode::NOT_FOUND, "Model not found\n").into_response());
    };

    let canonical_html = canonical_model_detail_path(found_group);
    let canonical_md = format!("{canonical_html}.md");
    let encoded_req_md = {
        let enc: Vec<String> = clean_rest
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let dec = urlencoding::decode(s)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| s.to_string());
                urlencoding::encode(dec.trim()).into_owned()
            })
            .collect();
        format!("/models/{}.md", enc.join("/"))
    };
    if has_md_ext && (trimmed_rest.contains("//") || encoded_req_md != canonical_md) {
        return Ok(permanent_redirect(&canonical_md));
    }

    let body = render_model_detail_markdown(&snap, found_group, &canonical_html, &origin, active_lang);
    let canonical_header = format!("<{}>; rel=\"canonical\"", abs_url(&origin, &canonical_html));
    Ok(build_cached_seo_response(
        headers,
        "text/markdown; charset=utf-8",
        "public, max-age=60, stale-while-revalidate=300",
        !has_md_ext,
        Some(&canonical_header),
        body,
    ))
}

// ─── Sitemap & llms.txt 导出（供 docs_api::seo 统一根仲裁入口聚合） ───

/// 构建公开模型广场全量 Sitemap 条目（`/models` 首页 + 各公开模型 `/models/{mid}/{model_id}`）
pub async fn build_marketplace_sitemap_entries(state: &AppState) -> AppResult<Vec<SitemapEntry>> {
    let Some(snap) = load_public_snapshot(state).await? else {
        return Ok(Vec::new());
    };
    let empty_vec: Vec<Value> = Vec::new();
    let grouped_models = snap
        .public_data
        .get("grouped_models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    if grouped_models.is_empty() {
        return Ok(Vec::new());
    }

    let latest_date = grouped_models
        .iter()
        .filter_map(extract_lastmod_date)
        .max();

    let mut entries = Vec::with_capacity(grouped_models.len() + 1);
    entries.push(SitemapEntry {
        loc: "/models".to_string(),
        lastmod: latest_date,
        alternates: Vec::new(),
    });

    for g in grouped_models {
        entries.push(SitemapEntry {
            loc: canonical_model_detail_path(g),
            lastmod: extract_lastmod_date(g),
            alternates: Vec::new(),
        });
    }
    Ok(entries)
}

/// 生成追加到根 `/llms.txt` 或 `/llms-full.txt` 的模型广场语料章节
pub async fn render_marketplace_llms_section(
    state: &AppState,
    origin: &str,
    requested_lang: Option<&str>,
    full: bool,
) -> AppResult<Option<String>> {
    let Some(snap) = load_public_snapshot(state).await? else {
        return Ok(None);
    };
    let empty_vec: Vec<Value> = Vec::new();
    let grouped_models = snap
        .public_data
        .get("grouped_models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    if grouped_models.is_empty() {
        return Ok(None);
    }

    let active_lang = requested_lang
        .and_then(normalize_doc_lang)
        .unwrap_or(snap.default_lang);
    let mut out = String::with_capacity(if full { 16384 } else { 4096 });

    if !full {
        out.push_str("## Model Marketplace\n\n");
        out.push_str(&format!(
            "- [All Available AI Models Catalog]({}): {} models across {} providers (OpenAI / Anthropic / Gemini / Multimodal compatible)\n",
            abs_url(origin, "/models.md"),
            grouped_models.len(),
            snap.public_data
                .get("providers")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
        ));
        for g in grouped_models.iter().take(200) {
            let path = canonical_model_detail_path(g);
            let md_url = abs_url(origin, &format!("{path}.md"));
            let title = extract_display_title(g);
            let call_id = extract_canonical_call_model_id(g);
            let mid = extract_canonical_mid(g);
            let provider = extract_provider_label(g, active_lang);
            let type_label = extract_type_label(g, active_lang);
            let price_summary = summarize_group_pricing(g, &snap.currency_symbol, active_lang);
            out.push_str(&format!(
                "- [{title} (`{call_id}`, MID `{mid}`)]({md_url}): {provider} · {type_label} · {price_summary}\n"
            ));
        }
        out.push('\n');
        return Ok(Some(out));
    }

    out.push_str("---\n\n");
    out.push_str(&format!("Source: {}\n\n", abs_url(origin, "/models.md")));
    out.push_str(&render_marketplace_catalog_markdown(&snap, origin, active_lang));
    out.push('\n');
    Ok(Some(out))
}

/// 当站点未启用 `docs_api` 与门户静态站、仅公开启用 `model_marketplace` 时的独立 `/llms.txt` / `/llms-full.txt`
pub async fn render_standalone_marketplace_llms(
    state: &AppState,
    origin: &str,
    requested_lang: Option<&str>,
    full: bool,
) -> AppResult<Option<String>> {
    let Some(snap) = load_public_snapshot(state).await? else {
        return Ok(None);
    };
    let active_lang = requested_lang
        .and_then(normalize_doc_lang)
        .unwrap_or(snap.default_lang);
    let brand = site_brand(&snap.site);
    let base_url = if origin.is_empty() {
        "https://api.example.com".to_string()
    } else {
        origin.trim_end_matches('/').to_string()
    };
    let mut head = format!(
        "# {brand} AI Model Marketplace\n\n\
         > {}\n\n\
         - API Base URL: `{base_url}`\n\
         - Authentication: `Authorization: Bearer sk-your_token` (OpenAI / Unified), `x-api-key: sk-your_token` (Anthropic), `x-goog-api-key: sk-your_token` (Gemini)\n\
         - Full Models Catalog: {base_url}/models.md\n\n",
        site_summary(&snap.site, &brand)
    );
    if let Some(sec) = render_marketplace_llms_section(state, origin, Some(active_lang), full).await?
    {
        head.push_str(&sec);
    }
    Ok(Some(head))
}

// ─── HTML 与 Markdown 具体构建辅助函数 ───

async fn render_marketplace_index_html(
    state: &AppState,
    headers: &HeaderMap,
    snap: &MarketplacePublicSnapshot,
    origin: &str,
    active_lang: &str,
) -> AppResult<Response> {
    let empty_vec: Vec<Value> = Vec::new();
    let grouped_models = snap
        .public_data
        .get("grouped_models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    let providers = snap
        .public_data
        .get("providers")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    let types = snap
        .public_data
        .get("types")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);

    let brand = site_brand(&snap.site);
    let mp_label = localized_marketplace_label(active_lang);
    let page_title = format!("{mp_label} - {brand}");
    let description = build_index_meta_description(
        &brand,
        grouped_models.len(),
        providers,
        types,
        active_lang,
    );
    let abs_canonical = abs_url(origin, "/models");
    let abs_md = abs_url(origin, "/models.md");
    let json_ld = build_index_json_ld(&brand, origin, &abs_canonical, &description, grouped_models, active_lang);

    let head_tags = build_common_head_tags(
        &brand,
        &page_title,
        &description,
        &abs_canonical,
        &abs_md,
        None,
        "website",
        &json_ld,
    );

    let mut ssr_body = String::with_capacity(16384);
    ssr_body.push_str("<main class=\"mp-ssr-main\">");
    ssr_body.push_str(&format!(
        "<header class=\"mp-ssr-header\"><h1>{}</h1><p>{}</p></header>",
        esc(&page_title),
        esc(&description)
    ));
    if !types.is_empty() {
        ssr_body.push_str("<section aria-label=\"Categories\"><h2>Categories</h2><ul class=\"mp-ssr-tags\">");
        for t in types {
            let tid = t.get("id").and_then(Value::as_i64).unwrap_or(0);
            let tname = localized_field(t, "name", "name_en", active_lang);
            if !tname.is_empty() {
                ssr_body.push_str(&format!(
                    "<li><a href=\"/models?tab=models&amp;type={tid}\">{}</a></li>",
                    esc(&tname)
                ));
            }
        }
        ssr_body.push_str("</ul></section>");
    }

    ssr_body.push_str("<section aria-label=\"Models\"><h2>AI Models Directory</h2><ul class=\"mp-ssr-list\">");
    for g in grouped_models.iter().take(200) {
        let href = canonical_model_detail_path(g);
        let title = extract_display_title(g);
        let call_id = extract_canonical_call_model_id(g);
        let mid = extract_canonical_mid(g);
        let provider = extract_provider_label(g, active_lang);
        let type_label = extract_type_label(g, active_lang);
        let price_summary = summarize_group_pricing(g, &snap.currency_symbol, active_lang);
        let desc = extract_model_desc(g, active_lang);
        ssr_body.push_str(&format!(
            "<li><a href=\"{}\"><strong>{}</strong></a> <code>{}</code> <small>(MID: {} · {} · {} · {})</small>{}</li>",
            esc(&href),
            esc(&title),
            esc(&call_id),
            esc(&mid),
            esc(&provider),
            esc(&type_label),
            esc(&price_summary),
            if desc.is_empty() {
                String::new()
            } else {
                format!("<p>{}</p>", esc(&truncate_chars(&desc, 140)))
            }
        ));
    }
    ssr_body.push_str("</ul></section>");
    ssr_body.push_str(
        "<footer class=\"mp-ssr-footer\"><a href=\"/models.md\" type=\"text/markdown\">Raw Markdown Catalog (.md)</a> · <a href=\"/llms.txt\">llms.txt</a> · <a href=\"/docs\">API Docs</a></footer></main>",
    );

    let shell = load_frontend_shell(state).await;
    let full_html = inject_marketplace_shell(
        &shell,
        hreflang_for_code(active_lang),
        &page_title,
        &head_tags,
        &ssr_body,
        &snap.site.default_theme,
        snap.site.enable_theme_toggle,
    );
    let link_header = format!(
        "<{}>; rel=\"alternate\"; type=\"text/markdown\", <{}>; rel=\"service-doc\"",
        abs_md,
        abs_url(origin, "/llms.txt")
    );
    Ok(build_cached_seo_response(
        headers,
        "text/html; charset=utf-8",
        "public, max-age=60, stale-while-revalidate=300",
        true,
        Some(&link_header),
        full_html,
    ))
}

async fn render_marketplace_detail_html(
    state: &AppState,
    headers: &HeaderMap,
    snap: &MarketplacePublicSnapshot,
    group: &Value,
    canonical_path: &str,
    origin: &str,
    active_lang: &str,
) -> AppResult<Response> {
    let brand = site_brand(&snap.site);
    let mp_label = localized_marketplace_label(active_lang);
    let title = extract_display_title(group);
    let call_id = extract_canonical_call_model_id(group);
    let mid = extract_canonical_mid(group);
    let provider = extract_provider_label(group, active_lang);
    let type_label = extract_type_label(group, active_lang);
    let price_summary = summarize_group_pricing(group, &snap.currency_symbol, active_lang);
    let raw_desc = extract_model_desc(group, active_lang);

    let page_title = if title.eq_ignore_ascii_case(&call_id) {
        format!("{title} ({provider}) API Pricing & Specs - {mp_label} - {brand}")
    } else {
        format!("{title} ({call_id}) - {mp_label} - {brand}")
    };
    let description = build_detail_meta_description(
        &title,
        &call_id,
        &mid,
        &provider,
        &type_label,
        &price_summary,
        &raw_desc,
        active_lang,
    );

    let abs_canonical = abs_url(origin, canonical_path);
    let abs_md = abs_url(origin, &format!("{canonical_path}.md"));
    let og_image = group
        .get("logo")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"));

    let json_ld = build_detail_json_ld(
        &brand,
        origin,
        &abs_canonical,
        group,
        &title,
        &call_id,
        &mid,
        &provider,
        &type_label,
        &description,
        &snap.currency_code,
        active_lang,
    );

    let head_tags = build_common_head_tags(
        &brand,
        &page_title,
        &description,
        &abs_canonical,
        &abs_md,
        og_image,
        "product",
        &json_ld,
    );

    let features = extract_feature_list(group);
    let single_slice = std::slice::from_ref(group);
    let variants = group
        .get("variants")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .filter(|v| !v.is_empty())
        .unwrap_or(single_slice);

    let mut ssr_body = String::with_capacity(8192);
    ssr_body.push_str("<main class=\"mp-ssr-main\"><article>");
    ssr_body.push_str(&format!(
        "<nav aria-label=\"Breadcrumb\" class=\"mp-ssr-breadcrumb\"><a href=\"/models\">{}</a> / <span>{}</span></nav>",
        esc(mp_label),
        esc(&title)
    ));
    ssr_body.push_str(&format!("<h1>{}</h1>", esc(&title)));
    if !raw_desc.is_empty() {
        ssr_body.push_str(&format!("<p>{}</p>", esc(&raw_desc)));
    }
    ssr_body.push_str("<dl class=\"mp-ssr-specs\">");
    ssr_body.push_str(&format!(
        "<dt>MID</dt><dd><code>{}</code></dd><dt>Model ID</dt><dd><code>{}</code></dd>",
        esc(&mid),
        esc(&call_id)
    ));
    if !provider.is_empty() {
        ssr_body.push_str(&format!("<dt>Provider</dt><dd>{}</dd>", esc(&provider)));
    }
    if !type_label.is_empty() {
        ssr_body.push_str(&format!("<dt>Category</dt><dd>{}</dd>", esc(&type_label)));
    }
    if !features.is_empty() {
        ssr_body.push_str(&format!(
            "<dt>Capabilities</dt><dd>{}</dd>",
            esc(&features.join(", "))
        ));
    }
    ssr_body.push_str(&format!(
        "<dt>Pricing Summary</dt><dd>{}</dd></dl>",
        esc(&price_summary)
    ));

    ssr_body.push_str("<h2>Variants &amp; Pricing</h2><table><thead><tr><th>MID</th><th>Model ID</th><th>Provider</th><th>Pricing</th></tr></thead><tbody>");
    for v in variants {
        let v_mid = v.get("mid").and_then(Value::as_str).unwrap_or("-");
        let v_id = v.get("model_id").and_then(Value::as_str).unwrap_or("-");
        let v_prov = extract_provider_label(v, active_lang);
        let v_price = summarize_variant_pricing(v, &snap.currency_symbol, active_lang);
        ssr_body.push_str(&format!(
            "<tr><td><code>{}</code></td><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
            esc(v_mid),
            esc(v_id),
            esc(&v_prov),
            esc(&v_price)
        ));
    }
    ssr_body.push_str("</tbody></table>");
    ssr_body.push_str(&format!(
        "<footer class=\"mp-ssr-footer\"><a href=\"{}\" type=\"text/markdown\">Raw Markdown Spec (.md)</a> · <a href=\"/models\">All Models</a> · <a href=\"/llms.txt\">llms.txt</a></footer></article></main>",
        esc(&format!("{canonical_path}.md"))
    ));

    let shell = load_frontend_shell(state).await;
    let full_html = inject_marketplace_shell(
        &shell,
        hreflang_for_code(active_lang),
        &page_title,
        &head_tags,
        &ssr_body,
        &snap.site.default_theme,
        snap.site.enable_theme_toggle,
    );
    let link_header = format!(
        "<{}>; rel=\"alternate\"; type=\"text/markdown\", <{}>; rel=\"service-doc\"",
        abs_md,
        abs_url(origin, "/llms.txt")
    );
    Ok(build_cached_seo_response(
        headers,
        "text/html; charset=utf-8",
        "public, max-age=60, stale-while-revalidate=300",
        true,
        Some(&link_header),
        full_html,
    ))
}

fn render_marketplace_catalog_markdown(
    snap: &MarketplacePublicSnapshot,
    origin: &str,
    active_lang: &str,
) -> String {
    let empty_vec: Vec<Value> = Vec::new();
    let grouped_models = snap
        .public_data
        .get("grouped_models")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);
    let brand = site_brand(&snap.site);
    let base_url = if origin.is_empty() {
        "https://api.example.com".to_string()
    } else {
        origin.trim_end_matches('/').to_string()
    };

    let mut out = String::with_capacity(16384);
    out.push_str(&format!("# {brand} — AI Model Marketplace Catalog\n\n"));
    out.push_str(&format!(
        "- API Gateway Base URL: `{base_url}`\n\
         - Authentication: `Authorization: Bearer sk-your_token` (OpenAI / Unified), `x-api-key: sk-your_token` (Anthropic), `x-goog-api-key: sk-your_token` (Gemini)\n\
         - Canonical Web URL: {}\n\
         - Total Model Groups: {}\n\n",
        abs_url(origin, "/models"),
        grouped_models.len()
    ));

    let mut by_type: Vec<(String, Vec<&Value>)> = Vec::new();
    let mut type_idx_map: HashMap<String, usize> = HashMap::new();
    for g in grouped_models {
        let t = {
            let lbl = extract_type_label(g, active_lang);
            if lbl.is_empty() {
                "General".to_string()
            } else {
                lbl
            }
        };
        if let Some(&idx) = type_idx_map.get(&t) {
            by_type[idx].1.push(g);
        } else {
            type_idx_map.insert(t.clone(), by_type.len());
            by_type.push((t, vec![g]));
        }
    }

    for (type_name, list) in by_type {
        out.push_str(&format!("## {type_name}\n\n"));
        for g in list {
            let path = canonical_model_detail_path(g);
            let md_url = abs_url(origin, &format!("{path}.md"));
            let title = extract_display_title(g);
            let call_id = extract_canonical_call_model_id(g);
            let mid = extract_canonical_mid(g);
            let provider = extract_provider_label(g, active_lang);
            let pricing = summarize_group_pricing(g, &snap.currency_symbol, active_lang);
            let desc = extract_model_desc(g, active_lang);
            let desc_part = if desc.is_empty() {
                String::new()
            } else {
                format!(" — {}", truncate_chars(&desc.replace('\n', " "), 120))
            };
            out.push_str(&format!(
                "- [{title}]({md_url}) | `model`: `{call_id}` | `mid`: `{mid}` | Provider: {provider} | Pricing: {pricing}{desc_part}\n"
            ));
        }
        out.push('\n');
    }

    out
}

fn render_model_detail_markdown(
    snap: &MarketplacePublicSnapshot,
    group: &Value,
    canonical_html: &str,
    origin: &str,
    active_lang: &str,
) -> String {
    let brand = site_brand(&snap.site);
    let base_url = if origin.is_empty() {
        "https://api.example.com".to_string()
    } else {
        origin.trim_end_matches('/').to_string()
    };
    let title = extract_display_title(group);
    let call_id = extract_canonical_call_model_id(group);
    let mid = extract_canonical_mid(group);
    let provider = extract_provider_label(group, active_lang);
    let type_label = extract_type_label(group, active_lang);
    let features = extract_feature_list(group);
    let desc = extract_model_desc(group, active_lang);
    let single_slice = std::slice::from_ref(group);
    let variants = group
        .get("variants")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .filter(|v| !v.is_empty())
        .unwrap_or(single_slice);

    let mut out = String::with_capacity(4096);
    out.push_str(&format!("# {title} (`{call_id}`)\n\n"));
    out.push_str(&format!(
        "> {brand} Model Specification & API Integration Card\n\n\
         - **MID**: `{mid}`\n\
         - **Primary API `model` ID**: `{call_id}`\n\
         - **Provider**: {}\n\
         - **Category**: {}\n",
        if provider.is_empty() { "-" } else { &provider },
        if type_label.is_empty() { "-" } else { &type_label },
    ));
    if !features.is_empty() {
        out.push_str(&format!("- **Capabilities**: {}\n", features.join(", ")));
    }
    out.push_str(&format!(
        "- **Gateway Base URL**: `{base_url}`\n\
         - **Auth Header**: `Authorization: Bearer sk-your_token`\n\
         - **Canonical Page**: {}\n\n",
        abs_url(origin, canonical_html)
    ));

    if !desc.is_empty() {
        out.push_str("## Overview\n\n");
        out.push_str(desc.trim());
        out.push_str("\n\n");
    }

    out.push_str("## Variants & Pricing\n\n");
    out.push_str("| MID | API `model` ID | Provider | Billing & Rate |\n");
    out.push_str("| --- | --- | --- | --- |\n");
    for v in variants {
        let v_mid = v.get("mid").and_then(Value::as_str).unwrap_or("-");
        let v_id = v.get("model_id").and_then(Value::as_str).unwrap_or("-");
        let v_prov = extract_provider_label(v, active_lang);
        let v_price = summarize_variant_pricing(v, &snap.currency_symbol, active_lang);
        out.push_str(&format!(
            "| `{v_mid}` | `{v_id}` | {} | {} |\n",
            if v_prov.is_empty() { "-" } else { &v_prov },
            v_price.replace('|', "\\|")
        ));
    }
    out.push('\n');
    out
}

#[allow(clippy::too_many_arguments)]
fn build_common_head_tags(
    brand: &str,
    page_title: &str,
    description: &str,
    abs_canonical: &str,
    abs_md: &str,
    og_image: Option<&str>,
    og_type: &str,
    json_ld: &Value,
) -> String {
    let mut head = String::with_capacity(2048);
    head.push_str(&format!(
        "<meta name=\"description\" content=\"{}\">\n\
         <meta name=\"robots\" content=\"index, follow\">\n\
         <link rel=\"canonical\" href=\"{}\">\n\
         <link rel=\"alternate\" type=\"text/markdown\" href=\"{}\" title=\"Markdown\">\n\
         <meta property=\"og:type\" content=\"{}\">\n\
         <meta property=\"og:site_name\" content=\"{}\">\n\
         <meta property=\"og:title\" content=\"{}\">\n\
         <meta property=\"og:description\" content=\"{}\">\n\
         <meta property=\"og:url\" content=\"{}\">\n\
         <meta name=\"twitter:card\" content=\"summary\">\n\
         <meta name=\"twitter:title\" content=\"{}\">\n\
         <meta name=\"twitter:description\" content=\"{}\">\n",
        esc(description),
        esc(abs_canonical),
        esc(abs_md),
        esc(og_type),
        esc(brand),
        esc(page_title),
        esc(description),
        esc(abs_canonical),
        esc(page_title),
        esc(description),
    ));
    if let Some(img) = og_image {
        head.push_str(&format!(
            "<meta property=\"og:image\" content=\"{}\">\n<meta name=\"twitter:image\" content=\"{}\">\n",
            esc(img),
            esc(img)
        ));
    }
    head.push_str(&format!(
        "<script id=\"mp-json-ld\" type=\"application/ld+json\">{}</script>",
        escape_script_json(&json_ld.to_string())
    ));
    head
}

fn build_index_json_ld(
    brand: &str,
    origin: &str,
    abs_canonical: &str,
    description: &str,
    grouped_models: &[Value],
    active_lang: &str,
) -> Value {
    let item_elements: Vec<Value> = grouped_models
        .iter()
        .take(100)
        .enumerate()
        .map(|(idx, g)| {
            let item_url = abs_url(origin, &canonical_model_detail_path(g));
            json!({
                "@type": "ListItem",
                "position": (idx as i64) + 1,
                "name": extract_display_title(g),
                "url": item_url,
            })
        })
        .collect();

    json!({
        "@context": "https://schema.org",
        "@graph": [
            {
                "@type": "CollectionPage",
                "name": format!("{} - {brand}", localized_marketplace_label(active_lang)),
                "description": description,
                "url": abs_canonical,
                "inLanguage": hreflang_for_code(active_lang),
                "isPartOf": {
                    "@type": "WebSite",
                    "name": brand,
                    "url": if origin.is_empty() { "/models" } else { origin },
                },
                "mainEntity": {
                    "@type": "ItemList",
                    "numberOfItems": grouped_models.len() as i64,
                    "itemListElement": item_elements,
                }
            },
            {
                "@type": "BreadcrumbList",
                "itemListElement": [
                    {
                        "@type": "ListItem",
                        "position": 1_i64,
                        "name": brand,
                        "item": if origin.is_empty() { "/" } else { origin },
                    },
                    {
                        "@type": "ListItem",
                        "position": 2_i64,
                        "name": localized_marketplace_label(active_lang),
                        "item": abs_canonical,
                    }
                ]
            }
        ]
    })
}

#[allow(clippy::too_many_arguments)]
fn build_detail_json_ld(
    brand: &str,
    origin: &str,
    abs_canonical: &str,
    group: &Value,
    title: &str,
    call_id: &str,
    mid: &str,
    provider: &str,
    type_label: &str,
    description: &str,
    currency_code: &str,
    active_lang: &str,
) -> Value {
    let mp_home = abs_url(origin, "/models");
    let mut app_obj = json!({
        "@type": "SoftwareApplication",
        "name": title,
        "identifier": call_id,
        "sku": mid,
        "description": description,
        "url": abs_canonical,
        "inLanguage": hreflang_for_code(active_lang),
        "applicationCategory": if type_label.is_empty() { "AIApplication" } else { type_label },
        "operatingSystem": "Web, REST API",
        "provider": {
            "@type": "Organization",
            "name": brand,
        }
    });
    if !provider.is_empty() {
        app_obj["brand"] = json!({
            "@type": "Organization",
            "name": provider,
        });
    }
    let features = extract_feature_list(group);
    if !features.is_empty() {
        app_obj["featureList"] = json!(features.join(", "));
    }
    if let Some(starting_price) = extract_starting_numeric_price(group) {
        app_obj["offers"] = json!({
            "@type": "Offer",
            "price": format_clean_float(starting_price),
            "priceCurrency": currency_code,
            "availability": "https://schema.org/InStock",
            "url": abs_canonical,
        });
    }

    let mut breadcrumbs = vec![json!({
        "@type": "ListItem",
        "position": 1_i64,
        "name": localized_marketplace_label(active_lang),
        "item": mp_home,
    })];
    let mut next_pos: i64 = 2;
    if !type_label.is_empty() {
        let tid = group.get("type_id").and_then(Value::as_i64).unwrap_or(0);
        let cat_url = if tid > 0 {
            abs_url(origin, &format!("/models?tab=models&type={tid}"))
        } else {
            mp_home
        };
        breadcrumbs.push(json!({
            "@type": "ListItem",
            "position": next_pos,
            "name": type_label,
            "item": cat_url,
        }));
        next_pos += 1;
    }
    breadcrumbs.push(json!({
        "@type": "ListItem",
        "position": next_pos,
        "name": format!("{title} ({call_id})"),
        "item": abs_canonical,
    }));

    json!({
        "@context": "https://schema.org",
        "@graph": [
            app_obj,
            {
                "@type": "BreadcrumbList",
                "itemListElement": breadcrumbs,
            }
        ]
    })
}

fn inject_marketplace_shell(
    shell: &str,
    html_lang: &str,
    title: &str,
    extra_head: &str,
    ssr_body: &str,
    default_theme: &str,
    enable_theme_toggle: bool,
) -> String {
    let mut out = if shell.contains("<html lang=\"\">") {
        shell.replacen("<html lang=\"\">", &format!("<html lang=\"{}\">", esc(html_lang)), 1)
    } else {
        shell.to_string()
    };

    let is_light_default = normalized_site_theme(default_theme) == "light";
    let (
        nojs_bg,
        nojs_fg,
        nojs_link,
        nojs_code_bg,
        nojs_code_fg,
        nojs_border,
        nojs_muted,
        nojs_card_bg,
    ) = if is_light_default {
        ("#f0f4f9", "#1f2937", "#2563eb", "#e5e7eb", "#111827", "#d4d4d8", "#4b5563", "#ffffff")
    } else {
        ("#09090b", "#f4f4f5", "#60a5fa", "#18181b", "#e4e4e7", "#27272a", "#a1a1aa", "#141417")
    };

    // 启用 JS 的浏览器在首屏绘制前同步标记 html.mp-js 并按站点默认主题 + 本地用户偏好写入 data-theme：
    // 1. 立即隐藏 #mp-ssr-shell（0 帧闪现纯 HTML 爬虫目录）；
    // 2. 同步匹配亮色(#f0f4f9) / 暗色(#000000) 首屏底色，杜绝亮色闪黑底或暗色闪白底；
    // 3. 未执行 JS 的爬虫/AI 抓取器仍可完整读取并展示语义化目录与规格表。
    let theme_script = build_ssr_theme_bootstrap_script(
        "mp-ssr-js",
        Some("mp-js"),
        default_theme,
        enable_theme_toggle,
    );
    let ssr_style = format!(
        "{theme_script}\n\
        <style id=\"mp-ssr-style\">\
        html.mp-js #mp-ssr-shell{{display:none!important}}\
        html.mp-js[data-theme=\"dark\"],html.mp-js[data-theme=\"dark\"] body{{background:#000000;color:#f4f4f5}}\
        html.mp-js[data-theme=\"light\"],html.mp-js[data-theme=\"light\"] body{{background:#f0f4f9;color:#1f2937}}\
        html:not(.mp-js) #mp-ssr-shell{{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;background:{nojs_bg};color:{nojs_fg};min-height:100vh;line-height:1.65}}\
        html:not(.mp-js) #mp-ssr-shell ~ #root{{display:none}}\
        html:not(.mp-js) #mp-ssr-shell h1,html:not(.mp-js) #mp-ssr-shell h2{{color:{nojs_fg}}}\
        #mp-ssr-shell .mp-ssr-main{{max-width:980px;margin:0 auto;padding:36px 24px 72px}}\
        #mp-ssr-shell a{{color:{nojs_link};text-decoration:none}}\
        #mp-ssr-shell a:hover{{text-decoration:underline}}\
        #mp-ssr-shell code{{font-family:ui-monospace,SFMono-Regular,Menlo,Monaco,Consolas,monospace;background:{nojs_code_bg};color:{nojs_code_fg};padding:1px 6px;border-radius:4px;font-size:12.5px}}\
        #mp-ssr-shell .mp-ssr-tags{{display:flex;flex-wrap:wrap;gap:8px;list-style:none;padding:0}}\
        #mp-ssr-shell .mp-ssr-tags li a{{display:inline-block;padding:3px 10px;border:1px solid {nojs_border};border-radius:6px;color:{nojs_fg};font-size:12.5px}}\
        #mp-ssr-shell .mp-ssr-list{{padding-left:18px}}\
        #mp-ssr-shell .mp-ssr-list li{{margin-bottom:10px}}\
        #mp-ssr-shell .mp-ssr-list p{{margin:3px 0 0;color:{nojs_muted};font-size:13px}}\
        #mp-ssr-shell .mp-ssr-specs{{display:grid;grid-template-columns:130px 1fr;gap:6px 14px;background:{nojs_card_bg};border:1px solid {nojs_border};border-radius:8px;padding:14px 18px;margin:16px 0}}\
        #mp-ssr-shell .mp-ssr-specs dt{{color:{nojs_muted};font-size:13px}}\
        #mp-ssr-shell .mp-ssr-specs dd{{margin:0;font-size:13.5px}}\
        #mp-ssr-shell table{{width:100%;border-collapse:collapse;margin:14px 0;font-size:13px}}\
        #mp-ssr-shell th,#mp-ssr-shell td{{border:1px solid {nojs_border};padding:8px 12px;text-align:left}}\
        #mp-ssr-shell .mp-ssr-footer{{margin-top:32px;padding-top:16px;border-top:1px solid {nojs_border};font-size:12.5px;color:{nojs_muted}}}\
        </style>"
    );

    let head_replacement = format!("<title>{}</title>\n{}\n{}", esc(title), extra_head, ssr_style);
    if out.contains("<title></title>") {
        out = out.replacen("<title></title>", &head_replacement, 1);
    } else if let Some(head_close) = out.find("</head>") {
        out.insert_str(head_close, &format!("{head_replacement}\n"));
    }

    let body_injection = format!("<div id=\"mp-ssr-shell\">{ssr_body}</div>\n<div id=\"root\"></div>");
    if out.contains("<div id=\"root\"></div>") {
        out = out.replacen("<div id=\"root\"></div>", &body_injection, 1);
    }
    out
}

fn render_marketplace_not_found_html(site: &SiteSettings, active_lang: &str) -> Response {
    let brand = site_brand(site);
    render_themed_not_found_html(
        site,
        active_lang,
        "mp-ssr-js",
        &format!("404 · Model Not Found - {}", esc(&brand)),
        "404 · Model Not Found",
        "/models",
        &format!("← {}", esc(localized_marketplace_label(active_lang))),
    )
}

fn extract_display_title(model: &Value) -> String {
    for key in ["original_id", "name", "model_id"] {
        if let Some(s) = model
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return s.to_string();
        }
    }
    "AI Model".to_string()
}

fn localized_field(obj: &Value, zh_key: &str, en_key: &str, active_lang: &str) -> String {
    let zh = obj
        .get(zh_key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let en = obj
        .get(en_key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if !active_lang.starts_with("zh") && !en.is_empty() {
        en.to_string()
    } else if !zh.is_empty() {
        zh.to_string()
    } else {
        en.to_string()
    }
}

fn extract_provider_label(model: &Value, active_lang: &str) -> String {
    localized_field(model, "provider_name", "provider_name_en", active_lang)
}

fn extract_type_label(model: &Value, active_lang: &str) -> String {
    localized_field(model, "type_name", "type_name_en", active_lang)
}

fn extract_model_desc(model: &Value, active_lang: &str) -> String {
    let mp_desc = localized_field(model, "description", "description_en", active_lang);
    if !mp_desc.is_empty() {
        return mp_desc;
    }
    if let Some(m_desc) = model
        .get("model_description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return m_desc.to_string();
    }
    if let Some(variants) = model.get("variants").and_then(Value::as_array) {
        for v in variants {
            let v_desc = localized_field(v, "description", "description_en", active_lang);
            if !v_desc.is_empty() {
                return v_desc;
            }
            if let Some(vm_desc) = v
                .get("model_description")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return vm_desc.to_string();
            }
        }
    }
    String::new()
}

fn extract_feature_list(group: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let single = std::slice::from_ref(group);
    let variants = group
        .get("variants")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .filter(|v| !v.is_empty())
        .unwrap_or(single);
    for v in variants {
        let Some(raw) = v.get("feature_attributes") else {
            continue;
        };
        let mut items: Vec<String> = Vec::new();
        if let Some(arr) = raw.as_array() {
            for x in arr {
                if let Some(s) = x.as_str() {
                    items.push(s.trim().to_string());
                }
            }
        } else if let Some(s) = raw.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            if let Ok(parsed) = serde_json::from_str::<Vec<String>>(s) {
                items.extend(parsed.into_iter().map(|x| x.trim().to_string()));
            } else {
                items.extend(s.split(',').map(|x| x.trim().to_string()));
            }
        }
        for item in items {
            if !item.is_empty() && !out.contains(&item) {
                out.push(item);
            }
        }
    }
    out
}

fn effective_variant_discount(variant: &Value) -> f64 {
    let en = variant
        .get("global_discount_enabled")
        .and_then(|x| x.as_i64().or_else(|| x.as_bool().map(|b| if b { 1 } else { 0 })))
        .unwrap_or(0);
    if en == 1 {
        variant
            .get("global_discount")
            .and_then(Value::as_f64)
            .filter(|&d| d.is_finite() && d >= 0.0)
            .unwrap_or(1.0)
    } else {
        1.0
    }
}

fn extract_starting_numeric_price(group: &Value) -> Option<f64> {
    let single = std::slice::from_ref(group);
    let variants = group
        .get("variants")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .filter(|v| !v.is_empty())
        .unwrap_or(single);

    let mut best: Option<f64> = None;
    for v in variants {
        if v.get("billing_invalid").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(b) = v.get("billing").filter(|b| b.is_object()) else {
            continue;
        };
        let disc = effective_variant_discount(v);
        if matches!(
            b.get("billing_rule").and_then(Value::as_str),
            Some("volc_image_enhance" | "volc_audio_gen")
        ) {
            if let Some((min_v, _)) = price_table_min_max(b) {
                let eff = min_v * disc;
                best = Some(best.map_or(eff, |cur| cur.min(eff)));
                continue;
            }
        }
        for key in ["prompt_rate", "fixed_rate", "duration_rate", "completion_rate"] {
            if let Some(raw) = b.get(key).and_then(Value::as_f64).filter(|&r| r > 0.0) {
                let eff = raw * disc;
                best = Some(match best {
                    Some(cur) => cur.min(eff),
                    None => eff,
                });
                break;
            }
        }
    }
    best
}

fn price_table_min_max(b: &Value) -> Option<(f64, f64)> {
    let parsed;
    let ext = match b.get("extended_config") {
        Some(Value::String(s)) => {
            parsed = serde_json::from_str::<Value>(s).ok()?;
            &parsed
        }
        Some(v) if v.is_object() => v,
        _ => return None,
    };
    let disabled = ext.get("price_table_disabled").and_then(Value::as_array);
    let (mut min_v, mut max_v) = (f64::INFINITY, 0.0_f64);
    for (k, v) in ext.get("price_table").and_then(Value::as_object)? {
        if disabled.is_some_and(|a| a.iter().any(|d| d.as_str() == Some(k.as_str()))) {
            continue;
        }
        if let Some(p) = v.as_f64().filter(|&p| p > 0.0) {
            min_v = min_v.min(p);
            max_v = max_v.max(p);
        }
    }
    (max_v > 0.0).then_some((min_v, max_v))
}

fn summarize_variant_pricing(variant: &Value, sym: &str, active_lang: &str) -> String {
    if variant.get("billing_invalid").and_then(Value::as_bool) == Some(true) {
        return if active_lang.starts_with("zh") {
            "暂不可用".to_string()
        } else {
            "Unavailable".to_string()
        };
    }
    let Some(b) = variant.get("billing").filter(|b| b.is_object()) else {
        return "-".to_string();
    };
    let disc = effective_variant_discount(variant);
    if disc <= 0.0 {
        return if active_lang.starts_with("zh") {
            "限时免费".to_string()
        } else {
            "Free".to_string()
        };
    }
    // 仅真实打折（disc < 1.0）才附带折扣角标；加价倍率（disc > 1.0）已直接折算进单价，避免出现 "(-3% off)" / "(10.3折)"
    let disc_note = if disc < 1.0 - 1e-6 {
        if active_lang.starts_with("zh") {
            format!(" ({}折)", format_clean_float(disc * 10.0))
        } else {
            format!(" ({}% off)", ((1.0 - disc) * 100.0).round() as i64)
        }
    } else {
        String::new()
    };

    let btype = b.get("billing_type").and_then(Value::as_str).unwrap_or("");
    let brule = b.get("billing_rule").and_then(Value::as_str).unwrap_or("");
    let ext_str = match b.get("extended_config") {
        Some(Value::String(s)) => s.clone(),
        Some(v) if v.is_object() => v.to_string(),
        _ => String::new(),
    };
    let is_per_minute = brule == "volc_audio_gen"
        || (matches!(brule, "" | "standard" | "video_quality")
            && crate::relay::pricing::is_duration_per_minute(&ext_str));
    let is_per_1k = brule == "volc_image_enhance"
        || (matches!(brule, "" | "standard" | "fixed")
            && crate::relay::pricing::is_request_per_1k(&ext_str));
    let p_rate = b.get("prompt_rate").and_then(Value::as_f64).unwrap_or(0.0) * disc;
    let c_rate = b.get("completion_rate").and_then(Value::as_f64).unwrap_or(0.0) * disc;
    let f_rate = b.get("fixed_rate").and_then(Value::as_f64).unwrap_or(0.0) * disc;
    let d_rate = b.get("duration_rate").and_then(Value::as_f64).unwrap_or(0.0) * disc;

    let req_unit = |zh: bool| {
        if brule == "characters" {
            if zh { "/万字符" } else { "/10K chars" }
        } else if is_per_1k {
            if zh { "/千次" } else { "/1k" }
        } else if zh {
            "/次"
        } else {
            "/req"
        }
    };

    let fmt_table = |unit: &str| {
        let (lo, hi) = price_table_min_max(b)?;
        let (lo, hi) = (lo * disc, hi * disc);
        Some(if (hi - lo).abs() > 1e-9 {
            format!("{sym}{}~{sym}{}{unit}{disc_note}", format_clean_float(lo), format_clean_float(hi))
        } else {
            format!("{sym}{}{unit}{disc_note}", format_clean_float(lo))
        })
    };

    if matches!(btype, "per_request" | "requests") {
        let unit = req_unit(active_lang.starts_with("zh"));
        if brule == "volc_image_enhance" {
            if let Some(summary) = fmt_table(unit) {
                return summary;
            }
        }
        if f_rate > 0.0 {
            return format!("{sym}{}{unit}{disc_note}", format_clean_float(f_rate));
        }
    }
    if (btype == "duration" || d_rate > 0.0) && p_rate <= 0.0 && f_rate <= 0.0 {
        let unit = if is_per_minute {
            if active_lang.starts_with("zh") { "/分钟" } else { "/min" }
        } else if active_lang.starts_with("zh") {
            "/秒"
        } else {
            "/s"
        };
        if brule == "volc_audio_gen" {
            if let Some(summary) = fmt_table(unit) {
                return summary;
            }
        }
        return format!("{sym}{}{unit}{disc_note}", format_clean_float(d_rate));
    }
    if p_rate > 0.0 || c_rate > 0.0 {
        return if active_lang.starts_with("zh") {
            format!(
                "输入 {sym}{}/1M · 输出 {sym}{}/1M{disc_note}",
                format_clean_float(p_rate),
                format_clean_float(c_rate)
            )
        } else {
            format!(
                "In {sym}{}/1M · Out {sym}{}/1M{disc_note}",
                format_clean_float(p_rate),
                format_clean_float(c_rate)
            )
        };
    }
    if f_rate > 0.0 {
        let unit = req_unit(active_lang.starts_with("zh"));
        return format!("{sym}{}{unit}{disc_note}", format_clean_float(f_rate));
    }
    if active_lang.starts_with("zh") {
        format!("阶梯/多模态计费{disc_note}")
    } else {
        format!("Tiered pricing{disc_note}")
    }
}

fn summarize_group_pricing(group: &Value, sym: &str, active_lang: &str) -> String {
    if let Some(variants) = group.get("variants").and_then(Value::as_array) {
        if let Some(first) = variants.first() {
            return summarize_variant_pricing(first, sym, active_lang);
        }
    }
    summarize_variant_pricing(group, sym, active_lang)
}

fn build_index_meta_description(
    brand: &str,
    model_count: usize,
    providers: &[Value],
    types: &[Value],
    active_lang: &str,
) -> String {
    let prov_names: Vec<String> = providers
        .iter()
        .take(5)
        .map(|p| localized_field(p, "name", "name_en", active_lang))
        .filter(|s| !s.is_empty())
        .collect();
    let type_names: Vec<String> = types
        .iter()
        .take(5)
        .map(|t| localized_field(t, "name", "name_en", active_lang))
        .filter(|s| !s.is_empty())
        .collect();
    let raw = if active_lang.starts_with("zh") {
        format!(
            "{brand} 模型广场汇聚 {model_count} 款 AI 大模型，涵盖 {} 等主流厂商与 {} 多模态能力，提供统一 OpenAI/Anthropic/Gemini 兼容 API 调用标识、实时折扣报价与透明计费明细。",
            if prov_names.is_empty() { "全球顶尖".to_string() } else { prov_names.join("、") },
            if type_names.is_empty() { "文本、图像、视频、语音".to_string() } else { type_names.join("、") },
        )
    } else {
        format!(
            "Explore {model_count} AI models on {brand} Model Marketplace across {} ({}), with unified OpenAI/Anthropic/Gemini compatible API model IDs, live discounts, and transparent pricing.",
            if prov_names.is_empty() { "leading providers".to_string() } else { prov_names.join(", ") },
            if type_names.is_empty() { "Chat, Image, Video, Audio".to_string() } else { type_names.join(", ") },
        )
    };
    truncate_chars(&raw, 160)
}

#[allow(clippy::too_many_arguments)]
fn build_detail_meta_description(
    title: &str,
    call_id: &str,
    mid: &str,
    provider: &str,
    type_label: &str,
    price_summary: &str,
    raw_desc: &str,
    active_lang: &str,
) -> String {
    let prefix = if active_lang.starts_with("zh") {
        format!(
            "{title}（API 模型 ID: {call_id}, MID: {mid}）{}{}{}，计费：{price_summary}。",
            if provider.is_empty() { "" } else { " · " },
            provider,
            if type_label.is_empty() { String::new() } else { format!(" · {type_label}") },
        )
    } else {
        format!(
            "{title} (API model: {call_id}, MID: {mid}){}{}{} — Pricing: {price_summary}.",
            if provider.is_empty() { "" } else { " by " },
            provider,
            if type_label.is_empty() { String::new() } else { format!(" ({type_label})") },
        )
    };
    let combined = if raw_desc.is_empty() {
        prefix
    } else {
        format!("{prefix} {}", raw_desc.replace('\n', " "))
    };
    truncate_chars(&combined, 160)
}

fn extract_lastmod_date(model: &Value) -> Option<String> {
    let raw = model.get("created_at").and_then(Value::as_str)?.trim();
    if raw.len() >= 10 && raw.as_bytes()[4] == b'-' && raw.as_bytes()[7] == b'-' {
        Some(raw[..10].to_string())
    } else {
        None
    }
}

fn format_clean_float(val: f64) -> String {
    if !val.is_finite() {
        return "0".to_string();
    }
    let s = format!("{val:.4}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn site_brand(site: &SiteSettings) -> String {
    let name = site.name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    let title = site.title.trim();
    if !title.is_empty() {
        return title.to_string();
    }
    "Tkeapi".to_string()
}

fn site_summary(site: &SiteSettings, brand: &str) -> String {
    for c in [&site.description, &site.intro] {
        let t = c.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    format!("{brand} Unified LLM, Image, Video & Multimodal API Marketplace.")
}

fn localized_marketplace_label(lang: &str) -> &'static str {
    match lang {
        "zh" => "模型广场",
        "zh-TW" => "模型廣場",
        "ja" => "モデルマーケット",
        "ko" => "모델 마켓플레이스",
        _ => "Model Marketplace",
    }
}

fn abs_url(origin: &str, path: &str) -> String {
    let base = origin.trim_end_matches('/');
    if base.is_empty() || path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!("{base}{path}")
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let taken: String = text.chars().take(max_chars).collect();
    format!("{}…", taken.trim_end())
}

fn escape_script_json(raw_json: &str) -> String {
    raw_json.replace("</", "<\\/").replace("<!--", "<\\!--")
}

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_path_and_dual_key_resolution_handle_collisions_and_slashes() {
        let group_t2v = json!({
            "id": 101_i64,
            "mid": "301001",
            "name": "Seedance 2.0",
            "original_id": "Seedance 2.0",
            "model_id": "Seedance 2.0",
            "type_id": 1_i64,
            "type_name": "文生视频",
            "variants": [
                {
                    "id": 101_i64,
                    "mid": "301001",
                    "model_id": "seedance-2.0/fast/text-to-video",
                    "original_id": "Seedance 2.0"
                }
            ]
        });
        let group_i2v = json!({
            "id": 102_i64,
            "mid": "301002",
            "name": "Seedance 2.0",
            "original_id": "Seedance 2.0",
            "model_id": "Seedance 2.0",
            "type_id": 2_i64,
            "type_name": "图生视频",
            "variants": [
                {
                    "id": 102_i64,
                    "mid": "301002",
                    "model_id": "seedance-2.0/fast/text-to-video",
                    "original_id": "Seedance 2.0"
                }
            ]
        });

        // 1. 规范路径包含 mid + 多级 model_id（不转义路径分隔斜杠）
        assert_eq!(
            canonical_model_detail_path(&group_t2v),
            "/models/301001/seedance-2.0/fast/text-to-video"
        );
        assert_eq!(
            canonical_model_detail_path(&group_i2v),
            "/models/301002/seedance-2.0/fast/text-to-video"
        );

        let groups = vec![group_t2v, group_i2v];

        // 2. 即使两个分组同名且同 model_id，通过 mid + model_id 双键精确命中第二个分组，绝不串台
        let segs_i2v = decode_path_segments("301002/seedance-2.0/fast/text-to-video");
        let resolved_i2v = resolve_group_by_route_segments(&groups, &[], &segs_i2v).unwrap();
        assert_eq!(resolved_i2v["mid"], "301002");
        assert_eq!(resolved_i2v["type_name"], "图生视频");

        // 3. 仅访问短链 /models/301002 或旧 slug 时，仍由唯一 mid 命中并可重定向至规范路径
        let segs_short = decode_path_segments("301002/old-renamed-id");
        let resolved_short = resolve_group_by_route_segments(&groups, &[], &segs_short).unwrap();
        assert_eq!(resolved_short["mid"], "301002");

        // 4. 模型重建导致旧 mid 失效但尾段 model_id 仍在时，自动通过尾段 model_id 自愈兜底
        let segs_stale_mid = decode_path_segments("309999/seedance-2.0/fast/text-to-video");
        let resolved_healed =
            resolve_group_by_route_segments(&groups, &[], &segs_stale_mid).unwrap();
        assert_eq!(resolved_healed["mid"], "301001");
    }

    #[test]
    fn ssr_shell_hides_immediately_for_js_browsers_and_omits_negative_discount_label() {
        let base_shell = "<!doctype html><html lang=\"\"><head><title></title></head><body><div id=\"root\"></div></body></html>";
        let html_dark = inject_marketplace_shell(
            base_shell,
            "en",
            "Model Marketplace",
            "",
            "<main>catalog</main>",
            "dark",
            true,
        );
        assert!(html_dark.contains("d.classList.add('mp-js')"));
        assert!(html_dark.contains("var t='dark';if(true)"));
        assert!(html_dark.contains("html.mp-js #mp-ssr-shell{display:none!important}"));
        assert!(html_dark.contains("html.mp-js[data-theme=\"dark\"]"));
        assert!(html_dark.contains("html.mp-js[data-theme=\"light\"]"));
        assert!(html_dark.contains("html:not(.mp-js) #mp-ssr-shell ~ #root{display:none}"));

        let html_light = inject_marketplace_shell(
            base_shell,
            "zh-CN",
            "模型广场",
            "",
            "<main>catalog</main>",
            "light",
            false,
        );
        assert!(html_light.contains("var t='light';if(false)"));
        assert!(html_light.contains("background:#f0f4f9;color:#1f2937"));

        // 折扣 < 1.0 正常显示折扣角标，加价倍率 > 1.0 仅折算价格、绝不输出 "(-3% off)" 或 "(10.3折)"
        let discounted = json!({
            "global_discount_enabled": 1,
            "global_discount": 0.68,
            "billing": { "billing_type": "token", "prompt_rate": 10.0, "completion_rate": 20.0 }
        });
        assert!(summarize_variant_pricing(&discounted, "$", "en").contains("(32% off)"));
        assert!(summarize_variant_pricing(&discounted, "¥", "zh").contains("(6.8折)"));

        let marked_up = json!({
            "global_discount_enabled": 1,
            "global_discount": 1.03,
            "billing": { "billing_type": "token", "prompt_rate": 0.008, "completion_rate": 0.0 }
        });
        let en_markup = summarize_variant_pricing(&marked_up, "$", "en");
        let zh_markup = summarize_variant_pricing(&marked_up, "¥", "zh");
        assert!(!en_markup.contains("off"));
        assert!(!zh_markup.contains("折"));

        // 火山音频生成 1.5 按分钟展示启用区间，字符计费按万字符展示（中/英）
        let volc_audio = json!({
            "billing": {
                "billing_type": "duration",
                "billing_rule": "volc_audio_gen",
                "duration_rate": 6.0,
                "extended_config": r#"{"duration_unit":"minute","price_table":{"text":1.0,"ref_video":6.0,"dubbing":4.0,"separate":0.35}}"#
            }
        });
        assert_eq!(summarize_variant_pricing(&volc_audio, "$", "zh"), "$0.35~$6/分钟");
        assert_eq!(summarize_variant_pricing(&volc_audio, "$", "en"), "$0.35~$6/min");

        let tts_chars = json!({
            "billing": { "billing_type": "requests", "billing_rule": "characters", "fixed_rate": 2.8 }
        });
        assert_eq!(summarize_variant_pricing(&tts_chars, "¥", "zh"), "¥2.8/万字符");
        assert_eq!(summarize_variant_pricing(&tts_chars, "$", "en"), "$2.8/10K chars");

        // 火山图像画质增强按千次展示启用区间（禁用 max 时回落到 standard~professional）
        let volc_img = json!({
            "billing": {
                "billing_type": "requests",
                "billing_rule": "volc_image_enhance",
                "fixed_rate": 240.0,
                "extended_config": r#"{"request_unit":"per_1k","price_table":{"standard":6,"professional":36,"max":240},"price_table_disabled":[]}"#
            }
        });
        assert_eq!(summarize_variant_pricing(&volc_img, "¥", "zh"), "¥6~¥240/千次");
        assert_eq!(summarize_variant_pricing(&volc_img, "$", "en"), "$6~$240/1k");
        assert_eq!(extract_starting_numeric_price(&volc_img), Some(6.0));
        let volc_img_no_max = json!({
            "billing": {
                "billing_type": "requests",
                "billing_rule": "volc_image_enhance",
                "fixed_rate": 240.0,
                "extended_config": r#"{"request_unit":"per_1k","price_table":{"standard":6,"professional":36,"max":240},"price_table_disabled":["max"]}"#
            }
        });
        assert_eq!(summarize_variant_pricing(&volc_img_no_max, "¥", "zh"), "¥6~¥36/千次");
    }
}
