//! Shared Ark task ownership. Callers commit claims with their acceptance/settlement writes.
//! A mapping is an explicit verified assertion; matching task IDs or absent logs prove nothing.
use sqlx::{Postgres, Transaction};
use crate::error::{AppError, AppResult};
use crate::models::Channel;
use super::forward::{self, ResolvedForward};

/// Verified credentials must match the in-memory request before the intent commits.
pub struct PreparedArkSubmission {
    pub intent_id: i64,
    pub provider_type: String,
    pub base_url: String,
    pub api_key: String,
}

pub async fn prepare_relay_submission(
    tx: &mut Transaction<'_, Postgres>, channel_config_id: i64, endpoint_id: &str,
    source_log_id: i64, request_key: &str,
) -> AppResult<PreparedArkSubmission> {
    use sha2::{Digest, Sha256};
    require_read_committed(tx).await?;
    if source_log_id <= 0 || request_key.is_empty() { return Err(AppError::BadRequest("Ark submission identity required".into())); }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ark_submission_log:' || $1::bigint::text, 0))")
        .bind(source_log_id).execute(&mut **tx).await?;
    let credentials: (String, String, String) = sqlx::query_as(
        "SELECT provider_type, base_url, api_key FROM channel_configs WHERE id = $1 FOR SHARE",
    ).bind(channel_config_id).fetch_one(&mut **tx).await?;
    let fingerprint = format!("{:x}", Sha256::digest(serde_json::to_vec(&credentials)?));
    let mapping: Option<(i64, i64)> = sqlx::query_as(
        "SELECT id, account_id FROM mc_ark_channel_mappings WHERE channel_config_id = $1 AND endpoint_id = $2 \
         AND credential_fingerprint = $3 AND revoked_at IS NULL FOR SHARE",
    ).bind(channel_config_id).bind(endpoint_id).bind(&fingerprint).fetch_optional(&mut **tx).await?;
    let Some((mapping_id, account_id)) = mapping else { return Err(AppError::Conflict("Ark trusted credential mapping missing".into())); };
    let log: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND channel_config_id = $2 AND is_completed = 0 FOR SHARE")
        .bind(source_log_id).bind(channel_config_id).fetch_optional(&mut **tx).await?;
    if log.is_none() { return Err(AppError::Conflict("Ark pending log/config mismatch".into())); }
    lock_scope(tx, account_id, endpoint_id).await?;
    let active: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_ark_submission_intents WHERE source_log_id = $1 AND state <> 'rejected')")
        .bind(source_log_id).fetch_one(&mut **tx).await?;
    if active { return Err(AppError::Conflict("Ark unresolved or accepted attempt prevents resend".into())); }
    // The scope lock serializes retries; rejected attempts remain immutable audit evidence.
    // Replays never return another send capability: upstream idempotency is not assumed.
    let intent_id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO mc_ark_submission_intents (request_key, source_log_id, mapping_id, account_id, endpoint_id, channel_config_id, credential_fingerprint) \
         VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING RETURNING id",
    ).bind(request_key).bind(source_log_id).bind(mapping_id).bind(account_id).bind(endpoint_id).bind(channel_config_id).bind(fingerprint)
        .fetch_optional(&mut **tx).await?;
    let Some(intent_id) = intent_id else { return Err(AppError::Conflict("Ark submission already prepared; reconcile instead of resending".into())); };
    Ok(PreparedArkSubmission { intent_id, provider_type: credentials.0, base_url: credentials.1, api_key: credentials.2 })
}

/// After receiving a real upstream ID, commit this with acceptance of the SAME pending log.
/// Mapping may since be revoked: historical identity comes only from the frozen intent.
pub async fn claim_relay(
    tx: &mut Transaction<'_, Postgres>, intent_id: i64, task_id: &str, source_log_id: i64,
) -> AppResult<()> {
    require_read_committed(tx).await?;
    let identity: (i64, String) = sqlx::query_as("SELECT account_id, endpoint_id FROM mc_ark_submission_intents WHERE id = $1")
        .bind(intent_id).fetch_one(&mut **tx).await?;
    lock_scope(tx, identity.0, &identity.1).await?;
    let (mapping, log, status, existing): (i64, i64, String, Option<String>) = sqlx::query_as(
        "SELECT mapping_id, source_log_id, state, task_id FROM mc_ark_submission_intents WHERE id = $1 FOR UPDATE",
    ).bind(intent_id).fetch_one(&mut **tx).await?;
    let observed: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_ark_acceptance_evidence WHERE intent_id = $1 AND task_id = $2)")
        .bind(intent_id).bind(task_id).fetch_one(&mut **tx).await?;
    if !observed || log != source_log_id || status == "rejected" || existing.as_deref().is_some_and(|id| id != task_id) {
        return Err(AppError::Conflict("Ark intent acceptance identity mismatch".into()));
    }
    claim(tx, identity.0, &identity.1, task_id, "relay", log, None, Some(mapping)).await?;
    sqlx::query("UPDATE mc_ark_submission_intents SET state = 'accepted', task_id = $2, updated_at = clock_timestamp() WHERE id = $1")
        .bind(intent_id).bind(task_id).execute(&mut **tx).await?;
    Ok(())
}

async fn require_read_committed(tx: &mut Transaction<'_, Postgres>) -> AppResult<()> {
    let isolation: String = sqlx::query_scalar("SELECT current_setting('transaction_isolation')").fetch_one(&mut **tx).await?;
    if isolation != "read committed" { return Err(AppError::Conflict("Ark ownership requires READ COMMITTED".into())); }
    Ok(())
}

async fn lock_scope(tx: &mut Transaction<'_, Postgres>, account: i64, endpoint: &str) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ark_task_scope:' || $1::bigint::text || ':' || $2, 0))")
        .bind(account).bind(endpoint).execute(&mut **tx).await?;
    Ok(())
}

