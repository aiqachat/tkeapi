/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#![allow(dead_code)]
use crate::error::{AppError, AppResult};
use crate::models::{Channel, ChannelConfig};
use crate::AppState;
use rand::Rng;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// 活跃渠道短 TTL 读缓存（5 秒自动过期，写路径主动清空；杜绝数据库全表读写冲撞）
const ACTIVE_CHANNELS_TTL: Duration = Duration::from_secs(5);
/// 上游渠道配置短 TTL 读缓存（5 秒自动过期，写路径主动清空；杜绝高可用选子渠道穿透查库）
const CHANNEL_CONFIGS_TTL: Duration = Duration::from_secs(5);

struct TtlCell<T> {
    data: Arc<T>,
    at: Instant,
}

struct TtlCache<T> {
    cell: OnceLock<RwLock<CacheState<TtlCell<T>>>>,
    refresh: OnceLock<tokio::sync::Mutex<()>>,
    ttl: Duration,
}

struct CacheState<T> {
    generation: u64,
    value: Option<T>,
}

impl<T> Default for CacheState<T> {
    fn default() -> Self { Self { generation: 0, value: None } }
}

impl<T> CacheState<T> {
    fn invalidate(&mut self) {
        self.generation = self.generation.checked_add(1).expect("channel cache generation exhausted");
        self.value = None;
    }

    fn install(&mut self, generation: u64, value: T) -> bool {
        if self.generation != generation { return false; }
        self.value = Some(value);
        true
    }
}

impl<T> TtlCache<T> {
    const fn new(ttl: Duration) -> Self {
        Self {
            cell: OnceLock::new(),
            refresh: OnceLock::new(),
            ttl,
        }
    }

    fn lock(&self) -> &RwLock<CacheState<TtlCell<T>>> {
        self.cell.get_or_init(|| RwLock::new(CacheState::default()))
    }

    fn read_fresh(&self) -> Option<Arc<T>> {
        let guard = self.lock().read().ok()?;
        let cell = guard.value.as_ref()?;
        (cell.at.elapsed() < self.ttl).then(|| cell.data.clone())
    }

    fn invalidate(&self) {
        self.lock().write().unwrap_or_else(|error| error.into_inner()).invalidate();
    }

    async fn get_or_refresh<F, Fut>(&self, load: F) -> Result<Arc<T>, sqlx::Error>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T, sqlx::Error>>,
    {
        if let Some(hit) = self.read_fresh() {
            return Ok(hit);
        }
        let _refresh = self
            .refresh
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;
        if let Some(hit) = self.read_fresh() {
            return Ok(hit);
        }
        // 刷新期间发生额度重置或渠道变更时，丢弃本次旧读并重新加载。
        for _ in 0..3 {
            let generation = self.lock().read().unwrap_or_else(|error| error.into_inner()).generation;
            let data = Arc::new(load().await?);
            let mut guard = self.lock().write().unwrap_or_else(|error| error.into_inner());
            if guard.install(generation, TtlCell { data: data.clone(), at: Instant::now() }) {
                return Ok(data);
            }
        }
        Err(sqlx::Error::Protocol("channel cache changed during load".into()))
    }
}

static ACTIVE_CHANNELS_CACHE: TtlCache<Vec<Channel>> = TtlCache::new(ACTIVE_CHANNELS_TTL);
static CHANNEL_CONFIGS_CACHE: TtlCache<HashMap<i64, ChannelConfig>> =
    TtlCache::new(CHANNEL_CONFIGS_TTL);

/// 主动使渠道缓存失效（管理端增删改启停时调用）
pub fn invalidate_channel_cache() {
    ACTIVE_CHANNELS_CACHE.invalidate();
}

/// 主动使渠道配置缓存失效（管理端修改上游配置时调用）
pub fn invalidate_channel_configs_cache() {
    CHANNEL_CONFIGS_CACHE.invalidate();
}

/// 读取上游配置的额度统计方式（优先走 5s 内存缓存，0 查库；缺省或未命中回退默认折后价 0）
pub async fn get_config_quota_billing_mode(db: &crate::db::Database, config_id: i64) -> i64 {
    if config_id <= 0 {
        return crate::models::channel_quota::QUOTA_BILLING_MODE_DISCOUNTED;
    }
    if let Ok(configs) = get_cached_channel_configs(db).await {
        if let Some(cfg) = configs.get(&config_id) {
            return crate::models::channel_quota::normalize_quota_billing_mode(
                cfg.quota_billing_mode,
            );
        }
    }
    crate::models::channel_quota::QUOTA_BILLING_MODE_DISCOUNTED
}

/// 同步读取缓存中的上游配置是否启用了任意配额限制（缓存未就绪时保守返回 true）
#[cfg(test)]
#[inline]
pub fn cached_config_has_quota_limit(config_id: i64) -> bool {
    let Ok(guard) = CHANNEL_CONFIGS_CACHE.lock().read() else {
        return true;
    };
    let Some(ref cell) = guard.value else {
        return true;
    };
    if cell.at.elapsed() >= CHANNEL_CONFIGS_TTL {
        return true;
    }
    cell.data
        .get(&config_id)
        .map(|c| c.has_any_quota_limit())
        .unwrap_or(false)
}

/// 同步读取缓存中的上游配置 DB 剩余配额微单位（供 `channel_quota` 0 查库原子预占）
#[cfg(test)]
#[inline]
pub fn cached_config_db_remaining_micros(
    config_id: i64,
    tz_name: &str,
    now_week: &str,
    now_month: &str,
) -> Option<Option<(u64, &'static str)>> {
    let guard = CHANNEL_CONFIGS_CACHE.lock().read().ok()?;
    let cell = guard.value.as_ref()?;
    if cell.at.elapsed() >= CHANNEL_CONFIGS_TTL {
        return None;
    }
    Some(
        cell.data
            .get(&config_id)
            .and_then(|c| c.db_remaining_min_micros(tz_name, now_week, now_month)),
    )
}

/// 同步读取缓存中的上游配置日切点参数（供 `channel_quota` 刷盘复用，避免每批 N+1 查库）
#[inline]
pub fn cached_config_daily_reset(config_id: i64) -> Option<(i64, i64, i64)> {
    let guard = CHANNEL_CONFIGS_CACHE.lock().read().ok()?;
    let cell = guard.value.as_ref()?;
    if cell.at.elapsed() >= CHANNEL_CONFIGS_TTL {
        return None;
    }
    cell.data.get(&config_id).map(|c| {
        (
            c.daily_reset_hour,
            c.daily_reset_minute,
            c.daily_reset_cooldown_minutes,
        )
    })
}

/// 热路径单锁判定：检查已缓存上游预设是否设限并返回 DB 剩余微单位（未设限直接返回 None，0 时区解析、0 字符串分配）
#[inline]
pub fn cached_config_quota_remaining_for_notify(config_id: i64) -> Option<u64> {
    let guard = CHANNEL_CONFIGS_CACHE.lock().read().ok()?;
    let cell = guard.value.as_ref()?;
    if cell.at.elapsed() >= CHANNEL_CONFIGS_TTL {
        return None;
    }
    let cfg = cell.data.get(&config_id)?;
    if !cfg.has_any_quota_limit() {
        return None;
    }
    let tz = crate::relay::relay_settings::peek_cached_site_timezone()?;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&tz);
    let custom_day;
    let effective_day = if cfg.daily_quota_limit >= 0.0
        && (cfg.daily_reset_hour != 0
            || cfg.daily_reset_minute != 0
            || cfg.daily_reset_cooldown_minutes != 0)
    {
        custom_day = cfg.quota_day_key(&tz);
        custom_day.as_str()
    } else {
        now_day.as_str()
    };
    crate::models::channel_quota::db_remaining_min_micros(
        cfg.quota_limit,
        cfg.quota_used,
        cfg.daily_quota_limit,
        cfg.daily_quota_used,
        &cfg.last_reset_day,
        effective_day,
        cfg.weekly_quota_limit,
        cfg.weekly_quota_used,
        &cfg.last_reset_week,
        &now_week,
        cfg.monthly_quota_limit,
        cfg.monthly_quota_used,
        &cfg.last_reset_month,
        &now_month,
        true,
    )
    .map(|(rem, _)| rem)
}

pub async fn get_cached_channel_configs(
    db: &crate::db::Database,
) -> Result<Arc<HashMap<i64, ChannelConfig>>, sqlx::Error> {
    CHANNEL_CONFIGS_CACHE
        .get_or_refresh(|| async {
            let mut rows: Vec<ChannelConfig> =
                sqlx::query_as(&db.format_query("SELECT * FROM channel_configs"))
                    .fetch_all(&db.pool)
                    .await?;
            for cfg in &mut rows {
                crate::auth::upstream_crypto::decrypt_channel_config_in_place(cfg);
            }
            Ok(rows.into_iter().map(|c| (c.id, c)).collect())
        })
        .await
}

pub async fn get_cached_active_channels(
    db: &crate::db::Database,
) -> Result<Arc<Vec<Channel>>, sqlx::Error> {
    ACTIVE_CHANNELS_CACHE
        .get_or_refresh(|| async {
            let mut channels: Vec<Channel> = sqlx::query_as(&db.format_query(
                "SELECT * FROM channels WHERE status = 1 ORDER BY priority DESC, id DESC",
            ))
            .fetch_all(&db.pool)
            .await?;
            for ch in &mut channels {
                crate::auth::upstream_crypto::decrypt_channel_in_place(ch);
            }
            Ok(channels)
        })
        .await
}

