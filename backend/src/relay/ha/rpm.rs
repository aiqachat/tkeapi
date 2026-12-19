/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! HA 子渠道 60 秒 RPM 滑动窗口与 FIFO 原子排队预约（定长整数键 `(group_id, config_id)`，零堆分配）。

use crate::error::AppError;
use crate::models::ChannelConfig;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// HA 子渠道 RPM 滑动窗口复合键：`(group_id, config_id)`，栈上 `Copy` 零堆分配
pub type SubRpmKey = (i64, i64);

/// 子渠道 RPM 滑动窗口时长（60 秒）
const SUB_RPM_WINDOW: Duration = Duration::from_secs(60);
/// 备渠切换最少剩余预算；过短则收口首败
pub(super) const MIN_RETRY_BUDGET: Duration = Duration::from_secs(5);

/// 计算本次选路的最大可排队等待时间 `W = min(queue_wait, 剩余预算 - min_hop)`
#[inline]
pub fn effective_queue_wait_secs(queue_wait: u64, rem_budget_secs: u64, min_hop: u64) -> u64 {
    if queue_wait == 0 {
        return 0;
    }
    let min_reserve = min_hop.max(MIN_RETRY_BUDGET.as_secs());
    rem_budget_secs.saturating_sub(min_reserve).min(queue_wait)
}

#[inline]
pub(super) fn evict_expired_rpm(q: &mut VecDeque<Instant>, now: Instant) {
    while let Some(&front) = q.front() {
        if now
            .checked_duration_since(front)
            .is_some_and(|d| d >= SUB_RPM_WINDOW)
        {
            q.pop_front();
        } else {
            break;
        }
    }
}

#[inline]
fn calc_ready_at(q: &VecDeque<Instant>, limit: usize, now: Instant) -> Instant {
    if q.len() < limit {
        now
    } else {
        (q[q.len() - limit] + SUB_RPM_WINDOW).max(now)
    }
}

/// 计算子渠道在 60 秒滑动窗口内的剩余 RPM 配额槽位（纯只读锁，0 写锁争用、0 堆分配）：
/// - `rpm_limit <= 0` 返回 `None`（代表不限制 RPM）；
/// - `rpm_limit > 0` 统计队列尾部 `< 60s` 的有效时间戳数，返回 `Some((rpm_limit - used).max(0))`。
#[inline]
pub fn sub_rpm_remaining_in(
    windows: &dashmap::DashMap<SubRpmKey, VecDeque<Instant>>,
    key: SubRpmKey,
    rpm_limit: i64,
    now: Instant,
) -> Option<i64> {
    if rpm_limit <= 0 {
        return None;
    }
    let Some(entry) = windows.get(&key) else {
        return Some(rpm_limit);
    };
    let used = entry
        .value()
        .iter()
        .rev()
        .take_while(|&&t| {
            now.checked_duration_since(t)
                .is_none_or(|d| d < SUB_RPM_WINDOW)
        })
        .count() as i64;
    Some((rpm_limit - used).max(0))
}

/// 在选中子渠道发起请求时记录当前时间戳到 60 秒 RPM 滑动窗口（`rpm_limit <= 0` 不记录）
#[inline]
pub fn sub_rpm_record_in(
    windows: &dashmap::DashMap<SubRpmKey, VecDeque<Instant>>,
    key: SubRpmKey,
    rpm_limit: i64,
    now: Instant,
) {
    if rpm_limit <= 0 {
        return;
    }
    let mut entry = windows.entry(key).or_default();
    let q = entry.value_mut();
    evict_expired_rpm(q, now);
    q.push_back(now);
}

/// RPM 排队预约取消守卫：若客户端在排队等待期间提前断连（Future Drop），自动退还已预约的时间戳槽位
pub struct RpmReservationGuard<'a> {
    windows: &'a dashmap::DashMap<SubRpmKey, VecDeque<Instant>>,
    key: SubRpmKey,
    reserved_at: Instant,
    committed: bool,
}

