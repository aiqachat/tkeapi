/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

pub mod migrations;
pub mod preset_models;

use sqlx::{postgres::PgPoolOptions, Pool, Postgres};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::Instant;

/// 蓝绿热更新表结构变更广播：新槽位跑完 `ALTER TABLE` 后通知旧槽位连接池即时淘汰老连接，清零旧 `SELECT *` 缓存计划
pub(crate) const NOTIFY_SCHEMA_CHANGED_SQL: &str = "SELECT pg_notify('tb_schema_changed', '')";
const SCHEMA_CHANGED_CHANNEL: &str = "tb_schema_changed";

static PROCESS_START: LazyLock<Instant> = LazyLock::new(Instant::now);
static SCHEMA_INVALIDATED_US: AtomicU64 = AtomicU64::new(0);

#[inline]
fn process_elapsed_us() -> u64 {
    (PROCESS_START.elapsed().as_micros() as u64).max(1)
}

#[inline]
fn should_keep_connection(now_us: u64, conn_age_us: u64, invalidated_us: u64) -> bool {
    // 建连时刻早于或等于表结构变更时刻的老连接返回 false，由连接池关闭换新，彻底清除其旧 cached plan
    invalidated_us == 0 || now_us.saturating_sub(conn_age_us) > invalidated_us
}