/// 同档加权随机：`weight` 越大被选概率越高；负权重按 0 计，合计 ≤0 时取首项。
/// 按权重随机抽取下标（单元素直接 0 分配短路，多元素走用户态 thread_rng 免内核系统调用）
#[inline]
pub(crate) fn pick_weighted_index<T, F>(items: &[T], weight_of: F) -> usize
where
    F: Fn(&T) -> i64,
{
    debug_assert!(!items.is_empty());
    if items.len() <= 1 {
        return 0;
    }
    let total_weight: i64 = items.iter().map(|item| weight_of(item).max(0)).sum();
    if total_weight <= 0 {
        return 0;
    }
    let mut r = rand::thread_rng().gen_range(0..total_weight);
    for (idx, item) in items.iter().enumerate() {
        let w = weight_of(item).max(0);
        if r < w {
            return idx;
        }
        r -= w;
    }
    0
}

#[inline]
fn pick_weighted_by<T, F>(items: &[T], weight_of: F) -> &T
where
    F: Fn(&T) -> i64,
{
    &items[pick_weighted_index(items, weight_of)]
}

/// 选渠唯一入口（支持高可用故障切换、价格优先竞价、接口托管供站防自采自供与报价有效性门禁）。
/// `caller`：`Some((user_id, team_id))` 供站防自采自供过滤上下文（系统内部级联选渠传 `None`）。
#[allow(clippy::too_many_arguments)]
pub async fn select_channel(
    state: &Arc<AppState>,
    model: &str,
    user_group: &str,
    level_id: &str,
    exclude_aids: &[String],
    mids: Option<&[String]>,
    ha_pool: &mut Option<super::ha::HaPoolSnap>,
    caller: Option<(&str, i64)>,
) -> AppResult<Channel> {
    let caller_user_id = caller.map(|(uid, _)| uid);
    let (req_elapsed_secs, req_cost_mul) =
        ha_pool.take().map_or((0, 1.0), |p| (p.elapsed_secs, p.pre_cost_mul.max(1.0)));

    // 1. 一次查出该 model_id 的 mid / 是否在模型表；调用方已传入 mids 则免查
    let owned_mids: Vec<String>;
    let model_in_table;
    let mids_ref = if let Some(m) = mids {
        model_in_table = true;
        m
    } else {
        let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
        let model_sql = format!(
            "SELECT mid, is_active, pre_deduction FROM models WHERE model_id = ? AND is_listed = 1{volc_filter}"
        );
        let rows: Vec<(String, i64, f64)> = sqlx::query_as(&state.db.format_query(&model_sql))
            .bind(model)
            .fetch_all(&state.db.pool)
            .await
            .unwrap_or_default();
        if let Some((_, _, pre)) = rows.iter().find(|(_, on, _)| *on == 1) {
            crate::relay::channel_quota::note_model_pre_deduction(model, *pre);
        }
        model_in_table = !rows.is_empty();
        owned_mids = rows
            .into_iter()
            .filter(|(_, on, _)| *on == 1)
            .map(|(mid, _, _)| mid)
            .collect();
        &owned_mids
    };
    if model_in_table && mids_ref.is_empty() {
        return Err(no_usable_channels(model));
    }

    // exclude_aids：仅过滤物理渠 group_aid；ha_group_* 由内存过滤/子渠逻辑处理
    let sql_excludes: Vec<&str> = exclude_aids
        .iter()
        .filter(|a| !a.starts_with("ha_group_"))
        .map(|s| s.as_str())
        .collect();

    // 2. 从 5 秒短 TTL 内存缓存获取全部活跃渠道、上游配置与托管供站报价（避免高并发全表扫描冲撞 DB）
    let all_active_channels = get_cached_active_channels(&state.db).await?;
    let all_channel_configs = get_cached_channel_configs(&state.db).await?;
    #[cfg(feature = "commercial_plugins")]
    let supply_offers =
        crate::api::plugins::api_hosting::cache::get_cached_supply_offers(&state.db).await;
    // 无有效供站报价时免查团队付款人，消除非托管站点的 DashMap 查询与 String 分配
    #[cfg(feature = "commercial_plugins")]
    let team_owner_uid: Option<String> = match caller {
        Some((uid, tid)) if tid > 0 && !supply_offers.is_empty() => {
            crate::relay::proxy::team_wallet::resolve_payer_user_id(&state.db, uid, tid)
                .await
                .ok()
        }
        _ => None,
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let team_owner_uid: Option<String> = {
        let _ = caller;
        None
    };
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&tz_name);
    let req_cost = crate::money::round_money(crate::relay::channel_quota::get_model_pre_deduction(model) * req_cost_mul);

    let pattern_model = format!("\"{}\"", model);
    let pattern_mids: Vec<String> = mids_ref.iter().map(|m| format!("\"{}\"", m)).collect();
    let ug_str = format!("\"{}\"", user_group);
    let level_str = format!("\"{}\"", level_id);

    // 内存迭代过滤（耗时 < 5 微秒，0 数据库 I/O，保持 priority DESC 顺序）
    let channels: Vec<Channel> = all_active_channels
        .iter()
        .filter(|c| {
            if let Some(ref aid) = c.group_aid {
                if sql_excludes.contains(&aid.as_str()) {
                    return false;
                }
            }
            c.has_available_quota_with_cost(&now_day, &now_week, &now_month, req_cost)
                && c.matches_model(&pattern_model, &pattern_mids)
                && c.matches_user_group(&ug_str, &level_str)
        })
        .cloned()
        .collect();
    let raw_cnt = channels.len();

    if channels.is_empty() {
        crate::relay_debug!(
            "[SelectChannel] 未命中 模型={} 分组={} 等级={}",
            model,
            user_group,
            level_id
        );
        let bound = all_active_channels
            .iter()
            .any(|c| c.matches_model(&pattern_model, &pattern_mids));
        if !bound && !model_in_table {
            return Err(AppError::NotFound(format!("模型不存在: {}", model)));
        }
        if !bound {
            return Err(AppError::NotFound(format!("模型未配置渠道: {}", model)));
        }
        return Err(no_usable_channels(model));
    }

    let supply = SupplyLookup {
        model,
        mids: mids_ref,
        #[cfg(feature = "commercial_plugins")]
        offers: &supply_offers,
        caller_user_id,
        team_owner_uid: team_owner_uid.as_deref(),
    };

    // 预加载非 HA 渠道绑定的上游预设，过滤禁用 / 额度耗尽 / 托管自采或未报价的预设（直接从内存缓存检索，0 I/O）
    let mut unusable_presets: std::collections::HashSet<i64> = std::collections::HashSet::new();
    for c in &channels {
        if c.provider_type != "high_availability_group" {
            if let Some(pid) = c.preset_id {
                let unusable = all_channel_configs.get(&pid).is_none_or(|p| {
                    if p.status != 1
                        || !p.has_available_quota_with_cost(
                            &tz_name, &now_week, &now_month, req_cost,
                        )
                    {
                        return true;
                    }
                    if let Some(acc_id) = p.hosting_account_id {
                        if supply.self_blocked(&p.hosting_owner_uid) || !supply.has_offer(acc_id)
                        {
                            return true;
                        }
                    }
                    false
                });
                if unusable {
                    unusable_presets.insert(pid);
                }
            }
        }
    }

    // 过滤：熔断 / 黑名单 / 不允许 HA / 整组 exclude（ha_group_{id}）/ 预设禁用或额度耗尽
    let mut channels: Vec<Channel> = channels
        .into_iter()
        .filter(|c| {
            if c.provider_type == "high_availability_group" {
                let group_key = format!("ha_group_{}", c.id);
                if exclude_aids.iter().any(|a| a == &group_key) {
                    return false;
                }
            } else if let Some(pid) = c.preset_id {
                if unusable_presets.contains(&pid) {
                    return false;
                }
            } else if c.provider_type != "volcengine"
                && c.provider_type != "comfyui"
                && c.base_url.trim().is_empty()
            {
                return false;
            }
            let excludes = c.get_exclude_user_groups();
            if !excludes.is_empty()
                && (excludes.contains(&user_group.to_string())
                    || excludes.contains(&level_id.to_string()))
            {
                return false;
            }
            if let Some(ref aid) = c.group_aid {
                if crate::relay::ha::is_melted_down(state, aid) {
                    return false;
                }
            }
            true
        })
        .collect();
    let filtered_cnt = channels.len();

    if channels.is_empty() {
        return Err(no_usable_channels(model));
    }

    // 针对绑定上游预设的非 HA 渠道，按当前渠道分组的独立覆盖参数（未设置则回退上游默认）解析最终 priority/weight/rate 并重排
    for c in &mut channels {
        if c.provider_type != "high_availability_group" {
            if let Some(pid) = c.preset_id {
                if let Some(preset) = all_channel_configs.get(&pid) {
                    let resolved = c.resolve_upstream_config(preset);
                    c.priority = resolved.priority;
                    c.weight = resolved.weight;
                    c.rate = resolved.rate;
                }
            }
        }
    }
    channels.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| b.id.cmp(&a.id)));

    // 物理渠 / HA 子渠：最高 priority 档内按 weight 比例随机分流
    // 顺序不变量：HA 子配注入并清 preset_id →（仅剩 preset 时）查 preset → 最后 volc
    let mut overload_retry_after: Option<u64> = None;
    let mut ch = loop {
        let highest_priority = channels[0].priority;
        let top_tier: Vec<&Channel> = channels
            .iter()
            .take_while(|c| c.priority == highest_priority)
            .collect();
        let picked = (*pick_weighted_by(&top_tier, |c| c.weight)).clone();

        if picked.provider_type != "high_availability_group" {
            break picked;
        }

        let cfg_val: serde_json::Value =
            serde_json::from_str(&picked.config).unwrap_or_default();
        let sub_channel_ids: Vec<i64> = cfg_val
            .get("sub_channels")
            .cloned()
            .and_then(|v| serde_json::from_value::<Vec<i64>>(v).ok())
            .unwrap_or_default();

        if sub_channel_ids.is_empty() {
            *ha_pool = Some(super::ha::HaPoolSnap::default());
            return Err(AppError::NotFound(format!(
                "高可用虚拟渠道组 (ID: {}) 配置异常，未绑定任何上游子渠道",
                picked.id
            )));
        }

        let model_disabled_subs =
            crate::models::channel::extract_ha_model_disabled_subs(&cfg_val, model, mids_ref);

        let group_id = picked.id;
        // 直接复用已解析的 cfg_val，0 二次 JSON 反序列化与 0 String 分配
        let price_first = cfg_val
            .get("ha_schedule_mode")
            .and_then(|v| v.as_str())
            .map(str::trim)
            == Some("price_first");
        let now = Instant::now();
        let mut res = live_ha_subs(
            &sub_channel_ids,
            &all_channel_configs,
            &cfg_val,
            group_id,
            exclude_aids,
            &model_disabled_subs,
            state,
            &tz_name,
            &now_week,
            &now_month,
            now,
            req_cost,
            supply,
        );

        // 步骤 ①：有剩余名额的健康渠道（按最高 Priority -> [可选价格优先] -> 剩余 RPM 名额最多 -> Weight 选路，复用已算出的槽位 0 二次查锁）
        if let Some(selected_sub) = pick_top_tier_sub(&res.live_primary, price_first, supply) {
            *ha_pool = Some(res.pool);
            break commit_selected_ha_sub(state, picked, &cfg_val, selected_sub, now, supply);
        }

        // 仅当存在因 RPM 满载被限流的子渠道时，才读取 HA 规则计算可等待时间 W = min(queue_wait, 剩余预算 - min_hop)
        let effective_w_secs = if (!res.rpm_blocked_primary.is_empty()
            || !res.rpm_blocked_demoted.is_empty())
            && crate::relay::relay_settings::get_cached_ha_enabled(&state.db).await
        {
            let bundle = crate::relay::relay_settings::get_cached_ha_rules(&state.db).await;
            let rule_id = cfg_val
                .get("rule")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let rule = bundle.resolve_arc(rule_id);
            let budget_secs = crate::relay::ha::resolve_budget_secs(rule.budget);
            let rem_budget = budget_secs.saturating_sub(req_elapsed_secs);
            crate::relay::ha::effective_queue_wait_secs(rule.queue_wait, rem_budget, rule.min_hop)
        } else {
            0
        };

        // 步骤 ②：健康渠道全因 RPM 满载被限流，若 E <= W 则按 FIFO 预约占座等待
        if let Some(waited) = try_wait_rpm_blocked_sub(
            state,
            &picked,
            &cfg_val,
            &res.rpm_blocked_primary,
            effective_w_secs,
            now,
            &mut res.pool,
            &mut overload_retry_after,
            supply,
        )
        .await
        {
            *ha_pool = Some(res.pool);
            break waited;
        }

        // 步骤 ③：E > W（或无健康渠道），回退启用本请求未试过的降权渠道 (live_demoted) 兜底
        if let Some(selected_sub) = pick_top_tier_sub(&res.live_demoted, price_first, supply) {
            *ha_pool = Some(res.pool);
            break commit_selected_ha_sub(state, picked, &cfg_val, selected_sub, now, supply);
        }

        // 若仅剩降权子渠道且降权子渠道也因 RPM 满载被限流
        if let Some(waited) = try_wait_rpm_blocked_sub(
            state,
            &picked,
            &cfg_val,
            &res.rpm_blocked_demoted,
            effective_w_secs,
            now,
            &mut res.pool,
            &mut overload_retry_after,
            supply,
        )
        .await
        {
            *ha_pool = Some(res.pool);
            break waited;
        }

        *ha_pool = Some(res.pool);

        // 步骤 ④：E > W 且无可用降权渠道，立即返回 429 Engine is overloaded + Retry-After: ⌈E⌉
        channels.retain(|c| c.id != group_id);
        if channels.is_empty() {
            if let Some(retry_after) = overload_retry_after {
                crate::relay_debug!(
                    "[SelectChannel] HA组 {} 全子渠RPM满载且预计等待 {}s 超出可等时间 {}s，立即返回 429",
                    group_id,
                    retry_after,
                    effective_w_secs
                );
                return Err(crate::relay::ha::engine_overloaded_429(retry_after));
            }
            crate::relay_debug!("[SelectChannel] HA组 {} 子渠已耗尽", group_id);
            return Err(no_usable_channels(model));
        }
    };

    // 4. Resolve preset (channel config template)
    if let Some(pid) = ch.preset_id {
        if let Some(preset) = all_channel_configs.get(&pid) {
            if preset.status != 1 {
                crate::relay_debug!("[SelectChannel] 预设已禁用 渠道={} 预设id={}", ch.id, pid);
                return Err(AppError::NotFound(format!(
                    "上游渠道配置已禁用 (preset_id={})",
                    pid
                )));
            }
            apply_config_base(&mut ch, preset);
            stamp_hosting_supply_from_cfg(&mut ch, preset, supply);
        } else {
            crate::relay_debug!(
                "[SelectChannel] 预设缺失 渠道={} 子渠标识={:?} 预设id={}",
                ch.id,
                ch.group_aid,
                pid
            );
        }
    }

    // 5. 画质增强凭证集成：从 config 中的凭证 ID 实时查询最新密钥（保证插件端修改凭证后渠道分组数据一致）
    apply_volcengine_credential(state, &mut ch).await;
    apply_comfyui_channel(state, &mut ch).await;

    crate::relay_debug!(
        "[SelectChannel] 选中 模型={} 分组={}/{} 候选={}->{} 渠道id={} 上游YID={} 名称='{}' 类型={} 子渠标识={:?} 地址={}",
        model,
        user_group,
        level_id,
        raw_cnt,
        filtered_cnt,
        ch.id,
        crate::relay::ha::yid_label(ch.yid.as_deref()),
        ch.name,
        ch.provider_type,
        ch.group_aid,
        ch.base_url
    );

    Ok(ch)
}

