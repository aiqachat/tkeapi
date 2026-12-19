/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use axum::{
    extract::{Extension, Path, State},
    response::{IntoResponse, Response},
    Json,
};
use rand::Rng;
use sqlx::Row;
use std::sync::Arc;

use crate::error::AppResult;
use crate::models::{CreateModelRequest, Model, ModelListResponse, UpdateModelRequest};
use crate::AppState;

#[derive(Debug, serde::Deserialize)]
pub struct ModelQuery {
    pub provider_id: Option<i64>,
    pub api_provider_id: Option<i64>,
    pub type_id: Option<i64>,
    pub page_size: Option<i64>,
    /// `library` | `system` = 模型库；其余为上架模型
    pub source: Option<String>,
}

/// `None` = 全部，`Some(0)` = 未分类（IS NULL），`Some(n)` = 指定 id。列名仅硬编码。
pub(crate) fn class_filter_sql(column: &str, id: Option<i64>) -> Option<String> {
    match id {
        None => None,
        Some(0) => Some(format!("{column} IS NULL")),
        Some(_) => Some(format!("{column} = ?")),
    }
}

pub(crate) fn class_filter_bind(id: Option<i64>) -> Option<i64> {
    id.filter(|n| *n > 0)
}

fn model_list_where(query: &ModelQuery) -> String {
    let mut sql = String::from(" WHERE 1=1");
    for (col, id) in [
        ("provider_id", query.provider_id),
        ("api_provider_id", query.api_provider_id),
        ("type_id", query.type_id),
    ] {
        if let Some(frag) = class_filter_sql(col, id) {
            sql.push_str(" AND ");
            sql.push_str(&frag);
        }
    }
    sql
}

/// 与 [`model_list_where`] 占位符顺序一致（仅 `>0` 的 id 需要 bind）
fn model_filter_ids(query: &ModelQuery) -> impl Iterator<Item = i64> + '_ {
    [query.provider_id, query.api_provider_id, query.type_id]
        .into_iter()
        .filter_map(class_filter_bind)
}

pub async fn list_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
    axum::extract::Query(query): axum::extract::Query<ModelQuery>,
) -> AppResult<Response> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(
        &ctx,
        "models.list|channels.groups|channels.configs|marketing.redemptions|users.list|plugin:mcp_service|plugin:marketing_membership|plugin:volcengine_ark_monitor|plugin:model_marketplace|plugin:playground_2026|plugin:playground",
    ) {
        return Err(crate::error::AppError::Forbidden(
            "无权查看后台模型列表".to_string(),
        ));
    }
    let library = crate::db::preset_models::is_library_source(query.source.as_deref());
    let class_sql = model_list_where(&query);

    let mut models = if library {
        fetch_library_models(&state, &query, &class_sql).await?
    } else {
        fetch_listed_models(&state, &query, &class_sql).await?
    };

    let limit = query.page_size.filter(|&p| p > 0).map(|p| p.min(10_000));
    let total = models.len() as i64;
    if let Some(ps) = limit {
        models.truncate(ps as usize);
    }

    let active_mirror =
        crate::api::plugins::tkeapi_model_source::resale::find_active_mirror_source(&state.db)
            .await;

    Ok(Json(ModelListResponse {
        data: models,
        total,
        active_mirror,
    })
    .into_response())
}

/// 插件关闭时，运营模型与模型仓库都不展示 MediaKit 与商业版私有预设 mid 及其上架副本。
/// 插件开启时，这些行都展示，不因 `is_active` 被拿掉。
/// `track_copies` 为真时额外看 `library_mid`，只用于 `models` 表。
pub(crate) async fn volc_preset_hide_sql(
    state: &AppState,
    col: &str,
    track_copies: bool,
) -> String {
    let volc_sql = {
        #[cfg(feature = "plugin_volcengine_enhance")]
        {
            crate::api::plugins::volc_inactive_filter_sql(state, col, track_copies).await
        }
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        {
            let list = crate::db::migrations::helpers::volc_mediakit_image::ENHANCE_MIDS
                .iter()
                .map(|m| format!("'{m}'"))
                .collect::<Vec<_>>()
                .join(", ");
            let hidden = format!("({col} IS NULL OR {col} NOT IN ({list}))");
            if !track_copies {
                format!(" AND {hidden}")
            } else {
                let lib = match col.rsplit_once('.') {
                    Some((alias, _)) if !alias.is_empty() => format!("{alias}.library_mid"),
                    _ => "library_mid".to_string(),
                };
                format!(" AND {hidden} AND ({lib} IS NULL OR {lib} = '' OR {lib} NOT IN ({list}))")
            }
        }
    };
    let commercial_sql = {
        #[cfg(feature = "commercial_plugins")]
        {
            crate::api::plugins::commercial_preset_models::inactive_model_filter_sql(
                state,
                col,
                track_copies,
            )
            .await
        }
        #[cfg(not(feature = "commercial_plugins"))]
        {
            let _ = state;
            let list = "'310009', '310010'";
            let hidden = format!("({col} IS NULL OR {col} NOT IN ({list}))");
            if !track_copies {
                format!(" AND {hidden}")
            } else {
                let lib = match col.rsplit_once('.') {
                    Some((alias, _)) if !alias.is_empty() => format!("{alias}.library_mid"),
                    _ => "library_mid".to_string(),
                };
                format!(" AND {hidden} AND ({lib} IS NULL OR {lib} = '' OR {lib} NOT IN ({list}))")
            }
        }
    };
    format!("{volc_sql}{commercial_sql}")
}

/// 判断模型（按 `mid` 或 `library_mid`）是否归属系统插件；命中时返回 `(plugin_name, fallback_title)`。
pub(crate) fn system_plugin_for_model(
    mid: &str,
    library_mid: Option<&str>,
) -> Option<(&'static str, &'static str)> {
    let mids = crate::db::migrations::helpers::volc_mediakit_image::ENHANCE_MIDS;
    let is_volc = mids.contains(&mid.trim())
        || library_mid
            .map(str::trim)
            .is_some_and(|lm| !lm.is_empty() && mids.contains(&lm));
    if is_volc {
        return Some(("volcengine_enhance", "火山引擎 AI MediaKit 插件"));
    }
    #[cfg(feature = "commercial_plugins")]
    {
        let cp = crate::api::plugins::commercial_preset_models::is_preset_mid;
        if cp(mid)
            || library_mid
                .map(str::trim)
                .is_some_and(|lm| !lm.is_empty() && cp(lm))
        {
            return Some((
                crate::api::plugins::commercial_preset_models::PLUGIN_NAME,
                crate::api::plugins::commercial_preset_models::PLUGIN_TITLE,
            ));
        }
    }
    None
}

/// 返回系统插件预置模型的规范目录 mid（优先命中 `library_mid`，其次 `mid`）。
fn system_plugin_preset_mid<'a>(mid: &'a str, library_mid: Option<&'a str>) -> Option<&'a str> {
    let is_preset = |m: &str| {
        if crate::db::migrations::helpers::volc_mediakit_image::ENHANCE_MIDS.contains(&m) {
            return true;
        }
        #[cfg(feature = "commercial_plugins")]
        if crate::api::plugins::commercial_preset_models::is_preset_mid(m) {
            return true;
        }
        false
    };
    if let Some(lm) = library_mid.map(str::trim).filter(|lm| !lm.is_empty()) {
        if is_preset(lm) {
            return Some(lm);
        }
    }
    let trimmed = mid.trim();
    is_preset(trimmed).then_some(trimmed)
}

/// 为后台模型列表填充系统插件归属标签（优先读取 `plugins.title`，查不到时回退静态名称）。
pub(crate) async fn attach_plugin_sources(pool: &sqlx::PgPool, models: &mut [Model]) {
    let mut needed: Vec<&'static str> = Vec::new();
    for m in models.iter() {
        if let Some((pname, _)) = system_plugin_for_model(&m.mid, m.library_mid.as_deref()) {
            if !needed.contains(&pname) {
                needed.push(pname);
            }
        }
    }
    if needed.is_empty() {
        return;
    }
    let names: Vec<String> = needed.iter().map(|s| (*s).to_string()).collect();
    let titles: std::collections::HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT name, title FROM plugins WHERE name = ANY($1) AND title <> ''",
    )
    .bind(&names)
    .fetch_all(pool)
    .await
    .unwrap_or_default()
    .into_iter()
    .collect();

    for m in models.iter_mut() {
        if let Some((pname, fallback)) = system_plugin_for_model(&m.mid, m.library_mid.as_deref()) {
            let title = titles
                .get(pname)
                .cloned()
                .unwrap_or_else(|| fallback.to_string());
            m.plugin_source = Some(crate::models::ModelPluginSource {
                plugin_name: pname.to_string(),
                plugin_title: title,
            });
        }
    }
}

/// 判断已启用渠道（`status = 1`）的上游关联是否可用（与模型广场 `ha_subchannels` 判定严格一致）。
fn is_channel_upstream_usable(
    provider_type: &str,
    preset_id: Option<i64>,
    config_json: &str,
    is_preset_active: impl Fn(i64) -> bool,
) -> bool {
    if provider_type == "high_availability_group" {
        serde_json::from_str::<serde_json::Value>(config_json)
            .ok()
            .and_then(|v| {
                v.get("sub_channels")?.as_array().map(|arr| {
                    arr.iter().any(|sid_val| {
                        sid_val
                            .as_i64()
                            .or_else(|| sid_val.as_str()?.trim().parse::<i64>().ok())
                            .is_some_and(&is_preset_active)
                    })
                })
            })
            .unwrap_or(false)
    } else if let Some(pid) = preset_id.filter(|&id| id > 0) {
        is_preset_active(pid)
    } else {
        true
    }
}

/// 提取全部已启用且上游预设可用的渠道所绑定的模型标识集合（与模型广场可用性判定同口径）。
fn collect_usable_channel_tokens(
    active_channels: &[crate::models::Channel],
    configs_map: &std::collections::HashMap<i64, crate::models::ChannelConfig>,
) -> std::collections::HashSet<String> {
    let mut bound_tokens = std::collections::HashSet::new();
    for ch in active_channels {
        let usable =
            is_channel_upstream_usable(&ch.provider_type, ch.preset_id, &ch.config, |pid| {
                configs_map.get(&pid).is_some_and(|cfg| cfg.status == 1)
            });
        if !usable {
            continue;
        }
        for token in ch.get_models() {
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                bound_tokens.insert(trimmed.to_string());
            }
        }
    }
    bound_tokens
}

