//! Durable cascade handoff and media submission evidence. Merchant P is priced
//! from frozen rules and usage; supplier procurement bills never replace it.
//! This module does not authorize polling or commit wallet changes.

use crate::error::{AppError, AppResult};
use crate::relay::usage_extractor::ExtractedFeatures;
use sha2::{Digest, Sha256};


pub(crate) struct CascadeCostIdentity<'a> {
    pub log_id: i64,
    pub merchant_id: i64,
    pub user_id: &'a str,
    pub gateway_task_id: &'a str,
}

/// The receipt must refer to the complete, pre-format/pre-scaling S1 poll body.
/// A usage excerpt or a digest without that body is insufficient for pricing.
pub(crate) struct CascadeS1CostEvidence<'a> {
    pub identity: CascadeCostIdentity<'a>,
    pub poll_task_id: &'a str,
    pub raw_body: &'a str,
    pub body_sha256: &'a str,
    pub body_bytes: i64,
}

fn invalid(reason: &str) -> AppError {
    AppError::Conflict(format!("级联交接证据待核对：{reason}"))
}

fn same_identity(left: &CascadeCostIdentity<'_>, right: &CascadeCostIdentity<'_>) -> bool {
    left.log_id == right.log_id && left.merchant_id == right.merchant_id
        && left.user_id == right.user_id && left.gateway_task_id == right.gateway_task_id
}

/// The caller holds the source log lock and has authenticated a zero-cost S1
/// failure. Durable media registration and S1 handoff use the same log lock.
pub(crate) async fn s1_full_refund_allowed(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    log: &crate::relay::task::TaskRelayLogRow,
    upstream_task: &str,
) -> Result<bool, sqlx::Error> {
    let Ok(tag) = serde_json::from_str::<serde_json::Value>(&log.plugin_tag) else { return Ok(false); };
    let Some(cascade) = tag.get("cascade").and_then(serde_json::Value::as_object) else { return Ok(false); };
    if upstream_task.is_empty()
        || cascade.get("s1_task_id").and_then(serde_json::Value::as_str) != Some(upstream_task)
        || ["mc_s1_observed", "mc_s1_save_conflict", "s2_ready", "s2_postprocessing"].iter().any(|key| cascade.contains_key(*key))
    {
        return Ok(false);
    }
    for body in [&log.post_response, &log.response_content].into_iter().filter(|body| !body.is_empty()) {
        let Ok(saved) = serde_json::from_str::<serde_json::Value>(body) else { return Ok(false); };
        let status = crate::relay::response_formatter::extract_raw_status(&saved);
        if !saved.is_object() || saved.get("stage1").is_some() || saved.get("stage2").is_some()
            || crate::relay::task::normalize_task_status(&status) == "succeeded"
            || !crate::relay::response_formatter::find_urls(&saved).is_empty()
        {
            return Ok(false);
        }
    }
    sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM mc_cascade_s1_cost_receipts WHERE log_id=$1) \
         AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_manifests WHERE log_id=$1) \
         AND NOT EXISTS (SELECT 1 FROM plugin_volcengine_enhance_logs WHERE relay_log_id=$1) \
         AND NOT EXISTS (SELECT 1 FROM plugin_tencent_enhance_logs WHERE relay_log_id=$1) \
         AND NOT EXISTS (SELECT 1 FROM mc_task_poll_attempts a LEFT JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id \
                         WHERE a.log_id=$1 AND (a.stage=2 OR r.status='succeeded'))",
    ).bind(log.id).fetch_one(&mut **tx).await
}

fn money_micro(value: f64) -> AppResult<i64> {
    let scaled = value * crate::money::MONEY_SCALE;
    // f64 cannot represent i64::MAX exactly; reject the boundary before casting.
    if !scaled.is_finite() || value < 0.0 || scaled.round() >= i64::MAX as f64
        || crate::money::round_money(value) != value {
        return Err(invalid("金额精度或范围无效"));
    }
    Ok(scaled.round() as i64)
}

/// A committed registration is required before entering a plugin that may submit
/// paid work. A dropped handle is unresolved; never recreate it to retry a send.
pub(crate) struct MediaOperation {
    pub(super) id: uuid::Uuid,
    log_id: i64,
}

pub(super) async fn begin_media_operation(
    state: &crate::AppState, log_id: i64, expected_post: &str,
) -> AppResult<MediaOperation> {
    artifact_cipher(&state.config.encryption_key)?;
    let mut tx = state.db.pool.begin().await?;
    let row: Option<(i64, String, String, String, String)> = sqlx::query_as("SELECT merchant_id, user_id, task_id, COALESCE(plugin_tag, ''), COALESCE(post_response, '') FROM logs WHERE id = $1 AND merchant_id > 0 AND status_code = 200 AND is_completed = 0 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut *tx).await?;
    let Some((merchant, user, task, tag, post)) = row else { return Err(invalid("媒体操作来源不在冻结态")); };
    if post != expected_post { return Err(invalid("媒体操作提交快照已变化")); }
    let identity = CascadeCostIdentity { log_id, merchant_id: merchant, user_id: &user, gateway_task_id: &task };
    require_s1_handoff(&mut tx, &identity).await?;
    let parsed: serde_json::Value = serde_json::from_str(&tag).map_err(|_| invalid("媒体操作标签无效"))?;
    if parsed.pointer("/cascade/s2_ready").is_some() {
        return Err(invalid("媒体操作阶段不允许提交"));
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_media_manifests WHERE log_id = $1)")
        .bind(log_id).fetch_one(&mut *tx).await?;
    if !exists {
        let post: serde_json::Value = serde_json::from_str(&post).map_err(|_| invalid("媒体初始提交体无效"))?;
        let prior: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM plugin_volcengine_enhance_logs WHERE relay_log_id = $1) OR EXISTS (SELECT 1 FROM plugin_tencent_enhance_logs WHERE relay_log_id = $1)")
            .bind(log_id).fetch_one(&mut *tx).await?;
        // Only the first submission from the protected entry may establish a root.
        // Existing submitting/accepted work is historical uncertainty, never backfilled.
        if prior || post.get("stage2").is_some() { return Err(invalid("历史媒体提交无法证明完整性")); }
        sqlx::query("INSERT INTO mc_cascade_media_manifests (log_id, merchant_id, user_id, gateway_task_id, protocol_version) VALUES ($1,$2,$3,$4,1)")
            .bind(log_id).bind(merchant).bind(&user).bind(&task).execute(&mut *tx).await?;
    }
    let root: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_media_manifests WHERE log_id = $1 AND merchant_id = $2 AND user_id = $3 AND gateway_task_id = $4 AND protocol_version = 1)")
        .bind(log_id).bind(merchant).bind(&user).bind(&task).fetch_one(&mut *tx).await?;
    let open: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_media_operations o WHERE o.log_id = $1 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operation_results r WHERE r.operation_id = o.operation_id))")
        .bind(log_id).fetch_one(&mut *tx).await?;
    if !root || open { return Err(invalid("媒体提交权已有未确认操作或身份冲突")); }
    require_media_registration_clear(&mut tx, log_id).await?;
    let polling: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id=$1) OR EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id=$1) OR EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id=$1)")
        .bind(log_id).fetch_one(&mut *tx).await?;
    if polling { return Err(invalid("已有任务查询或取消凭证，禁止并行提交")); }
    let post_json: serde_json::Value = serde_json::from_str(&post).map_err(|_| invalid("重提来源无效"))?;
    if let Some(stage2) = post_json.get("stage2") {
        let previous = crate::relay::response_formatter::find_id(stage2);
        if previous.is_empty() {
            let rejected: bool = sqlx::query_scalar("SELECT COALESCE((SELECT r.outcome = 'not_accepted' FROM mc_cascade_media_operations o LEFT JOIN mc_cascade_media_operation_results r ON r.operation_id = o.operation_id WHERE o.log_id = $1 AND o.phase = 'submit' ORDER BY o.attempt_version DESC LIMIT 1), FALSE)")
                .bind(log_id).fetch_one(&mut *tx).await?;
            if !rejected || post_json.get("s2_next_at").and_then(serde_json::Value::as_i64).is_none() { return Err(invalid("S2 尚无已确认未受理结果或重试调度凭证")); }
        } else {
            // Known acceptance permits the existing timeout-resubmit contract.
            // The old task stays in the manifest for independent procurement
            // reconciliation; it does not change merchant P.
            let statuses: Vec<String> = sqlx::query_scalar("SELECT t.status FROM plugin_volcengine_enhance_logs t JOIN mc_cascade_media_operation_tools x ON x.provider = 'volc' AND x.tool_log_id = t.id JOIN mc_cascade_media_operations o ON o.operation_id = x.operation_id JOIN mc_cascade_media_operation_results r ON r.operation_id = o.operation_id WHERE o.log_id = $1 AND t.relay_log_id = $1 AND t.task_id = $2 AND t.source_type = 'cascade' UNION ALL SELECT t.status FROM plugin_tencent_enhance_logs t JOIN mc_cascade_media_operation_tools x ON x.provider = 'tencent' AND x.tool_log_id = t.id JOIN mc_cascade_media_operations o ON o.operation_id = x.operation_id JOIN mc_cascade_media_operation_results r ON r.operation_id = o.operation_id WHERE o.log_id = $1 AND t.relay_log_id = $1 AND t.task_id = $2 AND t.source_type = 'cascade'")
                .bind(log_id).bind(previous).fetch_all(&mut *tx).await?;
            if statuses.len() != 1 || !matches!(statuses[0].as_str(), "failed" | "processing" | "succeeded") { return Err(invalid("S2 尚无唯一已确认受理任务")); }
        }
    }
    let operation = insert_media_operation(&mut tx, log_id, "submit", &post).await?;
    tx.commit().await?;
    Ok(operation)
}

