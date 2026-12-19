/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 静态落库密文域隔离密钥环（预缓存 `Aes256Gcm` + 只读 `jwt_secret` 回退）：
//! - 主密钥优先级：非空模块覆写（如有）→ 非空 `AppConfig.encryption_key` → `jwt_secret`；
//! - 当 `jwt_secret` 非空且不同于主密钥来源时，保留为只读 `fallback`，保障旧密文零停机平滑升级。

use std::sync::OnceLock;

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Key, Nonce,
};
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::db::Database;
use crate::error::{AppError, AppResult};

pub(crate) const ENC_PREFIX: &str = "enc:v1:";
pub(crate) const MIGRATE_BATCH_SIZE: i64 = 500;

pub(crate) struct CipherKeyRing {
    primary: Aes256Gcm,
    fallbacks: [Option<Aes256Gcm>; 2],
}

fn build_cipher(domain_salt: &[u8], secret: &str) -> Aes256Gcm {
    let mut hasher = Sha256::new();
    hasher.update(domain_salt);
    hasher.update(secret.as_bytes());
    let digest = hasher.finalize();
    Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&digest[..32]))
}

impl CipherKeyRing {
    pub(crate) fn new(
        domain_salt: &[u8],
        override_secret: Option<&str>,
        encryption_key: &str,
        legacy_enc_key: Option<&str>,
        jwt_secret: &str,
    ) -> Self {
        let ovr = override_secret.map(str::trim).filter(|s| !s.is_empty());
        let enc = Some(encryption_key.trim()).filter(|s| !s.is_empty());
        let leg = legacy_enc_key.map(str::trim).filter(|s| !s.is_empty());
        let jwt = Some(jwt_secret.trim()).filter(|s| !s.is_empty());
        let primary_src = ovr.or(enc).or(jwt).unwrap_or("");
        let mut fb_srcs: [&str; 2] = ["", ""];
        let mut fallbacks: [Option<Aes256Gcm>; 2] = [None, None];
        let mut idx = 0;
        for cand in [enc, leg, jwt].into_iter().flatten() {
            if cand != primary_src && !fb_srcs[..idx].contains(&cand) {
                fb_srcs[idx] = cand;
                fallbacks[idx] = Some(build_cipher(domain_salt, cand));
                idx += 1;
                if idx == 2 {
                    break;
                }
            }
        }
        Self {
            primary: build_cipher(domain_salt, primary_src),
            fallbacks,
        }
    }

    pub(crate) fn from_env_override(
        domain_salt: &[u8],
        env_var: Option<&str>,
        encryption_key: &str,
        legacy_enc_key: Option<&str>,
        jwt_secret: &str,
    ) -> Self {
        let env_val = env_var.and_then(|name| std::env::var(name).ok());
        Self::new(
            domain_salt,
            env_val.as_deref(),
            encryption_key,
            legacy_enc_key,
            jwt_secret,
        )
    }

    /// 单密钥环（不对 `secret` 做 trim，专供单元测试或未初始化 `OnceLock` 时回退入参派生）
    pub(crate) fn single(domain_salt: &[u8], secret: &str) -> Self {
        Self {
            primary: build_cipher(domain_salt, secret),
            fallbacks: [None, None],
        }
    }

    #[inline]
    pub(crate) fn has_fallback(&self) -> bool {
        self.fallbacks.iter().any(Option::is_some)
    }

    pub(crate) fn encrypt_raw(
        &self,
        plain: &[u8],
        err_prefix: &str,
    ) -> AppResult<([u8; 12], Vec<u8>)> {
        let mut nonce_bytes = [0u8; 12];
        rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
        let ciphertext = self
            .primary
            .encrypt(Nonce::from_slice(&nonce_bytes), plain)
            .map_err(|e| AppError::Internal(format!("{err_prefix}: {e}")))?;
        Ok((nonce_bytes, ciphertext))
    }

