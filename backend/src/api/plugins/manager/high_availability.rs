/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 高可用渠道（high_availability_channel）插件管理端 API：规则配置、运行时熔断清理与使用日志。

use crate::{
    auth,
    error::{AppError, AppResult},
    relay::ha_rule::{sanitize_bundle, HaRule, HaRulesBundle, MAX_RULES},
    time_system::DbTs,
    AppState,
};
use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

use super::upsert_config;

pub(crate) async fn get_ha_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<HaRulesBundle>> {
    if name != "high_availability_channel" {
        return Err(AppError::BadRequest("仅高可用插件支持此接口".into()));
    }
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(
        &ctx,
        "plugins|plugin:high_availability_channel|channels.groups",
    ) {
        return Err(AppError::Forbidden(
            "当前管理员等级无权查看该插件配置".to_string(),
        ));
    }

    let bundle = crate::relay::relay_settings::get_cached_ha_rules(&state.db).await;
    Ok(Json((*bundle).clone()))
}

pub(crate) async fn save_ha_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<HaRulesBundle>,
) -> AppResult<Json<serde_json::Value>> {
    if name != "high_availability_channel" {
        return Err(AppError::BadRequest("仅高可用插件支持此接口".into()));
    }
    super::require_plugin_admin_edit(&state, &claims, &name).await?;

    let bundle = sanitize_bundle(payload).map_err(AppError::BadRequest)?;
    let json = serde_json::to_string(&bundle)
        .map_err(|e| AppError::Internal(format!("序列化高可用规则失败: {e}")))?;
    upsert_config(&state, &name, "ha_rules", &json).await?;
    // 同步更新旧 ha_max_retries 扁平配置，确保任何场景回落时次数与主规则完全一致
    let primary_retries = bundle.resolve_arc(None).retries.to_string();
    upsert_config(&state, &name, "ha_max_retries", &primary_retries).await?;
    crate::relay::ha::retire_all_failed_channels(&state.failed_channels);
    state.sub_rpm_windows.clear();
    crate::relay::relay_settings::invalidate_ha();
    crate::relay::relay_settings::put_cached_ha_rules(Arc::new(bundle));
    crate::relay::router::invalidate_channel_cache();
    crate::relay::router::invalidate_channel_configs_cache();

    Ok(Json(json!({ "message": "高可用配置已保存并重载" })))
}

pub(crate) async fn clear_ha_runtime(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    if name != "high_availability_channel" {
        return Err(AppError::BadRequest("仅高可用插件支持此接口".into()));
    }
    super::require_plugin_admin_edit(&state, &claims, &name).await?;

    crate::relay::ha::retire_all_failed_channels(&state.failed_channels);
    state.sub_rpm_windows.clear();
    crate::relay::relay_settings::invalidate_ha();
    crate::relay::router::invalidate_channel_cache();
    crate::relay::router::invalidate_channel_configs_cache();
    tracing::info!("[HA] 管理员清空运行时缓存 user={}", claims.sub);
    Ok(Json(json!({ "message": "ok" })))
}

const MAX_HA_LOG_PAGE_OFFSET: i64 = 20_000;

#[derive(Debug, Deserialize)]
pub(crate) struct HaLogQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub sort_by: Option<String>,    // attempt_count | created_at
    pub sort_order: Option<String>, // asc | desc
    pub date_from: Option<String>,  // YYYY-MM-DD
    pub date_to: Option<String>,    // YYYY-MM-DD
    pub action_type: Option<String>,
    pub final_ok: Option<i64>,
    pub retry_mode: Option<String>, // retried | single
    pub group_aid: Option<String>,
    pub status_code: Option<i64>,
    pub attempt_keyword: Option<String>,
    pub include_groups: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct HaLogRow {
    log_id: i64,
    group_aid: Option<String>,
    action_type: Option<String>,
    attempt_count: i64,
    final_ok: i64,
    final_status_code: i64,
    attempts: sqlx::types::Json<serde_json::Value>,
    created_at: DbTs,
    biz_log_id: Option<String>,
    model: Option<String>,
    status_code: Option<i64>,
    error_message: Option<String>,
    user_uid: Option<String>,
    user_nickname: Option<String>,
    channel_name: Option<String>,
}

