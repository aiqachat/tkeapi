/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use dashmap::DashMap;
use governor::{state::InMemoryState, state::NotKeyed, Quota, RateLimiter};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct GlobalRateLimiter {
    // Key: TokenID, Value: (Configured RPS, Limiter)
    token_rps_limits: DashMap<
        i64,
        (
            i64,
            Arc<RateLimiter<NotKeyed, InMemoryState, governor::clock::DefaultClock>>,
        ),
    >,
    // Key: TokenID, Value: (Configured RPM, Limiter)
    token_rpm_limits: DashMap<
        i64,
        (
            i64,
            Arc<RateLimiter<NotKeyed, InMemoryState, governor::clock::DefaultClock>>,
        ),
    >,
    /// 登录/管理登录按 IP 限流（每分钟）
    login_ip_limits:
        DashMap<String, Arc<RateLimiter<NotKeyed, InMemoryState, governor::clock::DefaultClock>>>,
    /// 登录连续失败计数：IP -> (连续失败次数, 上次失败时间)
    login_failures: DashMap<String, (u32, Instant)>,
    /// 登录锁定到期时间：IP -> 锁定到期 Instant
    login_lockouts: DashMap<String, Instant>,
    /// 兑换码：IP 短窗计数（次数, 窗口起点）
    redeem_ip_windows: DashMap<String, (u32, Instant)>,
    /// 兑换码：IP 封禁至（Instant）
    redeem_ip_bans: DashMap<String, Instant>,
    /// 日志/开放接口重度查询限流（附最近访问时间，超阈值自动淘汰防内存泄漏）
    logs_query_limits: DashMap<
        String,
        (
            Arc<RateLimiter<NotKeyed, InMemoryState, governor::clock::DefaultClock>>,
            Instant,
        ),
    >,
    /// 验证码发送：IP 每小时计数（次数, 窗口起点）
    code_send_ip_windows: DashMap<String, (u32, Instant)>,
    /// 验证码发送：目标(邮箱/手机)+用途 每 24 小时计数
    code_send_target_windows: DashMap<String, (u32, Instant)>,
    /// 验证码发送：同目标+用途 60 秒原子冷却锁（防并发瞬时连发穿透数据库冷却查询）
    code_send_cooldowns: DashMap<String, Instant>,
    /// 验证码发送：跨用途同物理目标（手机号/邮箱）每 24 小时总配额（防多用途轮询叠加轰炸）
    code_send_raw_target_windows: DashMap<String, (u32, Instant)>,
    /// 验证码发送：已登录账号跨 IP 短窗/小时/天配额（防代理池轮换 IP 刷短信）
    code_send_user_10m_windows: DashMap<String, (u32, Instant)>,
    code_send_user_hour_windows: DashMap<String, (u32, Instant)>,
    code_send_user_day_windows: DashMap<String, (u32, Instant)>,
    /// 换绑凭证：单张 Step-1 凭证允许发送新目标验证码次数上限
    rebind_ticket_sends: DashMap<String, (u32, Instant)>,
    /// 换绑凭证：已核销作废的 Step-1 凭证集合（直至 TTL 自然过期）
    consumed_rebind_tickets: DashMap<String, Instant>,
    /// 登录按账号连续失败：账号 -> (次数, 上次失败时间)
    account_failures: DashMap<String, (u32, Instant)>,
    /// 登录按账号锁定到期时间
    account_lockouts: DashMap<String, Instant>,
    /// 公开推广链接点击记录：IP 每分钟频控（防随机 aff 灌库）
    link_click_ip_windows: DashMap<String, (u32, Instant)>,
    /// 中继接口无效鉴权（缺头/格式错/无效 Key）：IP 每分钟计数（只计无效请求，绝不误杀同 IP 下合法 Key 冷缓存）
    relay_auth_invalid_ip_windows: DashMap<String, (u32, Instant)>,
    /// 在线支付下单：单用户短窗计数（防并发脚本穿透数据库笔数/频次校验）
    pay_create_user_windows: DashMap<String, (u32, Instant)>,
    /// 在线支付下单：单 IP 短窗计数（防同源 IP 轮换多小号批量拉码）
    pay_create_ip_windows: DashMap<String, (u32, Instant)>,
    /// 匿名 `/settings?entry=` 后台入口路径未命中探测限流（防字典爆破 `admin_path`）
    admin_entry_probe_ip_windows: DashMap<String, (u32, Instant)>,
    /// 普通用户登录页苹果式渐进锁定：按规范化账号键（`uid:<uid>` / `alias:<id>`）跨 IP 生效，与管理后台登录隔离
    user_login_account_states: DashMap<String, ProgressiveLockState>,
    /// 普通用户登录页苹果式渐进锁定：按来源 IP 生效（防多账号撞库/枚举，与管理后台登录隔离）
    user_login_ip_states: DashMap<String, ProgressiveLockState>,
}

/// 普通用户登录渐进锁定维度
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserLoginLockScope {
    Account,
    Ip,
}

impl UserLoginLockScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Ip => "ip",
        }
    }
}

/// 普通用户登录处于安全锁定态时的结构化信息
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserLoginLockInfo {
    pub scope: UserLoginLockScope,
    /// 当前剩余锁定秒数（>= 1）
    pub retry_after_secs: u64,
    /// 当前锁定档位（1..=7，依次对应 1 分钟 / 5 分钟 / 15 分钟 / 1 小时 / 3 小时 / 8 小时 / 24 小时）
    pub lock_level: u32,
    /// 累计连续失败次数
    pub failed_attempts: u32,
    /// 解锁后若继续输错将升级到的锁定秒数（达到 24 小时封顶时为 None）
    pub next_lock_secs: Option<u64>,
    /// 返回给客户端展示的提示文案
    pub message: String,
}

/// 记录一次普通用户登录失败后的结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserLoginFailureOutcome {
    /// 尚未触发锁定，可继续重试
    Retryable {
        message: String,
        failed_attempts: u32,
        remaining_attempts: u32,
        next_lock_secs: u64,
    },
    /// 已触发或正处于安全锁定
    Locked(UserLoginLockInfo),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum IpFailureTarget {
    Single(String),
    Multiple,
}

#[derive(Debug, Clone)]
struct ProgressiveLockState {
    failures: u32,
    last_fail: Instant,
    locked_until: Option<Instant>,
    /// 仅 IP 维度使用：记录失败是否始终集中在同一账号，防止攻击者用小号成功登录重置多账号撞库计数
    target: Option<IpFailureTarget>,
}

impl ProgressiveLockState {
    /// 静默衰减起点为 `max(last_fail, locked_until)`：锁定期内绝不衰减，
    /// 必须在解锁后连续静默满 24 小时才清零，确保 1h/3h/8h 高档位解锁后再错仍严格递增。
    fn is_expired(&self, now: Instant) -> bool {
        if self.locked_until.is_some_and(|u| u > now) {
            return false;
        }
        let quiet_since = match self.locked_until {
            Some(until) if until > self.last_fail => until,
            _ => self.last_fail,
        };
        now.saturating_duration_since(quiet_since) >= Duration::from_secs(USER_LOGIN_DECAY_SECS)
    }
}

/// 普通用户登录密码连续输错触发的苹果式渐进锁定阶梯（秒）：
/// 账号维度第 5 次起立即锁 1 分钟，解锁后每再错 1 次立刻升级：
/// 5→1分钟, 6→5分钟, 7→15分钟, 8→1小时, 9→3小时, 10→8小时, ≥11→24小时封顶
const USER_LOGIN_LOCK_STEPS_SECS: [u64; 7] = [
    60,           // Level 1: 1 分钟
    5 * 60,       // Level 2: 5 分钟
    15 * 60,      // Level 3: 15 分钟
    60 * 60,      // Level 4: 1 小时
    3 * 60 * 60,  // Level 5: 3 小时
    8 * 60 * 60,  // Level 6: 8 小时
    24 * 60 * 60, // Level 7: 24 小时封顶
];
/// 单账号连续输错达到第 5 次触发第 1 档锁定（前 4 次允许重试，第 3/4 次提前预警）
const USER_LOGIN_ACCOUNT_LOCK_THRESHOLD: u32 = 5;
/// 同 IP 跨账号连续失败达到第 10 次触发第 1 档锁定（防单 IP 撞库且避免办公 NAT 误伤同事）
const USER_LOGIN_IP_LOCK_THRESHOLD: u32 = 10;
/// 距离触发锁定还剩 <= 2 次时开始提示剩余尝试机会
const USER_LOGIN_WARN_REMAINING: u32 = 2;
/// 解锁（或上次失败）后连续静默满 24 小时自动清零失败计数
const USER_LOGIN_DECAY_SECS: u64 = 24 * 60 * 60;
const USER_LOGIN_STATE_SOFT_MAX_KEYS: usize = 8_192;
const USER_LOGIN_STATE_HARD_MAX_KEYS: usize = 16_384;