fn no_usable_channels(model: &str) -> AppError {
    AppError::NotFound(format!("模型无可用渠道: {}", model))
}

/// 供站报价与调用方身份零拷贝上下文（打包只读引用，收口选渠内部多个函数的冗余传参）
#[derive(Clone, Copy)]
struct SupplyLookup<'a> {
    model: &'a str,
    mids: &'a [String],
    #[cfg(feature = "commercial_plugins")]
    offers: &'a crate::api::plugins::api_hosting::cache::SupplyOfferMap,
    caller_user_id: Option<&'a str>,
    team_owner_uid: Option<&'a str>,
}

impl<'a> SupplyLookup<'a> {
    #[cfg(feature = "commercial_plugins")]
    #[inline]
    fn offer(
        self,
        account_id: i64,
    ) -> Option<&'a crate::api::plugins::api_hosting::models::CachedSupplyOffer> {
        crate::api::plugins::api_hosting::cache::find_supply_offer(
            self.offers,
            account_id,
            self.model,
            self.mids,
        )
    }

    #[inline]
    fn has_offer(self, account_id: i64) -> bool {
        #[cfg(feature = "commercial_plugins")]
        {
            self.offer(account_id).is_some()
        }
        #[cfg(not(feature = "commercial_plugins"))]
        {
            let _ = account_id;
            false
        }
    }

    #[inline]
    fn offer_discount(self, account_id: i64) -> Option<f64> {
        #[cfg(feature = "commercial_plugins")]
        {
            self.offer(account_id).map(|o| o.effective_discount)
        }
        #[cfg(not(feature = "commercial_plugins"))]
        {
            let _ = account_id;
            None
        }
    }

    /// 防自采自供刷分判定：托管供站节点的归属人与调用方（或同团队付款人）相同时跳过
    #[inline]
    fn self_blocked(self, owner_uid: &str) -> bool {
        !owner_uid.is_empty()
            && (self.caller_user_id.is_some_and(|u| u == owner_uid)
                || self.team_owner_uid.is_some_and(|u| u == owner_uid))
    }
}

/// 将命中的托管供站子渠道报价元数据注入内存 Channel（锁定本次供站折扣并兜底补齐上游模型别名）
#[inline]
fn stamp_hosting_supply_from_cfg(
    ch: &mut Channel,
    cfg: &crate::models::ChannelConfig,
    supply: SupplyLookup<'_>,
) {
    #[cfg(feature = "commercial_plugins")]
    {
        let Some(acc_id) = cfg.hosting_account_id else {
            return;
        };
        if let Some(offer) = supply.offer(acc_id) {
            ch.hosting_mode = crate::models::channel::HOSTING_MODE_SUPPLY.to_string();
            ch.hosting_account_id = Some(acc_id);
            ch.hosting_owner_uid = Some(offer.owner_user_id.clone());
            ch.hosting_locked_discount = Some(offer.effective_discount);
            // 兜底模型别名映射：当管理员在「渠道管理」手动绑入桥接预设而未配 ha_model_mapping 时，自动补齐用户在托管中设置的上游模型别名
            let alias = offer.upstream_model_id.trim();
            if !alias.is_empty() {
                let mut map = ch.get_model_mapping();
                if !map.contains_key(supply.model) {
                    map.insert(supply.model.to_string(), alias.to_string());
                    if let Ok(json_str) = serde_json::to_string(&map) {
                        ch.model_mapping = json_str;
                    }
                }
            }
        }
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = (ch, cfg, supply);
}

/// 从指定候选子渠道池中按最高 Priority 档 -> [可选价格优先] -> 剩余 RPM 槽位最多 -> Weight 加权分流选出 1 个子渠道
/// （直接复用 `live_ha_subs` 已算出的剩余槽位，单趟收口，最多 1 次 Vec 分配）
fn pick_top_tier_sub<'a>(
    sub_configs: &'a [(crate::models::ChannelConfig, i64)],
    price_first: bool,
    supply: SupplyLookup<'_>,
) -> Option<&'a crate::models::ChannelConfig> {
    let best_prio = sub_configs.iter().map(|(c, _)| c.priority).max()?;
    let mut best_price = f64::INFINITY;
    let mut top_subs: Vec<(&'a crate::models::ChannelConfig, i64)> = Vec::new();
    for (c, slots) in sub_configs.iter().filter(|(c, _)| c.priority == best_prio) {
        if !price_first {
            top_subs.push((c, *slots));
            continue;
        }
        let price = c.hosting_account_id.map_or_else(
            || c.rate.max(0.0),
            |id| supply.offer_discount(id).unwrap_or(f64::MAX),
        );
        if price + 1e-6 < best_price {
            best_price = price;
            top_subs.clear();
        }
        if (price - best_price).abs() <= 1e-6 {
            top_subs.push((c, *slots));
        }
    }
    Some(pick_sub_with_rpm_and_weight(&top_subs))
}