// Shared by supported video sends and both activation phases. Never held across a send.
pub(crate) async fn lock_activation(tx: &mut Transaction<'_, Postgres>, endpoint: &str) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ark_endpoint_activation:' || $1::text, 0))")
        .bind(endpoint).execute(&mut **tx).await?;
    Ok(())
}

pub(crate) async fn scope_configs(
    tx: &mut Transaction<'_, Postgres>, account: i64, endpoint: &str, binding_id: i64,
) -> AppResult<Vec<(i64, Option<i64>, bool)>> {
    use sha2::{Digest, Sha256};
    // Check all configs using a known key, including disabled configs which could be
    // enabled later. The binding key and the explicitly mapped keys are the only seeds.
    let configs: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT c.id,c.provider_type,c.base_url,c.api_key FROM channel_configs c WHERE c.api_key <> '' AND ( \
         c.api_key = (SELECT b.api_key FROM ark_endpoint_bindings b WHERE b.id=$3) OR c.api_key IN ( \
         SELECT seed.api_key FROM mc_ark_channel_mappings m JOIN channel_configs seed ON seed.id=m.channel_config_id \
         WHERE m.account_id=$1 AND m.endpoint_id=$2 AND m.revoked_at IS NULL)) ORDER BY c.id FOR SHARE OF c",
    ).bind(account).bind(endpoint).bind(binding_id).fetch_all(&mut **tx).await?;
    let ids: Vec<_> = configs.iter().map(|row| row.0).collect();
    let mappings: std::collections::HashMap<_,_> = sqlx::query_as::<_, (i64, i64, i64, String)>(
        "SELECT channel_config_id,id,account_id,credential_fingerprint FROM mc_ark_channel_mappings \
         WHERE endpoint_id=$1 AND channel_config_id=ANY($2) AND revoked_at IS NULL FOR SHARE",
    ).bind(endpoint).bind(&ids).fetch_all(&mut **tx).await?.into_iter()
        .map(|(config,id,owner,fingerprint)| (config,(id,owner,fingerprint))).collect();
    configs.into_iter().map(|(id,provider,base,key)| {
        let fingerprint = format!("{:x}", Sha256::digest(serde_json::to_vec(&(provider,base,key))?));
        let mapping = mappings.get(&id);
        Ok((id, mapping.map(|row| row.0), mapping.is_some_and(|row| row.1 == account && row.2 == fingerprint)))
    }).collect()
}

/// Scope authorization is explicit and future-only. The caller supplies a real monitor log,
/// validates first-sync pricing, and commits initialization and wallet changes in this transaction.
pub async fn claim_monitor(
    tx: &mut Transaction<'_, Postgres>, authorization_id: i64, task_id: &str,
    created_at: chrono::DateTime<chrono::Utc>, source_log_id: i64,
) -> AppResult<()> {
    require_read_committed(tx).await?;
    let identity: (i64, String) = sqlx::query_as("SELECT account_id, endpoint_id FROM mc_ark_billing_authorizations WHERE id = $1")
        .bind(authorization_id).fetch_one(&mut **tx).await?;
    lock_scope(tx, identity.0, &identity.1).await?;
    let unresolved: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_ark_submission_intents WHERE account_id = $1 AND endpoint_id = $2 AND state = 'prepared')")
        .bind(identity.0).bind(&identity.1).fetch_one(&mut **tx).await?;
    if unresolved { return Err(AppError::Conflict("Ark scope has unresolved Relay submission; manual reconciliation required".into())); }
    let scope: Option<(i64, String)> = sqlx::query_as(
        "SELECT a.account_id, a.endpoint_id FROM mc_ark_billing_authorizations a \
         JOIN ark_endpoint_bindings b ON b.id = a.binding_id AND b.account_id = a.account_id \
         JOIN users u ON u.id = a.user_id AND u.uid = b.user_uid AND u.merchant_id = a.merchant_id \
         JOIN ark_accounts ac ON ac.id = a.account_id \
         JOIN mc_ark_dedup_scopes s ON s.account_id = a.account_id AND s.endpoint_id = a.endpoint_id \
         WHERE a.id = $1 AND a.revoked_at IS NULL AND $2 > a.cutoff AND a.pricing_policy = 'first_sync_v1' \
         AND a.binding_revision = (SELECT MAX(h.id) FROM mc_ark_binding_history h WHERE h.binding_id = b.id) \
         AND a.key_revision = b.mc_scan_key_revision AND a.region_revision = ac.mc_scan_region_revision \
         AND a.owner_revision = u.mc_scan_owner_revision AND s.enabled = 1 AND s.protocol_version = 1 \
         AND s.authorization_id = a.id AND s.activation_token IS NOT NULL AND $2 > s.enabled_at \
         AND EXISTS (SELECT 1 FROM unnest(string_to_array(b.endpoint_id, ',')) ep(value) WHERE btrim(ep.value) = a.endpoint_id) \
         FOR SHARE OF a,b,u,ac,s",
    ).bind(authorization_id).bind(created_at).fetch_optional(&mut **tx).await?;
    let Some((account, endpoint)) = scope else { return Err(AppError::Conflict("Ark authorization scope invalid or dedup disabled".into())); };
    claim(tx, account, &endpoint, task_id, "monitor", source_log_id, Some(authorization_id), None).await
}

