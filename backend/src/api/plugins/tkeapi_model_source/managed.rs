/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 受管上游渠道配置（`channel_configs`）与渠道分组（`channels`）同步、只读门禁、模型联动及安全解绑资源清理。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use sqlx::Row;

use super::billing_sync::cleanup_unused_source_billing_rules;
use super::client::{
    extract_remote_error_message, normalize_tkeapi_backup_origins, normalize_tkeapi_origin,
    read_capped_body, send_source_request_failover, source_http_client, validate_tkeapi_origins,
};
use super::remote_token::{
    allowed_models_match, parse_allowed_models, verify_remote_llm_api_key,
};
use super::types::{
    DeletePreviewOrphanModel, DeleteSourceOptions, DeleteSourcePreview, DeleteSourceSummary,
    LocalUserLevelOption, TkeapiModelSourceRow, BINDING_ACCESS_ALL, BINDING_ACCESS_ALLOW,
    BINDING_ACCESS_EXCLUDE, BINDING_ACCESS_INHERIT, EFFECTIVE_ACCESS_BLOCKED_EMPTY_WHITELIST,
    MANAGED_CHANNEL_GROUP_AID_PREFIX, MANAGED_CONFIG_YID_PREFIX, MAX_ACCOUNT_BODY_BYTES,
    SOURCE_ACCESS_ALL, SOURCE_ACCESS_ALLOW, SOURCE_ACCESS_EXCLUDE,
};
use crate::error::{AppError, AppResult};
use crate::AppState;

/// 精准清除当前受管渠道/配置的 HA 熔断状态，不波及站内其他渠道。
fn clear_managed_channel_meltdown(state: &AppState, group_aid: &str, config_id: Option<i64>) {
    if state.failed_channels.is_empty() {
        return;
    }
    let group_prefix = format!("{group_aid}_");
    let cfg_suffix = config_id.map(|id| format!("_config_{id}"));
    crate::relay::ha::retain_melted_and_wake(state, |k| {
        k != group_aid
            && !k.starts_with(&group_prefix)
            && !cfg_suffix.as_deref().is_some_and(|s| k.ends_with(s))
    });
}

fn managed_config_yid(source_id: i64) -> String {
    format!("{MANAGED_CONFIG_YID_PREFIX}{source_id}")
}

pub(crate) fn managed_channel_group_aid(source_id: i64) -> String {
    format!("{MANAGED_CHANNEL_GROUP_AID_PREFIX}{source_id}")
}

pub(crate) fn managed_channel_bucket_prefix(source_id: i64) -> String {
    format!("{MANAGED_CHANNEL_GROUP_AID_PREFIX}{source_id}_")
}

/// 解析托管资源前缀中的 `source_id`：
/// 兼容默认分组（`tms_grp_{source_id}`）、按用户组权限自动分桶分组（`tms_grp_{source_id}_{hash}`）及配置（`tms_src_{source_id}`）。
pub(crate) fn parse_prefixed_source_id(raw: &str, prefix: &str) -> Option<i64> {
    let rest = raw.trim().strip_prefix(prefix)?;
    let sid_part = match rest.split_once('_') {
        Some((sid, suffix)) if !suffix.is_empty() => sid,
        Some(_) => return None,
        None => rest,
    };
    sid_part.parse::<i64>().ok()
}

/// 查询当前上游源对应的全部托管模型渠道分组 ID（含默认主分组 `tms_grp_{id}` 及所有权限分桶 `tms_grp_{id}_*`）。
pub(crate) async fn load_managed_channel_ids_for_source(
    db: &crate::db::Database,
    source_id: i64,
    primary_channel_id: Option<i64>,
) -> AppResult<Vec<i64>> {
    let base_aid = managed_channel_group_aid(source_id);
    let bucket_prefix = managed_channel_bucket_prefix(source_id);
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM channels \
         WHERE id = COALESCE($1, -1) \
            OR group_aid = $2 \
            OR starts_with(COALESCE(group_aid, ''), $3) \
         ORDER BY id ASC",
    )
    .bind(primary_channel_id)
    .bind(&base_aid)
    .bind(&bucket_prefix)
    .fetch_all(&db.pool)
    .await?;
    Ok(ids)
}

/// 加载本站当前全部用户组（`user_levels`），供源/模型权限配置、规范化校验及自动分桶命名使用。
pub(crate) async fn load_local_user_levels(
    db: &crate::db::Database,
) -> AppResult<Vec<LocalUserLevelOption>> {
    let rows: Vec<LocalUserLevelOption> = sqlx::query_as(&db.format_query(
        "SELECT id, name, group_key, COALESCE(is_default, 0) AS is_default, \
                COALESCE(sort_order, 0) AS sort_order \
         FROM user_levels \
         ORDER BY is_default DESC, sort_order DESC, id ASC",
    ))
    .fetch_all(&db.pool)
    .await?;
    Ok(rows)
}

pub(crate) fn parse_group_list_json(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

/// 将任意用户输入/存量的用户组标识（数字 `id`、前导补零 ID 或 `group_key`）过滤并归一化为站内现存 `user_levels.id` 字符串（去重、确定性排序）。
pub(crate) fn canonicalize_group_ids_against_levels(
    raw: &[String],
    levels: &[LocalUserLevelOption],
) -> Vec<String> {
    raw.iter()
        .filter_map(|item| {
            let key = item.trim();
            if key.is_empty() {
                return None;
            }
            let numeric_key = key.parse::<i64>().ok();
            levels
                .iter()
                .find(|lv| numeric_key == Some(lv.id) || lv.group_key == key)
                .map(|lv| lv.id)
        })
        .collect::<BTreeSet<i64>>()
        .into_iter()
        .map(|id| id.to_string())
        .collect()
}

fn normalize_access_groups(
    mode: i64,
    is_allow: bool,
    raw: &[String],
    levels: &[LocalUserLevelOption],
) -> AppResult<(i64, String, String)> {
    let ids = canonicalize_group_ids_against_levels(raw, levels);
    if ids.is_empty() {
        let label = if is_allow { "仅允许指定用户组" } else { "排除指定用户组" };
        return Err(AppError::BadRequest(format!("「{label}」模式下请至少选择一个有效用户组")));
    }
    let json = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_string());
    Ok(if is_allow { (mode, json, "[]".to_string()) } else { (mode, "[]".to_string(), json) })
}

/// 校验并规范化上游源默认用户组访问配置，返回 `(mode, allow_json, exclude_json)`。
pub(crate) fn validate_and_normalize_source_access(
    raw_mode: i64,
    raw_allow: &[String],
    raw_exclude: &[String],
    levels: &[LocalUserLevelOption],
) -> AppResult<(i64, String, String)> {
    match raw_mode {
        SOURCE_ACCESS_ALLOW => normalize_access_groups(SOURCE_ACCESS_ALLOW, true, raw_allow, levels),
        SOURCE_ACCESS_EXCLUDE => normalize_access_groups(SOURCE_ACCESS_EXCLUDE, false, raw_exclude, levels),
        _ => Ok((SOURCE_ACCESS_ALL, "[]".to_string(), "[]".to_string())),
    }
}

/// 校验并规范化单模型绑定用户组访问配置，返回 `(mode, allow_json, exclude_json)`。
pub(crate) fn validate_and_normalize_binding_access(
    raw_mode: i64,
    raw_allow: &[String],
    raw_exclude: &[String],
    levels: &[LocalUserLevelOption],
) -> AppResult<(i64, String, String)> {
    match raw_mode {
        BINDING_ACCESS_ALLOW => normalize_access_groups(BINDING_ACCESS_ALLOW, true, raw_allow, levels),
        BINDING_ACCESS_EXCLUDE => normalize_access_groups(BINDING_ACCESS_EXCLUDE, false, raw_exclude, levels),
        BINDING_ACCESS_ALL => Ok((BINDING_ACCESS_ALL, "[]".to_string(), "[]".to_string())),
        _ => Ok((BINDING_ACCESS_INHERIT, "[]".to_string(), "[]".to_string())),
    }
}

/// 单模型综合上游源默认规则与存量 `user_levels` 后解析出的最终有效访问范围（SSOT）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EffectiveAccessScope {
    /// 全员可用：归入默认托管分组 `tms_grp_{source_id}`（`user_groups=[]`, `exclude_user_groups=[]`）
    AllUsers,
    /// 仅允许指定用户组（非空、已归一化排序）
    Allow(Vec<String>),
    /// 排除指定用户组（非空、已归一化排序）
    Exclude(Vec<String>),
    /// 白名单模式但所选用户组已全部被删除：严禁降级为 `user_groups=[]`（全员开放），自动摘除路由防越权泄露！
    BlockedEmptyWhitelist,
}

fn short_scope_hash(kind: &str, sorted_ids: &[String]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update(b":");
    hasher.update(sorted_ids.join(",").as_bytes());
    let digest = hasher.finalize();
    hex::encode(&digest[..5])
}

fn summarize_level_names(ids: &[String], level_names: &HashMap<String, String>) -> String {
    let resolved: Vec<String> = ids
        .iter()
        .map(|id| {
            level_names
                .get(id)
                .cloned()
                .unwrap_or_else(|| format!("组#{id}"))
        })
        .collect();
    if resolved.len() <= 3 {
        resolved.join("、")
    } else {
        format!("{}、{} 等{}组", resolved[0], resolved[1], resolved.len())
    }
}

