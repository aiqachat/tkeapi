/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::models::ApiToken;
use crate::AppState;
use futures::StreamExt;
use regex::Regex;
use std::sync::Arc;

// ── 预记录日志（请求前写入） ────────────────────────────────────
//
// 【一条日志原则】每个模型请求全生命周期只产生一条日志记录：
//   1. 请求发送前：调用 record_pending_log 插入 status_code=0 的"处理中"日志
//   2. 请求完成后：调用 record_and_bill* 系列函数时传入 pending_log_id，
//      通过 UPDATE 更新该日志行的最终状态、响应、计费等信息
//   3. 其他开发者/AI 在新增模型请求端点时必须遵循此原则，不得额外 INSERT 日志
//

/// Base64 数据脱敏：将请求/响应内容中的 base64 长串替换为占位符，减少日志体积。
/// 供预记录和最终记录共用，保证数据处理一致性。
pub fn sanitize_base64(text: &str) -> String {
    replace_base64(text, "base64数据")
}

/// 流式计量缓冲脱敏：保留 `data:<mime>;base64,` 前缀及其前方原文（含 SSE `data:` 行头），只替换载荷，
/// 使 JSON 结构、`](data:` 图片计数标记与 `b64_json`/`url` 非空判定在脱敏前后一致（计量零差异）
pub fn sanitize_base64_keep_prefix(text: &str) -> String {
    replace_base64(text, "${1}base64数据")
}

fn replace_base64(text: &str, uri_rep: &str) -> String {
    if text.len() < 120 {
        return text.to_string();
    }
    static RE_URI: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static RE_RAW: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re_uri = RE_URI.get_or_init(|| {
        Regex::new(r#"(data:[^;\s"']+;base64,)(?:[A-Za-z0-9+/=_\-\r\n]|\\[rn/]){100,}"#).unwrap()
    });
    let text = re_uri.replace_all(text, uri_rep);
    let re_raw = RE_RAW.get_or_init(|| {
        Regex::new(r#""(?:[A-Za-z0-9+/=_\-\r\n]|\\[rn/]){200,}""#).unwrap()
    });
    re_raw.replace_all(&text, "\"base64数据\"").into_owned()
}

/// 判断 `plugin_tag` 是否包含 HA 异步在途临时请求上下文标记（终态结案时必须清空 `request_content`）
#[inline]
pub fn tag_has_temp_req_context(plugin_tag: Option<&str>) -> bool {
    plugin_tag.is_some_and(|t| t.contains("\"rc_tmp\""))
}

/// 为 `plugin_tag` 注入系统元数据（在途临时请求上下文标记 `"rc_tmp":1` / 映射后真实上游模型 `upstream_model`），保留已有 JSON 对象字段；
/// 两者均无需写入时返回 `None`（常规请求零分配）
pub fn attach_plugin_tag_fields(
    plugin_tag: Option<&str>,
    temp_req_ctx: bool,
    upstream_model: Option<&str>,
) -> Option<String> {
    if !temp_req_ctx && upstream_model.is_none() {
        return None;
    }
    let mut v = plugin_tag
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    if temp_req_ctx {
        v["rc_tmp"] = serde_json::json!(1);
    }
    if let Some(m) = upstream_model {
        v["upstream_model"] = serde_json::json!(m);
    }
    Some(v.to_string())
}

/// 读取结算时永久落地的映射后真实上游模型 ID（不受关闭上下文影响；无该键时零 JSON 解析）
pub fn upstream_model_from_plugin_tag(plugin_tag: &str) -> Option<String> {
    if !plugin_tag.contains("\"upstream_model\"") {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(plugin_tag)
        .ok()?
        .get("upstream_model")?
        .as_str()
        .map(str::to_string)
}

/// 预记录日志参数（命名字段，避免位置参数踩坑）
pub struct PendingLog<'a> {
    pub state: &'a Arc<AppState>,
    /// 调用令牌（统一提供 `user_id`、`id` 与所属团队 `team_id`，随 INSERT 一次写入）
    pub token: &'a ApiToken,
    pub model: &'a str,
    pub endpoint: &'a str,
    pub is_stream: i64,
    pub request_content: Option<&'a str>,
    pub upstream_url: Option<&'a str>,
    pub channel: &'a crate::models::Channel,
    pub plugin_tag: Option<&'a str>,
    pub category: Option<&'a str>,
    pub db_model: Option<&'a crate::models::Model>,
    /// 调用方已查得的计费规则（与 `db_model.billing_rule_id` 一致时免查 `resolve_model_meta`）
    pub billing_rule: Option<&'a crate::models::BillingRule>,
    pub forward_eid: Option<&'a str>,
    pub requested_log_id: Option<&'a str>,
    /// 受理时就要能按这个号查询。空则保持空串，由后续结算从响应里提取。
    pub task_id: Option<&'a str>,
    /// 入口门禁预占的内存槽位序号与令牌限额凭证，落库后精确交棒给 DB 行统计与在途字典
    pub inflight_seq: PreLogHold,
}

/// 解析日志 `action_type`：模型真实类型为「媒体工具」时统一落库 `'媒体工具'`（与协议域模态收敛解耦）；
/// 级联规则阶段一模型本身为 `'视频'` 等类型，保持原样不受阶段二媒体工具影响。
#[inline]
pub(crate) fn log_action_type<'a>(
    db_model: Option<&'a crate::models::Model>,
    fallback: &'a str,
) -> &'a str {
    if db_model.and_then(|m| m.type_name.as_deref()) == Some("媒体工具") {
        "媒体工具"
    } else {
        fallback
    }
}

/// 在上游请求发送前预记录一条"处理中"日志（status_code=0），返回 logs 主键 id。
/// 使用户能立即在日志页面看到请求记录，而不必等待上游响应。
/// 存入的信息包括：用户信息、渠道、模型、请求参数、端点、流式标志等。
/// 预记录阶段不存储 upstream_req_content（上游请求参数），因为此时请求尚未真正发送给上游，
/// 该字段在请求完成后由 record_and_bill_inner UPDATE 写入。
/// 预记录阶段即执行 URL 密钥脱敏、Base64 脱敏和上下文开关控制，与最终日志保持数据安全一致性。
pub async fn record_pending_log(p: PendingLog<'_>) -> crate::error::AppResult<i64> {
    let PendingLog {
        state,
        token,
        model,
        endpoint,
        is_stream,
        request_content,
        upstream_url,
        channel,
        plugin_tag,
        category,
        db_model,
        billing_rule,
        forward_eid,
        requested_log_id,
        task_id,
        inflight_seq: hold,
    } = p;
    let fallback_scope = if token.team_id > 0 { format!("team:{}", token.team_id) } else { token.user_id.clone() };
    let scope_key = hold.inflight_seq.as_ref().map(|(key, _, _, _, _)| key.as_str()).unwrap_or(&fallback_scope);
    let _inflight_guard = crate::relay::relay_settings::PreLogInflightGuard::new(scope_key, hold.inflight_seq.as_ref().map(|(_, cat, seq, _, _)| (*cat, *seq)));
    let task_id = task_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    // 已持有模型与同 id 计费规则：元信息与 resolve_model_meta 的 JOIN 同源，免查库；规则停用等不一致时回落查库
    let (meta_cat, billing_pid, enable_log) = match db_model {
        Some(m) if m.billing_rule_id == billing_rule.map(|r| r.id) => (
            m.type_name.clone().unwrap_or_default(),
            billing_rule.map(|r| r.pid.clone()),
            m.enable_log_content,
        ),
        _ => resolve_model_meta(state, model, category, Some(channel), db_model).await,
    };
    let action_type = log_action_type(
        db_model,
        category
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .unwrap_or(meta_cat.as_str()),
    )
    .to_string();
    let generated_log_id = requested_log_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| crate::relay::upstream_headers::resolve_request_log_id(Some(&action_type)));
    let forward_eid: Option<String> = forward_eid.filter(|s| !s.is_empty()).map(|s| s.to_string());

    let channel_config_id = crate::relay::ha::resolve_log_config_id(state, channel).await;
    let is_ha = crate::relay::ha::channel_is_ha_flag(channel);
    let masked_url: Option<String> =
        upstream_url.map(|u| crate::relay::forward::mask_key_in_string(u, &channel.api_key));

    let stored_req = if enable_log > 0 { request_content.map(sanitize_base64) } else { None };

    let sql = state.db.format_query(
        "INSERT INTO logs (log_id, user_id, channel_id, token_id, team_id, model, prompt_tokens, completion_tokens, \
         cached_tokens, cost, status_code, endpoint, error_message, latency_ms, \
         request_content, response_content, is_stream, upstream_url, \
         billing_detail, task_id, action_type, billing_pid, forward_eid, plugin_tag, channel_config_id, is_ha, model_mid, merchant_id, inflight_global_guard, hosting_mode, hosting_account_id, hosting_provider_uid, hosting_locked_discount) \
         VALUES (?, ?, ?, ?, ?, ?, 0, 0, 0, 0.0, 0, ?, NULL, 0, ?, NULL, ?, ?, \
                 '请求处理中', ?, ?, ?, ?, ?, ?, ?, ?, COALESCE((SELECT merchant_id FROM users WHERE id = ?), 0), ?, ?, ?, ?, ?) RETURNING id"
    );

    let sys_ep = endpoint.split_once('|').map(|(s, _)| s).unwrap_or(endpoint);

    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::users::lock_user_lifecycle(&mut tx, &token.user_id, true).await?;
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
            .bind(&token.user_id).fetch_one(&mut *tx).await?;
        if !exists { return Err(crate::error::AppError::Unauthorized); }
    }
    lock_pending_inflight_admission(&mut tx, token, scope_key, &hold, 0).await?;
    let query = sqlx::query_scalar::<_, i64>(&sql)
        .bind(&generated_log_id)
        .bind(&token.user_id)
        .bind(channel.id)
        .bind(token.id)
        .bind(token.team_id.max(0))
        .bind(model)
        .bind(sys_ep)
        .bind(stored_req)
        .bind(is_stream)
        .bind(masked_url.as_deref())
        .bind(task_id)
        .bind(&action_type)
        .bind(&billing_pid)
        .bind(&forward_eid)
        .bind(plugin_tag.unwrap_or(""))
        .bind(channel_config_id)
        .bind(is_ha)
        // 提交时解析到的模型 mid：异步任务终态按此精确结算
        .bind(db_model.map(|m| m.mid.as_str()).unwrap_or(""))
        .bind(&token.user_id)
        .bind(i64::from(hold.inflight_seq.as_ref().is_some_and(|(_, _, _, _, global)| *global)))
        .bind(&channel.hosting_mode)
        .bind(channel.hosting_account_id)
        .bind(channel.hosting_owner_uid.as_deref().unwrap_or(""))
        // 供站模式锁供给折扣，自用模式锁提交时刻的平台路由服务费率，确保异步任务终态按提交快照精确结算
        .bind(channel.effective_hosting_locked_rate());
    let res = query.fetch_one(&mut *tx).await;

    match res {
        Ok(id) => {
            tx.commit().await?;
            crate::relay::upstream_headers::note_request_log_id(&generated_log_id);
            if let Some(m) = db_model {
                crate::relay::model_last_used::record_model_used(m.id);
            }
            state.in_flight_logs.insert(id, std::time::Instant::now());
            drop(_inflight_guard);
            bind_holds_to_log(state, id, hold);
            crate::relay_debug!(
                "[PendingLog] ID={} 日志号={} 模型={} 端点={}",
                id,
                generated_log_id,
                model,
                sys_ep
            );
            Ok(id)
        }
        Err(e) => {
            tracing::warn!(
                "[PendingLog] 预记录失败 user={} model={} log_id={}: {:?}",
                token.user_id,
                model,
                generated_log_id,
                e
            );
            Err(crate::error::AppError::Internal("预扣费日志未创建，请重试".into()))
        }
    }
}

