/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#[derive(Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub encryption_key: String,
    pub default_user_quota: f64,
    pub register_enabled: bool,
    /// 站点域名（OAuth 回调等场景使用）
    pub base_url: String,
    /// 数据目录路径（存储图标、素材等静态文件）
    pub data_dir: String,
    /// 门户静态文件保存目录
    pub portal_dir: String,
    /// 站点门户增强版静态文件保存目录（商业插件，与 portal_dir 隔离）
    pub portal_pro_dir: String,
    /// 图标和素材的发布目录路径
    pub assets_dir: String,
    /// 管理端 API 隔离路由前缀（如 `/api/_k7m2p9x4/v1`；启动期解析环境变量或持久化锚点）
    pub admin_api_prefix: String,
    /// 是否由非空环境变量 ADMIN_API_SEGMENT 显式锁定（锁定后不随 admin_path 修改而轮换）
    pub admin_api_prefix_locked: bool,
}

impl std::fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("database_url", &"[REDACTED]")
            .field("jwt_secret", &"[REDACTED]")
            .field("encryption_key", &"[REDACTED]")
            .field("default_user_quota", &self.default_user_quota)
            .field("register_enabled", &self.register_enabled)
            .field("base_url", &self.base_url)
            .field("data_dir", &self.data_dir)
            .field("portal_dir", &self.portal_dir)
            .field("portal_pro_dir", &self.portal_pro_dir)
            .field("assets_dir", &self.assets_dir)
            .field("admin_api_prefix", &"[REDACTED]")
            .field("admin_api_prefix_locked", &self.admin_api_prefix_locked)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncKeyOrigin {
    Env,
    ExistingFile,
    NewlyGenerated,
}

impl AppConfig {
    pub fn from_env() -> Self {
        Self::from_env_with_origin().0
    }

    pub fn from_env_with_origin() -> (Self, EncKeyOrigin) {
        let data_dir = std::env::var("DATA_DIR").unwrap_or_else(|_| "data".to_string());
        // 确保数据目录存在，以便写入持久化生成的安全凭证文件
        let _ = std::fs::create_dir_all(&data_dir);

        // 优先从持久化配置文件中读取数据库连接 URL (实现后台动态切换后持久化生效)
        let db_url_file = format!("{}/.database_url", data_dir);
        let database_url = if let Ok(content) = std::fs::read_to_string(&db_url_file) {
            let trimmed = content.trim().to_string();
            if !trimmed.is_empty() {
                trimmed
            } else {
                std::env::var("DATABASE_URL").unwrap_or_else(|_| {
                    "postgres://tokensapi:tokensapi@localhost:5432/tokensapi".to_string()
                })
            }
        } else {
            std::env::var("DATABASE_URL").unwrap_or_else(|_| {
                "postgres://tokensapi:tokensapi@localhost:5432/tokensapi".to_string()
            })
        };

        let portal_dir =
            std::env::var("PORTAL_DIR").unwrap_or_else(|_| format!("{}/portal", data_dir));
        // 确保门户静态目录存在
        let _ = std::fs::create_dir_all(&portal_dir);

        let portal_pro_dir =
            std::env::var("PORTAL_PRO_DIR").unwrap_or_else(|_| format!("{}/portal_pro", data_dir));
        let _ = std::fs::create_dir_all(&portal_pro_dir);

        let assets_dir =
            std::env::var("ASSETS_DIR").unwrap_or_else(|_| format!("{}/assets", data_dir));
        // 确保素材发布目录存在
        let _ = std::fs::create_dir_all(&assets_dir);

        // 1. JWT_SECRET：优先环境变量（排除示例模板值与小于16位的弱值），否则从文件加载或自动生成持久化
        let jwt_secret = resolve_jwt_secret(std::env::var("JWT_SECRET").ok(), &data_dir);

        // 2. ENCRYPTION_KEY：优先非空环境变量（过滤 Docker Compose 注入的空串），否则从文件加载或自动生成持久化
        let (encryption_key, enc_origin) =
            resolve_encryption_key_with_origin(std::env::var("ENCRYPTION_KEY").ok(), &data_dir);

        // 3. 管理端随机前缀：优先环境变量 ADMIN_API_SEGMENT，否则从 DATA_DIR/.admin_api_prefix 加载或首次生成并原子落盘
        let (admin_api_prefix, admin_api_prefix_locked) =
            resolve_admin_api_prefix(std::env::var("ADMIN_API_SEGMENT").ok(), &data_dir);

        (
            Self {
                host: std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
                port: std::env::var("PORT")
                    .unwrap_or_else(|_| "3000".to_string())
                    .parse()
                    .expect("PORT must be a number"),
                database_url,
                jwt_secret,
                encryption_key,
                default_user_quota: std::env::var("DEFAULT_USER_QUOTA")
                    .unwrap_or_else(|_| "0".to_string())
                    .parse()
                    .unwrap_or(0.0),
                register_enabled: std::env::var("REGISTER_ENABLED")
                    .unwrap_or_else(|_| "false".to_string())
                    .parse()
                    .unwrap_or(false),
                base_url: std::env::var("BASE_URL")
                    .unwrap_or_else(|_| "http://localhost:3000".to_string()),
                data_dir,
                portal_dir,
                portal_pro_dir,
                assets_dir,
                admin_api_prefix,
                admin_api_prefix_locked,
            },
            enc_origin,
        )
    }
}