impl EffectiveAccessScope {
    pub(crate) fn as_view_fields(&self) -> (i64, Vec<String>, Vec<String>) {
        match self {
            Self::AllUsers => (SOURCE_ACCESS_ALL, Vec::new(), Vec::new()),
            Self::Allow(ids) => (SOURCE_ACCESS_ALLOW, ids.clone(), Vec::new()),
            Self::Exclude(ids) => (SOURCE_ACCESS_EXCLUDE, Vec::new(), ids.clone()),
            Self::BlockedEmptyWhitelist => {
                (EFFECTIVE_ACCESS_BLOCKED_EMPTY_WHITELIST, Vec::new(), Vec::new())
            }
        }
    }

    pub(crate) fn bucket_group_aid(&self, source_id: i64) -> Option<String> {
        let prefix = managed_channel_bucket_prefix(source_id);
        match self {
            Self::AllUsers => Some(managed_channel_group_aid(source_id)),
            Self::Allow(ids) => Some(format!("{prefix}{}", short_scope_hash("allow", ids))),
            Self::Exclude(ids) => Some(format!("{prefix}{}", short_scope_hash("exclude", ids))),
            Self::BlockedEmptyWhitelist => None,
        }
    }

    pub(crate) fn channel_group_jsons(&self) -> (String, String) {
        match self {
            Self::AllUsers | Self::BlockedEmptyWhitelist => ("[]".to_string(), "[]".to_string()),
            Self::Allow(ids) => (
                serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_string()),
                "[]".to_string(),
            ),
            Self::Exclude(ids) => (
                "[]".to_string(),
                serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_string()),
            ),
        }
    }

    pub(crate) fn format_channel_name(
        &self,
        source_name: &str,
        level_names: &HashMap<String, String>,
    ) -> String {
        match self {
            Self::AllUsers | Self::BlockedEmptyWhitelist => format!("模型源专卖 · {source_name}"),
            Self::Allow(ids) => format!(
                "模型源专卖 · {source_name} [仅 {}]",
                summarize_level_names(ids, level_names)
            ),
            Self::Exclude(ids) => format!(
                "模型源专卖 · {source_name} [排除 {}]",
                summarize_level_names(ids, level_names)
            ),
        }
    }
}

/// 解析单模型最终生效的用户组访问范围：
/// - `BINDING_ACCESS_ALL` -> 全员可用；
/// - `BINDING_ACCESS_ALLOW` -> 白名单过滤现存 `user_levels`，全被删时返回 `BlockedEmptyWhitelist` 防止误降级全员开放；
/// - `BINDING_ACCESS_EXCLUDE` -> 黑名单过滤现存 `user_levels`，全被删时语义等价全员可用；
/// - `BINDING_ACCESS_INHERIT` -> 继承上游源默认配置按同规则解析。
pub(crate) fn resolve_effective_access_scope(
    source_default_mode: i64,
    source_default_allow: &[String],
    source_default_exclude: &[String],
    binding_mode: i64,
    binding_allow: &[String],
    binding_exclude: &[String],
    levels: &[LocalUserLevelOption],
) -> EffectiveAccessScope {
    let resolve_allow = |raw: &[String]| {
        let valid = canonicalize_group_ids_against_levels(raw, levels);
        if valid.is_empty() {
            EffectiveAccessScope::BlockedEmptyWhitelist
        } else {
            EffectiveAccessScope::Allow(valid)
        }
    };
    let resolve_exclude = |raw: &[String]| {
        let valid = canonicalize_group_ids_against_levels(raw, levels);
        if valid.is_empty() {
            EffectiveAccessScope::AllUsers
        } else {
            EffectiveAccessScope::Exclude(valid)
        }
    };

    match binding_mode {
        BINDING_ACCESS_ALL => EffectiveAccessScope::AllUsers,
        BINDING_ACCESS_ALLOW => resolve_allow(binding_allow),
        BINDING_ACCESS_EXCLUDE => resolve_exclude(binding_exclude),
        _ => match source_default_mode {
            SOURCE_ACCESS_ALLOW => resolve_allow(source_default_allow),
            SOURCE_ACCESS_EXCLUDE => resolve_exclude(source_default_exclude),
            _ => EffectiveAccessScope::AllUsers,
        },
    }
}

/// 托管上游源的货币与汇率配置摘要（与 `ManagedResourceMaps` 同次读库，供「上游渠道配置预设」列表实时对齐货币单位与汇率）。
#[derive(Debug, Clone, Default)]
pub struct ManagedSourceCurrency {
    pub remote_currency: String,
    pub remote_currency_symbol: String,
    pub currency_rate_mode: String,
    pub currency_rate: f64,
}

/// 站点内由 `tkeapi_model_source` 插件托管的 `channel_configs` / `channels` 映射表（单次读库供列表与导入复用）。
#[derive(Debug, Default)]
pub struct ManagedResourceMaps {
    pub configs: HashMap<i64, (i64, String)>,
    pub channels: HashMap<i64, (i64, String)>,
    pub sources_by_id: HashMap<i64, String>,
    pub source_currencies: HashMap<i64, ManagedSourceCurrency>,
}

impl ManagedResourceMaps {
    pub fn resolve_config(&self, config_id: i64, yid: &str) -> Option<(i64, String)> {
        if let Some(hit) = self.configs.get(&config_id) {
            return Some(hit.clone());
        }
        let sid = parse_prefixed_source_id(yid, MANAGED_CONFIG_YID_PREFIX)?;
        self.sources_by_id
            .get(&sid)
            .map(|name| (sid, name.clone()))
    }

    pub fn resolve_channel(
        &self,
        channel_id: i64,
        group_aid: Option<&str>,
    ) -> Option<(i64, String)> {
        if let Some(hit) = self.channels.get(&channel_id) {
            return Some(hit.clone());
        }
        let sid = parse_prefixed_source_id(group_aid?, MANAGED_CHANNEL_GROUP_AID_PREFIX)?;
        self.sources_by_id
            .get(&sid)
            .map(|name| (sid, name.clone()))
    }

    pub fn currency_for_source(&self, source_id: i64) -> Option<&ManagedSourceCurrency> {
        self.source_currencies.get(&source_id)
    }
}

/// 读取全部活跃 TKEAPI 上游模型源的托管映射（源删除后若因外部引用保留配置，不再在映射内从而自动解锁）。
pub async fn load_managed_resource_maps(db: &crate::db::Database) -> ManagedResourceMaps {
    #[allow(clippy::type_complexity)]
    let rows: Vec<(
        i64,
        String,
        Option<i64>,
        Option<i64>,
        String,
        String,
        String,
        f64,
    )> = sqlx::query_as(&db.format_query(
        "SELECT id, name, managed_channel_config_id, managed_channel_id, \
                COALESCE(remote_currency, ''), COALESCE(remote_currency_symbol, ''), \
                COALESCE(currency_rate_mode, 'auto'), COALESCE(currency_rate, 1.0) \
         FROM tkeapi_model_sources",
    ))
    .fetch_all(&db.pool)
    .await
    .unwrap_or_default();

    let mut maps = ManagedResourceMaps::default();
    for (
        sid,
        name,
        cfg_id,
        ch_id,
        remote_currency,
        remote_currency_symbol,
        currency_rate_mode,
        currency_rate,
    ) in rows
    {
        if let Some(cid) = cfg_id {
            maps.configs.insert(cid, (sid, name.clone()));
        }
        if let Some(chid) = ch_id {
            maps.channels.insert(chid, (sid, name.clone()));
        }
        maps.sources_by_id.insert(sid, name);
        maps.source_currencies.insert(
            sid,
            ManagedSourceCurrency {
                remote_currency,
                remote_currency_symbol,
                currency_rate_mode,
                currency_rate,
            },
        );
    }
    maps
}

/// 批量加载所有本站模型绑定的 TKEAPI 上游模型源摘要（按 `local_model_id` 归组，供后台模型列表展示标签与筛选）。
pub async fn load_model_tkeapi_sources_map(
    db: &crate::db::Database,
) -> HashMap<i64, Vec<crate::models::model::ModelTkeapiSourceRef>> {
    let rows: Vec<(i64, i64, String, String, i64, String, i64, String, i64)> = sqlx::query_as(
        &db.format_query(
            r#"SELECT b.local_model_id, b.source_id, s.name, b.remote_model_id, b.is_active,
                      COALESCE(b.markup_mode, 'fixed'),
                      COALESCE(b.auto_raise_both_mode, 0),
                      COALESCE(s.price_guard_mode, 'warn'),
                      COALESCE(b.auto_sync_minutes, -1)
               FROM tkeapi_model_source_bindings b
               JOIN tkeapi_model_sources s ON s.id = b.source_id
               ORDER BY b.id ASC"#,
        ),
    )
    .fetch_all(&db.pool)
    .await
    .unwrap_or_default();

    let mut map: HashMap<i64, Vec<crate::models::model::ModelTkeapiSourceRef>> = HashMap::new();
    for (
        local_model_id,
        source_id,
        source_name,
        remote_model_id,
        is_active,
        markup_mode,
        auto_raise_both_mode,
        price_guard_mode,
        auto_sync_minutes,
    ) in rows
    {
        let price_sync = super::pricing_guard::is_price_sync_mode(&markup_mode);
        let auto_raise_both = super::pricing_guard::is_auto_raise_both_effective(
            &price_guard_mode,
            &markup_mode,
            auto_raise_both_mode,
        );
        let auto_sync_off =
            super::pricing_guard::normalize_binding_auto_sync_minutes(auto_sync_minutes)
                == super::types::BINDING_AUTO_SYNC_OFF;
        map.entry(local_model_id)
            .or_default()
            .push(crate::models::model::ModelTkeapiSourceRef {
                source_id,
                source_name,
                remote_model_id,
                is_active,
                auto_raise_both,
                price_sync,
                auto_sync_off,
            });
    }
    map
}

