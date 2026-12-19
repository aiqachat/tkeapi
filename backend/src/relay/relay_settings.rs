/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay 热路径缓存：站点/HA 等配置分槽 TTL（默认 1 天）；API Key 鉴权 DashMap 短 TTL（60s）。
//! 写路径写穿或按 key 失效；miss 回填不盖未过期值。

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::{ApiToken, InflightCat, RelaySettings};
use crate::relay::ha_rule::HaRulesBundle;
use crate::time_system::DEFAULT_TIMEDISPLAY;
use dashmap::DashMap;
use std::future::Future;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// 读路径 TTL。管理端保存走 `put_*` 写穿，不必等过期；本值主要兜底「直改库 / 多副本」。
const CACHE_TTL: Duration = Duration::from_secs(86400);
const API_TOKEN_TTL: Duration = Duration::from_secs(60);
pub const HA_PLUGIN_NAME: &str = "high_availability_channel";
pub const INFLIGHT_MSG: &str = "当前余额较低，任务过多，请充值";

struct TtlCell<T> {
    value: T,
    at: Instant,
}

struct CacheSlot<T>(OnceLock<RwLock<Option<TtlCell<T>>>>);

impl<T> CacheSlot<T> {
    const fn new() -> Self {
        Self(OnceLock::new())
    }

    fn lock(&self) -> &RwLock<Option<TtlCell<T>>> {
        self.0.get_or_init(|| RwLock::new(None))
    }

    fn put(&self, value: T) {
        if let Ok(mut guard) = self.lock().write() {
            *guard = Some(TtlCell {
                value,
                at: Instant::now(),
            });
        }
    }

    fn clear(&self) {
        if let Ok(mut guard) = self.lock().write() {
            *guard = None;
        }
    }
}

impl<T: Clone> CacheSlot<T> {
    fn get(&self) -> Option<T> {
        let Ok(guard) = self.lock().read() else {
            return None;
        };
        let cell = guard.as_ref()?;
        (Instant::now().duration_since(cell.at) < CACHE_TTL).then(|| cell.value.clone())
    }

    /// 不覆盖未过期条目（写穿 / 并发先填优先）
    fn fill_miss(&self, value: T) -> T {
        let Ok(mut guard) = self.lock().write() else {
            return value;
        };
        if let Some(cell) = guard.as_ref() {
            if Instant::now().duration_since(cell.at) < CACHE_TTL {
                return cell.value.clone();
            }
        }
        let out = value.clone();
        *guard = Some(TtlCell {
            value,
            at: Instant::now(),
        });
        out
    }

    async fn get_or_load<F>(&self, load: F) -> T
    where
        F: Future<Output = T>,
    {
        if let Some(v) = self.get() {
            return v;
        }
        self.fill_miss(load.await)
    }
}

async fn setting_value(db: &Database, key: &str) -> Option<String> {
    sqlx::query_scalar(&db.format_query("SELECT value FROM settings WHERE key = ?"))
        .bind(key)
        .fetch_optional(&db.pool)
        .await
        .ok()
        .flatten()
}

static RELAY_SETTINGS: CacheSlot<Arc<RelaySettings>> = CacheSlot::new();
static CURRENCY_SETTINGS: CacheSlot<crate::models::CurrencySettings> = CacheSlot::new();
static SITE_TZ: CacheSlot<Arc<str>> = CacheSlot::new();
static ADMIN_DISPLAY_TZ: CacheSlot<Arc<str>> = CacheSlot::new();
static SHOW_TIMEZONE: CacheSlot<bool> = CacheSlot::new();
static HA_ENABLED: CacheSlot<bool> = CacheSlot::new();
static HA_RULES: CacheSlot<Arc<HaRulesBundle>> = CacheSlot::new();
static NOTIFICATION_SETTINGS: CacheSlot<Arc<crate::models::NotificationSettings>> = CacheSlot::new();

pub fn put_cached_currency_settings(settings: crate::models::CurrencySettings) {
    CURRENCY_SETTINGS.put(settings);
}

pub async fn get_cached_currency_settings(db: &Database) -> crate::models::CurrencySettings {
    CURRENCY_SETTINGS
        .get_or_load(async {
            setting_value(db, "currency_settings")
                .await
                .and_then(|v| serde_json::from_str::<crate::models::CurrencySettings>(&v).ok())
                .unwrap_or_else(crate::api::settings::default_currency_settings)
        })
        .await
}