fn lock_level_and_next(failures: u32, threshold: u32) -> (u32, u64, Option<u64>) {
    let idx = (failures.saturating_sub(threshold) as usize)
        .min(USER_LOGIN_LOCK_STEPS_SECS.len() - 1);
    let secs = USER_LOGIN_LOCK_STEPS_SECS[idx];
    let next = USER_LOGIN_LOCK_STEPS_SECS.get(idx + 1).copied();
    ((idx + 1) as u32, secs, next)
}

fn format_lock_duration_zh(secs: u64) -> String {
    let secs = secs.max(1);
    if secs < 60 {
        return format!("{secs} 秒");
    }
    if secs < 3600 {
        let mins = secs / 60;
        let rem = secs % 60;
        return if rem == 0 {
            format!("{mins} 分钟")
        } else {
            format!("{mins} 分 {rem} 秒")
        };
    }
    let mut hours = secs / 3600;
    let mut rem_mins = (secs % 3600).div_ceil(60);
    if rem_mins == 60 {
        hours += 1;
        rem_mins = 0;
    }
    if rem_mins == 0 {
        format!("{hours} 小时")
    } else {
        format!("{hours} 小时 {rem_mins} 分钟")
    }
}

fn format_active_lock_message(scope: UserLoginLockScope, remaining_secs: u64) -> String {
    let duration = format_lock_duration_zh(remaining_secs);
    match scope {
        UserLoginLockScope::Account => {
            format!("密码错误次数过多，请 {duration} 后再试")
        }
        UserLoginLockScope::Ip => {
            format!("失败次数过多，请 {duration} 后再试")
        }
    }
}

fn format_triggered_lock_message(
    scope: UserLoginLockScope,
    failures: u32,
    lock_secs: u64,
) -> String {
    let duration = format_lock_duration_zh(lock_secs);
    match scope {
        UserLoginLockScope::Account => {
            format!("密码连续错误 {failures} 次，已锁定 {duration}")
        }
        UserLoginLockScope::Ip => {
            format!("登录失败 {failures} 次，已锁定 {duration}")
        }
    }
}

fn remaining_secs_ceil(until: Instant, now: Instant) -> u64 {
    let dur = until.saturating_duration_since(now);
    dur.as_secs()
        .saturating_add(u64::from(dur.subsec_nanos() > 0))
        .max(1)
}

fn check_progressive_lock(
    map: &DashMap<String, ProgressiveLockState>,
    key: &str,
    threshold: u32,
    scope: UserLoginLockScope,
    now: Instant,
) -> Result<(), UserLoginLockInfo> {
    let mut remove_expired = false;
    let result = if let Some(state) = map.get(key) {
        if let Some(until) = state.locked_until {
            if until > now {
                let remaining = remaining_secs_ceil(until, now);
                let (level, _, next) =
                    lock_level_and_next(state.failures.max(threshold), threshold);
                Err(UserLoginLockInfo {
                    scope,
                    retry_after_secs: remaining,
                    lock_level: level,
                    failed_attempts: state.failures,
                    next_lock_secs: next,
                    message: format_active_lock_message(scope, remaining),
                })
            } else if state.is_expired(now) {
                remove_expired = true;
                Ok(())
            } else {
                Ok(())
            }
        } else if state.is_expired(now) {
            remove_expired = true;
            Ok(())
        } else {
            Ok(())
        }
    } else {
        Ok(())
    };
    if remove_expired {
        map.remove(key);
    }
    result
}

fn record_progressive_failure(
    map: &DashMap<String, ProgressiveLockState>,
    key: &str,
    threshold: u32,
    scope: UserLoginLockScope,
    base_err: &str,
    target_key: Option<&str>,
    now: Instant,
) -> UserLoginFailureOutcome {
    if map.len() > USER_LOGIN_STATE_SOFT_MAX_KEYS {
        map.retain(|_, st| !st.is_expired(now));
        if map.len() >= USER_LOGIN_STATE_HARD_MAX_KEYS {
            // 极端泛洪兜底：优先保留已触发或正处于锁定的记录，防止攻击者刷垃圾键挤出自己的长锁定
            map.retain(|_, st| {
                st.locked_until.is_some_and(|u| u > now) || st.failures >= threshold
            });
        }
    }

    let mut entry = map
        .entry(key.to_string())
        .or_insert_with(|| ProgressiveLockState {
            failures: 0,
            last_fail: now,
            locked_until: None,
            target: None,
        });

    // 已处于锁定期内（例如并发在途请求落盘）：严禁叠加失败次数或越级升级，直接回返当前锁定态
    if let Some(until) = entry.locked_until {
        if until > now {
            let remaining = remaining_secs_ceil(until, now);
            let (level, _, next) = lock_level_and_next(entry.failures.max(threshold), threshold);
            let failures = entry.failures;
            return UserLoginFailureOutcome::Locked(UserLoginLockInfo {
                scope,
                retry_after_secs: remaining,
                lock_level: level,
                failed_attempts: failures,
                next_lock_secs: next,
                message: format_active_lock_message(scope, remaining),
            });
        }
    }

    if entry.failures > 0 && entry.is_expired(now) {
        entry.failures = 0;
        entry.locked_until = None;
        entry.target = None;
    }

    let new_failures = entry.failures.saturating_add(1);
    entry.failures = new_failures;
    entry.last_fail = now;
    entry.locked_until = None;

    if scope == UserLoginLockScope::Ip {
        entry.target = match (entry.target.take(), target_key) {
            (None, Some(target)) => Some(IpFailureTarget::Single(target.to_string())),
            (Some(IpFailureTarget::Single(prev)), Some(target)) if prev == target => {
                Some(IpFailureTarget::Single(prev))
            }
            // 一旦出现跨账号或无归属账号（如禁用账号探测），强制升格为 Multiple，防止小号成功登录洗白 IP 计数
            _ => Some(IpFailureTarget::Multiple),
        };
    }

    if new_failures >= threshold {
        let (level, lock_secs, next) = lock_level_and_next(new_failures, threshold);
        entry.locked_until = Some(now + Duration::from_secs(lock_secs));
        drop(entry);
        tracing::warn!(
            scope = scope.as_str(),
            key = %key,
            failures = new_failures,
            lock_level = level,
            lock_secs,
            "User login progressive lockout triggered"
        );
        UserLoginFailureOutcome::Locked(UserLoginLockInfo {
            scope,
            retry_after_secs: lock_secs,
            lock_level: level,
            failed_attempts: new_failures,
            next_lock_secs: next,
            message: format_triggered_lock_message(scope, new_failures, lock_secs),
        })
    } else {
        let remaining = threshold - new_failures;
        let first_lock_secs = USER_LOGIN_LOCK_STEPS_SECS[0];
        let message = if remaining == 1 {
            format!(
                "{base_err}（再错 1 次将锁定 {}）",
                format_lock_duration_zh(first_lock_secs)
            )
        } else if remaining <= USER_LOGIN_WARN_REMAINING {
            format!("{base_err}（还剩 {remaining} 次机会）")
        } else {
            base_err.to_string()
        };
        UserLoginFailureOutcome::Retryable {
            message,
            failed_attempts: new_failures,
            remaining_attempts: remaining,
            next_lock_secs: first_lock_secs,
        }
    }
}

