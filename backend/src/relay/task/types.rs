/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::Channel;
use crate::AppState;
use axum::response::Response;

/// 轮询/后台共用 logs 行（FromRow；加字段同步改 SELECT）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct TaskRelayLogRow {
    pub id: i64,
    pub merchant_id: i64,
    pub channel_id: i64,
    pub model: String,
    pub response_content: String,
    pub request_content: String,
    /// ← logs.action_type
    pub category: String,
    pub plugin_tag: String,
    pub upstream_req_content: String,
    pub post_response: String,
    pub is_completed: i64,
    pub status_code: i64,
    pub channel_config_id: Option<i64>,
    pub task_id: String,
    pub user_id: String,
    pub billing_features: String,
    pub cost: f64,
    pub pre_deduct_gift: f64,
    pub token_id: Option<i64>,
    pub billing_detail: Option<String>,
    pub error_message: Option<String>,
    pub forward_eid: String,
    pub endpoint: String,
    pub upstream_url: String,
    /// ← logs.model_mid：提交时解析到的模型 mid（空串为升级前旧记录）
    pub model_mid: String,
    /// 0=个人钱包；>0 扣 user_teams
    pub team_id: i64,
    /// Raw adapter evidence; never loaded from the log or client response.
    #[cfg(feature = "commercial_plugins")]
    #[sqlx(skip)]
    pub poll_evidence: Option<super::poll_evidence::SettlementEvidence>,
    /// ← logs.created_at：任务提交时刻（0 堆分配直解，异步终态结算按提交时刻判定用户专属折扣有效期）
    #[sqlx(default)]
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 接口托管模式："" / "self_byok" / "site_supply"
    #[sqlx(default)]
    pub hosting_mode: String,
    #[sqlx(default)]
    pub hosting_account_id: Option<i64>,
    #[sqlx(default)]
    pub hosting_provider_uid: String,
    #[sqlx(default)]
    pub hosting_locked_discount: Option<f64>,
}

/// 退款/失败结算时复用内存元数据，避免重复回表
#[derive(Debug, Clone, Copy)]
pub(crate) struct SettleFailureMeta<'a> {
    pub cost: f64,
    pub pre_deduct_gift: f64,
    pub user_id: &'a str,
    pub token_id: Option<i64>,
    pub channel_id: Option<i64>,
    pub channel_config_id: Option<i64>,
    pub task_identity: Option<(&'a str, &'a str, &'a str)>,
    pub team_id: i64,
}

impl TaskRelayLogRow {
    /// 转换为阶段二提交入参，避免调用方手动展开多个零散字段
    pub(crate) fn to_s2_submit_ctx(
        &self,
        channel: &Channel,
        base_video_url: &str,
        stage1_response: &str,
        resolved: &crate::relay::forward::ResolvedForward,
    ) -> crate::relay::cascade::CascadeS2SubmitCtx {
        crate::relay::cascade::CascadeS2SubmitCtx {
            task_id: self.task_id.clone(),
            log_id: self.id,
            merchant_id: self.merchant_id,
            user_id: self.user_id.clone(),
            team_id: self.team_id,
            post_response: self.post_response.clone(),
            request_content: self.request_content.clone(),
            upstream_req: self.upstream_req_content.clone(),
            channel: channel.clone(),
            base_video_url: base_video_url.to_string(),
            plugin_tag: self.plugin_tag.clone(),
            stage1_response: stage1_response.to_string(),
            resolved: resolved.clone(),
        }
    }