/// 统计指定本站模型 MID 当前仍在执行中的异步任务数（用于删除本地模型前防结算串价/丢计费规则）。
pub async fn count_running_async_tasks_for_mid(
    db: &crate::db::Database,
    mid: &str,
) -> AppResult<i64> {
    let trimmed = mid.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let count: i64 = sqlx::query_scalar(&db.format_query(
        "SELECT COUNT(*)::bigint FROM logs \
         WHERE is_completed = 0 AND status_code IN (0, 200) \
           AND COALESCE(task_id, '') <> '' AND model_mid = ?",
    ))
    .bind(trimmed)
    .fetch_one(&db.pool)
    .await?;
    Ok(count)
}

/// 统计指定渠道分组当前仍在执行中的异步任务数（用于回收空权限分桶前保护在途任务轮询与结算）。
async fn count_running_async_tasks_for_channel(
    db: &crate::db::Database,
    channel_id: i64,
) -> AppResult<i64> {
    let count: i64 = sqlx::query_scalar(&db.format_query(
        "SELECT COUNT(*)::bigint FROM logs \
         WHERE is_completed = 0 AND status_code IN (0, 200) \
           AND COALESCE(task_id, '') <> '' AND channel_id = ?",
    ))
    .bind(channel_id)
    .fetch_one(&db.pool)
    .await?;
    Ok(count)
}

/// 判断本站模型是否绑定了任意 TKEAPI 模型源。
pub async fn is_tkeapi_source_bound_model(
    db: &crate::db::Database,
    local_model_id: i64,
) -> AppResult<bool> {
    let exists: bool = sqlx::query_scalar(&db.format_query(
        "SELECT EXISTS(SELECT 1 FROM tkeapi_model_source_bindings WHERE local_model_id = ?)",
    ))
    .bind(local_model_id)
    .fetch_one(&db.pool)
    .await?;
    Ok(exists)
}

/// 本站模型删除后同步清理关联的 TKEAPI 模型源绑定、刷新受影响源的受管渠道与路由缓存，
/// 并顺手清理已无任何模型引用的本源自动计费规则（`{source_code}-%`）。
pub async fn cleanup_bindings_for_deleted_local_model(
    state: &AppState,
    local_model_id: i64,
) -> AppResult<Vec<i64>> {
    let source_ids: Vec<i64> = sqlx::query_scalar(&state.db.format_query(
        "DELETE FROM tkeapi_model_source_bindings WHERE local_model_id = ? RETURNING source_id",
    ))
    .bind(local_model_id)
    .fetch_all(&state.db.pool)
    .await?;

    let mut unique_sources: Vec<i64> = Vec::new();
    for sid in source_ids {
        if !unique_sources.contains(&sid) {
            unique_sources.push(sid);
        }
    }
    for &sid in &unique_sources {
        if let Err(e) = sync_managed_channel_for_source(state, sid).await {
            tracing::warn!(
                "[TkeapiModelSource] 模型删除联动刷新托管渠道失败(source_id={}, model_id={}): {}",
                sid,
                local_model_id,
                e
            );
        }
        if let Ok(Some(code)) = sqlx::query_scalar::<_, String>(&state.db.format_query(
            "SELECT COALESCE(source_code, '') FROM tkeapi_model_sources WHERE id = ?",
        ))
        .bind(sid)
        .fetch_optional(&state.db.pool)
        .await
        {
            let _ = cleanup_unused_source_billing_rules(&state.db, &code, false).await;
        }
    }
    Ok(unique_sources)
}

async fn find_managed_source_name(
    db: &crate::db::Database,
    col: &str,
    resource_id: i64,
    fallback_source_id: Option<i64>,
) -> AppResult<Option<String>> {
    let name: Option<String> = if let Some(sid) = fallback_source_id {
        let sql = format!(
            "SELECT name FROM tkeapi_model_sources WHERE {col} = ? OR id = ? LIMIT 1"
        );
        sqlx::query_scalar(&db.format_query(&sql))
            .bind(resource_id)
            .bind(sid)
            .fetch_optional(&db.pool)
            .await?
    } else {
        let sql = format!("SELECT name FROM tkeapi_model_sources WHERE {col} = ? LIMIT 1");
        sqlx::query_scalar(&db.format_query(&sql))
            .bind(resource_id)
            .fetch_optional(&db.pool)
            .await?
    };
    Ok(name)
}

/// 拦截对插件托管 `channel_configs` 的任何编辑、复制、清零或删除请求。
pub async fn reject_if_managed_channel_config(
    db: &crate::db::Database,
    config_id: i64,
    yid: &str,
) -> AppResult<()> {
    let fallback_sid = parse_prefixed_source_id(yid, MANAGED_CONFIG_YID_PREFIX);
    if let Some(source_name) =
        find_managed_source_name(db, "managed_channel_config_id", config_id, fallback_sid).await?
    {
        return Err(AppError::Forbidden(format!(
            "该上游渠道配置由「TKEAPI模型源运营」（{source_name}）自动托管，仅支持只读查看，请前往插件管理操作"
        )));
    }
    Ok(())
}

/// 拦截对插件托管 `channels` 的任何编辑、清零、熔断操作或删除请求。
pub async fn reject_if_managed_channel(
    db: &crate::db::Database,
    channel_id: i64,
    group_aid: Option<&str>,
) -> AppResult<()> {
    let fallback_sid =
        group_aid.and_then(|aid| parse_prefixed_source_id(aid, MANAGED_CHANNEL_GROUP_AID_PREFIX));
    if let Some(source_name) =
        find_managed_source_name(db, "managed_channel_id", channel_id, fallback_sid).await?
    {
        return Err(AppError::Forbidden(format!(
            "该模型渠道分组由「TKEAPI模型源运营」（{source_name}）自动托管，仅支持只读查看，请前往插件管理操作"
        )));
    }
    Ok(())
}

/// 读取全部活跃 TKEAPI 模型源的 `source_code -> name` 映射，用于标识 `{source_code}-...` 自动镜像计费规则。
pub async fn load_managed_billing_source_codes(
    db: &crate::db::Database,
) -> HashMap<String, String> {
    let rows: Vec<(String, String)> = sqlx::query_as(&db.format_query(
        "SELECT COALESCE(source_code, ''), name FROM tkeapi_model_sources WHERE COALESCE(source_code, '') <> ''",
    ))
    .fetch_all(&db.pool)
    .await
    .unwrap_or_default();
    let mut by_code: HashMap<String, String> = HashMap::with_capacity(rows.len());
    for (code, name) in rows {
        let key = code.trim().to_ascii_uppercase();
        if !key.is_empty() {
            by_code.insert(key, name);
        }
    }
    by_code
}

/// 根据 `pid` 与 `is_system` 判断计费规则是否归属某个活跃 TKEAPI 模型源，命中返回源名称。
pub fn match_managed_billing_rule_source<'a>(
    pid: &str,
    is_system: i64,
    by_code: &'a HashMap<String, String>,
) -> Option<&'a str> {
    if is_system != 0 || by_code.is_empty() {
        return None;
    }
    let (prefix, rest) = pid.trim().split_once('-')?;
    if rest.trim().is_empty() {
        return None;
    }
    by_code
        .get(&prefix.trim().to_ascii_uppercase())
        .map(String::as_str)
}

/// 拦截对活跃 TKEAPI 模型源自动镜像计费规则（`pid = "{source_code}-..."`）的手工篡改，防止改后被巡检静默覆盖（解绑源后自动解锁）。
pub async fn reject_if_managed_billing_rule(
    db: &crate::db::Database,
    billing_rule_id: i64,
) -> AppResult<()> {
    let meta: Option<(String, i64)> = sqlx::query_as(&db.format_query(
        "SELECT COALESCE(pid, ''), COALESCE(is_system, 0) FROM billing_rules WHERE id = ?",
    ))
    .bind(billing_rule_id)
    .fetch_optional(&db.pool)
    .await?;
    let Some((pid, is_system)) = meta else {
        return Ok(());
    };
    if is_system != 0 {
        return Ok(());
    }
    let Some((prefix, rest)) = pid.trim().split_once('-') else {
        return Ok(());
    };
    let code = prefix.trim().to_ascii_uppercase();
    if code.is_empty() || rest.trim().is_empty() {
        return Ok(());
    }
    let source_name: Option<String> = sqlx::query_scalar(&db.format_query(
        "SELECT name FROM tkeapi_model_sources WHERE UPPER(COALESCE(source_code, '')) = ? LIMIT 1",
    ))
    .bind(&code)
    .fetch_optional(&db.pool)
    .await?;
    if let Some(name) = source_name {
        return Err(AppError::Forbidden(format!(
            "该计费规则由「TKEAPI模型源运营」（{name}）自动同步镜像维护，手动修改会被下次巡检覆盖；如需自定义定价，请复制该规则生成独立模板并改绑至模型，或在模型列表调整售卖折扣"
        )));
    }
    Ok(())
}

