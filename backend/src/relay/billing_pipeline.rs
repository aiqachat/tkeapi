/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Token 消耗事件 MPSC 管道：合并批量刷库 + 优雅停机 drain
//!
//! 事件携带**消费发生时刻**的 day/week/month key，刷库禁止用 Utc::now() 重算。
//! 合并键为 `token_id:day`，跨午夜批次不会串账。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::db::Database;

const CHANNEL_CAPACITY: usize = 8192;
const BATCH_MAX: usize = 256;
const FLUSH_INTERVAL: Duration = Duration::from_millis(200);
const DRAIN_IDLE_ROUNDS: u32 = 5;

#[derive(Debug, Clone)]
pub struct ConsumeEvent {
    pub token_id: i64,
    pub amount: f64,
    pub usage_count: i64,
    /// 消费发生时刻已锁定的周期键（禁止刷库时重算）
    pub day: String,
    pub week: String,
    pub month: String,
}

struct Aggregated {
    amount: f64,
    usage_count: i64,
    day: String,
    week: String,
    month: String,
}

/// 可 clone 的投递入口（放入 AppState）
#[derive(Clone)]
pub struct BillingIngress {
    tx: mpsc::Sender<ConsumeEvent>,
    closed: Arc<AtomicBool>,
}

impl BillingIngress {
    #[cfg(test)]
    pub(crate) fn test_disabled() -> Self {
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        Self { tx, closed: Arc::new(AtomicBool::new(true)) }
    }

    pub fn try_enqueue(&self, event: ConsumeEvent) -> bool {
        if self.closed.load(Ordering::Acquire) {
            return false;
        }
        self.tx.try_send(event).is_ok()
    }
}

pub struct BillingPipelineHandle {
    ingress: BillingIngress,
    worker: JoinHandle<()>,
}

impl BillingPipelineHandle {
    pub fn start(db: Database, shutdown_rx: tokio::sync::watch::Receiver<bool>) -> Self {
        let (tx, rx) = mpsc::channel::<ConsumeEvent>(CHANNEL_CAPACITY);
        let closed = Arc::new(AtomicBool::new(false));
        let ingress = BillingIngress {
            tx,
            closed: closed.clone(),
        };
        let worker = tokio::spawn(run_worker(db, rx, shutdown_rx, closed));
        Self { ingress, worker }
    }

    pub fn ingress(&self) -> BillingIngress {
        self.ingress.clone()
    }

    /// 等待 Worker 完成 drain（应在 `shutdown_tx.send(true)` 之后调用）
    pub async fn join(self) {
        match tokio::time::timeout(Duration::from_secs(25), self.worker).await {
            Ok(Ok(())) => crate::relay_debug!("[BillingPipeline] 工作协程排空并退出"),
            Ok(Err(e)) => tracing::warn!("[BillingPipeline] 工作协程等待异常: {}", e),
            Err(_) => tracing::warn!("[BillingPipeline] 排空超时"),
        }
    }
}

async fn run_worker(
    db: Database,
    mut rx: mpsc::Receiver<ConsumeEvent>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
    closed: Arc<AtomicBool>,
) {
    // key = "token_id:day"
    let mut buf: HashMap<String, Aggregated> = HashMap::new();
    let mut flush_tick = tokio::time::interval(FLUSH_INTERVAL);
    flush_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            biased;
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    closed.store(true, Ordering::Release);
                    drain_remaining(&db, &mut rx, &mut buf).await;
                    crate::relay_debug!("[BillingPipeline] 停机排空完成");
                    return;
                }
            }
            maybe = rx.recv() => {
                match maybe {
                    Some(ev) => {
                        merge(&mut buf, ev);
                        if buf.len() >= BATCH_MAX {
                            flush_batch(&db, &mut buf).await;
                        }
                    }
                    None => {
                        if !buf.is_empty() {
                            flush_batch(&db, &mut buf).await;
                        }
                        crate::relay_debug!("[BillingPipeline] 通道已关闭，工作协程退出");
                        return;
                    }
                }
            }
            _ = flush_tick.tick() => {
                if !buf.is_empty() {
                    flush_batch(&db, &mut buf).await;
                }
            }
        }
    }
}

