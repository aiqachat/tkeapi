/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! HA 节点运行时健康状态机（硬熔断 / 软降级阶梯退避 / 单飞探测 / 自愈恢复）、栈 Key 缓冲与熔断清理。

use super::bill::match_err_keywords;
use super::rpm::evict_expired_rpm;
use super::rule::{parse_rule_id, HaRule};
use crate::models::Channel;
use crate::AppState;
use std::time::{Duration, Instant};

const FAILED_CHANNELS_SOFT_CAP: usize = 4096;
/// 单飞探测请求最长在途保护窗口（防异常断连导致探测锁悬空）
const PROBE_IN_FLIGHT_TTL: Duration = Duration::from_secs(60);

/// 栈上零分配构造 `ha_group_{gid}_config_{sid}`（最长 57 字节 < 64），专供选渠热路径只读查询
pub struct SubKeyBuf {
    buf: [u8; 64],
    len: usize,
}

impl SubKeyBuf {
    #[inline]
    pub fn new(group_id: i64, config_id: i64) -> Self {
        use std::io::Write;
        let mut buf = [0u8; 64];
        let len = {
            let mut cur = std::io::Cursor::new(&mut buf[..]);
            let _ = write!(cur, "ha_group_{group_id}_config_{config_id}");
            cur.position() as usize
        };
        Self { buf, len }
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        // 仅写入 ASCII 常量与十进制整数，恒为合法 UTF-8
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or_default()
    }
}

/// 日志展示用 yid（空 → `-`，与后台「上游 YID」对齐）
#[inline]
pub fn yid_label(yid: Option<&str>) -> &str {
    yid.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("-")
}

#[inline]
pub(crate) fn is_ha_aid(aid: &str) -> bool {
    aid.starts_with("ha_group_")
}

pub(super) fn group_key(channel: &Channel) -> String {
    if let Some(aid) = channel.group_aid.as_deref() {
        if let Some(pos) = aid.find("_config_") {
            return aid[..pos].to_string();
        }
        if is_ha_aid(aid) {
            return aid.to_string();
        }
    }
    format!("ha_group_{}", channel.id)
}

/// 落库用 0/1（列类型 BIGINT / INT8）
#[inline]
pub fn channel_is_ha_flag(channel: &Channel) -> i64 {
    let is_ha = channel.provider_type == "high_availability_group"
        || channel.group_aid.as_deref().is_some_and(is_ha_aid);
    if is_ha { 1 } else { 0 }
}

#[inline]
fn parse_ha_config_id(aid: &str) -> Option<i64> {
    if !is_ha_aid(aid) {
        return None;
    }
    let pos = aid.rfind("_config_")?;
    aid[pos + "_config_".len()..].parse().ok()
}

#[inline]
pub(crate) fn ha_config_id_from_aid(channel: &Channel) -> Option<i64> {
    parse_ha_config_id(channel.group_aid.as_deref()?)
}

#[inline]
pub(crate) fn resolve_config_id(channel: &Channel) -> Option<i64> {
    ha_config_id_from_aid(channel).or(channel.preset_id)
}

/// 落库用子配 id：运行时 aid/preset 优先，否则用内存 `Channel.yid` 反查
pub async fn resolve_log_config_id(state: &AppState, channel: &Channel) -> Option<i64> {
    if let Some(id) = resolve_config_id(channel) {
        return Some(id);
    }
    let y = channel
        .yid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    sqlx::query_scalar::<_, i64>(
        &state
            .db
            .format_query("SELECT id FROM channel_configs WHERE yid = ? LIMIT 1"),
    )
    .bind(y)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten()
}

/// HA 子渠道熔断键：`ha_group_{渠道id}_config_{上游配置id}`
#[inline]
pub fn ha_sub_channel_key(group_id: i64, config_id: i64) -> String {
    format!("ha_group_{}_config_{}", group_id, config_id)
}

/// 高可用节点运行时健康等级（不在表中，或只保留代际时，选路视同健康）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HaNodeKind {
    /// 正常态（仅记录偶发 1 次软故障的观察窗口，连续满 2 次才转入 Demoted）
    Healthy,
    /// 软降级态（连续 >= 2 次软故障触发；不拉黑，仅排在所有正常子渠道之后兜底；冷却到期后开放单飞探测）
    Demoted,
    /// 硬熔断态（401 鉴权失败 / 402 余额不足 / 管理员手动熔断；冷却期内完全隔离不参与选路）
    HardMelted,
    /// 已恢复或已解除。保留代际，避免旧请求碰上从 1 重新开始的新记录。
    Retired,
}