    /// 提取内存中的计费与预扣元数据，供失败退费直接复用
    pub(crate) fn to_failure_meta(&self) -> SettleFailureMeta<'_> {
        SettleFailureMeta {
            cost: self.cost,
            pre_deduct_gift: self.pre_deduct_gift,
            user_id: &self.user_id,
            token_id: self.token_id,
            channel_id: Some(self.channel_id),
            channel_config_id: self.channel_config_id,
            task_identity: Some((&self.task_id, &self.model, &self.model_mid)),
            team_id: self.team_id,
        }
    }

    /// 提取客户端轮询所需的只读上下文，解耦底层持久化实体
    pub(crate) fn to_poll_ctx<'a>(&'a self, path: &'a str) -> crate::relay::forward::ClientPollCtx<'a> {
        crate::relay::forward::ClientPollCtx {
            path,
            model: &self.model,
            request_content: &self.request_content,
            billing_features: &self.billing_features,
            task_id: &self.task_id,
        }
    }

    /// 异步轮询场景：优先读取提交时持久化的 `plugin_tag.upstream_model` 快照，再按 `res_model_mapping` 与日志快照还原上游模型 ID
    pub(crate) fn resolve_poll_model(
        &self,
        channel: &Channel,
        db_model: Option<&crate::models::Model>,
    ) -> String {
        if let Some(um) = crate::relay::proxy::upstream_model_from_plugin_tag(&self.plugin_tag) {
            return um;
        }
        if !channel.config.contains("res_model_mapping") {
            return crate::relay::router::resolve_model(channel, &self.model, db_model, None).0;
        }
        if let Ok(mut feat) =
            serde_json::from_str::<crate::relay::usage_extractor::ExtractedFeatures>(
                &self.billing_features,
            )
        {
            if feat.resolution.is_none() {
                feat.resolution = feat
                    .size
                    .as_deref()
                    .and_then(crate::relay::usage_extractor::parse_pixel_resolution);
            }
            if feat.resolution.is_some() {
                return crate::relay::router::resolve_model_with_features(
                    channel,
                    &self.model,
                    db_model,
                    &feat,
                )
                .0;
            }
        }
        let req_val = serde_json::from_str::<serde_json::Value>(&self.request_content).ok();
        crate::relay::router::resolve_model_body(channel, &self.model, db_model, req_val.as_ref()).0
    }

    /// 按日志还原轮询转发规则（GET / 后台共用）；无 `poll_path` 时从 `logs.upstream_url` 回填真实提交路径。
    pub(crate) async fn resolve_poll_forward(
        &self,
        state: &AppState,
        channel: Option<&Channel>,
        db_model: Option<&crate::models::Model>,
        #[cfg(feature = "commercial_plugins")]
        accepted: Option<&crate::relay::forward::ResolvedForward>,
        #[cfg(feature = "commercial_plugins")]
        original: Option<&super::poll_evidence::AcceptedPollRoute>,
    ) -> crate::error::AppResult<(crate::relay::forward::ResolvedForward, bool)> {
        use crate::relay::forward as fwd;
        let entry = category_to_entry_path(&self.category, &self.endpoint);
        #[cfg(not(feature = "commercial_plugins"))]
        let accepted: Option<&fwd::ResolvedForward> = None;
        let rule = if let Some(saved) = accepted {
            Some(saved.clone())
        } else {
            fwd::resolve_forward_rule_by_eid(state, &self.forward_eid, &self.category, entry, db_model).await
        };
        #[cfg(feature = "commercial_plugins")]
        let s1_rule = original.and_then(|route| route.s1_poll_only_rule(rule.as_ref(), &self.post_response));
        #[cfg(not(feature = "commercial_plugins"))]
        let s1_rule: Option<fwd::ResolvedForward> = None;
        #[cfg(feature = "commercial_plugins")]
        if original.is_some_and(|route| route.stage == 1) && s1_rule.is_none()
            && !rule.as_ref().is_some_and(|rule| rule.is_cascade)
        {
            mark_cascade_pricing_review(state, self).await;
            return Err(crate::error::AppError::Conflict("商户级联转发规则不可用，请核对任务".into()));
        }
        let s1_poll_only = s1_rule.is_some();
        let mut resolved = match s1_rule.or(rule) {
            Some(r) => r,
            None => fwd::resolve_forward_rule(
                state,
                &self.model,
                &self.category,
                entry,
                channel,
                db_model,
            )
            .await
            .unwrap_or_else(|| {
                channel.map_or_else(fwd::ResolvedForward::default, |c| {
                    fwd::infer_forward_from_base_url(&c.base_url, &self.category, None)
                })
            }),
        };
        if let Some(c) = channel.filter(|_| accepted.is_none() && !s1_poll_only) {
            fwd::refine_target_type(&mut resolved, &c.base_url);
            fwd::apply_channel_provider(&mut resolved, c);
        }
        // TKEAPI 直通：按提交入口还原同源原生轮询模板（OpenAI 兼容入口沿用规则默认 /v1/tasks/${task_id}）
        if resolved.target_type == "tkeapi" {
            if let Some(tpl) = tkeapi_poll_path_from_submit(&self.endpoint) {
                resolved.poll_path = Some(tpl.to_string());
            }
        }
        if let Some(path) = resolved
            .poll_path
            .is_none()
            .then(|| upstream_path_from_url(&self.upstream_url).or_else(|| {
                // 旧 MAGI 任务只在 endpoint 的 raw|upstream 中记录了提交协议。
                if resolved.target_type != "magi_video" { return None; }
                magi_submit_path(&self.endpoint)
            }))
            .flatten()
            .filter(|&p| p != resolved.upstream_path)
        {
            resolved.upstream_path.replace_range(.., path);
        }
        // 级联基因守卫：日志无级联标记时强制降为单阶段，防误触发 S2 导致退款
        if resolved.is_cascade
            && !crate::relay::cascade::cascade_plugin_tag_present(&self.plugin_tag)
        {
            if self.merchant_id != 0 && self.is_completed == 0 {
                #[cfg(feature = "commercial_plugins")]
                mark_cascade_pricing_review(state, self).await;
                return Err(crate::error::AppError::Conflict("商户级联凭证缺失，请核对任务".into()));
            }
            crate::relay_debug!(
                "[TaskPoll] 任务缺少级联基因，降为单阶段 id={}",
                self.task_id
            );
            resolved.is_cascade = false;
        }
        Ok((resolved, s1_poll_only))
    }
}

