/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://tkeapi.com)
 */

use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::AeadInPlace};
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;

const DOMAIN: &str = "tokensbyte-merchant-billing-receipt-v1";
const MAX_PAYLOAD_BYTES: usize = 128 * 1024 * 1024;
const NONCE_BYTES: usize = 12;
const TAG_BYTES: usize = 16;

#[derive(serde::Serialize, sqlx::FromRow)]
struct Source {
    merchant_id: i64,
    user_id: String,
    token_id: Option<i64>,
    team_id: Option<i64>,
    channel_id: Option<i64>,
    channel_config_id: Option<i64>,
    cost: f64,
    pre_deduct_gift: f64,
    billing_features: Option<String>,
    model: String,
    model_mid: String,
    task_id: Option<String>,
    plugin_tag: Option<String>,
    billing_detail: Option<String>,
}

#[derive(serde::Serialize, sqlx::FromRow)]
struct ReceiptIdentity {
    log_id: i64,
    receipt_id: Uuid,
    merchant_id: i64,
    source_sha256: String,
}

fn invalid(reason: &str) -> sqlx::Error {
    sqlx::Error::Protocol(format!("merchant billing receipt: {reason}"))
}

/// Every publisher and applier locks the hot source before reading its evidence.
/// Read the attempt and exclusions in a second READ COMMITTED statement so a
/// writer that won the source lock is visible even if this transaction waited.
async fn locked_source(
    tx: &mut Transaction<'_, Postgres>, log_id: i64,
) -> Result<(Source, String), sqlx::Error> {
    let source: Source = sqlx::query_as(
        "SELECT merchant_id, user_id, token_id, team_id, channel_id, channel_config_id, \
                cost, pre_deduct_gift, billing_features, model, COALESCE(model_mid, '') AS model_mid, task_id, plugin_tag, billing_detail \
         FROM logs WHERE id = $1 AND merchant_id > 0 AND status_code = 0 AND is_completed = 0 FOR UPDATE",
    ).bind(log_id).fetch_optional(&mut **tx).await?
        .ok_or_else(|| invalid("open merchant source missing"))?;
    super::prepay::validate_merchant_prepayment(source.cost, source.pre_deduct_gift)?;
    let held = super::log::durable_channel_micros(source.cost)?;
    let attempt_no: i64 = sqlx::query_scalar(
        "SELECT a.attempt_no \
         FROM (SELECT attempt_no, protocol_version, state, merchant_id, user_id, \
                      expected_channel_id, expected_config_id, expected_amount \
               FROM channel_quota_reservation_attempts WHERE log_id = $1 \
               ORDER BY attempt_no DESC LIMIT 1) a \
         WHERE a.protocol_version = 1 AND a.state IN (0, 1) \
           AND a.merchant_id = $2 AND a.user_id = $3 \
           AND a.expected_channel_id = $4 AND a.expected_config_id = $5 \
           AND a.expected_amount * 1000000 = $6::bigint \
           AND NOT EXISTS (SELECT 1 FROM logs_archive WHERE id = $1) \
           AND NOT EXISTS (SELECT 1 FROM mc_ark_submission_intents WHERE source_log_id = $1) \
           AND NOT EXISTS (SELECT 1 FROM mc_manual_refunds WHERE log_id = $1)",
    ).bind(log_id).bind(source.merchant_id).bind(&source.user_id)
        .bind(source.channel_id).bind(source.channel_config_id.unwrap_or(0)).bind(held)
        .fetch_optional(&mut **tx).await?
        .ok_or_else(|| invalid("original active attempt missing or source excluded"))?;

    // Only frozen source fields enter the digest. Review (state 1) may replace
    // Held (state 0), and diagnostic error fields may change while waiting.
    let frozen = serde_json::to_vec(&(DOMAIN, log_id, &source, attempt_no, held))
        .map_err(|_| invalid("source encoding failed"))?;
    Ok((source, hex::encode(Sha256::digest(frozen))))
}