pub fn put_cached_relay_settings(settings: RelaySettings) {
    let s = settings.prepared();
    crate::debug_log::RELAY.set(s.enable_debug_log);
    RELAY_SETTINGS.put(Arc::new(s));
}

pub async fn get_cached_relay_settings(db: &Database) -> Arc<RelaySettings> {
    RELAY_SETTINGS
        .get_or_load(async {
            let s = setting_value(db, "relay_settings")
                .await
                .and_then(|v| serde_json::from_str::<RelaySettings>(&v).ok())
                .unwrap_or_default();
            let s = s.prepared();
            crate::debug_log::RELAY.set(s.enable_debug_log);
            Arc::new(s)
        })
        .await
}

pub fn put_cached_site_timezone(tz: impl AsRef<str>) {
    SITE_TZ.put(Arc::<str>::from(tz.as_ref()));
}

pub fn put_cached_admin_display_timezone(tz: impl AsRef<str>) {
    ADMIN_DISPLAY_TZ.put(Arc::<str>::from(tz.as_ref()));
}

pub fn put_cached_site_timezones(site: &crate::models::SiteSettings) {
    put_cached_site_timezone(site.default_timezone.trim());
    put_cached_admin_display_timezone(site.resolved_admin_display_timezone());
    SHOW_TIMEZONE.put(site.show_timezone);
}

pub async fn get_cached_show_timezone(db: &Database) -> bool {
    SHOW_TIMEZONE
        .get_or_load(async {
            setting_value(db, "site_settings")
                .await
                .and_then(|v| serde_json::from_str::<crate::models::SiteSettings>(&v).ok())
                .map(|s| s.show_timezone)
                .unwrap_or(true)
        })
        .await
}

pub async fn get_cached_site_timezone(db: &Database) -> Arc<str> {
    SITE_TZ
        .get_or_load(async {
            let tz = setting_value(db, "site_settings")
                .await
                .and_then(|v| serde_json::from_str::<crate::models::SiteSettings>(&v).ok())
                .map(|s| s.default_timezone)
                .unwrap_or_else(|| DEFAULT_TIMEDISPLAY.to_string());
            Arc::<str>::from(tz)
        })
        .await
}

/// 同步只读窥探站点时区缓存（热路径零阻塞，未预热返回 None）
#[inline]
pub fn peek_cached_site_timezone() -> Option<Arc<str>> {
    SITE_TZ.get()
}

pub async fn get_cached_admin_display_timezone(db: &Database) -> Arc<str> {
    ADMIN_DISPLAY_TZ
        .get_or_load(async {
            let tz = setting_value(db, "site_settings")
                .await
                .and_then(|v| serde_json::from_str::<crate::models::SiteSettings>(&v).ok())
                .map(|s| s.resolved_admin_display_timezone())
                .unwrap_or_else(|| DEFAULT_TIMEDISPLAY.to_string());
            Arc::<str>::from(tz)
        })
        .await
}

pub fn put_cached_ha_enabled(enabled: bool) {
    HA_ENABLED.put(enabled);
}

pub fn put_cached_ha_rules(bundle: Arc<HaRulesBundle>) {
    HA_RULES.put(bundle);
}

pub fn invalidate_ha() {
    HA_ENABLED.clear();
    HA_RULES.clear();
}

pub async fn get_cached_ha_rules(db: &Database) -> Arc<HaRulesBundle> {
    HA_RULES
        .get_or_load(async { Arc::new(crate::relay::ha_rule::load_from_db(db).await) })
        .await
}

pub fn put_cached_notification_settings(settings: crate::models::NotificationSettings) {
    NOTIFICATION_SETTINGS.put(Arc::new(settings));
}

pub async fn get_cached_notification_settings(
    db: &Database,
) -> Arc<crate::models::NotificationSettings> {
    NOTIFICATION_SETTINGS
        .get_or_load(async {
            let s = setting_value(db, "notification_settings")
                .await
                .and_then(|v| {
                    serde_json::from_str::<crate::models::NotificationSettings>(&v).ok()
                })
                .unwrap_or_default();
            Arc::new(s)
        })
        .await
}

pub fn invalidate_all() {
    RELAY_SETTINGS.clear();
    CURRENCY_SETTINGS.clear();
    SITE_TZ.clear();
    ADMIN_DISPLAY_TZ.clear();
    SHOW_TIMEZONE.clear();
    NOTIFICATION_SETTINGS.clear();
    invalidate_ha();
    clear_api_token_cache();
    user_timedisplay_map().clear();
    user_card_flags_map().clear();
    crate::debug_log::RELAY.set(false);
}

