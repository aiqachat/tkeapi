/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! DocsApi SEO & GEO 渲染层：
//! 1. `/docs` 与 `/docs/{lang}/{dir}/{slug}` 服务端语义化 HTML 预渲染 + JSON-LD + 首屏预注水（零 API 瀑布流）；
//! 2. `/docs/.../*.md` 与 `Accept: text/markdown` 纯净 Markdown 输出（已完成 `{{domain}}` 等变量替换）；
//! 3. `/llms.txt` 与 `/llms-full.txt` 大模型索引与全量语料端点；
//! 4. `/sitemap.xml`（含多语言 `xhtml:link` 与 `lastmod`）与 `/robots.txt` 动态仲裁构建。

use super::{build_tree, DocDetailResp, DocTreeNode, PluginDoc, DOCS_PLUGIN};
use crate::{error::AppResult, models::SiteSettings, AppState};
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
};
use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

/// 支持独立 URL 前缀的文档语种代码（与前端 `LANG_NAME_MAP` / `implementedLanguages` 严格对齐）
pub const DOC_LANG_CODES: [&str; 14] = [
    "zh", "zh-TW", "en", "ja", "ko", "vi", "th", "ms", "fr", "de", "es", "pt", "ru", "ar",
];

#[derive(Debug, Deserialize, Default)]
pub struct LlmsQuery {
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SitemapEntry {
    pub loc: String,
    pub lastmod: Option<String>,
    pub alternates: Vec<(String, String)>,
}

static FRONTEND_SHELL_CACHE: LazyLock<RwLock<Option<(Instant, String)>>> =
    LazyLock::new(|| RwLock::new(None));

/// 判定路由片段是否为保留的多语言前缀（目录/根文章禁止使用，避免与 `/docs/{lang}/...` 歧义）
pub fn is_reserved_lang_slug(seg: &str) -> bool {
    let lower = seg.trim().to_ascii_lowercase().replace('_', "-");
    matches!(
        lower.as_str(),
        "zh" | "zh-cn"
            | "zh-tw"
            | "zh-hk"
            | "zh-mo"
            | "zh-hant"
            | "en"
            | "ja"
            | "ko"
            | "vi"
            | "th"
            | "ms"
            | "fr"
            | "de"
            | "es"
            | "pt"
            | "ru"
            | "ar"
    )
}

/// 归一化文档语种代码；非支持语种返回 `None`
pub fn normalize_doc_lang(raw: &str) -> Option<&'static str> {
    let clean = raw.trim().replace('_', "-");
    let lower = clean.to_ascii_lowercase();
    if lower == "zh-tw" || lower == "zh-hk" || lower == "zh-mo" || lower.starts_with("zh-hant") {
        return Some("zh-TW");
    }
    let primary = lower.split('-').next().unwrap_or("");
    for code in DOC_LANG_CODES {
        if code.eq_ignore_ascii_case(&lower) || code.eq_ignore_ascii_case(primary) {
            return Some(code);
        }
    }
    None
}

pub fn hreflang_for_code(code: &str) -> &'static str {
    match code {
        "zh" => "zh-CN",
        "zh-TW" => "zh-TW",
        "en" => "en",
        "ja" => "ja",
        "ko" => "ko",
        "vi" => "vi",
        "th" => "th",
        "ms" => "ms",
        "fr" => "fr",
        "de" => "de",
        "es" => "es",
        "pt" => "pt",
        "ru" => "ru",
        "ar" => "ar",
        _ => "en",
    }
}

/// 解析文章末端语义路由片段：
/// 1. 显式开启 `custom_slug_enabled == 1` 且 `custom_slug` 非空 -> `custom_slug`
/// 2. 预设内置语义 `slug` 非空（如 `auth-guide`、`chat`、`volc-video`） -> `slug`
/// 3. 自建文章未开启别名 -> `docXXXX`
pub fn article_leaf_slug(doc: &PluginDoc) -> String {
    if doc.is_dir == 0 && doc.custom_slug_enabled == 1 {
        let custom = doc.custom_slug.trim();
        if !custom.is_empty() {
            return custom.to_string();
        }
    }
    if doc.is_dir == 0 {
        if let Some(preset) = doc.slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return preset.to_string();
        }
    }
    format!("doc{:04}", doc.id)
}

fn tree_node_leaf_slug(node: &DocTreeNode) -> String {
    if !node.is_dir && node.custom_slug_enabled {
        let custom = node.custom_slug.trim();
        if !custom.is_empty() {
            return custom.to_string();
        }
    }
    if !node.is_dir {
        if let Some(preset) = node.slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return preset.to_string();
        }
    }
    format!("doc{:04}", node.id)
}

fn encode_uri_seg(seg: &str) -> String {
    urlencoding::encode(seg.trim()).into_owned()
}

pub(crate) fn permanent_redirect(target: &str) -> Response {
    match HeaderValue::from_str(target) {
        Ok(loc) => (StatusCode::MOVED_PERMANENTLY, [(header::LOCATION, loc)]).into_response(),
        Err(_) => (
            StatusCode::MOVED_PERMANENTLY,
            [(header::LOCATION, HeaderValue::from_static("/docs"))],
        )
            .into_response(),
    }
}

/// 计算轻量确定性弱 ETag（64-bit FNV-1a），支持爬虫与 Agent 条件请求 `If-None-Match` 秒回 `304`
pub(crate) fn compute_weak_etag(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("W/\"{hash:016x}\"")
}

pub(crate) fn matches_if_none_match(req_headers: &HeaderMap, etag: &str) -> bool {
    let Some(inm) = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let clean_target = etag.strip_prefix("W/").unwrap_or(etag);
    inm.split(',').any(|candidate| {
        let c = candidate.trim();
        if c == "*" {
            return true;
        }
        let clean_c = c.strip_prefix("W/").unwrap_or(c);
        clean_c == clean_target
    })
}

pub(crate) fn build_cached_seo_response(
    req_headers: &HeaderMap,
    content_type: &'static str,
    cache_control: &'static str,
    vary_accept: bool,
    link_header: Option<&str>,
    body: String,
) -> Response {
    let etag = compute_weak_etag(body.as_bytes());
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    resp_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache_control));
    if vary_accept {
        resp_headers.insert(header::VARY, HeaderValue::from_static("Accept"));
    }
    if let Ok(etag_val) = HeaderValue::from_str(&etag) {
        resp_headers.insert(header::ETAG, etag_val);
    }
    if let Some(link) = link_header {
        if let Ok(link_val) = HeaderValue::from_str(link) {
            resp_headers.insert(header::LINK, link_val);
        }
    }
    if matches_if_none_match(req_headers, &etag) {
        return (StatusCode::NOT_MODIFIED, resp_headers).into_response();
    }
    (StatusCode::OK, resp_headers, body).into_response()
}

pub fn docs_lang_prefix(lang: &str, default_lang: &str) -> String {
    if lang.is_empty() || lang == default_lang {
        "/docs".to_string()
    } else {
        format!("/docs/{lang}")
    }
}

pub fn canonical_article_path(
    doc: &PluginDoc,
    by_id: &HashMap<i64, &PluginDoc>,
    lang: &str,
    default_lang: &str,
) -> String {
    let prefix = docs_lang_prefix(lang, default_lang);
    let leaf = encode_uri_seg(&article_leaf_slug(doc));
    let parent_slug = doc
        .parent_id
        .and_then(|pid| by_id.get(&pid))
        .and_then(|parent| parent.slug.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match parent_slug {
        Some(dir) => format!("{prefix}/{}/{leaf}", encode_uri_seg(dir)),
        None => format!("{prefix}/{leaf}"),
    }
}

/// 校验 `docs_api` 是否处于完全公开可索引状态（插件启用 + 允许免登录访客 + 不限用户等级）
pub async fn is_docs_publicly_indexable(state: &AppState) -> AppResult<bool> {
    let plugin_row: Option<(i64, String)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT is_enabled, allowed_levels FROM plugins WHERE name = 'docs_api'"),
    )
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((is_enabled, allowed_levels)) = plugin_row else {
        return Ok(false);
    };
    if is_enabled == 0 || allowed_levels.trim() != "all" {
        return Ok(false);
    }

    let configs = crate::api::plugins::manager::load_plugin_configs_pub(state, DOCS_PLUGIN)
        .await
        .unwrap_or_default();
    let allow_guest = configs
        .get("mp_allow_guest")
        .map(String::as_str)
        .unwrap_or("true")
        == "true";

    Ok(allow_guest)
}

pub fn resolve_public_origin(headers: &HeaderMap, state: &AppState) -> String {
    if let Ok(url) = std::env::var("PUBLIC_FRONTEND_URL") {
        let trimmed = url.trim().trim_end_matches('/').to_string();
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return trimmed;
        }
    }
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("https");
    if let Some(host) = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|h| !h.is_empty() && *h != "backend" && *h != "frontend")
    {
        let scheme = if host.starts_with("localhost") || host.starts_with("127.0.0.1") {
            headers
                .get("x-forwarded-proto")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("http")
        } else {
            proto
        };
        return format!("{scheme}://{host}");
    }
    let base = state.config.base_url.trim().trim_end_matches('/');
    if (base.starts_with("http://") || base.starts_with("https://"))
        && !base.contains("localhost")
        && !base.contains("127.0.0.1")
    {
        return base.to_string();
    }
    String::new()
}

struct SiteLangSettings {
    default_lang: &'static str,
    enabled_langs: Vec<&'static str>,
    enable_multilingual: bool,
    site: SiteSettings,
}

async fn load_site_lang_settings(state: &AppState) -> AppResult<SiteLangSettings> {
    let site = crate::api::settings::get_setting(
        state,
        "site_settings",
        crate::api::settings::default_site_settings(),
    )
    .await?;
    let default_lang = normalize_doc_lang(&site.default_language).unwrap_or("zh");
    let mut enabled_langs = vec![default_lang];
    if site.enable_multilingual {
        for raw in &site.supported_languages {
            if let Some(code) = normalize_doc_lang(raw) {
                if !enabled_langs.contains(&code) {
                    enabled_langs.push(code);
                }
            }
        }
    }
    Ok(SiteLangSettings {
        default_lang,
        enabled_langs,
        enable_multilingual: site.enable_multilingual,
        site,
    })
}