#[inline]
fn commit_selected_ha_sub(
    state: &AppState,
    mut picked: Channel,
    cfg_val: &serde_json::Value,
    selected_sub: &crate::models::ChannelConfig,
    now: Instant,
    supply: SupplyLookup<'_>,
) -> Channel {
    let group_id = picked.id;
    let sub_key = crate::relay::ha::SubKeyBuf::new(group_id, selected_sub.id);
    let (generation, owner) = crate::relay::ha::mark_node_selected_in(&state.failed_channels, sub_key.as_str(), now);
    picked.ha_probe_generation = generation;
    picked.ha_probe_owner = owner;
    crate::relay::ha::sub_rpm_record_in(
        &state.sub_rpm_windows,
        (group_id, selected_sub.id),
        selected_sub.rpm_limit,
        now,
    );
    apply_ha_sub_resolved(&mut picked, selected_sub);
    apply_ha_model_mapping_from_val(&mut picked, cfg_val, selected_sub.id);
    stamp_hosting_supply_from_cfg(&mut picked, selected_sub, supply);
    picked
}

#[allow(clippy::too_many_arguments)]
async fn try_wait_rpm_blocked_sub(
    state: &AppState,
    picked: &Channel,
    cfg_val: &serde_json::Value,
    blocked_subs: &[crate::models::ChannelConfig],
    effective_w_secs: u64,
    now: Instant,
    pool: &mut super::ha::HaPoolSnap,
    overload_retry_after: &mut Option<u64>,
    supply: SupplyLookup<'_>,
) -> Option<Channel> {
    if blocked_subs.is_empty() {
        return None;
    }
    let group_id = picked.id;
    match crate::relay::ha::try_reserve_earliest_rpm_slot_in(
        &state.sub_rpm_windows,
        group_id,
        blocked_subs,
        effective_w_secs,
        now,
    ) {
        Ok((reserved_sub, wait, ready_at)) => {
            let sub_key = crate::relay::ha::SubKeyBuf::new(group_id, reserved_sub.id);
            let (probe_generation, probe_owner) = crate::relay::ha::mark_node_selected_in(
                &state.failed_channels,
                sub_key.as_str(),
                now,
            );
            let guard = crate::relay::ha::RpmReservationGuard::new(
                &state.sub_rpm_windows,
                (group_id, reserved_sub.id),
                ready_at,
            );
            let wait_start = Instant::now();
            if !wait.is_zero() {
                crate::relay_debug!(
                    "[SelectChannel] HA组 {} 子渠 {} RPM满载，进入FIFO排队等待 {}ms (W={}s)",
                    group_id,
                    reserved_sub.id,
                    wait.as_millis(),
                    effective_w_secs
                );
                tokio::time::sleep(wait).await;
            }
            guard.commit();
            pool.wait_ms = wait_start.elapsed().as_millis().min(u16::MAX as u128) as u16;
            pool.rpm = pool.rpm.saturating_sub(1);
            pool.live = pool.live.saturating_add(1);
            let mut resolved = picked.clone();
            apply_ha_sub_resolved(&mut resolved, &reserved_sub);
            apply_ha_model_mapping_from_val(&mut resolved, cfg_val, reserved_sub.id);
            stamp_hosting_supply_from_cfg(&mut resolved, &reserved_sub, supply);
            resolved.ha_probe_generation = probe_generation;
            resolved.ha_probe_owner = probe_owner;
            Some(resolved)
        }
        Err(retry_after) => {
            *overload_retry_after = Some(
                overload_retry_after
                    .map_or(retry_after, |prev| prev.min(retry_after)),
            );
            None
        }
    }
}

/// 同档位（相同 Priority）子渠道选路：
/// - 若存在配置了 `rpm_limit > 0` 的子渠道，优先挑选当前 60s 窗口内剩余 RPM 槽位最多的子渠道（未设限视为无限槽位 `i64::MAX`）；
/// - 剩余槽位并列最多时，按 `weight` 比例加权随机分流。
fn pick_sub_with_rpm_and_weight<'a>(
    top_subs: &[(&'a crate::models::ChannelConfig, i64)],
) -> &'a crate::models::ChannelConfig {
    if top_subs.len() == 1 || !top_subs.iter().any(|(c, _)| c.rpm_limit > 0) {
        return pick_weighted_by(top_subs, |(c, _)| c.weight).0;
    }
    let mut max_slots = i64::MIN;
    let mut best_subs: Vec<&'a crate::models::ChannelConfig> = Vec::with_capacity(top_subs.len());
    for &(c, slots) in top_subs {
        if slots > max_slots {
            max_slots = slots;
            best_subs.clear();
            best_subs.push(c);
        } else if slots == max_slots {
            best_subs.push(c);
        }
    }
    *pick_weighted_by(&best_subs, |c| c.weight)
}

struct LiveHaSubsResult {
    live_primary: Vec<(crate::models::ChannelConfig, i64)>,
    live_demoted: Vec<(crate::models::ChannelConfig, i64)>,
    rpm_blocked_primary: Vec<crate::models::ChannelConfig>,
    rpm_blocked_demoted: Vec<crate::models::ChannelConfig>,
    pool: super::ha::HaPoolSnap,
}

#[allow(clippy::too_many_arguments)]
fn live_ha_subs(
    bound_ids: &[i64],
    all_channel_configs: &std::collections::HashMap<i64, crate::models::ChannelConfig>,
    cfg_val: &serde_json::Value,
    group_id: i64,
    exclude_aids: &[String],
    model_disabled_subs: &std::collections::HashSet<i64>,
    state: &AppState,
    tz_name: &str,
    now_week: &str,
    now_month: &str,
    now: Instant,
    req_cost: f64,
    supply: SupplyLookup<'_>,
) -> LiveHaSubsResult {
    let mut live_primary = Vec::new();
    let mut live_demoted = Vec::new();
    let mut rpm_blocked_primary = Vec::new();
    let mut rpm_blocked_demoted = Vec::new();
    let mut off = 0u16;
    let mut melt = 0u16;
    let mut demote = 0u16;
    let mut quota = 0u16;
    let mut rpm = 0u16;
    let mut excl = 0u16;
    let mut gone = 0u16;
    for id in bound_ids {
        let Some(raw_sub) = all_channel_configs.get(id) else {
            gone += 1;
            continue;
        };
        // 前置零克隆过滤：模型级禁用或供站报价无效/自采拦截直接跳过，免去无谓的 ChannelConfig 深拷贝
        if model_disabled_subs.contains(id) {
            off += 1;
            continue;
        }
        if let Some(acc_id) = raw_sub.hosting_account_id {
            if !supply.has_offer(acc_id) {
                off += 1;
                continue;
            }
            // 同账号/同团队自采自供硬隔离，严防借平台补贴无损套利刷分
            if supply.self_blocked(&raw_sub.hosting_owner_uid) {
                excl += 1;
                continue;
            }
        }
        let sub = crate::models::channel::resolve_upstream_config_with_val(cfg_val, raw_sub);
        if sub.status != 1 {
            off += 1;
            continue;
        };
        let key_buf = crate::relay::ha::SubKeyBuf::new(group_id, sub.id);
        let key = key_buf.as_str();
        if exclude_aids.iter().any(|a| a == key) {
            excl += 1;
            continue;
        };
        let tier = crate::relay::ha::classify_node_in(&state.failed_channels, key, now);
        if tier == crate::relay::ha::HaSubTier::Blocked {
            melt += 1;
            continue;
        };
        if !sub.has_available_quota_with_cost(tz_name, now_week, now_month, req_cost) {
            quota += 1;
            continue;
        };
        if tier == crate::relay::ha::HaSubTier::DemotedFallback {
            demote += 1;
        };
        let rem_slots = if sub.rpm_limit > 0 {
            match crate::relay::ha::sub_rpm_remaining_in(
                &state.sub_rpm_windows,
                (group_id, sub.id),
                sub.rpm_limit,
                now,
            ) {
                Some(0) => {
                    rpm += 1;
                    if tier == crate::relay::ha::HaSubTier::DemotedFallback {
                        rpm_blocked_demoted.push(sub);
                    } else {
                        rpm_blocked_primary.push(sub);
                    }
                    continue;
                }
                Some(n) => n,
                None => i64::MAX,
            }
        } else {
            i64::MAX
        };
        match tier {
            crate::relay::ha::HaSubTier::Primary => live_primary.push((sub, rem_slots)),
            crate::relay::ha::HaSubTier::DemotedFallback => live_demoted.push((sub, rem_slots)),
            crate::relay::ha::HaSubTier::Blocked => {}
        }
    }
    let n = if !live_primary.is_empty() {
        live_primary.len() as u16
    } else {
        live_demoted.len() as u16
    };
    LiveHaSubsResult {
        live_primary,
        live_demoted,
        rpm_blocked_primary,
        rpm_blocked_demoted,
        pool: super::ha::HaPoolSnap {
            bind: bound_ids.len() as u16,
            live: n,
            off,
            melt,
            demote,
            quota,
            rpm,
            excl,
            gone,
            ..Default::default()
        },
    }
}