    pub(crate) fn decrypt_raw(&self, nonce: &[u8], ciphertext: &[u8]) -> Option<(Vec<u8>, bool)> {
        let nonce = Nonce::from_slice(nonce);
        if let Ok(plain) = self.primary.decrypt(nonce, ciphertext) {
            return Some((plain, false));
        }
        self.fallbacks
            .iter()
            .flatten()
            .find_map(|c| c.decrypt(nonce, ciphertext).ok())
            .map(|plain| (plain, true))
    }

    pub(crate) fn encrypt_b64(&self, plain: &str, err_prefix: &str) -> AppResult<String> {
        let (nonce_bytes, ciphertext) = self.encrypt_raw(plain.as_bytes(), err_prefix)?;
        let mut combined = Vec::with_capacity(12 + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);
        let encoded = base64::engine::general_purpose::STANDARD.encode(combined);
        Ok(format!("{ENC_PREFIX}{encoded}"))
    }

    pub(crate) fn decrypt_b64(
        &self,
        stored_enc: &str,
        label: &str,
        decrypt_err: &str,
    ) -> AppResult<(String, bool)> {
        let Some(b64) = stored_enc.strip_prefix(ENC_PREFIX) else {
            return Err(AppError::Internal(format!("{label}密文格式无效")));
        };
        let combined = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| AppError::Internal(format!("{label}密文 Base64 损坏")))?;
        if combined.len() <= 12 {
            return Err(AppError::Internal(format!("{label}密文长度异常")));
        }
        let (nonce_bytes, ciphertext) = combined.split_at(12);
        let (plain, used_fallback) = self
            .decrypt_raw(nonce_bytes, ciphertext)
            .ok_or_else(|| AppError::Internal(decrypt_err.to_string()))?;
        let text = String::from_utf8(plain)
            .map_err(|_| AppError::Internal(format!("{label}明文非有效 UTF-8")))?;
        Ok((text, used_fallback))
    }
}

pub(crate) fn with_ring<T>(
    slot: &OnceLock<CipherKeyRing>,
    domain_salt: &[u8],
    override_env: Option<&str>,
    jwt_secret: &str,
    f: impl FnOnce(&CipherKeyRing) -> T,
) -> T {
    if let Some(ring) = slot.get() {
        return f(ring);
    }
    let ovr = override_env.and_then(|name| {
        std::env::var(name)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    });
    let ring = CipherKeyRing::single(domain_salt, ovr.as_deref().unwrap_or(jwt_secret));
    f(&ring)
}

