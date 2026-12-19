/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! DocsApi plugin — API docs manager + seeded markdown under `default_docs/`.

pub mod default_docs;
pub mod seo;

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post, put},
    Json, Router,
};
use std::sync::Arc;

macro_rules! zh_doc_with_err {
    ($file:literal) => {
        concat!(
            include_str!(concat!("default_docs/zh/", $file)),
            "\n\n",
            include_str!("default_docs/zh/common-errors.md")
        )
    };
}

use crate::{
    auth,
    error::{AppError, AppResult},
    time_system::DbTs,
    AppState,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, Pool, Postgres};

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct PluginDoc {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub title: String,
    pub content: Option<String>,
    pub is_dir: i64,
    pub sort_order: i64,
    pub is_active: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    pub slug: Option<String>,
    pub category_id: Option<i64>,
    /// 1 = 系统内置预设（重置初始化时覆盖）；0 = 管理员手动添加（重置时保留）
    pub is_preset: i64,
    /// 1 = 用户端 API 教程默认展开该目录；0 = 默认收起。文章节点忽略。
    pub default_expanded: i64,
    /// 文章自定义路由别名开关：0 = 默认优先使用预设语义 slug（如 chat），自建文章回退 docXXXX；1 = 按 custom_slug 展示。目录忽略。
    pub custom_slug_enabled: i64,
    /// 文章独立英文路由别名（覆盖默认 slug / docXXXX）
    pub custom_slug: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct DocTreeNode {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub title: String,
    pub is_dir: bool,
    pub sort_order: i64,
    pub is_active: bool,
    pub slug: Option<String>,
    pub category_id: Option<i64>,
    pub is_preset: bool,
    pub default_expanded: bool,
    pub custom_slug_enabled: bool,
    pub custom_slug: String,
    pub children: Vec<DocTreeNode>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct TranslationInput {
    pub title: String,
    pub content: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDocReq {
    pub parent_id: Option<i64>,
    pub title: String,
    pub content: Option<String>,
    pub is_dir: i64,
    pub sort_order: i64,
    pub is_active: i64,
    pub slug: Option<String>,
    pub custom_slug_enabled: Option<i64>,
    pub custom_slug: Option<String>,
    pub category_id: Option<i64>,
    pub translations: Option<std::collections::HashMap<String, TranslationInput>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDocReq {
    pub parent_id: Option<i64>,
    pub title: String,
    pub content: Option<String>,
    pub sort_order: i64,
    pub is_active: i64,
    pub slug: Option<String>,
    pub custom_slug_enabled: Option<i64>,
    pub custom_slug: Option<String>,
    pub category_id: Option<i64>,
    pub translations: Option<std::collections::HashMap<String, TranslationInput>>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct DocTranslation {
    pub lang: String,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DocDetailResp {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub title: String,
    pub content: Option<String>,
    pub is_dir: i64,
    pub sort_order: i64,
    pub is_active: i64,
    pub created_at: String,
    pub updated_at: String,
    pub slug: Option<String>,
    pub custom_slug_enabled: i64,
    pub custom_slug: String,
    pub category_id: Option<i64>,
    pub is_preset: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translations: Option<std::collections::HashMap<String, TranslationInput>>,
}

#[derive(Debug, Deserialize)]
pub struct DocQuery {
    pub lang: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TranslateReq {
    pub text: String,
    pub to_lang: String,
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/docs", get(list_docs_admin).post(create_doc))
        .route("/docs/import-default", post(import_default_docs))
        .route("/docs/clear-all", post(clear_all_docs))
        .route("/docs/translate", post(translate_content))
        .route("/docs/images", post(upload_doc_image))
        .route(
            "/docs/{id}",
            get(get_doc_detail).put(update_doc).delete(delete_doc),
        )
        .route(
            "/docs/{id}/default-expanded",
            put(set_doc_default_expanded),
        )
}

pub(crate) const DOCS_PLUGIN: &str = "docs_api";
const STORAGE_REQUIRED: &str = "请配置站点存储才可以上传图片";

/// 文档插图上传到站点存储 `plugins/docs_api/images/`。
async fn upload_doc_image(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    mut multipart: axum::extract::Multipart,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;
    let store = crate::api::plugins::site_store_for_plugin(&state, DOCS_PLUGIN)
        .await
        .ok_or_else(|| AppError::BadRequest(STORAGE_REQUIRED.to_string()))?;

    let mut file: Option<(Vec<u8>, String, String)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::BadRequest("读取上传内容失败".to_string()))?
    {
        if field.name() == Some("file") {
            let mime = field.content_type().unwrap_or("").to_string();
            let name = field.file_name().unwrap_or("").to_string();
            let data = field
                .bytes()
                .await
                .map_err(|_| AppError::BadRequest("读取文件失败".to_string()))?;
            file = Some((data.to_vec(), mime, name));
        }
    }

    let (data, mime, _name) =
        file.ok_or_else(|| AppError::BadRequest("请选择要上传的图片".to_string()))?;
    if !mime.starts_with("image/") {
        return Err(AppError::BadRequest("只支持上传图片格式的文件".to_string()));
    }
    if data.len() > 5 * 1024 * 1024 {
        return Err(AppError::BadRequest("图片大小不能超过 5MB".to_string()));
    }

    let (ext, content_type) = crate::services::object_store::sniff_safe_upload_image(&data, false, true)
        .map_err(|msg| AppError::BadRequest(msg.to_string()))?;
    let object_key = store.full_key(&format!("images/{}.{}", uuid::Uuid::new_v4().simple(), ext));
    let file_url = store
        .upload_file(&object_key, data, content_type, None)
        .await
        .map_err(|e| {
            tracing::warn!("文档图片上传失败 {}: {}", object_key, e);
            AppError::Internal("图片上传失败，请稍后重试".to_string())
        })?;

    Ok(Json(json!({
        "file_url": file_url,
        "object_key": object_key,
    })))
}

const DOC_TREE_COLS: &str = "id, parent_id, title, NULL::text AS content, is_dir, sort_order, is_active, created_at, updated_at, slug, category_id, is_preset, default_expanded, custom_slug_enabled, custom_slug";
const DOC_TREE_JOIN_COLS: &str = "p.id, p.parent_id, p.is_dir, p.sort_order, p.is_active, p.slug, p.created_at, p.updated_at, p.category_id, p.is_preset, p.default_expanded, p.custom_slug_enabled, p.custom_slug";

/// 管理员：获取完整的文档树形结构（包含禁用的）
async fn list_docs_admin(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    let docs: Vec<PluginDoc> = sqlx::query_as(&state.db.format_query(&format!(
        "SELECT {DOC_TREE_COLS} FROM plugin_docs ORDER BY sort_order ASC, id ASC"
    )))
    .fetch_all(&state.db.pool)
    .await?;

    let tree = build_tree(&docs, false);
    Ok(Json(json!({ "tree": tree })))
}

/// 校验公开 API 文档访问权限（插件开关、免登录访问开关、用户等级权限）
pub(crate) async fn verify_public_docs_access(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> AppResult<()> {
    let plugin_row: Option<(i64, String)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT is_enabled, allowed_levels FROM plugins WHERE name = 'docs_api'"),
    )
    .fetch_optional(&state.db.pool)
    .await?;

    let (is_enabled, allowed_levels) =
        plugin_row.unwrap_or_else(|| (0, "all".to_string()));

    if is_enabled == 0 {
        return Err(AppError::BadRequest(
            "站点文档插件已关闭，请联系管理员开启。".to_string(),
        ));
    }

    let configs = crate::api::plugins::manager::load_plugin_configs_pub(state, DOCS_PLUGIN)
        .await
        .unwrap_or_default();
    let allow_guest = configs
        .get("mp_allow_guest")
        .map(String::as_str)
        .unwrap_or("true")
        == "true";

    let mut claims = None;
    if let Some(auth_header) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(token) = auth_header.strip_prefix("Bearer ") {
            if let Ok(c) = crate::auth::validate_token(token, &state.config.jwt_secret) {
                if crate::middleware::verify_claims_active(&state, &c)
                    .await
                    .unwrap_or(false)
                {
                    claims = Some(c);
                }
            }
        }
    }

    if !allow_guest && claims.is_none() {
        return Err(AppError::Unauthorized);
    }

    if allowed_levels != "all" {
        if let Some(c) = claims {
            let user_info: Option<(String, String, Option<i64>)> = sqlx::query_as(
                &state.db.format_query(
                    "SELECT u.role, u.user_group, ul.id as level_id \
                     FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
                     WHERE u.id = ?",
                ),
            )
            .bind(&c.sub)
            .fetch_optional(&state.db.pool)
            .await?;

            let (role, user_group, user_level_id) =
                user_info.unwrap_or_else(|| ("user".to_string(), "default".to_string(), Some(0)));
            if role != "admin" {
                let allowed: Vec<&str> = allowed_levels.split(',').collect();
                let level_id_str = user_level_id.unwrap_or(0).to_string();
                if !allowed.contains(&user_group.as_str())
                    && !allowed.contains(&level_id_str.as_str())
                {
                    return Err(AppError::Forbidden(
                        "您当前的用户等级无权访问 API 文档".to_string(),
                    ));
                }
            }
        } else {
            // 已限定允许访问的用户等级时，必须登录鉴权（与 seo.rs 口径一致，禁止摘掉 Token 匿名绕过等级限制）
            return Err(AppError::Unauthorized);
        }
    }

    Ok(())
}

/// 公开接口：获取所有启用的文档树形结构（前台使用，无需管理员鉴权）
pub async fn list_docs_public(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<DocQuery>,
) -> AppResult<Json<serde_json::Value>> {
    verify_public_docs_access(&state, &headers).await?;

    let lang = query
        .lang
        .as_deref()
        .and_then(seo::normalize_doc_lang)
        .filter(|&l| l != "zh");

    let docs: Vec<PluginDoc> = if let Some(l) = lang {
        if l == "zh-TW" {
            sqlx::query_as(&state.db.format_query(&format!(
                "SELECT {DOC_TREE_JOIN_COLS}, COALESCE(NULLIF(i.title, ''), p.title) AS title, NULL::text AS content \
                 FROM plugin_docs p \
                 LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
                 WHERE p.is_active = 1 \
                 ORDER BY p.sort_order ASC, p.id ASC"
            )))
            .bind(l)
            .fetch_all(&state.db.pool)
            .await?
        } else {
            sqlx::query_as(&state.db.format_query(&format!(
                "SELECT {DOC_TREE_JOIN_COLS}, COALESCE(NULLIF(i.title, ''), NULLIF(i_en.title, ''), p.title) AS title, NULL::text AS content \
                 FROM plugin_docs p \
                 LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
                 LEFT JOIN plugin_docs_intl i_en ON i_en.doc_id = p.id AND i_en.lang = 'en' \
                 WHERE p.is_active = 1 \
                 ORDER BY p.sort_order ASC, p.id ASC"
            )))
            .bind(l)
            .fetch_all(&state.db.pool)
            .await?
        }
    } else {
        sqlx::query_as(&state.db.format_query(&format!(
            "SELECT {DOC_TREE_COLS} FROM plugin_docs WHERE is_active = 1 ORDER BY sort_order ASC, id ASC"
        )))
        .fetch_all(&state.db.pool)
        .await?
    };

    let tree = build_tree(&docs, true);
    Ok(Json(json!({ "tree": tree })))
}

/// 公开接口：获取指定文章的详情内容（校验节点及所有父级目录均为启用状态）
pub async fn get_doc_detail_public(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<DocQuery>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    verify_public_docs_access(&state, &headers).await?;

    let lang = query
        .lang
        .as_deref()
        .and_then(seo::normalize_doc_lang)
        .filter(|&l| l != "zh");

    let doc: Option<PluginDoc> = if let Some(l) = lang {
        if l == "zh-TW" {
            sqlx::query_as(
                &state.db.format_query(
                    "SELECT p.id, p.parent_id, p.is_dir, p.sort_order, p.is_active, p.slug, p.created_at, p.updated_at, p.category_id, p.is_preset, p.default_expanded, p.custom_slug_enabled, p.custom_slug, \
                     COALESCE(NULLIF(i.title, ''), p.title) AS title, \
                     COALESCE(NULLIF(i.content, ''), p.content) AS content \
                     FROM plugin_docs p \
                     LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
                     WHERE p.id = ? AND p.is_active = 1 AND p.is_dir = 0"
                )
            )
            .bind(l)
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?
        } else {
            sqlx::query_as(
                &state.db.format_query(
                    "SELECT p.id, p.parent_id, p.is_dir, p.sort_order, p.is_active, p.slug, p.created_at, p.updated_at, p.category_id, p.is_preset, p.default_expanded, p.custom_slug_enabled, p.custom_slug, \
                     COALESCE(NULLIF(i.title, ''), NULLIF(i_en.title, ''), p.title) AS title, \
                     COALESCE(NULLIF(i.content, ''), NULLIF(i_en.content, ''), p.content) AS content \
                     FROM plugin_docs p \
                     LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
                     LEFT JOIN plugin_docs_intl i_en ON i_en.doc_id = p.id AND i_en.lang = 'en' \
                     WHERE p.id = ? AND p.is_active = 1 AND p.is_dir = 0"
                )
            )
            .bind(l)
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?
        }
    } else {
        sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM plugin_docs WHERE id = ? AND is_active = 1 AND is_dir = 0"),
        )
        .bind(id)
        .fetch_optional(&state.db.pool)
        .await?
    };

    let Some(doc) = doc else {
        return Err(AppError::NotFound("文档未找到或已隐藏".to_string()));
    };

    // 沿父链向上校验所有父级目录均处于启用状态
    let mut current_parent = doc.parent_id;
    let mut visited = std::collections::HashSet::new();
    while let Some(pid) = current_parent {
        if !visited.insert(pid) {
            break;
        }
        let parent_row: Option<(Option<i64>, i64)> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT parent_id, is_active FROM plugin_docs WHERE id = ?"),
        )
        .bind(pid)
        .fetch_optional(&state.db.pool)
        .await?;

        let Some((next_pid, parent_active)) = parent_row else {
            return Err(AppError::NotFound("文档所属目录不存在".to_string()));
        };
        if parent_active == 0 {
            return Err(AppError::NotFound("文档所属目录已隐藏".to_string()));
        }
        current_parent = next_pid;
    }

    Ok(Json(json!({
        "doc": DocDetailResp {
            id: doc.id,
            parent_id: doc.parent_id,
            title: doc.title,
            content: doc.content,
            is_dir: doc.is_dir,
            sort_order: doc.sort_order,
            is_active: doc.is_active,
            created_at: doc.created_at.into_string(),
            updated_at: doc.updated_at.into_string(),
            slug: doc.slug,
            custom_slug_enabled: if doc.is_dir == 0 { doc.custom_slug_enabled } else { 0 },
            custom_slug: if doc.is_dir == 0 { doc.custom_slug } else { String::new() },
            category_id: doc.category_id,
            is_preset: doc.is_preset,
            translations: None,
        }
    })))
}

/// 获取指定文章的详情内容（管理端使用，附带多语言翻译字典）
pub async fn get_doc_detail(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<DocQuery>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    let lang = query
        .lang
        .as_deref()
        .and_then(seo::normalize_doc_lang)
        .filter(|&l| l != "zh");

    let doc: Option<PluginDoc> = if let Some(l) = lang {
        if l == "zh-TW" {
            sqlx::query_as(
                &state.db.format_query(
                    "SELECT p.id, p.parent_id, p.is_dir, p.sort_order, p.is_active, p.slug, p.created_at, p.updated_at, p.category_id, p.is_preset, p.default_expanded, p.custom_slug_enabled, p.custom_slug, \
                     COALESCE(NULLIF(i.title, ''), p.title) AS title, \
                     COALESCE(NULLIF(i.content, ''), p.content) AS content \
                     FROM plugin_docs p \
                     LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
                     WHERE p.id = ?"
                )
            )
            .bind(l)
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?
        } else {
            sqlx::query_as(
                &state.db.format_query(
                    "SELECT p.id, p.parent_id, p.is_dir, p.sort_order, p.is_active, p.slug, p.created_at, p.updated_at, p.category_id, p.is_preset, p.default_expanded, p.custom_slug_enabled, p.custom_slug, \
                     COALESCE(NULLIF(i.title, ''), NULLIF(i_en.title, ''), p.title) AS title, \
                     COALESCE(NULLIF(i.content, ''), NULLIF(i_en.content, ''), p.content) AS content \
                     FROM plugin_docs p \
                     LEFT JOIN plugin_docs_intl i ON i.doc_id = p.id AND i.lang = ? \
                     LEFT JOIN plugin_docs_intl i_en ON i_en.doc_id = p.id AND i_en.lang = 'en' \
                     WHERE p.id = ?"
                )
            )
            .bind(l)
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?
        }
    } else {
        sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM plugin_docs WHERE id = ?"),
        )
        .bind(id)
        .fetch_optional(&state.db.pool)
        .await?
    };

    let doc = match doc {
        Some(d) => d,
        None => return Err(AppError::NotFound("文档未找到".to_string())),
    };

    // If lang is not specified, we also return translations (useful for admin page)
    let translations = if lang.is_none() {
        let trans_list: Vec<DocTranslation> =
            sqlx::query_as(&state.db.format_query(
                "SELECT lang, title, content FROM plugin_docs_intl WHERE doc_id = ?",
            ))
            .bind(id)
            .fetch_all(&state.db.pool)
            .await?;

        let mut map = std::collections::HashMap::new();
        for t in trans_list {
            map.insert(
                t.lang,
                TranslationInput {
                    title: t.title,
                    content: Some(t.content),
                },
            );
        }
        Some(map)
    } else {
        None
    };

    Ok(Json(json!({
        "doc": DocDetailResp {
            id: doc.id,
            parent_id: doc.parent_id,
            title: doc.title,
            content: doc.content,
            is_dir: doc.is_dir,
            sort_order: doc.sort_order,
            is_active: doc.is_active,
            created_at: doc.created_at.into_string(),
            updated_at: doc.updated_at.into_string(),
            slug: doc.slug,
            custom_slug_enabled: if doc.is_dir == 0 { doc.custom_slug_enabled } else { 0 },
            custom_slug: if doc.is_dir == 0 { doc.custom_slug } else { String::new() },
            category_id: doc.category_id,
            is_preset: doc.is_preset,
            translations,
        }
    })))
}

fn validate_dir_slug(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("目录路由别名不能为空".to_string()));
    }
    if trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::BadRequest(
            "目录路由别名仅支持英文字母、数字、连字符(-)与下划线(_)，且长度不超过 128 个字符"
                .to_string(),
        ));
    }
    if seo::is_reserved_lang_slug(trimmed) {
        return Err(AppError::BadRequest(
            "目录路由别名不能使用保留的多语言前缀（如 zh、en、ja 等）".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_article_custom_slug(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(
            "开启文章路由别名时请填写英文路由别名".to_string(),
        ));
    }
    if trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::BadRequest(
            "文章路由别名仅支持英文字母、数字、连字符(-)与下划线(_)，且长度不超过 128 个字符"
                .to_string(),
        ));
    }
    let is_pure_digits = trimmed.chars().all(|c| c.is_ascii_digit());
    let is_reserved_doc_id = trimmed.len() >= 7
        && trimmed[..3].eq_ignore_ascii_case("doc")
        && trimmed[3..].chars().all(|c| c.is_ascii_digit());
    if is_pure_digits || is_reserved_doc_id || seo::is_reserved_lang_slug(trimmed) {
        return Err(AppError::BadRequest(
            "文章路由别名不能使用纯数字、站点默认 docXXXX 格式或保留语言代码".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// 管理员：新建文档/分类
async fn create_doc(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<CreateDocReq>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    let is_dir: i64 = if payload.is_dir == 0 { 0 } else { 1 };
    let slug = if is_dir == 1 {
        validate_dir_slug(&payload.slug.unwrap_or_default())?
    } else {
        payload.slug.unwrap_or_default().trim().to_string()
    };
    let (custom_slug_enabled, custom_slug): (i64, String) = if is_dir == 0 {
        let enabled: i64 = if payload.custom_slug_enabled.unwrap_or(0) == 0 {
            0
        } else {
            1
        };
        let raw_custom = payload.custom_slug.unwrap_or_default();
        let validated = if enabled == 1 {
            validate_article_custom_slug(&raw_custom)?
        } else {
            raw_custom.trim().to_string()
        };
        (enabled, validated)
    } else {
        (0, String::new())
    };

    if let Some(pid) = payload.parent_id {
        let parent_is_dir: Option<i64> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT is_dir FROM plugin_docs WHERE id = ?"),
        )
        .bind(pid)
        .fetch_optional(&state.db.pool)
        .await?;
        if parent_is_dir != Some(1) {
            return Err(AppError::BadRequest("只能放到目录下面".to_string()));
        }
    }

    let mut tx = state.db.pool.begin().await?;

    if custom_slug_enabled == 1 {
        let conflict: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM plugin_docs \
             WHERE is_dir = 0 AND ( \
                 (custom_slug_enabled = 1 AND LOWER(custom_slug) = LOWER($1)) \
                 OR (custom_slug_enabled = 0 AND COALESCE(slug, '') <> '' AND LOWER(slug) = LOWER($1)) \
             ) LIMIT 1",
        )
        .bind(&custom_slug)
        .fetch_optional(&mut *tx)
        .await?;
        if conflict.is_some() {
            return Err(AppError::BadRequest(
                "该文章路由别名已被其他文章启用，请更换".to_string(),
            ));
        }
    }

    let doc: PluginDoc = sqlx::query_as(
        &state.db.format_query(
            "INSERT INTO plugin_docs (parent_id, title, content, is_dir, sort_order, is_active, slug, custom_slug_enabled, custom_slug, category_id, is_preset, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
             RETURNING *"
        )
    )
    .bind(payload.parent_id)
    .bind(&payload.title)
    .bind(payload.content.unwrap_or_default())
    .bind(is_dir)
    .bind(payload.sort_order)
    .bind(payload.is_active)
    .bind(&slug)
    .bind(custom_slug_enabled)
    .bind(&custom_slug)
    .bind(payload.category_id)
    .fetch_one(&mut *tx)
    .await?;

    if let Some(trans) = payload.translations {
        for (lang, info) in trans {
            sqlx::query(
                &state.db.format_query(
                    "INSERT INTO plugin_docs_intl (doc_id, lang, title, content, created_at, updated_at) \
                     VALUES (?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
                     ON CONFLICT (doc_id, lang) DO UPDATE SET title = EXCLUDED.title, content = EXCLUDED.content, updated_at = EXCLUDED.updated_at"
                )
            )
            .bind(doc.id)
            .bind(&lang)
            .bind(&info.title)
            .bind(info.content.unwrap_or_default())
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    Ok(Json(json!({ "doc": doc })))
}

/// 管理员：修改文档/分类
async fn update_doc(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<UpdateDocReq>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    // 检查父节点循环引用
    if let Some(pid) = payload.parent_id {
        if pid == id {
            return Err(AppError::BadRequest("父节点不能是自己".to_string()));
        }
    }

    let mut tx = state.db.pool.begin().await?;

    let current: Option<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT is_dir, COALESCE(slug, ''), custom_slug_enabled, custom_slug FROM plugin_docs WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((cur_is_dir, cur_slug, cur_custom_slug_enabled, cur_custom_slug)) = current else {
        return Err(AppError::NotFound("文档未找到".to_string()));
    };

    let (next_slug, next_custom_slug_enabled, next_custom_slug): (String, i64, String) =
        if cur_is_dir == 1 {
            let dir_slug = match payload.slug {
                Some(s) => validate_dir_slug(&s)?,
                None => cur_slug,
            };
            (dir_slug, 0, String::new())
        } else {
            let enabled: i64 = match payload.custom_slug_enabled {
                Some(v) => {
                    if v == 0 {
                        0
                    } else {
                        1
                    }
                }
                None => cur_custom_slug_enabled,
            };
            let raw_custom = payload.custom_slug.unwrap_or(cur_custom_slug);
            let validated = if enabled == 1 {
                validate_article_custom_slug(&raw_custom)?
            } else {
                raw_custom.trim().to_string()
            };
            if enabled == 1 {
                let conflict: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM plugin_docs \
                     WHERE is_dir = 0 AND id <> $1 AND ( \
                         (custom_slug_enabled = 1 AND LOWER(custom_slug) = LOWER($2)) \
                         OR (custom_slug_enabled = 0 AND COALESCE(slug, '') <> '' AND LOWER(slug) = LOWER($2)) \
                     ) LIMIT 1",
                )
                .bind(id)
                .bind(&validated)
                .fetch_optional(&mut *tx)
                .await?;
                if conflict.is_some() {
                    return Err(AppError::BadRequest(
                        "该文章路由别名已被其他文章启用，请更换".to_string(),
                    ));
                }
            }
            // 文章节点的内部 slug（预设标识）只读保护，不随编辑改动
            (cur_slug, enabled, validated)
        };

    let updated: PluginDoc = sqlx::query_as(
        &state.db.format_query(
            "UPDATE plugin_docs SET parent_id = ?, title = ?, content = ?, sort_order = ?, is_active = ?, slug = ?, custom_slug_enabled = ?, custom_slug = ?, category_id = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ? RETURNING *"
        )
    )
    .bind(payload.parent_id)
    .bind(&payload.title)
    .bind(payload.content.unwrap_or_default())
    .bind(payload.sort_order)
    .bind(payload.is_active)
    .bind(next_slug)
    .bind(next_custom_slug_enabled)
    .bind(next_custom_slug)
    .bind(payload.category_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    if let Some(trans) = payload.translations {
        for (lang, info) in trans {
            sqlx::query(
                &state.db.format_query(
                    "INSERT INTO plugin_docs_intl (doc_id, lang, title, content, created_at, updated_at) \
                     VALUES (?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
                     ON CONFLICT (doc_id, lang) DO UPDATE SET title = EXCLUDED.title, content = EXCLUDED.content, updated_at = EXCLUDED.updated_at"
                )
            )
            .bind(id)
            .bind(&lang)
            .bind(&info.title)
            .bind(info.content.unwrap_or_default())
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    Ok(Json(json!({ "doc": updated })))
}

#[derive(Debug, Deserialize)]
struct SetDefaultExpandedReq {
    default_expanded: i64,
}

/// 管理员：设置目录在用户端 API 教程中是否默认展开。
async fn set_doc_default_expanded(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<SetDefaultExpandedReq>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    let flag: i64 = if payload.default_expanded == 0 { 0 } else { 1 };
    let updated = sqlx::query(&state.db.format_query(
        "UPDATE plugin_docs SET default_expanded = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND is_dir = 1",
    ))
    .bind(flag)
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::BadRequest("只有目录可以设置默认展开".to_string()));
    }

    Ok(Json(json!({ "id": id, "default_expanded": flag == 1 })))
}

/// 管理员：删除文档/分类 (级联删除)
async fn delete_doc(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    let mut tx = state.db.pool.begin().await?;

    let is_preset: Option<i64> = sqlx::query_scalar("SELECT is_preset FROM plugin_docs WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;

    // 删预设目录时，外键是 ON DELETE CASCADE。先把挂在这棵预设子树上的自建文档
    // 挂到被删节点的父级，避免手写文章跟着预设一起被级联删掉。
    if is_preset == Some(1) {
        sqlx::query(
            r#"WITH RECURSIVE doomed AS (
                   SELECT id FROM plugin_docs WHERE id = $1 AND is_preset = 1
                   UNION ALL
                   SELECT d.id FROM plugin_docs d
                   JOIN doomed ON d.parent_id = doomed.id
                   WHERE d.is_preset = 1
               )
               UPDATE plugin_docs AS c
               SET parent_id = (SELECT parent_id FROM plugin_docs WHERE id = $1)
               WHERE c.is_preset = 0
                 AND c.parent_id IN (SELECT id FROM doomed)"#,
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("DELETE FROM plugin_docs WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(Json(json!({ "message": "deleted" })))
}

async fn translate_content(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<TranslateReq>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    if payload.text.trim().is_empty() {
        return Ok(Json(json!({ "translated": "" })));
    }

    // 寻找启用的物理 AI 通道（排除 HA 父组：其 base_url 常为空，翻译需可直连上游）
    let channel_id: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM channels WHERE status = 1 AND provider_type != 'high_availability_group' \
             ORDER BY sort_order DESC, priority DESC, id DESC LIMIT 1",
    ))
    .fetch_optional(&state.db.pool)
    .await?;

    let channel = match channel_id {
        Some(id) => crate::relay::router::fetch_channel(&state, id, None).await,
        None => None,
    }
    .ok_or_else(|| {
        AppError::BadRequest("没有找到启用的 AI 渠道进行翻译，请先配置渠道。".to_string())
    })?;

    let mut api_url = channel.base_url.trim().to_string();
    if !api_url.contains("/chat/completions") {
        if api_url.ends_with('/') {
            api_url = format!("{}v1/chat/completions", api_url);
        } else {
            api_url = format!("{}/v1/chat/completions", api_url);
        }
    }

    let models = channel.get_models();
    let model = models
        .first()
        .cloned()
        .unwrap_or_else(|| "gpt-4o-mini".to_string());

    let target_lang_name = match payload.to_lang.as_str() {
        "en" => "English",
        "ja" => "Japanese",
        "ko" => "Korean",
        "vi" => "Vietnamese",
        "th" => "Thai",
        "ms" => "Malay",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "pt" => "Portuguese",
        "ru" => "Russian",
        "ar" => "Arabic",
        "zh-TW" | "zh-tw" => "Traditional Chinese",
        _ => &payload.to_lang,
    };

    let sys_prompt = "You are a professional software documentation translator. Translate the user's markdown content to the target language. IMPORTANT: You must preserve the original Markdown structure, code blocks, placeholders (like {{domain}} or urls), and HTML tags. Do NOT translate code blocks, inline code, or technical parameters/paths. Output ONLY the translated content, no introduction or explanations.";

    let user_content = format!(
        "Target Language: {}\n\nContent:\n{}",
        target_lang_name, payload.text
    );

    let chat_payload = json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": sys_prompt
            },
            {
                "role": "user",
                "content": user_content
            }
        ],
        "temperature": 0.3
    });

    let resp = crate::services::http_client::with_upstream_timeout(
        state
            .http_client
            .post(&api_url)
            .header("Authorization", format!("Bearer {}", channel.api_key))
            .json(&chat_payload),
    )
    .send()
    .await
    .map_err(|e| AppError::BadRequest(format!("请求翻译渠道失败: {}", e)))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err_text = resp.text().await.unwrap_or_default();
        return Err(AppError::BadRequest(format!(
            "翻译渠道响应错误 ({}): {}",
            status, err_text
        )));
    }

    #[derive(Debug, Deserialize)]
    struct ChoiceMessage {
        content: String,
    }
    #[derive(Debug, Deserialize)]
    struct Choice {
        message: ChoiceMessage,
    }
    #[derive(Debug, Deserialize)]
    struct ChatResponse {
        choices: Vec<Choice>,
    }

    let chat_resp: ChatResponse = resp
        .json()
        .await
        .map_err(|e| AppError::BadRequest(format!("解析翻译响应失败: {}", e)))?;

    let translated = chat_resp
        .choices
        .first()
        .map(|c| c.message.content.clone())
        .unwrap_or_default();

    Ok(Json(json!({ "translated": translated })))
}