async fn fetch_active_docs(state: &AppState, lang: &str) -> AppResult<Vec<PluginDoc>> {
    if lang.is_empty() || lang == "zh" {
        let rows: Vec<PluginDoc> = sqlx::query_as(&state.db.format_query(
            "SELECT * FROM plugin_docs WHERE is_active = 1 ORDER BY sort_order ASC, id ASC",
        ))
        .fetch_all(&state.db.pool)
        .await?;
        return Ok(rows);
    }

    if lang == "zh-TW" {
        let rows: Vec<PluginDoc> = sqlx::query_as(&state.db.format_query(
            "SELECT p.id, p.parent_id, p.is_dir, p.sort_order, p.is_active, p.slug, \
             p.created_at, p.updated_at, p.category_id, p.is_preset, p.default_expanded, \
             p.custom_slug_enabled, p.custom_slug, \
             COALESCE(NULLIF(i.title, ''), p.title) AS title, \
             COALESCE(NULLIF(i.content, ''), p.content) AS content \
             FROM plugin_docs p \
             LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
             WHERE p.is_active = 1 \
             ORDER BY p.sort_order ASC, p.id ASC",
        ))
        .bind(lang)
        .fetch_all(&state.db.pool)
        .await?;
        return Ok(rows);
    }

    let rows: Vec<PluginDoc> = sqlx::query_as(&state.db.format_query(
        "SELECT p.id, p.parent_id, p.is_dir, p.sort_order, p.is_active, p.slug, \
         p.created_at, p.updated_at, p.category_id, p.is_preset, p.default_expanded, \
         p.custom_slug_enabled, p.custom_slug, \
         COALESCE(NULLIF(i.title, ''), NULLIF(i_en.title, ''), p.title) AS title, \
         COALESCE(NULLIF(i.content, ''), NULLIF(i_en.content, ''), p.content) AS content \
         FROM plugin_docs p \
         LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
         LEFT JOIN plugin_docs_intl i_en ON i_en.doc_id = p.id AND i_en.lang = 'en' \
         WHERE p.is_active = 1 \
         ORDER BY p.sort_order ASC, p.id ASC",
    ))
    .bind(lang)
    .fetch_all(&state.db.pool)
    .await?;
    Ok(rows)
}

/// 查询存在真实非空译文的 `(doc_id, lang)` 集合，避免未翻译语种在 Sitemap 中产生重复内容惩罚
async fn fetch_translated_doc_langs(state: &AppState) -> AppResult<HashMap<i64, HashSet<String>>> {
    let rows: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT doc_id, lang FROM plugin_docs_intl WHERE TRIM(COALESCE(content, '')) <> ''",
    ))
    .fetch_all(&state.db.pool)
    .await?;
    let mut map: HashMap<i64, HashSet<String>> = HashMap::new();
    for (doc_id, raw_lang) in rows {
        if let Some(code) = normalize_doc_lang(&raw_lang) {
            map.entry(doc_id).or_default().insert(code.to_string());
        }
    }
    Ok(map)
}

fn collect_reachable_article_ids(nodes: &[DocTreeNode], out: &mut Vec<i64>) {
    for node in nodes {
        if !node.is_dir {
            out.push(node.id);
        }
        if !node.children.is_empty() {
            collect_reachable_article_ids(&node.children, out);
        }
    }
}

fn strip_numeric_prefix(title: &str) -> String {
    let trimmed = title.trim();
    let bytes = trimmed.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx > 0 && idx < trimmed.len() {
        let rest = &trimmed[idx..];
        let stripped = rest.trim_start_matches([' ', '.', '-', '_', '、']);
        if stripped.len() < rest.len() && !stripped.is_empty() {
            return stripped.trim().to_string();
        }
    }
    trimmed.to_string()
}

fn clean_tree_titles(nodes: &mut [DocTreeNode]) {
    for node in nodes {
        node.title = strip_numeric_prefix(&node.title);
        if !node.children.is_empty() {
            clean_tree_titles(&mut node.children);
        }
    }
}

fn slug_to_doc_id(seg: &str) -> Option<i64> {
    let s = seg.trim();
    if s.len() >= 7 && s[..3].eq_ignore_ascii_case("doc") && s[3..].chars().all(|c| c.is_ascii_digit()) {
        return s[3..].parse::<i64>().ok();
    }
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse::<i64>().ok();
    }
    None
}

fn find_error_codes_href(
    reachable_articles: &[&PluginDoc],
    by_id: &HashMap<i64, &PluginDoc>,
    lang: &str,
    default_lang: &str,
) -> String {
    if let Some(err_doc) = reachable_articles
        .iter()
        .find(|d| d.slug.as_deref().map(str::trim) == Some("error-codes"))
    {
        return canonical_article_path(err_doc, by_id, lang, default_lang);
    }
    "#".to_string()
}

pub fn apply_doc_vars(content: &str, origin: &str, error_codes_href: &str) -> String {
    let base_url = origin.trim_end_matches('/');
    let domain = base_url
        .strip_prefix("https://")
        .or_else(|| base_url.strip_prefix("http://"))
        .filter(|d| !d.is_empty())
        .unwrap_or("api.example.com");
    let effective_base = if base_url.is_empty() {
        format!("https://{domain}")
    } else {
        base_url.to_string()
    };
    content
        .replace("{{domain}}", domain)
        .replace("{{baseUrl}}", &effective_base)
        .replace("{{error_codes_href}}", error_codes_href)
}

fn is_doc_reachable_in_map(doc: &PluginDoc, by_id: &HashMap<i64, &PluginDoc>) -> bool {
    let mut cur = doc.parent_id;
    let mut depth = 0;
    while let Some(pid) = cur.filter(|&id| id > 0) {
        if depth > 16 {
            return false;
        }
        let Some(parent) = by_id.get(&pid) else {
            return false;
        };
        cur = parent.parent_id;
        depth += 1;
    }
    true
}

/// 替换基础网关变量并解析正文内交叉引用占位符 `{{doc:slug}}`
pub fn apply_doc_vars_with_tree(
    content: &str,
    origin: &str,
    error_codes_href: &str,
    by_id: &HashMap<i64, &PluginDoc>,
    lang: &str,
    default_lang: &str,
) -> String {
    let base = apply_doc_vars(content, origin, error_codes_href);
    if !base.contains("{{doc:") {
        return base;
    }
    let mut out = String::with_capacity(base.len() + 64);
    let mut rest = base.as_str();
    while let Some(idx) = rest.find("{{doc:") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 6..];
        if let Some(end) = after.find("}}") {
            let slug_token = after[..end].trim();
            if !slug_token.is_empty()
                && slug_token
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                let target_href = by_id
                    .values()
                    .copied()
                    .find(|d| {
                        d.is_dir == 0
                            && is_doc_reachable_in_map(d, by_id)
                            && (article_leaf_slug(d).eq_ignore_ascii_case(slug_token)
                                || d.slug
                                    .as_deref()
                                    .is_some_and(|s| s.trim().eq_ignore_ascii_case(slug_token)))
                    })
                    .map(|d| canonical_article_path(d, by_id, lang, default_lang))
                    .unwrap_or_else(|| "#".to_string());
                out.push_str(&target_href);
                rest = &after[end + 2..];
                continue;
            }
        }
        out.push_str("{{doc:");
        rest = after;
    }
    out.push_str(rest);
    out
}

pub(crate) fn accepts_markdown(headers: &HeaderMap) -> bool {
    let Some(accept) = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let lower = accept.to_ascii_lowercase();
    let md_pos = lower
        .find("text/markdown")
        .or_else(|| lower.find("text/x-markdown"));
    let Some(md_idx) = md_pos else {
        return false;
    };
    match lower.find("text/html") {
        Some(html_idx) => md_idx < html_idx,
        None => true,
    }
}

#[cfg(feature = "commercial_plugins")]
async fn read_portal_seo_file(
    state: &AppState,
    headers: &HeaderMap,
    relative: &str,
) -> AppResult<Option<String>> {
    crate::api::plugins::site_portal_pro::read_or_render_seo_file(state, headers, relative).await
}

#[cfg(not(feature = "commercial_plugins"))]
async fn read_portal_seo_file(
    _state: &AppState,
    _headers: &HeaderMap,
    _relative: &str,
) -> AppResult<Option<String>> {
    Ok(None)
}

fn merge_docs_into_portal_sitemap(
    portal_xml: &str,
    origin: &str,
    entries: &[SitemapEntry],
) -> String {
    if entries.is_empty() {
        return portal_xml.to_string();
    }
    let docs_xml = render_sitemap_xml(origin, entries);
    let docs_urls: String = docs_xml
        .lines()
        .filter(|line| line.trim_start().starts_with("<url>"))
        .map(|line| format!("{line}\n"))
        .collect();
    let mut merged = portal_xml.to_string();
    if entries.iter().any(|e| !e.alternates.is_empty()) && !merged.contains("xmlns:xhtml=") {
        merged = merged.replacen(
            "<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">",
            "<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">",
            1,
        );
    }
    if let Some(idx) = merged.rfind("</urlset>") {
        merged.insert_str(idx, &docs_urls);
        merged
    } else {
        docs_xml
    }
}