fn is_model_channel_bound(
    mid: &str,
    model_id: &str,
    bound_tokens: &std::collections::HashSet<String>,
) -> bool {
    let mid = mid.trim();
    let model_id = model_id.trim();
    let is_six_digits = model_id.len() == 6 && model_id.bytes().all(|b| b.is_ascii_digit());
    (!mid.is_empty() && bound_tokens.contains(mid))
        || (!model_id.is_empty() && !is_six_digits && bound_tokens.contains(model_id))
}

/// 为后台运营模型填充可用渠道绑定状态（与模型广场可用性判定同口径，复用 5s 内存缓存零 DB 放大）。
pub(crate) async fn attach_channel_status(db: &crate::db::Database, models: &mut [Model]) {
    if models.is_empty() {
        return;
    }
    let Ok(active_channels) = crate::relay::router::get_cached_active_channels(db).await else {
        return;
    };
    let Ok(configs_map) = crate::relay::router::get_cached_channel_configs(db).await else {
        return;
    };

    let bound_tokens = collect_usable_channel_tokens(&active_channels, &configs_map);
    for m in models.iter_mut() {
        m.has_channel = Some(is_model_channel_bound(&m.mid, &m.model_id, &bound_tokens));
    }
}

async fn fetch_listed_models(
    state: &AppState,
    query: &ModelQuery,
    class_sql: &str,
) -> AppResult<Vec<Model>> {
    let volc_filter = volc_preset_hide_sql(state, "mid", true).await;

    let where_sql = format!(
        "{class_sql}{volc_filter}{}",
        crate::db::preset_models::LISTED_ONLY
    );
    let list_sql = format!("SELECT m.*, t.name AS type_name FROM models m LEFT JOIN model_types t ON m.type_id = t.id{where_sql} ORDER BY m.sort_order DESC, m.id DESC");
    let formatted_sql = state.db.format_query(&list_sql);
    let mut q = sqlx::query_as::<_, Model>(&formatted_sql);
    for id in model_filter_ids(query) {
        q = q.bind(id);
    }
    let mut models = q.fetch_all(&state.db.pool).await?;
    let mut tkeapi_map =
        crate::api::plugins::tkeapi_model_source::resale::load_model_tkeapi_sources_map(&state.db)
            .await;
    for m in &mut models {
        if let Some(sources) = tkeapi_map.remove(&m.id) {
            m.tkeapi_sources = sources;
        }
    }
    attach_plugin_sources(&state.db.pool, &mut models).await;
    attach_channel_status(&state.db, &mut models).await;
    crate::relay::model_last_used::overlay_pending_last_used(&mut models);
    Ok(models)
}

async fn fetch_library_models(
    state: &AppState,
    query: &ModelQuery,
    class_sql: &str,
) -> AppResult<Vec<Model>> {
    let catalog_filter = volc_preset_hide_sql(state, "mid", false).await;
    let copy_filter = volc_preset_hide_sql(state, "mid", true).await;

    // 1. 系统预置目录（model_library 表）
    let catalog_sql = format!(
        "SELECT {} FROM model_library m{class_sql}{catalog_filter} AND {} ORDER BY sort_order DESC, id DESC",
        crate::db::preset_models::LIBRARY_MODEL_COLUMNS,
        crate::db::preset_models::LIBRARY_CATALOG_FREE
    );
    let formatted_catalog_sql = state.db.format_query(&catalog_sql);
    let mut cq = sqlx::query_as::<_, Model>(&formatted_catalog_sql);
    for id in model_filter_ids(query) {
        cq = cq.bind(id);
    }
    let mut catalog = cq.fetch_all(&state.db.pool).await?;
    for m in &mut catalog {
        m.library_kind = Some("catalog".into());
        m.is_listed = 0;
    }

    // 2. 不在运营列表的模型行。进仓库即表示未上架，不再单独标「已下架」；排除 TKEAPI 模型源专属模型避免污染仓库。
    let unlisted_sql = format!(
        "SELECT m.*, t.name AS type_name FROM models m LEFT JOIN model_types t ON m.type_id = t.id{class_sql}{copy_filter} AND m.is_listed = 0{} ORDER BY m.sort_order DESC, m.id DESC",
        crate::api::plugins::tkeapi_model_source::resale::EXCLUDE_TKEAPI_SOURCE_MODELS_FROM_LIBRARY_SQL
    );
    let formatted_unlisted_sql = state.db.format_query(&unlisted_sql);
    let mut uq = sqlx::query_as::<_, Model>(&formatted_unlisted_sql);
    for id in model_filter_ids(query) {
        uq = uq.bind(id);
    }
    let mut unlisted = uq.fetch_all(&state.db.pool).await?;
    let mut tkeapi_map = if unlisted.is_empty() {
        std::collections::HashMap::new()
    } else {
        crate::api::plugins::tkeapi_model_source::resale::load_model_tkeapi_sources_map(&state.db)
            .await
    };
    for m in &mut unlisted {
        m.library_kind = Some("unlisted".into());
        if let Some(sources) = tkeapi_map.remove(&m.id) {
            m.tkeapi_sources = sources;
        }
    }

    // 3. 合并：catalog 在前，unlisted 在后
    catalog.extend(unlisted);
    attach_plugin_sources(&state.db.pool, &mut catalog).await;
    Ok(catalog)
}

async fn scalar_count(state: &AppState, sql: &str, ids: &[i64]) -> AppResult<i64> {
    let formatted = state.db.format_query(sql);
    let mut q = sqlx::query_scalar::<_, i64>(&formatted);
    for id in ids {
        q = q.bind(*id);
    }
    Ok(q.fetch_one(&state.db.pool).await?)
}

/// 与 [`fetch_listed_models`] / [`fetch_library_models`] 同一 WHERE，只返回条数。
pub(crate) async fn count_source_models(
    state: &AppState,
    library: bool,
    provider_id: Option<i64>,
    api_provider_id: Option<i64>,
    type_id: Option<i64>,
) -> AppResult<i64> {
    let query = ModelQuery {
        provider_id,
        api_provider_id,
        type_id,
        page_size: None,
        source: None,
    };
    let class_sql = model_list_where(&query);
    let ids: Vec<i64> = model_filter_ids(&query).collect();
    let catalog_filter = volc_preset_hide_sql(state, "mid", false).await;
    let copy_filter = volc_preset_hide_sql(state, "mid", true).await;

    if !library {
        return scalar_count(
            state,
            &format!(
                "SELECT COUNT(*) FROM models{class_sql}{copy_filter}{}",
                crate::db::preset_models::LISTED_ONLY
            ),
            &ids,
        )
        .await;
    }

    let catalog = scalar_count(
        state,
        &format!(
            "SELECT COUNT(*) FROM model_library m{class_sql}{catalog_filter} AND {}",
            crate::db::preset_models::LIBRARY_CATALOG_FREE
        ),
        &ids,
    )
    .await?;
    let unlisted = scalar_count(
        state,
        &format!(
            "SELECT COUNT(*) FROM models m{class_sql}{copy_filter} AND m.is_listed = 0{}",
            crate::api::plugins::tkeapi_model_source::resale::EXCLUDE_TKEAPI_SOURCE_MODELS_FROM_LIBRARY_SQL
        ),
        &ids,
    )
    .await?;
    Ok(catalog + unlisted)
}

pub(crate) async fn allocate_listed_mid(state: &AppState) -> AppResult<String> {
    loop {
        let candidate: String = {
            let n: u32 = rand::thread_rng().gen_range(300000..=309999);
            n.to_string()
        };
        let taken: Option<i64> =
            sqlx::query_scalar(&state.db.format_query("SELECT id FROM models WHERE mid = ?"))
                .bind(&candidate)
                .fetch_optional(&state.db.pool)
                .await?;
        if taken.is_none() {
            return Ok(candidate);
        }
    }
}

async fn is_chat_type_id(state: &AppState, type_id: Option<i64>) -> AppResult<bool> {
    let Some(tid) = type_id else {
        return Ok(false);
    };
    let name: Option<String> =
        sqlx::query_scalar(&state.db.format_query("SELECT name FROM model_types WHERE id = ?"))
            .bind(tid)
            .fetch_optional(&state.db.pool)
            .await?;
    Ok(name.is_some_and(|n| n.contains("聊天")))
}