/// 判断当前源是否应因穿仓欠费或低余额触发自动熔断。
pub fn should_pause_for_balance(row: &TkeapiModelSourceRow) -> bool {
    if row.account_api_supported == 0 {
        return false;
    }
    if row.remote_cash_in_arrears == 1 {
        return true;
    }
    if let (Some(min_bal), Some(avail)) = (row.min_balance_pause, row.remote_available_funds) {
        if min_bal.is_finite() && avail.is_finite() && avail < min_bal {
            return true;
        }
    }
    false
}

/// 同步/确保该模型源对应的受管 `channel_configs` 与 `channels` 存在且与源状态、密钥、余额、绑定模型完全一致。
pub async fn sync_managed_channel_for_source(
    state: &AppState,
    source_id: i64,
) -> AppResult<(Option<i64>, Option<i64>)> {
    let row = super::sources::load_source_by_id(state, source_id).await?;
    sync_managed_channel_with_row(state, &row).await
}

/// 当站点「用户等级管理」删除或重命名用户组后，0 上游网络请求本地重对齐全部活跃模型源的权限分桶与分组名称。
pub async fn sync_all_managed_channels(state: &AppState) {
    let ids: Vec<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM tkeapi_model_sources ORDER BY id ASC",
    ))
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    for sid in ids {
        let _ = sync_managed_channel_for_source(state, sid).await;
    }
}

