/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::api::date_helper;
use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{
    LogDetailContent, LogListResponse, LogQuery, RequestLog, UserLogDetailContent,
    UserLogListResponse, UserLogQuery, UserRequestLog,
};
use crate::relay::cascade::cascade_sanitize_for_user;
use crate::AppState;
use axum::extract::Path;
use axum::http::{header, HeaderMap, StatusCode};
use axum::{
    extract::{Extension, Query, State},
    response::{IntoResponse, Response},
    Json,
};
use std::sync::Arc;

/// 去掉计费明细中的渠道/模型/分辨率映射段（`渠道映射: a ➞ b`、` | 分辨率映射@480p: a → b`），超管保留原文。
fn strip_model_mapping_from_billing_detail(detail: &mut String) {
    const KEYS: &[&str] = &["渠道映射:", "模型映射:", "分辨率映射@"];
    if let Some(i) = KEYS.iter().filter_map(|k| detail.find(k)).min() {
        let head = detail[..i].trim_end();
        let keep = head.strip_suffix('|').unwrap_or(head).trim_end().len();
        detail.truncate(keep);
    }
}

/// 普通用户列表：隐藏匹配规则相关标识（PID/EID/YID）。
pub(crate) fn redact_log_match_ids_for_user(
    billing_pid: &mut Option<String>,
    forward_eid: &mut Option<String>,
    yid: &mut Option<String>,
) {
    *billing_pid = None;
    *forward_eid = None;
    *yid = None;
}

/// 用户端详情：plugin_tag 白名单（仅 client_ct 展开展示）。
fn project_plugin_tag_for_user(plugin_tag: &mut Option<String>) {
    const KEEP: &[&str] = &["client_ct"];
    let Some(raw) = plugin_tag.as_deref() else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        *plugin_tag = None;
        return;
    };
    let Some(obj) = v.as_object() else {
        *plugin_tag = None;
        return;
    };
    let mut out = serde_json::Map::new();
    for key in KEEP {
        if let Some(s) = obj
            .get(*key)
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            out.insert((*key).to_string(), serde_json::Value::String(s.to_string()));
        }
    }
    *plugin_tag = (!out.is_empty()).then(|| serde_json::Value::Object(out).to_string());
}

#[inline]
fn is_platform_local_reject(
    is_local_reject: bool,
    status_code: i64,
    billing_refunded: bool,
    task_id: Option<&str>,
) -> bool {
    (is_local_reject && matches!(status_code, 401 | 402 | 403 | 429))
        || (status_code == 402 && !billing_refunded && task_id.is_none_or(str::is_empty))
}

/// 普通用户 RequestLog 响应脱敏（仪表盘最近活动等复用全量模型的场景；用户端主日志列表已改用白名单 UserRequestLog）。
pub(crate) fn redact_request_log_for_user(log: &mut RequestLog) {
    let is_local_reject = log.channel_id.take().unwrap_or(0) == 0;
    log.channel_config_id = None;
    log.channel_group_aid = None;
    log.channel_name = None;
    log.sub_channel_name = None;
    log.mid = None;
    log.is_ha = 0;
    log.user_admin_remark = None;
    log.upstream_url = None;
    log.upstream_request_id = None;
    log.billing_tax_mode = None;
    log.billing_tax_rate = None;
    redact_log_match_ids_for_user(&mut log.billing_pid, &mut log.forward_eid, &mut log.yid);
    let local_reject = is_platform_local_reject(
        is_local_reject,
        log.status_code,
        log.billing_refunded,
        log.task_id.as_deref(),
    );
    crate::relay::proxy::sanitize_user_log_error_field(
        log.is_completed,
        &mut log.status_code,
        local_reject,
        &log.model,
        None,
        &mut log.error_message,
    );
}

/// 纯用户端白名单行脱敏：仅处理错误文案（上游地址及管理端内部字段在结构体层已物理不存在）。
fn sanitize_user_request_log(log: &mut UserRequestLog) {
    let upstream_model = log.upstream_model.take();
    let local_reject = is_platform_local_reject(
        log.is_local_reject,
        log.status_code,
        log.billing_refunded,
        log.task_id.as_deref(),
    );
    crate::relay::proxy::sanitize_user_log_error_field(
        log.is_completed,
        &mut log.status_code,
        local_reject,
        &log.model,
        upstream_model.as_deref(),
        &mut log.error_message,
    );
}

/// 从 billing_detail 提取联网搜索次数（等价于原 SQL 正则 `联网搜索:\s*([\d.]+)次`，零正则单次扫描）。
fn parse_web_search_count(detail: &str) -> f64 {
    const LABEL: &str = "联网搜索:";
    let mut rest = detail;
    while let Some(pos) = rest.find(LABEL) {
        let after_label = &rest[pos + LABEL.len()..];
        let trimmed = after_label.trim_start();
        let num_len = trimmed
            .bytes()
            .take_while(|b| b.is_ascii_digit() || *b == b'.')
            .count();
        if num_len > 0 && trimmed[num_len..].starts_with('次') {
            if let Ok(v) = trimmed[..num_len].parse::<f64>() {
                return v;
            }
        }
        rest = after_label;
    }
    0.0
}

/// 代码层单次解析 billing_detail 列表衍生指标（替代 SQL 每行 regexp_match 与重复 LIKE）。
fn parse_billing_detail_metrics(detail: &str) -> (bool, bool, f64, i64) {
    (
        detail.contains("退回"),
        detail.contains("失败"),
        parse_web_search_count(detail),
        crate::relay::pricing::tokens::parse_cache_creation(detail),
    )
}

/// 用户等级是否允许查看日志详情（缺省允许）。
pub(crate) async fn user_allow_view_log_details(
    db: &crate::db::Database,
    user_id: &str,
) -> AppResult<bool> {
    let perm: Option<i64> = sqlx::query_scalar(
        &db.format_query(
            "SELECT ul.allow_view_log_details FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?",
        ),
    )
    .bind(user_id)
    .fetch_optional(&db.pool)
    .await?
    .flatten();
    Ok(perm.unwrap_or(1) == 1)
}

/// 视觉大类过滤条件（精确匹配系统固定视觉分类，由部分覆盖索引 `idx_logs_vision_stat_covering_v5` 承接（谓词须与本常量字面一致才能被命中），零回表）。
pub(crate) const SQL_VISION_ACTION_FILTER: &str =
    " AND l.action_type = ANY(ARRAY['图片','视频','媒体工具'])";

/// 为 SQL 追加日志类型过滤条件（logs 与 task_logs 共用；图片/视频/媒体工具前置视觉部分索引谓词，构成视觉大类的互斥完备划分）
pub(crate) fn push_log_action_filter(sql: &mut String, binds: &mut Vec<String>, action_type: &str) {
    let trimmed = action_type.trim();
    if trimmed.is_empty() {
        return;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "vision" | "视觉" => sql.push_str(SQL_VISION_ACTION_FILTER),
        "image" | "图片" => {
            sql.push_str(SQL_VISION_ACTION_FILTER);
            sql.push_str(" AND l.action_type = '图片'");
        }
        "video" | "视频" => {
            sql.push_str(SQL_VISION_ACTION_FILTER);
            sql.push_str(" AND l.action_type = '视频'");
        }
        "media_tool" | "media_tools" | "媒体工具" => {
            sql.push_str(SQL_VISION_ACTION_FILTER);
            sql.push_str(" AND l.action_type = '媒体工具'");
        }
        "chat" | "聊天" => sql.push_str(" AND l.action_type = '聊天'"),
        "3d" => sql.push_str(" AND l.action_type = '3D'"),
        "audio" | "音频" => sql.push_str(" AND l.action_type = '音频'"),
        "embedding" | "embeddings" | "向量" => sql.push_str(" AND l.action_type = '向量'"),
        "rerank" | "排序" => sql.push_str(" AND l.action_type = '排序'"),
        "other" | "其它" => sql.push_str(" AND l.action_type = '其它'"),
        _ => {
            sql.push_str(" AND l.action_type = ?");
            binds.push(trimmed.to_string());
        }
    }
}

/// 管理端模型筛选解析结果（仅管理端调用/任务日志走 MID 反查；普通用户与冷归档表保持纯 `l.model LIKE`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResolvedModelFilter {
    /// 普通模型名模糊匹配：`l.model LIKE '%...%'`（命中覆盖索引，零回表）
    Like(String),
    /// 命中 `models.mid`：优先精确匹配 `l.model_mid`，并兼容 `l.model_mid = ''` 的历史旧记录
    Mid {
        mid: String,
        model_id: String,
        /// 同 `model_id` 存在多个变体时，历史旧记录按渠道/规则优先级判别，避免多变体串型
        has_variants: bool,
    },
    /// 未在 `models` 表命中，但属显式 `MID:` 前缀或 6 位数字：兼容已删模型的历史 `logs.model_mid`
    DeletedOrRawMid {
        mid: String,
        fallback_like: Option<String>,
    },
}

/// 剥离可选 `MID:` / `mid:` 前缀（兼容管理员直接复制列表中的 `MID:301234`）。
fn strip_mid_prefix(raw: &str) -> (bool, &str) {
    let s = raw.trim();
    if s.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("mid:")) {
        return (true, s[4..].trim());
    }
    (false, s)
}

/// 管理端解析模型搜索词：命中 `models.mid` 时转为按 MID 精准筛选；未命中且非显式/6位 MID 时退回纯 `l.model LIKE` 保留覆盖索引。
pub(crate) async fn resolve_admin_model_filter(
    db: &crate::db::Database,
    raw_model: &str,
) -> Result<Option<ResolvedModelFilter>, sqlx::Error> {
    let kw = raw_model.trim();
    if kw.is_empty() {
        return Ok(None);
    }
    let (explicit_mid, candidate) = strip_mid_prefix(kw);
    if candidate.is_empty() {
        return Ok(None);
    }

    let hit: Option<(String, String, i64)> = sqlx::query_as(&db.format_query(
        "SELECT m.mid, m.model_id, \
                (SELECT COUNT(*)::bigint FROM models m2 WHERE m2.model_id = m.model_id) \
         FROM models m WHERE LOWER(m.mid) = LOWER(?) LIMIT 1",
    ))
    .bind(candidate)
    .fetch_optional(&db.pool)
    .await?;

    if let Some((mid, model_id, same_id_cnt)) = hit {
        return Ok(Some(ResolvedModelFilter::Mid {
            mid,
            model_id,
            has_variants: same_id_cnt > 1,
        }));
    }

    if explicit_mid {
        return Ok(Some(ResolvedModelFilter::DeletedOrRawMid {
            mid: candidate.to_string(),
            fallback_like: None,
        }));
    }

    if candidate.len() == 6 && candidate.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(Some(ResolvedModelFilter::DeletedOrRawMid {
            mid: candidate.to_string(),
            fallback_like: Some(kw.to_string()),
        }));
    }

    Ok(Some(ResolvedModelFilter::Like(kw.to_string())))
}

/// 多变体历史旧记录（`l.model_mid = ''`）反查唯一 MID：与 `LOGS_MODEL_MID_JOIN` 优先级完全一致。
const SQL_LEGACY_LOG_RESOLVED_MID: &str = "\
(SELECT m.mid FROM models m WHERE m.mid = l.model OR m.model_id = l.model \
 ORDER BY \
   CASE \
     WHEN m.mid = l.model THEN 0 \
     WHEN EXISTS (SELECT 1 FROM channels xc WHERE xc.id = l.channel_id AND xc.models IS NOT NULL AND position('\"' || m.mid || '\"' in xc.models) > 0) THEN 1 \
     WHEN l.forward_eid IS NOT NULL AND l.forward_eid <> '' \
          AND EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.eid = l.forward_eid AND COALESCE(m.forward_rule_ids, '') ~ ('\\m' || fr.id || '\\M')) THEN 2 \
     WHEN l.billing_pid IS NOT NULL AND l.billing_pid <> '' \
          AND EXISTS (SELECT 1 FROM billing_rules br WHERE br.id = m.billing_rule_id AND br.pid = l.billing_pid) THEN 3 \
     ELSE 4 \
   END, \
   m.id DESC \
 LIMIT 1)";

/// 为 SQL 追加模型过滤条件（logs 与 task_logs 共用；管理端支持按模型 MID 精准筛选）。
pub(crate) fn push_log_model_filter(
    sql: &mut String,
    binds: &mut Vec<String>,
    raw_model: Option<&str>,
    resolved: Option<&ResolvedModelFilter>,
) {
    let push_like = |sql: &mut String, binds: &mut Vec<String>, kw: &str| {
        sql.push_str(" AND l.model LIKE ?");
        let escaped = kw.replace('%', "\\%").replace('_', "\\_");
        binds.push(format!("%{}%", escaped));
    };

    if let Some(filter) = resolved {
        match filter {
            ResolvedModelFilter::Like(kw) => push_like(sql, binds, kw),
            ResolvedModelFilter::Mid {
                mid,
                model_id,
                has_variants,
            } => {
                if model_id.is_empty() {
                    sql.push_str(" AND (l.model_mid = ? OR (l.model_mid = '' AND l.model = ?))");
                    binds.push(mid.clone());
                    binds.push(mid.clone());
                } else if *has_variants {
                    sql.push_str(&format!(
                        " AND (l.model_mid = ? OR (l.model_mid = '' AND (l.model = ? OR (l.model = ? AND {SQL_LEGACY_LOG_RESOLVED_MID} = ?))))"
                    ));
                    binds.push(mid.clone());
                    binds.push(mid.clone());
                    binds.push(model_id.clone());
                    binds.push(mid.clone());
                } else {
                    sql.push_str(
                        " AND (l.model_mid = ? OR (l.model_mid = '' AND (l.model = ? OR l.model = ?)))",
                    );
                    binds.push(mid.clone());
                    binds.push(model_id.clone());
                    binds.push(mid.clone());
                }
            }
            ResolvedModelFilter::DeletedOrRawMid { mid, fallback_like } => {
                if let Some(kw) = fallback_like {
                    sql.push_str(" AND (l.model LIKE ? OR l.model_mid = ?)");
                    let escaped = kw.replace('%', "\\%").replace('_', "\\_");
                    binds.push(format!("%{}%", escaped));
                    binds.push(mid.clone());
                } else {
                    sql.push_str(" AND (l.model_mid = ? OR l.model = ?)");
                    binds.push(mid.clone());
                    binds.push(mid.clone());
                }
            }
        }
        return;
    }

    if let Some(model) = raw_model.map(str::trim).filter(|s| !s.is_empty()) {
        push_like(sql, binds, model);
    }
}

/// 令牌类型过滤公共片段（管理端 / 用户端共用；`model_source` 插件中继密钥属于外部 API 调用而非创作中心 PG）
fn push_token_type_filter(sql: &mut String, token_type: &str) {
    match token_type {
        "ha" => {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND COALESCE(xt.high_availability, 0) = 1 AND COALESCE(xt.only_playground, 0) = 0 AND (COALESCE(xt.only_playground_2026, 0) = 0 OR COALESCE(xt.token_type, 'standard') = 'model_source'))",
            );
        }
        "normal" => {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND COALESCE(xt.high_availability, 0) = 0 AND COALESCE(xt.only_playground, 0) = 0 AND (COALESCE(xt.only_playground_2026, 0) = 0 OR COALESCE(xt.token_type, 'standard') = 'model_source'))",
            );
        }
        "pg" => {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND (COALESCE(xt.only_playground, 0) = 1 OR (COALESCE(xt.only_playground_2026, 0) = 1 AND COALESCE(xt.token_type, 'standard') <> 'model_source')))",
            );
        }
        _ => {}
    }
}

/// 日志列表 TAX 过滤解析结果（按当前站点计费规则 PID 映射为纯 `l.billing_pid` 单参数数组谓词，避免跨表 JSON 扫描与语句缓存膨胀）
#[derive(Debug, Clone, PartialEq)]
enum ResolvedTaxFilter {
    /// 命中指定 PID 集合（`l.billing_pid = ANY(string_to_array(?, chr(10)))`）
    IncludePids(Vec<String>),
    /// 排除所有已标注 TAX 的 PID（匹配未标注日志）
    ExcludePids(Vec<String>),
    /// 必然无命中（`AND 1=0`）
    Empty,
}

/// 站点计费规则 TAX 配置进程内短缓存快照（5s TTL + `billing_rules` 写路径即时失效，避免翻页重复搬运大 `extended_config`）
struct BillingTaxSnapshot {
    map: std::collections::HashMap<String, crate::models::BillingTaxInfo>,
    available_rates: Vec<f64>,
}

const BILLING_TAX_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);