async fn claim(
    tx: &mut Transaction<'_, Postgres>, account: i64, endpoint: &str, task: &str,
    kind: &str, log: i64, authorization: Option<i64>, mapping: Option<i64>,
) -> AppResult<()> {
    if account <= 0 || task.is_empty() || log <= 0 { return Err(AppError::BadRequest("Invalid Ark ownership identity".into())); }
    let result: Option<i64> = sqlx::query_scalar(
        "INSERT INTO mc_ark_task_claims (account_id, task_id, endpoint_id, source_kind, source_log_id, authorization_id, mapping_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (account_id, task_id) DO UPDATE SET task_id = EXCLUDED.task_id \
         WHERE mc_ark_task_claims.endpoint_id = EXCLUDED.endpoint_id AND mc_ark_task_claims.source_kind = EXCLUDED.source_kind \
         AND mc_ark_task_claims.source_log_id = EXCLUDED.source_log_id \
         AND mc_ark_task_claims.authorization_id IS NOT DISTINCT FROM EXCLUDED.authorization_id \
         AND mc_ark_task_claims.mapping_id IS NOT DISTINCT FROM EXCLUDED.mapping_id RETURNING source_log_id",
    ).bind(account).bind(task).bind(endpoint).bind(kind).bind(log).bind(authorization).bind(mapping).fetch_optional(&mut **tx).await?;
    if result != Some(log) { return Err(AppError::Conflict("Ark task already claimed by a different billing source".into())); }
    Ok(())
}

/// Explicit administrator assertion after out-of-band account/credential verification.
/// This creates a mapping only; it never enables the deployment-wide dedup scope.
pub async fn register_verified_mapping(
    tx: &mut Transaction<'_, Postgres>, actor: &str, channel_config_id: i64,
    account_id: i64, endpoint_id: &str, verification_evidence: &str,
) -> AppResult<i64> {
    use sha2::{Digest, Sha256};
    crate::admin_permission::lock_plugin_permission(tx, actor, "plugin:volc_ark_monitor", true).await?;
    if account_id <= 0 || !endpoint_id.starts_with("ep-") || verification_evidence.trim().is_empty() || verification_evidence.len() > 2000 {
        return Err(AppError::BadRequest("Explicit Ark account verification evidence required".into()));
    }
    lock_activation(tx, endpoint_id).await?;
    let credentials: (String, String, String) = sqlx::query_as("SELECT provider_type, base_url, api_key FROM channel_configs WHERE id = $1 FOR SHARE")
        .bind(channel_config_id).fetch_one(&mut **tx).await?;
    let conflict: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_ark_channel_mappings m JOIN channel_configs c ON c.id=m.channel_config_id WHERE m.endpoint_id=$1 AND m.account_id<>$2 AND m.revoked_at IS NULL AND c.api_key=$3)")
        .bind(endpoint_id).bind(account_id).bind(&credentials.2).fetch_one(&mut **tx).await?;
    if credentials.2.is_empty() || conflict { return Err(AppError::Conflict("Ark credential missing or assigned to another account on this endpoint".into())); }
    let account: Option<i64> = sqlx::query_scalar("SELECT id FROM ark_accounts WHERE id = $1 FOR SHARE")
        .bind(account_id).fetch_optional(&mut **tx).await?;
    if account.is_none() { return Err(AppError::Conflict("Ark account missing".into())); }
    let fingerprint = format!("{:x}", Sha256::digest(serde_json::to_vec(&credentials)?));
    Ok(sqlx::query_scalar("INSERT INTO mc_ark_channel_mappings (channel_config_id, account_id, endpoint_id, credential_fingerprint, verified_by, verification_evidence) VALUES ($1,$2,$3,$4,$5,$6) RETURNING id")
        .bind(channel_config_id).bind(account_id).bind(endpoint_id).bind(fingerprint).bind(actor).bind(verification_evidence).fetch_one(&mut **tx).await?)
}

/// Only typed transport evidence that proves no bytes were dispatched can release an intent.
/// Unknown/HTTP failure is not promoted to NotSent; retain the unresolved scope barrier.
pub async fn release_not_sent(
    tx: &mut Transaction<'_, Postgres>, intent_id: i64, source_log_id: i64,
    evidence: super::ha::DispatchEvidence,
) -> AppResult<()> {
    require_read_committed(tx).await?;
    if evidence != super::ha::DispatchEvidence::NotSent {
        return Err(AppError::Conflict("Ark intent release requires typed NotSent evidence".into()));
    }
    let identity: (i64, String) = sqlx::query_as("SELECT account_id, endpoint_id FROM mc_ark_submission_intents WHERE id = $1")
        .bind(intent_id).fetch_one(&mut **tx).await?;
    lock_scope(tx, identity.0, &identity.1).await?;
    let updated = sqlx::query("UPDATE mc_ark_submission_intents SET state = 'rejected', updated_at = clock_timestamp() WHERE id = $1 AND source_log_id = $2 AND state IN ('prepared','rejected') AND task_id IS NULL AND NOT EXISTS (SELECT 1 FROM mc_ark_acceptance_evidence WHERE intent_id = $1)")
        .bind(intent_id).bind(source_log_id).execute(&mut **tx).await?;
    if updated.rows_affected() != 1 { return Err(AppError::Conflict("Ark intent already accepted or source mismatch".into())); }
    sqlx::query("DELETE FROM mc_ark_intent_poll_routes WHERE intent_id = $1")
        .bind(intent_id).execute(&mut **tx).await?;
    Ok(())
}