// The caller holds the source log lock.
async fn require_media_registration_clear(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
) -> AppResult<()> {
    let unapplied: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_media_artifacts a JOIN mc_cascade_media_operations o ON o.operation_id=a.operation_id WHERE o.log_id=$1 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_applications x WHERE x.operation_id=a.operation_id))")
        .bind(log_id).fetch_one(&mut **tx).await?;
    if unapplied { return Err(invalid("已有恢复产物尚未应用，禁止重新发包")); }
    let legacy: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_media_operations o LEFT JOIN mc_cascade_media_operation_results r ON r.operation_id = o.operation_id WHERE o.log_id = $1 AND (o.attempt_version IS NULL OR o.source_post_sha256 IS NULL OR (r.operation_id IS NOT NULL AND (r.outcome IS NULL OR r.evidence IS NULL))))")
        .bind(log_id).fetch_one(&mut **tx).await?;
    if legacy { return Err(invalid("历史操作未绑定 attempt，需先核对")); }
    Ok(())
}

// The caller holds the source log lock through commit.
async fn insert_media_operation(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, phase: &str, post: &str,
) -> AppResult<MediaOperation> {
    let version: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(attempt_version), 0) FROM mc_cascade_media_operations WHERE log_id = $1")
        .bind(log_id).fetch_one(&mut **tx).await?;
    let version = version.checked_add(1).ok_or_else(|| invalid("媒体操作版本溢出"))?;
    let id = uuid::Uuid::new_v4();
    let snapshot = hex::encode(Sha256::digest(post.as_bytes()));
    sqlx::query("INSERT INTO mc_cascade_media_operations (operation_id, log_id, phase, attempt_version, source_post_sha256) VALUES ($1,$2,$3,$4,$5)")
        .bind(id).bind(log_id).bind(phase).bind(version).bind(snapshot).execute(&mut **tx).await?;
    Ok(MediaOperation { id, log_id })
}

/// Use only when dispatch was never entered, or when an authenticated adapter
/// supplies explicit non-acceptance. HTTP status/text alone is not such proof.
pub(crate) async fn finish_unaccepted_media_operation(
    state: &crate::AppState, operation: MediaOperation, evidence: &str, artifact: Option<&MediaArtifact>,
) -> AppResult<()> {
    let log_id = operation.log_id;
    close_media_operation(state, operation, "not_accepted", evidence, artifact, None).await?;
    if artifact.is_some() { recover_media_artifact(state, log_id).await?; }
    Ok(())
}

const VOLC_PRECROP_FAILURE: &str = "volc_precrop_terminal_failure_no_s2_dispatch";
const TENCENT_PRECROP_FAILURE: &str = "tencent_precrop_terminal_failure_no_s2_dispatch";

pub(crate) struct FailedPreCrop {
    pub(super) provider: &'static str,
    pub(super) task_id: String,
    pub(super) message: String,
}

/// The caller received this exact crop task's authenticated failed terminal
/// from the adapter and has not entered S2 dispatch.
pub(super) async fn finish_failed_precrop(
    state: &crate::AppState, operation: MediaOperation, crop: &FailedPreCrop, artifact: &MediaArtifact,
) -> AppResult<()> {
    let evidence = match crop.provider {
        "volc" => VOLC_PRECROP_FAILURE,
        "tencent" => TENCENT_PRECROP_FAILURE,
        _ => return Err(invalid("裁剪供应商身份无效")),
    };
    let log_id = operation.log_id;
    close_media_operation(state, operation, "not_accepted", evidence, Some(artifact), Some(crop)).await?;
    recover_media_artifact(state, log_id).await?;
    Ok(())
}