#[derive(Debug)]
enum HaBind {
    Text(String),
    I64(i64),
    TextVec(Vec<String>),
}

macro_rules! bind_ha_params {
    ($q:expr, $binds:expr) => {{
        let mut q = $q;
        for b in $binds {
            q = match b {
                HaBind::Text(s) => q.bind(s),
                HaBind::I64(n) => q.bind(*n),
                HaBind::TextVec(vs) => q.bind(vs.as_slice()),
            };
        }
        q
    }};
}

fn push_ha_action_filter(conds: &mut Vec<&'static str>, binds: &mut Vec<HaBind>, action_type: &str) {
    let trimmed = action_type.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "" | "all" | "全部" => {}
        "vision" | "视觉" => conds.push("h.action_type = ANY(ARRAY['图片','视频','媒体工具'])"),
        "image" | "图片" => conds.push("h.action_type = '图片'"),
        "video" | "视频" => conds.push("h.action_type = '视频'"),
        "media_tool" | "media_tools" | "媒体工具" => conds.push("h.action_type = '媒体工具'"),
        "chat" | "聊天" => conds.push("h.action_type = '聊天'"),
        "3d" => conds.push("h.action_type = '3D'"),
        "audio" | "音频" => conds.push("h.action_type = '音频'"),
        "embedding" | "embeddings" | "向量" => conds.push("h.action_type = '向量'"),
        "rerank" | "排序" => conds.push("h.action_type = '排序'"),
        "other" | "其它" => conds.push("h.action_type = '其它'"),
        _ => {
            conds.push("h.action_type = ?");
            binds.push(HaBind::Text(trimmed.to_string()));
        }
    }
}