/// Persist observed acceptance before billing. It remains unresolved until the billing
/// transaction commits the claim, so a crash cannot free this scope for monitor billing.
pub async fn record_acceptance_response(
    tx: &mut Transaction<'_, Postgres>, intent_id: i64, log_id: i64,
    task_id: &str, response: &str, acceptance_tag: &str, key: &str,
    actor: Option<&str>, evidence: Option<&str>,
) -> AppResult<()> {
    require_read_committed(tx).await?;
    if task_id.is_empty() { return Err(AppError::BadRequest("Ark accepted task ID required".into())); }
    let identity: (i64, String) = sqlx::query_as("SELECT account_id, endpoint_id FROM mc_ark_submission_intents WHERE id = $1")
        .bind(intent_id).fetch_one(&mut **tx).await?;
    lock_scope(tx, identity.0, &identity.1).await?;
    let intent: Option<i64> = sqlx::query_scalar("SELECT id FROM mc_ark_submission_intents WHERE id = $1 AND source_log_id = $2 AND state IN ('prepared','accepted') FOR UPDATE")
        .bind(intent_id).bind(log_id).fetch_optional(&mut **tx).await?;
    if intent.is_none() { return Err(AppError::Conflict("Ark intent is not recoverable".into())); }
    let previous: Option<(String, Option<String>)> = sqlx::query_as("SELECT response, acceptance_tag_encrypted FROM mc_ark_acceptance_evidence WHERE intent_id = $1 FOR UPDATE")
        .bind(intent_id).fetch_optional(&mut **tx).await?;
    if let Some((stored, tag)) = previous {
        if open_acceptance(key, intent_id, log_id, task_id, "response", &stored)? != response
            || open_acceptance(key, intent_id, log_id, task_id, "tag", tag.as_deref().ok_or_else(|| AppError::Conflict("Legacy Ark acceptance requires manual encrypted migration".into()))?)? != acceptance_tag {
            return Err(AppError::Conflict("Ark acceptance evidence conflicts".into()));
        }
        return Ok(());
    }
    let encrypted_response = seal_acceptance(key, intent_id, log_id, task_id, "response", response)?;
    let encrypted_tag = seal_acceptance(key, intent_id, log_id, task_id, "tag", acceptance_tag)?;
    sqlx::query("INSERT INTO mc_ark_acceptance_evidence (intent_id, task_id, response, acceptance_tag_encrypted, actor, evidence) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(intent_id).bind(task_id).bind(encrypted_response).bind(encrypted_tag).bind(actor).bind(evidence).execute(&mut **tx).await?;
    Ok(())
}

/// BILLING HOOK: invoke under the source log lock, after writing accepted/frozen log
/// state and before committing that SAME transaction. Returns false for a non-Ark log.
/// Missing response evidence for an active intent is an error, never a legacy fallback.
pub async fn commit_recorded_acceptance(
    tx: &mut Transaction<'_, Postgres>, log_id: i64,
) -> AppResult<bool> {
    require_read_committed(tx).await?;
    let intents: Vec<(i64, Option<String>)> = sqlx::query_as("SELECT i.id, e.task_id FROM mc_ark_submission_intents i LEFT JOIN mc_ark_acceptance_evidence e ON e.intent_id = i.id WHERE i.source_log_id = $1 AND i.state <> 'rejected' ORDER BY i.id LIMIT 2")
        .bind(log_id).fetch_all(&mut **tx).await?;
    if intents.is_empty() { return Ok(false); }
    let [(intent, Some(task))] = intents.as_slice() else { return Err(AppError::Conflict("Ark acceptance evidence missing or ambiguous".into())); };
    let accepted: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logs WHERE id = $1 AND status_code = 200 AND is_completed = 0 AND plugin_tag::jsonb->>'upstream_task' = $2)")
        .bind(log_id).bind(task).fetch_one(&mut **tx).await?;
    if !accepted { return Err(AppError::Conflict("Ark accepted log state not persisted in billing transaction".into())); }
    claim_relay(tx, *intent, task, log_id).await?;
    Ok(true)
}

/// Coverage describes the supported model/route contract, not deployment readiness.
/// Category checks reject video models at non-video entry points before forwarding;
/// the official Ark creation route is statically wired to video_generations.
/// Arbitrary cross-category forward templates do not establish a supported async API.
pub fn writer_coverage() -> serde_json::Value {
    serde_json::json!({
        "protocol_version": 1,
        "supported_contract_covered": true,
        "writers": {
            "native_ark_create": "routes_to_video",
            "video_ark_endpoint": "prepared_intent_and_atomic_billing_hook",
            "other_model_categories": "video_model_rejected_by_category_check"
        },
        "contract": "correctly categorized video/wrapped models; first-sync pricing with explicit endpoint authorization",
        "exclusions": ["cross-category custom forward misconfiguration"],
        "scope_requirements": ["verified_account_credential_mapping", "explicit_authorization_and_cutoff", "enabled_scope", "no_unresolved_submission", "unique_task_claim"]
    })
}

