/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use sha2::{Digest, Sha256};
use super::TaskRelayLogRow;
use crate::AppState;

/// Binds the adapter response before client formatting. Refreshed usage is
/// persisted only inside settlement while the previous claim is still locked.
#[derive(Debug, Clone)]
pub(crate) struct SettlementEvidence {
    attempt: uuid::Uuid,
    status: String,
    raw_body: String,
    refresh: Option<(uuid::Uuid, String)>,
    settlement_body_sha256: Option<String>,
    /// Delivery may proceed only when this bound successful video result lacks
    /// Token usage. The durable claim stays open until money can be settled.
    missing_token_usage: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl SettlementEvidence {
    pub(super) fn from_result(attempt: uuid::Uuid, output: &super::UpstreamPollOk) -> Self {
        Self { attempt, status: output.task_status.clone(), raw_body: output.body.clone(), refresh: None, settlement_body_sha256: None, missing_token_usage: Default::default() }
    }
    /// Bind the final storage body while checking that feature extraction still
    /// uses the original parsed response. Formatting must never substitute usage.
    pub(crate) fn bind_inputs(&mut self, body: &str, response: &serde_json::Value) -> Result<(), sqlx::Error> {
        self.clear_delivery_pending_usage();
        if serde_json::from_str::<serde_json::Value>(&self.raw_body).ok().as_ref() != Some(response) {
            return Err(sqlx::Error::Protocol("merchant settlement response source changed".into()));
        }
        self.settlement_body_sha256 = Some(hex::encode(Sha256::digest(body.as_bytes())));
        Ok(())
    }

    pub(super) fn allow_video_delivery_pending_usage(&self, body: &str, response: &serde_json::Value, stage: u8, category: &str) -> bool {
        let allowed = stage == 0 && category == "视频" && self.status == "succeeded"
            && self.settlement_body_sha256.as_deref() == Some(hex::encode(Sha256::digest(body.as_bytes())).as_str())
            && serde_json::from_str::<serde_json::Value>(&self.raw_body).ok().as_ref() == Some(response)
            && !crate::relay::response_formatter::find_urls(response).is_empty();
        self.missing_token_usage.store(allowed, std::sync::atomic::Ordering::Relaxed);
        allowed
    }

    pub(super) fn delivery_pending_usage(&self) -> bool {
        self.missing_token_usage.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(super) fn clear_delivery_pending_usage(&self) {
        self.missing_token_usage.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn raw_body(&self) -> &str { &self.raw_body }
}

/// Call after locking the log and before any wallet/quota/log mutation. The
/// deletion rolls back together with every downstream settlement error.
pub(crate) async fn consume_settlement_result(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, state: &AppState,
    log: &TaskRelayLogRow, body: &str,
) -> Result<(), sqlx::Error> {
    let proof = log.poll_evidence.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant settlement poll proof missing".into()))?;
    if proof.status != "succeeded" || proof.settlement_body_sha256.as_deref() != Some(hex::encode(Sha256::digest(body.as_bytes())).as_str()) {
        return Err(sqlx::Error::Protocol("merchant settlement input binding mismatch".into()));
    }
    let (claimed, cancellation): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id=$1),
                EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id=$1)
                OR EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id=$1)",
    ).bind(log.id).fetch_one(&mut **tx).await?;
    if cancellation {
        return Err(sqlx::Error::Protocol("merchant terminal success conflicts with cancellation".into()));
    }
    if !claimed && crate::relay::cascade::cascade_is_skip_s2(&log.plugin_tag) {
        let row: Option<(uuid::Uuid, i64, String)> = sqlx::query_as("SELECT s.attempt_id, s.cost_micro, r.encrypted_response FROM mc_cascade_s1_cost_receipts s JOIN mc_task_poll_attempts a ON a.attempt_id = s.attempt_id JOIN mc_task_poll_results r ON r.attempt_id = a.attempt_id WHERE s.log_id = $1 AND a.stage = 1 AND r.status = 'succeeded'")
            .bind(log.id).fetch_optional(&mut **tx).await?;
        let Some((attempt, cost, encrypted)) = row else { return Err(sqlx::Error::Protocol("consumed S1 receipt missing".into())); };
        let identity = crate::relay::cascade::billing::CascadeCostIdentity { log_id: log.id, merchant_id: log.merchant_id, user_id: &log.user_id, gateway_task_id: &log.task_id };
        crate::relay::cascade::billing::validate_s1_cost_receipt(tx, &identity, cost).await
            .map_err(|_| sqlx::Error::Protocol("consumed S1 cost identity mismatch".into()))?;
        let locked = sqlx::query_as::<_, TaskRelayLogRow>(&super::format_task_relay_sql(state, "id = ?"))
            .bind(log.id).fetch_one(&mut **tx).await?;
        let output = decrypt_bound_result(&state.config.encryption_key, attempt, &encrypted, Some(&frozen_log_digest(&locked)?))?;
        if attempt != proof.attempt || output.body != proof.raw_body { return Err(sqlx::Error::Protocol("consumed S1 input mismatch".into())); }
        return Ok(());
    }
    let stored = locked_result(tx, state, log.id, &log.user_id, "succeeded").await?;
    if let Some((previous, url)) = &proof.refresh {
        if stored.0 != *previous || !video_usage_refresh_needed(log, &stored.1) {
            return Err(sqlx::Error::Protocol("merchant usage refresh prior success changed".into()));
        }
        let output = super::UpstreamPollOk {
            url: url.clone(), body: proof.raw_body.clone(), task_status: proof.status.clone(),
            resp_json: serde_json::from_str(&proof.raw_body).map_err(|_| sqlx::Error::Protocol("merchant refreshed response invalid".into()))?,
        };
        replace_saved_success(tx, state, log, *previous, proof.attempt, 0, &output).await?;
    } else if stored.0 != proof.attempt || stored.1.body != proof.raw_body {
        return Err(sqlx::Error::Protocol("merchant settlement durable response mismatch".into()));
    }
    consume_result(tx, log.id, proof.attempt, &log.user_id, log.merchant_id, &proof.status, &proof.raw_body).await
}

/// Add the follow-up result as a new immutable attempt, then switch the exact
/// outstanding claim. The caller holds the original log and claim locks.
async fn replace_saved_success(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, state: &AppState, log: &TaskRelayLogRow,
    previous: uuid::Uuid, attempt: uuid::Uuid, stage: i64, output: &super::UpstreamPollOk,
) -> Result<(), sqlx::Error> {
    let log_id = log.id;
    let (original_plan, upstream_task): (String, String) = sqlx::query_as(
        "SELECT encrypted_plan, upstream_task_id FROM mc_task_poll_attempts WHERE attempt_id=$1 AND log_id=$2 AND stage=$3 AND encrypted_plan IS NOT NULL",
    ).bind(previous).bind(log_id).bind(stage).fetch_one(&mut **tx).await?;
    let plan = open_registered_plan(state, log, previous, &original_plan)?;
    if plan.stage != stage || plan.task_id != upstream_task {
        return Err(sqlx::Error::Protocol("merchant success follow-up plan changed".into()));
    }
    let encrypted_plan = seal_registered_plan(state, attempt, &plan)?;
    let ciphertext = encrypt_bound_result(&state.config.encryption_key, attempt, output, Some(plan.frozen_log_sha256))?;
    let inserted: Option<uuid::Uuid> = sqlx::query_scalar(
        "INSERT INTO mc_task_poll_attempts (attempt_id,log_id,merchant_id,user_id,gateway_task_id,upstream_task_id,model_mid,channel_id,channel_config_id,stage,source,snapshot_sha256,encrypted_plan) \
         SELECT $1,a.log_id,a.merchant_id,a.user_id,a.gateway_task_id,a.upstream_task_id,a.model_mid,a.channel_id,a.channel_config_id,a.stage,a.source,a.snapshot_sha256,$5 \
         FROM mc_task_poll_attempts a WHERE a.attempt_id=$2 AND a.log_id=$3 AND a.stage=$4 \
         AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id=$3) \
         AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id=$3) RETURNING attempt_id",
    ).bind(attempt).bind(previous).bind(log_id).bind(stage).bind(encrypted_plan).fetch_optional(&mut **tx).await?;
    if inserted.is_none() {
        return Err(sqlx::Error::Protocol("merchant usage refresh poll or cancellation changed".into()));
    }
    sqlx::query("INSERT INTO mc_task_poll_results (attempt_id,status,response_sha256,response_bytes,encrypted_response) VALUES ($1,$2,$3,$4,$5)")
        .bind(attempt).bind(&output.task_status).bind(hex::encode(Sha256::digest(output.body.as_bytes())))
        .bind(i64::try_from(output.body.len()).map_err(|_| sqlx::Error::Protocol("merchant poll response too large".into()))?)
        .bind(ciphertext).execute(&mut **tx).await?;
    let switched: Option<i64> = sqlx::query_scalar("UPDATE mc_task_poll_claims SET attempt_id=$1 WHERE log_id=$2 AND attempt_id=$3 RETURNING log_id")
        .bind(attempt).bind(log_id).bind(previous).fetch_optional(&mut **tx).await?;
    if switched.is_none() {
        return Err(sqlx::Error::Protocol("merchant usage refresh claim changed".into()));
    }
    Ok(())
}

/// Refund callers receive the authenticated raw failure body for the same
/// transaction's error/body update. No claim, unknown outcome or generic error
/// can authorize a refund. Cancellation receipts use their separate protocol.
pub(crate) async fn consume_failure_result(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, state: &AppState,
    log_id: i64, owner: &str, merchant: i64,
    expected_poll: Option<(uuid::Uuid, i64)>,
) -> Result<(String, i64), sqlx::Error> {
    let (attempt, output, log, stage, upstream_task) = locked_result(tx, state, log_id, owner, "failed").await?;
    if expected_poll.is_some_and(|expected| expected != (attempt, stage)) {
        return Err(sqlx::Error::Protocol("merchant saved failure attempt or stage changed".into()));
    }
    if stage == 1 && (!uses_frozen_token_rule(&log) || !explicit_terminal_failure(&output.resp_json)) {
        return Err(sqlx::Error::Protocol("merchant refund requires terminal failure with explicit zero billable usage".into()));
    }
    match stage {
        0 if terminal_failure_without_output(&output.resp_json)
            && !crate::relay::cascade::merchant_cascade_refund_requires_review(&log.plugin_tag, log.status_code) => {
            let saved_success: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM mc_task_poll_attempts a JOIN mc_task_poll_results r USING (attempt_id)
                    WHERE a.log_id=$1 AND a.stage=0 AND r.status='succeeded')",
            ).bind(log_id).fetch_one(&mut **tx).await?;
            if saved_success {
                return Err(sqlx::Error::Protocol("merchant task already has a saved success".into()));
            }
        }
        1 if crate::relay::cascade::billing::s1_full_refund_allowed(tx, &log, &upstream_task).await? => {}
        2 if s2_terminal_failure_without_media(&output.resp_json, &upstream_task)
            && crate::relay::cascade::billing::s2_full_refund_allowed(tx, &log, &upstream_task).await
                .map_err(|error| sqlx::Error::Protocol(error.to_string()))? => {}
        _ => return Err(sqlx::Error::Protocol("merchant cascade failure requires stage cost review".into())),
    }
    consume_result(tx, log_id, attempt, owner, merchant, "failed", &output.body).await?;
    Ok((output.body, stage))
}