async fn close_media_operation(
    state: &crate::AppState, operation: MediaOperation, outcome: &str, evidence: &str, artifact: Option<&MediaArtifact>,
    failed_crop: Option<&FailedPreCrop>,
) -> AppResult<()> {
    let mut tx = state.db.pool.begin().await?;
    if failed_crop.is_some() {
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    }
    let source: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND merchant_id > 0 AND is_completed = 0 AND (NOT $2 OR status_code = 200) FOR UPDATE")
        .bind(operation.log_id).bind(failed_crop.is_some()).fetch_optional(&mut *tx).await?;
    if source.is_none() { return Err(invalid("媒体操作日志状态已变化")); }
    let rows: Vec<(String, i64, String, String)> = sqlx::query_as("SELECT 'volc'::text, id, task_id, source_type FROM plugin_volcengine_enhance_logs t WHERE relay_log_id = $1 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operation_tools x WHERE x.provider = 'volc' AND x.tool_log_id = t.id) UNION ALL SELECT 'tencent'::text, id, task_id, source_type FROM plugin_tencent_enhance_logs t WHERE relay_log_id = $1 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operation_tools x WHERE x.provider = 'tencent' AND x.tool_log_id = t.id)")
        .bind(operation.log_id).fetch_all(&mut *tx).await?;
    let phase: Option<String> = sqlx::query_scalar("SELECT phase FROM mc_cascade_media_operations WHERE operation_id = $1 AND log_id = $2")
        .bind(operation.id).bind(operation.log_id).fetch_optional(&mut *tx).await?;
    let Some(phase) = phase else { return Err(invalid("操作身份不一致")); };
    if evidence.is_empty() || (outcome == "not_accepted" && failed_crop.is_none() && !rows.is_empty())
        || (outcome == "accepted" && phase == "submit" && !rows.iter().any(|row| row.3 == "cascade")) {
        return Err(invalid("操作结果与媒体流水不一致"));
    }
    if let Some(crop) = failed_crop {
        let [(provider, tool, task, source)] = rows.as_slice() else { return Err(invalid("裁剪失败缺少唯一媒体流水")); };
        if phase != "submit" || provider != crop.provider || source != "crop" || task != &crop.task_id || crop.task_id.is_empty() {
            return Err(invalid("裁剪失败媒体身份不一致"));
        }
        let table = match crop.provider {
            "volc" => "plugin_volcengine_enhance_logs",
            "tencent" => "plugin_tencent_enhance_logs",
            _ => return Err(invalid("裁剪供应商身份无效")),
        };
        let failed: Option<i64> = sqlx::query_scalar(&format!(
            "UPDATE {table} SET status='failed', error_message=$4,
               latency_ms=GREATEST(0,(EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP-created_at))*1000)::bigint)
             WHERE id=$1 AND relay_log_id=$2 AND task_id=$3 AND source_type='crop'
               AND mc_preserve_evidence=1 AND status='processing' AND COALESCE(output_url,'')='' RETURNING id",
        )).bind(*tool).bind(operation.log_id).bind(&crop.task_id)
            .bind(crate::relay::proxy::sanitize_error_message(&crop.message)).fetch_optional(&mut *tx).await?;
        if failed.is_none() { return Err(invalid("裁剪原流水状态已变化或已有产物")); }
    }
    // A successful postprocessor may discover no work is needed. Its committed
    // result closes this attempt even when it generated zero paid tasks.
    for (provider, tool, task, source) in rows {
        if task.is_empty() || source.is_empty() { return Err(invalid("媒体流水身份缺失")); }
        sqlx::query("INSERT INTO mc_cascade_media_operation_tools (operation_id, provider, tool_log_id, task_id, source_type) VALUES ($1,$2,$3,$4,$5)")
            .bind(operation.id).bind(provider).bind(tool).bind(task).bind(source).execute(&mut *tx).await?;
    }
    sqlx::query("INSERT INTO mc_cascade_media_operation_results (operation_id, outcome, evidence) VALUES ($1,$2,$3)")
        .bind(operation.id).bind(outcome).bind(evidence).execute(&mut *tx).await?;
    if failed_crop.is_some() && !s2_unaccepted_history_confirmed(&mut tx, operation.log_id, operation.id).await? {
        return Err(invalid("裁剪失败仍有其他阶段二凭证待核对"));
    }
    if let Some(artifact) = artifact {
        let snapshot: Option<(String, String, String)> = sqlx::query_as("SELECT COALESCE(plugin_tag,''), COALESCE(post_response,''), COALESCE(response_content,'') FROM logs WHERE id=$1")
            .bind(operation.log_id).fetch_optional(&mut *tx).await?;
        if snapshot.as_ref() != Some(&(artifact.expected_tag.clone(), artifact.expected_post.clone(), artifact.expected_response.clone())) {
            return Err(invalid("保存恢复产物时来源已变化"));
        }
        let encrypted = encrypt_artifact(&state.config.encryption_key, operation.id, artifact)?;
        sqlx::query("INSERT INTO mc_cascade_media_artifacts (operation_id, encrypted_payload) VALUES ($1,$2)")
            .bind(operation.id).bind(encrypted).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Exact pre-write snapshot and resulting log fields, encrypted at rest. Keys,
/// signed URLs and original responses must never enter plaintext audit columns.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct MediaArtifact {
    pub expected_tag: String,
    pub expected_post: String,
    pub expected_response: String,
    pub tag: String,
    pub post: String,
    pub response: String,
    pub upstream_request: Option<String>,
    pub clear_error: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn artifact_cipher(key: &str) -> AppResult<aes_gcm::Aes256Gcm> {
    use aes_gcm::KeyInit;
    if key.is_empty() { return Err(invalid("恢复产物加密配置缺失")); }
    let mut digest = Sha256::new();
    digest.update(b"tokensbyte:cascade-media-artifact:v1:");
    digest.update(key.as_bytes());
    aes_gcm::Aes256Gcm::new_from_slice(&digest.finalize()).map_err(|_| invalid("恢复产物密钥无效"))
}

fn encrypt_artifact<T: serde::Serialize>(key: &str, operation: uuid::Uuid, artifact: &T) -> AppResult<String> {
    use aes_gcm::aead::{Aead, Payload};
    use rand::RngCore;
    let cipher = artifact_cipher(key)?;
    let mut nonce = [0_u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let plain = serde_json::to_vec(artifact).map_err(|_| invalid("恢复产物序列化失败"))?;
    let encrypted = cipher.encrypt(aes_gcm::Nonce::from_slice(&nonce), Payload { msg: &plain, aad: operation.as_bytes() })
        .map_err(|_| invalid("恢复产物加密失败"))?;
    Ok(format!("v1:{}:{}", hex::encode(nonce), hex::encode(encrypted)))
}

fn decrypt_artifact<T: serde::de::DeserializeOwned>(key: &str, operation: uuid::Uuid, stored: &str) -> AppResult<T> {
    use aes_gcm::aead::{Aead, Payload};
    let (nonce, data) = stored.strip_prefix("v1:").and_then(|value| value.split_once(':')).ok_or_else(|| invalid("恢复产物格式无效"))?;
    let nonce = hex::decode(nonce).map_err(|_| invalid("恢复产物 nonce 无效"))?;
    if nonce.len() != 12 { return Err(invalid("恢复产物 nonce 长度无效")); }
    let data = hex::decode(data).map_err(|_| invalid("恢复产物密文无效"))?;
    let plain = artifact_cipher(key)?.decrypt(aes_gcm::Nonce::from_slice(&nonce), Payload { msg: &data, aad: operation.as_bytes() })
        .map_err(|_| invalid("恢复产物认证失败"))?;
    serde_json::from_slice(&plain).map_err(|_| invalid("恢复产物内容无效"))
}

/// Captured by the Tencent adapter from the exact cfg used for ProcessMedia,
/// before any send. Do not Debug/log this value or substitute current settings.
#[derive(serde::Serialize, serde::Deserialize, PartialEq)]
pub(crate) struct FrozenTencentPollConfig {
    pub secret_id: String,
    pub secret_key: String,
    pub region: String,
}

impl FrozenTencentPollConfig {
    fn validate(&self) -> AppResult<()> {
        if self.secret_id.trim().is_empty() || self.secret_key.trim().is_empty() || self.region.trim().is_empty() {
            return Err(invalid("腾讯原查询账号或区域缺失"));
        }
        Ok(())
    }
}

/// The adapter calls this immediately after loading its submission cfg and
/// before ProcessMedia. Registration failure/unknown commit forbids sending.
/// Replaying this method is not authorization to repeat ProcessMedia.
pub(crate) async fn freeze_tencent_poll_config(
    state: &crate::AppState, log_id: i64, config: &FrozenTencentPollConfig,
) -> AppResult<()> {
    config.validate()?;
    let mut tx = state.db.pool.begin().await?;
    let source: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id=$1 AND merchant_id>0 AND is_completed=0 AND status_code=200 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut *tx).await?;
    if source.is_none() { return Err(invalid("腾讯提交日志身份无效")); }
    let operations: Vec<uuid::Uuid> = sqlx::query_scalar("SELECT o.operation_id FROM mc_cascade_media_operations o WHERE o.log_id=$1 AND o.phase='submit' AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operation_results r WHERE r.operation_id=o.operation_id)")
        .bind(log_id).fetch_all(&mut *tx).await?;
    if operations.len()!=1 { return Err(invalid("腾讯提交缺少唯一未完成操作")); }
    let operation=operations[0];
    let prior: Option<String> = sqlx::query_scalar("SELECT encrypted_config FROM mc_cascade_provider_configs WHERE operation_id=$1 AND provider='tencent'")
        .bind(operation).fetch_optional(&mut *tx).await?;
    if let Some(stored)=prior {
        let old: FrozenTencentPollConfig = decrypt_artifact(&state.config.encryption_key, operation, &stored)?;
        if old != *config { return Err(invalid("腾讯提交账号与已冻结配置冲突")); }
    } else {
        let encrypted=encrypt_artifact(&state.config.encryption_key, operation, config)?;
        sqlx::query("INSERT INTO mc_cascade_provider_configs (operation_id,provider,encrypted_config) VALUES ($1,'tencent',$2)")
            .bind(operation).bind(encrypted).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Match the accepted task through its immutable operation binding. Missing old
/// snapshots cannot be backfilled from a newly configured Tencent account.
pub(crate) async fn load_tencent_poll_config(
    state: &crate::AppState, log_id: i64, task_id: &str,
) -> AppResult<FrozenTencentPollConfig> {
    let rows: Vec<(uuid::Uuid,String)> = sqlx::query_as("SELECT c.operation_id,c.encrypted_config FROM mc_cascade_provider_configs c JOIN mc_cascade_media_operations o ON o.operation_id=c.operation_id JOIN mc_cascade_media_operation_results r ON r.operation_id=o.operation_id JOIN mc_cascade_media_operation_tools t ON t.operation_id=o.operation_id JOIN mc_cascade_media_manifests m ON m.log_id=o.log_id JOIN logs l ON l.id=m.log_id AND l.merchant_id=m.merchant_id AND l.user_id=m.user_id AND l.task_id=m.gateway_task_id WHERE o.log_id=$1 AND o.phase='submit' AND c.provider='tencent' AND r.outcome='accepted' AND t.provider='tencent' AND t.source_type='cascade' AND t.task_id=$2 AND l.merchant_id>0 AND l.is_completed=0")
        .bind(log_id).bind(task_id).fetch_all(&state.db.pool).await?;
    if task_id.is_empty() || rows.len()!=1 { return Err(invalid("腾讯任务缺少唯一原账号查询配置")); }
    let config: FrozenTencentPollConfig = decrypt_artifact(&state.config.encryption_key, rows[0].0, &rows[0].1)?;
    config.validate()?;
    Ok(config)
}

pub(crate) async fn finish_media_artifact(
    state: &crate::AppState, operation: MediaOperation, artifact: &MediaArtifact,
) -> AppResult<()> {
    let log_id = operation.log_id;
    close_media_operation(state, operation, "accepted", "plugin_success", Some(artifact), None).await?;
    recover_media_artifact(state, log_id).await?;
    Ok(())
}

/// Returns true only when a committed artifact was applied. Never invokes an
/// upstream API. Call before constructing a poll plan, then reload the log.
pub(crate) async fn recover_media_artifact(state: &crate::AppState, log_id: i64) -> AppResult<bool> {
    let mut tx = state.db.pool.begin().await?;
    let source: Option<(String, String, String)> = sqlx::query_as("SELECT COALESCE(plugin_tag,''), COALESCE(post_response,''), COALESCE(response_content,'') FROM logs WHERE id = $1 AND merchant_id > 0 AND is_completed = 0 AND status_code = 200 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut *tx).await?;
    let Some((tag, post, response)) = source else { return Ok(false); };
    let rows: Vec<(uuid::Uuid, String)> = sqlx::query_as("SELECT a.operation_id, a.encrypted_payload FROM mc_cascade_media_artifacts a JOIN mc_cascade_media_operations o ON o.operation_id = a.operation_id JOIN mc_cascade_media_manifests m ON m.log_id = o.log_id JOIN logs l ON l.id = m.log_id AND l.merchant_id = m.merchant_id AND l.user_id = m.user_id AND l.task_id = m.gateway_task_id WHERE o.log_id = $1 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_applications x WHERE x.operation_id = a.operation_id) ORDER BY o.attempt_version")
        .bind(log_id).fetch_all(&mut *tx).await?;
    if rows.is_empty() { return Ok(false); }
    if rows.len() != 1 { return Err(invalid("多个未应用恢复产物冲突")); }
    let (operation, encrypted) = &rows[0];
    let artifact: MediaArtifact = decrypt_artifact(&state.config.encryption_key, *operation, encrypted)?;
    if tag != artifact.expected_tag || post != artifact.expected_post || response != artifact.expected_response {
        return Err(invalid("恢复产物来源快照已变化"));
    }
    sqlx::query("UPDATE logs SET plugin_tag=$2, post_response=$3, response_content=$4, upstream_req_content=COALESCE($5,upstream_req_content), error_message=CASE WHEN $6 THEN NULL ELSE COALESCE($7,error_message) END WHERE id=$1")
        .bind(log_id).bind(artifact.tag).bind(artifact.post).bind(artifact.response).bind(artifact.upstream_request).bind(artifact.clear_error).bind(artifact.error).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO mc_cascade_media_applications (operation_id) VALUES ($1)")
        .bind(operation).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(true)
}

/// Gate an S2 success before scaling or publishing ready. A frozen price alone
/// is insufficient: require the authenticated S1 receipt, registered media root,
/// and a uniquely bound accepted S2 submission for this exact source snapshot.
pub(crate) async fn validate_s2_progress(
    state: &crate::AppState, identity: &CascadeCostIdentity<'_>,
    task: &str, tag: &str, post: &str, response: &str, billing_features: &str,
) -> AppResult<()> {
    let mut tx = state.db.pool.begin().await?;
    lock_s2_progress(&mut tx, identity, task, tag, post, response, billing_features).await?;
    tx.commit().await?;
    Ok(())
}

/// Publish a ready record or its measured usage only against the exact source
/// used for the media work. A concurrent writer can be replayed next poll.
pub(super) async fn publish_s2_ready_tag(
    state: &crate::AppState, identity: &CascadeCostIdentity<'_>,
    previous_tag: &str, post: &str, response: &str, billing_features: &str, tag: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE logs SET plugin_tag=$2 WHERE id=$1 AND merchant_id=$3 AND user_id=$4 AND task_id=$5 AND status_code=200 AND is_completed=0 AND plugin_tag=$6 AND billing_features=$7 AND COALESCE(post_response,'')=$8 AND COALESCE(response_content,'')=$9")
        .bind(identity.log_id).bind(tag).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id)
        .bind(previous_tag).bind(billing_features).bind(post).bind(response).execute(&state.db.pool).await?;
    Ok(())
}

/// Dispatch may start only after the operation and its marker commit together.
pub(super) async fn begin_s2_postprocessing(
    state: &crate::AppState, identity: &CascadeCostIdentity<'_>,
    task: &str, tag: &str, post: &str, response: &str, billing_features: &str,
) -> AppResult<(MediaOperation, String)> {
    artifact_cipher(&state.config.encryption_key)?;
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    lock_s2_progress(&mut tx, identity, task, tag, post, response, billing_features).await?;
    require_media_registration_clear(&mut tx, identity.log_id).await?;
    let mut parsed: serde_json::Value = serde_json::from_str(tag).map_err(|_| invalid("媒体操作标签无效"))?;
    let cascade = parsed.get_mut("cascade").and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| invalid("媒体操作标签无效"))?;
    if cascade.contains_key("s2_ready")
        || super::merchant_s2_binding(post, super::cascade_s1_raw_from_log(response), task).is_none()
    {
        return Err(invalid("S2 后处理来源不一致"));
    }
    if let Some(marker) = cascade.get("s2_postprocessing") {
        if !marker.as_str().and_then(|value| uuid::Uuid::parse_str(value).ok())
            .is_some_and(|id| id.get_version_num() == 4)
        {
            return Err(invalid("历史后处理标记无效"));
        }
        // The old marker and operation used independent UUIDs. Under protocol
        // v1 the plugin was entered only after registration committed. Any
        // postprocess history or tool outside a confirmed submit defeats proof.
        let never_dispatched: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations WHERE log_id=$1 AND phase='postprocess')
             AND NOT EXISTS (
                 SELECT 1 FROM (
                     SELECT 'volc' AS provider, id, task_id, source_type FROM plugin_volcengine_enhance_logs WHERE relay_log_id=$1
                     UNION ALL
                     SELECT 'tencent', id, task_id, source_type FROM plugin_tencent_enhance_logs WHERE relay_log_id=$1
                 ) t WHERE NOT EXISTS (
                     SELECT 1 FROM mc_cascade_media_operation_tools x
                     JOIN mc_cascade_media_operations o ON o.operation_id=x.operation_id
                     JOIN mc_cascade_media_operation_results r ON r.operation_id=o.operation_id
                     WHERE o.log_id=$1 AND o.phase='submit' AND r.outcome='accepted'
                       AND x.provider=t.provider AND x.tool_log_id=t.id
                       AND x.task_id=t.task_id AND x.source_type=t.source_type
                 )
             )",
        ).bind(identity.log_id).fetch_one(&mut *tx).await?;
        if !never_dispatched { return Err(invalid("历史后处理无法证明未发包")); }
    }
    let operation = insert_media_operation(&mut tx, identity.log_id, "postprocess", post).await?;
    cascade.insert("s2_postprocessing".into(), serde_json::Value::String(operation.id.to_string()));
    let claim = parsed.to_string();
    let updated = sqlx::query("UPDATE logs SET plugin_tag=$2 WHERE id=$1")
        .bind(identity.log_id).bind(&claim).execute(&mut *tx).await?;
    if updated.rows_affected() != 1 { return Err(invalid("S2 后处理标记写入失败")); }
    tx.commit().await?;
    Ok((operation, claim))
}