/// 管理员：重置并导入默认文档数据
async fn import_default_docs(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    seed_default_docs_with_mode(&state.db.pool, true).await?;

    Ok(Json(json!({
        "message": "已重置系统预设文档。单独添加的文档已保留；对预设文档的修改已恢复为初始内容。"
    })))
}

/// 管理员：一键清空所有文档数据
async fn clear_all_docs(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    check_admin(&state, &claims.sub).await?;

    sqlx::query("TRUNCATE TABLE plugin_docs RESTART IDENTITY CASCADE")
        .execute(&state.db.pool)
        .await?;

    Ok(Json(json!({ "message": "cleared" })))
}

// ── 辅助函数 ──

async fn check_admin(state: &AppState, user_id: &str) -> AppResult<()> {
    let role: String =
        sqlx::query_scalar(&state.db.format_query("SELECT role FROM users WHERE id = ?"))
            .bind(user_id)
            .fetch_one(&state.db.pool)
            .await?;
    if role != "admin" {
        return Err(AppError::Unauthorized);
    }
    Ok(())
}

pub(crate) fn build_tree(docs: &[PluginDoc], active_only: bool) -> Vec<DocTreeNode> {
    let mut root_nodes: Vec<DocTreeNode> = Vec::new();
    let mut children_map: std::collections::HashMap<i64, Vec<DocTreeNode>> =
        std::collections::HashMap::new();

    // 第一次遍历：创建所有树形节点并存入哈希表
    for doc in docs {
        if active_only && doc.is_active == 0 {
            continue;
        }
        let node = DocTreeNode {
            id: doc.id,
            parent_id: doc.parent_id,
            title: doc.title.clone(),
            is_dir: doc.is_dir == 1,
            sort_order: doc.sort_order,
            is_active: doc.is_active == 1,
            slug: doc.slug.clone(),
            category_id: doc.category_id,
            is_preset: doc.is_preset == 1,
            default_expanded: doc.is_dir == 1 && doc.default_expanded == 1,
            custom_slug_enabled: doc.is_dir == 0 && doc.custom_slug_enabled == 1,
            custom_slug: if doc.is_dir == 0 {
                doc.custom_slug.clone()
            } else {
                String::new()
            },
            children: Vec::new(),
        };

        if let Some(pid) = doc.parent_id {
            children_map.entry(pid).or_default().push(node);
        } else {
            root_nodes.push(node);
        }
    }

    // 递归填充子节点
    fn fill_children(
        node: &mut DocTreeNode,
        map: &std::collections::HashMap<i64, Vec<DocTreeNode>>,
    ) {
        if let Some(child_list) = map.get(&node.id) {
            let mut list = child_list.clone();
            list.sort_by_key(|n| (n.sort_order, n.id));
            for mut child in list {
                fill_children(&mut child, map);
                node.children.push(child);
            }
        }
    }

    for node in &mut root_nodes {
        fill_children(node, &children_map);
    }

    root_nodes.sort_by_key(|n| (n.sort_order, n.id));
    root_nodes
}