/// 与 [`TaskRelayLogRow`] 列对齐
pub(crate) const TASK_RELAY_LOG_COLS: &str = "\
id, merchant_id, channel_id, model, \
COALESCE(response_content, '') AS response_content, \
COALESCE(request_content, '') AS request_content, \
COALESCE(action_type, '') AS category, \
COALESCE(plugin_tag, '') AS plugin_tag, \
COALESCE(upstream_req_content, '') AS upstream_req_content, \
COALESCE(post_response, '') AS post_response, \
is_completed, status_code, channel_config_id, \
COALESCE(task_id, '') AS task_id, \
user_id, \
COALESCE(billing_features, '') AS billing_features, \
cost, pre_deduct_gift, token_id, billing_detail, error_message, \
COALESCE(forward_eid, '') AS forward_eid, \
COALESCE(endpoint, '') AS endpoint, \
COALESCE(upstream_url, '') AS upstream_url, \
COALESCE(model_mid, '') AS model_mid, \
COALESCE(team_id, 0) AS team_id, \
created_at, \
COALESCE(hosting_mode, '') AS hosting_mode, \
hosting_account_id, \
COALESCE(hosting_provider_uid, '') AS hosting_provider_uid, \
hosting_locked_discount";

#[inline]
pub(crate) fn format_task_relay_sql(state: &AppState, where_clause: &str) -> String {
    state.db.format_query(&format!(
        "SELECT {TASK_RELAY_LOG_COLS} FROM logs WHERE {where_clause}"
    ))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn ensure_unambiguous_task_owner(state: &AppState, log: &TaskRelayLogRow) -> crate::error::AppResult<()> {
    if log.merchant_id != 0 || log.is_completed != 0 { return Ok(()); }
    let ambiguous: Option<bool> = sqlx::query_scalar("SELECT l.is_completed = 0 AND (l.merchant_id <> 0 OR COALESCE(u.merchant_id, 0) <> 0 OR (l.mc_quota_reservation_version <> 0 OR l.mc_image_ref_conflict <> 0) OR COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) OR EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = l.id) OR EXISTS (SELECT 1 FROM mc_profit_events e WHERE e.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = l.id AND o.user_id = l.user_id)) FROM logs l LEFT JOIN users u ON u.id = l.user_id WHERE l.id = $1")
        .bind(log.id).fetch_optional(&state.db.pool).await?;
    if ambiguous != Some(false) { return Err(crate::error::AppError::Conflict("任务归属存在商户证据，请等待核对".into())); }
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn mark_cascade_pricing_review(state: &AppState, log: &TaskRelayLogRow) {
    if log.merchant_id <= 0 || log.task_id.is_empty() { return; }
    let update = sqlx::query("UPDATE logs SET error_message = $1 WHERE id = $2 AND user_id = $3 AND merchant_id = $4 AND task_id = $5 AND status_code = 200 AND is_completed = 0 AND COALESCE(plugin_tag, '') = $6 AND COALESCE(billing_features, '') = $7 AND COALESCE(post_response, '') = $8 AND COALESCE(response_content, '') = $9 AND COALESCE(error_message, '') = ''")
        .bind(crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).bind(&log.plugin_tag).bind(&log.billing_features).bind(&log.post_response).bind(&log.response_content).execute(&state.db.pool);
    match tokio::time::timeout(std::time::Duration::from_secs(1), update).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => tracing::warn!("[TaskPoll] 级联待核对原因写入失败 log_id={}: {}", log.id, error),
        Err(_) => tracing::warn!("[TaskPoll] 级联待核对原因写入超时 log_id={}", log.id),
    }
}

#[cfg(all(test, feature = "commercial_plugins"))]
pub(crate) async fn preserve_merchant_cascade_s1(state: &AppState, log: &TaskRelayLogRow, response: &str) {
    if log.merchant_id <= 0 || log.task_id.is_empty() { return; }
    let Ok(mut tag) = serde_json::from_str::<serde_json::Value>(&log.plugin_tag) else { return; };
    let mut conflict_tag = tag.clone();
    let Some(conflict) = conflict_tag.get_mut("cascade").and_then(serde_json::Value::as_object_mut) else { return; };
    conflict.insert("mc_s1_save_conflict".into(), serde_json::json!(true));
    let Some(cascade) = tag.get_mut("cascade").and_then(serde_json::Value::as_object_mut) else { return; };
    if cascade.contains_key("mc_s1_observed") { return; }
    cascade.insert("mc_s1_observed".into(), serde_json::json!(true));
    let mut body = response.to_string();
    crate::relay::response_formatter::force_json_task_id(&mut body, &log.task_id);
    let update = sqlx::query("UPDATE logs SET response_content = $1, error_message = CASE WHEN COALESCE(error_message, '') = '' THEN $2 ELSE error_message END, plugin_tag = $3 WHERE id = $4 AND user_id = $5 AND merchant_id = $6 AND task_id = $7 AND status_code = 200 AND is_completed = 0 AND COALESCE(plugin_tag, '') = $8 AND COALESCE(billing_features, '') = $9 AND COALESCE(post_response, '') = $10 AND COALESCE(response_content, '') = $11")
        .bind(&body).bind(crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).bind(tag.to_string()).bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).bind(&log.plugin_tag).bind(&log.billing_features).bind(&log.post_response).bind(&log.response_content).execute(&state.db.pool);
    match tokio::time::timeout(std::time::Duration::from_secs(1), update).await {
        Ok(Ok(result)) if result.rows_affected() == 0 => {
            tracing::warn!("[TaskPoll] 级联 S1 证据未写入，日志状态已变化 log_id={}", log.id);
            // Mark the failed save without overwriting a newer response or an existing error.
            let mark = sqlx::query("UPDATE logs SET plugin_tag = $1, error_message = CASE WHEN COALESCE(error_message, '') = '' THEN $2 ELSE error_message END WHERE id = $3 AND user_id = $4 AND merchant_id = $5 AND task_id = $6 AND status_code = 200 AND is_completed = 0 AND COALESCE(plugin_tag, '') = $7 AND COALESCE(billing_features, '') = $8 AND COALESCE(post_response, '') = $9")
                .bind(conflict_tag.to_string()).bind(crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).bind(&log.plugin_tag).bind(&log.billing_features).bind(&log.post_response).execute(&state.db.pool);
            match tokio::time::timeout(std::time::Duration::from_secs(1), mark).await {
                Ok(Ok(result)) if result.rows_affected() == 0 => tracing::warn!("[TaskPoll] 级联 S1 待核对标记未写入，日志状态已变化 log_id={}", log.id),
                Ok(Ok(_)) => {}
                Ok(Err(error)) => tracing::warn!("[TaskPoll] 级联 S1 待核对标记失败 log_id={}: {}", log.id, error),
                Err(_) => tracing::warn!("[TaskPoll] 级联 S1 待核对标记超时 log_id={}", log.id),
            }
        }
        Ok(Ok(_)) => {}
        Ok(Err(error)) => tracing::warn!("[TaskPoll] 级联 S1 证据写入失败 log_id={}: {}", log.id, error),
        Err(_) => tracing::warn!("[TaskPoll] 级联 S1 证据写入超时 log_id={}", log.id),
    }
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_s1_usage_excerpt(body: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return String::new(); };
    let mut parts = Vec::new();
    collect_s1_usage_numbers(&value, "", &mut parts, 0);
    let mut excerpt = String::new();
    for (key, number) in parts {
        let next = if excerpt.is_empty() { format!("{key}={number}") } else { format!("{excerpt};{key}={number}") };
        if next.len() > 1024 { break; }
        excerpt = next;
    }
    excerpt
}