const LOGIN_MAX_FAILURES: u32 = 10;
const LOGIN_WARN_REMAINING_ATTEMPTS: u32 = 3;
const LOGIN_LOCKOUT_SECS: u64 = 10 * 60; // 锁定 10 分钟
const LOGIN_FAILURE_WINDOW_SECS: u64 = 15 * 60; // 连续失败窗口 15 分钟
/// 同一账号 15 分钟内累计失败 20 次锁 15 分钟（跨 IP 生效，阈值高于单 IP，降低被恶意锁号的影响）
const ACCOUNT_MAX_FAILURES: u32 = 20;
const ACCOUNT_LOCKOUT_SECS: u64 = 15 * 60;
const CODE_SEND_IP_MAX_PER_HOUR: u32 = 20;
const CODE_SEND_TARGET_MAX_PER_DAY: u32 = 10;
const CODE_SEND_RAW_TARGET_MAX_PER_DAY: u32 = 12;
const CODE_SEND_USER_MAX_PER_10M: u32 = 5;
const CODE_SEND_USER_MAX_PER_HOUR: u32 = 10;
const CODE_SEND_USER_MAX_PER_DAY: u32 = 15;
const REBIND_TICKET_MAX_SENDS: u32 = 3;
const REBIND_TICKET_WINDOW_SECS: u64 = 10 * 60;
const LINK_CLICK_IP_MAX_PER_MIN: u32 = 30;
const RELAY_AUTH_INVALID_MAX_PER_MIN: u32 = 120;
const PAY_CREATE_USER_MAX_PER_MIN: u32 = 2;
const PAY_CREATE_IP_MAX_PER_10M: u32 = 10;
const ADMIN_ENTRY_PROBE_MAX_PER_MIN: u32 = 15;
const HEAVY_QUERY_SOFT_MAX_KEYS: usize = 16_384;
const HEAVY_QUERY_HARD_MAX_KEYS: usize = 32_768;
const HEAVY_QUERY_IDLE_TTL_SECS: u64 = 5 * 60;
const HEAVY_QUERY_PRESSURE_TTL_SECS: u64 = 60;

/// 固定窗口计数：未超限则计 1 次并返回 true，已满返回 false
fn hit_window(
    map: &DashMap<String, (u32, Instant)>,
    key: &str,
    max: u32,
    window: Duration,
    now: Instant,
) -> bool {
    if map.len() > 16_384 {
        map.retain(|_, (_, start)| now.duration_since(*start) <= window);
    }
    let mut entry = map.entry(key.to_string()).or_insert((0, now));
    if now.duration_since(entry.1) > window {
        *entry = (0, now);
    }
    if entry.0 >= max {
        return false;
    }
    entry.0 += 1;
    true
}

impl GlobalRateLimiter {
    pub fn new() -> Self {
        Self {
            token_rps_limits: DashMap::new(),
            token_rpm_limits: DashMap::new(),
            login_ip_limits: DashMap::new(),
            login_failures: DashMap::new(),
            login_lockouts: DashMap::new(),
            redeem_ip_windows: DashMap::new(),
            redeem_ip_bans: DashMap::new(),
            logs_query_limits: DashMap::new(),
            code_send_ip_windows: DashMap::new(),
            code_send_target_windows: DashMap::new(),
            code_send_cooldowns: DashMap::new(),
            code_send_raw_target_windows: DashMap::new(),
            code_send_user_10m_windows: DashMap::new(),
            code_send_user_hour_windows: DashMap::new(),
            code_send_user_day_windows: DashMap::new(),
            rebind_ticket_sends: DashMap::new(),
            consumed_rebind_tickets: DashMap::new(),
            account_failures: DashMap::new(),
            account_lockouts: DashMap::new(),
            link_click_ip_windows: DashMap::new(),
            relay_auth_invalid_ip_windows: DashMap::new(),
            pay_create_user_windows: DashMap::new(),
            pay_create_ip_windows: DashMap::new(),
            admin_entry_probe_ip_windows: DashMap::new(),
            user_login_account_states: DashMap::new(),
            user_login_ip_states: DashMap::new(),
        }
    }

    /// 原子抢占同目标验证码发送冷却锁（拦截高并发同毫秒连发请求穿透数据库冷却查询）
    pub fn acquire_code_send_cooldown(
        &self,
        target_key: &str,
        cooldown_secs: u64,
    ) -> Result<(), String> {
        let key = target_key.trim();
        if key.is_empty() {
            return Ok(());
        }
        let now = Instant::now();
        if self.code_send_cooldowns.len() > 16_384 {
            self.code_send_cooldowns.retain(|_, until| *until > now);
        }
        match self.code_send_cooldowns.entry(key.to_string()) {
            dashmap::mapref::entry::Entry::Occupied(mut occ) => {
                if *occ.get() > now {
                    let remaining = occ.get().duration_since(now).as_secs().max(1);
                    return Err(format!("验证码发送过于频繁，请 {} 秒后再试", remaining));
                }
                occ.insert(now + Duration::from_secs(cooldown_secs));
                Ok(())
            }
            dashmap::mapref::entry::Entry::Vacant(vac) => {
                vac.insert(now + Duration::from_secs(cooldown_secs));
                Ok(())
            }
        }
    }

    /// 下游校验拦截或网关发送失败时释放冷却锁，避免瞬时网络抖动误锁正常用户
    pub fn release_code_send_cooldown(&self, target_key: &str) {
        let key = target_key.trim();
        if !key.is_empty() {
            self.code_send_cooldowns.remove(key);
        }
    }

    /// 跨用途同物理目标（手机号/邮箱）24 小时总上限，防止跨 register/reset_password/bind 叠加轰炸
    pub fn check_code_send_raw_target(&self, raw_target: &str) -> Result<(), String> {
        let key = raw_target.trim().to_lowercase();
        if key.is_empty() {
            return Ok(());
        }
        let now = Instant::now();
        if !hit_window(
            &self.code_send_raw_target_windows,
            &key,
            CODE_SEND_RAW_TARGET_MAX_PER_DAY,
            Duration::from_secs(24 * 60 * 60),
            now,
        ) {
            return Err("该号码/邮箱今日获取验证码次数已达上限，请明天再试".to_string());
        }
        Ok(())
    }

    /// 已登录账号验证码发送限流（跨 IP 生效：10 分钟 5 次 / 1 小时 10 次 / 24 小时 15 次）
    pub fn check_user_code_send(&self, user_id: &str) -> Result<(), String> {
        let uid = user_id.trim();
        if uid.is_empty() {
            return Ok(());
        }
        let now = Instant::now();
        if !hit_window(
            &self.code_send_user_10m_windows,
            uid,
            CODE_SEND_USER_MAX_PER_10M,
            Duration::from_secs(10 * 60),
            now,
        ) {
            return Err("当前账号获取验证码过于频繁，请 10 分钟后再试".to_string());
        }
        if !hit_window(
            &self.code_send_user_hour_windows,
            uid,
            CODE_SEND_USER_MAX_PER_HOUR,
            Duration::from_secs(60 * 60),
            now,
        ) {
            return Err("当前账号每小时获取验证码次数已达上限，请稍后再试".to_string());
        }
        if !hit_window(
            &self.code_send_user_day_windows,
            uid,
            CODE_SEND_USER_MAX_PER_DAY,
            Duration::from_secs(24 * 60 * 60),
            now,
        ) {
            return Err("当前账号今日获取验证码次数已达上限，请明天再试".to_string());
        }
        Ok(())
    }

    /// 校验换绑短时凭证是否已被核销作废
    pub fn check_rebind_ticket_not_consumed(&self, ticket_id: &str) -> Result<(), String> {
        let id = ticket_id.trim();
        if id.is_empty() {
            return Err("换绑安全凭证无效，请重新验证".to_string());
        }
        let now = Instant::now();
        if let Some(until) = self.consumed_rebind_tickets.get(id) {
            if *until > now {
                return Err("该换绑安全凭证已使用，请重新验证".to_string());
            }
            drop(until);
            self.consumed_rebind_tickets.remove(id);
        }
        Ok(())
    }

    /// 限制单张换绑 Step-1 凭证最多向新目标发送 3 次验证码，杜绝拿合法凭证遍历轰炸第三方号码
    pub fn check_rebind_ticket_send(&self, ticket_id: &str) -> Result<(), String> {
        let id = ticket_id.trim();
        self.check_rebind_ticket_not_consumed(id)?;
        let now = Instant::now();
        if !hit_window(
            &self.rebind_ticket_sends,
            id,
            REBIND_TICKET_MAX_SENDS,
            Duration::from_secs(REBIND_TICKET_WINDOW_SECS),
            now,
        ) {
            return Err("本次换绑获取新验证码次数已达上限，请重新验证原账号".to_string());
        }
        Ok(())
    }