static BILLING_TAX_CACHE: std::sync::LazyLock<
    std::sync::RwLock<Option<(std::time::Instant, Arc<BillingTaxSnapshot>)>>,
> = std::sync::LazyLock::new(|| std::sync::RwLock::new(None));

/// 计费规则创建/编辑/删除/恢复默认后主动失效本机 TAX 缓存，保证本实例修改立即可见
pub(crate) fn invalidate_billing_tax_cache() {
    if let Ok(mut guard) = BILLING_TAX_CACHE.write() {
        *guard = None;
    }
}

async fn load_billing_tax_snapshot(
    db: &crate::db::Database,
) -> Result<Arc<BillingTaxSnapshot>, sqlx::Error> {
    if let Ok(guard) = BILLING_TAX_CACHE.read() {
        if let Some((ts, snap)) = guard.as_ref() {
            if ts.elapsed() < BILLING_TAX_CACHE_TTL {
                return Ok(Arc::clone(snap));
            }
        }
    }
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT pid, extended_config FROM billing_rules \
         WHERE pid IS NOT NULL AND pid <> '' AND extended_config LIKE '%\"tax_mode\"%'",
    )
    .fetch_all(&db.pool)
    .await?;
    let mut map = std::collections::HashMap::with_capacity(rows.len());
    for (pid, ext) in rows {
        let pid = pid.trim();
        if pid.is_empty() || pid.contains('\n') {
            continue;
        }
        if let Some(info) = crate::models::parse_billing_tax_config(&ext) {
            map.insert(pid.to_string(), info);
        }
    }
    let available_rates = collect_available_tax_rates(&map);
    let snap = Arc::new(BillingTaxSnapshot {
        map,
        available_rates,
    });
    if let Ok(mut guard) = BILLING_TAX_CACHE.write() {
        *guard = Some((std::time::Instant::now(), Arc::clone(&snap)));
    }
    Ok(snap)
}

fn collect_available_tax_rates(
    tax_map: &std::collections::HashMap<String, crate::models::BillingTaxInfo>,
) -> Vec<f64> {
    let mut rates: Vec<f64> = tax_map.values().filter_map(|info| info.rate).collect();
    rates.sort_by(f64::total_cmp);
    rates.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    rates
}

fn resolve_billing_tax_filter(
    tax_map: &std::collections::HashMap<String, crate::models::BillingTaxInfo>,
    tax_mode: Option<&str>,
    tax_rate: Option<f64>,
) -> Option<ResolvedTaxFilter> {
    let mode = tax_mode
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");
    let rate = tax_rate
        .filter(|r| r.is_finite() && (0.0..=100.0).contains(r))
        .map(|r| (r * 100.0).round() / 100.0);
    if mode.is_none() && rate.is_none() {
        return None;
    }
    match mode {
        Some("none") => {
            if tax_map.is_empty() {
                None
            } else {
                let mut pids: Vec<String> = tax_map.keys().cloned().collect();
                pids.sort();
                Some(ResolvedTaxFilter::ExcludePids(pids))
            }
        }
        Some(m @ ("included" | "excluded")) => {
            let mut pids: Vec<String> = tax_map
                .iter()
                .filter(|(_, info)| {
                    info.mode == m
                        && rate.is_none_or(|target| {
                            info.rate.is_some_and(|r| (r - target).abs() < 1e-4)
                        })
                })
                .map(|(pid, _)| pid.clone())
                .collect();
            pids.sort();
            if pids.is_empty() {
                Some(ResolvedTaxFilter::Empty)
            } else {
                Some(ResolvedTaxFilter::IncludePids(pids))
            }
        }
        None => {
            let target = rate?;
            let mut pids: Vec<String> = tax_map
                .iter()
                .filter(|(_, info)| info.rate.is_some_and(|r| (r - target).abs() < 1e-4))
                .map(|(pid, _)| pid.clone())
                .collect();
            pids.sort();
            if pids.is_empty() {
                Some(ResolvedTaxFilter::Empty)
            } else {
                Some(ResolvedTaxFilter::IncludePids(pids))
            }
        }
        Some(_) => Some(ResolvedTaxFilter::Empty),
    }
}

fn push_billing_tax_filter(
    sql: &mut String,
    binds: &mut Vec<String>,
    filter: Option<&ResolvedTaxFilter>,
) {
    let Some(filter) = filter else {
        return;
    };
    match filter {
        ResolvedTaxFilter::Empty => {
            sql.push_str(" AND 1=0");
        }
        ResolvedTaxFilter::IncludePids(pids) => {
            if pids.is_empty() {
                sql.push_str(" AND 1=0");
                return;
            }
            // 单参数数组绑定：恒定 SQL 模板保住 sqlx 预处理语句缓存，PG 内部一次拆分并走 O(1) Hash 探查
            sql.push_str(" AND l.billing_pid = ANY(string_to_array(?, chr(10)))");
            binds.push(pids.join("\n"));
        }
        ResolvedTaxFilter::ExcludePids(pids) => {
            if pids.is_empty() {
                return;
            }
            sql.push_str(
                " AND (l.billing_pid IS NULL OR l.billing_pid = '' OR NOT (l.billing_pid = ANY(string_to_array(?, chr(10)))))",
            );
            binds.push(pids.join("\n"));
        }
    }
}

/// 兼容归档插件调用（logs_archive 始终以管理端身份查询冷表）
pub(crate) fn build_log_where(
    _claims: &auth::Claims,
    query: &LogQuery,
    _allowed_target_user: bool,
    tz: chrono_tz::Tz,
    _team: Option<&crate::api::user_teams::TeamLogView>,
) -> (String, Vec<String>) {
    build_admin_log_where(query, tz, None, None)
}

/// 管理端 WHERE（仅引用 `logs l`，跨表条件用 EXISTS，COUNT/stats 无需 JOIN）。
fn build_admin_log_where(
    query: &LogQuery,
    tz: chrono_tz::Tz,
    resolved_model: Option<&ResolvedModelFilter>,
    resolved_tax: Option<&ResolvedTaxFilter>,
) -> (String, Vec<String>) {
    let mut sql = " WHERE 1=1".to_string();
    let mut binds: Vec<String> = Vec::new();

    if let Some(ref user_id) = query.user_id {
        if user_id == "unknown" {
            sql.push_str(" AND (l.user_id = 'unknown' OR l.user_id IS NULL OR l.user_id = '')");
        } else {
            sql.push_str(" AND l.user_id = ?");
            binds.push(user_id.clone());
        }
    }

    if let Some(ref uid) = query.uid {
        sql.push_str(" AND EXISTS (SELECT 1 FROM users xu WHERE xu.id = l.user_id AND xu.uid = ?)");
        binds.push(uid.clone());
    }

    if let Some(ref group) = query.user_group {
        if !group.is_empty() {
            sql.push_str(" AND EXISTS (SELECT 1 FROM users xu WHERE xu.id = l.user_id AND xu.user_group = ?)");
            binds.push(group.clone());
        }
    }

    push_log_model_filter(&mut sql, &mut binds, query.model.as_deref(), resolved_model);

    if let Some(channel_id) = query.channel_id {
        sql.push_str(" AND l.channel_id = CAST(? AS BIGINT)");
        binds.push(channel_id.to_string());
    }

    if let Some(ref aid) = query.channel_group_aid {
        sql.push_str(
            " AND EXISTS (SELECT 1 FROM channels xc WHERE xc.id = l.channel_id AND xc.group_aid = ?)",
        );
        binds.push(aid.clone());
    }

    if let Some(ref status) = query.status {
        push_log_status_filter(&mut sql, status);
    }

    if let Some(code) = query.status_code {
        sql.push_str(" AND l.status_code = CAST(? AS BIGINT)");
        binds.push(code.to_string());
    }

    if let Some(ref s) = query.start_date {
        push_created_at_bound(&mut sql, &mut binds, s, false, tz);
    }
    if let Some(ref e) = query.end_date {
        push_created_at_bound(&mut sql, &mut binds, e, true, tz);
    }

    if let Some(ref ep) = query.router_ep {
        sql.push_str(" AND (l.billing_detail LIKE ? OR l.model = ?)");
        binds.push(format!("%智能路由: {}%", ep));
        binds.push(ep.clone());
    }

    if let Some(ref action_type) = query.action_type {
        push_log_action_filter(&mut sql, &mut binds, action_type);
    }

    if let Some(ref log_id) = query.log_id {
        if !log_id.is_empty() {
            sql.push_str(" AND l.log_id <> '' AND l.log_id = ?");
            binds.push(log_id.clone());
        }
    }

    if let Some(ref token_kid) = query.token_kid {
        if !token_kid.is_empty() {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND xt.kid = ?)",
            );
            binds.push(token_kid.clone());
        }
    }

    if let Some(ref token_type) = query.token_type {
        push_token_type_filter(&mut sql, token_type);
    }

    if let Some(ref task_id) = query.task_id {
        if !task_id.is_empty() {
            sql.push_str(" AND l.task_id <> '' AND l.task_id = ?");
            binds.push(task_id.clone());
        }
    }

    if let Some(has_video) = query.has_video {
        sql.push_str(" AND l.has_video = CAST(? AS BIGINT)");
        binds.push(has_video.to_string());
    }

    push_billing_tax_filter(&mut sql, &mut binds, resolved_tax);

    if let Some(ref keyword) = query.search_keyword {
        push_admin_log_search_keyword(&mut sql, &mut binds, keyword);
    }

    (sql, binds)
}

/// 用户端 WHERE（强制绑定本人/团队/已校验推广下级，物理排除渠道/路由/用户等级等管理端筛选参数）。
fn build_user_log_where(
    user_id: &str,
    query: &UserLogQuery,
    referral_target_user_id: Option<&str>,
    tz: chrono_tz::Tz,
    team: Option<&crate::api::user_teams::TeamLogView>,
) -> (String, Vec<String>) {
    let mut sql = " WHERE 1=1".to_string();
    let mut binds: Vec<String> = Vec::new();

    if let Some(target_uid) = referral_target_user_id {
        sql.push_str(" AND l.user_id = ?");
        binds.push(target_uid.to_string());
    } else if let Some(view) = team {
        if view.team_id > 0 && view.see_all {
            sql.push_str(" AND l.team_id = CAST(? AS BIGINT)");
            binds.push(view.team_id.to_string());
        } else if view.team_id > 0 {
            sql.push_str(" AND l.user_id = ? AND l.team_id = CAST(? AS BIGINT)");
            binds.push(user_id.to_string());
            binds.push(view.team_id.to_string());
        } else {
            sql.push_str(" AND l.user_id = ? AND COALESCE(l.team_id, 0) = 0");
            binds.push(user_id.to_string());
        }
    } else {
        sql.push_str(" AND l.user_id = ?");
        binds.push(user_id.to_string());
    }

    push_log_model_filter(&mut sql, &mut binds, query.model.as_deref(), None);

    if let Some(ref status) = query.status {
        push_log_status_filter(&mut sql, status);
    }

    if let Some(code) = query.status_code {
        sql.push_str(" AND l.status_code = CAST(? AS BIGINT)");
        binds.push(code.to_string());
    }

    if let Some(ref s) = query.start_date {
        push_created_at_bound(&mut sql, &mut binds, s, false, tz);
    }
    if let Some(ref e) = query.end_date {
        push_created_at_bound(&mut sql, &mut binds, e, true, tz);
    }

    if let Some(ref action_type) = query.action_type {
        push_log_action_filter(&mut sql, &mut binds, action_type);
    }

    if let Some(ref log_id) = query.log_id {
        if !log_id.is_empty() {
            sql.push_str(" AND l.log_id <> '' AND l.log_id = ?");
            binds.push(log_id.clone());
        }
    }

    if let Some(ref token_kid) = query.token_kid {
        if !token_kid.is_empty() {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND xt.kid = ?)",
            );
            binds.push(token_kid.clone());
        }
    }

    if let Some(ref token_type) = query.token_type {
        push_token_type_filter(&mut sql, token_type);
    }

    if let Some(ref task_id) = query.task_id {
        if !task_id.is_empty() {
            sql.push_str(" AND l.task_id <> '' AND l.task_id = ?");
            binds.push(task_id.clone());
        }
    }

    if let Some(has_video) = query.has_video {
        sql.push_str(" AND l.has_video = CAST(? AS BIGINT)");
        binds.push(has_video.to_string());
    }

    if let Some(ref keyword) = query.search_keyword {
        push_user_log_search_keyword(&mut sql, &mut binds, keyword);
    }

    (sql, binds)
}

/// 管理端关键词：精确匹配 log_id、任务 task_id、厂商排查 ID、渠道 AID(4位)、上游 YID(5位)、密钥 KID(6位)。
pub(crate) fn push_admin_log_search_keyword(
    sql: &mut String,
    binds: &mut Vec<String>,
    keyword: &str,
) {
    let kw = keyword.trim();
    if kw.is_empty() {
        return;
    }
    // 按格式特征精准分流，严禁将本表索引列与跨表 EXISTS 混入同一 OR 导致 BitmapOr 失效退化为全表扫描；
    // 显式携带 `<> ''` 常量条件，使参数化通用计划与 BitmapOr 100% 命中 `WHERE col IS NOT NULL AND col <> ''` 部分索引
    let clause = if kw.starts_with("log_") || kw.starts_with("tsk_") {
        " AND l.log_id <> '' AND l.log_id = ?"
    } else if kw.starts_with("cgt-") {
        " AND l.task_id <> '' AND l.task_id = ?"
    } else if matches!(kw.len(), 4..=6) && kw.bytes().all(|b| b.is_ascii_digit()) {
        match kw.len() {
            4 => " AND EXISTS (SELECT 1 FROM channels xc WHERE xc.id = l.channel_id AND xc.group_aid = ?)",
            5 => " AND l.channel_config_id = (SELECT xcc.id FROM channel_configs xcc WHERE xcc.yid = ? LIMIT 1)",
            _ => " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND xt.kid = ?)",
        }
    } else {
        sql.push_str(
            " AND ((l.task_id <> '' AND l.task_id = ?) OR (l.upstream_request_id <> '' AND l.upstream_request_id = ?) OR (l.log_id <> '' AND l.log_id = ?))",
        );
        binds.extend(std::iter::repeat_n(kw.to_string(), 3));
        return;
    };
    sql.push_str(clause);
    binds.push(kw.to_string());
}

/// 用户端关键词：仅允许匹配 log_id、任务 task_id、密钥 KID(6位)，严禁匹配内部渠道 AID(4位)、上游 YID(5位) 或厂商排查 ID。
pub(crate) fn push_user_log_search_keyword(
    sql: &mut String,
    binds: &mut Vec<String>,
    keyword: &str,
) {
    let kw = keyword.trim();
    if kw.is_empty() {
        return;
    }
    let clause = if kw.starts_with("log_") || kw.starts_with("tsk_") {
        " AND l.log_id <> '' AND l.log_id = ?"
    } else if kw.starts_with("cgt-") {
        " AND l.task_id <> '' AND l.task_id = ?"
    } else if kw.len() == 6 && kw.bytes().all(|b| b.is_ascii_digit()) {
        " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND xt.kid = ?)"
    } else {
        sql.push_str(
            " AND ((l.task_id <> '' AND l.task_id = ?) OR (l.log_id <> '' AND l.log_id = ?))",
        );
        binds.extend(std::iter::repeat_n(kw.to_string(), 2));
        return;
    };
    sql.push_str(clause);
    binds.push(kw.to_string());
}

/// 按 timestamptz 列做范围过滤：半开区间，无偏移墙钟按请求 timedisplay 解释。
pub(crate) fn push_created_at_bound(
    sql: &mut String,
    binds: &mut Vec<String>,
    raw: &str,
    is_end: bool,
    tz: chrono_tz::Tz,
) {
    date_helper::push_timestamptz_bound(sql, binds, "l.created_at", raw, is_end, tz);
}

/// 管理后台：请求头 / 管理后台展示时区。用户端：请求头 / 个人时区合法 IANA，否则 UTC。落库仍是 UTC。
pub(crate) async fn request_timedisplay_scoped(
    db: &crate::db::Database,
    is_admin: bool,
    user_id: &str,
    headers: &HeaderMap,
) -> AppResult<chrono_tz::Tz> {
    let header_tz = headers
        .get("x-timezone")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    Ok(date_helper::resolve_user_timezone(db, is_admin, user_id, header_tz).await?)
}

/// 兼容外部插件调用（logs_archive / assets 等）
pub(crate) async fn request_timedisplay(
    db: &crate::db::Database,
    claims: &auth::Claims,
    headers: &HeaderMap,
) -> AppResult<chrono_tz::Tz> {
    request_timedisplay_scoped(db, claims.role == "admin", &claims.sub, headers).await
}