/// 固定内部哨兵前缀（含保留词 `admin`，永不与合法随机段冲突）
pub(crate) const INTERNAL_ADMIN_API_PREFIX: &str = "/api/__tb_admin_internal__/v1";

const ADMIN_API_FORBIDDEN_WORDS: &[&str] = &[
    "admin", "manage", "console", "sys", "system", "backend", "v1", "v2", "v3", "open", "auth",
    "health", "public",
];

/// 校验并规范化管理端 API 随机前缀段（必须以 `_` 开头，长度 `6..=32`，仅允许小写字母/数字/`_`/`-`，且不含常见高危或路由冲突词）
pub fn validate_admin_api_segment(raw: &str) -> Result<String, String> {
    let seg = raw.trim().trim_matches('/');
    if !(6..=32).contains(&seg.len()) {
        return Err("管理端前缀段长度必须在 6~32 个字符之间".to_string());
    }
    if !seg.starts_with('_') {
        return Err("管理端前缀段必须以下划线 `_` 开头".to_string());
    }
    if !seg
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return Err("管理端前缀段仅允许小写字母、数字、下划线或连字符".to_string());
    }
    if let Some(word) = ADMIN_API_FORBIDDEN_WORDS.iter().find(|w| seg.contains(**w)) {
        return Err(format!("管理端前缀段不允许包含高危或保留词: {word}"));
    }
    Ok(seg.to_string())
}

fn generate_hex_secret() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// 复用 OsRng 无模偏采样生成 `<prefix><lowercase alnum * rand_len>` 随机标识
pub(crate) fn random_alnum_segment(prefix: &str, rand_len: usize) -> String {
    use rand::RngCore;
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

    let mut out = String::with_capacity(prefix.len() + rand_len);
    out.push_str(prefix);
    let mut buf = [0u8; 16];
    while out.len() < prefix.len() + rand_len {
        rand::rngs::OsRng.fill_bytes(&mut buf);
        for b in buf {
            // 拒绝 >= 252 的字节消除对 36 取模偏差
            if (b as usize) < 252 {
                out.push(CHARSET[(b as usize) % CHARSET.len()] as char);
                if out.len() == prefix.len() + rand_len {
                    break;
                }
            }
        }
    }
    out
}

pub(crate) fn generate_admin_api_segment() -> String {
    loop {
        let out = random_alnum_segment("_", 8);
        if validate_admin_api_segment(&out).is_ok() {
            return out;
        }
    }
}

fn open_owner_only_create_new(path: &str) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