/// 高可用子渠道选路分层结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HaSubTier {
    /// 正常健康渠道，或降级冷却已到期且当前无在途探测的单飞探测候选（按自身原优先级参选）
    Primary,
    /// 降级兜底：处于软降级冷却期，或已有另一个并发请求正在单飞探测该节点（排在所有 Primary 之后兜底）
    DemotedFallback,
    /// 硬熔断隔离：401/402 硬熔断或管理员手动熔断未到期，本轮跳过
    Blocked,
}

#[derive(Debug, Clone)]
pub struct HaNodeState {
    pub kind: HaNodeKind,
    /// Healthy 下为单次故障观察截止时刻；Demoted 下为探测冷却截止时刻；HardMelted 下为硬熔断截止时刻
    pub until: Instant,
    /// 降级退避阶梯（1 -> 1x/60s，2 -> 3x/180s，>=3 -> 10x/600s）
    pub demote_level: u8,
    /// 降级冷却到期后，单飞探测请求开始时刻（None = 无在途探测）
    pub probe_started_at: Option<Instant>,
    /// 探测成功后的连续成功次数（满 2 次彻底移除状态、晋升回 Healthy）
    pub recovery_successes: u8,
    /// 失败或新的单飞探测会推进。成功只接受选路时看到的代际。
    pub generation: u64,
}

impl HaNodeState {
    #[inline]
    pub fn hard_melted(until: Instant) -> Self {
        Self {
            kind: HaNodeKind::HardMelted,
            until,
            demote_level: 0,
            probe_started_at: None,
            recovery_successes: 0,
            generation: 1,
        }
    }

    #[inline]
    fn first_soft_failure(until: Instant) -> Self {
        Self {
            kind: HaNodeKind::Healthy,
            until,
            demote_level: 0,
            probe_started_at: None,
            recovery_successes: 0,
            generation: 1,
        }
    }

    #[inline]
    pub fn is_probe_busy(&self, now: Instant) -> bool {
        self.probe_started_at
            .is_some_and(|t| now.saturating_duration_since(t) < PROBE_IN_FLIGHT_TTL)
    }
}

/// 降级探测冷却阶梯退避秒数：第 1 次 1x（如 60s）、第 2 次 3x（180s）、第 3 次及以后 10x（封顶 600s）
#[inline]
fn demote_cooldown_secs(base_secs: u32, level: u8) -> u64 {
    let base = (base_secs as u64).max(1);
    let mult = match level {
        0 | 1 => 1,
        2 => 3,
        _ => 10,
    };
    (base * mult).min(600.max(base))
}

/// 判定节点在当前时刻的选路层级（纯只读锁，0 写锁争用）
#[inline]
pub fn classify_node_in(
    map: &dashmap::DashMap<String, HaNodeState>,
    key: &str,
    now: Instant,
) -> HaSubTier {
    let Some(entry) = map.get(key) else {
        return HaSubTier::Primary;
    };
    let st = entry.value();
    match st.kind {
        HaNodeKind::Healthy | HaNodeKind::Retired => HaSubTier::Primary,
        HaNodeKind::HardMelted if st.until > now => HaSubTier::Blocked,
        HaNodeKind::HardMelted => HaSubTier::Primary,
        HaNodeKind::Demoted if st.until <= now && !st.is_probe_busy(now) => HaSubTier::Primary,
        HaNodeKind::Demoted => HaSubTier::DemotedFallback,
    }
}

/// 当某个子渠道被路由选中时调用：若其处于降级冷却到期态，立即挂载单飞探测锁，防止并发请求同时涌入
#[inline]
pub fn mark_node_selected_in(
    map: &dashmap::DashMap<String, HaNodeState>,
    key: &str,
    now: Instant,
) -> (Option<u64>, bool) {
    let Some(mut entry) = map.get_mut(key) else { return (None, false); };
    let st = entry.value_mut();
    let mut owner = false;
    if st.kind == HaNodeKind::Demoted && st.until <= now && !st.is_probe_busy(now) {
        st.generation = st.generation.saturating_add(1);
        st.probe_started_at = Some(now);
        owner = true;
    }
    (Some(st.generation), owner)
}