pub async fn create_model(
    State(state): State<Arc<AppState>>,
    Json(mut req): Json<CreateModelRequest>,
) -> AppResult<Json<Model>> {
    crate::api::plugins::tkeapi_model_source::resale::reject_if_mirror_blocks_local_model_mutation(
        &state.db,
        "手动新增站点模型",
    )
    .await?;
    req.name = req.name.trim().to_string();
    req.model_id = req.model_id.trim().to_string();

    if req.name.is_empty() || req.model_id.is_empty() {
        return Err(crate::error::AppError::BadRequest(
            "名称和模型 ID 不能为空".to_string(),
        ));
    }

    // mid 是唯一标识，允许 name 和 model_id 重复（不同 mid 可对应相同 model_id，用于差异化计费）
    let mid = allocate_listed_mid(&state).await?;

    // 过滤掉不存在或已禁用的规则 ID，防止脏数据入库
    let forward_rule_ids = valid_forward_rule_ids(&state, req.forward_rule_ids.as_deref()).await?;

    let pre_deduction = validate_pre_deduction(req.pre_deduction)?;
    ensure_active_billing_rule(&state, req.billing_rule_id).await?;
    let site_discount = req.site_discount.unwrap_or(1.0);
    let site_discount_enabled = req.site_discount_enabled.unwrap_or(1);
    let voucher_site_discount = req.voucher_site_discount.unwrap_or(1.0);
    let voucher_site_discount_enabled = req.voucher_site_discount_enabled.unwrap_or(0);
    let global_discount = req.global_discount.unwrap_or(1.0);
    let global_discount_enabled = req.global_discount_enabled.unwrap_or(0);
    let is_chat_cache_read =
        is_chat_cache_read_config(&state, req.type_id, req.billing_rule_id).await?;
    let cr_pair = |parent_en: i64, reg: f64, req_en: Option<i64>, req_disc: Option<f64>| {
        let en = if is_chat_cache_read && parent_en == 1 { req_en.unwrap_or(0) } else { 0 };
        (en, if en == 1 { req_disc.unwrap_or(reg) } else { reg })
    };
    let (cache_read_site_discount_enabled, cache_read_site_discount) =
        cr_pair(site_discount_enabled, site_discount, req.cache_read_site_discount_enabled, req.cache_read_site_discount);
    let (cache_read_voucher_site_discount_enabled, cache_read_voucher_site_discount) =
        cr_pair(voucher_site_discount_enabled, voucher_site_discount, req.cache_read_voucher_site_discount_enabled, req.cache_read_voucher_site_discount);
    let (cache_read_global_discount_enabled, cache_read_global_discount) =
        cr_pair(global_discount_enabled, global_discount, req.cache_read_global_discount_enabled, req.cache_read_global_discount);
    let discount_schedule = req.discount_schedule.clone().unwrap_or_default();
    let mut cache_hit_policy = crate::relay::cache_control::validate_cache_hit_policy(
        req.cache_hit_policy.as_deref().unwrap_or(""),
    )
    .map_err(crate::error::AppError::BadRequest)?;
    if !cache_hit_policy.is_empty() && !is_chat_type_id(&state, req.type_id).await? {
        cache_hit_policy.clear();
    }
    validate_unified_model_discounts(
        (site_discount, voucher_site_discount, global_discount),
        (
            cache_read_site_discount,
            cache_read_voucher_site_discount,
            cache_read_global_discount,
        ),
        (site_discount_enabled, global_discount_enabled),
        (
            cache_read_site_discount_enabled,
            cache_read_global_discount_enabled,
        ),
        is_chat_cache_read,
        &discount_schedule,
    )?;
    log_limited_discount_risk(
        &format!("models mid={} {}", mid, req.name),
        &discount_schedule,
        site_discount,
        site_discount_enabled,
    );

    let original_id = req.original_id.unwrap_or_default();
    let model_id_alias = req.model_id_alias.unwrap_or_default();

    let is_active = req.is_active.unwrap_or(1);
    let enable_log_content = req.enable_log_content.unwrap_or(0);
    let sort_order = req.sort_order.unwrap_or(0);

    let new_id = sqlx::query(
        &state.db.format_query(r#"INSERT INTO models (mid, name, model_id, original_id, model_id_alias, provider_id, api_provider_id, type_id, forward_rule_ids, billing_rule_id, pre_deduction, site_discount, site_discount_enabled, voucher_site_discount, voucher_site_discount_enabled, global_discount, global_discount_enabled, cache_read_site_discount, cache_read_site_discount_enabled, cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled, cache_read_global_discount, cache_read_global_discount_enabled, discount_schedule, cache_hit_policy, is_active, enable_log_content, library_mid, is_listed, logo, remark, description, feature_attributes, sort_order)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, 1, ?, ?, ?, ?, ?)
           RETURNING id"#)
    )
    .bind(&mid)
    .bind(&req.name)
    .bind(&req.model_id)
    .bind(&original_id)
    .bind(&model_id_alias)
    .bind(req.provider_id)
    .bind(req.api_provider_id)
    .bind(req.type_id)
    .bind(forward_rule_ids)
    .bind(req.billing_rule_id)
    .bind(pre_deduction)
    .bind(site_discount)
    .bind(site_discount_enabled)
    .bind(voucher_site_discount)
    .bind(voucher_site_discount_enabled)
    .bind(global_discount)
    .bind(global_discount_enabled)
    .bind(cache_read_site_discount)
    .bind(cache_read_site_discount_enabled)
    .bind(cache_read_voucher_site_discount)
    .bind(cache_read_voucher_site_discount_enabled)
    .bind(cache_read_global_discount)
    .bind(cache_read_global_discount_enabled)
    .bind(&discount_schedule)
    .bind(&cache_hit_policy)
    .bind(is_active)
    .bind(enable_log_content)
    .bind(&req.logo)
    .bind(&req.remark)
    .bind(&req.description)
    .bind(&req.feature_attributes)
    .bind(sort_order)
    .fetch_one(&state.db.pool)
    .await?
    .get::<i64, _>("id");

    let mut model: Model =
        sqlx::query_as(&state.db.format_query("SELECT * FROM models WHERE id = ?"))
            .bind(new_id)
            .fetch_one(&state.db.pool)
            .await?;
    attach_channel_status(&state.db, std::slice::from_mut(&mut model)).await;

    crate::api::plugins::lock_pg2026_model_scheme_by_mid(
        &state,
        new_id,
        &model.mid,
        model.library_mid.as_deref(),
        &model.model_id,
    )
    .await;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(model))
}

async fn insert_model_from_library(state: &AppState, src: &Model) -> AppResult<i64> {
    let mid = allocate_listed_mid(state).await?;
    let pre_deduction = if src.pre_deduction.is_finite() && src.pre_deduction > 0.0 {
        crate::money::round_money(src.pre_deduction)
    } else {
        1.0
    };

    let new_id = sqlx::query(
        &state.db.format_query(
            r#"INSERT INTO models (
                    mid, name, model_id, original_id, model_id_alias,
                    provider_id, api_provider_id, type_id, forward_rule_ids,
                    billing_rule_id, pre_deduction, site_discount, site_discount_enabled,
                    voucher_site_discount, voucher_site_discount_enabled,
                    global_discount, global_discount_enabled,
                    cache_read_site_discount, cache_read_site_discount_enabled,
                    cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled,
                    cache_read_global_discount, cache_read_global_discount_enabled,
                    discount_schedule, is_active, enable_log_content,
                    library_mid, is_listed, logo, remark, description, feature_attributes, sort_order
               )
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?, ?, ?)
               RETURNING id"#,
        ),
    )
    .bind(&mid)
    .bind(&src.name)
    .bind(&src.model_id)
    .bind(&src.original_id)
    .bind(&src.model_id_alias)
    .bind(src.provider_id)
    .bind(src.api_provider_id)
    .bind(src.type_id)
    .bind(&src.forward_rule_ids)
    .bind(src.billing_rule_id)
    .bind(pre_deduction)
    .bind(src.site_discount)
    .bind(src.site_discount_enabled)
    .bind(src.voucher_site_discount)
    .bind(src.voucher_site_discount_enabled)
    .bind(src.global_discount)
    .bind(src.global_discount_enabled)
    .bind(crate::models::normalize_positive_discount(src.cache_read_site_discount))
    .bind(src.cache_read_site_discount_enabled)
    .bind(crate::models::normalize_positive_discount(src.cache_read_voucher_site_discount))
    .bind(src.cache_read_voucher_site_discount_enabled)
    .bind(crate::models::normalize_positive_discount(src.cache_read_global_discount))
    .bind(src.cache_read_global_discount_enabled)
    .bind(&src.discount_schedule)
    .bind(src.is_active)
    .bind(src.enable_log_content)
    .bind(&src.mid)
    .bind(&src.logo)
    .bind(&src.remark)
    .bind(&src.description)
    .bind(&src.feature_attributes)
    .bind(src.sort_order)
    .fetch_one(&state.db.pool)
    .await?
    .get::<i64, _>("id");

    crate::api::plugins::lock_pg2026_model_scheme_by_mid(
        state,
        new_id,
        &mid,
        Some(src.mid.as_str()),
        &src.model_id,
    )
    .await;

    Ok(new_id)
}

/// 确保指定预置 `mid` 已在运营模型列表上架（幂等）：已上架则跳过；仓库已有下架行则直接重新上架；否则从 `model_library` 首次上架。
#[cfg(feature = "plugin_volcengine_enhance")]
pub(crate) async fn ensure_library_preset_listed(
    state: &AppState,
    preset_mid: &str,
) -> AppResult<()> {
    let existing: Option<(i64, i64, Option<i64>)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT id, is_listed, billing_rule_id FROM models \
             WHERE (library_mid = ? AND library_mid <> '') OR mid = ? \
             ORDER BY is_listed DESC, id DESC LIMIT 1",
        ),
    )
    .bind(preset_mid)
    .bind(preset_mid)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some((existing_id, is_listed, rule_id)) = existing {
        if is_listed == 1 {
            return Ok(());
        }
        ensure_active_billing_rule(state, rule_id).await?;
        sqlx::query(&state.db.format_query(
            "UPDATE models SET is_listed = 1, \
             pre_deduction = CASE WHEN pre_deduction > 0 THEN pre_deduction ELSE 1.0 END, \
             updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(existing_id)
        .execute(&state.db.pool)
        .await?;
        return Ok(());
    }

    let src: Model = sqlx::query_as(&format!(
        "SELECT {} FROM model_library WHERE mid = $1",
        crate::db::preset_models::LIBRARY_MODEL_COLUMNS
    ))
    .bind(preset_mid)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| {
        crate::error::AppError::NotFound(format!("模型仓库中未找到预置模型 ({preset_mid})"))
    })?;
    ensure_active_billing_rule(state, src.billing_rule_id).await?;
    insert_model_from_library(state, &src).await?;
    Ok(())
}

/// 将指定预置 `mid` 从运营模型列表下架回模型仓库（幂等；保留原 `is_active` 与自定义配置）。
#[cfg(feature = "plugin_volcengine_enhance")]
pub(crate) async fn unlist_library_preset(state: &AppState, preset_mid: &str) -> AppResult<()> {
    sqlx::query(&state.db.format_query(
        "UPDATE models SET is_listed = 0, updated_at = CURRENT_TIMESTAMP \
         WHERE is_listed = 1 AND ((library_mid = ? AND library_mid <> '') OR mid = ?)",
    ))
    .bind(preset_mid)
    .bind(preset_mid)
    .execute(&state.db.pool)
    .await?;
    Ok(())
}

/// 从模型库复制一份到上架模型；新 mid，目录后续更新不影响这份。
pub async fn publish_library_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<Model>> {
    crate::api::plugins::tkeapi_model_source::resale::reject_if_mirror_blocks_local_model_mutation(
        &state.db,
        "从模型仓库手动上架模型",
    )
    .await?;
    let src: Model = sqlx::query_as(&format!(
        "SELECT {} FROM model_library WHERE id = $1",
        crate::db::preset_models::LIBRARY_MODEL_COLUMNS
    ))
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("模型库中未找到该模型".to_string()))?;

    let existing: Option<(i64, i64)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT id, is_listed FROM models WHERE (library_mid = ? AND library_mid <> '') OR mid = ? ORDER BY is_listed DESC, id DESC LIMIT 1"
        )
    )
    .bind(&src.mid)
    .bind(&src.mid)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some((_existing_id, is_listed)) = existing {
        if is_listed == 1 {
            return Err(crate::error::AppError::BadRequest(
                "该模型已在运营模型中上架，不能重复上架".to_string(),
            ));
        } else {
            return Err(crate::error::AppError::BadRequest(
                "该模型已存在于仓库（已下架状态），请在仓库中直接点击重新上架".to_string(),
            ));
        }
    }
    ensure_active_billing_rule(&state, src.billing_rule_id).await?;

    let new_id = insert_model_from_library(&state, &src).await?;

    let mut model: Model =
        sqlx::query_as(&state.db.format_query("SELECT * FROM models WHERE id = ?"))
            .bind(new_id)
            .fetch_one(&state.db.pool)
            .await?;
    attach_channel_status(&state.db, std::slice::from_mut(&mut model)).await;

    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(model))
}