fn cipher(key: &str) -> Result<Aes256Gcm, sqlx::Error> {
    if key.is_empty() { return Err(invalid("encryption key missing")); }
    let mut derived = Sha256::new();
    derived.update(DOMAIN.as_bytes());
    derived.update(b":");
    derived.update(key.as_bytes());
    Aes256Gcm::new_from_slice(&derived.finalize()).map_err(|_| invalid("encryption key invalid"))
}

impl ReceiptIdentity {
    fn aad(&self) -> Result<Vec<u8>, sqlx::Error> {
        serde_json::to_vec(&(DOMAIN, self)).map_err(|_| invalid("identity encoding failed"))
    }

    fn seal(&self, key: &str, payload: &str) -> Result<Vec<u8>, sqlx::Error> {
        let mut nonce = [0; NONCE_BYTES];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let mut encrypted = Vec::with_capacity(payload.len() + TAG_BYTES + NONCE_BYTES);
        encrypted.extend_from_slice(payload.as_bytes());
        cipher(key)?.encrypt_in_place(Nonce::from_slice(&nonce), &self.aad()?, &mut encrypted)
            .map_err(|_| invalid("encryption failed"))?;
        encrypted.extend_from_slice(&nonce);
        Ok(encrypted)
    }

    fn open(&self, key: &str, mut encrypted: Vec<u8>) -> Result<String, sqlx::Error> {
        if !(1 + TAG_BYTES + NONCE_BYTES..=MAX_PAYLOAD_BYTES + TAG_BYTES + NONCE_BYTES).contains(&encrypted.len()) {
            return Err(invalid("invalid ciphertext length"));
        }
        let nonce_offset = encrypted.len() - NONCE_BYTES;
        let nonce = Nonce::clone_from_slice(&encrypted[nonce_offset..]);
        encrypted.truncate(nonce_offset);
        cipher(key)?.decrypt_in_place(&nonce, &self.aad()?, &mut encrypted)
            .map_err(|_| invalid("authentication failed"))?;
        String::from_utf8(encrypted).map_err(|_| invalid("payload is not UTF-8"))
    }
}

pub(super) struct ReceiptChecks<'a> {
    pub(super) cascade_key: Option<&'a str>,
    pub(super) requested_image_refs: Option<i32>,
    pub(super) image_ref_count: Option<i32>,
}

pub(super) fn redact_cascade_key(tag: Option<&str>) -> Result<(Option<String>, Option<String>), sqlx::Error> {
    let Some(raw) = tag.filter(|tag| !tag.is_empty()) else { return Ok((tag.map(str::to_owned), None)); };
    let mut value: serde_json::Value = serde_json::from_str(raw).map_err(|_| invalid("acceptance tag invalid"))?;
    let Some(cascade) = value.get_mut("cascade").and_then(serde_json::Value::as_object_mut) else {
        return Ok((Some(raw.to_owned()), None));
    };
    let Some(key) = cascade.remove("api_key") else { return Ok((Some(raw.to_owned()), None)); };
    let secret = key.as_str().ok_or_else(|| invalid("cascade credential invalid"))?.to_owned();
    Ok((Some(value.to_string()), Some(secret)))
}

pub(super) fn restore_cascade_key(frozen_tag: Option<&str>, redacted_tag: Option<&str>) -> Result<String, sqlx::Error> {
    let frozen: serde_json::Value = serde_json::from_str(frozen_tag.unwrap_or(""))
        .map_err(|_| invalid("frozen cascade tag invalid"))?;
    let key = frozen.pointer("/cascade/api_key").filter(|value| value.is_string())
        .ok_or_else(|| invalid("frozen cascade credential missing"))?;
    let mut tag: serde_json::Value = serde_json::from_str(redacted_tag.unwrap_or(""))
        .map_err(|_| invalid("receipt cascade tag invalid"))?;
    let cascade = tag.get_mut("cascade").and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| invalid("receipt cascade tag missing"))?;
    if cascade.insert("api_key".into(), key.clone()).is_some() {
        return Err(invalid("receipt cascade credential unexpectedly present"));
    }
    Ok(tag.to_string())
}