#[inline]
fn bind_holds_to_log(state: &AppState, log_id: i64, hold: PreLogHold) {
    if let Some(h) = hold.quota_hold {
        state.quota_memory.bind_pre_log_to_log(log_id, h);
    }
    if let Some(h) = hold.member_hold {
        super::team_wallet::bind_member_pre_log_to_log(log_id, h);
    }
    if let Some(h) = hold.channel_hold {
        crate::relay::channel_quota::bind_pre_log_to_log(log_id, h);
    }
}

async fn lock_pending_inflight_admission(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    token: &crate::models::ApiToken,
    scope_key: &str,
    hold: &PreLogHold,
    excluded_log_id: i64,
) -> crate::error::AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('relay_inflight:' || $1, 0))")
        .bind(scope_key).execute(&mut **tx).await?;
    let scope_value = if token.team_id > 0 { token.team_id.to_string() } else { token.user_id.clone() };
    let scope_condition = if token.team_id > 0 { "team_id = $1::text::bigint AND team_id > 0" } else { "user_id = $1 AND COALESCE(team_id, 0) = 0" };
    let has_global: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM logs WHERE {scope_condition} AND is_completed = 0 AND status_code IN (0, 200) AND id <> $2 AND inflight_global_guard = 1)"))
        .bind(&scope_value).bind(excluded_log_id).fetch_one(&mut **tx).await?;
    if has_global { return Err(crate::error::AppError::TooManyRequests(crate::relay::relay_settings::INFLIGHT_MSG.into())); }
    if let Some((_, cat, _, limit, global)) = hold.inflight_seq.as_ref() {
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM (SELECT 1 FROM logs WHERE {scope_condition} AND is_completed = 0 AND status_code IN (0, 200) AND id <> $2 AND hosting_mode <> 'self_byok' {} LIMIT $3) AS inflight_sub", if *global { "" } else { cat.count_sql() }))
            .bind(&scope_value).bind(excluded_log_id).bind(limit).fetch_one(&mut **tx).await?;
        if count >= *limit { return Err(crate::error::AppError::TooManyRequests(crate::relay::relay_settings::INFLIGHT_MSG.into())); }
    }
    Ok(())
}

/// 复用既有 `pending_log_id` 时的预占交棒（仅 `mode=2` 首跳免费自用失败切回站点池产生新 hold 时生效；其余 O(1) 跳过）。
/// 若携带 `inflight_seq`，先切 DB `hosting_mode` 再释放内存槽位，保持并发无缝交棒。
pub async fn sync_fallback_pending_holds(
    state: &AppState,
    token: &crate::models::ApiToken,
    log_id: i64,
    channel: &crate::models::Channel,
    cache: &mut AccessCache,
) -> crate::error::AppResult<()> {
    let hold = take_inflight_seq(cache);
    if let Some((scope_key, cat, seq, _, global)) = hold.inflight_seq.as_ref() {
        let _inflight_guard = crate::relay::relay_settings::PreLogInflightGuard::new(scope_key, Some((*cat, *seq)));
        let mut tx = state.db.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        lock_pending_inflight_admission(&mut tx, token, scope_key, &hold, log_id).await?;
        let changed = sqlx::query(
            "UPDATE logs SET hosting_mode = $1, inflight_global_guard = $2 WHERE id = $3 AND status_code = 0",
        )
        .bind(&channel.hosting_mode)
        .bind(i64::from(*global))
        .bind(log_id)
        .execute(&mut *tx)
        .await?;
        if changed.rows_affected() != 1 {
            return Err(crate::error::AppError::Conflict("预扣费日志状态已变化，请重试".into()));
        }
        tx.commit().await?;
    }
    bind_holds_to_log(state, log_id, hold);
    Ok(())
}

/// 从 models 表解析模型元信息（action_type / billing_pid / enable_log_content）
/// 供预记录和最终记录复用，避免代码重复。
/// channel: 可选渠道信息，用于同 model_id 多条记录时精确匹配渠道绑定的 mid，
///          确保 billing_pid 与实际计费规则一致。
/// db_model: 调用方已查询的 Model 记录（主键定位，极快且无歧义）。传 None 时按 model_id 查询。
/// forward_eid 不在此函数查询——各端点在 resolve_forward_rule 时已获取，直接透传给 record_pending_log。
pub async fn resolve_model_meta(
    state: &AppState,
    model_name: &str,
    hint_category: Option<&str>,
    channel: Option<&crate::models::Channel>,
    db_model: Option<&crate::models::Model>,
) -> (String, Option<String>, i64) {
    let mut action_type = String::new();
    let mut billing_pid: Option<String> = None;
    let mut enable_log: i64 = 0;

    // 统一 JOIN 查询，根据是否有 db_model 选择最优 WHERE 条件
    use sqlx::Row;
    let base_select = "SELECT m.mid, m.enable_log_content, \
         t.name as category_name, b.pid as billing_pid \
         FROM models m \
         LEFT JOIN model_types t ON m.type_id = t.id \
         LEFT JOIN billing_rules b ON m.billing_rule_id = b.id";

    let row = if let Some(m) = db_model {
        // 主键精确定位（一次查询、一行结果、无歧义）
        let sql = format!("{} WHERE m.id = ?", base_select);
        sqlx::query(&state.db.format_query(&sql))
            .bind(m.id)
            .fetch_optional(&state.db.pool)
            .await
            .unwrap_or(None)
    } else {
        // 按 model_id 查询 + 类别过滤 + 渠道精确匹配（类别参数化绑定）
        let cat_filter = if hint_category.is_some() {
            " AND t.name = ?"
        } else {
            ""
        };
        let sql = state.db.format_query(&format!(
            "{} WHERE m.model_id = ? AND m.is_active = 1 AND m.is_listed = 1{} ORDER BY m.id",
            base_select, cat_filter
        ));
        let mut query = sqlx::query(&sql).bind(model_name);
        if let Some(cat) = hint_category {
            query = query.bind(cat);
        }
        let mut rows = query.fetch_all(&state.db.pool).await.unwrap_or_default();

        if rows.is_empty() && hint_category.is_some() {
            let fallback_sql = format!(
                "{} WHERE m.model_id = ? AND m.is_active = 1 AND m.is_listed = 1 ORDER BY m.id",
                base_select
            );
            rows = sqlx::query(&state.db.format_query(&fallback_sql))
                .bind(model_name)
                .fetch_all(&state.db.pool)
                .await
                .unwrap_or_default();
        }

        if rows.is_empty() {
            // 模型未入库时仍保留调用方类别提示，避免失败日志 action_type 为空
            if let Some(cat) = hint_category.filter(|c| !c.is_empty()) {
                action_type = cat.to_string();
            }
            return (action_type, billing_pid, enable_log);
        }

        // 优先通过渠道精确匹配，确保 billing_pid 与计费路径一致
        // 渠道 models 字段可能是 mid 或 model_id 格式，两种均尝试匹配
        let target_row = if let Some(ch) = channel {
            let ch_models = ch.get_models();
            if !ch_models.is_empty() {
                rows.iter()
                    .position(|r| {
                        let mid: String = r.try_get("mid").unwrap_or_default();
                        ch_models.contains(&mid)
                    })
                    .or_else(|| {
                        rows.iter()
                            .position(|_| ch_models.contains(&model_name.to_string()))
                    })
            } else {
                None
            }
        } else {
            None
        };
        let idx = target_row.unwrap_or(0);
        Some(rows.into_iter().nth(idx).unwrap())
    };

    let row = match row {
        Some(r) => r,
        None => {
            if let Some(cat) = hint_category.filter(|c| !c.is_empty()) {
                action_type = cat.to_string();
            }
            return (action_type, billing_pid, enable_log);
        }
    };

    action_type = row.try_get("category_name").unwrap_or_default();
    if action_type.is_empty() {
        if let Some(cat) = hint_category.filter(|c| !c.is_empty()) {
            action_type = cat.to_string();
        }
    }
    billing_pid = row.try_get("billing_pid").unwrap_or(None);
    enable_log = row
        .try_get::<i64, _>("enable_log_content")
        .unwrap_or(0);

    crate::relay_debug!(
        "[ModelMeta] 模型={} 类别={} PID={} 日志内容开关={} 来源={}",
        model_name,
        action_type,
        billing_pid.as_deref().unwrap_or("-"),
        enable_log,
        if db_model.is_some() { "pk" } else { "query" }
    );

    (action_type, billing_pid, enable_log)
}

