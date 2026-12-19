/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 上游渠道敏感凭证落库加密 SSOT：
//! - 覆盖表与列：
//!   1. `channel_configs`: `api_key`、`upstream_access_token`、`volc_ak`、`volc_sk`
//!   2. `channels`: `api_key`
//! - 密文格式：`enc:v1:<base64(nonce12 || ciphertext)>`（AES-256-GCM + 随机 96-bit Nonce）；
//! - 零停机兼容：空串 `""` 保持空串（保留 `TRIM(COALESCE(api_key, '')) = ''` 语义）；
//!   非 `enc:v1:` 前缀的历史明文读路径自动透传，启动时由幂等 CAS 回填就地升级为密文；
//! - 零热路径开销：进程启动后通过 `OnceLock` 派生缓存 32 字节密钥，中继路由仅在缓存重载时解密一次。

use std::sync::OnceLock;

use super::keyring::{CipherKeyRing, ENC_PREFIX, MIGRATE_BATCH_SIZE};
use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::{Channel, ChannelConfig};

const DOMAIN_SALT: &[u8] = b"tokensbyte:upstream_secret:enc:v1:";
const DECRYPT_ERR: &str = "上游凭证解密失败（请核对 ENCRYPTION_KEY / .encryption_key 与 JWT_SECRET 配置）";

struct UpstreamCipherKeyRing(CipherKeyRing);

impl UpstreamCipherKeyRing {
    fn new(encryption_key: &str, legacy_enc_key: Option<&str>, jwt_secret: &str) -> Self {
        Self(CipherKeyRing::new(
            DOMAIN_SALT,
            None,
            encryption_key,
            legacy_enc_key,
            jwt_secret,
        ))
    }

    fn encrypt(&self, plain: &str) -> AppResult<String> {
        if plain.is_empty() || is_encrypted_secret(plain) {
            return Ok(plain.to_string());
        }
        self.0.encrypt_b64(plain, "上游凭证加密失败")
    }

    fn decrypt(&self, stored: &str) -> AppResult<String> {
        self.decrypt_with_source(stored).map(|(p, _)| p)
    }

    fn decrypt_with_source(&self, stored: &str) -> AppResult<(String, bool)> {
        if !is_encrypted_secret(stored) {
            return Ok((stored.to_string(), false));
        }
        self.0.decrypt_b64(stored, "上游凭证", DECRYPT_ERR)
    }
}

static UPSTREAM_CIPHER_KEYS: OnceLock<UpstreamCipherKeyRing> = OnceLock::new();

/// 进程启动时初始化上游凭证加密密钥（主密钥优先使用 `AppConfig.encryption_key`，空则回退 `jwt_secret`；
/// 当存在不同的历史自动密钥或 `jwt_secret` 时，保留为只读回退解密键以兼容旧密文平滑升级）。
pub fn init_upstream_cipher_key(
    encryption_key: &str,
    legacy_enc_key: Option<&str>,
    jwt_secret: &str,
) {
    let _ = UPSTREAM_CIPHER_KEYS.set(UpstreamCipherKeyRing::new(
        encryption_key,
        legacy_enc_key,
        jwt_secret,
    ));
}

fn active_cipher_keys() -> AppResult<&'static UpstreamCipherKeyRing> {
    UPSTREAM_CIPHER_KEYS
        .get()
        .ok_or_else(|| AppError::Internal("上游凭证加密密钥尚未初始化".to_string()))
}

/// 判断字符串是否已是 `enc:v1:` 密文格式。
#[inline]
pub fn is_encrypted_secret(value: &str) -> bool {
    value.starts_with(ENC_PREFIX)
}

#[cfg(test)]
fn derive_cipher_key(secret: &str) -> CipherKeyRing {
    CipherKeyRing::single(DOMAIN_SALT, secret)
}

#[cfg(test)]
fn encrypt_with_key(plain: &str, ring: &CipherKeyRing) -> AppResult<String> {
    if plain.is_empty() || is_encrypted_secret(plain) {
        return Ok(plain.to_string());
    }
    ring.encrypt_b64(plain, "上游凭证加密失败")
}

#[cfg(test)]
fn decrypt_with_key(stored: &str, ring: &CipherKeyRing) -> AppResult<String> {
    if !is_encrypted_secret(stored) {
        return Ok(stored.to_string());
    }
    ring.decrypt_b64(stored, "上游凭证", DECRYPT_ERR)
        .map(|(p, _)| p)
}

/// Serde 透明解密辅助：用于 `settings` 模型敏感密钥字段的反序列化。
/// 历史明文与空串零开销透传（不要求测试环境初始化密钥环）；`enc:v1:` 密文自动解密还原。
pub fn de_decrypt_secret<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let raw = Option::<String>::deserialize(deserializer)?.unwrap_or_default();
    if raw.is_empty() || !is_encrypted_secret(&raw) {
        return Ok(raw);
    }
    Ok(decrypt_secret(&raw))
}