#[cfg(feature = "commercial_plugins")]
fn s1_usage_number_key(key: &str) -> bool {
    matches!(key,
        "prompt_tokens" | "completion_tokens" | "total_tokens" | "input_tokens" | "output_tokens"
        | "cached_tokens" | "reasoning_tokens" | "cache_read_input_tokens" | "cache_creation_input_tokens"
        | "image_count" | "success_count" | "generated_images" | "output_image_count" | "input_image_count"
        | "input_images" | "reference_tokens" | "duration" | "seconds" | "audio_seconds")
}

#[cfg(feature = "commercial_plugins")]
fn collect_s1_usage_numbers(value: &serde_json::Value, path: &str, out: &mut Vec<(String, String)>, depth: usize) {
    if depth > 6 || out.len() >= 24 { return; }
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                if out.len() >= 24 { return; }
                let next = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                if next.len() > 180 { continue; }
                if s1_usage_number_key(key) {
                    if let Some(number) = child.as_number() {
                        let text = number.to_string();
                        if text.len() <= 24 && !text.contains('e') && !text.contains('E') { out.push((next, text)); }
                    }
                    continue;
                }
                if child.is_object() || child.is_array() { collect_s1_usage_numbers(child, &next, out, depth + 1); }
            }
        }
        serde_json::Value::Array(items) => {
            for (index, child) in items.iter().take(8).enumerate() {
                if out.len() >= 24 { return; }
                collect_s1_usage_numbers(child, &format!("{path}[{index}]"), out, depth + 1);
            }
        }
        _ => {}
    }
}