pub(crate) async fn sync_managed_channel_with_row(
    state: &AppState,
    row: &TkeapiModelSourceRow,
) -> AppResult<(Option<i64>, Option<i64>)> {
    let yid = managed_config_yid(row.id);
    let group_aid = managed_channel_group_aid(row.id);
    let bucket_prefix = managed_channel_bucket_prefix(row.id);

    // 若尚未绑定并校验同账号调用密钥：如有旧受管渠道（含全部权限分桶）则全部禁用，不新建（仅状态真变更时才失效全站路由缓存）
    if row.llm_api_key.trim().is_empty() || row.llm_key_verified != 1 {
        let mut disabled_any = false;
        if let Some(cid) = row.managed_channel_config_id {
            disabled_any |= sqlx::query(
                "UPDATE channel_configs SET status = 0, updated_at = CURRENT_TIMESTAMP WHERE id = $1 AND status <> 0",
            )
            .bind(cid)
            .execute(&state.db.pool)
            .await
            .is_ok_and(|r| r.rows_affected() > 0);
        }
        let managed_ch_ids =
            load_managed_channel_ids_for_source(&state.db, row.id, row.managed_channel_id)
                .await
                .unwrap_or_default();
        if !managed_ch_ids.is_empty() {
            disabled_any |= sqlx::query(
                "UPDATE channels SET status = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ANY($1) AND status <> 0",
            )
            .bind(&managed_ch_ids)
            .execute(&state.db.pool)
            .await
            .is_ok_and(|r| r.rows_affected() > 0);
        }
        if disabled_any {
            clear_managed_channel_meltdown(state, &group_aid, row.managed_channel_config_id);
            crate::relay::router::invalidate_channel_cache();
            crate::relay::router::invalidate_channel_configs_cache();
        }
        return Ok((row.managed_channel_config_id, row.managed_channel_id));
    }

    let origin = normalize_tkeapi_origin(&row.base_url)?;
    let backup_urls =
        normalize_tkeapi_backup_origins(&origin, &row.parsed_backup_base_urls()).unwrap_or_default();
    let backup_urls_json = serde_json::to_string(&backup_urls).unwrap_or_else(|_| "[]".to_string());
    let paused_balance = should_pause_for_balance(row);
    let effective_status: i64 = i64::from(row.is_enabled == 1 && !paused_balance);
    // 托管上游渠道倍率固定为安全基准 1.0（各模型真实成本与底价由本站 models.site_discount 与绑定记录独立守护，防止跨模型特价穿透）
    let config_name = format!("模型源 · {}", row.name);
    let remark = format!("TKEAPI模型源运营自动托管（source_id={}）", row.id);
    let mut routing_changed = false;

    // 同步上游货币单位、本站货币单位与跨币种生效汇率（与插件「跨币种汇率换算」同一 SSOT）
    let fx_ctx = super::pricing_guard::resolve_source_currency_context(state, row).await;
    let synced_up_curr = fx_ctx.remote_currency;
    let synced_site_curr = fx_ctx.site_currency;
    let synced_curr_rate = fx_ctx.effective_currency_rate;

    // 1. Upsert managed channel_configs（路由字段未变时仅按需更新余额与货币/汇率，避免重加密与击穿全站路由缓存）
    #[allow(clippy::type_complexity)]
    let existing_cfg: Option<(i64, String, Option<f64>, String, String, f64)> = sqlx::query_as(
        "SELECT id, api_key, upstream_balance, \
                COALESCE(upstream_currency, ''), COALESCE(site_currency, ''), COALESCE(upstream_currency_rate, 1.0) \
         FROM channel_configs WHERE id = COALESCE($1, -1) OR yid = $2 LIMIT 1",
    )
    .bind(row.managed_channel_config_id)
    .bind(&yid)
    .fetch_optional(&state.db.pool)
    .await?;

    let config_id: i64 = if let Some((
        cid,
        old_api_key,
        old_balance,
        old_up_curr,
        old_site_curr,
        old_curr_rate,
    )) = existing_cfg
    {
        let key_same = crate::auth::upstream_crypto::is_encrypted_secret(&old_api_key)
            && crate::auth::upstream_crypto::decrypt_secret(&old_api_key) == row.llm_api_key;
        let next_api_key = if key_same {
            old_api_key
        } else {
            crate::auth::upstream_crypto::encrypt_secret(&row.llm_api_key)?
        };
        let res = sqlx::query(
            r#"UPDATE channel_configs SET
                   name = $1, provider_type = 'openai', base_url = $2, backup_base_urls = $8, api_key = $3,
                   remark = $4, rate = 1.0, status = $5, upstream_system = 'Tkeapi',
                   upstream_balance = $6,
                   upstream_balance_updated_at = CASE WHEN ($6::double precision) IS NOT NULL THEN CURRENT_TIMESTAMP ELSE upstream_balance_updated_at END,
                   upstream_currency = $9, site_currency = $10, upstream_currency_rate = $11,
                   updated_at = CURRENT_TIMESTAMP
               WHERE id = $7
                 AND (name, provider_type, base_url, COALESCE(backup_base_urls, '[]'), api_key, rate, status)
                     IS DISTINCT FROM ($1, 'openai', $2, $8, $3, 1.0::double precision, $5)"#,
        )
        .bind(&config_name)
        .bind(&origin)
        .bind(&next_api_key)
        .bind(&remark)
        .bind(effective_status)
        .bind(row.remote_available_funds)
        .bind(cid)
        .bind(&backup_urls_json)
        .bind(&synced_up_curr)
        .bind(&synced_site_curr)
        .bind(synced_curr_rate)
        .execute(&state.db.pool)
        .await?;
        if res.rows_affected() > 0 {
            routing_changed = true;
        } else {
            let balance_changed = row
                .remote_available_funds
                .is_some_and(|bal| old_balance.is_none_or(|old| (old - bal).abs() > 1e-6));
            let currency_changed = old_up_curr != synced_up_curr
                || old_site_curr != synced_site_curr
                || (old_curr_rate - synced_curr_rate).abs() > 1e-8;
            if balance_changed || currency_changed {
                sqlx::query(
                    r#"UPDATE channel_configs SET
                           upstream_balance = CASE WHEN $1 THEN ($2::double precision) ELSE upstream_balance END,
                           upstream_balance_updated_at = CASE WHEN $1 THEN CURRENT_TIMESTAMP ELSE upstream_balance_updated_at END,
                           upstream_currency = $3,
                           site_currency = $4,
                           upstream_currency_rate = $5
                       WHERE id = $6"#,
                )
                .bind(balance_changed)
                .bind(row.remote_available_funds)
                .bind(&synced_up_curr)
                .bind(&synced_site_curr)
                .bind(synced_curr_rate)
                .bind(cid)
                .execute(&state.db.pool)
                .await?;
            }
        }
        cid
    } else {
        let enc_llm_key = crate::auth::upstream_crypto::encrypt_secret(&row.llm_api_key)?;
        routing_changed = true;
        sqlx::query(&state.db.format_query(
            r#"INSERT INTO channel_configs
                   (name, provider_type, base_url, backup_base_urls, api_key, remark, yid, sort_order, rate,
                    priority, weight, quota_limit, daily_quota_limit, weekly_quota_limit,
                    monthly_quota_limit, status, upstream_system, upstream_balance,
                    upstream_balance_updated_at, upstream_currency, site_currency, upstream_currency_rate)
               VALUES (?, 'openai', ?, ?, ?, ?, ?, 0, 1.0, 0, 1, -1.0, -1.0, -1.0, -1.0, ?, 'Tkeapi', ?,
                       CASE WHEN (?::double precision) IS NOT NULL THEN CURRENT_TIMESTAMP ELSE NULL END, ?, ?, ?)
               RETURNING id"#,
        ))
        .bind(&config_name)
        .bind(&origin)
        .bind(&backup_urls_json)
        .bind(&enc_llm_key)
        .bind(&remark)
        .bind(&yid)
        .bind(effective_status)
        .bind(row.remote_available_funds)
        .bind(row.remote_available_funds)
        .bind(&synced_up_curr)
        .bind(&synced_site_curr)
        .bind(synced_curr_rate)
        .fetch_one(&state.db.pool)
        .await?
        .get("id")
    };

    // 2. 加载当前源所有有效且可路由的绑定，并按用户组访问权限签名自动分桶（同权限模型聚合到同一托管渠道分组）
    let local_levels = load_local_user_levels(&state.db).await?;
    let level_names: HashMap<String, String> = local_levels
        .iter()
        .map(|lv| (lv.id.to_string(), lv.name.clone()))
        .collect();
    let src_allow = parse_group_list_json(&row.default_user_groups);
    let src_exclude = parse_group_list_json(&row.default_exclude_user_groups);

    #[allow(clippy::type_complexity)]
    let active_bindings: Vec<(String, String, String, String, i64, String, String)> =
        sqlx::query_as(&state.db.format_query(
            r#"SELECT COALESCE(NULLIF(TRIM(m.mid), ''), b.local_mid) AS local_mid,
                      m.model_id AS local_model_key,
                      b.remote_model_id,
                      COALESCE(m.model_id_alias, '') AS local_model_alias,
                      COALESCE(b.access_scope_mode, 0) AS access_scope_mode,
                      COALESCE(b.user_groups, '[]') AS user_groups,
                      COALESCE(b.exclude_user_groups, '[]') AS exclude_user_groups
               FROM tkeapi_model_source_bindings b
               JOIN models m ON m.id = b.local_model_id
               WHERE b.source_id = ?
                 AND b.is_active = 1
                 AND b.remote_missing = 0
                 AND m.is_active = 1
                 AND m.is_listed = 1
               ORDER BY b.id ASC"#,
        ))
        .bind(row.id)
        .fetch_all(&state.db.pool)
        .await?;

    struct ManagedBucketPayload {
        scope: EffectiveAccessScope,
        mids: Vec<String>,
        seen_mids: HashSet<String>,
        bindings: Vec<(String, String, String, String)>,
    }

    impl ManagedBucketPayload {
        fn new(scope: EffectiveAccessScope) -> Self {
            Self {
                scope,
                mids: Vec::new(),
                seen_mids: HashSet::new(),
                bindings: Vec::new(),
            }
        }
    }

    let allowed_models = parse_allowed_models(&row.llm_token_allowed_models);
    let mut buckets: BTreeMap<String, ManagedBucketPayload> = BTreeMap::new();
    for (
        local_mid,
        local_model_key,
        remote_model_id,
        local_model_alias,
        b_access_mode,
        b_allow_raw,
        b_exclude_raw,
    ) in active_bindings
    {
        if !allowed_models_match(&allowed_models, &remote_model_id) {
            continue;
        }
        let b_allow = parse_group_list_json(&b_allow_raw);
        let b_exclude = parse_group_list_json(&b_exclude_raw);
        let scope = resolve_effective_access_scope(
            row.default_access_mode,
            &src_allow,
            &src_exclude,
            b_access_mode,
            &b_allow,
            &b_exclude,
            &local_levels,
        );
        // 白名单所选用户组已全部被删时，严禁降级写入全员分组，直接跳过使其停路由直至管理员重新指派
        let Some(bucket_aid) = scope.bucket_group_aid(row.id) else {
            continue;
        };
        let entry = buckets
            .entry(bucket_aid)
            .or_insert_with(|| ManagedBucketPayload::new(scope));
        if !local_mid.trim().is_empty() && entry.seen_mids.insert(local_mid.clone()) {
            entry.mids.push(local_mid.clone());
        }
        entry
            .bindings
            .push((local_mid, local_model_key, remote_model_id, local_model_alias));
    }

    // 若当前源尚无任何可路由模型，保留 1 个默认空分组 `tms_grp_{id}` 维持主绑定槽位（其余旧权限分桶仍会在下方自动回收）
    if buckets.is_empty() {
        buckets.insert(
            group_aid.clone(),
            ManagedBucketPayload::new(EffectiveAccessScope::AllUsers),
        );
    }

    // 3. 按 `group_aid` 精确对齐该源名下全部托管渠道分组（PG 原生 IS DISTINCT FROM，路由字段未变时 0 写盘）
    let existing_channels: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(group_aid, '') FROM channels \
         WHERE id = COALESCE($1, -1) \
            OR group_aid = $2 \
            OR starts_with(COALESCE(group_aid, ''), $3) \
         ORDER BY id ASC",
    )
    .bind(row.managed_channel_id)
    .bind(&group_aid)
    .bind(&bucket_prefix)
    .fetch_all(&state.db.pool)
    .await?;

    let mut existing_by_aid: HashMap<String, i64> = HashMap::with_capacity(existing_channels.len());
    let mut orphan_or_dup_ids: Vec<i64> = Vec::new();
    for (chid, raw_aid) in existing_channels {
        let aid = raw_aid.trim().to_string();
        if aid.is_empty()
            && row.managed_channel_id == Some(chid)
            && !existing_by_aid.contains_key(&group_aid)
            && buckets.contains_key(&group_aid)
        {
            existing_by_aid.insert(group_aid.clone(), chid);
        } else if !aid.is_empty() && !existing_by_aid.contains_key(&aid) {
            existing_by_aid.insert(aid, chid);
        } else {
            orphan_or_dup_ids.push(chid);
        }
    }

    let mut primary_channel_id: Option<i64> = None;
    for (bucket_aid, payload) in &buckets {
        let mapping = build_managed_channel_model_mapping_with_aliases(&payload.bindings);
        let models_json = serde_json::to_string(&payload.mids).unwrap_or_else(|_| "[]".to_string());
        let mapping_json = serde_json::to_string(&mapping).unwrap_or_else(|_| "{}".to_string());
        let (user_groups_json, exclude_groups_json) = payload.scope.channel_group_jsons();
        let bucket_name = payload.scope.format_channel_name(&row.name, &level_names);

        let bucket_ch_id: i64 = if let Some(chid) = existing_by_aid.remove(bucket_aid) {
            let res = sqlx::query(
                r#"UPDATE channels SET
                       name = $1, provider_type = 'openai', base_url = $2, models = $3,
                       model_mapping = $4, user_groups = $5, exclude_user_groups = $6,
                       preset_id = $7, status = $8, rate = 1.0, group_aid = $9,
                       updated_at = CURRENT_TIMESTAMP
                   WHERE id = $10
                     AND (name, base_url, COALESCE(models, '[]'), COALESCE(model_mapping, '{}'),
                          COALESCE(user_groups, '[]'), COALESCE(exclude_user_groups, '[]'),
                          preset_id, status, COALESCE(group_aid, ''))
                         IS DISTINCT FROM ($1, $2, $3, $4, $5, $6, $7, $8, $9)"#,
            )
            .bind(&bucket_name)
            .bind(&origin)
            .bind(&models_json)
            .bind(&mapping_json)
            .bind(&user_groups_json)
            .bind(&exclude_groups_json)
            .bind(config_id)
            .bind(effective_status)
            .bind(bucket_aid)
            .bind(chid)
            .execute(&state.db.pool)
            .await?;
            routing_changed |= res.rows_affected() > 0;
            chid
        } else {
            routing_changed = true;
            sqlx::query(&state.db.format_query(
                r#"INSERT INTO channels
                       (name, provider_type, base_url, api_key, models, model_mapping,
                        user_groups, exclude_user_groups, group_aid, preset_id, sort_order,
                        priority, weight, status, quota_limit, quota_used, daily_quota_limit,
                        weekly_quota_limit, monthly_quota_limit, config, rate)
                   VALUES (?, 'openai', ?, '', ?, ?, ?, ?, ?, ?, 0, 0, 1, ?, -1.0, 0, -1.0, -1.0, -1.0, '{}', 1.0)
                   RETURNING id"#,
            ))
            .bind(&bucket_name)
            .bind(&origin)
            .bind(&models_json)
            .bind(&mapping_json)
            .bind(&user_groups_json)
            .bind(&exclude_groups_json)
            .bind(bucket_aid)
            .bind(config_id)
            .bind(effective_status)
            .fetch_one(&state.db.pool)
            .await?
            .get("id")
        };

        if bucket_aid == &group_aid || primary_channel_id.is_none() {
            primary_channel_id = Some(bucket_ch_id);
        }
    }

    // 4. 自动回收已无模型归属的空权限分桶：无在途异步任务直接删除防列表膨胀；有在途任务则先清空模型并停用，待任务结束后下次同步自动清理
    for stale_id in existing_by_aid
        .into_values()
        .chain(orphan_or_dup_ids.into_iter())
    {
        let running = count_running_async_tasks_for_channel(&state.db, stale_id)
            .await
            .unwrap_or(0);
        if running > 0 {
            let res = sqlx::query(
                "UPDATE channels SET status = 0, models = '[]', model_mapping = '{}', \
                        updated_at = CURRENT_TIMESTAMP \
                 WHERE id = $1 \
                   AND (status <> 0 OR COALESCE(models, '[]') <> '[]' OR COALESCE(model_mapping, '{}') <> '{}')",
            )
            .bind(stale_id)
            .execute(&state.db.pool)
            .await?;
            routing_changed |= res.rows_affected() > 0;
        } else {
            let res = sqlx::query("DELETE FROM channels WHERE id = $1")
                .bind(stale_id)
                .execute(&state.db.pool)
                .await?;
            if res.rows_affected() > 0 {
                crate::relay::channel_quota::clear_channel_quota_buffer(stale_id);
                routing_changed = true;
            }
        }
    }

    let paused_flag = i64::from(paused_balance);
    if row.managed_channel_config_id != Some(config_id)
        || row.managed_channel_id != primary_channel_id
        || row.paused_by_balance != paused_flag
    {
        sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_sources SET \
                managed_channel_config_id = ?, managed_channel_id = ?, paused_by_balance = ?, \
                updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        ))
        .bind(config_id)
        .bind(primary_channel_id)
        .bind(paused_flag)
        .bind(row.id)
        .execute(&state.db.pool)
        .await?;
    }

    if routing_changed {
        clear_managed_channel_meltdown(state, &group_aid, Some(config_id));
        let all_urls = crate::relay::domain_pool::combine_base_urls(&origin, &backup_urls);
        crate::relay::domain_pool::clear_health(&all_urls);
        crate::relay::router::invalidate_channel_cache();
        crate::relay::router::invalidate_channel_configs_cache();
    }
    Ok((Some(config_id), primary_channel_id))
}