/// 敏感配置键名单（`settings` 表中仅对下列 JSON 内的私钥/密码字段做字段级 AES-256-GCM 加密，
/// 保持外层 JSON 结构合法以兼容 SQL `::jsonb->'enabled'` 与零停机蓝绿升级）。
pub const SENSITIVE_SETTING_KEYS: &[&str] = &[
    "database_settings",
    "smtp_settings",
    "sms_settings",
    "storage_settings",
    "google_oauth",
    "wechat_oauth",
    "payment_wechat",
    "payment_alipay",
    "payment_stripe",
    "payment_infini",
    "payment_anyway",
    "payment_hyperbc",
    "payment_allinpay",
    "payment_lakala",
    "payment_antom",
];

fn encrypt_json_str_field(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    field: &str,
    keys: &UpstreamCipherKeyRing,
) -> bool {
    let Some(cur) = obj.get(field).and_then(|v| v.as_str()) else {
        return false;
    };
    let Some(next) = upgrade_secret_for_primary(cur, keys) else {
        return false;
    };
    obj.insert(field.to_string(), serde_json::Value::String(next));
    true
}

fn encrypt_sensitive_setting_json_with_keys(
    setting_key: &str,
    val: &mut serde_json::Value,
    keys: &UpstreamCipherKeyRing,
) -> bool {
    let Some(obj) = val.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    let direct_fields: &[&str] = match setting_key {
        "database_settings" | "smtp_settings" => &["password"],
        "google_oauth" => &["client_secret"],
        "wechat_oauth" => &["app_secret"],
        "payment_wechat" => &["api_v3_key", "private_key"],
        "payment_alipay" => &["private_key"],
        "payment_stripe" => &["secret_key", "webhook_secret"],
        "payment_infini" => &["merchant_private_key", "webhook_secret"],
        "payment_anyway" => &["api_key"],
        "payment_hyperbc" | "payment_allinpay" | "payment_lakala" | "payment_antom" => {
            &["merchant_private_key"]
        }
        "sms_settings" => &["secret_key"],
        "storage_settings" => &["tos_secret_key", "cos_secret_key"],
        _ => &[],
    };
    for f in direct_fields {
        if encrypt_json_str_field(obj, f, keys) {
            changed = true;
        }
    }
    if setting_key == "sms_settings" {
        if let Some(providers) = obj.get_mut("providers").and_then(|v| v.as_object_mut()) {
            for cfg in providers.values_mut() {
                if let Some(cfg_obj) = cfg.as_object_mut() {
                    if encrypt_json_str_field(cfg_obj, "secret_key", keys) {
                        changed = true;
                    }
                }
            }
        }
    } else if setting_key == "storage_settings" {
        if let Some(profiles) = obj.get_mut("profiles").and_then(|v| v.as_array_mut()) {
            for p in profiles {
                if let Some(p_obj) = p.as_object_mut() {
                    if encrypt_json_str_field(p_obj, "secret_key", keys) {
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}

/// 写入 `settings` 表前按配置键原地加密其中的敏感字段；若密钥环未初始化（纯单测）则安全跳过。
pub fn encrypt_sensitive_setting_json(setting_key: &str, val: &mut serde_json::Value) -> bool {
    let Ok(keys) = active_cipher_keys() else {
        return false;
    };
    encrypt_sensitive_setting_json_with_keys(setting_key, val, keys)
}

/// 判断 `plugin_configs.config_key` 是否属于需要落库加密的敏感密钥键。
pub fn is_sensitive_plugin_config_key(key: &str) -> bool {
    matches!(
        key,
        "secret_key"
            | "volc_secret_key"
            | "api_key"
            | "peer_request_secret"
            | "subsite_api_key"
            | "webhook_secret"
            | "vod_secret_key"
    ) || crate::services::object_store::StoreKind::is_plugin_secret_field(key)
}

/// 若全局密钥环已初始化则加密非空明文，否则原样返回（兼容无密钥初始化的单测）。
pub fn encrypt_secret_if_ready(plain: &str) -> String {
    if plain.is_empty() || is_encrypted_secret(plain) {
        return plain.to_string();
    }
    match active_cipher_keys().and_then(|k| k.encrypt(plain)) {
        Ok(enc) => enc,
        Err(_) => plain.to_string(),
    }
}

/// 幂等加密敏感凭证：空串原样返回 `""`，已是 `enc:v1:` 密文不重复加密。
pub fn encrypt_secret(plain: &str) -> AppResult<String> {
    active_cipher_keys()?.encrypt(plain)
}

/// 尝试解密敏感凭证（明文与空串直接透传，`enc:v1:` 密文优先用主密钥解密、失败时回退 `jwt_secret`）。
pub fn try_decrypt_secret(stored: &str) -> AppResult<String> {
    if stored.is_empty() || !is_encrypted_secret(stored) {
        return Ok(stored.to_string());
    }
    active_cipher_keys()?.decrypt(stored)
}

/// 判断存储值是否为当前密钥环无法解密的 `enc:v1:` 密文。
pub fn is_undecryptable_secret(stored: &str) -> bool {
    is_encrypted_secret(stored) && try_decrypt_secret(stored).is_err()
}

/// 容错解密敏感凭证：历史明文与空串直接透传；仅 `enc:v1:` 密文执行 AES-256-GCM 解密。
/// 密钥不匹配或密文损坏时记录告警并返回空串，避免密文外泄到上游请求头或管理界面。
pub fn decrypt_secret(stored: &str) -> String {
    match try_decrypt_secret(stored) {
        Ok(plain) => plain,
        Err(e) => {
            tracing::warn!("[UpstreamCrypto] {e}");
            String::new()
        }
    }
}

fn resolve_secret_update_with_keys(
    raw_stored: &str,
    submitted: Option<&str>,
    allow_clear: bool,
    keys: &UpstreamCipherKeyRing,
) -> AppResult<(String, String)> {
    let submitted = submitted.map(str::trim);
    let keep_existing = match submitted {
        None => true,
        Some(s) if s.contains("******") => true,
        Some("") if !allow_clear => true,
        Some(_) => false,
    };
    if keep_existing {
        // 保留库内原值：已是 enc:v1: 密文时原样保留（即使主密钥不匹配也不覆写为空串）；
        // 历史明文则顺手加密落库，运行期仍返回明文（或解密失败时的空串）。
        let db_val = keys.encrypt(raw_stored)?;
        let plain = if raw_stored.is_empty() || !is_encrypted_secret(raw_stored) {
            raw_stored.to_string()
        } else {
            match keys.decrypt(raw_stored) {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("[UpstreamCrypto] {e}");
                    String::new()
                }
            }
        };
        return Ok((db_val, plain));
    }

    let new_plain = submitted.unwrap_or_default();
    // 防误清：原列为当前无法解密的密文（管理端表单此时呈空白）时，禁止用空串覆盖永久抹除原始密文
    if new_plain.trim().is_empty()
        && is_encrypted_secret(raw_stored)
        && keys.decrypt(raw_stored).is_err()
    {
        return Ok((raw_stored.to_string(), String::new()));
    }
    let enc = keys.encrypt(new_plain)?;
    Ok((enc, new_plain.to_string()))
}

/// 解析「部分更新」接口中敏感凭证的落库密文与运行期明文，防止主密钥异常导致原密文被空串覆写：
/// - `raw_stored`：更新前从数据库读取的原始列值（未解密）；
/// - `submitted`：本次请求提交的新值（`None` 或含 `******` 脱敏标记则保持原列值）；
/// - `allow_clear`：是否允许提交空串显式清空（原密文无法解密时即使为 `true` 也会保护原密文不被空串抹除）。
/// 返回 `(enc_value_for_db, runtime_plaintext)`。
pub fn resolve_secret_update(
    raw_stored: &str,
    submitted: Option<&str>,
    allow_clear: bool,
) -> AppResult<(String, String)> {
    resolve_secret_update_with_keys(raw_stored, submitted, allow_clear, active_cipher_keys()?)
}

fn reencrypt_or_preserve_with_keys(
    raw_stored: &str,
    keys: &UpstreamCipherKeyRing,
) -> AppResult<String> {
    if raw_stored.is_empty() {
        return Ok(String::new());
    }
    match keys.decrypt(raw_stored) {
        Ok(plain) => keys.encrypt(&plain),
        Err(e) => {
            tracing::warn!("[UpstreamCrypto] 复制渠道时保留无法解密的原密文: {e}");
            Ok(raw_stored.to_string())
        }
    }
}

/// 复制配置场景下重加密敏感凭证：可解密时换用新随机 Nonce 加密，无法解密时原样保留原始密文防丢失。
pub fn reencrypt_or_preserve_secret(raw_stored: &str) -> AppResult<String> {
    reencrypt_or_preserve_with_keys(raw_stored, active_cipher_keys()?)
}

#[inline]
fn decrypt_string_in_place(slot: &mut String) {
    if is_encrypted_secret(slot) {
        *slot = decrypt_secret(slot);
    }
}

/// 就地解密 `ChannelConfig` 的 4 个敏感凭证列（仅在存在 `enc:v1:` 前缀时解密，明文零分配）。
pub fn decrypt_channel_config_in_place(cfg: &mut ChannelConfig) {
    decrypt_string_in_place(&mut cfg.api_key);
    decrypt_string_in_place(&mut cfg.upstream_access_token);
    decrypt_string_in_place(&mut cfg.volc_ak);
    decrypt_string_in_place(&mut cfg.volc_sk);
}

/// 就地解密 `Channel` 的 `api_key`（仅在存在 `enc:v1:` 前缀时解密，明文零分配）。
pub fn decrypt_channel_in_place(ch: &mut Channel) {
    decrypt_string_in_place(&mut ch.api_key);
}

fn upgrade_secret_for_primary(raw: &str, keys: &UpstreamCipherKeyRing) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if !is_encrypted_secret(raw) {
        return keys.encrypt(raw).ok();
    }
    let Ok((plain, true)) = keys.decrypt_with_source(raw) else {
        return None;
    };
    keys.encrypt(&plain).ok()
}

/// 启动幂等 CAS 回填：将 `channel_configs` / `channels` / `tkeapi_model_sources` 中的历史明文凭证
/// 以及仅能由只读 `fallback`（`jwt_secret`）解密的存量密文就地升级为主密钥密文。
/// 每次更新均携带原值 CAS 条件，避免覆盖并发管理端修改。
pub async fn backfill_plaintext_upstream_secrets(db: &Database) {
    let Ok(keys) = active_cipher_keys() else {
        tracing::warn!("[UpstreamCrypto] 启动回填跳过：加密密钥尚未初始化");
        return;
    };

    let cc_migrated = backfill_channel_configs(db, keys).await;
    let ch_migrated = backfill_channels(db, keys).await;
    let ms_migrated = backfill_model_sources(db, keys).await;
    let st_migrated = backfill_settings(db, keys).await;
    let pc_migrated = backfill_plugin_configs(db, keys).await;
    let kyc_migrated = backfill_user_kyc(db, keys).await;

    if cc_migrated + ch_migrated + ms_migrated + st_migrated + pc_migrated + kyc_migrated > 0 {
        tracing::info!(
            "[UpstreamCrypto] 已加密/升级落库凭证（channel_configs={}, channels={}, tkeapi_model_sources={}, settings={}, plugin_configs={}, user_kyc={}）",
            cc_migrated,
            ch_migrated,
            ms_migrated,
            st_migrated,
            pc_migrated,
            kyc_migrated
        );
    }
}

async fn backfill_channel_configs(db: &Database, keys: &UpstreamCipherKeyRing) -> i64 {
    let mut last_id: i64 = 0;
    let mut migrated: i64 = 0;
    let query_sql = db.format_query(
        "SELECT id, COALESCE(api_key, ''), COALESCE(upstream_access_token, ''), \
                COALESCE(volc_ak, ''), COALESCE(volc_sk, '') \
         FROM channel_configs \
         WHERE id > ? \
           AND ( \
             COALESCE(api_key, '') <> '' \
             OR COALESCE(upstream_access_token, '') <> '' \
             OR COALESCE(volc_ak, '') <> '' \
             OR COALESCE(volc_sk, '') <> '' \
           ) \
         ORDER BY id ASC LIMIT ?",
    );
    let update_sql = db.format_query(
        "UPDATE channel_configs \
         SET api_key = ?, upstream_access_token = ?, volc_ak = ?, volc_sk = ? \
         WHERE id = ? \
           AND COALESCE(api_key, '') = ? \
           AND COALESCE(upstream_access_token, '') = ? \
           AND COALESCE(volc_ak, '') = ? \
           AND COALESCE(volc_sk, '') = ?",
    );

    loop {
        let rows: Vec<(i64, String, String, String, String)> = match sqlx::query_as(&query_sql)
            .bind(last_id)
            .bind(MIGRATE_BATCH_SIZE)
            .fetch_all(&db.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[UpstreamCrypto] 回填查询 channel_configs 失败: {e}");
                break;
            }
        };

        if rows.is_empty() {
            break;
        }
        let batch_len = rows.len() as i64;
        for (id, api_key, access_token, volc_ak, volc_sk) in rows {
            last_id = id;
            let next_key = upgrade_secret_for_primary(&api_key, keys);
            let next_tok = upgrade_secret_for_primary(&access_token, keys);
            let next_ak = upgrade_secret_for_primary(&volc_ak, keys);
            let next_sk = upgrade_secret_for_primary(&volc_sk, keys);
            if next_key.is_none() && next_tok.is_none() && next_ak.is_none() && next_sk.is_none() {
                continue;
            }
            match sqlx::query(&update_sql)
                .bind(next_key.as_deref().unwrap_or(&api_key))
                .bind(next_tok.as_deref().unwrap_or(&access_token))
                .bind(next_ak.as_deref().unwrap_or(&volc_ak))
                .bind(next_sk.as_deref().unwrap_or(&volc_sk))
                .bind(id)
                .bind(&api_key)
                .bind(&access_token)
                .bind(&volc_ak)
                .bind(&volc_sk)
                .execute(&db.pool)
                .await
            {
                Ok(res) if res.rows_affected() > 0 => migrated += 1,
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!("[UpstreamCrypto] 回填更新 channel_configs.id={id} 失败: {e}");
                }
            }
        }
        if batch_len < MIGRATE_BATCH_SIZE {
            break;
        }
    }
    migrated
}

async fn backfill_channels(db: &Database, keys: &UpstreamCipherKeyRing) -> i64 {
    let mut last_id: i64 = 0;
    let mut migrated: i64 = 0;
    let query_sql = db.format_query(
        "SELECT id, COALESCE(api_key, '') \
         FROM channels \
         WHERE id > ? AND COALESCE(api_key, '') <> '' \
         ORDER BY id ASC LIMIT ?",
    );
    let update_sql = db.format_query(
        "UPDATE channels SET api_key = ? WHERE id = ? AND COALESCE(api_key, '') = ?",
    );

    loop {
        let rows: Vec<(i64, String)> = match sqlx::query_as(&query_sql)
            .bind(last_id)
            .bind(MIGRATE_BATCH_SIZE)
            .fetch_all(&db.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[UpstreamCrypto] 回填查询 channels 失败: {e}");
                break;
            }
        };

        if rows.is_empty() {
            break;
        }
        let batch_len = rows.len() as i64;
        for (id, api_key) in rows {
            last_id = id;
            let Some(enc_key) = upgrade_secret_for_primary(&api_key, keys) else {
                continue;
            };
            match sqlx::query(&update_sql)
                .bind(&enc_key)
                .bind(id)
                .bind(&api_key)
                .execute(&db.pool)
                .await
            {
                Ok(res) if res.rows_affected() > 0 => migrated += 1,
                Ok(_) => {}
                Err(e) => tracing::warn!("[UpstreamCrypto] 回填更新 channels.id={id} 失败: {e}"),
            }
        }
        if batch_len < MIGRATE_BATCH_SIZE {
            break;
        }
    }
    migrated
}

