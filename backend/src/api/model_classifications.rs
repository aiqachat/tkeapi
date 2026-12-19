/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::api::models::{class_filter_bind, class_filter_sql};
use crate::error::AppResult;
use crate::models::{
    ClassificationRequest, ClassificationsResponse, ModelProvider, ModelType, SourceModelCounts,
};
use crate::AppState;
use axum::{
    extract::{Path, State},
    Json,
};
use std::sync::Arc;

/// 商业版私有预设模型插件未启用或未编译时，隐藏其托管的系统服务商（不影响用户自建同名记录）。
async fn commercial_provider_hide_sql(state: &AppState, alias: &str, use_where: bool) -> String {
    let enabled = {
        #[cfg(feature = "commercial_plugins")]
        {
            crate::api::plugins::is_plugin_enabled(
                state,
                crate::api::plugins::commercial_preset_models::PLUGIN_NAME,
            )
            .await
        }
        #[cfg(not(feature = "commercial_plugins"))]
        {
            let _ = state;
            false
        }
    };
    if enabled {
        return String::new();
    }
    let names_sql = {
        #[cfg(feature = "commercial_plugins")]
        {
            crate::api::plugins::commercial_preset_models::PROVIDER_NAMES
                .iter()
                .map(|n| format!("'{}'", n.to_ascii_lowercase()))
                .collect::<Vec<_>>()
                .join(", ")
        }
        #[cfg(not(feature = "commercial_plugins"))]
        {
            "'蔚领时代', 'arklin'".to_string()
        }
    };
    let kw = if use_where { "WHERE" } else { "AND" };
    format!(" {kw} NOT ({alias}.is_system = 1 AND lower(btrim({alias}.name)) IN ({names_sql}))")
}

// --- Providers ---

pub async fn list_providers(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<Vec<ModelProvider>>> {
    let hide_sql = commercial_provider_hide_sql(&state, "p", true).await;
    let query_str = format!(
        "SELECT p.*, COUNT(m.id) as model_count FROM model_providers p \
         LEFT JOIN models m ON p.id = m.provider_id AND m.is_listed = 1{hide_sql} \
         GROUP BY p.id, p.name, p.name_en, p.sort_order, p.is_active, p.is_system, p.remark, p.logo, p.created_at, p.updated_at \
         ORDER BY p.sort_order DESC, p.id ASC"
    );
    let providers = sqlx::query_as(&state.db.format_query(&query_str))
        .fetch_all(&state.db.pool)
        .await?;
    Ok(Json(providers))
}

pub async fn create_provider(
    State(state): State<Arc<AppState>>,
    Json(mut req): Json<ClassificationRequest>,
) -> AppResult<Json<ModelProvider>> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "名称不能为空".to_string(),
        ));
    }

    // Check for duplicate name
    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM model_providers WHERE name = ?"),
    )
    .bind(&req.name)
    .fetch_optional(&state.db.pool)
    .await?;

    if exists.is_some() {
        return Err(crate::error::AppError::Conflict(
            "服务商名称已存在".to_string(),
        ));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let provider = sqlx::query_as(
        &state.db.format_query("INSERT INTO model_providers (name, name_en, sort_order, is_active, remark, logo) VALUES (?, ?, ?, ?, ?, ?) RETURNING *")
    )
    .bind(&req.name)
    .bind(name_en)
    .bind(req.sort_order)
    .bind(req.is_active)
    .bind(&req.remark)
    .bind(&req.logo)
    .fetch_one(&state.db.pool)
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(provider))
}

pub async fn update_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(mut req): Json<ClassificationRequest>,
) -> AppResult<Json<ModelProvider>> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "名称不能为空".to_string(),
        ));
    }

    // Check for duplicate name (excluding itself)
    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM model_providers WHERE name = ? AND id != ?"),
    )
    .bind(&req.name)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    if exists.is_some() {
        return Err(crate::error::AppError::Conflict(
            "服务商名称与其他记录重复".to_string(),
        ));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let provider = sqlx::query_as(
        &state.db.format_query("UPDATE model_providers SET name = ?, name_en = ?, sort_order = ?, is_active = ?, remark = ?, logo = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? RETURNING *")
    )
    .bind(&req.name)
    .bind(name_en)
    .bind(req.sort_order)
    .bind(req.is_active)
    .bind(&req.remark)
    .bind(&req.logo)
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(provider))
}