async fn drain_remaining(
    db: &Database,
    rx: &mut mpsc::Receiver<ConsumeEvent>,
    buf: &mut HashMap<String, Aggregated>,
) {
    let mut idle = 0u32;
    while idle < DRAIN_IDLE_ROUNDS {
        match rx.try_recv() {
            Ok(ev) => {
                merge(buf, ev);
                idle = 0;
                if buf.len() >= BATCH_MAX {
                    flush_batch(db, buf).await;
                }
            }
            Err(mpsc::error::TryRecvError::Empty) => {
                idle += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(mpsc::error::TryRecvError::Disconnected) => break,
        }
    }
    if !buf.is_empty() {
        flush_batch(db, buf).await;
    }
}

fn merge_key(token_id: i64, day: &str) -> String {
    format!("{}:{}", token_id, day)
}

fn merge(buf: &mut HashMap<String, Aggregated>, ev: ConsumeEvent) {
    if ev.amount < 0.0 || ev.usage_count < 0 || ev.token_id <= 0 || ev.day.is_empty() {
        return;
    }
    let k = merge_key(ev.token_id, &ev.day);
    buf.entry(k)
        .and_modify(|a| {
            a.amount += ev.amount;
            a.usage_count += ev.usage_count;
        })
        .or_insert(Aggregated {
            amount: ev.amount,
            usage_count: ev.usage_count,
            day: ev.day,
            week: ev.week,
            month: ev.month,
        });
}

async fn flush_batch(db: &Database, buf: &mut HashMap<String, Aggregated>) {
    let batch: Vec<(String, Aggregated)> = buf.drain().collect();
    for (agg_key, agg) in batch {
        let token_id: i64 = agg_key
            .split_once(':')
            .and_then(|(id, _)| id.parse().ok())
            .unwrap_or(0);
        if token_id <= 0 {
            continue;
        }
        // 短暂重试后仍失败则放回缓冲，避免内存已占用但 DB 永久丢账
        if let Err(e) = flush_one_with_retry(db, token_id, &agg, 3).await {
            tracing::warn!(
                "[BillingPipeline] 刷盘失败 令牌ID={} 日期={} 金额={:.6} 次数={}: {} (已重新排队)",
                token_id,
                agg.day,
                agg.amount,
                agg.usage_count,
                e
            );
            buf.entry(agg_key)
                .and_modify(|a| {
                    a.amount = crate::money::round_money(a.amount + agg.amount);
                    a.usage_count += agg.usage_count;
                })
                .or_insert(agg);
        }
    }
}

async fn flush_one_with_retry(
    db: &Database,
    token_id: i64,
    agg: &Aggregated,
    attempts: u32,
) -> Result<(), sqlx::Error> {
    let mut last_err = None;
    for i in 0..attempts {
        match flush_one(db, token_id, agg).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if i + 1 < attempts {
                    tokio::time::sleep(Duration::from_millis(50 * (i as u64 + 1))).await;
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| sqlx::Error::Protocol("flush retry exhausted".into())))
}

async fn flush_one(db: &Database, token_id: i64, agg: &Aggregated) -> Result<(), sqlx::Error> {
    if agg.amount <= 0.0 && agg.usage_count <= 0 {
        let sql = db.format_query(
            "UPDATE api_tokens SET last_used_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        );
        sqlx::query(&sql).bind(token_id).execute(&db.pool).await?;
        return Ok(());
    }
    // 直接使用事件携带的 period keys，禁止 local_period_keys(now)
    let sql = db.format_query(super::token_quota::consume_sql());
    sqlx::query(&sql)
        .bind(agg.amount)
        .bind(agg.usage_count)
        .bind(&agg.day)
        .bind(agg.amount)
        .bind(agg.amount)
        .bind(&agg.week)
        .bind(agg.amount)
        .bind(agg.amount)
        .bind(&agg.month)
        .bind(agg.amount)
        .bind(agg.amount)
        .bind(&agg.day)
        .bind(&agg.week)
        .bind(&agg.month)
        .bind(token_id)
        .execute(&db.pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_combines_zero_touch_and_paid_events() {
        let mut buf = HashMap::new();
        merge(
            &mut buf,
            ConsumeEvent {
                token_id: 42,
                amount: 0.0,
                usage_count: 0,
                day: "2026-10-30".into(),
                week: "2026-W44".into(),
                month: "2026-10".into(),
            },
        );
        assert_eq!(buf.len(), 1);
        assert_eq!(buf["42:2026-10-30"].amount, 0.0);
        assert_eq!(buf["42:2026-10-30"].usage_count, 0);

        merge(
            &mut buf,
            ConsumeEvent {
                token_id: 42,
                amount: 1.25,
                usage_count: 1,
                day: "2026-10-30".into(),
                week: "2026-W44".into(),
                month: "2026-10".into(),
            },
        );
        assert_eq!(buf.len(), 1);
        assert!((buf["42:2026-10-30"].amount - 1.25).abs() < 1e-9);
        assert_eq!(buf["42:2026-10-30"].usage_count, 1);
    }
}