pub async fn unlist_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<Model>> {
    let row: Option<(i64, Option<String>)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT is_listed, library_mid FROM models WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    match row {
        None => return Err(crate::error::AppError::NotFound("模型不存在".to_string())),
        Some((v, _)) if v != 1 => {
            return Err(crate::error::AppError::BadRequest(
                "该模型已下架".to_string(),
            ))
        }
        Some((_, library_mid)) => {
            let from_library = library_mid
                .as_deref()
                .map(str::trim)
                .is_some_and(|mid| !mid.is_empty());
            if !from_library
                && crate::api::plugins::tkeapi_model_source::resale::is_tkeapi_source_bound_model(
                    &state.db, id,
                )
                .await?
            {
                return Err(crate::error::AppError::BadRequest(
                    "源自 TKEAPI 模型源的模型不支持下架到模型仓库，请直接删除或在「TKEAPI模型源运营」插件中取消售卖".to_string(),
                ));
            }
        }
    }
    sqlx::query(&state.db.format_query(
        "UPDATE models SET is_listed = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    let model = sqlx::query_as(&state.db.format_query("SELECT * FROM models WHERE id = ?"))
        .bind(id)
        .fetch_one(&state.db.pool)
        .await?;
    crate::api::plugins::tkeapi_model_source::resale::on_local_model_changed(&state, id, None)
        .await;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(model))
}

pub async fn relist_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<Model>> {
    crate::api::plugins::tkeapi_model_source::resale::reject_if_mirror_blocks_local_model_mutation(
        &state.db,
        "从模型仓库重新上架模型",
    )
    .await?;
    let listed: Option<(i64, Option<i64>)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT is_listed, billing_rule_id FROM models WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    match listed {
        None => return Err(crate::error::AppError::NotFound("模型不存在".to_string())),
        Some((1, _)) => {
            return Err(crate::error::AppError::BadRequest(
                "该模型已上架".to_string(),
            ))
        }
        Some((_, rule_id)) => ensure_active_billing_rule(&state, rule_id).await?,
    }
    sqlx::query(&state.db.format_query(
        "UPDATE models SET is_listed = 1, pre_deduction = CASE WHEN pre_deduction > 0 THEN pre_deduction ELSE 1.0 END, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(id)
    .execute(&state.db.pool)
    .await?;
    let mut model: Model =
        sqlx::query_as(&state.db.format_query("SELECT * FROM models WHERE id = ?"))
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;
    attach_channel_status(&state.db, std::slice::from_mut(&mut model)).await;
    crate::api::plugins::tkeapi_model_source::resale::on_local_model_changed(&state, id, Some(1))
        .await;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(model))
}

#[derive(Debug, serde::Deserialize)]
pub struct CopyModelRequest {
    /// 新名称；空或缺省沿用原名
    pub name: Option<String>,
}

fn copy_name(req: &CopyModelRequest, src_name: &str) -> String {
    req.name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(src_name)
        .to_string()
}

/// 仓库目录副本 mid：避开 `model_library` 与 `models` 已用 mid（目录可见性按 mid 判断）。
async fn allocate_library_mid(state: &AppState) -> AppResult<String> {
    loop {
        let candidate: String = {
            let n: u32 = rand::thread_rng().gen_range(320000..=329999);
            n.to_string()
        };
        let taken: bool = sqlx::query_scalar(&state.db.format_query(
            "SELECT EXISTS(SELECT 1 FROM model_library WHERE mid = ?) OR EXISTS(SELECT 1 FROM models WHERE mid = ?)",
        ))
        .bind(&candidate)
        .bind(&candidate)
        .fetch_one(&state.db.pool)
        .await?;
        if !taken {
            return Ok(candidate);
        }
    }
}

/// 复制 `models` 行（运营模型或仓库里的下架行）：新 mid，可改名，其余列原样，留在原列表。
pub async fn copy_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<CopyModelRequest>,
) -> AppResult<Json<Model>> {
    let (src_name, src_listed, src_rule): (String, i64, Option<i64>) = sqlx::query_as(
        &state
            .db
            .format_query("SELECT name, is_listed, billing_rule_id FROM models WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("模型不存在".to_string()))?;
    // 副本沿用上架状态：上架副本立即可调用，计费模板必须有效
    if src_listed == 1 {
        crate::api::plugins::tkeapi_model_source::resale::reject_if_mirror_blocks_local_model_mutation(
            &state.db,
            "复制创建新的运营上架模型",
        )
        .await?;
        ensure_active_billing_rule(&state, src_rule).await?;
    }
    let name = copy_name(&req, &src_name);
    let mid = allocate_listed_mid(&state).await?;

    let new_id: i64 = sqlx::query_scalar(&state.db.format_query(
        r#"INSERT INTO models (
                mid, name, model_id, original_id, model_id_alias,
                provider_id, api_provider_id, type_id, forward_rule_ids,
                billing_rule_id, pre_deduction, site_discount, site_discount_enabled,
                voucher_site_discount, voucher_site_discount_enabled,
                global_discount, global_discount_enabled,
                cache_read_site_discount, cache_read_site_discount_enabled,
                cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled,
                cache_read_global_discount, cache_read_global_discount_enabled,
                discount_schedule, cache_hit_policy, is_active, enable_log_content,
                library_mid, is_listed, logo, remark, description, feature_attributes, sort_order,
                created_at, updated_at
           )
           SELECT
                ?, ?, model_id, original_id, model_id_alias,
                provider_id, api_provider_id, type_id, forward_rule_ids,
                billing_rule_id, CASE WHEN pre_deduction > 0 THEN pre_deduction ELSE 1.0 END, site_discount, site_discount_enabled,
                voucher_site_discount, voucher_site_discount_enabled,
                global_discount, global_discount_enabled,
                cache_read_site_discount, cache_read_site_discount_enabled,
                cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled,
                cache_read_global_discount, cache_read_global_discount_enabled,
                discount_schedule, cache_hit_policy, is_active, enable_log_content,
                library_mid, is_listed, logo, remark, description, feature_attributes, sort_order,
                CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           FROM models WHERE id = ?
           RETURNING id"#,
    ))
    .bind(&mid)
    .bind(&name)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("模型不存在".to_string()))?;

    let mut model: Model =
        sqlx::query_as(&state.db.format_query("SELECT * FROM models WHERE id = ?"))
            .bind(new_id)
            .fetch_one(&state.db.pool)
            .await?;
    if model.is_listed == 1 {
        attach_channel_status(&state.db, std::slice::from_mut(&mut model)).await;
        crate::relay::model_last_used::overlay_pending_last_used(std::slice::from_mut(&mut model));
    }
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(model))
}

/// 复制模型仓库目录条目（`model_library`）：新 mid，可改名，其余列原样，仍在仓库目录。
pub async fn copy_library_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<CopyModelRequest>,
) -> AppResult<Json<Model>> {
    let src_name: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT name FROM model_library WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("模型库中未找到该模型".to_string()))?;
    let name = copy_name(&req, &src_name);
    let mid = allocate_library_mid(&state).await?;

    let new_id: i64 = sqlx::query_scalar(&state.db.format_query(
        r#"INSERT INTO model_library (
                mid, name, model_id, original_id, model_id_alias,
                provider_id, api_provider_id, type_id, billing_rule_id,
                pre_deduction, is_active, forward_rule_ids, enable_log_content,
                site_discount, site_discount_enabled, voucher_site_discount, voucher_site_discount_enabled,
                global_discount, global_discount_enabled,
                cache_read_site_discount, cache_read_site_discount_enabled,
                cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled,
                cache_read_global_discount, cache_read_global_discount_enabled,
                discount_schedule, logo, remark, description, feature_attributes, sort_order,
                created_at, updated_at
           )
           SELECT
                ?, ?, model_id, original_id, model_id_alias,
                provider_id, api_provider_id, type_id, billing_rule_id,
                CASE WHEN pre_deduction > 0 THEN pre_deduction ELSE 1.0 END, is_active, forward_rule_ids, enable_log_content,
                site_discount, site_discount_enabled, voucher_site_discount, voucher_site_discount_enabled,
                global_discount, global_discount_enabled,
                cache_read_site_discount, cache_read_site_discount_enabled,
                cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled,
                cache_read_global_discount, cache_read_global_discount_enabled,
                discount_schedule, logo, remark, description, feature_attributes, sort_order,
                CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           FROM model_library WHERE id = ?
           RETURNING id"#,
    ))
    .bind(&mid)
    .bind(&name)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("模型库中未找到该模型".to_string()))?;

    let mut model: Model = sqlx::query_as(&format!(
        "SELECT {} FROM model_library WHERE id = $1",
        crate::db::preset_models::LIBRARY_MODEL_COLUMNS
    ))
    .bind(new_id)
    .fetch_one(&state.db.pool)
    .await?;
    model.library_kind = Some("catalog".into());
    crate::api::plugins::notify_marketplace_data_changed(&state).await;
    Ok(Json(model))
}

/// 把 JSON 对象的顶层 key 从旧模型请求 ID 改到新 ID。新 key 已存在时保留新值，只丢掉旧 key。
fn rename_json_object_key(value: &mut serde_json::Value, old_id: &str, new_id: &str) -> bool {
    if old_id.is_empty() || old_id == new_id {
        return false;
    }
    let Some(obj) = value.as_object_mut() else {
        return false;
    };
    if !obj.contains_key(old_id) {
        return false;
    }
    if obj.contains_key(new_id) {
        obj.remove(old_id);
        return true;
    }
    if let Some(existing) = obj.remove(old_id) {
        obj.insert(new_id.to_string(), existing);
        return true;
    }
    false
}

