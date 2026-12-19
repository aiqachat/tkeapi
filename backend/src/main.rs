/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#![recursion_limit = "256"]
#![cfg_attr(not(feature = "commercial_plugins"), allow(dead_code))]

use std::sync::Arc;
use axum::ServiceExt;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod admin_permission;
mod api;
mod auth;
mod config;
mod db;
mod debug_log;
mod error;
mod middleware;
mod models;
mod money;
mod providers;
mod relay;
mod services;
mod time_system;
pub mod utils;
mod workers;
#[cfg(test)]
use workers::{archive_old_logs, run_daily_maintenance_job};

use config::AppConfig;
use db::Database;

pub struct AppState {
    pub db: Database,
    pub config: AppConfig,
    pub http_client: reqwest::Client,
    pub rate_limiter: middleware::rate_limit::GlobalRateLimiter,
    /// OAuth / 代入登录一次性兑换码：code → (jwt, expires_at)
    pub login_codes: dashmap::DashMap<String, (String, std::time::Instant, String)>,
    #[cfg(feature = "plugin_site_icons")]
    pub icon_sync_progress: api::plugins::site_icons::SyncProgress,
    pub dashboard_cache: dashmap::DashMap<String, api::dashboard::DashboardCacheEntry>,
    pub model_trend_cache: dashmap::DashMap<String, api::dashboard::ModelTrendCacheEntry>,
    /// 高可用运行时节点健康与熔断/降级状态表（配置在 relay_settings HA_RULES）
    pub failed_channels: dashmap::DashMap<String, relay::ha::HaNodeState>,
    /// 高可用子渠道 60 秒 RPM 滑动窗口表（key = `(group_id, config_id)` → 最近 60s 内已派发请求的时间戳队列）
    pub sub_rpm_windows:
        dashmap::DashMap<relay::ha::SubRpmKey, std::collections::VecDeque<std::time::Instant>>,
    /// 级联阶段二进行中互斥（log_id → ()），防并发轮询重复裁剪/超分
    pub cascade_s2_inflight: dashmap::DashMap<i64, ()>,
    /// 级联阶段二熔断恢复唤醒信号（melt_key → reset_unix_ts），后台恢复或改密保存时触发未到期退避任务提前重提
    pub s2_wake: dashmap::DashMap<String, i64>,
    /// 日限额内存拦截器（DashMap + DB hydration）
    pub quota_memory: relay::quota_memory::MemoryQuotaGuard,
    /// 异步计费事件投递（Worker 批量刷库；停机时 drain）
    pub billing_ingress: relay::billing_pipeline::BillingIngress,
    /// 脱离 HTTP 连接的中继后台落账计数（连接保护、流式响应泵结算、视频异步受理提交）：
    /// 关闭时等其全部落账后再关停计费管道与释放 leader 锁，避免在途请求被掐断后按崩溃遗留误退费
    pub relay_drain: std::sync::Arc<relay::DrainCounter>,
    /// 本进程当前仍在处理中的预记录日志（log_id -> Instant），防止蓝绿切换接管 leader 时误将自身在途请求当作上次崩溃遗留退费
    pub in_flight_logs: dashmap::DashMap<i64, std::time::Instant>,
    /// HTTP 停机排空信号（收到 SIGTERM/SIGINT 时立即置为 true，供 MCP 心跳 SSE 等常驻长连接主动优雅断开，避免拖满停机排空超时）
    pub http_shutdown_rx: tokio::sync::watch::Receiver<bool>,
    /// 同源下载中转接口（download-file）HMAC 短时效签名与三层可信源核验器
    pub download_signer: std::sync::Arc<services::download_signer::MediaDownloadSigner>,
    /// 运行期活跃管理端 API 前缀（支持修改 admin_path 后零重启热轮换）
    pub admin_api_prefix: std::sync::RwLock<Arc<str>>,
}