fn set_owner_only_permissions(path: &str) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn load_or_persist_file(path: &str, env_name: &str, generate: fn() -> String) -> String {
    use std::io::Write;

    if let Ok(content) = std::fs::read_to_string(path) {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            set_owner_only_permissions(path);
            return trimmed.to_string();
        }
    }

    let generated = generate();

    // 优先原子独占创建（create_new + 0600），避免蓝绿/多实例并发首次启动互相覆写文件或泄露给低权用户；
    // 若落盘失败直接中止启动，严禁仅靠内存漂移。
    match open_owner_only_create_new(path) {
        Ok(mut file) => {
            if let Err(e) = file
                .write_all(generated.as_bytes())
                .and_then(|_| file.sync_all())
            {
                let _ = std::fs::remove_file(path);
                panic!(
                    "无法持久化自动生成的 {env_name} 至 {path} ({e})；请确保 DATA_DIR 可写，或显式通过环境变量 {env_name} 提供"
                );
            }
            generated
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if let Ok(content) = std::fs::read_to_string(path) {
                let trimmed = content.trim();
                if !trimmed.is_empty() {
                    set_owner_only_permissions(path);
                    return trimmed.to_string();
                }
            }
            if let Err(we) = std::fs::write(path, &generated) {
                panic!(
                    "无法持久化自动生成的 {env_name} 至 {path} ({we})；请确保 DATA_DIR 可写，或显式通过环境变量 {env_name} 提供"
                );
            }
            set_owner_only_permissions(path);
            generated
        }
        Err(e) => {
            panic!(
                "无法持久化自动生成的 {env_name} 至 {path} ({e})；请确保 DATA_DIR 可写，或显式通过环境变量 {env_name} 提供"
            );
        }
    }
}

const SYS_ENC_KEY_WRAP: &str = "__sys_encryption_key_wrap_v1";
const WRAP_DOMAIN_SALT: &[u8] = b"tokensbyte:dek_wrap:v1:";

fn write_file_atomic(data_dir: &str, filename: &str, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(data_dir)?;
    let target = format!("{data_dir}/{filename}");
    let tmp_file = format!(
        "{data_dir}/{filename}.tmp.{}.{}",
        std::process::id(),
        rand::random::<u64>()
    );
    let res = (|| -> std::io::Result<()> {
        let mut file = open_owner_only_create_new(&tmp_file)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp_file, &target)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp_file);
    }
    res
}

pub(crate) fn persist_admin_api_segment_atomic(
    data_dir: &str,
    segment: &str,
) -> std::io::Result<()> {
    write_file_atomic(data_dir, ".admin_api_prefix", segment)
}

fn has_explicit_encryption_key_env() -> bool {
    std::env::var("ENCRYPTION_KEY")
        .ok()
        .is_some_and(|s| !s.trim().is_empty())
}