/// 通用单列游标 CAS 重加密：仅当 `OnceLock` 存在 `fallback` 且密文仅能由 `fallback` 解开时写回主密钥密文。
pub(crate) async fn migrate_fallback_column<Id>(
    db: &Database,
    slot: &OnceLock<CipherKeyRing>,
    tag: &str,
    query_sql: &str,
    update_sql: &str,
    reencrypt: impl Fn(&CipherKeyRing, &str) -> Option<String>,
) -> i64
where
    Id: Default
        + Clone
        + Send
        + Sync
        + Unpin
        + std::fmt::Display
        + sqlx::Type<sqlx::Postgres>
        + for<'q> sqlx::Encode<'q, sqlx::Postgres>
        + for<'r> sqlx::Decode<'r, sqlx::Postgres>,
{
    let Some(ring) = slot.get() else {
        return 0;
    };
    if !ring.has_fallback() {
        return 0;
    }

    let query_sql = db.format_query(query_sql);
    let update_sql = db.format_query(update_sql);
    let mut last_id = Id::default();
    let mut migrated: i64 = 0;

    loop {
        let rows: Vec<(Id, String)> = match sqlx::query_as(&query_sql)
            .bind(last_id.clone())
            .bind(MIGRATE_BATCH_SIZE)
            .fetch_all(&db.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[{tag}] 扫描历史 fallback 密文失败: {e}");
                break;
            }
        };
        if rows.is_empty() {
            break;
        }
        let batch_len = rows.len() as i64;
        for (id, stored) in rows {
            last_id = id.clone();
            let Some(new_enc) = reencrypt(ring, &stored) else {
                continue;
            };
            match sqlx::query(&update_sql)
                .bind(&new_enc)
                .bind(id.clone())
                .bind(&stored)
                .execute(&db.pool)
                .await
            {
                Ok(res) if res.rows_affected() > 0 => migrated += 1,
                Ok(_) => {}
                Err(e) => tracing::warn!("[{tag}] 重加密更新 id={id} 失败: {e}"),
            }
        }
        if batch_len < MIGRATE_BATCH_SIZE {
            break;
        }
    }

    if migrated > 0 {
        tracing::info!("[{tag}] 已重加密 {migrated} 条历史密文");
    }
    migrated
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SALT: &[u8] = b"tokensbyte:test:keyring:v1:";

    #[test]
    fn keyring_precedence_and_readonly_fallback() {
        let jwt = "jwt-secret-0123456789";
        let enc = "enc-key-9876543210";
        let ovr = "override-secret-abcdef";

        // 1. 仅 jwt_secret 时不重复生成 fallback
        let jwt_only = CipherKeyRing::new(TEST_SALT, None, "", None, jwt);
        assert!(!jwt_only.has_fallback());
        let old_cipher = jwt_only
            .encrypt_b64("plain-secret", "测试加密失败")
            .unwrap();

        // 2. encryption_key 优先于 jwt_secret，并保留 jwt_secret 为只读 fallback
        let enc_ring = CipherKeyRing::new(TEST_SALT, None, enc, None, jwt);
        assert!(enc_ring.has_fallback());
        let (dec_old, used_fb) = enc_ring
            .decrypt_b64(&old_cipher, "测试", "decrypt err")
            .unwrap();
        assert_eq!(dec_old, "plain-secret");
        assert!(used_fb);

        // 新写入始终使用 primary（旧 jwt_only 无法解密）
        let new_cipher = enc_ring
            .encrypt_b64("plain-secret", "测试加密失败")
            .unwrap();
        assert!(jwt_only
            .decrypt_b64(&new_cipher, "测试", "decrypt err")
            .is_err());
        let (dec_new, used_fb2) = enc_ring
            .decrypt_b64(&new_cipher, "测试", "decrypt err")
            .unwrap();
        assert_eq!(dec_new, "plain-secret");
        assert!(!used_fb2);

        // 3. override_secret 优先于 encryption_key，仍保留 jwt_secret 只读 fallback
        let ovr_ring = CipherKeyRing::new(TEST_SALT, Some(ovr), enc, None, jwt);
        assert!(ovr_ring.has_fallback());
        assert_eq!(
            ovr_ring
                .decrypt_b64(&old_cipher, "测试", "decrypt err")
                .unwrap(),
            ("plain-secret".to_string(), true)
        );
        // encryption_key 加密的新密文不能被 override 解密，反之亦然（override 优先）
        let ovr_cipher = ovr_ring
            .encrypt_b64("plain-secret", "测试加密失败")
            .unwrap();
        assert!(enc_ring
            .decrypt_b64(&ovr_cipher, "测试", "decrypt err")
            .is_err());

        // 4. 半路切换新 ENCRYPTION_KEY 时，双槽位同时兼容 legacy_enc_key 与更早的 jwt_secret
        let rotated_ring = CipherKeyRing::new(TEST_SALT, None, "new-env-key", Some(enc), jwt);
        assert!(rotated_ring.has_fallback());
        assert_eq!(
            rotated_ring
                .decrypt_b64(&new_cipher, "测试", "decrypt err")
                .unwrap(),
            ("plain-secret".to_string(), true)
        );
        assert_eq!(
            rotated_ring
                .decrypt_b64(&old_cipher, "测试", "decrypt err")
                .unwrap(),
            ("plain-secret".to_string(), true)
        );

        // 5. 不相关密钥必须拒绝
        let wrong_ring = CipherKeyRing::new(TEST_SALT, None, "other-enc", None, "other-jwt");
        assert!(wrong_ring
            .decrypt_b64(&old_cipher, "测试", "decrypt err")
            .is_err());
    }
}