/// Record the poll-adapter body before task-id rewrite and vendor formatting.
/// The row is not a bill. Skip-S2 settlement still compares this digest with the stored rows.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn record_merchant_s1_observation(state: &AppState, log: &TaskRelayLogRow, poll_task_id: &str, body: &str) -> Option<String> {
    if log.merchant_id <= 0 || log.task_id.is_empty() || log.user_id.is_empty() { return None; }
    let Ok(body_bytes) = i64::try_from(body.len()) else {
        tracing::warn!("[TaskPoll] 级联 S1 观察体过大 log_id={}", log.id);
        return None;
    };
    use sha2::{Digest, Sha256};
    let digest = hex::encode(Sha256::digest(body.as_bytes()));
    let (poll_task_id, poll_source) = if poll_task_id.is_empty() { (log.task_id.as_str(), "gateway_fallback") } else { (poll_task_id, "poll_target") };
    let excerpt = merchant_s1_usage_excerpt(body);
    let write = async {
        let mut tx = state.db.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await?;
        let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 AND task_id = $4 FOR UPDATE")
            .bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).fetch_optional(&mut *tx).await?;
        if locked.is_none() { return Ok::<bool, sqlx::Error>(false); }
        let duplicated: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logs_archive WHERE id = $1)")
            .bind(log.id).fetch_one(&mut *tx).await?;
        if duplicated { return Ok::<bool, sqlx::Error>(false); }
        sqlx::query("INSERT INTO mc_cascade_s1_observations (log_id, user_id, merchant_id, gateway_task_id, poll_task_id, poll_source, body_sha256, body_bytes, usage_excerpt) SELECT id, user_id, merchant_id, $4, $5, $6, $7, $8, $9 FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 AND merchant_id > 0 AND task_id = $4 AND NOT EXISTS (SELECT 1 FROM logs_archive a WHERE a.id = logs.id) ON CONFLICT (log_id, body_sha256) DO NOTHING")
            .bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).bind(poll_task_id).bind(poll_source).bind(&digest).bind(body_bytes).bind(&excerpt).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok::<bool, sqlx::Error>(true)
    };
    match tokio::time::timeout(std::time::Duration::from_secs(1), write).await {
        Ok(Ok(true)) => crate::relay_debug!("[TaskPoll] 级联 S1 转换前观察已记录 log_id={}", log.id),
        Ok(Ok(false)) => tracing::warn!("[TaskPoll] 级联 S1 热日志与归档重复或日志不匹配，不记录观察 log_id={}", log.id),
        Ok(Err(error)) => tracing::warn!("[TaskPoll] 级联 S1 转换前观察写入失败 log_id={}: {}", log.id, error),
        Err(_) => tracing::warn!("[TaskPoll] 级联 S1 转换前观察写入超时 log_id={}", log.id),
    }
    Some(digest)
}

/// Skip-S2 settlement may proceed when this body was not stored, or when it is the only stored body.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn merchant_skip_s2_observation_allows_settle(state: &AppState, log: &TaskRelayLogRow, digest: &str) -> bool {
    let duplicated: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logs_archive WHERE id = $1)")
        .bind(log.id).fetch_one(&state.db.pool).await;
    if !matches!(duplicated, Ok(false)) { return false; }
    let hashes: Result<Vec<String>, _> = sqlx::query_scalar("SELECT DISTINCT body_sha256 FROM mc_cascade_s1_observations WHERE log_id = $1 AND user_id = $2")
        .bind(log.id).bind(&log.user_id).fetch_all(&state.db.pool).await;
    match hashes {
        Ok(hashes) if hashes.is_empty() => true,
        Ok(hashes) if hashes.len() == 1 && hashes[0] == digest => true,
        _ => false,
    }
}

/// Same decision as the pool check, read inside the settlement transaction after the log row lock.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn merchant_skip_s2_observation_allows_settle_tx(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log: &TaskRelayLogRow, digest: &str) -> bool {
    let duplicated: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logs_archive WHERE id = $1)")
        .bind(log.id).fetch_one(&mut **tx).await;
    if !matches!(duplicated, Ok(false)) { return false; }
    let hashes: Result<Vec<String>, _> = sqlx::query_scalar("SELECT DISTINCT body_sha256 FROM mc_cascade_s1_observations WHERE log_id = $1 AND user_id = $2")
        .bind(log.id).bind(&log.user_id).fetch_all(&mut **tx).await;
    match hashes {
        Ok(hashes) if hashes.is_empty() => true,
        Ok(hashes) if hashes.len() == 1 && hashes[0] == digest => true,
        _ => false,
    }
}