// ── 种子数据初始化 ──

struct BuiltinDocSeed<'a> {
    parent_id: Option<i64>,
    title: &'a str,
    content: &'a str,
    is_dir: i64,
    sort_order: i64,
    is_active: i64,
    slug: &'a str,
}

/// 按 slug 覆盖或插入一条系统预设。已有预设行保持原 id，挂在下面的自建文档不用搬家。
/// `reset_active = false`（后台自启同步）时保留管理员已修改的 `is_active` 显隐状态与文章自定义路由配置；
/// `reset_active = true`（后台点击“重置”按钮）时恢复为系统默认 `is_active` 并清空自定义文章路由配置。
async fn upsert_builtin_doc(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    doc: BuiltinDocSeed<'_>,
    reset_active: bool,
) -> Result<i64, sqlx::Error> {
    let existing_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM plugin_docs WHERE is_preset = 1 AND slug = $1 ORDER BY id ASC LIMIT 1",
    )
    .bind(doc.slug)
    .fetch_optional(&mut **tx)
    .await?;

    let id = if let Some(id) = existing_id {
        if reset_active {
            sqlx::query(
                "UPDATE plugin_docs SET parent_id = $1, title = $2, content = $3, is_dir = $4, \
                 sort_order = $5, is_active = $6, custom_slug_enabled = 0, custom_slug = '', updated_at = CURRENT_TIMESTAMP WHERE id = $7",
            )
            .bind(doc.parent_id)
            .bind(doc.title)
            .bind(doc.content)
            .bind(doc.is_dir)
            .bind(doc.sort_order)
            .bind(doc.is_active)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        } else {
            sqlx::query(
                "UPDATE plugin_docs SET parent_id = $1, title = $2, content = $3, is_dir = $4, \
                 sort_order = $5, updated_at = CURRENT_TIMESTAMP WHERE id = $6",
            )
            .bind(doc.parent_id)
            .bind(doc.title)
            .bind(doc.content)
            .bind(doc.is_dir)
            .bind(doc.sort_order)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        }
        id
    } else {
        let default_expanded: i64 = if doc.is_dir == 1 && doc.slug == "quickstart" {
            1
        } else {
            0
        };
        sqlx::query_scalar(
            "INSERT INTO plugin_docs (parent_id, title, content, is_dir, sort_order, is_active, slug, is_preset, default_expanded, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 1, $8, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) RETURNING id",
        )
        .bind(doc.parent_id)
        .bind(doc.title)
        .bind(doc.content)
        .bind(doc.is_dir)
        .bind(doc.sort_order)
        .bind(doc.is_active)
        .bind(doc.slug)
        .bind(default_expanded)
        .fetch_one(&mut **tx)
        .await?
    };

    sqlx::query("DELETE FROM plugin_docs_intl WHERE doc_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;

    Ok(id)
}