pub(crate) const LOGS_LIST_JOINS: &str = " LEFT JOIN channels c ON l.channel_id = c.id \
      LEFT JOIN channel_configs cc ON l.channel_config_id = cc.id \
      LEFT JOIN users u ON l.user_id = u.id \
      LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
      LEFT JOIN api_tokens t ON l.token_id = t.id";

/// 管理端团队归属 JOIN（按主键与活跃成员部分唯一索引 1:0..1 关联，必须保留 `utm.status = 1` 防止退团重加产生重复行）
pub(crate) const LOGS_TEAM_ADMIN_JOINS: &str = " LEFT JOIN user_teams ut ON l.team_id > 0 AND l.team_id = ut.id \
      LEFT JOIN users uto ON l.team_id > 0 AND ut.owner_user_id = uto.id \
      LEFT JOIN user_team_members utm ON l.team_id > 0 AND utm.team_id = l.team_id AND utm.user_id = l.user_id AND utm.status = 1";

/// 用户端团队归属 JOIN（仅团队空间启用，零主号二次回表）
pub(crate) const LOGS_TEAM_USER_JOINS: &str = " LEFT JOIN user_teams ut ON l.team_id > 0 AND l.team_id = ut.id \
      LEFT JOIN user_team_members utm ON l.team_id > 0 AND utm.team_id = l.team_id AND utm.user_id = l.user_id AND utm.status = 1";

/// 用户端列表 JOIN（个人视图仅点查 api_tokens，零 channels / channel_configs / user_levels / LATERAL 开销）
const USER_LOGS_LIST_JOINS_SELF: &str = " LEFT JOIN api_tokens t ON l.token_id = t.id";

/// 用户端团队/推广下级视图 JOIN（仅在展示他人记录时按需 JOIN users）
const USER_LOGS_LIST_JOINS_WITH_USER: &str = " LEFT JOIN api_tokens t ON l.token_id = t.id \
      LEFT JOIN users u ON l.user_id = u.id";

/// 列表页附带模型 MID（优先使用落库快照 `l.model_mid`，仅空串旧记录按渠道绑定与规则精准反查变体）
pub(crate) const LOGS_MODEL_MID_JOIN: &str = " LEFT JOIN LATERAL (\
 SELECT m.mid FROM models m WHERE m.mid = l.model OR m.model_id = l.model \
 ORDER BY \
   CASE \
     WHEN m.mid = l.model THEN 0 \
     WHEN c.models IS NOT NULL AND position('\"' || m.mid || '\"' in c.models) > 0 THEN 1 \
     WHEN l.forward_eid IS NOT NULL AND l.forward_eid <> '' \
          AND EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.eid = l.forward_eid AND COALESCE(m.forward_rule_ids, '') ~ ('\\m' || fr.id || '\\M')) THEN 2 \
     WHEN l.billing_pid IS NOT NULL AND l.billing_pid <> '' \
          AND EXISTS (SELECT 1 FROM billing_rules br WHERE br.id = m.billing_rule_id AND br.pid = l.billing_pid) THEN 3 \
     ELSE 4 \
   END, \
   m.id DESC \
 LIMIT 1) md ON COALESCE(l.model_mid, '') = ''";

/// 任务列表结算态：失败 / 冻结中 / 是否有计费明细（替代传 billing_detail 全文）。
pub(crate) const SQL_BILLING_SETTLE_FLAGS: &str = "\
COALESCE(l.billing_detail LIKE '%失败%', false) AS billing_failed, \
COALESCE(l.billing_detail LIKE '%冻结%', false) AS billing_frozen, \
(l.billing_detail IS NOT NULL AND btrim(l.billing_detail) <> '') AS billing_present";

/// 进行中状态 SQL 谓词（状态筛选与日志/任务列表进行中计数共用 SSOT）
pub(crate) const SQL_LOG_PROCESSING_EXPR: &str = "l.status_code = 0 OR l.is_completed = 0";

/// 为 SQL 追加状态过滤条件：进行中 (0 或未完成)、成功 (200..399 且已完成)、失败 (错误码且剥离进行中)
pub(crate) fn push_log_status_filter(sql: &mut String, status: &str) {
    match status {
        "success" | "succeeded" => {
            sql.push_str(
                " AND l.status_code >= 200 AND l.status_code < 400 AND l.is_completed = 1",
            );
        }
        "processing" | "pending" => {
            sql.push_str(" AND (");
            sql.push_str(SQL_LOG_PROCESSING_EXPR);
            sql.push(')');
        }
        "fail" | "failed" => {
            sql.push_str(
                " AND l.status_code != 0 AND (l.status_code >= 400 OR l.status_code < 200)",
            );
        }
        _ => {}
    }
}

/// 管理端列表不选大 TEXT（依赖 RequestLog 上 `#[sqlx(default)]` → None）；展开走 `/admin/logs/{id}/detail`。
/// 计费衍生字段（退回/失败/联网次数/缓存创建）与视觉分辨率全部在 Rust 层单次解析后清空原文，消除 PG 每行 regexp_match。
pub(crate) const LOGS_LIST_SELECT: &str = "SELECT l.id, l.log_id, l.user_id, l.channel_id, l.token_id, l.model, \
         l.prompt_tokens, l.completion_tokens, l.cached_tokens, l.cost, l.latency_ms, \
         l.status_code, l.endpoint, l.error_message, l.upstream_url, l.upstream_request_id, \
         l.is_stream, l.billing_detail, \
         CASE WHEN l.action_type IN ('图片','视频','媒体工具') OR (l.action_type = '聊天' AND l.billing_features LIKE '%\"real_cached\"%') THEN l.billing_features ELSE NULL END AS billing_features, \
         l.billing_pid, l.forward_eid, l.pre_deduct_gift, COALESCE(l.team_id, 0) AS team_id, \
         COALESCE(l.voucher_count_deduct, 0)::bigint AS voucher_count_deduct, \
         l.action_type, l.is_completed, l.channel_config_id, l.task_id, l.created_at, \
         l.is_ha, l.has_video, \
         c.group_aid AS channel_group_aid, c.name AS channel_name, \
         cc.name AS sub_channel_name, cc.yid AS yid, COALESCE(NULLIF(l.model_mid, ''), md.mid) AS mid, \
         COALESCE(u.nickname, u.username) AS user_nickname, \
         NULLIF(btrim(COALESCE(u.admin_remark, '')), '') AS user_admin_remark, \
         u.user_group, ul.name AS user_level_name, u.uid AS user_uid, \
         t.name AS token_name, t.kid AS token_kid, \
         COALESCE(t.high_availability, 0)::bigint AS token_ha, \
         CASE WHEN COALESCE(t.only_playground, 0) = 1 OR (COALESCE(t.only_playground_2026, 0) = 1 AND COALESCE(t.token_type, 'standard') <> 'model_source') THEN 1::bigint ELSE 0::bigint END AS token_pg";

/// 用户端失败行提取真实映射上游模型名的 PostgreSQL 表达式（优先读永久 plugin_tag.upstream_model，严禁含 `?` 以免被 `format_query` 误转为 `$N` 占位符）
pub(crate) const SQL_UPSTREAM_MODEL_EXPR: &str = r#"COALESCE(substring(l.plugin_tag FROM '"upstream_model"[[:space:]]*:[[:space:]]*"([^"]+)"'), substring(l.upstream_req_content FROM '"model"[[:space:]]*:[[:space:]]*"([^"]+)"'), substring(l.upstream_req_content FROM '"req_key"[[:space:]]*:[[:space:]]*"([^"]+)"'), substring(l.upstream_req_content FROM '"ModelName"[[:space:]]*:[[:space:]]*"([^"]+)"'))"#;

/// 用户端列表 SELECT（白名单列：物理不查渠道/子渠道/规则 ID/HA/MID/管理员备注/真实上游地址/厂商排查 ID，彻底免除重 JOIN）
const USER_LOGS_LIST_SELECT_CORE: &str = "SELECT l.id, l.log_id, l.user_id, l.token_id, l.model, \
         l.prompt_tokens, l.completion_tokens, l.cached_tokens, l.cost, l.latency_ms, \
         l.status_code, l.endpoint, l.error_message, \
         l.is_stream, l.billing_detail, \
         CASE WHEN l.action_type IN ('图片','视频','媒体工具') THEN l.billing_features ELSE NULL END AS billing_features, \
         l.pre_deduct_gift, COALESCE(l.team_id, 0) AS team_id, \
         COALESCE(l.voucher_count_deduct, 0)::bigint AS voucher_count_deduct, \
         l.action_type, l.is_completed, l.task_id, l.created_at, l.has_video, \
         t.name AS token_name, t.kid AS token_kid, \
         COALESCE(t.high_availability, 0)::bigint AS token_ha, \
         CASE WHEN COALESCE(t.only_playground, 0) = 1 OR (COALESCE(t.only_playground_2026, 0) = 1 AND COALESCE(t.token_type, 'standard') <> 'model_source') THEN 1::bigint ELSE 0::bigint END AS token_pg, \
         (COALESCE(l.channel_id, 0) = 0) AS is_local_reject";

const USER_LOGS_LIST_SELECT_WITH_USER_COLS: &str = ", COALESCE(u.nickname, u.username) AS user_nickname, u.uid AS user_uid";

/// 用户端与管理端共用的团队标签列（显式 `::bigint` 满足 INT8 规范；严禁含 `?`）
pub(crate) const LOGS_TEAM_USER_SELECT_COLS: &str = ", \
      CASE WHEN COALESCE(l.team_id, 0) > 0 THEN NULLIF(btrim(COALESCE(ut.name, '')), '') ELSE NULL END AS team_name, \
      CASE WHEN COALESCE(l.team_id, 0) <= 0 THEN NULL WHEN l.user_id = COALESCE(ut.owner_user_id, '') THEN 'owner' ELSE 'member' END AS team_role, \
      CASE WHEN COALESCE(l.team_id, 0) > 0 AND COALESCE(ut.status, 0) = 0 THEN 1::bigint ELSE 0::bigint END AS team_disbanded, \
      CASE WHEN COALESCE(l.team_id, 0) > 0 AND l.user_id <> COALESCE(ut.owner_user_id, '') AND utm.user_id IS NULL THEN 1::bigint ELSE 0::bigint END AS team_member_left";

/// 管理端团队扩展列（补充扣费主号昵称与 UID，供后台核对团队成员调用的实际扣费主号）
pub(crate) const LOGS_TEAM_ADMIN_SELECT_COLS: &str = ", \
      CASE WHEN COALESCE(l.team_id, 0) > 0 THEN NULLIF(btrim(COALESCE(ut.name, '')), '') ELSE NULL END AS team_name, \
      CASE WHEN COALESCE(l.team_id, 0) <= 0 THEN NULL WHEN l.user_id = COALESCE(ut.owner_user_id, '') THEN 'owner' ELSE 'member' END AS team_role, \
      CASE WHEN COALESCE(l.team_id, 0) > 0 AND COALESCE(ut.status, 0) = 0 THEN 1::bigint ELSE 0::bigint END AS team_disbanded, \
      CASE WHEN COALESCE(l.team_id, 0) > 0 AND l.user_id <> COALESCE(ut.owner_user_id, '') AND utm.user_id IS NULL THEN 1::bigint ELSE 0::bigint END AS team_member_left, \
      CASE WHEN COALESCE(l.team_id, 0) > 0 THEN COALESCE(uto.nickname, uto.username) ELSE NULL END AS team_owner_nickname, \
      CASE WHEN COALESCE(l.team_id, 0) > 0 THEN uto.uid ELSE NULL END AS team_owner_uid";

fn append_default_stats_window(
    where_clause: &str,
    binds: &[String],
    tz: chrono_tz::Tz,
) -> (String, Vec<String>) {
    let mut sql = where_clause.to_string();
    let mut sb = binds.to_vec();
    let thirty_days_ago = (chrono::Utc::now().with_timezone(&tz).date_naive()
        - chrono::Duration::days(30))
    .format("%Y-%m-%d")
    .to_string();
    push_created_at_bound(&mut sql, &mut sb, &thirty_days_ago, false, tz);
    (sql, sb)
}

pub(crate) async fn lookup_user_id(
    db: &crate::db::Database,
    key: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        &db.format_query("SELECT id FROM users WHERE uid = ? OR id = ? OR username = ?"),
    )
    .bind(key)
    .bind(key)
    .bind(key)
    .fetch_optional(&db.pool)
    .await
}

/// 解析用户标识；找不到时用占位，使后续 WHERE 安全返回空集
pub(crate) async fn resolve_user_filter(
    db: &crate::db::Database,
    key: &str,
) -> Result<String, sqlx::Error> {
    Ok(lookup_user_id(db, key)
        .await?
        .unwrap_or_else(|| "NOT_FOUND_USER".to_string()))
}

pub(crate) async fn fetch_logs_count(
    db: &crate::db::Database,
    where_clause: &str,
    binds: &[String],
) -> Result<i64, sqlx::Error> {
    fetch_logs_count_for_table(db, "logs", where_clause, binds).await
}

pub(crate) async fn fetch_logs_count_for_table(
    db: &crate::db::Database,
    table_name: &str,
    where_clause: &str,
    binds: &[String],
) -> Result<i64, sqlx::Error> {
    let sql = db.format_query(&format!("SELECT COUNT(*)::bigint FROM {table_name} l{where_clause}"));
    let mut q = sqlx::query_scalar::<_, i64>(&sql);
    for v in binds {
        q = q.bind(v);
    }
    q.fetch_one(&db.pool).await
}


/// 单次聚合同时返回总条数与进行中条数（任务列表复用，与状态筛选同源，零额外扫描）
pub(crate) async fn fetch_logs_count_and_processing(
    db: &crate::db::Database,
    where_clause: &str,
    binds: &[String],
) -> Result<(i64, i64), sqlx::Error> {
    let sql = db.format_query(&format!(
        "SELECT COUNT(*)::bigint, \
         COUNT(CASE WHEN {SQL_LOG_PROCESSING_EXPR} THEN 1 END)::bigint \
         FROM logs l{where_clause}"
    ));
    let mut q = sqlx::query_as::<_, (i64, i64)>(&sql);
    for v in binds {
        q = q.bind(v);
    }
    q.fetch_one(&db.pool).await
}

/// COUNT + 汇总一次扫描（条件相同时替代并行两次全表聚合）
pub(crate) async fn fetch_logs_count_and_stats(
    db: &crate::db::Database,
    where_clause: &str,
    binds: &[String],
) -> Result<PagedLogStats, sqlx::Error> {
    fetch_logs_count_and_stats_for_table(db, "logs", where_clause, binds).await
}

pub(crate) async fn fetch_logs_count_and_stats_for_table(
    db: &crate::db::Database,
    table_name: &str,
    where_clause: &str,
    binds: &[String],
) -> Result<PagedLogStats, sqlx::Error> {
    let sql = db.format_query(&format!(
        "SELECT COUNT(*)::bigint AS total, \
         COALESCE(SUM(l.cost), 0.0)::float8 AS total_cost, \
         COUNT(CASE WHEN l.status_code >= 200 AND l.status_code < 400 AND l.is_completed = 1 THEN 1 END)::bigint AS success_count, \
         COUNT(CASE WHEN l.status_code != 0 AND (l.status_code >= 400 OR l.status_code < 200) THEN 1 END)::bigint AS fail_count, \
         COUNT(CASE WHEN {SQL_LOG_PROCESSING_EXPR} THEN 1 END)::bigint AS processing_count, \
         COALESCE(SUM(GREATEST(LEAST(COALESCE(l.cost, 0.0), COALESCE(l.pre_deduct_gift, 0.0)), 0.0)), 0.0)::float8 AS total_gift_cost, \
         COALESCE(SUM(l.prompt_tokens), 0)::bigint AS total_prompt_tokens, \
         COALESCE(SUM(l.completion_tokens), 0)::bigint AS total_completion_tokens, \
         COALESCE(SUM(CASE WHEN l.has_video = 1 THEN l.completion_tokens ELSE 0 END), 0)::bigint AS total_with_video_tokens \
         FROM {table_name} l{where_clause}"
    ));
    let mut q = sqlx::query_as::<_, PagedLogStats>(&sql);
    for v in binds {
        q = q.bind(v);
    }
    q.fetch_one(&db.pool).await
}

#[derive(serde::Deserialize, Default)]
struct LogBillingResolutionFeatures {
    #[serde(default)]
    resolution: Option<String>,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    output_image_sizes: Vec<String>,
}

#[derive(serde::Deserialize)]
struct LogRealCachedFeature {
    #[serde(default)]
    real_cached: Option<i64>,
}

