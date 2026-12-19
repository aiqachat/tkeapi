/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 普通用户 API 令牌（`api_tokens`）非明文存储 SSOT：
//! - 鉴权键（`api_tokens.token_key`）：存储 `sha256:<64位小写hex>` 单向哈希，保留原有 `UNIQUE` 索引与 O(1) 中继鉴权；
//! - 密文列（`api_tokens.token_key_enc`）：存储 `enc:v1:<base64(nonce12 || ciphertext)>` AES-256-GCM 密文，
//!   用于归属人核验查看与创作中心/移动端APP/MCP 系统专用令牌还原；
//! - 脱敏列（`api_tokens.token_key_masked`）：预计算首 10 尾 6 控制台脱敏串，列表与开放接口直接消费零解密。

use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use super::keyring::{with_ring, CipherKeyRing, MIGRATE_BATCH_SIZE};
use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::ApiToken;

pub const HASH_PREFIX: &str = "sha256:";
const DOMAIN_SALT: &[u8] = b"tokensbyte:api_token:enc:v1:";
const DECRYPT_ERR: &str = "API 令牌解密失败（请核对 ENCRYPTION_KEY / JWT_SECRET 配置）";

static TOKEN_CIPHER_KEYS: OnceLock<CipherKeyRing> = OnceLock::new();

/// 进程启动时初始化 API 令牌加密密钥环（`API_TOKEN_ENC_SECRET` → `encryption_key` → `jwt_secret`，
/// 并保留不同的历史自动密钥与 `jwt_secret` 为只读 fallback）。
pub fn init_token_cipher_key(
    encryption_key: &str,
    legacy_enc_key: Option<&str>,
    jwt_secret: &str,
) {
    let _ = TOKEN_CIPHER_KEYS.set(CipherKeyRing::from_env_override(
        DOMAIN_SALT,
        Some("API_TOKEN_ENC_SECRET"),
        encryption_key,
        legacy_enc_key,
        jwt_secret,
    ));
}