/// 统一记录 Relay 前置拦截与校验失败日志（极简高效，直接传 &token 与可选 &channel，区分 endpoint 与 upstream_url）
pub async fn record_error_log(
    state: &Arc<AppState>,
    token: &ApiToken,
    channel: Option<&crate::models::Channel>,
    model: &str,
    status_code: u16,
    endpoint: &str,
    category: &str,
    error_msg: &str,
) {
    let db_error_msg = extract_error_message(error_msg);
    let (real_ep, ep_up_url) = endpoint.split_once('|').unwrap_or((endpoint, ""));
    let actual_upstream = channel.map(|c| c.base_url.as_str()).unwrap_or(ep_up_url);
    let cat = if !category.is_empty() {
        category
    } else {
        action_type_from_path(real_ep).unwrap_or("其它")
    };
    let prefix = if !cat.is_empty() && cat != "聊天" {
        "tsk_"
    } else {
        "log_"
    };
    let log_id = format!("{}{}", prefix, ulid::Ulid::new().to_string().to_lowercase());
    let sql = state.db.format_query(
        "INSERT INTO logs (log_id, user_id, channel_id, token_id, team_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, status_code, endpoint, error_message, latency_ms, is_stream, upstream_url, action_type, is_completed, merchant_id) VALUES (?, ?, ?, ?, ?, ?, 0, 0, 0, 0.0, ?, ?, ?, 0, 0, ?, ?, 1, COALESCE((SELECT merchant_id FROM users WHERE id = ?), 0))"
    );
    let res = sqlx::query(&sql)
        .bind(&log_id)
        .bind(&token.user_id)
        .bind(channel.map(|c| c.id).unwrap_or(0))
        .bind(token.id)
        .bind(token.team_id.max(0))
        .bind(model)
        .bind(status_code as i32)
        .bind(real_ep)
        .bind(&db_error_msg)
        .bind(actual_upstream)
        .bind(cat)
        .bind(&token.user_id)
        .execute(&state.db.pool)
        .await;
    match res {
        Ok(_) => crate::relay::upstream_headers::note_request_log_id(&log_id),
        Err(e) => crate::relay_debug!("[ErrorLog] 记录错误日志失败: {:?}", e),
    }
}

/// 锁定仍为 pending 的日志预扣凭证；无行则 Ok(None)。
pub async fn lock_pending_prepay(
    db: &crate::db::Database,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    log_id: i64,
) -> Result<Option<(String, f64, f64, f64, f64, i64, i64, i64)>, sqlx::Error> {
    sqlx::query_as(&db.format_query(
        "SELECT user_id, cost, pre_deduct_gift, COALESCE(pre_deduct_voucher, 0.0), COALESCE(coupon_deduct, 0.0), COALESCE(voucher_count_deduct, 0), COALESCE(team_id, 0), merchant_id FROM logs \
         WHERE id = ? AND status_code = 0 FOR UPDATE",
    ))
    .bind(log_id)
    .fetch_optional(&mut **tx)
    .await
}

/// CAS 关闭 status_code=0 的 pending：同行锁读预扣与卡券持仓后原路退回卡券与双钱包。
/// 只有确认关单后才释放内存配额预占；事务未确认时保留预占，避免与并发结算交错少计。
pub async fn close_pending_and_refund(
    state: &Arc<AppState>,
    log_id: i64,
    status_code: i32,
    error_message: &str,
    billing_detail: &str,
) -> bool {
    close_pending_and_refund_inner(state, log_id, status_code, error_message, billing_detail, false).await
}

pub(crate) async fn close_pending_and_refund_inner(
    state: &Arc<AppState>, log_id: i64, status_code: i32, error_message: &str, billing_detail: &str, protect_merchant: bool,
) -> bool {
    let closed = close_pending_preserving_reservations(state, log_id, status_code, error_message, billing_detail, protect_merchant, PendingCloseProof::Unknown).await;
    if !closed { state.in_flight_logs.remove(&log_id); }
    closed
}

/// Disconnection can leave an accepted merchant request unresolved. Keep memory
/// reservations when the database cannot prove that the pending log was closed.
pub(crate) async fn close_disconnected_protected(
    state: &Arc<AppState>, log_id: i64, status_code: i32, error_message: &str,
    evidence: crate::relay::ha::DispatchEvidence,
) {
    let proof = if evidence == crate::relay::ha::DispatchEvidence::NotSent {
        PendingCloseProof::NotSent
    } else {
        PendingCloseProof::Unknown
    };
    if !close_pending_preserving_reservations(state, log_id, status_code, error_message, "客户端连接中断，预扣费已退回", true, proof).await {
        state.in_flight_logs.remove(&log_id);
    }
}