async fn lock_s2_progress(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, identity: &CascadeCostIdentity<'_>,
    task: &str, tag: &str, post: &str, response: &str, billing_features: &str,
) -> AppResult<()> {
    let source: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND merchant_id = $2 AND user_id = $3 AND task_id = $4 AND is_completed = 0 AND status_code = 200 AND COALESCE(plugin_tag, '') = $5 AND COALESCE(post_response, '') = $6 AND COALESCE(response_content, '') = $7 AND billing_features = $8 FOR UPDATE")
        .bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).bind(tag).bind(post).bind(response).bind(billing_features).fetch_optional(&mut **tx).await?;
    if source.is_none() { return Err(invalid("S2 就绪来源已变化")); }
    validate_s2_submission(tx, identity, task).await
}

async fn require_s1_handoff(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, identity: &CascadeCostIdentity<'_>,
) -> AppResult<()> {
    let cost = sqlx::query_scalar("SELECT cost_micro FROM mc_cascade_s1_cost_receipts WHERE log_id = $1")
        .bind(identity.log_id).fetch_optional(&mut **tx).await?;
    validate_s1_cost_receipt(tx, identity, cost.ok_or_else(|| invalid("媒体操作缺少 S1 交接回执"))?).await
}

async fn validate_s2_submission(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, identity: &CascadeCostIdentity<'_>, task: &str,
) -> AppResult<()> {
    require_s1_handoff(tx, identity).await?;
    let root: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_media_manifests WHERE log_id = $1 AND merchant_id = $2 AND user_id = $3 AND gateway_task_id = $4 AND protocol_version = 1) AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations o WHERE o.log_id = $1 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operation_results r WHERE r.operation_id = o.operation_id))")
        .bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).fetch_one(&mut **tx).await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_cascade_media_operation_tools t JOIN mc_cascade_media_operations o ON o.operation_id = t.operation_id JOIN mc_cascade_media_operation_results r ON r.operation_id = o.operation_id WHERE o.log_id = $1 AND o.phase = 'submit' AND o.attempt_version > 0 AND o.source_post_sha256 ~ '^[0-9a-f]{64}$' AND r.outcome = 'accepted' AND t.task_id = $2 AND t.source_type = 'cascade'")
        .bind(identity.log_id).bind(task).fetch_one(&mut **tx).await?;
    if !root || task.is_empty() || count != 1 { return Err(invalid("S2 缺少唯一受理清单或存在未知提交")); }
    Ok(())
}