// ── 用户时区与卡券持仓状态短缓存（消除热路径重复查 users / 卡券表）──

const USER_TIMEDISPLAY_TTL: Duration = Duration::from_secs(300);
const USER_CARD_FLAGS_TTL: Duration = Duration::from_secs(60);

type UserTimedisplayMap = DashMap<String, (Arc<str>, Instant)>;
type UserCardFlagsMap = DashMap<String, (bool, bool, Instant)>;

fn user_timedisplay_map() -> &'static UserTimedisplayMap {
    static MAP: OnceLock<UserTimedisplayMap> = OnceLock::new();
    MAP.get_or_init(DashMap::new)
}

fn user_card_flags_map() -> &'static UserCardFlagsMap {
    static MAP: OnceLock<UserCardFlagsMap> = OnceLock::new();
    MAP.get_or_init(DashMap::new)
}

pub fn put_cached_user_timedisplay(user_id: &str, raw_timezone: Option<&str>) -> Arc<str> {
    let tz: Arc<str> = Arc::from(
        crate::time_system::resolve_user_end_timedisplay(None, raw_timezone).name(),
    );
    if !user_id.is_empty() {
        user_timedisplay_map().insert(user_id.to_string(), (Arc::clone(&tz), Instant::now()));
    }
    tz
}

pub async fn get_cached_user_timedisplay(db: &Database, user_id: &str) -> Arc<str> {
    if !user_id.is_empty() {
        if let Some(entry) = user_timedisplay_map().get(user_id) {
            if entry.1.elapsed() < USER_TIMEDISPLAY_TTL {
                return Arc::clone(&entry.0);
            }
        }
    }
    let user_tz: Option<String> = sqlx::query_scalar::<_, String>(
        &db.format_query("SELECT timezone FROM users WHERE id = ?"),
    )
    .bind(user_id)
    .fetch_optional(&db.pool)
    .await
    .ok()
    .flatten();
    put_cached_user_timedisplay(user_id, user_tz.as_deref())
}

pub fn put_cached_user_card_flags(user_id: &str, has_voucher: bool, has_coupon: bool) {
    if !user_id.is_empty() {
        user_card_flags_map().insert(
            user_id.to_string(),
            (has_voucher, has_coupon, Instant::now()),
        );
    }
}

pub fn get_cached_user_card_flags(user_id: &str) -> Option<(bool, bool)> {
    if user_id.is_empty() {
        return None;
    }
    let entry = user_card_flags_map().get(user_id)?;
    (entry.2.elapsed() < USER_CARD_FLAGS_TTL).then_some((entry.0, entry.1))
}

pub fn invalidate_user_card_flags(user_id: &str) {
    if !user_id.is_empty() {
        user_card_flags_map().remove(user_id);
    }
}

pub fn clear_user_card_flags() {
    user_card_flags_map().clear();
}

// ── API Key 鉴权缓存（按 token_key，60s TTL；更新/删除令牌、启停用户时按 key 失效）──

/// 鉴权查得的令牌与归属账户状态：`token.is_active` 只表达归属人开关，账户禁用/不存在由 `owner_active` 单独表达，
/// 网关据此分别拒绝（`API key disabled` / `Account disabled`），不把账户状态改写进令牌。
#[derive(Clone)]
pub struct ApiTokenLookup {
    pub token: ApiToken,
    pub owner_active: bool,
}

struct ApiTokenEntry {
    hit: ApiTokenLookup,
    at: Instant,
}

struct ApiTokenCache {
    by_key: DashMap<Arc<str>, ApiTokenEntry>,
}

impl ApiTokenCache {
    fn new() -> Self {
        Self {
            by_key: DashMap::new(),
        }
    }

    /// 外部客户端传入的 API Key 规范化为缓存/查库哈希键；
    /// 显式拒绝 `sha256:<64hex>` 格式，阻断脱库后的 Pass-the-Hash 鉴权绕过。
    fn lookup_key_for_client(api_key: &str) -> Option<String> {
        if crate::auth::token_crypto::is_hashed_token_key(api_key) {
            return None;
        }
        Some(crate::auth::token_crypto::hash_api_token_key(api_key))
    }