/// 记录节点请求失败并推进状态机：
/// - 401 / 402 硬故障：单次直接进入 `HardMelted` 隔离；
/// - 未配置熔断（`base_melt_secs == 0`）的客户端侧 `4xx`（400/403/422 等）：仅本轮切换、不污染健康池；
/// - 其余渠道侧软故障（429、5xx，或规则显式配置了熔断秒数的 4xx）：未配熔断（0）时默认以 60s 为基准，显式配置非零秒数按规则配置秒数；第 1 次记观察计数，连续第 2 次（或探测失败）进入 `Demoted`（1x -> 3x -> 10x 阶梯退避，封顶 600s；阶梯 3 探测续期返回 `None` 防重复告警）。
pub fn record_node_failure_in(
    map: &dashmap::DashMap<String, HaNodeState>,
    key: &str,
    status_code: u16,
    base_melt_secs: u32,
    now: Instant,
) -> Option<(HaNodeKind, u64, u8)> {
    if status_code == 401 || status_code == 402 {
        if base_melt_secs == 0 {
            return None;
        }
        let secs = base_melt_secs as u64;
        let active = replace_hard_melted(map, key, now, now + Duration::from_secs(secs));
        return (!active).then_some((HaNodeKind::HardMelted, secs, 0));
    }

    if base_melt_secs == 0 && status_code != 429 && status_code < 500 {
        return None;
    }

    let soft_base_secs = if base_melt_secs == 0 { 60 } else { base_melt_secs };
    let obs_until = now + Duration::from_secs(soft_base_secs as u64);
    let mut result = Some((HaNodeKind::Healthy, 0u64, 0u8));
    map.entry(key.to_string())
        .and_modify(|st| {
            let next_generation = st.generation.saturating_add(1);
            // 处于 Demoted 降级态且冷却未满的非单飞探测请求（如降级前发出的并发在途请求滞后失败），不重复推进退避阶梯
            if st.kind == HaNodeKind::Demoted && st.until > now && st.probe_started_at.is_none() {
                result = None;
            } else if st.kind != HaNodeKind::Demoted && st.until <= now {
                *st = HaNodeState::first_soft_failure(obs_until);
                st.generation = next_generation;
            } else {
                st.generation = next_generation;
                let prev = st.demote_level;
                let next_level = prev.saturating_add(1).min(3);
                let cooldown = demote_cooldown_secs(soft_base_secs, next_level);
                st.kind = HaNodeKind::Demoted;
                st.until = now + Duration::from_secs(cooldown);
                st.demote_level = next_level;
                st.probe_started_at = None;
                st.recovery_successes = 0;
                result = (next_level > prev).then_some((HaNodeKind::Demoted, cooldown, next_level));
            }
        })
        .or_insert_with(|| HaNodeState::first_soft_failure(obs_until));
    result
}

/// 记录节点请求成功并推进自愈恢复：
/// - 若处于偶发 1 次失败的 `Healthy` 观察态，改为只保留代际；
/// - 若处于 `Demoted` 降级态，释放单飞探测锁并累加 `recovery_successes`，满 2 次连续成功后同样只保留代际。选路视同健康。
pub fn record_node_success_in(
    map: &dashmap::DashMap<String, HaNodeState>,
    key: &str,
    now: Instant,
    seen_generation: Option<u64>,
    probe_owner: bool,
) -> bool {
    let mut recovered = false;
    map.remove_if_mut(key, |_, st| {
        if seen_generation != Some(st.generation) || (st.kind == HaNodeKind::Demoted && !probe_owner) {
            return false;
        }
        match st.kind {
        HaNodeKind::Retired => false,
        HaNodeKind::Healthy => {
            retire_state(st, false);
            false
        }
        HaNodeKind::HardMelted => {
            if st.until <= now {
                retire_state(st, false);
            }
            false
        }
        HaNodeKind::Demoted => {
            if st.until > now && st.probe_started_at.is_none() {
                return false;
            }
            st.probe_started_at = None;
            st.recovery_successes = st.recovery_successes.saturating_add(1);
            if st.recovery_successes >= 2 {
                recovered = true;
                retire_state(st, false);
            } else {
                st.until = now;
            }
            false
        }
        }
    });
    recovered
}

fn retire_state(st: &mut HaNodeState, bump: bool) {
    if bump {
        st.generation = st.generation.saturating_add(1);
    }
    st.kind = HaNodeKind::Retired;
    st.probe_started_at = None;
    st.recovery_successes = 0;
    st.demote_level = 0;
    st.until = Instant::now();
}

/// 解除一条熔断并推进代际。已经只保留代际时不再改动。
pub fn retire_failed_channel(map: &dashmap::DashMap<String, HaNodeState>, key: &str) -> bool {
    let Some(mut entry) = map.get_mut(key) else { return false; };
    if entry.kind == HaNodeKind::Retired {
        return false;
    }
    retire_state(entry.value_mut(), true);
    true
}