/// 判断字符串是否已是本模块生成的 `sha256:<64位十六进制>` 鉴权哈希。
#[inline]
pub fn is_hashed_token_key(value: &str) -> bool {
    let Some(hex_part) = value.strip_prefix(HASH_PREFIX) else {
        return false;
    };
    hex_part.len() == 64 && hex_part.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 幂等计算 `api_tokens.token_key` 的规范哈希键（已是 `sha256:` 哈希时原样返回，避免二次哈希）。
pub fn hash_api_token_key(raw_or_hashed: &str) -> String {
    if is_hashed_token_key(raw_or_hashed) {
        return raw_or_hashed.to_string();
    }
    let digest = Sha256::digest(raw_or_hashed.as_bytes());
    format!("{HASH_PREFIX}{}", hex::encode(digest))
}

/// 使用 AES-256-GCM（随机 96-bit Nonce）加密用户 API 令牌明文。
pub fn encrypt_api_token_key(plain: &str, jwt_secret: &str) -> AppResult<String> {
    if plain.is_empty() {
        return Err(AppError::Internal("API 令牌明文不能为空".to_string()));
    }
    with_ring(
        &TOKEN_CIPHER_KEYS,
        DOMAIN_SALT,
        Some("API_TOKEN_ENC_SECRET"),
        jwt_secret,
        |ring| ring.encrypt_b64(plain, "API 令牌加密失败"),
    )
}

/// 解密 `api_tokens.token_key_enc` 中的 AES-256-GCM 密文。
pub fn decrypt_api_token_key(stored_enc: &str, jwt_secret: &str) -> AppResult<String> {
    with_ring(
        &TOKEN_CIPHER_KEYS,
        DOMAIN_SALT,
        Some("API_TOKEN_ENC_SECRET"),
        jwt_secret,
        |ring| {
            ring.decrypt_b64(stored_enc, "API 令牌", DECRYPT_ERR)
                .map(|(plain, _)| plain)
        },
    )
}

/// 落库保护三元组：哈希鉴权键 + AES-256-GCM 密文 + 预计算脱敏展示串。
pub struct ProtectedApiTokenKey {
    pub key_hash: String,
    pub key_enc: String,
    pub key_masked: String,
}

/// 为新签发/轮换的明文 API 令牌生成完整落库保护三元组。
pub fn protect_api_token_key(plain: &str, jwt_secret: &str) -> AppResult<ProtectedApiTokenKey> {
    Ok(ProtectedApiTokenKey {
        key_hash: hash_api_token_key(plain),
        key_enc: encrypt_api_token_key(plain, jwt_secret)?,
        key_masked: crate::api::tokens::mask_token_key_for_console(plain),
    })
}

/// 还原令牌明文：优先解密 `token_key_enc`，兼容历史未迁移明文行。
pub fn resolve_plain_token_key(token: &ApiToken, jwt_secret: &str) -> AppResult<String> {
    if !token.token_key_enc.is_empty() {
        return decrypt_api_token_key(&token.token_key_enc, jwt_secret)
            .map_err(|e| AppError::Internal(format!("{} (token_id={})", e.message(), token.id)));
    }
    if !is_hashed_token_key(&token.token_key) {
        return Ok(token.token_key.clone());
    }
    Err(AppError::Internal(
        "API 令牌密文缺失，无法还原明文".to_string(),
    ))
}

/// 解析控制台脱敏展示串（首 10 尾 6）：优先直接消费预计算 `token_key_masked`，零解密开销。
pub fn resolve_console_masked_token_key(token: &ApiToken) -> String {
    if !token.token_key_masked.is_empty() {
        return token.token_key_masked.clone();
    }
    if !is_hashed_token_key(&token.token_key) {
        return crate::api::tokens::mask_token_key_for_console(&token.token_key);
    }
    "******".to_string()
}

/// 解析开放接口 / 管理端脱敏展示串（首 7 尾 4）：基于预计算脱敏串截取，零解密开销。
pub fn resolve_open_api_masked_token_key(token: &ApiToken) -> String {
    crate::api::tokens::mask_token_key(&resolve_console_masked_token_key(token))
}

/// 启动阶段一次性平滑回填历史明文 `api_tokens` 为「SHA-256 哈希 + AES-256-GCM 密文 + 脱敏串」。
/// 采用 `id > last_id` 游标分批与 `WHERE id = ? AND token_key = ?` 乐观锁防并发轮换覆盖，幂等且对已加密库零写开销。
pub async fn backfill_plaintext_api_tokens(db: &Database, jwt_secret: &str) {
    let mut last_id: i64 = 0;
    let query_sql = db.format_query(
        "SELECT id, token_key FROM api_tokens \
         WHERE id > ? AND token_key NOT LIKE 'sha256:%' \
         ORDER BY id ASC LIMIT ?",
    );
    let update_sql = db.format_query(
        "UPDATE api_tokens \
         SET token_key = ?, token_key_enc = ?, token_key_masked = ? \
         WHERE id = ? AND token_key = ?",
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
                tracing::warn!("backfill_plaintext_api_tokens query failed: {e}");
                return;
            }
        };

        if rows.is_empty() {
            break;
        }

        for (id, raw_key) in rows {
            last_id = id;
            if raw_key.is_empty() || is_hashed_token_key(&raw_key) {
                continue;
            }
            let protected = match protect_api_token_key(&raw_key, jwt_secret) {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("backfill_plaintext_api_tokens encrypt id={id} failed: {e}");
                    continue;
                }
            };
            if let Err(e) = sqlx::query(&update_sql)
                .bind(&protected.key_hash)
                .bind(&protected.key_enc)
                .bind(&protected.key_masked)
                .bind(id)
                .bind(&raw_key)
                .execute(&db.pool)
                .await
            {
                tracing::warn!("backfill_plaintext_api_tokens update id={id} failed: {e}");
            }
        }
    }
}