/// 渠道别名（含高可用、分辨率）按 model_id 索引。请求 ID 变更后，已绑定该 mid 的渠道要把旧 key 改到新 ID。
/// `peer_selected`：同渠道还选了别的、仍使用旧 ID 的模型，这条映射不能搬走。
/// `peers_still_use_old`：模型表里还有别人用着旧 ID，不能把 models 数组里的旧 ID 文本改成这个 mid。
fn retarget_channel_model_keys(
    models_raw: &str,
    mapping_raw: &str,
    config_raw: &str,
    mid: &str,
    old_id: &str,
    new_id: &str,
    peers_still_use_old: bool,
    peer_selected: bool,
) -> (String, String, String, bool) {
    if mid.is_empty() || old_id.is_empty() || old_id == new_id || peer_selected {
        return (
            models_raw.to_string(),
            mapping_raw.to_string(),
            config_raw.to_string(),
            false,
        );
    }
    let Ok(mut models) = serde_json::from_str::<Vec<String>>(models_raw) else {
        return (
            models_raw.to_string(),
            mapping_raw.to_string(),
            config_raw.to_string(),
            false,
        );
    };
    let bound_mid = models.iter().any(|item| item == mid);
    let bound_legacy = models.iter().any(|item| item == old_id);
    if !bound_mid && !bound_legacy {
        return (
            models_raw.to_string(),
            mapping_raw.to_string(),
            config_raw.to_string(),
            false,
        );
    }

    let mut models_changed = false;
    let mut rename_maps = bound_mid;
    if bound_legacy && !peers_still_use_old {
        rename_maps = true;
        if bound_mid {
            models.retain(|item| item != old_id);
        } else {
            for item in &mut models {
                if item == old_id {
                    *item = mid.to_string();
                }
            }
        }
        models_changed = true;
    }

    let mut mapping: serde_json::Value =
        serde_json::from_str(mapping_raw).unwrap_or_else(|_| serde_json::json!({}));
    let mut config: serde_json::Value =
        serde_json::from_str(config_raw).unwrap_or_else(|_| serde_json::json!({}));
    let mut maps_changed = false;
    if rename_maps {
        maps_changed |= rename_json_object_key(&mut mapping, old_id, new_id);
        if let Some(obj) = config.as_object_mut() {
            for key in [
                "ha_model_mapping",
                "res_model_mapping",
                "ha_model_disabled_subs",
            ] {
                if let Some(map) = obj.get_mut(key) {
                    maps_changed |= rename_json_object_key(map, old_id, new_id);
                }
            }
        }
    }
    if !models_changed && !maps_changed {
        return (
            models_raw.to_string(),
            mapping_raw.to_string(),
            config_raw.to_string(),
            false,
        );
    }
    let models_out = if models_changed {
        serde_json::to_string(&models).unwrap_or_else(|_| models_raw.to_string())
    } else {
        models_raw.to_string()
    };
    let mapping_out = if maps_changed {
        serde_json::to_string(&mapping).unwrap_or_else(|_| mapping_raw.to_string())
    } else {
        mapping_raw.to_string()
    };
    let config_out = if maps_changed {
        serde_json::to_string(&config).unwrap_or_else(|_| config_raw.to_string())
    } else {
        config_raw.to_string()
    };
    (models_out, mapping_out, config_out, true)
}