/// 计算单个本站模型在 TKEAPI 上游源绑定下的期望 `models.model_id_alias`：
/// - 仅当所有绑定指向同一唯一上游 `remote_model_id` 时触发自动同步（多源不同上游 ID 时保留原别名，由各源托管渠道 `model_mapping` 独立分流）；
/// - `local_model_id != remote_model_id`：当前别名为空或等于旧上游 ID（`prev_remote_model_id`）时自动写入 `remote_model_id`；
///   若管理员已为其他手动渠道填写异名别名则不覆盖（TKEAPI 托管渠道仍由更高优先级的 `channels.model_mapping` 保证按 `remote_model_id` 转发）；
/// - `local_model_id == remote_model_id`：当前别名等于 `remote_model_id` 或旧上游 ID 时自动清空，避免无意义自映射。
/// 返回 `Some(next_alias)` 表示需要写库更新，`None` 表示保持原值。
pub(crate) fn resolve_synced_model_alias(
    local_model_id: &str,
    current_alias: &str,
    distinct_remote_model_ids: &[&str],
    prev_remote_model_id: Option<&str>,
) -> Option<String> {
    if distinct_remote_model_ids.len() != 1 {
        return None;
    }
    let remote = distinct_remote_model_ids[0].trim();
    let local = local_model_id.trim();
    let cur = current_alias.trim();
    if local.is_empty() || remote.is_empty() {
        return None;
    }
    let prev_matches = prev_remote_model_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some_and(|prev| cur == prev);

    if local != remote {
        if cur != remote && (cur.is_empty() || prev_matches) {
            return Some(remote.to_string());
        }
        None
    } else if !cur.is_empty() && (cur == remote || prev_matches) {
        Some(String::new())
    } else {
        None
    }
}

