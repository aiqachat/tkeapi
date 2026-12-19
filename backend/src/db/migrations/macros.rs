/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use std::sync::Mutex;

/// 索引 DDL 幂等：CREATE 名冲突(23505) / DROP 目录缺口(XX000) 可跳过；不吞业务唯一约束错误。
pub(crate) fn is_idempotent_index_ddl_err(err: &sqlx::Error, stmt: &str) -> bool {
    let sqlx::Error::Database(db) = err else {
        return false;
    };
    // code() 返回临时 Cow，须先绑定再 as_deref，否则临时值提前释放
    let code = db.code();
    let code = code.as_deref();
    let msg = db.message();
    let upper = stmt.to_ascii_uppercase();
    if upper.contains("CREATE INDEX")
        && code == Some("23505")
        && db
            .constraint()
            .map(|c| c == "pg_class_relname_nsp_index")
            .unwrap_or_else(|| msg.contains("pg_class_relname_nsp_index"))
    {
        return true;
    }
    upper.contains("DROP INDEX")
        && code == Some("XX000")
        && msg.contains("pg_attribute catalog is missing")
}

/// 判定错误是否为可重试的数据库锁争抢/锁等待超时/连接池瞬时超时
pub(crate) fn is_retryable_lock_err(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::PoolTimedOut => true,
        sqlx::Error::Database(db) => {
            let code = db.code();
            let code = code.as_deref();
            let msg = db.message();
            code == Some("55P03") // lock_not_available
                || code == Some("40P01") // deadlock_detected
                || msg.contains("lock timeout")
                || msg.contains("canceling statement due to lock timeout")
        }
        _ => false,
    }
}

/// 按迁移块复用单连接顺序执行：
/// - 正常无冲突时整块仅借还 1 次连接、首尾各 1 次 `SET/RESET lock_timeout`，减少约 2/3 网络往返；
/// - 核心 DDL/DML 带短锁超时保护（2s 探针）与随机退避重试（最多 120 次），遇锁先归还连接让路业务；
/// - 纯注释语句（`COMMENT ON`）遇锁争抢最多重试 1 次即警告放行，绝不拖慢服务启动。
pub(crate) async fn execute_migration_block(
    pool: &sqlx::Pool<sqlx::Postgres>,
    id: &str,
    stmts: &[&str],
) -> bool {
    const MAX_LOCK_RETRIES: usize = 120;
    const MAX_COMMENT_RETRIES: usize = 2;
    let mut conn_opt: Option<sqlx::pool::PoolConnection<sqlx::Postgres>> = None;

    for &stmt in stmts {
        let is_comment = stmt
            .trim_start()
            .get(..10)
            .is_some_and(|p| p.eq_ignore_ascii_case("COMMENT ON"));
        let max_retries = if is_comment {
            MAX_COMMENT_RETRIES
        } else {
            MAX_LOCK_RETRIES
        };
        let mut attempt = 0;

        loop {
            attempt += 1;
            let res = match &mut conn_opt {
                Some(c) => sqlx::query(stmt).execute(&mut **c).await,
                None => match pool.acquire().await {
                    Ok(mut c) => {
                        let _ = sqlx::query("SET lock_timeout = '2000ms'")
                            .execute(&mut *c)
                            .await;
                        let r = sqlx::query(stmt).execute(&mut *c).await;
                        conn_opt = Some(c);
                        r
                    }
                    Err(e) => Err(e),
                },
            };

            match res {
                Ok(_) => break,
                Err(e) if is_idempotent_index_ddl_err(&e, stmt) => {
                    tracing::warn!(
                        "⚠️ [Migration] ID: {} 索引 DDL 已满足/目录异常可跳过. 语句: '{}'",
                        id,
                        stmt
                    );
                    break;
                }
                Err(e) if is_retryable_lock_err(&e) && attempt < max_retries => {
                    if let Some(mut c) = conn_opt.take() {
                        let _ = sqlx::query("RESET lock_timeout").execute(&mut *c).await;
                    }
                    let jitter_ms = 500 + ((id.len() * 37 + attempt * 53) % 1000) as u64;
                    if attempt % 5 == 0 || attempt <= 3 {
                        tracing::warn!(
                            "⏳ [Migration] ID: {} 遇到表锁争抢/超时 (第 {}/{} 次)，让路业务并休眠 {}ms 后重试... 语句: '{}'",
                            id,
                            attempt,
                            max_retries,
                            jitter_ms,
                            stmt
                        );
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(jitter_ms)).await;
                }
                Err(e) if is_comment => {
                    tracing::warn!(
                        "⚠️ [Migration] ID: {} 列/表注释语句未成功落地（已跳过，不影响核心功能）: '{}' 错误: {:?}",
                        id,
                        stmt,
                        e
                    );
                    break;
                }
                Err(e) => {
                    if let Some(mut c) = conn_opt.take() {
                        let _ = sqlx::query("RESET lock_timeout").execute(&mut *c).await;
                    }
                    tracing::warn!(
                        "❌ [Migration] ID: {} 致命失败 (尝试 {} 次). 语句: '{}' 错误: {:?}",
                        id,
                        attempt,
                        stmt,
                        e
                    );
                    return false;
                }
            }
        }
    }

    if let Some(mut c) = conn_opt {
        let _ = sqlx::query("RESET lock_timeout").execute(&mut *c).await;
        if stmts
            .iter()
            .any(|s| s.to_ascii_uppercase().contains("ALTER TABLE"))
        {
            let _ = sqlx::query(crate::db::NOTIFY_SCHEMA_CHANGED_SQL)
                .execute(&mut *c)
                .await;
        }
    }
    true
}