pub(super) fn s2_terminal_failure_without_media(value: &serde_json::Value, upstream_task: &str) -> bool {
    !upstream_task.is_empty()
        && crate::relay::response_formatter::find_id(value) == upstream_task
        && crate::relay::response_formatter::extract_raw_status(value).trim().eq_ignore_ascii_case("failed")
        && crate::relay::response_formatter::find_urls(value).is_empty()
        && crate::relay::usage_extractor::count_response_images(&value.to_string()).unwrap_or(0) == 0
}

pub(super) fn terminal_failure_without_output(value: &serde_json::Value) -> bool {
    let status = crate::relay::response_formatter::extract_raw_status(value);
    matches!(status.trim().to_ascii_lowercase().as_str(), "failed" | "fail" | "canceled" | "cancelled" | "error")
        && crate::relay::response_formatter::find_urls(value).is_empty()
        && crate::relay::usage_extractor::count_response_images(&value.to_string()).unwrap_or(0) == 0
}

pub(super) fn explicit_terminal_failure(value: &serde_json::Value) -> bool {
    let raw = crate::relay::response_formatter::extract_raw_status(value).trim().to_ascii_lowercase();
    // Timeout/expiry/abort do not establish that the provider charged nothing.
    // Explicit failed/cancelled bodies with metered work also require provider
    // reconciliation rather than the generic full-refund protocol.
    matches!(raw.as_str(), "failed" | "canceled" | "cancelled" | "error")
        && crate::relay::response_formatter::find_urls(value).is_empty()
        && crate::relay::usage_extractor::count_response_images(&value.to_string()).unwrap_or(0) == 0
        && failure_usage_is_zero(value)
}

fn failure_usage_is_zero(value: &serde_json::Value) -> bool {
    fn zero_metrics(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::Object(fields) => fields.values().all(zero_metrics),
            serde_json::Value::Array(items) => items.iter().all(zero_metrics),
            serde_json::Value::Number(number) => number.as_f64() == Some(0.0),
            serde_json::Value::String(text) => text.parse::<f64>().map_or(true, |number| number == 0.0),
            _ => true,
        }
    }
    fn check(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::Object(fields) => fields.iter().all(|(key, child)| {
                if matches!(key.as_str(), "usage" | "usageMetadata" | "tokenhub_usage" | "OutputUsage"
                    | "tool_usage" | "server_tool_use" | "svg_usage") {
                    zero_metrics(child)
                } else if matches!(key.as_str(), "prompt_tokens" | "completion_tokens" | "total_tokens" | "input_tokens" | "output_tokens" | "cached_tokens" | "cache_creation_input_tokens" | "reference_tokens") {
                    child.is_null() || child.as_f64() == Some(0.0) || child.as_str().is_some_and(|text| text.parse::<f64>().ok() == Some(0.0))
                } else { check(child) }
            }),
            serde_json::Value::Array(items) => items.iter().all(check),
            _ => true,
        }
    }

    // Only a provider's usage field can prove a zero total. An error may
    // echo arbitrary request data such as error.details.usage.
    let explicit_zero = |value: &serde_json::Value| value.as_i64() == Some(0) || value.as_str() == Some("0");
    let recognized = ["/usage", "/tokenhub_usage", "/task/usage", "/data/usage", "/data/0/usage", "/output/usage"];
    let known_zero = recognized.into_iter().filter_map(|path| value.pointer(path))
        .any(|usage| usage.get("total_tokens").is_some_and(explicit_zero))
        || value.pointer("/usageMetadata/totalTokenCount").is_some_and(explicit_zero);
    let tencent_usage = crate::relay::usage_extractor::tencent_output_usage(value);
    let tencent_zero = tencent_usage.is_some_and(|usage| {
        usage.get("InputTokens").is_some_and(explicit_zero) && usage.get("ThoughtTokens").is_some_and(explicit_zero)
    });
    (known_zero || tencent_zero) && tencent_usage.is_none_or(zero_metrics) && check(value)
}

fn uses_frozen_token_rule(log: &TaskRelayLogRow) -> bool {
    let Ok(features) = serde_json::from_str(&log.billing_features) else { return false; };
    crate::relay::proxy::frozen_merchant_rule(&features, &log.model_mid)
        .is_ok_and(|rule| rule.rule.billing_type == "tokens")
}

/// Establish the S1 cost and consume its poll claim atomically before S2 work.
/// The cost receipt and encrypted result survive a crash before S2 dispatch.
pub(super) async fn handoff_cascade_s1(state: &AppState, log: &TaskRelayLogRow) -> crate::error::AppResult<()> {
    let mut tx = state.db.pool.begin().await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await?;
    let locked = sqlx::query_as::<_, TaskRelayLogRow>(&super::format_task_relay_sql(state, "id = ? FOR UPDATE"))
        .bind(log.id).fetch_one(&mut *tx).await?;
    if frozen_log_digest(&locked)? != frozen_log_digest(log)? {
        return Err(crate::error::AppError::Conflict("S1 交接快照已变化".into()));
    }
    let identity = crate::relay::cascade::billing::CascadeCostIdentity {
        log_id: log.id, merchant_id: log.merchant_id, user_id: &log.user_id, gateway_task_id: &log.task_id,
    };
    let prior: Option<(uuid::Uuid, i64)> = sqlx::query_as("SELECT attempt_id, cost_micro FROM mc_cascade_s1_cost_receipts WHERE log_id = $1")
        .bind(log.id).fetch_optional(&mut *tx).await?;
    if let Some((attempt, cost)) = prior {
        let claimed: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1)")
            .bind(log.id).fetch_one(&mut *tx).await?;
        if !claimed && log.poll_evidence.as_ref().is_some_and(|proof| proof.attempt == attempt) {
            crate::relay::cascade::billing::validate_s1_cost_receipt(&mut tx, &identity, cost).await?;
            tx.commit().await?;
            return Ok(());
        }
    }
    let (attempt, output, ..) = locked_result(&mut tx, state, log.id, &log.user_id, "succeeded").await?;
    crate::relay::cascade::billing::merchant_cascade_s1_cost_tx(&mut tx, &identity, attempt, &output.body).await?;
    consume_result(&mut tx, log.id, attempt, &log.user_id, log.merchant_id, "succeeded", &output.body).await?;
    tx.commit().await?;
    Ok(())
}

async fn locked_result(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, state: &AppState,
    log_id: i64, owner: &str, status: &str,
) -> Result<(uuid::Uuid, super::UpstreamPollOk, TaskRelayLogRow, i64, String), sqlx::Error> {
    let row: Option<(uuid::Uuid, String, i64, String)> = sqlx::query_as("SELECT a.attempt_id, r.encrypted_response, a.stage, a.upstream_task_id FROM mc_task_poll_claims c JOIN mc_task_poll_attempts a ON a.attempt_id = c.attempt_id AND a.log_id = c.log_id JOIN mc_task_poll_results r ON r.attempt_id = a.attempt_id JOIN logs l ON l.id = a.log_id WHERE l.id = $1 AND l.user_id = $2 AND l.user_id = a.user_id AND l.merchant_id = a.merchant_id AND l.task_id = a.gateway_task_id AND COALESCE(l.model_mid, '') = a.model_mid AND l.channel_id = a.channel_id AND l.channel_config_id IS NOT DISTINCT FROM a.channel_config_id AND r.status = $3 AND l.is_completed = 0 AND l.status_code = 200 AND l.billing_detail ILIKE '%冻结%' AND NOT EXISTS (SELECT 1 FROM logs_archive ar WHERE ar.id = l.id) FOR UPDATE OF c")
        .bind(log_id).bind(owner).bind(status).fetch_optional(&mut **tx).await?;
    let (attempt, stored, stage, upstream_task) = row.ok_or_else(|| sqlx::Error::Protocol("merchant durable poll result missing or changed".into()))?;
    let locked_log = sqlx::query_as::<_, TaskRelayLogRow>(&super::format_task_relay_sql(state, "id = ?"))
        .bind(log_id).fetch_one(&mut **tx).await?;
    let output = decrypt_bound_result(&state.config.encryption_key, attempt, &stored, Some(&frozen_log_digest(&locked_log)?))?;
    let raw_status = crate::relay::response_formatter::extract_raw_status(&output.resp_json);
    if raw_status.is_empty() || raw_status.eq_ignore_ascii_case("unknown") || raw_status.eq_ignore_ascii_case("not_found")
        || output.task_status != status || super::normalize_task_status(&raw_status) != status {
        return Err(sqlx::Error::Protocol("merchant poll terminal status mismatch".into()));
    }
    Ok((attempt, output, locked_log, stage, upstream_task))
}

/// Store adapter output before interpreting or rewriting it. The ciphertext is
/// bound to this attempt so a copied result cannot authorize another task.
#[derive(serde::Serialize, serde::Deserialize)]
struct PollResult {
    // The original v1 producer emitted results without a kind field. Only that
    // historical result type has a default; plan/cancel_target stay explicit.
    #[serde(default = "legacy_result_kind")]
    kind: String,
    version: i64,
    attempt_id: uuid::Uuid,
    url: String,
    body: String,
    task_status: String,
    #[serde(default)]
    frozen_log_sha256: Option<String>,
}

fn legacy_result_kind() -> String { "result".into() }

fn frozen_log_digest(log: &TaskRelayLogRow) -> Result<String, sqlx::Error> {
    // S2 postprocessing advances only these delivery markers. They are checked
    // by the cascade binding/manifest protocol, not a change to frozen billing.
    let mut tag: serde_json::Value = serde_json::from_str(&log.plugin_tag).unwrap_or(serde_json::Value::String(log.plugin_tag.clone()));
    if let Some(cascade) = tag.get_mut("cascade").and_then(serde_json::Value::as_object_mut) {
        cascade.remove("s2_ready");
        cascade.remove("s2_postprocessing");
    }
    let snapshot = serde_json::to_vec(&(
        (log.id, &log.user_id, log.merchant_id, &log.task_id, &log.model, &log.model_mid, log.channel_id, log.channel_config_id, log.token_id, log.team_id),
        (log.cost, log.pre_deduct_gift, &log.billing_features, &tag, &log.post_response, &log.response_content, &log.request_content, &log.upstream_req_content, &log.category, &log.forward_eid, &log.endpoint, &log.billing_detail),
    )).map_err(|_| sqlx::Error::Protocol("merchant frozen poll snapshot invalid".into()))?;
    Ok(hex::encode(Sha256::digest(snapshot)))
}

fn result_cipher(key: &str) -> Result<aes_gcm::Aes256Gcm, sqlx::Error> {
    use aes_gcm::KeyInit;
    if key.is_empty() { return Err(sqlx::Error::Protocol("merchant poll encryption key missing".into())); }
    let mut hash = Sha256::new();
    hash.update(b"tokensbyte-merchant-poll-v1:");
    hash.update(key.as_bytes());
    let digest = hash.finalize();
    aes_gcm::Aes256Gcm::new_from_slice(&digest)
        .map_err(|_| sqlx::Error::Protocol("merchant poll cipher invalid".into()))
}

#[cfg(test)]
pub(super) fn encrypt_result(key: &str, attempt: uuid::Uuid, result: &super::UpstreamPollOk) -> Result<String, sqlx::Error> {
    encrypt_bound_result(key, attempt, result, None)
}

fn encrypt_bound_result(key: &str, attempt: uuid::Uuid, result: &super::UpstreamPollOk, frozen_log_sha256: Option<String>) -> Result<String, sqlx::Error> {
    encrypt_envelope(key, attempt, result, frozen_log_sha256, "result")
}

