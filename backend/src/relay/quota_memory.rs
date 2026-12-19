/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 纯内存限额拦截器（DashMap<token_id, Arc<QuotaSlot>>）
//!
//! 设计要点：
//! - Key = `token_id (i64)`，单令牌唯一槽位，彻底杜绝历史 Key 堆积（旧方案 `token_id:day` 会随天数线性膨胀）。
//! - 跨本地日/周/月直接在槽位内懒刷新（原子 CAS），零锁争用。
//! - 限额预存微单位整数 `u64`，热路径 0 浮点运算、0 除法。
//! - 鉴权中间件直接传入已查出的 `ApiToken`，消除了旧方案的二次数据库查询。
//! - 支持在途预扣占用（`inflight_reserved`），源头 CAS 原子预占 + RAII 托管 + `pending_log_id` 闭环释放，彻底杜绝高并发限额穿透。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use dashmap::DashMap;

use crate::models::ApiToken;
use crate::time_system::{local_period_keys, PeriodKeys};

/// f64 额度 ↔ 微单位整数（精度与 money::MONEY_SCALE 保持一致：1e-6）
#[inline(always)]
pub(crate) fn to_micros(v: f64) -> u64 {
    if v <= 0.0 {
        0
    } else {
        (v * crate::money::MONEY_SCALE).round() as u64
    }
}

/// 限额字段：< 0 表示无限制，转为 None；≥ 0 预转为微单位 u64
#[inline(always)]
fn limit_micros_opt(limit: f64) -> Option<u64> {
    if limit < 0.0 {
        None
    } else {
        Some(to_micros(limit))
    }
}

/// 跨日/周/月周期的已用计数懒刷新辅助：
/// 用 AtomicU64 存储 `day_key` 的哈希（FNV-1a 变体，32bit 足够区分自然日键），
/// 匹配则保留，不匹配则清零——无锁、无堆分配、无 clone。
///
/// 安全性说明：哈希碰撞概率极低（日期格式为 `YYYY-WW`/`YYYY-MM`），
/// 即便碰撞也只是多重置一次计数器（保守不超额），不影响计费安全。
fn key_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[derive(Debug, Clone, Copy)]
pub struct TokenQuotaSnapshot {
    pub total_used: f64,
    pub daily_used: f64,
    pub weekly_used: f64,
    pub monthly_used: f64,
    pub usage_used: i64,
}

#[derive(Debug)]
pub struct QuotaSlot {
    write_lock: std::sync::Mutex<()>,
    day_hash: AtomicU64,
    week_hash: AtomicU64,
    month_hash: AtomicU64,

    daily_used: AtomicU64,
    weekly_used: AtomicU64,
    monthly_used: AtomicU64,
    total_used: AtomicU64,
    usage_used: AtomicU64,
    inflight_reserved: AtomicU64,
    inflight_count: AtomicU64,

    daily_limit: Option<u64>,
    weekly_limit: Option<u64>,
    monthly_limit: Option<u64>,
    total_limit: Option<u64>,
    usage_limit: Option<u64>,
}

/// 0 预扣请求在带金额上限的令牌上按笔临时预占的微单位保底额度（0.10 元 = 100_000 微单位；若剩余额度不足 0.10 则预占全部剩余额），
/// 结算或关单时全额释放，杜绝 `pre_deduction=0` 请求高并发绕过 `QuotaMemory` 击穿令牌限额。
const ZERO_PREPAY_QUOTA_HOLD_MICROS: u64 = 100_000;