/// 统一根路径 Sitemap 仲裁入口（同时挂载 `/sitemap.xml` 与 `/portal-sitemap.xml`）
pub async fn unified_sitemap_xml(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let portal_xml = read_portal_seo_file(&state, &headers, "sitemap.xml").await?;
    let mut dynamic_entries = build_docs_sitemap_entries(&state).await?;
    let mp_entries =
        crate::api::plugins::manager::marketplace_seo::build_marketplace_sitemap_entries(&state)
            .await?;
    dynamic_entries.extend(mp_entries);
    let origin = resolve_public_origin(&headers, &state);

    let xml = match (portal_xml, dynamic_entries.is_empty()) {
        (Some(p_xml), false) => merge_docs_into_portal_sitemap(&p_xml, &origin, &dynamic_entries),
        (Some(p_xml), true) => p_xml,
        (None, false) => render_sitemap_xml(&origin, &dynamic_entries),
        (None, true) => return Ok(StatusCode::NOT_FOUND.into_response()),
    };

    Ok(build_cached_seo_response(
        &headers,
        "application/xml; charset=utf-8",
        "public, max-age=300, stale-while-revalidate=600",
        false,
        None,
        xml,
    ))
}

/// 统一根路径 Robots 仲裁入口（同时挂载 `/robots.txt` 与 `/portal-robots.txt`）
pub async fn unified_robots_txt(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    if let Some(portal_robots) = read_portal_seo_file(&state, &headers, "robots.txt").await? {
        return Ok(build_cached_seo_response(
            &headers,
            "text/plain; charset=utf-8",
            "public, max-age=300, stale-while-revalidate=600",
            false,
            None,
            portal_robots,
        ));
    }
    let origin = resolve_public_origin(&headers, &state);
    let body = build_docs_robots_txt(&state, &origin).await?;
    Ok(build_cached_seo_response(
        &headers,
        "text/plain; charset=utf-8",
        "public, max-age=300, stale-while-revalidate=600",
        false,
        None,
        body,
    ))
}

/// 统一根路径 `/llms.txt` 仲裁入口
pub async fn unified_llms_txt(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<LlmsQuery>,
) -> AppResult<Response> {
    serve_unified_llms(&state, &headers, query.lang.as_deref(), false).await
}

/// 统一根路径 `/llms-full.txt` 仲裁入口
pub async fn unified_llms_full_txt(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<LlmsQuery>,
) -> AppResult<Response> {
    serve_unified_llms(&state, &headers, query.lang.as_deref(), true).await
}

async fn serve_unified_llms(
    state: &AppState,
    headers: &HeaderMap,
    requested_lang: Option<&str>,
    full: bool,
) -> AppResult<Response> {
    let stem = if full { "llms-full" } else { "llms" };
    let file_name = format!("{stem}.txt");
    let origin = resolve_public_origin(headers, state);
    let append_marketplace = |mut base: String, mp_sec: Option<String>| -> String {
        if let Some(sec) = mp_sec {
            if !base.contains("/models.md") {
                if !base.ends_with('\n') {
                    base.push('\n');
                }
                base.push('\n');
                base.push_str(&sec);
            }
        }
        base
    };

    let mp_section = crate::api::plugins::manager::marketplace_seo::render_marketplace_llms_section(
        state,
        &origin,
        requested_lang,
        full,
    )
    .await
    .ok()
    .flatten();

    if let Some(raw_lang) = requested_lang {
        if let Some(norm_code) = normalize_doc_lang(raw_lang) {
            let portal_candidate = if norm_code == "zh" {
                file_name.clone()
            } else {
                format!("{stem}.{norm_code}.txt")
            };
            if let Some(portal_lang_llms) =
                read_portal_seo_file(state, headers, &portal_candidate).await?
            {
                return Ok(build_cached_seo_response(
                    headers,
                    "text/plain; charset=utf-8",
                    "public, max-age=300, stale-while-revalidate=600",
                    false,
                    None,
                    append_marketplace(portal_lang_llms, mp_section),
                ));
            }
        }
    } else if let Some(portal_llms) = read_portal_seo_file(state, headers, &file_name).await? {
        return Ok(build_cached_seo_response(
            headers,
            "text/plain; charset=utf-8",
            "public, max-age=300, stale-while-revalidate=600",
            false,
            None,
            append_marketplace(portal_llms, mp_section),
        ));
    }
    if super::verify_public_docs_access(state, headers).await.is_ok() {
        let body = render_docs_llms_txt(state, &origin, requested_lang, full).await?;
        return Ok(build_cached_seo_response(
            headers,
            "text/plain; charset=utf-8",
            "public, max-age=300, stale-while-revalidate=600",
            false,
            None,
            append_marketplace(body, mp_section),
        ));
    }
    if let Some(portal_llms) = read_portal_seo_file(state, headers, &file_name).await? {
        return Ok(build_cached_seo_response(
            headers,
            "text/plain; charset=utf-8",
            "public, max-age=300, stale-while-revalidate=600",
            false,
            None,
            append_marketplace(portal_llms, mp_section),
        ));
    }
    if let Some(standalone_mp) =
        crate::api::plugins::manager::marketplace_seo::render_standalone_marketplace_llms(
            state,
            &origin,
            requested_lang,
            full,
        )
        .await?
    {
        return Ok(build_cached_seo_response(
            headers,
            "text/plain; charset=utf-8",
            "public, max-age=300, stale-while-revalidate=600",
            false,
            None,
            standalone_mp,
        ));
    }
    Ok(StatusCode::NOT_FOUND.into_response())
}

/// 路由入口：`GET /docs`
pub async fn docs_entry_root(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    serve_docs_request(&state, &headers, "").await
}

/// 路由入口：`GET /docs.md`
pub async fn docs_entry_root_md(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    serve_docs_markdown(&state, &headers, "", true).await
}

/// 路由入口：`GET /docs/{*rest}`
pub async fn docs_entry_rest(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(rest): Path<String>,
) -> AppResult<Response> {
    serve_docs_request(&state, &headers, &rest).await
}