pub(super) enum PendingCloseProof<'a> {
    Unknown,
    NotSent,
    #[cfg(feature = "commercial_plugins")]
    ReleasedAttempts(i64),
    #[cfg_attr(not(feature = "plugin_comfyui"), allow(dead_code))]
    ComfyUnaccepted(Option<(&'a str, i64)>),
}

pub(super) async fn close_pending_preserving_reservations(
    state: &Arc<AppState>, log_id: i64, status_code: i32, error_message: &str, billing_detail: &str, protect_merchant: bool, proof: PendingCloseProof<'_>,
) -> bool {
    let closed = close_pending_and_refund_transaction(state, log_id, status_code, error_message, billing_detail, protect_merchant, proof).await;
    if closed {
        state.in_flight_logs.remove(&log_id);
        state.quota_memory.release_for_log(Some(log_id));
        super::team_wallet::release_member_for_log(Some(log_id));
        crate::relay::channel_quota::release_for_log(Some(log_id));
    }
    closed
}

pub(crate) const MERCHANT_SETTLEMENT_REVIEW_REASON: &str = "商户结算未完成，预扣保留待核对";
#[cfg(feature = "commercial_plugins")]
pub(crate) const MERCHANT_IMAGE_REF_REVIEW_REASON: &str = "商户参考图片数量不一致，预扣保留待核对";

#[cfg(feature = "plugin_comfyui")]
pub(crate) async fn recover_unaccepted_comfy(state: &Arc<AppState>, log_id: i64) -> bool {
    close_pending_preserving_reservations(state, log_id, 408, "商户任务受理超时", "商户任务未下发，预扣费已退回", false, PendingCloseProof::ComfyUnaccepted(None)).await
}

#[cfg(feature = "plugin_comfyui")]
pub(crate) async fn manual_recover_unaccepted_comfy(state: &Arc<AppState>, log_id: i64, queue_id: i64, actor: &str) -> bool {
    close_pending_preserving_reservations(state, log_id, 408, "管理员确认商户任务未下发", "商户任务未下发，预扣费已退回", false, PendingCloseProof::ComfyUnaccepted(Some((actor, queue_id)))).await
}

async fn close_pending_and_refund_transaction(
    state: &Arc<AppState>, log_id: i64, status_code: i32, error_message: &str, billing_detail: &str, protect_merchant: bool, proof: PendingCloseProof<'_>,
) -> bool {
    let not_sent = matches!(&proof, PendingCloseProof::NotSent);
    #[cfg(feature = "commercial_plugins")]
    let released_attempt = match &proof {
        PendingCloseProof::ReleasedAttempts(attempt) => Some(*attempt),
        _ => None,
    };
    #[cfg(feature = "commercial_plugins")]
    let proven_no_acceptance = not_sent || released_attempt.is_some();
    #[cfg(not(feature = "commercial_plugins"))]
    let proven_no_acceptance = not_sent;
    let (recover_unaccepted, manual): (bool, Option<(&str, i64)>) = match proof {
        PendingCloseProof::ComfyUnaccepted(actor) => (true, actor),
        _ => (false, None),
    };
    let mut tx = match state.db.pool.begin().await {
        Ok(tx) => tx,
        Err(e) => {
            crate::relay_debug!("[PendingClose] 开启事务失败 日志ID={}: {:?}", log_id, e);
            return false;
        }
    };

    #[cfg(feature = "commercial_plugins")]
    if let Err(e) = sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await {
        tracing::warn!("[PendingClose] 设置事务隔离级别失败: {:?}", e);
        return false;
    }

    #[cfg(feature = "commercial_plugins")]
    let lifecycle_user: Option<String> = match sqlx::query_scalar("SELECT user_id FROM logs WHERE id = $1")
        .bind(log_id).fetch_optional(&mut *tx).await {
        Ok(user) => user,
        Err(error) => { tracing::warn!("[PendingClose] 查询日志用户失败 日志ID={}: {:?}", log_id, error); return false; }
    };
    #[cfg(feature = "commercial_plugins")]
    if let Some(user) = lifecycle_user.as_deref() {
        if let Err(error) = crate::api::users::lock_user_lifecycle(&mut tx, user, true).await {
            tracing::warn!("[PendingClose] 获取用户生命周期锁失败 日志ID={}: {:?}", log_id, error);
            return false;
        }
    } else if manual.is_none() { return false; }

    #[cfg(not(feature = "commercial_plugins"))]
    if manual.is_some() { return false; }
    #[cfg(feature = "commercial_plugins")]
    if let Some((actor, queue_id)) = manual {
        let locked: Result<Option<i64>, _> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 FOR UPDATE")
            .bind(log_id).fetch_optional(&mut *tx).await;
        if locked.is_err() { return false; }
        if crate::admin_permission::lock_plugin_permission(&mut tx, actor, "plugin:merchant_center", true).await.is_err() { return false; }
        let enabled: Result<Option<i64>, _> = sqlx::query_scalar("SELECT is_enabled FROM plugins WHERE name = 'merchant_center' FOR SHARE")
            .fetch_optional(&mut *tx).await;
        if !matches!(enabled, Ok(Some(1))) { return false; }
        let prior: Result<Option<(i64, String, String)>, _> = sqlx::query_as("SELECT queue_id, actor, source FROM mc_comfy_manual_recoveries WHERE log_id = $1")
            .bind(log_id).fetch_optional(&mut *tx).await;
        match prior {
            Ok(Some((previous_queue, previous_actor, source))) => return previous_queue == queue_id && previous_actor == actor && source == "manual",
            Ok(None) => {}
            Err(_) => return false,
        }
        if !matches!(locked, Ok(Some(_))) { return false; }
    }
    let row = match lock_pending_prepay(&state.db, &mut tx, log_id).await {
        Ok(r) => r,
        Err(e) => {
            crate::relay_debug!("[PendingClose] 锁定日志失败 日志ID={}: {:?}", log_id, e);
            let _ = tx.rollback().await;
            return false;
        }
    };
    let Some((user_id, cost, pre_deduct_gift, pre_voucher, pre_coupon, pre_count, team_id, merchant_id)) = row else {
        let _ = tx.rollback().await;
        return false;
    };
    #[cfg(feature = "commercial_plugins")]
    if let Some(attempt) = released_attempt {
        // The scheduler is only a hint. A live HA retry can have claimed a
        // newer attempt while we waited for the original pending-log lock.
        let proof_sql = format!("SELECT a.merchant_failure_status {RELEASED_MERCHANT_FAILURE_PREDICATE} AND a.log_id=$1 AND a.attempt_no=$2");
        let confirmed = sqlx::query_scalar::<_, i64>(&proof_sql)
            .bind(log_id).bind(attempt).fetch_optional(&mut *tx).await;
        if !matches!(confirmed, Ok(Some(status)) if status == i64::from(status_code)) { return false; }
    }
    let retained = if not_sent {
        release_durable_channel(&mut tx, log_id).await.map(|_| false)
    } else {
        retain_durable_channel(&mut tx, log_id).await
    };
    match retained {
        Ok(true) => {
            // An accepted/unknown upstream request has no zero-cost proof here.
            // Commit only Review and leave log/wallet/token holds unchanged.
            if let Err(error) = tx.commit().await {
                tracing::warn!("[PendingClose] durable review commit failed log_id={}: {:?}", log_id, error);
            }
            return false;
        }
        Ok(false) => {}
        Err(error) => {
            tracing::warn!("[PendingClose] durable evidence preserved log_id={}: {:?}", log_id, error);
            return false;
        }
    }

    #[cfg(feature = "commercial_plugins")]
    if lifecycle_user.as_deref() != Some(user_id.as_str()) { return false; }
    #[cfg(feature = "commercial_plugins")]
    {
        let polling: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1)")
            .bind(log_id).fetch_one(&mut *tx).await;
        if !matches!(polling, Ok(false)) { return false; }
    }
    #[cfg(feature = "commercial_plugins")]
    if merchant_id != 0 {
        let source: Result<String, _> = sqlx::query_scalar("SELECT COALESCE(plugin_tag, '') FROM logs WHERE id = $1")
            .bind(log_id).fetch_one(&mut *tx).await;
        if !matches!(source, Ok(ref tag) if !crate::relay::cascade::merchant_cascade_refund_requires_review(tag, 0)) {
            tracing::warn!("[PendingClose] 商户级联任务或证据不可读取，保留日志ID={}", log_id);
            return false;
        }
    }
    #[cfg(feature = "plugin_comfyui")]
    if recover_unaccepted {
        if merchant_id <= 0 { return false; }
        let incomplete: Result<bool, _> = sqlx::query_scalar("SELECT is_completed = 0 FROM logs WHERE id = $1")
            .bind(log_id).fetch_one(&mut *tx).await;
        if !matches!(incomplete, Ok(true)) { return false; }
        let owner: Result<Option<i64>, _> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
            .bind(&user_id).fetch_optional(&mut *tx).await;
        if !matches!(owner, Ok(Some(id)) if id == merchant_id) { return false; }
        let counts: Result<(i64, i64), _> = sqlx::query_as("SELECT (SELECT COUNT(*) FROM comfyui_request_queue q WHERE q.log_id = $1 OR EXISTS (SELECT 1 FROM comfyui_jobs j WHERE j.queue_id = q.id AND j.log_id = $1)), (SELECT COUNT(*) FROM comfyui_jobs WHERE log_id = $1)")
            .bind(log_id).fetch_one(&mut *tx).await;
        if !matches!(counts, Ok((1, 1))) { return false; }
        let queue: Result<Option<i64>, _> = sqlx::query_scalar("SELECT q.id FROM comfyui_request_queue q JOIN comfyui_jobs j ON j.queue_id = q.id AND j.log_id = $1 WHERE q.log_id = $1 AND q.mc_accept_guard_version = 1 AND q.mc_submit_guard_version = 1 AND q.mc_submit_started = 0 AND q.mc_submit_token IS NULL AND COALESCE(q.prompt_id, '') = '' AND q.mc_delivery_review = 0 AND q.mc_audit_submit_started = 0 AND q.status IN ('queued', 'running') AND q.created_at < CURRENT_TIMESTAMP - INTERVAL '10 minutes' AND COALESCE(j.task_id, '') <> '' AND COALESCE(j.output_url, '') = '' AND COALESCE(j.content_audit_task_id, '') = '' FOR UPDATE OF q, j")
            .bind(log_id).fetch_optional(&mut *tx).await;
        let Ok(Some(queue_id)) = queue else { return false; };
        if manual.is_some_and(|(_, expected_queue)| queue_id != expected_queue) { return false; }
        let (actor, source) = manual.map_or(("", "automatic"), |(actor, _)| (actor, "manual"));
        if sqlx::query("INSERT INTO mc_comfy_manual_recoveries (log_id, queue_id, merchant_id, actor, charge, gift_paid, source) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(log_id).bind(queue_id).bind(merchant_id).bind(actor).bind(cost).bind(pre_deduct_gift).bind(source).execute(&mut *tx).await.is_err() { return false; }
        if sqlx::query("UPDATE comfyui_request_queue SET status = 'cancelled', error_message = $1, finished_at = CURRENT_TIMESTAMP WHERE id = $2")
            .bind(error_message).bind(queue_id).execute(&mut *tx).await.is_err() { return false; }
    } else if merchant_id != 0 {
        let linked: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id WHERE q.log_id = $1 OR j.log_id = $1) OR EXISTS (SELECT 1 FROM comfyui_jobs j WHERE j.log_id = $1)")
            .bind(log_id).fetch_one(&mut *tx).await;
        if !matches!(linked, Ok(false)) {
            tracing::warn!("[PendingClose] 商户 ComfyUI 任务可能已受理，保留日志ID={}", log_id);
            return false;
        }
    }
    #[cfg(not(feature = "plugin_comfyui"))]
    let _ = recover_unaccepted;
    #[cfg(feature = "commercial_plugins")]
    if merchant_id == 0 {
        let evidence: Result<bool, _> = sqlx::query_scalar("SELECT (mc_quota_reservation_version <> 0 OR mc_image_ref_conflict <> 0) OR EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1) OR EXISTS (SELECT 1 FROM mc_ark_settlements WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1)) FROM logs WHERE id = $1")
            .bind(log_id).fetch_one(&mut *tx).await;
        if !matches!(evidence, Ok(false)) {
            tracing::warn!("[PendingClose] 商户额度预留证据异常，保留日志ID={}", log_id);
            let _ = tx.rollback().await;
            return false;
        }
    }
    if protect_merchant && merchant_id != 0 && !proven_no_acceptance {
        tracing::warn!("[PendingClose] 商户预扣保留待核对 日志ID={}", log_id);
        let marked = sqlx::query("UPDATE logs SET error_message = $1 WHERE id = $2 AND merchant_id = $3 AND status_code = 0 AND is_completed = 0 AND COALESCE(error_message, '') = ''")
            .bind(MERCHANT_SETTLEMENT_REVIEW_REASON).bind(log_id).bind(merchant_id).execute(&mut *tx).await;
        if marked.is_ok() { let _ = tx.commit().await; } else { let _ = tx.rollback().await; }
        return false;
    }
    if protect_merchant {
        let owner: Result<Option<i64>, _> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
            .bind(&user_id).fetch_optional(&mut *tx).await;
        let eligible = match owner {
            Ok(Some(current)) => current == merchant_id,
            Ok(None) => merchant_id == 0,
            Err(_) => false,
        };
        if !eligible {
            tracing::warn!("[PendingClose] 用户商户归属异常或读取失败，保留日志ID={}", log_id);
            let _ = tx.rollback().await;
            return false;
        }
    }
    if merchant_id != 0 {
        #[cfg(feature = "commercial_plugins")]
        let valid = merchant_id > 0 && team_id == 0 && pre_count == 0 && pre_voucher == 0.0 && pre_coupon == 0.0
            && super::prepay::validate_merchant_prepayment(cost, pre_deduct_gift).is_ok();
        #[cfg(not(feature = "commercial_plugins"))]
        let valid = false;
        if !valid {
            tracing::warn!("[PendingClose] 商户预扣凭证无效 日志ID={}", log_id);
            let _ = tx.rollback().await;
            return false;
        }
    }
    let cost = crate::money::round_money(cost);
    let pre_deduct_gift = crate::money::round_money(pre_deduct_gift);

    if merchant_id > 0 && cost > 0.0 {
        let owner: Result<Option<String>, _> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1 FOR UPDATE")
            .bind(&user_id).fetch_optional(&mut *tx).await;
        if !matches!(owner, Ok(Some(_))) {
            let _ = tx.rollback().await;
            return false;
        }
    }

    let final_detail = if pre_count > 0 && !billing_detail.contains("按次卡券") {
        format!("{}（模型按次卡券已退回: 1次）", billing_detail)
    } else { billing_detail.to_string() };
    if let Err(e) = sqlx::query(&state.db.format_query(
        "UPDATE logs SET status_code = ?, cost = 0.0, pre_deduct_gift = 0.0, \
         error_message = ?, billing_detail = ?, is_completed = 1, \
         latency_ms = LEAST(2147483647, GREATEST(0, (EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP - created_at)) * 1000)::bigint))::integer \
         WHERE id = ? AND status_code = 0",
    ))
    .bind(status_code)
    .bind(extract_error_message(error_message))
    .bind(&final_detail)
    .bind(log_id)
    .execute(&mut *tx)
    .await
    {
        crate::relay_debug!("[PendingClose] 更新日志失败 日志ID={}: {:?}", log_id, e);
        let _ = tx.rollback().await;
        return false;
    }

    #[cfg(feature = "commercial_plugins")]
    if let Err(e) = crate::api::plugins::merchant_center::profits::reverse_log_profit(&mut tx, log_id).await {
        tracing::warn!("[PendingClose] 商户收益冲回失败 日志ID={}: {:?}", log_id, e);
        let _ = tx.rollback().await;
        return false;
    }

    #[cfg(feature = "commercial_plugins")]
    if merchant_id > 0 {
        if let Err(e) = crate::relay::merchant_reservation::release_pending(&mut tx, log_id, &user_id, merchant_id, cost).await {
            tracing::warn!("[PendingClose] merchant quota reservation release failed log_id={}: {:?}", log_id, e);
            let _ = tx.rollback().await;
            return false;
        }
    }

    let payer_id = match super::team_wallet::resolve_payer_user_id(&state.db, &user_id, team_id).await {
        Ok(payer) => payer,
        Err(error) => { tracing::warn!("[PendingClose] 退款账户不可用 日志ID={}: {:?}", log_id, error); return false; }
    };
    let voucher_refunded = if pre_count > 0 || (cost > 0.0 && pre_voucher > 0.0) {
        match crate::relay::voucher::release_holds(&state.db, &mut tx, &payer_id, log_id).await {
            Ok(v) => v,
            Err(e) => { tracing::warn!("[PendingClose] 退回模型卡券失败 日志ID={}: {:?}", log_id, e); return false; }
        }
    } else { 0.0 };
    #[cfg(feature = "commercial_plugins")]
    let coupon_refunded = if pre_count > 0 || (cost > 0.0 && pre_coupon > 0.0) {
        match crate::api::plugins::marketing_membership::billing::refund_coupon_prepay(state, &mut tx, &payer_id, log_id).await {
            Ok(v) => v,
            Err(e) => { tracing::warn!("[PendingClose] 退回会员卡券失败 日志ID={}: {:?}", log_id, e); return false; }
        }
    } else { 0.0 };
    #[cfg(not(feature = "commercial_plugins"))]
    let coupon_refunded = { let _ = pre_coupon; 0.0 };
    if pre_count <= 0 && cost > 0.0 {
        #[cfg(feature = "commercial_plugins")]
        let refunded = if merchant_id > 0 {
            match crate::api::plugins::merchant_center::pricing::merchant_refund_parts(cost, pre_deduct_gift) {
                Ok((cash, gift)) => refund_merchant_wallet(&mut tx, &user_id, cash, gift).await,
                Err(e) => Err(sqlx::Error::Protocol(format!("merchant refund: {e}"))),
            }
        } else {
            refund_wallet_sql(&mut *tx, &payer_id, cost, pre_deduct_gift, voucher_refunded + coupon_refunded).await
        };
        #[cfg(not(feature = "commercial_plugins"))]
        let refunded = refund_wallet_sql(&mut *tx, &payer_id, cost, pre_deduct_gift, voucher_refunded + coupon_refunded).await;
        if let Err(e) = refunded {
            tracing::warn!("[PendingClose] 退款失败 用户ID={} 日志ID={}: {:?}", user_id, log_id, e);
            return false;
        }
    }
    if let Err(e) = tx.commit().await {
        tracing::warn!("[PendingClose] 提交失败 日志ID={}: {:?}", log_id, e);
        return false;
    }
    true
}