/// 模型请求 ID 变更后，把渠道上的别名映射 key 改到新 ID，避免编辑渠道时映射对不上而丢失。
pub(crate) async fn retarget_channels_after_model_id_change(
    state: &AppState,
    conn: &mut sqlx::PgConnection,
    model_pk: i64,
    mid: &str,
    old_id: &str,
    new_id: &str,
) -> AppResult<()> {
    if mid.is_empty() || old_id.is_empty() || old_id == new_id {
        return Ok(());
    }
    let peer_mids: Vec<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT mid FROM models WHERE model_id = ? AND id != ?"),
    )
    .bind(old_id)
    .bind(model_pk)
    .fetch_all(&mut *conn)
    .await?;

    let rows = sqlx::query(
        &state
            .db
            .format_query("SELECT id, models, model_mapping, config FROM channels"),
    )
    .fetch_all(&mut *conn)
    .await?;

    for row in rows {
        let channel_id: i64 = row.try_get("id")?;
        let models_raw: String = row.try_get("models").unwrap_or_else(|_| "[]".to_string());
        let mapping_raw: String = row
            .try_get("model_mapping")
            .unwrap_or_else(|_| "{}".to_string());
        let config_raw: String = row.try_get("config").unwrap_or_else(|_| "{}".to_string());
        let selected: Vec<String> = serde_json::from_str(&models_raw).unwrap_or_default();
        let peer_selected = peer_mids
            .iter()
            .any(|peer| selected.iter().any(|item| item == peer));
        let (models_out, mapping_out, config_out, changed) = retarget_channel_model_keys(
            &models_raw,
            &mapping_raw,
            &config_raw,
            mid,
            old_id,
            new_id,
            !peer_mids.is_empty(),
            peer_selected,
        );
        if !changed {
            continue;
        }
        sqlx::query(&state.db.format_query(
            "UPDATE channels SET models = ?, model_mapping = ?, config = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(&models_out)
        .bind(&mapping_out)
        .bind(&config_out)
        .bind(channel_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// 检查给定 `(type_id, billing_rule_id)` 组合是否属于「聊天模型 + 含缓存读取计费项」
async fn is_chat_cache_read_config(
    state: &crate::AppState,
    type_id: Option<i64>,
    billing_rule_id: Option<i64>,
) -> AppResult<bool> {
    if !is_chat_type_id(state, type_id).await? {
        return Ok(false);
    }
    let Some(rule_id) = billing_rule_id else {
        return Ok(false);
    };
    let rule: Option<crate::models::BillingRule> =
        sqlx::query_as(&state.db.format_query("SELECT * FROM billing_rules WHERE id = ?"))
            .bind(rule_id)
            .fetch_optional(&state.db.pool)
            .await?;
    Ok(rule
        .as_ref()
        .is_some_and(crate::relay::pricing::billing_rule_has_cache_read))
}

fn validate_unified_model_discounts(
    (site_discount, voucher_site_discount, global_discount): (f64, f64, f64),
    (cache_read_site, cache_read_voucher, cache_read_global): (f64, f64, f64),
    (site_enabled, global_enabled): (i64, i64),
    (cache_read_site_enabled, cache_read_global_enabled): (i64, i64),
    check_cache_read_order: bool,
    schedule: &str,
) -> AppResult<()> {
    for (val, err_msg) in [
        (site_discount, "API折扣限价倍率必须大于 0（免费请在高级设置的限时折扣或按天规划时段折扣中配置）"),
        (voucher_site_discount, "卡券折扣限价倍率必须大于 0"),
        (global_discount, "全站折扣倍率必须大于 0（免费请在高级设置的限时折扣或按天规划时段折扣中配置）"),
        (cache_read_site, "缓存读取 API 折扣限价倍率必须大于 0"),
        (cache_read_voucher, "缓存读取卡券折扣限价倍率必须大于 0"),
        (cache_read_global, "缓存读取全站折扣倍率必须大于 0"),
    ] {
        if !val.is_finite() || val <= 0.0 {
            return Err(crate::error::AppError::BadRequest(err_msg.to_string()));
        }
    }
    if site_enabled == 1 && global_enabled == 1 && global_discount < site_discount {
        return Err(crate::error::AppError::BadRequest(format!(
            "全站折扣 {} 不能低于API折扣限价 {}",
            crate::relay::fmt_discount_rate(global_discount),
            crate::relay::fmt_discount_rate(site_discount)
        )));
    }
    if check_cache_read_order
        && site_enabled == 1
        && global_enabled == 1
        && cache_read_global_enabled == 1
    {
        let eff_cache_site = if cache_read_site_enabled == 1 {
            cache_read_site
        } else {
            site_discount
        };
        if cache_read_global < eff_cache_site - 1e-9 {
            let floor_label = if cache_read_site_enabled == 1 {
                "缓存读取API折扣限价"
            } else {
                "API折扣限价"
            };
            return Err(crate::error::AppError::BadRequest(format!(
                "缓存读取全站折扣 {} 不能低于{} {}",
                crate::relay::fmt_discount_rate(cache_read_global),
                floor_label,
                crate::relay::fmt_discount_rate(eff_cache_site)
            )));
        }
    }
    if let Err(msg) = crate::models::validate_discount_schedule_with_global(
        schedule,
        site_enabled == 1,
        global_enabled == 1,
        site_discount,
        Some(global_discount),
    ) {
        return Err(crate::error::AppError::BadRequest(msg));
    }
    Ok(())
}

/// 限时折扣含免费或低于折扣限价的倍率时留痕（运营误填 0 / 0.05 等可追溯）
fn log_limited_discount_risk(target: &str, schedule: &str, site_discount: f64, site_enabled: i64) {
    let risky = crate::models::limited_discount_risk_rates(schedule, site_discount, site_enabled == 1);
    if !risky.is_empty() {
        tracing::warn!(
            "[限时折扣] {} 保存了免费或低于折扣限价({})的倍率: {:?}",
            target,
            crate::relay::fmt_discount_rate(site_discount),
            risky
        );
    }
}

fn validate_pre_deduction(pre_deduction: Option<f64>) -> AppResult<f64> {
    let pd = pre_deduction
        .ok_or_else(|| crate::error::AppError::BadRequest("请填写预扣费".to_string()))?;
    if !pd.is_finite() || pd <= 0.0 {
        return Err(crate::error::AppError::BadRequest(
            "预扣费必须大于 0".to_string(),
        ));
    }
    Ok(crate::money::round_money(pd))
}

/// 上架可计费前置：计费模板必须存在且启用，否则中继会落入「无规则默认计费」导致严重少扣
pub(crate) async fn ensure_active_billing_rule(state: &crate::AppState, rule_id: Option<i64>) -> AppResult<()> {
    let Some(rule_id) = rule_id else {
        return Err(crate::error::AppError::BadRequest(
            "请选择计费模板".to_string(),
        ));
    };
    let active: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM billing_rules WHERE id = ? AND is_active = 1)",
    ))
    .bind(rule_id)
    .fetch_one(&state.db.pool)
    .await?;
    if !active {
        return Err(crate::error::AppError::BadRequest(
            "计费模板不存在或已停用，请重新选择".to_string(),
        ));
    }
    Ok(())
}

/// 已校验、待落库的统一折扣
struct DiscountPatch {
    site_discount: f64,
    site_enabled: i64,
    voucher_site_discount: f64,
    voucher_site_enabled: i64,
    global_discount: f64,
    global_enabled: i64,
    cache_read_site_discount: f64,
    cache_read_site_enabled: i64,
    cache_read_voucher_site_discount: f64,
    cache_read_voucher_site_enabled: i64,
    cache_read_global_discount: f64,
    cache_read_global_enabled: i64,
    schedule: String,
    log_risk: bool,
}

/// 先校验后落库：任何字段写入前调用，校验失败不留半截更新
async fn resolve_model_discounts(
    state: &crate::AppState,
    table: &str,
    id: i64,
    req: &UpdateModelRequest,
) -> AppResult<Option<DiscountPatch>> {
    if req.site_discount.is_none()
        && req.site_discount_enabled.is_none()
        && req.voucher_site_discount.is_none()
        && req.voucher_site_discount_enabled.is_none()
        && req.global_discount.is_none()
        && req.global_discount_enabled.is_none()
        && req.cache_read_site_discount.is_none()
        && req.cache_read_site_discount_enabled.is_none()
        && req.cache_read_voucher_site_discount.is_none()
        && req.cache_read_voucher_site_discount_enabled.is_none()
        && req.cache_read_global_discount.is_none()
        && req.cache_read_global_discount_enabled.is_none()
        && req.discount_schedule.is_none()
    {
        return Ok(None);
    }
    let row = sqlx::query(&state.db.format_query(&format!(
        "SELECT site_discount, site_discount_enabled, \
                COALESCE(voucher_site_discount, 1.0) AS voucher_site_discount, \
                COALESCE(voucher_site_discount_enabled, 0)::bigint AS voucher_site_discount_enabled, \
                global_discount, global_discount_enabled, \
                COALESCE(cache_read_site_discount, 1.0) AS cache_read_site_discount, \
                COALESCE(cache_read_site_discount_enabled, 0)::bigint AS cache_read_site_discount_enabled, \
                COALESCE(cache_read_voucher_site_discount, 1.0) AS cache_read_voucher_site_discount, \
                COALESCE(cache_read_voucher_site_discount_enabled, 0)::bigint AS cache_read_voucher_site_discount_enabled, \
                COALESCE(cache_read_global_discount, 1.0) AS cache_read_global_discount, \
                COALESCE(cache_read_global_discount_enabled, 0)::bigint AS cache_read_global_discount_enabled, \
                discount_schedule, type_id, billing_rule_id \
         FROM {table} WHERE id = ?"
    )))
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("模型不存在".to_string()))?;

    let raw_site: f64 = row.get("site_discount");
    let raw_site_enabled: i64 = row.get("site_discount_enabled");
    let raw_voucher_site: f64 = row.get("voucher_site_discount");
    let raw_voucher_enabled: i64 = row.get("voucher_site_discount_enabled");
    let raw_global: f64 = row.get("global_discount");
    let raw_global_enabled: i64 = row.get("global_discount_enabled");
    let row_cache_site = crate::models::normalize_positive_discount(row.get("cache_read_site_discount"));
    let row_cache_site_enabled: i64 = row.get("cache_read_site_discount_enabled");
    let row_cache_voucher =
        crate::models::normalize_positive_discount(row.get("cache_read_voucher_site_discount"));
    let row_cache_voucher_enabled: i64 = row.get("cache_read_voucher_site_discount_enabled");
    let row_cache_global =
        crate::models::normalize_positive_discount(row.get("cache_read_global_discount"));
    let row_cache_global_enabled: i64 = row.get("cache_read_global_discount_enabled");
    let raw_schedule: String = row.get("discount_schedule");
    let row_type_id: Option<i64> = row.get("type_id");
    let row_rule_id: Option<i64> = row.get("billing_rule_id");

    let row_site = crate::models::normalize_positive_discount(raw_site);
    let row_voucher_site = crate::models::normalize_positive_discount(raw_voucher_site);
    let row_global = crate::models::normalize_positive_discount(raw_global);
    let site_discount = req.site_discount.unwrap_or(if req.site_discount_enabled == Some(1) {
        1.0
    } else {
        row_site
    });
    let site_enabled = req.site_discount_enabled.unwrap_or(raw_site_enabled);
    let voucher_site_discount = req
        .voucher_site_discount
        .unwrap_or(if req.voucher_site_discount_enabled == Some(1) {
            1.0
        } else {
            row_voucher_site
        });
    let voucher_site_enabled = req.voucher_site_discount_enabled.unwrap_or(raw_voucher_enabled);
    let global_discount = req.global_discount.unwrap_or(if req.global_discount_enabled == Some(1) {
        1.0
    } else {
        row_global
    });
    let global_enabled = req.global_discount_enabled.unwrap_or(raw_global_enabled);
    let is_chat_cache_read = is_chat_cache_read_config(
        state,
        req.type_id.or(row_type_id),
        req.billing_rule_id.or(row_rule_id),
    )
    .await?;
    // 缓存读取独立折扣：仅聊天且含读缓计费项、且对应主开关开启时允许启用；未传时保留原开关与原值，首次单独开启未传倍率时默认跟随常规倍率
    let cr_pair = |parent_en: i64, reg: f64, req_en: Option<i64>, req_disc: Option<f64>, row_en: i64, row_disc: f64| {
        let en = if is_chat_cache_read && parent_en == 1 { req_en.unwrap_or(row_en) } else { 0 };
        let disc = if is_chat_cache_read {
            req_disc.unwrap_or(if en == 1 && row_en == 0 { reg } else { row_disc })
        } else {
            reg
        };
        (en, disc)
    };
    let (cache_read_site_enabled, cache_read_site_discount) = cr_pair(
        site_enabled, site_discount, req.cache_read_site_discount_enabled, req.cache_read_site_discount, row_cache_site_enabled, row_cache_site,
    );
    let (cache_read_voucher_site_enabled, cache_read_voucher_site_discount) = cr_pair(
        voucher_site_enabled, voucher_site_discount, req.cache_read_voucher_site_discount_enabled, req.cache_read_voucher_site_discount, row_cache_voucher_enabled, row_cache_voucher,
    );
    let (cache_read_global_enabled, cache_read_global_discount) = cr_pair(
        global_enabled, global_discount, req.cache_read_global_discount_enabled, req.cache_read_global_discount, row_cache_global_enabled, row_cache_global,
    );
    let schedule = req.discount_schedule.clone().unwrap_or_else(|| raw_schedule.clone());
    let check_cache_read_order = is_chat_cache_read;

    validate_unified_model_discounts(
        (site_discount, voucher_site_discount, global_discount),
        (
            cache_read_site_discount,
            cache_read_voucher_site_discount,
            cache_read_global_discount,
        ),
        (site_enabled, global_enabled),
        (cache_read_site_enabled, cache_read_global_enabled),
        check_cache_read_order,
        &schedule,
    )?;
    let log_risk =
        schedule != raw_schedule || (site_discount - raw_site).abs() > 1e-9 || site_enabled != raw_site_enabled;
    Ok(Some(DiscountPatch {
        site_discount,
        site_enabled,
        voucher_site_discount,
        voucher_site_enabled,
        global_discount,
        global_enabled,
        cache_read_site_discount,
        cache_read_site_enabled,
        cache_read_voucher_site_discount,
        cache_read_voucher_site_enabled,
        cache_read_global_discount,
        cache_read_global_enabled,
        schedule,
        log_risk,
    }))
}

fn log_discount_patch_risk(table: &str, id: i64, patch: Option<&DiscountPatch>) {
    if let Some(p) = patch.filter(|p| p.log_risk) {
        log_limited_discount_risk(&format!("{table} id={id}"), &p.schedule, p.site_discount, p.site_enabled);
    }
}

/// 过滤掉不存在或已禁用的转发规则 ID（一次查询，保持原顺序），防止脏数据入库
pub(crate) async fn valid_forward_rule_ids(
    state: &crate::AppState,
    ids: Option<&[i64]>,
) -> AppResult<Option<String>> {
    let Some(ids) = ids else {
        return Ok(None);
    };
    let active: Vec<i64> = if ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_scalar(&state.db.format_query(
            "SELECT id FROM forward_rules WHERE id = ANY(?) AND is_active = 1",
        ))
        .bind(ids)
        .fetch_all(&state.db.pool)
        .await?
    };
    let valid: Vec<i64> = ids.iter().copied().filter(|id| active.contains(id)).collect();
    Ok(Some(
        serde_json::to_string(&valid).unwrap_or_else(|_| "[]".to_string()),
    ))
}

/// 已校验、需与请求一起落库的派生值
struct ModelWrite<'a> {
    new_mid: Option<String>,
    pre_deduction: Option<f64>,
    forward_rule_ids: Option<String>,
    discount: Option<&'a DiscountPatch>,
}