fn portal_static_router(state: Arc<AppState>, portal_dir: &str, portal_pro_dir: &str) -> axum::Router {
    let router = axum::Router::new()
        .nest_service("/portal", tower_http::services::ServeDir::new(portal_dir))
        .nest_service("/portal-pro", tower_http::services::ServeDir::new(portal_pro_dir));
    #[cfg(feature = "commercial_plugins")]
    let router = router.layer(axum::middleware::from_fn_with_state(state.clone(), api::plugins::merchant_center::brand::guard_portal));
    router.layer(axum::middleware::from_fn_with_state(state, middleware::guard_card_pool_public))
}

fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    // timesystem：进程级锁定 UTC+0（须在创建 Tokio 多线程运行时之前单线程执行，避免多线程 setenv 竞争）
    time_system::enforce_process_utc();
    // 关于页运行时「启动时间」锚点
    services::runtime_info::mark_process_start();

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async_main())
}

async fn async_main() -> anyhow::Result<()> {

    // 1. 初始化控制台标准输出写入器
    let (non_blocking_stdout, _stdout_guard) = tracing_appender::non_blocking(std::io::stdout());
    let stdout_layer = tracing_subscriber::fmt::layer().with_writer(non_blocking_stdout);

    // 2. 根据是否存在 LOG_DIR 环境变量，动态判断是否开启按天滚动文件写入
    let mut file_layer = None;
    let mut _file_guard = None;

    if let Ok(log_dir) = std::env::var("LOG_DIR") {
        let file_appender = tracing_appender::rolling::daily(&log_dir, "app.log");
        let (non_blocking_file, guard) = tracing_appender::non_blocking(file_appender);
        _file_guard = Some(guard);

        file_layer = Some(
            tracing_subscriber::fmt::layer()
                .with_writer(non_blocking_file)
                .with_ansi(false),
        );
    }

    // 3. 配置过滤器与组合 Layer
    use tracing_subscriber::prelude::*;
    use tracing_subscriber::EnvFilter;

    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::registry()
        .with(env_filter)
        .with(stdout_layer)
        .with(file_layer)
        .init();

    let (mut config_data, enc_key_origin) = AppConfig::from_env_with_origin();
    let database = Database::new(&config_data.database_url).await?;
    database.run_migrations().await?;

    let legacy_enc_key =
        config::sync_encryption_key_anchor(&mut config_data, enc_key_origin, &database).await;
    auth::upstream_crypto::init_upstream_cipher_key(
        &config_data.encryption_key,
        legacy_enc_key.as_deref(),
        &config_data.jwt_secret,
    );
    auth::token_crypto::init_token_cipher_key(
        &config_data.encryption_key,
        legacy_enc_key.as_deref(),
        &config_data.jwt_secret,
    );
    auth::totp::init_totp_cipher_key(
        &config_data.encryption_key,
        legacy_enc_key.as_deref(),
        &config_data.jwt_secret,
    );
    #[cfg(feature = "commercial_plugins")]
    api::plugins::api_hosting::security::init_hosting_cipher_key(
        &config_data.encryption_key,
        legacy_enc_key.as_deref(),
        &config_data.jwt_secret,
    );

    // 同步 REGISTER_ENABLED 环境变量到数据库设置
    api::settings::sync_registration_settings(&database, config_data.register_enabled).await?;

    // 优雅关闭信号广播通道：所有后台任务监听此信号，收到后完成当前工作并退出
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    // HTTP 停机排空信号：收到 SIGTERM/SIGINT 时立即触发，供优雅停机与常驻心跳 SSE 及时收口
    let (http_stop_tx, http_stop_rx) = tokio::sync::watch::channel(false);

    // 计费 MPSC Worker：与 shutdown 联动，退出前排空管道再刷库
    let billing_pipeline = relay::billing_pipeline::BillingPipelineHandle::start(
        database.clone(),
        shutdown_rx.clone(),
    );
    let billing_ingress = billing_pipeline.ingress();

    let state = Arc::new(AppState {
        db: database,
        config: config_data.clone(),
        http_client: services::http_client::build_outbound_client(),
        rate_limiter: middleware::rate_limit::GlobalRateLimiter::new(),
        login_codes: dashmap::DashMap::new(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: dashmap::DashMap::new(),
        model_trend_cache: dashmap::DashMap::new(),
        failed_channels: dashmap::DashMap::new(),
        sub_rpm_windows: dashmap::DashMap::new(),
        cascade_s2_inflight: dashmap::DashMap::new(),
        s2_wake: dashmap::DashMap::new(),
        quota_memory: relay::quota_memory::MemoryQuotaGuard::new(),
        billing_ingress,
        relay_drain: relay::DrainCounter::new(),
        in_flight_logs: dashmap::DashMap::new(),
        http_shutdown_rx: http_stop_rx.clone(),
        download_signer: Arc::new(services::download_signer::MediaDownloadSigner::from_env(
            &config_data.jwt_secret,
        )),
        admin_api_prefix: std::sync::RwLock::new(Arc::from(
            config_data.admin_api_prefix.as_str(),
        )),
    });

    #[cfg(feature = "commercial_plugins")]
    api::plugins::error_mapping::reload_runtime(&state.db).await;

    let bg_handles = workers::start_background_workers(&state, &shutdown_rx);

    let assets_dir = config_data.assets_dir.clone();
    let portal_dir = config_data.portal_dir.clone();
    let portal_pro_dir = config_data.portal_pro_dir.clone();
    let legal_dir = format!("{}/legal", config_data.data_dir);
    // 确保 portal 目录存在
    std::fs::create_dir_all(&portal_dir).ok();
    std::fs::create_dir_all(&portal_pro_dir).ok();
    std::fs::create_dir_all(&legal_dir).ok();
    // 确保 assets 目录存在
    std::fs::create_dir_all(&assets_dir).ok();
    #[cfg(feature = "plugin_site_portal")]
    api::plugins::site_portal::ensure_portal_assets(&portal_dir, &assets_dir).await;
    #[cfg(feature = "commercial_plugins")]
    api::plugins::site_portal_pro::ensure_portal_pro_assets(&portal_pro_dir, &assets_dir).await;
    let _ = api::legal::ensure_legal_static_files(&state).await;
    let app = api::build_router(state.clone())
        .merge(portal_static_router(state.clone(), &portal_dir, &portal_pro_dir))
        .nest_service("/assets", tower_http::services::ServeDir::new(&assets_dir));
    let app = tower::Layer::layer(&api::admin_api_prefix_layer(state.clone()), app);

    let addr = format!("{}:{}", config_data.host, config_data.port);
    eprintln!("⚙️ Binding server to {}", addr);
    // TCP_NODELAY：SSE 小帧即时下发，避免 Nagle + 延迟 ACK 造成逐帧数十毫秒抖动
    let listener = axum::serve::ListenerExt::tap_io(
        tokio::net::TcpListener::bind(&addr).await?,
        |tcp| {
            let _ = tcp.set_nodelay(true);
        },
    );
    tracing::info!("🚀 TokensByte server running at http://{}", addr);
    eprintln!(
        "✅ TokensByte server is now completely online at http://{} !",
        addr
    );

    // 优雅关闭：仅显式 APP_ENV=dev|development 时秒退；默认按生产优雅 drain
    // 禁止用 CARGO_MANIFEST_DIR 推断（cargo run 注入会误伤生产）
    let is_dev = matches!(
        std::env::var("APP_ENV")
            .or_else(|_| std::env::var("RUN_MODE"))
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "dev" | "development"
    );
    if is_dev {
        tracing::warn!("⚡ APP_ENV=dev：关闭信号将秒退，跳过计费管道 drain（勿用于生产）");
        drop(billing_pipeline);
        let shutdown_signal_dev = async move {
            wait_for_shutdown_signal().await;
            tracing::info!("⚡ 开发环境收到关闭信号，强制秒退释放端口...");
            std::process::exit(0);
        };

        tokio::select! {
            res = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            ) => {
                res?;
            }
            _ = shutdown_signal_dev => {}
        }
    } else {
        // 收到 SIGTERM 时仅先触发 HTTP 停止接收新连接并排空在途请求；
        // 必须在 HTTP 请求与视频提交排空完成后再向后台任务/计费管道广播 shutdown_tx，
        // 否则旧实例会在在途请求尚未落账时提前关闭计费管道并释放 leader 锁，导致新实例误将旧实例在途请求当作崩溃遗留退费。
        let mut http_stop_rx = http_stop_rx;
        let shutdown_signal = async move {
            wait_for_shutdown_signal().await;
            tracing::info!("⏳ 收到关闭信号，停止接受新请求，等待进行中的任务完成...");
            let _ = http_stop_tx.send(true);
        };

        let serve_future = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown_signal);

        tokio::select! {
            res = serve_future => {
                res?;
            }
            _ = async {
                while !*http_stop_rx.borrow() {
                    if http_stop_rx.changed().await.is_err() {
                        break;
                    }
                }
                let drain_secs = shutdown_drain_secs();
                tokio::time::sleep(std::time::Duration::from_secs(drain_secs)).await;
                tracing::warn!("⚠️ HTTP 服务未在 {} 秒内优雅关闭，强制结束连接", drain_secs);
            } => {}
        }

        // 脱离 HTTP 连接的中继任务（连接保护、流式结算、视频提交）均依赖计费管道，
        // 必须在发送 shutdown_tx 与释放 leader 锁之前排空落账；时限覆盖素材转换与上游超时
        let relay_budget = crate::services::http_client::upstream_timeout_duration()
            + std::time::Duration::from_secs(180);
        tracing::info!("⏳ 等待进行中的中继请求落账...");
        match tokio::time::timeout(relay_budget, state.relay_drain.wait_idle()).await {
            Ok(()) => tracing::info!("✅ 中继请求已全部落账"),
            Err(_) => tracing::warn!("⚠️ 部分中继请求未在时限内结束，交由启动恢复处理"),
        }

        // HTTP 与脱离连接的中继任务已全部排空落账，通知后台任务与计费管道收尾并释放 leader 锁
        let _ = shutdown_tx.send(true);

        // HTTP 服务已关闭，等待后台任务完成（包括正在轮询中的异步任务）
        tracing::info!("⏳ HTTP 连接已关闭，等待后台任务完成...");
        let wait_bg = async {
            for h in bg_handles {
                let _ = h.await;
            }
            // 计费管道：shutdown 已发出，Worker 排空 MPSC 剩余事件并刷库
            billing_pipeline.join().await;
        };
        match tokio::time::timeout(std::time::Duration::from_secs(30), wait_bg).await {
            Ok(_) => tracing::info!("✅ 所有后台任务已完成，服务安全退出"),
            Err(_) => tracing::warn!("⚠️ 部分后台任务未在 30 秒内完成，强制退出"),
        }
    }

    Ok(())
}

