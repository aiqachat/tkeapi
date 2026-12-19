/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use dashmap::DashMap;
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, Rng, RngCore};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::keyring::{migrate_fallback_column, with_ring, CipherKeyRing, ENC_PREFIX};
use crate::error::{AppError, AppResult};

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const TOTP_PERIOD_SECS: u64 = 30;
const TOTP_SETUP_TTL_SECS: u64 = 600;
const TOTP_TICKET_TTL_SECS: u64 = 300;
const DEFAULT_TOTP_SUDO_WINDOW_SECS: u64 = 15 * 60;
pub const MAX_TOTP_TICKET_ATTEMPTS: i64 = 5;
pub const BACKUP_CODES_COUNT: usize = 8;

/// 可动态调整的 2FA / 高危密码验证通过后免验时长（秒，默认 15 分钟）
static TOTP_SUDO_WINDOW_SECS: AtomicU64 = AtomicU64::new(DEFAULT_TOTP_SUDO_WINDOW_SECS);

/// 待完成绑定的临时 TOTP 密钥池：user_id -> (plain_base32_secret, expires_at)
static PENDING_TOTP_SETUPS: LazyLock<DashMap<String, (String, Instant)>> =
    LazyLock::new(DashMap::new);

/// 已使用过的 TOTP 时间步长防重放表：user_id -> (last_matched_step, expires_at)
static USED_TOTP_STEPS: LazyLock<DashMap<String, (u64, Instant)>> = LazyLock::new(DashMap::new);

/// Sudo 提权免验窗口授信时刻表：user_id -> granted_at (Instant)
static TOTP_SUDO_SESSIONS: LazyLock<DashMap<String, Instant>> =
    LazyLock::new(DashMap::new);

/// 邮箱/短信查看 API 密钥明文专用免验窗口（独立隔离，绝不提升为全局 TOTP/管理员 Sudo）
static TOKEN_CONTACT_SUDO_SESSIONS: LazyLock<DashMap<String, Instant>> =
    LazyLock::new(DashMap::new);

#[derive(Debug, Clone)]
pub struct PendingTotpLogin {
    pub user_id: String,
    pub uid: String,
    pub username: String,
    pub is_admin_portal: bool,
    pub attempts: i64,
    pub expires_at: Instant,
}

/// 待完成二次验证的登录票据池：totp_ticket -> PendingTotpLogin
static PENDING_TOTP_LOGINS: LazyLock<DashMap<String, PendingTotpLogin>> =
    LazyLock::new(DashMap::new);

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// 标准 RFC 4648 Base32 编码（无 `=` 填充）
pub fn base32_encode(data: &[u8]) -> String {
    if data.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity((data.len() * 8 + 4) / 5);
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    for &byte in data {
        buffer = (buffer << 8) | u32::from(byte);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1f) as usize;
            out.push(BASE32_ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1f) as usize;
        out.push(BASE32_ALPHABET[idx] as char);
    }
    out
}

/// 标准 RFC 4648 Base32 解码（忽略大小写、空格、连字符与尾部 `=`）
pub fn base32_decode(encoded: &str) -> Option<Vec<u8>> {
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    let mut out = Vec::with_capacity(encoded.len() * 5 / 8);

    for ch in encoded.chars() {
        if ch == '=' || ch == ' ' || ch == '-' {
            continue;
        }
        let val: u8 = match ch.to_ascii_uppercase() {
            'A'..='Z' => (ch.to_ascii_uppercase() as u8) - b'A',
            '2'..='7' => (ch as u8) - b'2' + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | u32::from(val);
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xff) as u8);
        }
    }
    Some(out)
}

/// 生成 160-bit (20 字节) 随机种子并编码为 32 位 Base32 密钥
pub fn generate_totp_secret() -> String {
    let mut bytes = [0u8; 20];
    OsRng.fill_bytes(&mut bytes);
    base32_encode(&bytes)
}