/// Validate the actual authenticated builder and commit its ownership intent before dispatch.
/// An intent pins both submission and polling to the verified primary endpoint.
#[allow(clippy::too_many_arguments)]
pub async fn prepare_send_ownership(
    state: &crate::AppState, channel: &Channel, log_id: Option<i64>,
    url: &str, endpoint: Option<&str>,
    builder: &reqwest::RequestBuilder, merchant_id: i64, resolved: &ResolvedForward, model: &str,
) -> AppResult<Option<i64>> {
    // The caller supplies the selected channel and final URL/body model. Ordinary sends
    // never clone/build the request, resolve a config, or query ownership tables.
    let expected_url = reqwest::Url::parse(url).ok();
    let (Some(endpoint), Some(expected_url)) = (
        endpoint.filter(|endpoint| endpoint.starts_with("ep-")),
        expected_url.filter(|url| url.path().trim_end_matches('/').ends_with("/contents/generations/tasks")),
    ) else {
        return Ok(None);
    };
    let config_id = super::ha::resolve_config_id(channel);
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    lock_activation(&mut tx, endpoint).await?;
    let (guarded, mapped): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM mc_ark_dedup_scopes WHERE endpoint_id=$1 AND activation_token IS NOT NULL), \
         EXISTS (SELECT 1 FROM mc_ark_channel_mappings WHERE endpoint_id=$1 AND channel_config_id=$2)",
    ).bind(endpoint).bind(config_id).fetch_one(&mut *tx).await?;
    let Some(config) = config_id.filter(|_| mapped) else {
        if guarded { return Err(AppError::Conflict("Ark endpoint requires a verified Relay configuration".into())); }
        tx.commit().await?;
        return Ok(None);
    };
    // Only a mapped Ark candidate needs inspection; a builder error keeps the original
    // dispatch classification rather than being converted to a different AppError.
    let Some(cloned) = builder.try_clone() else {
        return Err(AppError::Conflict("Mapped Ark request body cannot be inspected".into()));
    };
    let request = match cloned.build() {
        Ok(request) => request,
        Err(_) => { tx.rollback().await?; return Ok(None); }
    };
    let body: serde_json::Value = request.body().and_then(|body| body.as_bytes())
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
        .ok_or_else(|| AppError::Conflict("Mapped Ark creation body must be inspectable JSON".into()))?;
    let auth_headers = request.headers().get_all(reqwest::header::AUTHORIZATION);
    let mut auth = auth_headers.iter();
    let expected = format!("Bearer {}", channel.api_key);
    let base = reqwest::Url::parse(&channel.base_url).map_err(|_| AppError::Conflict("Invalid mapped Ark base URL".into()))?;
    if request.method() != reqwest::Method::POST
        || body.get("model").and_then(|value| value.as_str()) != Some(endpoint)
        || auth.next().and_then(|value| value.to_str().ok()) != Some(expected.as_str())
        || request.url().origin() != base.origin()
    {
        return Err(AppError::Conflict("Actual Ark request differs from verified mapping".into()));
    }
    if merchant_id > 0 {
        let route_url = forward::build_upstream_url(&channel.base_url, resolved, model, &channel.api_key);
        if model.is_empty() || auth.next().is_some() || request.url() != &expected_url
            || reqwest::Url::parse(&route_url).ok().as_ref() != Some(request.url())
        {
            return Err(AppError::Conflict("Ark poll transport does not match submission route".into()));
        }
    }
    let log = log_id.ok_or_else(|| AppError::Conflict("Mapped Ark submission requires pending log".into()))?;
    let prepared = prepare_relay_submission(&mut tx, config, endpoint, log, &uuid::Uuid::new_v4().to_string()).await?;
    if (prepared.provider_type.as_str(), prepared.base_url.as_str(), prepared.api_key.as_str()) !=
        (channel.provider_type.as_str(), channel.base_url.as_str(), channel.api_key.as_str()) {
        return Err(AppError::Conflict("Ark actual send credentials differ from prepared mapping".into()));
    }
    if merchant_id > 0 {
        // Channel serialization intentionally omits the credential.
        let route = StoredArkPollRoute {
            channel: serde_json::to_value(channel)?,
            api_key: channel.api_key.clone(),
            target_type: resolved.target_type.clone(),
            upstream_path: resolved.upstream_path.clone(),
            poll_path: resolved.poll_path.clone(),
            auth_type: resolved.auth_type.clone(),
            is_cascade: resolved.is_cascade,
            model: model.to_owned(),
        };
        let aad = poll_route_aad(prepared.intent_id, log, endpoint, config)?;
        let ciphertext = seal_ark(&state.config.encryption_key, &aad, &serde_json::to_string(&route)?)?;
        let saved = sqlx::query(
            "INSERT INTO mc_ark_intent_poll_routes (intent_id, ciphertext)
             SELECT $1, $2 FROM logs WHERE id = $3 AND merchant_id = $4 AND channel_id = $5
             AND channel_config_id = $6 AND status_code = 0 AND is_completed = 0",
        ).bind(prepared.intent_id).bind(ciphertext).bind(log).bind(merchant_id)
            .bind(channel.id).bind(config).execute(&mut *tx).await?;
        if saved.rows_affected() != 1 {
            return Err(AppError::Conflict("Ark poll route source log mismatch".into()));
        }
    }
    tx.commit().await?;
    Ok(Some(prepared.intent_id))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredArkPollRoute {
    channel: serde_json::Value,
    api_key: String,
    target_type: String,
    upstream_path: String,
    poll_path: Option<String>,
    auth_type: String,
    is_cascade: bool,
    model: String,
}

pub(crate) struct ArkIntentPollRoute {
    pub(crate) channel: Channel,
    pub(crate) resolved: ResolvedForward,
    pub(crate) model: String,
    pub(crate) upstream_task_id: String,
}

fn poll_route_aad(intent_id: i64, log_id: i64, endpoint: &str, config_id: i64) -> AppResult<Vec<u8>> {
    Ok(serde_json::to_vec(&("ark-first-poll-route-v1", intent_id, log_id, endpoint, config_id))?)
}

fn legacy_ark_poll_transport(
    base_url: &str, upstream_url: &str, task_id: &str, is_cascade: bool,
) -> Option<ResolvedForward> {
    const CREATE_PATH: &str = "/api/v3/contents/generations/tasks";
    let mut submit = reqwest::Url::parse(upstream_url).ok()?;
    let host = submit.host_str()?;
    let region = host.strip_prefix("ark.").and_then(|host| {
        host.strip_suffix(".volces.com").or_else(|| host.strip_suffix(".bytepluses.com"))
    })?;
    if region.is_empty() || region.contains('.') || submit.scheme() != "https" || submit.port().is_some()
        || !submit.username().is_empty() || submit.password().is_some()
        || submit.query().is_some() || submit.fragment().is_some()
        || submit.path().trim_end_matches('/') != CREATE_PATH
        || matches!(task_id, "" | "." | "..")
        || !task_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return None;
    }
    submit.set_path(CREATE_PATH);
    let joined = super::url_utils::join_url(base_url, CREATE_PATH);
    if reqwest::Url::parse(&joined).ok()? != submit {
        return None;
    }
    Some(ResolvedForward {
        target_type: "volcengine".into(),
        upstream_path: CREATE_PATH.into(),
        poll_path: Some(format!("{CREATE_PATH}/${{task_id}}")),
        is_cascade,
        ..Default::default()
    })
}