pub(super) fn encrypt_envelope(key: &str, attempt: uuid::Uuid, result: &super::UpstreamPollOk, frozen_log_sha256: Option<String>, kind: &str) -> Result<String, sqlx::Error> {
    use aes_gcm::aead::{Aead, Payload};
    use rand::RngCore;
    let cipher = result_cipher(key)?;
    let mut nonce = [0_u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let plain = serde_json::to_vec(&PollResult {
        kind: kind.into(), version: 1, attempt_id: attempt, url: result.url.clone(), body: result.body.clone(), task_status: result.task_status.clone(),
        frozen_log_sha256,
    }).map_err(|_| sqlx::Error::Protocol("merchant poll result serialization failed".into()))?;
    let encrypted = cipher.encrypt(aes_gcm::Nonce::from_slice(&nonce), Payload { msg: &plain, aad: attempt.as_bytes() })
        .map_err(|_| sqlx::Error::Protocol("merchant poll result encryption failed".into()))?;
    Ok(format!("v1:{}:{}", hex::encode(nonce), hex::encode(encrypted)))
}

#[cfg(test)]
pub(super) fn decrypt_result(key: &str, attempt: uuid::Uuid, stored: &str) -> Result<super::UpstreamPollOk, sqlx::Error> {
    decrypt_bound_result(key, attempt, stored, None)
}

fn decrypt_bound_result(key: &str, attempt: uuid::Uuid, stored: &str, expected: Option<&str>) -> Result<super::UpstreamPollOk, sqlx::Error> {
    decrypt_envelope(key, attempt, stored, expected, "result")
}

pub(super) fn decrypt_envelope(key: &str, attempt: uuid::Uuid, stored: &str, expected: Option<&str>, kind: &str) -> Result<super::UpstreamPollOk, sqlx::Error> {
    use aes_gcm::aead::{Aead, Payload};
    let invalid = || sqlx::Error::Protocol("merchant poll result invalid".into());
    let (nonce, encrypted) = stored.strip_prefix("v1:").and_then(|s| s.split_once(':')).ok_or_else(invalid)?;
    let nonce = hex::decode(nonce).map_err(|_| invalid())?;
    if nonce.len() != 12 { return Err(invalid()); }
    let encrypted = hex::decode(encrypted).map_err(|_| invalid())?;
    let plain = result_cipher(key)?.decrypt(aes_gcm::Nonce::from_slice(&nonce), Payload { msg: &encrypted, aad: attempt.as_bytes() })
        .map_err(|_| invalid())?;
    let result: PollResult = serde_json::from_slice(&plain).map_err(|_| invalid())?;
    if result.kind != kind || result.version != 1 || result.attempt_id != attempt { return Err(invalid()); }
    if kind == "result" && (result.url == "registered_poll_plan_v1" || result.url == "cancel_target_v1"
        || matches!(result.task_status.as_str(), "plan" | "cancel_target")) { return Err(invalid()); }
    if expected.is_some() && result.frozen_log_sha256.as_deref() != expected { return Err(invalid()); }
    let resp_json = serde_json::from_str(&result.body).map_err(|_| invalid())?;
    Ok(super::UpstreamPollOk { url: result.url, body: result.body, task_status: result.task_status, resp_json })
}

#[cfg(test)]
#[derive(serde::Deserialize)]
struct FalQueueStatus {
    request_id: String,
    status: String,
    #[serde(default)]
    error: Option<serde_json::Value>,
    #[serde(default)]
    error_type: Option<serde_json::Value>,
    #[serde(default)]
    data: Option<serde_json::Value>,
    #[serde(default)]
    code: Option<serde_json::Value>,
}

#[cfg(test)]
pub(super) struct FalNonterminalEvidence {
    pub status: &'static str,
    pub response_sha256: String,
    pub response_bytes: i64,
}

/// This validates adapter output only; it does not authenticate the sender or release a claim.
#[cfg(test)]
pub(super) fn fal_nonterminal_evidence(task_id: &str, body: &str) -> Option<FalNonterminalEvidence> {
    if task_id.is_empty() { return None; }
    let parsed: FalQueueStatus = serde_json::from_str(body).ok()?;
    if parsed.request_id != task_id || parsed.error.is_some() || parsed.error_type.is_some() || parsed.data.is_some() || parsed.code.is_some() { return None; }
    let status = match parsed.status.as_str() {
        "IN_QUEUE" => "pending",
        "IN_PROGRESS" => "in_progress",
        _ => return None,
    };
    Some(FalNonterminalEvidence {
        status,
        response_sha256: hex::encode(Sha256::digest(body.as_bytes())),
        response_bytes: i64::try_from(body.len()).ok()?,
    })
}

pub(super) struct RegisteredPoll<'a> {
    attempt_id: uuid::Uuid,
    log: &'a TaskRelayLogRow,
    channel: &'a crate::models::Channel,
    resolved: &'a crate::relay::forward::ResolvedForward,
    plan: crate::relay::cascade::CascadePollPlan<'a>,
}

/// Encrypted with the attempt's AEAD binding. Channel serde intentionally omits
/// api_key, so include it explicitly inside ciphertext, never plaintext SQL.
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredPollPlan {
    channel: serde_json::Value,
    api_key: String,
    target_type: String,
    upstream_path: String,
    poll_path: Option<String>,
    auth_type: String,
    task_id: String,
    model: String,
    stage: i64,
    frozen_log_sha256: String,
}

/// Only the original read-only polling route is carried across acceptance.
/// Bind the ciphertext to the accepted task and the prepayment source identity.
#[derive(serde::Serialize, serde::Deserialize)]
struct AcceptedPollPayload {
    log_id: i64,
    merchant_id: i64,
    user_id: String,
    token_id: i64,
    channel_config_id: Option<i64>,
    gateway_task_id: String,
    poll: StoredPollPlan,
}

pub(crate) struct AcceptedPollRoute {
    pub channel: crate::models::Channel,
    pub resolved: crate::relay::forward::ResolvedForward,
    pub model: String,
    pub upstream_task_id: String,
    pub(super) stage: i64,
}

impl AcceptedPollRoute {
    /// The S1 receipt contains transport only. It can report S1 progress or
    /// failure while the rule is unavailable, but cannot run success handling.
    pub(super) fn s1_poll_only_rule(
        &self, live_rule: Option<&crate::relay::forward::ResolvedForward>, post_response: &str,
    ) -> Option<crate::relay::forward::ResolvedForward> {
        if self.stage != 1 || live_rule.is_some_and(|rule| rule.is_cascade) { return None; }
        let still_s1 = post_response.trim().is_empty()
            || serde_json::from_str::<serde_json::Value>(post_response)
                .is_ok_and(|post| post.is_object() && post.get("stage2").is_none());
        still_s1.then(|| self.resolved.clone())
    }

    /// Only the S1 poll target uses the accepted channel and adapter. Pass
    /// that transport to dispatch too, since registration rebuilds the plan.
    pub(super) fn overlay_s1<'a>(&'a self, plan: &mut crate::relay::cascade::CascadePollPlan<'a>) {
        if self.stage == 1 && plan.stage == 1 {
            plan.poll.channel = std::borrow::Cow::Borrowed(&self.channel);
            plan.poll.resolved = std::borrow::Cow::Borrowed(&self.resolved);
            plan.poll.task_id = std::borrow::Cow::Borrowed(&self.upstream_task_id);
            plan.poll.model = std::borrow::Cow::Borrowed(&self.model);
        }
    }
}