fn read_persisted_encryption_key_file(data_dir: &str) -> Option<String> {
    let key_file = format!("{data_dir}/.encryption_key");
    std::fs::read_to_string(key_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn wrap_dek(dek: &str, jwt_secret: &str) -> Option<String> {
    let (dek, kek) = (dek.trim(), jwt_secret.trim());
    if dek.is_empty() || kek.is_empty() {
        return None;
    }
    crate::auth::keyring::CipherKeyRing::single(WRAP_DOMAIN_SALT, kek)
        .encrypt_b64(dek, "主密钥信封加密失败")
        .ok()
}

fn unwrap_dek(wrapped: &str, jwt_secret: &str) -> Option<String> {
    let (w, kek) = (wrapped.trim(), jwt_secret.trim());
    if w.is_empty() || kek.is_empty() {
        return None;
    }
    crate::auth::keyring::CipherKeyRing::single(WRAP_DOMAIN_SALT, kek)
        .decrypt_b64(w, "主密钥信封", "unwrap failed")
        .ok()
        .map(|(p, _)| p.trim().to_string())
        .filter(|p| !p.is_empty())
}

async fn save_dek_envelope(db: &crate::db::Database, wrapped: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ($1, $2) \
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value \
         WHERE TRIM(settings.value) = ''",
    )
    .bind(SYS_ENC_KEY_WRAP)
    .bind(wrapped)
    .execute(&db.pool)
    .await?;
    Ok(())
}

async fn read_dek_envelope(db: &crate::db::Database) -> Result<Option<String>, sqlx::Error> {
    let val: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(SYS_ENC_KEY_WRAP)
        .fetch_optional(&db.pool)
        .await?;
    Ok(val.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
}

/// 跨部署形态主密钥自愈（数据库仅存 JWT_SECRET 信封密文防拖库）：
/// - `Env`：不写 DB，仅提取本地遗留或库内可解封的旧密钥作只读 fallback；
/// - `ExistingFile` / `NewlyGenerated`：永不覆盖非空 DB 信封；若可解封且异于当前密钥则自愈覆盖本地并将旧密钥降级为只读 fallback。
pub async fn sync_encryption_key_anchor(
    config: &mut AppConfig,
    origin: EncKeyOrigin,
    db: &crate::db::Database,
) -> Option<String> {
    match origin {
        EncKeyOrigin::Env => {
            if let Some(legacy) = read_persisted_encryption_key_file(&config.data_dir)
                .filter(|k| k != &config.encryption_key)
            {
                return Some(legacy);
            }
            read_dek_envelope(db)
                .await
                .ok()
                .flatten()
                .and_then(|w| unwrap_dek(&w, &config.jwt_secret))
                .filter(|k| k != &config.encryption_key)
        }
        _ => {
            let envelope = match read_dek_envelope(db).await {
                Ok(Some(existing)) => existing,
                Ok(None) => {
                    let wrapped = wrap_dek(&config.encryption_key, &config.jwt_secret)?;
                    if let Err(e) = save_dek_envelope(db, &wrapped).await {
                        tracing::warn!("[Config] 写入加密主密钥信封失败: {e}");
                        return None;
                    }
                    read_dek_envelope(db)
                        .await
                        .ok()
                        .flatten()
                        .unwrap_or(wrapped)
                }
                Err(e) => {
                    tracing::warn!("[Config] 读取加密主密钥信封失败: {e}");
                    return None;
                }
            };
            match unwrap_dek(&envelope, &config.jwt_secret) {
                Some(recovered) if recovered != config.encryption_key => {
                    let displaced = std::mem::replace(&mut config.encryption_key, recovered);
                    if let Err(e) = write_file_atomic(
                        &config.data_dir,
                        ".encryption_key",
                        &config.encryption_key,
                    ) {
                        tracing::warn!("[Config] 回写 DATA_DIR/.encryption_key 失败: {e}");
                    }
                    tracing::info!("[Config] 已通过数据库密钥信封恢复加密主密钥");
                    Some(displaced)
                }
                Some(_) => None,
                None => {
                    if matches!(origin, EncKeyOrigin::NewlyGenerated) {
                        tracing::warn!(
                            "[Config] 检测到数据库存在历史密钥信封但当前 JWT_SECRET 无法解封，请检查 DATA_DIR 挂载或显式配置原 ENCRYPTION_KEY / JWT_SECRET"
                        );
                    }
                    None
                }
            }
        }
    }
}

/// 管理端执行「清空数据库」重建 schema 后，若使用自动密钥则立即补回密文信封（零明文入库）。
pub async fn reseed_encryption_key_anchor_if_auto(config: &AppConfig, db: &crate::db::Database) {
    if has_explicit_encryption_key_env() {
        return;
    }
    let Some(wrapped) = wrap_dek(&config.encryption_key, &config.jwt_secret) else {
        return;
    };
    if let Err(e) = save_dek_envelope(db, &wrapped).await {
        tracing::warn!("[Config] 清库后回填加密主密钥信封失败: {e}");
    }
}

fn resolve_admin_api_prefix(env_val: Option<String>, data_dir: &str) -> (String, bool) {
    if let Some(raw) = env_val.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let seg = validate_admin_api_segment(&raw)
            .unwrap_or_else(|e| panic!("环境变量 ADMIN_API_SEGMENT 非法: {e}"));
        return (format!("/api/{seg}/v1"), true);
    }
    let prefix_file = format!("{data_dir}/.admin_api_prefix");
    let raw = load_or_persist_file(&prefix_file, "ADMIN_API_SEGMENT", generate_admin_api_segment);
    let seg = validate_admin_api_segment(&raw)
        .unwrap_or_else(|e| panic!("持久化文件 {prefix_file} 内容非法: {e}"));
    (format!("/api/{seg}/v1"), false)
}

fn resolve_jwt_secret(env_val: Option<String>, data_dir: &str) -> String {
    env_val
        .map(|s| s.trim().to_string())
        .filter(|t| t.len() >= 16 && !t.contains("change-me"))
        .unwrap_or_else(|| {
            let secret_file = format!("{}/.jwt_secret", data_dir);
            load_or_persist_file(&secret_file, "JWT_SECRET", generate_hex_secret)
        })
}

fn resolve_encryption_key_with_origin(
    env_val: Option<String>,
    data_dir: &str,
) -> (String, EncKeyOrigin) {
    // 过滤空字符串，防止 Docker Compose `${ENCRYPTION_KEY:-}` 注入 `ENCRYPTION_KEY=""` 时
    // 绕过 `{data_dir}/.encryption_key` 导致主密钥静默漂移为 JWT_SECRET
    if let Some(explicit) = env_val.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        return (explicit, EncKeyOrigin::Env);
    }
    let existed = read_persisted_encryption_key_file(data_dir).is_some();
    let key_file = format!("{}/.encryption_key", data_dir);
    let key = load_or_persist_file(&key_file, "ENCRYPTION_KEY", generate_hex_secret);
    let origin = if existed {
        EncKeyOrigin::ExistingFile
    } else {
        EncKeyOrigin::NewlyGenerated
    };
    (key, origin)
}