    /// 换绑落库成功后立即作废对应 Step-1 凭证
    pub fn consume_rebind_ticket(&self, ticket_id: &str) {
        let id = ticket_id.trim();
        if id.is_empty() {
            return;
        }
        let now = Instant::now();
        if self.consumed_rebind_tickets.len() > 4_096 {
            self.consumed_rebind_tickets.retain(|_, until| *until > now);
        }
        self.rebind_ticket_sends.remove(id);
        self.consumed_rebind_tickets.insert(
            id.to_string(),
            now + Duration::from_secs(REBIND_TICKET_WINDOW_SECS + 60),
        );
    }

    /// 验证码发送配额：同 IP 每小时 20 次，同目标+用途每 24 小时 10 次。
    /// `target_key` 由调用方规范化（邮箱小写、手机号规范值）。
    pub fn check_code_send(&self, ip: &str, target_key: &str) -> Result<(), String> {
        let now = Instant::now();
        let ip = ip.trim();
        if !ip.is_empty()
            && ip != "unknown"
            && !hit_window(
                &self.code_send_ip_windows,
                ip,
                CODE_SEND_IP_MAX_PER_HOUR,
                Duration::from_secs(60 * 60),
                now,
            )
        {
            return Err("当前网络发送验证码过于频繁，请 1 小时后再试".to_string());
        }
        if !hit_window(
            &self.code_send_target_windows,
            target_key,
            CODE_SEND_TARGET_MAX_PER_DAY,
            Duration::from_secs(24 * 60 * 60),
            now,
        ) {
            return Err("该号码/邮箱今日获取验证码次数已达上限，请明天再试".to_string());
        }
        Ok(())
    }

    fn account_key(account: &str) -> String {
        account.trim().to_lowercase()
    }

    /// 账号是否处于锁定期（跨 IP 的按账号锁定）
    pub fn check_account_lock(&self, account: &str) -> Result<(), String> {
        let key = Self::account_key(account);
        if key.is_empty() {
            return Ok(());
        }
        let now = Instant::now();
        if let Some(until) = self.account_lockouts.get(&key) {
            if *until > now {
                let remaining_mins = until.duration_since(now).as_secs().div_ceil(60);
                return Err(format!(
                    "该账号登录失败次数过多，已临时锁定，请 {} 分钟后再试",
                    remaining_mins.max(1)
                ));
            }
            drop(until);
            self.account_lockouts.remove(&key);
        }
        Ok(())
    }

    /// 记录账号密码错误一次；达到阈值时锁定该账号
    pub fn record_account_failure(&self, account: &str) {
        let key = Self::account_key(account);
        if key.is_empty() {
            return;
        }
        let now = Instant::now();
        if self.account_lockouts.len() > 4_096 {
            self.account_lockouts.retain(|_, until| *until > now);
        }
        let window = Duration::from_secs(LOGIN_FAILURE_WINDOW_SECS);
        if !hit_window(
            &self.account_failures,
            &key,
            ACCOUNT_MAX_FAILURES - 1,
            window,
            now,
        ) {
            self.account_failures.remove(&key);
            self.account_lockouts
                .insert(key.clone(), now + Duration::from_secs(ACCOUNT_LOCKOUT_SECS));
            tracing::warn!(account = %key, "Account login failures exceeded, locked");
        }
    }

    /// 登录成功后清理账号失败计数
    pub fn clear_account_failures(&self, account: &str) {
        let key = Self::account_key(account);
        self.account_failures.remove(&key);
        self.account_lockouts.remove(&key);
    }

    /// 检查 IP 是否处于登录锁定状态（失败 10 次锁定 10 分钟）
    pub fn check_login_lock(&self, ip: &str) -> Result<(), String> {
        let ip = ip.trim();
        if ip.is_empty() || ip == "unknown" {
            return Ok(());
        }
        let now = Instant::now();

        if let Some(until) = self.login_lockouts.get(ip) {
            if *until > now {
                let remaining_secs = until.duration_since(now).as_secs();
                let remaining_mins = remaining_secs.div_ceil(60);
                return Err(format!(
                    "登录错误次数过多，已被锁定，请 {} 分钟后再试",
                    remaining_mins.max(1)
                ));
            }
            // 锁定已到期，释放锁定
            drop(until);
            self.login_lockouts.remove(ip);
        }

        Ok(())
    }

    /// 记录一次登录失败。连续失败满 10 次时锁定 10 分钟，并返回对应提示。
    pub fn record_login_failure(&self, ip: &str, base_err: &str) -> String {
        let ip = ip.trim();
        if ip.is_empty() || ip == "unknown" {
            return base_err.to_string();
        }
        let now = Instant::now();

        // 定期清理过期项，防止内存增长
        if self.login_failures.len() > 8_192 {
            self.login_failures.retain(|_, (_, last_fail)| {
                now.duration_since(*last_fail) <= Duration::from_secs(LOGIN_FAILURE_WINDOW_SECS)
            });
        }
        if self.login_lockouts.len() > 4_096 {
            self.login_lockouts.retain(|_, until| *until > now);
        }

        let mut entry = self
            .login_failures
            .entry(ip.to_string())
            .or_insert((0, now));
        let (count, last_fail) = *entry;

        // 如果距离上次失败已超过窗口期，重新从 1 开始计
        let new_count =
            if now.duration_since(last_fail) > Duration::from_secs(LOGIN_FAILURE_WINDOW_SECS) {
                1
            } else {
                count.saturating_add(1)
            };

        *entry = (new_count, now);

        if new_count >= LOGIN_MAX_FAILURES {
            // 达到 10 次：锁定 10 分钟
            self.login_lockouts.insert(
                ip.to_string(),
                now + Duration::from_secs(LOGIN_LOCKOUT_SECS),
            );
            // 清理计数器，以便 10 分钟解封后开始新一轮计次（一直错一直这个重复）
            drop(entry);
            self.login_failures.remove(ip);

            tracing::warn!(
                ip = %ip,
                "Login failed 10 times, locked for 10 minutes"
            );
            "登录错误次数已达 10 次，已锁定 10 分钟，请稍后再试".to_string()
        } else {
            let remaining = LOGIN_MAX_FAILURES - new_count;
            if remaining <= LOGIN_WARN_REMAINING_ATTEMPTS {
                format!("{}（还剩 {} 次尝试机会）", base_err, remaining)
            } else {
                base_err.to_string()
            }
        }
    }

    /// 登录成功后清理失败记录与锁定
    pub fn clear_login_failures(&self, ip: &str) {
        let ip = ip.trim();
        if !ip.is_empty() && ip != "unknown" {
            self.login_failures.remove(ip);
            self.login_lockouts.remove(ip);
        }
    }

    /// 检查普通用户登录来源 IP 是否处于苹果式渐进锁定态
    pub fn check_user_login_ip_lock(&self, ip: &str) -> Result<(), UserLoginLockInfo> {
        self.check_user_login_ip_lock_at(ip, Instant::now())
    }

    fn check_user_login_ip_lock_at(&self, ip: &str, now: Instant) -> Result<(), UserLoginLockInfo> {
        let ip = ip.trim();
        if ip.is_empty() || ip == "unknown" {
            return Ok(());
        }
        check_progressive_lock(
            &self.user_login_ip_states,
            ip,
            USER_LOGIN_IP_LOCK_THRESHOLD,
            UserLoginLockScope::Ip,
            now,
        )
    }

    /// 检查普通用户账号（规范化 `uid:<uid>` 或 `alias:<identifier>`）是否处于苹果式渐进锁定态
    pub fn check_user_login_account_lock(&self, account_key: &str) -> Result<(), UserLoginLockInfo> {
        self.check_user_login_account_lock_at(account_key, Instant::now())
    }