/// 构造包含用户 UID 的标准 `otpauth://totp/...` URI 与显示账户名
pub fn build_otpauth_url(
    site_name: &str,
    username: &str,
    uid: &str,
    secret: &str,
) -> (String, String) {
    let raw_issuer = site_name.trim();
    let issuer = if raw_issuer.is_empty() {
        "TokensByte".to_string()
    } else {
        raw_issuer.replace(':', "-")
    };
    let clean_user = username.trim().replace(':', "-");
    let account_name = format!("{} (UID:{})", clean_user, uid.trim());
    let display_label = format!("{}:{}", issuer, account_name);

    let encoded_issuer = urlencoding::encode(&issuer);
    let encoded_account = urlencoding::encode(&account_name);
    let otpauth_url = format!(
        "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm=SHA1&digits=6&period=30",
        encoded_issuer, encoded_account, secret, encoded_issuer
    );
    (otpauth_url, display_label)
}

/// 按指定时间步长计算 6 位 TOTP 数值（RFC 6238 / RFC 4226 HMAC-SHA1）
pub fn compute_totp_at_step(secret_bytes: &[u8], step: u64) -> u32 {
    type HmacSha1 = Hmac<Sha1>;
    let mut mac = <HmacSha1 as Mac>::new_from_slice(secret_bytes).expect("HMAC accepts any key length");
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[19] & 0x0f) as usize;
    let binary = (u32::from(hash[offset] & 0x7f) << 24)
        | (u32::from(hash[offset + 1]) << 16)
        | (u32::from(hash[offset + 2]) << 8)
        | u32::from(hash[offset + 3]);
    binary % 1_000_000
}

/// 校验 6 位 TOTP 动态码（允许 ±1 时间步长即前后 30 秒容差，并防止同一时间步长重放）
pub fn verify_totp_code(
    user_id: &str,
    secret_base32: &str,
    input_code: &str,
    now_unix: u64,
) -> bool {
    let clean: String = input_code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if clean.len() != 6 || !clean.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let Ok(code_num) = clean.parse::<u32>() else {
        return false;
    };
    let Some(secret_bytes) = base32_decode(secret_base32) else {
        return false;
    };
    if secret_bytes.is_empty() {
        return false;
    }

    let current_step = now_unix / TOTP_PERIOD_SECS;
    let candidate_steps = [
        current_step.saturating_sub(1),
        current_step,
        current_step.saturating_add(1),
    ];

    let mut matched_step: Option<u64> = None;
    for &step in &candidate_steps {
        if compute_totp_at_step(&secret_bytes, step) == code_num {
            matched_step = Some(step);
            break;
        }
    }

    let Some(step) = matched_step else {
        return false;
    };

    if !user_id.is_empty() {
        let now = Instant::now();
        if USED_TOTP_STEPS.len() > 4096 {
            USED_TOTP_STEPS.retain(|_, (_, exp)| *exp > now);
        }
        let ttl = Duration::from_secs(TOTP_PERIOD_SECS * 4);
        match USED_TOTP_STEPS.entry(user_id.to_string()) {
            dashmap::mapref::entry::Entry::Occupied(mut occ) => {
                let (last_step, exp) = *occ.get();
                if exp > now && step <= last_step {
                    return false;
                }
                occ.insert((step, now + ttl));
            }
            dashmap::mapref::entry::Entry::Vacant(vac) => {
                vac.insert((step, now + ttl));
            }
        }
    }

    true
}

const TOTP_DOMAIN_SALT: &[u8] = b"tokensbyte-totp-aes-gcm-v1:";
static TOTP_CIPHER_KEYS: OnceLock<CipherKeyRing> = OnceLock::new();

/// 进程启动时初始化 2FA TOTP 密钥加密环（默认绑定 `ENCRYPTION_KEY`，保留历史自动密钥与 `jwt_secret` 为只读 fallback）。
pub fn init_totp_cipher_key(
    encryption_key: &str,
    legacy_enc_key: Option<&str>,
    jwt_secret: &str,
) {
    let _ = TOTP_CIPHER_KEYS.set(CipherKeyRing::from_env_override(
        TOTP_DOMAIN_SALT,
        None,
        encryption_key,
        legacy_enc_key,
        jwt_secret,
    ));
}

fn encrypt_totp_with_ring(plain_secret: &str, ring: &CipherKeyRing) -> AppResult<String> {
    let (nonce_bytes, ciphertext) =
        ring.encrypt_raw(plain_secret.trim().as_bytes(), "TOTP secret encrypt failed")?;
    Ok(format!(
        "{}{}:{}",
        ENC_PREFIX,
        hex::encode(nonce_bytes),
        hex::encode(ciphertext)
    ))
}