pub async fn delete_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let is_sys: i64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT is_system FROM model_providers WHERE id = ?"),
    )
    .bind(id)
    .fetch_one(&state.db.pool)
    .await
    .unwrap_or(0);

    if is_sys == 1 {
        return Err(crate::error::AppError::BadRequest(
            "系统内置服务商不允许删除".to_string(),
        ));
    }

    // NULL out references in models table
    sqlx::query(
        &state
            .db
            .format_query("UPDATE models SET provider_id = NULL WHERE provider_id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    // NULL out references in billing_rules table
    sqlx::query(
        &state
            .db
            .format_query("UPDATE billing_rules SET provider_id = NULL WHERE provider_id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM model_providers WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(serde_json::json!({ "success": true })))
}

// --- API Providers ---

pub async fn list_api_providers(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<Vec<ModelProvider>>> {
    let hide_sql = commercial_provider_hide_sql(&state, "p", true).await;
    let query_str = format!(
        "SELECT p.*, COUNT(m.id) as model_count FROM model_api_providers p \
         LEFT JOIN models m ON p.id = m.api_provider_id AND m.is_listed = 1{hide_sql} \
         GROUP BY p.id, p.name, p.name_en, p.sort_order, p.is_active, p.is_system, p.remark, p.logo, p.created_at, p.updated_at \
         ORDER BY p.sort_order DESC, p.id ASC"
    );
    let providers = sqlx::query_as(&state.db.format_query(&query_str))
        .fetch_all(&state.db.pool)
        .await?;
    Ok(Json(providers))
}

pub async fn create_api_provider(
    State(state): State<Arc<AppState>>,
    Json(mut req): Json<ClassificationRequest>,
) -> AppResult<Json<ModelProvider>> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "名称不能为空".to_string(),
        ));
    }

    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM model_api_providers WHERE name = ?"),
    )
    .bind(&req.name)
    .fetch_optional(&state.db.pool)
    .await?;
    if exists.is_some() {
        return Err(crate::error::AppError::Conflict(
            "API服务商名称已存在".to_string(),
        ));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let provider = sqlx::query_as(&state.db.format_query("INSERT INTO model_api_providers (name, name_en, sort_order, is_active, remark, logo) VALUES (?, ?, ?, ?, ?, ?) RETURNING *"))
        .bind(&req.name).bind(name_en).bind(req.sort_order).bind(req.is_active).bind(&req.remark).bind(&req.logo)
        .fetch_one(&state.db.pool).await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(provider))
}

pub async fn update_api_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(mut req): Json<ClassificationRequest>,
) -> AppResult<Json<ModelProvider>> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "名称不能为空".to_string(),
        ));
    }

    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM model_api_providers WHERE name = ? AND id != ?"),
    )
    .bind(&req.name)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    if exists.is_some() {
        return Err(crate::error::AppError::Conflict(
            "API服务商名称与其他记录重复".to_string(),
        ));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let provider = sqlx::query_as(&state.db.format_query("UPDATE model_api_providers SET name = ?, name_en = ?, sort_order = ?, is_active = ?, remark = ?, logo = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? RETURNING *"))
        .bind(&req.name).bind(name_en).bind(req.sort_order).bind(req.is_active).bind(&req.remark).bind(&req.logo).bind(id)
        .fetch_one(&state.db.pool).await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(provider))
}

pub async fn delete_api_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let is_sys: i64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT is_system FROM model_api_providers WHERE id = ?"),
    )
    .bind(id)
    .fetch_one(&state.db.pool)
    .await
    .unwrap_or(0);

    if is_sys == 1 {
        return Err(crate::error::AppError::BadRequest(
            "系统内置API服务商不允许删除".to_string(),
        ));
    }

    sqlx::query(
        &state
            .db
            .format_query("UPDATE models SET api_provider_id = NULL WHERE api_provider_id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM model_api_providers WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(serde_json::json!({ "success": true })))
}

// --- Types ---

pub async fn list_types(State(state): State<Arc<AppState>>) -> AppResult<Json<Vec<ModelType>>> {
    let query_str = "SELECT t.*, COUNT(m.id) as model_count FROM model_types t LEFT JOIN models m ON t.id = m.type_id AND m.is_listed = 1 GROUP BY t.id, t.name, t.name_en, t.sort_order, t.is_active, t.is_system, t.logo, t.default_features, t.created_at, t.updated_at ORDER BY t.sort_order DESC, t.id ASC";
    let types = sqlx::query_as(&state.db.format_query(query_str))
        .fetch_all(&state.db.pool)
        .await?;
    Ok(Json(types))
}

pub async fn create_type(
    State(state): State<Arc<AppState>>,
    Json(mut req): Json<ClassificationRequest>,
) -> AppResult<Json<ModelType>> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "名称不能为空".to_string(),
        ));
    }

    // Check for duplicate name
    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM model_types WHERE name = ?"),
    )
    .bind(&req.name)
    .fetch_optional(&state.db.pool)
    .await?;

    if exists.is_some() {
        return Err(crate::error::AppError::Conflict(
            "类型名称已存在".to_string(),
        ));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let model_type = sqlx::query_as(
        &state.db.format_query("INSERT INTO model_types (name, name_en, sort_order, is_active, logo) VALUES (?, ?, ?, ?, ?) RETURNING *")
    )
    .bind(&req.name)
    .bind(name_en)
    .bind(req.sort_order)
    .bind(req.is_active)
    .bind(&req.logo)
    .fetch_one(&state.db.pool)
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(model_type))
}