async fn serve_docs_request(
    state: &AppState,
    headers: &HeaderMap,
    raw_rest: &str,
) -> AppResult<Response> {
    let has_extra_slash = raw_rest.ends_with('/') || raw_rest.contains("//");
    let trimmed = raw_rest.trim_matches('/');
    let wants_md_ext = trimmed.ends_with(".md");
    let wants_md_accept = accepts_markdown(headers);

    if wants_md_ext || wants_md_accept {
        return serve_docs_markdown(state, headers, trimmed, wants_md_ext).await;
    }

    if !is_docs_publicly_indexable(state).await? {
        return Ok(StatusCode::IM_A_TEAPOT.into_response());
    }

    let lang_cfg = load_site_lang_settings(state).await?;
    let origin = resolve_public_origin(headers, state);

    let segs: Vec<&str> = if trimmed.is_empty() {
        Vec::new()
    } else {
        trimmed.split('/').filter(|s| !s.is_empty()).collect()
    };

    if segs.len() > 3 {
        return Ok(render_not_found_html(&lang_cfg.site, lang_cfg.default_lang));
    }

    let (active_lang, rem): (&'static str, &[&str]) = match segs.first().copied().and_then(normalize_doc_lang) {
        Some(code) => {
            let tail = &segs[1..];
            if code == lang_cfg.default_lang || !lang_cfg.enable_multilingual {
                let target = if tail.is_empty() {
                    "/docs".to_string()
                } else {
                    let enc: Vec<String> = tail.iter().map(|s| encode_uri_seg(s)).collect();
                    format!("/docs/{}", enc.join("/"))
                };
                return Ok(permanent_redirect(&target));
            }
            (code, tail)
        }
        None => (lang_cfg.default_lang, &segs[..]),
    };

    if rem.len() > 2 {
        return Ok(render_not_found_html(&lang_cfg.site, active_lang));
    }

    let docs = fetch_active_docs(state, active_lang).await?;
    let mut tree = build_tree(&docs, true);
    clean_tree_titles(&mut tree);

    let mut ordered_ids = Vec::new();
    collect_reachable_article_ids(&tree, &mut ordered_ids);
    let by_id: HashMap<i64, &PluginDoc> = docs.iter().map(|d| (d.id, d)).collect();
    let reachable_articles: Vec<&PluginDoc> = ordered_ids
        .iter()
        .filter_map(|id| by_id.get(id).copied())
        .collect();

    if reachable_articles.is_empty() {
        if has_extra_slash {
            let root_target = docs_lang_prefix(active_lang, lang_cfg.default_lang);
            return Ok(permanent_redirect(&root_target));
        }
        let shell = load_frontend_shell(state).await;
        let site_name = site_brand_name(&lang_cfg.site);
        let title = format!("API Docs - {site_name}");
        let head = format!(
            "<meta name=\"description\" content=\"{}\">",
            esc(&site_description(&lang_cfg.site, &site_name))
        );
        let html = inject_into_shell(
            &shell,
            hreflang_for_code(active_lang),
            &title,
            &head,
            "",
            None,
            &lang_cfg.site.default_theme,
            lang_cfg.site.enable_theme_toggle,
        );
        return Ok(build_cached_seo_response(
            headers,
            "text/html; charset=utf-8",
            "public, max-age=60, stale-while-revalidate=300",
            true,
            None,
            html,
        ));
    }

    let (matched_doc, is_root_index) = if rem.is_empty() {
        (reachable_articles[0], true)
    } else {
        let (dir_hint, leaf) = if rem.len() == 2 {
            (Some(rem[0]), rem[1])
        } else {
            (None, rem[0])
        };
        let Some(found) = match_reachable_article(&reachable_articles, &by_id, dir_hint, leaf) else {
            return Ok(render_not_found_html(&lang_cfg.site, active_lang));
        };
        (found, false)
    };

    if is_root_index && has_extra_slash {
        let root_target = docs_lang_prefix(active_lang, lang_cfg.default_lang);
        return Ok(permanent_redirect(&root_target));
    }

    let canonical_path =
        canonical_article_path(matched_doc, &by_id, active_lang, lang_cfg.default_lang);
    let encoded_requested_path = if segs.is_empty() {
        "/docs".to_string()
    } else {
        let enc: Vec<String> = segs.iter().map(|s| encode_uri_seg(s)).collect();
        format!("/docs/{}", enc.join("/"))
    };

    if !is_root_index && (has_extra_slash || encoded_requested_path != canonical_path) {
        return Ok(permanent_redirect(&canonical_path));
    }

    let translated_map = fetch_translated_doc_langs(state).await?;
    let doc_langs = indexable_langs_for_doc(matched_doc.id, &lang_cfg, &translated_map);
    let effective_canonical_lang = if doc_langs.contains(&active_lang) {
        active_lang
    } else if active_lang != "zh-TW" && doc_langs.contains(&"en") {
        "en"
    } else {
        lang_cfg.default_lang
    };
    let effective_canonical_path = canonical_article_path(
        matched_doc,
        &by_id,
        effective_canonical_lang,
        lang_cfg.default_lang,
    );

    let error_href =
        find_error_codes_href(&reachable_articles, &by_id, active_lang, lang_cfg.default_lang);
    let raw_md = matched_doc.content.as_deref().unwrap_or("");
    let rendered_md = apply_doc_vars_with_tree(
        raw_md,
        &origin,
        &error_href,
        &by_id,
        active_lang,
        lang_cfg.default_lang,
    );
    let clean_doc_title = strip_numeric_prefix(&matched_doc.title);
    let site_name = site_brand_name(&lang_cfg.site);
    let doc_label = localized_doc_label(active_lang);
    let page_title = format!("{clean_doc_title} - {doc_label} - {site_name}");
    let description = extract_markdown_summary(&rendered_md, &clean_doc_title);

    let mut head_tags = String::with_capacity(2048);
    head_tags.push_str(&format!(
        "<meta name=\"description\" content=\"{}\">\n<meta name=\"robots\" content=\"index, follow\">\n",
        esc(&description)
    ));

    let abs_canonical = absolute_url(&origin, &effective_canonical_path);
    head_tags.push_str(&format!(
        "<link rel=\"canonical\" href=\"{}\">\n",
        esc(&abs_canonical)
    ));
    let md_path = format!("{canonical_path}.md");
    head_tags.push_str(&format!(
        "<link rel=\"alternate\" type=\"text/markdown\" href=\"{}\" title=\"Markdown\">\n",
        esc(&absolute_url(&origin, &md_path))
    ));

    if doc_langs.len() > 1 {
        for &l_code in &doc_langs {
            let alt_path = canonical_article_path(matched_doc, &by_id, l_code, lang_cfg.default_lang);
            head_tags.push_str(&format!(
                "<link rel=\"alternate\" hreflang=\"{}\" href=\"{}\">\n",
                hreflang_for_code(l_code),
                esc(&absolute_url(&origin, &alt_path))
            ));
        }
        let default_alt = canonical_article_path(
            matched_doc,
            &by_id,
            lang_cfg.default_lang,
            lang_cfg.default_lang,
        );
        head_tags.push_str(&format!(
            "<link rel=\"alternate\" hreflang=\"x-default\" href=\"{}\">\n",
            esc(&absolute_url(&origin, &default_alt))
        ));
    }

    head_tags.push_str(&format!(
        "<meta property=\"og:type\" content=\"article\">\n\
         <meta property=\"og:site_name\" content=\"{}\">\n\
         <meta property=\"og:title\" content=\"{}\">\n\
         <meta property=\"og:description\" content=\"{}\">\n\
         <meta property=\"og:url\" content=\"{}\">\n\
         <meta name=\"twitter:card\" content=\"summary\">\n\
         <meta name=\"twitter:title\" content=\"{}\">\n\
         <meta name=\"twitter:description\" content=\"{}\">\n",
        esc(&site_name),
        esc(&page_title),
        esc(&description),
        esc(&abs_canonical),
        esc(&page_title),
        esc(&description),
    ));

    let json_ld = build_article_json_ld(
        matched_doc,
        &by_id,
        &origin,
        &abs_canonical,
        &clean_doc_title,
        &description,
        active_lang,
        lang_cfg.default_lang,
        &lang_cfg.site,
    );
    head_tags.push_str(&format!(
        "<script type=\"application/ld+json\">{}</script>",
        escape_json_for_script(&json_ld.to_string())
    ));

    let ssr_body = render_ssr_docs_body(
        &site_name,
        &tree,
        matched_doc,
        &clean_doc_title,
        &rendered_md,
        &canonical_path,
        active_lang,
        lang_cfg.default_lang,
        &reachable_articles,
        &by_id,
    );

    let doc_resp = DocDetailResp {
        id: matched_doc.id,
        parent_id: matched_doc.parent_id,
        title: clean_doc_title,
        content: Some(raw_md.to_string()),
        is_dir: 0,
        sort_order: matched_doc.sort_order,
        is_active: matched_doc.is_active,
        created_at: matched_doc.created_at.as_str().to_string(),
        updated_at: matched_doc.updated_at.as_str().to_string(),
        slug: matched_doc.slug.clone(),
        custom_slug_enabled: matched_doc.custom_slug_enabled,
        custom_slug: matched_doc.custom_slug.clone(),
        category_id: matched_doc.category_id,
        is_preset: matched_doc.is_preset,
        translations: None,
    };

    let hydration_payload = json!({
        "lang": active_lang,
        "default_lang": lang_cfg.default_lang,
        "tree": tree,
        "doc": doc_resp,
    });

    let shell = load_frontend_shell(state).await;
    let full_html = inject_into_shell(
        &shell,
        hreflang_for_code(active_lang),
        &page_title,
        &head_tags,
        &ssr_body,
        Some(&hydration_payload.to_string()),
        &lang_cfg.site.default_theme,
        lang_cfg.site.enable_theme_toggle,
    );

    let html_link_header = format!(
        "<{}>; rel=\"alternate\"; type=\"text/markdown\", <{}>; rel=\"service-doc\"",
        absolute_url(&origin, &md_path),
        absolute_url(&origin, "/llms.txt")
    );
    Ok(build_cached_seo_response(
        headers,
        "text/html; charset=utf-8",
        "public, max-age=60, stale-while-revalidate=300",
        true,
        Some(&html_link_header),
        full_html,
    ))
}

async fn serve_docs_markdown(
    state: &AppState,
    headers: &HeaderMap,
    trimmed_rest: &str,
    has_md_ext: bool,
) -> AppResult<Response> {
    super::verify_public_docs_access(state, headers).await?;

    let lang_cfg = load_site_lang_settings(state).await?;
    let origin = resolve_public_origin(headers, state);
    let clean_path = if has_md_ext {
        trimmed_rest.strip_suffix(".md").unwrap_or(trimmed_rest)
    } else {
        trimmed_rest
    }
    .trim_matches('/');

    let segs: Vec<&str> = if clean_path.is_empty() {
        Vec::new()
    } else {
        clean_path.split('/').filter(|s| !s.is_empty()).collect()
    };

    if segs.len() > 3 {
        return Ok((StatusCode::NOT_FOUND, "Document not found\n").into_response());
    }

    let (active_lang, rem): (&'static str, &[&str]) =
        match segs.first().copied().and_then(normalize_doc_lang) {
            Some(code) => {
                let tail = &segs[1..];
                if code == lang_cfg.default_lang || !lang_cfg.enable_multilingual {
                    let target = if tail.is_empty() {
                        "/docs.md".to_string()
                    } else {
                        let enc: Vec<String> = tail.iter().map(|s| encode_uri_seg(s)).collect();
                        format!("/docs/{}.md", enc.join("/"))
                    };
                    return Ok(permanent_redirect(&target));
                }
                (code, tail)
            }
            None => (lang_cfg.default_lang, &segs[..]),
        };

    if rem.is_empty() {
        let index_md = render_docs_llms_txt(state, &origin, Some(active_lang), false).await?;
        let root_html = docs_lang_prefix(active_lang, lang_cfg.default_lang);
        let canonical_header = format!("<{}>; rel=\"canonical\"", absolute_url(&origin, &root_html));
        return Ok(build_cached_seo_response(
            headers,
            "text/markdown; charset=utf-8",
            "public, max-age=60, stale-while-revalidate=300",
            !has_md_ext,
            Some(&canonical_header),
            index_md,
        ));
    }

    if rem.len() > 2 {
        return Ok((StatusCode::NOT_FOUND, "Document not found\n").into_response());
    }

    let docs = fetch_active_docs(state, active_lang).await?;
    let tree = build_tree(&docs, true);
    let mut ordered_ids = Vec::new();
    collect_reachable_article_ids(&tree, &mut ordered_ids);
    let by_id: HashMap<i64, &PluginDoc> = docs.iter().map(|d| (d.id, d)).collect();
    let reachable_articles: Vec<&PluginDoc> = ordered_ids
        .iter()
        .filter_map(|id| by_id.get(id).copied())
        .collect();

    let (dir_hint, leaf) = if rem.len() == 2 {
        (Some(rem[0]), rem[1])
    } else {
        (None, rem[0])
    };
    let Some(matched_doc) = match_reachable_article(&reachable_articles, &by_id, dir_hint, leaf)
    else {
        return Ok((StatusCode::NOT_FOUND, "Document not found\n").into_response());
    };

    let canonical_html =
        canonical_article_path(matched_doc, &by_id, active_lang, lang_cfg.default_lang);
    let canonical_md = format!("{canonical_html}.md");
    let encoded_req_md = if segs.is_empty() {
        "/docs.md".to_string()
    } else {
        let enc: Vec<String> = segs.iter().map(|s| encode_uri_seg(s)).collect();
        format!("/docs/{}.md", enc.join("/"))
    };
    if has_md_ext && (trimmed_rest.contains("//") || encoded_req_md != canonical_md) {
        return Ok(permanent_redirect(&canonical_md));
    }

    let error_href =
        find_error_codes_href(&reachable_articles, &by_id, active_lang, lang_cfg.default_lang);
    let raw_md = matched_doc.content.as_deref().unwrap_or("");
    let body = apply_doc_vars_with_tree(
        raw_md,
        &origin,
        &error_href,
        &by_id,
        active_lang,
        lang_cfg.default_lang,
    );
    let title = strip_numeric_prefix(&matched_doc.title);
    let full_md = if body.trim_start().starts_with("# ") {
        body
    } else {
        format!("# {title}\n\n{body}")
    };

    let canonical_header = format!("<{}>; rel=\"canonical\"", absolute_url(&origin, &canonical_html));
    Ok(build_cached_seo_response(
        headers,
        "text/markdown; charset=utf-8",
        "public, max-age=60, stale-while-revalidate=300",
        !has_md_ext,
        Some(&canonical_header),
        full_md,
    ))
}

fn match_reachable_article<'a>(
    reachable: &[&'a PluginDoc],
    by_id: &HashMap<i64, &'a PluginDoc>,
    dir_hint: Option<&str>,
    leaf: &str,
) -> Option<&'a PluginDoc> {
    let parent_matches = |doc: &PluginDoc, hint: &str| -> bool {
        doc.parent_id
            .and_then(|pid| by_id.get(&pid))
            .and_then(|p| p.slug.as_deref())
            .is_some_and(|s| s.trim().eq_ignore_ascii_case(hint))
    };

    // 1. 精确语义别名（custom_slug 或预设 slug）+ 父目录匹配优先
    if let Some(hint) = dir_hint {
        if let Some(found) = reachable
            .iter()
            .copied()
            .find(|d| article_leaf_slug(d).eq_ignore_ascii_case(leaf) && parent_matches(d, hint))
        {
            return Some(found);
        }
    }
    if let Some(found) = reachable
        .iter()
        .copied()
        .find(|d| article_leaf_slug(d).eq_ignore_ascii_case(leaf))
    {
        return Some(found);
    }

    // 2. 旧版 docXXXX 或纯数字 ID 匹配（触发 301 跳转至规范语义地址）
    if let Some(target_id) = slug_to_doc_id(leaf) {
        if let Some(found) = reachable.iter().copied().find(|d| d.id == target_id) {
            return Some(found);
        }
    }

    // 3. 若管理员覆盖了 custom_slug，旧预设 slug 访问仍平滑匹配并 301 到新地址
    reachable.iter().copied().find(|d| {
        d.slug
            .as_deref()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case(leaf))
    })
}