/// 仅管理端：从 `billing_features` 提取聊天缓存控制压低前的上游真实读缓（未触发返回 None）
fn parse_real_cached(billing_features_json: &str) -> Option<i64> {
    if !billing_features_json.contains("\"real_cached\"") {
        return None;
    }
    serde_json::from_str::<LogRealCachedFeature>(billing_features_json)
        .ok()?
        .real_cached
}

/// 从视觉日志的 `billing_features` 提取列表展示分辨率：
/// - 视频（`视频` 或非 image 媒体工具）：返回生成视频分辨率（如 `720p`/`1080p`），并将像素 `size` 误归档为 `1k`/`2k` 的情况按视频像素面积修正；
/// - 图片（`图片` 或 image 媒体工具）：优先返回实际输出像素尺寸（`output_image_sizes` 去重，其次 `size`），无像素尺寸时回退分辨率档位（如 `1k`/`2k`/`4k`）。
pub(crate) fn parse_vision_resolution(
    action_type: Option<&str>,
    endpoint: &str,
    billing_features_json: &str,
) -> Option<String> {
    let raw = billing_features_json.trim();
    if raw.is_empty() {
        return None;
    }
    let is_video = action_type == Some("视频")
        || (action_type == Some("媒体工具") && !endpoint.contains("image"));
    let is_image = action_type == Some("图片")
        || (action_type == Some("媒体工具") && endpoint.contains("image"));
    if !is_video && !is_image {
        return None;
    }
    let feat: LogBillingResolutionFeatures = serde_json::from_str(raw).ok()?;
    let clean = |s: Option<&str>| -> Option<String> {
        s.map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    if is_video {
        return crate::relay::pricing::tokens::seedance2_request_resolution(
            feat.resolution.as_deref(),
            feat.size.as_deref(),
        )
        .or_else(|| clean(feat.size.as_deref()));
    }
    let mut unique_sizes: Vec<String> = Vec::new();
    for s in &feat.output_image_sizes {
        let trimmed = s.trim();
        if !trimmed.is_empty()
            && !trimmed.contains(':')
            && !unique_sizes.iter().any(|x| x == trimmed)
        {
            unique_sizes.push(trimmed.to_string());
        }
    }
    if !unique_sizes.is_empty() {
        return Some(unique_sizes.join(", "));
    }
    clean(feat.size.as_deref())
        .filter(|s| !s.contains(':'))
        .or_else(|| clean(feat.resolution.as_deref()))
}

pub(crate) async fn fetch_logs_list_rows(
    db: &crate::db::Database,
    data_sql: &str,
    binds: &[String],
) -> Result<Vec<RequestLog>, sqlx::Error> {
    let mut q = sqlx::query_as::<_, RequestLog>(data_sql);
    for v in binds {
        q = q.bind(v);
    }
    let mut rows = q.fetch_all(&db.pool).await?;
    // 计费标记（退回/失败/联网次数/缓存创建）与视觉分辨率在 Rust 层单趟解析后清空原文，列表不下发 billing_detail / billing_features
    for r in &mut rows {
        let review_reason = crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON;
        r.settlement_review = r.status_code == 0 && r.is_completed == 0
            && r.error_message.as_deref().is_some_and(|reason| {
                reason.strip_prefix(review_reason).is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('：'))
            });
        if let Some(d) = r.billing_detail.take() {
            let (refunded, failed, web_search, cache_creation) = parse_billing_detail_metrics(&d);
            r.billing_refunded = refunded;
            r.billing_failed = failed;
            r.billing_web_search = web_search;
            r.billing_cache_creation = cache_creation;
        }
        if let Some(bf) = r.billing_features.take() {
            if r.action_type.as_deref() == Some("聊天") {
                r.real_cached_tokens = parse_real_cached(&bf);
            } else {
                r.billing_resolution =
                    parse_vision_resolution(r.action_type.as_deref(), &r.endpoint, &bf);
            }
        }
    }
    Ok(rows)
}

async fn fetch_user_logs_list_rows(
    db: &crate::db::Database,
    data_sql: &str,
    binds: &[String],
) -> Result<Vec<UserRequestLog>, sqlx::Error> {
    let mut q = sqlx::query_as::<_, UserRequestLog>(data_sql);
    for v in binds {
        q = q.bind(v);
    }
    let mut rows = q.fetch_all(&db.pool).await?;
    for r in &mut rows {
        if let Some(d) = r.billing_detail.take() {
            let (refunded, failed, web_search, cache_creation) = parse_billing_detail_metrics(&d);
            r.billing_refunded = refunded;
            r.billing_failed = failed;
            r.billing_web_search = web_search;
            r.billing_cache_creation = cache_creation;
        }
        if let Some(bf) = r.billing_features.take() {
            r.billing_resolution =
                parse_vision_resolution(r.action_type.as_deref(), &r.endpoint, &bf);
        }
        sanitize_user_request_log(r);
    }
    Ok(rows)
}

/// 校验 target_uuid 是否为 viewer_id 的直推/营销团队下级（用户端列表与详情共用）
pub(crate) async fn is_referral_subordinate(
    db: &crate::db::Database,
    viewer_id: &str,
    target_uuid: &str,
) -> Result<bool, sqlx::Error> {
    let my_uid: Option<String> =
        sqlx::query_scalar(&db.format_query("SELECT uid FROM users WHERE id = ?"))
            .bind(viewer_id)
            .fetch_optional(&db.pool)
            .await?;
    let my_uid = my_uid.unwrap_or_default();
    sqlx::query_scalar(&db.format_query(
        r#"SELECT EXISTS(
            SELECT 1 FROM users u
            WHERE u.id = ? AND (
                u.referred_by = ? OR u.referred_by = ?
                OR EXISTS (
                    SELECT 1 FROM marketing_team_leaders tl
                    JOIN marketing_team_members tm ON tl.team_id = tm.team_id
                    JOIN users mu ON mu.id = tm.user_id
                    WHERE tl.user_id = ?
                      AND (u.referred_by = tm.user_id OR u.referred_by = mu.uid)
                )
            )
        )"#,
    ))
    .bind(target_uuid)
    .bind(viewer_id)
    .bind(&my_uid)
    .bind(viewer_id)
    .fetch_one(&db.pool)
    .await
}

async fn resolve_referral_target_user(
    db: &crate::db::Database,
    viewer_id: &str,
    target_key: Option<&str>,
) -> Result<Option<String>, sqlx::Error> {
    let Some(key) = target_key.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let Some(target_uuid) = lookup_user_id(db, key).await? else {
        return Ok(None);
    };
    if is_referral_subordinate(db, viewer_id, &target_uuid).await? {
        Ok(Some(target_uuid))
    } else {
        Ok(None)
    }
}

/// 日志分页 + 统计汇总上下文（管理端 / 用户端共用）
struct PagedLogCtx {
    page: i64,
    known_total: Option<i64>,
    has_start_date: bool,
    tz: chrono_tz::Tz,
}

/// 日志分页 + 统计汇总结果（管理端 / 用户端 / 归档共用，消除重复的翻页/首屏并发编排）
#[derive(Debug, Default, sqlx::FromRow)]
pub(crate) struct PagedLogStats {
    pub(crate) total: i64,
    pub(crate) total_cost: f64,
    pub(crate) success_count: i64,
    pub(crate) fail_count: i64,
    pub(crate) processing_count: i64,
    pub(crate) total_gift_cost: f64,
    pub(crate) total_prompt_tokens: i64,
    pub(crate) total_completion_tokens: i64,
    pub(crate) total_with_video_tokens: i64,
}

impl PagedLogStats {
    pub(crate) fn into_response<T>(self, data: Vec<T>, allow_details: bool) -> LogListResponse<T> {
        LogListResponse {
            data,
            total: self.total,
            allow_details,
            total_cost: self.total_cost,
            success_count: self.success_count,
            fail_count: self.fail_count,
            processing_count: self.processing_count,
            total_tokens: self.total_prompt_tokens.saturating_add(self.total_completion_tokens),
            total_prompt_tokens: self.total_prompt_tokens,
            total_completion_tokens: self.total_completion_tokens,
            total_with_video_tokens: (self.total_with_video_tokens > 0)
                .then_some(self.total_with_video_tokens),
            total_system_cost: Some(self.total_cost - self.total_gift_cost),
            total_gift_cost: Some(self.total_gift_cost),
            has_tax_rules: None,
            available_tax_rates: None,
        }
    }
}

async fn run_paged_logs_and_stats<T, F>(
    db: &crate::db::Database,
    ctx: PagedLogCtx,
    where_clause: &str,
    binds: &[String],
    fetch_rows: F,
) -> Result<(Vec<T>, PagedLogStats), sqlx::Error>
where
    F: std::future::Future<Output = Result<Vec<T>, sqlx::Error>>,
{
    // 翻页（page > 1）跳过全表聚合扫描，仅查当前页数据，耗时降至毫秒级；首屏 page=1 才跑 COUNT 与汇总
    if ctx.page > 1 {
        return Ok((
            fetch_rows.await?,
            PagedLogStats {
                total: ctx.known_total.unwrap_or(-1),
                ..Default::default()
            },
        ));
    }

    // 无 start_date 时汇总默认近 30 个站点自然日，避免全历史扫描
    if ctx.has_start_date {
        let (agg_res, rows_res) =
            tokio::join!(fetch_logs_count_and_stats(db, where_clause, binds), fetch_rows);
        Ok((rows_res?, agg_res?))
    } else {
        let (stats_where, stats_binds) = append_default_stats_window(where_clause, binds, ctx.tz);
        let (total_res, rows_res, mut stats) = tokio::join!(
            fetch_logs_count(db, where_clause, binds),
            fetch_rows,
            async { fetch_logs_count_and_stats(db, &stats_where, &stats_binds).await.unwrap_or_default() },
        );
        stats.total = total_res?;
        Ok((rows_res?, stats))
    }
}

/// 日志大表在线分页最大偏移量上限（前 20,000 条），防止百万级深 OFFSET 扫穿索引与缓冲池。
pub(crate) const MAX_LOG_PAGE_OFFSET: i64 = 20_000;

/// 统一收敛日志列表分页参数 `(page, per_page, offset)` 并拦截深 OFFSET。
pub(crate) fn resolve_log_pagination(
    page: Option<i64>,
    per_page: Option<i64>,
) -> AppResult<(i64, i64, i64)> {
    let page = page.unwrap_or(1).max(1);
    let per_page = per_page.unwrap_or(20).clamp(1, 100);
    let offset = page.saturating_sub(1).saturating_mul(per_page);
    if offset >= MAX_LOG_PAGE_OFFSET {
        return Err(AppError::BadRequest(
            "仅支持在线翻阅前 20,000 条日志记录，更早的数据请缩小时间范围筛选或使用导出功能".into(),
        ));
    }
    Ok((page, per_page, offset))
}

pub(crate) async fn lock_log_admin_view<'a>(state: &'a AppState, claims: &auth::Claims, perm_key: &str) -> AppResult<(bool, bool, Option<sqlx::Transaction<'a, sqlx::Postgres>>)> {
    if claims.role != "admin" { return Ok((false, false, None)); }
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    let active: Option<(Option<i64>,)> = sqlx::query_as("SELECT admin_group_id FROM users WHERE id = $1 AND role = 'admin' AND is_active = 1 FOR SHARE")
        .bind(&claims.sub).fetch_optional(&mut *tx).await?;
    let Some((group,)) = active else { return Err(AppError::Forbidden("需要有效的管理员权限".into())); };
    let allowed = if let Some(group) = group {
        let permissions: Option<Option<String>> = sqlx::query_scalar("SELECT permissions FROM admin_groups WHERE id = $1 FOR SHARE")
            .bind(group).fetch_optional(&mut *tx).await?;
        permissions.is_some_and(|raw| crate::admin_permission::policy_allows_view(raw.as_deref(), perm_key))
    } else { true };
    if allowed { Ok((true, group.is_none(), Some(tx))) } else { tx.commit().await?; Ok((false, false, None)) }
}

/// 管理端日志列表（挂载于 admin_routes，自带 admin_middleware 物理隔离）
pub async fn admin_list_logs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<LogQuery>,
) -> AppResult<Json<LogListResponse>> {
    let (page, per_page, offset) = resolve_log_pagination(query.page, query.per_page)?;

    let rate_key = format!("admin_logs:{}", claims.sub);
    if !state.rate_limiter.check_heavy_query(&rate_key, 120) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }

    let mut q = query.clone();
    let user_filter_key = q.user_id.as_deref().filter(|&u| u != "unknown");
    let model_filter_key = q.model.as_deref();

    // 前置并发：权限上下文 + 管理端时区 + 用户反查 + 模型 MID 解析 + 计费规则 TAX 快照，一次 RTT 完成
    let (ctx_res, tz_res, resolved_uid_res, resolved_model_res, tax_snap_res) = tokio::join!(
        crate::admin_permission::load_admin_context(&state, &claims.sub),
        request_timedisplay_scoped(&state.db, true, &claims.sub, &headers),
        async {
            match user_filter_key {
                Some(u) => Ok::<_, sqlx::Error>(Some(resolve_user_filter(&state.db, u).await?)),
                None => Ok(None),
            }
        },
        async {
            match model_filter_key {
                Some(m) => resolve_admin_model_filter(&state.db, m).await,
                None => Ok(None),
            }
        },
        load_billing_tax_snapshot(&state.db),
    );

    let ctx = ctx_res?;
    if !crate::admin_permission::can_view(&ctx, "logs.usage|logs.requests") {
        return Err(AppError::Forbidden("无日志查看权限".to_string()));
    }
    let tz = tz_res?;
    if let Some(uid) = resolved_uid_res? {
        q.user_id = Some(uid);
    }
    let resolved_model = resolved_model_res?;
    let tax_snap = tax_snap_res?;
    let resolved_tax = resolve_billing_tax_filter(&tax_snap.map, q.tax_mode.as_deref(), q.tax_rate);

    let (where_clause, binds) =
        build_admin_log_where(&q, tz, resolved_model.as_ref(), resolved_tax.as_ref());
    let data_sql = state.db.format_query(&deferred_join_page_sql(
        &format!("{LOGS_LIST_SELECT}{LOGS_TEAM_ADMIN_SELECT_COLS}"),
        &format!("{LOGS_LIST_JOINS}{LOGS_TEAM_ADMIN_JOINS}{LOGS_MODEL_MID_JOIN}"),
        &where_clause,
        per_page,
        offset,
    ));

    let (mut logs, st) = run_paged_logs_and_stats(
        &state.db,
        PagedLogCtx {
            page,
            known_total: query.known_total,
            has_start_date: query.start_date.is_some(),
            tz,
        },
        &where_clause,
        &binds,
        fetch_logs_list_rows(&state.db, &data_sql, &binds),
    )
    .await?;

    let (usage, _, mut guard) = lock_log_admin_view(&state, &claims, "logs.usage").await?;
    if !usage {
        let (_, _, req_guard) = lock_log_admin_view(&state, &claims, "logs.requests").await?;
        guard = req_guard;
    }
    let Some(guard) = guard else { return Err(AppError::Forbidden("无日志查看权限".into())); };
    guard.commit().await?;

    if !tax_snap.map.is_empty() {
        for log in &mut logs {
            if let Some(tax) = log
                .billing_pid
                .as_deref()
                .and_then(|pid| tax_snap.map.get(pid))
            {
                log.billing_tax_mode = Some(tax.mode.clone());
                log.billing_tax_rate = tax.rate;
            }
        }
    }

    let mut resp = st.into_response(logs, true);
    resp.has_tax_rules = Some(!tax_snap.map.is_empty());
    if !tax_snap.map.is_empty() {
        resp.available_tax_rates = Some(tax_snap.available_rates.clone());
    }
    Ok(Json(resp))
}

