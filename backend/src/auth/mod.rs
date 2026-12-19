/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fmt::Write as _;

pub mod contact;
pub(crate) mod keyring;
pub mod token_crypto;
pub mod totp;
pub mod upstream_crypto;

use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    pub sub: String, // user id
    pub username: String,
    pub role: String,
    pub exp: usize,
    /// 签发时间（秒）。旧 token 无此字段时按 0 处理，改过密码即失效
    #[serde(default)]
    pub iat: usize,
    /// 管理员后台「登录此用户」代入签发时记录管理员 user_id；普通登录为 None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imp_by: Option<String>,
    /// 团队创建者进入「查看成员」空间时锁定的团队 ID；普通登录与管理员代入为 None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_view_team_id: Option<i64>,
    /// 团队创建者进入「查看成员」空间时记录签发者（团队创建者）user_id
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_view_by: Option<String>,
    /// 管理端会话签发时绑定的后台安全入口路径指纹（HMAC-SHA256 前 32 位 hex）；
    /// 修改 `site_settings.admin_path` 后，所有历史管理端 JWT 与管理员代入 JWT 立即失配作废（无时间戳同秒竞态）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_entry_hash: Option<String>,
}

pub const DEFAULT_ADMIN_PATH: &str = "admin1688";

/// 规范化管理后台安全入口路径（去首尾空白与 `/`；空值回退默认 `admin1688`）
pub fn normalize_admin_path(raw: &str) -> &str {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        DEFAULT_ADMIN_PATH
    } else {
        trimmed
    }
}

/// 计算管理后台安全入口路径的密钥绑定指纹（HMAC-SHA256 前 16 字节 / 32 位小写 hex，防从 JWT 负载离线反推路径）
pub fn admin_entry_fingerprint(admin_path: &str, secret: &str) -> String {
    type HmacSha256 = Hmac<Sha256>;
    let normalized = normalize_admin_path(admin_path);
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(b"tokensbyte-admin-entry-v1:");
    mac.update(normalized.as_bytes());
    let digest = mac.finalize().into_bytes();
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        let _ = write!(&mut hex, "{:02x}", b);
    }
    hex
}

/// 常量时间比对 JWT 中携带的后台入口指纹与当前 `site_settings.admin_path`；缺失指纹的旧版管理员 JWT 一律拒绝
pub fn admin_entry_fingerprint_matches(
    claim_hash: Option<&str>,
    current_admin_path: &str,
    secret: &str,
) -> bool {
    let Some(provided) = claim_hash.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let expected = admin_entry_fingerprint(current_admin_path, secret);
    if provided.len() != expected.len() {
        return false;
    }
    provided
        .as_bytes()
        .iter()
        .zip(expected.as_bytes().iter())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

impl Claims {
    /// 返回当前会话是否为团队创建者「查看成员空间」只读视角：(team_id, owner_user_id)
    pub fn team_view_scope(&self) -> Option<(i64, &str)> {
        match (self.team_view_team_id, self.team_view_by.as_deref()) {
            (Some(team_id), Some(owner_id)) if team_id > 0 && !owner_id.is_empty() => {
                Some((team_id, owner_id))
            }
            _ => None,
        }
    }
}

pub const PASSWORD_MIN_CHARS: usize = 6;
pub const PASSWORD_MAX_CHARS: usize = 128;

/// 用户端设置密码（注册、找回、个人改密）统一长度规则
pub fn validate_password(password: &str) -> AppResult<()> {
    let n = password.chars().count();
    if n < PASSWORD_MIN_CHARS {
        return Err(AppError::BadRequest(format!(
            "密码长度至少为 {} 位",
            PASSWORD_MIN_CHARS
        )));
    }
    if n > PASSWORD_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "密码长度不能超过 {} 位",
            PASSWORD_MAX_CHARS
        )));
    }
    Ok(())
}

/// Hash a password using Argon2
pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("Password hashing failed: {}", e)))?;
    Ok(hash.to_string())
}