/// 监听蓝绿新槽位发出的表结构变更通知（每进程独立运行，停机秒退；断连退避重连不阻断业务）
pub async fn watch_schema_changes(
    pool: Pool<Postgres>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    while !*shutdown_rx.borrow() {
        if let Ok(mut listener) = sqlx::postgres::PgListener::connect_with(&pool).await {
            if listener.listen(SCHEMA_CHANGED_CHANNEL).await.is_ok() {
                loop {
                    tokio::select! {
                        biased;
                        _ = shutdown_rx.wait_for(|stopped| *stopped) => return,
                        res = listener.recv() => match res {
                            Ok(_) => SCHEMA_INVALIDATED_US.store(process_elapsed_us(), Ordering::Relaxed),
                            Err(_) => break,
                        },
                    }
                }
            }
        }
        tokio::select! {
            biased;
            _ = shutdown_rx.wait_for(|stopped| *stopped) => return,
            _ = tokio::time::sleep(std::time::Duration::from_secs(5)) => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct Database {
    pub pool: Pool<Postgres>,
}

impl Database {
    pub async fn new(database_url: &str) -> anyhow::Result<Self> {
        let mut attempts = 0;
        let max_attempts = 15;
        eprintln!(
            "⏳ Attempting database connection (attempt {})...",
            attempts
        );
        let mut actual_url = database_url.to_string();
        if (actual_url.starts_with("postgres://") || actual_url.starts_with("postgresql://"))
            && !actual_url.contains("sslmode=")
        {
            let sep = if actual_url.contains('?') { "&" } else { "?" };
            actual_url = format!("{}{sep}sslmode=disable", actual_url);
        }

        let max_connections = std::env::var("DATABASE_MAX_CONNECTIONS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(100);

        let acquire_timeout_secs = std::env::var("DATABASE_ACQUIRE_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(12);

        let pool = loop {
            attempts += 1;
            match PgPoolOptions::new()
                .max_connections(max_connections)
                .acquire_timeout(std::time::Duration::from_secs(acquire_timeout_secs))
                .idle_timeout(std::time::Duration::from_secs(600))
                .max_lifetime(std::time::Duration::from_secs(1800))
                .before_acquire(|_conn, meta| {
                    let inv = SCHEMA_INVALIDATED_US.load(Ordering::Relaxed);
                    let keep = inv == 0
                        || should_keep_connection(
                            process_elapsed_us(),
                            meta.age.as_micros() as u64,
                            inv,
                        );
                    Box::pin(std::future::ready(Ok(keep)))
                })
                .after_connect(|conn, _meta| {
                    Box::pin(async move {
                        // timesystem：每个连接强制 UTC，与进程 TZ=UTC 对齐
                        sqlx::query("SET TIME ZONE 'UTC'")
                            .execute(&mut *conn)
                            .await?;
                        Ok(())
                    })
                })
                .connect(&actual_url)
                .await
            {
                Ok(pool) => break pool,
                Err(e) => {
                    eprintln!("⚠️ Database connection error: {:?}", e);
                    if attempts >= max_attempts {
                        tracing::warn!(
                            "❌ Failed to connect to database after {} attempts: {}",
                            max_attempts,
                            e
                        );
                        return Err(anyhow::anyhow!(
                            "Database connection failed after {} attempts: {}",
                            max_attempts,
                            e
                        ));
                    }
                    let delay = std::cmp::min(attempts * 2, 10);
                    tracing::warn!(
                        "⏳ Database connection attempt {}/{} failed: {}. Retrying in {}s...",
                        attempts,
                        max_attempts,
                        e,
                        delay
                    );
                    tokio::time::sleep(tokio::time::Duration::from_secs(delay as u64)).await;
                }
            }
        };

        eprintln!("✅ Database connection established (TIME ZONE=UTC).");
        Ok(Self { pool })
    }

    pub async fn run_migrations(&self) -> anyhow::Result<()> {
        eprintln!("🚀 Starting database migrations...");
        migrations::run_pg(&self.pool).await?;

        // 放入后台异步任务执行内置文档同步，完全不阻塞主服务启动与健康检查（仅更新 is_preset = 1，绝不影响后台手动新增的自建文档）
        let pool = self.pool.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::api::plugins::docs_api::seed_default_docs_direct(&pool).await {
                tracing::warn!("⚠️ 后台异步同步系统预设 API 文档失败: {e}");
                return;
            }
            #[cfg(feature = "commercial_plugins")]
            {
                if let Ok(Some(cat_id)) = sqlx::query_scalar::<_, i64>(
                    "SELECT c.id FROM site_portal_pro_doc_categories c \
                     WHERE REPLACE(c.name, ' ', '') = 'API参考' \
                       AND EXISTS (SELECT 1 FROM site_portal_pro_docs d WHERE d.category_id = c.id AND d.is_preset = 1) \
                     ORDER BY c.id ASC LIMIT 1",
                )
                .fetch_optional(&pool)
                .await
                {
                    let _ = crate::api::plugins::site_portal_pro_docs::sync_api_ref_from_docs_api_direct(
                        &pool,
                        Some(cat_id),
                    )
                    .await;
                }
            }
            tracing::info!("✅ 后台系统预设 API 文档异步同步完成");
        });

        eprintln!("✅ Database migrations completed.");
        Ok(())
    }

    pub fn format_query(&self, sql: &str) -> String {
        // Convert SQLite-specific functions and keywords to PostgreSQL
        let mut sql_new = sql.replace("date('now')", "CURRENT_DATE");
        sql_new = sql_new.replace("datetime('now')", "CURRENT_TIMESTAMP");
        sql_new = sql_new.replace(" LIKE ", " ILIKE "); // Case-insensitive matching

        // Convert ? to $1, $2, ... for PostgreSQL
        let mut result = String::with_capacity(sql_new.len() + 10);
        let mut count = 1;

        for c in sql_new.chars() {
            if c == '?' {
                result.push_str(&format!("${}", count));
                count += 1;
            } else {
                result.push(c);
            }
        }
        result
    }

    pub async fn generate_unique_uid(&self) -> anyhow::Result<String> {
        use rand::Rng;
        let mut prefix = 100;
        loop {
            // Try 10 times with the current prefix
            for _ in 0..10 {
                let suffix: u32 = {
                    let mut rng = rand::thread_rng();
                    rng.gen_range(0..10_000_000)
                };
                let uid = format!("{}{:07}", prefix, suffix);

                let count: i64 = sqlx::query_scalar(
                    &self.format_query("SELECT COUNT(*) FROM users WHERE uid = ? OR username = ?"),
                )
                .bind(&uid)
                .bind(&uid)
                .fetch_one(&self.pool)
                .await?;

                if count == 0 {
                    return Ok(uid);
                }
            }
            // If we're here, we had 10 collisions (highly unlikely) or the space is crowded
            prefix += 1;
        }
    }

    pub async fn generate_unique_forward_eid(&self) -> anyhow::Result<String> {
        use rand::Rng;
        for _ in 0..32 {
            let candidate = format!("1{:04}", rand::thread_rng().gen_range(0..10_000));
            if !self.forward_eid_taken(&candidate, None).await? {
                return Ok(candidate);
            }
        }
        Err(anyhow::anyhow!("生成转发规则 EID 失败，请重试"))
    }

    pub async fn forward_eid_taken(
        &self,
        eid: &str,
        exclude_id: Option<i64>,
    ) -> anyhow::Result<bool> {
        let taken: Option<i64> = if let Some(id) = exclude_id {
            sqlx::query_scalar(
                &self.format_query("SELECT id FROM forward_rules WHERE eid = ? AND id != ?"),
            )
            .bind(eid)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
        } else {
            sqlx::query_scalar(&self.format_query("SELECT id FROM forward_rules WHERE eid = ?"))
                .bind(eid)
                .fetch_optional(&self.pool)
                .await?
        };
        Ok(taken.is_some())
    }

    pub async fn get_user_display_name(&self, id_or_val: &str) -> String {
        if id_or_val.is_empty() || id_or_val == "无" {
            return "无".to_string();
        }
        let row: Option<(String, Option<String>, String)> = sqlx::query_as(&self.format_query(
            "SELECT uid, nickname, username FROM users WHERE id = ? OR uid = ? OR username = ? LIMIT 1"
        ))
        .bind(id_or_val)
        .bind(id_or_val)
        .bind(id_or_val)
        .fetch_optional(&self.pool)
        .await
        .ok()
        .flatten();

        if let Some((uid, nickname, username)) = row {
            if let Some(nick) = nickname {
                if !nick.is_empty() {
                    return format!("{} ({})", uid, nick);
                }
            }
            format!("{} ({})", uid, username)
        } else {
            id_or_val.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::should_keep_connection;

    #[test]
    fn schema_invalidation_evicts_only_older_connections() {
        // 未收到表结构变更通知时一律放行
        assert!(should_keep_connection(1_000_000, 900_000, 0));
        // 变更前（建连时刻 200_000 <= 变更时刻 1_000_000）的老连接必须淘汰换新
        assert!(!should_keep_connection(1_005_000, 805_000, 1_000_000));
        // 变更同一微秒内（建连时刻 == 变更时刻）也保守淘汰
        assert!(!should_keep_connection(1_005_000, 5_000, 1_000_000));
        // 变更后新建的连接（建连时刻 1_006_000 > 1_000_000）保留并正常复用缓存
        assert!(should_keep_connection(1_010_000, 4_000, 1_000_000));
    }
}