impl<'a> RpmReservationGuard<'a> {
    #[inline]
    pub fn new(
        windows: &'a dashmap::DashMap<SubRpmKey, VecDeque<Instant>>,
        key: SubRpmKey,
        reserved_at: Instant,
    ) -> Self {
        Self {
            windows,
            key,
            reserved_at,
            committed: false,
        }
    }

    #[inline]
    pub fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for RpmReservationGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            if let Some(mut entry) = self.windows.get_mut(&self.key) {
                let q = entry.value_mut();
                if let Some(pos) = q.iter().rposition(|&t| t == self.reserved_at) {
                    q.remove(pos);
                }
            }
        }
    }
}

/// 当候选子渠道均因 60s RPM 窗口满载被限流时，按 FIFO 顺序计算最早空出槽位的子渠道与预计等待时长 `E`：
/// - 若 `queue_wait_secs > 0` 且写锁内重算的真实 `E <= W`：向队列原子推入预约时刻 `ready_at` 占座，返回 `Ok((选中子渠道, 等待时长 E, 预约时刻 ready_at))`；
/// - 若 `E > W`（或 `queue_wait_secs == 0`）：不占座，返回 `Err(retry_after_secs)`（向上取整秒数 `ceil(E)`）。
pub fn try_reserve_earliest_rpm_slot_in(
    windows: &dashmap::DashMap<SubRpmKey, VecDeque<Instant>>,
    group_id: i64,
    candidates: &[ChannelConfig],
    queue_wait_secs: u64,
    now: Instant,
) -> Result<(ChannelConfig, Duration, Instant), u64> {
    let mut best: Option<(&ChannelConfig, Duration)> = None;
    for sub in candidates {
        if sub.rpm_limit <= 0 {
            continue;
        }
        let ready_at = match windows.get(&(group_id, sub.id)) {
            Some(entry) => calc_ready_at(entry.value(), sub.rpm_limit as usize, now),
            None => now,
        };
        let wait = ready_at.saturating_duration_since(now);
        if best.as_ref().is_none_or(|(_, min_w)| wait < *min_w) {
            best = Some((sub, wait));
        }
    }

    let Some((chosen, est_wait)) = best else {
        return Err(1);
    };
    let max_wait = Duration::from_secs(queue_wait_secs);
    if queue_wait_secs == 0 || est_wait > max_wait {
        let retry_after = (est_wait.as_millis().div_ceil(1000) as u64).max(1);
        return Err(retry_after);
    }

    // 写锁内清理过期项并基于实时队列重算 ready_at，消除高并发读-写 TOCTOU 双重占座窗口
    let mut entry = windows.entry((group_id, chosen.id)).or_default();
    let q = entry.value_mut();
    evict_expired_rpm(q, now);
    let actual_ready = calc_ready_at(q, chosen.rpm_limit as usize, now);
    let actual_wait = actual_ready.saturating_duration_since(now);
    if actual_wait <= max_wait {
        q.push_back(actual_ready);
        Ok((chosen.clone(), actual_wait, actual_ready))
    } else {
        let retry_after = (actual_wait.as_millis().div_ceil(1000) as u64).max(1);
        Err(retry_after)
    }
}

/// 构造全子渠道 RPM 配额满载且超出排队等待阈值时的标准 429 响应（附带 `Retry-After: ceil(E)` 响应头）
pub fn engine_overloaded_429(retry_after_secs: u64) -> AppError {
    let secs = retry_after_secs.max(1);
    let mut headers = axum::http::HeaderMap::new();
    if let Ok(val) = axum::http::HeaderValue::from_str(&secs.to_string()) {
        headers.insert(axum::http::header::RETRY_AFTER, val);
    }
    let body = serde_json::json!({
        "error": {
            "message": format!("Engine is overloaded, please retry after {}s", secs),
            "type": "rate_limit_error",
            "code": "rate_limit_exceeded"
        }
    })
    .to_string();
    AppError::UpstreamHttpError(429, body, Some(headers))
}