    async fn lookup(
        &self,
        db: &Database,
        api_key: &str,
    ) -> Result<Option<ApiTokenLookup>, sqlx::Error> {
        let Some(hashed) = Self::lookup_key_for_client(api_key) else {
            return Ok(None);
        };
        let key: Arc<str> = Arc::from(hashed.as_str());
        if let Some(entry) = self.by_key.get(&key) {
            if entry.at.elapsed() < API_TOKEN_TTL {
                return Ok(Some(entry.hit.clone()));
            }
        }

        let query = db.format_query("SELECT * FROM api_tokens WHERE token_key = ?");
        let mut token: Option<ApiToken> = sqlx::query_as(&query)
            .bind(&hashed)
            .fetch_optional(&db.pool)
            .await?;
        // 蓝绿热更新重叠期兜底：若旧槽位刚写入未迁移的历史明文行，按原值回退命中
        if token.is_none() {
            token = sqlx::query_as(&query)
                .bind(api_key)
                .fetch_optional(&db.pool)
                .await?;
        }

        let Some(token) = token else {
            return Ok(None);
        };
        let user_row: Option<(i64, Option<String>)> =
            sqlx::query_as(&db.format_query("SELECT is_active, timezone FROM users WHERE id = ?"))
                .bind(&token.user_id)
                .fetch_optional(&db.pool)
                .await?;
        let owner_active = match user_row {
            Some((active, tz)) => {
                put_cached_user_timedisplay(&token.user_id, tz.as_deref());
                active != 0
            }
            None => false,
        };
        let hit = ApiTokenLookup {
            token,
            owner_active,
        };
        self.by_key.insert(
            key,
            ApiTokenEntry {
                hit: hit.clone(),
                at: Instant::now(),
            },
        );
        Ok(Some(hit))
    }

    fn invalidate_key(&self, token_key: &str) {
        let hashed = crate::auth::token_crypto::hash_api_token_key(token_key);
        self.by_key.remove(&Arc::<str>::from(hashed.as_str()));
    }

    fn clear(&self) {
        self.by_key.clear();
    }
}

fn api_token_cache() -> &'static ApiTokenCache {
    static CACHE: OnceLock<ApiTokenCache> = OnceLock::new();
    CACHE.get_or_init(ApiTokenCache::new)
}

pub fn lookup_cached_api_token(api_key: &str) -> Option<ApiTokenLookup> {
    let hashed = ApiTokenCache::lookup_key_for_client(api_key)?;
    let key: Arc<str> = Arc::from(hashed.as_str());
    let entry = api_token_cache().by_key.get(&key)?;
    (entry.at.elapsed() < API_TOKEN_TTL).then(|| entry.hit.clone())
}

pub async fn lookup_api_token(
    db: &Database,
    api_key: &str,
) -> Result<Option<ApiTokenLookup>, sqlx::Error> {
    api_token_cache().lookup(db, api_key).await
}

pub fn invalidate_api_token_key(token_key: &str) {
    api_token_cache().invalidate_key(token_key);
}

pub fn touch_api_token_cache_last_used(token_key: &str) {
    let hashed = crate::auth::token_crypto::hash_api_token_key(token_key);
    if let Some(mut entry) = api_token_cache().by_key.get_mut(&Arc::<str>::from(hashed.as_str())) {
        let now = crate::time_system::DbTs::now();
        entry.hit.token.last_used_at = Some(now.clone());
        entry.hit.token.updated_at = now;
    }
}

pub fn clear_api_token_cache() {
    api_token_cache().clear();
}

pub async fn get_cached_ha_enabled(db: &Database) -> bool {
    HA_ENABLED
        .get_or_load(async {
            let enabled: Option<i64> = sqlx::query_scalar(
                &db.format_query("SELECT is_enabled FROM plugins WHERE name = ?"),
            )
            .bind(HA_PLUGIN_NAME)
            .fetch_optional(&db.pool)
            .await
            .ok()
            .flatten();
            enabled == Some(1)
        })
        .await
}

static NEXT_PRE_LOG_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
type PreLogInflightMap = DashMap<(String, InflightCat), Vec<(u64, Instant)>>;

fn pre_log_inflight_map() -> &'static PreLogInflightMap {
    static MAP: OnceLock<PreLogInflightMap> = OnceLock::new();
    MAP.get_or_init(DashMap::new)
}