fn indexable_langs_for_doc(
    doc_id: i64,
    lang_cfg: &SiteLangSettings,
    translated_map: &HashMap<i64, HashSet<String>>,
) -> Vec<&'static str> {
    let mut langs = vec![lang_cfg.default_lang];
    if !lang_cfg.enable_multilingual {
        return langs;
    }
    let intl_set = translated_map.get(&doc_id);
    for &code in &lang_cfg.enabled_langs {
        if langs.contains(&code) {
            continue;
        }
        let has_distinct_content = code == "zh" || intl_set.is_some_and(|s| s.contains(code));
        if has_distinct_content {
            langs.push(code);
        }
    }
    langs
}

/// 生成 `docs_api` 全量公开文档的 Sitemap 条目（含 `lastmod` 与多语言 `hreflang` 互链）
pub async fn build_docs_sitemap_entries(state: &AppState) -> AppResult<Vec<SitemapEntry>> {
    if !is_docs_publicly_indexable(state).await? {
        return Ok(Vec::new());
    }

    let lang_cfg = load_site_lang_settings(state).await?;
    let docs = fetch_active_docs(state, lang_cfg.default_lang).await?;
    let tree = build_tree(&docs, true);
    let mut ordered_ids = Vec::new();
    collect_reachable_article_ids(&tree, &mut ordered_ids);
    let by_id: HashMap<i64, &PluginDoc> = docs.iter().map(|d| (d.id, d)).collect();
    let translated_map = fetch_translated_doc_langs(state).await?;

    let mut entries = Vec::new();
    for doc_id in ordered_ids {
        let Some(doc) = by_id.get(&doc_id).copied() else {
            continue;
        };
        let lastmod = doc
            .updated_at
            .to_utc()
            .map(|dt| dt.format("%Y-%m-%d").to_string());
        let doc_langs = indexable_langs_for_doc(doc.id, &lang_cfg, &translated_map);

        let alternates: Vec<(String, String)> = if doc_langs.len() > 1 {
            let mut alts: Vec<(String, String)> = doc_langs
                .iter()
                .map(|&code| {
                    (
                        hreflang_for_code(code).to_string(),
                        canonical_article_path(doc, &by_id, code, lang_cfg.default_lang),
                    )
                })
                .collect();
            let x_def = canonical_article_path(
                doc,
                &by_id,
                lang_cfg.default_lang,
                lang_cfg.default_lang,
            );
            alts.push(("x-default".to_string(), x_def));
            alts
        } else {
            Vec::new()
        };

        for &code in &doc_langs {
            entries.push(SitemapEntry {
                loc: canonical_article_path(doc, &by_id, code, lang_cfg.default_lang),
                lastmod: lastmod.clone(),
                alternates: alternates.clone(),
            });
        }
    }
    Ok(entries)
}

pub fn render_sitemap_xml(origin: &str, entries: &[SitemapEntry]) -> String {
    let base = origin.trim_end_matches('/');
    let abs = |loc: &str| {
        if base.is_empty() || loc.starts_with("http://") || loc.starts_with("https://") {
            loc.to_string()
        } else {
            format!("{base}{loc}")
        }
    };
    let has_xhtml = entries.iter().any(|e| !e.alternates.is_empty());
    let xhtml_ns = if has_xhtml {
        " xmlns:xhtml=\"http://www.w3.org/1999/xhtml\""
    } else {
        ""
    };
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"{xhtml_ns}>\n"
    );
    for entry in entries {
        xml.push_str("  <url><loc>");
        xml.push_str(&xml_escape(&abs(&entry.loc)));
        xml.push_str("</loc>");
        if let Some(ref lastmod) = entry.lastmod {
            xml.push_str("<lastmod>");
            xml.push_str(&xml_escape(lastmod));
            xml.push_str("</lastmod>");
        }
        for (hreflang, href) in &entry.alternates {
            xml.push_str(&format!(
                "<xhtml:link rel=\"alternate\" hreflang=\"{}\" href=\"{}\"/>",
                xml_escape(hreflang),
                xml_escape(&abs(href)),
            ));
        }
        xml.push_str("</url>\n");
    }
    xml.push_str("</urlset>\n");
    xml
}

/// 场景一（API 调用服务站，未启用门户静态引擎）专用 `robots.txt`：
/// 聚焦爬虫预算至 `/docs`、`/models` 与 `/llms.txt`，屏蔽登录、控制台与后台私有路由。
pub async fn build_docs_robots_txt(state: &AppState, origin: &str) -> AppResult<String> {
    let docs_public = is_docs_publicly_indexable(state).await?;
    let mp_public =
        crate::api::plugins::manager::marketplace_seo::is_marketplace_publicly_indexable(state)
            .await?;
    if !docs_public && !mp_public {
        return Ok("User-agent: *\nDisallow: /\n".to_string());
    }
    let base = origin.trim_end_matches('/');
    let sitemap_url = if base.is_empty() {
        "/sitemap.xml".to_string()
    } else {
        format!("{base}/sitemap.xml")
    };

    Ok(format!(
        "User-agent: *\n\
         Allow: /docs\n\
         Allow: /models\n\
         Allow: /models.md\n\
         Allow: /legal/\n\
         Allow: /llms.txt\n\
         Allow: /llms-full.txt\n\
         Disallow: /api/\n\
         Disallow: /dashboard\n\
         Disallow: /login\n\
         Disallow: /register\n\
         Disallow: /forgot-password\n\
         Disallow: /tokens\n\
         Disallow: /wallet\n\
         Disallow: /logs\n\
         Disallow: /profile\n\n\
         User-agent: GPTBot\n\
         Allow: /docs\n\
         Allow: /models\n\
         Allow: /models.md\n\
         Allow: /llms.txt\n\
         Allow: /llms-full.txt\n\n\
         User-agent: OAI-SearchBot\n\
         Allow: /docs\n\
         Allow: /models\n\
         Allow: /models.md\n\
         Allow: /llms.txt\n\
         Allow: /llms-full.txt\n\n\
         User-agent: ClaudeBot\n\
         Allow: /docs\n\
         Allow: /models\n\
         Allow: /models.md\n\
         Allow: /llms.txt\n\
         Allow: /llms-full.txt\n\n\
         User-agent: PerplexityBot\n\
         Allow: /docs\n\
         Allow: /models\n\
         Allow: /models.md\n\
         Allow: /llms.txt\n\
         Allow: /llms-full.txt\n\n\
         User-agent: Google-Extended\n\
         Allow: /docs\n\
         Allow: /models\n\
         Allow: /models.md\n\
         Allow: /llms.txt\n\
         Allow: /llms-full.txt\n\n\
         Sitemap: {sitemap_url}\n"
    ))
}