pub(crate) async fn refund_merchant_wallet(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str, balance_refund: f64, gift_refund: f64,
) -> Result<(), sqlx::Error> {
    if [balance_refund, gift_refund].iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err(sqlx::Error::Protocol("merchant refund: invalid wallet amount".into()));
    }
    let result = sqlx::query(
        "UPDATE users SET balance = (balance::text::numeric + $1::float8::text::numeric)::float8, \
         gift_balance = (gift_balance::text::numeric + $2::float8::text::numeric)::float8, updated_at = CURRENT_TIMESTAMP \
         WHERE id = $3 AND CASE WHEN balance > '-Infinity'::float8 AND balance < 'Infinity'::float8 \
         AND gift_balance >= 0 AND gift_balance < 'Infinity'::float8 THEN \
         (balance::text::numeric + $1::float8::text::numeric)::float8::text::numeric = balance::text::numeric + $1::float8::text::numeric AND \
         (gift_balance::text::numeric + $2::float8::text::numeric)::float8::text::numeric = gift_balance::text::numeric + $2::float8::text::numeric \
         ELSE FALSE END",
    ).bind(balance_refund).bind(gift_refund).bind(user_id).execute(&mut **tx).await?;
    if result.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant refund: wallet precision mismatch or owner missing".into())); }
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn refund_settled_merchant_wallet(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str, charge: f64, gift_paid: f64,
) -> Result<(), sqlx::Error> {
    let (cash, gift) = crate::api::plugins::merchant_center::pricing::merchant_refund_parts(charge, gift_paid)
        .map_err(|e| sqlx::Error::Protocol(format!("merchant refund: {e}")))?;
    let result = sqlx::query(
        "WITH amounts AS (SELECT $2::float8::text::numeric AS charge, $3::float8::text::numeric AS cash, $4::float8::text::numeric AS gift), \
         adjusted AS (SELECT u.id, u.balance::text::numeric + a.cash AS cash, u.gift_balance::text::numeric + a.gift AS gift, \
             u.used_quota::text::numeric - a.charge AS used, u.gift_used_quota::text::numeric - a.gift AS gift_used \
             FROM users u CROSS JOIN amounts a WHERE u.id = $1 AND u.balance > '-Infinity'::float8 AND u.balance < 'Infinity'::float8 \
             AND u.gift_balance >= 0 AND u.gift_balance < 'Infinity'::float8 AND u.used_quota >= 0 AND u.used_quota < 'Infinity'::float8 \
             AND u.gift_used_quota >= 0 AND u.gift_used_quota < 'Infinity'::float8) \
         UPDATE users u SET balance = a.cash::float8, gift_balance = a.gift::float8, used_quota = a.used::float8, \
             gift_used_quota = a.gift_used::float8, updated_at = CURRENT_TIMESTAMP FROM adjusted a WHERE u.id = a.id \
             AND a.used >= 0 AND a.gift_used >= 0 AND a.cash::float8::text::numeric = a.cash AND a.gift::float8::text::numeric = a.gift \
             AND a.used::float8::text::numeric = a.used AND a.gift_used::float8::text::numeric = a.gift_used",
    ).bind(user_id).bind(charge).bind(cash).bind(gift).execute(&mut **tx).await?;
    if result.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant refund: settled wallet mismatch".into())); }
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn verify_merchant_quota_timezones(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str, token_tz: &str, site_tz: &str, check_token: bool, check_site: bool,
) -> Result<(Option<i64>, Option<i64>), sqlx::Error> {
    let user: Option<(Option<String>, i64)> = sqlx::query_as("SELECT timezone, mc_quota_timezone_revision FROM users WHERE id = $1 FOR UPDATE")
        .bind(user_id).fetch_optional(&mut **tx).await?;
    let Some((timezone, revision)) = user else { return Err(sqlx::Error::Protocol("merchant quota: user missing".into())) };
    let token_revision = if check_token {
        if crate::time_system::resolve_user_end_timedisplay(None, timezone.as_deref()).name() != token_tz {
            return Err(sqlx::Error::Protocol("merchant quota: cached user timezone changed".into()));
        }
        Some(revision)
    } else { None };
    let site_revision = if check_site {
        let mut settings: Option<(String, i64)> = sqlx::query_as("SELECT value, mc_quota_site_revision FROM settings WHERE key = 'site_settings' FOR SHARE")
            .fetch_optional(&mut **tx).await?;
        if settings.is_none() {
            let defaults = serde_json::to_string(&crate::api::settings::default_site_settings())
                .map_err(|error| sqlx::Error::Protocol(format!("merchant quota: default settings invalid: {error}")))?;
            sqlx::query("INSERT INTO settings (key, value) VALUES ('site_settings', $1) ON CONFLICT (key) DO NOTHING")
                .bind(defaults).execute(&mut **tx).await?;
            settings = sqlx::query_as("SELECT value, mc_quota_site_revision FROM settings WHERE key = 'site_settings' FOR SHARE")
                .fetch_optional(&mut **tx).await?;
        }
        let Some((value, revision)) = settings else { return Err(sqlx::Error::Protocol("merchant quota: site settings missing".into())) };
        let actual = crate::api::plugins::merchant_center::pricing::parse_pricing_timezone(Some(value))
            .map_err(|error| sqlx::Error::Protocol(format!("merchant quota: {error}")))?;
        if actual != site_tz { return Err(sqlx::Error::Protocol("merchant quota: cached site timezone changed".into())); }
        Some(revision)
    } else { None };
    Ok((token_revision, site_revision))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn settle_merchant_wallet(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str, pre: f64, pre_gift: f64, charge: f64, gift_paid: f64,
    prepared: Option<&crate::services::affiliate::PreparedConsumption>,
) -> Result<(), sqlx::Error> {
    if [pre, pre_gift, charge, gift_paid].iter().any(|v| !v.is_finite() || *v < 0.0)
        || pre_gift > pre || gift_paid > charge {
        return Err(sqlx::Error::Protocol("merchant settlement: invalid wallet amounts".into()));
    }
    let result = sqlx::query(
        "WITH amounts AS (SELECT $2::float8::text::numeric AS pre, $3::float8::text::numeric AS pre_gift, \
             $4::float8::text::numeric AS charge, $5::float8::text::numeric AS gift_paid), \
         wallet_amounts AS (SELECT u.id, u.balance::text::numeric + a.pre - a.charge - a.pre_gift + a.gift_paid AS cash, \
             u.gift_balance::text::numeric + a.pre_gift - a.gift_paid AS gift, \
             u.used_quota::text::numeric + a.charge AS used, u.gift_used_quota::text::numeric + a.gift_paid AS gift_used \
             FROM users u CROSS JOIN amounts a WHERE u.id = $1 \
             AND u.balance > '-Infinity'::float8 AND u.balance < 'Infinity'::float8 \
             AND u.gift_balance >= 0 AND u.gift_balance < 'Infinity'::float8 \
             AND u.used_quota > '-Infinity'::float8 AND u.used_quota < 'Infinity'::float8 \
             AND u.gift_used_quota > '-Infinity'::float8 AND u.gift_used_quota < 'Infinity'::float8) \
         UPDATE users u SET balance = v.cash::float8, gift_balance = v.gift::float8, used_quota = v.used::float8, \
             gift_used_quota = v.gift_used::float8, \
             commissioned_recharge_left = CASE WHEN $6::float8 > 0 THEN GREATEST(ROUND((COALESCE(u.commissioned_recharge_left, 0.0) - $6)::numeric, 6)::float8, 0.0) ELSE u.commissioned_recharge_left END, \
             redemption_commission_exempt = CASE WHEN $7::float8 > 0 THEN GREATEST(ROUND((COALESCE(u.redemption_commission_exempt, 0.0) - $7)::numeric, 6)::float8, 0.0) ELSE u.redemption_commission_exempt END, \
             updated_at = CURRENT_TIMESTAMP FROM wallet_amounts v \
         WHERE u.id = v.id AND v.gift >= 0 AND v.cash::float8::text::numeric = v.cash \
             AND v.gift::float8::text::numeric = v.gift AND v.used::float8::text::numeric = v.used \
             AND v.gift_used::float8::text::numeric = v.gift_used",
    ).bind(user_id).bind(pre).bind(pre_gift).bind(charge).bind(gift_paid)
        .bind(prepared.map_or(0.0, |p| p.recharge_principal_take))
        .bind(prepared.map_or(0.0, |p| p.redemption_exempt_take))
        .execute(&mut **tx).await?;
    if result.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant settlement: wallet precision mismatch or owner missing".into())); }
    Ok(())
}

/// 退回预扣冻结的钱包资金至付款人 `users` 行（个人调用为调用者，团队调用为创建者；卡券部分由持仓表归还）。
pub async fn refund_wallet_sql<'e, E>(
    executor: E,
    payer_user_id: &str,
    cost: f64,
    pre_deduct_gift: f64,
    card_refunded: f64,
) -> Result<(), sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    // 赠送退回不超过钱包实付，避免脏数据导致 balance 被扣成负向
    let (balance_refund, gift_refund) =
        crate::money::wallet_refund_parts(cost, pre_deduct_gift, card_refunded);
    if balance_refund <= 0.0 && gift_refund <= 0.0 {
        return Ok(());
    }
    let result = sqlx::query(
        "UPDATE users SET balance = ROUND((balance + $1)::numeric, 6)::double precision, gift_balance = GREATEST(ROUND((gift_balance + $2)::numeric, 6)::double precision, 0), \
         updated_at = CURRENT_TIMESTAMP WHERE id = $3",
    )
    .bind(balance_refund)
    .bind(gift_refund)
    .bind(payer_user_id)
    .execute(executor)
    .await?;
    if result.rows_affected() != 1 {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(())
}

// The released state alone is insufficient: older instances did not qualify
// rejections. Require the typed proof on every attempt, with no later dispatch.
#[cfg(feature = "commercial_plugins")]
const RELEASED_MERCHANT_FAILURE_PREDICATE: &str =
    "FROM channel_quota_reservation_attempts a JOIN logs l ON l.id=a.log_id
     WHERE a.merchant_failure_status IS NOT NULL AND a.protocol_version=1 AND a.state=3
       AND a.updated_at < statement_timestamp() - INTERVAL '1 hour'
       AND l.merchant_id=a.merchant_id AND l.merchant_id>0 AND l.user_id=a.user_id
       AND l.channel_id=a.expected_channel_id AND COALESCE(l.channel_config_id,0)=a.expected_config_id
       AND a.expected_amount=l.cost::text::numeric
       AND l.is_completed=0 AND l.status_code=0 AND l.mc_image_ref_conflict=0
       AND COALESCE(l.post_response,'')=''
       AND NOT EXISTS (SELECT 1 FROM channel_quota_reservation_attempts other WHERE other.log_id=a.log_id
                       AND (other.attempt_no>a.attempt_no OR other.merchant_id<>a.merchant_id OR other.user_id<>a.user_id
                            OR other.protocol_version<>1 OR other.state<>3 OR other.merchant_failure_status IS NULL))
       AND NOT EXISTS (SELECT 1 FROM logs_archive WHERE id=a.log_id)
       AND NOT EXISTS (SELECT 1 FROM mc_billing_receipts WHERE log_id=a.log_id)
       AND NOT EXISTS (SELECT 1 FROM mc_ark_submission_intents WHERE source_log_id=a.log_id)
       AND NOT EXISTS (SELECT 1 FROM mc_manual_refunds WHERE log_id=a.log_id)
       AND NOT EXISTS (SELECT 1 FROM mc_cascade_s1_observations WHERE log_id=a.log_id)
       AND NOT EXISTS (SELECT 1 FROM mc_profit_events WHERE source_log_id=a.log_id)";

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn record_released_merchant_failure(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, status: u16,
) -> Result<(), sqlx::Error> {
    let status = i64::from(super::normalize_error_http_status(status));
    let updated = sqlx::query(
        "UPDATE channel_quota_reservation_attempts SET merchant_failure_status=$2
         WHERE log_id=$1 AND attempt_no=(SELECT MAX(attempt_no) FROM channel_quota_reservation_attempts WHERE log_id=$1)
           AND state=3 AND protocol_version=1 AND merchant_id>0 AND (merchant_failure_status IS NULL OR merchant_failure_status=$2)",
    ).bind(log_id).bind(status).execute(&mut **tx).await?;
    if updated.rows_affected() != 1 {
        return Err(sqlx::Error::Protocol("released merchant failure proof missing or already recorded".into()));
    }
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
async fn recover_released_merchant_failures(state: &Arc<AppState>) {
    use std::sync::atomic::{AtomicI64, Ordering};
    static CURSOR: AtomicI64 = AtomicI64::new(0);
    const BATCH: i64 = 32;
    let sql = format!("SELECT a.log_id,a.attempt_no,a.merchant_failure_status {RELEASED_MERCHANT_FAILURE_PREDICATE}
                       AND a.log_id>$1 ORDER BY a.log_id LIMIT $2");
    let candidates: Vec<(i64,i64,i64)> = match sqlx::query_as(&sql)
        .bind(CURSOR.load(Ordering::Relaxed)).bind(BATCH).fetch_all(&state.db.pool).await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(%error, "[PendingClose] 商户已释放预占恢复扫描失败");
            return;
        }
    };
    let next = if candidates.len() as i64 == BATCH { candidates.last().map_or(0, |row| row.0) } else { 0 };
    CURSOR.store(next, Ordering::Relaxed);
    for (log_id, attempt, status) in candidates {
        if state.in_flight_logs.contains_key(&log_id) { continue; }
        close_pending_preserving_reservations(
            state, log_id, status as i32, "上游确认未受理", "上游确认未受理，预扣费已原路退回",
            true, PendingCloseProof::ReleasedAttempts(attempt),
        ).await;
    }
}

/// 清理孤儿预记录日志（status_code=0 且超过 1 小时）
pub async fn cleanup_orphan_pending_logs(state: &Arc<AppState>) {
    #[cfg(feature = "commercial_plugins")]
    recover_released_merchant_failures(state).await;
    let orphans: Vec<i64> = match sqlx::query_scalar(&state.db.format_query(
        "SELECT l.id FROM logs l \
             WHERE l.is_completed = 0 AND l.status_code = 0 AND l.merchant_id = 0 \
             AND NOT EXISTS (SELECT 1 FROM users u WHERE u.id = l.user_id AND u.merchant_id <> 0) \
             AND created_at < CURRENT_TIMESTAMP - INTERVAL '1 hour'",
    ))
    .fetch_all(&state.db.pool)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            crate::relay_debug!("[OrphanCleanup] 查询孤儿日志失败: {:?}", e);
            return;
        }
    };
    if orphans.is_empty() {
        return;
    }
    crate::relay_debug!(
        "[OrphanCleanup] 发现 {} 条孤儿日志，开始清理",
        orphans.len()
    );
    for log_id in orphans {
        let _ = close_pending_preserving_reservations(
            state,
            log_id,
            408,
            "请求处理超时或连接中断",
            "孤儿日志清理，预扣费已退回",
            true,
            PendingCloseProof::Unknown,
        )
        .await;
    }
}