async fn backfill_model_sources(db: &Database, keys: &UpstreamCipherKeyRing) -> i64 {
    let mut last_id: i64 = 0;
    let mut migrated: i64 = 0;
    let query_sql = db.format_query(
        "SELECT id, COALESCE(account_api_key, ''), COALESCE(llm_api_key, '') \
         FROM tkeapi_model_sources \
         WHERE id > ? \
           AND (COALESCE(account_api_key, '') <> '' OR COALESCE(llm_api_key, '') <> '') \
         ORDER BY id ASC LIMIT ?",
    );
    let update_sql = db.format_query(
        "UPDATE tkeapi_model_sources \
         SET account_api_key = ?, llm_api_key = ? \
         WHERE id = ? \
           AND COALESCE(account_api_key, '') = ? \
           AND COALESCE(llm_api_key, '') = ?",
    );

    loop {
        let rows: Vec<(i64, String, String)> = match sqlx::query_as(&query_sql)
            .bind(last_id)
            .bind(MIGRATE_BATCH_SIZE)
            .fetch_all(&db.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[UpstreamCrypto] 回填查询 tkeapi_model_sources 失败: {e}");
                break;
            }
        };

        if rows.is_empty() {
            break;
        }
        let batch_len = rows.len() as i64;
        for (id, account_api_key, llm_api_key) in rows {
            last_id = id;
            let next_acc = upgrade_secret_for_primary(&account_api_key, keys);
            let next_llm = upgrade_secret_for_primary(&llm_api_key, keys);
            if next_acc.is_none() && next_llm.is_none() {
                continue;
            }
            match sqlx::query(&update_sql)
                .bind(next_acc.as_deref().unwrap_or(&account_api_key))
                .bind(next_llm.as_deref().unwrap_or(&llm_api_key))
                .bind(id)
                .bind(&account_api_key)
                .bind(&llm_api_key)
                .execute(&db.pool)
                .await
            {
                Ok(res) if res.rows_affected() > 0 => migrated += 1,
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!(
                        "[UpstreamCrypto] 回填更新 tkeapi_model_sources.id={id} 失败: {e}"
                    );
                }
            }
        }
        if batch_len < MIGRATE_BATCH_SIZE {
            break;
        }
    }
    migrated
}