impl QuotaSlot {
    #[inline]
    pub fn has_amount_limit(&self) -> bool {
        self.total_limit.is_some()
            || self.daily_limit.is_some()
            || self.weekly_limit.is_some()
            || self.monthly_limit.is_some()
    }
    /// 实际预占微单位：有预扣额按预扣额；0 预扣且带金额上限时按 `0.10` 元与剩余额度较小值保底（至少 1 微元）；否则 0
    #[inline]
    pub(crate) fn hold_micros(&self, raw: u64) -> u64 {
        if raw > 0 {
            raw
        } else if self.has_amount_limit() {
            self.remaining_min_micros()
                .unwrap_or(0)
                .min(ZERO_PREPAY_QUOTA_HOLD_MICROS)
                .max(1)
        } else {
            0
        }
    }
    pub(crate) fn from_period_limits(
        daily_limit: f64,
        weekly_limit: f64,
        monthly_limit: f64,
        daily_used: f64,
        weekly_used: f64,
        monthly_used: f64,
        last_day: &str,
        last_week: &str,
        last_month: &str,
        keys: &PeriodKeys,
    ) -> Self {
        let daily = if last_day == keys.day {
            daily_used.max(0.0)
        } else {
            0.0
        };
        let weekly = if last_week == keys.week {
            weekly_used.max(0.0)
        } else {
            0.0
        };
        let monthly = if last_month == keys.month {
            monthly_used.max(0.0)
        } else {
            0.0
        };
        Self {
            write_lock: std::sync::Mutex::new(()),
            day_hash: AtomicU64::new(key_hash(&keys.day)),
            week_hash: AtomicU64::new(key_hash(&keys.week)),
            month_hash: AtomicU64::new(key_hash(&keys.month)),
            daily_used: AtomicU64::new(to_micros(daily)),
            weekly_used: AtomicU64::new(to_micros(weekly)),
            monthly_used: AtomicU64::new(to_micros(monthly)),
            total_used: AtomicU64::new(0),
            usage_used: AtomicU64::new(0),
            inflight_reserved: AtomicU64::new(0),
            inflight_count: AtomicU64::new(0),
            daily_limit: limit_micros_opt(daily_limit),
            weekly_limit: limit_micros_opt(weekly_limit),
            monthly_limit: limit_micros_opt(monthly_limit),
            total_limit: None,
            usage_limit: None,
        }
    }
    pub(crate) fn release_hold(&self, amount: u64, count: u64) {
        if amount > 0 {
            MemoryQuotaGuard::saturating_sub(&self.inflight_reserved, amount);
        }
        if count > 0 {
            MemoryQuotaGuard::saturating_sub(&self.inflight_count, count);
        }
    }
    pub(crate) fn force_sub(&self, amount: f64, refund_count: i64) {
        if amount <= 0.0 && refund_count <= 0 {
            return;
        }
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        if amount > 0.0 {
            let sub = to_micros(amount);
            MemoryQuotaGuard::saturating_sub(&self.daily_used, sub);
            MemoryQuotaGuard::saturating_sub(&self.weekly_used, sub);
            MemoryQuotaGuard::saturating_sub(&self.monthly_used, sub);
            MemoryQuotaGuard::saturating_sub(&self.total_used, sub);
        }
        if refund_count > 0 {
            MemoryQuotaGuard::saturating_sub(&self.usage_used, refund_count as u64);
        }
    }
    pub fn from_token(token: &ApiToken, keys: &PeriodKeys) -> Self {
        let daily = if token.last_reset_day.as_deref() == Some(keys.day.as_str()) {
            token.daily_quota_used.max(0.0)
        } else {
            0.0
        };
        let weekly = if token.last_reset_week.as_deref() == Some(keys.week.as_str()) {
            token.weekly_quota_used.max(0.0)
        } else {
            0.0
        };
        let monthly = if token.last_reset_month.as_deref() == Some(keys.month.as_str()) {
            token.monthly_quota_used.max(0.0)
        } else {
            0.0
        };

        Self {
            write_lock: std::sync::Mutex::new(()),
            day_hash: AtomicU64::new(key_hash(&keys.day)),
            week_hash: AtomicU64::new(key_hash(&keys.week)),
            month_hash: AtomicU64::new(key_hash(&keys.month)),
            daily_used: AtomicU64::new(to_micros(daily)),
            weekly_used: AtomicU64::new(to_micros(weekly)),
            monthly_used: AtomicU64::new(to_micros(monthly)),
            total_used: AtomicU64::new(to_micros(token.quota_used.max(0.0))),
            usage_used: AtomicU64::new(token.usage_used.max(0) as u64),
            inflight_reserved: AtomicU64::new(0),
            inflight_count: AtomicU64::new(0),
            daily_limit: limit_micros_opt(token.daily_quota_limit),
            weekly_limit: limit_micros_opt(token.weekly_quota_limit),
            monthly_limit: limit_micros_opt(token.monthly_quota_limit),
            total_limit: limit_micros_opt(token.quota_limit),
            usage_limit: if token.usage_limit < 0 {
                None
            } else {
                Some(token.usage_limit as u64)
            },
        }
    }

    /// 跨周期懒刷新：同周期无锁快路径，仅在自然日/周/月切换时加槽位锁清零对应周期计数器（不影响总额度与使用次数）
    pub fn refresh_period(&self, keys: &PeriodKeys) {
        let dh = key_hash(&keys.day);
        let wh = key_hash(&keys.week);
        let mh = key_hash(&keys.month);
        if self.day_hash.load(Ordering::Acquire) == dh
            && self.week_hash.load(Ordering::Acquire) == wh
            && self.month_hash.load(Ordering::Acquire) == mh
        {
            return;
        }
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.day_hash.load(Ordering::Relaxed) != dh {
            self.daily_used.store(0, Ordering::Release);
            self.day_hash.store(dh, Ordering::Release);
        }
        if self.week_hash.load(Ordering::Relaxed) != wh {
            self.weekly_used.store(0, Ordering::Release);
            self.week_hash.store(wh, Ordering::Release);
        }
        if self.month_hash.load(Ordering::Relaxed) != mh {
            self.monthly_used.store(0, Ordering::Release);
            self.month_hash.store(mh, Ordering::Release);
        }
    }

    /// 纯整数限额检查（无浮点运算，无锁）
    #[cfg(test)]
    #[inline(always)]
    pub fn assert_under_limit(&self) -> Result<(), QuotaMemoryError> {
        self.assert_can_cover(0, true).map(|_| ())
    }