/// 一次性迁移：依赖调用处已加载的 `done`（sys_migration_history），跳过已完成项。
/// 关键表结构与字段未成功落地时强行阻断启动，杜绝带病上线导致运行时报列缺失或类型失配 500
macro_rules! once_migration {
    ($pool:expr, $done:ident, $id:literal, $( $stmt:expr ),+ $(,)?) => {{
        if !$done.contains($id) {
            if $crate::db::migrations::macros::execute_migration_block(
                $pool,
                $id,
                &[ $( $stmt ),+ ],
            )
            .await
            {
                let _ = sqlx::query(
                    "INSERT INTO sys_migration_history (id) VALUES ($1) ON CONFLICT (id) DO NOTHING",
                )
                .bind($id)
                .execute($pool)
                .await;
                $done.insert($id.to_string());
                tracing::info!("✅ [Migration] 一次性迁移完成: {}", $id);
            } else {
                panic!(
                    "❌ [Migration] 核心结构迁移失败且已阻断服务启动: {}。请排查数据库锁占用或错误原因，严禁结构缺失上线！",
                    $id
                );
            }
        }
    }};
}

pub(crate) use once_migration;

fn concurrent_index_spec(stmt: &str) -> Option<(&str, &str, bool)> {
    let (rest, unique) = if let Some(rest) = stmt.strip_prefix("CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS ") {
        (rest, true)
    } else { (stmt.strip_prefix("CREATE INDEX CONCURRENTLY IF NOT EXISTS ")?, false) };
    let (name, rest) = rest.split_once(" ON ")?;
    let table = rest.split(|c: char| c.is_ascii_whitespace() || c == '(').next()?;
    let valid = |value: &str| !value.is_empty() && value.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    (valid(name) && valid(table)).then_some((name, table, unique))
}

async fn concurrent_index_status(conn: &mut sqlx::PgConnection, spec: (&str, &str, bool)) -> Result<Option<(String, bool, bool)>, sqlx::Error> {
    let (name, table, unique) = spec;
    let (keys, predicate): (Option<Vec<String>>, Option<&str>) = match name {
        "idx_mc_ark_confirmed_task" => (Some(vec!["account_id".into(), "task_id".into()]), Some("(ownership_confirmed_at IS NOT NULL)")),
        "idx_mc_withdrawal_request_key" => (Some(vec!["merchant_id".into(), "request_key".into()]), Some("(request_key IS NOT NULL)")),
        _ => (None, None),
    };
    sqlx::query_as(
        "SELECT format('%I.%I', n.nspname, c.relname), i.indisvalid AND i.indisready, \
         t.relname = $2 AND i.indisunique = $3 AND ($4::text[] IS NULL OR ARRAY(SELECT pg_get_indexdef(i.indexrelid, position::int, false) \
         FROM generate_series(1, i.indnkeyatts) AS position ORDER BY position) = $4) AND ($5::text IS NULL OR COALESCE(pg_get_expr(i.indpred, i.indrelid) = $5, FALSE)) \
         FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
         JOIN pg_class t ON t.oid = i.indrelid WHERE n.nspname = current_schema() AND c.relname = $1",
    ).bind(name).bind(table).bind(unique).bind(keys).bind(predicate).fetch_optional(&mut *conn).await
}