/// A terminal pre-dispatch failure must link to the exact closed submit
/// operation. A previous paid, open or unverified attempt stays under review.
pub(crate) fn s2_unaccepted_operation(post: &serde_json::Value) -> Option<uuid::Uuid> {
    post.get("s2_terminal_unaccepted").and_then(serde_json::Value::as_str)
        .and_then(|value| uuid::Uuid::parse_str(value).ok())
}

pub(crate) async fn s2_unaccepted_refund_allowed(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    log: &crate::relay::task::TaskRelayLogRow,
    expected_operation: Option<uuid::Uuid>,
) -> AppResult<bool> {
    let Ok(post) = serde_json::from_str::<serde_json::Value>(&log.post_response) else { return Ok(false); };
    let Some(operation) = s2_unaccepted_operation(&post) else { return Ok(false); };
    if expected_operation.is_some_and(|expected| expected != operation) { return Ok(false); }
    let Some(stage2) = post.get("stage2") else { return Ok(false); };
    let Ok(tag) = serde_json::from_str::<serde_json::Value>(&log.plugin_tag) else { return Ok(false); };
    if log.status_code != 200 || tag.get("cascade").is_none_or(|value| !value.is_object())
        || super::cascade_is_skip_s2(&log.plugin_tag) || tag.pointer("/cascade/s2_ready").is_some()
        || tag.pointer("/cascade/s2_postprocessing").is_some() || post.get("s2_next_at").is_some()
        || !crate::relay::response_formatter::find_id(stage2).is_empty()
        || !crate::relay::response_formatter::find_urls(stage2).is_empty()
    {
        return Ok(false);
    }
    let identity = CascadeCostIdentity { log_id: log.id, merchant_id: log.merchant_id, user_id: &log.user_id, gateway_task_id: &log.task_id };
    if !s2_unaccepted_history_confirmed(tx, log.id, operation).await? { return Ok(false); }
    require_s1_handoff(tx, &identity).await?;
    Ok(true)
}

/// The source log is locked. Only the terminal operation's one bound failed
/// pre-crop may coexist with a no-S2-dispatch refund.
async fn s2_unaccepted_history_confirmed(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, operation: uuid::Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "WITH media_tools AS (
             SELECT 'volc' AS provider, id, task_id, source_type, status, output_url, mc_preserve_evidence
             FROM plugin_volcengine_enhance_logs WHERE relay_log_id=$1
             UNION ALL
             SELECT 'tencent', id, task_id, source_type, status, output_url, mc_preserve_evidence
             FROM plugin_tencent_enhance_logs WHERE relay_log_id=$1
         )
         SELECT EXISTS (SELECT 1 FROM mc_cascade_media_manifests m JOIN logs l ON l.id=m.log_id
                        AND l.merchant_id=m.merchant_id AND l.user_id=m.user_id AND l.task_id=m.gateway_task_id
                        WHERE m.log_id=$1 AND m.protocol_version=1)
           AND EXISTS (SELECT 1 FROM mc_cascade_media_operations o JOIN mc_cascade_media_operation_results r USING (operation_id)
                       WHERE o.log_id=$1 AND o.operation_id=$2 AND o.phase='submit' AND o.attempt_version > 0
                         AND o.source_post_sha256 ~ '^[0-9a-f]{64}$' AND r.outcome='not_accepted'
                         AND ((r.evidence='local_preparation_failed_no_dispatch' AND NOT EXISTS (SELECT 1 FROM media_tools))
                           OR ((SELECT COUNT(*) FROM media_tools)=1
                               AND (SELECT COUNT(*) FROM mc_cascade_media_operation_tools WHERE operation_id=o.operation_id)=1
                               AND EXISTS (SELECT 1 FROM media_tools v
                                   JOIN mc_cascade_media_operation_tools t ON t.operation_id=o.operation_id
                                       AND t.provider=v.provider AND t.tool_log_id=v.id AND t.task_id=v.task_id AND t.source_type=v.source_type
                                   WHERE r.evidence=CASE v.provider WHEN 'volc' THEN $3 WHEN 'tencent' THEN $4 END
                                     AND v.source_type='crop' AND v.mc_preserve_evidence=1
                                     AND v.status='failed' AND COALESCE(v.output_url,'')='')))
                         AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations next WHERE next.log_id=$1 AND next.attempt_version > o.attempt_version))
           AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations o LEFT JOIN mc_cascade_media_operation_results r USING (operation_id)
                           WHERE o.log_id=$1 AND (o.phase <> 'submit' OR o.attempt_version IS NULL OR r.outcome IS DISTINCT FROM 'not_accepted'))
           AND NOT EXISTS (SELECT 1 FROM mc_task_poll_attempts WHERE log_id=$1 AND stage=2)",
    ).bind(log_id).bind(operation).bind(VOLC_PRECROP_FAILURE).bind(TENCENT_PRECROP_FAILURE).fetch_one(&mut **tx).await
}

/// Verify an undelivered S2 failure under the log lock. S1 and all supplier
/// records stay intact for the platform even though the customer is refunded.
pub(crate) async fn s2_full_refund_allowed(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    log: &crate::relay::task::TaskRelayLogRow, task: &str,
) -> AppResult<bool> {
    let tag: serde_json::Value = serde_json::from_str(&log.plugin_tag).map_err(|_| invalid("级联标签无效"))?;
    let post: serde_json::Value = serde_json::from_str(&log.post_response).map_err(|_| invalid("S2 提交快照无效"))?;
    let Some(s2) = post.get("stage2") else { return Ok(false); };
    if task.is_empty() || crate::relay::response_formatter::find_id(s2) != task
        || !crate::relay::response_formatter::find_urls(s2).is_empty()
        || crate::relay::task::normalize_task_status(&crate::relay::response_formatter::extract_raw_status(s2)) == "succeeded"
        || tag.get("cascade").is_none_or(|value| !value.is_object())
        || super::cascade_is_skip_s2(&log.plugin_tag)
        || tag.pointer("/cascade/s2_ready").is_some()
        || tag.pointer("/cascade/s2_postprocessing").is_some()
        || post.get("s2_next_at").is_some()
    {
        return Ok(false);
    }
    let identity = CascadeCostIdentity { log_id: log.id, merchant_id: log.merchant_id, user_id: &log.user_id, gateway_task_id: &log.task_id };
    validate_s2_submission(tx, &identity, task).await?;
    let undelivered = sqlx::query_scalar(
        "WITH media AS ( \
             SELECT 'volc' AS provider, id, task_id, status, output_url FROM plugin_volcengine_enhance_logs WHERE relay_log_id=$1 AND source_type='cascade' \
             UNION ALL \
             SELECT 'tencent', id, task_id, status, output_url FROM plugin_tencent_enhance_logs WHERE relay_log_id=$1 AND source_type='cascade' \
         ) SELECT EXISTS (SELECT 1 FROM media m \
             JOIN mc_cascade_media_operation_tools t ON t.provider=m.provider AND t.tool_log_id=m.id AND t.task_id=m.task_id AND t.source_type='cascade' \
             JOIN mc_cascade_media_operations o ON o.operation_id=t.operation_id AND o.log_id=$1 AND o.phase='submit' \
             JOIN mc_cascade_media_operation_results e ON e.operation_id=o.operation_id AND e.outcome='accepted' \
             WHERE m.task_id=$2 AND m.status='failed') \
         AND NOT EXISTS (SELECT 1 FROM media WHERE status IS DISTINCT FROM 'failed' OR COALESCE(output_url,'') <> '') \
         AND NOT EXISTS (SELECT 1 FROM mc_task_poll_attempts a JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id \
                         WHERE a.log_id=$1 AND a.stage=2 AND r.status='succeeded')",
    ).bind(log.id).bind(task).fetch_one(&mut **tx).await?;
    Ok(undelivered)
}