/// The caller supplies the sanitized, versioned billing payload. This layer
/// treats it as opaque and never loads token or upstream credentials.
#[allow(clippy::too_many_arguments)]
pub(super) async fn publish(
    state: &AppState, log_id: i64, merchant: i64, user: &str, token: i64,
    channel: i64, config: i64, pre: f64, gift: f64, payload: &str, checks: ReceiptChecks<'_>,
) -> Result<Uuid, sqlx::Error> {
    if payload.len() > MAX_PAYLOAD_BYTES || payload.trim().is_empty() {
        return Err(invalid("invalid payload length"));
    }
    if log_id <= 0 || merchant <= 0 || user.is_empty() || token <= 0 || channel <= 0 || config < 0 {
        return Err(invalid("invalid source identity"));
    }
    super::prepay::validate_merchant_prepayment(pre, gift)?;

    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    crate::api::users::lock_user_lifecycle(&mut tx, user, true).await?;
    let (source, source_sha256) = locked_source(&mut tx, log_id).await?;
    if source.merchant_id != merchant || source.user_id != user || source.token_id != Some(token)
        || source.channel_id != Some(channel) || source.channel_config_id.unwrap_or(0) != config
        || source.cost != pre || source.pre_deduct_gift != gift {
        return Err(invalid("source identity or hold changed"));
    }

    if let Some(key) = checks.cascade_key {
        let frozen: serde_json::Value = serde_json::from_str(source.plugin_tag.as_deref().unwrap_or(""))
            .map_err(|_| invalid("frozen cascade tag invalid"))?;
        if frozen.pointer("/cascade/api_key").and_then(serde_json::Value::as_str) != Some(key) {
            return Err(invalid("cascade credential changed"));
        }
    }
    if checks.requested_image_refs.is_some_and(|requested| checks.image_ref_count.is_none_or(|actual| actual < requested)) {
        let features: serde_json::Value = serde_json::from_str(source.billing_features.as_deref().unwrap_or(""))
            .map_err(|_| invalid("frozen merchant pricing invalid"))?;
        super::billing::verify_merchant_image_refs(&features, &source.model_mid, checks.requested_image_refs, checks.image_ref_count)?;
    }
    let previous: Option<(Uuid, i64, String, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT receipt_id, merchant_id, source_sha256, encrypted_payload FROM mc_billing_receipts WHERE log_id = $1",
    ).bind(log_id).fetch_optional(&mut *tx).await?;
    let key = &state.config.encryption_key;
    let receipt_id = if let Some((receipt_id, stored_merchant, stored_sha256, encrypted)) = previous {
        let encrypted = encrypted.ok_or_else(|| invalid("receipt already applied"))?;
        let identity = ReceiptIdentity { log_id, receipt_id, merchant_id: merchant, source_sha256 };
        if stored_merchant != merchant || stored_sha256 != identity.source_sha256 || identity.open(key, encrypted)? != payload {
            return Err(invalid("conflicting receipt"));
        }
        receipt_id
    } else {
        let receipt_id = Uuid::new_v4();
        let identity = ReceiptIdentity { log_id, receipt_id, merchant_id: merchant, source_sha256 };
        let encrypted = identity.seal(key, payload)?;
        sqlx::query(
            "INSERT INTO mc_billing_receipts (log_id, receipt_id, merchant_id, source_sha256, encrypted_payload) \
             VALUES ($1, $2, $3, $4, $5)",
        ).bind(log_id).bind(receipt_id).bind(merchant).bind(&identity.source_sha256).bind(encrypted)
            .execute(&mut *tx).await?;
        receipt_id
    };
    tx.commit().await?;
    Ok(receipt_id)
}