/// 纯用户端日志列表（白名单 UserLogQuery / UserRequestLog，无管理端分支与重 JOIN）
pub async fn user_list_logs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<UserLogQuery>,
) -> AppResult<Json<UserLogListResponse>> {
    let (page, per_page, offset) = resolve_log_pagination(query.page, query.per_page)?;

    // 频控：单个用户每分钟最多 30 次日志查询
    let rate_key = format!("user_logs:{}", claims.sub);
    if !state.rate_limiter.check_heavy_query(&rate_key, 30) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }

    // 前置并发：个人时区 + 团队视图 + 详情查看权限 + 可选推广下级校验，压缩为 1 轮 RTT
    let referral_query_uid = if claims.team_view_scope().is_some() {
        None
    } else {
        query.user_id.as_deref()
    };
    let (tz_res, team_res, allow_details_res, referral_res) = tokio::join!(
        request_timedisplay_scoped(&state.db, false, &claims.sub, &headers),
        crate::api::user_teams::log_view_for_claims(&state, &claims),
        user_allow_view_log_details(&state.db, &claims.sub),
        resolve_referral_target_user(&state.db, &claims.sub, referral_query_uid),
    );

    let tz = tz_res?;
    let team_view = team_res?;
    let allow_details = allow_details_res?;
    let referral_target = referral_res?;

    let (where_clause, binds) = build_user_log_where(
        &claims.sub,
        &query,
        referral_target.as_deref(),
        tz,
        Some(&team_view),
    );

    // 个人默认视图仅点查 api_tokens；团队空间视图或推广下级视图按需 JOIN users 与团队归属信息
    let need_user_join = referral_target.is_some() || team_view.team_id > 0;
    let upstream_model_col = format!(
        ", CASE WHEN l.is_completed = 1 AND l.status_code <> 200 AND l.error_message IS NOT NULL THEN {SQL_UPSTREAM_MODEL_EXPR} ELSE NULL END AS upstream_model"
    );
    let (select_sql, joins_sql) = if need_user_join {
        (
            format!(
                "{USER_LOGS_LIST_SELECT_CORE}{upstream_model_col}{USER_LOGS_LIST_SELECT_WITH_USER_COLS}{LOGS_TEAM_USER_SELECT_COLS}"
            ),
            format!("{USER_LOGS_LIST_JOINS_WITH_USER}{LOGS_TEAM_USER_JOINS}"),
        )
    } else {
        (
            format!("{USER_LOGS_LIST_SELECT_CORE}{upstream_model_col}"),
            USER_LOGS_LIST_JOINS_SELF.to_string(),
        )
    };

    let data_sql = state.db.format_query(&deferred_join_page_sql(
        &select_sql,
        &joins_sql,
        &where_clause,
        per_page,
        offset,
    ));

    let (logs, st) = run_paged_logs_and_stats(
        &state.db,
        PagedLogCtx {
            page,
            known_total: query.known_total,
            has_start_date: query.start_date.is_some(),
            tz,
        },
        &where_clause,
        &binds,
        fetch_user_logs_list_rows(&state.db, &data_sql, &binds),
    )
    .await?;

    Ok(Json(st.into_response(logs, allow_details)))
}

/// 用户端失败日志详情 `response_content` 脱敏：同步与异步统一复用 `redact_user_error_message`，
/// 保留平台本地拒单提示，屏蔽上游鉴权/欠费/封装/存储桶等内部诊断信息。
fn sanitize_user_detail_error_response(
    is_local_reject: bool,
    status_code: i64,
    billing_detail: Option<&str>,
    task_id: Option<&str>,
    endpoint: Option<&str>,
    action_type: Option<&str>,
    resp: &str,
) -> String {
    let billing_refunded = billing_detail.is_some_and(|d| d.contains("退回"));
    let local_reject =
        is_platform_local_reject(is_local_reject, status_code, billing_refunded, task_id);
    let wrap_plain_error = |msg: &str, code: Option<u16>| -> String {
        if let Some(tid) = task_id.filter(|t| !t.is_empty()) {
            let ep = endpoint.unwrap_or("");
            let clean_ep = ep.split(['|', '?']).next().unwrap_or("");
            let cat = action_type.filter(|c| !c.is_empty()).unwrap_or("视频");
            let q_path = crate::relay::forward::to_official_query_path(clean_ep, tid);
            crate::relay::response_formatter::format_async_task_failed(&q_path, cat, tid, msg, code)
        } else {
            serde_json::json!({
                "error": { "message": msg, "type": "upstream_error" }
            })
            .to_string()
        }
    };
    #[cfg(feature = "commercial_plugins")]
    if !local_reject {
        if let Some(rw) = crate::api::plugins::error_mapping::rewrite_relay_payload_only(resp) {
            let clean = crate::relay::proxy::sanitize_error_message(&rw.text);
            let t = resp.trim();
            return if t.starts_with('{') || t.starts_with('[') {
                clean
            } else {
                wrap_plain_error(&clean, rw.status_code.or(Some(502)))
            };
        }
    }
    let err = crate::relay::proxy::extract_error_message(resp);
    let hits_internal = (crate::relay::proxy::redact_user_error_message(&err) == "生成失败"
        && err.trim() != "生成失败")
        || (crate::relay::proxy::redact_user_error_message(resp) == "生成失败"
            && resp.trim() != "生成失败");
    if !local_reject && hits_internal {
        wrap_plain_error("Generation failed", Some(502))
    } else {
        crate::relay::proxy::sanitize_error_message(resp)
    }
}

/// 详情公共规范化：火山方舟 POST 响应仅留 id；普通非级联任务 response_content 的 model 对齐请求模型。
fn normalize_detail_common(
    upstream_url: Option<&str>,
    raw_plugin_tag: Option<&str>,
    model: &str,
    post_response: &mut Option<String>,
    response_content: &mut Option<String>,
) {
    // 火山方舟标准：上游为 /api/v3/contents/generations/tasks 时，校验 POST 提交响应仅保留 id
    if upstream_url.is_some_and(|u| u.contains("/api/v3/contents/generations/tasks")) {
        if let Some(ref mut post) = post_response {
            if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(post) {
                if let Some(s1) = v.get_mut("stage1") {
                    let tid = crate::relay::response_formatter::extract_async_task_id(s1);
                    if !tid.is_empty() {
                        *s1 = serde_json::json!({ "id": tid });
                        *post = v.to_string();
                    }
                } else {
                    let tid = crate::relay::response_formatter::extract_async_task_id(&v);
                    if !tid.is_empty() {
                        *post = serde_json::json!({ "id": tid }).to_string();
                    }
                }
            }
        }
    }

    // 普通非级联任务：若 response_content 包含 model 根字段，将其覆写回请求的 row.model
    let has_cascade = raw_plugin_tag
        .map(|t| t.contains("\"cascade\""))
        .unwrap_or(false);
    if !has_cascade && !model.is_empty() {
        if let Some(ref mut resp) = response_content {
            crate::relay::response_formatter::json_root_set(
                resp,
                "model",
                &serde_json::json!(model).to_string(),
            );
        }
    }
}

/// 管理端日志详情（挂载于 admin_routes，保留完整上游出参、厂商排查 ID、原始计费明细与完整 plugin_tag）
pub async fn admin_get_log_detail(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<LogDetailContent>> {
    #[derive(sqlx::FromRow)]
    struct AdminDetailRow {
        model: String,
        upstream_url: Option<String>,
        #[sqlx(default)]
        upstream_request_id: Option<String>,
        request_content: Option<String>,
        response_content: Option<String>,
        post_response: Option<String>,
        #[sqlx(default)]
        upstream_req_content: Option<String>,
        billing_detail: Option<String>,
        plugin_tag: Option<String>,
    }

    let detail_sql = state.db.format_query(
        "SELECT model, upstream_url, upstream_request_id, request_content, response_content, post_response, \
         upstream_req_content, billing_detail, plugin_tag \
         FROM logs WHERE id = ?",
    );
    let (usage, _, mut guard) = lock_log_admin_view(&state, &claims, "logs.usage").await?;
    let mut task_only = false;
    if !usage {
        let (_, _, request_guard) = lock_log_admin_view(&state, &claims, "logs.requests").await?;
        guard = request_guard;
        if guard.is_none() {
            let (tasks, _, task_guard) = lock_log_admin_view(&state, &claims, "logs.tasks").await?;
            guard = task_guard;
            task_only = tasks;
        }
    }
    let Some(mut guard) = guard else {
        return Err(AppError::Forbidden("无日志查看权限".to_string()));
    };
    let detail_sql = if task_only {
        format!("{detail_sql} AND (status_code = 200 OR COALESCE(task_id, '') <> '' OR is_completed = 0)")
    } else { detail_sql };
    let row = sqlx::query_as::<_, AdminDetailRow>(&detail_sql)
        .bind(id)
        .fetch_optional(&mut *guard)
        .await?
        .ok_or_else(|| AppError::BadRequest("日志记录不存在".to_string()))?;
    guard.commit().await?;

    let mut detail = LogDetailContent {
        id,
        request_content: row.request_content.filter(|_| !crate::relay::proxy::tag_has_temp_req_context(row.plugin_tag.as_deref())),
        response_content: row.response_content,
        post_response: row.post_response,
        upstream_req_content: row.upstream_req_content,
        billing_detail: row.billing_detail,
        upstream_request_id: row.upstream_request_id,
        plugin_tag: row.plugin_tag,
    };

    normalize_detail_common(
        row.upstream_url.as_deref(),
        detail.plugin_tag.as_deref(),
        &row.model,
        &mut detail.post_response,
        &mut detail.response_content,
    );

    for text in [
        detail.response_content.as_deref(),
        detail.post_response.as_deref(),
        detail.request_content.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        state.download_signer.record_urls_from_text(&claims.sub, text);
    }

    Ok(Json(detail))
}

/// 纯用户端日志详情（白名单 UserLogDetailContent：不查 upstream_req_content / upstream_request_id，支持本人/团队全员视图/推广下级）
pub async fn user_get_log_detail(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<UserLogDetailContent>> {
    #[derive(sqlx::FromRow)]
    struct UserDetailRow {
        user_id: String,
        #[sqlx(default)]
        team_id: i64,
        status_code: i64,
        is_completed: i64,
        #[sqlx(default)]
        is_local_reject: bool,
        task_id: Option<String>,
        model: String,
        endpoint: Option<String>,
        action_type: Option<String>,
        upstream_url: Option<String>,
        request_content: Option<String>,
        response_content: Option<String>,
        post_response: Option<String>,
        billing_detail: Option<String>,
        #[sqlx(default)]
        billing_features: Option<String>,
        /// 仅失败行在服务端抽取真实映射模型用于错误文本还原，绝不写入返回体
        #[sqlx(default)]
        upstream_model: Option<String>,
        plugin_tag: Option<String>,
    }

    let user_detail_sql = {
        #[cfg(feature = "commercial_plugins")]
        { format!("WITH detail_source AS (SELECT l.*, (l.merchant_id <> 0 OR COALESCE(u.merchant_id, 0) <> 0 OR (l.mc_quota_reservation_version <> 0 OR l.mc_image_ref_conflict <> 0) \
                 OR COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) \
                 OR EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = l.id) \
                 OR EXISTS (SELECT 1 FROM mc_profit_events e WHERE e.source_log_id = l.id) \
                 OR EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = l.id AND o.user_id = l.user_id)) AS merchant_evidence \
             FROM logs l LEFT JOIN users u ON u.id = l.user_id WHERE l.id = ?) \
         SELECT user_id, COALESCE(team_id, 0)::bigint AS team_id, status_code, is_completed, (COALESCE(l.channel_id, 0) = 0) AS is_local_reject, task_id, model, endpoint, action_type, upstream_url, request_content, \
             CASE WHEN merchant_evidence AND is_completed != 1 THEN NULL ELSE response_content END AS response_content, \
             CASE WHEN merchant_evidence AND is_completed != 1 THEN NULL ELSE post_response END AS post_response, \
             billing_detail, billing_features, CASE WHEN l.status_code <> 200 THEN {SQL_UPSTREAM_MODEL_EXPR} ELSE NULL END AS upstream_model, plugin_tag FROM detail_source l") }
        #[cfg(not(feature = "commercial_plugins"))]
        { format!("SELECT user_id, COALESCE(team_id, 0)::bigint AS team_id, status_code, is_completed, (COALESCE(l.channel_id, 0) = 0) AS is_local_reject, task_id, model, endpoint, action_type, upstream_url, request_content, \
             CASE WHEN merchant_id != 0 AND is_completed != 1 THEN NULL ELSE response_content END AS response_content, \
             CASE WHEN merchant_id != 0 AND is_completed != 1 THEN NULL ELSE post_response END AS post_response, \
             billing_detail, billing_features, CASE WHEN l.status_code <> 200 THEN {SQL_UPSTREAM_MODEL_EXPR} ELSE NULL END AS upstream_model, plugin_tag FROM logs l WHERE id = ?") }
    };
    let detail_sql = state.db.format_query(&user_detail_sql);
    let (row_res, allow_details_res) = tokio::join!(
        sqlx::query_as::<_, UserDetailRow>(&detail_sql)
            .bind(id)
            .fetch_optional(&state.db.pool),
        user_allow_view_log_details(&state.db, &claims.sub),
    );

    let row = row_res?.ok_or_else(|| AppError::BadRequest("日志记录不存在".to_string()))?;

    // 团队创建者「查看成员空间」只读视角：严格限定仅可查看该成员在当前团队下的日志详情，隔离成员个人及其他团队日志
    if let Some((view_team_id, _)) = claims.team_view_scope() {
        if row.user_id != claims.sub || row.team_id != view_team_id {
            return Err(AppError::Forbidden("无权查看此日志详情".to_string()));
        }
    } else if row.user_id != claims.sub {
        // 归属校验：本人 → 团队创建者全员视图 → 推广下级；三者皆不满足则 403
        let team_ok = if row.team_id > 0 {
            let view = crate::api::user_teams::log_view(&state, &claims.sub).await?;
            view.see_all && view.team_id == row.team_id
        } else {
            false
        };
        if !team_ok && !is_referral_subordinate(&state.db, &claims.sub, &row.user_id).await? {
            return Err(AppError::Forbidden("无权查看此日志详情".to_string()));
        }
    }

    if !allow_details_res? {
        return Ok(Json(UserLogDetailContent {
            id,
            request_content: None,
            response_content: None,
            post_response: None,
            billing_detail: None,
            plugin_tag: None,
        }));
    }

    let raw_plugin_tag = row.plugin_tag;
    let mut plugin_tag = raw_plugin_tag.clone();
    project_plugin_tag_for_user(&mut plugin_tag);

    let mut detail = UserLogDetailContent {
        id,
        request_content: row.request_content.filter(|_| !crate::relay::proxy::tag_has_temp_req_context(raw_plugin_tag.as_deref())),
        response_content: row.response_content,
        post_response: row.post_response,
        billing_detail: row.billing_detail,
        plugin_tag,
    };

    normalize_detail_common(
        row.upstream_url.as_deref(),
        raw_plugin_tag.as_deref(),
        &row.model,
        &mut detail.post_response,
        &mut detail.response_content,
    );

    // 1. 级联脱敏须用原始 plugin_tag（含 cascade）；对外返回已白名单投影
    cascade_sanitize_for_user(
        &mut detail.response_content,
        &mut detail.post_response,
        raw_plugin_tag.as_deref(),
        row.is_completed == 1,
        row.task_id.as_deref().unwrap_or(""),
        &row.model,
        row.status_code,
    );
    if row.status_code != 200 {
        for (slot, tid) in [
            (&mut detail.response_content, row.task_id.as_deref()),
            (&mut detail.post_response, None),
        ] {
            if let Some(ref resp) = *slot {
                let sanitized = sanitize_user_detail_error_response(
                    row.is_local_reject,
                    row.status_code,
                    detail.billing_detail.as_deref(),
                    tid,
                    row.endpoint.as_deref(),
                    row.action_type.as_deref(),
                    resp,
                );
                *slot = Some(crate::relay::proxy::replace_upstream_model_in_error(
                    &sanitized,
                    &row.model,
                    row.upstream_model.as_deref(),
                ));
            }
        }
    }
    if let Some(ref mut bd) = detail.billing_detail {
        strip_model_mapping_from_billing_detail(bd);
    }

    // 2. 仅媒体/异步任务按请求路径规范化响应格式（先 OpenAI 归一化，再包装官方信封，与 API 出口流水线一致）；
    //    聊天、音频、向量、排序等同步响应在出口不经 apply_format，此处直接原样返回。
    let ep = row.endpoint.as_deref().unwrap_or("");
    let clean_ep = ep.split(['|', '?']).next().unwrap_or("");
    let is_async =
        detail.post_response.is_some() || row.task_id.as_deref().is_some_and(|t| !t.is_empty());
    let cat = match row
        .action_type
        .as_deref()
        .filter(|c| !c.is_empty())
        .or_else(|| crate::relay::proxy::action_type_from_path(clean_ep))
    {
        Some(c) if c.contains("图") || c.contains("视频") || c == "媒体工具" || c == "3D" => {
            if c == "媒体工具" && clean_ep.contains("image") {
                "图片"
            } else {
                c
            }
        }
        _ if is_async => {
            if clean_ep.contains("/3d/") {
                "3D"
            } else if clean_ep.contains("video") {
                "视频"
            } else {
                "图片"
            }
        }
        _ => {
            for text in [
                detail.response_content.as_deref(),
                detail.post_response.as_deref(),
                detail.request_content.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                state.download_signer.record_urls_from_text(&claims.sub, text);
            }
            return Ok(Json(detail));
        }
    };
    let req_str = detail.request_content.as_deref().unwrap_or("");

    let finalize_detail = |dst: &mut String, formatted: String, path: &str, bf: &str| {
        let out = if cat == "3D" {
            formatted
        } else {
            let wrapped = crate::relay::forward::wrap_official_client(
                path, &formatted, &row.model, req_str, bf,
            );
            if wrapped.is_empty() {
                return;
            }
            crate::relay::forward::normalize_origin_video_url(wrapped)
        };
        if !out.is_empty() {
            *dst = out;
        }
    };
    if let Some(ref mut post) = detail.post_response {
        let formatted =
            crate::relay::response_formatter::apply_format(clean_ep, cat, post, false, None);
        finalize_detail(post, formatted, clean_ep, "");
    }
    if let Some(ref mut resp) = detail.response_content {
        let formatted = crate::relay::response_formatter::apply_format(
            clean_ep,
            cat,
            resp,
            is_async,
            row.task_id.as_deref(),
        );
        let query_path = if is_async && cat != "3D" {
            crate::relay::forward::to_official_query_path(
                clean_ep,
                row.task_id.as_deref().unwrap_or(""),
            )
        } else {
            clean_ep.to_string()
        };
        finalize_detail(
            resp,
            formatted,
            &query_path,
            row.billing_features.as_deref().unwrap_or(""),
        );
    }

    for text in [
        detail.response_content.as_deref(),
        detail.post_response.as_deref(),
        detail.request_content.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        state.download_signer.record_urls_from_text(&claims.sub, text);
    }

    Ok(Json(detail))
}

const EXPORT_LIMIT: i64 = 100_000;

/// 热表与归档日志共用的统一导出列定义（SSOT：(key, header)，顺序与前端 `LOG_EXPORT_FIELDS` 1:1 对齐）。
pub(crate) const LOG_EXPORT_COLUMNS: &[(&str, &str)] = &[
    ("created_at", "时间"),
    ("log_id", "日志ID"),
    ("task_id", "任务ID"),
    ("upstream_request_id", "厂商排查ID"),
    ("id", "ID"),
    ("channel_group_aid", "渠道AID"),
    ("channel_name", "渠道名称"),
    ("is_ha", "渠道HA"),
    ("yid", "上游YID"),
    ("sub_channel_name", "实际上游"),
    ("user_nickname", "用户昵称"),
    ("user_uid", "UID"),
    ("user_id", "用户ID"),
    ("user_admin_remark", "管理员备注"),
    ("token_id", "令牌ID"),
    ("token_name", "令牌"),
    ("token_kid", "密钥KID"),
    ("token_ha", "令牌HA"),
    ("token_pg", "令牌PG"),
    ("status_code", "状态码"),
    ("model", "模型"),
    ("billing_pid", "计费PID"),
    ("forward_eid", "转发EID"),
    ("latency_ms", "耗时(ms)"),
    ("is_stream", "类型"),
    ("total_tokens", "总Tokens"),
    ("prompt_tokens", "输入Tokens"),
    ("completion_tokens", "输出Tokens"),
    ("cached_tokens", "缓存Tokens"),
    ("cost", "费用"),
    ("billing_detail", "计费明细"),
    ("error_message", "错误信息"),
    ("action_type", "动作类型"),
    ("endpoint", "请求路径"),
];

/// 仅冷归档表 `logs_archive` 存在的附加尾列（不影响前序全部标准列与热表 1:1 对齐拼接）。
pub(crate) const ARCHIVE_EXPORT_EXTRA_COL: (&str, &str) = ("archived_at", "归档时间");

pub(crate) fn csv_escape(s: &str) -> String {
    // 防 Excel/Sheets CSV 公式注入：以 = + @ \t \r 开头，或以 - 开头且非单独占位符 "-" 时前置单引号
    let needs_formula_guard = matches!(s.as_bytes().first(), Some(b'=' | b'+' | b'@' | b'\t' | b'\r'))
        || (s.len() > 1 && s.as_bytes().first() == Some(&b'-'));
    let guarded: std::borrow::Cow<'_, str> = if needs_formula_guard {
        std::borrow::Cow::Owned(format!("'{s}"))
    } else {
        std::borrow::Cow::Borrowed(s)
    };
    if guarded.contains(['"', ',', '\n', '\r']) {
        let mut out = String::with_capacity(guarded.len() + 2);
        out.push('"');
        for c in guarded.chars() {
            if c == '"' {
                out.push('"');
            }
            out.push(c);
        }
        out.push('"');
        out
    } else {
        guarded.into_owned()
    }
}

fn opt_dash(v: Option<&str>) -> &str {
    v.filter(|s| !s.is_empty()).unwrap_or("-")
}

/// 空/缺省 → 全部列（标准列序）；未知 key 忽略；有效列仍按标准列序输出。
pub(crate) fn resolve_export_keys(raw: Option<&str>, include_archive_cols: bool) -> Vec<&'static str> {
    let all_cols = LOG_EXPORT_COLUMNS
        .iter()
        .chain(include_archive_cols.then_some(&ARCHIVE_EXPORT_EXTRA_COL));
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return all_cols.map(|(k, _)| *k).collect();
    };
    let requested: std::collections::HashSet<&str> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    all_cols
        .filter(|(k, _)| requested.contains(k))
        .map(|(k, _)| *k)
        .collect()
}