impl AppState {
    pub fn current_admin_api_prefix(&self) -> Arc<str> {
        self.admin_api_prefix
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn rotate_admin_api_prefix(&self) -> crate::error::AppResult<()> {
        if self.config.admin_api_prefix_locked {
            return Ok(());
        }
        let segment = crate::config::generate_admin_api_segment();
        let new_prefix = format!("/api/{segment}/v1");
        crate::config::persist_admin_api_segment_atomic(&self.config.data_dir, &segment)
            .map_err(|e| {
                crate::error::AppError::Internal(format!("持久化新管理端路由前缀失败: {e}"))
            })?;
        *self
            .admin_api_prefix
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Arc::from(new_prefix.as_str());
        Ok(())
    }

    /// 清空数据库后：丢掉旧业务内存态，不杀进程，前端可立刻进入全新安装
    pub async fn reset_runtime_after_db_wipe(&self) {
        self.login_codes.clear();
        self.dashboard_cache.clear();
        self.model_trend_cache.clear();
        self.failed_channels.clear();
        self.sub_rpm_windows.clear();
        self.cascade_s2_inflight.clear();
        self.quota_memory.clear_all();
        crate::relay::proxy::team_wallet::clear_all();
        crate::relay::relay_settings::invalidate_all();
        self.download_signer.clear_cache();
    }
}

/// HTTP 优雅关闭排空窗口（秒）。默认 30；热更新时通过 SHUTDOWN_DRAIN_SECS 放宽以等待长流式请求，
/// 且 compose 的 stop_grace_period 必须不小于该值。
fn shutdown_drain_secs() -> u64 {
    std::env::var("SHUTDOWN_DRAIN_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(30)
}

/// 跨平台等待 SIGINT (Ctrl+C) / SIGTERM 关闭信号的异步辅助函数
async fn wait_for_shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("无法注册 SIGTERM 信号处理器");
        tokio::select! {
            _ = ctrl_c => {},
            _ = sigterm.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = ctrl_c.await;
    }
}

#[cfg(all(test, feature = "commercial_plugins"))]
mod merchant_portal_static_tests {
    use super::*;