/// 高可用插件使用日志（统一延迟关联 + 关键词分流）
pub(crate) async fn get_ha_logs(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(query): Query<HaLogQuery>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    if name != "high_availability_channel" {
        return Err(AppError::BadRequest("仅高可用插件支持此接口".into()));
    }
    super::require_plugin_admin_view(&state, &claims, &name).await?;

    let groups_opt = if query.include_groups == Some(1) {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, name FROM channels WHERE provider_type = 'high_availability_group' ORDER BY id DESC",
        )
        .fetch_all(&state.db.pool)
        .await?;
        Some(
            rows.into_iter()
                .map(|(id, gname)| json!({ "group_aid": format!("ha_group_{id}"), "name": gname }))
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };

    let build_resp =
        |logs: Vec<HaLogRow>, total: i64, page: i64, page_size: i64| -> Json<serde_json::Value> {
            let mut payload = json!({
                "logs": logs,
                "total": total,
                "page": page,
                "page_size": page_size,
            });
            if let Some(ref groups) = groups_opt {
                payload["groups"] = json!(groups);
            }
            Json(payload)
        };

    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let keyword = query.keyword.as_deref().unwrap_or("").trim();

    // 排序字段白名单（attempt_count 高重复值补 h.log_id DESC 防止翻页行漂移；默认 created_at 保持直走时间索引）
    let order_dir = match query.sort_order.as_deref() {
        Some("asc") => "ASC",
        _ => "DESC",
    };
    let order_clause = match query.sort_by.as_deref() {
        Some("attempt_count") => format!("h.attempt_count {order_dir}, h.log_id DESC"),
        _ => format!("h.created_at {order_dir}"),
    };

    // 构造 WHERE 条件与参数绑定
    let mut conds: Vec<&'static str> = Vec::new();
    let mut binds: Vec<HaBind> = Vec::new();
    let mut needs_logs_join = false;

    if let Some(ref at) = query.action_type {
        push_ha_action_filter(&mut conds, &mut binds, at);
    }
    if let Some(ok) = query.final_ok.filter(|&v| v == 0 || v == 1) {
        conds.push("h.final_ok = ?");
        binds.push(HaBind::I64(ok));
    }
    match query.retry_mode.as_deref().map(str::trim) {
        Some("retried") => conds.push("h.attempt_count >= 2"),
        Some("single") => conds.push("h.attempt_count <= 1"),
        _ => {}
    }
    if let Some(gaid) = query.group_aid.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        conds.push("h.group_aid = ?");
        binds.push(HaBind::Text(gaid.to_string()));
    }
    if let Some(sc) = query.status_code.filter(|&c| (100..=599).contains(&c)) {
        conds.push("h.final_status_code = ?");
        binds.push(HaBind::I64(sc));
    }
    let escape_like = |s: &str| {
        format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
    };
    if let Some(ak) = query.attempt_keyword.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        conds.push("h.attempts::text ILIKE ?");
        binds.push(HaBind::Text(escape_like(ak)));
    }

    if !keyword.is_empty() {
        if keyword.starts_with("log_") || keyword.starts_with("tsk_") {
            needs_logs_join = true;
            conds.push("l.log_id = ?");
            binds.push(HaBind::Text(keyword.to_string()));
        } else if keyword.starts_with("ha_group_") {
            conds.push("h.group_aid = ?");
            binds.push(HaBind::Text(keyword.to_string()));
        } else if let Some(code) = (keyword.len() == 3)
            .then(|| keyword.parse::<i64>().ok())
            .flatten()
            .filter(|c| (100..=599).contains(c))
        {
            conds.push("h.final_status_code = ?");
            binds.push(HaBind::I64(code));
        } else if keyword.len() >= 6 && keyword.bytes().all(|b| b.is_ascii_digit()) {
            let uid_row: Option<String> = sqlx::query_scalar(&state.db.format_query(
                "SELECT id FROM users WHERE uid = ? LIMIT 1",
            ))
            .bind(keyword)
            .fetch_optional(&state.db.pool)
            .await?;
            let Some(user_id) = uid_row else {
                return Ok(build_resp(Vec::new(), 0, 1, page_size));
            };
            needs_logs_join = true;
            conds.push("l.user_id = ?");
            binds.push(HaBind::Text(user_id));
        } else {
            needs_logs_join = true;
            let like_kw = escape_like(keyword);
            let user_ids: Vec<String> = sqlx::query_scalar(&state.db.format_query(
                "SELECT id FROM users WHERE username ILIKE ? OR uid = ? LIMIT 50",
            ))
            .bind(&like_kw)
            .bind(keyword)
            .fetch_all(&state.db.pool)
            .await?;
            if user_ids.is_empty() {
                conds.push("l.model ILIKE ?");
                binds.push(HaBind::Text(like_kw));
            } else {
                conds.push("(l.model ILIKE ? OR l.user_id = ANY(?))");
                binds.push(HaBind::Text(like_kw));
                binds.push(HaBind::TextVec(user_ids));
            }
        }
    }

    // 日期范围条件（复用带时区解析；is_end=true 解析为次日 0 点，故采用 < 半开区间）
    let tz = crate::api::date_helper::default_timedisplay_tz();
    for (raw, is_end, expr) in [
        (query.date_from.as_deref(), false, "h.created_at >= ?::timestamptz"),
        (query.date_to.as_deref(), true, "h.created_at < ?::timestamptz"),
    ] {
        if let Some(s) = raw.filter(|s| !s.is_empty()) {
            conds.push(expr);
            binds.push(HaBind::Text(crate::api::date_helper::parse_timestamptz_bind(
                s, is_end, tz,
            )));
        }
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conds.join(" AND "))
    };

    let base_from = if needs_logs_join {
        "ha_usage_logs h INNER JOIN logs l ON l.id = h.log_id"
    } else {
        "ha_usage_logs h"
    };
    let count_sql = state
        .db
        .format_query(&format!("SELECT COUNT(*) FROM {base_from}{where_sql}"));
    let total: i64 = bind_ha_params!(sqlx::query_scalar::<_, i64>(&count_sql), &binds)
        .fetch_one(&state.db.pool)
        .await?;

    if total == 0 {
        return Ok(build_resp(Vec::new(), 0, 1, page_size));
    }

    let capped_total = total.min(MAX_HA_LOG_PAGE_OFFSET);
    let max_page = ((capped_total + page_size - 1) / page_size).max(1);
    let page = query.page.unwrap_or(1).max(1).min(max_page);
    let offset = (page - 1) * page_size;

    // 延迟关联：内层仅按索引取本页 20 条 log_id（免搬运大 JSONB attempts 参与排序），外层再回表补齐展示字段
    let list_sql = state.db.format_query(&format!(
        "SELECT h.log_id, h.group_aid, COALESCE(NULLIF(h.action_type, ''), l.action_type, '') AS action_type, \
                h.attempt_count, h.final_ok, h.final_status_code, \
                h.attempts, h.created_at, l.log_id AS biz_log_id, l.model, \
                l.status_code, l.error_message, u.uid AS user_uid, \
                u.username AS user_nickname, c.name AS channel_name \
         FROM ( \
             SELECT h.log_id FROM {base_from}{where_sql} \
             ORDER BY {order_clause} LIMIT {page_size} OFFSET {offset} \
         ) page \
         INNER JOIN ha_usage_logs h ON h.log_id = page.log_id \
         LEFT JOIN logs l ON l.id = h.log_id \
         LEFT JOIN users u ON l.user_id = u.id \
         LEFT JOIN channels c ON l.channel_id = c.id \
         ORDER BY {order_clause}"
    ));
    let rows = bind_ha_params!(sqlx::query_as::<_, HaLogRow>(&list_sql), &binds)
        .fetch_all(&state.db.pool)
        .await?;
    Ok(build_resp(rows, total, page, page_size))
}