pub(super) fn accepted_upstream_task(stage: i64, tag: &str, gateway_task: &str) -> Option<String> {
    match stage {
        0 => Some(crate::relay::cascade::cascade_json_str(tag, "/upstream_task")
            .unwrap_or_else(|| gateway_task.to_string())),
        1 => {
            let tag: serde_json::Value = serde_json::from_str(tag).ok()?;
            let task = tag.pointer("/cascade/s1_task_id")?.as_str()?.trim();
            (!task.is_empty()).then(|| task.to_string())
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn seal_accepted_poll_route(
    state: &AppState, log_id: i64, merchant_id: i64, user_id: &str, token_id: i64,
    channel: &crate::models::Channel, channel_config_id: Option<i64>,
    resolved: &crate::relay::forward::ResolvedForward, model: &str,
    task: &str, plugin_tag: Option<&str>,
) -> Result<String, sqlx::Error> {
    let invalid = || sqlx::Error::Protocol("accepted merchant poll route invalid".into());
    let attempt = uuid::Uuid::new_v4();
    let stage = i64::from(resolved.is_cascade);
    let tag = plugin_tag.unwrap_or("");
    if task.is_empty() || crate::relay::cascade::cascade_plugin_tag_present(tag) != resolved.is_cascade {
        return Err(invalid());
    }
    let upstream_task = accepted_upstream_task(stage, tag, task).ok_or_else(invalid)?;
    let payload = AcceptedPollPayload {
        log_id, merchant_id, user_id: user_id.to_string(), token_id, channel_config_id,
        gateway_task_id: task.to_string(),
        poll: StoredPollPlan {
            channel: serde_json::to_value(channel).map_err(|_| invalid())?, api_key: channel.api_key.clone(),
            target_type: resolved.target_type.clone(), upstream_path: resolved.upstream_path.clone(),
            poll_path: resolved.poll_path.clone(), auth_type: resolved.auth_type.clone(),
            task_id: upstream_task, model: model.to_string(), stage, frozen_log_sha256: String::new(),
        },
    };
    let envelope = super::UpstreamPollOk {
        url: "accepted_poll_route_v1".into(),
        body: serde_json::to_string(&payload).map_err(|_| invalid())?,
        resp_json: serde_json::Value::Null, task_status: "plan".into(),
    };
    let sealed = encrypt_envelope(&state.config.encryption_key, attempt, &envelope, None, "accepted_poll_route")?;
    Ok(format!("{attempt}:{sealed}"))
}

/// Native cancellation may only consume a stage-0 route. Do not let an S1
/// polling receipt authorize its pre-cancel query or DELETE.
pub(crate) async fn load_accepted_poll_route(
    state: &AppState, log: &TaskRelayLogRow,
) -> Result<Option<AcceptedPollRoute>, sqlx::Error> {
    let route = load_accepted_task_poll_route(state, log).await?;
    if route.as_ref().is_some_and(|route| route.stage != 0) {
        return Err(sqlx::Error::Protocol("cascade polling receipt cannot authorize cancellation".into()));
    }
    Ok(route)
}

/// A present but invalid receipt is a reconciliation hold, never a reason to
/// query the current channel with a potentially unrelated account.
pub(super) async fn load_accepted_task_poll_route(
    state: &AppState, log: &TaskRelayLogRow,
) -> Result<Option<AcceptedPollRoute>, sqlx::Error> {
    if log.merchant_id <= 0 || log.status_code != 200 || log.is_completed != 0 { return Ok(None); }
    let ciphertext: Option<(String, bool)> = sqlx::query_as(
        "SELECT accepted_poll_route, EXISTS (SELECT 1 FROM channels WHERE id=$2)
         AND ($3::bigint IS NULL OR EXISTS (SELECT 1 FROM channel_configs WHERE id=$3))
         FROM mc_billing_receipts WHERE log_id=$1 AND state=1 AND accepted_poll_route IS NOT NULL",
    ).bind(log.id).bind(log.channel_id).bind(log.channel_config_id).fetch_optional(&state.db.pool).await?;
    let Some((ciphertext, source_exists)) = ciphertext else {
        if log.category != "视频" || log.channel_config_id.is_none() { return Ok(None); }
        let route = crate::relay::ark_task_ownership::load_accepted_intent_poll_route(state, log).await
            .map_err(|_| sqlx::Error::Protocol("Ark accepted poll route requires reconciliation".into()))?;
        let Some(route) = route else { return Ok(None); };
        let stage = i64::from(route.resolved.is_cascade);
        if crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag) != route.resolved.is_cascade
            || accepted_upstream_task(stage, &log.plugin_tag, &log.task_id).as_deref() != Some(route.upstream_task_id.as_str())
        {
            return Err(sqlx::Error::Protocol("Ark accepted poll route does not match task".into()));
        }
        return Ok(Some(AcceptedPollRoute {
            channel: route.channel, resolved: route.resolved, model: route.model,
            upstream_task_id: route.upstream_task_id, stage,
        }));
    };
    let invalid = || sqlx::Error::Protocol("accepted merchant poll route does not match task".into());
    if !source_exists { return Err(invalid()); }
    let (id, encrypted) = ciphertext.split_once(':').ok_or_else(invalid)?;
    let id = uuid::Uuid::parse_str(id).map_err(|_| invalid())?;
    let envelope = decrypt_envelope(&state.config.encryption_key, id, encrypted, None, "accepted_poll_route")?;
    if envelope.url != "accepted_poll_route_v1" || envelope.task_status != "plan" { return Err(invalid()); }
    let payload: AcceptedPollPayload = serde_json::from_str(&envelope.body).map_err(|_| invalid())?;
    let stage = i64::from(crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag));
    let task = accepted_upstream_task(stage, &log.plugin_tag, &log.task_id).ok_or_else(invalid)?;
    if payload.log_id != log.id || payload.merchant_id != log.merchant_id || payload.user_id != log.user_id
        || Some(payload.token_id) != log.token_id || payload.channel_config_id != log.channel_config_id
        || payload.gateway_task_id != log.task_id || payload.poll.task_id != task || task.is_empty()
        || payload.poll.stage != stage
    {
        return Err(invalid());
    }
    let route = payload.poll.into_route()?;
    if route.channel.id != log.channel_id { return Err(invalid()); }
    Ok(Some(route))
}

fn encrypt_plan(state: &AppState, attempt: uuid::Uuid, log: &TaskRelayLogRow, plan: &crate::relay::cascade::CascadePollPlan<'_>) -> Result<String, sqlx::Error> {
    let invalid = || sqlx::Error::Protocol("poll plan serialization invalid".into());
    let stored = StoredPollPlan {
        channel: serde_json::to_value(plan.poll.channel.as_ref()).map_err(|_| invalid())?,
        api_key: plan.poll.channel.api_key.clone(), target_type: plan.poll.resolved.target_type.clone(),
        upstream_path: plan.poll.resolved.upstream_path.clone(), poll_path: plan.poll.resolved.poll_path.clone(), auth_type: plan.poll.resolved.auth_type.clone(),
        task_id: plan.poll.task_id.to_string(), model: plan.poll.model.to_string(), stage: i64::from(plan.stage), frozen_log_sha256: frozen_log_digest(log)?,
    };
    seal_registered_plan(state, attempt, &stored)
}

fn seal_registered_plan(state: &AppState, attempt: uuid::Uuid, stored: &StoredPollPlan) -> Result<String, sqlx::Error> {
    let body = serde_json::to_string(stored).map_err(|_| sqlx::Error::Protocol("poll plan serialization invalid".into()))?;
    encrypt_envelope(&state.config.encryption_key, attempt, &super::UpstreamPollOk { url: "registered_poll_plan_v1".into(), body, resp_json: serde_json::Value::Null, task_status: "plan".into() }, None, "plan")
}

fn decode_registered_plan(state: &AppState, attempt: uuid::Uuid, encrypted: &str) -> Result<StoredPollPlan, sqlx::Error> {
    let invalid = || sqlx::Error::Protocol("original registered poll plan invalid".into());
    let envelope = decrypt_envelope(&state.config.encryption_key, attempt, encrypted, None, "plan")?;
    if envelope.url != "registered_poll_plan_v1" || envelope.task_status != "plan" { return Err(invalid()); }
    let stored: StoredPollPlan = serde_json::from_str(&envelope.body).map_err(|_| invalid())?;
    if !(0..=2).contains(&stored.stage) || stored.task_id.is_empty() { return Err(invalid()); }
    Ok(stored)
}

fn open_registered_plan(state: &AppState, log: &TaskRelayLogRow, attempt: uuid::Uuid, encrypted: &str) -> Result<StoredPollPlan, sqlx::Error> {
    let stored = decode_registered_plan(state, attempt, encrypted)?;
    if stored.frozen_log_sha256 != frozen_log_digest(log)? {
        return Err(sqlx::Error::Protocol("original poll plan belongs to another frozen snapshot".into()));
    }
    Ok(stored)
}

impl StoredPollPlan {
    fn into_route(mut self) -> Result<AcceptedPollRoute, sqlx::Error> {
        self.channel["api_key"] = serde_json::json!(&self.api_key);
        let mut channel: crate::models::Channel = serde_json::from_value(self.channel)
            .map_err(|_| sqlx::Error::Protocol("original poll channel invalid".into()))?;
        channel.api_key = self.api_key;
        let resolved = crate::relay::forward::ResolvedForward {
            target_type: self.target_type, upstream_path: self.upstream_path,
            poll_path: self.poll_path, auth_type: self.auth_type,
            is_cascade: self.stage != 0,
            ..Default::default()
        };
        Ok(AcceptedPollRoute { channel, resolved, model: self.model, upstream_task_id: self.task_id, stage: self.stage })
    }
}

async fn replay_plan(state: &std::sync::Arc<AppState>, log: &TaskRelayLogRow, attempt: uuid::Uuid, encrypted: &str, refresh_task: Option<(&str, i64)>) -> Result<super::UpstreamPollOk, super::UpstreamPollFail> {
    let invalid = || super::UpstreamPollFail::SettlementPending { message: "原轮询计划无法验证，请核对".into() };
    let stored = open_registered_plan(state, log, attempt, encrypted).map_err(|_| invalid())?;
    if refresh_task.is_some_and(|(task, stage)| stored.stage != stage || stored.task_id != task) { return Err(invalid()); }
    let AcceptedPollRoute { channel, resolved, model, upstream_task_id, stage } =
        stored.into_route().map_err(|_| invalid())?;
    let plan = crate::relay::cascade::CascadePollPlan {
        stage: stage as u8, post_resp_json: serde_json::from_str(&log.post_response).unwrap_or_default(),
        poll: crate::relay::cascade::CascadePollTarget { channel: std::borrow::Cow::Borrowed(&channel), resolved: std::borrow::Cow::Borrowed(&resolved), task_id: std::borrow::Cow::Borrowed(&upstream_task_id), model: std::borrow::Cow::Borrowed(&model) },
    };
    // Original channel argument is used only for auth-failure accounting on
    // merchant polls. No submit/resubmit path is enabled for merchant replay.
    if let Some((task, stage)) = refresh_task {
        let result = super::run_upstream_poll(state, log, &channel, &resolved, &plan).await?;
        let sufficient = match stage {
            0 => video_usage_refresh_sufficient(task, &result),
            2 => s2_output_refresh_sufficient(task, &result),
            _ => false,
        };
        if !sufficient { return Err(invalid()); }
        return Ok(result);
    }
    let (_, result) = RegisteredPoll { attempt_id: attempt, log, channel: &channel, resolved: &resolved, plan }.run(state).await;
    result
}

fn s2_output_refresh_needed(log: &TaskRelayLogRow, saved: &super::UpstreamPollOk) -> bool {
    let Ok(tag) = serde_json::from_str::<serde_json::Value>(&log.plugin_tag) else { return false; };
    let Ok(post) = serde_json::from_str::<serde_json::Value>(&log.post_response) else { return false; };
    let Some(cascade) = tag.get("cascade").and_then(serde_json::Value::as_object) else { return false; };
    let task = post.get("stage2").map(crate::relay::response_formatter::find_id).unwrap_or_default();
    !task.is_empty() && cascade.get("skip_s2").and_then(serde_json::Value::as_bool) != Some(true)
        && !cascade.contains_key("s2_ready") && !cascade.contains_key("s2_postprocessing")
        && saved.task_status == "succeeded" && crate::relay::response_formatter::find_id(&saved.resp_json) == task
        && crate::relay::cascade::merchant_s2_video_url(&saved.resp_json).is_none()
}

pub(super) fn s2_output_refresh_sufficient(task: &str, result: &super::UpstreamPollOk) -> bool {
    !task.is_empty() && !result.url.is_empty() && result.task_status == "succeeded"
        && super::normalize_task_status(&crate::relay::response_formatter::extract_raw_status(&result.resp_json)) == "succeeded"
        && crate::relay::response_formatter::find_id(&result.resp_json) == task
        && crate::relay::cascade::merchant_s2_video_url(&result.resp_json).is_some()
}

/// S2 needs the new result committed before media processing can use it.
async fn publish_refreshed_s2_output(
    state: &AppState, log: &TaskRelayLogRow, previous: uuid::Uuid, output: &super::UpstreamPollOk,
) -> Result<uuid::Uuid, sqlx::Error> {
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await?;
    let owner: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM logs WHERE id=$1 AND user_id=$2 AND merchant_id=$3
         AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations WHERE log_id=$1 AND phase='postprocess')
         FOR UPDATE",
    )
        .bind(log.id).bind(&log.user_id).bind(log.merchant_id).fetch_optional(&mut *tx).await?;
    let invalid = || sqlx::Error::Protocol("merchant S2 output follow-up evidence changed".into());
    if owner.is_none() { return Err(invalid()); }
    let (attempt, saved, current, stage, task) = locked_result(&mut tx, state, log.id, &log.user_id, "succeeded").await?;
    let digest = frozen_log_digest(log)?;
    if attempt != previous || stage != 2 || frozen_log_digest(&current)? != digest
        || !s2_output_refresh_needed(&current, &saved) || !s2_output_refresh_sufficient(&task, output)
    { return Err(invalid()); }
    let next = uuid::Uuid::new_v4();
    replace_saved_success(&mut tx, state, &current, previous, next, stage, output).await?;
    tx.commit().await?;
    Ok(next)
}

impl RegisteredPoll<'_> {
    /// Consumes the registration for one complete poll operation, including any internal retries.
    pub(super) async fn run(self, state: &std::sync::Arc<AppState>) -> (uuid::Uuid, Result<super::UpstreamPollOk, super::UpstreamPollFail>) {
        let mut result = super::run_upstream_poll(state, self.log, self.channel, self.resolved, &self.plan).await;
        if let Ok(ref mut output) = result {
            if let Some(status) = super::explicit_poll_progress(&self.plan.poll.resolved.target_type, self.plan.poll.task_id.as_ref(), &output.body) {
                output.task_status = status.into();
            }
            if output.body.is_empty() || output.url.is_empty() {
                return (self.attempt_id, Err(super::UpstreamPollFail::SettlementPending { message: "级联内部等待没有上游网络凭证，保留领取".into() }));
            }
            if persist_result(state, self.log, self.attempt_id, output).await.is_err() {
                return (self.attempt_id, Err(super::UpstreamPollFail::SettlementPending { message: "商户轮询结果保存失败，保留领取等待核对".into() }));
            }
        }
        (self.attempt_id, result)
    }
}