/// 将 TKEAPI 源绑定关系同步回本站 `models.model_id_alias`（单一事实来源），
/// 使管理员在「模型管理」修改或查看模型时直观看到上游原始模型 ID，并在复用其他渠道时自动沿用该别名。
pub(crate) async fn sync_model_alias_for_local_model(
    db: &crate::db::Database,
    local_model_id: i64,
    prev_remote_model_id: Option<&str>,
) -> AppResult<bool> {
    let model_row: Option<(String, String)> = sqlx::query_as(&db.format_query(
        "SELECT COALESCE(model_id, ''), COALESCE(model_id_alias, '') FROM models WHERE id = ?",
    ))
    .bind(local_model_id)
    .fetch_optional(&db.pool)
    .await?;
    let Some((local_key, current_alias)) = model_row else {
        return Ok(false);
    };

    let remote_ids: Vec<String> = sqlx::query_scalar(&db.format_query(
        "SELECT DISTINCT TRIM(remote_model_id) FROM tkeapi_model_source_bindings \
         WHERE local_model_id = ? AND TRIM(COALESCE(remote_model_id, '')) <> ''",
    ))
    .bind(local_model_id)
    .fetch_all(&db.pool)
    .await?;
    let refs: Vec<&str> = remote_ids.iter().map(String::as_str).collect();
    let Some(next_alias) =
        resolve_synced_model_alias(&local_key, &current_alias, &refs, prev_remote_model_id)
    else {
        return Ok(false);
    };

    sqlx::query(&db.format_query(
        "UPDATE models SET model_id_alias = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(&next_alias)
    .bind(local_model_id)
    .execute(&db.pool)
    .await?;
    Ok(true)
}

/// 为单个 TKEAPI 托管渠道构建有序 `model_mapping`（全程以本站模型唯一 `local_mid` 为键）：
/// - 本站对外 `model_id` 与上游 `remote_model_id` 一致、无同源同名冲突且模型 `model_id_alias` 不冲突时不写入冗余条目；
/// - 只要改名（`local_model_key != remote_model_id`）、同源内多模型复用同一对外 `model_id`，
///   或该模型带了异名 `model_id_alias`（防止 `router::resolve_model` 回落使用其他渠道的别名发错模型名），
///   一律按唯一 `local_mid -> remote_model_id` 精确映射，彻底避免泄漏到 `/v1/models` 及错发别名。
pub(crate) fn build_managed_channel_model_mapping_with_aliases(
    entries: &[(String, String, String, String)],
) -> BTreeMap<String, String> {
    let mut remotes_by_lkey: HashMap<&str, HashSet<&str>> = HashMap::new();
    for (_, local_model_key, remote_model_id, _) in entries {
        let lkey = local_model_key.trim();
        let rkey = remote_model_id.trim();
        if !lkey.is_empty() && !rkey.is_empty() {
            remotes_by_lkey.entry(lkey).or_default().insert(rkey);
        }
    }

    let mut mapping: BTreeMap<String, String> = BTreeMap::new();
    for (local_mid, local_model_key, remote_model_id, local_model_alias) in entries {
        let mid = local_mid.trim();
        let lkey = local_model_key.trim();
        let rkey = remote_model_id.trim();
        let alias = local_model_alias.trim();
        if mid.is_empty() || lkey.is_empty() || rkey.is_empty() {
            continue;
        }
        let multi_remote = remotes_by_lkey
            .get(lkey)
            .is_some_and(|set| set.len() > 1);
        let alias_conflicts = !alias.is_empty() && alias != rkey;
        if lkey != rkey || multi_remote || alias_conflicts {
            mapping.insert(mid.to_string(), rkey.to_string());
        }
    }
    mapping
}

#[cfg(test)]
pub(crate) fn build_managed_channel_model_mapping(
    entries: &[(String, String, String)],
) -> BTreeMap<String, String> {
    let with_empty_alias: Vec<(String, String, String, String)> = entries
        .iter()
        .map(|(m, l, r)| (m.clone(), l.clone(), r.clone(), String::new()))
        .collect();
    build_managed_channel_model_mapping_with_aliases(&with_empty_alias)
}

/// 当管理员在「模型管理」中修改模型的对外 `model_id`、价格/计费规则、启停或上下架状态时：
/// 1. 同步对齐 `local_mid` 与 `model_id_alias`；
/// 2. 实时重算 `cost_inverted` 并联动 `auto_pause` 止损 / 提价解锁（禁用或下架同步置绑定 `is_active = 0`；
///    仅当管理员显式操作启用 `explicit_active == Some(1)` 时才恢复先前手动软下架的绑定，编辑名称/排序等无关字段绝不误复活）；
/// 3. 刷新受影响的 TKEAPI 托管渠道与路由缓存。
pub async fn on_local_model_changed(
    state: &AppState,
    local_model_id: i64,
    explicit_active: Option<i64>,
) {
    let source_ids: Vec<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT DISTINCT source_id FROM tkeapi_model_source_bindings WHERE local_model_id = ?",
    ))
    .bind(local_model_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    if source_ids.is_empty() {
        return;
    }
    // 若本地模型的 mid 曾被补全/变更，同步对齐绑定表冗余列 local_mid，确保全链路 mid 唯一一致
    let _ = sqlx::query(&state.db.format_query(
        "UPDATE tkeapi_model_source_bindings b \
         SET local_mid = m.mid, updated_at = CURRENT_TIMESTAMP \
         FROM models m \
         WHERE b.local_model_id = m.id AND b.local_model_id = ? \
           AND TRIM(COALESCE(m.mid, '')) <> '' AND b.local_mid <> m.mid",
    ))
    .bind(local_model_id)
    .execute(&state.db.pool)
    .await;
    if let Err(e) = sync_model_alias_for_local_model(&state.db, local_model_id, None).await {
        tracing::warn!(
            "[TkeapiModelSource] 模型变更联动同步 model_id_alias 失败(model_id={}): {}",
            local_model_id,
            e
        );
    }
    super::pricing_guard::reconcile_local_model_cost_guard(state, local_model_id, explicit_active, None)
        .await;
    for sid in source_ids {
        if let Err(e) = sync_managed_channel_for_source(state, sid).await {
            tracing::warn!(
                "[TkeapiModelSource] 模型变更联动刷新托管渠道失败(source_id={}, model_id={}): {}",
                sid,
                local_model_id,
                e
            );
        }
    }
}

/// 判断某渠道的 `models` JSON 数组是否覆盖指定本站模型（支持通配符 `"*"`、唯一 `mid` 或 `model_id`）。
pub fn channel_models_cover(models_json: &str, local_mid: &str, local_model_key: &str) -> bool {
    let Ok(list) = serde_json::from_str::<Vec<String>>(models_json) else {
        return false;
    };
    let mid = local_mid.trim();
    let key = local_model_key.trim();
    list.iter().any(|entry| {
        let e = entry.trim();
        e == "*" || (!mid.is_empty() && e == mid) || (!key.is_empty() && e == key)
    })
}

/// 判断其他渠道是否真实覆盖该绑定对应的本站模型：
/// - 源自本模型源创建的带前缀专属模型（`local_mid` 以 `{source_code}-` 开头，如 `X9-303114`）
///   仅认渠道中显式绑定的唯一 `local_mid`，避免改名与其他模型同 `model_id` 或站内通配渠道 `"*"` 误判导致无法软下架/删除；
/// - 复用的站内既有/模型库模型保留对历史 `model_id` / `"*"` 渠道的保护。
pub(crate) fn channel_models_cover_binding(
    models_json: &str,
    source_code: &str,
    local_mid: &str,
    local_model_key: &str,
) -> bool {
    let mid = local_mid.trim();
    let code = source_code.trim().to_ascii_uppercase();
    let is_source_scoped_mid = !code.is_empty()
        && mid
            .get(..code.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(&code))
        && mid.as_bytes().get(code.len()) == Some(&b'-');
    if is_source_scoped_mid {
        let Ok(list) = serde_json::from_str::<Vec<String>>(models_json) else {
            return false;
        };
        return list.iter().any(|entry| entry.trim() == mid);
    }
    channel_models_cover(models_json, local_mid, local_model_key)
}

/// 预检删除上游模型源的影响范围：孤儿模型名单、多源兜底数、在途异步任务数与手动渠道引用数。
pub async fn inspect_delete_impact(
    state: &AppState,
    row: &TkeapiModelSourceRow,
) -> AppResult<DeleteSourcePreview> {
    let resolved_channel_ids =
        load_managed_channel_ids_for_source(&state.db, row.id, row.managed_channel_id).await?;

    let yid = managed_config_yid(row.id);
    let resolved_config_id: Option<i64> = match row.managed_channel_config_id {
        Some(id) => Some(id),
        None => sqlx::query_scalar(&state.db.format_query(
            "SELECT id FROM channel_configs WHERE yid = ? LIMIT 1",
        ))
        .bind(&yid)
        .fetch_optional(&state.db.pool)
        .await?,
    };

    let total_bindings: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*)::bigint \
         FROM tkeapi_model_source_bindings b \
         INNER JOIN models m ON m.id = b.local_model_id \
         WHERE b.source_id = ?",
    ))
    .bind(row.id)
    .fetch_one(&state.db.pool)
    .await?;

    let bound_models: Vec<(i64, String, String, String, i64, String)> = sqlx::query_as(
        &state.db.format_query(
            r#"SELECT DISTINCT b.local_model_id,
                      COALESCE(NULLIF(TRIM(m.mid), ''), b.local_mid) AS local_mid,
                      COALESCE(m.model_id, '') AS local_model_key,
                      COALESCE(m.name, '') AS local_name,
                      COALESCE(m.is_listed, 0) AS is_listed,
                      COALESCE(m.library_mid, '') AS library_mid
               FROM tkeapi_model_source_bindings b
               INNER JOIN models m ON m.id = b.local_model_id
               WHERE b.source_id = ?
               ORDER BY b.local_model_id ASC"#,
        ),
    )
    .bind(row.id)
    .fetch_all(&state.db.pool)
    .await?;

    let other_active_channels: Vec<(String,)> = if bound_models.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT COALESCE(models, '[]') FROM channels WHERE status = 1 AND NOT (id = ANY($1))",
        )
        .bind(&resolved_channel_ids)
        .fetch_all(&state.db.pool)
        .await?
    };
    let other_source_bound_ids: HashSet<i64> = if bound_models.is_empty() {
        HashSet::new()
    } else {
        sqlx::query_scalar::<_, i64>(&state.db.format_query(
            "SELECT DISTINCT local_model_id FROM tkeapi_model_source_bindings WHERE source_id != ?",
        ))
        .bind(row.id)
        .fetch_all(&state.db.pool)
        .await?
        .into_iter()
        .collect()
    };

    let mut shared_models_count = 0_i64;
    let mut orphan_models: Vec<DeletePreviewOrphanModel> = Vec::new();
    for (local_model_id, local_mid, model_id, name, is_listed, library_mid) in bound_models {
        let covered_elsewhere = other_source_bound_ids.contains(&local_model_id)
            || other_active_channels.iter().any(|(mjson,)| {
                channel_models_cover_binding(mjson, &row.source_code, &local_mid, &model_id)
            });
        if covered_elsewhere {
            shared_models_count += 1;
        } else {
            orphan_models.push(DeletePreviewOrphanModel {
                local_model_id,
                local_mid,
                model_id,
                name,
                is_listed,
                from_library: !library_mid.trim().is_empty(),
            });
        }
    }

    // 合并托管渠道/配置与孤儿模型维度单次索引扫描统计在途异步任务（命中 idx_logs_inflight_user_action 部分索引，避免 N+1 全表扫 logs）
    let orphan_mids: Vec<String> = orphan_models
        .iter()
        .map(|o| o.local_mid.trim())
        .filter(|m| !m.is_empty())
        .map(str::to_string)
        .collect();
    let running_async_tasks: i64 = if !resolved_channel_ids.is_empty()
        || resolved_config_id.is_some()
        || !orphan_mids.is_empty()
    {
        sqlx::query_scalar(
            r#"SELECT COUNT(*)::bigint FROM logs
               WHERE is_completed = 0
                 AND status_code IN (0, 200)
                 AND COALESCE(task_id, '') <> ''
                 AND (
                     (cardinality($1::bigint[]) > 0 AND channel_id = ANY($1::bigint[]))
                     OR ($2::bigint IS NOT NULL AND channel_config_id = $2::bigint)
                     OR (cardinality($3::text[]) > 0 AND model_mid = ANY($3::text[]))
                 )"#,
        )
        .bind(&resolved_channel_ids)
        .bind(resolved_config_id)
        .bind(&orphan_mids)
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(0)
    } else {
        0
    };

    let external_config_refs: i64 = if let Some(cfg_id) = resolved_config_id {
        let direct_refs: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM channels WHERE preset_id = $1 AND NOT (id = ANY($2))",
        )
        .bind(cfg_id)
        .bind(&resolved_channel_ids)
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(0);
        // 同时检查手动高可用渠道组（config.sub_channels）对该受管上游预设的引用，防删毁 HA 子渠道
        let ha_configs: Vec<(String,)> = sqlx::query_as(
            "SELECT COALESCE(config, '{}') FROM channels WHERE provider_type = 'high_availability_group' AND NOT (id = ANY($1))",
        )
        .bind(&resolved_channel_ids)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();
        let ha_refs = ha_configs
            .iter()
            .filter(|(raw,)| {
                serde_json::from_str::<serde_json::Value>(raw)
                    .ok()
                    .and_then(|v| v.get("sub_channels").and_then(|a| a.as_array()).cloned())
                    .is_some_and(|arr| {
                        arr.iter().any(|item| {
                            item.as_i64() == Some(cfg_id)
                                || item
                                    .get("channel_config_id")
                                    .and_then(|v| v.as_i64())
                                    == Some(cfg_id)
                                || item.get("config_id").and_then(|v| v.as_i64()) == Some(cfg_id)
                                || item.get("id").and_then(|v| v.as_i64()) == Some(cfg_id)
                        })
                    })
            })
            .count() as i64;
        direct_refs + ha_refs
    } else {
        0
    };

    let shared_with_sibling = if !row.llm_token_kid.trim().is_empty() {
        if let Ok(origin) = normalize_tkeapi_origin(&row.base_url) {
            let target_key = crate::relay::domain_pool::canonical_base_url_key(&origin);
            let siblings: Vec<String> = sqlx::query_scalar(&state.db.format_query(
                "SELECT base_url FROM tkeapi_model_sources WHERE id <> ? AND llm_token_kid = ?",
            ))
            .bind(row.id)
            .bind(row.llm_token_kid.trim())
            .fetch_all(&state.db.pool)
            .await
            .unwrap_or_default();
            siblings.into_iter().any(|u| {
                normalize_tkeapi_origin(&u)
                    .map(|n| crate::relay::domain_pool::canonical_base_url_key(&n) == target_key)
                    .unwrap_or(false)
            })
        } else {
            false
        }
    } else {
        false
    };

    Ok(DeleteSourcePreview {
        source_id: row.id,
        source_name: row.name.clone(),
        total_bindings,
        shared_models_count,
        orphan_models,
        running_async_tasks,
        external_config_refs,
        has_remote_llm_token: (!row.llm_token_kid.trim().is_empty() || row.llm_token_id.is_some())
            && !row.account_api_key.trim().is_empty()
            && !shared_with_sibling,
        llm_token_id: row.llm_token_id,
        llm_token_kid: row.llm_token_kid.clone(),
        llm_token_name: row.llm_token_name.clone(),
        llm_key_masked: row.llm_key_masked.clone(),
        mirror_enabled: row.mirror_enabled == 1,
        resolved_channel_ids,
        resolved_config_id,
    })
}

