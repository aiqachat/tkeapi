/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

pub(crate) mod maintenance;
mod scheduler;

use std::sync::Arc;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::{api, middleware, models, relay, services, AppState};
use maintenance::{cleanup_error_logs_after_sync, cleanup_log_content, cleanup_storage_and_plugin_logs};
use scheduler::{
    run_singleton_workers_as_leader, spawn_cron_task, spawn_daily_scheduled_task,
    workers_standby_enabled,
};

#[cfg(feature = "commercial_plugins")]
pub(crate) use maintenance::is_archive_job_running;
pub(crate) use maintenance::{archive_old_logs, run_daily_maintenance_job};

/// 启动所有后台任务（含每进程独立内存聚合/清理任务 + 集群单例扫库/定时/恢复任务）。
pub fn start_background_workers(
    state: &Arc<AppState>,
    shutdown_rx: &watch::Receiver<bool>,
) -> Vec<JoinHandle<()>> {
    let mut bg_handles = vec![
        // 1b. 渠道与预设配额异步聚合批量刷盘任务（每 2 秒一次，耗尽即时唤醒，消除 channels 单行排他锁争用；停机时 drain）
        relay::channel_quota::start(state.clone(), shutdown_rx.clone()),
        // 3. 实时指标冷用户清理（每 5 分钟，空闲 >1h 剔除）
        tokio::spawn(middleware::live_metrics::run_cleanup_loop(
            shutdown_rx.clone(),
        )),
        // 3b. 看板缓存 TTL 清理（每 5 分钟，条目 >30min 剔除）
        tokio::spawn(api::dashboard::run_dashboard_cache_cleanup_loop(
            state.clone(),
            shutdown_rx.clone(),
        )),
        // 3c. 监听蓝绿新槽位 ALTER TABLE 变更广播，实时淘汰老连接防止 SELECT * 触发 cached plan 报错
        tokio::spawn(crate::db::watch_schema_changes(
            state.db.pool.clone(),
            shutdown_rx.clone(),
        )),
    ];

    // 单例后台任务（扫库 / 定时 / 启动恢复）：蓝绿热更新时只允许一个进程运行。
    // WORKERS_STANDBY=1：先提供 HTTP，后台竞选 leader 锁，旧进程退出后由新进程接管；
    // 未设置：与历史行为一致，启动即运行。
    if workers_standby_enabled() {
        bg_handles.push(tokio::spawn(run_singleton_workers_as_leader(
            state.clone(),
            shutdown_rx.clone(),
        )));
    } else {
        bg_handles.extend(start_singleton_workers(state.clone(), shutdown_rx.clone()));
    }

    bg_handles
}

