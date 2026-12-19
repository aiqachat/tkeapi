/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use std::sync::Arc;

use crate::{api, models, relay, time_system, AppState};

use super::maintenance::fetch_log_cleanup_settings;
use super::start_singleton_workers;

/// 是否启用单例后台任务 leader 选举（蓝绿热更新并存期使用）。
pub(super) fn workers_standby_enabled() -> bool {
    matches!(
        std::env::var("WORKERS_STANDBY")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes"
    )
}

/// 单例后台任务 leader 锁（Postgres session 级 advisory lock，随持有连接关闭或进程退出自动释放）。
const SINGLETON_WORKERS_LOCK_SQL: &str =
    "SELECT pg_try_advisory_lock(hashtext('tokensbyte_singleton_workers')::bigint)";

/// 确保独占连接可用并尝试获取 Postgres session 级 leader 锁；出错时丢弃坏连接交由下次重建。
async fn try_acquire_leader_lock(
    pool: &sqlx::PgPool,
    lock_conn: &mut Option<sqlx::PgConnection>,
) -> Result<bool, sqlx::Error> {
    let conn = match lock_conn.as_mut() {
        Some(c) => c,
        None => lock_conn.insert(pool.acquire().await?.detach()),
    };
    sqlx::query_scalar::<_, bool>(SINGLETON_WORKERS_LOCK_SQL)
        .fetch_one(conn)
        .await
        .inspect_err(|_| *lock_conn = None)
}

/// 蓝绿并存期单例调度：竞选 leader 锁后启动单例任务；持锁期每 30s ping 保活，断连自动补锁，失锁退回待命。
pub(super) async fn run_singleton_workers_as_leader(
    state: Arc<AppState>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut lock_conn: Option<sqlx::PgConnection> = None;
    let mut announced_standby = false;
    loop {
        if *shutdown_rx.borrow() {
            return;
        }
        match try_acquire_leader_lock(&state.db.pool, &mut lock_conn).await {
            Ok(true) => {}
            res => {
                if let Err(e) = res {
                    tracing::warn!("[WorkersLeader] 竞选 leader 锁失败，将重试: {:?}", e);
                }
                if !announced_standby {
                    tracing::info!("⏸️ [WorkersLeader] 单例后台任务待命中，等待旧实例退出后接管");
                    announced_standby = true;
                }
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {}
                    _ = shutdown_rx.changed() => return,
                }
                continue;
            }
        }

        tracing::info!("▶️ [WorkersLeader] 已获得 leader 锁，启动单例后台任务");
        announced_standby = false;
        let (worker_stop_tx, worker_stop_rx) = tokio::sync::watch::channel(false);
        let handles = start_singleton_workers(state.clone(), worker_stop_rx);
        let mut keepalive = tokio::time::interval(std::time::Duration::from_secs(30));
        keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        keepalive.tick().await;
        let mut lost_leader = false;
        loop {
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::select! {
                res = shutdown_rx.changed() => {
                    if res.is_err() || *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = keepalive.tick() => {
                    if let Some(conn) = lock_conn.as_mut() {
                        if sqlx::Connection::ping(conn).await.is_ok() {
                            continue;
                        }
                    }
                    lock_conn = None;
                    match try_acquire_leader_lock(&state.db.pool, &mut lock_conn).await {
                        Ok(true) => tracing::warn!("[WorkersLeader] 锁连接断开后已自动重连补锁"),
                        Ok(false) => {
                            tracing::warn!("[WorkersLeader] leader 锁已被新实例接管，停止单例任务");
                            lost_leader = true;
                            break;
                        }
                        Err(e) => tracing::warn!("[WorkersLeader] 锁连接重连补锁失败: {:?}", e),
                    }
                }
            }
        }
        let _ = worker_stop_tx.send(true);
        for h in handles {
            let _ = h.await;
        }
        // 单例任务全部退出后才释放 leader 锁
        drop(lock_conn.take());
        if !lost_leader {
            return;
        }
    }
}

/// 抽象的高可用定时任务派发器，统一接管定时休眠、异常捕捉以及优雅退出监听
pub(super) fn spawn_cron_task<F, Fut>(
    state: Arc<AppState>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
    interval_secs: u64,
    task_name: &'static str,
    mut job: F,
) -> tokio::task::JoinHandle<()>
where
    F: FnMut(Arc<AppState>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        let mut rx = shutdown_rx;
        loop {
            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs(interval_secs)) => {
                    job(state.clone()).await;
                }
                _ = rx.changed() => {
                    tracing::info!("[CronTask] {} 定时任务已优雅关闭退出", task_name);
                    return;
                }
            }
        }
    })
}

static DAILY_SCHEDULE_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 抽象的高可用每日错峰定时任务派发器，支持基于站点时区精准唤醒、配置变更热对齐以及优雅退出
pub(super) fn spawn_daily_scheduled_task<F, Fut>(
    state: Arc<AppState>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
    task_name: &'static str,
    get_hm: fn(&models::LogCleanupSettings) -> (u32, u32),
    job: F,
) -> tokio::task::JoinHandle<()>
where
    F: Fn(Arc<AppState>, models::LogCleanupSettings) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        let mut rx = shutdown_rx;
        let mut schedule_rx = api::settings::subscribe_schedule_changed();
        loop {
            let tz_name = relay::relay_settings::get_cached_site_timezone(&state.db).await;
            let cleanup_settings = fetch_log_cleanup_settings(&state).await;
            let (hour, min) = get_hm(&cleanup_settings);
            let wait = time_system::duration_until_next_local_hms(&tz_name, hour, min, 0);
            tokio::select! {
                _ = tokio::time::sleep(wait) => {
                    tracing::info!(
                        "⏰ [DailySchedule] 开始执行错峰任务: {} (目标 {:02}:{:02}, tz={})",
                        task_name,
                        hour,
                        min,
                        tz_name
                    );
                    let _guard = DAILY_SCHEDULE_MUTEX.lock().await;
                    let latest_settings = fetch_log_cleanup_settings(&state).await;
                    job(state.clone(), latest_settings).await;
                    drop(_guard);
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                res = schedule_rx.changed() => {
                    if res.is_err() {
                        return;
                    }
                    // 运维配置或时区变更，重新对齐休眠时间
                    continue;
                }
                _ = rx.changed() => {
                    tracing::info!("[DailySchedule] {} 定时任务已优雅关闭退出", task_name);
                    return;
                }
            }
        }
    })
}