/// 按预占序号精确释放槽位（在 record_pending_log 落库交棒或请求提前中止时调用）
pub fn release_pre_log_inflight_seq(user_id: &str, cat: InflightCat, seq: u64) {
    if let Some(mut entry) = pre_log_inflight_map().get_mut(&(user_id.to_string(), cat)) {
        if let Some(pos) = entry.iter().position(|(id, _)| *id == seq) {
            entry.remove(pos);
        }
    }
}

pub(crate) struct PreLogInflightGuard<'a> {
    user_id: &'a str,
    slot: Option<(InflightCat, u64)>,
}

impl<'a> PreLogInflightGuard<'a> {
    pub(crate) fn new(user_id: &'a str, slot: Option<(InflightCat, u64)>) -> Self { Self { user_id, slot } }
    fn take(&mut self) -> Option<(InflightCat, u64)> { self.slot.take() }
}

impl Drop for PreLogInflightGuard<'_> {
    fn drop(&mut self) {
        if let Some((cat, seq)) = self.slot.take() { release_pre_log_inflight_seq(self.user_id, cat, seq); }
    }
}

/// 周期清理在途 DashMap 与用户短缓存中的过期条目，防止无界内存增长
pub fn vacuum_inflight_maps() {
    let now = Instant::now();
    pre_log_inflight_map().retain(|_, entry| !entry.is_empty());
    user_timedisplay_map().retain(|_, (_, at)| now.duration_since(*at) < USER_TIMEDISPLAY_TTL);
    user_card_flags_map().retain(|_, (_, _, at)| now.duration_since(*at) < USER_CARD_FLAGS_TTL);
    api_token_cache()
        .by_key
        .retain(|_, entry| now.duration_since(entry.at) < API_TOKEN_TTL);
    crate::relay::proxy::team_wallet::vacuum_user_wallet_semaphores();
    crate::services::notification::vacuum_low_balance_throttle();
}

/// 计算最终生效的低余额在途并发上限（融合后台配置阶梯与平台内置微额防穿仓安全硬底线）：
/// 即使站点未手动开启 `inflight_limits`，极低可用余额/剩余令牌配额账户也强制收口并发，杜绝 `pre_deduction=0` 高并发击穿余额。
#[inline]
pub fn resolve_effective_max_inflight(
    configured: Option<i64>,
    available: f64,
    cat: InflightCat,
) -> Option<i64> {
    let safety_floor = if available <= 0.0 {
        Some(1)
    } else {
        match cat {
            InflightCat::Video | InflightCat::Image | InflightCat::ThreeD => {
                if available < 2.0 {
                    Some(1)
                } else if available < 10.0 {
                    Some(2)
                } else {
                    None
                }
            }
            InflightCat::Chat | InflightCat::Other => {
                if available < 0.5 {
                    Some(1)
                } else if available < 2.0 {
                    Some(2)
                } else {
                    None
                }
            }
        }
    };
    match (configured, safety_floor) {
        (Some(c), Some(f)) => Some(c.min(f)),
        (Some(c), None) => Some(c),
        (None, f) => f,
    }
}

/// 判断给定可用额度在当前类别下是否会触发在途路数限制（供调用方按需叠加卡券/会员面值，避免无谓查库）
pub async fn would_limit_inflight(db: &Database, available: f64, action_type: &str) -> bool {
    if available <= 0.0 {
        return true;
    }
    let cat = InflightCat::of(action_type);
    let settings = get_cached_relay_settings(db).await;
    resolve_effective_max_inflight(
        settings.inflight_limits.get(cat).max_inflight(available),
        available,
        cat,
    )
    .is_some()
}

/// 按作用域键（个人为 `user_id`，团队为 `team:{id}`）原子预占内存并发槽位；超限时返回 `None`。
pub(crate) fn try_reserve_pre_log_inflight_slot(
    scope_key: &str,
    cat: InflightCat,
    max_i64: i64,
) -> Option<(u64, i64)> {
    let now = Instant::now();
    let seq = NEXT_PRE_LOG_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut entry = pre_log_inflight_map()
        .entry((scope_key.to_string(), cat))
        .or_default();
    let before = entry.len() as i64;
    if before >= max_i64 {
        return None;
    }
    entry.push((seq, now));
    Some((seq, before))
}