/// Verify a password against a hash
/// 支持两种哈希算法：
/// - bcrypt ($2y$, $2b$前缀) - 迁移用户使用
/// - Argon2 - 新用户使用
pub fn verify_password(password: &str, hash: &str) -> AppResult<bool> {
    // 判断是否为bcrypt哈希
    if hash.starts_with("$2y$") || hash.starts_with("$2b$") {
        Ok(bcrypt::verify(password, hash)
            .map_err(|e| AppError::Internal(format!("Bcrypt verify failed: {}", e)))?)
    } else {
        // 否则使用Argon2验证
        let parsed_hash = PasswordHash::new(hash)
            .map_err(|e| AppError::Internal(format!("Invalid hash: {}", e)))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_ok())
    }
}

/// Create a JWT token (admin 24h, regular user 7d)
pub fn create_token(user_id: &str, username: &str, role: &str, secret: &str) -> AppResult<String> {
    let (ttl, admin_entry_hash) = if role == "admin" {
        (
            chrono::Duration::hours(24),
            Some(admin_entry_fingerprint(DEFAULT_ADMIN_PATH, secret)),
        )
    } else {
        (chrono::Duration::days(7), None)
    };
    create_token_inner(
        user_id,
        username,
        role,
        None,
        None,
        None,
        admin_entry_hash,
        ttl,
        secret,
    )
}

/// 签发绑定当前后台安全入口 `admin_path` 的管理员 JWT（24 小时有效期）
pub fn create_admin_token(
    user_id: &str,
    username: &str,
    role: &str,
    admin_path: &str,
    secret: &str,
) -> AppResult<String> {
    let entry_hash = Some(admin_entry_fingerprint(admin_path, secret));
    create_token_inner(
        user_id,
        username,
        role,
        None,
        None,
        None,
        entry_hash,
        chrono::Duration::hours(24),
        secret,
    )
}

/// Create an admin-impersonation JWT token bound to the issuing admin user id (test helper)
#[cfg(test)]
pub fn create_impersonate_token(
    user_id: &str,
    username: &str,
    role: &str,
    admin_user_id: &str,
    secret: &str,
) -> AppResult<String> {
    let default_hash = admin_entry_fingerprint(DEFAULT_ADMIN_PATH, secret);
    create_impersonate_token_with_entry(
        user_id,
        username,
        role,
        admin_user_id,
        Some(default_hash.as_str()),
        secret,
    )
}

/// 签发绑定当前后台安全入口指纹的管理员代入 JWT（后台安全地址变更时同步失效）
pub fn create_impersonate_token_with_entry(
    user_id: &str,
    username: &str,
    role: &str,
    admin_user_id: &str,
    admin_entry_hash: Option<&str>,
    secret: &str,
) -> AppResult<String> {
    create_token_inner(
        user_id,
        username,
        role,
        Some(admin_user_id),
        None,
        None,
        admin_entry_hash.map(str::to_string),
        chrono::Duration::days(7),
        secret,
    )
}

/// Create a team-owner read-only member-view JWT token strictly locked to `team_id`
pub fn create_team_member_view_token(
    member_user_id: &str,
    member_username: &str,
    member_role: &str,
    team_id: i64,
    owner_user_id: &str,
    secret: &str,
) -> AppResult<String> {
    create_token_inner(
        member_user_id,
        member_username,
        member_role,
        None,
        Some(team_id),
        Some(owner_user_id),
        None,
        chrono::Duration::hours(12),
        secret,
    )
}