    /// 纯整数限额检查（含在途预占 `inflight_reserved` / `inflight_count`、本次所需 `add` 及按次上限），通过时返回当前 `inflight_reserved`
    #[inline(always)]
    pub fn assert_can_cover(&self, add: u64, check_count: bool) -> Result<u64, QuotaMemoryError> {
        let r = self.inflight_reserved.load(Ordering::Relaxed);
        let over = |u: &AtomicU64, lim: u64| {
            let occ = u.load(Ordering::Acquire).saturating_add(r);
            occ >= lim || occ.saturating_add(add) > lim
        };
        if self.total_limit.is_some_and(|l| over(&self.total_used, l)) {
            return Err(QuotaMemoryError::TotalExhausted);
        }
        if self.daily_limit.is_some_and(|l| over(&self.daily_used, l)) {
            return Err(QuotaMemoryError::DailyExhausted);
        }
        if self.weekly_limit.is_some_and(|l| over(&self.weekly_used, l)) {
            return Err(QuotaMemoryError::WeeklyExhausted);
        }
        if self.monthly_limit.is_some_and(|l| over(&self.monthly_used, l)) {
            return Err(QuotaMemoryError::MonthlyExhausted);
        }
        if check_count {
            if let Some(lim) = self.usage_limit {
                let occ = self
                    .usage_used
                    .load(Ordering::Acquire)
                    .saturating_add(self.inflight_count.load(Ordering::Relaxed));
                if occ >= lim {
                    return Err(QuotaMemoryError::UsageCountExhausted);
                }
            }
        }
        Ok(r)
    }

    /// 原子 CAS 预占在途额度与使用次数（以 `inflight_reserved` / `inflight_count` 为乐观锁锚点）
    pub fn try_reserve(&self, add: u64, reserve_count: bool) -> Result<u64, QuotaMemoryError> {
        loop {
            let r = self.assert_can_cover(add, reserve_count)?;
            if add == 0
                || self
                    .inflight_reserved
                    .compare_exchange_weak(
                        r,
                        r.saturating_add(add),
                        Ordering::SeqCst,
                        Ordering::Relaxed,
                    )
                    .is_ok()
            {
                break;
            }
        }
        let Some(lim) = self.usage_limit.filter(|_| reserve_count) else {
            return Ok(0);
        };
        loop {
            let rc = self.inflight_count.load(Ordering::Relaxed);
            if self.usage_used.load(Ordering::Acquire).saturating_add(rc) >= lim {
                if add > 0 {
                    MemoryQuotaGuard::saturating_sub(&self.inflight_reserved, add);
                }
                return Err(QuotaMemoryError::UsageCountExhausted);
            }
            if self
                .inflight_count
                .compare_exchange_weak(rc, rc.saturating_add(1), Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
            {
                return Ok(1);
            }
        }
    }

    /// 计算扣除 `used + inflight_reserved` 后的四维最小剩余微单位额度（无限额时返回 None）
    pub fn remaining_min_micros(&self) -> Option<u64> {
        let r = self.inflight_reserved.load(Ordering::Relaxed);
        [
            (self.total_limit, &self.total_used),
            (self.daily_limit, &self.daily_used),
            (self.weekly_limit, &self.weekly_used),
            (self.monthly_limit, &self.monthly_used),
        ]
        .into_iter()
        .filter_map(|(lim, used)| {
            lim.map(|l| l.saturating_sub(used.load(Ordering::Relaxed).saturating_add(r)))
        })
        .min()
    }

    /// 槽位级原子校验并累加（总额度 + 日/周/月周期额度 + 使用次数 五维一体原子事务，允许最后一笔整额累加）
    pub fn check_and_add(&self, add: u64, add_count: u64) -> Result<(), QuotaMemoryError> {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let d = self.daily_used.load(Ordering::Relaxed);
        let w = self.weekly_used.load(Ordering::Relaxed);
        let m = self.monthly_used.load(Ordering::Relaxed);
        let t = self.total_used.load(Ordering::Relaxed);
        let c = self.usage_used.load(Ordering::Relaxed);

        if self.total_limit.is_some_and(|l| t >= l) {
            return Err(QuotaMemoryError::TotalExhausted);
        }
        if self.daily_limit.is_some_and(|l| d >= l) {
            return Err(QuotaMemoryError::DailyExhausted);
        }
        if self.weekly_limit.is_some_and(|l| w >= l) {
            return Err(QuotaMemoryError::WeeklyExhausted);
        }
        if self.monthly_limit.is_some_and(|l| m >= l) {
            return Err(QuotaMemoryError::MonthlyExhausted);
        }
        if self.usage_limit.is_some_and(|l| c >= l) {
            return Err(QuotaMemoryError::UsageCountExhausted);
        }

        if add > 0 {
            self.daily_used.store(d.saturating_add(add), Ordering::Release);
            self.weekly_used.store(w.saturating_add(add), Ordering::Release);
            self.monthly_used.store(m.saturating_add(add), Ordering::Release);
            self.total_used.store(t.saturating_add(add), Ordering::Release);
        }
        if add_count > 0 {
            self.usage_used
                .store(c.saturating_add(add_count), Ordering::Release);
        }
        Ok(())
    }

    /// 强制累加（不校验限额，用于在途结算）
    #[inline(always)]
    pub fn force_add(&self, add: u64, add_count: u64) {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        if add > 0 {
            let d = self.daily_used.load(Ordering::Relaxed);
            let w = self.weekly_used.load(Ordering::Relaxed);
            let m = self.monthly_used.load(Ordering::Relaxed);
            let t = self.total_used.load(Ordering::Relaxed);
            self.daily_used.store(d.saturating_add(add), Ordering::Release);
            self.weekly_used.store(w.saturating_add(add), Ordering::Release);
            self.monthly_used.store(m.saturating_add(add), Ordering::Release);
            self.total_used.store(t.saturating_add(add), Ordering::Release);
        }
        if add_count > 0 {
            let c = self.usage_used.load(Ordering::Relaxed);
            self.usage_used
                .store(c.saturating_add(add_count), Ordering::Release);
        }
    }
}

/// `record_pending_log` 落库前的 RAII 预占句柄；若请求提前退出未绑定 `log_id`，Drop 自动释放预占额度与次数
#[derive(Debug)]
pub struct PreLogQuotaHold {
    slot: Arc<QuotaSlot>,
    amount: u64,
    count: u64,
}

impl Drop for PreLogQuotaHold {
    fn drop(&mut self) {
        if self.amount > 0 {
            MemoryQuotaGuard::saturating_sub(&self.slot.inflight_reserved, self.amount);
        }
        if self.count > 0 {
            MemoryQuotaGuard::saturating_sub(&self.slot.inflight_count, self.count);
        }
    }
}

#[derive(Debug, Clone)]
pub struct IncrResult {
    pub amount: f64,
    pub usage_count: i64,
    pub day: String,
    pub week: String,
    pub month: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum QuotaMemoryError {
    #[error("令牌今日额度已耗尽")]
    DailyExhausted,
    #[error("令牌本周额度已耗尽")]
    WeeklyExhausted,
    #[error("令牌本月额度已耗尽")]
    MonthlyExhausted,
    #[error("令牌总额度已耗尽")]
    TotalExhausted,
    #[error("令牌调用次数已耗尽")]
    UsageCountExhausted,
}

impl QuotaMemoryError {
    #[inline]
    pub const fn member_message(&self) -> &'static str {
        match self {
            Self::DailyExhausted => "成员今日额度已耗尽",
            Self::WeeklyExhausted => "成员本周额度已耗尽",
            Self::MonthlyExhausted => "成员本月额度已耗尽",
            _ => "成员额度已耗尽",
        }
    }
}

#[derive(Clone, Default)]
pub struct MemoryQuotaGuard {
    slots: Arc<DashMap<i64, Arc<QuotaSlot>>>,
    inflight_logs: Arc<DashMap<i64, (Arc<QuotaSlot>, u64, u64)>>,
}

impl MemoryQuotaGuard {
    pub fn new() -> Self {
        Self {
            slots: Arc::new(DashMap::new()),
            inflight_logs: Arc::new(DashMap::new()),
        }
    }