/// Use for the original Ark poll (cascade stage 1, when applicable).
/// The snapshot supplies transport fields, not cascade settlement policy.
/// An active intent with inconsistent evidence is a hold. Callers must propagate
/// the error and must use the returned channel directly, including on legacy rows.
pub(crate) async fn load_accepted_intent_poll_route(
    state: &crate::AppState,
    log: &super::task::TaskRelayLogRow,
) -> AppResult<Option<ArkIntentPollRoute>> {
    use sha2::{Digest, Sha256};
    if log.merchant_id <= 0 || log.is_completed != 0 {
        return Ok(None);
    }
    let hold = || AppError::Conflict("Ark first poll route requires reconciliation".into());
    #[derive(sqlx::FromRow)]
    struct IntentRoute {
        id: i64,
        endpoint_id: String,
        channel_config_id: i64,
        credential_fingerprint: String,
        task_id: Option<String>,
        ciphertext: Option<String>,
        upstream_url: Option<String>,
    }
    let intent: Option<IntentRoute> = sqlx::query_as(
        "SELECT i.id, i.endpoint_id, i.channel_config_id, i.credential_fingerprint, i.task_id,
                r.ciphertext,
                CASE WHEN i.state = 'accepted' THEN (
                    SELECT COALESCE(l.upstream_url, '') FROM logs l
                    JOIN mc_ark_acceptance_evidence e ON e.intent_id = i.id AND e.task_id = i.task_id
                    JOIN mc_ark_task_claims c ON c.account_id = i.account_id AND c.task_id = i.task_id
                        AND c.endpoint_id = i.endpoint_id AND c.source_kind = 'relay'
                        AND c.source_log_id = i.source_log_id AND c.mapping_id = i.mapping_id
                    JOIN mc_ark_channel_mappings m ON m.id = i.mapping_id AND m.account_id = i.account_id
                        AND m.endpoint_id = i.endpoint_id AND m.channel_config_id = i.channel_config_id
                        AND m.credential_fingerprint = i.credential_fingerprint
                    WHERE l.id = i.source_log_id AND l.channel_config_id = i.channel_config_id
                        AND l.status_code = 200 AND l.is_completed = 0 AND l.task_id = $2
                        AND l.channel_id = $3 AND l.merchant_id = $4 AND l.user_id = $5
                        AND COALESCE(l.plugin_tag, '') = $6
                        AND l.token_id IS NOT DISTINCT FROM $7
                        AND EXISTS (SELECT 1 FROM channels ch WHERE ch.id = l.channel_id)
                        AND EXISTS (SELECT 1 FROM channel_configs cfg WHERE cfg.id = i.channel_config_id)
                ) END AS upstream_url
         FROM mc_ark_submission_intents i
         LEFT JOIN mc_ark_intent_poll_routes r ON r.intent_id = i.id
         WHERE i.source_log_id = $1 AND i.state <> 'rejected'",
    ).bind(log.id).bind(&log.task_id).bind(log.channel_id).bind(log.merchant_id)
        .bind(&log.user_id).bind(&log.plugin_tag).bind(log.token_id)
        .fetch_optional(&state.db.pool).await?;
    let Some(intent) = intent else { return Ok(None); };
    let task = intent.task_id.filter(|task| !task.is_empty()).ok_or_else(hold)?;
    let upstream_url = intent.upstream_url.ok_or_else(hold)?;
    if log.status_code != 200 || log.task_id.is_empty()
        || log.channel_config_id != Some(intent.channel_config_id)
        || super::cascade::cascade_json_str(&log.plugin_tag, "/upstream_task").as_deref() != Some(task.as_str())
    {
        return Err(hold());
    }

    let (channel, resolved, model) = if let Some(ciphertext) = intent.ciphertext {
        let aad = poll_route_aad(intent.id, log.id, &intent.endpoint_id, intent.channel_config_id)?;
        let plaintext = open_ark(&state.config.encryption_key, &aad, &ciphertext).map_err(|_| hold())?;
        let mut route: StoredArkPollRoute = serde_json::from_str(&plaintext).map_err(|_| hold())?;
        route.channel["api_key"] = serde_json::Value::String(route.api_key);
        let channel: Channel = serde_json::from_value(route.channel).map_err(|_| hold())?;
        if channel.id != log.channel_id || super::ha::resolve_config_id(&channel) != log.channel_config_id
            || route.model.is_empty()
        {
            return Err(hold());
        }
        let resolved = ResolvedForward {
            target_type: route.target_type,
            upstream_path: route.upstream_path,
            poll_path: route.poll_path,
            auth_type: route.auth_type,
            is_cascade: route.is_cascade,
            ..Default::default()
        };
        (channel, resolved, route.model)
    } else {
        // Old intents have only the credential fingerprint and submitted endpoint.
        // Check the database as well as the hydrated value so a stale cache cannot
        // hide rotation, and a current cache cannot substitute another credential.
        let channel = super::router::fetch_channel(state, log.channel_id, log.channel_config_id)
            .await.ok_or_else(hold)?;
        let credentials: (String, String, String) = sqlx::query_as(
            "SELECT provider_type, base_url, api_key FROM channel_configs WHERE id = $1",
        ).bind(intent.channel_config_id).fetch_optional(&state.db.pool).await?.ok_or_else(hold)?;
        let fingerprint = format!("{:x}", Sha256::digest(serde_json::to_vec(&credentials)?));
        if fingerprint != intent.credential_fingerprint
            || (channel.provider_type.as_str(), channel.base_url.as_str(), channel.api_key.as_str())
                != (credentials.0.as_str(), credentials.1.as_str(), credentials.2.as_str())
            || super::ha::resolve_config_id(&channel) != log.channel_config_id
        {
            return Err(hold());
        }
        let resolved = legacy_ark_poll_transport(
            &channel.base_url, &upstream_url, &task,
            super::cascade::cascade_plugin_tag_present(&log.plugin_tag),
        ).ok_or_else(hold)?;
        (channel, resolved, intent.endpoint_id)
    };
    if resolved.is_cascade
        && super::cascade::cascade_json_str(&log.plugin_tag, "/cascade/s1_task_id").as_deref() != Some(task.as_str())
    {
        return Err(hold());
    }
    Ok(Some(ArkIntentPollRoute { channel, resolved, model, upstream_task_id: task }))
}