/// Call under the final settlement transaction's log lock. This checks only
/// delivery/submission evidence; no supplier cost observation is read or consumed.
pub(crate) async fn validate_media_completion(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, identity: &CascadeCostIdentity<'_>,
    tag: &str, post: &str, response: &str,
) -> AppResult<()> {
    let matched: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND merchant_id = $2 AND user_id = $3 AND task_id = $4 AND is_completed = 0 AND status_code = 200 AND COALESCE(plugin_tag, '') = $5 AND COALESCE(post_response, '') = $6 AND COALESCE(response_content, '') = $7 FOR UPDATE")
        .bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).bind(tag).bind(post).bind(response).fetch_optional(&mut **tx).await?;
    if matched.is_none() { return Err(invalid("媒体交付来源已变化")); }
    let root: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_media_manifests WHERE log_id = $1 AND merchant_id = $2 AND user_id = $3 AND gateway_task_id = $4 AND protocol_version = 1) AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations o WHERE o.log_id = $1 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operation_results r WHERE r.operation_id = o.operation_id))")
        .bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).fetch_one(&mut **tx).await?;
    if !root { return Err(invalid("媒体清单缺失或提交结果未知")); }
    let parsed: serde_json::Value = serde_json::from_str(tag).map_err(|_| invalid("媒体标签无效"))?;
    if parsed.pointer("/cascade/s2_postprocessing").is_some() { return Err(invalid("媒体后处理未完成")); }
    let inventory: Vec<(String, i64, String, String, String)> = sqlx::query_as("SELECT 'volc'::text, id, task_id, source_type, status FROM plugin_volcengine_enhance_logs WHERE relay_log_id = $1 UNION ALL SELECT 'tencent'::text, id, task_id, source_type, status FROM plugin_tencent_enhance_logs WHERE relay_log_id = $1")
        .bind(identity.log_id).fetch_all(&mut **tx).await?;
    let bindings: Vec<(String, i64, String, String)> = sqlx::query_as("SELECT t.provider, t.tool_log_id, t.task_id, t.source_type FROM mc_cascade_media_operation_tools t JOIN mc_cascade_media_operations o ON o.operation_id = t.operation_id JOIN mc_cascade_media_operation_results r ON r.operation_id = o.operation_id WHERE o.log_id = $1 AND r.outcome = 'accepted'")
        .bind(identity.log_id).fetch_all(&mut **tx).await?;
    let bound: std::collections::HashSet<_> = bindings.iter().map(|(provider, id, task, source)| (provider.as_str(), *id, task.as_str(), source.as_str())).collect();
    if bindings.len() != bound.len() || inventory.len() != bound.len()
        || inventory.iter().any(|(provider, id, task, source, _)| !bound.contains(&(provider.as_str(), *id, task.as_str(), source.as_str()))) {
        return Err(invalid("媒体流水与提交清单不一致"));
    }
    if super::cascade_is_skip_s2(tag) {
        if !inventory.is_empty() || parsed.pointer("/cascade/s2_ready").is_some() { return Err(invalid("跳过 S2 与媒体交付冲突")); }
        return Ok(());
    }
    if super::s2_ready_bodies(&parsed).is_none_or(|(_, s2)| !super::merchant_s2_body_deliverable(s2))
        || !super::merchant_s2_binding_matches(&parsed, post, super::cascade_s1_raw_from_log(response))
    {
        return Err(invalid("S2 ready 来源不一致"));
    }
    let current = parsed.pointer("/cascade/s2_ready/binding/task_id").and_then(serde_json::Value::as_str).ok_or_else(|| invalid("S2 身份缺失"))?;
    if !inventory.iter().any(|(_, _, task, source, status)| task == current && source == "cascade" && status == "succeeded") {
        return Err(invalid("当前 S2 没有成功交付流水"));
    }
    Ok(())
}

/// Read the immutable successful stage-one receipt inside the settlement
/// transaction. `raw_body` must come from the snapshot-bound poll result;
/// matching its persisted digest binds the exact unscaled body to this attempt.
/// Consume/reconcile the S1 result claim through poll_evidence in the same
/// transaction that hands S1 to S2; its immutable result survives claim deletion.
// Compatibility names/schema: cost_micro is the S1 rule-priced handoff amount
// before the customer cascade multiplier, NOT supplier procurement cost or final
// merchant P. It binds original usage to frozen pricing; never add media bills.
pub(crate) async fn merchant_cascade_s1_cost_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, identity: &CascadeCostIdentity<'_>,
    attempt: uuid::Uuid, raw_body: &str,
) -> AppResult<i64> {
    let row: Option<(String, String, String, String)> = sqlx::query_as("SELECT model_mid, COALESCE(billing_features, ''), COALESCE(plugin_tag, ''), COALESCE(upstream_req_content, '') FROM logs WHERE id = $1 AND merchant_id = $2 AND user_id = $3 AND task_id = $4 AND is_completed = 0 AND status_code = 200 FOR UPDATE")
        .bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).fetch_optional(&mut **tx).await?;
    let Some((mid, frozen, tag, upstream_request)) = row else { return Err(invalid("S1 结算日志身份不一致")); };
    let evidence: Option<(String, String, i64)> = sqlx::query_as("SELECT a.upstream_task_id, r.response_sha256, r.response_bytes FROM mc_task_poll_attempts a JOIN mc_task_poll_results r ON r.attempt_id = a.attempt_id WHERE a.attempt_id = $1 AND a.log_id = $2 AND a.merchant_id = $3 AND a.user_id = $4 AND a.gateway_task_id = $5 AND a.model_mid = $6 AND a.stage = 1 AND r.status = 'succeeded'")
        .bind(attempt).bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).bind(&mid)
        .fetch_optional(&mut **tx).await?;
    let Some((poll_task, hash, bytes)) = evidence else { return Err(invalid("缺少 S1 持久成功结果")); };
    let evidence = CascadeS1CostEvidence { identity: CascadeCostIdentity { log_id: identity.log_id,
        merchant_id: identity.merchant_id, user_id: identity.user_id, gateway_task_id: identity.gateway_task_id },
        poll_task_id: &poll_task, raw_body, body_sha256: &hash, body_bytes: bytes };
    let body: serde_json::Value = serde_json::from_str(raw_body).map_err(|_| invalid("S1 原文无效"))?;
    let mut features: ExtractedFeatures = serde_json::from_str(&frozen).map_err(|_| invalid("S1 冻结特征无效"))?;
    let request: serde_json::Value = serde_json::from_str(&upstream_request).map_err(|_| invalid("S1 实际上游请求快照缺失"))?;
    let request = request.get("stage1").unwrap_or(&request);
    let submitted = crate::relay::usage_extractor::extract_request_features(request);
    // The frozen gateway resolution may be the S2 target. Use the actual S1
    // request and original result for base resolution and input-media features.
    features.resolution = submitted.resolution.clone();
    features.video_ref_seconds = submitted.video_ref_seconds;
    features.image_ref_count = submitted.image_ref_count;
    features.has_video = submitted.has_video;
    features.has_image_ref = submitted.has_image_ref;
    features.has_audio = submitted.has_audio;
    features.sound = submitted.sound.clone();
    features.version = submitted.version.clone();
    features.text_characters = submitted.text_characters;
    features.merge_settlement_response(&body, raw_body, "视频", false);
    let cost = merchant_cascade_s1_cost(identity, &evidence, &mid, &frozen, &features)?;
    let frozen_hash = hex::encode(Sha256::digest(frozen.as_bytes()));
    let feature_json = serde_json::to_string(&features).map_err(|_| invalid("S1 计价特征无效"))?;
    let saved: Option<i64> = sqlx::query_scalar("INSERT INTO mc_cascade_s1_cost_receipts (log_id, attempt_id, cost_micro, billing_sha256, features_json) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (log_id) DO UPDATE SET log_id = EXCLUDED.log_id WHERE mc_cascade_s1_cost_receipts.attempt_id = EXCLUDED.attempt_id AND mc_cascade_s1_cost_receipts.cost_micro = EXCLUDED.cost_micro AND mc_cascade_s1_cost_receipts.billing_sha256 = EXCLUDED.billing_sha256 AND mc_cascade_s1_cost_receipts.features_json = EXCLUDED.features_json RETURNING log_id")
        .bind(identity.log_id).bind(attempt).bind(cost).bind(frozen_hash).bind(feature_json).fetch_optional(&mut **tx).await?;
    if saved.is_none() { return Err(invalid("S1 计价凭证发生冲突")); }
    if super::cascade_is_skip_s2(&tag) {
        // No network side effect is involved in skip-S2. Establish its empty root
        // only from a verified S1 success and only when no media work ever exists.
        let prior: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM plugin_volcengine_enhance_logs WHERE relay_log_id = $1) OR EXISTS (SELECT 1 FROM plugin_tencent_enhance_logs WHERE relay_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_media_operations WHERE log_id = $1)")
            .bind(identity.log_id).fetch_one(&mut **tx).await?;
        if prior { return Err(invalid("跳过 S2 与持久媒体提交冲突")); }
        sqlx::query("INSERT INTO mc_cascade_media_manifests (log_id, merchant_id, user_id, gateway_task_id, protocol_version) VALUES ($1,$2,$3,$4,1) ON CONFLICT (log_id) DO NOTHING")
            .bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).execute(&mut **tx).await?;
    }
    Ok(cost)
}