    pub fn clear_all(&self) {
        self.slots.clear();
        self.inflight_logs.clear();
    }

    #[inline]
    fn get_or_init_slot(&self, token: &ApiToken, keys: &PeriodKeys) -> Arc<QuotaSlot> {
        let slot = self
            .slots
            .entry(token.id)
            .or_insert_with(|| Arc::new(QuotaSlot::from_token(token, keys)))
            .value()
            .clone();
        slot.refresh_period(keys);
        slot
    }

    /// 只读校验（鉴权中间件）：直接基于已查出的 ApiToken，零额外 DB 查询
    pub fn check_quota(&self, token: &ApiToken, timedisplay: &str) -> Result<(), QuotaMemoryError> {
        self.check_quota_with_amount(token, 0.0, timedisplay)
    }

    /// 只读校验当前已用 + 在途预占 + 本次预扣是否超限
    pub fn check_quota_with_amount(
        &self,
        token: &ApiToken,
        amount: f64,
        timedisplay: &str,
    ) -> Result<(), QuotaMemoryError> {
        if token.id <= 0 || !token.has_any_quota_limit() {
            return Ok(());
        }
        let keys = local_period_keys(timedisplay);
        let slot = self.get_or_init_slot(token, &keys);
        slot.assert_can_cover(to_micros(amount), true).map(|_| ())
    }

    /// 返回该令牌在总/日/周/月四维中扣除已用与在途预占后的最小剩余可用额度（无限额时返回 None）
    #[cfg(test)]
    pub fn remaining_min_quota(&self, token: &ApiToken, timedisplay: &str) -> Option<f64> {
        if token.id <= 0 || !token.has_any_quota_limit() {
            return None;
        }
        let keys = local_period_keys(timedisplay);
        let slot = self.get_or_init_slot(token, &keys);
        slot.remaining_min_micros()
            .map(|m| crate::money::round_money(m as f64 / crate::money::MONEY_SCALE))
    }