    fn check_user_login_account_lock_at(
        &self,
        account_key: &str,
        now: Instant,
    ) -> Result<(), UserLoginLockInfo> {
        let key = Self::account_key(account_key);
        if key.is_empty() {
            return Ok(());
        }
        check_progressive_lock(
            &self.user_login_account_states,
            &key,
            USER_LOGIN_ACCOUNT_LOCK_THRESHOLD,
            UserLoginLockScope::Account,
            now,
        )
    }

    /// 记录一次普通用户登录失败（同步推进账号与 IP 两个维度的苹果式渐进锁定），返回更严格的结果。
    /// `account_key` 为规范化键（单账号命中时用 `uid:<uid>`，多账号/未命中用 `alias:<identifier>`；仅记 IP 时传 `None`）。
    pub fn record_user_login_failure(
        &self,
        ip: &str,
        account_key: Option<&str>,
        base_err: &str,
    ) -> UserLoginFailureOutcome {
        self.record_user_login_failure_at(ip, account_key, base_err, Instant::now())
    }

    fn record_user_login_failure_at(
        &self,
        ip: &str,
        account_key: Option<&str>,
        base_err: &str,
        now: Instant,
    ) -> UserLoginFailureOutcome {
        let acc_key = account_key
            .map(Self::account_key)
            .filter(|k| !k.is_empty());
        let ip = ip.trim();
        let has_ip = !ip.is_empty() && ip != "unknown";

        let acc_outcome = acc_key.as_deref().map(|key| {
            record_progressive_failure(
                &self.user_login_account_states,
                key,
                USER_LOGIN_ACCOUNT_LOCK_THRESHOLD,
                UserLoginLockScope::Account,
                base_err,
                None,
                now,
            )
        });

        let ip_outcome = if has_ip {
            Some(record_progressive_failure(
                &self.user_login_ip_states,
                ip,
                USER_LOGIN_IP_LOCK_THRESHOLD,
                UserLoginLockScope::Ip,
                base_err,
                acc_key.as_deref(),
                now,
            ))
        } else {
            None
        };

        match (acc_outcome, ip_outcome) {
            (Some(UserLoginFailureOutcome::Locked(a)), Some(UserLoginFailureOutcome::Locked(b))) => {
                if b.retry_after_secs > a.retry_after_secs {
                    UserLoginFailureOutcome::Locked(b)
                } else {
                    UserLoginFailureOutcome::Locked(a)
                }
            }
            (Some(UserLoginFailureOutcome::Locked(a)), _) => UserLoginFailureOutcome::Locked(a),
            (_, Some(UserLoginFailureOutcome::Locked(b))) => UserLoginFailureOutcome::Locked(b),
            (
                Some(a @ UserLoginFailureOutcome::Retryable { remaining_attempts: ra, .. }),
                Some(b @ UserLoginFailureOutcome::Retryable { remaining_attempts: rb, .. }),
            ) => {
                if rb < ra {
                    b
                } else {
                    a
                }
            }
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => UserLoginFailureOutcome::Retryable {
                message: base_err.to_string(),
                failed_attempts: 0,
                remaining_attempts: USER_LOGIN_IP_LOCK_THRESHOLD,
                next_lock_secs: USER_LOGIN_LOCK_STEPS_SECS[0],
            },
        }
    }