/// 低余额在途门禁：严格按后台配置的 `inflight_limits` 与用户可用总额度（`available`，含现金+信控+赠送+本模型可用卡券/会员面值）判定；
/// 先预占同毫秒并发内存槽位再查 DB 在途条数（LIMIT max 触顶即停），超限或异常时回退释放预占槽位。
/// 支持个人账户与团队独立钱包（`team_id > 0`）作用域隔离：个人 `scope_key = user_id`，团队 `scope_key = team:{id}`。
pub async fn enforce_inflight_gate_scoped(
    db: &Database,
    token: &crate::models::ApiToken,
    available: f64,
    action_type: &str,
) -> AppResult<Option<(String, InflightCat, u64, i64, bool)>> {
    let cat = InflightCat::of(action_type);
    let settings = get_cached_relay_settings(db).await;
    // 零可用资金与微额安全硬线：结合后台阶梯与内置防击穿底线收敛并发路数，彻底杜绝 0 预扣并发穿透透支
    let Some(max_i64) = resolve_effective_max_inflight(
        settings.inflight_limits.get(cat).max_inflight(available),
        available,
        cat,
    ) else {
        return Ok(None);
    };
    let scope_key = if token.team_id > 0 {
        format!("team:{}", token.team_id)
    } else {
        token.user_id.clone()
    };
    let Some((seq, in_mem_before)) = try_reserve_pre_log_inflight_slot(&scope_key, cat, max_i64)
    else {
        return Err(AppError::TooManyRequests(INFLIGHT_MSG.to_string()));
    };
    let mut guard = PreLogInflightGuard::new(&scope_key, Some((cat, seq)));

    let global = available <= 0.0;
    let cat_sql = if global { "" } else { cat.count_sql() };
    let db_limit = (max_i64 - in_mem_before).max(1);
    let scope_cond = if token.team_id > 0 {
        "team_id = ? AND team_id > 0"
    } else {
        "user_id = ? AND COALESCE(team_id, 0) = 0"
    };
    let sql = db.format_query(&format!(
        "SELECT COUNT(*) FROM (
             SELECT 1 FROM logs \
             WHERE {scope_cond} AND is_completed = 0 AND status_code IN (0, 200) \
               AND hosting_mode <> 'self_byok' {cat_sql} \
             LIMIT ?
         ) AS inflight_sub"
    ));
    let q = sqlx::query_scalar(&sql);
    let q = if token.team_id > 0 {
        q.bind(token.team_id)
    } else {
        q.bind(&token.user_id)
    };
    let db_inflight: i64 = q.bind(db_limit).fetch_one(&db.pool).await.map_err(AppError::from)?;

    if db_inflight + in_mem_before >= max_i64 {
        return Err(AppError::TooManyRequests(INFLIGHT_MSG.to_string()));
    }
    Ok(guard.take().map(|(cat, seq)| (scope_key.clone(), cat, seq, max_i64, global)))
}

#[cfg(test)]
mod tests {
    use super::ApiTokenCache;