fn decrypt_totp_with_ring(stored: &str, ring: &CipherKeyRing) -> AppResult<(String, bool)> {
    let trimmed = stored.trim();
    let Some(rest) = trimmed.strip_prefix(ENC_PREFIX) else {
        return Ok((trimmed.to_string(), false));
    };
    let Some((nonce_hex, cipher_hex)) = rest.split_once(':') else {
        return Err(AppError::Internal(
            "Invalid encrypted TOTP secret format".into(),
        ));
    };
    let nonce_bytes = hex::decode(nonce_hex)
        .map_err(|_| AppError::Internal("Invalid TOTP secret nonce".into()))?;
    if nonce_bytes.len() != 12 {
        return Err(AppError::Internal(
            "Invalid TOTP secret nonce length".into(),
        ));
    }
    let ciphertext = hex::decode(cipher_hex)
        .map_err(|_| AppError::Internal("Invalid TOTP secret ciphertext".into()))?;
    let (plain_bytes, used_fallback) = ring
        .decrypt_raw(&nonce_bytes, &ciphertext)
        .ok_or_else(|| AppError::Internal("TOTP secret decrypt failed".into()))?;
    let plain = String::from_utf8(plain_bytes)
        .map_err(|_| AppError::Internal("TOTP secret utf8 decode failed".into()))?;
    Ok((plain, used_fallback))
}

/// 使用 AES-256-GCM 加密 TOTP Base32 密钥后落库（防数据库只读泄露）
pub fn encrypt_totp_secret(plain_secret: &str, jwt_secret: &str) -> AppResult<String> {
    with_ring(&TOTP_CIPHER_KEYS, TOTP_DOMAIN_SALT, None, jwt_secret, |ring| {
        encrypt_totp_with_ring(plain_secret, ring)
    })
}

/// 解密数据库中存储的 TOTP 密钥（兼容 `enc:v1:` 密文与明文回退）
pub fn decrypt_totp_secret(stored: &str, jwt_secret: &str) -> AppResult<String> {
    with_ring(&TOTP_CIPHER_KEYS, TOTP_DOMAIN_SALT, None, jwt_secret, |ring| {
        decrypt_totp_with_ring(stored, ring).map(|(plain, _)| plain)
    })
}

/// 启动阶段平滑升级：将仅能由只读 `fallback`（`jwt_secret`）解密的存量 `users.totp_secret`
/// 用当前 `primary` 主密钥原地 CAS 重加密（`users.id` 为 TEXT UUID，不改 `updated_at`）。
pub async fn migrate_fallback_totp_secrets(db: &crate::db::Database) {
    migrate_fallback_column::<String>(
        db,
        &TOTP_CIPHER_KEYS,
        "TotpCrypto",
        "SELECT id, totp_secret FROM users \
         WHERE id > ? AND totp_secret IS NOT NULL AND totp_secret LIKE 'enc:v1:%' \
         ORDER BY id ASC LIMIT ?",
        "UPDATE users SET totp_secret = ? WHERE id = ? AND totp_secret = ?",
        |ring, stored| {
            let Ok((plain, true)) = decrypt_totp_with_ring(stored, ring) else {
                return None;
            };
            (!plain.trim().is_empty())
                .then(|| encrypt_totp_with_ring(&plain, ring).ok())
                .flatten()
        },
    )
    .await;
}

fn normalize_backup_code(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn hash_backup_code(normalized: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"tokensbyte-totp-backup-v1:");
    hasher.update(normalized.as_bytes());
    hex::encode(hasher.finalize())
}

/// 生成 8 组一次性备用恢复码（格式 `xxxx-xxxx`），返回 `(明文列表, SHA-256 哈希 JSON 数组字符串)`
pub fn generate_backup_codes() -> (Vec<String>, String) {
    const HEX_CHARS: &[u8; 16] = b"0123456789abcdef";
    let mut rng = OsRng;
    let mut plain_codes = Vec::with_capacity(BACKUP_CODES_COUNT);
    let mut hashed_codes = Vec::with_capacity(BACKUP_CODES_COUNT);

    while plain_codes.len() < BACKUP_CODES_COUNT {
        let mut part1 = String::with_capacity(5);
        let mut part2 = String::with_capacity(5);
        for _ in 0..5 {
            part1.push(HEX_CHARS[rng.gen_range(0..16)] as char);
            part2.push(HEX_CHARS[rng.gen_range(0..16)] as char);
        }
        let formatted = format!("{}-{}", part1, part2);
        if !plain_codes.contains(&formatted) {
            let norm = normalize_backup_code(&formatted);
            hashed_codes.push(hash_backup_code(&norm));
            plain_codes.push(formatted);
        }
    }

    let json = serde_json::to_string(&hashed_codes).unwrap_or_else(|_| "[]".to_string());
    (plain_codes, json)
}