/// 生成遵循 `llmstxt.org` 标准的大模型文档导航（`/llms.txt`）或单文件全量语料（`/llms-full.txt`）
pub async fn render_docs_llms_txt(
    state: &AppState,
    origin: &str,
    requested_lang: Option<&str>,
    full: bool,
) -> AppResult<String> {
    let lang_cfg = load_site_lang_settings(state).await?;
    let active_lang = requested_lang
        .and_then(normalize_doc_lang)
        .filter(|&c| c == lang_cfg.default_lang || lang_cfg.enable_multilingual)
        .unwrap_or(lang_cfg.default_lang);

    let docs = fetch_active_docs(state, active_lang).await?;
    let mut tree = build_tree(&docs, true);
    clean_tree_titles(&mut tree);

    let mut ordered_ids = Vec::new();
    collect_reachable_article_ids(&tree, &mut ordered_ids);
    let by_id: HashMap<i64, &PluginDoc> = docs.iter().map(|d| (d.id, d)).collect();
    let reachable_articles: Vec<&PluginDoc> = ordered_ids
        .iter()
        .filter_map(|id| by_id.get(id).copied())
        .collect();

    let site_name = site_brand_name(&lang_cfg.site);
    let summary = site_description(&lang_cfg.site, &site_name);
    let base_url = if origin.is_empty() {
        "https://api.example.com".to_string()
    } else {
        origin.trim_end_matches('/').to_string()
    };
    let error_href =
        find_error_codes_href(&reachable_articles, &by_id, active_lang, lang_cfg.default_lang);

    let mut out = String::with_capacity(if full { 65536 } else { 4096 });
    out.push_str(&format!("# {site_name} API Documentation\n\n"));
    out.push_str(&format!("> {summary}\n\n"));
    out.push_str(&format!(
        "- API Base URL: `{base_url}`\n\
         - Authentication: `Authorization: Bearer sk-your_token` (OpenAI / Unified), `x-api-key: sk-your_token` (Anthropic), `x-goog-api-key: sk-your_token` (Gemini)\n\
         - Full Single-File Corpus: {base_url}/llms-full.txt{}\n",
        if active_lang != lang_cfg.default_lang {
            format!("?lang={active_lang}")
        } else {
            String::new()
        }
    ));

    if lang_cfg.enable_multilingual && lang_cfg.enabled_langs.len() > 1 {
        let mut lang_links = Vec::new();
        for &code in &lang_cfg.enabled_langs {
            let suffix = if code == lang_cfg.default_lang {
                String::new()
            } else {
                format!("?lang={code}")
            };
            let file_name = if full { "llms-full.txt" } else { "llms.txt" };
            lang_links.push(format!("[{code}]({base_url}/{file_name}{suffix})"));
        }
        out.push_str(&format!("- Available Languages: {}\n", lang_links.join(", ")));
    }
    out.push('\n');

    if !full {
        append_llms_index_sections(
            &tree,
            &by_id,
            &origin,
            &error_href,
            active_lang,
            lang_cfg.default_lang,
            &mut out,
        );
        return Ok(out);
    }

    for doc in &reachable_articles {
        let title = strip_numeric_prefix(&doc.title);
        let path = canonical_article_path(doc, &by_id, active_lang, lang_cfg.default_lang);
        let raw = doc.content.as_deref().unwrap_or("");
        let body = apply_doc_vars_with_tree(
            raw,
            &origin,
            &error_href,
            &by_id,
            active_lang,
            lang_cfg.default_lang,
        );
        out.push_str("---\n\n");
        out.push_str(&format!("Source: {}\n\n", absolute_url(&origin, &format!("{path}.md"))));
        if body.trim_start().starts_with("# ") {
            out.push_str(body.trim());
        } else {
            out.push_str(&format!("# {title}\n\n{}", body.trim()));
        }
        out.push_str("\n\n");
    }

    Ok(out)
}

fn append_llms_index_sections(
    tree: &[DocTreeNode],
    by_id: &HashMap<i64, &PluginDoc>,
    origin: &str,
    error_href: &str,
    active_lang: &str,
    default_lang: &str,
    out: &mut String,
) {
    let mut root_articles = Vec::new();
    for node in tree {
        if node.is_dir {
            let mut section_items = Vec::new();
            collect_llms_dir_items(&node.children, by_id, origin, error_href, active_lang, default_lang, &mut section_items);
            if !section_items.is_empty() {
                out.push_str(&format!("## {}\n\n", node.title));
                for line in section_items {
                    out.push_str(&line);
                    out.push('\n');
                }
                out.push('\n');
            }
        } else if let Some(doc) = by_id.get(&node.id).copied() {
            root_articles.push(format_llms_article_bullet(
                doc,
                by_id,
                origin,
                error_href,
                active_lang,
                default_lang,
            ));
        }
    }
    if !root_articles.is_empty() {
        out.push_str("## General\n\n");
        for line in root_articles {
            out.push_str(&line);
            out.push('\n');
        }
        out.push('\n');
    }
}

fn collect_llms_dir_items(
    nodes: &[DocTreeNode],
    by_id: &HashMap<i64, &PluginDoc>,
    origin: &str,
    error_href: &str,
    active_lang: &str,
    default_lang: &str,
    out: &mut Vec<String>,
) {
    for node in nodes {
        if !node.is_dir {
            if let Some(doc) = by_id.get(&node.id).copied() {
                out.push(format_llms_article_bullet(
                    doc,
                    by_id,
                    origin,
                    error_href,
                    active_lang,
                    default_lang,
                ));
            }
        }
        if !node.children.is_empty() {
            collect_llms_dir_items(
                &node.children,
                by_id,
                origin,
                error_href,
                active_lang,
                default_lang,
                out,
            );
        }
    }
}

fn format_llms_article_bullet(
    doc: &PluginDoc,
    by_id: &HashMap<i64, &PluginDoc>,
    origin: &str,
    error_href: &str,
    active_lang: &str,
    default_lang: &str,
) -> String {
    let title = strip_numeric_prefix(&doc.title);
    let path = canonical_article_path(doc, by_id, active_lang, default_lang);
    let md_url = absolute_url(origin, &format!("{path}.md"));
    let body = apply_doc_vars_with_tree(
        doc.content.as_deref().unwrap_or(""),
        origin,
        error_href,
        by_id,
        active_lang,
        default_lang,
    );
    let desc = extract_markdown_summary(&body, &title);
    format!("- [{title}]({md_url}): {desc}")
}

// ─── HTML 语义渲染与前端模板壳注入 ───

pub(crate) async fn load_frontend_shell(state: &AppState) -> String {
    {
        let guard = FRONTEND_SHELL_CACHE.read().await;
        if let Some((ts, ref cached)) = *guard {
            if ts.elapsed() < Duration::from_secs(5) {
                return cached.clone();
            }
        }
    }

    let internal_url = std::env::var("FRONTEND_INTERNAL_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "http://frontend/index.html".to_string());

    let fetched = match state
        .http_client
        .get(&internal_url)
        .header("X-TB-SPA-Shell", "1")
        .timeout(Duration::from_millis(800))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp.text().await.ok(),
        _ => None,
    };

    let shell = match fetched.filter(|s| s.contains("<div id=\"root\">")) {
        Some(html) => html,
        None => {
            if let Ok(local_web) = tokio::fs::read_to_string("/srv/web/current/index.html").await {
                local_web
            } else if let Ok(local_dist) =
                tokio::fs::read_to_string("../frontend/dist/index.html").await
            {
                local_dist
            } else {
                standalone_fallback_shell()
            }
        }
    };

    let mut guard = FRONTEND_SHELL_CACHE.write().await;
    *guard = Some((Instant::now(), shell.clone()));
    shell
}

fn standalone_fallback_shell() -> String {
    "<!doctype html>\n<html lang=\"\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n    <title></title>\n  </head>\n  <body>\n    <div id=\"root\"></div>\n  </body>\n</html>"
        .to_string()
}

pub(crate) fn normalized_site_theme(raw: &str) -> &'static str {
    if raw.trim().eq_ignore_ascii_case("light") {
        "light"
    } else {
        "dark"
    }
}