/// Used by every submitting writer once the raw non-streaming acceptance body is read.
/// Keep the original response in protected evidence, before client ID transformation.
pub async fn persist_writer_acceptance(
    pool: &sqlx::PgPool, intent: Option<i64>, log: Option<i64>, raw: &str, tag: &str, key: &str,
) -> AppResult<()> {
    let Some(intent) = intent else { return Ok(()); };
    let log = log.ok_or_else(|| AppError::Conflict("Ark acceptance missing pending log".into()))?;
    let response: serde_json::Value = serde_json::from_str(raw)?;
    let task = super::response_formatter::extract_async_task_id(&response);
    if task.is_empty() { return Err(AppError::Conflict("Ark acceptance task ID unknown; intent retained".into())); }
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    record_acceptance_response(&mut tx, intent, log, &task, raw, tag, key, None, None).await?;
    tx.commit().await?;
    Ok(())
}

fn acceptance_cipher(key: &str) -> AppResult<aes_gcm::Aes256Gcm> {
    use aes_gcm::KeyInit;
    use sha2::{Digest, Sha256};
    if key.is_empty() { return Err(AppError::Conflict("Ark encryption key unavailable".into())); }
    let derived = Sha256::digest(format!("ark-acceptance-v1:{key}").as_bytes());
    aes_gcm::Aes256Gcm::new_from_slice(&derived).map_err(|_| AppError::Conflict("Ark encryption unavailable".into()))
}

fn seal_acceptance(key: &str, intent: i64, log: i64, task: &str, kind: &str, plain: &str) -> AppResult<String> {
    let aad = serde_json::to_vec(&("ark-acceptance-v1", intent, log, task, kind))?;
    seal_ark(key, &aad, plain)
}

fn open_acceptance(key: &str, intent: i64, log: i64, task: &str, kind: &str, stored: &str) -> AppResult<String> {
    let aad = serde_json::to_vec(&("ark-acceptance-v1", intent, log, task, kind))?;
    open_ark(key, &aad, stored)
}