/// 解除全部活跃熔断。只保留代际的记录保持原代际。
pub fn retire_all_failed_channels(map: &dashmap::DashMap<String, HaNodeState>) {
    let keys: Vec<String> = map.iter().map(|entry| entry.key().clone()).collect();
    for key in keys {
        retire_failed_channel(map, &key);
    }
}

/// 覆盖硬熔断。已有节点时代际加一，避免旧请求清掉这次熔断。
pub fn insert_hard_melted(
    map: &dashmap::DashMap<String, HaNodeState>,
    key: &str,
    until: Instant,
) {
    replace_hard_melted(map, key, Instant::now(), until);
}

fn replace_hard_melted(map: &dashmap::DashMap<String, HaNodeState>, key: &str, now: Instant, until: Instant) -> bool {
    let mut active = false;
    map.entry(key.to_string())
        .and_modify(|st| {
            active = st.kind == HaNodeKind::HardMelted && st.until > now;
            let next_generation = st.generation.saturating_add(1);
            *st = HaNodeState::hard_melted(until);
            st.generation = next_generation;
        })
        .or_insert_with(|| HaNodeState::hard_melted(until));
    active
}

/// 上游流完整结束后确认节点成功。选路代际已经变化时不改冷却。
pub fn confirm_selected_node_success(state: &AppState, channel: &crate::models::Channel) -> bool {
    let Some(aid) = channel.group_aid.as_deref().filter(|aid| !aid.is_empty()) else { return false; };
    record_node_success_in(&state.failed_channels, aid, Instant::now(), channel.ha_probe_generation, channel.ha_probe_owner)
}

/// 是否处于硬熔断隔离窗口内
#[inline]
pub fn is_melted_down(state: &AppState, aid: &str) -> bool {
    classify_node_in(&state.failed_channels, aid, Instant::now()) == HaSubTier::Blocked
}

async fn resolve_ha_rule<'a>(
    state: &AppState,
    channel: &'a Channel,
) -> Option<(&'a str, std::sync::Arc<HaRule>)> {
    let aid = channel.group_aid.as_deref().filter(|a| is_ha_aid(a))?;
    if !crate::relay::relay_settings::get_cached_ha_enabled(&state.db).await {
        return None;
    }
    let rule = crate::relay::relay_settings::get_cached_ha_rules(&state.db)
        .await
        .resolve_arc(parse_rule_id(&channel.config).as_deref());
    Some((aid, rule))
}

/// 异步终态失败进入 HA 健康判定与可选切渠重提计划
#[derive(Debug, Clone, Copy)]
pub struct AsyncFailRetryPlan {
    pub retry_enabled: bool,
    pub max_retries: u32,
    pub err_last: bool,
}

#[inline]
fn is_async_fail_status_or_allow(
    rule: &HaRule,
    status: u16,
    err_msg: &str,
    err_code: Option<&str>,
) -> bool {
    matches!(status, 401 | 402 | 429 | 500..=599)
        || match_err_keywords(err_msg, err_code, &rule.allow).is_some()
}

#[cfg(test)]
pub(super) fn is_async_fail_retryable(
    rule: &HaRule,
    status: u16,
    err_msg: &str,
    err_code: Option<&str>,
) -> bool {
    match_err_keywords(err_msg, err_code, &rule.deny).is_none()
        && is_async_fail_status_or_allow(rule, status, err_msg, err_code)
}

/// 异步任务/重试提交失败：
/// 1. 驱动 HA 节点健康状态机（401/402 硬熔断、429/5xx 软降级退避，命中 deny/allow 按规则处理）；
/// 2. 属于渠道侧可重试故障时返回计划（含 `retry_enabled` 与规则配额）。
pub async fn on_async_task_failed(
    state: &AppState,
    channel: &Channel,
    status: u16,
    err_msg: &str,
    err_code: Option<&str>,
) -> Option<AsyncFailRetryPlan> {
    let (aid, rule) = resolve_ha_rule(state, channel).await?;
    if match_err_keywords(err_msg, err_code, &rule.deny).is_some() {
        return None;
    }
    trigger_ha_meltdown(
        state,
        aid,
        status,
        err_msg,
        err_code,
        channel.yid.as_deref(),
        &rule,
    );
    is_async_fail_status_or_allow(&rule, status, err_msg, err_code).then(|| AsyncFailRetryPlan {
        retry_enabled: rule.async_fail_retry,
        max_retries: rule.retries,
        err_last: rule.err_last(),
    })
}