/// 生成首屏绘制前同步执行的主题与 JS 环境探测内联脚本（`/docs` 与 `/models` 共用）：
/// - 有 `js_class` 时同步标记 `<html>` 类名，立即隐藏纯 HTML 爬虫壳（0 帧闪现）；
/// - 按站点默认主题 + `tokensbyte-theme-storage` 写入 `data-theme`，避免亮/暗首屏底色闪烁。
pub(crate) fn build_ssr_theme_bootstrap_script(
    script_id: &str,
    js_class: Option<&str>,
    default_theme: &str,
    enable_theme_toggle: bool,
) -> String {
    let dt = normalized_site_theme(default_theme);
    let js_stmt = js_class
        .map(|cls| format!("d.classList.add('{cls}');"))
        .unwrap_or_default();
    let toggle_flag = if enable_theme_toggle { "true" } else { "false" };
    format!(
        "<script id=\"{script_id}\">(function(){{var d=document.documentElement;{js_stmt}var t='{dt}';if({toggle_flag}){{try{{var r=localStorage.getItem('tokensbyte-theme-storage');if(r){{var s=(JSON.parse(r)||{{}}).state||{{}};var p=s.themePreference||s.themeMode;if(p==='light'||p==='dark'){{t=p;}}else if(p==='system'){{t=window.matchMedia&&window.matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light';}}}}}}catch(e){{}}}}d.setAttribute('data-theme',t);}})();</script>"
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn inject_into_shell(
    shell: &str,
    html_lang: &str,
    title: &str,
    extra_head: &str,
    ssr_body: &str,
    hydration_json: Option<&str>,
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
        nojs_nav_bg,
        nojs_nav_border,
        nojs_muted,
        nojs_group,
        nojs_link,
        nojs_code_bg,
        nojs_border,
        nojs_quote_bg,
    ) = if is_light_default {
        (
            "#f0f4f9", "#1f2937", "#ffffff", "#e4e4e7", "#4b5563", "#374151", "#2563eb",
            "#f4f4f5", "#d4d4d8", "#ffffff",
        )
    } else {
        (
            "#09090b", "#f4f4f5", "#141414", "#1f1f23", "#a1a1aa", "#d4d4d8", "#60a5fa",
            "#0d1117", "#27272a", "#18181b",
        )
    };

    // 启用 JS 的浏览器在首屏绘制前同步标记 html.docs-js 并写入 data-theme：
    // 1. 立即隐藏 #docs-ssr-shell（0 帧闪现纯 HTML 爬虫文档壳）；
    // 2. 同步匹配亮色(#f0f4f9) / 暗色(#000000) 首屏底色，杜绝亮/暗切换闪烁；
    // 3. 未执行 JS 的爬虫/AI 抓取器仍可完整读取并展示语义化目录与正文。
    let theme_script = build_ssr_theme_bootstrap_script(
        "docs-ssr-js",
        Some("docs-js"),
        default_theme,
        enable_theme_toggle,
    );
    let ssr_style = format!(
        "{theme_script}\n\
        <style id=\"docs-ssr-style\">\
        html.docs-js #docs-ssr-shell{{display:none!important}}\
        html.docs-js[data-theme=\"dark\"],html.docs-js[data-theme=\"dark\"] body{{background:#000000;color:#f4f4f5}}\
        html.docs-js[data-theme=\"light\"],html.docs-js[data-theme=\"light\"] body{{background:#f0f4f9;color:#1f2937}}\
        html:not(.docs-js) #docs-ssr-shell{{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;background:{nojs_bg};color:{nojs_fg};min-height:100vh;display:flex;line-height:1.65}}\
        html:not(.docs-js) #docs-ssr-shell ~ #root{{display:none}}\
        #docs-ssr-shell a{{color:{nojs_muted};text-decoration:none}}\
        #docs-ssr-shell a:hover,#docs-ssr-shell a[aria-current=\"page\"]{{color:{nojs_fg}}}\
        #docs-ssr-shell nav.docs-ssr-nav{{width:240px;flex-shrink:0;border-right:1px solid {nojs_nav_border};padding:16px 12px;background:{nojs_nav_bg}}}\
        #docs-ssr-shell .docs-ssr-brand{{font-weight:700;font-size:15px;color:{nojs_fg};padding:4px 8px 14px;border-bottom:1px solid {nojs_nav_border};margin-bottom:12px;display:block}}\
        #docs-ssr-shell .docs-ssr-group{{margin:10px 0 4px;padding:0 8px;font-size:12px;font-weight:600;color:{nojs_group}}}\
        #docs-ssr-shell .docs-ssr-link{{display:block;padding:5px 10px;font-size:13px;border-radius:6px}}\
        #docs-ssr-shell main{{flex:1;max-width:860px;margin:0 auto;padding:40px 28px 80px;overflow-x:hidden}}\
        #docs-ssr-shell article a{{color:{nojs_link};text-decoration:underline}}\
        #docs-ssr-shell pre{{background:{nojs_code_bg};border:1px solid {nojs_border};border-radius:10px;padding:14px 16px;overflow-x:auto;font-size:12.5px}}\
        #docs-ssr-shell code{{font-family:ui-monospace,SFMono-Regular,Menlo,Monaco,Consolas,monospace}}\
        #docs-ssr-shell table{{width:100%;border-collapse:collapse;margin:16px 0;font-size:13px}}\
        #docs-ssr-shell th,#docs-ssr-shell td{{border:1px solid {nojs_border};padding:8px 12px;text-align:left}}\
        #docs-ssr-shell blockquote{{border-left:3px solid {nojs_border};margin:16px 0;padding:8px 16px;background:{nojs_quote_bg};border-radius:0 6px 6px 0}}\
        #docs-ssr-shell .docs-ssr-pager{{display:flex;justify-content:space-between;gap:16px;margin-top:40px;padding-top:20px;border-top:1px solid {nojs_border}}}\
        @media(max-width:768px){{#docs-ssr-shell nav.docs-ssr-nav{{display:none}}}}\
        </style>"
    );

    let head_replacement = format!(
        "<title>{}</title>\n{}\n{}",
        esc(title),
        extra_head,
        ssr_style
    );
    if out.contains("<title></title>") {
        out = out.replacen("<title></title>", &head_replacement, 1);
    } else if let Some(head_close) = out.find("</head>") {
        out.insert_str(head_close, &format!("{head_replacement}\n"));
    }

    let mut body_injection = String::new();
    if !ssr_body.is_empty() {
        body_injection.push_str("<div id=\"docs-ssr-shell\">");
        body_injection.push_str(ssr_body);
        body_injection.push_str("</div>\n");
    }
    body_injection.push_str("<div id=\"root\"></div>");
    if let Some(json_str) = hydration_json {
        body_injection.push_str("\n<script id=\"__TB_DOCS_DATA__\" type=\"application/json\">");
        body_injection.push_str(&escape_json_for_script(json_str));
        body_injection.push_str("</script>");
    }

    if out.contains("<div id=\"root\"></div>") {
        out = out.replacen("<div id=\"root\"></div>", &body_injection, 1);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_ssr_docs_body(
    site_name: &str,
    tree: &[DocTreeNode],
    current_doc: &PluginDoc,
    clean_title: &str,
    rendered_md: &str,
    canonical_path: &str,
    active_lang: &str,
    default_lang: &str,
    reachable_articles: &[&PluginDoc],
    by_id: &HashMap<i64, &PluginDoc>,
) -> String {
    let prefix = docs_lang_prefix(active_lang, default_lang);
    let mut nav = String::with_capacity(4096);
    nav.push_str("<nav class=\"docs-ssr-nav\" aria-label=\"API Documentation\">");
    nav.push_str(&format!(
        "<a class=\"docs-ssr-brand\" href=\"{}\">{}</a>",
        esc(&prefix),
        esc(site_name)
    ));
    render_ssr_nav_nodes(tree, None, &prefix, current_doc.id, &mut nav);
    nav.push_str("</nav>");

    let article_html = render_docs_markdown_to_html(rendered_md, clean_title);
    let cur_idx = reachable_articles
        .iter()
        .position(|d| d.id == current_doc.id);
    let prev_doc = cur_idx.and_then(|i| if i > 0 { reachable_articles.get(i - 1).copied() } else { None });
    let next_doc = cur_idx.and_then(|i| reachable_articles.get(i + 1).copied());

    let mut pager = String::new();
    if prev_doc.is_some() || next_doc.is_some() {
        pager.push_str("<nav class=\"docs-ssr-pager\" aria-label=\"Pagination\">");
        if let Some(prev) = prev_doc {
            let p_href = canonical_article_path(prev, by_id, active_lang, default_lang);
            let p_title = strip_numeric_prefix(&prev.title);
            pager.push_str(&format!(
                "<a rel=\"prev\" href=\"{}\">← {}</a>",
                esc(&p_href),
                esc(&p_title)
            ));
        } else {
            pager.push_str("<span></span>");
        }
        if let Some(next) = next_doc {
            let n_href = canonical_article_path(next, by_id, active_lang, default_lang);
            let n_title = strip_numeric_prefix(&next.title);
            pager.push_str(&format!(
                "<a rel=\"next\" href=\"{}\">{} →</a>",
                esc(&n_href),
                esc(&n_title)
            ));
        }
        pager.push_str("</nav>");
    }

    let md_href = format!("{canonical_path}.md");
    format!(
        "{nav}<main><article>{article_html}<p style=\"margin-top:24px;font-size:12px;opacity:0.7\"><a href=\"{}\" type=\"text/markdown\">Raw Markdown (.md)</a> · <a href=\"/llms.txt\">llms.txt</a></p>{pager}</article></main>",
        esc(&md_href)
    )
}

fn render_ssr_nav_nodes(
    nodes: &[DocTreeNode],
    parent_slug: Option<&str>,
    prefix: &str,
    current_id: i64,
    out: &mut String,
) {
    for node in nodes {
        if node.is_dir {
            out.push_str(&format!(
                "<div class=\"docs-ssr-group\">{}</div>",
                esc(&node.title)
            ));
            let dir_slug = node.slug.as_deref().map(str::trim).filter(|s| !s.is_empty());
            render_ssr_nav_nodes(&node.children, dir_slug, prefix, current_id, out);
        } else {
            let leaf = encode_uri_seg(&tree_node_leaf_slug(node));
            let href = match parent_slug {
                Some(dir) => format!("{prefix}/{}/{leaf}", encode_uri_seg(dir)),
                None => format!("{prefix}/{leaf}"),
            };
            let aria = if node.id == current_id {
                " aria-current=\"page\""
            } else {
                ""
            };
            out.push_str(&format!(
                "<a class=\"docs-ssr-link\" href=\"{}\"{aria}>{}</a>",
                esc(&href),
                esc(&node.title)
            ));
        }
    }
}

fn sanitize_md_url<'a>(url: CowStr<'a>, allow_raster_data: bool) -> CowStr<'a> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return CowStr::Borrowed("#");
    }
    let normalized: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_control() && !c.is_ascii_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    let allowed = normalized.starts_with("https://")
        || normalized.starts_with("http://")
        || normalized.starts_with("mailto:")
        || normalized.starts_with('#')
        || (normalized.starts_with('/') && !normalized.starts_with("//"))
        || (allow_raster_data
            && (normalized.starts_with("data:image/png;base64,")
                || normalized.starts_with("data:image/jpeg;base64,")
                || normalized.starts_with("data:image/gif;base64,")
                || normalized.starts_with("data:image/webp;base64,")))
        || (!normalized.starts_with("//")
            && !normalized
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("")
                .contains(':'));
    if allowed {
        url
    } else {
        CowStr::Borrowed("#")
    }
}

/// 将文档 Markdown（含 `:::tabs`、`:::cards`、`:::steps` 及 `[!NOTE]` 等扩展语法）转换为完整语义 HTML
pub fn render_docs_markdown_to_html(markdown: &str, fallback_h1: &str) -> String {
    let preprocessed = preprocess_custom_containers(markdown);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    // 阻断 Markdown 原始 HTML 透传与危险协议链接（仅保留安全换行 <br />），防存储型 XSS
    let parser = Parser::new_ext(&preprocessed, options).map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => {
            let t = raw.trim().to_ascii_lowercase();
            if t == "<br>" || t == "<br/>" || t == "<br />" {
                Event::InlineHtml(CowStr::Borrowed("<br />"))
            } else {
                Event::Text(raw)
            }
        }
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: sanitize_md_url(dest_url, false),
            title,
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: sanitize_md_url(dest_url, true),
            title,
            id,
        }),
        other => other,
    });
    let mut raw_html = String::new();
    html::push_html(&mut raw_html, parser);
    let anchored = inject_heading_anchors(&raw_html);
    if anchored.contains("<h1") {
        anchored
    } else {
        format!(
            "<h1 id=\"{}\">{}</h1>\n{}",
            slugify_heading(fallback_h1),
            esc(fallback_h1),
            anchored
        )
    }
}