    /// 准入阶段（`record_pending_log` 之前）源头单次寻址原子预占，同槽一次返回 `(RAII 预占句柄, 剩余最小可用额度)`
    pub fn reserve_pre_log(
        &self,
        token: &ApiToken,
        amount: f64,
        timedisplay: &str,
    ) -> Result<(Option<PreLogQuotaHold>, Option<f64>), QuotaMemoryError> {
        if token.id <= 0 || !token.has_any_quota_limit() {
            return Ok((None, None));
        }
        let keys = local_period_keys(timedisplay);
        let slot = self.get_or_init_slot(token, &keys);
        let add = slot.hold_micros(to_micros(amount));
        let cnt = slot.try_reserve(add, true)?;
        let rem = slot
            .remaining_min_micros()
            .map(|m| crate::money::round_money(m as f64 / crate::money::MONEY_SCALE));
        let hold = (add > 0 || cnt > 0).then_some(PreLogQuotaHold {
            slot,
            amount: add,
            count: cnt,
        });
        Ok((hold, rem))
    }

    /// `record_pending_log` 落库成功后，将 RAII 预占句柄交棒绑定到 `log_id`
    pub fn bind_pre_log_to_log(&self, log_id: i64, mut hold: PreLogQuotaHold) {
        let amount = std::mem::replace(&mut hold.amount, 0);
        let count = std::mem::replace(&mut hold.count, 0);
        if (amount > 0 || count > 0) && log_id > 0 {
            self.inflight_logs
                .insert(log_id, (Arc::clone(&hold.slot), amount, count));
        }
    }

    /// 预扣阶段按 `pending_log_id` 原子预占（或补齐视频按秒放大后的差额；HA 重试已预占则 O(1) 幂等跳过）
    pub fn reserve_for_log(
        &self,
        token: &ApiToken,
        amount: f64,
        timedisplay: &str,
        pending_log_id: Option<i64>,
    ) -> Result<(), QuotaMemoryError> {
        if token.id <= 0 || !token.has_any_quota_limit() {
            return Ok(());
        }
        let target = to_micros(amount);
        if let Some(log_id) = pending_log_id.filter(|&id| id > 0) {
            if let Some(mut entry) = self.inflight_logs.get_mut(&log_id) {
                let (ref slot, held, _) = *entry;
                if target > held {
                    slot.try_reserve(target - held, false)?;
                    entry.1 = target;
                }
                return Ok(());
            }
        }
        let keys = local_period_keys(timedisplay);
        let slot = self.get_or_init_slot(token, &keys);
        let eff_target = slot.hold_micros(target);
        let Some(log_id) = pending_log_id.filter(|&id| id > 0) else {
            return slot.assert_can_cover(eff_target, true).map(|_| ());
        };
        let cnt = slot.try_reserve(eff_target, true)?;
        if eff_target > 0 || cnt > 0 {
            self.inflight_logs.insert(log_id, (slot, eff_target, cnt));
        }
        Ok(())
    }

    /// 释放 `pending_log_id` 绑定的在途预占额度与次数（结算完成、预扣失败或关单退款时调用，天然幂等）
    pub fn release_for_log(&self, pending_log_id: Option<i64>) {
        if let Some(log_id) = pending_log_id.filter(|&id| id > 0) {
            if let Some((_, (slot, held, held_cnt))) = self.inflight_logs.remove(&log_id) {
                if held > 0 {
                    Self::saturating_sub(&slot.inflight_reserved, held);
                }
                if held_cnt > 0 {
                    Self::saturating_sub(&slot.inflight_count, held_cnt);
                }
            }
        }
    }

    /// 结算换手：先释放 `pending_log_id` 的在途预占，再累加已用（超限强制记入，中间件已放行的在途请求）。
    /// 顺序刻意为「先释放后累加」：并发准入读到的 `已用 + 在途` 瞬时偏松而非偏紧，避免同一请求被双计而误报耗尽。
    pub fn settle_for_log(
        &self,
        token: &ApiToken,
        amount: f64,
        usage_count: i64,
        timedisplay: &str,
        pending_log_id: Option<i64>,
    ) -> IncrResult {
        self.release_for_log(pending_log_id);
        self.check_and_incr_quota(token, amount, usage_count, timedisplay)
            .unwrap_or_else(|e| {
                crate::relay_debug!(
                    "[TokenQuota] 限额已满仍强制落账 令牌ID={} 金额={:.6} 次数={}: {}",
                    token.id,
                    amount,
                    usage_count,
                    e
                );
                self.force_incr(token, amount, usage_count, timedisplay)
            })
    }

    /// 读取令牌实时总已用额度与已用次数（优先取内存槽位实时值，消除鉴权缓存 60s 窗口滞后）
    pub fn snapshot_total_and_count(&self, token: &ApiToken) -> (f64, i64) {
        if let Some(slot) = self.slots.get(&token.id) {
            let total = slot.total_used.load(Ordering::Acquire) as f64 / crate::money::MONEY_SCALE;
            let count = slot.usage_used.load(Ordering::Acquire) as i64;
            (total, count)
        } else {
            (token.quota_used.max(0.0), token.usage_used.max(0))
        }
    }

