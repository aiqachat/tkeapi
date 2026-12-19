/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::relay::cascade::{
    cascade_apply_s1_res_mul, cascade_combine_stages, cascade_format_completed_resp,
    cascade_is_skip_s2, cascade_on_s2_succeeded, cascade_persist_s2_fail, cascade_prepare_poll,
    cascade_s1_raw_from_log, cascade_scrub_and_update_log_tag, cascade_stage2_submit,
    CascadePollPlan,
};
use crate::relay::response_formatter::force_json_task_id;
use crate::AppState;
use futures::StreamExt;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
#[cfg(feature = "commercial_plugins")]
use super::poll_evidence::PollRecovery;

// ── 后台定时轮询器 ──────────────────────────────────────────────

/// 启动后台轮询定时任务（支持优雅关闭：收到 shutdown 信号后完成当前轮询再退出）
/// 周期读 [`RelaySettings::poll_tick_secs`]（缓存，默认 30s）；客户端主动 GET 仍即时。
pub fn start(
    state: Arc<AppState>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // 启动后等待 30 秒再开始第一次轮询，让系统初始化完毕
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(30)) => {},
            _ = shutdown.changed() => {
                crate::relay_debug!("[TaskPoller] 初始化期间收到关闭信号，退出");
                return;
            }
        }
        loop {
            let relay_cfg = crate::relay::relay_settings::get_cached_relay_settings(&state.db).await;
            #[cfg(feature = "commercial_plugins")]
            for _ in 0..16 {
                match crate::relay::proxy::recover_billing_receipt(&state).await {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(error) => {
                        tracing::warn!(%error, "[TaskPoller] 商户结果回执恢复失败");
                        break;
                    }
                }
            }
            if let Err(e) = poll_pending_tasks(&state, relay_cfg.poll_timeout_hours).await {
                tracing::warn!("[TaskPoller] 轮询异常: {}", e);
            }
            #[cfg(feature = "commercial_plugins")]
            if let Err(e) = poll_saved_task_results(&state).await {
                tracing::warn!("[TaskPoller] 商户任务结果恢复扫描失败: {}", e);
            }
            #[cfg(feature = "commercial_plugins")]
            if let Err(error) = refund_stale_merchant_tasks(&state, relay_cfg.poll_timeout_hours).await {
                tracing::warn!(%error, "[TaskPoller] 商户超时退款扫描失败");
            }
            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs(relay_cfg.poll_tick_secs)) => {},
                _ = shutdown.changed() => {
                    crate::relay_debug!("[TaskPoller] 收到关闭信号，退出轮询");
                    return;
                }
            }
        }
    })
}

/// 单批大小与最大批数；超过 `poll_timeout_hours`（默认 24 小时，范围 4–72 小时）仍冻结的任务走 `refund_stale_freezes` 兜底退款。
const POLL_BATCH: i64 = 100;
const POLL_MAX_BATCHES_PER_TICK: u32 = 5;
/// 后台轮询并发度控制在 8（兼顾高吞吐并严格处于火山/Seedance 上游 QPS 频控安全线内）
const CONCURRENT_POLL_LIMIT: usize = 8;
/// 跨 Tick 环形滚动游标，保证在途大批量任务绝对公平调度，杜绝头部垄断与长尾饥饿
static TASK_POLL_CURSOR: AtomicI64 = AtomicI64::new(0);
#[cfg(feature = "commercial_plugins")]
static TASK_RESULT_RECOVERY_CURSOR: AtomicI64 = AtomicI64::new(0);