/// 删除模型源时安全清理绑定与托管渠道：
/// - 若存在在途异步任务且未勾选强制删除，直接拦截保护在途任务轮询与结算；
/// - 源自模型源的孤儿模型默认直接从站点模型列表删除（不进模型仓库），仓库预置来源孤儿退回仓库，有多源兜底的模型保持零中断售卖；
/// - 若有手动渠道引用了该受管 `channel_configs`，自动保留配置避免误伤；
/// - 立即失效中继路由缓存与渠道配额缓冲，并按管理员选择决定是否吊销上游调用密钥。
pub async fn cleanup_source_managed_resources(
    state: &Arc<AppState>,
    row: &TkeapiModelSourceRow,
    opts: &DeleteSourceOptions,
) -> AppResult<DeleteSourceSummary> {
    let impact = inspect_delete_impact(state, row).await?;

    if impact.running_async_tasks > 0 && !opts.force_with_running_tasks {
        return Err(AppError::BadRequest(format!(
            "当前有 {} 个异步任务正在执行中，请先停用该模型源停止接新单并等待任务完成，或在解绑弹窗中勾选强制删除",
            impact.running_async_tasks
        )));
    }

    let deleted_bindings = sqlx::query(
        &state
            .db
            .format_query("DELETE FROM tkeapi_model_source_bindings WHERE source_id = ?"),
    )
    .bind(row.id)
    .execute(&state.db.pool)
    .await?
    .rows_affected() as i64;

    if !impact.resolved_channel_ids.is_empty() {
        let _ = sqlx::query("DELETE FROM channels WHERE id = ANY($1)")
            .bind(&impact.resolved_channel_ids)
            .execute(&state.db.pool)
            .await;
        for &chid in &impact.resolved_channel_ids {
            crate::relay::channel_quota::clear_channel_quota_buffer(chid);
        }
    }

    let preserved_channel_config = if let Some(cid) = impact.resolved_config_id {
        if impact.external_config_refs == 0 {
            let _ = sqlx::query(&state.db.format_query("DELETE FROM channel_configs WHERE id = ?"))
                .bind(cid)
                .execute(&state.db.pool)
                .await;
            crate::relay::channel_quota::clear_config_quota_buffer(cid);
            false
        } else {
            true
        }
    } else {
        false
    };

    let source_code_upper = row.source_code.trim().to_ascii_uppercase();
    let source_pid_like = (!source_code_upper.is_empty()).then(|| format!("{source_code_upper}-%"));
    let mut deleted_orphan_models = 0_i64;
    let mut unlisted_orphan_models = 0_i64;
    if opts.orphan_model_action != "keep" {
        for orphan in &impact.orphan_models {
            if !orphan.from_library {
                let affected =
                    sqlx::query(&state.db.format_query("DELETE FROM models WHERE id = ?"))
                        .bind(orphan.local_model_id)
                        .execute(&state.db.pool)
                        .await?
                        .rows_affected();
                if affected > 0 {
                    deleted_orphan_models += 1;
                }
            } else if orphan.is_listed == 1 {
                let affected = if let Some(ref pid_like) = source_pid_like {
                    if impact.running_async_tasks > 0 {
                        // 强制解绑且有在途任务时，保留原计费规则引用保障回调结算不丢规则
                        sqlx::query(&state.db.format_query(
                            "UPDATE models SET is_listed = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                        ))
                        .bind(orphan.local_model_id)
                        .execute(&state.db.pool)
                        .await?
                        .rows_affected()
                    } else {
                        sqlx::query(&state.db.format_query(
                            "UPDATE models SET is_listed = 0, \
                                    billing_rule_id = CASE \
                                        WHEN billing_rule_id IN (SELECT id FROM billing_rules WHERE is_system = 0 AND pid LIKE ?) \
                                        THEN NULL ELSE billing_rule_id END, \
                                    updated_at = CURRENT_TIMESTAMP \
                             WHERE id = ?",
                        ))
                        .bind(pid_like)
                        .bind(orphan.local_model_id)
                        .execute(&state.db.pool)
                        .await?
                        .rows_affected()
                    }
                } else {
                    sqlx::query(&state.db.format_query(
                        "UPDATE models SET is_listed = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                    ))
                    .bind(orphan.local_model_id)
                    .execute(&state.db.pool)
                    .await?
                    .rows_affected()
                };
                if affected > 0 {
                    unlisted_orphan_models += 1;
                }
            }
        }
    }

    // 仅清理本源自动创建的 `{source_code}-%` 且已无任何模型引用、且无在途异步任务的计费规则
    let deleted_billing_rules = cleanup_unused_source_billing_rules(
        &state.db,
        &row.source_code,
        impact.running_async_tasks > 0,
    )
    .await?;

    // 在发起耗时的远端吊销 HTTP 请求前立即删除源记录，彻底消灭后台巡检在网络窗口内重新复活僵尸渠道的竞态
    let source_deleted = sqlx::query(&state.db.format_query(
        "DELETE FROM tkeapi_model_sources WHERE id = ?",
    ))
    .bind(row.id)
    .execute(&state.db.pool)
    .await?
    .rows_affected();
    if source_deleted == 0 {
        return Err(AppError::NotFound("模型源不存在".to_string()));
    }

    let group_aid = managed_channel_group_aid(row.id);
    clear_managed_channel_meltdown(state, &group_aid, impact.resolved_config_id);
    crate::relay::router::invalidate_channel_cache();
    crate::relay::router::invalidate_channel_configs_cache();
    crate::api::plugins::notify_marketplace_data_changed(state).await;

    let mut remote_token_revoked = false;
    let mut remote_token_revoke_warning = String::new();
    if opts.revoke_remote_llm_token && impact.has_remote_llm_token {
        if let Ok(origin) = normalize_tkeapi_origin(&row.base_url) {
            if !row.account_api_key.trim().is_empty() {
                let backups =
                    normalize_tkeapi_backup_origins(&origin, &row.parsed_backup_base_urls())
                        .unwrap_or_default();
                if let Ok(origins) = validate_tkeapi_origins(None, &origin, &backups).await {
                    let mut token_ident = (!row.llm_token_kid.trim().is_empty())
                        .then(|| row.llm_token_kid.trim().to_string());
                    if token_ident.is_none() && !row.llm_api_key.trim().is_empty() {
                        if let Ok(vres) = verify_remote_llm_api_key(
                            &origins,
                            &row.account_api_key,
                            &row.llm_api_key,
                        )
                        .await
                        {
                            token_ident = vres
                                .token
                                .and_then(|t| t.kid)
                                .map(|k| k.trim().to_string())
                                .filter(|k| !k.is_empty());
                        }
                    }
                    if token_ident.is_none() {
                        token_ident = row
                            .llm_token_id
                            .filter(|&id| id > 0)
                            .map(|id| id.to_string());
                    }
                    if let Some(ident) = token_ident {
                        match send_source_request_failover(&origins, true, |o| {
                            let url = format!("{o}/api/open/v1/tokens/{ident}");
                            source_http_client()
                                .delete(&url)
                                .header(
                                    reqwest::header::AUTHORIZATION,
                                    format!("Bearer {}", row.account_api_key),
                                )
                                .header("X-Account-Api-Key", &row.account_api_key)
                                .timeout(std::time::Duration::from_secs(10))
                        })
                        .await
                        {
                            Ok((_, resp)) if resp.status().is_success() => {
                                remote_token_revoked = true;
                            }
                            Ok((_, resp)) => {
                                let status = resp.status();
                                let body = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES)
                                    .await
                                    .unwrap_or_default();
                                remote_token_revoke_warning = format!(
                                    "上游吊销调用密钥未成功（{}），本地已解绑，请按需前往上游控制台手动停用",
                                    extract_remote_error_message(status, &body)
                                );
                            }
                            Err(e) => {
                                remote_token_revoke_warning = format!(
                                    "请求上游吊销调用密钥失败（{e}），本地已解绑，请按需手动停用"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(DeleteSourceSummary {
        deleted_bindings,
        deleted_orphan_models,
        unlisted_orphan_models,
        deleted_billing_rules,
        shared_models_kept: impact.shared_models_count,
        preserved_channel_config,
        remote_token_revoked,
        remote_token_revoke_warning,
    })
}