#[allow(clippy::too_many_arguments)]
fn create_token_inner(
    user_id: &str,
    username: &str,
    role: &str,
    imp_by: Option<&str>,
    team_view_team_id: Option<i64>,
    team_view_by: Option<&str>,
    admin_entry_hash: Option<String>,
    ttl: chrono::Duration,
    secret: &str,
) -> AppResult<String> {
    let now = chrono::Utc::now();
    let expiration = now
        .checked_add_signed(ttl)
        .expect("valid timestamp")
        .timestamp() as usize;

    let claims = Claims {
        sub: user_id.to_string(),
        username: username.to_string(),
        role: role.to_string(),
        exp: expiration,
        iat: now.timestamp() as usize,
        imp_by: imp_by.map(str::to_string),
        team_view_team_id,
        team_view_by: team_view_by.map(str::to_string),
        admin_entry_hash,
    };

    let key = EncodingKey::from_secret(secret.as_bytes())
        .map_err(|e| AppError::Internal(format!("JWT key invalid: {}", e)))?;
    encode(&Header::default(), &claims, &key)
        .map_err(|e| AppError::Internal(format!("JWT creation failed: {}", e)))
}

/// Validate a JWT token
pub fn validate_token(token: &str, secret: &str) -> AppResult<Claims> {
    let key = DecodingKey::from_secret(secret.as_bytes()).map_err(|_| AppError::Unauthorized)?;
    decode::<Claims>(token, &key, &Validation::default())
        .map(|data| data.claims)
        .map_err(|_| AppError::Unauthorized)
}