#[cfg(test)]
fn resolve_encryption_key(env_val: Option<String>, data_dir: &str) -> String {
    resolve_encryption_key_with_origin(env_val, data_dir).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tokensbyte_cfg_{label}_{}_{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn empty_encryption_key_env_loads_persisted_file() {
        let dir = unique_temp_dir("enc_empty_env");
        let dir_str = dir.to_str().unwrap();
        let persisted = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        std::fs::write(dir.join(".encryption_key"), format!("{persisted}\n")).unwrap();

        assert_eq!(
            resolve_encryption_key(Some(String::new()), dir_str),
            persisted
        );
        assert_eq!(
            resolve_encryption_key(Some("   ".to_string()), dir_str),
            persisted
        );
        assert_eq!(resolve_encryption_key(None, dir_str), persisted);
        assert_eq!(
            resolve_encryption_key(Some("  explicit-env-secret  ".to_string()), dir_str),
            "explicit-env-secret"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_secret_file_generates_and_persists_stably() {
        let dir = unique_temp_dir("enc_persist");
        let dir_str = dir.to_str().unwrap();

        let first = resolve_encryption_key(Some(String::new()), dir_str);
        assert_eq!(first.len(), 64);
        assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(
            std::fs::read_to_string(dir.join(".encryption_key"))
                .unwrap()
                .trim(),
            first
        );
        assert_eq!(resolve_encryption_key(None, dir_str), first);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[should_panic(expected = "无法持久化自动生成的 ENCRYPTION_KEY")]
    fn unwritable_secret_file_panics_fast() {
        let missing_dir = std::env::temp_dir()
            .join(format!(
                "tokensbyte_cfg_missing_{}_{}",
                std::process::id(),
                rand::random::<u64>()
            ))
            .join("nonexistent_subdir");
        let _ = resolve_encryption_key(None, missing_dir.to_str().unwrap());
    }

    #[test]
    fn validate_and_generate_admin_api_segment_enforce_constraints() {
        assert_eq!(
            validate_admin_api_segment(" /_k7m2p9x4/ ").unwrap(),
            "_k7m2p9x4"
        );
        assert_eq!(validate_admin_api_segment("_z9x2q4").unwrap(), "_z9x2q4");
        assert!(validate_admin_api_segment("z9x2q4").is_err());
        assert!(validate_admin_api_segment("ab12").is_err());
        assert!(validate_admin_api_segment(&"a".repeat(33)).is_err());
        assert!(validate_admin_api_segment("_K7m2p9x4").is_err());
        assert!(validate_admin_api_segment("_admin_9x2").is_err());
        assert!(validate_admin_api_segment("_k7v1p9x4").is_err());
        assert!(validate_admin_api_segment("_console_12").is_err());

        let first = generate_admin_api_segment();
        let second = generate_admin_api_segment();
        assert_eq!(first.len(), 9);
        assert!(first.starts_with('_'));
        assert!(validate_admin_api_segment(&first).is_ok());
        assert!(validate_admin_api_segment(&second).is_ok());
        assert_ne!(first, second);
    }

    #[test]
    fn admin_api_prefix_persists_stably_and_ignores_empty_env() {
        let dir = unique_temp_dir("admin_prefix_persist");
        let dir_str = dir.to_str().unwrap();

        let (first, locked_empty) = resolve_admin_api_prefix(Some(String::new()), dir_str);
        assert!(!locked_empty);
        assert!(first.starts_with("/api/_") && first.ends_with("/v1"));
        assert_eq!(resolve_admin_api_prefix(None, dir_str), (first.clone(), false));
        assert_eq!(
            resolve_admin_api_prefix(Some("  _z9x2q4w8  ".to_string()), dir_str),
            ("/api/_z9x2q4w8/v1".to_string(), true)
        );
        // 撤销显式环境变量后，依然读回磁盘持久化前缀
        assert_eq!(resolve_admin_api_prefix(None, dir_str), (first, false));

        // 原子覆写后可读回最新前缀且目录不残留临时文件
        persist_admin_api_segment_atomic(dir_str, "_m9n8b7v6").unwrap();
        assert_eq!(
            resolve_admin_api_prefix(None, dir_str),
            ("/api/_m9n8b7v6/v1".to_string(), false)
        );
        let has_tmp = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains(".tmp."));
        assert!(!has_tmp);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dek_envelope_wrap_and_unwrap_hides_plaintext_and_requires_kek() {
        let dek = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let jwt = "server-jwt-kek-secret-xyz";
        let wrapped = wrap_dek(dek, jwt).expect("wrap dek");
        assert!(wrapped.starts_with("enc:v1:"));
        assert!(!wrapped.contains(dek));
        assert_eq!(unwrap_dek(&wrapped, jwt).as_deref(), Some(dek));
        assert!(unwrap_dek(&wrapped, "attacker-without-kek").is_none());
        assert!(wrap_dek("", jwt).is_none());
        assert!(wrap_dek(dek, "").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn secret_files_enforce_0600_owner_only_mode() {
        use std::os::unix::fs::PermissionsExt;

        let dir = unique_temp_dir("secret_0600");
        let dir_str = dir.to_str().unwrap();
        let (_, origin) = resolve_encryption_key_with_origin(None, dir_str);
        assert_eq!(origin, EncKeyOrigin::NewlyGenerated);
        let key_mode = std::fs::metadata(dir.join(".encryption_key"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(key_mode, 0o600);

        persist_admin_api_segment_atomic(dir_str, "_m9n8b7v6").unwrap();
        let prefix_mode = std::fs::metadata(dir.join(".admin_api_prefix"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(prefix_mode, 0o600);

        let (_, origin2) = resolve_encryption_key_with_origin(None, dir_str);
        assert_eq!(origin2, EncKeyOrigin::ExistingFile);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_config_debug_redacts_secrets() {
        let cfg = AppConfig {
            host: "127.0.0.1".to_string(),
            port: 3000,
            database_url: "postgres://user:supersecretpass@127.0.0.1:5432/db".to_string(),
            jwt_secret: "jwt_super_secret_token".to_string(),
            encryption_key: "enc_super_secret_key".to_string(),
            default_user_quota: 0.0,
            register_enabled: false,
            base_url: "https://example.com".to_string(),
            data_dir: "data".to_string(),
            portal_dir: "data/portal".to_string(),
            portal_pro_dir: "data/portal_pro".to_string(),
            assets_dir: "data/assets".to_string(),
            admin_api_prefix: "/api/_secret88/v1".to_string(),
            admin_api_prefix_locked: false,
        };
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains("supersecretpass"));
        assert!(!dbg.contains("jwt_super_secret_token"));
        assert!(!dbg.contains("enc_super_secret_key"));
        assert!(!dbg.contains("_secret88"));
        assert!(dbg.contains("[REDACTED]"));
    }
}