#[cfg(feature = "commercial_plugins")]
async fn poll_saved_task_results(state: &Arc<AppState>) -> anyhow::Result<()> {
    const RECOVERY_BATCH: i64 = 16;
    let candidates: Vec<(i64, uuid::Uuid, i64)> = sqlx::query_as(
        "SELECT c.log_id, c.attempt_id, a.stage FROM mc_task_poll_claims c \
         JOIN mc_task_poll_attempts a ON a.log_id=c.log_id AND a.attempt_id=c.attempt_id \
         LEFT JOIN mc_task_poll_results r ON r.attempt_id=c.attempt_id \
         JOIN logs l ON l.id=c.log_id AND l.user_id=a.user_id AND l.merchant_id=a.merchant_id AND l.task_id=a.gateway_task_id \
         WHERE c.log_id > $1 AND (c.usage_refresh_after IS NULL OR c.usage_refresh_after <= statement_timestamp()) \
           AND a.stage IN (0,1,2) AND (r.status IN ('succeeded','failed') \
                OR (a.encrypted_plan IS NOT NULL AND (r.attempt_id IS NULL OR r.status IN ('pending','in_progress')))) \
           AND l.merchant_id>0 AND l.status_code=200 AND l.is_completed=0 \
           AND l.billing_detail ILIKE '%冻结%' AND NOT EXISTS (SELECT 1 FROM logs_archive ar WHERE ar.id=l.id) \
           AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_claims x WHERE x.log_id=c.log_id) \
           AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts x WHERE x.log_id=c.log_id) \
         UNION ALL \
         SELECT s.log_id, s.attempt_id, a.stage FROM mc_cascade_s1_cost_receipts s \
         JOIN mc_task_poll_attempts a ON a.log_id=s.log_id AND a.attempt_id=s.attempt_id \
         JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id \
         JOIN logs l ON l.id=s.log_id AND l.user_id=a.user_id AND l.merchant_id=a.merchant_id AND l.task_id=a.gateway_task_id \
         WHERE s.log_id > $1 AND a.stage=1 AND r.status='succeeded' \
           AND l.merchant_id>0 AND l.status_code=200 AND l.is_completed=0 AND l.billing_detail ILIKE '%冻结%' \
           AND NOT EXISTS (SELECT 1 FROM logs_archive ar WHERE ar.id=l.id) \
           AND NOT EXISTS (SELECT 1 FROM mc_task_poll_claims c WHERE c.log_id=s.log_id) \
           AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations o WHERE o.log_id=s.log_id) \
           AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_claims x WHERE x.log_id=s.log_id) \
           AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts x WHERE x.log_id=s.log_id) \
         ORDER BY log_id LIMIT $2",
    ).bind(TASK_RESULT_RECOVERY_CURSOR.load(Ordering::Relaxed)).bind(RECOVERY_BATCH)
        .fetch_all(&state.db.pool).await?;
    let next_cursor = if candidates.len() as i64 == RECOVERY_BATCH {
        candidates.last().map_or(0, |(log_id, _, _)| *log_id)
    } else {
        0
    };
    TASK_RESULT_RECOVERY_CURSOR.store(next_cursor, Ordering::Relaxed);
    futures::stream::iter(candidates)
        .for_each_concurrent(2, |(log_id, attempt, stage)| async move {
            let _ = sync_single_task_inner(state, log_id, false, Some((attempt, stage))).await;
        }).await;
    Ok(())
}

fn pending_freeze_filter(cmp: &str, timeout_hours: u64) -> String {
    format!(
        "is_completed = 0 AND status_code = 200 \
         AND created_at {cmp} CURRENT_TIMESTAMP - INTERVAL '{hours} hours'",
        cmp = cmp,
        hours = timeout_hours.clamp(4, 72)
    )
}

#[cfg(test)]
pub(super) async fn record_poll_failure(state: &AppState, log_id: i64, message: &str) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(&state.db.format_query("UPDATE logs SET error_message = ? WHERE id = ? AND (merchant_id = 0 OR (is_completed = 0 AND status_code = 200))"))
        .bind(message).bind(log_id).execute(&state.db.pool).await?;
    Ok(result.rows_affected())
}

pub(super) fn active_poll_filter(timeout_hours: u64) -> String {
    let recent = pending_freeze_filter(">", timeout_hours);
    #[cfg(feature = "commercial_plugins")]
    let recent = format!("({recent} OR (logs.merchant_id>0 AND logs.is_completed=0 AND logs.status_code=200
        AND logs.billing_detail ILIKE '%冻结%' AND (
            (logs.created_at > CURRENT_TIMESTAMP - INTERVAL '{followup_hours} hours'
                AND EXISTS (SELECT 1 FROM mc_billing_receipts b WHERE b.log_id=logs.id
                    AND b.merchant_id=logs.merchant_id AND b.state=1 AND b.accepted_poll_route IS NOT NULL)
                AND NOT EXISTS (SELECT 1 FROM mc_task_poll_claims c WHERE c.log_id=logs.id)
                AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_claims c WHERE c.log_id=logs.id)
                AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts c WHERE c.log_id=logs.id)
                AND NOT EXISTS (SELECT 1 FROM logs_archive ar WHERE ar.id=logs.id)
                AND (SELECT n.created_at <= CURRENT_TIMESTAMP - INTERVAL '15 minutes'
                    FROM mc_task_poll_attempts a
                    JOIN mc_task_poll_nonterminal_results n ON n.attempt_id=a.attempt_id
                    JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id AND r.status=n.status
                        AND r.response_sha256=n.response_sha256 AND r.response_bytes=n.response_bytes
                    WHERE a.log_id=logs.id AND a.merchant_id=logs.merchant_id AND a.user_id=logs.user_id
                      AND a.gateway_task_id=logs.task_id AND a.model_mid=logs.model_mid
                      AND a.channel_id=logs.channel_id AND a.channel_config_id IS NOT DISTINCT FROM logs.channel_config_id
                      AND a.stage=0 AND a.source IN ('task_status','task_sync','image_sync') AND a.encrypted_plan IS NOT NULL
                    ORDER BY a.created_at DESC, a.attempt_id DESC LIMIT 1))
            OR EXISTS (
            SELECT 1 FROM mc_cascade_media_manifests m
            JOIN mc_cascade_media_operations o ON o.log_id=m.log_id
            JOIN mc_cascade_media_operation_results r ON r.operation_id=o.operation_id
            WHERE m.log_id=logs.id AND m.merchant_id=logs.merchant_id AND m.user_id=logs.user_id
              AND m.gateway_task_id=logs.task_id AND m.protocol_version=1 AND (
                EXISTS (SELECT 1 FROM mc_cascade_media_artifacts a WHERE a.operation_id=o.operation_id
                    AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_applications x WHERE x.operation_id=a.operation_id))
                OR (o.phase='submit' AND r.outcome='not_accepted'
                    AND EXISTS (SELECT 1 FROM mc_cascade_media_applications x WHERE x.operation_id=o.operation_id)
                    AND strpos(logs.post_response, '\"s2_terminal_unaccepted\":\"' || o.operation_id::text || '\"') > 0)
                OR (o.phase='submit' AND r.outcome='accepted'
                    AND r.created_at > CURRENT_TIMESTAMP - INTERVAL '{hours} hours'
                    AND EXISTS (SELECT 1 FROM mc_cascade_media_operation_tools t
                        WHERE t.operation_id=o.operation_id AND t.source_type='cascade'))
            )
        ))))", hours=timeout_hours.clamp(4, 72), followup_hours=2 * timeout_hours.clamp(4, 72));
    #[cfg(feature = "plugin_comfyui")]
    let active = format!("(({recent} OR (is_completed = 0 AND status_code = 200 AND EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id WHERE (q.log_id = logs.id OR j.log_id = logs.id) AND (q.mc_submit_started <> 0 OR logs.merchant_id <> 0) AND COALESCE(q.prompt_id, '') <> ''))) AND NOT EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id WHERE (q.log_id = logs.id OR j.log_id = logs.id) AND (q.mc_delivery_review <> 0 OR (q.mc_audit_submit_started = 1 AND COALESCE(j.content_audit_task_id, '') = '' AND NOT EXISTS (
        SELECT 1 FROM content_security_logs c WHERE c.comfyui_relay_log_id = j.log_id
        AND c.source = 'comfyui_bridge' AND c.media_type = 'video' AND c.status IN ('running', 'done', 'error') AND c.vendor_task_id <> ''
        AND (CASE WHEN c.comfyui_relay_log_id IS NOT NULL THEN c.request_payload::jsonb #>> '{{Tasks,0,Input,Url}}' END) = j.output_url
    )))))");
    #[cfg(not(feature = "plugin_comfyui"))]
    let active = recent;
    active
}