/// 异步轮询、视频样片二阶段与原生取消/列表共用：按日志字段还原上游渠道
/// （自用托管 `self_byok` 解密还原；其余走 `router::fetch_channel` 并为供站补回锁价）
pub(crate) async fn hydrate_channel_from_log(
    state: &AppState,
    channel_id: i64,
    channel_config_id: Option<i64>,
    hosting_mode: &str,
    hosting_account_id: Option<i64>,
    model: &str,
    hosting_locked_discount: Option<f64>,
) -> Option<Channel> {
    #[cfg(feature = "commercial_plugins")]
    if hosting_mode == crate::models::channel::HOSTING_MODE_SELF {
        if let Some(acc_id) = hosting_account_id {
            return crate::api::plugins::api_hosting::hydrate_self_hosting_channel_by_id(
                state,
                acc_id,
                model,
                hosting_locked_discount,
            )
            .await;
        }
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = (hosting_mode, hosting_account_id, model);
    let mut ch = crate::relay::router::fetch_channel(state, channel_id, channel_config_id).await?;
    if ch.is_site_supply_hosting() && ch.hosting_locked_discount.is_none() {
        ch.hosting_locked_discount = hosting_locked_discount;
    }
    Some(ch)
}

pub(crate) async fn fetch_channel_for_task_log(
    state: &AppState,
    log: &TaskRelayLogRow,
) -> Option<Channel> {
    hydrate_channel_from_log(
        state,
        log.channel_id,
        log.channel_config_id,
        &log.hosting_mode,
        log.hosting_account_id,
        &log.model,
        log.hosting_locked_discount,
    )
    .await
}

/// 未结案才写轮询体；`err=None` 时 COALESCE 保留原 error_message（如 POLL_FAIL）。
pub(crate) async fn persist_open_poll_response(state: &AppState, log_id: i64, body: &str, err: Option<&str>) {
    let stored = crate::relay::proxy::sanitize_base64(body);
    persist_open_poll_fields(state, log_id, &stored, err, None).await;
}

/// Preserve the observed S1 body and the S2 postprocessing source on progress writes.
#[cfg(feature = "commercial_plugins")]
pub(super) fn cascade_poll_response_guards(plugin_tag: Option<&str>) -> (bool, bool) {
    let tag = plugin_tag.and_then(|tag| serde_json::from_str::<serde_json::Value>(tag).ok());
    (
        tag.as_ref().is_some_and(|tag| tag.pointer("/cascade/mc_s1_observed").is_some()),
        tag.as_ref().is_some_and(|tag| tag.pointer("/cascade/s2_postprocessing").is_some()),
    )
}

pub(crate) async fn persist_open_poll_fields(state: &AppState, log_id: i64, body: &str, err: Option<&str>, post: Option<&str>) {
    #[cfg(feature = "commercial_plugins")]
    {
        let result: Result<(), sqlx::Error> = async {
            let mut tx = state.db.pool.begin().await?;
            sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
            let row: Option<(String, i64, Option<String>)> = sqlx::query_as("SELECT user_id, merchant_id, plugin_tag FROM logs WHERE id = $1 AND is_completed = 0 FOR UPDATE")
                .bind(log_id).fetch_optional(&mut *tx).await?;
            let Some((user_id, merchant_id, plugin_tag)) = row else { return Ok(()); };
            let polling: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1)")
                .bind(log_id).fetch_one(&mut *tx).await?;
            if polling { return Ok(()); }
            let (s1_observed, s2_postprocessing) = cascade_poll_response_guards(plugin_tag.as_deref().filter(|_| merchant_id != 0));
            if s1_observed {
                sqlx::query("UPDATE logs SET error_message = COALESCE($1, error_message), post_response = COALESCE($2, post_response) WHERE id = $3 AND is_completed = 0")
                    .bind(err).bind(post).bind(log_id).execute(&mut *tx).await?;
                tx.commit().await?;
                return Ok(());
            }
            if s2_postprocessing && err.is_none() && post.is_none() { return Ok(()); }
            if merchant_id == 0 {
                let current: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR SHARE")
                    .bind(user_id).fetch_optional(&mut *tx).await?;
                let evidence: bool = sqlx::query_scalar("SELECT (mc_quota_reservation_version <> 0 OR mc_image_ref_conflict <> 0) OR COALESCE(mc_has_merchant_snapshot_evidence(billing_features), FALSE) OR EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1) OR EXISTS (SELECT 1 FROM mc_profit_events WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_ark_settlements WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1)) FROM logs WHERE id = $1")
                    .bind(log_id).fetch_one(&mut *tx).await?;
                if current.is_some_and(|id| id != 0) || evidence { return Ok(()); }
            }
            sqlx::query("UPDATE logs SET response_content = $1, error_message = COALESCE($2, error_message), post_response = COALESCE($3, post_response) WHERE id = $4 AND is_completed = 0")
                .bind(body).bind(err).bind(post).bind(log_id).execute(&mut *tx).await?;
            tx.commit().await?;
            Ok(())
        }.await;
        if let Err(error) = result { tracing::warn!("[TaskPoll] 轮询响应写入失败: {}", error); }
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = sqlx::query(&state.db.format_query("UPDATE logs SET response_content = ?, error_message = COALESCE(?, error_message), post_response = COALESCE(?, post_response) WHERE id = ? AND is_completed = 0"))
            .bind(body).bind(err).bind(post).bind(log_id).execute(&state.db.pool).await;
    }
}