pub(super) async fn persist_result(state: &AppState, log: &TaskRelayLogRow, attempt: uuid::Uuid, result: &super::UpstreamPollOk) -> Result<(), sqlx::Error> {
    let ciphertext = encrypt_bound_result(&state.config.encryption_key, attempt, result, Some(frozen_log_digest(log)?))?;
    let digest = hex::encode(Sha256::digest(result.body.as_bytes()));
    let bytes = i64::try_from(result.body.len()).map_err(|_| sqlx::Error::Protocol("merchant poll response too large".into()))?;
    let mut tx = state.db.pool.begin().await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await?;
    let owned: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 AND task_id = $4 AND is_completed = 0 FOR UPDATE")
        .bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).fetch_optional(&mut *tx).await?;
    if owned.is_none() { return Err(sqlx::Error::Protocol("merchant poll result owner changed".into())); }
    let saved: Option<uuid::Uuid> = sqlx::query_scalar("INSERT INTO mc_task_poll_results (attempt_id, status, response_sha256, response_bytes, encrypted_response) \
        SELECT a.attempt_id, $5, $6, $7, $8 FROM mc_task_poll_claims c JOIN mc_task_poll_attempts a ON a.attempt_id = c.attempt_id AND a.log_id = c.log_id \
        WHERE c.log_id = $1 AND a.attempt_id = $2 AND a.user_id = $3 AND a.merchant_id = $4 \
        ON CONFLICT (attempt_id) DO UPDATE SET attempt_id = EXCLUDED.attempt_id \
        WHERE mc_task_poll_results.response_sha256 = EXCLUDED.response_sha256 AND mc_task_poll_results.status = EXCLUDED.status \
        AND mc_task_poll_results.response_bytes = EXCLUDED.response_bytes RETURNING attempt_id")
        .bind(log.id).bind(attempt).bind(&log.user_id).bind(log.merchant_id).bind(&result.task_status)
        .bind(digest).bind(bytes).bind(ciphertext).fetch_optional(&mut *tx).await?;
    if saved.is_none() { return Err(sqlx::Error::Protocol("merchant poll result claim missing or conflicting".into())); }
    tx.commit().await
}

/// A surviving claim with no result is unresolved, never permission to resend.
/// Recovery authenticates task identity; callers must still validate the frozen
/// billing snapshot and consume the claim inside the settlement transaction.
pub(super) async fn recover_result(state: &AppState, log: &TaskRelayLogRow) -> Result<Option<(uuid::Uuid, super::UpstreamPollOk)>, sqlx::Error> {
    let row: Option<(uuid::Uuid, Option<String>, String, i64, bool)> = sqlx::query_as("SELECT a.attempt_id, r.encrypted_response, a.user_id, a.merchant_id, \
        a.gateway_task_id = $2 AND a.model_mid = $3 AND a.channel_id = $4 AND a.channel_config_id IS NOT DISTINCT FROM $5 \
        FROM mc_task_poll_claims c JOIN mc_task_poll_attempts a ON a.log_id = c.log_id AND a.attempt_id = c.attempt_id \
        LEFT JOIN mc_task_poll_results r ON r.attempt_id = a.attempt_id WHERE c.log_id = $1")
        .bind(log.id).bind(&log.task_id).bind(&log.model_mid).bind(log.channel_id).bind(log.channel_config_id).fetch_optional(&state.db.pool).await?;
    let Some((attempt, stored, owner, merchant, same)) = row else { return Ok(None); };
    if !same || owner != log.user_id || merchant != log.merchant_id { return Err(sqlx::Error::Protocol("merchant poll recovery identity mismatch".into())); }
    let stored = stored.ok_or_else(|| sqlx::Error::Protocol("merchant poll outcome unknown; reconciliation required".into()))?;
    Ok(Some((attempt, decrypt_bound_result(&state.config.encryption_key, attempt, &stored, Some(&frozen_log_digest(log)?))?)))
}

pub(super) async fn recover_failed_poll(
    state: &AppState, log: &TaskRelayLogRow, stage: i64, scheduled: Option<uuid::Uuid>,
) -> Result<Option<(uuid::Uuid, super::UpstreamPollOk)>, sqlx::Error> {
    let row: Option<(uuid::Uuid, String)> = sqlx::query_as(
        "SELECT a.attempt_id, r.encrypted_response FROM mc_task_poll_claims c
         JOIN mc_task_poll_attempts a ON a.log_id=c.log_id AND a.attempt_id=c.attempt_id
         JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id
         WHERE c.log_id=$1 AND a.stage=$9 AND r.status='failed' AND ($2::uuid IS NULL OR c.attempt_id=$2)
           AND a.user_id=$3 AND a.merchant_id=$4 AND a.gateway_task_id=$5 AND a.model_mid=$6
           AND a.channel_id=$7 AND a.channel_config_id IS NOT DISTINCT FROM $8",
    ).bind(log.id).bind(scheduled).bind(&log.user_id).bind(log.merchant_id)
        .bind(&log.task_id).bind(&log.model_mid).bind(log.channel_id).bind(log.channel_config_id).bind(stage)
        .fetch_optional(&state.db.pool).await?;
    let Some((attempt, stored)) = row else { return Ok(None); };
    if scheduled.is_some() && reserve_poll_recovery(state, log.id, attempt, false).await?.is_none() {
        return Err(sqlx::Error::Protocol("merchant failure recovery is not due".into()));
    }
    let result = decrypt_bound_result(&state.config.encryption_key, attempt, &stored, Some(&frozen_log_digest(log)?))?;
    Ok(Some((attempt, result)))
}

fn video_usage_refresh_needed(log: &TaskRelayLogRow, result: &super::UpstreamPollOk) -> bool {
    if log.merchant_id <= 0 || log.category != "视频" || result.task_status != "succeeded"
        || crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag)
        || crate::relay::response_formatter::find_urls(&result.resp_json).is_empty()
    {
        return false;
    }
    uses_frozen_token_rule(log)
        && crate::relay::usage_extractor::parse_merchant_usage(&result.body)
            .is_some_and(|usage| !super::settle::merchant_task_usage_sufficient("tokens", &usage))
}

pub(super) fn video_usage_refresh_sufficient(task: &str, result: &super::UpstreamPollOk) -> bool {
    result.task_status == "succeeded"
        && super::normalize_task_status(&crate::relay::response_formatter::extract_raw_status(&result.resp_json)) == "succeeded"
        && !result.url.is_empty()
        && crate::relay::response_formatter::find_id(&result.resp_json) == task
        && !crate::relay::response_formatter::find_urls(&result.resp_json).is_empty()
        && crate::relay::usage_extractor::parse_merchant_usage(&result.body).is_some_and(|usage| {
            super::settle::merchant_task_usage_sufficient("tokens", &usage)
                && !crate::relay::usage_extractor::merchant_total_exceeds_parts(&usage)
        })
}

#[derive(Clone, Copy)]
pub(super) enum PollRecovery {
    Disabled,
    Manual,
    Scheduled { attempt: uuid::Uuid, stage: i64 },
}

pub(super) struct SavedPollSuccess {
    route: AcceptedPollRoute,
    source: Option<AcceptedPollRoute>,
    attempt: uuid::Uuid,
    output: super::UpstreamPollOk,
}

impl SavedPollSuccess {
    pub(super) fn settlement_route(&self) -> &AcceptedPollRoute {
        self.source.as_ref().unwrap_or(&self.route)
    }

    pub(super) fn local_plan<'a>(
        &self, log: &TaskRelayLogRow, channel: &'a crate::models::Channel,
        resolved: &'a crate::relay::forward::ResolvedForward,
    ) -> crate::relay::cascade::CascadePollPlan<'a> {
        use std::borrow::Cow;
        crate::relay::cascade::CascadePollPlan {
            stage: self.route.stage as u8,
            post_resp_json: serde_json::from_str(&log.post_response).unwrap_or_default(),
            poll: crate::relay::cascade::CascadePollTarget {
                channel: Cow::Borrowed(channel), resolved: Cow::Borrowed(resolved),
                task_id: Cow::Owned(self.route.upstream_task_id.clone()), model: Cow::Owned(self.route.model.clone()),
            },
        }
    }

    pub(super) fn into_poll_result(self) -> (super::UpstreamPollOk, Option<PollEvidence>) {
        let proof = SettlementEvidence::from_result(self.attempt, &self.output);
        (self.output, Some(PollEvidence::Settlement(proof)))
    }
}

/// Load a completed poll and its authenticated formatting context before
/// resolving a live route. The caller must only consume the result locally.
pub(super) async fn load_saved_poll_success(
    state: &AppState, log: &TaskRelayLogRow, recovery: PollRecovery,
) -> Result<Option<SavedPollSuccess>, sqlx::Error> {
    if log.merchant_id <= 0 || log.status_code != 200 || log.is_completed != 0
        || !log.billing_detail.as_deref().is_some_and(|detail| detail.contains("冻结"))
    { return Ok(None); }
    let (stage, expected_task) = if !crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag) {
        (0_i64, None)
    } else if crate::relay::cascade::cascade_is_skip_s2(&log.plugin_tag) {
        let still_s1 = log.post_response.trim().is_empty()
            || serde_json::from_str::<serde_json::Value>(&log.post_response)
                .is_ok_and(|post| post.is_object() && post.get("stage2").is_none());
        if !still_s1 { return Ok(None); }
        let Some(task) = accepted_upstream_task(1, &log.plugin_tag, &log.task_id) else { return Ok(None); };
        (1, Some(task))
    } else {
        let Some(task) = crate::relay::cascade::merchant_sealed_s2_ready_task(
            &log.plugin_tag, &log.post_response, &log.response_content,
        ) else { return Ok(None); };
        (2, Some(task))
    };
    let scheduled = match recovery {
        PollRecovery::Scheduled { stage: expected, .. } if expected != stage => return Ok(None),
        PollRecovery::Scheduled { attempt, .. } => Some(attempt),
        _ => None,
    };
    let row: Option<(uuid::Uuid, String, String, String, bool, bool)> = sqlx::query_as(
        "WITH source AS (
           SELECT attempt_id, TRUE AS claimed FROM mc_task_poll_claims WHERE log_id=$1
           UNION ALL
           SELECT attempt_id, FALSE AS claimed FROM mc_cascade_s1_cost_receipts
           WHERE log_id=$1 AND $9=1 AND NOT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id=$1)
         )
         SELECT a.attempt_id, a.upstream_task_id, a.encrypted_plan, r.encrypted_response, s.claimed,
           EXISTS (SELECT 1 FROM logs_archive WHERE id=$1)
           OR EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id=$1)
           OR EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id=$1)
           OR ($9=1 AND EXISTS (SELECT 1 FROM mc_cascade_media_operations WHERE log_id=$1))
         FROM source s
         JOIN mc_task_poll_attempts a ON a.log_id=$1 AND a.attempt_id=s.attempt_id
         JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id
         WHERE a.stage=$9 AND r.status='succeeded' AND a.encrypted_plan IS NOT NULL
           AND ($2::uuid IS NULL OR a.attempt_id=$2)
           AND a.user_id=$3 AND a.merchant_id=$4 AND a.gateway_task_id=$5 AND a.model_mid=$6
           AND a.channel_id=$7 AND a.channel_config_id IS NOT DISTINCT FROM $8",
    ).bind(log.id).bind(scheduled).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id)
        .bind(&log.model_mid).bind(log.channel_id).bind(log.channel_config_id).bind(stage).fetch_optional(&state.db.pool).await?;
    let Some((attempt, task, plan, result, claimed, conflict)) = row else { return Ok(None); };
    if conflict {
        return Err(sqlx::Error::Protocol("merchant saved success conflicts with archive, cancellation or media work".into()));
    }
    let invalid = || sqlx::Error::Protocol("saved merchant success identity or status invalid".into());
    let output = decrypt_bound_result(&state.config.encryption_key, attempt, &result, Some(&frozen_log_digest(log)?))?;
    if output.task_status != "succeeded" || output.url.is_empty()
        || super::normalize_task_status(&crate::relay::response_formatter::extract_raw_status(&output.resp_json)) != "succeeded"
    { return Err(invalid()); }
    if log.cost <= 0.0 && !matches!(recovery, PollRecovery::Disabled) && video_usage_refresh_needed(log, &output) {
        return Ok(None);
    }
    let route = open_registered_plan(state, log, attempt, &plan)?.into_route()?;
    if route.stage != stage || route.upstream_task_id != task
        || (stage != 2 && route.channel.id != log.channel_id)
        || expected_task.as_deref().is_some_and(|expected| expected != task.as_str()
            || crate::relay::response_formatter::find_id(&output.resp_json) != expected
            || crate::relay::cascade::merchant_s2_video_url(&output.resp_json).is_none())
    { return Err(invalid()); }
    let source = if stage == 2 {
        let Some(source) = load_s2_source_plan(state, log).await? else { return Ok(None); };
        Some(source)
    } else { None };
    if claimed && scheduled.is_some() && reserve_poll_recovery(state, log.id, attempt, false).await?.is_none() {
        return Err(sqlx::Error::Protocol("merchant success recovery is not due".into()));
    }
    Ok(Some(SavedPollSuccess { route, source, attempt, output }))
}