/// 生成高随机性 API 令牌密钥（随机大小写字母开头 + 随机长度 40..=64 + 随机分段格式，防流量特征识别）
pub fn generate_api_key() -> String {
    use rand::Rng;
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    const BLOCKED_PREFIXES: &[&str] = &["sk", "pk", "ak", "rk", "tk", "ai", "gh"];

    let mut rng = OsRng;
    let total_len: usize = rng.gen_range(40..=64);
    let head_letters: usize = rng.gen_range(2..=5);

    let mut buf = Vec::with_capacity(total_len);
    loop {
        buf.clear();
        for _ in 0..head_letters {
            buf.push(LETTERS[rng.gen_range(0..LETTERS.len())]);
        }
        let head_lower = String::from_utf8_lossy(&buf[..2]).to_ascii_lowercase();
        if !BLOCKED_PREFIXES.contains(&head_lower.as_str()) {
            break;
        }
    }

    for _ in head_letters..total_len {
        buf.push(ALNUM[rng.gen_range(0..ALNUM.len())]);
    }

    // 随机结构形态：0=纯字母数字无分隔，1=随机位置单连接符，2=随机位置双连接符
    let style: u8 = rng.gen_range(0..3);
    let sep = if rng.gen_bool(0.5) { b'-' } else { b'_' };
    if style == 1 {
        let pos = rng.gen_range(head_letters.max(3)..=(total_len - 6));
        buf[pos] = sep;
    } else if style == 2 {
        let pos1 = rng.gen_range(head_letters.max(3)..=14);
        let pos2 = rng.gen_range((pos1 + 6)..=(total_len - 6));
        let sep2 = if rng.gen_bool(0.5) {
            sep
        } else if sep == b'-' {
            b'_'
        } else {
            b'-'
        };
        buf[pos1] = sep;
        buf[pos2] = sep2;
    }

    // 保底确保同时包含大写字母、小写字母与数字（尾部索引 > total_len - 6 绝不覆盖连接符与头部字母）
    if !buf.iter().any(|b| b.is_ascii_uppercase()) {
        buf[total_len - 3] = b'A' + rng.gen_range(0..26);
    }
    if !buf.iter().any(|b| b.is_ascii_lowercase()) {
        buf[total_len - 2] = b'a' + rng.gen_range(0..26);
    }
    if !buf.iter().any(|b| b.is_ascii_digit()) {
        buf[total_len - 1] = b'0' + rng.gen_range(0..10);
    }

    String::from_utf8(buf).expect("valid ascii api key")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn generate_api_key_has_random_prefix_length_and_format() {
        let mut keys = HashSet::new();
        let mut lengths = HashSet::new();
        let mut prefixes = HashSet::new();
        let mut has_plain = false;
        let mut has_separated = false;

        for _ in 0..100 {
            let key = generate_api_key();
            let len = key.len();
            assert!(
                (40..=64).contains(&len),
                "unexpected key length {len}: {key}"
            );
            let mut chars = key.chars();
            let c0 = chars.next().unwrap();
            let c1 = chars.next().unwrap();
            assert!(c0.is_ascii_alphabetic() && c1.is_ascii_alphabetic());
            let lower = key.to_ascii_lowercase();
            assert!(!lower.starts_with("sk-") && !lower.starts_with("sk_"));
            assert!(key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            assert!(key.chars().any(|c| c.is_ascii_uppercase()));
            assert!(key.chars().any(|c| c.is_ascii_lowercase()));
            assert!(key.chars().any(|c| c.is_ascii_digit()));

            if key.contains('-') || key.contains('_') {
                has_separated = true;
            } else {
                has_plain = true;
            }
            lengths.insert(len);
            prefixes.insert(key[..3].to_string());
            keys.insert(key);
        }

        assert_eq!(keys.len(), 100);
        assert!(lengths.len() > 10, "lengths should vary randomly");
        assert!(prefixes.len() > 50, "leading letters should vary randomly");
        assert!(has_plain && has_separated, "formats should vary randomly");
    }

    #[test]
    fn impersonate_token_carries_imp_by_while_normal_token_omits_it() {
        let secret = "test-jwt-secret-key";
        let normal = create_token("u_1", "alice", "user", secret).unwrap();
        let normal_claims = validate_token(&normal, secret).unwrap();
        assert_eq!(normal_claims.sub, "u_1");
        assert!(normal_claims.imp_by.is_none());

        let imp = create_impersonate_token("u_1", "alice", "user", "admin_1", secret).unwrap();
        let imp_claims = validate_token(&imp, secret).unwrap();
        assert_eq!(imp_claims.sub, "u_1");
        assert_eq!(imp_claims.imp_by.as_deref(), Some("admin_1"));
        assert!(imp_claims.team_view_scope().is_none());

        let tv = create_team_member_view_token("u_2", "bob", "user", 42, "owner_1", secret).unwrap();
        let tv_claims = validate_token(&tv, secret).unwrap();
        assert_eq!(tv_claims.sub, "u_2");
        assert!(tv_claims.imp_by.is_none());
        assert_eq!(tv_claims.team_view_scope(), Some((42, "owner_1")));
    }

    #[test]
    fn create_token_enforces_24h_ttl_for_admin_and_7d_for_user() {
        let secret = "test-jwt-secret-key";
        let admin_tok = create_token("a_1", "root", "admin", secret).unwrap();
        let admin_claims = validate_token(&admin_tok, secret).unwrap();
        assert_eq!(admin_claims.exp - admin_claims.iat, 24 * 3600);

        let user_tok = create_token("u_1", "alice", "user", secret).unwrap();
        let user_claims = validate_token(&user_tok, secret).unwrap();
        assert_eq!(user_claims.exp - user_claims.iat, 7 * 24 * 3600);
        assert!(user_claims.admin_entry_hash.is_none());
    }

    #[test]
    fn admin_token_binds_entry_fingerprint_and_rejects_path_change_or_missing_hash() {
        let secret = "test-jwt-secret-key";
        let tok = create_admin_token("a_1", "root", "admin", "/ops-portal/", secret).unwrap();
        let claims = validate_token(&tok, secret).unwrap();
        assert!(admin_entry_fingerprint_matches(
            claims.admin_entry_hash.as_deref(),
            "ops-portal",
            secret,
        ));
        // 修改安全地址后，旧指纹立即失配
        assert!(!admin_entry_fingerprint_matches(
            claims.admin_entry_hash.as_deref(),
            "new-secret-portal",
            secret,
        ));
        // 缺失指纹的旧版管理员 JWT 一律拒绝
        assert!(!admin_entry_fingerprint_matches(None, "ops-portal", secret));
        assert!(!admin_entry_fingerprint_matches(
            None,
            DEFAULT_ADMIN_PATH,
            secret,
        ));
        // 指纹不泄露原始路径明文
        assert!(!claims
            .admin_entry_hash
            .as_deref()
            .unwrap()
            .contains("ops-portal"));
    }
}