/// 查询未结算异步任务并轮询上游；活跃窗口内遇到接口/系统级异常 0 写库继续轮询，超过 `timeout_hours` 兜底时长后统一退费终结。
/// 按全局游标 `id > ?` 环形分页分批，杜绝头部死循环垄断与长尾任务饥饿；采用受控并发流避免串行 I/O 阻塞。
async fn poll_pending_tasks(state: &Arc<AppState>, timeout_hours: u64) -> anyhow::Result<()> {
    refund_stale_freezes(state, timeout_hours).await;

    let filter = active_poll_filter(timeout_hours);
    for _ in 0..POLL_MAX_BATCHES_PER_TICK {
        let current_cursor = TASK_POLL_CURSOR.load(Ordering::Relaxed);
        let rows: Vec<i64> =
            sqlx::query_scalar(&state.db.format_query(&format!(
                "SELECT id FROM logs WHERE {filter} AND id > ? ORDER BY id ASC LIMIT ?",
                filter = filter
            )))
            .bind(current_cursor)
            .bind(POLL_BATCH)
            .fetch_all(&state.db.pool)
            .await?;

        if rows.is_empty() {
            TASK_POLL_CURSOR.store(0, Ordering::Relaxed);
            break;
        }
        let batch_len = rows.len();
        if let Some(&last_id) = rows.last() {
            TASK_POLL_CURSOR.store(last_id, Ordering::Relaxed);
        }
        crate::relay_debug!(
            "[TaskPoller] 本批待轮询 {} 条 (游标: {} -> {})",
            batch_len,
            current_cursor,
            TASK_POLL_CURSOR.load(Ordering::Relaxed)
        );

        futures::stream::iter(rows)
            .for_each_concurrent(CONCURRENT_POLL_LIMIT, |log_id| {
                let state = Arc::clone(state);
                async move {
                    let _ = sync_single_task(&state, log_id, false).await;
                }
            })
            .await;

        if (batch_len as i64) < POLL_BATCH {
            TASK_POLL_CURSOR.store(0, Ordering::Relaxed);
            break;
        }
    }

    Ok(())
}