pub(crate) async fn validate_s1_cost_receipt(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, identity: &CascadeCostIdentity<'_>, cost: i64,
) -> AppResult<()> {
    let row: Option<(String, String)> = sqlx::query_as("SELECT COALESCE(l.billing_features, ''), s.billing_sha256 FROM logs l JOIN mc_cascade_s1_cost_receipts s ON s.log_id = l.id JOIN mc_task_poll_attempts a ON a.attempt_id = s.attempt_id JOIN mc_task_poll_results r ON r.attempt_id = a.attempt_id WHERE l.id = $1 AND l.merchant_id = $2 AND l.user_id = $3 AND l.task_id = $4 AND l.is_completed = 0 AND l.status_code = 200 AND a.log_id = l.id AND a.merchant_id = l.merchant_id AND a.user_id = l.user_id AND a.gateway_task_id = l.task_id AND a.model_mid = l.model_mid AND a.stage = 1 AND r.status = 'succeeded' AND s.cost_micro = $5 FOR UPDATE OF l")
        .bind(identity.log_id).bind(identity.merchant_id).bind(identity.user_id).bind(identity.gateway_task_id).bind(cost).fetch_optional(&mut **tx).await?;
    let Some((frozen, hash)) = row else { return Err(invalid("S1 实际成本未绑定持久成功结果")); };
    if hex::encode(Sha256::digest(frozen.as_bytes())) != hash { return Err(invalid("S1 冻结计价快照已变化")); }
    Ok(())
}