/// 启动时恢复中断遗留的处理中日志（分批并发平滑处理，防拖死数据库与主线程）
pub async fn recover_interrupted_logs(state: Arc<AppState>) {
    #[cfg(feature = "commercial_plugins")]
    recover_released_merchant_failures(&state).await;
    let candidates: Vec<i64> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT l.id FROM logs l WHERE l.is_completed = 0 AND l.status_code = 0 AND l.merchant_id = 0 AND NOT EXISTS (SELECT 1 FROM users u WHERE u.id = l.user_id AND u.merchant_id <> 0)"),
    )
    .fetch_all(&state.db.pool)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!("[StartupRecover] 查询中断日志失败: {:?}", e);
            return;
        }
    };
    if candidates.is_empty() {
        return;
    }
    // 稍作等待，确保本进程内刚完成 INSERT RETURNING 但尚未写入 in_flight_logs 的并发请求完成登记；
    // 蓝绿热更新时新槽位在旧槽位退出释放 leader 锁前已承载线上流量，必须剔除本进程自身的在途请求。
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let orphans: Vec<i64> = candidates
        .into_iter()
        .filter(|id| !state.in_flight_logs.contains_key(id))
        .collect();
    if orphans.is_empty() {
        return;
    }
    let total = orphans.len();
    tracing::info!(
        "[StartupRecover] 发现 {} 条上次中断遗留的处理中日志，开始并发恢复退费...",
        total
    );
    futures::stream::iter(orphans)
        .for_each_concurrent(16, |log_id| {
            let state = state.clone();
            async move {
                if state.in_flight_logs.contains_key(&log_id) {
                    return;
                }
                let _ = close_pending_and_refund_inner(
                    &state,
                    log_id,
                    503,
                    "服务升级重启，请求被中断",
                    "服务升级中断，预扣费已退回",
                    true,
                )
                .await;
            }
        })
        .await;
    tracing::info!("[StartupRecover] 全部 {} 条中断日志已恢复处理完毕", total);
}