async fn backfill_settings(db: &Database, keys: &UpstreamCipherKeyRing) -> i64 {
    let mut migrated: i64 = 0;
    let keys_vec: Vec<String> = SENSITIVE_SETTING_KEYS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let rows: Vec<(String, String)> = match sqlx::query_as(
        "SELECT key, value FROM settings WHERE key = ANY($1) AND COALESCE(TRIM(value), '') <> ''",
    )
    .bind(&keys_vec)
    .fetch_all(&db.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("[UpstreamCrypto] 回填查询 settings 失败: {e}");
            return 0;
        }
    };
    let update_sql = db.format_query("UPDATE settings SET value = ? WHERE key = ? AND value = ?");
    for (k, raw) in rows {
        let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if !encrypt_sensitive_setting_json_with_keys(&k, &mut val, keys) {
            continue;
        }
        let Ok(next_raw) = serde_json::to_string(&val) else {
            continue;
        };
        match sqlx::query(&update_sql)
            .bind(&next_raw)
            .bind(&k)
            .bind(&raw)
            .execute(&db.pool)
            .await
        {
            Ok(res) if res.rows_affected() > 0 => migrated += 1,
            Ok(_) => {}
            Err(e) => tracing::warn!("[UpstreamCrypto] 回填更新 settings.key={k} 失败: {e}"),
        }
    }
    migrated
}