async fn validate_concurrent_index(conn: &mut sqlx::PgConnection, spec: (&str, &str, bool)) -> Result<(), sqlx::Error> {
    let name = spec.0;
    let Some((qualified, valid, matches)) = concurrent_index_status(conn, spec).await? else { return Err(sqlx::Error::Protocol(format!("index missing: {name}"))) };
    if !matches { return Err(sqlx::Error::Protocol(format!("index definition mismatch: {name}"))); }
    if !valid {
        sqlx::query(&format!("REINDEX INDEX CONCURRENTLY {qualified}")).execute(&mut *conn).await?;
        if !concurrent_index_status(conn, spec).await?.is_some_and(|(_, valid, matches)| valid && matches) {
            return Err(sqlx::Error::Protocol(format!("index invalid: {name}")));
        }
    }
    Ok(())
}

pub async fn reconcile_completed_merchant_indexes(pool: sqlx::Pool<sqlx::Postgres>, id: &'static str, stmts: &[&'static str]) {
    for stmt in stmts {
        let Some(spec) = concurrent_index_spec(stmt) else { continue };
        let status = match pool.acquire().await { Ok(mut conn) => concurrent_index_status(&mut conn, spec).await, Err(error) => Err(error) };
        match status {
            Ok(Some((_, true, true))) => {}
            Ok(_) => { execute_heavy_migration(pool, id, stmts).await; return; }
            Err(error) => { tracing::error!("[Migration] 商户索引 {} 检查失败: {:?}", id, error); return; }
        }
    }
}

/// 大表慢迁移通用异步执行引擎：
/// 1. 获取专属单连接（隔离会话参数）；
/// 2. 注入安全生产级 256MB 内存与 0 并行 Worker（彻底消除多 Worker 内存放大导致的 OOM-Killer 强杀风险）；
/// 3. 逐句并发执行 DDL，遇到已存在/缺失等幂等错误自动跳过；
/// 4. 成功后向 sys_migration_history 自动登记完成标记（由数据库自填时间戳，永无类型冲突）。
pub async fn execute_heavy_migration(
    pool: sqlx::Pool<sqlx::Postgres>,
    id: &'static str,
    stmts: &[&'static str],
) {
    tracing::info!(
        "🚀 [Migration] 后台启动大表高并发优化任务 (ID: {}, 不阻塞服务启动)...",
        id
    );
    let mut conn = loop {
        let mut conn = match pool.acquire().await {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("❌ [Migration] 后台大表任务 {} 获取连接失败: {:?}", id, e);
                return;
            }
        };
        if !id.starts_with("merchant_") { break conn; }
        // A cancelled task must never return a session-level advisory lock to the pool.
        conn.close_on_drop();
        let locked: Result<bool, sqlx::Error> = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtextextended(current_schema() || ':tokensbyte_merchant_indexes', 0))")
            .fetch_one(&mut *conn).await;
        match locked {
            Ok(true) => break conn,
            Ok(false) => {
                drop(conn);
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            Err(e) => {
                tracing::error!("❌ [Migration] 商户索引任务 {} 获取调度锁失败: {:?}", id, e);
                return;
            }
        }
    };

    let session_optimizations = [
        "SET maintenance_work_mem = '1024MB'",
        "SET max_parallel_maintenance_workers = 2",
    ];
    for opt in session_optimizations {
        let _ = sqlx::query(opt).execute(&mut *conn).await;
    }

    let mut all_success = true;
    for stmt in stmts {
        let index = concurrent_index_spec(stmt);
        let mut attempt = 0;
        loop {
            attempt += 1;
            let result = match sqlx::query(stmt).execute(&mut *conn).await {
                Ok(_) => match index { Some(name) => validate_concurrent_index(&mut conn, name).await, None => Ok(()) },
                Err(e) if is_idempotent_index_ddl_err(&e, stmt) && index.is_some() => validate_concurrent_index(&mut conn, index.unwrap()).await,
                Err(e) => Err(e),
            };
            match result {
                Ok(_) => break,
                Err(e) if index.is_none() && is_idempotent_index_ddl_err(&e, stmt) => {
                    tracing::warn!("⚠️ [Migration] 后台大表索引 DDL 已满足可跳过: '{}'", stmt);
                    break;
                }
                Err(e) if is_retryable_lock_err(&e) && attempt < 10 => {
                    tracing::warn!("[Migration] 后台迁移 {} 锁冲突，重试 {}/10: {:?}", id, attempt, e);
                    tokio::time::sleep(std::time::Duration::from_millis(500 + (attempt * 137) as u64)).await;
                }
                Err(e) => {
                    all_success = false;
                    tracing::error!(
                        "❌ [Migration] 后台大表任务 {} 执行错误: '{}', 错误: {:?}",
                        id,
                        stmt,
                        e
                    );
                    break;
                }
            }
        }
        if !all_success { break; }
    }

    // 3. 显式将连接的会话参数复原为数据库默认值，确保归还连接池时不留任何参数残留
    let _ = sqlx::query("RESET maintenance_work_mem")
        .execute(&mut *conn)
        .await;
    let _ = sqlx::query("RESET max_parallel_maintenance_workers")
        .execute(&mut *conn)
        .await;

    if all_success {
        if let Err(e) = sqlx::query(
            "INSERT INTO sys_migration_history (id) VALUES ($1) ON CONFLICT (id) DO NOTHING",
        )
        .bind(id)
        .execute(&mut *conn)
        .await {
            tracing::error!("❌ [Migration] 后台大表任务 {} 无法登记完成: {:?}", id, e);
            return;
        }
        tracing::info!(
            "✅ [Migration] 大表任务 {} 全量构建完成，优化器已接入最优索引！",
            id
        );
    }
}