/// S2 may run on a different supplier channel. Use the S1 handoff's plan
/// for the original billing, client adapter and storage context. That plan
/// has the original S1 digest, while the settlement revalidates the handoff.
async fn load_s2_source_plan(state: &AppState, log: &TaskRelayLogRow) -> Result<Option<AcceptedPollRoute>, sqlx::Error> {
    let row: Option<(uuid::Uuid, String, String)> = sqlx::query_as(
        "SELECT a.attempt_id,a.upstream_task_id,a.encrypted_plan FROM mc_cascade_s1_cost_receipts s
         JOIN mc_task_poll_attempts a ON a.log_id=s.log_id AND a.attempt_id=s.attempt_id
         JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id
         WHERE s.log_id=$1 AND a.user_id=$2 AND a.merchant_id=$3 AND a.gateway_task_id=$4
           AND a.model_mid=$5 AND a.channel_id=$6 AND a.channel_config_id IS NOT DISTINCT FROM $7
           AND a.stage=1 AND r.status='succeeded' AND a.encrypted_plan IS NOT NULL",
    ).bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id)
        .bind(&log.model_mid).bind(log.channel_id).bind(log.channel_config_id).fetch_optional(&state.db.pool).await?;
    let Some((attempt, task, encrypted)) = row else { return Ok(None); };
    let route = decode_registered_plan(state, attempt, &encrypted)?.into_route()?;
    if route.stage != 1 || route.upstream_task_id != task || route.channel.id != log.channel_id {
        return Err(sqlx::Error::Protocol("merchant S2 source plan identity changed".into()));
    }
    Ok(Some(route))
}

/// Claim a retry interval before using durable poll evidence. Read-only
/// recovery and saved-result replay verify which kind of evidence is present.
async fn reserve_poll_recovery(
    state: &AppState, log_id: i64, attempt: uuid::Uuid, unresolved: bool,
) -> Result<Option<(String, Option<String>)>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE mc_task_poll_claims c SET usage_refresh_after=clock_timestamp()+INTERVAL '15 minutes' \
         FROM mc_task_poll_attempts a LEFT JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id \
         JOIN logs l ON l.id=a.log_id AND l.user_id=a.user_id AND l.merchant_id=a.merchant_id AND l.task_id=a.gateway_task_id \
         JOIN users u ON u.id=l.user_id AND u.merchant_id=l.merchant_id \
         WHERE c.log_id=$1 AND c.attempt_id=$2 AND a.log_id=c.log_id AND a.attempt_id=c.attempt_id \
           AND a.stage IN (0,1,2) AND (($3 AND r.attempt_id IS NULL AND a.encrypted_plan IS NOT NULL) \
                                   OR (NOT $3 AND (r.status IN ('succeeded','failed') \
                                       OR (a.encrypted_plan IS NOT NULL AND r.status IN ('pending','in_progress'))))) \
           AND l.merchant_id>0 AND l.status_code=200 AND l.is_completed=0 AND l.billing_detail ILIKE '%冻结%' \
           AND (c.usage_refresh_after IS NULL OR c.usage_refresh_after <= statement_timestamp()) \
           AND NOT EXISTS (SELECT 1 FROM logs_archive ar WHERE ar.id=l.id) \
           AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id=$1) \
           AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id=$1) \
         RETURNING a.upstream_task_id, a.encrypted_plan",
    ).bind(log_id).bind(attempt).bind(unresolved).fetch_optional(&state.db.pool).await
}

/// Shared dispatch seam for foreground/background polls. This remains separate
/// from run_upstream_poll so a RegisteredPoll cannot recursively register itself.
pub(super) async fn run_registered_poll(
    state: &std::sync::Arc<AppState>, log: &TaskRelayLogRow,
    channel: &crate::models::Channel, resolved: &crate::relay::forward::ResolvedForward,
    model: &str, source: &str, refresh: PollRecovery,
) -> Result<(uuid::Uuid, super::UpstreamPollOk, Option<super::UpstreamPollOk>), super::UpstreamPollFail> {
    let pending = |message| super::UpstreamPollFail::SettlementPending { message };
    // Serialize the initial query and result reconciliation across instances.
    // Only the registered read-only poll may be repeated; never submit/cancel.
    let mut dispatch_lock = state.db.pool.begin().await.map_err(|_| pending("轮询恢复锁不可用".into()))?;
    if source != "cancel_check" {
        let available: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended('merchant_cancel_lane:' || $1::bigint::text, 0))")
            .bind(log.id).fetch_one(&mut *dispatch_lock).await.map_err(|_| pending("取消串行锁不可用".into()))?;
        if !available { return Err(pending("取消查询或提交正在执行，请稍后重试".into())); }
    }
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended('merchant_poll:' || $1::bigint::text, 0))")
        .bind(log.id).fetch_one(&mut *dispatch_lock).await.map_err(|_| pending("轮询恢复锁不可用".into()))?;
    if !acquired { return Err(pending("同一任务查询正在执行，请稍后重试".into())); }
    let scheduled = match refresh { PollRecovery::Scheduled { attempt, .. } => Some(attempt), _ => None };
    let unresolved: Option<(uuid::Uuid, Option<String>)> = sqlx::query_as("SELECT a.attempt_id, a.encrypted_plan FROM mc_task_poll_claims c JOIN mc_task_poll_attempts a ON a.attempt_id = c.attempt_id AND a.log_id = c.log_id LEFT JOIN mc_task_poll_results r ON r.attempt_id = a.attempt_id WHERE c.log_id = $1 AND r.attempt_id IS NULL")
        .bind(log.id).fetch_optional(&state.db.pool).await.map_err(|_| pending("轮询恢复凭证读取失败".into()))?;
    if let Some((attempt, encrypted)) = unresolved {
        let encrypted = if let Some(expected) = scheduled {
            if expected != attempt { return Err(pending("待恢复的轮询领取已变化".into())); }
            reserve_poll_recovery(state, log.id, attempt, true).await
                .map_err(|_| pending("原轮询计划或恢复调度不可用，请核对".into()))?
                .and_then(|(_, plan)| plan)
                .ok_or_else(|| pending("任务未到补查时间或领取已变化".into()))?
        } else {
            encrypted.ok_or_else(|| pending("旧轮询领取缺少原查询计划，保留待核对".into()))?
        };
        return replay_plan(state, log, attempt, &encrypted, None).await.map(|output| (attempt, output, None));
    }
    if let Some((attempt, saved)) = recover_result(state, log).await.map_err(|_| pending("商户轮询领取待核对".into()))? {
        if scheduled.is_some_and(|expected| expected != attempt) {
            return Err(pending("待恢复的终态领取已变化".into()));
        }
        let needs_usage = log.cost <= 0.0 && !matches!(refresh, PollRecovery::Disabled) && video_usage_refresh_needed(log, &saved);
        let needs_s2_output = matches!(refresh, PollRecovery::Scheduled { stage: 2, .. } | PollRecovery::Manual)
            && s2_output_refresh_needed(log, &saved);
        let mut refreshed = None;
        if needs_usage || needs_s2_output || scheduled.is_some() {
            // Commit the cooldown before I/O so a restarted or concurrent
            // poller honors it even when upstream still lacks usage.
            let original = reserve_poll_recovery(state, log.id, attempt, false).await
                .map_err(|_| pending("原轮询计划或恢复调度不可用，请核对".into()))?;
            match original {
                Some((task, Some(encrypted))) if needs_usage || needs_s2_output => {
                    let stage = if needs_s2_output { 2 } else { 0 };
                    if needs_s2_output {
                        let identity = crate::relay::cascade::billing::CascadeCostIdentity {
                            log_id: log.id, merchant_id: log.merchant_id, user_id: &log.user_id, gateway_task_id: &log.task_id,
                        };
                        crate::relay::cascade::billing::validate_s2_progress(
                            state, &identity, &task, &log.plugin_tag, &log.post_response, &log.response_content, &log.billing_features,
                        ).await.map_err(|_| pending("原 S2 受理凭证待核对".into()))?;
                    }
                    refreshed = replay_plan(state, log, attempt, &encrypted, Some((&task, stage))).await.ok();
                }
                None if scheduled.is_some() => return Err(pending("任务未到补查时间或领取已变化".into())),
                _ => {}
            }
            if scheduled.is_some() && needs_usage && refreshed.is_none() {
                return Err(pending("同一任务尚无可计费用量，保留冻结待核对".into()));
            }
        }
        if needs_s2_output {
            let output = refreshed.ok_or_else(|| pending("原 S2 任务尚无可交付成片，保留冻结待核对".into()))?;
            let current = publish_refreshed_s2_output(state, log, attempt, &output).await
                .map_err(|_| pending("原 S2 补查结果未提交，保留冻结待核对".into()))?;
            return Ok((current, output, None));
        }
        return Ok((attempt, saved, refreshed));
    }
    // A committed S1 handoff may crash before S2 submission. Replay the same
    // immutable S1 result instead of creating a second upstream attempt.
    let prior: Option<(uuid::Uuid, String)> = sqlx::query_as("SELECT s.attempt_id, r.encrypted_response FROM mc_cascade_s1_cost_receipts s JOIN mc_task_poll_results r ON r.attempt_id = s.attempt_id JOIN mc_task_poll_attempts a ON a.attempt_id = s.attempt_id AND a.log_id=s.log_id WHERE s.log_id = $1 AND a.user_id = $2 AND a.merchant_id = $3 AND a.gateway_task_id = $4 AND a.stage = 1 AND r.status = 'succeeded'
        AND ($5::uuid IS NULL OR (s.attempt_id=$5 AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operations o WHERE o.log_id=s.log_id)
            AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_claims x WHERE x.log_id=s.log_id)
            AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts x WHERE x.log_id=s.log_id)))")
        .bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).bind(scheduled).fetch_optional(&state.db.pool).await
        .map_err(|_| pending("S1 交接凭证无法读取".into()))?;
    if let Some((attempt, stored)) = prior {
        let plan = crate::relay::cascade::cascade_prepare_poll(resolved.is_cascade, &log.post_response, channel, resolved, &log.plugin_tag, &log.task_id, model)
            .map_err(|_| pending("S1 交接阶段无法确认".into()))?;
        if plan.stage == 1 {
            let hash = frozen_log_digest(log).map_err(|_| pending("S1 交接快照无法确认".into()))?;
            let result = decrypt_bound_result(&state.config.encryption_key, attempt, &stored, Some(&hash))
                .map_err(|_| pending("S1 交接快照已变化，请核对".into()))?;
            return Ok((attempt, result, None));
        }
    }
    if scheduled.is_some() { return Err(pending("待恢复的终态领取或 S1 交接凭证已变化".into())); }
    // Validate the key before dispatch; otherwise accepted work could never be
    // durably replayed. The claim survives every ambiguous send or commit.
    result_cipher(&state.config.encryption_key).map_err(|_| pending("商户轮询结果加密配置不可用".into()))?;
    let attempt = uuid::Uuid::new_v4();
    let registered = register_poll_attempt(state, log, attempt, channel, resolved, model, source).await
        .map_err(|_| pending("商户任务已被领取或凭证变化，请稍后核对".into()))?;
    let (attempt, result) = registered.run(state).await;
    result.map(|result| (attempt, result, None))
}