    /// 无锁快照当前令牌的总已用、日/周/月当期已用与累计次数（0 查库，跨自然周期未刷新时按 0 读取）
    pub fn snapshot_all(&self, token: &ApiToken, timedisplay: &str) -> TokenQuotaSnapshot {
        let keys = local_period_keys(timedisplay);
        if let Some(slot) = self.slots.get(&token.id) {
            let scale = crate::money::MONEY_SCALE;
            let daily_used = if slot.day_hash.load(Ordering::Acquire) == key_hash(&keys.day) {
                slot.daily_used.load(Ordering::Acquire) as f64 / scale
            } else {
                0.0
            };
            let weekly_used = if slot.week_hash.load(Ordering::Acquire) == key_hash(&keys.week) {
                slot.weekly_used.load(Ordering::Acquire) as f64 / scale
            } else {
                0.0
            };
            let monthly_used = if slot.month_hash.load(Ordering::Acquire) == key_hash(&keys.month) {
                slot.monthly_used.load(Ordering::Acquire) as f64 / scale
            } else {
                0.0
            };
            TokenQuotaSnapshot {
                total_used: slot.total_used.load(Ordering::Acquire) as f64 / scale,
                daily_used,
                weekly_used,
                monthly_used,
                usage_used: slot.usage_used.load(Ordering::Acquire) as i64,
            }
        } else {
            TokenQuotaSnapshot {
                total_used: token.quota_used.max(0.0),
                daily_used: if token.last_reset_day.as_deref() == Some(keys.day.as_str()) {
                    token.daily_quota_used.max(0.0)
                } else {
                    0.0
                },
                weekly_used: if token.last_reset_week.as_deref() == Some(keys.week.as_str()) {
                    token.weekly_quota_used.max(0.0)
                } else {
                    0.0
                },
                monthly_used: if token.last_reset_month.as_deref() == Some(keys.month.as_str()) {
                    token.monthly_quota_used.max(0.0)
                } else {
                    0.0
                },
                usage_used: token.usage_used.max(0),
            }
        }
    }

    /// 热路径：校验并累加（日/周/月/总 + 使用次数）
    pub fn check_and_incr_quota(
        &self,
        token: &ApiToken,
        amount: f64,
        usage_count: i64,
        timedisplay: &str,
    ) -> Result<IncrResult, QuotaMemoryError> {
        let amt = amount.max(0.0);
        let cnt = usage_count.max(0);
        if (amt <= 0.0 && cnt <= 0) || token.id <= 0 {
            return Ok(IncrResult {
                amount: 0.0,
                usage_count: 0,
                day: String::new(),
                week: String::new(),
                month: String::new(),
            });
        }

        let keys = local_period_keys(timedisplay);
        let slot = self.get_or_init_slot(token, &keys);
        let add = to_micros(amt);
        slot.check_and_add(add, cnt as u64)?;

        Ok(IncrResult {
            amount: amt,
            usage_count: cnt,
            day: keys.day,
            week: keys.week,
            month: keys.month,
        })
    }

    /// 结算强制记入：跳过限额校验（中间件已放行的在途请求）
    pub fn force_incr(
        &self,
        token: &ApiToken,
        amount: f64,
        usage_count: i64,
        timedisplay: &str,
    ) -> IncrResult {
        let amt = amount.max(0.0);
        let cnt = usage_count.max(0);
        if (amt <= 0.0 && cnt <= 0) || token.id <= 0 {
            return IncrResult {
                amount: 0.0,
                usage_count: 0,
                day: String::new(),
                week: String::new(),
                month: String::new(),
            };
        }

        let keys = local_period_keys(timedisplay);
        let slot = self.get_or_init_slot(token, &keys);
        slot.force_add(to_micros(amt), cnt as u64);

        IncrResult {
            amount: amt,
            usage_count: cnt,
            day: keys.day,
            week: keys.week,
            month: keys.month,
        }
    }

    /// 旁路累加（同步落库成功后调用，slot Miss 则静默跳过）
    pub fn apply_incr(&self, token_id: i64, amount: f64) {
        if amount <= 0.0 || token_id <= 0 {
            return;
        }
        if let Some(slot) = self.slots.get(&token_id) {
            slot.force_add(to_micros(amount), 0);
        }
    }

    /// 扣减退款（slot Miss 则静默跳过，下次请求从 DB hydrate 时自然对齐）
    pub fn apply_refund(&self, token_id: i64, amount: f64) {
        self.apply_refund_with_count(token_id, amount, 0);
    }

    /// 扣减退款及调用次数（用于异步任务失败/取消时同时退回预扣金额与 1 次调用计数）
    pub fn apply_refund_with_count(&self, token_id: i64, amount: f64, refund_count: i64) {
        if (amount <= 0.0 && refund_count <= 0) || token_id <= 0 {
            return;
        }
        if let Some(slot) = self.slots.get(&token_id) {
            slot.force_sub(amount, refund_count);
        }
    }

    /// 令牌配置/额度修改、清零、删除时精确 O(1) 移除内存槽位
    pub fn invalidate_token(&self, token_id: i64) {
        if token_id > 0 {
            self.slots.remove(&token_id);
        }
    }