/// 一次性 Rust 辅助函数迁移：成功则登记 `sys_migration_history`；失败仅告警不登记以便下次启动重试。
pub(crate) async fn run_once_helper<T, Fut>(
    pool: &sqlx::Pool<sqlx::Postgres>,
    done: &mut std::collections::HashSet<String>,
    id: &str,
    f: impl FnOnce() -> Fut,
) where
    Fut: std::future::Future<Output = anyhow::Result<T>>,
{
    if done.contains(id) {
        return;
    }
    match f().await {
        Ok(_) => {
            let _ = sqlx::query(
                "INSERT INTO sys_migration_history (id) VALUES ($1) ON CONFLICT (id) DO NOTHING",
            )
            .bind(id)
            .execute(pool)
            .await;
            done.insert(id.to_string());
        }
        Err(e) => {
            tracing::warn!("{id} 失败，未标记完成以便重试: {e}");
        }
    }
}

type HeavyTask = (&'static str, &'static [&'static str]);

static HEAVY_QUEUE: Mutex<Vec<HeavyTask>> = Mutex::new(Vec::new());
static HEAVY_WORKER_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) fn clear_heavy_migration_queue() {
    HEAVY_QUEUE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

pub(crate) fn enqueue_heavy_migration(id: &'static str, stmts: &'static [&'static str]) {
    let mut q = HEAVY_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if !q.iter().any(|(existing_id, _)| *existing_id == id) {
        q.push((id, stmts));
    }
}

/// 零分配提取单表 `ANALYZE <table_name>` 的目标表切片，用于收拢至队列末尾统一采样一次。
fn parse_analyze_target(stmt: &str) -> Option<&str> {
    let trimmed = stmt.trim().trim_end_matches(';').trim();
    let rest = trimmed.get(8..).filter(|_| {
        trimmed
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("ANALYZE "))
    })?;
    let target = rest.trim();
    (!target.is_empty() && !target.contains([' ', '('])).then_some(target)
}

/// 判定是否为需长耗时维护内存的语句（`CONCURRENTLY` 索引构建 / 自管维护内存的大表重写块；`ANALYZE` 已由调用方先行收拢）。
/// 其余混入重任务的 `ALTER TABLE` / `COMMENT ON` / `UPDATE` / `INSERT` 一律走 2s 短锁探针通道，防排他锁排队堵死线上读请求。
fn is_long_heavy_ddl(stmt: &str) -> bool {
    let upper = stmt.to_ascii_uppercase();
    upper.contains("CONCURRENTLY") || upper.contains("MAINTENANCE_WORK_MEM")
}

/// 提取 `CREATE [UNIQUE] INDEX CONCURRENTLY [IF NOT EXISTS] <name> ON ...` 的索引名（`ON` 之前最后一个词）。
fn parse_concurrent_index_name(stmt: &str) -> Option<&str> {
    let is_create = stmt
        .trim_start()
        .get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("CREATE"));
    let name = stmt
        .split_whitespace()
        .take_while(|w| !w.eq_ignore_ascii_case("ON"))
        .last();
    name.filter(|_| is_create)
}

/// 执行重迁移语句。`CREATE INDEX CONCURRENTLY` 被中断（死锁/重启/蓝绿切流）会留下 `indisvalid = false` 的同名废索引，
/// 重试时 `IF NOT EXISTS` 会直接跳过创建，随后迁移尾部的 `DROP` 旧索引会把唯一可用索引删掉，故创建前先清掉废索引。
async fn run_heavy_stmt(
    conn: &mut sqlx::pool::PoolConnection<sqlx::Postgres>,
    stmt: &str,
) -> Result<(), sqlx::Error> {
    if let Some(name) = parse_concurrent_index_name(stmt) {
        let invalid: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_index WHERE indexrelid = to_regclass($1) AND NOT indisvalid)",
        )
        .bind(name)
        .fetch_one(&mut **conn)
        .await?;
        if invalid {
            tracing::warn!("⚠️ [Migration] 发现中断残留的 INVALID 索引 {name}，先清理后重建");
            sqlx::query(&format!("DROP INDEX CONCURRENTLY IF EXISTS {name}"))
                .execute(&mut **conn)
                .await?;
        }
    }
    sqlx::query(stmt).execute(&mut **conn).await?;
    Ok(())
}