pub(crate) fn format_db_time_with_tz(raw: &str, tz: chrono_tz::Tz) -> String {
    use chrono::{DateTime, Utc};
    let raw = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return dt.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string();
    }
    if let Ok(dt) = DateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f%#z") {
        return dt.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string();
    }
    if let Ok(dt) = raw.parse::<DateTime<Utc>>() {
        return dt.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string();
    }
    raw.split('.').next().unwrap_or(raw).to_string()
}

pub(crate) fn export_header_line(keys: &[&str]) -> String {
    keys.iter()
        .filter_map(|k| {
            LOG_EXPORT_COLUMNS
                .iter()
                .chain(std::iter::once(&ARCHIVE_EXPORT_EXTRA_COL))
                .find(|(col_k, _)| col_k == k)
                .map(|(_, h)| *h)
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// 热表与归档导出共用的统一投影 SQL（所有整型/浮点显式 `::bigint`/`::float8` 强转，
/// 既免疫历史冷表 `INT4`/`INT2` 报错，在热表 PG 上又为零开销同类型转换；未选 `billing_detail` 时跳过大文本列）。
pub(crate) fn export_select_sql(include_archived_at: bool, include_billing_detail: bool) -> String {
    let billing_col = if include_billing_detail {
        "l.billing_detail"
    } else {
        "NULL::text AS billing_detail"
    };
    let archived_col = if include_archived_at {
        ", l.archived_at"
    } else {
        ""
    };
    format!(
        "SELECT l.id::bigint AS id, COALESCE(l.log_id, '') AS log_id, COALESCE(l.user_id, '') AS user_id, \
         l.token_id::bigint AS token_id, COALESCE(l.model, '') AS model, \
         COALESCE(l.prompt_tokens, 0)::bigint AS prompt_tokens, \
         COALESCE(l.completion_tokens, 0)::bigint AS completion_tokens, \
         COALESCE(l.cached_tokens, 0)::bigint AS cached_tokens, \
         COALESCE(l.cost, 0.0)::float8 AS cost, \
         COALESCE(l.latency_ms, 0)::bigint AS latency_ms, \
         COALESCE(l.status_code, 0)::bigint AS status_code, \
         COALESCE(l.endpoint, '') AS endpoint, \
         l.is_stream::bigint AS is_stream, \
         {billing_col}, l.created_at{archived_col}, \
         COALESCE(u.nickname, u.username) AS user_nickname, \
         COALESCE(u.uid, '') AS user_uid, \
         NULLIF(btrim(COALESCE(u.admin_remark, '')), '') AS user_admin_remark, \
         COALESCE(l.task_id, '') AS task_id, \
         c.group_aid AS channel_group_aid, c.name AS channel_name, \
         COALESCE(l.is_ha, 0)::bigint AS is_ha, \
         cc.yid AS yid, cc.name AS sub_channel_name, \
         t.name AS token_name, t.kid AS token_kid, COALESCE(t.high_availability, 0)::bigint AS token_ha, \
         CASE WHEN COALESCE(t.only_playground, 0) = 1 OR (COALESCE(t.only_playground_2026, 0) = 1 AND COALESCE(t.token_type, 'standard') <> 'model_source') THEN 1::bigint ELSE 0::bigint END AS token_pg, \
         l.billing_pid, l.forward_eid, l.error_message, l.action_type, l.upstream_request_id"
    )
}

fn export_cell(key: &str, row: &ExportLogRow, tz: chrono_tz::Tz) -> String {
    match key {
        "created_at" => csv_escape(&format_db_time_with_tz(&row.created_at, tz)),
        "log_id" => csv_escape(&row.log_id),
        "task_id" => csv_escape(&row.task_id),
        "upstream_request_id" => csv_escape(opt_dash(row.upstream_request_id.as_deref())),
        "id" => row.id.to_string(),
        "channel_group_aid" => csv_escape(opt_dash(row.channel_group_aid.as_deref())),
        "channel_name" => csv_escape(opt_dash(row.channel_name.as_deref())),
        "is_ha" => row.is_ha.to_string(),
        "yid" => csv_escape(opt_dash(row.yid.as_deref())),
        "sub_channel_name" => csv_escape(opt_dash(row.sub_channel_name.as_deref())),
        "user_nickname" => csv_escape(opt_dash(row.user_nickname.as_deref())),
        "user_uid" => csv_escape(opt_dash(Some(row.user_uid.as_str()))),
        "user_id" => csv_escape(&row.user_id),
        "user_admin_remark" => csv_escape(opt_dash(row.user_admin_remark.as_deref())),
        "token_id" => row
            .token_id
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".to_string()),
        "token_name" => csv_escape(opt_dash(row.token_name.as_deref())),
        "token_kid" => csv_escape(opt_dash(row.token_kid.as_deref())),
        "token_ha" => row.token_ha.to_string(),
        "token_pg" => row.token_pg.to_string(),
        "status_code" => row.status_code.to_string(),
        "model" => csv_escape(&row.model),
        "billing_pid" => csv_escape(opt_dash(row.billing_pid.as_deref())),
        "forward_eid" => csv_escape(opt_dash(row.forward_eid.as_deref())),
        "latency_ms" => row.latency_ms.to_string(),
        "is_stream" => (if row.is_stream == Some(1) { "流" } else { "非流" }).to_string(),
        "total_tokens" => row
            .prompt_tokens
            .saturating_add(row.completion_tokens)
            .to_string(),
        "prompt_tokens" => row.prompt_tokens.to_string(),
        "completion_tokens" => row.completion_tokens.to_string(),
        "cached_tokens" => row.cached_tokens.to_string(),
        "cost" => crate::money::format_clean_money(row.cost),
        "billing_detail" => csv_escape(row.billing_detail.as_deref().unwrap_or("")),
        "error_message" => csv_escape(row.error_message.as_deref().unwrap_or("")),
        "action_type" => csv_escape(opt_dash(row.action_type.as_deref())),
        "endpoint" => csv_escape(&row.endpoint),
        "archived_at" => csv_escape(
            &row.archived_at
                .as_deref()
                .map(|s| format_db_time_with_tz(s, tz))
                .unwrap_or_else(|| "-".to_string()),
        ),
        _ => String::new(),
    }
}

/// 将单条导出行直接写入缓冲区（省去逐行临时 `Vec` 与中间拼接字符串分配）。
pub(crate) fn write_export_row(buf: &mut String, row: &ExportLogRow, keys: &[&str], tz: chrono_tz::Tz) {
    for (i, k) in keys.iter().enumerate() {
        if i > 0 {
            buf.push(',');
        }
        buf.push_str(&export_cell(k, row, tz));
    }
    buf.push_str("\r\n");
}

pub(crate) fn build_export_csv(rows: &[ExportLogRow], keys: &[&str], tz: chrono_tz::Tz) -> String {
    let mut csv = String::with_capacity(rows.len() * 128 + 128);
    csv.push('\u{FEFF}');
    csv.push_str(&export_header_line(keys));
    csv.push_str("\r\n");
    for row in rows {
        write_export_row(&mut csv, row, keys, tz);
    }
    csv
}

#[derive(sqlx::FromRow)]
pub(crate) struct ExportLogRow {
    pub id: i64,
    pub log_id: String,
    pub user_id: String,
    pub token_id: Option<i64>,
    pub model: String,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cached_tokens: i64,
    pub cost: f64,
    pub latency_ms: i64,
    pub status_code: i64,
    pub endpoint: String,
    pub is_stream: Option<i64>,
    pub billing_detail: Option<String>,
    pub created_at: crate::time_system::DbTs,
    #[sqlx(default)]
    pub archived_at: Option<crate::time_system::DbTs>,
    pub user_nickname: Option<String>,
    pub user_uid: String,
    pub user_admin_remark: Option<String>,
    pub task_id: String,
    pub channel_group_aid: Option<String>,
    pub channel_name: Option<String>,
    pub is_ha: i64,
    pub yid: Option<String>,
    pub sub_channel_name: Option<String>,
    pub token_name: Option<String>,
    pub token_kid: Option<String>,
    pub token_ha: i64,
    pub token_pg: i64,
    pub billing_pid: Option<String>,
    pub forward_eid: Option<String>,
    pub error_message: Option<String>,
    pub action_type: Option<String>,
    #[sqlx(default)]
    pub upstream_request_id: Option<String>,
}

/// 管理端日志 CSV 导出（挂载于 admin_routes）
pub async fn admin_export_logs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<LogQuery>,
) -> Result<Response, AppError> {
    let (_, super_admin, guard) = lock_log_admin_view(&state, &claims, "logs.usage").await?;
    if !super_admin { return Err(AppError::Forbidden("仅超级管理员可导出数据".to_string())); }
    if let Some(tx) = guard { tx.commit().await?; }

    let keys = resolve_export_keys(query.export_fields.as_deref(), false);
    if keys.is_empty() {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "未选择有效的导出字段" })),
        )
            .into_response());
    }

    let mut q = query.clone();
    let user_filter_key = q.user_id.as_deref().filter(|&u| u != "unknown");
    let model_filter_key = q.model.as_deref();
    let need_tax_filter = q
        .tax_mode
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty() && s.trim() != "all")
        || q.tax_rate.is_some();

    let (ctx_res, tz_res, resolved_uid_res, resolved_model_res, tax_snap_res) = tokio::join!(
        crate::admin_permission::load_admin_context(&state, &claims.sub),
        request_timedisplay_scoped(&state.db, true, &claims.sub, &headers),
        async {
            match user_filter_key {
                Some(u) => Ok::<_, sqlx::Error>(Some(resolve_user_filter(&state.db, u).await?)),
                None => Ok(None),
            }
        },
        async {
            match model_filter_key {
                Some(m) => resolve_admin_model_filter(&state.db, m).await,
                None => Ok(None),
            }
        },
        async {
            if need_tax_filter {
                Ok::<_, sqlx::Error>(Some(load_billing_tax_snapshot(&state.db).await?))
            } else {
                Ok(None)
            }
        },
    );

    let ctx = ctx_res?;
    if !crate::admin_permission::can_view(&ctx, "logs.usage|logs.requests") {
        return Err(AppError::Forbidden("无日志查看权限".to_string()));
    }
    let tz = tz_res?;
    if let Some(uid) = resolved_uid_res? {
        q.user_id = Some(uid);
    }
    let resolved_model = resolved_model_res?;
    let resolved_tax = tax_snap_res?
        .as_ref()
        .and_then(|s| resolve_billing_tax_filter(&s.map, q.tax_mode.as_deref(), q.tax_rate));

    let (where_clause, binds) =
        build_admin_log_where(&q, tz, resolved_model.as_ref(), resolved_tax.as_ref());
    let total = fetch_logs_count(&state.db, &where_clause, &binds).await?;

    if total > EXPORT_LIMIT {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": format!("当前筛选条件下共 {} 条数据，超出单次导出上限 {} 条，请缩小时间范围或增加筛选条件后重试", total, EXPORT_LIMIT)
            })),
        )
            .into_response());
    }

    let select_head = export_select_sql(false, keys.contains(&"billing_detail"));
    let data_sql = state.db.format_query(&format!(
        "{select_head} FROM logs l{LOGS_LIST_JOINS} \
         {where_clause} ORDER BY l.created_at DESC LIMIT {EXPORT_LIMIT}"
    ));

    let raw_rows: Vec<ExportLogRow> = {
        let mut q = sqlx::query_as(&data_sql);
        for v in &binds {
            q = q.bind(v);
        }
        q.fetch_all(&state.db.pool).await?
    };

    let csv = build_export_csv(&raw_rows, &keys, tz);
    let (_, super_admin, guard) = lock_log_admin_view(&state, &claims, "logs.usage").await?;
    if !super_admin { return Err(AppError::Forbidden("仅超级管理员可导出数据".to_string())); }
    if let Some(tx) = guard { tx.commit().await?; }

    let filename = format!(
        "usage_logs_{}.csv",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    );
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(axum::body::Body::from(csv))
        .unwrap())
}