/// GET / TaskPoller 中间态落库；S2 仍 combine 便于读；若内容未变且无错则跳过写入以降低 DB 压力。
pub(super) async fn persist_open_poll_progress(
    state: &AppState,
    log: &TaskRelayLogRow,
    cascade_stage: u8,
    s1_raw: &str,
    store_body: &str,
    #[cfg(feature = "commercial_plugins")] proof: Option<super::poll_evidence::NonterminalPollProof>,
) -> Result<(), sqlx::Error> {
    let body = if cascade_stage == 2 {
        (!store_body.is_empty()).then(|| std::borrow::Cow::Owned(crate::relay::cascade::cascade_combine_stages(s1_raw, store_body)))
    } else {
        Some(std::borrow::Cow::Borrowed(store_body))
    };
    let changed = body.as_deref().filter(|body| *body != log.response_content.as_str());
    #[cfg(feature = "commercial_plugins")]
    if let Some(proof) = proof {
        let stored = changed.map(crate::relay::proxy::sanitize_base64);
        return super::poll_evidence::complete_nonterminal(state, log, proof, stored.as_deref()).await
            .inspect_err(|error| tracing::warn!(log_id = log.id, %error, "商户轮询进度提交失败"));
    }
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id != 0 { return Ok(()); }
    if let Some(body) = changed {
        persist_open_poll_response(state, log.id, body, None).await;
    }
    Ok(())
}

/// 结案失败对外体：已有 `status:failed` 则保留并固定 id；否则补齐约定体
pub(crate) fn ensure_client_async_failed(
    raw_path: &str,
    category: &str,
    task_id: &str,
    formatted: &str,
    err_src: &str,
    status_code: Option<u16>,
) -> String {
    // 错误源收口：JSON 体只认结构化错误字段（无错误字段→空，走默认英文文案），
    // 防止把处理中/成功快照等非错误 JSON 整段泄漏进 error.message；纯文本/HTML 才走全文提取。
    let err = match serde_json::from_str::<serde_json::Value>(err_src) {
        Ok(v) => crate::relay::response_formatter::extract_error_message_from_value(&v)
            .unwrap_or_default(),
        Err(_) => crate::relay::proxy::extract_error_message(err_src),
    };
    #[cfg(feature = "commercial_plugins")]
    let mapped = {
        let match_hay = if err_src.trim().is_empty() {
            err.as_str()
        } else {
            err_src
        };
        crate::api::plugins::error_mapping::rewrite_relay_text_only(match_hay)
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let mapped: Option<std::convert::Infallible> = None;
    let msg_input = if err.is_empty() {
        "Generation failed"
    } else {
        err.as_str()
    };
    let redacted_msg = mapped
        .is_none()
        .then(|| crate::relay::proxy::redact_user_error_message(msg_input));
    let redacted = redacted_msg
        .as_deref()
        .is_some_and(|r| r == "生成失败" && err != "生成失败");
    #[cfg(feature = "commercial_plugins")]
    let eff_status = mapped.as_ref().and_then(|rw| rw.status_code).or(status_code);
    #[cfg(not(feature = "commercial_plugins"))]
    let eff_status = status_code;
    // 仅当已有合法失败 JSON（且已包含 failed 状态）时保留透传并固定 id
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(formatted) {
        if !redacted && crate::relay::response_formatter::is_failed_task_status(&v) {
            let mut s = formatted.to_string();
            if let Some(c) = eff_status.filter(|c| (400..600).contains(c)) {
                if v.pointer("/error/code")
                    .and_then(|v| v.as_str()?.parse::<u16>().ok())
                    .is_some_and(|n| (400..600).contains(&n) && n != c)
                {
                    crate::relay::response_formatter::json_replace_fields(
                        &mut s,
                        &[("code", &format!("\"{c}\""))],
                    );
                }
            }
            let old_id = crate::relay::response_formatter::find_id(&v);
            if !task_id.is_empty() && !old_id.is_empty() && old_id != task_id {
                crate::relay::response_formatter::json_replace_str(&mut s, &old_id, task_id);
            }
            #[cfg(feature = "commercial_plugins")]
            if let Some(ref rw) = mapped {
                s = crate::api::plugins::error_mapping::rewrite_error_payload(
                    &s,
                    &rw.text,
                    rw.status_code,
                );
            }
            return crate::relay::proxy::sanitize_error_message(&s);
        }
    }
    #[cfg(feature = "commercial_plugins")]
    let (final_msg, final_status) = match mapped {
        Some(rw) => (
            crate::relay::proxy::sanitize_error_message(&rw.text),
            eff_status,
        ),
        None => (
            redacted_msg.unwrap_or_default(),
            if redacted { Some(502) } else { status_code },
        ),
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let (final_msg, final_status) = {
        let _ = mapped;
        (
            redacted_msg.unwrap_or_default(),
            if redacted { Some(502) } else { status_code },
        )
    };
    crate::relay::response_formatter::format_async_task_failed_with_msg(
        raw_path,
        category,
        task_id,
        &final_msg,
        final_status,
    )
}

pub(crate) fn json_poll_response(body: String) -> Response {
    Response::builder()
        .status(200)
        .header("Content-Type", "application/json")
        .header("Cache-Control", "no-store")
        .body(axum::body::Body::from(body))
        .unwrap()
}

/// 将多模态复合类型（`媒体工具` / 旧 `封装`）按发起端点还原为具体协议模态（`图片` / `音频` / `视频`）；
/// 其他单一类型原样透传。用于响应格式化、TOS 转存及默认入口推导，不影响 `logs.action_type` 落库值。
#[inline]
pub(crate) fn media_protocol_category<'a>(category: &'a str, endpoint: &str) -> &'a str {
    if matches!(category, "媒体工具" | "封装") {
        let ep = endpoint.split('|').next().unwrap_or(endpoint);
        if ep.contains("image") {
            "图片"
        } else if ep.contains("audio") {
            "音频"
        } else {
            "视频"
        }
    } else {
        category
    }
}