/// 启动所有单例后台任务：扫库轮询、定时任务、启动恢复与一次性回填。
/// 蓝绿并存期间同一时刻只能有一个进程运行这些任务（尤其 `recover_interrupted_logs`
/// 会退还"处理中"日志的预扣费，旧实例仍在处理请求时运行会造成误退款）。
/// 进程内存聚合类任务（计费管道、配额刷盘、指标与缓存清理）不在此列，各进程独立运行。
pub(super) fn start_singleton_workers(
    state: Arc<AppState>,
    shutdown_rx: watch::Receiver<bool>,
) -> Vec<JoinHandle<()>> {
    let mut bg_handles: Vec<JoinHandle<()>> = Vec::new();

    // ── 1. 启动阶段一次性恢复、历史回填与资产自检 ──

    // 启动时恢复：处理上次中断遗留的"处理中"日志，退还预扣费（并发异步恢复，不阻塞端口监听）
    tokio::spawn(relay::proxy::recover_interrupted_logs(state.clone()));

    // 创作中心2026示例图：启动时若存储里还没有，用项目内置图写入固定路径
    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(tokio::spawn(
        api::plugins::playground_2026::ensure_demo_image_on_startup(state.clone()),
    ));

    // 创作中心2026历史 Base64 资产清洗：服务启动 3 秒后主动触发一次快速迁移，避免首次访问等待 60 秒轮询
    #[cfg(feature = "commercial_plugins")]
    {
        let s = state.clone();
        bg_handles.push(tokio::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
            api::plugins::playground_2026::migrate_legacy_base64_assets(&s).await;
        }));
    }

    // 启动时检查站点图标文件完整性，缺失则自动恢复（一次性任务）
    #[cfg(feature = "plugin_site_icons")]
    bg_handles.push(tokio::spawn(
        api::plugins::site_icons::auto_recover_on_startup(state.clone()),
    ));

    // 启动时在后台静默执行历史数据回填与自检（一次性任务）
    {
        let s = state.clone();
        bg_handles.push(tokio::spawn(async move {
            // 稍稍休眠几秒，给应用服务器充分启动的时间，再开始历史回填与自检
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            // 历史明文令牌与上游凭证加密回填：必须在获得 Leader 锁（蓝绿旧槽位已退出）后执行，
            // 防止旧槽位在切流排空期间读到新槽位写入的密文/哈希触发 401
            crate::auth::token_crypto::backfill_plaintext_api_tokens(&s.db, &s.config.jwt_secret)
                .await;
            crate::auth::token_crypto::migrate_fallback_encrypted_api_tokens(&s.db).await;
            crate::auth::totp::migrate_fallback_totp_secrets(&s.db).await;
            #[cfg(feature = "commercial_plugins")]
            crate::api::plugins::api_hosting::security::migrate_fallback_hosting_secrets(&s.db)
                .await;
            crate::auth::upstream_crypto::backfill_plaintext_upstream_secrets(&s.db).await;
            if let Err(e) = relay::usage_stats::backfill_usage_daily_stats_on_startup(&s).await {
                tracing::warn!(
                    "❌ [StartupBackfill] 启动初始化使用量每日统计表失败: {:?}",
                    e
                );
            }
            // 启动自检：清理已过期的对象存储临时文件与记录
            relay::tos_persist::cleanup_expired_files(&s).await;
            // 启动自检：将因服务重启中断的 TKEAPI 源站镜像异步任务标记为中断，避免页面长期卡在运行态
            api::plugins::tkeapi_model_source::recover_stale_mirror_jobs_on_startup(&s.db).await;
            // 启动自检：若模型广场价格历史已到期或首次尚未收录基准定价，则执行一次巡检记录
            api::plugins::run_price_history_check_tick(s.clone()).await;
            // 启动自检：对齐上游预设额度耗尽与周期刷新后的绑定渠道分组启停态
            relay::channel_quota::patrol_all_config_quota_bindings(s).await;
        }));
    }

    // ── 2. 常驻队列与状态轮询 Worker ──

    // 后台异步任务轮询器（周期见 RelaySettings.poll_tick_secs，缓存；检查未结算视频/图片任务）
    bg_handles.push(relay::task::start(state.clone(), shutdown_rx.clone()));
    // API接口托管路由 T+N 冻结积分定时解冻 Worker（每 5 分钟批量原子解冻）
    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(tokio::spawn(
        api::plugins::api_hosting::settlement::run_unfreeze_loop(
            state.clone(),
            shutdown_rx.clone(),
        ),
    ));
    #[cfg(all(feature = "commercial_plugins", plugin_pay, plugin_payment))]
    bg_handles.push(tokio::spawn(api::plugins::merchant_pay::work(state.clone(), shutdown_rx.clone())));
    // 在线充值订单掉单补偿与超期关闭轮询 Worker
    bg_handles.push(api::plugins::pay::reconcile::start_order_reconcile_worker(
        state.clone(),
        shutdown_rx.clone(),
    ));
    // ComfyUI 提交 worker：accept 后 admit→审图→/prompt；notify + 5s 扫库；随进程 shutdown 退出
    #[cfg(feature = "plugin_comfyui")]
    bg_handles.push(api::plugins::comfyui_bridge::start_submit_worker(
        state.clone(),
        shutdown_rx.clone(),
    ));

    // ── 3. 固定周期（60s / 600s）巡检与同步任务 ──

    // 上游渠道分组倍率自动同步巡检（每 60 秒）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "UpstreamRateSync",
        api::channel_configs::run_upstream_rate_sync_tick,
    ));

    // 上游渠道预设额度耗尽与周期重置自动联动巡检（每 60 秒：跨日/周/月及自定义冷却到期后自动恢复绑定的渠道分组与 HA 子渠）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "ConfigQuotaSync",
        relay::channel_quota::patrol_all_config_quota_bindings,
    ));

    // 多币种实时汇率定时刷新巡检（每 60 秒）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "FxRateRefresh",
        services::fx_rates::run_refresh_tick,
    ));

    // 跨站数据自动同步巡检（每 60 秒）
    #[cfg(feature = "plugin_data_sync")]
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "DataSyncAuto",
        api::plugins::data_sync::run_auto_sync_tick,
    ));

    // Existing merchant profit events must continue settling even after the plugin is disabled.
    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        10,
        "MerchantProfitSettlement",
        |s| async move {
            api::plugins::merchant_center::profits::consumer::run_tick(s).await;
        },
    ));

    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(spawn_cron_task(state.clone(), shutdown_rx.clone(), 60, "MerchantReportSnapshotCleanup", |s| async move {
        if let Err(error) = api::plugins::merchant_center::report_snapshot::purge_expired(&s.db.pool).await {
            tracing::warn!("收益快照清理失败: {}", error);
        }
    }));

    // TKEAPI 模型源定时巡检与防亏护栏（每 60 秒）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "TkeapiModelSourcePatrol",
        api::plugins::tkeapi_model_source::run_auto_patrol_tick,
    ));

    // 孤儿日志清理定时任务（每 10 分钟检查 status_code=0 超过 1 小时的日志）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        600,
        "OrphanLogsCleanup",
        |s| async move {
            relay::proxy::cleanup_orphan_pending_logs(&s).await;
        },
    ));

    // 营销卡券：面值到期与临时会员等级回退（每 60 秒）
    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "CouponMembershipExpiry",
        |s| async move {
            crate::api::plugins::marketing_membership::billing::run_expiry_tick(&s).await;
        },
    ));

    // 营销通知置顶/弹窗/上架到期自动关闭 & 受邀注册专属等级到期回退 & 超 30 天未调用令牌自动关闭（每 60 秒）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "AnnouncementExpiry",
        |s| async move {
            if let Err(e) = api::announcements::apply_announcement_expiries(&s).await {
                tracing::warn!("❌ [CronAnnouncementExpiry] 通知有效期处理失败: {:?}", e);
            }
            api::user_levels::expire_invite_target_levels(&s).await;
            api::tokens::disable_idle_api_tokens(&s).await;
        },
    ));

    // 机器人定时账单消耗汇总推送（每日/每周/每月，每 60 秒按各平台设定时间巡检）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "BillingDigestNotify",
        services::notification::run_billing_digest_tick,
    ));

    // 模型广场价格变动定时巡检（每 60 秒检查是否到达配置的记录周期，默认每 12 小时对比记录一次价格变动）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "ModelPriceHistorySync",
        api::plugins::run_price_history_check_tick,
    ));

    // 模型广场可用度 5 分钟分时增量汇总（每 60 秒；功能关闭时直接 O(1) 跳过）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "ModelAvailabilitySync",
        api::plugins::run_availability_sync_tick,
    ));

    // 创作中心画布中断节点自动恢复与 3 分钟过期失败记录清理（每 60 秒）
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "PlaygroundCleanup",
        |s| async move {
            api::plugins::playground::cleanup_stale_playground_nodes(&s).await;
            #[cfg(feature = "commercial_plugins")]
            {
                api::plugins::playground_2026::cleanup_stale_playground_2026_nodes(&s).await;
                api::plugins::playground_2026::cleanup_failed_playground_2026_assets(&s).await;
                api::plugins::playground_2026::cleanup_expired_playground_2026_scratch(&s).await;
                api::plugins::playground_2026::cleanup_expired_temp_storage_assets(&s).await;
                api::plugins::playground_2026::cleanup_disbanded_team_playground_2026_content(&s)
                    .await;
                api::plugins::playground_2026::migrate_legacy_base64_assets(&s).await;
            }
        },
    ));

    // 火山方舟视频监控：同步视频列表 + 分账账单 + 超额熔断（每 1 分钟）
    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        60,
        "VolcArkMonitorSync",
        |s| async move {
            if let Err(e) = api::plugins::volc_ark_monitor::service::run_sync(s).await {
                tracing::warn!("❌ [CronArkMonitor] 火山方舟视频监控同步失败: {:?}", e);
            }
        },
    ));

    // 素材库超时未确认直传占位（>15 分钟）与 deleting 孤儿对象高频回收（每 10 分钟）
    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(spawn_cron_task(
        state.clone(),
        shutdown_rx.clone(),
        600,
        "FileLibraryUploadCleanup",
        |s| async move {
            api::plugins::file_library::cleanup_stale_uploads_and_deletes(&s).await;
        },
    ));

    // ── 4. 基于站点时区的每日凌晨错峰维护任务（全局互斥串行执行） ──

    // 5a. 每日用量增量统计任务（错峰执行，默认 01:00；若当日 00:02 账单推送已同步近 3 天则跳过重复扫表）
    bg_handles.push(spawn_daily_scheduled_task(
        state.clone(),
        shutdown_rx.clone(),
        "DailyStatsSync",
        models::LogCleanupSettings::safe_daily_stats_hm,
        |s, _| async move {
            let _ = relay::usage_stats::sync_daily_stats(&s).await;
        },
    ));

    // 5b. 日志大字段清理定时任务（错峰执行，默认 02:30）
    bg_handles.push(spawn_daily_scheduled_task(
        state.clone(),
        shutdown_rx.clone(),
        "LogContentCleanup",
        models::LogCleanupSettings::safe_clean_hm,
        |s, cfg| async move {
            cleanup_log_content(&s, cfg.log_retention_days, cfg.log_row_retention_days).await;
        },
    ));

    // 5c. 日志行冷归档定时任务（错峰执行，默认 03:30）
    bg_handles.push(spawn_daily_scheduled_task(
        state.clone(),
        shutdown_rx.clone(),
        "LogRowArchive",
        models::LogCleanupSettings::safe_archive_hm,
        |s, cfg| async move {
            archive_old_logs(&s, cfg.log_row_retention_days).await;
        },
    ));

    // 5d. 超期错误日志清理定时任务（错峰执行，默认 04:00）
    bg_handles.push(spawn_daily_scheduled_task(
        state.clone(),
        shutdown_rx.clone(),
        "ErrorLogsCleanup",
        models::LogCleanupSettings::safe_error_clean_hm,
        |s, cfg| async move {
            cleanup_error_logs_after_sync(&s, cfg.error_log_retention_days, cfg.log_row_retention_days).await;
        },
    ));

    // 5e. 临时存储与插件日志清理定时任务（错峰执行，默认 04:30）
    bg_handles.push(spawn_daily_scheduled_task(
        state.clone(),
        shutdown_rx.clone(),
        "StorageAndPluginCleanup",
        models::LogCleanupSettings::safe_storage_clean_hm,
        |s, _| async move {
            cleanup_storage_and_plugin_logs(&s).await;
        },
    ));

    #[cfg(feature = "commercial_plugins")]
    bg_handles.push(api::plugins::volc_ark_monitor::start_automatic_observations(state.clone(), shutdown_rx.clone()));

    bg_handles
}