/// 超过活跃窗口仍未完成的冻结任务：退款终结，防止预扣永久挂住。
async fn refund_stale_freezes(state: &Arc<AppState>, timeout_hours: u64) {
    let filter = format!("{} AND merchant_id = 0", pending_freeze_filter("<=", timeout_hours));
    #[cfg(feature = "plugin_comfyui")]
    let filter = format!("{filter} AND NOT EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id WHERE (q.log_id = logs.id OR j.log_id = logs.id) AND (q.mc_submit_started <> 0 OR logs.merchant_id <> 0))");
    let stale: Vec<i64> = match sqlx::query_scalar(&state.db.format_query(&format!(
        "SELECT id FROM logs WHERE {filter} ORDER BY id ASC LIMIT 50",
        filter = filter
    )))
    .fetch_all(&state.db.pool)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!("[TaskPoller] 查询僵死冻结失败: {:?}", e);
            return;
        }
    };
    if stale.is_empty() {
        return;
    }
    tracing::warn!(
        "[TaskPoller] 发现 {} 条超过 {} 小时仍冻结，执行兜底退款",
        stale.len(),
        timeout_hours
    );
    for log_id in stale {
        settle_forced_failure(state, log_id, "Task timed out", 408).await;
    }
}

#[cfg(feature = "commercial_plugins")]
async fn refund_stale_merchant_tasks(state: &Arc<AppState>, timeout_hours: u64) -> Result<(), sqlx::Error> {
    // Use a separate cursor so unrecoverable legacy orders cannot starve newer orders.
    static CURSOR: AtomicI64 = AtomicI64::new(0);
    let filter = pending_freeze_filter("<=", timeout_hours);
    let orders = sqlx::query_as::<_, (i64, String, String, String, String, f64, f64)>(
        &format!(r#"SELECT id,user_id,task_id,COALESCE(model,''),COALESCE(model_mid,''),cost,pre_deduct_gift
            FROM logs WHERE {filter} AND merchant_id>0 AND id>$1 AND task_id<>''
            AND billing_detail ILIKE '%冻结%' AND strpos(COALESCE(plugin_tag,''), '"cascade"')=0
            AND EXISTS (SELECT 1 FROM mc_billing_receipts b WHERE b.log_id=logs.id
                AND b.merchant_id=logs.merchant_id AND b.state=1 AND b.accepted_poll_route IS NOT NULL)
            ORDER BY id LIMIT 50"#),
    ).bind(CURSOR.load(Ordering::Relaxed)).fetch_all(&state.db.pool).await?;
    CURSOR.store(if orders.len() == 50 { orders[49].0 } else { 0 }, Ordering::Relaxed);
    futures::stream::iter(orders).for_each_concurrent(2, |(id, user, task, model, mid, cost, gift)| async move {
        // The refund reloads the actual wallet and quota targets from the locked log.
        let meta = SettleFailureMeta {
            cost, pre_deduct_gift: gift, user_id: &user, token_id: None, channel_id: None,
            channel_config_id: None, task_identity: Some((&task, &model, &mid)), team_id: 0,
        };
        super::settle::expire_merchant_task(state, id, &meta, timeout_hours).await;
    }).await;
    Ok(())
}

// ── sync_single_task ────────────────────────────────────────────

/// 后台/手动同步单条任务（同 task_status 的 SELECT 列与级联主流程）
pub async fn sync_single_task(
    state: &Arc<AppState>,
    log_id: i64,
    force: bool,
) -> anyhow::Result<String> {
    sync_single_task_inner(state, log_id, force, None).await
}

async fn sync_single_task_inner(
    state: &Arc<AppState>,
    log_id: i64,
    force: bool,
    recovery_attempt: Option<(uuid::Uuid, i64)>,
) -> anyhow::Result<String> {
    // S2 或域名违规重生成正在提交中：查库前 O(1) 短路，避免重复查库与白调旧上游
    if state.cascade_s2_inflight.contains_key(&log_id) {
        return Ok("阶段二正在提交中，请稍候".to_string());
    }
    if is_async_retry_inflight(log_id) {
        return Ok("异步任务切渠重提交中，请稍候".to_string());
    }

    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
    let mut log = sqlx::query_as::<_, TaskRelayLogRow>(&format_task_relay_sql(state, "id = ?"))
        .bind(log_id)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| anyhow::anyhow!("任务不存在"))?;
    if recovery_attempt.is_some_and(|(_, stage)| {
        log.merchant_id <= 0 || log.status_code != 200 || log.is_completed != 0
            || !matches!(stage, 0 | 1 | 2) || crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag) != (stage != 0)
    })
    {
        anyhow::bail!("待恢复的商户任务冻结状态已变化");
    }
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id > 0 && log.is_completed == 0
        && crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag)
        && crate::relay::cascade::billing::recover_media_artifact(state, log.id).await? {
        log = sqlx::query_as::<_, TaskRelayLogRow>(&format_task_relay_sql(state, "id = ?"))
            .bind(log.id).fetch_one(&state.db.pool).await?;
    }
    #[cfg(feature = "commercial_plugins")]
    ensure_unambiguous_task_owner(state, &log).await?;
    let entry_path = category_to_entry_path(&log.category, &log.endpoint);
    #[cfg(feature = "commercial_plugins")]
    if super::settle::settle_saved_poll_failure(state, &log, entry_path, recovery_attempt).await?.is_some() {
        return Ok("失败已退费".into());
    }

    // 已完成无需再轮询
    if log.is_completed == 1 {
        return Ok("已完成".to_string());
    }
    if log.status_code == 0 {
        if log.merchant_id > 0 && log.category == "图片"
            && log.billing_detail.as_deref() == Some("商户图片同步轮询中") && !log.task_id.is_empty()
        {
            // Historical writers saved only the task ID and this marker before polling.
            anyhow::bail!("旧版图片任务缺少原查询凭证，请按上游任务号核对");
        }
        return Ok("处理中".to_string());
    }
    if log.task_id.is_empty() {
        return Ok("处理中".to_string());
    }
    if crate::relay::forward::awaiting_video_submit(&log.response_content, &log.plugin_tag) {
        return Ok("受理中".to_string());
    }
    if !force
        && crate::relay::cascade::cascade_is_s2_backoff_waiting(
            state,
            &log.post_response,
            &log.plugin_tag,
        )
    {
        return Ok("任务仍在处理中".to_string());
    }

    #[cfg(feature = "commercial_plugins")]
    let refresh = match recovery_attempt {
        Some((attempt, stage)) => PollRecovery::Scheduled { attempt, stage },
        None if force => PollRecovery::Manual,
        None => PollRecovery::Disabled,
    };
    #[cfg(feature = "commercial_plugins")]
    let saved_success = super::poll_evidence::load_saved_poll_success(state, &log, refresh).await?;
    #[cfg(feature = "commercial_plugins")]
    let original_route = if saved_success.is_some() { None } else {
        super::poll_evidence::load_accepted_task_poll_route(state, &log).await?
    };
    #[cfg(feature = "commercial_plugins")]
    let single_stage_route = original_route.as_ref().filter(|route| route.stage == 0);
    #[cfg(feature = "commercial_plugins")]
    let channel = if let Some(saved) = &saved_success {
        saved.settlement_route().channel.clone()
    } else if let Some(route) = single_stage_route {
        route.channel.clone()
    } else {
        fetch_channel_for_task_log(state, &log)
            .await.ok_or_else(|| anyhow::anyhow!("渠道不存在"))?
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let channel = fetch_channel_for_task_log(state, &log)
        .await
        .ok_or_else(|| anyhow::anyhow!("渠道不存在"))?;

    let proto_cat = media_protocol_category(&log.category, &log.endpoint);

    // 模型一次查出，转发规则与结算共用（按提交时 mid 精确定位，见 find_task_model）
    let db_model = crate::relay::proxy::find_task_model(
        state,
        &log.model_mid,
        &log.model,
        category_hint(&log.category),
        Some(&channel),
    )
    .await;

    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut, unused_variables))]
    let (mut resolved, s1_poll_only) = log.resolve_poll_forward(
        state, Some(&channel), db_model.as_ref(),
        #[cfg(feature = "commercial_plugins")]
        saved_success.as_ref().map(|saved| &saved.settlement_route().resolved)
            .or_else(|| single_stage_route.map(|route| &route.resolved)),
        #[cfg(feature = "commercial_plugins")]
        original_route.as_ref(),
    ).await?;

    #[cfg(feature = "commercial_plugins")]
    if crate::relay::cascade::restore_merchant_cascade_pricing(log.merchant_id, &log.billing_features, &log.plugin_tag, &mut resolved).is_err() {
        mark_cascade_pricing_review(state, &log).await;
        anyhow::bail!("商户级联价格凭证无效，请核对任务");
    }
    #[cfg(feature = "commercial_plugins")]
    if log.is_completed == 0 && crate::relay::cascade::merchant_s2_ready_requires_review(log.merchant_id, &log.plugin_tag, &log.post_response, &log.response_content) {
        mark_cascade_pricing_review(state, &log).await;
        anyhow::bail!("商户级联来源凭证无效，请核对任务");
    }

    #[cfg(feature = "commercial_plugins")]
    let poll_model = single_stage_route.map(|route| route.model.clone())
        .unwrap_or_else(|| log.resolve_poll_model(&channel, db_model.as_ref()));
    #[cfg(not(feature = "commercial_plugins"))]
    let poll_model = log.resolve_poll_model(&channel, db_model.as_ref());
    let prepare_poll = || cascade_prepare_poll(
        resolved.is_cascade,
        &log.post_response,
        &channel,
        &resolved,
        &log.plugin_tag,
        &log.task_id,
        &poll_model,
    );
    #[cfg(feature = "commercial_plugins")]
    let prepared = saved_success.as_ref().map_or_else(prepare_poll, |saved| {
        Ok(saved.local_plan(&log, &channel, &resolved))
    });
    #[cfg(not(feature = "commercial_plugins"))]
    let prepared = prepare_poll();
    let plan = match prepared {
        Ok(plan) => plan,
        Err((err_text, status)) => {
            if recovery_attempt.is_some() {
                anyhow::bail!("待恢复的商户任务阶段或轮询目标已变化");
            }
            if log.merchant_id != 0 && !resolved.is_cascade {
                anyhow::bail!("商户任务状态待核对");
            }
            // S2 提交失败且无任务号。商户须在退款事务中核验未发包回执。
            let committed = settle_failure(
                state,
                log_id,
                &err_text,
                status,
                2,
                Some(log.to_failure_meta()),
            )
            .await;
            if log.merchant_id != 0 {
                if !committed {
                    anyhow::bail!("商户任务退款未提交，保留任务等待重试");
                }
                cascade_scrub_and_update_log_tag(state, log_id, &log.plugin_tag).await;
                return Ok("失败已退费".into());
            }
            return Ok(format!("S2 失败: {}", err_text));
        }
    };

    #[cfg(feature = "commercial_plugins")]
    let plan = {
        let mut plan = plan;
        if let Some(route) = original_route.as_ref() { route.overlay_s1(&mut plan); }
        plan
    };
    if force && plan.stage == 2 && plan.poll.task_id.is_empty() {
        let submitted_at = plan.post_resp_json["s2_submitted_at"].as_i64().unwrap_or(0);
        let cd = crate::relay::cascade::S2_MANUAL_RESUBMIT_COOLDOWN_SECS;
        if chrono::Utc::now().timestamp() - submitted_at < cd {
            return Ok(format!("距上次重提不足 {cd} 秒，请稍后再试"));
        }
        let ok = crate::relay::cascade::cascade_maybe_resubmit_s2(
            state,
            &log,
            &channel,
            &resolved,
            &plan.post_resp_json,
            true,
        );
        return Ok(if ok {
            "已触发阶段二重新提交，请稍后刷新查看结果"
        } else {
            "阶段二退避等待中"
        }
        .into());
    }

    #[cfg(feature = "commercial_plugins")]
    let (poll_channel, poll_resolved) = if plan.stage == 1 {
        (plan.poll.channel.as_ref(), plan.poll.resolved.as_ref())
    } else { (&channel, &resolved) };
    #[cfg(feature = "commercial_plugins")]
    let mut progress_proof = None;
    #[cfg(feature = "commercial_plugins")]
    let evidence_result = if let Some(saved) = saved_success {
        Ok(saved.into_poll_result())
    } else {
        super::poll_evidence::dispatch_poll(state, &log, poll_channel, poll_resolved, &plan, "task_sync", refresh).await
    };
    #[cfg(feature = "commercial_plugins")]
    let poll_result = match evidence_result {
        Ok((output, evidence)) => {
            match evidence {
                Some(super::poll_evidence::PollEvidence::Settlement(proof)) => log.poll_evidence = Some(proof),
                Some(super::poll_evidence::PollEvidence::Progress(proof)) => progress_proof = Some(proof),
                None => {}
            }
            Ok(output)
        }
        Err(error) => Err(error),
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let poll_result = run_upstream_poll(state, &log, &channel, &resolved, &plan).await;
    let UpstreamPollOk {
        url,
        body,
        resp_json,
        task_status,
    } = match poll_result {
        Ok(r) => r,
        Err(error @ UpstreamPollFail::Retryable { .. }) => return Err(error.into()),
        Err(UpstreamPollFail::SettlementPending { message }) => {
            anyhow::bail!("{}", message);
        }
        Err(UpstreamPollFail::Settled { message, .. }) => {
            return Ok(format!("上游终态失败: {}", message));
        }
    };
    let CascadePollPlan {
        stage: cascade_stage,
        post_resp_json,
        poll,
    } = plan;
    crate::relay_debug!(
        "[TaskPoller] 日志ID={} 任务ID={} 阶段={} 状态={} URL={}",
        log.id,
        log.task_id,
        cascade_stage,
        task_status,
        url
    );
    #[cfg(feature = "commercial_plugins")]
    let s1_digest = if log.merchant_id != 0 && cascade_stage == 1 && task_status == "succeeded" {
        record_merchant_s1_observation(state, &log, poll.task_id.as_ref(), &body).await
    } else { None };
    let mut body = body;
    if crate::relay::forward::tag_is_video_accept(&log.plugin_tag) {
        force_json_task_id(&mut body, &log.task_id);
    }

    // 组落库体与 GET 同源：腾讯云转 OpenAI 规整化；若发起端点是官方路由且成功，提前转为官方响应体（前置于级联增强）
    let target_type = if cascade_stage == 1 { &poll.resolved.target_type } else { &resolved.target_type };
    let is_tencent =
        !body.is_empty() && crate::relay::forward::is_tencent_target(target_type);
    let tencent_cat = if proto_cat.contains("视频") {
        "视频"
    } else {
        "图片"
    };
    let mut store_body = if is_tencent {
        crate::relay::response_formatter::format_openai(tencent_cat, &body, true, Some(&log.task_id))
    } else {
        body.clone()
    };
    if crate::relay::forward::needs_official_client_wrap(&log.endpoint, &resolved.target_type) {
        let query_path = crate::relay::forward::to_official_query_path(&log.endpoint, &log.task_id);
        let bf = official_wrap_features(&log, &resp_json, &store_body);
        store_body = crate::relay::forward::wrap_official_client(
            &query_path,
            &store_body,
            &log.model,
            &log.request_content,
            &bf,
        );
    }

    // 异步产物终态（非级联 S2）：在 TOS 转存前校验产物域名白名单；开启重生成时无缝切渠或按失败全额退款
    if task_status == "succeeded" && cascade_stage != 2 {
        if let Some(res) = check_and_retry_async_asset_domain(
            state,
            &log,
            &channel,
            &resolved,
            db_model.as_ref(),
            &resp_json,
        )
        .await
        {
            return Ok(res.map_or_else(|(_, why)| why, |()| "产物域名违规，切换子渠重生成中".to_string()));
        }
    }

    // 异步任务终态失败（非级联 S2）：驱动 HA 健康状态机，开启重提且存在健康备渠时无缝切渠原地重提
    if task_status == "failed"
        && cascade_stage != 2
        && try_retry_async_failed_task(
            state,
            &log,
            &channel,
            &resolved,
            db_model.as_ref(),
            &resp_json,
            None,
        )
        .await
    {
        return Ok("异步失败，切换子渠重提中".to_string());
    }

    // S1 成功 → 提交 S2（前裁在 cascade 后台；若跳过 S2 则直接结案并放大倍率）
    let is_skip_s2 = cascade_is_skip_s2(&log.plugin_tag);
    if cascade_stage == 1 && task_status == "succeeded" {
        #[cfg(feature = "commercial_plugins")]
        if s1_poll_only {
            mark_cascade_pricing_review(state, &log).await;
            anyhow::bail!("底座已完成，等待恢复原级联转发规则");
        }
        if !is_skip_s2 {
            #[cfg(feature = "commercial_plugins")]
            if log.merchant_id != 0 {
                super::poll_evidence::handoff_cascade_s1(state, &log).await?;
            }
            let base_video_url = crate::relay::response_formatter::find_urls(&resp_json)
                .into_iter()
                .next()
                .unwrap_or_default();
            cascade_stage2_submit(
                state,
                log.to_s2_submit_ctx(&channel, &base_video_url, &store_body, &resolved),
            );
            return Ok("S2 提交中".to_string());
        } else {
            #[cfg(feature = "commercial_plugins")]
            if log.merchant_id != 0 { super::poll_evidence::handoff_cascade_s1(state, &log).await?; }
            #[cfg(feature = "commercial_plugins")]
            if !crate::relay::cascade::merchant_cascade_usage_scale_valid(&log.billing_features, &store_body, &log.plugin_tag, &log.request_content, &resolved) {
                anyhow::bail!("商户级联 Token 倍率无效，任务保留待核对");
            }
            let Some(mul) = cascade_apply_s1_res_mul(&mut store_body, &log.plugin_tag, &log.request_content, &resolved, None, &log.billing_features).await else {
                anyhow::bail!("商户级联用量缩放失败，任务保留待核对");
            };
            crate::relay_debug!("[Cascade S1 BG 直出] id={} 倍率={:.2} 跳过S2直接结案", log.task_id, mul);
        }
    }

    // 级联 S1：落库体统一 cgt；非级联任务：若上游响应含 model 根字段，覆写回请求模型
    if resolved.is_cascade && cascade_stage == 1 {
        force_json_task_id(&mut store_body, &log.task_id);
    } else if !resolved.is_cascade && !log.model.is_empty() {
        crate::relay::response_formatter::json_root_set(
            &mut store_body,
            "model",
            &serde_json::json!(log.model).to_string(),
        );
    }

    let mut s1_raw = if cascade_stage == 2 {
        cascade_s1_raw_from_log(&log.response_content).to_string()
    } else {
        String::new()
    };
    if task_status != "succeeded" && task_status != "failed" {
        persist_open_poll_progress(
            state,
            &log,
            cascade_stage,
            &s1_raw,
            &store_body,
            #[cfg(feature = "commercial_plugins")]
            progress_proof,
        )
        .await.map_err(|_| anyhow::anyhow!("商户轮询进度凭证未提交，请稍后核对"))?;
        if log.merchant_id > 0 && cascade_stage == 2 && matches!(task_status.as_str(), "pending" | "in_progress") {
            crate::relay::cascade::cascade_maybe_resubmit_s2(state, &log, &channel, &resolved, &post_resp_json, false);
        }
        return Ok(format!("status={}", task_status));
    }

    // S2 成功：后裁/抽帧；未就绪或忙则回处理中，避免重复处理
    let mut _s2_guard = None;
    if cascade_stage == 2 && task_status == "succeeded" {
        #[cfg(feature = "commercial_plugins")]
        if !crate::relay::cascade::merchant_cascade_usage_scale_valid(&log.billing_features, &s1_raw, &log.plugin_tag, &log.request_content, &resolved) {
            anyhow::bail!("商户级联 Token 倍率无效，任务保留待核对");
        }
        _s2_guard = cascade_on_s2_succeeded(
            state,
            log_id,
            &poll,
            &mut s1_raw,
            &mut store_body,
            &log.plugin_tag,
            &log.request_content,
            &log.billing_features,
            log.merchant_id,
            &log.user_id,
            &log.task_id,
            &log.post_response,
            &log.response_content,
        )
        .await;
        if _s2_guard.is_none() {
            return Ok("S2 后处理中".to_string());
        }
    }

    // S2 客户端 callback：有 URL 才组包
    let s2_cb_url = (cascade_stage == 2)
        .then(|| crate::relay::vendor_callback::cb_from_plugin_tag(&log.plugin_tag))
        .flatten();
    let mut s2_cb_body: Option<String> = None;

    if task_status == "succeeded" {
        // TOS → 结算（级联 S2 此时已后处理完）
        if target_type != "comfyui" {
            let user_rf = crate::relay::tos_persist::response_format_from_request(&log.request_content);
            store_body = crate::relay::tos_persist::persist_for_channel(
                state,
                &channel,
                &store_body,
                proto_cat,
                user_rf.as_deref(),
            )
            .await;
        }
        if cascade_stage == 2 {
            store_body = cascade_combine_stages(&s1_raw, &store_body);
            if s2_cb_url.is_some() {
                s2_cb_body = Some(cascade_format_completed_resp(
                    entry_path,
                    &log.category,
                    &store_body,
                    &log.plugin_tag,
                    &log.task_id,
                    &log.model,
                    &crate::relay::proxy::extract_error_message(&store_body),
                    u16::try_from(log.status_code).ok(),
                ));
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if log.merchant_id != 0 && cascade_stage == 1 && is_skip_s2 {
            let allowed = match s1_digest.as_deref() {
                Some(digest) => merchant_skip_s2_observation_allows_settle(state, &log, digest).await,
                None => true,
            };
            if !allowed {
                anyhow::bail!("商户级联转换前观察与本次响应不一致，任务保留待核对");
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if let Some(proof) = log.poll_evidence.as_mut() {
            proof.bind_inputs(&store_body, &resp_json).map_err(|_| anyhow::anyhow!("商户结算输入来源无法确认"))?;
        }
        let committed = settle_success(
            state,
            &log,
            &store_body,
            &resp_json,
            &url,
            &channel,
            cascade_stage,
            db_model.as_ref(),
            &resolved.res_mul,
            #[cfg(feature = "commercial_plugins")]
            s1_digest.as_deref(),
            #[cfg(not(feature = "commercial_plugins"))]
            None,
        )
        .await;
        if log.merchant_id != 0 && !committed {
            #[cfg(feature = "commercial_plugins")]
            if log.poll_evidence.as_ref().is_some_and(|proof| proof.delivery_pending_usage()) {
                return Ok("生成成功，缺少 Token 用量，保留冻结待核对".into());
            }
            anyhow::bail!("商户任务结算未提交，保留任务等待重试");
        }
        #[cfg(feature = "commercial_plugins")]
        if !committed { ensure_unambiguous_task_owner(state, &log).await?; }
        if !log.user_id.is_empty() {
            crate::services::notification::spawn_low_balance_check_throttled(state, &log.user_id);
        }
    } else {
        // 失败：先写日志（S2 含 post_response.stage2），再退费
        let err_text = crate::relay::proxy::extract_error_message(&store_body);
        let status = crate::relay::proxy::infer_error_status_code_from_str(&store_body);
        if cascade_stage == 2 && log.merchant_id == 0 {
            cascade_persist_s2_fail(
                state,
                log_id,
                &post_resp_json,
                &s1_raw,
                &store_body,
                &err_text,
                "Cascade S2 BG",
            )
            .await;
            if s2_cb_url.is_some() {
                s2_cb_body = Some(crate::relay::response_formatter::format_async_task_failed(
                    entry_path,
                    &log.category,
                    &log.task_id,
                    &err_text,
                    Some(status),
                ));
            }
        } else {
            persist_open_poll_response(state, log_id, &store_body, Some(&err_text)).await;
        }
        let committed = settle_failure(
            state,
            log_id,
            &err_text,
            status,
            cascade_stage,
            Some(log.to_failure_meta()),
        )
        .await;
        if log.merchant_id != 0 && !committed {
            anyhow::bail!("商户任务退款未提交，保留任务等待重试");
        }
        if committed && log.merchant_id != 0 && s2_cb_url.is_some() {
            s2_cb_body = Some(crate::relay::response_formatter::format_async_task_failed(
                entry_path, &log.category, &log.task_id, &err_text, Some(status),
            ));
        }
        #[cfg(feature = "commercial_plugins")]
        if !committed { ensure_unambiguous_task_owner(state, &log).await?; }
    }

    // 清理级联 plugin_tag 敏感字段
    cascade_scrub_and_update_log_tag(state, log_id, &log.plugin_tag).await;
    if let (Some(u), Some(cb)) = (s2_cb_url.as_deref(), s2_cb_body.as_deref()) {
        crate::relay::vendor_callback::notify_client(u, cb).await;
    }
    Ok(if task_status == "succeeded" {
        "成功已计费".to_string()
    } else {
        "失败已退费".to_string()
    })
}