#[inline]
pub async fn record_async_poll_auth_failure(
    state: &AppState,
    channel: &Channel,
    status_code: u16,
    err_msg: &str,
) {
    if status_code != 401 && status_code != 402 {
        return;
    }
    let Some((aid, rule)) = resolve_ha_rule(state, channel).await else {
        return;
    };
    if match_err_keywords(err_msg, None, &rule.allow).is_some() {
        return;
    }
    if let Some((_, cooldown, _)) = record_node_failure_in(
        &state.failed_channels,
        aid,
        status_code,
        rule.melt_secs(status_code).min(60),
        Instant::now(),
    ) {
        tracing::warn!(
            "[HA] 异步轮询硬熔断隔离 上游YID={} 子渠标识={} 状态码={} 冷却={}秒",
            yid_label(channel.yid.as_deref()),
            aid,
            status_code,
            cooldown
        );
    }
}

/// 过期熔断改为只保留代际，并清理过期 RPM 窗口；活跃数量超过软上限时，活跃记录也改为只保留代际。
pub fn scrub_failed_channels(state: &AppState) {
    let now = Instant::now();
    let expired: Vec<String> = state
        .failed_channels
        .iter()
        .filter(|entry| {
            let st = entry.value();
            match st.kind {
                HaNodeKind::Retired => false,
                HaNodeKind::Healthy | HaNodeKind::HardMelted => st.until <= now,
                HaNodeKind::Demoted => now.saturating_duration_since(st.until) >= Duration::from_secs(3600),
            }
        })
        .map(|entry| entry.key().clone())
        .collect();
    for key in expired {
        retire_failed_channel(&state.failed_channels, &key);
    }
    let active = state.failed_channels.iter().filter(|entry| entry.kind != HaNodeKind::Retired).count();
    if active > FAILED_CHANNELS_SOFT_CAP {
        tracing::warn!(
            "[HA] 熔断表活跃数量={} 超过软上限={}，活跃记录改为只保留代际",
            active,
            FAILED_CHANNELS_SOFT_CAP
        );
        retire_all_failed_channels(&state.failed_channels);
    }
    state.sub_rpm_windows.retain(|_, q| {
        evict_expired_rpm(q, now);
        !q.is_empty()
    });
}

/// 解除单个熔断 Key 并同步写入 `s2_wake` 唤醒级联阶段二退避任务，返回是否移除了已有熔断记录。
pub(crate) fn clear_melted_and_wake(state: &AppState, key: &str) -> bool {
    let key = key.trim();
    if key.is_empty() {
        return false;
    }
    state
        .s2_wake
        .insert(key.to_string(), chrono::Utc::now().timestamp());
    retire_failed_channel(&state.failed_channels, key)
}

/// 按谓词保留熔断记录，被清除的熔断 Key 同步写入 `s2_wake` 唤醒级联阶段二退避任务，返回清除条数。
pub(crate) fn retain_melted_and_wake(
    state: &AppState,
    mut keep: impl FnMut(&str) -> bool,
) -> i64 {
    let now_ts = chrono::Utc::now().timestamp();
    let mut cleared: i64 = 0;
    let keys: Vec<String> = state.failed_channels.iter().map(|entry| entry.key().clone()).collect();
    for key in keys {
        if keep(&key) {
            continue;
        }
        if retire_failed_channel(&state.failed_channels, &key) {
            state.s2_wake.insert(key, now_ts);
            cleared += 1;
        }
    }
    cleared
}