pub(super) enum PollEvidence {
    Settlement(SettlementEvidence),
    Progress(NonterminalPollProof),
}

pub(super) async fn dispatch_poll(
    state: &std::sync::Arc<AppState>, log: &TaskRelayLogRow,
    channel: &crate::models::Channel, resolved: &crate::relay::forward::ResolvedForward,
    plan: &crate::relay::cascade::CascadePollPlan<'_>, source: &str, refresh: PollRecovery,
) -> Result<(super::UpstreamPollOk, Option<PollEvidence>), super::UpstreamPollFail> {
    if let PollRecovery::Scheduled { stage, .. } = refresh {
        if log.merchant_id <= 0 || !matches!(stage, 0 | 1 | 2) || i64::from(plan.stage) != stage
            || plan.poll.task_id.is_empty()
        {
            return Err(super::UpstreamPollFail::SettlementPending { message: "待恢复的商户任务查询阶段已变化".into() });
        }
    }
    if plan.stage == 2 && plan.poll.task_id.is_empty() {
        // Submission scheduling is outside the registered read-only protocol.
        // begin_media_operation requires confirmed non-acceptance + backoff
        // evidence before a merchant retry can dispatch any paid work.
        if log.merchant_id > 0 {
            crate::relay::cascade::cascade_maybe_resubmit_s2(state, log, channel, resolved, &plan.post_resp_json, false);
            return Ok((super::UpstreamPollOk { url: String::new(), body: String::new(), resp_json: serde_json::Value::Null, task_status: "running".into() }, None));
        }
        return super::run_upstream_poll(state, log, channel, resolved, plan).await.map(|output| (output, None));
    }
    if log.merchant_id == 0 {
        return super::run_upstream_poll(state, log, channel, resolved, plan).await.map(|output| (output, None));
    }
    let refresh = if matches!(refresh, PollRecovery::Manual) && plan.stage != 2 && (plan.stage != 0 || resolved.is_cascade) {
        PollRecovery::Disabled
    } else {
        refresh
    };
    let (attempt, output, refreshed) = run_registered_poll(
        state, log, channel, resolved, plan.poll.model.as_ref(), source, refresh,
    ).await?;
    if plan.stage == 2 && output.task_status == "succeeded"
        && crate::relay::cascade::merchant_s2_video_url(&output.resp_json).is_none()
    {
        super::mark_cascade_pricing_review(state, log).await;
        return Err(super::UpstreamPollFail::SettlementPending { message: "商户 S2 已完成但缺少有效成片地址，保留待核对".into() });
    }
    if let Some(refreshed) = refreshed {
        let mut proof = SettlementEvidence::from_result(uuid::Uuid::new_v4(), &refreshed);
        proof.refresh = Some((attempt, refreshed.url.clone()));
        return Ok((refreshed, Some(PollEvidence::Settlement(proof))));
    }
    if !matches!(output.task_status.as_str(), "succeeded" | "failed") {
        let encrypted: Option<String> = sqlx::query_scalar("SELECT encrypted_plan FROM mc_task_poll_attempts WHERE attempt_id = $1 AND log_id = $2")
            .bind(attempt).bind(log.id).fetch_one(&state.db.pool).await
            .map_err(|_| super::UpstreamPollFail::SettlementPending { message: "轮询进度计划不可读取".into() })?;
        let original = encrypted.as_deref().map(|ciphertext| {
            decrypt_envelope(&state.config.encryption_key, attempt, ciphertext, None, "plan")
                .and_then(|envelope| {
                    if envelope.url != "registered_poll_plan_v1" || envelope.task_status != "plan" { return Err(sqlx::Error::Protocol("poll progress envelope invalid".into())); }
                    serde_json::from_str::<StoredPollPlan>(&envelope.body).map_err(|_| sqlx::Error::Protocol("poll progress plan invalid".into()))
                })
        }).transpose().map_err(|_| super::UpstreamPollFail::SettlementPending { message: "轮询进度原计划不可验证".into() })?;
        let task = original.as_ref().map_or(plan.poll.task_id.as_ref(), |stored| stored.task_id.as_str());
        let target = original.as_ref().map_or(plan.poll.resolved.target_type.as_str(), |stored| stored.target_type.as_str());
        let proof = NonterminalPollProof::from_result(attempt, i64::from(plan.stage), task, target, &output)
            .map_err(|_| super::UpstreamPollFail::SettlementPending { message: "商户轮询状态缺少明确非终态凭证，保留领取等待核对".into() })?;
        // Formatting happens in the caller. Keep this claim until the formatted
        // response can be published in the same transaction as its consumption.
        return Ok((output, Some(PollEvidence::Progress(proof))));
    }
    let proof = SettlementEvidence::from_result(attempt, &output);
    Ok((output, Some(PollEvidence::Settlement(proof))))
}

/// Consume only a recorded result while the caller holds the log lock. A later
/// wallet or quota error rolls this deletion back with the surrounding transaction.
pub(super) async fn consume_result(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, attempt: uuid::Uuid,
    owner: &str, merchant: i64, status: &str, body: &str,
) -> Result<(), sqlx::Error> {
    let digest = hex::encode(Sha256::digest(body.as_bytes()));
    let claimed: Option<i64> = sqlx::query_scalar("DELETE FROM mc_task_poll_claims c USING mc_task_poll_attempts a, mc_task_poll_results r \
        WHERE c.log_id = $1 AND c.attempt_id = $2 AND a.attempt_id = c.attempt_id AND a.log_id = c.log_id \
        AND a.user_id = $3 AND a.merchant_id = $4 AND r.attempt_id = a.attempt_id AND r.status = $5 AND r.response_sha256 = $6 RETURNING c.log_id")
        .bind(log_id).bind(attempt).bind(owner).bind(merchant).bind(status).bind(digest).fetch_optional(&mut **tx).await?;
    if claimed.is_none() { return Err(sqlx::Error::Protocol("merchant poll result consumption mismatch".into())); }
    Ok(())
}

pub(super) struct NonterminalPollProof {
    attempt: uuid::Uuid,
    stage: i64,
    upstream_task: String,
    status: &'static str,
    response_sha256: String,
    response_bytes: i64,
}

impl NonterminalPollProof {
    pub(super) fn from_result(
        attempt: uuid::Uuid, stage: i64, upstream_task: &str, target: &str, output: &super::UpstreamPollOk,
    ) -> Result<Self, sqlx::Error> {
        let status = super::explicit_poll_progress(target, upstream_task, &output.body)
            .ok_or_else(|| sqlx::Error::Protocol("merchant poll nonterminal proof invalid".into()))?;
        if output.task_status != status { return Err(sqlx::Error::Protocol("merchant poll status mismatch".into())); }
        Ok(Self {
            attempt, stage, upstream_task: upstream_task.to_owned(), status,
            response_sha256: hex::encode(Sha256::digest(output.body.as_bytes())),
            response_bytes: i64::try_from(output.body.len()).map_err(|_| sqlx::Error::Protocol("poll body too large".into()))?,
        })
    }
}

/// Publish the formatted response with its exact raw result claim. Cancellation
/// passes no response and consumes only the evidence.
pub(super) async fn complete_nonterminal(
    state: &AppState, log: &TaskRelayLogRow, proof: NonterminalPollProof, response: Option<&str>,
) -> Result<(), sqlx::Error> {
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await?;
    let current = sqlx::query_as::<_, TaskRelayLogRow>(&super::format_task_relay_sql(state,
        "id = ? AND merchant_id > 0 AND status_code = 200 AND is_completed = 0 FOR UPDATE"))
        .bind(log.id).fetch_optional(&mut *tx).await?
        .ok_or_else(|| sqlx::Error::Protocol("merchant poll progress source is no longer open".into()))?;
    if frozen_log_digest(&current)? != frozen_log_digest(log)? {
        return Err(sqlx::Error::Protocol("merchant poll progress snapshot changed".into()));
    }
    let consumed = sqlx::query(
        "WITH consumed AS (
            DELETE FROM mc_task_poll_claims c USING mc_task_poll_attempts a, mc_task_poll_results r
            WHERE c.log_id=$1 AND c.attempt_id=$2 AND a.log_id=c.log_id AND a.attempt_id=c.attempt_id
              AND a.user_id=$3 AND a.merchant_id=$4 AND a.gateway_task_id=$5 AND a.upstream_task_id=$6 AND a.stage=$7
              AND r.attempt_id=a.attempt_id AND r.status=$8 AND r.response_sha256=$9 AND r.response_bytes=$10
            RETURNING c.attempt_id
        )
        INSERT INTO mc_task_poll_nonterminal_results (attempt_id,status,response_sha256,response_bytes)
        SELECT attempt_id,$8,$9,$10 FROM consumed",
    ).bind(log.id).bind(proof.attempt).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id)
        .bind(&proof.upstream_task).bind(proof.stage).bind(proof.status).bind(&proof.response_sha256)
        .bind(proof.response_bytes).execute(&mut *tx).await?;
    if consumed.rows_affected() != 1 {
        return Err(sqlx::Error::Protocol("merchant poll progress claim or result changed".into()));
    }
    let (s1_observed, s2_postprocessing) = super::types::cascade_poll_response_guards(Some(&current.plugin_tag));
    if let Some(response) = response.filter(|_| !s1_observed && !s2_postprocessing) {
        let updated = sqlx::query("UPDATE logs SET response_content = $2 WHERE id = $1")
            .bind(log.id).bind(response).execute(&mut *tx).await?;
        if updated.rows_affected() != 1 {
            return Err(sqlx::Error::Protocol("merchant poll progress response was not published".into()));
        }
    }
    tx.commit().await
}