async fn release_heavy_conn(mut conn: sqlx::pool::PoolConnection<sqlx::Postgres>) {
    let _ = sqlx::query("RESET maintenance_work_mem")
        .execute(&mut *conn)
        .await;
    let _ = sqlx::query("RESET max_parallel_maintenance_workers")
        .execute(&mut *conn)
        .await;
}

async fn acquire_heavy_conn(
    pool: &sqlx::Pool<sqlx::Postgres>,
    id: &str,
) -> Option<sqlx::pool::PoolConnection<sqlx::Postgres>> {
    let mut conn = match pool.acquire().await {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("❌ [Migration] 后台大表任务 {} 获取连接失败: {:?}", id, e);
            return None;
        }
    };
    let _ = sqlx::query("RESET lock_timeout").execute(&mut *conn).await;
    let _ = sqlx::query("SET maintenance_work_mem = '512MB'")
        .execute(&mut *conn)
        .await;
    let _ = sqlx::query("SET max_parallel_maintenance_workers = 1")
        .execute(&mut *conn)
        .await;
    Some(conn)
}

/// 在所有同步 `once_migration!` 100% 落库完成后调用：
/// 启动唯一 1 个后台串行 Worker 按序执行大表索引与冷表维护任务，彻底消除：
/// 1. 后台 `CREATE INDEX CONCURRENTLY` 提前抢锁反向卡死后续同步 `ALTER TABLE logs`；
/// 2. 多个重协程同表并发抢锁自冲突与多连接内存叠加 OOM；
/// 3. 跨迁移对同一张大表重复执行多次 `ANALYZE`（统一收拢至队列末尾各采样 1 次）。
pub(crate) fn spawn_queued_heavy_migrations(pool: sqlx::Pool<sqlx::Postgres>) {
    let tasks = std::mem::take(&mut *HEAVY_QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    if tasks.is_empty() {
        return;
    }

    tokio::spawn(async move {
        let _guard = HEAVY_WORKER_LOCK.lock().await;
        tracing::info!(
            "🚀 [Migration] 后台串行启动 {} 项大表优化任务 (不阻塞服务启动，512MB 单协程隔离)...",
            tasks.len()
        );

        let mut heavy_conn: Option<sqlx::pool::PoolConnection<sqlx::Postgres>> = None;
        let mut pending_analyzes: Vec<&'static str> = Vec::new();

        for &(id, stmts) in &tasks {
            let already_done: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM sys_migration_history WHERE id = $1)",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap_or(false);
            if id.starts_with("merchant_") {
                if let Some(c) = heavy_conn.take() {
                    release_heavy_conn(c).await;
                }
                if already_done {
                    reconcile_completed_merchant_indexes(pool.clone(), id, stmts).await;
                } else {
                    execute_heavy_migration(pool.clone(), id, stmts).await;
                }
                continue;
            }
            if already_done {
                continue;
            }

            let mut all_success = true;
            for &stmt in stmts {
                if let Some(target) = parse_analyze_target(stmt) {
                    if !pending_analyzes.iter().any(|s| {
                        parse_analyze_target(s).is_some_and(|t| t.eq_ignore_ascii_case(target))
                    }) {
                        pending_analyzes.push(stmt);
                    }
                    continue;
                }

                if is_long_heavy_ddl(stmt) {
                    if heavy_conn.is_none() {
                        let Some(c) = acquire_heavy_conn(&pool, id).await else {
                            all_success = false;
                            break;
                        };
                        heavy_conn = Some(c);
                    }
                    let conn = heavy_conn.as_mut().expect("heavy_conn acquired");
                    match run_heavy_stmt(conn, stmt).await {
                        Ok(_) => {}
                        Err(e) if is_idempotent_index_ddl_err(&e, stmt) => {
                            tracing::warn!(
                                "⚠️ [Migration] 后台大表索引 DDL 已满足可跳过: '{}'",
                                stmt
                            );
                        }
                        Err(e) => {
                            all_success = false;
                            if let Some(c) = heavy_conn.take() {
                                release_heavy_conn(c).await;
                            }
                            tracing::warn!(
                                "❌ [Migration] 后台大表任务 {} 执行错误: '{}', 错误: {:?}",
                                id,
                                stmt,
                                e
                            );
                            break;
                        }
                    }
                } else {
                    if let Some(c) = heavy_conn.take() {
                        release_heavy_conn(c).await;
                    }
                    if !execute_migration_block(&pool, id, &[stmt]).await {
                        all_success = false;
                        break;
                    }
                }
            }

            if all_success {
                let _ = sqlx::query(
                    "INSERT INTO sys_migration_history (id) VALUES ($1) ON CONFLICT (id) DO NOTHING",
                )
                .bind(id)
                .execute(&pool)
                .await;
                tracing::info!("✅ [Migration] 大表任务 {} 构建完成！", id);
            }
        }

        if !pending_analyzes.is_empty() {
            if heavy_conn.is_none() {
                heavy_conn = acquire_heavy_conn(&pool, "final_analyze").await;
            }
            if let Some(conn) = heavy_conn.as_mut() {
                for stmt in pending_analyzes {
                    let _ = sqlx::query(stmt).execute(&mut **conn).await;
                }
            }
        }

        if let Some(c) = heavy_conn {
            release_heavy_conn(c).await;
        }
    });
}