/// 统计当前剩余可用恢复码数量
#[allow(dead_code)]
pub fn count_remaining_backup_codes(hashed_json: Option<&str>) -> i64 {
    let Some(raw) = hashed_json.map(str::trim).filter(|s| !s.is_empty()) else {
        return 0;
    };
    serde_json::from_str::<Vec<String>>(raw)
        .map(|v| v.len() as i64)
        .unwrap_or(0)
}

/// 校验并一次性核销备用恢复码；若命中则返回剔除该恢复码后的新 JSON 字符串
pub fn verify_and_consume_backup_code(hashed_json: &str, input_code: &str) -> Option<String> {
    let norm = normalize_backup_code(input_code);
    if norm.len() < 8 || norm.len() > 16 {
        return None;
    }
    let mut list: Vec<String> = serde_json::from_str(hashed_json).ok()?;
    if list.is_empty() {
        return None;
    }
    let target_hash = hash_backup_code(&norm);
    let mut matched_idx: Option<usize> = None;
    for (idx, stored_hash) in list.iter().enumerate() {
        if stored_hash.len() == target_hash.len()
            && stored_hash
                .as_bytes()
                .iter()
                .zip(target_hash.as_bytes().iter())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
        {
            matched_idx = Some(idx);
        }
    }
    let idx = matched_idx?;
    list.remove(idx);
    serde_json::to_string(&list).ok()
}

/// 暂存用户待绑定的 TOTP 密钥（10 分钟有效）
pub fn store_pending_totp_setup(user_id: &str, secret: String) {
    let now = Instant::now();
    if PENDING_TOTP_SETUPS.len() > 2048 {
        PENDING_TOTP_SETUPS.retain(|_, (_, exp)| *exp > now);
    }
    PENDING_TOTP_SETUPS.insert(
        user_id.to_string(),
        (secret, now + Duration::from_secs(TOTP_SETUP_TTL_SECS)),
    );
}

/// 读取用户待绑定的 TOTP 密钥（未过期时返回）
pub fn get_pending_totp_setup(user_id: &str) -> Option<String> {
    let now = Instant::now();
    let entry = PENDING_TOTP_SETUPS.get(user_id)?;
    if entry.1 <= now {
        drop(entry);
        PENDING_TOTP_SETUPS.remove(user_id);
        return None;
    }
    Some(entry.0.clone())
}

/// 移除用户待绑定的临时 TOTP 密钥
pub fn remove_pending_totp_setup(user_id: &str) {
    PENDING_TOTP_SETUPS.remove(user_id);
}

/// 签发登录二次验证短期票据（5 分钟有效）
pub fn issue_totp_login_ticket(
    user_id: &str,
    uid: &str,
    username: &str,
    is_admin_portal: bool,
) -> String {
    let now = Instant::now();
    if PENDING_TOTP_LOGINS.len() > 4096 {
        PENDING_TOTP_LOGINS.retain(|_, v| v.expires_at > now);
    }
    let ticket = format!(
        "totp_{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    PENDING_TOTP_LOGINS.insert(
        ticket.clone(),
        PendingTotpLogin {
            user_id: user_id.to_string(),
            uid: uid.to_string(),
            username: username.to_string(),
            is_admin_portal,
            attempts: 0,
            expires_at: now + Duration::from_secs(TOTP_TICKET_TTL_SECS),
        },
    );
    ticket
}

/// 读取登录二次验证票据（测试辅助）
#[cfg(test)]
pub fn peek_totp_login_ticket(ticket: &str) -> Option<PendingTotpLogin> {
    let now = Instant::now();
    let entry = PENDING_TOTP_LOGINS.get(ticket)?;
    if entry.expires_at <= now {
        drop(entry);
        PENDING_TOTP_LOGINS.remove(ticket);
        return None;
    }
    Some(entry.clone())
}