fn preprocess_custom_containers(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len() + 256);
    let mut state: Option<&str> = None;
    let mut buf: Vec<&str> = Vec::new();

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(":::") {
            if let Some(kind) = state.take() {
                flush_container_block(kind, &buf, &mut out);
                buf.clear();
            } else {
                let kind = trimmed.trim_start_matches(':').trim();
                if matches!(kind, "tabs" | "cards" | "steps") {
                    state = Some(match kind {
                        "tabs" => "tabs",
                        "cards" => "cards",
                        _ => "steps",
                    });
                }
            }
            continue;
        }

        if state.is_some() {
            buf.push(line);
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }

    if let Some(kind) = state {
        flush_container_block(kind, &buf, &mut out);
    }
    out
}

fn flush_container_block(kind: &str, lines: &[&str], out: &mut String) {
    match kind {
        "tabs" => {
            // 将所有 Tab 面板完整展开为语义化子标题，确保爬虫与大模型同时读取 cURL / Python / Node.js 全部示例
            for line in lines {
                let trimmed = line.trim();
                if let Some(tab_title) = trimmed.strip_prefix("===") {
                    let t = tab_title.trim();
                    if !t.is_empty() {
                        out.push_str(&format!("\n#### {t}\n\n"));
                        continue;
                    }
                }
                out.push_str(line);
                out.push('\n');
            }
        }
        "cards" => {
            for line in lines {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("###") {
                    let clean_title = if let Some(idx) = rest.find("{icon:") {
                        let end = rest[idx..].find('}').map(|e| idx + e + 1).unwrap_or(rest.len());
                        format!("{}{}", &rest[..idx], &rest[end..])
                    } else {
                        rest.to_string()
                    };
                    out.push_str(&format!("\n### {}\n", clean_title.trim()));
                } else {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        _ => {
            for line in lines {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
}

pub fn slugify_heading(text: &str) -> String {
    let filtered: String = text
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || c.is_whitespace())
        .collect();
    let parts: Vec<&str> = filtered.split_whitespace().collect();
    if parts.is_empty() {
        "section".to_string()
    } else {
        parts.join("-")
    }
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn inject_heading_anchors(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + 256);
    let mut rest = html;
    while let Some(pos) = rest.find("<h") {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        if rest.len() >= 4
            && (rest.starts_with("<h1>") || rest.starts_with("<h2>") || rest.starts_with("<h3>"))
        {
            let tag = &rest[1..3];
            let close = format!("</{tag}>");
            if let Some(end_idx) = rest.find(&close) {
                let inner = &rest[4..end_idx];
                let anchor = slugify_heading(&strip_html_tags(inner));
                out.push_str(&format!("<{tag} id=\"{anchor}\">{inner}{close}"));
                rest = &rest[end_idx + close.len()..];
                continue;
            }
        }
        out.push('<');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

#[allow(clippy::too_many_arguments)]
fn build_article_json_ld(
    doc: &PluginDoc,
    by_id: &HashMap<i64, &PluginDoc>,
    origin: &str,
    canonical_url: &str,
    clean_title: &str,
    description: &str,
    active_lang: &str,
    default_lang: &str,
    site: &SiteSettings,
) -> serde_json::Value {
    let site_name = site_brand_name(site);
    let publisher_url = {
        let logo_link = site.logo_title_url.trim();
        if logo_link.starts_with("http://") || logo_link.starts_with("https://") {
            logo_link.to_string()
        } else if !origin.is_empty() {
            origin.to_string()
        } else {
            "/docs".to_string()
        }
    };

    let docs_home = absolute_url(origin, &docs_lang_prefix(active_lang, default_lang));
    let mut breadcrumb_items = vec![json!({
        "@type": "ListItem",
        "position": 1,
        "name": localized_doc_label(active_lang),
        "item": docs_home,
    })];

    let mut pos: i64 = 2;
    if let Some(parent) = doc.parent_id.and_then(|pid| by_id.get(&pid)).copied() {
        breadcrumb_items.push(json!({
            "@type": "ListItem",
            "position": pos,
            "name": strip_numeric_prefix(&parent.title),
        }));
        pos += 1;
    }
    breadcrumb_items.push(json!({
        "@type": "ListItem",
        "position": pos,
        "name": clean_title,
        "item": canonical_url,
    }));

    let mut article = json!({
        "@type": "TechArticle",
        "headline": clean_title,
        "description": description,
        "inLanguage": hreflang_for_code(active_lang),
        "url": canonical_url,
        "mainEntityOfPage": {
            "@type": "WebPage",
            "@id": canonical_url,
        },
        "publisher": {
            "@type": "Organization",
            "name": site_name,
            "url": publisher_url,
        },
    });
    if let Some(dt) = doc.updated_at.to_utc() {
        article["dateModified"] = json!(dt.to_rfc3339());
    }
    if let Some(dt) = doc.created_at.to_utc() {
        article["datePublished"] = json!(dt.to_rfc3339());
    }

    json!({
        "@context": "https://schema.org",
        "@graph": [
            article,
            {
                "@type": "BreadcrumbList",
                "itemListElement": breadcrumb_items,
            }
        ]
    })
}

pub(crate) fn render_themed_not_found_html(
    site: &SiteSettings,
    active_lang: &str,
    script_id: &str,
    title_html: &str,
    heading: &str,
    back_href: &str,
    back_label_html: &str,
) -> Response {
    let html_lang = hreflang_for_code(active_lang);
    let default_theme = normalized_site_theme(&site.default_theme);
    let theme_script = build_ssr_theme_bootstrap_script(
        script_id,
        None,
        &site.default_theme,
        site.enable_theme_toggle,
    );
    let html = format!(
        "<!doctype html>\n\
         <html lang=\"{html_lang}\" data-theme=\"{default_theme}\">\n\
         <head>\n\
           <meta charset=\"utf-8\">\n\
           <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
           <meta name=\"robots\" content=\"noindex, nofollow\">\n\
           <title>{title_html}</title>\n\
           {theme_script}\n\
           <style>\
           body{{margin:0;background:#000000;color:#f4f4f5;font-family:-apple-system,BlinkMacSystemFont,sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;flex-direction:column;gap:14px}}\
           a{{color:#e4e4e7;text-decoration:none;border:1px solid #27272a;padding:8px 16px;border-radius:8px}}\
           a:hover{{background:#18181b}}\
           html[data-theme=\"light\"] body{{background:#f0f4f9;color:#1f2937}}\
           html[data-theme=\"light\"] a{{color:#1f2937;border-color:#d4d4d8;background:#ffffff}}\
           html[data-theme=\"light\"] a:hover{{background:#f4f4f5}}\
           </style>\n\
         </head>\n\
         <body>\n\
           <h1 style=\"font-size:20px;margin:0\">{heading}</h1>\n\
           <a href=\"{back_href}\">{back_label_html}</a>\n\
         </body>\n\
         </html>"
    );
    (StatusCode::NOT_FOUND, Html(html)).into_response()
}

fn render_not_found_html(site: &SiteSettings, active_lang: &str) -> Response {
    let site_name = site_brand_name(site);
    render_themed_not_found_html(
        site,
        active_lang,
        "docs-ssr-js",
        &format!("404 - {}", esc(&site_name)),
        "404 · Document Not Found",
        "/docs",
        "← API Documentation",
    )
}

pub fn extract_markdown_summary(markdown: &str, fallback: &str) -> String {
    let mut in_fence = false;
    for raw_line in markdown.lines() {
        let line = raw_line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence
            || line.is_empty()
            || line.starts_with('#')
            || line.starts_with(":::")
            || line.starts_with("===")
            || line.starts_with('|')
            || line.starts_with("---")
            || line.starts_with("> [!")
        {
            continue;
        }
        let cleaned = strip_inline_markdown(line);
        if cleaned.chars().count() >= 6 {
            return truncate_chars(&cleaned, 155);
        }
    }
    truncate_chars(fallback, 155)
}

fn strip_inline_markdown(line: &str) -> String {
    let stripped = line
        .trim_start_matches(['>', '*', '-', ' '])
        .replace(['`', '*'], "");
    // 将 `[文本](链接)` 降维为纯 `文本`
    let mut out = String::with_capacity(stripped.len());
    let mut rest = stripped.as_str();
    while let Some(open_b) = rest.find('[') {
        out.push_str(&rest[..open_b]);
        let after_open = &rest[open_b + 1..];
        if let Some(close_b) = after_open.find("](") {
            let label = &after_open[..close_b];
            let after_paren = &after_open[close_b + 2..];
            if let Some(close_p) = after_paren.find(')') {
                out.push_str(label);
                rest = &after_paren[close_p + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after_open;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let taken: String = text.chars().take(max_chars).collect();
    format!("{}…", taken.trim_end())
}

fn site_brand_name(site: &SiteSettings) -> String {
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

fn site_description(site: &SiteSettings, brand: &str) -> String {
    for candidate in [&site.description, &site.intro] {
        let t = candidate.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    format!("{brand} Unified LLM, Image, Video & Multimodal API Gateway Documentation.")
}

fn localized_doc_label(lang: &str) -> &'static str {
    match lang {
        "zh" => "API 文档",
        "zh-TW" => "API 文件",
        "en" => "API Docs",
        "ja" => "API ドキュメント",
        "ko" => "API 문서",
        "vi" => "Tài liệu API",
        "th" => "เอกสาร API",
        "ms" => "Dokumentasi API",
        "fr" => "Documentation API",
        "de" => "API-Dokumentation",
        "es" => "Documentación de API",
        "pt" => "Documentação da API",
        "ru" => "Документация API",
        "ar" => "وثائق API",
        _ => "API Docs",
    }
}

fn absolute_url(origin: &str, path: &str) -> String {
    let base = origin.trim_end_matches('/');
    if base.is_empty() || path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!("{base}{path}")
    }
}

fn escape_json_for_script(raw_json: &str) -> String {
    raw_json
        .replace("</", "<\\/")
        .replace("<!--", "<\\!--")
}

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