/// 将 channel_configs 的 base/key/rate/priority/weight/yid 写入内存 Channel（选渠 / 重载共用，自动叠加分组内独立覆盖参数）
#[inline]
fn apply_config_base(ch: &mut crate::models::Channel, cfg: &crate::models::ChannelConfig) {
    let resolved = ch.resolve_upstream_config(cfg);
    write_resolved_base(ch, &resolved);
}

#[inline]
fn write_resolved_base(ch: &mut crate::models::Channel, r: &crate::models::ChannelConfig) {
    ch.base_url = r.base_url.clone();
    ch.backup_base_urls = r.parsed_backup_base_urls();
    ch.api_key = r.api_key.clone();
    ch.rate = r.rate;
    ch.priority = r.priority;
    ch.weight = r.weight;
    ch.yid = Some(r.yid.clone());
    if let Some(acc_id) = r.hosting_account_id {
        ch.hosting_mode = crate::models::channel::HOSTING_MODE_SUPPLY.to_string();
        ch.hosting_account_id = Some(acc_id);
        ch.hosting_owner_uid = (!r.hosting_owner_uid.is_empty()).then(|| r.hosting_owner_uid.clone());
    }
}

/// HA 子配注入（写入已完成覆盖解析的 `sub`，避免选渠热路径二次反序列化 `ch.config`）
#[inline]
fn apply_ha_sub_resolved(ch: &mut crate::models::Channel, sub: &crate::models::ChannelConfig) {
    write_resolved_base(ch, sub);
    ch.group_aid = Some(format!("ha_group_{}_config_{}", ch.id, sub.id));
    ch.name = sub.name.clone();
    ch.provider_type = sub.provider_type.clone();
    ch.preset_id = None; // 防止后续父行 preset 覆盖子配
}

/// HA 子配 + `ha_model_mapping`（重载 / 渠道测试统一入口，避免漏映射）
#[inline]
pub(crate) fn apply_ha_sub_mapped(
    ch: &mut crate::models::Channel,
    cfg: &crate::models::ChannelConfig,
) {
    let resolved = ch.resolve_upstream_config(cfg);
    apply_ha_sub_resolved(ch, &resolved);
    apply_ha_model_mapping(ch, cfg.id);
}

/// 按子配 id 从已解析的 `config_val` 构造当前子渠道专属 `ha_model_mapping`（严格与父渠非 HA `model_mapping` 隔离）
#[inline]
fn apply_ha_model_mapping_from_val(
    ch: &mut crate::models::Channel,
    config_val: &serde_json::Value,
    sub_id: i64,
) {
    ch.model_mapping = "{}".to_string();
    let Some(ha_mapping) = config_val
        .get("ha_model_mapping")
        .and_then(|v| v.as_object())
    else {
        return;
    };
    let sub_id_str = sub_id.to_string();
    let mut sub_mapping: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    for (model_id, sub_map) in ha_mapping {
        if let Some(alias) = sub_map
            .get(&sub_id_str)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            sub_mapping.insert(model_id.as_str(), alias);
        }
    }
    if !sub_mapping.is_empty() {
        if let Ok(serialized) = serde_json::to_string(&sub_mapping) {
            ch.model_mapping = serialized;
        }
    }
}

/// 按子配 id 构造当前子渠道专属 `ha_model_mapping`（严格与父渠非 HA `model_mapping` 隔离，未配置子渠道默认按原模型 ID 调用）
#[inline]
pub(crate) fn apply_ha_model_mapping(ch: &mut crate::models::Channel, sub_id: i64) {
    let config_val = serde_json::from_str(&ch.config).unwrap_or_default();
    apply_ha_model_mapping_from_val(ch, &config_val, sub_id);
}

/// 将已查到的子配/预设写入内存 Channel（HA 走 apply_ha_sub_mapped；物理走 base）
#[inline]
fn apply_reload_cfg(ch: &mut crate::models::Channel, cfg: &crate::models::ChannelConfig) {
    if ch.provider_type == "high_availability_group" {
        apply_ha_sub_mapped(ch, cfg);
    } else {
        apply_config_base(ch, cfg);
        ch.preset_id = Some(cfg.id);
    }
}

/// 按 ID 加载并水合渠道，产出与 `select_channel` 一致的运行时 Channel（含最终 base_url/api_key/yid/rate/映射）。
/// `channel_config_id`：日志中的子配快照；HA 异步轮询必传，以还原当时选中的子配。
pub async fn fetch_channel(
    state: &crate::AppState,
    channel_id: i64,
    channel_config_id: Option<i64>,
) -> Option<Channel> {
    let cached_ch = get_cached_active_channels(&state.db)
        .await
        .ok()
        .and_then(|list| list.iter().find(|c| c.id == channel_id).cloned());
    let mut ch: Channel = match cached_ch {
        Some(c) => c,
        None => {
            let mut db_ch: Channel =
                sqlx::query_as(&state.db.format_query("SELECT * FROM channels WHERE id = ?"))
                    .bind(channel_id)
                    .fetch_optional(&state.db.pool)
                    .await
                    .ok()??;
            crate::auth::upstream_crypto::decrypt_channel_in_place(&mut db_ch);
            db_ch
        }
    };

    hydrate_for_reload(state, &mut ch, channel_config_id).await;
    Some(ch)
}

async fn fetch_channel_config(
    state: &crate::AppState,
    id: i64,
) -> Option<crate::models::ChannelConfig> {
    if let Ok(configs) = get_cached_channel_configs(&state.db).await {
        if let Some(cfg) = configs.get(&id) {
            return Some(cfg.clone());
        }
    }
    let mut cfg: crate::models::ChannelConfig =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channel_configs WHERE id = ?"))
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await
            .ok()??;
    crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut cfg);
    Some(cfg)
}

/// 重载路径水合：channel_config_id → 父行 preset_id → volc。
/// 与 select 不同：此处无 HA 加权选子，只能靠日志快照还原当时子配。
async fn hydrate_for_reload(
    state: &crate::AppState,
    ch: &mut crate::models::Channel,
    channel_config_id: Option<i64>,
) {
    if let Some(cid) = channel_config_id {
        if let Some(cfg) = fetch_channel_config(state, cid).await {
            apply_reload_cfg(ch, &cfg);
            apply_volcengine_credential(state, ch).await;
            apply_comfyui_channel(state, ch).await;
            return;
        }
    }
    if ch.provider_type == "high_availability_group" {
        ch.model_mapping = "{}".to_string();
        return;
    }
    if let Some(pid) = ch.preset_id {
        if let Some(preset) = fetch_channel_config(state, pid).await {
            apply_config_base(ch, &preset);
        }
    }
    apply_volcengine_credential(state, ch).await;
    apply_comfyui_channel(state, ch).await;
}

/// 解析最终上游模型名（全站唯一入口）。
/// 优先级：分辨率映射 > 渠道映射（含 HA 子渠明文）> 模型表别名 > 原始 id。
/// `resolution`：已规范化更佳；`None` 则跳过分辨率映射。
pub fn resolve_model(
    channel: &Channel,
    requested_model: &str,
    db_model: Option<&crate::models::Model>,
    resolution: Option<&str>,
) -> (String, Option<String>) {
    if let Some(res) = resolution {
        if let Some((alias, res_key)) = resolve_res_alias(channel, requested_model, res) {
            return (alias, Some(format!("分辨率映射@{}", res_key)));
        }
    }
    // 优先按模型唯一 mid 精确命中渠道映射（同一托管源下多个不同上游模型复用同一对外 model_id 时互不覆盖）
    if let Some(m) = db_model {
        let mid = m.mid.trim();
        if !mid.is_empty() {
            if let Some(target) = channel.resolve_model_by_exact_key(mid) {
                let src = (target != requested_model).then(|| "渠道映射".into());
                return (target, src);
            }
        }
    }
    let resolved = channel.resolve_model(requested_model);
    if resolved != requested_model {
        return (resolved, Some("渠道映射".into()));
    }
    if let Some(m) = db_model {
        if !m.model_id_alias.is_empty() {
            return (m.model_id_alias.clone(), Some("模型映射".into()));
        }
    }
    (resolved, None)
}