/// Price the original S1 usage with the submission-time rule and purchase
/// discount. Resolution markup belongs to the customer charge, never S1 usage.
/// `features` must be reconstructed from authenticated S1 request/response and
/// frozen submission features, before any S2 resolution or duration replacement.
/// Duration uses observed output seconds; requests use the authenticated success
/// receipt and actual media count. Missing metrics retain reconciliation.
pub(crate) fn merchant_cascade_s1_cost(
    identity: &CascadeCostIdentity<'_>, evidence: &CascadeS1CostEvidence<'_>,
    model_mid: &str, billing_features: &str, features: &ExtractedFeatures,
) -> AppResult<i64> {
    if identity.log_id <= 0 || identity.merchant_id <= 0 || identity.user_id.is_empty()
        || identity.gateway_task_id.is_empty() || !same_identity(identity, &evidence.identity)
        || evidence.poll_task_id.is_empty() || evidence.raw_body.is_empty()
        || i64::try_from(evidence.raw_body.len()).ok() != Some(evidence.body_bytes)
        || hex::encode(Sha256::digest(evidence.raw_body.as_bytes())) != evidence.body_sha256 {
        return Err(invalid("S1 完整原文或来源不一致"));
    }
    let frozen: serde_json::Value = serde_json::from_str(billing_features).map_err(|_| invalid("计价快照无效"))?;
    let body: serde_json::Value = serde_json::from_str(evidence.raw_body).map_err(|_| invalid("S1 原文无效"))?;
    if crate::relay::response_formatter::find_id(&body) != evidence.poll_task_id {
        return Err(invalid("S1 上游任务身份不一致"));
    }
    let rule = super::proxy::frozen_merchant_rule(&frozen, model_mid)?;
    let snapshot = super::proxy::frozen_merchant_snapshot(&frozen, identity.merchant_id)?
        .ok_or_else(|| invalid("商户快照缺失"))?;
    if !matches!(rule.rule.billing_type.as_str(), "tokens" | "duration" | "requests") || features.time_multiplier.is_some_and(|value| value != rule.rule.applied_multiplier) {
        return Err(invalid("S1 计量适配器或冻结时段倍率不一致"));
    }
    let usage = crate::relay::usage_extractor::parse_merchant_usage(evidence.raw_body)
        .ok_or_else(|| invalid("S1 用量无效"))?;
    if rule.rule.billing_type == "tokens" && (usage.prompt.checked_add(usage.completion).is_none_or(|total| total <= 0)
        || crate::relay::usage_extractor::merchant_total_exceeds_parts(&usage)) {
        return Err(invalid("S1 缺少可完整计价的用量"));
    }
    if rule.rule.billing_type == "duration" {
        let mut actual = ExtractedFeatures::default();
        actual.merge_settlement_response(&body, evidence.raw_body, "视频", false);
        if actual.duration_seconds.is_none_or(|seconds| !seconds.is_finite() || seconds <= 0.0)
            || actual.duration_seconds != features.duration_seconds {
            return Err(invalid("S1 缺少完整原文中的实际生成时长"));
        }
    }
    if features.video_ref_seconds.is_some_and(|seconds| !seconds.is_finite() || seconds < 0.0) {
        return Err(invalid("S1 输入视频时长无效"));
    }
    if rule.rule.billing_rule == "characters" && features.text_characters.is_none_or(|count| count <= 0) {
        return Err(invalid("S1 按字符计价缺少实际提交字符数"));
    }
    if rule.rule.billing_type == "duration" && features.has_video && features.video_ref_seconds.is_none() {
        return Err(invalid("S1 引用视频缺少实际输入时长"));
    }
    let pricing = crate::api::plugins::merchant_center::pricing::MerchantPricingSnapshot::new(
        snapshot.merchant_id, snapshot.ratio, snapshot.cost_discount,
    )?;
    let (_, cost, _) = pricing.compute(None, Some(&rule.rule), &usage, features)?;
    money_micro(cost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_tencent_query_config_keeps_original_account() {
        let operation = uuid::Uuid::new_v4();
        let original = FrozenTencentPollConfig { secret_id: "original-account".into(), secret_key: "original-key".into(), region: "ap-guangzhou".into() };
        original.validate().unwrap();
        let stored = encrypt_artifact("test-key", operation, &original).unwrap();
        let recovered: FrozenTencentPollConfig = decrypt_artifact("test-key", operation, &stored).unwrap();
        assert!(recovered == original);
        let replacement = FrozenTencentPollConfig { secret_id: "new-account".into(), secret_key: "new-key".into(), region: "ap-shanghai".into() };
        assert!(recovered != replacement);
        assert!(decrypt_artifact::<FrozenTencentPollConfig>("test-key", uuid::Uuid::new_v4(), &stored).is_err());
        assert!(FrozenTencentPollConfig { secret_id: String::new(), ..replacement }.validate().is_err());
    }

    #[test]
    fn recovery_artifact_is_authenticated_and_bound_to_operation() {
        let operation = uuid::Uuid::new_v4();
        let artifact = MediaArtifact { expected_tag: "claim".into(), expected_post: "submitting".into(),
            expected_response: "s1".into(), tag: "ready".into(), post: "accepted".into(),
            response: "result".into(), upstream_request: Some("request".into()), clear_error: false, error: Some("no dispatch".into()) };
        let stored = encrypt_artifact("test-key", operation, &artifact).unwrap();
        let recovered: MediaArtifact = decrypt_artifact("test-key", operation, &stored).unwrap();
        assert_eq!(recovered.expected_tag, "claim");
        assert_eq!(recovered.post, "accepted");
        assert_eq!(recovered.upstream_request.as_deref(), Some("request"));
        assert_eq!(recovered.error.as_deref(), Some("no dispatch"));
        assert!(decrypt_artifact::<MediaArtifact>("wrong-key", operation, &stored).is_err());
        assert!(decrypt_artifact::<MediaArtifact>("test-key", uuid::Uuid::new_v4(), &stored).is_err());
        assert!(encrypt_artifact("", operation, &artifact).is_err());
    }

    fn identity() -> CascadeCostIdentity<'static> {
        CascadeCostIdentity { log_id: 1, merchant_id: 7, user_id: "user", gateway_task_id: "gateway" }
    }

    fn ready() -> (String, &'static str, &'static str) {
        let post = r#"{"stage2":{"id":"s2"}}"#;
        let source = r#"{"id":"s1","usage":{"completion_tokens":100}}"#;
        let binding = super::super::merchant_s2_binding(post, source, "s2").unwrap();
        let output = r#"{"id":"s2","status":"succeeded","result":{"video_url":"https://example.invalid/result.mp4"}}"#;
        (serde_json::json!({"cascade":{"s2_ready":{"s1":source,"s2":output,"binding":binding}}}).to_string(), post, source)
    }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn persistent_manifest_rejects_unknown_and_unbound_operations() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        let schema = format!("cascade_cost_{}", uuid::Uuid::new_v4().simple());
        sqlx::raw_sql(&format!("CREATE SCHEMA {schema}; SET LOCAL search_path TO {schema}")).execute(&mut *tx).await.unwrap();
        sqlx::raw_sql("CREATE TABLE mc_task_poll_results (attempt_id UUID PRIMARY KEY);
            CREATE TABLE logs (id BIGINT PRIMARY KEY, merchant_id BIGINT, user_id TEXT, task_id TEXT, is_completed BIGINT, status_code BIGINT, plugin_tag TEXT, post_response TEXT, response_content TEXT);
            CREATE TABLE logs_archive (id BIGINT PRIMARY KEY);
            CREATE TABLE plugin_volcengine_enhance_logs (id BIGINT PRIMARY KEY, relay_log_id BIGINT, task_id TEXT, source_type TEXT, status TEXT);
            CREATE TABLE plugin_tencent_enhance_logs (id BIGINT PRIMARY KEY, relay_log_id BIGINT, task_id TEXT, source_type TEXT, status TEXT)")
            .execute(&mut *tx).await.unwrap();
        sqlx::raw_sql(crate::db::migrations::CASCADE_COST_SCHEMA_SQL).execute(&mut *tx).await.unwrap();
        let (tag, post, source) = ready();
        let post_hash = hex::encode(Sha256::digest(post.as_bytes()));
        sqlx::query("INSERT INTO logs VALUES (1,7,'user','gateway',0,200,$1,$2,$3)").bind(&tag).bind(post).bind(source).execute(&mut *tx).await.unwrap();
        async fn read(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, tag: &str, post: &str, source: &str) -> bool {
            validate_media_completion(tx, &identity(), tag, post, source).await.is_ok()
        }
        assert!(!read(&mut tx, &tag, post, source).await);
        sqlx::query("INSERT INTO mc_cascade_media_manifests (log_id,merchant_id,user_id,gateway_task_id,protocol_version) VALUES (1,7,'user','gateway',1)").execute(&mut *tx).await.unwrap();
        let op = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO mc_cascade_media_operations (operation_id,log_id,phase,attempt_version,source_post_sha256) VALUES ($1,1,'submit',1,$2)").bind(op).bind(&post_hash).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO plugin_volcengine_enhance_logs VALUES (1,1,'s2','cascade','succeeded')").execute(&mut *tx).await.unwrap();
        assert!(!read(&mut tx, &tag, post, source).await); // sent, result unknown
        sqlx::query("INSERT INTO mc_cascade_media_operation_results (operation_id,outcome,evidence) VALUES ($1,'accepted','test_success')").bind(op).execute(&mut *tx).await.unwrap();
        assert!(!read(&mut tx, &tag, post, source).await); // successful closure cannot hide an unbound tool
        sqlx::query("INSERT INTO mc_cascade_media_operation_tools VALUES ($1,'volc',1,'s2','cascade')").bind(op).execute(&mut *tx).await.unwrap();
        // No procurement table exists in this fixture: merchant delivery evidence
        // must be sufficient without any supplier bill or manual cost record.
        assert!(read(&mut tx, &tag, post, source).await);
        let mut missing_url: serde_json::Value = serde_json::from_str(&tag).unwrap();
        missing_url["cascade"]["s2_ready"]["s2"] = serde_json::json!(r#"{"id":"s2","status":"succeeded","result":{}}"#);
        let missing_url = missing_url.to_string();
        sqlx::query("UPDATE logs SET plugin_tag=$1 WHERE id=1").bind(&missing_url).execute(&mut *tx).await.unwrap();
        assert!(!read(&mut tx, &missing_url, post, source).await);
        sqlx::query("UPDATE logs SET plugin_tag=$1 WHERE id=1").bind(&tag).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO plugin_volcengine_enhance_logs VALUES (2,1,'s2-old','cascade','processing')").execute(&mut *tx).await.unwrap();
        assert!(!read(&mut tx, &tag, post, source).await);
        sqlx::query("INSERT INTO mc_cascade_media_operation_tools VALUES ($1,'volc',2,'s2-old','cascade')").bind(op).execute(&mut *tx).await.unwrap();
        // Known accepted older work remains auditable but its procurement timing
        // does not prevent delivery/settlement of the current successful task.
        assert!(read(&mut tx, &tag, post, source).await);
        // Distinct versions of the same phase are legitimate; a confirmed
        // no-dispatch result and a zero-tool postprocessor do not block billing.
        for (version, phase, outcome) in [(2_i64, "submit", "not_accepted"), (3, "postprocess", "accepted"), (4, "postprocess", "accepted")] {
            let operation = uuid::Uuid::new_v4();
            sqlx::query("INSERT INTO mc_cascade_media_operations (operation_id,log_id,phase,attempt_version,source_post_sha256) VALUES ($1,1,$2,$3,$4)")
                .bind(operation).bind(phase).bind(version).bind(&post_hash).execute(&mut *tx).await.unwrap();
            assert!(!read(&mut tx, &tag, post, source).await);
            sqlx::query("INSERT INTO mc_cascade_media_operation_results (operation_id,outcome,evidence) VALUES ($1,$2,'test_explicit_result')")
                .bind(operation).bind(outcome).execute(&mut *tx).await.unwrap();
            assert!(read(&mut tx, &tag, post, source).await);
        }

        tx.rollback().await.unwrap();
    }

    #[test]
    fn prices_full_unscaled_s1_with_frozen_discount_and_time_multiplier() {
        let rule: crate::models::BillingRule = serde_json::from_value(serde_json::json!({
            "id":1,"name":"S1","billing_type":"tokens","billing_rule":"seedance1.0",
            "prompt_rate":0.0,"completion_rate":0.0,"cached_rate":0.0,"claude_cache_creation_rate":0.0,
            "claude_cache_read_rate":0.0,"fixed_rate":0.0,"duration_rate":0.0,"pricing_tiers":"[]",
            "extended_config":r#"{"online_rate":10.0,"offline_rate":5.0}"#,
            "is_active":1,"is_system":0,"pid":"1","pricing_type":"tokens","sort_order":0,
            "created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z","applied_multiplier":2.0
        })).unwrap();
        let frozen = serde_json::json!({"locked_merchant":{"merchant_id":7,"ratio":1.5,"cost_discount":0.5},
            "locked_merchant_rule":{"model_mid":"mid","rule":rule}}).to_string();
        let raw = r#"{"id":"s1","usage":{"completion_tokens":1000000,"total_tokens":1000000}}"#;
        let hash = hex::encode(Sha256::digest(raw.as_bytes()));
        let mut evidence = CascadeS1CostEvidence { identity: identity(), poll_task_id: "s1", raw_body: raw,
            body_sha256: &hash, body_bytes: i64::try_from(raw.len()).unwrap() };
        let mut features = ExtractedFeatures { service_tier: Some("default".into()), ..Default::default() };
        assert_eq!(merchant_cascade_s1_cost(&identity(), &evidence, "mid", &frozen, &features).unwrap(), 10_000_000);
        for (kind, expected) in [("requests", 3_000_000), ("duration", 6_000_000)] {
            let mut non_token: serde_json::Value = serde_json::from_str(&frozen).unwrap();
            non_token["locked_merchant_rule"]["rule"]["billing_type"] = kind.into();
            non_token["locked_merchant_rule"]["rule"]["billing_rule"] = "standard".into();
            non_token["locked_merchant_rule"]["rule"]["fixed_rate"] = 3.0.into();
            non_token["locked_merchant_rule"]["rule"]["duration_rate"] = 3.0.into();
            let body = r#"{"id":"s1","result":{"duration":2.0}}"#;
            let hash = hex::encode(Sha256::digest(body.as_bytes()));
            let non_token_evidence = CascadeS1CostEvidence { identity: identity(), poll_task_id: "s1",
                raw_body: body, body_sha256: &hash, body_bytes: i64::try_from(body.len()).unwrap() };
            let actual = ExtractedFeatures { duration_seconds: Some(2.0), ..Default::default() };
            assert_eq!(merchant_cascade_s1_cost(&identity(), &non_token_evidence, "mid", &non_token.to_string(), &actual).unwrap(), expected);
            if kind == "duration" {
                assert!(merchant_cascade_s1_cost(&identity(), &non_token_evidence, "mid", &non_token.to_string(), &ExtractedFeatures::default()).is_err());
            }
        }
        features.time_multiplier = Some(3.0);
        assert!(merchant_cascade_s1_cost(&identity(), &evidence, "mid", &frozen, &features).is_err());
        features.time_multiplier = None;
        evidence.raw_body = r#"{"usage":{"total_tokens":1000000}}"#;
        assert!(merchant_cascade_s1_cost(&identity(), &evidence, "mid", &frozen, &features).is_err());
        evidence.raw_body = raw;
        evidence.poll_task_id = "other";
        assert!(merchant_cascade_s1_cost(&identity(), &evidence, "mid", &frozen, &features).is_err());
    }
}