/// Reconcile an uncertain DELETE using a newly authenticated, explicit terminal
/// GET. Atomically replace the cancel hold with a durable poll result; the
/// ordinary settlement transaction still owns all wallet/quota mutations.
pub(super) async fn reconcile_cancel_terminal(
    state: &AppState, log: &TaskRelayLogRow, claim: uuid::Uuid,
    upstream_task: &str, url: &str, body: String,
) -> crate::error::AppResult<()> {
    super::validate_poll_response_identity("volcengine", upstream_task, &body)
        .map_err(|_| crate::error::AppError::Conflict("取消核对任务身份不匹配".into()))?;
    let response: serde_json::Value = serde_json::from_str(&body)
        .map_err(|_| crate::error::AppError::Conflict("取消核对原文无效".into()))?;
    let raw = crate::relay::response_formatter::extract_raw_status(&response);
    let status = super::normalize_task_status(&raw);
    if status != "succeeded" && !(status == "failed" && uses_frozen_token_rule(log) && explicit_terminal_failure(&response)) {
        return Err(crate::error::AppError::Conflict("取消核对尚无可结案终态凭证".into()));
    }
    let attempt = uuid::Uuid::new_v4();
    let output = super::UpstreamPollOk { url: url.into(), body, resp_json: response, task_status: status.into() };
    let encrypted = encrypt_bound_result(&state.config.encryption_key, attempt, &output, Some(frozen_log_digest(log)?))?;
    let mut tx = state.db.pool.begin().await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await?;
    let current = sqlx::query_as::<_, TaskRelayLogRow>(&super::format_task_relay_sql(state, "id = ? FOR UPDATE"))
        .bind(log.id).fetch_one(&mut *tx).await?;
    if current.status_code != 200 || current.is_completed != 0 || frozen_log_digest(&current)? != frozen_log_digest(log)? {
        return Err(crate::error::AppError::Conflict("取消核对冻结身份已变化".into()));
    }
    let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR SHARE")
        .bind(&log.user_id).fetch_optional(&mut *tx).await?;
    let valid: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id=$1 AND claim_token=$2) AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id=$1) AND NOT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id=$1) AND NOT EXISTS (SELECT 1 FROM logs_archive WHERE id=$1)")
        .bind(log.id).bind(claim).fetch_one(&mut *tx).await?;
    if !valid || log.merchant_id <= 0 || owner != Some(log.merchant_id) {
        return Err(crate::error::AppError::Conflict("取消核对领取或归属已变化".into()));
    }
    let saved_success: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_attempts a JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id WHERE a.log_id=$1 AND a.user_id=$2 AND a.merchant_id=$3 AND a.gateway_task_id=$4 AND r.status='succeeded')")
        .bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).fetch_one(&mut *tx).await?;
    if saved_success && output.task_status == "failed" {
        return Err(crate::error::AppError::Conflict("任务已有持久成功结果，禁止失败核对覆盖或退款".into()));
    }
    sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id,log_id,merchant_id,user_id,gateway_task_id,upstream_task_id,model_mid,channel_id,channel_config_id,stage,source,snapshot_sha256) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,0,'cancel_check',$10)")
        .bind(attempt).bind(log.id).bind(log.merchant_id).bind(&log.user_id).bind(&log.task_id).bind(upstream_task).bind(&log.model_mid).bind(log.channel_id).bind(log.channel_config_id).bind(frozen_log_digest(log)?).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO mc_task_poll_results (attempt_id,status,response_sha256,response_bytes,encrypted_response) VALUES ($1,$2,$3,$4,$5)")
        .bind(attempt).bind(&output.task_status).bind(hex::encode(Sha256::digest(output.body.as_bytes()))).bind(output.body.len() as i64).bind(encrypted).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO mc_task_poll_claims (log_id,attempt_id) VALUES ($1,$2)")
        .bind(log.id).bind(attempt).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO mc_volc_cancel_attempt_results (log_id,claim_token,outcome,evidence) VALUES ($1,$2,'unknown',$3) ON CONFLICT (claim_token) DO NOTHING")
        .bind(log.id).bind(claim).bind(format!("terminal_get_poll_attempt:{attempt}")).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM mc_volc_cancel_claims WHERE log_id=$1 AND claim_token=$2")
        .bind(log.id).bind(claim).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

fn attempt_snapshot_digest(
    log: &TaskRelayLogRow, channel: &crate::models::Channel,
    resolved: &crate::relay::forward::ResolvedForward,
    plan: &crate::relay::cascade::CascadePollPlan<'_>, source: &str,
) -> Result<String, sqlx::Error> {
    let snapshot = serde_json::to_vec(&(
        (log.id, log.merchant_id, &log.user_id, &log.task_id, &log.model, &log.model_mid,
         log.channel_id, log.channel_config_id, log.token_id, log.cost, log.pre_deduct_gift),
        (&log.billing_features, &log.plugin_tag, &log.post_response, &log.response_content,
         &log.request_content, &log.upstream_req_content, &log.category, &log.forward_eid,
         &log.endpoint, &log.billing_detail, (plan.poll.task_id.as_ref(), i64::from(plan.stage), source)),
        (plan.poll.channel.id, &plan.poll.channel.base_url, &plan.poll.resolved.target_type,
         &plan.poll.resolved.poll_path, plan.poll.model.as_ref()),
        (channel.id, &channel.base_url, &resolved.target_type, &resolved.poll_path, &resolved.auth_type),
    )).map_err(|e| sqlx::Error::Protocol(format!("merchant poll snapshot: {e}")))?;
    Ok(hex::encode(Sha256::digest(&snapshot)))
}

/// Register a single async poll before dispatch. An error, including an uncertain
/// commit, is not permission to send or to create another attempt. A surviving
/// claim after a crash does not prove the request was never sent.
pub(super) async fn register_poll_attempt<'a>(
    state: &AppState,
    log: &'a TaskRelayLogRow,
    attempt_id: uuid::Uuid,
    channel: &'a crate::models::Channel,
    resolved: &'a crate::relay::forward::ResolvedForward,
    poll_model: &'a str,
    source: &str,
) -> Result<RegisteredPoll<'a>, sqlx::Error> {
    let mut plan = crate::relay::cascade::cascade_prepare_poll(resolved.is_cascade, &log.post_response, channel, resolved, &log.plugin_tag, &log.task_id, poll_model)
        .map_err(|_| sqlx::Error::Protocol("merchant poll plan invalid".into()))?;
    if source == "cancel_check" {
        let task = resolved.poll_path.as_deref().and_then(|path| path.rsplit('/').next())
            .filter(|task| !task.is_empty()).ok_or_else(|| sqlx::Error::Protocol("cancel poll task missing".into()))?;
        plan.poll.task_id = std::borrow::Cow::Owned(task.to_string());
    }
    let upstream_task_id = plan.poll.task_id.as_ref();
    let stage = i64::from(plan.stage);
    if log.merchant_id <= 0 || log.id <= 0 || log.channel_id <= 0 || channel.id != log.channel_id || log.user_id.is_empty()
        || log.task_id.is_empty() || upstream_task_id.is_empty() || log.model_mid.is_empty()
        || log.team_id != 0 || log.status_code != 200 || log.is_completed != 0
        || !log.cost.is_finite() || !log.pre_deduct_gift.is_finite()
        || !log.billing_detail.as_deref().is_some_and(|detail| detail.contains("冻结"))
    {
        return Err(sqlx::Error::Protocol("merchant poll identity or freeze invalid".into()));
    }
    crate::relay::proxy::validate_merchant_prepayment(log.cost, log.pre_deduct_gift)?;
    let features: serde_json::Value = serde_json::from_str(&log.billing_features)
        .map_err(|e| sqlx::Error::Protocol(format!("merchant poll billing snapshot: {e}")))?;
    if crate::relay::proxy::frozen_merchant_snapshot(&features, log.merchant_id)?.is_none() {
        return Err(sqlx::Error::Protocol("merchant poll billing snapshot missing".into()));
    }
    crate::relay::proxy::frozen_merchant_rule(&features, &log.model_mid)?;
    let digest = attempt_snapshot_digest(log, channel, resolved, &plan, source)?;
    let encrypted_plan = encrypt_plan(state, attempt_id, log, &plan)?;
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await?;
    let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 AND task_id = $4 AND COALESCE(model, '') = $5 AND COALESCE(model_mid, '') = $6 AND channel_id = $7 AND channel_config_id IS NOT DISTINCT FROM $8 AND token_id IS NOT DISTINCT FROM $9 AND cost = $10 AND pre_deduct_gift = $11 AND COALESCE(billing_features, '') = $12 AND COALESCE(plugin_tag, '') = $13 AND COALESCE(post_response, '') = $14 AND COALESCE(response_content, '') = $15 AND COALESCE(request_content, '') = $16 AND COALESCE(upstream_req_content, '') = $17 AND COALESCE(action_type, '') = $18 AND COALESCE(forward_eid, '') = $19 AND COALESCE(endpoint, '') = $20 AND billing_detail IS NOT DISTINCT FROM $21 AND status_code = 200 AND is_completed = 0 AND COALESCE(team_id, 0) = 0 AND billing_detail ILIKE '%冻结%' FOR UPDATE")
        .bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).bind(&log.model).bind(&log.model_mid)
        .bind(log.channel_id).bind(log.channel_config_id).bind(log.token_id).bind(log.cost).bind(log.pre_deduct_gift)
        .bind(&log.billing_features).bind(&log.plugin_tag).bind(&log.post_response).bind(&log.response_content)
        .bind(&log.request_content).bind(&log.upstream_req_content).bind(&log.category).bind(&log.forward_eid).bind(&log.endpoint).bind(&log.billing_detail)
        .fetch_optional(&mut *tx).await?;
    if locked.is_none() { return Err(sqlx::Error::Protocol("merchant poll source changed".into())); }
    let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR SHARE")
        .bind(&log.user_id).fetch_optional(&mut *tx).await?;
    if owner != Some(log.merchant_id) { return Err(sqlx::Error::Protocol("merchant poll owner changed".into())); }
    let conflict: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logs_archive WHERE id = $1) OR EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1) OR EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id = $1) OR EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id = $1)")
        .bind(log.id).fetch_one(&mut *tx).await?;
    if conflict { return Err(sqlx::Error::Protocol("merchant poll requires reconciliation".into())); }
    if stage == 2 {
        let submitting: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM mc_cascade_media_operations o WHERE o.log_id=$1 AND o.phase='submit'
             AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_applications a WHERE a.operation_id=o.operation_id))",
        ).bind(log.id).fetch_one(&mut *tx).await?;
        if submitting { return Err(sqlx::Error::Protocol("merchant S2 submit has not been applied".into())); }
    }
    sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id, log_id, merchant_id, user_id, gateway_task_id, upstream_task_id, model_mid, channel_id, channel_config_id, stage, source, snapshot_sha256, encrypted_plan) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)")
        .bind(attempt_id).bind(log.id).bind(log.merchant_id).bind(&log.user_id).bind(&log.task_id).bind(upstream_task_id)
        .bind(&log.model_mid).bind(log.channel_id).bind(log.channel_config_id).bind(stage).bind(source).bind(&digest).bind(encrypted_plan)
        .execute(&mut *tx).await?;
    sqlx::query("INSERT INTO mc_task_poll_claims (log_id, attempt_id) VALUES ($1, $2)")
        .bind(log.id).bind(attempt_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(RegisteredPoll { attempt_id, log, channel, resolved, plan })
}