/// 深翻页：先取 id 再回表 JOIN（排序仅 `created_at DESC`，以走时间索引有序扫描）。
pub(crate) fn deferred_join_page_sql(
    select_sql: &str,
    joins: &str,
    where_clause: &str,
    per_page: i64,
    offset: i64,
) -> String {
    deferred_join_page_sql_for_table("logs", select_sql, joins, where_clause, per_page, offset)
}

/// 支持指定目标表（例如 logs 或冷归档 logs_archive）的深翻页 SQL 生成器
pub(crate) fn deferred_join_page_sql_for_table(
    table_name: &str,
    select_sql: &str,
    joins: &str,
    where_clause: &str,
    per_page: i64,
    offset: i64,
) -> String {
    format!(
        "{select_sql} FROM (
            SELECT l.id FROM {table_name} l{where_clause}
            ORDER BY l.created_at DESC
            LIMIT {per_page} OFFSET {offset}
         ) page
         INNER JOIN {table_name} l ON l.id = page.id
         {joins}
         ORDER BY l.created_at DESC"
    )
}

/// 将数据库存储的时间字符串格式化为可读的北京时间
pub fn format_db_time(raw: &str) -> String {
    format_db_time_with_tz(raw, chrono_tz::Asia::Shanghai)
}

/// 开放接口（`/api/open/v1/*`）与单令牌平台接口（`/v1/*`）共用日志归属作用域（编译期锁死归属边界，杜绝跨账号或跨令牌越权）
#[derive(Debug, Clone, Copy)]
pub(crate) enum ScopedApiLogOwner<'a> {
    /// 系统高级接口（`tb_acct_...`）：个人账户名下全部日志（允许按 `kid` / `token_kid` 过滤）
    PersonalAccount { user_id: &'a str },
    /// 平台 API（`sk-xxx`）：严格锁死当前单把令牌自身产生的日志（禁止查看其他令牌日志）
    SingleToken { user_id: &'a str, token_id: i64 },
}

#[derive(Debug, Default, serde::Deserialize, Clone)]
pub struct ApiScopedLogQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub kid: Option<String>,
    pub token_kid: Option<String>,
    pub model: Option<String>,
    pub status: Option<String>,
    pub status_code: Option<i64>,
    pub action_type: Option<String>,
    pub log_id: Option<String>,
    pub task_id: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub has_video: Option<i64>,
    pub known_total: Option<i64>,
}

/// 写入开放接口 / 单令牌接口归属过滤条件（`logs.rs` 与 `task_logs.rs` 共用，SingleToken 物理忽略任何外部 kid）
pub(crate) fn push_scoped_api_log_owner_where(
    sql: &mut String,
    binds: &mut Vec<String>,
    owner: ScopedApiLogOwner<'_>,
    kid: Option<&str>,
    token_kid: Option<&str>,
) {
    match owner {
        ScopedApiLogOwner::PersonalAccount { user_id } => {
            sql.push_str(" AND l.user_id = ? AND COALESCE(l.team_id, 0) = 0");
            binds.push(user_id.to_string());
            if let Some(k) = kid.or(token_kid).map(str::trim).filter(|s| !s.is_empty()) {
                sql.push_str(
                    " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND xt.user_id = ? AND xt.kid = ?)",
                );
                binds.push(user_id.to_string());
                binds.push(k.to_string());
            }
        }
        ScopedApiLogOwner::SingleToken { user_id, token_id } => {
            // 单令牌查询硬锁死 l.user_id 与 l.token_id（且拒绝 token_id <= 0 匹配系统空令牌行），忽略外部传入的任何 kid 参数
            sql.push_str(" AND l.user_id = ? AND l.token_id > 0 AND l.token_id = CAST(? AS BIGINT)");
            binds.push(user_id.to_string());
            binds.push(token_id.max(0).to_string());
        }
    }
}

pub(crate) fn build_scoped_api_log_where(
    owner: ScopedApiLogOwner<'_>,
    query: &ApiScopedLogQuery,
    tz: chrono_tz::Tz,
) -> (String, Vec<String>) {
    let mut sql = " WHERE 1=1".to_string();
    let mut binds: Vec<String> = Vec::new();
    push_scoped_api_log_owner_where(
        &mut sql,
        &mut binds,
        owner,
        query.kid.as_deref(),
        query.token_kid.as_deref(),
    );

    push_log_model_filter(&mut sql, &mut binds, query.model.as_deref(), None);

    if let Some(ref status) = query.status {
        push_log_status_filter(&mut sql, status);
    }
    if let Some(code) = query.status_code {
        sql.push_str(" AND l.status_code = CAST(? AS BIGINT)");
        binds.push(code.to_string());
    }
    if let Some(ref s) = query.start_date {
        push_created_at_bound(&mut sql, &mut binds, s, false, tz);
    }
    if let Some(ref e) = query.end_date {
        push_created_at_bound(&mut sql, &mut binds, e, true, tz);
    }
    if let Some(ref action_type) = query.action_type {
        push_log_action_filter(&mut sql, &mut binds, action_type);
    }
    if let Some(ref log_id) = query.log_id {
        if !log_id.trim().is_empty() {
            sql.push_str(" AND l.log_id <> '' AND l.log_id = ?");
            binds.push(log_id.trim().to_string());
        }
    }
    if let Some(ref task_id) = query.task_id {
        if !task_id.trim().is_empty() {
            sql.push_str(" AND l.task_id <> '' AND l.task_id = ?");
            binds.push(task_id.trim().to_string());
        }
    }
    if let Some(has_video) = query.has_video {
        sql.push_str(" AND l.has_video = CAST(? AS BIGINT)");
        binds.push(has_video.to_string());
    }

    (sql, binds)
}