async fn backfill_plugin_configs(db: &Database, keys: &UpstreamCipherKeyRing) -> i64 {
    let mut migrated: i64 = 0;
    let rows: Vec<(String, String, String)> = match sqlx::query_as(
        "SELECT plugin_name, config_key, config_value FROM plugin_configs WHERE COALESCE(TRIM(config_value), '') <> ''",
    )
    .fetch_all(&db.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("[UpstreamCrypto] 回填查询 plugin_configs 失败: {e}");
            return 0;
        }
    };
    let update_sql = db.format_query(
        "UPDATE plugin_configs SET config_value = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE plugin_name = ? AND config_key = ? AND config_value = ?",
    );
    for (plugin_name, config_key, raw) in rows {
        if !is_sensitive_plugin_config_key(&config_key) {
            continue;
        }
        let Some(next) = upgrade_secret_for_primary(&raw, keys) else {
            continue;
        };
        match sqlx::query(&update_sql)
            .bind(&next)
            .bind(&plugin_name)
            .bind(&config_key)
            .bind(&raw)
            .execute(&db.pool)
            .await
        {
            Ok(res) if res.rows_affected() > 0 => migrated += 1,
            Ok(_) => {}
            Err(e) => tracing::warn!(
                "[UpstreamCrypto] 回填更新 plugin_configs({plugin_name}.{config_key}) 失败: {e}"
            ),
        }
    }
    migrated
}