/// Shared durable quota adapter. Call under the log lock, before any channel
/// target lock; token/wallet rows precede the global ordered target lock set.
/// None identifies legacy traffic and preserves its existing accounting contract.
pub(crate) async fn durable_channel_request(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
) -> Result<Option<(String, i64, i64, i64, i64, i64)>, sqlx::Error> {
    let row: Option<(String, i64, Option<i64>, i64)> = sqlx::query_as("SELECT user_id, merchant_id, token_id, COALESCE(team_id,0) FROM logs WHERE id = $1 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut **tx).await?;
    let Some((owner, merchant, token, team)) = row else { return Err(sqlx::Error::Protocol("durable channel log missing".into())); };
    sqlx::query("SELECT id FROM users WHERE id = $1 FOR UPDATE").bind(&owner).execute(&mut **tx).await?;
    if let Some(token) = token.filter(|id| *id > 0) {
        sqlx::query("SELECT id FROM api_tokens WHERE id = $1 FOR UPDATE").bind(token).execute(&mut **tx).await?;
    }
    if team > 0 {
        sqlx::query("SELECT id FROM user_teams WHERE id = $1 FOR UPDATE").bind(team).execute(&mut **tx).await?;
    }
    let attempt: Option<(i64, i64, i64, i64)> = sqlx::query_as("SELECT attempt_no, expected_channel_id, expected_config_id, (expected_amount * 1000000)::bigint FROM channel_quota_reservation_attempts WHERE log_id = $1 AND protocol_version = 1 ORDER BY attempt_no DESC LIMIT 1")
        .bind(log_id).fetch_optional(&mut **tx).await?;
    Ok(attempt.map(|(attempt, channel, config, amount)| (owner, merchant, attempt, channel, config, amount)))
}

/// Validate durable attempt ownership and acquire all historical targets before
/// either positive supplements or refunds, avoiding reversed HA lock order.
pub(crate) async fn lock_durable_settlement_targets(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, channel: i64, config: i64,
) -> Result<bool, sqlx::Error> {
    let Some((owner, merchant, attempt, held_channel, held_config, held)) = durable_channel_request(tx, log_id).await? else { return Ok(false); };
    if channel != held_channel || config != held_config { return Err(sqlx::Error::Protocol("durable settlement target mismatch".into())); }
    let request = crate::relay::channel_quota::persistent::Request { log_id, attempt_no: attempt, user_id: &owner, merchant_id: merchant, channel_id: channel, config_id: config, amount_micros: held };
    crate::relay::channel_quota::persistent::lock_settlement_targets(tx, request).await?;
    let converted: bool = sqlx::query_scalar("SELECT state = 2 FROM channel_quota_reservation_attempts WHERE log_id = $1 AND attempt_no = $2")
        .bind(log_id).bind(attempt).fetch_one(&mut **tx).await?;
    if !converted { return Err(sqlx::Error::Protocol("durable settlement requires converted acceptance".into())); }
    Ok(true)
}

/// Returns true only when this log uses durable quota. Review is an error for
/// accounting callers: roll back the wallet/log, then let close preserve the hold.
pub(crate) async fn finish_durable_channel(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
    channel: i64, config: i64, actual: f64,
) -> Result<bool, sqlx::Error> {
    finish_durable_channel_amounts(tx, log_id, channel, config, actual, actual).await
}

pub(crate) async fn finish_durable_channel_amounts(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
    channel: i64, config: i64, actual: f64, config_actual: f64,
) -> Result<bool, sqlx::Error> {
    let Some((owner, merchant, attempt, held_channel, held_config, held)) = durable_channel_request(tx, log_id).await? else { return Ok(false); };
    if channel != held_channel || config != held_config {
        return Err(sqlx::Error::Protocol("durable channel final target mismatch".into()));
    }
    let micros = durable_channel_micros(actual)?;
    let request = crate::relay::channel_quota::persistent::Request { log_id, attempt_no: attempt, user_id: &owner, merchant_id: merchant, channel_id: channel, config_id: config, amount_micros: held };
    match crate::relay::channel_quota::persistent::finish_with_config(tx, request, crate::relay::channel_quota::persistent::Finish::Convert { actual_micros: micros }, Some(durable_channel_micros(if config > 0 { config_actual } else { actual })?)).await? {
        crate::relay::channel_quota::persistent::Finished::Converted => Ok(true),
        _ => Err(sqlx::Error::Protocol("durable channel requires review".into())),
    }
}

pub(crate) fn durable_channel_micros(amount: f64) -> Result<i64, sqlx::Error> {
    let scaled = amount * crate::money::MONEY_SCALE;
    if !amount.is_finite() || amount < 0.0 || crate::money::round_money(amount) != amount || scaled >= i64::MAX as f64 {
        return Err(sqlx::Error::Protocol("durable channel amount invalid".into()));
    }
    Ok(scaled.round() as i64)
}

/// Unknown acceptance must never turn into a wallet refund during cleanup,
/// disconnect, failed billing compensation or HA termination. No claim mutation.
pub(crate) async fn retain_durable_channel(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
) -> Result<bool, sqlx::Error> {
    let Some((owner, merchant, attempt, channel, config, held)) = durable_channel_request(tx, log_id).await? else { return Ok(false); };
    let state: i64 = sqlx::query_scalar("SELECT state FROM channel_quota_reservation_attempts WHERE log_id = $1 AND attempt_no = $2")
        .bind(log_id).bind(attempt).fetch_one(&mut **tx).await?;
    if state == 3 { return Ok(false); }
    let request = crate::relay::channel_quota::persistent::Request { log_id, attempt_no: attempt, user_id: &owner, merchant_id: merchant, channel_id: channel, config_id: config, amount_micros: held };
    if merchant == 0 {
        // Direct traffic keeps the established retry/refund contract, including
        // ambiguous transport failures. Merchant uncertainty alone retains funds.
        crate::relay::channel_quota::persistent::finish(tx, request, crate::relay::channel_quota::persistent::Finish::Release).await?;
        return Ok(false);
    }
    crate::relay::channel_quota::persistent::finish(tx, request, crate::relay::channel_quota::persistent::Finish::Unknown).await?;
    Ok(true)
}

/// FailBill::http/biz, typed NotSent evidence, or direct legacy transport policy may
/// call this. Release and retry are serialized by the same pending log lock.
pub(crate) async fn release_durable_channel(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
) -> Result<bool, sqlx::Error> {
    let Some((owner, merchant, attempt, channel, config, held)) = durable_channel_request(tx, log_id).await? else { return Ok(false); };
    #[cfg(feature = "commercial_plugins")]
    if merchant > 0 && super::billing_receipt::pending(tx, log_id).await? {
        return Err(sqlx::Error::Protocol("merchant billing receipt already proves acceptance".into()));
    }
    let request = crate::relay::channel_quota::persistent::Request { log_id, attempt_no: attempt, user_id: &owner, merchant_id: merchant, channel_id: channel, config_id: config, amount_micros: held };
    crate::relay::channel_quota::persistent::finish(tx, request, crate::relay::channel_quota::persistent::Finish::Release).await?;
    Ok(true)
}

/// New direct async acceptance is persisted with this snapshot in billing.rs.
/// Legacy logs have no durable attempt and retain their old refund behavior.
pub(crate) async fn refund_direct_durable_quota(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, amount: f64, refund_count: bool,
) -> Result<bool, sqlx::Error> {
    refund_direct_quota_amounts(tx, log_id, [amount; 3], refund_count).await
}

async fn refund_direct_quota_amounts(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, amounts: [f64; 3], refund_count: bool,
) -> Result<bool, sqlx::Error> {
    let Some((_, merchant, _, channel, config, _)) = durable_channel_request(tx, log_id).await? else { return Ok(false); };
    if merchant != 0 { return Ok(false); }
    lock_durable_settlement_targets(tx, log_id, channel, config).await?;
    #[derive(sqlx::FromRow)]
    struct Snapshot {
        token_id: i64, channel_id: i64, config_id: i64,
        token_day: Option<String>, token_week: Option<String>, token_month: Option<String>,
        channel_day: Option<String>, channel_week: Option<String>, channel_month: Option<String>,
        config_day: Option<String>, config_week: Option<String>, config_month: Option<String>,
        token_total_epoch: Option<i64>, token_daily_epoch: Option<i64>, token_weekly_epoch: Option<i64>, token_monthly_epoch: Option<i64>, token_usage_epoch: Option<i64>,
        channel_total_epoch: Option<i64>, channel_daily_epoch: Option<i64>, channel_weekly_epoch: Option<i64>, channel_monthly_epoch: Option<i64>,
        config_total_epoch: Option<i64>, config_daily_epoch: Option<i64>, config_weekly_epoch: Option<i64>, config_monthly_epoch: Option<i64>,
    }
    let s: Snapshot = sqlx::query_as("SELECT * FROM mc_task_quota_period_snapshots WHERE log_id = $1 AND settlement_origin = 'async' FOR SHARE")
        .bind(log_id).fetch_one(&mut **tx).await?;
    let token: i64 = sqlx::query_scalar("SELECT COALESCE(token_id,0) FROM logs WHERE id = $1").bind(log_id).fetch_one(&mut **tx).await?;
    if s.token_id != token || s.channel_id != channel || s.config_id != config { return Err(sqlx::Error::Protocol("direct quota snapshot target mismatch".into())); }
    // Global target order: token first, then channel, then preset. Each dimension
    // is refunded only if its original period AND manual-reset epoch still match.
    for (table, id, day, week, month, epochs, amount) in [
        ("api_tokens", s.token_id, s.token_day.as_deref(), s.token_week.as_deref(), s.token_month.as_deref(), [s.token_total_epoch,s.token_daily_epoch,s.token_weekly_epoch,s.token_monthly_epoch], amounts[0]),
        ("channels", channel, s.channel_day.as_deref(), s.channel_week.as_deref(), s.channel_month.as_deref(), [s.channel_total_epoch,s.channel_daily_epoch,s.channel_weekly_epoch,s.channel_monthly_epoch], amounts[1]),
        ("channel_configs", config, s.config_day.as_deref(), s.config_week.as_deref(), s.config_month.as_deref(), [s.config_total_epoch,s.config_daily_epoch,s.config_weekly_epoch,s.config_monthly_epoch], amounts[2]),
    ] {
        if id <= 0 || (amount == 0.0 && !refund_count) { continue; }
        let [Some(total),Some(daily),Some(weekly),Some(monthly)] = epochs else { return Err(sqlx::Error::Protocol("direct quota snapshot epoch missing".into())); };
        crate::relay::channel_quota::refund_merchant_quota(tx, table, id, amount, day, week, month, (total,daily,weekly,monthly)).await?;
    }
    if refund_count && s.token_id > 0 {
        let Some(epoch) = s.token_usage_epoch else { return Err(sqlx::Error::Protocol("direct quota call epoch missing".into())); };
        sqlx::query("UPDATE api_tokens SET usage_used = usage_used - 1 WHERE id = $1 AND mc_usage_epoch = $2 AND usage_used > 0")
            .bind(s.token_id).bind(epoch).execute(&mut **tx).await?;
    }
    Ok(true)
}

/// Terminal success adjusts only money quota; acceptance already counted once.
/// Returns false for legacy logs. Caller owns the terminal log CAS and transaction.
pub(crate) async fn settle_direct_durable_delta(
    db: &crate::db::Database, tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    log_id: i64, token: Option<i64>, channel: i64, config: i64, deltas: [f64; 3],
    user_timezone: &str, site_timezone: &str,
) -> Result<bool, sqlx::Error> {
    let Some((_, merchant, _, _, _, _)) = durable_channel_request(tx, log_id).await? else { return Ok(false); };
    if merchant != 0 { return Ok(false); }
    lock_durable_settlement_targets(tx, log_id, channel, config).await?;
    let snapshot: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_quota_period_snapshots WHERE log_id = $1 AND settlement_origin = 'async' AND token_id = $2 AND channel_id = $3 AND config_id = $4)")
        .bind(log_id).bind(token.unwrap_or(0)).bind(channel).bind(config).fetch_one(&mut **tx).await?;
    if !snapshot { return Err(sqlx::Error::Protocol("direct durable acceptance snapshot missing".into())); }
    if deltas.iter().any(|delta| !delta.is_finite()) {
        return Err(sqlx::Error::Protocol("direct durable delta invalid".into()));
    }
    if deltas.iter().any(|delta| *delta < 0.0) {
        refund_direct_quota_amounts(tx, log_id, deltas.map(|d| (-d).max(0.0)), false).await?;
    }
    if let Some(id) = token.filter(|_| deltas[0] > 0.0) {
        crate::relay::token_quota::consume_db_only(db, tx, id, deltas[0], 0, user_timezone).await?;
    }
    if deltas[1] > 0.0 {
        crate::relay::channel_quota::consume_channel_in_tx(db, tx, channel, deltas[1], site_timezone).await?;
    }
    if config > 0 && deltas[2] > 0.0 {
        crate::relay::channel_quota::consume_config_in_tx(db, tx, config, deltas[2], site_timezone).await?;
    }
    Ok(true)
}