pub async fn update_type(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(mut req): Json<ClassificationRequest>,
) -> AppResult<Json<ModelType>> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "名称不能为空".to_string(),
        ));
    }

    // Check for duplicate name (excluding itself)
    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM model_types WHERE name = ? AND id != ?"),
    )
    .bind(&req.name)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    if exists.is_some() {
        return Err(crate::error::AppError::Conflict(
            "类型名称与其他记录重复".to_string(),
        ));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let video_preset_features =
        r#"["全能参考生视频","文生视频","图生视频","首尾帧生视频","编辑视频","延长视频"]"#;
    let model_type = sqlx::query_as(
        &state.db.format_query("UPDATE model_types SET name = ?, name_en = ?, sort_order = ?, is_active = ?, logo = ?, default_features = CASE WHEN ? = '视频' THEN ? ELSE default_features END, updated_at = CURRENT_TIMESTAMP WHERE id = ? RETURNING *")
    )
    .bind(&req.name)
    .bind(name_en)
    .bind(req.sort_order)
    .bind(req.is_active)
    .bind(&req.logo)
    .bind(&req.name)
    .bind(video_preset_features)
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(model_type))
}

pub async fn delete_type(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let is_sys: i64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT is_system FROM model_types WHERE id = ?"),
    )
    .bind(id)
    .fetch_one(&state.db.pool)
    .await
    .unwrap_or(0);

    if is_sys == 1 {
        return Err(crate::error::AppError::BadRequest(
            "系统内置类型不允许删除".to_string(),
        ));
    }

    // NULL out references in models table
    sqlx::query(
        &state
            .db
            .format_query("UPDATE models SET type_id = NULL WHERE type_id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    // NULL out references in billing_rules table
    sqlx::query(
        &state
            .db
            .format_query("UPDATE billing_rules SET type_id = NULL WHERE type_id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM model_types WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(serde_json::json!({ "success": true })))
}

#[derive(Debug, serde::Deserialize)]
pub struct StatsQuery {
    pub provider_id: Option<i64>,
    pub api_provider_id: Option<i64>,
    pub type_id: Option<i64>,
    /// `library` | `system` = 模型库；其余为上架模型
    pub source: Option<String>,
}

fn push_class_cond(conds: &mut Vec<String>, column: &str, id: Option<i64>) {
    if let Some(frag) = class_filter_sql(column, id) {
        conds.push(frag);
    }
}

/// 构造与 `fetch_listed_models` / `fetch_library_models` 完全同源的模型集合子查询：
/// - 运营模型：仅 `models (is_listed = 1)`
/// - 模型仓库：未被占位的系统预置目录 `model_library` UNION ALL `models (is_listed = 0)`
async fn stats_source_relation(state: &AppState, source: Option<&str>) -> String {
    let copy_filter = crate::api::models::volc_preset_hide_sql(state, "m.mid", true).await;
    if crate::db::preset_models::is_library_source(source) {
        let catalog_filter = crate::api::models::volc_preset_hide_sql(state, "m.mid", false).await;
        format!(
            "(SELECT id, provider_id, api_provider_id, type_id FROM model_library m \
             WHERE {}{catalog_filter} \
             UNION ALL \
             SELECT id, provider_id, api_provider_id, type_id FROM models m \
             WHERE m.is_listed = 0{copy_filter})",
            crate::db::preset_models::LIBRARY_CATALOG_FREE
        )
    } else {
        format!(
            "(SELECT id, provider_id, api_provider_id, type_id FROM models m \
             WHERE m.is_listed = 1{copy_filter})"
        )
    }
}

async fn count_classification_dim(
    state: &AppState,
    dim_table: &str,
    join_col: &str,
    source_relation: &str,
    cross: [(&str, Option<i64>); 2],
) -> AppResult<Vec<crate::models::ClassificationCount>> {
    let mut conds: Vec<String> = Vec::new();
    for (col, id) in cross {
        push_class_cond(&mut conds, col, id);
    }
    let join_extra = if conds.is_empty() {
        String::new()
    } else {
        format!(" AND {}", conds.join(" AND "))
    };
    let provider_hide = if matches!(dim_table, "model_providers" | "model_api_providers") {
        commercial_provider_hide_sql(state, "d", false).await
    } else {
        String::new()
    };
    let sql = format!(
        "SELECT d.id, d.name, d.name_en, d.logo, d.is_system, COUNT(m.id) AS count \
         FROM {dim_table} d \
         LEFT JOIN {source_relation} m ON d.id = m.{join_col}{join_extra} \
         WHERE d.is_active = 1{provider_hide} \
         GROUP BY d.id, d.name, d.name_en, d.logo, d.is_system \
         ORDER BY d.sort_order DESC, d.id ASC"
    );
    let formatted = state.db.format_query(&sql);
    let mut q = sqlx::query_as::<_, crate::models::ClassificationCount>(&formatted);
    for (_, id) in cross {
        if let Some(id) = class_filter_bind(id) {
            q = q.bind(id);
        }
    }
    Ok(q.fetch_all(&state.db.pool).await?)
}

async fn count_unclassified(
    state: &AppState,
    source_relation: &str,
    null_column: &str,
    cross: [(&str, Option<i64>); 2],
) -> AppResult<i64> {
    let mut conds = vec![format!("{null_column} IS NULL")];
    for (col, id) in cross {
        push_class_cond(&mut conds, col, id);
    }
    let formatted = state.db.format_query(&format!(
        "SELECT COUNT(*) FROM {source_relation} m WHERE {}",
        conds.join(" AND ")
    ));
    let mut q = sqlx::query_scalar::<_, i64>(&formatted);
    for (_, id) in cross {
        if let Some(id) = class_filter_bind(id) {
            q = q.bind(id);
        }
    }
    Ok(q.fetch_one(&state.db.pool).await?)
}

/// 分类统计接口 — 每个维度的 count 基于"排除自身、保留其他维度"的交叉筛选
/// 例如选中 api_provider_id=1 后：
///   - 官方服务商 count = 满足 api_provider_id=1 + type_id(如有) 的模型数
///   - API服务商 count = 满足 provider_id(如有) + type_id(如有) 的模型数（排除自身）
///   - 类型 count = 满足 api_provider_id=1 + provider_id(如有) 的模型数
///
/// `0` 表示未分类（IS NULL），与列表接口一致。
pub async fn get_classifications_stats(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(query): axum::extract::Query<StatsQuery>,
) -> AppResult<Json<ClassificationsResponse>> {
    let source_relation = stats_source_relation(&state, query.source.as_deref()).await;

    let providers = count_classification_dim(
        &state,
        "model_providers",
        "provider_id",
        &source_relation,
        [
            ("m.api_provider_id", query.api_provider_id),
            ("m.type_id", query.type_id),
        ],
    )
    .await?;

    let api_providers = count_classification_dim(
        &state,
        "model_api_providers",
        "api_provider_id",
        &source_relation,
        [
            ("m.provider_id", query.provider_id),
            ("m.type_id", query.type_id),
        ],
    )
    .await?;

    let types = count_classification_dim(
        &state,
        "model_types",
        "type_id",
        &source_relation,
        [
            ("m.provider_id", query.provider_id),
            ("m.api_provider_id", query.api_provider_id),
        ],
    )
    .await?;

    let unclassified_providers = count_unclassified(
        &state,
        &source_relation,
        "m.provider_id",
        [
            ("m.api_provider_id", query.api_provider_id),
            ("m.type_id", query.type_id),
        ],
    )
    .await?;
    let unclassified_api_providers = count_unclassified(
        &state,
        &source_relation,
        "m.api_provider_id",
        [
            ("m.provider_id", query.provider_id),
            ("m.type_id", query.type_id),
        ],
    )
    .await?;
    let unclassified_types = count_unclassified(
        &state,
        &source_relation,
        "m.type_id",
        [
            ("m.provider_id", query.provider_id),
            ("m.api_provider_id", query.api_provider_id),
        ],
    )
    .await?;

    let custom = crate::api::models::count_source_models(
        &state,
        false,
        query.provider_id,
        query.api_provider_id,
        query.type_id,
    )
    .await?;
    let library = crate::api::models::count_source_models(
        &state,
        true,
        query.provider_id,
        query.api_provider_id,
        query.type_id,
    )
    .await?;

    Ok(Json(ClassificationsResponse {
        providers,
        api_providers,
        types,
        unclassified_providers,
        unclassified_api_providers,
        unclassified_types,
        source_counts: SourceModelCounts { custom, library },
    }))
}