/// 高可用插件内置 7 大场景预置规则模板（单一事实来源）
fn preset_ha_rules() -> Vec<HaRule> {
    let rule = |id, name, retries, budget, (ttfb, queue_wait, min_hop), err: &str| {
        let mut r = HaRule::default_rule(id, name);
        r.retries = retries;
        r.budget = budget;
        r.ttfb = ttfb;
        r.queue_wait = queue_wait;
        r.min_hop = min_hop;
        r.err = err.into();
        r
    };
    let mut seedance = rule("r7", "Seedance 视频", 3, 1800, (0, 25, 60), "last");
    seedance.asset_domains = vec![
        "*.volces.com".into(),
        "*.volccdn.com".into(),
        "*.bytepluses.com".into(),
    ];
    seedance.asset_domain_retry = true;
    seedance.async_fail_retry = true;
    vec![
        rule("r1", "通用对话", 3, 900, (0, 5, 10), "first"),
        rule("r2", "图像生成", 2, 1200, (240, 15, 45), "last"),
        rule("r3", "深度思考", 3, 1200, (300, 10, 60), "first"),
        rule("r4", "音视频长任务", 2, 1800, (0, 25, 60), "last"),
        rule("r5", "向量与排序", 3, 600, (30, 0, 5), "first"),
        rule("r6", "极速容灾", 4, 300, (15, 0, 10), "first"),
        seedance,
    ]
}

/// 同步历史未落盘 `min_hop` 推荐值，并按 `id`/`name` 无损追加缺失预置模板
fn sync_presets(bundle: &mut HaRulesBundle, upgrade_legacy: bool) -> bool {
    let presets = preset_ha_rules();
    let mut changed = false;
    if upgrade_legacy {
        for r in &mut bundle.rules {
            if let Some(p) = presets
                .iter()
                .take(6)
                .find(|p| p.id == r.id && p.name == r.name)
            {
                if matches!(
                    (r.id.as_str(), r.ttfb),
                    ("r2", 120) | ("r3", 60) | ("r6", 5)
                ) {
                    r.ttfb = p.ttfb;
                }
                r.queue_wait = p.queue_wait;
                r.min_hop = p.min_hop;
            } else {
                r.queue_wait = 0;
                r.min_hop = 5;
            }
            changed = true;
        }
    }
    for p in presets {
        if bundle.rules.len() >= MAX_RULES {
            break;
        }
        if !bundle
            .rules
            .iter()
            .any(|r| r.id == p.id || r.name == p.name)
        {
            bundle.rules.push(p);
            changed = true;
        }
    }
    changed
}