    struct TempPortal(std::path::PathBuf);
    impl Drop for TempPortal { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_PORTAL_TEST_URL"]
    async fn merchant_hosts_cannot_read_platform_portal_static_files() {
        let url = std::env::var("MERCHANT_PORTAL_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_portal_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'site_portal_pro'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id) VALUES ('portal-owner', '913001', 'portal_owner', 'owner@portal.test', 'unused', 0), ('portal-user', '913002', 'portal_user', 'user@portal.test', 'unused', 0)").execute(&pool).await.unwrap();
        let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, site_name, status) VALUES ('portal-owner', 'PORTALA', 'Merchant A', 'A Site', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'portal-user'").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_domains (merchant_id, domain, verify_token, status) VALUES ($1, 'merchant-portal.test', 'test', 1)").bind(merchant).execute(&pool).await.unwrap();
        let temp = TempPortal(std::env::temp_dir().join(format!("merchant-portal-test-{}", uuid::Uuid::new_v4())));
        let basic = temp.0.join("basic");
        let pro = temp.0.join("pro");
        std::fs::create_dir_all(pro.join("devdocs")).unwrap();
        std::fs::create_dir_all(pro.join("assets/css")).unwrap();
        std::fs::create_dir_all(&basic).unwrap();
        std::fs::write(pro.join("index.html"), "platform-pro-home").unwrap();
        std::fs::write(pro.join("robots.txt"), "Sitemap: https://platform.test/sitemap.xml").unwrap();
        std::fs::write(pro.join("devdocs/index.html"), "platform-pro-docs").unwrap();
        std::fs::write(pro.join("assets/css/test.css"), "platform-pro-css").unwrap();
        std::fs::write(basic.join("index.html"), "platform-basic-home").unwrap();
        let state = Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: "portal-test".into(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: temp.0.to_string_lossy().into_owned(), portal_dir: basic.to_string_lossy().into_owned(), portal_pro_dir: pro.to_string_lossy().into_owned(), assets_dir: temp.0.to_string_lossy().into_owned() },
            http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let app = crate::api::build_router(state.clone()).merge(portal_static_router(state.clone(), basic.to_str().unwrap(), pro.to_str().unwrap()));
        let port = std::env::var("MERCHANT_PORTAL_PROXY_BACKEND_PORT").ok().map(|value| value.parse::<u16>().unwrap()).unwrap_or(0);
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        if let Ok(proxy) = std::env::var("MERCHANT_PORTAL_PROXY_URL") {
            let proxy_url = reqwest::Url::parse(&proxy).unwrap();
            assert_eq!(proxy_url.scheme(), "http");
            assert_eq!(proxy_url.host_str(), Some("127.0.0.1"));
            assert!(port > 0 && proxy_url.port().is_some());
            let page = client.get(format!("{proxy}/")).header(reqwest::header::HOST, "merchant-portal.test").header("x-forwarded-host", "platform.test").send().await.unwrap();
            assert_eq!(page.status(), reqwest::StatusCode::OK);
            assert_eq!(page.headers()[reqwest::header::CACHE_CONTROL], "private, no-store");
            assert_eq!(page.headers()[reqwest::header::VARY], "Host");
            assert_eq!(page.text().await.unwrap(), "merchant-proxy-spa");
            let robots = client.get(format!("{proxy}/robots.txt")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap();
            assert_eq!(robots.status(), reqwest::StatusCode::IM_A_TEAPOT);
            assert_eq!(robots.headers()[reqwest::header::CACHE_CONTROL], "private, no-store");
            let settings: serde_json::Value = client.get(format!("{proxy}/api/v1/settings")).header(reqwest::header::HOST, "merchant-portal.test").header("x-forwarded-host", "platform.test").send().await.unwrap().json().await.unwrap();
            assert_eq!(settings["merchant_domain"], true);
            assert_eq!(settings["site"]["name"], "A Site");
            let platform = client.get(format!("{proxy}/")).header(reqwest::header::HOST, "platform.test").header("x-forwarded-host", "merchant-portal.test").send().await.unwrap();
            assert_eq!(platform.status(), reqwest::StatusCode::OK);
            assert_eq!(platform.text().await.unwrap(), "platform-pro-home");
            let settings: serde_json::Value = client.get(format!("{proxy}/api/v1/settings")).header(reqwest::header::HOST, "platform.test").header("x-forwarded-host", "merchant-portal.test").send().await.unwrap().json().await.unwrap();
            assert_eq!(settings["merchant_domain"], false);
        }
        for (path, expected) in [("/portal-pro/index.html", "platform-pro-home"), ("/portal-pro/devdocs/index.html", "platform-pro-docs"), ("/portal-pro/assets/css/test.css", "platform-pro-css"), ("/portal/index.html", "platform-basic-home")] {
            let platform = client.get(format!("{base}{path}")).header(reqwest::header::HOST, "platform.test").send().await.unwrap();
            assert_eq!(platform.status(), reqwest::StatusCode::OK);
            assert_eq!(platform.text().await.unwrap(), expected);
            let merchant = client.get(format!("{base}{path}")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap();
            assert_eq!(merchant.status(), reqwest::StatusCode::IM_A_TEAPOT);
            assert_eq!(merchant.headers()[reqwest::header::CACHE_CONTROL], "private, no-store");
            assert_eq!(merchant.headers()[reqwest::header::VARY], "Host");
        }
        for path in ["/portal-root", "/portal-about", "/portal-contact", "/portal-devdocs", "/portal-lang/en/about", "/portal-robots.txt", "/portal-published"] {
            assert_eq!(client.get(format!("{base}{path}")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap().status(), reqwest::StatusCode::IM_A_TEAPOT);
        }
        let robots = client.get(format!("{base}/portal-robots.txt")).header(reqwest::header::HOST, "platform.test").send().await.unwrap();
        assert_eq!(robots.status(), reqwest::StatusCode::OK);
        assert_eq!(robots.text().await.unwrap(), "Sitemap: https://platform.test/sitemap.xml");
        let published: serde_json::Value = client.get(format!("{base}/portal-published")).header(reqwest::header::HOST, "platform.test").send().await.unwrap().json().await.unwrap();
        assert_eq!(published["published"], true);
        let denied = client.get(format!("{base}/api/v1/plugins/site-portal-pro/public/tree")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap();
        assert_eq!(denied.status(), reqwest::StatusCode::FORBIDDEN);
        assert_eq!(denied.headers()[reqwest::header::CACHE_CONTROL], "private, no-store");
        assert_eq!(denied.headers()[reqwest::header::VARY], "Host");
        let admin = format!("{base}{}", state.config.admin_api_prefix);
        for path in ["/auth/login", "/auth/login/totp", "/auth/init"] {
            let response = client.post(format!("{admin}{path}")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
        }
        for (host, expected) in [("merchant-portal.test", reqwest::StatusCode::FORBIDDEN), ("platform.test", reqwest::StatusCode::UNAUTHORIZED)] {
            let response = client.get(format!("{admin}/users")).header(reqwest::header::HOST, host).send().await.unwrap();
            assert_eq!(response.status(), expected, "{host}");
        }
        let init: serde_json::Value = client.get(format!("{base}/api/v1/auth/init-status")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap().json().await.unwrap();
        assert!(init.get("admin_api_prefix").is_none());

        let mut headers = axum::http::HeaderMap::new();
        headers.insert(axum::http::header::HOST, "Merchant-Portal.test:443".parse().unwrap());
        let peer = "127.0.0.1:8080".parse().unwrap();
        use crate::api::plugins::merchant_center::brand::registration_sender_name;
        assert_eq!(registration_sender_name(&pool, &headers, peer).await.unwrap().as_deref(), Some("Merchant A"));
        sqlx::query("UPDATE mc_merchants SET email_sender_name = 'A Support' WHERE id = $1").bind(merchant).execute(&pool).await.unwrap();
        assert_eq!(registration_sender_name(&pool, &headers, peer).await.unwrap().as_deref(), Some("A Support"));
        sqlx::query("UPDATE mc_domains SET status = 2 WHERE domain = 'merchant-portal.test'").execute(&pool).await.unwrap();
        assert_eq!(registration_sender_name(&pool, &headers, peer).await.unwrap(), None);
        assert_eq!(client.get(format!("{base}/portal-pro/index.html")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap().status(), reqwest::StatusCode::OK);
        sqlx::query("UPDATE mc_domains SET status = 1 WHERE domain = 'merchant-portal.test'").execute(&pool).await.unwrap();
        assert_eq!(client.get(format!("{base}/portal-pro/index.html")).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap().status(), reqwest::StatusCode::IM_A_TEAPOT);
        let token = crate::auth::create_token("portal-user", "portal_user", "user", &state.config.jwt_secret).unwrap();
        let settings_url = format!("{base}/api/v1/settings?entry=admin1688");
        let platform: serde_json::Value = client.get(&settings_url).header(reqwest::header::HOST, "platform.test").send().await.unwrap().json().await.unwrap();
        assert_eq!(platform["admin_api_prefix"], state.config.admin_api_prefix);
        let response = client.get(&settings_url).header(reqwest::header::HOST, "merchant-portal.test").send().await.unwrap();
        assert_eq!(response.headers()[reqwest::header::CACHE_CONTROL], "private, no-store");
        assert_eq!(response.headers()[reqwest::header::VARY], "Host, Authorization");
        let merchant_settings: serde_json::Value = response.json().await.unwrap();
        assert_eq!(merchant_settings["merchant_domain"], true);
        assert_eq!(merchant_settings["site"]["admin_path"], "");
        assert!(merchant_settings.get("admin_api_prefix").is_none());
        assert!(merchant_settings["merchant"].get("email_sender_name").is_none());
        assert_eq!(merchant_settings["site"]["name"], "A Site");
        let response = client.get(format!("{base}/api/v1/settings")).header(reqwest::header::HOST, "platform.test").bearer_auth(token).send().await.unwrap();
        let user_settings: serde_json::Value = response.json().await.unwrap();
        assert_eq!(user_settings["merchant_domain"], false);
        assert_eq!(user_settings["site"]["name"], "A Site");
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id) VALUES ('portal-owner-b', '913003', 'portal_owner_b', 'ownerb@portal.test', 'unused', 0)").execute(&pool).await.unwrap();
        let other: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, site_name, status) VALUES ('portal-owner-b', 'PORTALB', 'Merchant B', 'B Site', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_domains (merchant_id, domain, verify_token, status) VALUES ($1, 'merchant-b.test', 'test', 1)").bind(other).execute(&pool).await.unwrap();
        let token = crate::auth::create_token("portal-user", "portal_user", "user", &state.config.jwt_secret).unwrap();
        let other_host: serde_json::Value = client.get(format!("{base}/api/v1/settings")).header(reqwest::header::HOST, "merchant-b.test").bearer_auth(&token).send().await.unwrap().json().await.unwrap();
        assert_eq!(other_host["merchant_domain"], true);
        assert_eq!(other_host["site"]["name"], "B Site");
        sqlx::query("UPDATE mc_domains SET status = 2 WHERE domain = 'merchant-b.test'").execute(&pool).await.unwrap();
        let unverified_host: serde_json::Value = client.get(format!("{base}/api/v1/settings")).header(reqwest::header::HOST, "merchant-b.test").bearer_auth(&token).send().await.unwrap().json().await.unwrap();
        assert_eq!(unverified_host["merchant_domain"], false);
        assert_eq!(unverified_host["site"]["name"], "A Site");
        let platform_settings: serde_json::Value = client.get(format!("{base}/api/v1/settings")).header(reqwest::header::HOST, "platform.test").send().await.unwrap().json().await.unwrap();
        assert_eq!(platform_settings["merchant_domain"], false);
        assert_ne!(platform_settings["site"]["name"], "A Site");
        server.abort();
    }
}