/// 单条 UPDATE 落库模型可编辑字段：未传字段 `COALESCE` 保持原值，调用方须先完成全部校验并在事务内调用
async fn write_model_fields(
    conn: &mut sqlx::PgConnection,
    state: &crate::AppState,
    table: &str,
    id: i64,
    req: &UpdateModelRequest,
    w: ModelWrite<'_>,
) -> AppResult<()> {
    let d = w.discount;
    sqlx::query(&state.db.format_query(&format!(
        "UPDATE {table} SET \
         mid = COALESCE(?, mid), name = COALESCE(?, name), model_id = COALESCE(?, model_id), \
         original_id = COALESCE(?, original_id), model_id_alias = COALESCE(?, model_id_alias), \
         provider_id = COALESCE(?, provider_id), api_provider_id = COALESCE(?, api_provider_id), \
         type_id = COALESCE(?, type_id), \
         billing_rule_id = COALESCE(?, billing_rule_id), pre_deduction = COALESCE(?, pre_deduction), \
         forward_rule_ids = COALESCE(?, forward_rule_ids), is_active = COALESCE(?, is_active), \
         enable_log_content = COALESCE(?, enable_log_content), \
         site_discount = COALESCE(?, site_discount), site_discount_enabled = COALESCE(?, site_discount_enabled), \
         voucher_site_discount = COALESCE(?, voucher_site_discount), voucher_site_discount_enabled = COALESCE(?, voucher_site_discount_enabled), \
         global_discount = COALESCE(?, global_discount), global_discount_enabled = COALESCE(?, global_discount_enabled), \
         cache_read_site_discount = COALESCE(?, cache_read_site_discount), \
         cache_read_site_discount_enabled = COALESCE(?, cache_read_site_discount_enabled), \
         cache_read_voucher_site_discount = COALESCE(?, cache_read_voucher_site_discount), \
         cache_read_voucher_site_discount_enabled = COALESCE(?, cache_read_voucher_site_discount_enabled), \
         cache_read_global_discount = COALESCE(?, cache_read_global_discount), \
         cache_read_global_discount_enabled = COALESCE(?, cache_read_global_discount_enabled), \
         discount_schedule = COALESCE(?, discount_schedule), \
         logo = COALESCE(?, logo), remark = COALESCE(?, remark), description = COALESCE(?, description), \
         feature_attributes = COALESCE(?, feature_attributes), sort_order = COALESCE(?, sort_order), \
         updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?"
    )))
    .bind(w.new_mid.as_deref())
    .bind(req.name.as_deref())
    .bind(req.model_id.as_deref())
    .bind(req.original_id.as_deref())
    .bind(req.model_id_alias.as_deref())
    .bind(req.provider_id)
    .bind(req.api_provider_id)
    .bind(req.type_id)
    .bind(req.billing_rule_id)
    .bind(w.pre_deduction)
    .bind(w.forward_rule_ids.as_deref())
    .bind(req.is_active)
    .bind(req.enable_log_content)
    .bind(d.map(|p| p.site_discount))
    .bind(d.map(|p| p.site_enabled))
    .bind(d.map(|p| p.voucher_site_discount))
    .bind(d.map(|p| p.voucher_site_enabled))
    .bind(d.map(|p| p.global_discount))
    .bind(d.map(|p| p.global_enabled))
    .bind(d.map(|p| p.cache_read_site_discount))
    .bind(d.map(|p| p.cache_read_site_enabled))
    .bind(d.map(|p| p.cache_read_voucher_site_discount))
    .bind(d.map(|p| p.cache_read_voucher_site_enabled))
    .bind(d.map(|p| p.cache_read_global_discount))
    .bind(d.map(|p| p.cache_read_global_enabled))
    .bind(d.map(|p| p.schedule.as_str()))
    .bind(req.logo.as_deref())
    .bind(req.remark.as_deref())
    .bind(req.description.as_deref())
    .bind(req.feature_attributes.as_deref())
    .bind(req.sort_order)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn update_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(mut req): Json<UpdateModelRequest>,
) -> AppResult<Json<Model>> {
    // Basic trimming if fields are provided
    if let Some(name) = &mut req.name {
        *name = name.trim().to_string();
        if name.is_empty() {
            return Err(crate::error::AppError::BadRequest(
                "名称不能为空".to_string(),
            ));
        }
    }
    if let Some(model_id) = &mut req.model_id {
        *model_id = model_id.trim().to_string();
        if model_id.is_empty() {
            return Err(crate::error::AppError::BadRequest(
                "模型 ID 不能为空".to_string(),
            ));
        }
    }

    // mid 是唯一标识，允许 name 和 model_id 重复（不同 mid 可对应相同 model_id，用于差异化计费）

    // 计费相关字段先全部校验，任何写入前失败即返回
    let pre_deduction = req
        .pre_deduction
        .map(|pd| validate_pre_deduction(Some(pd)))
        .transpose()?;
    if req.billing_rule_id.is_some() {
        ensure_active_billing_rule(&state, req.billing_rule_id).await?;
    }
    let discount = resolve_model_discounts(&state, "models", id, &req).await?;
    let mut cache_hit_policy = req
        .cache_hit_policy
        .as_deref()
        .map(crate::relay::cache_control::validate_cache_hit_policy)
        .transpose()
        .map_err(crate::error::AppError::BadRequest)?;
    let (old_model_id, current_mid, current_library_mid, current_type_id, current_forward_rule_ids): (
        String,
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
    ) = sqlx::query_as(&state.db.format_query(
        "SELECT model_id, COALESCE(mid, ''), library_mid, type_id, forward_rule_ids FROM models WHERE id = ?",
    ))
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| crate::error::AppError::NotFound("模型不存在".to_string()))?;

    let forward_rule_ids = valid_forward_rule_ids(&state, req.forward_rule_ids.as_deref()).await?;
    if let Some(ref req_fwd) = forward_rule_ids {
        let from_library = current_library_mid
            .as_deref()
            .map(str::trim)
            .is_some_and(|m| !m.is_empty());
        if !from_library {
            let cur_ids: Vec<i64> = current_forward_rule_ids
                .as_deref()
                .and_then(|s| serde_json::from_str::<Vec<i64>>(s).ok())
                .unwrap_or_default();
            let req_ids: Vec<i64> = serde_json::from_str(req_fwd).unwrap_or_default();
            if req_ids != cur_ids
                && crate::api::plugins::tkeapi_model_source::resale::is_tkeapi_source_bound_model(
                    &state.db, id,
                )
                .await?
            {
                return Err(crate::error::AppError::Forbidden(
                    "源自 TKEAPI 模型源的模型固定使用「TKEAPI 模型源直通」转发规则，不可手动修改"
                        .to_string(),
                ));
            }
        }
    }

    // 仅聊天模型允许持有缓存命中控制：切换为非聊天类型或向非聊天模型写入非空策略时统一清空（常规启停/排序更新 0 额外查库）
    if (req.type_id.is_some() || cache_hit_policy.as_deref().is_some_and(|p| !p.is_empty()))
        && !is_chat_type_id(&state, req.type_id.or(current_type_id)).await?
    {
        cache_hit_policy = Some(String::new());
    }

    // 若当前模型 mid 为空，自动生成一个 30 开头的唯一 6 位 mid
    let new_mid = if current_mid.is_empty() {
        Some(loop {
            let candidate: String = {
                let n: u32 = rand::thread_rng().gen_range(300000..=309999);
                n.to_string()
            };
            let taken: Option<i64> = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT id FROM models WHERE mid = ? AND id != ?"),
            )
            .bind(&candidate)
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?;
            if taken.is_none() {
                break candidate;
            }
        })
    } else {
        None
    };
    let mid = new_mid.clone().unwrap_or(current_mid);

    // 字段更新与渠道模型键重定向同一事务：任一步失败整体回滚，不留半截更新
    let mut tx = state.db.pool.begin().await?;
    write_model_fields(
        &mut tx,
        &state,
        "models",
        id,
        &req,
        ModelWrite {
            new_mid,
            pre_deduction,
            forward_rule_ids,
            discount: discount.as_ref(),
        },
    )
    .await?;
    let model_id_changed = req.model_id.as_deref().is_some_and(|m| m != old_model_id);
    if let Some(ref policy) = cache_hit_policy {
        sqlx::query(&state.db.format_query(
            "UPDATE models SET cache_hit_policy = ? WHERE id = ?",
        ))
        .bind(policy)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(model_id) = req.model_id.as_deref().filter(|m| *m != old_model_id) {
        retarget_channels_after_model_id_change(&state, &mut tx, id, &mid, &old_model_id, model_id)
            .await?;
    }
    // 系统插件模型启用/禁用双向同步：修改 models.is_active 时同步写回 model_library 及同源行
    if let Some(active) = req.is_active {
        if let Some(preset_mid) = system_plugin_preset_mid(&mid, current_library_mid.as_deref()) {
            sqlx::query(&state.db.format_query(
                "UPDATE model_library SET is_active = ?, updated_at = CURRENT_TIMESTAMP WHERE mid = ?",
            ))
            .bind(active)
            .bind(preset_mid)
            .execute(&mut *tx)
            .await?;
            sqlx::query(&state.db.format_query(
                "UPDATE models SET is_active = ?, updated_at = CURRENT_TIMESTAMP \
                 WHERE id != ? AND ((library_mid = ? AND library_mid <> '') OR mid = ?)",
            ))
            .bind(active)
            .bind(id)
            .bind(preset_mid)
            .bind(preset_mid)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;

    crate::api::plugins::lock_pg2026_model_scheme_by_mid(
        &state,
        id,
        &mid,
        current_library_mid.as_deref(),
        &old_model_id,
    )
    .await;

    if model_id_changed {
        crate::relay::router::invalidate_channel_cache();
    }

    log_discount_patch_risk("models", id, discount.as_ref());
    if let Some(sort_order) = req.sort_order {
        crate::api::plugins::sync_marketplace_page_sort(&state, id, sort_order).await?;
        crate::api::plugins::sync_playground_2026_page_sort(&state, id, sort_order).await?;
    }

    crate::api::plugins::tkeapi_model_source::resale::on_local_model_changed(
        &state,
        id,
        req.is_active,
    )
    .await;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    let mut model: Model =
        sqlx::query_as(&state.db.format_query("SELECT * FROM models WHERE id = ?"))
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;
    attach_plugin_sources(&state.db.pool, std::slice::from_mut(&mut model)).await;
    if model.is_listed == 1 {
        attach_channel_status(&state.db, std::slice::from_mut(&mut model)).await;
        crate::relay::model_last_used::overlay_pending_last_used(std::slice::from_mut(&mut model));
    }

    Ok(Json(model))
}

pub async fn delete_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let origin: Option<(Option<String>, i64, String)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT library_mid, is_listed, COALESCE(mid, '') FROM models WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some((library_mid, is_listed, mid)) = origin {
        if let Some((_, plugin_title)) = system_plugin_for_model(&mid, library_mid.as_deref()) {
            return Err(crate::error::AppError::BadRequest(format!(
                "来源于「{plugin_title}」的系统插件模型不支持删除（如需暂停对外提供，请禁用或下架）"
            )));
        }
        let from_library = library_mid
            .as_deref()
            .map(str::trim)
            .is_some_and(|m| !m.is_empty());
        if is_listed == 1 && from_library {
            return Err(crate::error::AppError::BadRequest(
                "来自模型仓库的运营模型不能删除，请下架".to_string(),
            ));
        }
        let running_tasks =
            crate::api::plugins::tkeapi_model_source::resale::count_running_async_tasks_for_mid(
                &state.db, &mid,
            )
            .await?;
        if running_tasks > 0 {
            return Err(crate::error::AppError::BadRequest(format!(
                "该模型当前有 {running_tasks} 个异步任务正在执行中，为保障任务结算准确请先禁用该模型，待任务完成后再删除"
            )));
        }
    }

    sqlx::query(&state.db.format_query("DELETE FROM models WHERE id = ?"))
        .bind(id)
        .execute(&state.db.pool)
        .await?;

    crate::api::plugins::tkeapi_model_source::resale::cleanup_bindings_for_deleted_local_model(
        &state, id,
    )
    .await?;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(serde_json::json!({ "success": true })))
}