/// 原子预占一次登录二次验证票据尝试机会（防止并发竞态暴力破解）。
/// 返回 `(票据快照, 本次失败后是否已达上限)`；已过期或已达尝试上限时返回 `None`。
pub fn reserve_totp_ticket_attempt(ticket: &str) -> Option<(PendingTotpLogin, bool)> {
    let now = Instant::now();
    let mut entry = PENDING_TOTP_LOGINS.get_mut(ticket)?;
    if entry.expires_at <= now {
        drop(entry);
        PENDING_TOTP_LOGINS.remove(ticket);
        return None;
    }
    if entry.attempts >= MAX_TOTP_TICKET_ATTEMPTS {
        return None;
    }
    entry.attempts += 1;
    let exhausted = entry.attempts >= MAX_TOTP_TICKET_ATTEMPTS;
    Some((entry.clone(), exhausted))
}

/// 消费并销毁登录二次验证票据
pub fn consume_totp_login_ticket(ticket: &str) -> Option<PendingTotpLogin> {
    let (_, login) = PENDING_TOTP_LOGINS.remove(ticket)?;
    if login.expires_at <= Instant::now() {
        return None;
    }
    Some(login)
}

/// 撤销所有在途的管理端 2FA 登录挑战票据（不影响用户端登录票据）
pub fn revoke_all_admin_totp_login_tickets() {
    PENDING_TOTP_LOGINS.retain(|_, pending| !pending.is_admin_portal);
}

/// 同步站点配置的 Sudo 免重复验证时长（分钟，0..=1440；设为 0 时立即清空全部在途免验会话）
pub fn set_totp_sudo_window_minutes(minutes: i64) {
    let secs = (minutes.clamp(0, 1440) as u64) * 60;
    let prev = TOTP_SUDO_WINDOW_SECS.swap(secs, Ordering::Relaxed);
    if secs == 0 && prev != 0 {
        TOTP_SUDO_SESSIONS.clear();
        TOKEN_CONTACT_SUDO_SESSIONS.clear();
    }
}

fn grant_sudo_in(store: &DashMap<String, Instant>, user_id: &str) {
    let uid = user_id.trim();
    if uid.is_empty() {
        return;
    }
    let win_secs = TOTP_SUDO_WINDOW_SECS.load(Ordering::Relaxed);
    if win_secs == 0 {
        store.remove(uid);
        return;
    }
    let now = Instant::now();
    let max_age = Duration::from_secs(win_secs);
    if store.len() > 4096 {
        store.retain(|_, granted_at| now.saturating_duration_since(*granted_at) < max_age);
    }
    store.insert(uid.to_string(), now);
}

fn is_in_sudo_in(store: &DashMap<String, Instant>, user_id: &str) -> bool {
    let uid = user_id.trim();
    if uid.is_empty() {
        return false;
    }
    let win_secs = TOTP_SUDO_WINDOW_SECS.load(Ordering::Relaxed);
    if win_secs == 0 {
        return false;
    }
    let max_age = Duration::from_secs(win_secs);
    if let Some(entry) = store.get(uid) {
        if entry.elapsed() < max_age {
            return true;
        }
        drop(entry);
        store.remove(uid);
    }
    false
}

/// 为指定用户激活或刷新 Sudo 提权免验窗口（登录通过、绑码完成或敏感操作核验通过后调用）
pub fn grant_totp_sudo_session(user_id: &str) {
    grant_sudo_in(&TOTP_SUDO_SESSIONS, user_id);
}

/// 检查用户当前是否处于 Sudo 提权免验窗口内（0 查库，实时响应免验时长调高/调低）
pub fn is_in_totp_sudo_session(user_id: &str) -> bool {
    is_in_sudo_in(&TOTP_SUDO_SESSIONS, user_id)
}

/// 激活或刷新邮箱/短信取密专用免验窗口（仅限 API 密钥明文查看，绝不放行管理员取密与全局 2FA 受控动作）
pub fn grant_token_contact_sudo_session(user_id: &str) {
    grant_sudo_in(&TOKEN_CONTACT_SUDO_SESSIONS, user_id);
}