pub(crate) async fn query_scoped_api_logs(
    state: &AppState,
    owner: ScopedApiLogOwner<'_>,
    query: &ApiScopedLogQuery,
) -> AppResult<serde_json::Value> {
    let (page, per_page, offset) = resolve_log_pagination(query.page, query.per_page)?;
    let (tz, show_tz) =
        crate::api::plugins::site_advanced_api::load_site_time_format_ctx(&state.db).await;
    let (where_clause, binds) = build_scoped_api_log_where(owner, query, tz);

    let upstream_model_col = format!(
        ", CASE WHEN l.is_completed = 1 AND l.status_code <> 200 AND l.error_message IS NOT NULL THEN {SQL_UPSTREAM_MODEL_EXPR} ELSE NULL END AS upstream_model"
    );
    let select_sql = format!("{USER_LOGS_LIST_SELECT_CORE}{upstream_model_col}");
    let data_sql = state.db.format_query(&deferred_join_page_sql(
        &select_sql,
        USER_LOGS_LIST_JOINS_SELF,
        &where_clause,
        per_page,
        offset,
    ));

    let fetch_rows = fetch_user_logs_list_rows(&state.db, &data_sql, &binds);
    let (rows, st) = if page > 1 && query.known_total.is_none() {
        let (total_res, rows_res) =
            tokio::join!(fetch_logs_count(&state.db, &where_clause, &binds), fetch_rows);
        (
            rows_res?,
            PagedLogStats {
                total: total_res?,
                ..Default::default()
            },
        )
    } else {
        run_paged_logs_and_stats(
            &state.db,
            PagedLogCtx {
                page,
                known_total: query.known_total,
                has_start_date: query.start_date.is_some(),
                tz,
            },
            &where_clause,
            &binds,
            fetch_rows,
        )
        .await?
    };

    let mut data = Vec::with_capacity(rows.len());
    for mut row in rows {
        row.created_at = crate::time_system::DbTs::new(
            crate::api::plugins::site_advanced_api::format_raw_ts_for_site(
                row.created_at.as_str(),
                tz,
                show_tz,
            ),
        );
        let mut val = serde_json::to_value(&row)
            .map_err(|e| AppError::Internal(format!("序列化日志响应失败: {e}")))?;
        if let Some(obj) = val.as_object_mut() {
            // 对外接口不暴露数据库自增 id、内部 user_id 与 token_id（统一以 log_id / token_kid 标识）
            obj.remove("id");
            obj.remove("user_id");
            obj.remove("token_id");
            obj.remove("team_id");
            obj.remove("token_pg");
        }
        data.push(val);
    }

    let total_tokens = st.total_prompt_tokens.saturating_add(st.total_completion_tokens);
    let total_cost = crate::money::round_money(st.total_cost);
    let total_gift_cost = crate::money::round_money(st.total_gift_cost);
    let total_system_cost = crate::money::round_money((st.total_cost - st.total_gift_cost).max(0.0));

    let mut resp = serde_json::json!({
        "data": data,
        "total": st.total.max(0),
        "page": page,
        "per_page": per_page,
        "total_cost": total_cost,
        "total_system_cost": total_system_cost,
        "total_gift_cost": total_gift_cost,
        "success_count": st.success_count,
        "fail_count": st.fail_count,
        "processing_count": st.processing_count,
        "total_tokens": total_tokens,
        "total_prompt_tokens": st.total_prompt_tokens,
        "total_completion_tokens": st.total_completion_tokens,
    });
    if st.total_with_video_tokens > 0 {
        resp["total_with_video_tokens"] = serde_json::json!(st.total_with_video_tokens);
    }
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::{
        parse_billing_detail_metrics, parse_vision_resolution, parse_web_search_count,
        push_admin_log_search_keyword, push_log_model_filter, push_user_log_search_keyword,
        sanitize_user_detail_error_response, sanitize_user_request_log, strip_mid_prefix,
        ResolvedModelFilter,
    };
    use crate::models::{UserLogDetailContent, UserRequestLog};

    #[test]
    fn test_strip_mid_prefix() {
        assert_eq!(strip_mid_prefix("301234"), (false, "301234"));
        assert_eq!(strip_mid_prefix("MID:301234"), (true, "301234"));
        assert_eq!(strip_mid_prefix("mid: 301234 "), (true, "301234"));
        assert_eq!(strip_mid_prefix("MiD:vve-sd"), (true, "vve-sd"));
        // 非 ASCII 字符不得因字节切分 panic
        assert_eq!(strip_mid_prefix("模型名称"), (false, "模型名称"));
    }

    #[test]
    fn test_push_log_model_filter_modes() {
        // 普通用户 / 未解析（含归档表）：保持纯 l.model LIKE
        let (mut sql, mut binds) = (String::new(), Vec::new());
        push_log_model_filter(&mut sql, &mut binds, Some("gpt_4%"), None);
        assert_eq!(sql, " AND l.model LIKE ?");
        assert_eq!(binds, vec!["%gpt\\_4\\%%"]);

        // 管理端普通关键词：纯 l.model LIKE（保覆盖索引）
        let (mut sql, mut binds) = (String::new(), Vec::new());
        let like = ResolvedModelFilter::Like("seedance".to_string());
        push_log_model_filter(&mut sql, &mut binds, Some("seedance"), Some(&like));
        assert_eq!(sql, " AND l.model LIKE ?");
        assert_eq!(binds, vec!["%seedance%"]);

        // 管理端命中单变体 MID：匹配 l.model_mid 并兼容历史空 model_mid 记录
        let (mut sql, mut binds) = (String::new(), Vec::new());
        let single_mid = ResolvedModelFilter::Mid {
            mid: "301234".to_string(),
            model_id: "gpt-4o".to_string(),
            has_variants: false,
        };
        push_log_model_filter(&mut sql, &mut binds, Some("301234"), Some(&single_mid));
        assert_eq!(
            sql,
            " AND (l.model_mid = ? OR (l.model_mid = '' AND (l.model = ? OR l.model = ?)))"
        );
        assert_eq!(binds, vec!["301234", "gpt-4o", "301234"]);

        // 管理端命中多变体 MID：历史旧记录额外用优先级子查询判别，避免串型
        let (mut sql, mut binds) = (String::new(), Vec::new());
        let multi_mid = ResolvedModelFilter::Mid {
            mid: "301111".to_string(),
            model_id: "doubao-seedance".to_string(),
            has_variants: true,
        };
        push_log_model_filter(&mut sql, &mut binds, Some("301111"), Some(&multi_mid));
        assert!(sql.contains("l.model_mid = ?"));
        assert!(sql.contains("FROM models m WHERE m.mid = l.model OR m.model_id = l.model"));
        assert_eq!(binds, vec!["301111", "301111", "doubao-seedance", "301111"]);

        // 显式 MID: 前缀但模型已删：只查精确 model_mid / model
        let (mut sql, mut binds) = (String::new(), Vec::new());
        let deleted_explicit = ResolvedModelFilter::DeletedOrRawMid {
            mid: "309876".to_string(),
            fallback_like: None,
        };
        push_log_model_filter(&mut sql, &mut binds, Some("MID:309876"), Some(&deleted_explicit));
        assert_eq!(sql, " AND (l.model_mid = ? OR l.model = ?)");
        assert_eq!(binds, vec!["309876", "309876"]);

        // 6 位数字未命中 models：同时兼容日期片段 LIKE 与已删模型 model_mid
        let (mut sql, mut binds) = (String::new(), Vec::new());
        let six_digits = ResolvedModelFilter::DeletedOrRawMid {
            mid: "250528".to_string(),
            fallback_like: Some("250528".to_string()),
        };
        push_log_model_filter(&mut sql, &mut binds, Some("250528"), Some(&six_digits));
        assert_eq!(sql, " AND (l.model LIKE ? OR l.model_mid = ?)");
        assert_eq!(binds, vec!["%250528%", "250528"]);
    }

    #[test]
    fn test_parse_vision_resolution_video() {
        assert_eq!(
            parse_vision_resolution(
                Some("视频"),
                "/v1/video/generations",
                r#"{"resolution":"1080p","duration_seconds":5.0}"#,
            )
            .as_deref(),
            Some("1080p"),
        );
        // 像素 size 被图像档误归为 1k/2k 时，视频按像素面积修正为 720p/1080p
        assert_eq!(
            parse_vision_resolution(
                Some("视频"),
                "/v1/videos",
                r#"{"resolution":"1k","size":"1280x720"}"#,
            )
            .as_deref(),
            Some("720p"),
        );
        assert_eq!(
            parse_vision_resolution(
                Some("媒体工具"),
                "/v1/video/generations",
                r#"{"resolution":"2k"}"#,
            )
            .as_deref(),
            Some("2k"),
        );
        assert_eq!(
            parse_vision_resolution(
                Some("媒体工具"),
                "/api/v1/tools/enhance-video",
                r#"{"resolution":"4k"}"#,
            )
            .as_deref(),
            Some("4k"),
        );
    }

    #[test]
    fn test_parse_vision_resolution_image() {
        assert_eq!(
            parse_vision_resolution(
                Some("图片"),
                "/v1/images/generations",
                r#"{"resolution":"1k","size":"1024x1024","output_image_sizes":["1024x1024","1024x1024"]}"#,
            )
            .as_deref(),
            Some("1024x1024"),
        );
        assert_eq!(
            parse_vision_resolution(
                Some("图片"),
                "/v1/images/generations",
                r#"{"resolution":"2k","output_image_sizes":["1024x1024","2048x2048"]}"#,
            )
            .as_deref(),
            Some("1024x1024, 2048x2048"),
        );
        assert_eq!(
            parse_vision_resolution(
                Some("媒体工具"),
                "/v1/images/generations",
                r#"{"resolution":"2k","size":"1:1"}"#,
            )
            .as_deref(),
            Some("2k"),
        );
        assert_eq!(
            parse_vision_resolution(
                Some("媒体工具"),
                "/api/v1/tools-sync/enhance-image",
                r#"{"output_image_sizes":["2048x2048"]}"#,
            )
            .as_deref(),
            Some("2048x2048"),
        );
        assert_eq!(
            parse_vision_resolution(
                Some("聊天"),
                "/v1/chat/completions",
                r#"{"resolution":"1080p"}"#,
            ),
            None,
        );
    }

    #[test]
    fn test_parse_web_search_count_and_metrics() {
        assert_eq!(parse_web_search_count("联网搜索: 3次 | 阶梯计费"), 3.0);
        assert_eq!(parse_web_search_count("输入 1k | 联网搜索:1.5次"), 1.5);
        assert_eq!(parse_web_search_count("联网搜索: 无效 | 联网搜索:  2次"), 2.0);
        assert_eq!(parse_web_search_count("普通聊天"), 0.0);

        let (refunded, failed, web, _cache) =
            parse_billing_detail_metrics("预扣退回 | 联网搜索: 2次");
        assert!(refunded);
        assert!(!failed);
        assert_eq!(web, 2.0);

        let (refunded2, failed2, web2, _) = parse_billing_detail_metrics("上游失败");
        assert!(!refunded2);
        assert!(failed2);
        assert_eq!(web2, 0.0);
    }

    #[test]
    fn test_push_user_vs_admin_search_keyword_isolation() {
        // 4 位数字：管理端查渠道 AID，用户端绝不触碰 channels 表
        let (mut admin_sql, mut admin_binds) = (String::new(), Vec::new());
        push_admin_log_search_keyword(&mut admin_sql, &mut admin_binds, "1234");
        assert!(admin_sql.contains("channels xc"));
        assert_eq!(admin_binds, vec!["1234"]);

        let (mut user_sql, mut user_binds) = (String::new(), Vec::new());
        push_user_log_search_keyword(&mut user_sql, &mut user_binds, "1234");
        assert!(!user_sql.contains("channels"));
        assert!(!user_sql.contains("upstream_request_id"));
        assert_eq!(user_binds, vec!["1234", "1234"]);

        // 5 位数字：管理端查上游 YID，用户端绝不触碰 channel_configs 表
        let (mut admin_sql5, mut admin_binds5) = (String::new(), Vec::new());
        push_admin_log_search_keyword(&mut admin_sql5, &mut admin_binds5, "12345");
        assert!(admin_sql5.contains("channel_configs xcc"));

        let (mut user_sql5, mut user_binds5) = (String::new(), Vec::new());
        push_user_log_search_keyword(&mut user_sql5, &mut user_binds5, "12345");
        assert!(!user_sql5.contains("channel_configs"));
        assert!(!user_sql5.contains("upstream_request_id"));
        assert_eq!(user_binds5, vec!["12345", "12345"]);

        // 6 位数字：双方均可匹配 api_tokens.kid
        let (mut user_sql6, mut user_binds6) = (String::new(), Vec::new());
        push_user_log_search_keyword(&mut user_sql6, &mut user_binds6, "123456");
        assert!(user_sql6.contains("api_tokens xt"));
        assert_eq!(user_binds6, vec!["123456"]);

        // 普通追踪串：管理端可查 upstream_request_id，用户端严格排除
        let (mut admin_sql_raw, mut admin_binds_raw) = (String::new(), Vec::new());
        push_admin_log_search_keyword(&mut admin_sql_raw, &mut admin_binds_raw, "req_vendor_abc");
        assert!(admin_sql_raw.contains("upstream_request_id"));
        assert_eq!(
            admin_binds_raw,
            vec!["req_vendor_abc", "req_vendor_abc", "req_vendor_abc"]
        );

        let (mut user_sql_raw, mut user_binds_raw) = (String::new(), Vec::new());
        push_user_log_search_keyword(&mut user_sql_raw, &mut user_binds_raw, "req_vendor_abc");
        assert!(!user_sql_raw.contains("upstream_request_id"));
        assert_eq!(user_binds_raw, vec!["req_vendor_abc", "req_vendor_abc"]);
    }

    #[test]
    fn test_user_detail_dto_has_no_admin_fields() {
        let dto = UserLogDetailContent {
            id: 1,
            request_content: Some("{}".to_string()),
            response_content: Some("{}".to_string()),
            post_response: None,
            billing_detail: Some("计费".to_string()),
            plugin_tag: None,
        };
        let v = serde_json::to_value(&dto).unwrap();
        assert!(v.get("upstream_req_content").is_none());
        assert!(v.get("upstream_request_id").is_none());

        let row = UserRequestLog {
            id: 1,
            model: "gpt-4o".to_string(),
            ..Default::default()
        };
        let rv = serde_json::to_value(&row).unwrap();
        assert!(rv.get("upstream_url").is_none());
        assert!(rv.get("channel_id").is_none());
        assert!(rv.get("sub_channel_name").is_none());
        assert!(rv.get("billing_pid").is_none());
        assert!(rv.get("billing_tax_mode").is_none());
        assert!(rv.get("billing_tax_rate").is_none());
    }

    #[test]
    fn test_sanitize_user_detail_error_response_blocks_sync_upstream_internals() {
        let check_basics = || {
            // 同步上游鉴权/欠费报错：禁止在用户端详情 response_content 中泄露
            let raw_auth = r#"{"error":{"code":"InvalidApiKey","message":"Upstream key invalid"}}"#;
            let out = sanitize_user_detail_error_response(
                false,
                401,
                None,
                None,
                Some("/v1/chat/completions"),
                Some("聊天"),
                raw_auth,
            );
            assert!(!out.contains("InvalidApiKey"));
            assert!(out.contains("Generation failed"));

            let raw_upstream_arrears = r#"{"error":{"message":"上游账户欠费，余额不足"}}"#;
            let out2 = sanitize_user_detail_error_response(
                false,
                402,
                Some("失败退回"),
                None,
                Some("/v1/images/generations"),
                Some("图片"),
                raw_upstream_arrears,
            );
            assert!(!out2.contains("欠费"));
            assert!(out2.contains("Generation failed"));

            // 用户自身 402 欠费：保留提示（仅做 URL/Key 脱敏）
            let own_arrears = r#"{"error":{"message":"余额不足，请充值"}}"#;
            let out3 = sanitize_user_detail_error_response(
                true,
                402,
                None,
                None,
                Some("/v1/chat/completions"),
                Some("聊天"),
                own_arrears,
            );
            assert!(out3.contains("余额不足"));
        };
        #[cfg(feature = "commercial_plugins")]
        {
            use crate::api::plugins::error_mapping::{matcher::ErrorMappingRuntime, tests::with_test_runtime};
            with_test_runtime(true, ErrorMappingRuntime::default(), check_basics);
        }
        #[cfg(not(feature = "commercial_plugins"))]
        check_basics();

        let check_common = || {
            let post_ok = r#"{"id":"cgt-123"}"#;
            assert_eq!(
                sanitize_user_detail_error_response(
                    false,
                    500,
                    None,
                    None,
                    Some("/v1/videos"),
                    Some("视频"),
                    post_ok,
                ),
                post_ok
            );

            let mut local_403 = UserRequestLog {
                model: "unknown".to_string(),
                status_code: 403,
                error_message: Some("API key disabled".to_string()),
                is_local_reject: true,
                is_completed: 1,
                ..Default::default()
            };
            let mut upstream_401 = UserRequestLog {
                is_local_reject: false,
                status_code: 401,
                error_message: Some("Invalid API key".to_string()),
                ..local_403.clone()
            };
            sanitize_user_request_log(&mut local_403);
            assert_eq!(local_403.status_code, 403);
            assert_eq!(local_403.error_message.as_deref(), Some("API key disabled"));

            sanitize_user_request_log(&mut upstream_401);
            assert_eq!(upstream_401.status_code, 502);
            assert_eq!(upstream_401.error_message.as_deref(), Some("生成失败"));
        };

        // 开启插件替换时：纯文本错误按同步/异步信封封装为标准 JSON；已成功的 post_response {"id":...} 不受影响；平台本地 403 不被误映射为 502
        #[cfg(feature = "commercial_plugins")]
        {
            use crate::api::plugins::error_mapping::{matcher::ErrorMappingRuntime, tests::with_test_runtime};
            let mut em_rules = crate::api::plugins::error_mapping::types::default_rules();
            if let Some(r) = em_rules.iter_mut().find(|r| r.code == "ref_unreachable") {
                r.relay_message = "参考素材地址无法访问，请更换为公网可访问链接后重试".to_string();
            }
            let em_rt = ErrorMappingRuntime::compile(
                crate::api::plugins::error_mapping::types::ErrorMappingSettings {
                    relay_collect_enabled: true,
                    relay_replace_enabled: true,
                },
                em_rules,
            );
            with_test_runtime(true, em_rt, || {
                let sync_plain = sanitize_user_detail_error_response(
                    false,
                    502,
                    None,
                    None,
                    Some("/v1/chat/completions"),
                    Some("聊天"),
                    "dial tcp 127.0.0.1:80: connection refused",
                );
                let sync_v: serde_json::Value = serde_json::from_str(&sync_plain).unwrap();
                assert_eq!(
                    sync_v["error"]["message"],
                    "参考素材地址无法访问，请更换为公网可访问链接后重试"
                );

                let async_plain = sanitize_user_detail_error_response(
                    false,
                    502,
                    None,
                    Some("cgt-task-9"),
                    Some("/v1/videos"),
                    Some("视频"),
                    "dial tcp 127.0.0.1:80: connection refused",
                );
                let async_v: serde_json::Value = serde_json::from_str(&async_plain).unwrap();
                assert_eq!(async_v["id"], "cgt-task-9");
                assert_eq!(async_v["status"], "failed");

                check_common();
            });
        }
        #[cfg(not(feature = "commercial_plugins"))]
        check_common();

        // 严禁在 SQL SELECT 常量中含 '?'，防止 db.format_query 误将其替换为 $N 导致参数错位
        assert!(!super::USER_LOGS_LIST_SELECT_CORE.contains('?'));
        assert!(!super::SQL_UPSTREAM_MODEL_EXPR.contains('?'));
        assert!(!super::LOGS_TEAM_USER_SELECT_COLS.contains('?'));
        assert!(!super::LOGS_TEAM_ADMIN_SELECT_COLS.contains('?'));
        assert!(!super::LOGS_TEAM_USER_JOINS.contains('?'));
        assert!(!super::LOGS_TEAM_ADMIN_JOINS.contains('?'));
        // 活跃成员部分唯一索引约束：必须显式过滤 utm.status = 1 防止退团重加产生重复行
        assert!(super::LOGS_TEAM_ADMIN_JOINS.contains("utm.status = 1"));
        assert!(super::LOGS_TEAM_USER_JOINS.contains("utm.status = 1"));
    }

    #[test]
    fn test_strip_model_mapping_from_billing_detail() {
        let mut s1 = "分辨率映射@1k(文生): a ➞ b".to_string();
        super::strip_model_mapping_from_billing_detail(&mut s1);
        assert_eq!(s1, "");

        let mut s2 = "多模态计费 | 渠道映射: a ➞ b".to_string();
        super::strip_model_mapping_from_billing_detail(&mut s2);
        assert_eq!(s2, "多模态计费");
    }

    #[test]
    fn test_scoped_api_log_where_enforces_token_and_account_isolation() {
        let q = super::ApiScopedLogQuery {
            kid: Some("999999".to_string()),
            model: Some("gpt-4o".to_string()),
            ..Default::default()
        };
        let (single_sql, single_binds) = super::build_scoped_api_log_where(
            super::ScopedApiLogOwner::SingleToken {
                user_id: "u1",
                token_id: 77,
            },
            &q,
            chrono_tz::Asia::Shanghai,
        );
        assert!(single_sql.contains("l.token_id = CAST(? AS BIGINT)"));
        assert!(!single_sql.contains("xt.kid"));
        assert_eq!(single_binds, vec!["u1", "77", "%gpt-4o%"]);

        let (acct_sql, acct_binds) = super::build_scoped_api_log_where(
            super::ScopedApiLogOwner::PersonalAccount { user_id: "u1" },
            &q,
            chrono_tz::Asia::Shanghai,
        );
        assert!(acct_sql.contains("COALESCE(l.team_id, 0) = 0"));
        assert!(acct_sql.contains("xt.kid = ?"));
        assert_eq!(acct_binds, vec!["u1", "u1", "999999", "%gpt-4o%"]);

        let (mut act_sql, mut act_binds) = (String::new(), Vec::new());
        super::push_log_action_filter(&mut act_sql, &mut act_binds, "audio");
        assert!(act_sql.contains("l.action_type = '音频'"));
        assert!(act_binds.is_empty());

        let (mut emb_sql, mut emb_binds) = (String::new(), Vec::new());
        super::push_log_action_filter(&mut emb_sql, &mut emb_binds, "Embedding");
        assert!(emb_sql.contains("l.action_type = '向量'"));
        assert!(emb_binds.is_empty());

        let (mut rr_sql, mut rr_binds) = (String::new(), Vec::new());
        super::push_log_action_filter(&mut rr_sql, &mut rr_binds, "rerank");
        assert!(rr_sql.contains("l.action_type = '排序'"));
        assert!(rr_binds.is_empty());

        let (mut mt_sql, mut mt_binds) = (String::new(), Vec::new());
        super::push_log_action_filter(&mut mt_sql, &mut mt_binds, "媒体工具");
        assert!(mt_sql.contains(super::SQL_VISION_ACTION_FILTER));
        assert!(mt_sql.contains("l.action_type = '媒体工具'"));
        assert!(mt_binds.is_empty());

        let (mut mt_en_sql, mut mt_en_binds) = (String::new(), Vec::new());
        super::push_log_action_filter(&mut mt_en_sql, &mut mt_en_binds, "media_tool");
        assert_eq!(mt_en_sql, mt_sql);
        assert!(mt_en_binds.is_empty());
    }

    #[test]
    fn test_resolve_and_push_billing_tax_filter() {
        use crate::models::BillingTaxInfo;
        use std::collections::HashMap;

        let mut map = HashMap::new();
        map.insert(
            "60001".to_string(),
            BillingTaxInfo {
                mode: "included".to_string(),
                rate: Some(6.0),
            },
        );
        map.insert(
            "60002".to_string(),
            BillingTaxInfo {
                mode: "included".to_string(),
                rate: Some(13.0),
            },
        );
        map.insert(
            "60003".to_string(),
            BillingTaxInfo {
                mode: "excluded".to_string(),
                rate: None,
            },
        );

        assert_eq!(super::collect_available_tax_rates(&map), vec![6.0, 13.0]);
        assert_eq!(super::resolve_billing_tax_filter(&map, None, None), None);
        assert_eq!(
            super::resolve_billing_tax_filter(&map, Some("all"), None),
            None
        );

        let inc = super::resolve_billing_tax_filter(&map, Some("included"), Some(6.0));
        let (mut sql, mut binds) = (String::new(), Vec::new());
        super::push_billing_tax_filter(&mut sql, &mut binds, inc.as_ref());
        assert_eq!(sql, " AND l.billing_pid = ANY(string_to_array(?, chr(10)))");
        assert_eq!(binds, vec!["60001"]);

        let exc = super::resolve_billing_tax_filter(&map, Some("excluded"), None);
        let (mut sql_exc, mut binds_exc) = (String::new(), Vec::new());
        super::push_billing_tax_filter(&mut sql_exc, &mut binds_exc, exc.as_ref());
        assert_eq!(
            sql_exc,
            " AND l.billing_pid = ANY(string_to_array(?, chr(10)))"
        );
        assert_eq!(binds_exc, vec!["60003"]);

        let none_f = super::resolve_billing_tax_filter(&map, Some("none"), None);
        let (mut sql_none, mut binds_none) = (String::new(), Vec::new());
        super::push_billing_tax_filter(&mut sql_none, &mut binds_none, none_f.as_ref());
        assert_eq!(
            sql_none,
            " AND (l.billing_pid IS NULL OR l.billing_pid = '' OR NOT (l.billing_pid = ANY(string_to_array(?, chr(10)))))"
        );
        assert_eq!(binds_none, vec!["60001\n60002\n60003"]);

        let miss = super::resolve_billing_tax_filter(&map, Some("included"), Some(3.0));
        let (mut sql_miss, mut binds_miss) = (String::new(), Vec::new());
        super::push_billing_tax_filter(&mut sql_miss, &mut binds_miss, miss.as_ref());
        assert_eq!(sql_miss, " AND 1=0");
        assert!(binds_miss.is_empty());
    }

    #[test]
    fn test_user_plugin_tag_strips_upstream_model() {
        let mut both = Some(r#"{"client_ct":"multipart/form-data","upstream_model":"ep-secret-1"}"#.to_string());
        super::project_plugin_tag_for_user(&mut both);
        assert_eq!(both.as_deref(), Some(r#"{"client_ct":"multipart/form-data"}"#));

        let mut only_secret = Some(r#"{"upstream_model":"ep-secret-1","la":1}"#.to_string());
        super::project_plugin_tag_for_user(&mut only_secret);
        assert_eq!(only_secret, None);
    }
}