    fn saturating_sub(atom: &AtomicU64, sub: u64) {
        loop {
            let cur = atom.load(Ordering::Relaxed);
            let next = cur.saturating_sub(sub);
            if atom
                .compare_exchange_weak(cur, next, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
            {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_system::DbTs;

    fn sample_token(id: i64, quota_limit: f64, usage_limit: i64) -> ApiToken {
        ApiToken {
            id,
            user_id: "u1".into(),
            token_key: "sk-test".into(),
            token_key_enc: String::new(),
            token_key_masked: String::new(),
            kid: None,
            name: "test".into(),
            quota_limit,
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
            usage_limit,
            usage_used: 0,
            last_reset_day: None,
            last_reset_week: None,
            last_reset_month: None,
            quota_billing_mode: 0,
            current_daily_quota_used: None,
            current_weekly_quota_used: None,
            current_monthly_quota_used: None,
            unavailable_reason: None,
            team_id: 0,
            hosting_route_mode: 0,
            hosting_route_id: None,
        }
    }

    #[test]
    fn memory_guard_enforces_usage_count_and_refund() {
        let guard = MemoryQuotaGuard::new();
        let token = sample_token(10, -1.0, 2);

        // 第 1 次：0 元调用（如按次卡券抵扣）也消耗 1 次
        assert!(guard.check_quota(&token, "Asia/Shanghai").is_ok());
        let r1 = guard
            .check_and_incr_quota(&token, 0.0, 1, "Asia/Shanghai")
            .unwrap();
        assert_eq!(r1.usage_count, 1);

        // 第 2 次：常规付费调用消耗 1 次
        assert!(guard.check_quota(&token, "Asia/Shanghai").is_ok());
        let r2 = guard
            .check_and_incr_quota(&token, 0.5, 1, "Asia/Shanghai")
            .unwrap();
        assert_eq!(r2.usage_count, 1);

        // 达到上限 2 次后：入口 check_quota 与 check_and_incr_quota 均拦截
        assert!(matches!(
            guard.check_quota(&token, "Asia/Shanghai"),
            Err(QuotaMemoryError::UsageCountExhausted)
        ));
        assert!(matches!(
            guard.check_and_incr_quota(&token, 0.1, 1, "Asia/Shanghai"),
            Err(QuotaMemoryError::UsageCountExhausted)
        ));

        // 异步任务失败/取消退回 1 次后：恢复可调用
        guard.apply_refund_with_count(token.id, 0.5, 1);
        assert!(guard.check_quota(&token, "Asia/Shanghai").is_ok());

        // 在途预占最后 1 次可用额度（即使 pre_deduction = 0.0）：并发第 2 路请求立即被拦截
        let (hold, _) = guard.reserve_pre_log(&token, 0.0, "Asia/Shanghai").unwrap();
        assert!(hold.is_some());
        assert!(matches!(
            guard.reserve_pre_log(&token, 0.0, "Asia/Shanghai"),
            Err(QuotaMemoryError::UsageCountExhausted)
        ));
        guard.bind_pre_log_to_log(8801, hold.unwrap());
        // 同一请求在 reserve_for_log 补占金额差额时不被自身已占次数误拦
        assert!(guard
            .reserve_for_log(&token, 0.2, "Asia/Shanghai", Some(8801))
            .is_ok());
        guard.release_for_log(Some(8801));
        assert!(guard.check_quota(&token, "Asia/Shanghai").is_ok());
    }

    #[test]
    fn memory_guard_combined_total_periodic_and_usage_count_matrix() {
        let keys_d1 = PeriodKeys {
            day: "2026-11-03".into(),
            week: "2026-W45".into(),
            month: "2026-11".into(),
        };
        let keys_d2 = PeriodKeys {
            day: "2026-11-04".into(),
            week: "2026-W45".into(),
            month: "2026-11".into(),
        };

        // 全开启：总额度 $10、日额度 $3、周额度 $5、月额度 $8、按次限制 3 次
        let mut token = sample_token(20, 10.0, 3);
        token.daily_quota_limit = 3.0;
        token.weekly_quota_limit = 5.0;
        token.monthly_quota_limit = 8.0;

        let slot = QuotaSlot::from_token(&token, &keys_d1);

        // Day 1 第 1 次：消费 $2.0（累计：总 $2, 日 $2, 周 $2, 月 $2, 次 1/3）
        assert!(slot.check_and_add(to_micros(2.0), 1).is_ok());
        assert!(slot.assert_under_limit().is_ok());

        // Day 1 第 2 次：消费 $1.5（允许最后一笔整额累加 → 日 $3.5 >= 日限 $3.0，次 2/3）
        assert!(slot.check_and_add(to_micros(1.5), 1).is_ok());
        // 此时日额度已触顶，虽然总/周/月/次数均未满，但短板拦截报 DailyExhausted
        let err = slot.assert_under_limit().unwrap_err();
        assert_eq!(err, QuotaMemoryError::DailyExhausted);
        assert_eq!(err.to_string(), "令牌今日额度已耗尽");
        assert!(matches!(
            slot.check_and_add(to_micros(0.1), 1),
            Err(QuotaMemoryError::DailyExhausted)
        ));
        // 被拒调用绝不误增 usage_used（仍为 2 次）
        assert_eq!(slot.usage_used.load(Ordering::Acquire), 2);

        // 跨天切换到 Day 2：日额度自动清零，但总/周/月已用 ($3.5) 与已用次数 (2/3) 保持不变
        slot.refresh_period(&keys_d2);
        assert!(slot.assert_under_limit().is_ok());

        // Day 2 第 3 次：0 元按次卡券调用（金额 $0，次数 +1 → 3/3 触顶）
        assert!(slot.check_and_add(0, 1).is_ok());
        // 此时金额各维度均未满，但按次限制 3/3 触顶，报 UsageCountExhausted
        assert!(matches!(
            slot.assert_under_limit(),
            Err(QuotaMemoryError::UsageCountExhausted)
        ));

        // 即使再跨天到 Day 3，按次限制（生命周期级）不随自然日重置，依然保持拦截
        let keys_d3 = PeriodKeys {
            day: "2026-11-05".into(),
            week: "2026-W45".into(),
            month: "2026-11".into(),
        };
        slot.refresh_period(&keys_d3);
        assert!(matches!(
            slot.assert_under_limit(),
            Err(QuotaMemoryError::UsageCountExhausted)
        ));
    }
    #[test]
    fn settle_swaps_inflight_to_used_and_rollback_restores() {
        let guard = MemoryQuotaGuard::new();
        let token = sample_token(31, -1.0, 10);
        let tz = "Asia/Shanghai";

        let (hold, _) = guard.reserve_pre_log(&token, 0.0, tz).unwrap();
        guard.bind_pre_log_to_log(9001, hold.unwrap());
        let incr = guard.settle_for_log(&token, 0.0, 1, tz, Some(9001));
        assert_eq!(incr.usage_count, 1);
        assert_eq!(guard.snapshot_total_and_count(&token).1, 1);

        // 换手后「已用 1 + 在途」不再双计：恰好还能预占 9 次，第 10 路才被拦截
        for i in 0..9 {
            let (hold, _) = guard.reserve_pre_log(&token, 0.0, tz).unwrap();
            guard.bind_pre_log_to_log(9100 + i, hold.unwrap());
        }
        assert!(matches!(
            guard.reserve_pre_log(&token, 0.0, tz),
            Err(QuotaMemoryError::UsageCountExhausted)
        ));
        (0..9).for_each(|i| guard.release_for_log(Some(9100 + i)));

        // 提交失败回退内存：用量归零，且无在途泄漏
        guard.apply_refund_with_count(token.id, incr.amount, incr.usage_count);
        assert_eq!(guard.snapshot_total_and_count(&token).1, 0);
        assert!(guard.check_quota(&token, tz).is_ok());
    }

    /// 高并发「准入 → 上游耗时 → 结算换手」全链路：次数恰好等于上限时不得出现任何误报耗尽；超卖时放行数只允许比上限多出并发线程数。
    #[test]
    fn token_usage_count_high_concurrency_no_false_exhausted() {
        use std::sync::atomic::{AtomicUsize, Ordering as O};
        use std::sync::Arc;
        let tz = "Asia/Shanghai";
        const THREADS: usize = 32;

        let run = |token_id: i64, limit: i64, per_thread: usize| {
            let guard = Arc::new(MemoryQuotaGuard::new());
            let token = Arc::new(sample_token(token_id, -1.0, limit));
            let passed = Arc::new(AtomicUsize::new(0));
            let rejected = Arc::new(AtomicUsize::new(0));
            let mut hs = Vec::new();
            for t in 0..THREADS {
                let (guard, token, passed, rejected) = (
                    Arc::clone(&guard),
                    Arc::clone(&token),
                    Arc::clone(&passed),
                    Arc::clone(&rejected),
                );
                hs.push(std::thread::spawn(move || {
                    for i in 0..per_thread {
                        let log_id = (token_id * 1_000_000) + (t * per_thread + i + 1) as i64;
                        match guard.reserve_pre_log(&token, 0.0, tz) {
                            Ok((hold, _)) => {
                                guard.bind_pre_log_to_log(log_id, hold.unwrap());
                                std::thread::yield_now();
                                guard.settle_for_log(&token, 0.0, 1, tz, Some(log_id));
                                passed.fetch_add(1, O::Relaxed);
                            }
                            Err(_) => {
                                rejected.fetch_add(1, O::Relaxed);
                            }
                        }
                    }
                }));
            }
            for h in hs {
                h.join().unwrap();
            }
            let used = guard.snapshot_total_and_count(&token).1 as usize;
            (passed.load(O::Relaxed), rejected.load(O::Relaxed), used)
        };

        // 1. 恰好占满：4000 路 = 上限 4000，必须全部放行（在途泄漏或双计都会让末尾请求被误拦）
        for round in 0..5 {
            let (passed, rejected, used) = run(70 + round, 4000, 125);
            assert_eq!(rejected, 0, "第 {round} 轮出现误报次数耗尽");
            assert_eq!(passed, 4000);
            assert_eq!(used, 4000);
        }

        // 2. 超卖：3200 路争 1000 次，放行数 ∈ [1000, 1000 + 线程数]，已用与放行数一致
        let (passed, rejected, used) = run(80, 1000, 100);
        assert!(
            (1000..=1000 + THREADS).contains(&passed),
            "放行数应在上限与上限+并发数之间，实际 {passed}"
        );
        assert_eq!(passed + rejected, 3200);
        assert_eq!(used, passed);
    }
}