/// 检查用户当前是否处于邮箱/短信取密专用免验窗口内
pub fn is_in_token_contact_sudo_session(user_id: &str) -> bool {
    is_in_sudo_in(&TOKEN_CONTACT_SUDO_SESSIONS, user_id)
}

/// 撤销用户的 Sudo 提权与取密免验窗口（如登出、修改密码、解绑 2FA 时）
pub fn revoke_totp_sudo_session(user_id: &str) {
    let uid = user_id.trim();
    if !uid.is_empty() {
        TOTP_SUDO_SESSIONS.remove(uid);
        TOKEN_CONTACT_SUDO_SESSIONS.remove(uid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_roundtrip_and_formatting_tolerance() {
        let raw = b"12345678901234567890";
        let encoded = base32_encode(raw);
        assert_eq!(encoded, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(base32_decode(&encoded).as_deref(), Some(&raw[..]));
        // 支持小写、空格与连字符容错
        assert_eq!(
            base32_decode("gezd-gnbv gy3t-qojq gezd-gnbv gy3t-qojq").as_deref(),
            Some(&raw[..])
        );
    }

    #[test]
    fn rfc6238_sha1_standard_vector_and_drift_window() {
        // RFC 6238 Appendix B SHA1 Seed: "12345678901234567890" -> Base32 "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let secret_bytes = base32_decode(secret).unwrap();

        // T = 59s -> step = 1 -> 287082
        assert_eq!(compute_totp_at_step(&secret_bytes, 1), 287_082);
        assert!(verify_totp_code("", secret, "287082", 59));
        // 兼容空格与连字符容错输入（例如 "287 082" 或 "287-082"）
        assert!(verify_totp_code("", secret, "287 082", 59));
        assert!(verify_totp_code("", secret, "287-082", 59));
        // ±1 步长容差：在 T = 89s (step = 2) 时，step = 1 的验证码仍在 -1 容差窗口内
        assert!(verify_totp_code("", secret, "287082", 89));
        // 超出 ±1 步长（T = 120s, step = 4）：拒绝
        assert!(!verify_totp_code("", secret, "287082", 120));
    }

    #[test]
    fn anti_replay_blocks_duplicate_code_in_same_step() {
        let secret = generate_totp_secret();
        let secret_bytes = base32_decode(&secret).unwrap();
        let now = 1_700_000_000u64;
        let step = now / 30;
        let code = format!("{:06}", compute_totp_at_step(&secret_bytes, step));
        let user_id = "test_replay_user_1";

        assert!(verify_totp_code(user_id, &secret, &code, now));
        // 同一时间窗口内再次提交相同动态码必须拦截
        assert!(!verify_totp_code(user_id, &secret, &code, now + 5));
        // 下一个时间步长的新动态码允许通过
        let next_code = format!("{:06}", compute_totp_at_step(&secret_bytes, step + 1));
        assert!(verify_totp_code(user_id, &secret, &next_code, now + 30));
    }

    #[test]
    fn aes_gcm_encrypt_and_decrypt_totp_secret() {
        let secret = generate_totp_secret();
        let jwt_secret = "unit_test_jwt_secret_key";
        let encrypted = encrypt_totp_secret(&secret, jwt_secret).unwrap();
        assert!(encrypted.starts_with("enc:v1:"));
        assert!(!encrypted.contains(&secret));
        let decrypted = decrypt_totp_secret(&encrypted, jwt_secret).unwrap();
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn backup_codes_generate_and_consume_once() {
        let (plain, hashed_json) = generate_backup_codes();
        assert_eq!(plain.len(), BACKUP_CODES_COUNT);
        assert_eq!(
            count_remaining_backup_codes(Some(&hashed_json)),
            BACKUP_CODES_COUNT as i64
        );

        let first = &plain[0];
        // 支持大写与不带连字符输入
        let upper_no_dash = first.replace('-', "").to_ascii_uppercase();
        let updated_json = verify_and_consume_backup_code(&hashed_json, &upper_no_dash)
            .expect("first consume should succeed");
        assert_eq!(
            count_remaining_backup_codes(Some(&updated_json)),
            (BACKUP_CODES_COUNT - 1) as i64
        );
        // 同一恢复码二次使用必须拒绝
        assert!(verify_and_consume_backup_code(&updated_json, first).is_none());
    }

    #[test]
    fn totp_three_state_semantic_contracts() {
        // 0 = 未绑定，1 = 已启用，2 = 已停用（保留密钥）
        let totp_state_unbound: i64 = 0;
        let totp_state_enabled: i64 = 1;
        let totp_state_paused: i64 = 2;

        // 仅在已启用状态 (1) 下需要执行 2FA 登录与敏感操作拦截
        assert_ne!(totp_state_unbound, 1);
        assert_eq!(totp_state_enabled, 1);
        assert_ne!(totp_state_paused, 1);
    }

    #[test]
    fn totp_sudo_session_lifecycle() {
        let user_id = "test_user_sudo_1001";
        set_totp_sudo_window_minutes(15);
        // 初始无 session
        assert!(!is_in_totp_sudo_session(user_id));

        // 授予 session
        grant_totp_sudo_session(user_id);
        assert!(is_in_totp_sudo_session(user_id));

        // 撤销 session
        revoke_totp_sudo_session(user_id);
        assert!(!is_in_totp_sudo_session(user_id));

        // 验证动态免验时长：0 分钟立即拒绝与清除，恢复后可重新授信
        grant_totp_sudo_session(user_id);
        assert!(is_in_totp_sudo_session(user_id));
        set_totp_sudo_window_minutes(0);
        assert!(!is_in_totp_sudo_session(user_id));
        set_totp_sudo_window_minutes(15);
        assert!(!is_in_totp_sudo_session(user_id));
        grant_totp_sudo_session(user_id);
        assert!(is_in_totp_sudo_session(user_id));
        revoke_totp_sudo_session(user_id);
    }

    #[test]
    fn totp_policy_and_enforced_actions() {
        use crate::models::settings::LoginSettings;

        let mut settings = LoginSettings {
            enable_totp: true,
            totp_policy: "enforce".to_string(),
            totp_enforced_actions: vec!["login".to_string(), "manage_tokens".to_string()],
            ..Default::default()
        };

        assert!(settings.is_totp_enforce_mode());
        assert!(!settings.is_totp_recommend_mode());
        assert!(settings.is_totp_action_enforced("login"));
        assert!(settings.is_totp_action_enforced("manage_tokens"));
        assert!(!settings.is_totp_action_enforced("change_password"));

        // 关闭总开关后，所有节点都不生效
        settings.enable_totp = false;
        assert!(!settings.is_totp_enforce_mode());
        assert!(!settings.is_totp_action_enforced("login"));
    }

    #[test]
    fn hex_totp_keyring_fallback_and_primary_upgrade() {
        let jwt = "legacy_jwt_secret_123";
        let enc = "dedicated_enc_key_456";
        let plain = generate_totp_secret();

        let legacy_ring = CipherKeyRing::new(TOTP_DOMAIN_SALT, None, "", None, jwt);
        let old_enc = encrypt_totp_with_ring(&plain, &legacy_ring).unwrap();
        assert!(old_enc.starts_with("enc:v1:"));

        let upgraded_ring = CipherKeyRing::new(TOTP_DOMAIN_SALT, None, enc, None, jwt);
        assert_eq!(
            decrypt_totp_with_ring(&old_enc, &upgraded_ring).unwrap(),
            (plain.clone(), true)
        );
        let new_enc = encrypt_totp_with_ring(&plain, &upgraded_ring).unwrap();
        assert_eq!(
            decrypt_totp_with_ring(&new_enc, &upgraded_ring).unwrap(),
            (plain, false)
        );
        assert!(decrypt_totp_with_ring(&new_enc, &legacy_ring).is_err());
    }

    #[test]
    fn revoke_all_admin_totp_login_tickets_only_clears_admin_portal_tickets() {
        let admin_ticket = issue_totp_login_ticket("adm_1", "1001", "root", true);
        let user_ticket = issue_totp_login_ticket("usr_1", "1002", "alice", false);
        assert!(peek_totp_login_ticket(&admin_ticket).is_some());
        assert!(peek_totp_login_ticket(&user_ticket).is_some());

        revoke_all_admin_totp_login_tickets();
        assert!(peek_totp_login_ticket(&admin_ticket).is_none());
        assert!(peek_totp_login_ticket(&user_ticket).is_some());
        let _ = consume_totp_login_ticket(&user_ticket);
    }
}