pub(super) fn trigger_ha_meltdown(
    state: &AppState,
    group_aid: &str,
    status_code: u16,
    error_message: &str,
    err_code: Option<&str>,
    yid: Option<&str>,
    rule: &HaRule,
) {
    let yid = yid_label(yid);

    if let Some(pattern) = match_err_keywords(error_message, err_code, &rule.allow) {
        crate::relay_debug!(
            "[HA] 仅切渠不熔断词跳过熔断 上游YID={} 子渠标识={} 关键词={}",
            yid,
            group_aid,
            pattern
        );
        return;
    }

    let base_melt_secs = rule.melt_secs(status_code);
    if let Some((kind, cooldown, level)) = record_node_failure_in(
        &state.failed_channels,
        group_aid,
        status_code,
        base_melt_secs,
        Instant::now(),
    ) {
        match kind {
            HaNodeKind::HardMelted => {
                tracing::warn!(
                    "[HA] 硬熔断隔离 上游YID={} 子渠标识={} 状态码={} 冷却={}秒",
                    yid,
                    group_aid,
                    status_code,
                    cooldown
                );
                // 托管供站子渠道触发 401/402 硬熔断时累加风控计数，达阈值自动暂停供站并下线桥接子渠
                #[cfg(feature = "commercial_plugins")]
                if matches!(status_code, 401 | 402) {
                    if let Some(cfg_id) = parse_ha_config_id(group_aid) {
                        let db = state.db.clone();
                        tokio::spawn(async move {
                            if let Ok(cfgs) =
                                crate::relay::router::get_cached_channel_configs(&db).await
                            {
                                if let Some(acc_id) =
                                    cfgs.get(&cfg_id).and_then(|c| c.hosting_account_id)
                                {
                                    crate::api::plugins::api_hosting::settlement::record_supply_hard_melt(
                                        &db,
                                        acc_id,
                                        status_code,
                                    )
                                    .await;
                                }
                            }
                        });
                    }
                }
            }
            HaNodeKind::Demoted => tracing::warn!(
                "[HA] 自动降级(阶梯{}) 上游YID={} 子渠标识={} 状态码={} 探测冷却={}秒",
                level,
                yid,
                group_aid,
                status_code,
                cooldown
            ),
            HaNodeKind::Healthy => crate::relay_debug!(
                "[HA] 软故障计数(1/2) 上游YID={} 子渠标识={} 状态码={}",
                yid,
                group_aid,
                status_code
            ),
            HaNodeKind::Retired => {}
        }
    }

    static CLEANUP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = CLEANUP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if n.is_multiple_of(32) || state.failed_channels.len() > 2048 {
        scrub_failed_channels(state);
    }
}

pub const ASSET_DOMAIN_DISABLE_CODE: &str = "域名白名单关渠";
const ASSET_DOMAIN_DISABLE_END: &str = "产物域名非白名单，已关上游";
/// 违规重生成失败时对外统一的中性文案（不泄露上游域名与内部措辞，复用系统脱敏同款「生成失败」）
pub const ASSET_DOMAIN_CLIENT_MSG: &str = "生成失败";

/// 产物域名白名单违规且开启「违规重生成」时的返回信息（违规上游已持久关闭）
#[derive(Debug, Clone)]
pub struct AssetDomainHit {
    pub host: String,
    pub url: String,
    pub max_retries: u32,
}

/// 从产物 URL 中找出首个非白名单 HTTP(S) 违规 `(url, host)`；非 http/https（如 base64/data URI）O(1) 跳过，合规 URL 零堆分配。
pub(super) fn find_disallowed_http_asset<'a>(
    rule: &HaRule,
    urls: impl IntoIterator<Item = &'a str>,
) -> Option<(&'a str, String)> {
    urls.into_iter().find_map(|raw| {
        let s = raw.trim();
        if !s.starts_with("http://") && !s.starts_with("https://") {
            return None;
        }
        let parsed = reqwest::Url::parse(s).ok()?;
        let host = parsed.host_str().filter(|h| !h.is_empty())?;
        (!rule.is_asset_host_allowed(host)).then(|| (s, host.to_string()))
    })
}

/// 校验图片/视频响应中的 HTTP(S) 产物 URL 域名白名单；命中非白名单则持久关闭该 HA 组上游。
/// - `asset_domain_retry == false`（默认）：同时落/贴 200 成功日志，返回 `None`（照常返回本次结果）；
/// - `asset_domain_retry == true`：仅关渠并返回 `Some(AssetDomainHit)`，由调用方切其他子渠重生成。
pub async fn check_asset_domains(
    state: &AppState,
    channel: &Channel,
    resp_json: &serde_json::Value,
    log_id: Option<i64>,
) -> Option<AssetDomainHit> {
    let config_id = ha_config_id_from_aid(channel)?;
    let (aid, rule) = resolve_ha_rule(state, channel).await?;
    if rule.asset_domains.is_empty() {
        return None;
    }
    let urls = crate::relay::response_formatter::find_urls(resp_json);
    let (bad_url, host) = find_disallowed_http_asset(&rule, urls.iter().map(String::as_str))?;
    // 开启重生成时不提前贴 200 成功标签，交给同步 ha.fail 或异步重提记录切换轨迹
    let stamp_log_id = (!rule.asset_domain_retry).then_some(log_id).flatten();
    match persist_disable_ha_sub(&state.db, channel, config_id, bad_url, stamp_log_id, &rule, &host)
        .await
    {
        Ok(true) => {
            crate::relay::router::invalidate_channel_cache();
            clear_melted_and_wake(state, aid);
            crate::relay_debug!(
                "[HA] 产物域名不在白名单，已自动关闭高可用组上游 渠道ID={} 上游ID={} 上游YID={} 规则={} 违规域名={} 重生成={} 白名单={:?}",
                channel.id,
                config_id,
                yid_label(channel.yid.as_deref()),
                rule.id,
                host,
                rule.asset_domain_retry,
                rule.asset_domains
            );
        }
        Ok(false) => {}
        Err(e) => tracing::warn!(
            "[HA] 产物域名违规自动关渠失败 渠道ID={} 上游ID={} 域名={} err={}",
            channel.id,
            config_id,
            host,
            e
        ),
    }
    rule.asset_domain_retry.then(|| AssetDomainHit {
        host,
        url: bad_url.to_string(),
        max_retries: rule.retries,
    })
}