async fn backfill_user_kyc(db: &Database, keys: &UpstreamCipherKeyRing) -> i64 {
    let mut last_id: i64 = 0;
    let mut migrated: i64 = 0;
    let query_sql = db.format_query(
        "SELECT id, COALESCE(id_doc_number, ''), COALESCE(company_doc_number, '') \
         FROM user_kyc \
         WHERE id > ? \
           AND (COALESCE(TRIM(id_doc_number), '') <> '' OR COALESCE(TRIM(company_doc_number), '') <> '') \
         ORDER BY id ASC LIMIT ?",
    );
    let update_sql = db.format_query(
        "UPDATE user_kyc \
         SET id_doc_number = NULLIF(?, ''), company_doc_number = NULLIF(?, '') \
         WHERE id = ? \
           AND COALESCE(id_doc_number, '') = ? \
           AND COALESCE(company_doc_number, '') = ?",
    );
    loop {
        let rows: Vec<(i64, String, String)> = match sqlx::query_as(&query_sql)
            .bind(last_id)
            .bind(MIGRATE_BATCH_SIZE)
            .fetch_all(&db.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[UpstreamCrypto] 回填查询 user_kyc 失败: {e}");
                break;
            }
        };
        if rows.is_empty() {
            break;
        }
        let batch_len = rows.len() as i64;
        for (id, id_doc, company_doc) in rows {
            last_id = id;
            let next_id = upgrade_secret_for_primary(&id_doc, keys);
            let next_co = upgrade_secret_for_primary(&company_doc, keys);
            if next_id.is_none() && next_co.is_none() {
                continue;
            }
            match sqlx::query(&update_sql)
                .bind(next_id.as_deref().unwrap_or(&id_doc))
                .bind(next_co.as_deref().unwrap_or(&company_doc))
                .bind(id)
                .bind(&id_doc)
                .bind(&company_doc)
                .execute(&db.pool)
                .await
            {
                Ok(res) if res.rows_affected() > 0 => migrated += 1,
                Ok(_) => {}
                Err(e) => tracing::warn!("[UpstreamCrypto] 回填更新 user_kyc.id={id} 失败: {e}"),
            }
        }
        if batch_len < MIGRATE_BATCH_SIZE {
            break;
        }
    }
    migrated
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_random_nonce() {
        let key = derive_cipher_key("unit-test-encryption-key-0123456789abcdef");
        let plain = "sk-upstream-live-secret-99887766";

        let enc1 = encrypt_with_key(plain, &key).expect("encrypt1");
        let enc2 = encrypt_with_key(plain, &key).expect("encrypt2");

        assert!(is_encrypted_secret(&enc1));
        assert!(is_encrypted_secret(&enc2));
        assert_ne!(enc1, enc2, "random 96-bit nonce must produce distinct ciphertexts");
        assert!(!enc1.contains(plain));
        assert_eq!(decrypt_with_key(&enc1, &key).expect("decrypt1"), plain);
        assert_eq!(decrypt_with_key(&enc2, &key).expect("decrypt2"), plain);
    }

    #[test]
    fn empty_and_idempotent_and_legacy_passthrough() {
        let key = derive_cipher_key("unit-test-encryption-key-abcdef");

        assert_eq!(encrypt_with_key("", &key).expect("empty"), "");
        assert_eq!(decrypt_with_key("", &key).expect("empty dec"), "");

        let legacy = "sk-legacy-plaintext-key";
        assert!(!is_encrypted_secret(legacy));
        assert_eq!(decrypt_with_key(legacy, &key).expect("legacy"), legacy);
        assert_eq!(decrypt_secret(legacy), legacy);

        let enc = encrypt_with_key(legacy, &key).expect("enc");
        assert_eq!(
            encrypt_with_key(&enc, &key).expect("idempotent"),
            enc,
            "re-encrypting enc:v1: must be idempotent"
        );
    }

    #[test]
    fn json_config_roundtrip_and_wrong_key_rejected() {
        let key1 = derive_cipher_key("master-key-A");
        let key2 = derive_cipher_key("master-key-B");
        let cfg_json = r#"{"api_key":"ak_123456","api_secret":"sec_7890"}"#;

        let enc = encrypt_with_key(cfg_json, &key1).expect("enc json");
        assert!(is_encrypted_secret(&enc));
        assert_eq!(decrypt_with_key(&enc, &key1).expect("dec json"), cfg_json);
        assert!(decrypt_with_key(&enc, &key2).is_err());
    }

    #[test]
    fn keyring_fallback_decrypts_legacy_jwt_encrypted_secret_and_encrypts_with_primary() {
        let jwt = "legacy-jwt-secret-0123456789abcdef";
        let enc_key = "dedicated-encryption-key-fedcba9876543210";
        let plain = "sk-legacy-jwt-encrypted-upstream-key";

        // 模拟旧环境因 ENCRYPTION_KEY="" 回退用 jwt_secret 加密落库
        let legacy_ring = UpstreamCipherKeyRing::new("", None, jwt);
        let legacy_cipher = legacy_ring.encrypt(plain).expect("legacy enc");

        // 升级后加载了独立 .encryption_key，应优先用 primary 加密，同时能靠 fallback 无缝解密旧密文
        let upgraded_ring = UpstreamCipherKeyRing::new(enc_key, None, jwt);
        assert_eq!(
            upgraded_ring
                .decrypt(&legacy_cipher)
                .expect("fallback decrypt"),
            plain
        );

        let new_cipher = upgraded_ring.encrypt(plain).expect("new enc");
        assert_eq!(
            upgraded_ring.decrypt(&new_cipher).expect("primary decrypt"),
            plain
        );
        assert!(
            legacy_ring.decrypt(&new_cipher).is_err(),
            "new writes must be encrypted under primary ENCRYPTION_KEY"
        );

        let unrelated_ring = UpstreamCipherKeyRing::new("other-enc", None, "other-jwt");
        assert!(unrelated_ring.decrypt(&legacy_cipher).is_err());
    }

    #[test]
    fn resolve_secret_update_preserves_undecryptable_ciphertext() {
        let old_ring = UpstreamCipherKeyRing::new("old-master-key", None, "old-jwt-key");
        let wrong_ring = UpstreamCipherKeyRing::new("wrong-master-key", None, "wrong-jwt-key");
        let original_plain = "sk-original-live-secret";
        let stored_cipher = old_ring.encrypt(original_plain).expect("enc");

        // 1. 密钥不匹配且未提交新值（编辑其它字段）：必须原样保留库内密文，严禁覆写为空串
        let (db_val, runtime_plain) =
            resolve_secret_update_with_keys(&stored_cipher, None, true, &wrong_ring)
                .expect("noop update");
        assert_eq!(db_val, stored_cipher);
        assert_eq!(runtime_plain, "");

        // 2. 密钥不匹配且提交了脱敏串或空白串：同样保留原密文防止误清
        let (db_masked, _) = resolve_secret_update_with_keys(
            &stored_cipher,
            Some("sk-ab******cd"),
            true,
            &wrong_ring,
        )
        .expect("masked update");
        assert_eq!(db_masked, stored_cipher);

        let (db_empty, _) =
            resolve_secret_update_with_keys(&stored_cipher, Some(""), true, &wrong_ring)
                .expect("empty on undecryptable");
        assert_eq!(db_empty, stored_cipher);

        // 3. 密钥不匹配但管理员显式粘贴了新明文密钥（含首尾空白自动裁剪）：允许覆盖以便人工修复
        let (db_replaced, plain_replaced) = resolve_secret_update_with_keys(
            &stored_cipher,
            Some("  sk-manual-replacement\n"),
            true,
            &wrong_ring,
        )
        .expect("explicit replace");
        assert_eq!(plain_replaced, "sk-manual-replacement");
        assert_eq!(
            wrong_ring.decrypt(&db_replaced).expect("decrypt replaced"),
            "sk-manual-replacement"
        );

        // 4. 密钥正常匹配时：allow_clear=true 允许显式清空（含纯空白归一为空串），allow_clear=false 保留原密文
        let (db_cleared, plain_cleared) =
            resolve_secret_update_with_keys(&stored_cipher, Some("   "), true, &old_ring)
                .expect("intentional clear");
        assert_eq!(db_cleared, "");
        assert_eq!(plain_cleared, "");

        let (db_kept, plain_kept) =
            resolve_secret_update_with_keys(&stored_cipher, Some("   "), false, &old_ring)
                .expect("disallow clear");
        assert_eq!(db_kept, stored_cipher);
        assert_eq!(plain_kept, original_plain);
    }

    #[test]
    fn reencrypt_or_preserve_rotates_nonce_or_keeps_undecryptable() {
        let jwt = "jwt-secret-0123456789abcdef";
        let enc = "enc-secret-fedcba9876543210";
        let legacy_ring = UpstreamCipherKeyRing::new("", None, jwt);
        let upgraded_ring = UpstreamCipherKeyRing::new(enc, None, jwt);
        let wrong_ring = UpstreamCipherKeyRing::new("wrong-a", None, "wrong-b");

        let legacy_cipher = legacy_ring.encrypt("sk-copy-me").expect("enc");
        let copied_upgraded =
            reencrypt_or_preserve_with_keys(&legacy_cipher, &upgraded_ring).expect("copy");
        assert_ne!(copied_upgraded, legacy_cipher);
        assert_eq!(
            upgraded_ring.decrypt(&copied_upgraded).expect("dec"),
            "sk-copy-me"
        );

        let copied_wrong =
            reencrypt_or_preserve_with_keys(&legacy_cipher, &wrong_ring).expect("preserve");
        assert_eq!(copied_wrong, legacy_cipher);
    }

    #[test]
    fn upgrade_secret_for_primary_handles_plaintext_fallback_primary_and_corrupt() {
        let jwt = "legacy-jwt-secret-0123456789abcdef";
        let enc = "dedicated-enc-key-fedcba9876543210";
        let legacy_ring = UpstreamCipherKeyRing::new("", None, jwt);
        let upgraded_ring = UpstreamCipherKeyRing::new(enc, None, jwt);
        let wrong_ring = UpstreamCipherKeyRing::new("other-enc", None, "other-jwt");

        assert_eq!(upgrade_secret_for_primary("", &upgraded_ring), None);

        // 明文升级为主密钥密文
        let from_plain = upgrade_secret_for_primary("sk-plain-1", &upgraded_ring).expect("plain");
        assert_eq!(
            upgraded_ring.decrypt_with_source(&from_plain).unwrap(),
            ("sk-plain-1".to_string(), false)
        );

        // fallback 密文升级为主密钥密文
        let legacy_cipher = legacy_ring.encrypt("sk-legacy-1").unwrap();
        let from_fb = upgrade_secret_for_primary(&legacy_cipher, &upgraded_ring).expect("fallback");
        assert_eq!(
            upgraded_ring.decrypt_with_source(&from_fb).unwrap(),
            ("sk-legacy-1".to_string(), false)
        );

        // 已是主密钥密文不重复写库
        assert_eq!(upgrade_secret_for_primary(&from_fb, &upgraded_ring), None);

        // 无法解密的密文原样保留
        assert_eq!(
            upgrade_secret_for_primary(&legacy_cipher, &wrong_ring),
            None
        );
    }

    #[test]
    fn sensitive_setting_json_encrypts_only_secrets_and_preserves_json_structure() {
        let ring = UpstreamCipherKeyRing::new("test-settings-enc-key-0123456789abcdef", None, "jwt");
        let mut val = serde_json::json!({
            "enabled": true,
            "mchid": "1900000109",
            "api_v3_key": "v3_secret_key_value",
            "private_key": "-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----"
        });
        assert!(encrypt_sensitive_setting_json_with_keys("payment_wechat", &mut val, &ring));
        assert_eq!(val["enabled"], true);
        assert_eq!(val["mchid"], "1900000109");
        assert!(is_encrypted_secret(val["api_v3_key"].as_str().unwrap()));
        assert!(is_encrypted_secret(val["private_key"].as_str().unwrap()));
        assert_eq!(
            ring.decrypt(val["api_v3_key"].as_str().unwrap()).unwrap(),
            "v3_secret_key_value"
        );
        // 二次调用幂等不重写
        assert!(!encrypt_sensitive_setting_json_with_keys("payment_wechat", &mut val, &ring));

        let mut storage = serde_json::json!({
            "tos_secret_key": "tos_sk_123",
            "profiles": [
                { "id": "p1", "access_key": "ak1", "secret_key": "profile_sk_456" }
            ]
        });
        assert!(encrypt_sensitive_setting_json_with_keys("storage_settings", &mut storage, &ring));
        assert!(is_encrypted_secret(storage["tos_secret_key"].as_str().unwrap()));
        assert!(is_encrypted_secret(storage["profiles"][0]["secret_key"].as_str().unwrap()));
        assert_eq!(storage["profiles"][0]["access_key"], "ak1");
    }
}