/// Call under the original log lock in the READ COMMITTED billing transaction,
/// before its first mutation. A replay gets authenticated plaintext from claim.
pub(crate) async fn validate(
    tx: &mut Transaction<'_, Postgres>, log_id: i64, receipt: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let Some(receipt) = receipt else {
        if pending(tx, log_id).await? { return Err(invalid("pending receipt requires its ID")); }
        return Ok(());
    };
    let (source, digest) = locked_source(tx, log_id).await?;
    let matches: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM mc_billing_receipts WHERE log_id = $1 AND receipt_id = $2 \
         AND merchant_id = $3 AND source_sha256 = $4 AND state = 0)",
    ).bind(log_id).bind(receipt).bind(source.merchant_id).bind(digest).fetch_one(&mut **tx).await?;
    if !matches { return Err(invalid("receipt ID or frozen source mismatch")); }
    Ok(())
}

/// Call after accounting, under the same log lock and in the same transaction
/// as validate. Keep the ID as the commit witness and discard the payload.
pub(crate) async fn acknowledge(
    tx: &mut Transaction<'_, Postgres>, log_id: i64, receipt: Uuid, poll_route: Option<&str>,
) -> Result<(), sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE mc_billing_receipts SET state = 1, encrypted_payload = NULL, accepted_poll_route = $3 \
         WHERE log_id = $1 AND receipt_id = $2 AND state = 0",
    ).bind(log_id).bind(receipt).bind(poll_route).execute(&mut **tx).await?;
    if updated.rows_affected() != 1 { return Err(invalid("receipt no longer pending")); }
    Ok(())
}

/// Commit a bounded cooldown before decrypting. Both a crashed worker and a
/// corrupt payload leave the receipt pending without starving other due rows.
/// Claim never takes a log lock. The accounting transaction arbitrates apply.
pub(super) async fn claim(state: &AppState) -> Result<Option<ClaimedReceipt>, sqlx::Error> {
    let mut tx = state.db.pool.begin().await?;
    let row: Option<ClaimedReceipt> = sqlx::query_as(
        "WITH due AS ( \
             SELECT log_id FROM mc_billing_receipts WHERE state = 0 AND next_attempt_at <= statement_timestamp() \
             ORDER BY next_attempt_at, log_id LIMIT 1 FOR UPDATE SKIP LOCKED \
         ) UPDATE mc_billing_receipts r SET next_attempt_at = clock_timestamp() + INTERVAL '5 minutes' \
         FROM due WHERE r.log_id = due.log_id \
         RETURNING r.log_id, r.receipt_id, r.merchant_id, r.source_sha256, r.encrypted_payload",
    ).fetch_optional(&mut *tx).await?;
    tx.commit().await?;
    Ok(row)
}

#[derive(sqlx::FromRow)]
pub(super) struct ClaimedReceipt {
    #[sqlx(flatten)]
    identity: ReceiptIdentity,
    encrypted_payload: Vec<u8>,
}

impl ClaimedReceipt {
    pub(super) fn log_id(&self) -> i64 { self.identity.log_id }

    pub(super) fn open(self, key: &str) -> Result<(Uuid, String), sqlx::Error> {
        let payload = self.identity.open(key, self.encrypted_payload)?;
        Ok((self.identity.receipt_id, payload))
    }
}

pub(crate) async fn applied(state: &AppState, log_id: i64, receipt: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM mc_billing_receipts WHERE log_id = $1 AND receipt_id = $2 AND state = 1)",
    ).bind(log_id).bind(receipt).fetch_one(&state.db.pool).await
}

/// Call after locking the original log in the same READ COMMITTED transaction
/// that would release the hold, switch attempts, or otherwise close the log.
pub(crate) async fn pending(tx: &mut Transaction<'_, Postgres>, log_id: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_billing_receipts WHERE log_id = $1 AND state = 0)")
        .bind(log_id).fetch_one(&mut **tx).await
}