/// 构造稀疏 `ha_usage_logs.attempts` 异步节点对象（仅保留非空字段，与 `HaSnap` 对齐）
pub fn build_ha_async_snap(
    channel: &Channel,
    status: u16,
    code: Option<&str>,
    error: &str,
    url: &str,
    ok: bool,
    end: &str,
) -> serde_json::Value {
    let mut obj = serde_json::Map::from_iter([
        ("n".into(), serde_json::json!(1)),
        (
            "yid".into(),
            serde_json::json!(channel.yid.as_deref().map(str::trim).unwrap_or("")),
        ),
        ("name".into(), serde_json::json!(channel.name)),
        ("status".into(), serde_json::json!(status)),
        ("ms".into(), serde_json::json!(0)),
        ("ok".into(), serde_json::json!(u8::from(ok))),
    ]);
    for (k, v) in [
        ("code", code.unwrap_or("")),
        ("error", error),
        ("url", url),
        ("end", end),
    ] {
        if !v.is_empty() {
            obj.insert(k.into(), v.into());
        }
    }
    serde_json::Value::Object(obj)
}

/// 原地追加异步重试节点到 `ha_usage_logs.attempts`：
/// 剔除 `n=0` 占位节点；同子渠前 `ok=1` 后 `ok=0` 原地翻转为失败并继承 `url`/`ms`/`wait_ms`/`pool`。
pub(super) fn push_ha_async_attempt(real: &mut Vec<serde_json::Value>, mut entry: serde_json::Value) {
    real.retain(|v| v["n"].as_u64().unwrap_or(0) > 0);
    let n = real.len();
    if entry["ok"].as_u64() == Some(0) {
        if let Some(last) = real.last_mut().filter(|l| {
            l["ok"].as_u64() == Some(1)
                && l.get("name") == entry.get("name")
                && l.get("yid") == entry.get("yid")
        }) {
            entry["n"] = n.into();
            for k in ["url", "ms", "wait_ms", "pool"] {
                if k != "url" || entry.get("url").is_none() {
                    if let Some(v) = last.get_mut(k) {
                        entry[k] = v.take();
                    }
                }
            }
            *last = entry;
            return;
        }
    }
    entry["n"] = (n + 1).into();
    real.push(entry);
}