    /// 清理普通用户账号的渐进锁定记录（登录成功 / 找回密码 / 管理员重置密码 / OAuth 登录成功）。
    /// 若传入 `ip`，仅当该 IP 的失败全部来源于本次被清理的同一账号键集合时才同步清理 IP 记录，
    /// 防止攻击者用小号成功登录绕过多账号撞库的 IP 渐进锁定。
    pub fn clear_user_login_for_account(&self, account_keys: &[String], ip: Option<&str>) {
        let normalized: Vec<String> = account_keys
            .iter()
            .map(|k| Self::account_key(k))
            .filter(|k| !k.is_empty())
            .collect();
        for key in &normalized {
            self.user_login_account_states.remove(key);
        }
        if let Some(ip) = ip
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "unknown")
        {
            let should_clear_ip =
                self.user_login_ip_states
                    .get(ip)
                    .is_some_and(|st| match &st.target {
                        Some(IpFailureTarget::Single(target)) => {
                            normalized.iter().any(|k| k == target)
                        }
                        _ => false,
                    });
            if should_clear_ip {
                self.user_login_ip_states.remove(ip);
            }
        }
    }

    /// 登录尝试限流：同一 IP 每分钟最多 `per_minute` 次（默认 10）。
    pub fn check_login_ip(&self, ip: &str, per_minute: u32) -> bool {
        let limit = per_minute.max(1);
        let limiter = self
            .login_ip_limits
            .entry(ip.to_string())
            .or_insert_with(|| {
                let quota = Quota::per_minute(NonZeroU32::new(limit).unwrap());
                Arc::new(RateLimiter::direct(quota))
            });
        limiter.check().is_ok()
    }

    /// 公开推广点击记录按 IP 限流（每分钟最多 30 次），防止伪造/随机 aff 灌爆数据库表
    pub fn check_link_click_ip(&self, ip: &str) -> bool {
        let ip = ip.trim();
        if ip.is_empty() || ip == "unknown" {
            return true;
        }
        hit_window(
            &self.link_click_ip_windows,
            ip,
            LINK_CLICK_IP_MAX_PER_MIN,
            Duration::from_secs(60),
            Instant::now(),
        )
    }

    /// 检查来源 IP 是否因高频探测 `admin_path` 已被暂时屏蔽回显
    pub fn is_admin_entry_probe_blocked(&self, ip: &str) -> bool {
        let ip = ip.trim();
        if ip.is_empty() || ip == "unknown" {
            return false;
        }
        let now = Instant::now();
        self.admin_entry_probe_ip_windows
            .get(ip)
            .is_some_and(|entry| {
                now.duration_since(entry.1) <= Duration::from_secs(60)
                    && entry.0 >= ADMIN_ENTRY_PROBE_MAX_PER_MIN
            })
    }

    /// 记录一次未命中 `admin_path` 的 `?entry=` 探测，达到每分钟上限后返回 `false`
    pub fn record_admin_entry_probe_miss(&self, ip: &str) -> bool {
        let ip = ip.trim();
        if ip.is_empty() || ip == "unknown" {
            return true;
        }
        hit_window(
            &self.admin_entry_probe_ip_windows,
            ip,
            ADMIN_ENTRY_PROBE_MAX_PER_MIN,
            Duration::from_secs(60),
            Instant::now(),
        )
    }

    /// 在线支付下单内存频控：
    /// - 同用户 1 分钟内最多 2 次（原子挡住脚本并发连发穿透数据库笔数与频次检查）
    /// - 同 IP 10 分钟内最多 10 次（防止同源代理/机房 IP 切换多账号批量拉码）
    pub fn check_pay_create(&self, user_id: &str, ip: &str) -> Result<(), String> {
        let now = Instant::now();
        let uid = user_id.trim();
        if !uid.is_empty()
            && !hit_window(
                &self.pay_create_user_windows,
                uid,
                PAY_CREATE_USER_MAX_PER_MIN,
                Duration::from_secs(60),
                now,
            )
        {
            return Err("创建支付订单过于频繁，请 1 分钟后再试".to_string());
        }
        let ip = ip.trim();
        if !ip.is_empty()
            && ip != "unknown"
            && !hit_window(
                &self.pay_create_ip_windows,
                ip,
                PAY_CREATE_IP_MAX_PER_10M,
                Duration::from_secs(10 * 60),
                now,
            )
        {
            return Err("当前网络创建支付订单过于频繁，请稍后再试".to_string());
        }
        Ok(())
    }

    /// 兑换码 IP 防刷：
    /// - 已封禁：直接拒绝（24 小时）
    /// - 1 分钟内超过 [`REDEEM_IP_MAX_PER_MINUTE`] 次：立即封禁 24 小时
    /// - 每次调用计 1 次（含无效码尝试）
    pub fn check_redeem_ip(&self, ip: &str) -> Result<(), String> {
        const WINDOW_SECS: u64 = 60;
        const REDEEM_IP_MAX_PER_MINUTE: u32 = 20;
        const BAN_SECS: u64 = 24 * 60 * 60;

        let ip = ip.trim();
        if ip.is_empty() || ip == "unknown" {
            return Ok(());
        }

        let now = Instant::now();

        // 清理过期封禁 / 过期窗口，避免内存无限涨
        if self.redeem_ip_bans.len() > 4_096 {
            self.redeem_ip_bans.retain(|_, until| *until > now);
        }
        if self.redeem_ip_windows.len() > 8_192 {
            self.redeem_ip_windows.retain(|_, (_, start)| {
                now.duration_since(*start) <= Duration::from_secs(WINDOW_SECS * 2)
            });
        }

        if let Some(until) = self.redeem_ip_bans.get(ip) {
            if *until > now {
                return Err("当前 IP 因异常兑换请求已被封禁 24 小时，请稍后再试".to_string());
            }
            drop(until);
            self.redeem_ip_bans.remove(ip);
        }

        let mut banned = false;
        {
            let mut entry = self
                .redeem_ip_windows
                .entry(ip.to_string())
                .or_insert((0, now));
            let (count, start) = *entry;
            if now.duration_since(start) > Duration::from_secs(WINDOW_SECS) {
                *entry = (1, now);
            } else {
                let new_count = count.saturating_add(1);
                *entry = (new_count, start);
                if new_count > REDEEM_IP_MAX_PER_MINUTE {
                    banned = true;
                }
            }
        }

        if banned {
            self.redeem_ip_bans
                .insert(ip.to_string(), now + Duration::from_secs(BAN_SECS));
            self.redeem_ip_windows.remove(ip);
            tracing::warn!(
                ip = %ip,
                "Redemption IP banned for 24h due to excessive attempts"
            );
            return Err("当前 IP 因异常兑换请求已被封禁 24 小时，请稍后再试".to_string());
        }

        Ok(())
    }

    pub fn invalidate_token(&self, token_id: i64) {
        self.token_rps_limits.remove(&token_id);
        self.token_rpm_limits.remove(&token_id);
    }

    pub fn check_rps(&self, token_id: i64, rps: i64) -> bool {
        if rps <= 0 {
            self.token_rps_limits.remove(&token_id);
            return true;
        }

        if let Some(existing) = self.token_rps_limits.get(&token_id) {
            if existing.0 == rps {
                return existing.1.check().is_ok();
            }
        }

        let rps_u32 = (rps as u64).min(u32::MAX as u64) as u32;
        let quota = Quota::per_second(NonZeroU32::new(rps_u32).unwrap());
        let limiter = Arc::new(RateLimiter::direct(quota));
        let ok = limiter.check().is_ok();
        self.token_rps_limits.insert(token_id, (rps, limiter));
        ok
    }

    pub fn check_rpm(&self, token_id: i64, rpm: i64) -> bool {
        if rpm <= 0 {
            self.token_rpm_limits.remove(&token_id);
            return true;
        }

        if let Some(existing) = self.token_rpm_limits.get(&token_id) {
            if existing.0 == rpm {
                return existing.1.check().is_ok();
            }
        }

        let rpm_u32 = (rpm as u64).min(u32::MAX as u64) as u32;
        let quota = Quota::per_minute(NonZeroU32::new(rpm_u32).unwrap());
        let limiter = Arc::new(RateLimiter::direct(quota));
        let ok = limiter.check().is_ok();
        self.token_rpm_limits.insert(token_id, (rpm, limiter));
        ok
    }

    /// 重度查询限流（如日志列表、开放高级接口），同一 key 每分钟最多 `per_minute` 次；
    /// 超过软上限自动按空闲时间淘汰过期项，极端分布式泛洪达硬上限时对未知新键快速失败，防止内存无限增长
    pub fn check_heavy_query(&self, key: &str, per_minute: u32) -> bool {
        let now = Instant::now();
        if self.logs_query_limits.len() > HEAVY_QUERY_SOFT_MAX_KEYS {
            let idle_ttl = Duration::from_secs(HEAVY_QUERY_IDLE_TTL_SECS);
            self.logs_query_limits
                .retain(|_, (_, last_seen)| now.duration_since(*last_seen) < idle_ttl);
            if self.logs_query_limits.len() > HEAVY_QUERY_SOFT_MAX_KEYS {
                let pressure_ttl = Duration::from_secs(HEAVY_QUERY_PRESSURE_TTL_SECS);
                self.logs_query_limits
                    .retain(|_, (_, last_seen)| now.duration_since(*last_seen) < pressure_ttl);
            }
            if self.logs_query_limits.len() >= HEAVY_QUERY_HARD_MAX_KEYS
                && !self.logs_query_limits.contains_key(key)
            {
                return false;
            }
        }
        let limit = per_minute.max(1);
        let mut entry = self
            .logs_query_limits
            .entry(key.to_string())
            .or_insert_with(|| {
                let quota = Quota::per_minute(NonZeroU32::new(limit).unwrap());
                (Arc::new(RateLimiter::direct(quota)), now)
            });
        entry.1 = now;
        entry.0.check().is_ok()
    }

    /// 无锁只读检查来源 IP 是否已因连续无效中继鉴权触发 1 分钟熔断（正常 IP 零分配、零写锁）
    pub fn is_relay_auth_ip_blocked(&self, ip: &str) -> bool {
        self.relay_auth_invalid_ip_windows.get(ip).is_some_and(|e| {
            e.0 >= RELAY_AUTH_INVALID_MAX_PER_MIN && e.1.elapsed() <= Duration::from_secs(60)
        })
    }

    /// 记录一次无效中继鉴权（缺头/格式错/无效 Key）；未达上限返回 true，已达上限返回 false
    pub fn record_relay_auth_invalid(&self, ip: &str) -> bool {
        hit_window(
            &self.relay_auth_invalid_ip_windows,
            ip,
            RELAY_AUTH_INVALID_MAX_PER_MIN,
            Duration::from_secs(60),
            Instant::now(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_record_login_failure_warning_threshold() {
        let limiter = GlobalRateLimiter::new();
        let ip = "192.0.2.1";
        let base_err = "用户名或密码错误";

        // 第 1 到 6 次失败（还剩 9 到 4 次），不提示剩余次数
        for _ in 1..=6 {
            let msg = limiter.record_login_failure(ip, base_err);
            assert_eq!(msg, base_err);
        }

        // 第 7 次失败（还剩 3 次），开始提示剩余 3 次
        let msg7 = limiter.record_login_failure(ip, base_err);
        assert_eq!(msg7, format!("{}（还剩 3 次尝试机会）", base_err));

        // 第 8 次失败（还剩 2 次）
        let msg8 = limiter.record_login_failure(ip, base_err);
        assert_eq!(msg8, format!("{}（还剩 2 次尝试机会）", base_err));

        // 第 9 次失败（还剩 1 次）
        let msg9 = limiter.record_login_failure(ip, base_err);
        assert_eq!(msg9, format!("{}（还剩 1 次尝试机会）", base_err));

        // 第 10 次失败，触发锁定
        let msg10 = limiter.record_login_failure(ip, base_err);
        assert!(msg10.contains("已锁定 10 分钟"));
    }

    #[test]
    fn code_send_target_capped_per_day() {
        let limiter = GlobalRateLimiter::new();
        for i in 0..CODE_SEND_TARGET_MAX_PER_DAY {
            let ip = format!("198.51.100.{i}");
            assert!(limiter
                .check_code_send(&ip, "reset_password:a@b.com")
                .is_ok());
        }
        assert!(limiter
            .check_code_send("198.51.100.200", "reset_password:a@b.com")
            .is_err());
        assert!(limiter
            .check_code_send("198.51.100.200", "register:a@b.com")
            .is_ok());
    }

    #[test]
    fn code_send_ip_capped_per_hour() {
        let limiter = GlobalRateLimiter::new();
        for i in 0..CODE_SEND_IP_MAX_PER_HOUR {
            assert!(limiter
                .check_code_send("192.0.2.9", &format!("register:{i}"))
                .is_ok());
        }
        assert!(limiter.check_code_send("192.0.2.9", "register:x").is_err());
    }

    #[test]
    fn account_locks_after_threshold_and_clears() {
        let limiter = GlobalRateLimiter::new();
        for _ in 0..ACCOUNT_MAX_FAILURES - 1 {
            limiter.record_account_failure("Alice");
            assert!(limiter.check_account_lock("alice").is_ok());
        }
        limiter.record_account_failure("alice ");
        assert!(limiter.check_account_lock("ALICE").is_err());
        limiter.clear_account_failures("alice");
        assert!(limiter.check_account_lock("alice").is_ok());
    }

    #[test]
    fn token_rps_and_rpm_update_dynamically() {
        let limiter = GlobalRateLimiter::new();
        assert!(limiter.check_rps(1, 1));
        assert!(!limiter.check_rps(1, 1));
        // 修改配额上限后立即按新上限生效
        assert!(limiter.check_rps(1, 5));
        assert!(limiter.check_rps(1, 0));

        assert!(limiter.check_rpm(1, 1));
        assert!(!limiter.check_rpm(1, 1));
        assert!(limiter.check_rpm(1, 5));
        assert!(limiter.check_rpm(1, 0));
    }

    #[test]
    fn code_send_cooldown_and_rebind_ticket_quotas() {
        let limiter = GlobalRateLimiter::new();
        assert!(limiter
            .acquire_code_send_cooldown("bind_mobile:13800138000", 60)
            .is_ok());
        assert!(limiter
            .acquire_code_send_cooldown("bind_mobile:13800138000", 60)
            .is_err());
        limiter.release_code_send_cooldown("bind_mobile:13800138000");
        assert!(limiter
            .acquire_code_send_cooldown("bind_mobile:13800138000", 60)
            .is_ok());

        for _ in 0..CODE_SEND_USER_MAX_PER_10M {
            assert!(limiter.check_user_code_send("user-1").is_ok());
        }
        assert!(limiter.check_user_code_send("user-1").is_err());

        for _ in 0..REBIND_TICKET_MAX_SENDS {
            assert!(limiter.check_rebind_ticket_send("ticket-abc").is_ok());
        }
        assert!(limiter.check_rebind_ticket_send("ticket-abc").is_err());

        assert!(limiter.check_rebind_ticket_send("ticket-xyz").is_ok());
        limiter.consume_rebind_ticket("ticket-xyz");
        assert!(limiter
            .check_rebind_ticket_not_consumed("ticket-xyz")
            .is_err());
        assert!(limiter.check_rebind_ticket_send("ticket-xyz").is_err());
    }

    #[test]
    fn link_click_ip_capped_per_minute() {
        let limiter = GlobalRateLimiter::new();
        for _ in 0..LINK_CLICK_IP_MAX_PER_MIN {
            assert!(limiter.check_link_click_ip("198.51.100.7"));
        }
        assert!(!limiter.check_link_click_ip("198.51.100.7"));
        assert!(limiter.check_link_click_ip("198.51.100.8"));
    }

    #[test]
    fn heavy_query_enforces_quota_and_tracks_last_seen() {
        let limiter = GlobalRateLimiter::new();
        for _ in 0..3 {
            assert!(limiter.check_heavy_query("open_acct_user:u1", 3));
        }
        assert!(!limiter.check_heavy_query("open_acct_user:u1", 3));
        assert!(limiter.check_heavy_query("open_acct_user:u2", 3));
        assert_eq!(limiter.logs_query_limits.len(), 2);
    }

    #[test]
    fn relay_auth_invalid_blocks_only_after_invalid_threshold() {
        let limiter = GlobalRateLimiter::new();
        assert!(!limiter.is_relay_auth_ip_blocked("203.0.113.10"));
        for _ in 0..RELAY_AUTH_INVALID_MAX_PER_MIN {
            assert!(!limiter.is_relay_auth_ip_blocked("203.0.113.10"));
            assert!(limiter.record_relay_auth_invalid("203.0.113.10"));
        }
        assert!(limiter.is_relay_auth_ip_blocked("203.0.113.10"));
        assert!(!limiter.record_relay_auth_invalid("203.0.113.10"));
        assert!(!limiter.is_relay_auth_ip_blocked("203.0.113.11"));
    }

    #[test]
    fn pay_create_limits_user_and_ip() {
        let limiter = GlobalRateLimiter::new();
        for _ in 0..PAY_CREATE_USER_MAX_PER_MIN {
            assert!(limiter.check_pay_create("u1", "203.0.113.1").is_ok());
        }
        // 同用户超过每分钟上限被拦截，不影响其他用户
        assert!(limiter.check_pay_create("u1", "203.0.113.1").is_err());

        // 同 IP 切换多个账号，累计达到 IP 上限后拦截
        let remaining = PAY_CREATE_IP_MAX_PER_10M - PAY_CREATE_USER_MAX_PER_MIN;
        for i in 0..remaining {
            assert!(limiter
                .check_pay_create(&format!("u_other_{i}"), "203.0.113.1")
                .is_ok());
        }
        assert!(limiter.check_pay_create("u_extra", "203.0.113.1").is_err());
        // 其他 IP 仍可正常下单
        assert!(limiter.check_pay_create("u_extra", "203.0.113.2").is_ok());
    }

    #[test]
    fn admin_entry_probe_blocks_after_miss_threshold() {
        let limiter = GlobalRateLimiter::new();
        assert!(!limiter.is_admin_entry_probe_blocked("198.51.100.20"));
        for _ in 0..ADMIN_ENTRY_PROBE_MAX_PER_MIN {
            assert!(!limiter.is_admin_entry_probe_blocked("198.51.100.20"));
            assert!(limiter.record_admin_entry_probe_miss("198.51.100.20"));
        }
        assert!(limiter.is_admin_entry_probe_blocked("198.51.100.20"));
        assert!(!limiter.record_admin_entry_probe_miss("198.51.100.20"));
        assert!(!limiter.is_admin_entry_probe_blocked("198.51.100.21"));
    }

    #[test]
    fn user_login_progressive_apple_lockout_schedule_and_non_escalation() {
        let limiter = GlobalRateLimiter::new();
        let ip = "198.51.100.42";
        let account = "uid:100088";
        let base_err = "密码错误";
        let mut now = Instant::now();

        // 第 1~2 次：仅报基础错误，不预警不锁定
        for attempt in 1..=2 {
            let out = limiter.record_user_login_failure_at(ip, Some(account), base_err, now);
            assert_eq!(
                out,
                UserLoginFailureOutcome::Retryable {
                    message: base_err.to_string(),
                    failed_attempts: attempt,
                    remaining_attempts: 5 - attempt,
                    next_lock_secs: 60,
                }
            );
            assert!(limiter.check_user_login_account_lock_at(account, now).is_ok());
        }

        // 第 3 次：剩余 2 次预警
        let out3 = limiter.record_user_login_failure_at(ip, Some(account), base_err, now);
        match out3 {
            UserLoginFailureOutcome::Retryable {
                message,
                failed_attempts,
                remaining_attempts,
                ..
            } => {
                assert_eq!(failed_attempts, 3);
                assert_eq!(remaining_attempts, 2);
                assert!(message.contains("还剩 2 次机会"));
            }
            other => panic!("expected retryable on 3rd failure, got {other:?}"),
        }

        // 第 4 次：剩余 1 次强预警（预告将锁定 1 分钟）
        let out4 = limiter.record_user_login_failure_at(ip, Some(account), base_err, now);
        match out4 {
            UserLoginFailureOutcome::Retryable {
                message,
                failed_attempts,
                remaining_attempts,
                ..
            } => {
                assert_eq!(failed_attempts, 4);
                assert_eq!(remaining_attempts, 1);
                assert!(message.contains("再错 1 次将锁定 1 分钟"));
            }
            other => panic!("expected retryable on 4th failure, got {other:?}"),
        }

        // 第 5~12 次：严格按 Apple 阶梯递增 1m -> 5m -> 15m -> 1h -> 3h -> 8h -> 24h -> 24h(封顶)
        let expected_steps: [(u32, u32, u64, Option<u64>); 8] = [
            (5, 1, 60, Some(300)),
            (6, 2, 300, Some(900)),
            (7, 3, 900, Some(3600)),
            (8, 4, 3600, Some(10800)),
            (9, 5, 10800, Some(28800)),
            (10, 6, 28800, Some(86400)),
            (11, 7, 86400, None),
            (12, 7, 86400, None),
        ];

        for (expected_failures, expected_level, expected_secs, expected_next) in expected_steps {
            let out = limiter.record_user_login_failure_at(ip, Some(account), base_err, now);
            let UserLoginFailureOutcome::Locked(info) = out else {
                panic!("expected lock on failure #{expected_failures}, got {out:?}");
            };
            assert_eq!(info.scope, UserLoginLockScope::Account);
            assert_eq!(info.failed_attempts, expected_failures);
            assert_eq!(info.lock_level, expected_level);
            assert_eq!(info.retry_after_secs, expected_secs);
            assert_eq!(info.next_lock_secs, expected_next);

            // 锁定期内并发或重复请求绝不叠加次数或越级升级
            let mid_now = now + Duration::from_secs(expected_secs / 2);
            let locked = limiter
                .check_user_login_account_lock_at(account, mid_now)
                .expect_err("account should remain locked mid-window");
            assert_eq!(locked.lock_level, expected_level);
            assert_eq!(locked.failed_attempts, expected_failures);

            let concurrent =
                limiter.record_user_login_failure_at(ip, Some(account), base_err, mid_now);
            let UserLoginFailureOutcome::Locked(concurrent_info) = concurrent else {
                panic!("expected locked during active lockout");
            };
            assert_eq!(concurrent_info.lock_level, expected_level);
            assert_eq!(concurrent_info.failed_attempts, expected_failures);

            // 与管理后台登录锁完全隔离（同 IP 不受普通用户登录锁定影响）
            assert!(limiter.check_login_lock(ip).is_ok());
            assert!(limiter.check_account_lock(account).is_ok());

            // 锁定刚到期后推进 1 秒，准备进入下一档测试
            now += Duration::from_secs(expected_secs + 1);
            assert!(limiter.check_user_login_account_lock_at(account, now).is_ok());
        }
    }

    #[test]
    fn user_login_decay_measures_after_lockout_expiry_and_resets_cleanly() {
        let limiter = GlobalRateLimiter::new();
        let ip = "198.51.100.77";
        let account = "uid:200001";
        let mut now = Instant::now();

        // 连续推进到第 8 次失败（1 小时锁定）
        for step_wait in [0u64, 0, 0, 0, 61, 301, 901] {
            let _ = limiter.record_user_login_failure_at(ip, Some(account), "err", now);
            now += Duration::from_secs(step_wait);
        }
        let lock_1h = limiter.record_user_login_failure_at(ip, Some(account), "err", now);
        assert!(matches!(
            lock_1h,
            UserLoginFailureOutcome::Locked(UserLoginLockInfo {
                lock_level: 4,
                retry_after_secs: 3600,
                ..
            })
        ));

        // 1 小时锁到期后静默 23 小时 59 分（< 24 小时）：仍未衰减，再错一次立即升级到 3 小时
        let before_decay = now + Duration::from_secs(3600 + USER_LOGIN_DECAY_SECS - 60);
        let lock_3h = limiter.record_user_login_failure_at(ip, Some(account), "err", before_decay);
        assert!(matches!(
            lock_3h,
            UserLoginFailureOutcome::Locked(UserLoginLockInfo {
                lock_level: 5,
                retry_after_secs: 10800,
                ..
            })
        ));

        // 3 小时锁到期后静默满 24 小时：彻底清零，重新从第 1 次失败开始计
        let after_decay = before_decay + Duration::from_secs(10800 + USER_LOGIN_DECAY_SECS);
        let reset = limiter.record_user_login_failure_at(ip, Some(account), "err", after_decay);
        assert!(matches!(
            reset,
            UserLoginFailureOutcome::Retryable {
                failed_attempts: 1,
                remaining_attempts: 4,
                ..
            }
        ));
    }

    #[test]
    fn user_login_ip_spray_and_single_target_clear_semantics() {
        let limiter = GlobalRateLimiter::new();
        let office_ip = "203.0.113.50";
        let now = Instant::now();

        // 同办公室 NAT IP：Alice 连续输错 5 次只锁 Alice，不影响同事 Bob
        for _ in 0..5 {
            let _ = limiter.record_user_login_failure_at(office_ip, Some("uid:alice"), "err", now);
        }
        assert!(limiter.check_user_login_account_lock_at("uid:alice", now).is_err());
        assert!(limiter.check_user_login_ip_lock_at(office_ip, now).is_ok());
        assert!(limiter.check_user_login_account_lock_at("uid:bob", now).is_ok());

        // Alice 找回密码/成功登录后，由于该 IP 全部失败均指向 uid:alice，账号与 IP 记录一并清空
        limiter.clear_user_login_for_account(&["uid:alice".to_string()], Some(office_ip));
        assert!(limiter.check_user_login_account_lock_at("uid:alice", now).is_ok());
        assert!(!limiter.user_login_ip_states.contains_key(office_ip));

        // 攻击者同 IP 跨多账号撞库：第 10 次触发 IP 级渐进锁定，且用小号成功登录绝不能清掉 IP 撞库锁
        let attacker_ip = "203.0.113.99";
        let mut t = now;
        for i in 1..=9 {
            let out = limiter.record_user_login_failure_at(
                attacker_ip,
                Some(&format!("uid:victim{i}")),
                "err",
                t,
            );
            assert!(matches!(out, UserLoginFailureOutcome::Retryable { .. }));
        }
        // 攻击者用自己的小号登录成功，尝试清洗 IP 计数 -> 不应清掉多目标撞库计数
        limiter.clear_user_login_for_account(&["uid:throwaway".to_string()], Some(attacker_ip));
        assert!(limiter.user_login_ip_states.contains_key(attacker_ip));

        // 第 10 次撞库直接触发 IP 级 1 分钟锁；解锁后第 11 次升级为 5 分钟锁
        let lock1 = limiter.record_user_login_failure_at(attacker_ip, Some("uid:victim10"), "err", t);
        assert!(matches!(
            lock1,
            UserLoginFailureOutcome::Locked(UserLoginLockInfo {
                scope: UserLoginLockScope::Ip,
                lock_level: 1,
                retry_after_secs: 60,
                ..
            })
        ));
        t += Duration::from_secs(61);
        let lock2 = limiter.record_user_login_failure_at(attacker_ip, Some("uid:victim11"), "err", t);
        assert!(matches!(
            lock2,
            UserLoginFailureOutcome::Locked(UserLoginLockInfo {
                scope: UserLoginLockScope::Ip,
                lock_level: 2,
                retry_after_secs: 300,
                ..
            })
        ));
    }

    #[test]
    fn format_lock_duration_zh_handles_boundaries() {
        assert_eq!(format_lock_duration_zh(1), "1 秒");
        assert_eq!(format_lock_duration_zh(59), "59 秒");
        assert_eq!(format_lock_duration_zh(60), "1 分钟");
        assert_eq!(format_lock_duration_zh(61), "1 分 1 秒");
        assert_eq!(format_lock_duration_zh(300), "5 分钟");
        assert_eq!(format_lock_duration_zh(900), "15 分钟");
        assert_eq!(format_lock_duration_zh(3600), "1 小时");
        assert_eq!(format_lock_duration_zh(3660), "1 小时 1 分钟");
        assert_eq!(format_lock_duration_zh(7199), "2 小时");
        assert_eq!(format_lock_duration_zh(10800), "3 小时");
        assert_eq!(format_lock_duration_zh(28800), "8 小时");
        assert_eq!(format_lock_duration_zh(86400), "24 小时");

        // 向上取整防止前端比后端早 1 秒解锁回弹
        let base = Instant::now();
        assert_eq!(remaining_secs_ceil(base + Duration::from_millis(59_100), base), 60);
        assert_eq!(remaining_secs_ceil(base + Duration::from_secs(60), base), 60);
        assert_eq!(remaining_secs_ceil(base + Duration::from_millis(200), base), 1);

        // 禁用账号探测（target = None）后不得被同 IP 合法小号登录洗白计数
        let limiter = GlobalRateLimiter::new();
        let ip = "203.0.113.120";
        let _ = limiter.record_user_login_failure_at(ip, Some("uid:alice"), "err", base);
        let _ = limiter.record_user_login_failure_at(ip, None, "disabled", base);
        limiter.clear_user_login_for_account(&["uid:alice".to_string()], Some(ip));
        assert!(limiter.user_login_ip_states.contains_key(ip));
    }
}