    #[tokio::test]
    async fn cancelled_pre_log_guard_releases_only_its_slot() {
        let user = format!("guard-test-{}", uuid::Uuid::new_v4());
        let cat = super::InflightCat::of("聊天");
        let key = (user.clone(), cat);
        super::pre_log_inflight_map().insert(key.clone(), vec![(1, std::time::Instant::now()), (2, std::time::Instant::now())]);
        let task_user = user.clone();
        let (started, received) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let _guard = super::PreLogInflightGuard::new(&task_user, Some((cat, 1)));
            started.send(()).unwrap();
            std::future::pending::<()>().await;
        });
        received.await.unwrap();
        task.abort();
        let _ = task.await;
        assert_eq!(super::pre_log_inflight_map().get(&key).unwrap().iter().map(|(seq, _)| *seq).collect::<Vec<_>>(), vec![2]);
        let mut guard = super::PreLogInflightGuard::new(&user, Some((cat, 2)));
        assert_eq!(guard.take(), Some((cat, 2)));
        drop(guard);
        assert_eq!(super::pre_log_inflight_map().get(&key).unwrap().len(), 1);
        super::release_pre_log_inflight_seq(&user, cat, 2);
        super::pre_log_inflight_map().remove(&key);
    }

    #[test]
    fn active_pre_log_slot_is_not_expired_by_cleanup() {
        let user = format!("guard-test-{}", uuid::Uuid::new_v4());
        let cat = super::InflightCat::of("聊天");
        let key = (user.clone(), cat);
        let old = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(10)).unwrap();
        super::pre_log_inflight_map().insert(key.clone(), vec![(1, old)]);
        let guard = super::PreLogInflightGuard::new(&user, Some((cat, 1)));
        super::vacuum_inflight_maps();
        assert_eq!(super::pre_log_inflight_map().get(&key).unwrap().len(), 1);
        drop(guard);
        assert!(super::pre_log_inflight_map().get(&key).unwrap().is_empty());
        super::pre_log_inflight_map().remove(&key);
    }

    #[tokio::test]
    #[ignore = "requires disposable MERCHANT_INFLIGHT_TEST_URL"]
    async fn cancelled_gate_waiting_for_database_releases_slot() {
        let url = std::env::var("MERCHANT_INFLIGHT_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_inflight_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let db = crate::db::Database { pool: pool.clone() };
        super::put_cached_relay_settings(crate::models::RelaySettings::default());
        let held = pool.acquire().await.unwrap();
        let user = format!("guard-test-{}", uuid::Uuid::new_v4());
        let key = (user.clone(), super::InflightCat::of("聊天"));
        let worker_db = db.clone();
        let mut token = crate::relay::proxy::tests::sample_quota_token(1, -1.0, 0.0);
        token.user_id = user.clone();
        let worker_token = token.clone();
        let worker = tokio::spawn(async move { super::enforce_inflight_gate_scoped(&worker_db, &worker_token, 0.0, "聊天").await });
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                if super::pre_log_inflight_map().get(&key).is_some_and(|slots| slots.len() == 1) { break; }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        assert!(matches!(super::enforce_inflight_gate_scoped(&db, &token, 0.0, "聊天").await, Err(crate::error::AppError::TooManyRequests(_))));
        worker.abort();
        let _ = worker.await;
        assert!(super::pre_log_inflight_map().get(&key).is_some_and(|slots| slots.is_empty()));
        drop(held);
        super::pre_log_inflight_map().remove(&key);
    }

    #[tokio::test]
    #[ignore = "requires disposable MERCHANT_INFLIGHT_TEST_URL"]
    async fn cancelled_pending_log_waiting_for_database_releases_slot() {
        let url = std::env::var("MERCHANT_INFLIGHT_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_inflight_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "test", "provider_type": "test", "base_url": "https://example.invalid", "api_key": "", "models": "[]", "model_mapping": "{}",
            "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
            "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
            "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
        })).unwrap();
        let held = pool.acquire().await.unwrap();
        let user = format!("guard-test-{}", uuid::Uuid::new_v4());
        let cat = super::InflightCat::of("聊天");
        let key = (user.clone(), cat);
        super::pre_log_inflight_map().insert(key.clone(), vec![(1, std::time::Instant::now())]);
        let mut token = crate::relay::proxy::tests::sample_quota_token(1, -1.0, 0.0);
        token.user_id = user.clone();
        let (started, received) = tokio::sync::oneshot::channel();
        let worker = tokio::spawn(async move {
            started.send(()).unwrap();
            crate::relay::proxy::record_pending_log(crate::relay::proxy::PendingLog {
                state: &state, token: &token, model: "model", endpoint: "/v1/chat/completions", is_stream: 0,
                request_content: None, upstream_url: None, channel: &channel, plugin_tag: None, category: Some("聊天"), db_model: None,
                billing_rule: None, forward_eid: None, requested_log_id: None, task_id: None, inflight_seq: crate::relay::proxy::PreLogHold { inflight_seq: Some((token.user_id.clone(), cat, 1, 1, false)), ..Default::default() },
            }).await
        });
        received.await.unwrap();
        assert!(!worker.is_finished());
        worker.abort();
        let _ = worker.await;
        assert!(super::pre_log_inflight_map().get(&key).is_some_and(|slots| slots.is_empty()));
        drop(held);
        super::pre_log_inflight_map().remove(&key);
    }


    #[test]
    fn client_lookup_rejects_stored_sha256_hash_pass_the_hash() {
        let plain = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789987654";
        let stored_hash = crate::auth::token_crypto::hash_api_token_key(plain);

        assert_eq!(
            ApiTokenCache::lookup_key_for_client(plain).as_deref(),
            Some(stored_hash.as_str())
        );
        assert!(
            ApiTokenCache::lookup_key_for_client(&stored_hash).is_none(),
            "raw sha256:<64hex> DB hash must never authenticate as a client API key"
        );
    }
}