/// 启动阶段平滑升级：将仅能由只读 `fallback`（`jwt_secret`）解密的存量 `token_key_enc`
/// 用当前 `primary` 主密钥原地 CAS 重加密（不修改 `updated_at`）。
pub async fn migrate_fallback_encrypted_api_tokens(db: &Database) {
    let Some(ring) = TOKEN_CIPHER_KEYS.get() else {
        return;
    };
    if !ring.has_fallback() {
        return;
    }

    let mut last_id: i64 = 0;
    let mut migrated: i64 = 0;
    let query_sql = db.format_query(
        "SELECT id, token_key, token_key_enc FROM api_tokens \
         WHERE id > ? AND token_key_enc LIKE 'enc:v1:%' \
         ORDER BY id ASC LIMIT ?",
    );
    let update_sql = db
        .format_query("UPDATE api_tokens SET token_key_enc = ? WHERE id = ? AND token_key_enc = ?");

    loop {
        let rows: Vec<(i64, String, String)> = match sqlx::query_as(&query_sql)
            .bind(last_id)
            .bind(MIGRATE_BATCH_SIZE)
            .fetch_all(&db.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[TokenCrypto] 扫描 fallback 密文失败: {e}");
                break;
            }
        };

        if rows.is_empty() {
            break;
        }
        let batch_len = rows.len() as i64;
        for (id, token_key, token_key_enc) in rows {
            last_id = id;
            let Ok((plain, true)) = ring.decrypt_b64(&token_key_enc, "API 令牌", DECRYPT_ERR)
            else {
                continue;
            };
            if is_hashed_token_key(&token_key) && hash_api_token_key(&plain) != token_key {
                tracing::warn!(token_id = id, "[TokenCrypto] 明文与鉴权哈希不一致，跳过重加密");
                continue;
            }
            let Ok(new_enc) = ring.encrypt_b64(&plain, "API 令牌加密失败") else {
                continue;
            };
            match sqlx::query(&update_sql)
                .bind(&new_enc)
                .bind(id)
                .bind(&token_key_enc)
                .execute(&db.pool)
                .await
            {
                Ok(res) if res.rows_affected() > 0 => migrated += 1,
                Ok(_) => {}
                Err(e) => tracing::warn!("[TokenCrypto] 重加密 id={id} 失败: {e}"),
            }
        }
        if batch_len < MIGRATE_BATCH_SIZE {
            break;
        }
    }

    if migrated > 0 {
        tracing::info!("[TokenCrypto] 已重加密 {migrated} 条 API 令牌密文");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_system::DbTs;

    fn sample_token(token_key: String, token_key_enc: String, token_key_masked: String) -> ApiToken {
        ApiToken {
            id: 1,
            user_id: "u1".into(),
            team_id: 0,
            token_key,
            token_key_enc,
            token_key_masked,
            kid: None,
            name: "test".into(),
            quota_limit: -1.0,
            quota_used: 0.0,
            allowed_models: "[]".into(),
            allowed_ips: String::new(),
            rps_limit: 0,
            rpm_limit: 0,
            expires_at: None,
            is_active: 1,
            created_at: DbTs::default(),
            updated_at: DbTs::default(),
            last_used_at: None,
            only_playground: 0,
            only_playground_2026: 0,
            token_type: "standard".into(),
            high_availability: 1,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            usage_limit: -1,
            usage_used: 0,
            last_reset_day: None,
            last_reset_week: None,
            last_reset_month: None,
            quota_billing_mode: 0,
            current_daily_quota_used: None,
            current_weekly_quota_used: None,
            current_monthly_quota_used: None,
            unavailable_reason: None,
            hosting_route_mode: 0,
            hosting_route_id: None,
        }
    }

    #[test]
    fn hash_is_deterministic_and_idempotent() {
        let plain = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789987654";
        let h1 = hash_api_token_key(plain);
        assert!(is_hashed_token_key(&h1));
        assert_eq!(h1.len(), HASH_PREFIX.len() + 64);
        assert_eq!(hash_api_token_key(&h1), h1);
        assert!(!is_hashed_token_key(plain));
    }

    #[test]
    fn protect_decrypt_and_mask_round_trip() {
        let secret = "unit-test-jwt-secret-key";
        let plain = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789987654";
        let p1 = protect_api_token_key(plain, secret).expect("protect 1");
        let p2 = protect_api_token_key(plain, secret).expect("protect 2");

        assert_eq!(p1.key_hash, p2.key_hash);
        // 每次随机 96-bit Nonce，同明文密文不同
        assert_ne!(p1.key_enc, p2.key_enc);
        assert!(!p1.key_enc.contains(plain));
        assert!(!p1.key_hash.contains(plain));

        let token = sample_token(p1.key_hash, p1.key_enc, p1.key_masked);
        assert_eq!(resolve_plain_token_key(&token, secret).unwrap(), plain);
        assert!(resolve_plain_token_key(&token, "wrong-secret").is_err());
        assert_eq!(
            resolve_console_masked_token_key(&token),
            "AbCdEfGhIj****************987654"
        );
        assert_eq!(resolve_open_api_masked_token_key(&token), "AbCdEfG****7654");
    }

    #[test]
    fn legacy_plaintext_token_still_resolves_cleanly() {
        let plain = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789987654";
        let legacy = sample_token(plain.to_string(), String::new(), String::new());
        assert_eq!(resolve_plain_token_key(&legacy, "any-secret").unwrap(), plain);
        assert_eq!(
            resolve_console_masked_token_key(&legacy),
            "AbCdEfGhIj****************987654"
        );
        assert_eq!(resolve_open_api_masked_token_key(&legacy), "AbCdEfG****7654");
    }

    #[test]
    fn fallback_migrates_legacy_jwt_ciphertext_to_primary() {
        let jwt = "legacy-jwt-secret";
        let enc = "dedicated-encryption-key";
        let plain = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789987654";

        let legacy_ring = CipherKeyRing::new(DOMAIN_SALT, None, "", None, jwt);
        let old_enc = legacy_ring.encrypt_b64(plain, "API 令牌加密失败").unwrap();

        let upgraded_ring = CipherKeyRing::new(DOMAIN_SALT, None, enc, None, jwt);
        assert_eq!(
            upgraded_ring
                .decrypt_b64(&old_enc, "API 令牌", DECRYPT_ERR)
                .unwrap(),
            (plain.to_string(), true)
        );
        let new_enc = upgraded_ring.encrypt_b64(plain, "API 令牌加密失败").unwrap();
        assert_eq!(
            upgraded_ring
                .decrypt_b64(&new_enc, "API 令牌", DECRYPT_ERR)
                .unwrap(),
            (plain.to_string(), false)
        );
        assert!(legacy_ring
            .decrypt_b64(&new_enc, "API 令牌", DECRYPT_ERR)
            .is_err());
    }
}