/// 编辑模型库（`model_library`）中的预置目录条目。
pub async fn update_library_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(mut req): Json<UpdateModelRequest>,
) -> AppResult<Json<Model>> {
    // 校验
    if let Some(name) = &mut req.name {
        *name = name.trim().to_string();
        if name.is_empty() {
            return Err(crate::error::AppError::BadRequest(
                "名称不能为空".to_string(),
            ));
        }
    }
    if let Some(model_id) = &mut req.model_id {
        *model_id = model_id.trim().to_string();
        if model_id.is_empty() {
            return Err(crate::error::AppError::BadRequest(
                "模型 ID 不能为空".to_string(),
            ));
        }
    }

    let tbl = "model_library";

    // 计费相关字段先全部校验，任何写入前失败即返回
    let pre_deduction = req
        .pre_deduction
        .map(|pd| validate_pre_deduction(Some(pd)))
        .transpose()?;
    if req.billing_rule_id.is_some() {
        ensure_active_billing_rule(&state, req.billing_rule_id).await?;
    }
    let discount = resolve_model_discounts(&state, tbl, id, &req).await?;
    let forward_rule_ids = valid_forward_rule_ids(&state, req.forward_rule_ids.as_deref()).await?;

    // 单条 UPDATE 原子落库
    let mut tx = state.db.pool.begin().await?;
    write_model_fields(
        &mut tx,
        &state,
        tbl,
        id,
        &req,
        ModelWrite {
            new_mid: None,
            pre_deduction,
            forward_rule_ids,
            discount: discount.as_ref(),
        },
    )
    .await?;
    // 系统插件模型启用/禁用双向同步：编辑模型仓库目录行时同步更新 models 同源行
    if let Some(active) = req.is_active {
        let lib_mid: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT COALESCE(mid, '') FROM model_library WHERE id = ?"),
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(preset_mid) = lib_mid
            .as_deref()
            .and_then(|m| system_plugin_preset_mid(m, None))
        {
            sqlx::query(&state.db.format_query(
                "UPDATE models SET is_active = ?, updated_at = CURRENT_TIMESTAMP \
                 WHERE (library_mid = ? AND library_mid <> '') OR mid = ?",
            ))
            .bind(active)
            .bind(preset_mid)
            .bind(preset_mid)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    log_discount_patch_risk(tbl, id, discount.as_ref());

    let mut model: Model = sqlx::query_as(&format!(
        "SELECT {} FROM model_library WHERE id = $1",
        crate::db::preset_models::LIBRARY_MODEL_COLUMNS
    ))
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;
    attach_plugin_sources(&state.db.pool, std::slice::from_mut(&mut model)).await;

    Ok(Json(model))
}

pub async fn delete_library_model(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let mid: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COALESCE(mid, '') FROM model_library WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(ref m) = mid {
        if let Some((_, plugin_title)) = system_plugin_for_model(m, None) {
            return Err(crate::error::AppError::BadRequest(format!(
                "来源于「{plugin_title}」的系统插件模型不支持删除"
            )));
        }
    }

    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM model_library WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(serde_json::json!({ "success": true })))
}

#[cfg(test)]
mod model_id_retarget_tests {
    use super::retarget_channel_model_keys;

    #[test]
    fn moves_alias_keys_when_channel_binds_mid() {
        let (models, mapping, config, changed) = retarget_channel_model_keys(
            r#"["301001"]"#,
            r#"{"old-id":"upstream-a"}"#,
            r#"{"ha_model_mapping":{"old-id":{"9":"ha-up"}},"res_model_mapping":{"old-id":{"default":{"1080p":"r-up"}}},"tos_storage_enabled":true}"#,
            "301001",
            "old-id",
            "new-id",
            false,
            false,
        );
        assert!(changed);
        assert_eq!(models, r#"["301001"]"#);
        let mapping: serde_json::Value = serde_json::from_str(&mapping).unwrap();
        assert_eq!(mapping["new-id"], "upstream-a");
        assert!(mapping.get("old-id").is_none());
        let config: serde_json::Value = serde_json::from_str(&config).unwrap();
        assert_eq!(config["ha_model_mapping"]["new-id"]["9"], "ha-up");
        assert_eq!(
            config["res_model_mapping"]["new-id"]["default"]["1080p"],
            "r-up"
        );
        assert_eq!(config["tos_storage_enabled"], true);
    }

    #[test]
    fn leaves_mapping_when_another_selected_model_still_uses_old_id() {
        let (models, mapping, _, changed) = retarget_channel_model_keys(
            r#"["301001","309999"]"#,
            r#"{"old-id":"upstream-a"}"#,
            "{}",
            "301001",
            "old-id",
            "new-id",
            true,
            true,
        );
        assert!(!changed);
        assert_eq!(models, r#"["301001","309999"]"#);
        assert_eq!(mapping, r#"{"old-id":"upstream-a"}"#);
    }

    #[test]
    fn rewrites_legacy_model_id_token_only_when_nobody_else_owns_it() {
        let (models, mapping, _, changed) = retarget_channel_model_keys(
            r#"["old-id"]"#,
            r#"{"old-id":"upstream-a"}"#,
            "{}",
            "301001",
            "old-id",
            "new-id",
            false,
            false,
        );
        assert!(changed);
        assert_eq!(models, r#"["301001"]"#);
        let mapping: serde_json::Value = serde_json::from_str(&mapping).unwrap();
        assert_eq!(mapping["new-id"], "upstream-a");
    }
}

#[cfg(test)]
mod copy_name_tests {
    use super::{copy_name, CopyModelRequest};

    #[test]
    fn keeps_source_name_when_blank_or_missing() {
        let none = CopyModelRequest { name: None };
        let blank = CopyModelRequest {
            name: Some("   ".into()),
        };
        assert_eq!(copy_name(&none, "GPT-4o"), "GPT-4o");
        assert_eq!(copy_name(&blank, "GPT-4o"), "GPT-4o");
    }

    #[test]
    fn uses_trimmed_new_name() {
        let req = CopyModelRequest {
            name: Some("  GPT-4o 副本 ".into()),
        };
        assert_eq!(copy_name(&req, "GPT-4o"), "GPT-4o 副本");
    }
}

#[cfg(test)]
mod pre_deduction_validation_tests {
    use super::validate_pre_deduction;

    #[test]
    fn rejects_missing_zero_negative_and_non_finite() {
        assert!(validate_pre_deduction(None).is_err());
        assert!(validate_pre_deduction(Some(0.0)).is_err());
        assert!(validate_pre_deduction(Some(-1.0)).is_err());
        assert!(validate_pre_deduction(Some(f64::NAN)).is_err());
        assert!(validate_pre_deduction(Some(f64::INFINITY)).is_err());
    }

    #[test]
    fn accepts_positive_and_rounds_to_six_decimals() {
        assert_eq!(validate_pre_deduction(Some(1.0)).unwrap(), 1.0);
        assert_eq!(
            validate_pre_deduction(Some(0.1234567)).unwrap(),
            0.123457
        );
    }
}

#[cfg(test)]
mod system_plugin_model_tests {
    use super::{system_plugin_for_model, system_plugin_preset_mid};

    #[test]
    fn detects_volc_mediakit_by_mid_or_library_mid() {
        assert_eq!(
            system_plugin_for_model("vve-sd", None).map(|(p, _)| p),
            Some("volcengine_enhance")
        );
        assert_eq!(
            system_plugin_for_model("304512", Some("vir-bg")).map(|(p, _)| p),
            Some("volcengine_enhance")
        );
        assert_eq!(
            system_plugin_preset_mid("304512", Some("vvi-fi")),
            Some("vvi-fi")
        );
        assert_eq!(system_plugin_preset_mid("vvd-mc", None), Some("vvd-mc"));
        assert_eq!(system_plugin_for_model("310001", None), None);
        assert_eq!(system_plugin_for_model("304512", Some("310001")), None);
        #[cfg(feature = "commercial_plugins")]
        {
            assert_eq!(
                system_plugin_for_model("310009", None).map(|(p, _)| p),
                Some("commercial_preset_models")
            );
            assert_eq!(
                system_plugin_for_model("304512", Some("310010")).map(|(p, _)| p),
                Some("commercial_preset_models")
            );
            assert_eq!(
                system_plugin_preset_mid("304512", Some("310009")),
                Some("310009")
            );
        }
    }
}

#[cfg(test)]
mod channel_status_tests {
    use super::{is_channel_upstream_usable, is_model_channel_bound};
    use std::collections::HashSet;

    #[test]
    fn checks_ha_and_preset_channel_usability() {
        let active_presets: HashSet<i64> = [10, 20].into_iter().collect();
        let is_active = |pid: i64| active_presets.contains(&pid);

        assert!(is_channel_upstream_usable(
            "high_availability_group",
            None,
            r#"{"sub_channels":[99,"20"]}"#,
            is_active
        ));
        assert!(!is_channel_upstream_usable(
            "high_availability_group",
            None,
            r#"{"sub_channels":[99]}"#,
            is_active
        ));
        assert!(is_channel_upstream_usable(
            "openai",
            Some(10),
            "{}",
            is_active
        ));
        assert!(!is_channel_upstream_usable(
            "openai",
            Some(99),
            "{}",
            is_active
        ));
        assert!(is_channel_upstream_usable(
            "volcengine",
            None,
            "{}",
            is_active
        ));
    }

    #[test]
    fn matches_mid_strictly_between_variants_and_falls_back_for_legacy_model_id() {
        let tokens: HashSet<String> = ["300001", "legacy-gpt-4", "vie-en"]
            .into_iter()
            .map(String::from)
            .collect();

        assert!(is_model_channel_bound("300001", "gpt-4o", &tokens));
        assert!(!is_model_channel_bound("300002", "gpt-4o", &tokens));
        assert!(is_model_channel_bound("300003", "legacy-gpt-4", &tokens));
        assert!(is_model_channel_bound(
            "vie-en",
            "volc-image-enhance",
            &tokens
        ));
        assert!(!is_model_channel_bound("300004", "300001", &tokens));
    }
}