/// 图片/视频请求入口（复用循环外预提取的 `ExtractedFeatures`，0 重复解析 body）
#[inline]
pub fn resolve_model_with_features(
    channel: &Channel,
    requested_model: &str,
    db_model: Option<&crate::models::Model>,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> (String, Option<String>) {
    let res_scene = channel
        .config
        .contains("res_model_mapping")
        .then(|| {
            let res = features.resolution.as_deref().filter(|s| !s.is_empty())?;
            Some(format!("{}:{}", res, features.mapping_scene()))
        })
        .flatten();
    resolve_model(channel, requested_model, db_model, res_scene.as_deref())
}

/// 正文定稿后的唯一一次模型对齐。未配置分辨率映射时直接返回。
/// 仍等于旧模型名的 `model` / `req_key` 改成新模型；有模型字段但都不等于旧名时保持原解析（厂商写死官方名）。
pub fn align_sent_model(
    channel: &Channel,
    requested_model: &str,
    db_model: Option<&crate::models::Model>,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
    upstream_body: &mut serde_json::Value,
    resolved_model: &mut String,
    mapping_source: &mut Option<String>,
) {
    if !channel.config.contains("res_model_mapping") {
        return;
    }
    let (new_model, new_src) =
        resolve_model_with_features(channel, requested_model, db_model, features);
    if new_model == *resolved_model {
        *mapping_source = new_src;
        return;
    }
    let old = resolved_model.as_str();
    let mut saw = false;
    let mut wrote = false;
    if let Some(obj) = upstream_body.as_object_mut() {
        for key in ["model", "req_key"] {
            if let Some(slot) = obj.get_mut(key).filter(|v| v.is_string()) {
                saw = true;
                if slot.as_str() == Some(old) {
                    *slot = serde_json::Value::String(new_model.clone());
                    wrote = true;
                }
            }
        }
    }
    if saw && !wrote {
        return;
    }
    *resolved_model = new_model;
    *mapping_source = new_src;
}

/// 图片/视频单次请求入口（渠道拨测/单测使用）：前置检查 `res_model_mapping` 后按需抽特征走 [`resolve_model`]
#[inline]
pub fn resolve_model_body(
    channel: &Channel,
    requested_model: &str,
    db_model: Option<&crate::models::Model>,
    body: Option<&serde_json::Value>,
) -> (String, Option<String>) {
    if !channel.config.contains("res_model_mapping") {
        return resolve_model(channel, requested_model, db_model, None);
    }
    let feat = body
        .map(crate::relay::usage_extractor::extract_request_features)
        .unwrap_or_default();
    resolve_model_with_features(channel, requested_model, db_model, &feat)
}

#[inline]
fn scene_label_cn(scene: &str) -> &str {
    match scene {
        "text" => "文生",
        "image" => "图生",
        "video" => "视频参考",
        _ => scene,
    }
}

/// `config.res_model_mapping`: `{ model_id: { "default"|sub_id: { "480p"|"1k"|"2k:text"|"2k:image"|"720p:video": alias } } }`
/// 回退：先查该子渠当前分辨率+场景（如 `2k:image`）-> 再查该子渠当前分辨率通用值（如 `2k`）-> 回退该子渠明文别名或原始 ID（绝不跨模式回退单渠道 default）；普通单渠道查 default 档位
fn resolve_res_alias(
    channel: &Channel,
    requested_model: &str,
    resolution: &str,
) -> Option<(String, String)> {
    let config: serde_json::Value = serde_json::from_str(&channel.config).ok()?;
    let scopes = config
        .get("res_model_mapping")?
        .get(requested_model)?
        .as_object()?;
    let norm = crate::relay::usage_extractor::normalize_resolution_label(resolution);
    if norm.is_empty() {
        return None;
    }
    let (base_res, scene) = norm
        .split_once(':')
        .map_or((norm.as_str(), None), |(r, sc)| (r, Some(sc)));
    let pick = |scope: &str| -> Option<(String, String)> {
        let map = scopes.get(scope)?.as_object()?;
        if let Some(sc) = scene {
            if let Some(alias) = res_alias_in_map(map, &norm) {
                return Some((alias, format!("{}({})", base_res, scene_label_cn(sc))));
            }
        }
        res_alias_in_map(map, base_res).map(|alias| (alias, base_res.to_string()))
    };
    if let Some(sid) = crate::relay::ha::ha_config_id_from_aid(channel) {
        return pick(&sid.to_string());
    }
    if channel.provider_type == "high_availability_group" {
        return None;
    }
    pick("default")
}

#[inline]
fn res_alias_in_map(
    map: &serde_json::Map<String, serde_json::Value>,
    res_key: &str,
) -> Option<String> {
    let non_empty = |v: &serde_json::Value| {
        v.as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    if let Some(a) = map.get(res_key).and_then(non_empty) {
        return Some(a);
    }
    // 兼容历史未规范 key（如 "480" / "720P" / "720P:image"）
    map.iter().find_map(|(k, v)| {
        (crate::relay::usage_extractor::normalize_resolution_label(k) == res_key)
            .then(|| non_empty(v))
            .flatten()
    })
}

/// 画质增强凭证集成：根据 config 中的凭证 ID 实时查询 plugin_configs 表获取最新密钥并覆盖到渠道
/// （供 select_channel / fetch_channel / 渠道测试共用）
pub(crate) async fn apply_volcengine_credential(
    state: &crate::AppState,
    ch: &mut crate::models::Channel,
) {
    if ch.provider_type != "volcengine" || !ch.config.contains("volcengine_enhance_credential_id") {
        return;
    }
    let cred_id = match serde_json::from_str::<serde_json::Value>(&ch.config)
        .ok()
        .and_then(|cfg| {
            cfg.get("volcengine_enhance_credential_id")?
                .as_str()
                .map(|s| s.to_string())
        }) {
        Some(id) => id,
        None => return,
    };
    let keys_str: Option<String> = sqlx::query_scalar(
        &state.db.format_query(
            "SELECT config_value FROM plugin_configs WHERE plugin_name = 'volcengine_enhance' AND config_key = 'keys'"
        )
    ).fetch_optional(&state.db.pool).await.ok().flatten();
    if let Some(ref ks) = keys_str {
        if let Ok(keys) = serde_json::from_str::<Vec<serde_json::Value>>(ks) {
            if let Some(k) = keys
                .iter()
                .find(|k| k.get("id").and_then(|v| v.as_str()) == Some(&cred_id))
            {
                ch.api_key = k
                    .get("api_key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let bu = k
                    .get("base_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                ch.base_url = if bu.is_empty() {
                    "https://mediakit.cn-beijing.volces.com".to_string()
                } else {
                    bu.to_string()
                };
            }
        }
    }
}

#[cfg(feature = "plugin_comfyui")]
pub(crate) use crate::api::plugins::comfyui_bridge::apply_channel_url as apply_comfyui_channel;

#[cfg(not(feature = "plugin_comfyui"))]
pub(crate) async fn apply_comfyui_channel(_: &crate::AppState, _: &mut crate::models::Channel) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Channel, ChannelConfig};
    use crate::time_system::DbTs;

    #[test]
    fn cache_load_started_before_invalidation_cannot_restore_old_value() {
        let state = Arc::new(RwLock::new(CacheState::<i64>::default()));
        let ready = Arc::new(std::sync::Barrier::new(2));
        let release = Arc::new(std::sync::Barrier::new(2));
        let loader = state.clone();
        let loader_ready = ready.clone();
        let loader_release = release.clone();
        let task = std::thread::spawn(move || {
            let generation = loader.read().unwrap().generation;
            loader_ready.wait();
            loader_release.wait();
            loader.write().unwrap().install(generation, 1)
        });
        ready.wait();
        state.write().unwrap().invalidate();
        release.wait();
        assert!(!task.join().unwrap());
        let mut guard = state.write().unwrap();
        assert!(guard.value.is_none());
        let generation = guard.generation;
        assert!(guard.install(generation, 2));
        assert_eq!(guard.value, Some(2));
    }

    fn make_test_channel(model_mapping: &str, config: &str) -> Channel {
        Channel {
            id: 7,
            name: "HA Group".to_string(),
            provider_type: "high_availability_group".to_string(),
            base_url: String::new(),
            api_key: String::new(),
            models: r#"["gpt-4o","seedance-1.0"]"#.to_string(),
            model_mapping: model_mapping.to_string(),
            user_groups: "[]".to_string(),
            exclude_user_groups: "[]".to_string(),
            group_aid: Some("1007".to_string()),
            preset_id: None,
            category_id: None,
            yid: None,
            sort_order: 0,
            priority: 0,
            weight: 1,
            status: 1,
            balance: None,
            max_rps: None,
            quota_limit: -1.0,
            quota_used: 0.0,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            last_reset_day: String::new(),
            last_reset_week: String::new(),
            last_reset_month: String::new(),
            quota_billing_mode: 0,
            config: config.to_string(),
            rate: 1.0,
            created_at: DbTs::default(),
            updated_at: DbTs::default(),
            last_used_at: None,
            ha_probe_generation: None,
            ha_probe_owner: false,
            hosting_mode: String::new(),
            hosting_account_id: None,
            hosting_owner_uid: None,
            hosting_locked_discount: None,
            hosting_self_fee_rate: 0.0,
            hosting_max_retries: 0,
            backup_base_urls: Vec::new(),
        }
    }

    fn make_sub_config(id: i64, name: &str) -> ChannelConfig {
        ChannelConfig {
            id,
            yid: format!("Y{}", id),
            name: name.to_string(),
            provider_type: "openai".to_string(),
            base_url: "https://api.example.com".to_string(),
            backup_base_urls: "[]".to_string(),
            api_key: "sk-test".to_string(),
            remark: None,
            created_at: DbTs::default(),
            updated_at: DbTs::default(),
            sort_order: 0,
            rate: 1.0,
            priority: 0,
            weight: 1,
            quota_limit: -1.0,
            quota_used: 0.0,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            last_reset_day: String::new(),
            last_reset_week: String::new(),
            last_reset_month: String::new(),
            daily_reset_hour: 0,
            daily_reset_minute: 0,
            daily_reset_cooldown_minutes: 0,
            quota_billing_mode: 0,
            status: 1,
            category_id: None,
            category_ids: "[]".to_string(),
            upstream_system: String::new(),
            upstream_group: String::new(),
            upstream_sync_interval_minutes: 0,
            upstream_sync_rate_add: 0.0,
            upstream_sync_mode: "apply".to_string(),
            upstream_synced_rate: None,
            upstream_currency: String::new(),
            site_currency: String::new(),
            upstream_currency_rate: 1.0,
            upstream_user_id: String::new(),
            upstream_access_token: String::new(),
            upstream_synced_at: None,
            volc_ak: String::new(),
            volc_sk: String::new(),
            upstream_balance: None,
            upstream_balance_updated_at: None,
            rpm_limit: 0,
            hosting_account_id: None,
            hosting_owner_uid: String::new(),
        }
    }

    #[test]
    fn ha_sub_mapping_isolates_from_stale_parent_model_mapping() {
        // 模拟渠道从非高可用切换为高可用时，父表 model_mapping 残留了旧别名，
        // 且高可用中仅子渠道 10 配置了别名，子渠道 20 未配置别名（应走原始模型 ID）
        let mut ch = make_test_channel(
            r#"{"gpt-4o":"legacy-single-alias"}"#,
            r#"{"sub_channels":[10,20],"ha_model_mapping":{"gpt-4o":{"10":"sub10-alias"}}}"#,
        );
        let sub10 = make_sub_config(10, "Sub 10");
        let sub20 = make_sub_config(20, "Sub 20");

        let mut ch10 = ch.clone();
        apply_ha_sub_mapped(&mut ch10, &sub10);
        let (resolved_10, src_10) = resolve_model(&ch10, "gpt-4o", None, None);
        assert_eq!(resolved_10, "sub10-alias");
        assert_eq!(src_10.as_deref(), Some("渠道映射"));

        let mut ch20 = ch.clone();
        apply_ha_sub_mapped(&mut ch20, &sub20);
        let (resolved_20, src_20) = resolve_model(&ch20, "gpt-4o", None, None);
        assert_eq!(resolved_20, "gpt-4o");
        assert!(src_20.is_none());

        // 即使在同一 Channel 实例上从 sub10 切换到 sub20，也不得残留 sub10 的映射
        apply_ha_sub_mapped(&mut ch, &sub10);
        assert_eq!(resolve_model(&ch, "gpt-4o", None, None).0, "sub10-alias");
        apply_ha_sub_mapped(&mut ch, &sub20);
        assert_eq!(resolve_model(&ch, "gpt-4o", None, None).0, "gpt-4o");
    }

    #[test]
    fn ha_sub_mapping_clears_parent_mapping_when_ha_mapping_absent() {
        let mut ch = make_test_channel(
            r#"{"gpt-4o":"legacy-single-alias"}"#,
            r#"{"sub_channels":[10,20]}"#,
        );
        let sub20 = make_sub_config(20, "Sub 20");
        apply_ha_sub_mapped(&mut ch, &sub20);
        let (resolved, src) = resolve_model(&ch, "gpt-4o", None, None);
        assert_eq!(resolved, "gpt-4o");
        assert!(src.is_none());
    }

    #[test]
    fn ha_res_mapping_does_not_fallback_to_non_ha_default_scope() {
        let ch_base = make_test_channel(
            "{}",
            r#"{
                "sub_channels":[10,20],
                "ha_model_mapping":{"seedance-1.0":{"10":"seedance-sub10-plain"}},
                "res_model_mapping":{
                    "seedance-1.0":{
                        "default":{"1080p":"legacy-default-1080p"},
                        "10":{"720p":"sub10-720p"}
                    }
                }
            }"#,
        );
        let sub10 = make_sub_config(10, "Sub 10");
        let sub20 = make_sub_config(20, "Sub 20");

        let mut ch10 = ch_base.clone();
        apply_ha_sub_mapped(&mut ch10, &sub10);
        // 子渠道 10 配置了 720p 分辨率映射 -> 命中 sub10-720p
        assert_eq!(
            resolve_model(&ch10, "seedance-1.0", None, Some("720p")).0,
            "sub10-720p"
        );
        // 子渠道 10 未配置 1080p 分辨率映射 -> 回退子渠道 10 明文别名 seedance-sub10-plain，绝不误用 default
        assert_eq!(
            resolve_model(&ch10, "seedance-1.0", None, Some("1080p")).0,
            "seedance-sub10-plain"
        );

        let mut ch20 = ch_base.clone();
        apply_ha_sub_mapped(&mut ch20, &sub20);
        // 子渠道 20 未配置任何映射 -> 回退原始模型 ID seedance-1.0，绝不误用 default
        assert_eq!(
            resolve_model(&ch20, "seedance-1.0", None, Some("1080p")).0,
            "seedance-1.0"
        );
    }

    #[test]
    fn ha_res_scene_mapping_matches_scene_and_falls_back_to_base_res_then_sub_alias() {
        let ch_base = make_test_channel(
            "{}",
            r#"{
                "sub_channels":[10],
                "ha_model_mapping":{"seedance-2.0":{"10":"seedance-sub10-plain"}},
                "res_model_mapping":{
                    "seedance-2.0":{
                        "10":{
                            "720p":"sub10-720p-base",
                            "720p:text":"sub10-720p-t2v",
                            "720p:image":"sub10-720p-i2v",
                            "1080p:video":"sub10-1080p-r2v"
                        }
                    }
                }
            }"#,
        );
        let sub10 = make_sub_config(10, "Sub 10");
        let mut ch10 = ch_base;
        apply_ha_sub_mapped(&mut ch10, &sub10);

        // 1. 720p 文生请求 -> 精确命中 720p:text
        let t2v_body = serde_json::json!({"prompt": "hello", "resolution": "720p"});
        let (m1, s1) = resolve_model_body(&ch10, "seedance-2.0", None, Some(&t2v_body));
        assert_eq!(m1, "sub10-720p-t2v");
        assert_eq!(s1.as_deref(), Some("分辨率映射@720p(文生)"));

        // 2. 720p 图生请求 -> 精确命中 720p:image
        let i2v_body = serde_json::json!({"prompt": "hello", "resolution": "720p", "image": "https://a.com/1.png"});
        let (m2, s2) = resolve_model_body(&ch10, "seedance-2.0", None, Some(&i2v_body));
        assert_eq!(m2, "sub10-720p-i2v");
        assert_eq!(s2.as_deref(), Some("分辨率映射@720p(图生)"));

        // 3. 720p 视频参考请求（未配 720p:video）-> 回退命中 720p 通用配置 sub10-720p-base
        let r2v_720_body = serde_json::json!({"prompt": "hello", "resolution": "720p", "video_url": "https://a.com/1.mp4"});
        let (m3, s3) = resolve_model_body(&ch10, "seedance-2.0", None, Some(&r2v_720_body));
        assert_eq!(m3, "sub10-720p-base");
        assert_eq!(s3.as_deref(), Some("分辨率映射@720p"));

        // 4. 1080p 视频参考请求 -> 精确命中 1080p:video
        let r2v_1080_body = serde_json::json!({"prompt": "hello", "resolution": "1080p", "video_url": "https://a.com/1.mp4"});
        let (m4, s4) = resolve_model_body(&ch10, "seedance-2.0", None, Some(&r2v_1080_body));
        assert_eq!(m4, "sub10-1080p-r2v");
        assert_eq!(s4.as_deref(), Some("分辨率映射@1080p(视频参考)"));

        // 5. 1080p 文生请求（未配 1080p:text 且未配 1080p 通用值）-> 回退子渠道明文别名 seedance-sub10-plain
        let t2v_1080_body = serde_json::json!({"prompt": "hello", "resolution": "1080p"});
        let (m5, s5) = resolve_model_body(&ch10, "seedance-2.0", None, Some(&t2v_1080_body));
        assert_eq!(m5, "seedance-sub10-plain");
        assert_eq!(s5.as_deref(), Some("渠道映射"));

        // 6. 从持久化 ExtractedFeatures 快照复用 resolve_model_with_features 命中分场景映射
        let snap: crate::relay::usage_extractor::ExtractedFeatures =
            serde_json::from_str(r#"{"resolution":"720p","has_image_ref":true,"has_video":false}"#)
                .unwrap();
        assert_eq!(
            resolve_model_with_features(&ch10, "seedance-2.0", None, &snap).0,
            "sub10-720p-i2v"
        );

        // 7. 正文已带最终分辨率：旧模型名回写，厂商写死的官方名不动；无模型字段时只更新路由模型（URL）
        let mut up = serde_json::json!({"model": "seedance-sub10-plain", "req_key": "seedance-sub10-plain", "resolution": "720p"});
        let mut resolved = "seedance-sub10-plain".to_string();
        let mut src = Some("渠道映射".to_string());
        align_sent_model(&ch10, "seedance-2.0", None, &snap, &mut up, &mut resolved, &mut src);
        assert_eq!(resolved, "sub10-720p-i2v");
        assert_eq!(up["model"], "sub10-720p-i2v");
        assert_eq!(up["req_key"], "sub10-720p-i2v");
        assert_eq!(src.as_deref(), Some("分辨率映射@720p(图生)"));

        let mut up_fixed = serde_json::json!({"model": "Ark-Fixed-Model", "resolution": "720p"});
        let mut r_fixed = "seedance-sub10-plain".to_string();
        let mut s_fixed = Some("渠道映射".to_string());
        align_sent_model(&ch10, "seedance-2.0", None, &snap, &mut up_fixed, &mut r_fixed, &mut s_fixed);
        assert_eq!(up_fixed["model"], "Ark-Fixed-Model");
        assert_eq!(r_fixed, "seedance-sub10-plain");
        assert_eq!(s_fixed.as_deref(), Some("渠道映射"));

        let mut up_url = serde_json::json!({"resolution": "720p"});
        let mut r_url = "seedance-sub10-plain".to_string();
        let mut s_url = None;
        align_sent_model(&ch10, "seedance-2.0", None, &snap, &mut up_url, &mut r_url, &mut s_url);
        assert_eq!(r_url, "sub10-720p-i2v");
        assert!(up_url.get("model").is_none());
    }

    #[test]
    fn ha_same_tier_prefers_sub_with_most_remaining_rpm_slots() {
        let windows: dashmap::DashMap<crate::relay::ha::SubRpmKey, std::collections::VecDeque<Instant>> =
            dashmap::DashMap::new();
        let group_id = 7;
        let t0 = Instant::now();

        let mut sub1 = make_sub_config(101, "Sub 101");
        sub1.rpm_limit = 3;
        let mut sub2 = make_sub_config(102, "Sub 102");
        sub2.rpm_limit = 3;
        let mut sub3 = make_sub_config(103, "Sub 103");
        sub3.rpm_limit = 3;

        fn snapshot<'a>(
            windows: &dashmap::DashMap<crate::relay::ha::SubRpmKey, std::collections::VecDeque<Instant>>,
            group_id: i64,
            t0: Instant,
            subs: &[&'a crate::models::ChannelConfig],
        ) -> Vec<(&'a crate::models::ChannelConfig, i64)> {
            subs.iter()
                .map(|&s| {
                    let rem = crate::relay::ha::sub_rpm_remaining_in(
                        windows,
                        (group_id, s.id),
                        s.rpm_limit,
                        t0,
                    )
                    .unwrap_or(i64::MAX);
                    (s, rem)
                })
                .collect()
        }

        // 模拟 sub1 已派发 2 次（剩 1 槽位）、sub2 已派发 1 次（剩 2 槽位）、sub3 未派发（剩 3 槽位）
        crate::relay::ha::sub_rpm_record_in(&windows, (group_id, 101), 3, t0);
        crate::relay::ha::sub_rpm_record_in(&windows, (group_id, 101), 3, t0);
        crate::relay::ha::sub_rpm_record_in(&windows, (group_id, 102), 3, t0);

        // 1. 必选剩余槽位最多（3 槽位）的 sub3
        let top_subs = snapshot(&windows, group_id, t0, &[&sub1, &sub2, &sub3]);
        let picked1 = pick_sub_with_rpm_and_weight(&top_subs);
        assert_eq!(picked1.id, 103);
        crate::relay::ha::sub_rpm_record_in(&windows, (group_id, 103), 3, t0);

        // 2. 此时 sub2 与 sub3 均剩 2 槽位，若再记 sub3 一次（剩 1 槽位），下一次必选唯一剩 2 槽位的 sub2
        crate::relay::ha::sub_rpm_record_in(&windows, (group_id, 103), 3, t0);
        let top_subs2 = snapshot(&windows, group_id, t0, &[&sub1, &sub2, &sub3]);
        let picked2 = pick_sub_with_rpm_and_weight(&top_subs2);
        assert_eq!(picked2.id, 102);
    }

    #[cfg(feature = "commercial_plugins")]
    #[test]
    fn hosting_price_first_anti_wash_trading_and_fallback_alias() {
        use crate::api::plugins::api_hosting::models::CachedSupplyOffer;

        // 1. 自采自供拦截：本人及同团队付款人均禁止命中自己供站节点
        let empty = std::collections::HashMap::new();
        let mk = |caller, team| SupplyLookup {
            model: "gpt-4o",
            mids: &[],
            offers: &empty,
            caller_user_id: caller,
            team_owner_uid: team,
        };
        assert!(mk(Some("u_provider"), None).self_blocked("u_provider"));
        assert!(mk(Some("u_member"), Some("u_owner")).self_blocked("u_owner"));
        assert!(!mk(Some("u_other"), Some("u_other_owner")).self_blocked("u_provider"));
        assert!(!mk(Some("u_any"), None).self_blocked(""));

        // 2. price_first 价格优先：同 Priority 档内严格选中最低供给折扣的托管节点 (0.42 < 0.65 < 1.0)
        let mut sub_exp = make_sub_config(201, "Expensive Hosting");
        sub_exp.priority = 10;
        sub_exp.hosting_account_id = Some(1);
        sub_exp.hosting_owner_uid = "u_a".into();

        let mut sub_cheap = make_sub_config(202, "Cheap Hosting");
        sub_cheap.priority = 10;
        sub_cheap.hosting_account_id = Some(2);
        sub_cheap.hosting_owner_uid = "u_b".into();

        let mut sub_official = make_sub_config(203, "Official Site");
        sub_official.priority = 10;
        sub_official.rate = 1.0;

        let mut offers: crate::api::plugins::api_hosting::cache::SupplyOfferMap =
            std::collections::HashMap::new();
        offers.entry(1).or_default().insert(
            "gpt-4o".to_string(),
            CachedSupplyOffer {
                owner_user_id: "u_a".into(),
                upstream_model_id: "upstream-exp".into(),
                effective_discount: 0.65,
            },
        );
        offers.entry(2).or_default().insert(
            "gpt-4o".to_string(),
            CachedSupplyOffer {
                owner_user_id: "u_b".into(),
                upstream_model_id: "upstream-cheap".into(),
                effective_discount: 0.42,
            },
        );

        let subs = vec![
            (sub_exp, i64::MAX),
            (sub_cheap.clone(), i64::MAX),
            (sub_official, i64::MAX),
        ];
        let supply = SupplyLookup {
            model: "gpt-4o",
            mids: &[],
            offers: &offers,
            caller_user_id: None,
            team_owner_uid: None,
        };
        let picked = pick_top_tier_sub(&subs, true, supply).expect("should pick cheapest sub");
        assert_eq!(picked.id, 202);

        // 2.1 高 Priority 档严格优先于低 Priority 档（即使低档更便宜）
        let mut sub_high_prio = make_sub_config(204, "High Prio Official");
        sub_high_prio.priority = 20;
        sub_high_prio.rate = 1.5;
        let subs_mixed = vec![(sub_cheap.clone(), i64::MAX), (sub_high_prio, i64::MAX)];
        assert_eq!(
            pick_top_tier_sub(&subs_mixed, true, supply).expect("pick high prio").id,
            204
        );

        // 3. 兜底别名注入：未设 HA 显式映射时注入 upstream_model_id；已有显式映射时不覆盖
        let mut ch = make_test_channel("{}", "{}");
        stamp_hosting_supply_from_cfg(&mut ch, &sub_cheap, supply);
        assert_eq!(ch.hosting_mode, "site_supply");
        assert_eq!(ch.hosting_account_id, Some(2));
        assert_eq!(ch.hosting_locked_discount, Some(0.42));
        assert_eq!(ch.resolve_model("gpt-4o"), "upstream-cheap");

        let mut ch_explicit = make_test_channel(r#"{"gpt-4o":"admin-override"}"#, "{}");
        stamp_hosting_supply_from_cfg(&mut ch_explicit, &sub_cheap, supply);
        assert_eq!(ch_explicit.resolve_model("gpt-4o"), "admin-override");

        // 4. 重载水合（write_resolved_base）自动还原供站身份，保证轮询/取消/样片二阶段均走安全出站与防环头
        let mut reloaded = make_test_channel("{}", "{}");
        write_resolved_base(&mut reloaded, &sub_cheap);
        assert!(reloaded.is_site_supply_hosting());
        assert!(reloaded.is_any_hosting());
        assert_eq!(reloaded.hosting_account_id, Some(2));
        assert_eq!(reloaded.hosting_owner_uid.as_deref(), Some("u_b"));
    }

    #[test]
    fn resolve_model_disambiguates_same_local_model_id_by_mid_key() {
        let make_model = |mid: &str, model_id: &str, alias: &str| crate::models::Model {
            id: 1,
            mid: mid.into(),
            name: model_id.into(),
            model_id: model_id.into(),
            original_id: String::new(),
            model_id_alias: alias.into(),
            provider_id: None,
            type_id: None,
            api_provider_id: None,
            billing_rule_id: None,
            pre_deduction: 1.0,
            is_active: 1,
            forward_rule_ids: None,
            enable_log_content: 0,
            site_discount: 1.0,
            site_discount_enabled: 0,
            voucher_site_discount: 1.0,
            voucher_site_discount_enabled: 0,
            global_discount: 1.0,
            global_discount_enabled: 0,
            cache_read_site_discount: 1.0,
            cache_read_site_discount_enabled: 0,
            cache_read_voucher_site_discount: 1.0,
            cache_read_voucher_site_discount_enabled: 0,
            cache_read_global_discount: 1.0,
            cache_read_global_discount_enabled: 0,
            discount_schedule: String::new(),
            cache_hit_policy: String::new(),
            logo: None,
            remark: None,
            description: None,
            feature_attributes: None,
            library_mid: None,
            is_listed: 1,
            listed_count: 0,
            library_kind: None,
            sort_order: 0,
            created_at: crate::time_system::DbTs::default(),
            updated_at: crate::time_system::DbTs::default(),
            last_used_at: None,
            type_name: None,
            tkeapi_sources: Vec::new(),
            plugin_source: None,
            has_channel: None,
        };
        let ch = make_test_channel(
            r#"{"X9-310003":"doubao-seedance-2-5-260628","X9-303114":"doubao-seedance-2-5-260628-6-8"}"#,
            "{}",
        );
        let m1 = make_model("X9-310003", "doubao-seedance-2-5-260628", "");
        let m2 = make_model(
            "X9-303114",
            "doubao-seedance-2-5-260628",
            "doubao-seedance-2-5-260628-6-8",
        );

        let (r1, src1) = resolve_model(&ch, "doubao-seedance-2-5-260628", Some(&m1), None);
        assert_eq!(r1, "doubao-seedance-2-5-260628");
        assert_eq!(src1, None);

        let (r2, src2) = resolve_model(&ch, "doubao-seedance-2-5-260628", Some(&m2), None);
        assert_eq!(r2, "doubao-seedance-2-5-260628-6-8");
        assert_eq!(src2.as_deref(), Some("渠道映射"));
    }
}