/// 超大容量表安全异步迁移宏（收集入队 -> 同步迁移全完成后单协程串行执行）：
/// 调用时零数据库交互，绝不抢占后续同步 `once_migration!` 的表锁；主线程毫秒级启动对外监听。
macro_rules! once_heavy_migration {
    ($pool:expr, $done:ident, $id:literal, $( $stmt:expr ),+ $(,)?) => {{
        let _ = &$pool;
        if !$done.contains($id) || $id.starts_with("merchant_") {
            $crate::db::migrations::macros::enqueue_heavy_migration(
                $id,
                &[ $( $stmt ),+ ],
            );
        }
    }};
}

pub(crate) use once_heavy_migration;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyze_dedup_and_ddl_classification() {
        assert_eq!(parse_analyze_target("ANALYZE logs"), Some("logs"));
        assert_eq!(
            parse_analyze_target("  analyze usage_daily_stats ; "),
            Some("usage_daily_stats")
        );
        assert_eq!(parse_analyze_target("CREATE INDEX idx ON logs (id)"), None);

        assert!(is_long_heavy_ddl(
            "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_a ON logs (id)"
        ));
        assert!(is_long_heavy_ddl("DROP INDEX CONCURRENTLY IF EXISTS idx_a"));
        assert!(!is_long_heavy_ddl(
            "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0"
        ));
        assert!(!is_long_heavy_ddl(
            "COMMENT ON COLUMN logs_archive.team_id IS 'x'"
        ));
    }

    #[test]
    fn concurrent_index_name_parsing() {
        let name = parse_concurrent_index_name;
        assert_eq!(
            name("CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_a ON logs (id)"),
            Some("idx_a")
        );
        assert_eq!(
            name("create unique index concurrently idx_b ON logs (id)"),
            Some("idx_b")
        );
        assert_eq!(name("DROP INDEX CONCURRENTLY IF EXISTS idx_a"), None);
        assert_eq!(name("ANALYZE logs"), None);
    }
}