/// 类别 → 默认入口路径（媒体工具按发起端点区分图片/视频入口）
pub(crate) fn category_to_entry_path(category: &str, endpoint: &str) -> &'static str {
    match media_protocol_category(category, endpoint) {
        "视频" | "媒体工具" => "/v1/video/generations",
        "图片" => "/v1/images/generations",
        "3D" | "3d" => "/v1/3d/generations",
        _ => "/v1/tasks",
    }
}

/// 非空类别给选模/计费作 type hint
#[inline]
pub(crate) fn category_hint(category: &str) -> Option<&str> {
    (!category.is_empty()).then_some(category)
}

pub(super) fn magi_submit_path(endpoint: &str) -> Option<&str> {
    let (_, path) = endpoint.split_once('|')?;
    upstream_path_from_url(path)
}

/// 提取 `logs.upstream_url` 的路径段（去域名、`?query` 与末尾 `/`）；空或根路径返回 `None`。
pub(crate) fn upstream_path_from_url(upstream_url: &str) -> Option<&str> {
    let raw = upstream_url.split('?').next()?.trim();
    let path = match raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
    {
        Some(rest) => &rest[rest.find('/')?..],
        None if raw.starts_with('/') => raw,
        None => return None,
    };
    let clean = path.trim_end_matches('/');
    (!clean.is_empty()).then_some(clean)
}

/// 为 `target_type == "tkeapi"` 按提交落库的 `log.endpoint` 映射到同源原生轮询路径模板（前后台 100% 一致，零竞态，零分配）；
/// 返回含 `${task_id}` 占位的模板，由 `send_poll_request` 统一替换（快返任务真实上游 ID 为 `plugin_tag.upstream_task`，非 `log.task_id`）；
/// OpenAI 兼容入口返回 `None`，沿用规则默认 `poll_path = "/v1/tasks/${task_id}"`。
pub(crate) fn tkeapi_poll_path_from_submit(submit_endpoint: &str) -> Option<&'static str> {
    let ep = submit_endpoint.split(['|', '?']).next().unwrap_or("").trim().trim_end_matches('/');
    Some(match ep {
        "/api/v3/contents/generations/tasks" => "/api/v3/contents/generations/tasks/${task_id}",
        "/compatible/ark/api/v3/contents/generations/tasks" => {
            "/compatible/ark/api/v3/contents/generations/tasks/${task_id}"
        }
        "/v2/generations" => "/v2/generations/${task_id}",
        "/v1/images/omni-image" => "/v1/images/omni-image/${task_id}",
        "/v1/images/multi-image2image" => "/v1/images/multi-image2image/${task_id}",
        "/v2/video_generation" => "/v2/query/video_generation/${task_id}",
        "/v1/generate" => "/v1/task/${task_id}",
        _ if ep.starts_with("/text-to-video/")
            || ep.starts_with("/image-to-video/")
            || ep.starts_with("/omni-video/")
            || ep.starts_with("/draft-to-video/") => "/tasks?task_ids=${task_id}",
        _ if ep.starts_with("/ent/v2/") => "/ent/v2/tasks/${task_id}/creations",
        _ if ep.starts_with("/api/v1/services/aigc/") || ep.starts_with("/api/v1/tools/") => {
            "/api/v1/tasks/${task_id}"
        }
        _ => return None,
    })
}