/// 一次性存量无损补齐预置规则模板（由 incremental 迁移调用一次）
pub(crate) async fn seed_missing_preset_rules(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'high_availability_channel' AND config_key = 'ha_rules'",
    )
    .fetch_optional(pool)
    .await?;

    let bundle = match raw.as_deref() {
        Some(s) => {
            let Ok(mut b) = serde_json::from_str::<HaRulesBundle>(s) else {
                return Ok(());
            };
            if !sync_presets(&mut b, !s.contains("\"min_hop\"")) {
                return Ok(());
            }
            sanitize_bundle(b).map_err(anyhow::Error::msg)?
        }
        None => HaRulesBundle::new("r1", preset_ha_rules()),
    };

    sqlx::query(
        "INSERT INTO plugin_configs (plugin_name, config_key, config_value, created_at, updated_at) \
         VALUES ('high_availability_channel', 'ha_rules', $1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
         ON CONFLICT (plugin_name, config_key) DO UPDATE \
         SET config_value = EXCLUDED.config_value, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(serde_json::to_string(&bundle)?)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_ha_rules_and_lossless_merge() {
        let sanitized =
            sanitize_bundle(HaRulesBundle::new("r1", preset_ha_rules())).expect("valid presets");
        assert_eq!(sanitized.rules.len(), 7);

        let r7 = sanitized.rules.iter().find(|r| r.id == "r7").unwrap();
        assert_eq!(r7.name, "Seedance 视频");
        assert!(r7.asset_domain_retry);
        assert!(r7.async_fail_retry);
        assert!(r7.is_asset_host_allowed(
            "ark-content-generation-v2-cn-beijing.tos-cn-beijing.volces.com"
        ));
        assert!(r7.is_asset_host_allowed("cdn.volccdn.com"));
        assert!(r7.is_asset_host_allowed("ark.tos-ap-southeast-1.bytepluses.com"));
        assert!(!r7.is_asset_host_allowed("proxy.evil.net"));

        // 仅含自定义 r1：补齐 r2~r7 且保留原 def 与已调参数
        let mut custom_r1 = HaRule::default_rule("r1", "通用对话");
        custom_r1.retries = 6;
        let mut b1 = HaRulesBundle::new("r1", vec![custom_r1]);
        assert!(sync_presets(&mut b1, false));
        assert_eq!(b1.def, "r1");
        assert_eq!(b1.rules.len(), 7);
        assert_eq!(b1.rules[0].retries, 6);
        assert!(!sync_presets(&mut b1, false));

        // 含旧版无 min_hop 规则：自动升级旧 ttfb、保留已改 ttfb，自定义规则补 (0, 5)
        let mut old_r2 = HaRule::default_rule("r2", "图像生成");
        old_r2.ttfb = 120;
        let mut edited_r3 = HaRule::default_rule("r3", "深度思考");
        edited_r3.ttfb = 90;
        let custom_u1 = HaRule::default_rule("u1", "图像生成");
        let mut b2 = HaRulesBundle::new("r2", vec![old_r2, edited_r3, custom_u1]);
        assert!(sync_presets(&mut b2, true));
        assert_eq!(b2.rules[0].ttfb, 240);
        assert_eq!(b2.rules[0].min_hop, 45);
        assert_eq!(b2.rules[1].ttfb, 90);
        assert_eq!(b2.rules[1].min_hop, 60);
        assert_eq!(b2.rules[2].min_hop, 5);
        // u1 与图像生成同名，不重复插 r2，共 3 + 5 = 8 条
        assert!(!b2
            .rules
            .iter()
            .any(|r| r.id == "r2" && r.name != "图像生成"));
        assert_eq!(b2.rules.iter().filter(|r| r.name == "图像生成").count(), 2);
        assert!(b2.has_id("r7"));

        // 达到 MAX_RULES 上限停止追加，避免 sanitize_bundle 报错
        let full = (0..MAX_RULES)
            .map(|i| HaRule::default_rule(&format!("u{i}"), &format!("自定义{i}")))
            .collect();
        let mut b3 = HaRulesBundle::new("u0", full);
        assert!(!sync_presets(&mut b3, false));
        assert_eq!(b3.rules.len(), MAX_RULES);
    }
}