/// 单事务批量合并并落库 `ha_usage_logs` 异步切渠轨迹节点（`only_if_exists` 为 true 时仅更新已有记录）
pub async fn record_ha_async_attempts(
    db: &crate::db::Database,
    log_id: i64,
    channel: &Channel,
    entries: impl IntoIterator<Item = serde_json::Value>,
    final_ok: bool,
    final_status: u16,
    only_if_exists: bool,
) {
    let mut entries = entries.into_iter().peekable();
    if entries.peek().is_none() {
        return;
    }
    let res: Result<(), sqlx::Error> = async {
        let mut tx = db.pool.begin().await?;
        let existing: Option<sqlx::types::Json<serde_json::Value>> = sqlx::query_scalar(
            &db.format_query("SELECT attempts FROM ha_usage_logs WHERE log_id = ? FOR UPDATE"),
        )
        .bind(log_id)
        .fetch_optional(&mut *tx)
        .await?;
        if only_if_exists && existing.is_none() {
            return Ok(());
        }
        let mut merged = match existing {
            Some(sqlx::types::Json(serde_json::Value::Array(arr))) => arr,
            _ => Vec::new(),
        };
        for e in entries {
            push_ha_async_attempt(&mut merged, e);
        }
        let count = merged.len() as i64;
        sqlx::query(&db.format_query(
            "INSERT INTO ha_usage_logs (log_id, group_aid, attempt_count, final_ok, final_status_code, attempts, action_type) \
             VALUES (?, ?, ?, ?, ?, ?, COALESCE((SELECT action_type FROM logs WHERE id = ?), '')) \
             ON CONFLICT (log_id) DO UPDATE \
             SET attempt_count = EXCLUDED.attempt_count, \
                 final_ok = EXCLUDED.final_ok, \
                 final_status_code = EXCLUDED.final_status_code, \
                 attempts = EXCLUDED.attempts, \
                 action_type = COALESCE(NULLIF(ha_usage_logs.action_type, ''), EXCLUDED.action_type)",
        ))
        .bind(log_id)
        .bind(group_key(channel))
        .bind(count)
        .bind(i64::from(final_ok))
        .bind(i64::from(final_status))
        .bind(sqlx::types::Json(serde_json::Value::Array(merged)))
        .bind(log_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }
    .await;
    if let Err(e) = res {
        tracing::warn!("[HA] 写 ha_usage_logs 失败 日志id={}: {:?}", log_id, e);
    }
}

/// 单 PG 行锁事务内原子完成：幂等写入 `upstream_overrides[config_id].status = 0` 并同步落 `ha_usage_logs`（已有同 `log_id` 记录则原地贴到现有 200 成功节点，否则写 1 条 200 记录）。
async fn persist_disable_ha_sub(
    db: &crate::db::Database,
    channel: &Channel,
    config_id: i64,
    bad_url: &str,
    log_id: Option<i64>,
    rule: &HaRule,
    host: &str,
) -> anyhow::Result<bool> {
    let mut tx = db.pool.begin().await?;
    let Some(cfg_str) = sqlx::query_scalar::<_, String>(
        &db.format_query("SELECT config FROM channels WHERE id = ? FOR UPDATE"),
    )
    .bind(channel.id)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(false);
    };

    let mut cfg_val: serde_json::Value =
        serde_json::from_str(&cfg_str).unwrap_or_else(|_| serde_json::json!({}));
    let key = config_id.to_string();
    if !cfg_val.is_object()
        || cfg_val.pointer(&format!("/upstream_overrides/{key}/status")).and_then(|v| v.as_i64())
            == Some(0)
    {
        return Ok(false);
    }

    if !cfg_val["upstream_overrides"].is_object() {
        cfg_val["upstream_overrides"] = serde_json::json!({});
    }
    if !cfg_val["upstream_overrides"][&key].is_object() {
        cfg_val["upstream_overrides"][&key] = serde_json::json!({});
    }
    cfg_val["upstream_overrides"][&key]["status"] = serde_json::json!(0);
    cfg_val["upstream_overrides"][&key]["disable_reason"] =
        serde_json::json!(format!("asset_domain:{host}"));

    sqlx::query(&db.format_query(
        "UPDATE channels SET config = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
    ))
    .bind(serde_json::to_string(&cfg_val)?)
    .bind(channel.id)
    .execute(&mut *tx)
    .await?;

    if let Some(lid) = log_id {
        let detail = format!(
            "域名 {host} 不在白名单 {:?}（规则 {}），已关闭此上游",
            rule.asset_domains, rule.id
        );
        let attempts = serde_json::json!([{
            "n": 1, "yid": channel.yid.as_deref().map(str::trim).unwrap_or(""),
            "name": channel.name, "status": 200, "code": ASSET_DOMAIN_DISABLE_CODE,
            "error": detail, "url": bad_url, "ms": 0, "ok": 1, "end": ASSET_DOMAIN_DISABLE_END,
        }]);
        // 无记录插入 1 条 200 记录；已有同 log_id 记录时原地贴到第 attempt_count 条(200)成功节点，不追加新节点
        sqlx::query(&db.format_query(
            "INSERT INTO ha_usage_logs (log_id, group_aid, attempt_count, final_ok, final_status_code, attempts, action_type) \
             VALUES (?, ?, 1, 1, 200, ?, COALESCE((SELECT action_type FROM logs WHERE id = ?), '')) \
             ON CONFLICT (log_id) DO UPDATE \
             SET action_type = COALESCE(NULLIF(ha_usage_logs.action_type, ''), EXCLUDED.action_type), \
                 attempts = jsonb_set( \
                 ha_usage_logs.attempts, \
                 ARRAY[(ha_usage_logs.attempt_count - 1)::text], \
                 (ha_usage_logs.attempts -> (ha_usage_logs.attempt_count - 1)::int) \
                     || jsonb_build_object( \
                         'code', EXCLUDED.attempts -> 0 -> 'code', \
                         'error', EXCLUDED.attempts -> 0 -> 'error', \
                         'end', EXCLUDED.attempts -> 0 -> 'end' \
                     ) \
             ) \
             WHERE ha_usage_logs.final_ok = 1 AND ha_usage_logs.attempt_count >= 1",
        ))
        .bind(lid)
        .bind(group_key(channel))
        .bind(sqlx::types::Json(attempts))
        .bind(lid)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(true)
}