pub fn builtin_doc_slugs() -> Vec<String> {
    let mut slugs = Vec::new();
    for (_, cat_slug, _, articles) in get_default_docs_data() {
        slugs.push(cat_slug.to_string());
        for (_, art_slug, _, _) in articles {
            slugs.push(art_slug.to_string());
        }
    }
    slugs
}

pub async fn seed_default_docs_direct(pool: &Pool<Postgres>) -> Result<(), sqlx::Error> {
    seed_default_docs_with_mode(pool, false).await
}

async fn seed_default_docs_with_mode(
    pool: &Pool<Postgres>,
    reset_active: bool,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    seed_default_docs_in_tx(&mut tx, reset_active).await?;
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn seed_new_empty_docs(pool: &Pool<Postgres>) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("LOCK TABLE plugin_docs, plugin_docs_intl IN SHARE ROW EXCLUSIVE MODE").execute(&mut *tx).await?;
    let occupied: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM plugin_docs) OR EXISTS (SELECT 1 FROM plugin_docs_intl)").fetch_one(&mut *tx).await?;
    if occupied { tx.commit().await?; return Ok(false); }
    seed_default_docs_in_tx(&mut tx, false).await?;
    tx.commit().await?;
    Ok(true)
}

async fn seed_default_docs_in_tx(tx: &mut sqlx::Transaction<'_, Postgres>, reset_active: bool) -> Result<(), sqlx::Error> {
    let mut kept_ids: Vec<i64> = Vec::new();
    let default_data = get_default_docs_data();

    for (cat_title, cat_slug, cat_order, articles) in default_data {
        let cat_id = upsert_builtin_doc(
            tx,
            BuiltinDocSeed {
                parent_id: None,
                title: cat_title,
                content: "",
                is_dir: 1,
                sort_order: cat_order,
                is_active: 1,
                slug: cat_slug,
            },
            reset_active,
        )
        .await?;
        kept_ids.push(cat_id);

        for (lang, trans_title) in default_docs::get_category_translations(cat_slug) {
            sqlx::query(
                "INSERT INTO plugin_docs_intl (doc_id, lang, title, content, created_at, updated_at) \
                 VALUES ($1, $2, $3, '', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            )
            .bind(cat_id)
            .bind(lang)
            .bind(trans_title)
            .execute(&mut **tx)
            .await?;
        }

        for (art_title, art_slug, art_order, art_content) in articles {
            let is_active = if art_slug == "volcengine-mediakit" { 0 } else { 1 };
            let art_content =
                default_docs::apply_model_id_notice(cat_slug, art_slug, "zh", art_content);
            let art_id = upsert_builtin_doc(
                tx,
                BuiltinDocSeed {
                    parent_id: Some(cat_id),
                    title: art_title,
                    content: &art_content,
                    is_dir: 0,
                    sort_order: art_order,
                    is_active,
                    slug: art_slug,
                },
                reset_active,
            )
            .await?;
            kept_ids.push(art_id);

            for trans in default_docs::get_article_translations(art_slug) {
                let trans_content = default_docs::apply_model_id_notice(
                    cat_slug,
                    art_slug,
                    trans.lang,
                    trans.content,
                );
                sqlx::query(
                    "INSERT INTO plugin_docs_intl (doc_id, lang, title, content, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
                )
                .bind(art_id)
                .bind(trans.lang)
                .bind(trans.title)
                .bind(trans_content.as_ref())
                .execute(&mut **tx)
                .await?;
            }
        }
    }

    // 目录里已经拿掉的预设：自建子文档先挂到仍保留的父级，再删预设行。
    sqlx::query(
        r#"UPDATE plugin_docs AS c
           SET parent_id = CASE
               WHEN parent_row.parent_id = ANY($1) THEN parent_row.parent_id
               ELSE NULL
           END
           FROM plugin_docs AS parent_row
           WHERE c.parent_id = parent_row.id
             AND c.is_preset = 0
             AND parent_row.is_preset = 1
             AND NOT (parent_row.id = ANY($1))"#,
    )
    .bind(&kept_ids)
    .execute(&mut **tx)
    .await?;

    sqlx::query("DELETE FROM plugin_docs WHERE is_preset = 1 AND NOT (id = ANY($1))")
        .bind(&kept_ids)
        .execute(&mut **tx)
        .await?;

    Ok(())
}

pub fn get_default_docs_data() -> Vec<(
    &'static str,
    &'static str,
    i64,
    Vec<(&'static str, &'static str, i64, &'static str)>,
)> {
    vec![
        (
            "1.快速开始",
            "quickstart",
            10,
            vec![
                (
                    "快速开始与鉴权",
                    "auth-guide",
                    10,
                    include_str!("default_docs/zh/auth-guide.md"),
                ),
                (
                    "接口端点",
                    "endpoints",
                    20,
                    include_str!("default_docs/zh/endpoints.md"),
                )
            ]
        ),
        (
            "2.调用示例",
            "examples",
            15,
            vec![
                ("对话补全 (Chat)", "chat", 10, zh_doc_with_err!("chat.md")),
                ("对话消息 (Anthropic)", "chat-anthropic", 15, zh_doc_with_err!("chat-anthropic.md")),
                ("GPT 图像生成", "gpt-image", 20, zh_doc_with_err!("gpt-image.md")),
                ("Gemini 图像生成", "google-image", 30, zh_doc_with_err!("google-image.md")),
                ("Seedream图像生成", "volc-image", 40, zh_doc_with_err!("volc-image.md")),
                ("Seedance视频生成", "volc-video", 50, zh_doc_with_err!("volc-video.md")),
                ("火山方舟 3D 生成", "volc-3d", 52, zh_doc_with_err!("volc-3d.md")),
                ("豆包语音与音频", "volc-audio", 55, zh_doc_with_err!("volc-audio.md")),
                ("Kling图像生成", "kling-image", 60, zh_doc_with_err!("kling-image.md")),
                ("Midjourney图像生成", "mj-image", 65, zh_doc_with_err!("mj-image.md")),
                ("Kling视频生成", "kling-video", 70, zh_doc_with_err!("kling-video.md")),
                ("Qwen图片生成", "wan-image", 75, zh_doc_with_err!("wan-image.md")),
                ("WAN视频生成", "wan-video", 76, zh_doc_with_err!("wan-video.md")),
                ("HappyWan视频生成", "happywan-video", 77, zh_doc_with_err!("happywan-video.md")),
                ("千问语音与音频", "qwen-audio", 78, zh_doc_with_err!("qwen-audio.md")),
                ("Vidu视频生成", "vidu-video", 85, zh_doc_with_err!("vidu-video.md")),
                ("MiniMax视频生成", "minimax-video", 90, zh_doc_with_err!("minimax-video.md")),
                ("MAGI-2视频生成", "magi-video", 95, zh_doc_with_err!("magi-video.md")),
                ("PixVerse视频生成", "pixverse-video", 96, zh_doc_with_err!("pixverse-video.md")),
            ]
        ),
        (
            "3.OpenAI 协议",
            "openai",
            30,
            vec![
                (
                    "对话与响应 (Chat)",
                    "chat-completions",
                    10,
                    include_str!("default_docs/zh/chat-completions.md"),
                ),
                (
                    "图像生成与编辑",
                    "images",
                    20,
                    include_str!("default_docs/zh/images.md"),
                ),
                (
                    "视频生成 (Video)",
                    "video",
                    30,
                    include_str!("default_docs/zh/video.md"),
                ),
                (
                    "3D 生成 (3D)",
                    "3d",
                    35,
                    include_str!("default_docs/zh/3d.md"),
                ),
                (
                    "语音合成 (TTS)",
                    "text-to-speech",
                    40,
                    include_str!("default_docs/zh/text-to-speech.md"),
                )
            ]
        ),
        (
            "4.火山方舟",
            "volcengine-ark",
            40,
            vec![
                (
                    "火山方舟原生接口",
                    "volcengine-api",
                    10,
                    include_str!("default_docs/zh/volcengine-api.md"),
                ),
                (
                    "火山 MediaKit",
                    "volcengine-mediakit",
                    20,
                    include_str!("default_docs/zh/volcengine-mediakit.md")
                ),
            ]
        ),
        (
            "5.厂商原生接口",
            "ali-kling",
            50,
            vec![
                (
                    "阿里百炼 (DashScope)",
                    "ali-dashscope",
                    10,
                    include_str!("default_docs/zh/ali-dashscope.md"),
                ),
                (
                    "可灵 AI (Kling)",
                    "kling-ai",
                    20,
                    include_str!("default_docs/zh/kling-ai.md"),
                ),
                (
                    "MiniMax 原生接口",
                    "minimax-native",
                    30,
                    include_str!("default_docs/zh/minimax-native.md"),
                ),
                (
                    "Vidu 原生接口",
                    "vidu-native",
                    40,
                    include_str!("default_docs/zh/vidu-native.md"),
                ),
                (
                    "MAGI-2 原生接口",
                    "magi-native",
                    50,
                    include_str!("default_docs/zh/magi-native.md"),
                )
            ]
        ),
        (
            "6.Google & Anthropic",
            "google-anthropic",
            60,
            vec![
                (
                    "Google Gemini",
                    "google-gemini",
                    10,
                    include_str!("default_docs/zh/google-gemini.md"),
                ),
                (
                    "Anthropic Claude",
                    "anthropic-claude",
                    20,
                    include_str!("default_docs/zh/anthropic-claude.md"),
                )
            ]
        ),
        (
            "7.错误码",
            "errors",
            70,
            vec![
                (
                    "网关错误码",
                    "error-codes",
                    10,
                    include_str!("default_docs/zh/error-codes.md"),
                )
            ]
        ),
        (
            "8.基础接口API",
            "site-api",
            80,
            vec![
                (
                    "概述与认证",
                    "site-api-overview",
                    10,
                    include_str!("default_docs/zh/site-api-overview.md"),
                ),
                (
                    "令牌配额与信息",
                    "site-api-user",
                    20,
                    include_str!("default_docs/zh/site-api-user.md"),
                ),
                (
                    "当前令牌日志",
                    "site-api-tokens-logs",
                    30,
                    include_str!("default_docs/zh/site-api-tokens-logs.md"),
                ),
                (
                    "模型列表查询",
                    "site-api-models",
                    40,
                    include_str!("default_docs/zh/site-api-models.md"),
                )
            ]
        ),
        (
            "9.高级接口API",
            "system-advanced-api",
            90,
            vec![
                (
                    "用户信息",
                    "advanced-api-account",
                    10,
                    include_str!("default_docs/zh/advanced-api-account.md"),
                ),
                (
                    "钱包信息",
                    "advanced-api-wallet",
                    15,
                    include_str!("default_docs/zh/advanced-api-wallet.md"),
                ),
                (
                    "令牌管理",
                    "advanced-api-tokens",
                    20,
                    include_str!("default_docs/zh/advanced-api-tokens.md"),
                ),
                (
                    "日志与任务",
                    "advanced-api-logs",
                    25,
                    include_str!("default_docs/zh/advanced-api-logs.md"),
                ),
                (
                    "模型与定价",
                    "advanced-api-models",
                    30,
                    include_str!("default_docs/zh/advanced-api-models.md"),
                )
            ]
        ),
        (
            "10.最佳实践",
            "best-practices",
            100,
            vec![
                (
                    "Codex与Claude Code",
                    "codex-claude-guide",
                    10,
                    include_str!("default_docs/zh/codex-claude-guide.md"),
                ),
                (
                    "WorkBuddy 接入指南",
                    "workbuddy-guide",
                    20,
                    include_str!("default_docs/zh/workbuddy-guide.md"),
                ),
            ],
        )
    ]
}

#[cfg(test)]
mod tests {
    use super::{
        builtin_doc_slugs, seo, validate_article_custom_slug, validate_dir_slug, PluginDoc,
    };
    use crate::time_system::DbTs;

    fn sample_doc(
        id: i64,
        slug: Option<&str>,
        custom_slug_enabled: i64,
        custom_slug: &str,
    ) -> PluginDoc {
        PluginDoc {
            id,
            parent_id: Some(1),
            title: "Chat Completions".to_string(),
            content: Some("Hello".to_string()),
            is_dir: 0,
            sort_order: 10,
            is_active: 1,
            created_at: DbTs::new("2026-10-01T00:00:00Z"),
            updated_at: DbTs::new("2026-11-15T08:00:00Z"),
            slug: slug.map(str::to_string),
            category_id: None,
            is_preset: 1,
            default_expanded: 0,
            custom_slug_enabled,
            custom_slug: custom_slug.to_string(),
        }
    }

    #[test]
    fn builtin_doc_slugs_are_unique_and_nonempty() {
        let slugs = builtin_doc_slugs();
        assert!(!slugs.is_empty());
        let mut seen = std::collections::HashSet::new();
        for slug in &slugs {
            assert!(!slug.trim().is_empty());
            assert!(!seo::is_reserved_lang_slug(slug), "reserved lang slug: {slug}");
            assert!(seen.insert(slug.clone()), "duplicate builtin slug: {slug}");
        }
    }

    #[test]
    fn validate_article_custom_slug_rules() {
        assert_eq!(
            validate_article_custom_slug("  token-manage_v2 ").unwrap(),
            "token-manage_v2"
        );
        assert!(validate_article_custom_slug("doc1").is_ok());
        assert!(validate_article_custom_slug("doc999").is_ok());
        assert!(validate_article_custom_slug("").is_err());
        assert!(validate_article_custom_slug("   ").is_err());
        assert!(validate_article_custom_slug("1234").is_err());
        assert!(validate_article_custom_slug("doc0015").is_err());
        assert!(validate_article_custom_slug("DOC0001").is_err());
        assert!(validate_article_custom_slug("en").is_err());
        assert!(validate_article_custom_slug("zh-TW").is_err());
        assert!(validate_article_custom_slug("中文路由").is_err());
        assert!(validate_article_custom_slug("a/b").is_err());
        assert!(validate_dir_slug("openai").is_ok());
        assert!(validate_dir_slug("en").is_err());
        assert!(validate_dir_slug("zh-CN").is_err());
    }

    #[test]
    fn article_leaf_slug_prefers_custom_then_preset_then_doc_id() {
        let preset_default = sample_doc(15, Some("chat"), 0, "");
        assert_eq!(seo::article_leaf_slug(&preset_default), "chat");

        let preset_overridden = sample_doc(15, Some("chat"), 1, "chat-v2");
        assert_eq!(seo::article_leaf_slug(&preset_overridden), "chat-v2");

        let custom_plain = sample_doc(42, Some(""), 0, "");
        assert_eq!(seo::article_leaf_slug(&custom_plain), "doc0042");
    }

    #[test]
    fn seo_markdown_and_sitemap_render_cleanly() {
        let substituted = seo::apply_doc_vars(
            "POST https://{{domain}}/v1/chat/completions ({{baseUrl}}) [Err]({{error_codes_href}})",
            "https://ai.example.com/",
            "/docs/errors/error-codes",
        );
        assert_eq!(
            substituted,
            "POST https://ai.example.com/v1/chat/completions (https://ai.example.com) [Err](/docs/errors/error-codes)"
        );

        let html = seo::render_docs_markdown_to_html(
            ":::tabs\n=== cURL\n```bash\ncurl https://ai.example.com\n```\n=== Python\n```python\nprint(1)\n```\n:::\n",
            "Quickstart",
        );
        assert!(html.contains("<h1 id=\"quickstart\">Quickstart</h1>"));
        assert!(html.contains("cURL"));
        assert!(html.contains("Python"));

        let entries = vec![seo::SitemapEntry {
            loc: "/docs/openai/chat".to_string(),
            lastmod: Some("2026-11-15".to_string()),
            alternates: vec![
                ("zh-CN".to_string(), "/docs/openai/chat".to_string()),
                ("en".to_string(), "/docs/en/openai/chat".to_string()),
                ("x-default".to_string(), "/docs/openai/chat".to_string()),
            ],
        }];
        let xml = seo::render_sitemap_xml("https://ai.example.com", &entries);
        assert!(xml.contains("<loc>https://ai.example.com/docs/openai/chat</loc>"));
        assert!(xml.contains("<lastmod>2026-11-15</lastmod>"));
        assert!(xml.contains(
            "<xhtml:link rel=\"alternate\" hreflang=\"en\" href=\"https://ai.example.com/docs/en/openai/chat\"/>"
        ));
        let mut dir_doc = sample_doc(1, Some("目录"), 0, "");
        dir_doc.parent_id = None;
        dir_doc.is_dir = 1;
        let mut child_doc = sample_doc(2, Some("chat"), 0, "");
        child_doc.parent_id = Some(1);
        let by_id = std::collections::HashMap::from([(1, &dir_doc), (2, &child_doc)]);
        assert_eq!(
            seo::canonical_article_path(&child_doc, &by_id, "en", "zh"),
            "/docs/en/%E7%9B%AE%E5%BD%95/chat"
        );
        assert_eq!(
            seo::apply_doc_vars_with_tree(
                "参考 [对话]({{doc:chat}})",
                "https://ai.example.com",
                "/docs/errors",
                &by_id,
                "en",
                "zh",
            ),
            "参考 [对话](/docs/en/%E7%9B%AE%E5%BD%95/chat)"
        );
        assert_eq!(seo::slugify_heading("クイックスタート 認証"), "クイックスタート-認証");
        assert_eq!(seo::slugify_heading("빠른 시작 가이드"), "빠른-시작-가이드");

        let etag = seo::compute_weak_etag(b"hello-docs");
        let mut req_headers = axum::http::HeaderMap::new();
        req_headers.insert(
            axum::http::header::IF_NONE_MATCH,
            axum::http::HeaderValue::from_str(&etag).unwrap(),
        );
        assert!(seo::matches_if_none_match(&req_headers, &etag));
    }

    #[test]
    fn model_id_notice_injects_after_intro_and_preserves_seo_summary() {
        let md = "# 豆包语音与音频\r\n\r\n支持 OpenAI 兼容与火山原生双入口。\r\n\r\n## 1. 示例\r\n";
        let injected = super::default_docs::apply_model_id_notice("examples", "volc-audio", "zh", md);
        assert!(injected.starts_with("# 豆包语音与音频\r\n\r\n支持 OpenAI 兼容与火山原生双入口。\n\n> [!NOTE]\n> 示例中的模型 ID 仅供参考"));
        assert!(injected.contains("[模型广场](/models)"));
        assert!(injected.ends_with("\n\n## 1. 示例\r\n"));
        // SEO 摘要仍提取原首段导语，不会被提示文案覆盖
        assert_eq!(
            seo::extract_markdown_summary(&injected, "fallback"),
            "支持 OpenAI 兼容与火山原生双入口。"
        );
        // 非示例分类及按路径路由工具保持原样零分配
        assert!(matches!(
            super::default_docs::apply_model_id_notice("quickstart", "auth-guide", "zh", md),
            std::borrow::Cow::Borrowed(_)
        ));
        assert!(matches!(
            super::default_docs::apply_model_id_notice("volcengine-ark", "volcengine-mediakit", "zh", md),
            std::borrow::Cow::Borrowed(_)
        ));
        // 英文译文走对应语种提示
        let en = super::default_docs::apply_model_id_notice("ali-kling", "ali-dashscope", "en", "# DashScope\n\nIntro line.\n\n## Details\n");
        assert!(en.contains("[Model Marketplace](/models)"));
    }

    #[test]
    fn docs_ssr_shell_hides_immediately_for_js_browsers_and_matches_theme() {
        let base_shell = "<!doctype html><html lang=\"\"><head><title></title></head><body><div id=\"root\"></div></body></html>";
        let html_dark = seo::inject_into_shell(
            base_shell,
            "zh-CN",
            "快速开始与鉴权 - API 文档",
            "",
            "<main>docs</main>",
            Some("{\"lang\":\"zh\"}"),
            "dark",
            true,
        );
        assert!(html_dark.contains("id=\"docs-ssr-js\""));
        assert!(html_dark.contains("d.classList.add('docs-js')"));
        assert!(html_dark.contains("var t='dark';if(true)"));
        assert!(html_dark.contains("html.docs-js #docs-ssr-shell{display:none!important}"));
        assert!(html_dark.contains("html.docs-js[data-theme=\"dark\"]"));
        assert!(html_dark.contains("html.docs-js[data-theme=\"light\"]"));
        assert!(html_dark.contains("html:not(.docs-js) #docs-ssr-shell ~ #root{display:none}"));
        assert!(html_dark.contains("<div id=\"docs-ssr-shell\"><main>docs</main></div>"));
        assert!(html_dark.contains("<script id=\"__TB_DOCS_DATA__\" type=\"application/json\">"));

        let html_light = seo::inject_into_shell(
            base_shell,
            "en",
            "Quickstart - API Docs",
            "",
            "<main>docs</main>",
            None,
            "light",
            false,
        );
        assert!(html_light.contains("var t='light';if(false)"));
        assert!(html_light.contains("background:#f0f4f9;color:#1f2937"));
    }
}