fn seal_ark(key: &str, aad: &[u8], plain: &str) -> AppResult<String> {
    use aes_gcm::aead::{Aead, Payload};
    use rand::RngCore;
    let mut nonce = [0_u8;12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let encrypted = acceptance_cipher(key)?.encrypt(aes_gcm::Nonce::from_slice(&nonce), Payload { msg: plain.as_bytes(), aad })
        .map_err(|_| AppError::Conflict("Ark acceptance encryption failed".into()))?;
    Ok(format!("arkenc1:{}:{}",hex::encode(nonce),hex::encode(encrypted)))
}

fn open_ark(key: &str, aad: &[u8], stored: &str) -> AppResult<String> {
    use aes_gcm::aead::{Aead, Payload};
    let invalid = || AppError::Conflict("Ark encrypted acceptance invalid or legacy plaintext; manual reconciliation required".into());
    let (nonce,data) = stored.strip_prefix("arkenc1:").and_then(|value|value.split_once(':')).ok_or_else(invalid)?;
    let nonce = hex::decode(nonce).map_err(|_|invalid())?;
    if nonce.len()!=12 { return Err(invalid()); }
    let data = hex::decode(data).map_err(|_|invalid())?;
    let plain = acceptance_cipher(key)?.decrypt(aes_gcm::Nonce::from_slice(&nonce), Payload { msg:&data, aad }).map_err(|_|invalid())?;
    String::from_utf8(plain).map_err(|_|invalid())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_first_poll_is_derived_only_from_official_submission() {
        let base = "https://ark.cn-beijing.volces.com/api/v3";
        let submit = "https://ark.cn-beijing.volces.com/api/v3/contents/generations/tasks";
        let route = legacy_ark_poll_transport(base, submit, "cgt-example", false).unwrap();
        assert_eq!(route.target_type, "volcengine");
        assert_eq!(route.auth_type, "bearer");
        assert_eq!(route.poll_path.as_deref(), Some("/api/v3/contents/generations/tasks/${task_id}"));
        assert!(legacy_ark_poll_transport(base, submit, "../task", false).is_none());
        assert!(legacy_ark_poll_transport(base, &format!("{submit}?changed=1"), "cgt-example", false).is_none());
        assert!(legacy_ark_poll_transport("https://proxy.example", submit, "cgt-example", false).is_none());
        assert!(legacy_ark_poll_transport(
            "https://proxy.example", "https://proxy.example/api/v3/contents/generations/tasks", "cgt-example", false,
        ).is_none());
    }

    #[test]
    fn first_poll_ciphertext_is_bound_to_intent_log_endpoint_and_config() {
        let key = "test-key";
        let aad = poll_route_aad(1, 2, "ep-original", 3).unwrap();
        let ciphertext = seal_ark(key, &aad, "route").unwrap();
        assert_eq!(open_ark(key, &aad, &ciphertext).unwrap(), "route");
        for (intent, log, endpoint, config) in [
            (2, 2, "ep-original", 3), (1, 3, "ep-original", 3),
            (1, 2, "ep-other", 3), (1, 2, "ep-original", 4),
        ] {
            let other = poll_route_aad(intent, log, endpoint, config).unwrap();
            assert!(open_ark(key, &other, &ciphertext).is_err());
        }
        assert!(open_acceptance(key, 1, 2, "ep-original", "response", &ciphertext).is_err());
    }
}

/// Restore original frozen acceptance using dedicated authenticated evidence only.
pub async fn recover_encrypted_acceptance(state: &std::sync::Arc<crate::AppState>) -> AppResult<bool> {
    // Scheduling is separate from immutable evidence. Register old encrypted evidence too.
    sqlx::query("INSERT INTO mc_ark_acceptance_recovery (intent_id) SELECT i.id FROM mc_ark_submission_intents i JOIN mc_ark_acceptance_evidence e ON e.intent_id=i.id WHERE i.state='prepared' AND e.acceptance_tag_encrypted IS NOT NULL AND NOT EXISTS (SELECT 1 FROM mc_ark_acceptance_recovery q WHERE q.intent_id=i.id) ORDER BY i.id LIMIT 100 ON CONFLICT DO NOTHING")
        .execute(&state.db.pool).await?;
    let lease=uuid::Uuid::new_v4().to_string();
    // Commit a bounded lease BEFORE decrypting or recovering. A bad first row backs off,
    // and process death leaves a durable retry rather than a permanently occupied job.
    let candidate: Option<(i64,i64,String,String,String,String)> = sqlx::query_as(
        "WITH candidate AS (SELECT q.intent_id FROM mc_ark_acceptance_recovery q JOIN mc_ark_submission_intents i ON i.id=q.intent_id WHERE q.state='retry' AND i.state='prepared' AND q.next_attempt_at<=clock_timestamp() ORDER BY q.next_attempt_at,q.intent_id FOR UPDATE OF q SKIP LOCKED LIMIT 1), claimed AS (UPDATE mc_ark_acceptance_recovery q SET lease_token=$1, next_attempt_at=clock_timestamp()+interval '5 minutes', attempts=q.attempts+1, updated_at=clock_timestamp() FROM candidate c WHERE q.intent_id=c.intent_id RETURNING q.intent_id) SELECT i.id,i.source_log_id,e.task_id,e.response,e.acceptance_tag_encrypted,l.user_id FROM claimed c JOIN mc_ark_submission_intents i ON i.id=c.intent_id JOIN mc_ark_acceptance_evidence e ON e.intent_id=i.id JOIN logs l ON l.id=i.source_log_id"
    ).bind(&lease).fetch_optional(&state.db.pool).await?;
    let Some((intent,log,task,response,tag,user))=candidate else { return Ok(false); };
    let result: AppResult<()> = async {
        let response=open_acceptance(&state.config.encryption_key,intent,log,&task,"response",&response)?;
        let tag=open_acceptance(&state.config.encryption_key,intent,log,&task,"tag",&tag)?;
        let mut tx=state.db.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        sqlx::query("SET LOCAL lock_timeout = '2s'").execute(&mut *tx).await?;
        sqlx::query("SET LOCAL statement_timeout = '10s'").execute(&mut *tx).await?;
        crate::api::users::lock_user_lifecycle(&mut tx,&user,true).await?;
        let recovered=super::proxy::recover_ark_frozen_acceptance(&mut tx,intent,&tag,&response).await?;
        if recovered!=log { return Err(AppError::Conflict("Ark recovered log mismatch".into())); }
        // The helper holds this source log lock. Capture its token identity before
        // commit so cleanup cannot fail on a subsequent read or use a stale token.
        let token_id: Option<i64> = sqlx::query_scalar("SELECT token_id FROM logs WHERE id=$1")
            .bind(log).fetch_one(&mut *tx).await?;
        let acknowledged = sqlx::query("UPDATE mc_ark_acceptance_recovery SET state='applied',last_reason=NULL,lease_token=NULL,updated_at=clock_timestamp() WHERE intent_id=$1 AND lease_token=$2")
            .bind(intent).bind(&lease).execute(&mut *tx).await?;
        if acknowledged.rows_affected()!=1 { return Err(AppError::Conflict("Ark recovery lease superseded".into())); }
        tx.commit().await?;
        // Amount/count conversion is already durable. Release only this log's
        // reservations, then evict cached totals; never add usage a second time.
        state.quota_memory.release_for_log(Some(log));
        if let Some(token) = token_id.filter(|id| *id > 0) {
            state.quota_memory.invalidate_token(token);
        }
        super::router::invalidate_channel_cache();
        super::router::invalidate_channel_configs_cache();
        super::channel_quota::release_for_log(Some(log));
        state.in_flight_logs.remove(&log);
        Ok(())
    }.await;
    let (status,reason,delay)=match result {
        Ok(()) => return Ok(true),
        Err(AppError::Conflict(_)) => ("retry",Some("evidence_requires_review"),900_i64),
        Err(_) => ("retry",Some("recovery_transaction_failed"),300_i64),
    };
    // Lease fencing prevents a late worker from acknowledging a newer attempt.
    sqlx::query("UPDATE mc_ark_acceptance_recovery SET state=$3,last_reason=$4,next_attempt_at=clock_timestamp()+($5::bigint*interval '1 second'),lease_token=NULL,updated_at=clock_timestamp() WHERE intent_id=$1 AND lease_token=$2")
        .bind(intent).bind(&lease).bind(status).bind(reason).bind(delay).execute(&state.db.pool).await?;
    // Expected per-intent failures are persisted; they must not starve monitor settlement.
    Ok(true)
}
