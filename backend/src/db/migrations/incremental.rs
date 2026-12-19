/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 拆分后新增迁移只追加到本文件末尾。
//! 历史迁移已归档沉淀至 ledger/ 模块（01_ ~ 20_）。
//! 合并其他分支冲突时：严禁 Accept Both/Theirs 恢复已归档历史迁移；仅保留本文件并运行
//! `python3 scripts/port_legacy_migrations.py --from-incremental <对方incremental.rs>` 提取对方新增块追加至末尾，
//! 再执行 `--check-duplicates` 校验 0 重复。
//! 系统更新不得改写 `plugins.is_enabled`、MediaKit 预置模型 `is_active`，以及站点基础设置全部 Tab 对应键（`site_settings`、`login_settings`、`registration_settings`、`agreement_settings`、`menu_config_settings`、`relay_settings`）中管理员已配置/修改过的内容；仅允许在键缺失时 `ON CONFLICT DO NOTHING` 初始化默认值，或清理已删除的失效路由键。
//! 新插件只 `INSERT ... ON CONFLICT (name) DO NOTHING`。

use sqlx::PgPool;
use std::collections::HashSet;

#[allow(unused_imports)]
use crate::db::migrations::{once_heavy_migration, once_migration, run_once_helper};

pub async fn run(pool: &PgPool, done: &mut HashSet<String>, new_docs_table: bool) -> anyhow::Result<()> {
    // 拆分后最新迁移追加入口（单表轻量增量在此追加）
    // ── 上游渠道配置分组倍率同步模式：apply=应用上游倍率（默认），display=展示上游倍率（仅展示不改渠道倍率）──
    once_migration!(
        pool,
        done,
        "channel_configs_upstream_sync_mode_v1",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS upstream_sync_mode TEXT NOT NULL DEFAULT 'apply'",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS upstream_synced_rate DOUBLE PRECISION",
        "COMMENT ON COLUMN channel_configs.upstream_sync_mode IS '上游倍率同步模式：apply=应用上游倍率，display=展示上游倍率（仅展示不覆盖渠道倍率）'",
        "COMMENT ON COLUMN channel_configs.upstream_synced_rate IS '最近一次同步计算得到的上游参考倍率（含币种换算与叠加增量）'"
    );

    // ── API接口托管路由（api_hosting）用户增强插件：多账号自用路由、供站竞价/许可价与 1:1 积分冻结结算 ──
    once_migration!(
        pool,
        done,
        "api_hosting_plugin_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab)
           VALUES (
               'api_hosting',
               'API接口托管路由',
               '用户绑定自有上游密钥与网址组建个人智能路由（支持自用与供站变现），按官方基准价折扣结算 1:1 托管积分，管理员可将用户供给编入高可用渠道组',
               0,
               '[]',
               'user',
               0,
               0,
               '接口托管',
               ''
           )
           ON CONFLICT (name) DO NOTHING"#,
        r#"CREATE TABLE IF NOT EXISTS hosting_accounts (
            id BIGSERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            name TEXT NOT NULL,
            provider_type TEXT NOT NULL DEFAULT 'openai',
            base_url TEXT NOT NULL,
            api_key_enc TEXT NOT NULL,
            api_key_mask TEXT NOT NULL DEFAULT '',
            status BIGINT NOT NULL DEFAULT 1,
            allow_site_supply BIGINT NOT NULL DEFAULT 0,
            audit_status BIGINT NOT NULL DEFAULT 0,
            audit_remark TEXT NOT NULL DEFAULT '',
            supply_quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1,
            supply_quota_used DOUBLE PRECISION NOT NULL DEFAULT 0,
            daily_supply_limit DOUBLE PRECISION NOT NULL DEFAULT -1,
            daily_supply_used DOUBLE PRECISION NOT NULL DEFAULT 0,
            weekly_supply_limit DOUBLE PRECISION NOT NULL DEFAULT -1,
            weekly_supply_used DOUBLE PRECISION NOT NULL DEFAULT 0,
            monthly_supply_limit DOUBLE PRECISION NOT NULL DEFAULT -1,
            monthly_supply_used DOUBLE PRECISION NOT NULL DEFAULT 0,
            last_reset_day TEXT NOT NULL DEFAULT '',
            last_reset_week TEXT NOT NULL DEFAULT '',
            last_reset_month TEXT NOT NULL DEFAULT '',
            max_rpm BIGINT NOT NULL DEFAULT 0,
            channel_config_id BIGINT NULL,
            hard_melt_count BIGINT NOT NULL DEFAULT 0,
            last_test_ok BIGINT NOT NULL DEFAULT 0,
            last_test_latency_ms BIGINT NOT NULL DEFAULT 0,
            last_tested_at TIMESTAMPTZ NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_hosting_accounts_user_id ON hosting_accounts (user_id)",
        "CREATE INDEX IF NOT EXISTS idx_hosting_accounts_supply_audit ON hosting_accounts (allow_site_supply, audit_status, status)",
        "CREATE INDEX IF NOT EXISTS idx_hosting_accounts_cfg_id ON hosting_accounts (channel_config_id) WHERE channel_config_id IS NOT NULL",
        r#"CREATE TABLE IF NOT EXISTS hosting_account_models (
            id BIGSERIAL PRIMARY KEY,
            account_id BIGINT NOT NULL REFERENCES hosting_accounts(id) ON DELETE CASCADE,
            model_mid TEXT NOT NULL,
            model_id TEXT NOT NULL,
            upstream_model_id TEXT NOT NULL DEFAULT '',
            self_enabled BIGINT NOT NULL DEFAULT 1,
            supply_enabled BIGINT NOT NULL DEFAULT 0,
            pricing_mode TEXT NOT NULL DEFAULT 'bid',
            bid_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0,
            approved_discount DOUBLE PRECISION NULL,
            pending_discount DOUBLE PRECISION NULL,
            audit_status BIGINT NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (account_id, model_mid)
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_hosting_acc_models_model ON hosting_account_models (model_id, supply_enabled, audit_status)",
        r#"CREATE TABLE IF NOT EXISTS hosting_routes (
            id BIGSERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            name TEXT NOT NULL,
            strategy TEXT NOT NULL DEFAULT 'priority_weight',
            max_retries BIGINT NOT NULL DEFAULT 2,
            status BIGINT NOT NULL DEFAULT 1,
            is_default BIGINT NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_hosting_routes_user ON hosting_routes (user_id, status)",
        r#"CREATE TABLE IF NOT EXISTS hosting_route_nodes (
            id BIGSERIAL PRIMARY KEY,
            route_id BIGINT NOT NULL REFERENCES hosting_routes(id) ON DELETE CASCADE,
            account_id BIGINT NOT NULL REFERENCES hosting_accounts(id) ON DELETE CASCADE,
            priority BIGINT NOT NULL DEFAULT 0,
            weight BIGINT NOT NULL DEFAULT 10,
            status BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (route_id, account_id)
        )"#,
        r#"CREATE TABLE IF NOT EXISTS hosting_model_policies (
            id BIGSERIAL PRIMARY KEY,
            model_mid TEXT NOT NULL UNIQUE,
            allow_supply BIGINT NOT NULL DEFAULT 0,
            pricing_mode TEXT NOT NULL DEFAULT 'bid',
            max_supply_discount DOUBLE PRECISION NOT NULL DEFAULT 0.8,
            fixed_supply_discount DOUBLE PRECISION NOT NULL DEFAULT 0.6,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE TABLE IF NOT EXISTS hosting_wallets (
            user_id TEXT PRIMARY KEY,
            available_points DOUBLE PRECISION NOT NULL DEFAULT 0,
            frozen_points DOUBLE PRECISION NOT NULL DEFAULT 0,
            total_earned DOUBLE PRECISION NOT NULL DEFAULT 0,
            total_transferred DOUBLE PRECISION NOT NULL DEFAULT 0,
            total_revoked DOUBLE PRECISION NOT NULL DEFAULT 0,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE TABLE IF NOT EXISTS hosting_point_ledger (
            id BIGSERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            log_id BIGINT NULL UNIQUE,
            account_id BIGINT NULL,
            model_id TEXT NOT NULL DEFAULT '',
            entry_type TEXT NOT NULL,
            official_base_cost DOUBLE PRECISION NOT NULL DEFAULT 0,
            supply_discount DOUBLE PRECISION NOT NULL DEFAULT 0,
            caller_paid_cost DOUBLE PRECISION NOT NULL DEFAULT 0,
            points_delta DOUBLE PRECISION NOT NULL,
            status BIGINT NOT NULL DEFAULT 1,
            unfreeze_at TIMESTAMPTZ NULL,
            remark TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_hosting_ledger_user_created ON hosting_point_ledger (user_id, created_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_hosting_ledger_unfreeze ON hosting_point_ledger (status, unfreeze_at) WHERE status = 0",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS hosting_account_id BIGINT NULL",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS hosting_owner_uid TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS hosting_route_mode BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS hosting_route_id BIGINT NULL",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS hosting_mode TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS hosting_account_id BIGINT NULL",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS hosting_provider_uid TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS hosting_locked_discount DOUBLE PRECISION NULL",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS hosting_settle_points DOUBLE PRECISION NOT NULL DEFAULT 0.0"
    );

    // 冷表与热表列保持一致：logs_archive 后台串行补齐 5 个接口托管列，归档不再丢托管归属、锁价与积分溯源。
    once_heavy_migration!(
        pool,
        done,
        "logs_archive_api_hosting_v1",
        r#"DO $$ BEGIN
            IF EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'logs_archive')
               AND NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'logs_archive'::regclass AND attname = 'hosting_mode' AND NOT attisdropped) THEN
                ALTER TABLE logs_archive
                    ADD COLUMN IF NOT EXISTS hosting_mode TEXT NOT NULL DEFAULT '',
                    ADD COLUMN IF NOT EXISTS hosting_account_id BIGINT NULL,
                    ADD COLUMN IF NOT EXISTS hosting_provider_uid TEXT NOT NULL DEFAULT '',
                    ADD COLUMN IF NOT EXISTS hosting_locked_discount DOUBLE PRECISION NULL,
                    ADD COLUMN IF NOT EXISTS hosting_settle_points DOUBLE PRECISION NOT NULL DEFAULT 0.0;
            END IF;
        END $$;"#
    );


    // ported: site_cluster_plugin_v1
    once_migration!(
            pool,
            done,
            "site_cluster_plugin_v1",
            r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
            VALUES (
                'site_cluster',
                '站点集群',
                '多台部署之间汇总用量。每台都提供同一份数据。主站查看本站和已登记子站；子站只把本站数据交给主站。',
                0,
                'admin',
                'system_builtin',
                0,
                0,
                '站点集群',
                'cluster',
                CURRENT_TIMESTAMP,
                CURRENT_TIMESTAMP
            )
            ON CONFLICT (name) DO UPDATE SET
                category = 'system_builtin',
                allowed_levels = 'admin',
                title = EXCLUDED.title,
                description = EXCLUDED.description;"#
        );

    // 可灵扩展接口：注册插件、建关联/音色/主体/日志表及索引，并清理旧版遗留表与计费规则
    once_migration!(
        pool,
        done,
        "kling_extension_apis_v3",
        r#"UPDATE plugins SET name = 'kling_extension_apis'
           WHERE name = 'model_companion_apis'
             AND NOT EXISTS (SELECT 1 FROM plugins WHERE name = 'kling_extension_apis')"#,
        r#"DELETE FROM plugins WHERE name = 'model_companion_apis'"#,
        r#"UPDATE admin_groups
           SET permissions = REPLACE(permissions, 'plugin:model_companion_apis', 'plugin:kling_extension_apis')
           WHERE permissions LIKE '%plugin:model_companion_apis%'"#,
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
           VALUES (
               'kling_extension_apis',
               '可灵扩展接口',
               '独立转发可灵主体与音色等扩展接口，按渠道关联分配随机短路径并记录调用日志。',
               0,
               'all',
               'system',
               1,
               0,
               '可灵扩展接口',
               'bindings',
               CURRENT_TIMESTAMP,
               CURRENT_TIMESTAMP
           )
           ON CONFLICT (name) DO UPDATE SET
               title = EXCLUDED.title,
               description = EXCLUDED.description,
               admin_menu_title = EXCLUDED.admin_menu_title,
               admin_menu_default_tab = EXCLUDED.admin_menu_default_tab"#,
        r#"CREATE TABLE IF NOT EXISTS kling_extension_bindings (
               id BIGSERIAL PRIMARY KEY,
               rid TEXT NOT NULL UNIQUE,
               name TEXT NOT NULL DEFAULT '',
               channel_config_id BIGINT NOT NULL,
               protocol TEXT NOT NULL DEFAULT 'tencent_vod',
               is_active BIGINT NOT NULL DEFAULT 1,
               remark TEXT NOT NULL DEFAULT '',
               created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
               updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_bindings_config ON kling_extension_bindings (channel_config_id)",
        r#"CREATE TABLE IF NOT EXISTS kling_extension_voices (
               id BIGSERIAL PRIMARY KEY,
               binding_id BIGINT NOT NULL,
               user_id TEXT NOT NULL,
               task_id TEXT NOT NULL,
               external_id TEXT NOT NULL DEFAULT '',
               voice_id TEXT NOT NULL DEFAULT '',
               voice_name TEXT NOT NULL DEFAULT '',
               callback_url TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT 'processing',
               payer_user_id TEXT NOT NULL DEFAULT '',
               billed_log_id BIGINT NOT NULL DEFAULT 0,
               billed_cost DOUBLE PRECISION NOT NULL DEFAULT 0.0,
               billed_gift DOUBLE PRECISION NOT NULL DEFAULT 0.0,
               billed_status BIGINT NOT NULL DEFAULT 0,
               created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_kling_extension_voices_task ON kling_extension_voices (binding_id, task_id)",
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_voices_user ON kling_extension_voices (binding_id, user_id, id DESC)",
        r#"CREATE TABLE IF NOT EXISTS kling_extension_elements (
               id BIGSERIAL PRIMARY KEY,
               binding_id BIGINT NOT NULL,
               user_id TEXT NOT NULL,
               task_id TEXT NOT NULL,
               external_id TEXT NOT NULL DEFAULT '',
               element_id TEXT NOT NULL DEFAULT '',
               element_name TEXT NOT NULL DEFAULT '',
               element_description TEXT NOT NULL DEFAULT '',
               element_info TEXT NOT NULL DEFAULT '',
               callback_url TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT 'processing',
               created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_kling_extension_elements_task ON kling_extension_elements (binding_id, task_id)",
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_elements_user ON kling_extension_elements (binding_id, user_id, id DESC)",
        r#"CREATE TABLE IF NOT EXISTS kling_extension_logs (
               id BIGSERIAL PRIMARY KEY,
               binding_id BIGINT NOT NULL DEFAULT 0,
               rid TEXT NOT NULL DEFAULT '',
               protocol TEXT NOT NULL DEFAULT '',
               user_id TEXT NOT NULL DEFAULT '',
               token_id BIGINT NOT NULL DEFAULT 0,
               is_probe BIGINT NOT NULL DEFAULT 0,
               method TEXT NOT NULL DEFAULT '',
               endpoint TEXT NOT NULL DEFAULT '',
               action_title TEXT NOT NULL DEFAULT '',
               task_id TEXT NOT NULL DEFAULT '',
               resource_id TEXT NOT NULL DEFAULT '',
               status_code BIGINT NOT NULL DEFAULT 200,
               latency_ms BIGINT NOT NULL DEFAULT 0,
               cost DOUBLE PRECISION NOT NULL DEFAULT 0.0,
               gift_deduct DOUBLE PRECISION NOT NULL DEFAULT 0.0,
               billing_note TEXT NOT NULL DEFAULT '',
               request_body TEXT NOT NULL DEFAULT '',
               response_body TEXT NOT NULL DEFAULT '',
               error_message TEXT NOT NULL DEFAULT '',
               created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_logs_created ON kling_extension_logs (created_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_logs_binding ON kling_extension_logs (binding_id, created_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_logs_user ON kling_extension_logs (user_id, created_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_logs_task ON kling_extension_logs (binding_id, task_id) WHERE task_id <> ''",
        "CREATE INDEX IF NOT EXISTS idx_kling_extension_logs_resource ON kling_extension_logs (binding_id, resource_id) WHERE resource_id <> ''",
        "DROP TABLE IF EXISTS model_companion_holds",
        "DROP TABLE IF EXISTS model_companion_voices",
        "DELETE FROM billing_rules WHERE pid = '68051' AND name = '可灵音色定制' AND is_system = 1",
        "DELETE FROM plugin_configs WHERE plugin_name IN ('model_companion_apis', 'kling_extension_apis') AND config_key IN ('kling_billing_map', 'kling_adapter_bindings', 'kling_model_id')"
    );

    // 清理早期遗留且已无任何业务引用的 upstreams 表（能力已由 channel_configs 体系替代）
    once_migration!(
        pool,
        done,
        "drop_unused_upstreams_table_v1",
        "DROP TABLE IF EXISTS upstreams"
    );

    // ── 移动端APP管理插件归类调整为系统内置（system_builtin）──
    #[cfg(feature = "commercial_plugins")]
    once_migration!(
        pool,
        done,
        "mobile_app_category_system_builtin_v1",
        r#"UPDATE plugins
           SET category = 'system_builtin',
               allowed_levels = CASE WHEN category = 'user' THEN 'all' ELSE allowed_levels END,
               updated_at = CURRENT_TIMESTAMP
           WHERE name = 'mobile_app'"#
    );

    // ── PWA 应用管理内置插件（商业版门控；开源版清理历史残留元数据与配置）──
    #[cfg(feature = "commercial_plugins")]
    once_migration!(
        pool,
        done,
        "pwa_app_plugin_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
        VALUES (
            'pwa_app',
            'PWA应用管理',
            '配置渐进式 Web 应用（PWA）安装清单基础信息、主题色、启动路径与合规应用图标。',
            1,
            'admin',
            'system_builtin',
            0,
            0,
            'PWA应用管理',
            'pwa_config',
            CURRENT_TIMESTAMP,
            CURRENT_TIMESTAMP
        )
        ON CONFLICT (name) DO UPDATE SET
            category = 'system_builtin',
            allowed_levels = 'admin',
            title = EXCLUDED.title,
            description = EXCLUDED.description;"#
    );
    #[cfg(not(feature = "commercial_plugins"))]
    once_migration!(
        pool,
        done,
        "strip_pwa_app_os_v1",
        "DELETE FROM plugin_configs WHERE plugin_name = 'pwa_app'",
        "DELETE FROM plugins WHERE name = 'pwa_app'"
    );

    // ── MCP 服务插件归类调整为用户增强插件（user）──
    once_migration!(
        pool,
        done,
        "mcp_service_category_user_v1",
        r#"UPDATE plugins
           SET category = 'user',
               allowed_levels = CASE
                   WHEN allowed_levels = 'admin' OR BTRIM(COALESCE(allowed_levels, '')) = '' THEN 'all'
                   ELSE allowed_levels
               END,
               updated_at = CURRENT_TIMESTAMP
           WHERE name = 'mcp_service'"#
    );

    // 商户中心基础数据；未创建商户时不改变现有用户与计费行为。
    once_migration!(
        pool,
        done,
        "merchant_center_schema_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_merchants (
            id BIGSERIAL PRIMARY KEY,
            owner_user_id TEXT NOT NULL UNIQUE REFERENCES users(id),
            code TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            status BIGINT NOT NULL DEFAULT 0,
            cost_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0,
            site_name TEXT NOT NULL DEFAULT '',
            logo_url TEXT NOT NULL DEFAULT '',
            favicon_url TEXT NOT NULL DEFAULT '',
            site_description TEXT NOT NULL DEFAULT '',
            footer_text TEXT NOT NULL DEFAULT '',
            contact_json TEXT NOT NULL DEFAULT '{}',
            profit_pending DOUBLE PRECISION NOT NULL DEFAULT 0,
            profit_available DOUBLE PRECISION NOT NULL DEFAULT 0,
            profit_withdrawn DOUBLE PRECISION NOT NULL DEFAULT 0,
            apply_note TEXT NOT NULL DEFAULT '',
            admin_remark TEXT NOT NULL DEFAULT '',
            reviewed_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_domains (
            id BIGSERIAL PRIMARY KEY,
            merchant_id BIGINT NOT NULL REFERENCES mc_merchants(id),
            domain TEXT NOT NULL UNIQUE,
            verify_token TEXT NOT NULL,
            status BIGINT NOT NULL DEFAULT 0,
            verified_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_pool_models (
            model_mid TEXT PRIMARY KEY,
            is_enabled BIGINT NOT NULL DEFAULT 0,
            min_ratio DOUBLE PRECISION NOT NULL DEFAULT 1.0,
            max_ratio DOUBLE PRECISION NOT NULL DEFAULT 10.0,
            default_ratio DOUBLE PRECISION NOT NULL DEFAULT 1.2,
            sort_order BIGINT NOT NULL DEFAULT 0,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_merchant_models (
            id BIGSERIAL PRIMARY KEY,
            merchant_id BIGINT NOT NULL REFERENCES mc_merchants(id),
            model_mid TEXT NOT NULL REFERENCES mc_pool_models(model_mid),
            ratio DOUBLE PRECISION NOT NULL,
            is_listed BIGINT NOT NULL DEFAULT 0,
            sort_order BIGINT NOT NULL DEFAULT 0,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (merchant_id, model_mid)
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_profit_daily (
            id BIGSERIAL PRIMARY KEY,
            merchant_id BIGINT NOT NULL REFERENCES mc_merchants(id),
            stat_date DATE NOT NULL,
            model_mid TEXT NOT NULL,
            calls BIGINT NOT NULL DEFAULT 0,
            charge DOUBLE PRECISION NOT NULL DEFAULT 0,
            base_cost DOUBLE PRECISION NOT NULL DEFAULT 0,
            profit DOUBLE PRECISION NOT NULL DEFAULT 0,
            released BIGINT NOT NULL DEFAULT 0,
            UNIQUE (merchant_id, stat_date, model_mid)
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_withdrawals (
            id BIGSERIAL PRIMARY KEY,
            merchant_id BIGINT NOT NULL REFERENCES mc_merchants(id),
            amount DOUBLE PRECISION NOT NULL,
            status BIGINT NOT NULL DEFAULT 0,
            account_info TEXT NOT NULL,
            admin_remark TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            processed_at TIMESTAMPTZ
        )"#,
        "ALTER SEQUENCE mc_merchants_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "ALTER SEQUENCE mc_domains_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "ALTER SEQUENCE mc_merchant_models_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "ALTER SEQUENCE mc_profit_daily_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "ALTER SEQUENCE mc_withdrawals_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS merchant_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS merchant_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS merchant_base_cost DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS merchant_profit DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS merchant_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS merchant_base_cost DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS merchant_profit DOUBLE PRECISION NOT NULL DEFAULT 0"
    );
    once_heavy_migration!(
        pool,
        done,
        "merchant_center_indexes_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_users_merchant_id ON users (merchant_id) WHERE merchant_id > 0",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_merchant_created ON logs (merchant_id, created_at) WHERE merchant_id > 0"
    );

    // 每次终态变化单独记账，消费者在同一事务中处理并标记，允许迟到和退款冲回。
    once_migration!(
        pool,
        done,
        "merchant_profit_events_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_profit_events (
            id BIGSERIAL PRIMARY KEY,
            merchant_id BIGINT NOT NULL REFERENCES mc_merchants(id),
            source_log_id BIGINT NOT NULL,
            state_version BIGINT NOT NULL,
            model_mid TEXT NOT NULL,
            charge DOUBLE PRECISION NOT NULL,
            base_cost DOUBLE PRECISION NOT NULL,
            profit DOUBLE PRECISION NOT NULL,
            occurred_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            processed_at TIMESTAMPTZ,
            UNIQUE (source_log_id, state_version)
        )"#,
        "ALTER SEQUENCE mc_profit_events_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "ALTER TABLE mc_merchants ADD COLUMN IF NOT EXISTS profit_debt DOUBLE PRECISION NOT NULL DEFAULT 0"
    );
    once_heavy_migration!(
        pool,
        done,
        "merchant_profit_events_pending_index_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_profit_events_pending ON mc_profit_events (id) WHERE processed_at IS NULL"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_task_review_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_task_review (
            id BIGSERIAL PRIMARY KEY,
            binding_id BIGINT NOT NULL,
            account_id BIGINT NOT NULL,
            endpoint_id TEXT NOT NULL,
            task_id TEXT NOT NULL,
            model TEXT NOT NULL,
            task_status TEXT NOT NULL,
            split_amount DOUBLE PRECISION NOT NULL,
            is_estimated BOOLEAN NOT NULL,
            task_created_time TEXT NOT NULL,
            total_tokens BIGINT NOT NULL,
            merchant_id BIGINT NOT NULL,
            user_id TEXT NOT NULL,
            reason TEXT NOT NULL,
            reviewed_by TEXT,
            review_note TEXT,
            reviewed_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (binding_id, merchant_id, user_id, task_id)
        )"#,
        "ALTER SEQUENCE mc_ark_task_review_id_seq AS BIGINT MAXVALUE 9223372036854775807"
    );
    once_heavy_migration!(
        pool,
        done,
        "merchant_ark_task_review_lookup_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_ark_video_tasks_account_endpoint_id ON ark_video_tasks (account_id, endpoint_id, id)"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_review_snapshot_v1",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS pricing_snapshot JSONB",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS snapshot_observed_at TIMESTAMPTZ",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS snapshot_reason TEXT"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_binding_history_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_binding_history (
            id BIGSERIAL PRIMARY KEY,
            binding_id BIGINT NOT NULL,
            event_type TEXT NOT NULL,
            observed_at TIMESTAMPTZ NOT NULL,
            old_account_id BIGINT,
            old_endpoint_id TEXT,
            old_user_uid TEXT,
            new_account_id BIGINT,
            new_endpoint_id TEXT,
            new_user_uid TEXT
        )"#,
        "ALTER SEQUENCE mc_ark_binding_history_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        r#"CREATE OR REPLACE FUNCTION mc_ark_capture_binding_history() RETURNS trigger AS $$
        BEGIN
            IF TG_OP = 'UPDATE' AND OLD.account_id IS NOT DISTINCT FROM NEW.account_id
                AND OLD.endpoint_id IS NOT DISTINCT FROM NEW.endpoint_id
                AND OLD.user_uid IS NOT DISTINCT FROM NEW.user_uid THEN
                RETURN NEW;
            END IF;
            IF TG_OP = 'INSERT' THEN
                INSERT INTO mc_ark_binding_history (binding_id, event_type, observed_at, new_account_id, new_endpoint_id, new_user_uid)
                VALUES (NEW.id, 'insert', clock_timestamp(), NEW.account_id, NEW.endpoint_id, NEW.user_uid);
                RETURN NEW;
            ELSIF TG_OP = 'DELETE' THEN
                INSERT INTO mc_ark_binding_history (binding_id, event_type, observed_at, old_account_id, old_endpoint_id, old_user_uid)
                VALUES (OLD.id, 'delete', clock_timestamp(), OLD.account_id, OLD.endpoint_id, OLD.user_uid);
                RETURN OLD;
            END IF;
            INSERT INTO mc_ark_binding_history (binding_id, event_type, observed_at, old_account_id, old_endpoint_id, old_user_uid, new_account_id, new_endpoint_id, new_user_uid)
            VALUES (NEW.id, 'update', clock_timestamp(), OLD.account_id, OLD.endpoint_id, OLD.user_uid, NEW.account_id, NEW.endpoint_id, NEW.user_uid);
            RETURN NEW;
        END;
        $$ LANGUAGE plpgsql"#,
        r#"DO $$
        BEGIN
            LOCK TABLE ark_endpoint_bindings IN ACCESS EXCLUSIVE MODE;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'ark_endpoint_bindings'::regclass AND tgname = 'mc_ark_binding_history_trigger' AND NOT tgisinternal) THEN
                INSERT INTO mc_ark_binding_history (binding_id, event_type, observed_at, new_account_id, new_endpoint_id, new_user_uid)
                SELECT id, 'baseline', clock_timestamp(), account_id, endpoint_id, user_uid FROM ark_endpoint_bindings;
                CREATE TRIGGER mc_ark_binding_history_trigger AFTER INSERT OR UPDATE OR DELETE ON ark_endpoint_bindings
                FOR EACH ROW EXECUTE FUNCTION mc_ark_capture_binding_history();
            END IF;
        END $$"#
    );

    once_heavy_migration!(
        pool,
        done,
        "merchant_ark_binding_history_lookup_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_ark_binding_history_binding ON mc_ark_binding_history (binding_id, id DESC)"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_ownership_confirmation_v1",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS snapshot_origin TEXT",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS ownership_confirmed_by TEXT",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS ownership_confirmed_at TIMESTAMPTZ",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS ownership_evidence TEXT"
    );
    once_heavy_migration!(
        pool,
        done,
        "merchant_ark_ownership_confirmation_unique_v1",
        "CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_ark_confirmed_task ON mc_ark_task_review (account_id, task_id) WHERE ownership_confirmed_at IS NOT NULL"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_task_first_seen_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_task_first_seen (
            id BIGSERIAL PRIMARY KEY,
            account_id BIGINT NOT NULL,
            endpoint_id TEXT NOT NULL,
            task_id TEXT NOT NULL UNIQUE,
            model TEXT NOT NULL,
            observed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "ALTER SEQUENCE mc_ark_task_first_seen_id_seq AS BIGINT MAXVALUE 9223372036854775807"
    );

    // 商户中心默认关闭，计费与注册链路验收前不得开放商户归属。
    once_migration!(
        pool,
        done,
        "merchant_center_plugin_registration_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, created_at, updated_at)
           VALUES ('merchant_center', '商户中心', '商户品牌、模型转售与收益管理', 0, 'admin', 'user', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
           ON CONFLICT (name) DO NOTHING"#
    );

    // 每笔收益保留冻结、释放和抵债分配，退款按原事件冲回。
    once_migration!(
        pool,
        done,
        "merchant_profit_allocations_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_profit_allocations (
            event_id BIGINT PRIMARY KEY REFERENCES mc_profit_events(id),
            merchant_id BIGINT NOT NULL REFERENCES mc_merchants(id),
            pending DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (pending >= 0),
            available DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (available >= 0),
            debt_repaid DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (debt_repaid >= 0),
            release_at TIMESTAMPTZ NOT NULL,
            released_at TIMESTAMPTZ,
            reversed_by BIGINT UNIQUE REFERENCES mc_profit_events(id),
            reversed_at TIMESTAMPTZ
        )"#
    );

    once_migration!(
        pool,
        done,
        "merchant_withdrawal_request_key_v1",
        "ALTER TABLE mc_withdrawals ADD COLUMN IF NOT EXISTS request_key TEXT"
    );
    once_heavy_migration!(
        pool,
        done,
        "merchant_withdrawal_request_key_unique_v1",
        "CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_withdrawal_request_key ON mc_withdrawals (merchant_id, request_key) WHERE request_key IS NOT NULL"
    );

    // Stable task ledger survives log archival; entries and wallet changes must share a transaction.
    once_migration!(
        pool,
        done,
        "merchant_ark_settlement_ledger_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_settlements (
            review_id BIGINT PRIMARY KEY REFERENCES mc_ark_task_review(id),
            source_log_id BIGINT NOT NULL UNIQUE,
            version BIGINT NOT NULL DEFAULT 0 CHECK (version >= 0),
            charge DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (charge >= 0),
            base_cost DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (base_cost >= 0 AND base_cost <= charge),
            cash_paid DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (cash_paid >= 0),
            gift_paid DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (gift_paid >= 0)
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_ark_settlement_versions (
            review_id BIGINT NOT NULL REFERENCES mc_ark_settlements(review_id),
            version BIGINT NOT NULL CHECK (version > 0),
            charge DOUBLE PRECISION NOT NULL,
            base_cost DOUBLE PRECISION NOT NULL,
            cash_paid DOUBLE PRECISION NOT NULL,
            gift_paid DOUBLE PRECISION NOT NULL,
            profit DOUBLE PRECISION NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (review_id, version)
        )"#
    );

    once_migration!(
        pool,
        done,
        "merchant_public_contact_v1",
        "ALTER TABLE mc_merchants ADD COLUMN IF NOT EXISTS public_contact TEXT NOT NULL DEFAULT ''"
    );

    once_heavy_migration!(
        pool,
        done,
        "merchant_statistics_indexes_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_profit_events_merchant_occurred ON mc_profit_events (merchant_id, occurred_at)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_profit_events_merchant_pending ON mc_profit_events (merchant_id, id) WHERE processed_at IS NULL",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_users_merchant_created ON users (merchant_id, created_at) WHERE merchant_id > 0"
    );

    once_migration!(
        pool,
        done,
        "merchant_profit_event_type_v1",
        "ALTER TABLE mc_profit_events ADD COLUMN IF NOT EXISTS event_type TEXT NOT NULL DEFAULT 'sale'",
        "UPDATE mc_profit_events SET event_type = 'refund' WHERE charge < 0 AND event_type = 'sale'",
        "DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_profit_events'::regclass AND conname = 'mc_profit_event_type_check') THEN ALTER TABLE mc_profit_events ADD CONSTRAINT mc_profit_event_type_check CHECK ((event_type = 'sale' AND charge >= 0) OR (event_type = 'refund' AND charge <= 0)); END IF; END $$"
    );

    once_heavy_migration!(
        pool,
        done,
        "merchant_profit_allocations_due_index_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_profit_allocations_due ON mc_profit_allocations (release_at, event_id) WHERE released_at IS NULL AND reversed_by IS NULL"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_settlement_amount_check_v1",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_ark_settlements'::regclass AND conname = 'mc_ark_settlements_amount_check') THEN
                ALTER TABLE mc_ark_settlements ADD CONSTRAINT mc_ark_settlements_amount_check CHECK (
                    source_log_id > 0 AND CASE WHEN
                        charge >= 0 AND charge < 'Infinity'::float8 AND
                        base_cost >= 0 AND base_cost < 'Infinity'::float8 AND
                        cash_paid >= 0 AND cash_paid < 'Infinity'::float8 AND
                        gift_paid >= 0 AND gift_paid < 'Infinity'::float8
                    THEN
                        charge::text::numeric = round(charge::text::numeric, 6) AND
                        base_cost::text::numeric = round(base_cost::text::numeric, 6) AND
                        cash_paid::text::numeric = round(cash_paid::text::numeric, 6) AND
                        gift_paid::text::numeric = round(gift_paid::text::numeric, 6) AND
                        cash_paid::text::numeric + gift_paid::text::numeric = charge::text::numeric AND
                        base_cost::text::numeric <= charge::text::numeric
                    ELSE FALSE END
                ) NOT VALID;
            END IF;
        END $$"#
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_isolated_observations_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_observed_tasks (
            id BIGSERIAL PRIMARY KEY,
            account_id BIGINT NOT NULL,
            task_id TEXT NOT NULL,
            endpoint_id TEXT NOT NULL,
            model TEXT NOT NULL,
            first_observed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (account_id, task_id)
        )"#,
        "ALTER SEQUENCE mc_ark_observed_tasks_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_observation_events (
            id BIGSERIAL PRIMARY KEY,
            observed_task_id BIGINT NOT NULL REFERENCES mc_ark_observed_tasks(id),
            fingerprint TEXT NOT NULL,
            observation JSONB NOT NULL,
            observed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (observed_task_id, fingerprint)
        )"#,
        "ALTER SEQUENCE mc_ark_observation_events_id_seq AS BIGINT MAXVALUE 9223372036854775807"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_observation_scans_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_observation_scans (
            id BIGSERIAL PRIMARY KEY,
            account_id BIGINT NOT NULL,
            binding_id BIGINT NOT NULL,
            merchant_id BIGINT NOT NULL,
            user_uid TEXT NOT NULL,
            endpoint_id TEXT NOT NULL,
            actor TEXT NOT NULL,
            started_at TIMESTAMPTZ NOT NULL,
            finished_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
            default_count BIGINT NOT NULL CHECK (default_count >= 0),
            default_complete BOOLEAN NOT NULL,
            flex_count BIGINT NOT NULL CHECK (flex_count >= 0),
            flex_complete BOOLEAN NOT NULL
        )"#,
        "ALTER SEQUENCE mc_ark_observation_scans_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_observation_scan_events (
            scan_id BIGINT NOT NULL REFERENCES mc_ark_observation_scans(id),
            event_id BIGINT NOT NULL REFERENCES mc_ark_observation_events(id),
            service_tier TEXT NOT NULL CHECK (service_tier IN ('default', 'flex')),
            PRIMARY KEY (scan_id, event_id, service_tier)
        )"#
    );

    once_migration!(
        pool,
        done,
        "merchant_withdrawal_processor_v1",
        "ALTER TABLE mc_withdrawals ADD COLUMN IF NOT EXISTS processed_by TEXT"
    );

    once_migration!(
        pool,
        done,
        "merchant_pending_log_reviews_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_pending_log_reviews (
            id BIGSERIAL PRIMARY KEY,
            log_id BIGINT NOT NULL,
            merchant_id BIGINT NOT NULL,
            actor TEXT NOT NULL,
            evidence TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "ALTER SEQUENCE mc_pending_log_reviews_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE INDEX IF NOT EXISTS idx_mc_pending_log_reviews_log ON mc_pending_log_reviews (log_id, id DESC)"
    );

    once_migration!(
        pool,
        done,
        "merchant_pending_log_review_request_key_v1",
        "ALTER TABLE mc_pending_log_reviews ADD COLUMN IF NOT EXISTS request_key TEXT",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_mc_pending_log_reviews_request ON mc_pending_log_reviews (log_id, actor, request_key)"
    );

    once_migration!(
        pool,
        done,
        "merchant_profit_event_source_user_v1",
        "ALTER TABLE mc_profit_events ADD COLUMN IF NOT EXISTS source_user_id TEXT"
    );

    once_heavy_migration!(
        pool,
        done,
        "merchant_profit_event_source_user_indexes_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_profit_events_user ON mc_profit_events (merchant_id, source_user_id) WHERE source_user_id IS NOT NULL",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_profit_events_unknown_user ON mc_profit_events (merchant_id) WHERE source_user_id IS NULL"
    );

    once_migration!(
        pool,
        done,
        "merchant_profit_user_confirmation_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_profit_user_confirmations (
            event_id BIGINT PRIMARY KEY REFERENCES mc_profit_events(id),
            actor TEXT NOT NULL,
            user_id TEXT NOT NULL,
            evidence TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#
    );

    once_heavy_migration!(
        pool,
        done,
        "merchant_model_mid_lookup_index_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_models_merchant_mid_lookup ON models (mid)"
    );

    once_migration!(
        pool,
        done,
        "merchant_task_quota_period_snapshot_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_task_quota_period_snapshots (
            log_id BIGINT PRIMARY KEY,
            token_id BIGINT NOT NULL,
            channel_id BIGINT NOT NULL,
            config_id BIGINT NOT NULL,
            token_day TEXT, token_week TEXT, token_month TEXT,
            channel_day TEXT, channel_week TEXT, channel_month TEXT,
            config_day TEXT, config_week TEXT, config_month TEXT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#
    );

    once_migration!(
        pool,
        done,
        "merchant_task_quota_period_context_v1",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS token_timezone TEXT",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS site_timezone TEXT",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS config_reset_hour BIGINT",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS config_reset_minute BIGINT",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS config_reset_cooldown BIGINT"
    );

    once_migration!(
        pool,
        done,
        "merchant_task_quota_context_revision_v1",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS mc_quota_timezone_revision BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS mc_quota_reset_revision BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE settings ADD COLUMN IF NOT EXISTS mc_quota_site_revision BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS token_timezone_revision BIGINT",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS site_timezone_revision BIGINT",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS config_reset_revision BIGINT",
        "CREATE SEQUENCE IF NOT EXISTS mc_quota_site_revision_seq AS BIGINT MAXVALUE 9223372036854775807",
        r#"CREATE OR REPLACE FUNCTION mc_quota_user_timezone_revision() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN IF NEW.timezone IS DISTINCT FROM OLD.timezone THEN NEW.mc_quota_timezone_revision := OLD.mc_quota_timezone_revision + 1; END IF; RETURN NEW; END $$"#,
        r#"CREATE OR REPLACE FUNCTION mc_quota_config_reset_revision() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN IF (NEW.daily_reset_hour, NEW.daily_reset_minute, NEW.daily_reset_cooldown_minutes) IS DISTINCT FROM (OLD.daily_reset_hour, OLD.daily_reset_minute, OLD.daily_reset_cooldown_minutes) THEN NEW.mc_quota_reset_revision := OLD.mc_quota_reset_revision + 1; END IF; RETURN NEW; END $$"#,
        r#"CREATE OR REPLACE FUNCTION mc_quota_site_revision() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN IF NEW.key = 'site_settings' THEN IF TG_OP = 'INSERT' THEN NEW.mc_quota_site_revision := nextval('mc_quota_site_revision_seq'); ELSIF NEW.key IS DISTINCT FROM OLD.key OR NEW.value IS DISTINCT FROM OLD.value THEN NEW.mc_quota_site_revision := nextval('mc_quota_site_revision_seq'); END IF; END IF; RETURN NEW; END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'users'::regclass AND tgname = 'mc_quota_user_timezone_revision_trigger' AND NOT tgisinternal) THEN CREATE TRIGGER mc_quota_user_timezone_revision_trigger BEFORE UPDATE OF timezone ON users FOR EACH ROW EXECUTE FUNCTION mc_quota_user_timezone_revision(); END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_configs'::regclass AND tgname = 'mc_quota_config_reset_revision_trigger' AND NOT tgisinternal) THEN CREATE TRIGGER mc_quota_config_reset_revision_trigger BEFORE UPDATE OF daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes ON channel_configs FOR EACH ROW EXECUTE FUNCTION mc_quota_config_reset_revision(); END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'settings'::regclass AND tgname = 'mc_quota_site_revision_trigger' AND NOT tgisinternal) THEN CREATE TRIGGER mc_quota_site_revision_trigger BEFORE INSERT OR UPDATE OF key, value ON settings FOR EACH ROW EXECUTE FUNCTION mc_quota_site_revision(); END IF;
        END $$"#
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_settlement_version_amount_check_v1",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_ark_settlement_versions'::regclass AND conname = 'mc_ark_settlement_versions_amount_check') THEN
                ALTER TABLE mc_ark_settlement_versions ADD CONSTRAINT mc_ark_settlement_versions_amount_check CHECK (
                    CASE WHEN charge >= 0 AND charge < 'Infinity'::float8 AND base_cost >= 0 AND base_cost < 'Infinity'::float8
                        AND cash_paid >= 0 AND cash_paid < 'Infinity'::float8 AND gift_paid >= 0 AND gift_paid < 'Infinity'::float8
                        AND profit >= 0 AND profit < 'Infinity'::float8
                    THEN charge::text::numeric = round(charge::text::numeric, 6)
                        AND base_cost::text::numeric = round(base_cost::text::numeric, 6)
                        AND cash_paid::text::numeric = round(cash_paid::text::numeric, 6)
                        AND gift_paid::text::numeric = round(gift_paid::text::numeric, 6)
                        AND profit::text::numeric = round(profit::text::numeric, 6)
                        AND cash_paid::text::numeric + gift_paid::text::numeric = charge::text::numeric
                        AND base_cost::text::numeric <= charge::text::numeric
                        AND profit::text::numeric <= charge::text::numeric - base_cost::text::numeric
                    ELSE FALSE END
                ) NOT VALID;
            END IF;
        END $$"#
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_settlement_version_evidence_v1",
        "ALTER TABLE mc_ark_settlement_versions ADD COLUMN IF NOT EXISTS evidence_event_id BIGINT REFERENCES mc_ark_observation_events(id)",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_mc_ark_version_evidence ON mc_ark_settlement_versions (review_id, evidence_event_id) WHERE evidence_event_id IS NOT NULL"
    );

    once_migration!(
        pool,
        done,
        "logs_archive_model_mid_v1",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS model_mid TEXT NOT NULL DEFAULT ''"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_ownership_revocations_v1",
        "ALTER TABLE mc_ark_task_review ADD COLUMN IF NOT EXISTS ownership_revision BIGINT NOT NULL DEFAULT 0",
        r#"CREATE OR REPLACE FUNCTION mc_ark_ownership_revision_bump() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN
                IF NEW.ownership_confirmed_at IS NOT NULL AND (OLD.ownership_confirmed_at IS NULL OR
                    (NEW.ownership_confirmed_at, NEW.ownership_confirmed_by, NEW.ownership_evidence) IS DISTINCT FROM
                    (OLD.ownership_confirmed_at, OLD.ownership_confirmed_by, OLD.ownership_evidence)) THEN
                    NEW.ownership_revision := OLD.ownership_revision + 1;
                END IF;
                RETURN NEW;
            END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_ark_task_review'::regclass AND tgname = 'mc_ark_ownership_revision_trigger' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_ark_ownership_revision_trigger BEFORE UPDATE OF ownership_confirmed_at, ownership_confirmed_by, ownership_evidence ON mc_ark_task_review FOR EACH ROW EXECUTE FUNCTION mc_ark_ownership_revision_bump();
            END IF;
        END $$"#,
        r#"CREATE TABLE IF NOT EXISTS mc_ark_ownership_revocations (
            id BIGSERIAL PRIMARY KEY,
            review_id BIGINT NOT NULL REFERENCES mc_ark_task_review(id),
            account_id BIGINT NOT NULL,
            task_id TEXT NOT NULL,
            merchant_id BIGINT NOT NULL,
            user_id TEXT NOT NULL,
            confirmation_revision BIGINT NOT NULL,
            confirmed_by TEXT NOT NULL,
            confirmed_at TIMESTAMPTZ NOT NULL,
            evidence TEXT NOT NULL,
            revoked_by TEXT NOT NULL,
            request_key TEXT NOT NULL,
            reason TEXT NOT NULL,
            revoked_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "ALTER SEQUENCE mc_ark_ownership_revocations_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE INDEX IF NOT EXISTS idx_mc_ark_revocations_review ON mc_ark_ownership_revocations (review_id, id DESC)",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_mc_ark_revocations_request ON mc_ark_ownership_revocations (revoked_by, request_key)"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_scan_source_revisions_v1",
        "ALTER TABLE ark_endpoint_bindings ADD COLUMN IF NOT EXISTS mc_scan_key_revision BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE ark_accounts ADD COLUMN IF NOT EXISTS mc_scan_region_revision BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS mc_scan_owner_revision BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS source_user_id TEXT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS binding_revision BIGINT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS key_revision BIGINT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS region_revision BIGINT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS owner_revision BIGINT",
        r#"CREATE OR REPLACE FUNCTION mc_ark_scan_key_revision() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN IF NEW.api_key IS DISTINCT FROM OLD.api_key THEN NEW.mc_scan_key_revision := OLD.mc_scan_key_revision + 1; END IF; RETURN NEW; END $$"#,
        r#"CREATE OR REPLACE FUNCTION mc_ark_scan_region_revision() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN IF NEW.region IS DISTINCT FROM OLD.region THEN NEW.mc_scan_region_revision := OLD.mc_scan_region_revision + 1; END IF; RETURN NEW; END $$"#,
        r#"CREATE OR REPLACE FUNCTION mc_ark_scan_owner_revision() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN IF (NEW.uid, NEW.merchant_id) IS DISTINCT FROM (OLD.uid, OLD.merchant_id) THEN NEW.mc_scan_owner_revision := OLD.mc_scan_owner_revision + 1; END IF; RETURN NEW; END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'ark_endpoint_bindings'::regclass AND tgname = 'mc_ark_scan_key_revision_trigger' AND NOT tgisinternal) THEN CREATE TRIGGER mc_ark_scan_key_revision_trigger BEFORE UPDATE OF api_key ON ark_endpoint_bindings FOR EACH ROW EXECUTE FUNCTION mc_ark_scan_key_revision(); END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'ark_accounts'::regclass AND tgname = 'mc_ark_scan_region_revision_trigger' AND NOT tgisinternal) THEN CREATE TRIGGER mc_ark_scan_region_revision_trigger BEFORE UPDATE OF region ON ark_accounts FOR EACH ROW EXECUTE FUNCTION mc_ark_scan_region_revision(); END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'users'::regclass AND tgname = 'mc_ark_scan_owner_revision_trigger' AND NOT tgisinternal) THEN CREATE TRIGGER mc_ark_scan_owner_revision_trigger BEFORE UPDATE OF uid, merchant_id ON users FOR EACH ROW EXECUTE FUNCTION mc_ark_scan_owner_revision(); END IF;
        END $$"#
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_observation_schedule_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_observation_schedule (
            binding_id BIGINT NOT NULL REFERENCES ark_endpoint_bindings(id) ON DELETE CASCADE,
            endpoint_id TEXT NOT NULL,
            next_scan_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            lease_token TEXT,
            lease_until TIMESTAMPTZ,
            PRIMARY KEY (binding_id, endpoint_id),
            CHECK ((lease_token IS NULL) = (lease_until IS NULL))
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mc_ark_observation_schedule_due ON mc_ark_observation_schedule (next_scan_at, binding_id, endpoint_id)"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_observation_schedule_status_v1",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS last_started_at TIMESTAMPTZ",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS last_finished_at TIMESTAMPTZ",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS last_complete_at TIMESTAMPTZ",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS last_result TEXT NOT NULL DEFAULT 'never'"
    );

    once_migration!(
        pool,
        done,
        "merchant_ark_observation_pagination_v1",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS default_next_page BIGINT NOT NULL DEFAULT 1",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS flex_next_page BIGINT NOT NULL DEFAULT 1",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS cursor_user_id TEXT",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS cursor_binding_revision BIGINT",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS cursor_key_revision BIGINT",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS cursor_region_revision BIGINT",
        "ALTER TABLE mc_ark_observation_schedule ADD COLUMN IF NOT EXISTS cursor_owner_revision BIGINT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS default_start_page BIGINT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS default_next_page BIGINT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS flex_start_page BIGINT",
        "ALTER TABLE mc_ark_observation_scans ADD COLUMN IF NOT EXISTS flex_next_page BIGINT",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_ark_observation_schedule'::regclass AND conname = 'mc_ark_observation_schedule_page_check') THEN
                ALTER TABLE mc_ark_observation_schedule ADD CONSTRAINT mc_ark_observation_schedule_page_check CHECK (default_next_page > 0 AND flex_next_page > 0) NOT VALID;
            END IF;
        END $$"#
    );

    merchant_profit_allocation_policy_snapshot(pool, done).await;
    merchant_profit_report_snapshots(pool, done).await;
    merchant_token_quota_reservations(pool, done).await;
    once_migration!(pool, done, "merchant_token_usage_epoch_v1",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS mc_usage_epoch BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS token_usage_epoch BIGINT"
    );
    channel_quota_reservation_schema(pool, done).await;
    once_migration!(pool, done, "merchant_channel_failure_refund_proof_v1",
        "ALTER TABLE channel_quota_reservation_attempts ADD COLUMN IF NOT EXISTS merchant_failure_status BIGINT",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'channel_quota_reservation_attempts'::regclass AND conname = 'merchant_channel_failure_refund_proof_valid') THEN
                ALTER TABLE channel_quota_reservation_attempts ADD CONSTRAINT merchant_channel_failure_refund_proof_valid
                    CHECK (merchant_failure_status IS NULL OR (protocol_version=1 AND merchant_id>0 AND state=3 AND merchant_failure_status BETWEEN 400 AND 599)) NOT VALID;
            END IF;
        END $$"#
    );
    once_heavy_migration!(pool, done, "merchant_channel_failure_refund_scan_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_channel_failure_refund_scan ON channel_quota_reservation_attempts (log_id, attempt_no DESC) WHERE merchant_failure_status IS NOT NULL"
    );
    once_migration!(pool, done, "channel_quota_reservation_settlement_v1", CHANNEL_RESERVATION_SETTLEMENT_SQL);
    once_migration!(pool, done, "channel_quota_reservation_split_v1", CHANNEL_RESERVATION_SPLIT_SQL);
    merchant_cascade_s1_observations(pool, done).await;
    merchant_snapshot_evidence(pool, done).await;
    once_migration!(pool, done, "merchant_quota_settlement_origin_v1",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS settlement_origin TEXT NOT NULL DEFAULT 'legacy'"
    );
    once_migration!(pool, done, "merchant_async_final_quota_evidence_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_async_final_quota_evidence (
            log_id BIGINT PRIMARY KEY, original_amount DOUBLE PRECISION NOT NULL, supplemental_amount DOUBLE PRECISION NOT NULL,
            token_id BIGINT NOT NULL, channel_id BIGINT NOT NULL, config_id BIGINT NOT NULL,
            token_day TEXT, token_week TEXT, token_month TEXT,
            channel_day TEXT, channel_week TEXT, channel_month TEXT,
            config_day TEXT, config_week TEXT, config_month TEXT,
            token_timezone TEXT, site_timezone TEXT, config_reset_hour BIGINT, config_reset_minute BIGINT, config_reset_cooldown BIGINT,
            token_timezone_revision BIGINT, site_timezone_revision BIGINT, config_reset_revision BIGINT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            CHECK (original_amount >= 0 AND original_amount < 'Infinity'::float8),
            CHECK (supplemental_amount >= 0 AND supplemental_amount < 'Infinity'::float8)
        )"#
    );
    once_migration!(
        pool,
        done,
        "merchant_manual_refunds_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_manual_refunds (
            id BIGSERIAL PRIMARY KEY,
            log_id BIGINT NOT NULL UNIQUE,
            merchant_id BIGINT NOT NULL,
            user_id TEXT NOT NULL,
            actor TEXT NOT NULL,
            request_key TEXT NOT NULL,
            reason TEXT NOT NULL,
            charge DOUBLE PRECISION NOT NULL,
            gift_paid DOUBLE PRECISION NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#
    );

    once_migration!(pool, done, "merchant_manual_refund_usage_source_v1",
        "ALTER TABLE mc_manual_refunds ADD COLUMN IF NOT EXISTS source_created_at TIMESTAMPTZ",
        "ALTER TABLE mc_manual_refunds ADD COLUMN IF NOT EXISTS source_model TEXT",
        "ALTER TABLE mc_manual_refunds ADD COLUMN IF NOT EXISTS source_token_id BIGINT",
        "ALTER TABLE mc_manual_refunds ADD COLUMN IF NOT EXISTS source_channel_id BIGINT",
        "ALTER TABLE mc_manual_refunds ADD COLUMN IF NOT EXISTS source_action_type TEXT"
    );
    once_migration!(pool, done, "merchant_usage_daily_contributions_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_usage_daily_contributions (
            log_id BIGINT PRIMARY KEY, stat_date DATE NOT NULL, timezone TEXT NOT NULL,
            user_id TEXT NOT NULL, model TEXT NOT NULL, token_id BIGINT NOT NULL, channel_id BIGINT NOT NULL,
            action_type TEXT NOT NULL, charge DOUBLE PRECISION NOT NULL, gift_paid DOUBLE PRECISION NOT NULL,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mc_usage_daily_contributions_date ON mc_usage_daily_contributions (stat_date)"
    );
    once_migration!(pool, done, "merchant_manual_refund_usage_status_v1",
        "ALTER TABLE mc_manual_refunds ADD COLUMN IF NOT EXISTS usage_reconciliation TEXT NOT NULL DEFAULT 'unverified'"
    );
    once_migration!(pool, done, "merchant_usage_contribution_created_at_v1",
        "ALTER TABLE mc_usage_daily_contributions ADD COLUMN IF NOT EXISTS source_created_at TIMESTAMPTZ"
    );
    once_heavy_migration!(pool, done, "merchant_unverified_usage_refund_index_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mc_refunds_usage_unverified ON mc_manual_refunds (id DESC) WHERE usage_reconciliation = 'unverified'"
    );

    comfyui_merchant_submit_guard(pool, done).await;
    comfyui_merchant_submit_recovery(pool, done).await;
    comfyui_merchant_submit_protocol(pool, done).await;
    comfyui_merchant_delivery_review(pool, done).await;
    comfyui_merchant_audit_guard(pool, done).await;
    once_migration!(pool, done, "comfyui_merchant_audit_receipt_column_v1",
        "ALTER TABLE content_security_logs ADD COLUMN IF NOT EXISTS comfyui_relay_log_id BIGINT"
    );
    once_heavy_migration!(pool, done, "comfyui_merchant_audit_receipt_index_v1",
        "CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS idx_cs_logs_comfyui_relay_log ON content_security_logs(comfyui_relay_log_id) WHERE comfyui_relay_log_id IS NOT NULL"
    );
    comfyui_merchant_audit_snapshot(pool, done).await;
    comfyui_merchant_accept_guard(pool, done).await;
    comfyui_merchant_manual_recovery(pool, done).await;
    comfyui_merchant_recovery_source(pool, done).await;
    comfyui_merchant_cancel_recovery(pool, done).await;
    comfyui_merchant_submit_route(pool, done).await;
    once_migration!(pool, done, "merchant_usage_contribution_tokens_v1",
        "ALTER TABLE mc_usage_daily_contributions ADD COLUMN IF NOT EXISTS prompt_tokens BIGINT",
        "ALTER TABLE mc_usage_daily_contributions ADD COLUMN IF NOT EXISTS completion_tokens BIGINT",
        "ALTER TABLE mc_usage_daily_contributions ADD COLUMN IF NOT EXISTS has_video BIGINT"
    );
    once_migration!(pool, done, "merchant_ark_usage_reconciliation_v1",
        "ALTER TABLE mc_ark_settlements ADD COLUMN IF NOT EXISTS usage_reconciliation TEXT NOT NULL DEFAULT 'unverified'"
    );
    once_migration!(pool, done, "merchant_ark_usage_repair_audit_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_usage_repair_audits (
            id BIGSERIAL PRIMARY KEY, review_id BIGINT NOT NULL, source_log_id BIGINT NOT NULL,
            version BIGINT NOT NULL, actor TEXT NOT NULL, reason TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (review_id, version), CHECK (review_id > 0 AND source_log_id > 0 AND version > 0),
            CHECK (actor <> '' AND reason <> '')
        )"#
    );
    once_heavy_migration!(pool, done, "merchant_cascade_tool_review_indexes_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_volc_enhance_relay_review ON plugin_volcengine_enhance_logs (relay_log_id, id DESC) WHERE relay_log_id IS NOT NULL",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_tencent_enhance_relay_review ON plugin_tencent_enhance_logs (relay_log_id, id DESC) WHERE relay_log_id IS NOT NULL"
    );
    once_migration!(pool, done, "merchant_volc_cancel_receipts_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_volc_cancel_receipts (
            log_id BIGINT PRIMARY KEY,
            merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            user_id TEXT NOT NULL CHECK (user_id <> ''),
            task_id TEXT NOT NULL CHECK (task_id <> ''),
            model TEXT NOT NULL,
            model_mid TEXT NOT NULL,
            channel_id BIGINT NOT NULL,
            channel_config_id BIGINT,
            token_id BIGINT,
            cost DOUBLE PRECISION NOT NULL,
            pre_deduct_gift DOUBLE PRECISION NOT NULL,
            billing_features TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#
    );
    once_migration!(pool, done, "merchant_volc_cancel_claims_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_volc_cancel_claims (
            log_id BIGINT PRIMARY KEY,
            claim_token UUID NOT NULL UNIQUE,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#
    );
    once_migration!(pool, done, "merchant_image_ref_conflict_v1",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS mc_image_ref_conflict BIGINT NOT NULL DEFAULT 0"
    );
    once_migration!(pool, done, "merchant_image_ref_conflict_archive_v1",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS mc_image_ref_conflict BIGINT NOT NULL DEFAULT 0"
    );
    once_migration!(pool, done, "relay_inflight_global_guard_v1",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS inflight_global_guard BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS inflight_global_guard BIGINT NOT NULL DEFAULT 0"
    );
    once_migration!(pool, done, "merchant_media_retention_marker_v1",
        "ALTER TABLE plugin_volcengine_enhance_logs ADD COLUMN IF NOT EXISTS mc_preserve_evidence BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE plugin_tencent_enhance_logs ADD COLUMN IF NOT EXISTS mc_preserve_evidence BIGINT NOT NULL DEFAULT 0"
    );
    once_migration!(pool, done, "merchant_media_cost_observations_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_media_cost_observations (
            id BIGSERIAL PRIMARY KEY, log_id BIGINT NOT NULL CHECK (log_id > 0), merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            provider TEXT NOT NULL CHECK (provider IN ('volc', 'tencent')), tool_log_id BIGINT NOT NULL CHECK (tool_log_id > 0),
            task_id TEXT NOT NULL CHECK (task_id <> ''), source_type TEXT NOT NULL CHECK (source_type <> ''),
            version BIGINT NOT NULL CHECK (version > 0), cost_micro BIGINT NOT NULL CHECK (cost_micro >= 0),
            evidence TEXT NOT NULL CHECK (evidence <> ''), actor TEXT NOT NULL CHECK (actor <> ''), request_key TEXT NOT NULL CHECK (request_key <> ''),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (provider, tool_log_id, version), UNIQUE (actor, request_key)
        )"#
    );
    once_migration!(pool, done, "merchant_media_cost_observations_immutable_v1",
        r#"CREATE OR REPLACE FUNCTION mc_media_cost_observation_immutable() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'media cost observations are immutable'; END $$"#,
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_media_cost_observations'::regclass AND tgname = 'mc_media_cost_observations_immutable' AND NOT tgisinternal) THEN CREATE TRIGGER mc_media_cost_observations_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON mc_media_cost_observations FOR EACH STATEMENT EXECUTE FUNCTION mc_media_cost_observation_immutable(); END IF; END $$"#
    );
    once_migration!(pool, done, "merchant_media_cost_consumptions_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_media_cost_consumptions (
            log_id BIGINT NOT NULL CHECK (log_id > 0), merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            provider TEXT NOT NULL CHECK (provider IN ('volc', 'tencent')), tool_log_id BIGINT NOT NULL CHECK (tool_log_id > 0),
            observation_id BIGINT NOT NULL REFERENCES mc_media_cost_observations(id), cost_micro BIGINT NOT NULL CHECK (cost_micro >= 0),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY (log_id, provider, tool_log_id), UNIQUE (observation_id)
        )"#,
        r#"CREATE OR REPLACE FUNCTION mc_media_cost_consumption_immutable() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'media cost consumptions are immutable'; END $$"#,
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_media_cost_consumptions'::regclass AND tgname = 'mc_media_cost_consumptions_immutable' AND NOT tgisinternal) THEN CREATE TRIGGER mc_media_cost_consumptions_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON mc_media_cost_consumptions FOR EACH STATEMENT EXECUTE FUNCTION mc_media_cost_consumption_immutable(); END IF; END $$"#
    );
    once_migration!(pool, done, "merchant_quota_reset_epochs_v1",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS mc_total_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_daily_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_monthly_epoch BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE channels ADD COLUMN IF NOT EXISTS mc_total_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_daily_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_monthly_epoch BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS mc_total_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_daily_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS mc_monthly_epoch BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mc_task_quota_period_snapshots ADD COLUMN IF NOT EXISTS token_total_epoch BIGINT, ADD COLUMN IF NOT EXISTS token_daily_epoch BIGINT, ADD COLUMN IF NOT EXISTS token_weekly_epoch BIGINT, ADD COLUMN IF NOT EXISTS token_monthly_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_total_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_daily_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_weekly_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_monthly_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_total_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_daily_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_weekly_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_monthly_epoch BIGINT",
        "ALTER TABLE mc_async_final_quota_evidence ADD COLUMN IF NOT EXISTS token_total_epoch BIGINT, ADD COLUMN IF NOT EXISTS token_daily_epoch BIGINT, ADD COLUMN IF NOT EXISTS token_weekly_epoch BIGINT, ADD COLUMN IF NOT EXISTS token_monthly_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_total_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_daily_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_weekly_epoch BIGINT, ADD COLUMN IF NOT EXISTS channel_monthly_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_total_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_daily_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_weekly_epoch BIGINT, ADD COLUMN IF NOT EXISTS config_monthly_epoch BIGINT"
    );
    once_migration!(pool, done, "merchant_quota_epoch_reviews_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_quota_epoch_reviews (
            log_id BIGINT NOT NULL, merchant_id BIGINT NOT NULL, user_id TEXT NOT NULL,
            source TEXT NOT NULL CHECK (source IN ('refund', 'settlement')),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (log_id, merchant_id, user_id, source)
        )"#
    );
    once_migration!(pool, done, "merchant_settled_log_reviews_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_settled_log_reviews (
            id BIGSERIAL PRIMARY KEY, log_id BIGINT NOT NULL, merchant_id BIGINT NOT NULL,
            user_id TEXT NOT NULL, actor TEXT NOT NULL, evidence TEXT NOT NULL, request_key TEXT NOT NULL,
            source_archived BIGINT NOT NULL CHECK (source_archived IN (0, 1)), was_refunded BIGINT NOT NULL CHECK (was_refunded IN (0, 1)),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (log_id, actor, request_key)
        )"#,
        "ALTER SEQUENCE mc_settled_log_reviews_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE INDEX IF NOT EXISTS idx_mc_settled_log_reviews_log ON mc_settled_log_reviews (log_id, id DESC)"
    );
    once_migration!(pool, done, "merchant_settled_refund_missing_evidence_events_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_settled_refund_missing_evidence_events (
            id BIGSERIAL PRIMARY KEY, log_id BIGINT NOT NULL CHECK (log_id > 0), merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            user_id TEXT NOT NULL, actor TEXT NOT NULL, request_key TEXT NOT NULL, reason TEXT NOT NULL,
            charge DOUBLE PRECISION NOT NULL, gift_paid DOUBLE PRECISION NOT NULL,
            source_archived BIGINT NOT NULL CHECK (source_archived IN (0, 1)),
            evidence_kind TEXT NOT NULL CHECK (evidence_kind IN ('snapshot_missing', 'original_epoch_missing', 'supplemental_epoch_missing')),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (log_id, actor, request_key)
        )"#,
        "ALTER SEQUENCE mc_settled_refund_missing_evidence_events_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE INDEX IF NOT EXISTS idx_mc_settled_refund_missing_evidence_events_log ON mc_settled_refund_missing_evidence_events (log_id, id DESC)"
    );
    once_migration!(pool, done, "merchant_settled_refund_missing_evidence_kinds_v2",
        r#"DO $migration$
        DECLARE existing TEXT; valid_local BOOLEAN;
        BEGIN
            LOCK TABLE mc_settled_refund_missing_evidence_events IN ACCESS EXCLUSIVE MODE;
            IF EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attname = 'evidence_kind' AND a.attnum = ANY(c.conkey)
                WHERE c.conrelid = 'mc_settled_refund_missing_evidence_events'::regclass AND c.contype = 'c'
                  AND c.conname <> 'mc_settled_refund_missing_evidence_events_evidence_kind_check') THEN
                RAISE EXCEPTION 'unexpected additional settled refund evidence kind constraint';
            END IF;
            SELECT pg_get_constraintdef(oid), convalidated AND conislocal AND coninhcount = 0 INTO existing, valid_local FROM pg_constraint
            WHERE conrelid = 'mc_settled_refund_missing_evidence_events'::regclass
              AND conname = 'mc_settled_refund_missing_evidence_events_evidence_kind_check' AND contype = 'c';
            IF valid_local IS DISTINCT FROM TRUE THEN
                RAISE EXCEPTION 'invalid or inherited settled refund evidence kind constraint';
            END IF;
            IF existing = 'CHECK ((evidence_kind = ANY (ARRAY[''snapshot_missing''::text, ''original_epoch_missing''::text, ''supplemental_epoch_missing''::text])))' THEN
                ALTER TABLE mc_settled_refund_missing_evidence_events
                    DROP CONSTRAINT mc_settled_refund_missing_evidence_events_evidence_kind_check,
                    ADD CONSTRAINT mc_settled_refund_missing_evidence_events_evidence_kind_check CHECK (evidence_kind IN ('snapshot_missing', 'original_epoch_missing', 'supplemental_epoch_missing', 'settlement_origin_unknown', 'async_final_evidence_missing'));
            ELSIF existing IS DISTINCT FROM 'CHECK ((evidence_kind = ANY (ARRAY[''snapshot_missing''::text, ''original_epoch_missing''::text, ''supplemental_epoch_missing''::text, ''settlement_origin_unknown''::text, ''async_final_evidence_missing''::text])))' THEN
                RAISE EXCEPTION 'unexpected settled refund evidence kind constraint';
            END IF;
        END $migration$"#
    );
    once_migration!(pool, done, "merchant_settled_refund_mismatch_evidence_kinds_v3",
        r#"DO $migration$
        DECLARE existing TEXT; valid_local BOOLEAN;
        BEGIN
            LOCK TABLE mc_settled_refund_missing_evidence_events IN ACCESS EXCLUSIVE MODE;
            IF EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attname = 'evidence_kind' AND a.attnum = ANY(c.conkey)
                WHERE c.conrelid = 'mc_settled_refund_missing_evidence_events'::regclass AND c.contype = 'c'
                  AND c.conname <> 'mc_settled_refund_missing_evidence_events_evidence_kind_check') THEN
                RAISE EXCEPTION 'unexpected additional settled refund evidence kind constraint';
            END IF;
            SELECT pg_get_constraintdef(oid), convalidated AND conislocal AND coninhcount = 0 INTO existing, valid_local FROM pg_constraint
            WHERE conrelid = 'mc_settled_refund_missing_evidence_events'::regclass
              AND conname = 'mc_settled_refund_missing_evidence_events_evidence_kind_check' AND contype = 'c';
            IF valid_local IS DISTINCT FROM TRUE THEN
                RAISE EXCEPTION 'invalid or inherited settled refund evidence kind constraint';
            END IF;
            IF existing = 'CHECK ((evidence_kind = ANY (ARRAY[''snapshot_missing''::text, ''original_epoch_missing''::text, ''supplemental_epoch_missing''::text, ''settlement_origin_unknown''::text, ''async_final_evidence_missing''::text])))' THEN
                ALTER TABLE mc_settled_refund_missing_evidence_events
                    DROP CONSTRAINT mc_settled_refund_missing_evidence_events_evidence_kind_check,
                    ADD CONSTRAINT mc_settled_refund_missing_evidence_events_evidence_kind_check CHECK (evidence_kind IN ('snapshot_missing', 'original_epoch_missing', 'supplemental_epoch_missing', 'settlement_origin_unknown', 'async_final_evidence_missing', 'original_target_mismatch', 'async_final_target_mismatch', 'async_final_amount_invalid'));
            ELSIF existing IS DISTINCT FROM 'CHECK ((evidence_kind = ANY (ARRAY[''snapshot_missing''::text, ''original_epoch_missing''::text, ''supplemental_epoch_missing''::text, ''settlement_origin_unknown''::text, ''async_final_evidence_missing''::text, ''original_target_mismatch''::text, ''async_final_target_mismatch''::text, ''async_final_amount_invalid''::text])))' THEN
                RAISE EXCEPTION 'unexpected settled refund evidence kind constraint';
            END IF;
        END $migration$"#
    );
    merchant_profit_legacy_insert(pool, done).await;
    merchant_profit_event_immutable(pool, done).await;
    merchant_application_review_fields(pool, done).await;
    merchant_task_poll_attempts(pool, done).await;
    once_migration!(pool, done, "merchant_task_poll_encrypted_plan_v1",
        "ALTER TABLE mc_task_poll_attempts ADD COLUMN IF NOT EXISTS encrypted_plan TEXT",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_task_poll_attempts'::regclass AND conname = 'mc_task_poll_encrypted_plan_format') THEN
                ALTER TABLE mc_task_poll_attempts ADD CONSTRAINT mc_task_poll_encrypted_plan_format
                    CHECK (encrypted_plan IS NULL OR encrypted_plan LIKE 'v1:%') NOT VALID;
            END IF;
        END $$"#
    );
    merchant_task_poll_results(pool, done).await;
    once_migration!(pool, done, "merchant_task_poll_usage_refresh_after_v1",
        "ALTER TABLE mc_task_poll_claims ADD COLUMN IF NOT EXISTS usage_refresh_after TIMESTAMPTZ"
    );
    once_migration!(pool, done, "merchant_volc_cancel_attempt_results_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_volc_cancel_attempt_results (
            claim_token UUID PRIMARY KEY,
            log_id BIGINT NOT NULL CHECK (log_id > 0),
            outcome TEXT NOT NULL CHECK (outcome IN ('not_sent','unknown','accepted')),
            evidence TEXT NOT NULL CHECK (evidence <> ''),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_volc_cancel_attempt_results'::regclass AND tgname = 'mc_volc_cancel_attempt_results_immutable' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_volc_cancel_attempt_results_immutable BEFORE UPDATE OR DELETE OR TRUNCATE
                    ON mc_volc_cancel_attempt_results FOR EACH STATEMENT EXECUTE FUNCTION mc_task_poll_attempt_immutable();
            END IF;
        END $$"#
    );
    once_migration!(pool, done, "merchant_cascade_cost_manifest_v1", CASCADE_COST_SCHEMA_SQL);
    once_migration!(pool, done, "merchant_cascade_media_artifacts_v1", CASCADE_MEDIA_ARTIFACTS_SQL);
    once_migration!(pool, done, "merchant_cascade_provider_configs_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_cascade_provider_configs (
            operation_id UUID PRIMARY KEY REFERENCES mc_cascade_media_operations(operation_id),
            provider TEXT NOT NULL CHECK (provider = 'tencent'),
            encrypted_config TEXT NOT NULL CHECK (encrypted_config LIKE 'v1:%'),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_cascade_provider_configs'::regclass AND tgname = 'mc_cascade_cost_immutable' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_cascade_cost_immutable BEFORE UPDATE OR DELETE ON mc_cascade_provider_configs
                    FOR EACH ROW EXECUTE FUNCTION mc_cascade_cost_evidence_immutable();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_cascade_provider_configs'::regclass AND tgname = 'mc_cascade_cost_no_truncate' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_cascade_cost_no_truncate BEFORE TRUNCATE ON mc_cascade_provider_configs
                    FOR EACH STATEMENT EXECUTE FUNCTION mc_cascade_cost_evidence_immutable();
            END IF;
        END $$"#
    );
    merchant_ark_settlement_jobs(pool, done).await;
    merchant_ark_billing_authorizations(pool, done).await;
    merchant_ark_task_ownership(pool, done).await;
    once_migration!(pool, done, "merchant_ark_scope_activation_v1",
        "ALTER TABLE mc_ark_dedup_scopes ADD COLUMN IF NOT EXISTS authorization_id BIGINT REFERENCES mc_ark_billing_authorizations(id), ADD COLUMN IF NOT EXISTS activation_token TEXT, ADD COLUMN IF NOT EXISTS activation_evidence JSONB, ADD COLUMN IF NOT EXISTS enabled_at TIMESTAMPTZ",
        "CREATE INDEX IF NOT EXISTS idx_mc_ark_dedup_scopes_guarded_endpoint ON mc_ark_dedup_scopes(endpoint_id) WHERE activation_token IS NOT NULL",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_ark_dedup_scopes'::regclass AND conname = 'mc_ark_dedup_scope_activation_check') THEN
                ALTER TABLE mc_ark_dedup_scopes ADD CONSTRAINT mc_ark_dedup_scope_activation_check CHECK (
                    (authorization_id IS NULL AND activation_token IS NULL AND activation_evidence IS NULL AND enabled = 0 AND enabled_at IS NULL)
                    OR (authorization_id IS NOT NULL AND activation_token IS NOT NULL AND activation_token <> ''
                        AND activation_evidence IS NOT NULL AND jsonb_typeof(activation_evidence) = 'object'
                        AND ((enabled = 0 AND enabled_at IS NULL) OR (enabled = 1 AND enabled_at IS NOT NULL)))
                ) NOT VALID;
            END IF;
        END $$"#
    );
    once_migration!(pool, done, "merchant_ark_acceptance_evidence_v1", ARK_ACCEPTANCE_EVIDENCE_SQL);
    once_migration!(pool, done, "merchant_ark_encrypted_acceptance_recovery_v1", ARK_ENCRYPTED_ACCEPTANCE_RECOVERY_SQL);
    once_migration!(pool, done, "merchant_ark_intent_poll_routes_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_intent_poll_routes (
            id BIGSERIAL PRIMARY KEY,
            intent_id BIGINT NOT NULL UNIQUE REFERENCES mc_ark_submission_intents(id),
            ciphertext TEXT NOT NULL CHECK (ciphertext ~ '^arkenc1:[0-9a-f]{24}:([0-9a-f]{2}){16,}$')
        )"#,
        "ALTER SEQUENCE mc_ark_intent_poll_routes_id_seq AS BIGINT MAXVALUE 9223372036854775807"
    );
    merchant_comfyui_review_events(pool, done).await;
    merchant_independent_discount(pool, done).await;
    merchant_follow_global_discount(pool, done).await;
    once_migration!(pool, done, "merchant_user_remarks_v1",
        "CREATE TABLE IF NOT EXISTS mc_user_remarks (
            id BIGSERIAL PRIMARY KEY,
            merchant_id BIGINT NOT NULL REFERENCES mc_merchants(id),
            user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            remark TEXT NOT NULL,
            UNIQUE (merchant_id, user_id)
        )"
    );
    once_heavy_migration!(pool, done, "merchant_user_register_ip_index_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_users_merchant_register_ip ON users (merchant_id, LOWER(BTRIM(register_ip))) WHERE merchant_id > 0 AND register_ip IS NOT NULL"
    );
    once_migration!(pool, done, "merchant_billing_receipts_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_billing_receipts (
            log_id BIGINT PRIMARY KEY CHECK (log_id > 0),
            receipt_id UUID NOT NULL UNIQUE,
            merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            source_sha256 TEXT NOT NULL CHECK (source_sha256 ~ '^[0-9a-f]{64}$'),
            encrypted_payload BYTEA,
            state BIGINT NOT NULL DEFAULT 0,
            next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
            CHECK ((state = 0 AND encrypted_payload IS NOT NULL AND octet_length(encrypted_payload) >= 29)
                OR (state = 1 AND encrypted_payload IS NULL))
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mc_billing_receipts_due ON mc_billing_receipts (next_attempt_at, log_id) WHERE state = 0"
    );
    once_migration!(pool, done, "merchant_billing_accepted_poll_route_v1",
        "ALTER TABLE mc_billing_receipts ADD COLUMN IF NOT EXISTS accepted_poll_route TEXT"
    );
    if new_docs_table {
        if let Err(e) = crate::api::plugins::docs_api::seed_new_empty_docs(pool).await {
            tracing::warn!("新库文档升级后补种失败，需人工核对: {e}");
        }
    }
    if !done.contains("unify_model_page_sort_order_v1") {
        match crate::db::migrations::helpers::model_sort::backfill_models_sort_order_from_plugin_configs(pool).await {
            Ok(n) => {
                match sqlx::query("INSERT INTO sys_migration_history (id) VALUES ('unify_model_page_sort_order_v1') ON CONFLICT (id) DO NOTHING").execute(pool).await {
                    Ok(_) => { done.insert("unify_model_page_sort_order_v1".into()); tracing::info!("模型页面排序升级后回填完成，更新 {} 条", n); }
                    Err(e) => tracing::warn!("模型页面排序回填无法登记，将在后续启动重试: {e}"),
                }
            }
            Err(e) => tracing::warn!("模型页面排序升级后回填失败，将在后续启动重试: {e}"),
        }
    }
    once_migration!(pool, done, "mcp_service_admin_default_basic_v1",
        "UPDATE plugins SET admin_menu_default_tab = 'basic' WHERE name = 'mcp_service' AND (admin_menu_default_tab IN ('access', 'open_models') OR BTRIM(COALESCE(admin_menu_default_tab, '')) = '')"
    );

    // ── TKEAPI模型源运营内置插件（开源与商业版均常驻）──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_plugin_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
        VALUES (
            'tkeapi_model_source',
            'TKEAPI模型源运营',
            '绑定上游 TKEAPI 站点的系统高级接口账户权限密钥（tb_acct_），集中查看上游账户 ID、余额明细、站点运营模型实时拿货定价及调价历史。',
            1,
            'admin',
            'system_builtin',
            0,
            0,
            'TKEAPI模型源运营',
            'sources',
            CURRENT_TIMESTAMP,
            CURRENT_TIMESTAMP
        )
        ON CONFLICT (name) DO UPDATE SET
            category = 'system_builtin',
            allowed_levels = 'admin',
            title = EXCLUDED.title,
            description = EXCLUDED.description;"#,
        r#"CREATE TABLE IF NOT EXISTS tkeapi_model_sources (
            id BIGSERIAL PRIMARY KEY,
            name TEXT NOT NULL,
            base_url TEXT NOT NULL,
            account_api_key TEXT NOT NULL DEFAULT '',
            key_masked TEXT NOT NULL DEFAULT '',
            remark TEXT NOT NULL DEFAULT '',
            is_enabled BIGINT NOT NULL DEFAULT 1,
            sort_order BIGINT NOT NULL DEFAULT 0,
            remote_site_name TEXT NOT NULL DEFAULT '',
            remote_user_id TEXT NOT NULL DEFAULT '',
            remote_uid TEXT NOT NULL DEFAULT '',
            remote_username TEXT NOT NULL DEFAULT '',
            remote_level_name TEXT NOT NULL DEFAULT '',
            remote_level_discount DOUBLE PRECISION,
            remote_balance DOUBLE PRECISION,
            remote_gift_balance DOUBLE PRECISION,
            remote_credit_limit DOUBLE PRECISION,
            remote_available_funds DOUBLE PRECISION,
            remote_cash_in_arrears BIGINT NOT NULL DEFAULT 0,
            remote_used_quota DOUBLE PRECISION,
            remote_currency TEXT NOT NULL DEFAULT '',
            remote_currency_symbol TEXT NOT NULL DEFAULT '',
            remote_currency_unit TEXT NOT NULL DEFAULT '',
            account_api_supported BIGINT NOT NULL DEFAULT 1,
            model_count BIGINT NOT NULL DEFAULT 0,
            models_snapshot_json TEXT NOT NULL DEFAULT '[]',
            last_sync_status TEXT NOT NULL DEFAULT '',
            last_sync_error TEXT NOT NULL DEFAULT '',
            last_synced_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE INDEX IF NOT EXISTS idx_tkeapi_model_sources_sort ON tkeapi_model_sources (sort_order DESC, id DESC)"#
    );

    // ── 普通用户 API 令牌非明文存储（SHA-256 哈希鉴权 + AES-256-GCM 密文 + 预计算脱敏串，Expand-Contract 零停机） ──
    once_migration!(
        pool,
        done,
        "api_tokens_encrypted_storage_v1",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS token_key_enc TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS token_key_masked TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN api_tokens.token_key IS 'API 令牌鉴权键（新数据与回填后为 sha256:<hex> 单向哈希，向后兼容历史明文）'",
        "COMMENT ON COLUMN api_tokens.token_key_enc IS 'API 令牌 AES-256-GCM 密文（enc:v1:...），用于归属人核验查看与内置专用令牌签发'",
        "COMMENT ON COLUMN api_tokens.token_key_masked IS 'API 令牌预计算脱敏展示串（首 10 尾 6）'"
    );

    once_migration!(
        pool,
        done,
        "merchant_id_start_10000_v1",
        r#"DO $$
        DECLARE
            next_id BIGINT;
        BEGIN
            -- 先锁商户写入，再锁序列，与 INSERT 的加锁顺序一致。
            LOCK TABLE mc_merchants IN SHARE ROW EXCLUSIVE MODE;
            ALTER SEQUENCE mc_merchants_id_seq START WITH 10000;
            SELECT GREATEST(
                10000,
                (SELECT MAX(id) FROM mc_merchants) + 1,
                last_value + CASE WHEN is_called THEN 1 ELSE 0 END
            )
            INTO next_id
            FROM mc_merchants_id_seq;
            EXECUTE format('ALTER SEQUENCE mc_merchants_id_seq RESTART WITH %s', next_id);
        END $$"#
    );

    // ── TKEAPI 模型源运营升级：绑定同账号调用密钥、托管渠道、选品上架绑定与防亏护栏 ──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_resale_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_api_key TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_key_masked TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_key_verified BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_token_id BIGINT",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_token_name TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_token_allowed_models TEXT NOT NULL DEFAULT '[]'",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_token_expires_at TIMESTAMPTZ",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS managed_channel_config_id BIGINT",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS managed_channel_id BIGINT",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS currency_rate DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS auto_sync_interval_minutes BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS price_guard_mode TEXT NOT NULL DEFAULT 'warn'",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS min_balance_pause DOUBLE PRECISION",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS paused_by_balance BIGINT NOT NULL DEFAULT 0",
        r#"CREATE TABLE IF NOT EXISTS tkeapi_model_source_bindings (
            id BIGSERIAL PRIMARY KEY,
            source_id BIGINT NOT NULL,
            remote_mid TEXT NOT NULL,
            remote_model_id TEXT NOT NULL,
            local_model_id BIGINT NOT NULL,
            local_mid TEXT NOT NULL,
            markup_mode TEXT NOT NULL DEFAULT 'fixed',
            markup_value DOUBLE PRECISION NOT NULL DEFAULT 0.0,
            last_remote_effective_discount DOUBLE PRECISION,
            cost_inverted BIGINT NOT NULL DEFAULT 0,
            remote_missing BIGINT NOT NULL DEFAULT 0,
            is_active BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE UNIQUE INDEX IF NOT EXISTS uidx_tms_bindings_source_remote_mid ON tkeapi_model_source_bindings (source_id, remote_mid)",
        "CREATE INDEX IF NOT EXISTS idx_tms_bindings_local_model ON tkeapi_model_source_bindings (local_model_id)"
    );

    once_migration!(
        pool,
        done,
        "model_market_home_plugin_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, category)
           VALUES ('model_market_home', '模型行情首页', '在站点首页展示模型行情，开启时自动停用已启用的站点门户和站点门户增强版。', 0, 'user')
           ON CONFLICT (name) DO NOTHING"#
    );

    // 已启用的行情首页原本允许游客进入，升级时保留其入口；新启用的首页默认要求登录。
    once_migration!(
        pool,
        done,
        "model_market_home_guest_access_v1",
        r#"INSERT INTO plugin_configs (plugin_name, config_key, config_value)
           SELECT name, 'mp_allow_guest', 'true' FROM plugins
           WHERE name = 'model_market_home' AND is_enabled = 1
           ON CONFLICT (plugin_name, config_key) DO NOTHING"#
    );

    once_migration!(pool, done, "model_market_portal_title_v1",
        "UPDATE plugins SET title = '模型站点门户', description = '在站点首页展示模型行情，支持门户内容、导航、页脚和图片存储配置。启用时自动停用其他站点门户。' WHERE name = 'model_market_home'"
    );

    once_migration!(
        pool,
        done,
        "tkeapi_model_source_fx_mode_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS currency_rate_mode TEXT NOT NULL DEFAULT 'auto'"
    );

    // ── TKEAPI 模型源 2 位唯一源编号：上架模型生成 "{source_code}-{remote_mid}"，彻底隔离跨源与本站 MID 撞号 ──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_code_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS source_code TEXT NOT NULL DEFAULT ''",
        "CREATE UNIQUE INDEX IF NOT EXISTS uidx_tms_sources_code ON tkeapi_model_sources (source_code) WHERE source_code <> ''"
    );

    // ── Seedance2.5官方计费补 4k 档单价：缺失时 4k 请求兜底取最高价档（77 元/M），官方为 31/19 元/M ──
    once_migration!(
        pool,
        done,
        "seedance25_billing_4k_rate_v1",
        r#"UPDATE billing_rules
        SET extended_config = jsonb_set(
              extended_config::jsonb,
              '{resolution_rates,4k}',
              '{"with_video":19,"without_video":31}'::jsonb,
              true
            )::text,
            updated_at = CURRENT_TIMESTAMP
        WHERE is_system = 1
          AND (name = 'Seedance2.5官方计费' OR pid = '73119')
          AND extended_config IS NOT NULL
          AND BTRIM(extended_config) LIKE '{%'
          AND jsonb_typeof(extended_config::jsonb -> 'resolution_rates') = 'object'
          AND NOT (extended_config::jsonb -> 'resolution_rates' ? '4k')"#
    );

    // ── TKEAPI 模型源运营专属内置直通转发规则：原路径透传至上游 TKEAPI 网关，消除跨站随机 EID 撞号与云签名冲突 ──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_forward_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT 'TKEAPI 模型源直通', 'tkeapi',
               '供「TKEAPI模型源运营」上架模型使用的专属直通转发规则：原路径透传至上游 TKEAPI 网关（兼容 OpenAI 及各厂商原生协议，自动映射路径与请求体模型名），统一 Bearer 鉴权，异步任务统一走 /v1/tasks/${task_id} 轮询。',
               '{"target_type":"tkeapi","auth_type":"bearer","poll_path":"/v1/tasks/${task_id}"}',
               '通用', 1, '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = 'TKEAPI 模型源直通')"#
    );

    // ── TKEAPI 模型源插件专用密钥：每用户唯一一把（only_playground_2026 = 1），仅限插件出站中继使用 ──
    once_migration!(
        pool,
        done,
        "model_source_dedicated_token_unique_v1",
        r#"CREATE UNIQUE INDEX IF NOT EXISTS uidx_api_tokens_model_source_dedicated
           ON api_tokens (user_id)
           WHERE only_playground_2026 = 1 AND name = 'TKEAPI模型源'"#
    );

    // ── TKEAPI 模型源绑定分时段/限时折扣同步开关：1=完全同步上游分时段/限时计划，0=按上游峰值成本保底 ──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_sync_schedule_v1",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS sync_discount_schedule BIGINT NOT NULL DEFAULT 1"
    );

    // ── 上游模型源与上游渠道预设多域名容灾：绑定备用站点地址列表，主域名不通时自动切换 ──
    once_migration!(
        pool,
        done,
        "multi_domain_backup_base_urls_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS backup_base_urls TEXT NOT NULL DEFAULT '[]'",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS backup_base_urls TEXT NOT NULL DEFAULT '[]'"
    );

    // ── 清理 models / model_library 历史废弃列（group_ratios、is_system）并补齐 models.mid 查询索引 ──
    once_migration!(
        pool,
        done,
        "models_drop_legacy_cols_and_mid_index_v1",
        "CREATE INDEX IF NOT EXISTS idx_models_mid ON models (mid)",
        "ALTER TABLE models DROP COLUMN IF EXISTS group_ratios",
        "ALTER TABLE models DROP COLUMN IF EXISTS is_system",
        "ALTER TABLE model_library DROP COLUMN IF EXISTS group_ratios",
        "ALTER TABLE model_library DROP COLUMN IF EXISTS is_system"
    );

    // ── 聊天模型缓存命中率控制策略（models 独有运营配置，默认空串关闭，不影响 model_library） ──
    once_migration!(
        pool,
        done,
        "models_cache_hit_policy_v1",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS cache_hit_policy TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN models.cache_hit_policy IS '聊天模型缓存命中控制 JSON（read_max_pct），空串保持上游原样透传'"
    );

    // ── Google Gemini 双协议直通聊天预设规则（OpenAI Chat + Google 原生均原样直通，Bearer 鉴权；保留存量 x-goog-api-key 规则零回归） ──
    once_migration!(
        pool,
        done,
        "google_gemini_dual_passthrough_forward_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT 'Google Gemini 双协议直通 (OpenAI+原生 / Bearer)', 'gemini',
               '支持 OpenAI Chat (/v1/chat/completions) 与 Google 原生 (/v1(beta)/models/:generateContent、:streamGenerateContent、/interactions) 双协议原样直通，统一 Bearer 鉴权',
               '{"target_type":"gemini","path_passthrough":["/v1/chat/completions"],"path_rewrites":[{"old":"/v1/models/${model}:generateContent","new":"/v1/models/${model}:generateContent"},{"old":"/v1/models/${model}:streamGenerateContent","new":"/v1/models/${model}:streamGenerateContent"},{"old":"/v1beta/models/${model}:generateContent","new":"/v1beta/models/${model}:generateContent"},{"old":"/v1beta/models/${model}:streamGenerateContent","new":"/v1beta/models/${model}:streamGenerateContent"},{"old":"/v1beta/interactions","new":"/v1beta/interactions"},{"old":"/v1/interactions","new":"/v1/interactions"}],"auth_type":"bearer"}',
               '聊天', 1, '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = 'Google Gemini 双协议直通 (OpenAI+原生 / Bearer)')"#
    );

    once_migration!(
        pool,
        done,
        "announcement_target_audiences_v1",
        "ALTER TABLE announcements ADD COLUMN IF NOT EXISTS target_audiences TEXT[] NOT NULL DEFAULT ARRAY['all']"
    );

    // ── 插件更名：API接口托管路由 -> 上号API接口托管路由（存量与新库统一更新，不覆盖管理员手动自定义名称） ──
    once_migration!(
        pool,
        done,
        "api_hosting_plugin_rename_v1",
        "UPDATE plugins SET title = '上号API接口托管路由', updated_at = CURRENT_TIMESTAMP WHERE name = 'api_hosting' AND title IN ('API接口托管路由', 'API 接口托管路由')"
    );

    // ── API接口托管路由：可供给路由模型支持收购价下限（min_supply_discount，0 表示不设下限） ──
    once_migration!(
        pool,
        done,
        "api_hosting_policy_min_discount_v1",
        "ALTER TABLE hosting_model_policies ADD COLUMN IF NOT EXISTS min_supply_discount DOUBLE PRECISION NOT NULL DEFAULT 0.0"
    );

    // ── 创作中心2026团队资产归属创建者（1B 个人聚合视图 + 2A 解散留存 + 4A 全员对话）：补充按 team_id 的部分索引 ──
    once_migration!(
        pool,
        done,
        "pg2026_team_owner_retention_indexes_v1",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_assets_team_created ON playground_2026_assets (team_id, created_at DESC) WHERE is_deleted = 0 AND team_id > 0",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_workflows_team_created ON playground_2026_workflows (team_id, created_at DESC) WHERE is_deleted = 0 AND team_id > 0",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_project_assets_team ON playground_2026_project_assets (team_id) WHERE is_deleted = 0 AND team_id > 0",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_conversations_team_updated ON playground_2026_conversations (team_id, updated_at DESC) WHERE team_id > 0"
    );

    // ── plugin_api_logs 补齐复合索引：消除每日按插件名清理及后台按插件分页查看时的全表顺序扫描 ──
    once_heavy_migration!(
        pool,
        done,
        "plugin_api_logs_name_created_idx_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_plugin_api_logs_name_created ON plugin_api_logs (plugin_name, created_at DESC, id DESC)",
        "ANALYZE plugin_api_logs",
    );

    // ── 创作中心2026工作流画布乐观锁版本号：防多标签页/多窗口并发保存静默覆盖 ──
    once_migration!(
        pool,
        done,
        "pg2026_workflows_canvas_version_v1",
        "ALTER TABLE playground_2026_workflows ADD COLUMN IF NOT EXISTS version BIGINT NOT NULL DEFAULT 1"
    );

    // ── 系统内置模型类型「媒体工具」及其预置二级功能属性（图片增强 / 视频增强 / 声音增强）──
    once_migration!(
        pool,
        done,
        "model_type_media_tools_v1",
        r#"INSERT INTO model_types (name, name_en, sort_order, is_active, is_system, remark, default_features)
           VALUES (
               '媒体工具',
               'Media Tools',
               36,
               1,
               1,
               '图片增强、视频增强与声音增强等媒体处理工具模型',
               '["图片增强","视频增强","声音增强"]'
           )
           ON CONFLICT (name) DO UPDATE SET
               is_system = 1,
               name_en = CASE WHEN COALESCE(model_types.name_en, '') = '' THEN EXCLUDED.name_en ELSE model_types.name_en END,
               remark = CASE WHEN COALESCE(model_types.remark, '') = '' THEN EXCLUDED.remark ELSE model_types.remark END,
               default_features = EXCLUDED.default_features,
               updated_at = CURRENT_TIMESTAMP"#
    );

    // ── 火山 AI MediaKit 扩展：视频插帧（vvi-fi）与深度动作捕捉（vvd-mc）预设模型、计费规则及《火山 MediaKit 视频画质增强》官方路由扩充 ──
    run_once_helper(pool, done, "volc_mediakit_vfi_depth_tools_v1", || {
        crate::db::migrations::helpers::volc_mediakit_image::seed(pool)
    })
    .await;

    // ── 将旧「封装」及类似封装模型类型、火山 AI MediaKit 预置模型统一并入「媒体工具」并删除旧封装类型 ──
    run_once_helper(pool, done, "model_type_encapsulation_to_media_tools_v2", || {
        crate::db::migrations::helpers::volc_mediakit_image::unify_enhance_type(pool)
    })
    .await;

    // ── 火山 AI MediaKit 10 条预置计费规则完全对齐官方：视频按元/分钟（补齐标准/专业版 6K/8K 共 18 档），图像按元/千次（修正背景移除 1.38 元/千次） ──
    run_once_helper(pool, done, "volc_mediakit_official_billing_units_v1", || {
        crate::db::migrations::helpers::volc_mediakit_image::upgrade_mediakit_official_billing_units(
            pool,
        )
    })
    .await;

    // ── TKEAPI 模型源：记录上游调用密钥唯一标识 llm_token_kid（对齐站点高级API以 kid 替代自增 id） ──
    once_migration!(
        pool,
        done,
        "tkeapi_model_sources_llm_token_kid_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS llm_token_kid TEXT NOT NULL DEFAULT ''"
    );

    // ── 站点集群重构为「中台接入」（hub_connector）：移除主站、支持多中台接入与 WebSocket 实时状态 ──
    once_migration!(
        pool,
        done,
        "hub_connector_plugin_v1",
        r#"UPDATE plugins
           SET name = 'hub_connector',
               title = '中台接入',
               description = '将本站点接入一个或多个独立中台，握手后支持 WebSocket 实时状态通道与只读数据上报。',
               admin_menu_title = CASE WHEN COALESCE(admin_menu_title, '') IN ('', '站点集群') THEN '中台接入' ELSE admin_menu_title END,
               admin_menu_default_tab = 'hub',
               updated_at = CURRENT_TIMESTAMP
           WHERE name = 'site_cluster'
             AND NOT EXISTS (SELECT 1 FROM plugins WHERE name = 'hub_connector')"#,
        r#"DELETE FROM plugins WHERE name = 'site_cluster'"#,
        r#"UPDATE plugin_configs
           SET plugin_name = 'hub_connector'
           WHERE plugin_name = 'site_cluster'
             AND NOT EXISTS (
                 SELECT 1 FROM plugin_configs pc
                 WHERE pc.plugin_name = 'hub_connector'
                   AND pc.config_key = plugin_configs.config_key
             )"#,
        r#"DELETE FROM plugin_configs WHERE plugin_name = 'site_cluster'"#,
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
           VALUES (
               'hub_connector',
               '中台接入',
               '将本站点接入一个或多个独立中台，握手后支持 WebSocket 实时状态通道与只读数据上报。',
               0,
               'admin',
               'system_builtin',
               0,
               0,
               '中台接入',
               'hub',
               CURRENT_TIMESTAMP,
               CURRENT_TIMESTAMP
           )
           ON CONFLICT (name) DO NOTHING"#
    );

    // ── 火山音频生成（seed-audio-1.0）转发规则补齐官方原生入口 POST /api/v3/tts/create 自适应透传 ──
    once_migration!(
        pool,
        done,
        "seed_audio_1_native_path_v1",
        r#"UPDATE forward_rules
           SET config_json = '{"target_type":"volcengine_audio_gen","auth_type":"volcengine_tts","path_rewrites":[{"old":"/v1/audio/speech","new":"/api/v3/tts/create"},{"old":"/api/v3/tts/create","new":"/api/v3/tts/create"}]}',
               description = 'OpenAI 语音接口（/v1/audio/speech）或火山原生路径（/api/v3/tts/create）转豆包音频生成 POST /api/v3/tts/create。渠道地址 openspeech.bytedance.com，鉴权 X-Api-Key，模型号在正文 model。',
               updated_at = CURRENT_TIMESTAMP
           WHERE name = '火山音频生成'
             AND category = '音频'"#
    );

    // ── 将存量转发规则中的旧「封装」分类统一收敛为「媒体工具」（小表，毫秒级完成） ──
    run_once_helper(
        pool,
        done,
        "forward_rules_encapsulation_to_media_tools_v1",
        || crate::db::migrations::helpers::volc_mediakit_image::sync_mediakit_forward_rules(pool),
    )
    .await;

    // ── 后台串行重迁移（0 阻塞启动）：将热表 logs 旧「封装」迁为「媒体工具」（冷归档表不洗表；视觉覆盖索引统一由后续 v4 构建并卸旧） ──
    once_heavy_migration!(
        pool,
        done,
        "logs_vision_covering_index_media_tools_v3",
        "UPDATE logs SET action_type = '媒体工具' WHERE action_type = '封装'",
    );

    // ── 系统内置模型类型「媒体工具」增补预置二级功能属性（字幕编辑 / 流畅超帧）──
    once_migration!(
        pool,
        done,
        "model_type_media_tools_features_v2",
        r#"UPDATE model_types
           SET default_features = '["图片增强","视频增强","声音增强","字幕编辑","流畅超帧"]',
               remark = CASE
                   WHEN COALESCE(remark, '') IN ('', '图片增强、视频增强与声音增强等媒体处理工具模型')
                   THEN '图片增强、视频增强、声音增强、字幕编辑与流畅超帧等媒体处理工具模型'
                   ELSE remark
               END,
               updated_at = CURRENT_TIMESTAMP
           WHERE name = '媒体工具'"#
    );

    // ── 创作中心 2026 绑定方案遵循模型 MID 持久化（不删旧 pg_model_id_ 键以兼容蓝绿零停机切流）──
    run_once_helper(
        pool,
        done,
        "playground_2026_persist_mid_scheme_bindings_v1",
        || crate::api::plugins::manager::playground::migrate_pg2026_model_bindings_by_mid(pool),
    )
    .await;

    // ── 营销卡券订单关联充值单号索引（先充值入系统钱包再余额扣款，回调按 payment_no 精准反查）──
    once_migration!(
        pool,
        done,
        "mkt_member_orders_payment_no_idx_v1",
        "CREATE INDEX IF NOT EXISTS idx_mkt_orders_payment_no ON mkt_member_orders (payment_no) WHERE payment_no <> ''",
        "COMMENT ON COLUMN mkt_member_orders.pay_method IS '用户订单统一记为余额支付 balance（先充值再扣款同样为 balance），管理员代发记为 admin；未付款为空'",
        "COMMENT ON COLUMN mkt_member_orders.payment_no IS '经在线充值补足/全额充值再扣款时关联的充值单号 orders.out_trade_no；纯现有余额支付为空'",
        "COMMENT ON COLUMN mkt_member_orders.principal_hold IS '未付款占用或已付款扣减余额时消耗的已返佣充值本金，释放占用或退款销毁回系统钱包时按比例恢复'",
        "COMMENT ON COLUMN mkt_member_orders.redemption_hold IS '未付款占用或已付款扣减余额时消耗的余额兑换码免佣本金，释放占用或退款销毁回系统钱包时按比例恢复'"
    );

    // ── 素材库用户增强插件（file_library）：文件夹、素材元数据与使用记录三表（user_id 统一存 users.uid） ──
    once_migration!(
        pool,
        done,
        "file_library_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
           VALUES (
               'file_library',
               '素材库',
               '通用多模态文件与素材库管理插件，支持图片/视频/音频/文档/文本存储、文件夹组织、团队共享隔离、容量限制与 OpenRouter/OpenAI 兼容 Files API。',
               0,
               'all',
               'user',
               1,
               0,
               '素材库',
               'quota_policy',
               CURRENT_TIMESTAMP,
               CURRENT_TIMESTAMP
           )
           ON CONFLICT (name) DO UPDATE SET
               title = EXCLUDED.title,
               description = EXCLUDED.description,
               category = EXCLUDED.category,
               admin_menu_title = EXCLUDED.admin_menu_title,
               admin_menu_default_tab = EXCLUDED.admin_menu_default_tab"#,
        r#"CREATE TABLE IF NOT EXISTS plugin_file_folders (
               id BIGSERIAL PRIMARY KEY,
               folder_id TEXT NOT NULL UNIQUE,
               user_id TEXT NOT NULL,
               team_id BIGINT NOT NULL DEFAULT 0,
               parent_id BIGINT NOT NULL DEFAULT 0,
               name TEXT NOT NULL,
               description TEXT NOT NULL DEFAULT '',
               sort_order BIGINT NOT NULL DEFAULT 0,
               created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
               updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_file_folders_personal ON plugin_file_folders (user_id, parent_id, name) WHERE team_id = 0",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_file_folders_team ON plugin_file_folders (team_id, parent_id, name) WHERE team_id > 0",
        "CREATE INDEX IF NOT EXISTS idx_file_folders_scope ON plugin_file_folders (team_id, user_id, parent_id, sort_order DESC, id DESC)",
        r#"CREATE TABLE IF NOT EXISTS plugin_file_library (
               id BIGSERIAL PRIMARY KEY,
               file_id TEXT NOT NULL UNIQUE,
               user_id TEXT NOT NULL,
               team_id BIGINT NOT NULL DEFAULT 0,
               folder_id BIGINT NOT NULL DEFAULT 0,
               file_name TEXT NOT NULL,
               logical_path TEXT NOT NULL DEFAULT '',
               media_type TEXT NOT NULL DEFAULT 'other',
               mime_type TEXT NOT NULL DEFAULT 'application/octet-stream',
               ext TEXT NOT NULL DEFAULT '',
               size_bytes BIGINT NOT NULL DEFAULT 0,
               sha256 TEXT NOT NULL DEFAULT '',
               width BIGINT NOT NULL DEFAULT 0,
               height BIGINT NOT NULL DEFAULT 0,
               duration_ms BIGINT NOT NULL DEFAULT 0,
               purpose TEXT NOT NULL DEFAULT 'user_data',
               tags TEXT NOT NULL DEFAULT '',
               remark TEXT NOT NULL DEFAULT '',
               source TEXT NOT NULL DEFAULT 'web',
               storage_provider TEXT NOT NULL DEFAULT '',
               object_key TEXT NOT NULL DEFAULT '',
               file_url TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT 'active',
               ref_count BIGINT NOT NULL DEFAULT 0,
               last_used_at TIMESTAMPTZ,
               expires_at TIMESTAMPTZ,
               created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
               updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE INDEX IF NOT EXISTS idx_file_lib_personal ON plugin_file_library (user_id, status, folder_id, id DESC) WHERE team_id = 0",
        "CREATE INDEX IF NOT EXISTS idx_file_lib_team ON plugin_file_library (team_id, status, folder_id, id DESC) WHERE team_id > 0",
        "CREATE INDEX IF NOT EXISTS idx_file_lib_dedup_personal ON plugin_file_library (user_id, sha256) WHERE team_id = 0 AND status = 'active' AND char_length(sha256) = 64",
        "CREATE INDEX IF NOT EXISTS idx_file_lib_dedup_team ON plugin_file_library (team_id, sha256) WHERE team_id > 0 AND status = 'active' AND char_length(sha256) = 64",
        "CREATE INDEX IF NOT EXISTS idx_file_lib_cleanup ON plugin_file_library (status, expires_at, updated_at)",
        r#"CREATE TABLE IF NOT EXISTS plugin_file_library_logs (
               id BIGSERIAL PRIMARY KEY,
               user_id TEXT NOT NULL DEFAULT '',
               team_id BIGINT NOT NULL DEFAULT 0,
               token_id BIGINT NOT NULL DEFAULT 0,
               file_id TEXT NOT NULL DEFAULT '',
               file_name TEXT NOT NULL DEFAULT '',
               action TEXT NOT NULL DEFAULT '',
               channel TEXT NOT NULL DEFAULT 'web',
               media_type TEXT NOT NULL DEFAULT '',
               size_bytes BIGINT NOT NULL DEFAULT 0,
               status_code BIGINT NOT NULL DEFAULT 200,
               latency_ms BIGINT NOT NULL DEFAULT 0,
               client_ip TEXT NOT NULL DEFAULT '',
               request_payload TEXT NOT NULL DEFAULT '',
               response_payload TEXT NOT NULL DEFAULT '',
               error_message TEXT NOT NULL DEFAULT '',
               created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE INDEX IF NOT EXISTS idx_file_lib_logs_user ON plugin_file_library_logs (user_id, team_id, id DESC)",
        "CREATE INDEX IF NOT EXISTS idx_file_lib_logs_file ON plugin_file_library_logs (file_id, id DESC) WHERE file_id <> ''",
        "CREATE INDEX IF NOT EXISTS idx_file_lib_logs_created ON plugin_file_library_logs (created_at)"
    );

    // ── 火山豆包语音合成 3.0（doubao-seed-tts-3.0）：系统转发规则、1.5元/万字符计费规则、模型库预设及创作中心方案 ──
    run_once_helper(pool, done, "doubao_tts_3_0_v2", || {
        crate::db::migrations::helpers::doubao_tts_3::seed_doubao_tts_3(pool)
    })
    .await;
    // ── 模型渠道分组 / 上游渠道配置 / API 令牌：额度统计方式（0=按站点折后实付价默认不变，1=按模型计费规则原价）──
    once_migration!(
        pool,
        done,
        "quota_billing_mode_v1",
        "ALTER TABLE channels ADD COLUMN IF NOT EXISTS quota_billing_mode BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS quota_billing_mode BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS quota_billing_mode BIGINT NOT NULL DEFAULT 0"
    );

    // ── TKEAPI 模型源：单模型「自动提底价和销售价」覆写模式（0=跟随上游源，1=单独开启，2=单独关闭；仅加点/系数策略支持）──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_auto_raise_both_v1",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS auto_raise_both_mode BIGINT NOT NULL DEFAULT 0"
    );
    once_migration!(pool, done, "artsapi_merchant_payment_v1",
        "INSERT INTO plugins (name,title,description,is_enabled,category,admin_menu_title,admin_menu_default_tab) VALUES ('merchant_pay','商户支付平台','ArtsAPI 商户收款、退款与通知投递',0,'finance','商户支付平台','merchants') ON CONFLICT (name) DO NOTHING",
        "CREATE TABLE IF NOT EXISTS arts_merchants (id BIGSERIAL PRIMARY KEY, app_id TEXT NOT NULL UNIQUE, name TEXT NOT NULL, domain TEXT NOT NULL, return_url TEXT NOT NULL, secret TEXT NOT NULL, currencies TEXT[] NOT NULL, channels TEXT[] NOT NULL DEFAULT '{antom}', accepting BIGINT NOT NULL DEFAULT 0, refunds BIGINT NOT NULL DEFAULT 0, sandbox BIGINT NOT NULL)",
        "CREATE TABLE IF NOT EXISTS arts_endpoints (id BIGSERIAL PRIMARY KEY, app_id TEXT NOT NULL REFERENCES arts_merchants(app_id), url TEXT NOT NULL, secret TEXT NOT NULL, events TEXT[] NOT NULL, verified BIGINT NOT NULL DEFAULT 0, revision BIGINT NOT NULL DEFAULT 0, UNIQUE(app_id,url))",
        "CREATE TABLE IF NOT EXISTS arts_nonces (id BIGSERIAL PRIMARY KEY, app_id TEXT NOT NULL, nonce TEXT NOT NULL, expires_at TIMESTAMPTZ NOT NULL, UNIQUE(app_id,nonce))",
        "CREATE INDEX IF NOT EXISTS idx_arts_nonce_expiry ON arts_nonces(expires_at)",
        "CREATE TABLE IF NOT EXISTS arts_orders (id BIGSERIAL PRIMARY KEY, app_id TEXT NOT NULL REFERENCES arts_merchants(app_id), merchant_order_no TEXT NOT NULL, platform_order_no TEXT NOT NULL UNIQUE, antom_payment_id TEXT UNIQUE, subject TEXT NOT NULL, amount BIGINT NOT NULL CHECK(amount>0), currency TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', received BIGINT NOT NULL DEFAULT 0, checkout_url TEXT, expires_at TIMESTAMPTZ, paid_at TIMESTAMPTZ, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), antom_client TEXT NOT NULL, return_url TEXT NOT NULL, review TEXT, next_check TIMESTAMPTZ DEFAULT now()+interval '2 minutes', UNIQUE(app_id,merchant_order_no))",
        "CREATE TABLE IF NOT EXISTS arts_statements (id BIGSERIAL PRIMARY KEY, platform_order_no TEXT NOT NULL UNIQUE REFERENCES arts_orders(platform_order_no), fee BIGINT NOT NULL, settlement_currency TEXT NOT NULL, net BIGINT NOT NULL, settled_at TIMESTAMPTZ NOT NULL, dispute TEXT)",
        "CREATE TABLE IF NOT EXISTS arts_refunds (id BIGSERIAL PRIMARY KEY, app_id TEXT NOT NULL, platform_order_no TEXT NOT NULL REFERENCES arts_orders(platform_order_no), merchant_refund_no TEXT NOT NULL, platform_refund_no TEXT NOT NULL UNIQUE, antom_refund_id TEXT, amount BIGINT NOT NULL CHECK(amount>0), reason TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'processing', next_check TIMESTAMPTZ DEFAULT now()+interval '2 minutes', completed_at TIMESTAMPTZ, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), UNIQUE(app_id,merchant_refund_no))",
        "CREATE INDEX IF NOT EXISTS idx_arts_orders_due ON arts_orders(next_check) WHERE status='pending'",
        "CREATE INDEX IF NOT EXISTS idx_arts_refunds_due ON arts_refunds(next_check) WHERE status='processing'",
        "CREATE INDEX IF NOT EXISTS idx_arts_refunds_order ON arts_refunds(platform_order_no)",
        "CREATE TABLE IF NOT EXISTS arts_notices (id BIGSERIAL PRIMARY KEY, digest TEXT NOT NULL UNIQUE, payload JSONB NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now())",
        "CREATE TABLE IF NOT EXISTS arts_events (id BIGSERIAL PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, app_id TEXT NOT NULL, event_type TEXT NOT NULL, payload JSONB NOT NULL)",
        "CREATE TABLE IF NOT EXISTS arts_deliveries (id BIGSERIAL PRIMARY KEY, event_id TEXT NOT NULL REFERENCES arts_events(event_id), endpoint_id BIGINT NOT NULL REFERENCES arts_endpoints(id), attempts BIGINT NOT NULL DEFAULT 0, first_at TIMESTAMPTZ, next_at TIMESTAMPTZ DEFAULT now(), result TEXT NOT NULL DEFAULT 'pending', UNIQUE(event_id,endpoint_id))",
        "CREATE INDEX IF NOT EXISTS idx_arts_delivery_due ON arts_deliveries(next_at) WHERE next_at IS NOT NULL",
        "CREATE TABLE IF NOT EXISTS arts_sources (id BIGSERIAL PRIMARY KEY, base_url TEXT NOT NULL, app_id TEXT NOT NULL, secret TEXT NOT NULL, webhook_secret TEXT NOT NULL, callback TEXT NOT NULL, active BIGINT NOT NULL DEFAULT 0, api_verified BIGINT NOT NULL DEFAULT 0, verified BIGINT NOT NULL DEFAULT 0, challenge TEXT, challenge_until TIMESTAMPTZ, currencies TEXT[] NOT NULL DEFAULT '{}', UNIQUE(base_url,app_id))",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_arts_source_active ON arts_sources(active) WHERE active=1",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS arts_source_id BIGINT REFERENCES arts_sources(id), ADD COLUMN IF NOT EXISTS platform_order_no TEXT, ADD COLUMN IF NOT EXISTS arts_minor BIGINT, ADD COLUMN IF NOT EXISTS arts_gift DOUBLE PRECISION, ADD COLUMN IF NOT EXISTS arts_gift_order_no TEXT, ADD COLUMN IF NOT EXISTS arts_request_id TEXT",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_orders_arts_request ON orders(user_id,arts_request_id) WHERE arts_request_id IS NOT NULL",
        "CREATE INDEX IF NOT EXISTS idx_orders_arts_platform ON orders(platform_order_no) WHERE platform_order_no IS NOT NULL",
        "CREATE TABLE IF NOT EXISTS arts_inbox (id BIGSERIAL PRIMARY KEY, source_id BIGINT NOT NULL REFERENCES arts_sources(id), event_id TEXT NOT NULL, payload JSONB NOT NULL, next_at TIMESTAMPTZ DEFAULT now(), error TEXT, UNIQUE(source_id,event_id))",
        "CREATE INDEX IF NOT EXISTS idx_arts_inbox_due ON arts_inbox(next_at) WHERE next_at IS NOT NULL",
        "CREATE TABLE IF NOT EXISTS arts_local_refunds (id BIGSERIAL PRIMARY KEY, merchant_refund_no TEXT NOT NULL UNIQUE, merchant_order_no TEXT NOT NULL, platform_refund_no TEXT, antom_refund_id TEXT, amount BIGINT NOT NULL CHECK(amount>0), cash DOUBLE PRECISION NOT NULL, gift DOUBLE PRECISION NOT NULL, reason TEXT NOT NULL, status TEXT NOT NULL, review_note TEXT, reviewer TEXT, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), next_at TIMESTAMPTZ DEFAULT now())",
        "CREATE INDEX IF NOT EXISTS idx_arts_local_refunds_order ON arts_local_refunds(merchant_order_no)"
    );
    once_migration!(pool, done, "artsapi_merchant_pay_catalog_v2",
        "UPDATE plugins SET title = 'ArtsAPI支付平台', category = 'system_builtin',
             admin_menu_title = CASE WHEN admin_menu_title IN ('', '商户支付平台', '支付商户平台')
                 THEN 'ArtsAPI支付平台' ELSE admin_menu_title END
         WHERE name = 'merchant_pay'"
    );
    once_migration!(pool, done, "artsapi_statement_checks_v1",
        "CREATE TABLE IF NOT EXISTS arts_statement_checks (
            id BIGSERIAL PRIMARY KEY, antom_payment_id TEXT NOT NULL UNIQUE,
            currency TEXT NOT NULL, received BIGINT NOT NULL, refunded BIGINT NOT NULL,
            matched BIGINT NOT NULL CHECK (matched IN (0,1)))"
    );
    once_migration!(pool, done, "artsapi_authorized_gateways_v1",
        "ALTER TABLE arts_orders ADD COLUMN IF NOT EXISTS channel TEXT NOT NULL DEFAULT 'antom', ADD COLUMN IF NOT EXISTS checkout_ref TEXT, ADD COLUMN IF NOT EXISTS channel_payment_id TEXT, ADD COLUMN IF NOT EXISTS crypto_cents BIGINT",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_arts_gateway_checkout ON arts_orders(channel,antom_client,checkout_ref) WHERE checkout_ref IS NOT NULL",
        "ALTER TABLE arts_sources ADD COLUMN IF NOT EXISTS channel TEXT NOT NULL DEFAULT 'antom'",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS arts_channel TEXT"
    );
    once_migration!(pool, done, "artsapi_coupon_checkout_v1",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS arts_coupon_order_no TEXT"
    );

    // ── 聊天模型缓存读取独立折扣：API折扣限价 / 卡券折扣限价 / 全站折扣（默认 1.0 不打折；存量 >1.0 跨币种/加价模型同步托底防亏损）──
    once_migration!(
        pool,
        done,
        "models_cache_read_discounts_v1",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS cache_read_site_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS cache_read_voucher_site_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS cache_read_global_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS cache_read_site_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS cache_read_voucher_site_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS cache_read_global_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "UPDATE models SET cache_read_site_discount = GREATEST(1.0, COALESCE(site_discount, 1.0)), cache_read_voucher_site_discount = GREATEST(1.0, COALESCE(voucher_site_discount, 1.0)), cache_read_global_discount = GREATEST(1.0, COALESCE(global_discount, 1.0), CASE WHEN site_discount_enabled = 1 THEN COALESCE(site_discount, 1.0) ELSE 1.0 END) WHERE site_discount > 1.0 OR voucher_site_discount > 1.0 OR global_discount > 1.0",
        "UPDATE model_library SET cache_read_site_discount = GREATEST(1.0, COALESCE(site_discount, 1.0)), cache_read_voucher_site_discount = GREATEST(1.0, COALESCE(voucher_site_discount, 1.0)), cache_read_global_discount = GREATEST(1.0, COALESCE(global_discount, 1.0), CASE WHEN site_discount_enabled = 1 THEN COALESCE(site_discount, 1.0) ELSE 1.0 END) WHERE site_discount > 1.0 OR voucher_site_discount > 1.0 OR global_discount > 1.0",
        "COMMENT ON COLUMN models.cache_read_site_discount IS '聊天模型缓存读取 API 折扣限价倍率（site_discount_enabled=1 时生效，默认 1.0 不打折）'",
        "COMMENT ON COLUMN models.cache_read_voucher_site_discount IS '聊天模型缓存读取卡券折扣限价倍率（voucher_site_discount_enabled=1 时生效，未开回退缓存读取 API 限价，默认 1.0 不打折）'",
        "COMMENT ON COLUMN models.cache_read_global_discount IS '聊天模型缓存读取全站折扣倍率（global_discount_enabled=1 时生效，默认 1.0 不打折）'"
    );

    // ── TKEAPI 模型源：源默认与单模型用户组访问控制（按权限签名自动分桶托管模型渠道分组）──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_user_groups_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS default_access_mode BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS default_user_groups TEXT NOT NULL DEFAULT '[]'",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS default_exclude_user_groups TEXT NOT NULL DEFAULT '[]'",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS access_scope_mode BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS user_groups TEXT NOT NULL DEFAULT '[]'",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS exclude_user_groups TEXT NOT NULL DEFAULT '[]'"
    );

    // ── 火山方舟音频生成 1.5（doubao-seed-audio-1-5-261128）预设接入，并同步对齐火山语音合成 2.0 / 3.0 转发规则命名与说明 ──
    run_once_helper(pool, done, "doubao_seed_audio_1_5_v1", || {
        crate::db::migrations::helpers::seed_audio_1_5::seed_seed_audio_1_5(pool)
    })
    .await;

    // ── 升级 Doubao 音频生成 1.5 创作方案（4 模式 / 原生端点 / 30 语种 / 字幕与分轨 IO） ──
    run_once_helper(pool, done, "doubao_seed_audio_1_5_scheme_v2", || {
        crate::db::migrations::helpers::seed_audio_1_5::upgrade_seed_audio_1_5_scheme_v2(pool)
    })
    .await;

    // ── MAGI-2 视频生成内置转发规则（兼容 OpenAI / Sand.ai 原生 / Ark 三轨入口） ──
    once_migration!(
        pool,
        done,
        "magi_2_video_forward_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT 'MAGI-2 视频生成', 'magi',
               '兼容 OpenAI、Sand.ai 原生（/v2/generations）与 Ark 兼容三轨入口，自动分流文生/多参与首尾帧并换取免鉴权直链。',
               '{"target_type":"magi_video","path_rewrites":[{"old":"/v1/video/generations","new":"/v2/generations"},{"old":"/compatible/ark/api/v3/contents/generations/tasks","new":"/compatible/ark/api/v3/contents/generations/tasks"}],"auth_type":"bearer"}',
               '视频', 1, '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = 'MAGI-2 视频生成')"#
    );

    // ── 升级 103Token 可灵 V4 转发规则并新增独立的 103Token MAGI-2 转发规则 ──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "token103_kling_v4_and_magi_2_forward_rules_v1",
        r#"UPDATE forward_rules
        SET description = '将 OpenAI 或可灵官方原生请求转换为 103Token 可灵 V4 格式（/v1/wand/kling/*），支持 /v1/wand/kling/tasks/${task_id} 轮询。',
            config_json = '{"target_type":"token103_video","path_rewrites":[{"old":"/v1/video/generations","new":"/v1/wand/kling/text-to-video"},{"old":"/text-to-video/${model}","new":"/v1/wand/kling/text-to-video"},{"old":"/image-to-video/${model}","new":"/v1/wand/kling/image-to-video"},{"old":"/omni-video/${model}","new":"/v1/wand/kling/omni-video"}],"auth_type":"bearer","poll_path":"/v1/wand/kling/tasks/${task_id}"}',
            updated_at = CURRENT_TIMESTAMP
        WHERE name = '103Token 视频生成'
          AND category = '视频'
          AND config_json LIKE '%/v1/videos%'"#,
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT '103Token MAGI-2 视频生成', '103token',
               '供 103Token 平台 MAGI-2 调用，兼容 OpenAI、Sand.ai 原生与 Ark 入口，统一转发至 /api/v3/contents/generations/tasks 并自动轮询。',
               '{"target_type":"token103_magi","path_rewrites":[{"old":"/v1/video/generations","new":"/api/v3/contents/generations/tasks"},{"old":"/v2/generations","new":"/api/v3/contents/generations/tasks"},{"old":"/compatible/ark/api/v3/contents/generations/tasks","new":"/api/v3/contents/generations/tasks"}],"auth_type":"bearer","poll_path":"/api/v3/contents/generations/tasks/${task_id}"}',
               '视频', 1, '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = '103Token MAGI-2 视频生成')"#
    );

    // ── 高可用规则预置模板存量无损补齐（r1~r6）并新增 Seedance 视频官方预置模板（r7） ──
    run_once_helper(
        pool,
        done,
        "ha_rules_backfill_presets_and_seedance_v1",
        || crate::api::plugins::manager::high_availability::seed_missing_preset_rules(pool),
    )
    .await;

    // ── 升级热表统计覆盖索引（INCLUDE 补齐 channel_id, channel_config_id）：根治按子渠 YID/渠道 AID 查日志与 usage_daily_stats 日聚合百万次 Heap Fetch 回表慢查询 ──
    once_heavy_migration!(
        pool,
        done,
        "logs_stat_covering_channel_cols_v7",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_stat_covering_v7 ON logs (created_at DESC) INCLUDE (id, user_id, team_id, channel_id, channel_config_id, cost, pre_deduct_gift, pre_deduct_voucher, coupon_deduct, status_code, is_completed, prompt_tokens, completion_tokens, has_video, action_type, model, token_id)",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_stat_covering_v6",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_created_at_timestamptz",
        "ANALYZE logs",
    );

    // ── 令牌营销双模式结构拆分：独立保留「API 接口对接（自定义模型）」与新增「MCP 服务对接」调用地址及教程列 ──
    once_migration!(
        pool,
        done,
        "token_marketing_dual_mode_columns_v1",
        "ALTER TABLE token_marketing_items ADD COLUMN IF NOT EXISTS mcp_call_url TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE token_marketing_items ADD COLUMN IF NOT EXISTS mcp_video_tutorial TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE token_marketing_items ADD COLUMN IF NOT EXISTS mcp_image_text_tutorial TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN token_marketing_items.call_url IS 'API 接口调用网址（自定义模型对接）'",
        "COMMENT ON COLUMN token_marketing_items.video_tutorial IS 'API 接口视频教程地址'",
        "COMMENT ON COLUMN token_marketing_items.image_text_tutorial IS 'API 接口图文教程（富文本 HTML）'",
        "COMMENT ON COLUMN token_marketing_items.mcp_call_url IS 'MCP 服务调用网址（如 {{base_url}}/mcp）'",
        "COMMENT ON COLUMN token_marketing_items.mcp_video_tutorial IS 'MCP 服务视频教程地址'",
        "COMMENT ON COLUMN token_marketing_items.mcp_image_text_tutorial IS 'MCP 服务图文教程（富文本 HTML）'"
    );

    // ── 令牌营销双模式预设初始化与无损补全（WorkBuddy / 豆包工作 / Cursor / Antigravity / ChatGPT / Cherry Studio / Claude Code / TRAE / Grok / DeepSeek Harness）──
    run_once_helper(pool, done, "token_marketing_dual_mode_presets_v1", || {
        crate::api::token_marketing::seed_dual_mode_presets(pool)
    })
    .await;

    // ── MCP 服务去专用令牌重构：OAuth 绑定用户在「令牌管理」手动创建的常规 API 令牌，并清理历史系统自动生成的「MCP服务」专用密钥 ──
    once_migration!(
        pool,
        done,
        "mcp_service_use_regular_tokens_v1",
        "ALTER TABLE mcp_oauth_codes ADD COLUMN IF NOT EXISTS token_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mcp_oauth_refresh ADD COLUMN IF NOT EXISTS token_id BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mcp_oauth_codes.token_id IS 'OAuth 授权码绑定的常规 API 令牌 ID（api_tokens.id）'",
        "COMMENT ON COLUMN mcp_oauth_refresh.token_id IS 'OAuth 刷新令牌绑定的常规 API 令牌 ID（api_tokens.id）'",
        "UPDATE mcp_oauth_refresh SET revoked = 1 WHERE token_id = 0 AND revoked = 0",
        "DROP INDEX IF EXISTS uidx_api_tokens_mcp_dedicated",
        "DELETE FROM api_tokens WHERE name = 'MCP服务' AND COALESCE(only_playground_2026, 0) = 1",
        r#"UPDATE token_marketing_items
           SET mcp_image_text_tutorial = REPLACE(
               REPLACE(
                   REPLACE(
                       REPLACE(
                           REPLACE(
                               REPLACE(
                                   REPLACE(
                                       mcp_image_text_tutorial,
                                       '（或前往 <code>{{base_url}}/mcp#workbuddy</code> 复制已自动填充专属密钥的完整 JSON）',
                                       '（或前往 <code>{{base_url}}/mcp#workbuddy</code> 选择已有令牌后一键复制完整 JSON）'
                                   ),
                                   '即自动绑定当前账号的「MCP服务」专用密钥',
                                   '选择当前账号在「令牌管理」中创建的可用 API 令牌即可完成绑定'
                               ),
                               '且「MCP服务」专用密钥处于启用状态',
                               '且所绑定的 API 令牌处于启用状态'
                           ),
                           '控制台「令牌管理」中名为 <code>MCP服务</code> 的专用密钥是否处于启用状态；如刚重置过密钥，请在 Cursor 中重新执行登录授权',
                           '授权时绑定的 API 令牌是否仍在「令牌管理」中处于启用状态且未过期；如令牌已删除，请在 Cursor 中重新登录授权并选择新令牌'
                       ),
                       '（或前往 <code>{{base_url}}/mcp</code> 复制专属 MCP 密钥）',
                       ''
                   ),
                   '（或前往 <code>{{base_url}}/mcp</code> 获取专属 MCP 密钥）',
                   ''
               ),
               '或直接访问 <code>{{base_url}}/mcp#harness</code> 一键复制已自动填入专属密钥的完整 YAML 配置',
               '或直接访问 <code>{{base_url}}/mcp#harness</code> 选择已有令牌后一键复制完整 YAML 配置'
           )
           WHERE mcp_image_text_tutorial LIKE '%MCP服务%' OR mcp_image_text_tutorial LIKE '%专属%密钥%'"#
    );

    // ── 令牌营销品牌更新：原 Cursor 已更名为 Grok Build，将库内 Grok 更名为 Grok Build 并无损合并后移除 Cursor ──
    run_once_helper(pool, done, "token_marketing_rename_cursor_to_grok_build_v1", || {
        crate::api::token_marketing::migrate_cursor_to_grok_build(pool)
    })
    .await;

    // ── 站点图标库新增「系统预设」来源说明（system-preset：随系统更新直接同步）──
    once_migration!(
        pool,
        done,
        "site_icons_system_preset_source_v1",
        "COMMENT ON COLUMN site_icons.source IS '图标来源: lobe-icons=从 GitHub 同步 / system-preset=系统预设 / custom=手动上传'"
    );

    // ── 高可用日志新增请求类型快照列（同步瞬时元数据扩展，向后兼容旧槽位 INSERT）──
    once_migration!(
        pool,
        done,
        "ha_usage_logs_action_type_v1",
        "ALTER TABLE ha_usage_logs ADD COLUMN IF NOT EXISTS action_type TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN ha_usage_logs.action_type IS '请求日志类型快照（与 logs.action_type 对齐：图片/视频/媒体工具/聊天/音频/向量/排序/其它）'"
    );

    // ── 高可用日志存量类型回填与高选择性筛选索引（先建新索引再清理重复/旧索引，零无索引窗口）──
    once_heavy_migration!(
        pool,
        done,
        "ha_usage_logs_filter_indexes_v1",
        "UPDATE ha_usage_logs h SET action_type = COALESCE(l.action_type, '') FROM logs l WHERE l.id = h.log_id AND h.action_type = '' AND l.action_type IS NOT NULL AND l.action_type <> ''",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_ha_usage_logs_action_created ON ha_usage_logs (action_type, created_at DESC)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_ha_usage_logs_group_created ON ha_usage_logs (group_aid, created_at DESC) WHERE group_aid IS NOT NULL AND group_aid <> ''",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_ha_usage_logs_fail_created ON ha_usage_logs (created_at DESC) WHERE final_ok = 0",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_ha_usage_logs_retry_created ON ha_usage_logs (created_at DESC) WHERE attempt_count >= 2",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_ha_usage_logs_log_id",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_ha_usage_logs_group_aid",
        "ANALYZE ha_usage_logs",
    );

    // ── 更新「MAGI-2 视频生成」内置转发规则：去除 /miga 前缀改用官方路由并移除重复的 /v2/generations 透传项 ──
    once_migration!(
        pool,
        done,
        "magi_2_video_forward_rule_official_paths_v1",
        r#"UPDATE forward_rules
        SET config_json = '{"target_type":"magi_video","path_rewrites":[{"old":"/v1/video/generations","new":"/v2/generations"},{"old":"/compatible/ark/api/v3/contents/generations/tasks","new":"/compatible/ark/api/v3/contents/generations/tasks"}],"auth_type":"bearer"}',
            updated_at = CURRENT_TIMESTAMP
        WHERE name = 'MAGI-2 视频生成'
          AND category = '视频'
          AND config_json LIKE '%/miga/%'"#
    );

    // ── 聊天模型缓存读取折扣/限价独立开关（默认 0=跟随模型对应限价/折扣；仅当存量已显式配置异于 1.0 且异于常规倍率时自动保留为 1）──
    once_migration!(
        pool,
        done,
        "models_cache_read_discount_switches_v1",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS cache_read_site_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS cache_read_voucher_site_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS cache_read_global_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS cache_read_site_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS cache_read_voucher_site_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS cache_read_global_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "UPDATE models SET \
            cache_read_site_discount_enabled = CASE WHEN ABS(COALESCE(cache_read_site_discount, 1.0) - 1.0) > 1e-6 AND ABS(COALESCE(cache_read_site_discount, 1.0) - COALESCE(site_discount, 1.0)) > 1e-6 THEN 1 ELSE 0 END, \
            cache_read_voucher_site_discount_enabled = CASE WHEN ABS(COALESCE(cache_read_voucher_site_discount, 1.0) - 1.0) > 1e-6 AND ABS(COALESCE(cache_read_voucher_site_discount, 1.0) - COALESCE(voucher_site_discount, 1.0)) > 1e-6 THEN 1 ELSE 0 END, \
            cache_read_global_discount_enabled = CASE WHEN ABS(COALESCE(cache_read_global_discount, 1.0) - 1.0) > 1e-6 AND ABS(COALESCE(cache_read_global_discount, 1.0) - COALESCE(global_discount, 1.0)) > 1e-6 THEN 1 ELSE 0 END \
         WHERE ABS(COALESCE(cache_read_site_discount, 1.0) - 1.0) > 1e-6 OR ABS(COALESCE(cache_read_voucher_site_discount, 1.0) - 1.0) > 1e-6 OR ABS(COALESCE(cache_read_global_discount, 1.0) - 1.0) > 1e-6",
        "UPDATE model_library SET \
            cache_read_site_discount_enabled = CASE WHEN ABS(COALESCE(cache_read_site_discount, 1.0) - 1.0) > 1e-6 AND ABS(COALESCE(cache_read_site_discount, 1.0) - COALESCE(site_discount, 1.0)) > 1e-6 THEN 1 ELSE 0 END, \
            cache_read_voucher_site_discount_enabled = CASE WHEN ABS(COALESCE(cache_read_voucher_site_discount, 1.0) - 1.0) > 1e-6 AND ABS(COALESCE(cache_read_voucher_site_discount, 1.0) - COALESCE(voucher_site_discount, 1.0)) > 1e-6 THEN 1 ELSE 0 END, \
            cache_read_global_discount_enabled = CASE WHEN ABS(COALESCE(cache_read_global_discount, 1.0) - 1.0) > 1e-6 AND ABS(COALESCE(cache_read_global_discount, 1.0) - COALESCE(global_discount, 1.0)) > 1e-6 THEN 1 ELSE 0 END \
         WHERE ABS(COALESCE(cache_read_site_discount, 1.0) - 1.0) > 1e-6 OR ABS(COALESCE(cache_read_voucher_site_discount, 1.0) - 1.0) > 1e-6 OR ABS(COALESCE(cache_read_global_discount, 1.0) - 1.0) > 1e-6",
        "COMMENT ON COLUMN models.cache_read_site_discount_enabled IS '聊天模型缓存读取 API 折扣限价独立开关（0=跟随模型 API 折扣限价，1=单独设置）'",
        "COMMENT ON COLUMN models.cache_read_voucher_site_discount_enabled IS '聊天模型缓存读取卡券折扣限价独立开关（0=跟随模型卡券折扣限价，1=单独设置）'",
        "COMMENT ON COLUMN models.cache_read_global_discount_enabled IS '聊天模型缓存读取全站折扣独立开关（0=跟随模型全站折扣，1=单独设置）'"
    );

    // ── 更新「103Token MAGI-2 视频生成」内置转发规则：上游路径改为 /v1/videos，轮询路径改为 /v1/videos/${task_id} ──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "token103_magi_2_forward_rule_v1_videos_v1",
        r#"UPDATE forward_rules
        SET description = '供 103Token 平台 MAGI-2 调用，兼容 OpenAI、Sand.ai 原生与 Ark 入口，统一转发至 /v1/videos 并经 /v1/videos/${task_id} 自动轮询。',
            config_json = '{"target_type":"token103_magi","path_rewrites":[{"old":"/v1/video/generations","new":"/v1/videos"},{"old":"/v2/generations","new":"/v1/videos"},{"old":"/compatible/ark/api/v3/contents/generations/tasks","new":"/v1/videos"}],"auth_type":"bearer","poll_path":"/v1/videos/${task_id}"}',
            updated_at = CURRENT_TIMESTAMP
        WHERE name = '103Token MAGI-2 视频生成'
          AND category = '视频'
          AND config_json LIKE '%/api/v3/contents/generations/tasks%'"#
    );

    // ── 阿里百炼 HappyWan（happywan / happywan-prime）：官方双向秒价计费规则模板、模型库预设与创作中心 2026 方案 ──
    run_once_helper(pool, done, "happywan_video_presets_v1", || {
        crate::db::migrations::helpers::happywan::seed_happywan(pool)
    })
    .await;

    // ── 发票申请表结构化记录代申请推广员 ID（消除 remark LIKE 子串匹配导致的跨用户发票信息泄露） ──
    once_migration!(
        pool,
        done,
        "user_invoice_requests_agent_user_id_v1",
        "ALTER TABLE user_invoice_requests ADD COLUMN IF NOT EXISTS agent_user_id TEXT NOT NULL DEFAULT ''",
        "CREATE INDEX IF NOT EXISTS idx_user_invoice_requests_agent_user_id ON user_invoice_requests (agent_user_id) WHERE agent_user_id <> ''",
        "UPDATE user_invoice_requests r SET agent_user_id = u.id FROM users u WHERE r.agent_user_id = '' AND r.remark LIKE '[推广团队代申请:%(UID: ' || u.uid || ')]%'",
        "COMMENT ON COLUMN user_invoice_requests.agent_user_id IS '推广团队代申请时的操作员用户 ID（精确等值匹配权限归属）'"
    );

    // ── 转发规则三分类治理（系统内置/自定义/插件内置）与插件独立托管 ──
    once_migration!(
        pool,
        done,
        "forward_rules_plugin_governance_v1",
        "ALTER TABLE forward_rules ADD COLUMN IF NOT EXISTS plugin_name TEXT NOT NULL DEFAULT ''",
        "CREATE INDEX IF NOT EXISTS idx_forward_rules_source_plugin ON forward_rules (is_system, plugin_name)",
        "COMMENT ON COLUMN forward_rules.is_system IS '来源类型：0=自定义，1=系统内置，2=插件内置'",
        "COMMENT ON COLUMN forward_rules.plugin_name IS '归属插件标识（仅 is_system=2 时非空，如 third_party_forward_rules / upstream_asset_relay）'",
        r#"UPDATE forward_rules
           SET is_system = 2,
               plugin_name = 'third_party_forward_rules',
               updated_at = CURRENT_TIMESTAMP
           WHERE name IN (
             '103Token 视频生成',
             '103Token MAGI-2 视频生成',
             'ATP Token 视频生成',
             'Bytefor 视频生成',
             'fal.ai MiniMax H3 Max 参考生视频',
             '腾讯云 EdgeOne MiniMax 视频生成',
             '腾讯云 VOD 可灵视频生成',
             '腾讯云 VOD 火山视频生成',
             '腾讯云 VOD Vidu 视频生成',
             '腾讯云 VOD MiniMax 视频生成'
           )
             AND is_system IN (1, 2)
             AND (is_system <> 2 OR plugin_name <> 'third_party_forward_rules')"#,
        r#"UPDATE forward_rules fr
           SET is_system = 2,
               plugin_name = 'upstream_asset_relay',
               updated_at = CURRENT_TIMESTAMP
           WHERE fr.is_system = 0
             AND (
               fr.name ~ '·转素材#[0-9]+'
               OR fr.config_json ~ '"upstream_asset_convert"\s*:\s*true'
               OR EXISTS (SELECT 1 FROM upstream_asset_bindings b WHERE b.forward_rule_id = fr.id)
             )"#,
        r#"UPDATE plugins
           SET is_enabled = 1, updated_at = CURRENT_TIMESTAMP
           WHERE name = 'upstream_asset_relay'
             AND is_enabled = 0
             AND EXISTS (
               SELECT 1 FROM forward_rules fr
               JOIN models m ON m.is_active = 1 AND m.is_listed = 1
                 AND COALESCE(m.forward_rule_ids, '') ~ ('\m' || fr.id::text || '\M')
               WHERE fr.is_system = 2 AND fr.plugin_name = 'upstream_asset_relay'
             )"#,
        r#"INSERT INTO plugins (
             name, title, description, is_enabled, allowed_levels, category,
             show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab,
             created_at, updated_at
           )
           VALUES (
             'third_party_forward_rules',
             '第三方转发规则',
             '集中管理第三方上游适配转发规则（103Token、ATP、Bytefor、fal.ai、EdgeOne、腾讯云 VOD 等），支持增删改、自定义互迁与补齐预置。',
             CASE WHEN EXISTS (
               SELECT 1 FROM forward_rules fr
               JOIN models m ON m.is_active = 1 AND m.is_listed = 1
                 AND COALESCE(m.forward_rule_ids, '') ~ ('\m' || fr.id::text || '\M')
               WHERE fr.is_system = 2 AND fr.plugin_name = 'third_party_forward_rules'
             ) THEN 1 ELSE 0 END,
             'all',
             'system',
             0, 0, '第三方转发规则', 'rules',
             CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           )
           ON CONFLICT (name) DO UPDATE SET
             title = EXCLUDED.title,
             description = EXCLUDED.description,
             category = EXCLUDED.category,
             allowed_levels = EXCLUDED.allowed_levels,
             admin_menu_default_tab = EXCLUDED.admin_menu_default_tab"#,
        r#"UPDATE forward_rules fr
           SET config_json = (
                 (fr.config_json::jsonb - 'path_rewrite' - 'path_rewrites' - 'path_accept' - 'path_passthrough')
                 || v.routes::jsonb
               )::text,
               updated_at = CURRENT_TIMESTAMP
           FROM (VALUES
             ('DetailX 视频超清修复', '{"path_rewrite":{"old":"/v1/video/generations","new":"/v1/generate"},"path_accept":["/v1/videos"]}'),
             ('103Token MAGI-2 视频生成', '{"path_rewrite":{"old":"/v1/video/generations","new":"/v1/videos"},"path_accept":["/v2/generations","/compatible/ark/api/v3/contents/generations/tasks"]}'),
             ('腾讯云 EdgeOne MiniMax 视频生成', '{"path_rewrite":{"old":"/v1/video/generations","new":"/minimax/v2/video_generation/tpl-3"},"path_accept":["/v2/video_generation"]}'),
             ('火山方舟 多模态向量', '{"path_rewrite":{"old":"/v1/embeddings","new":"/api/v3/embeddings/multimodal"}}'),
             ('火山音频生成', '{"path_rewrite":{"old":"/v1/audio/speech","new":"/api/v3/tts/create"}}'),
             ('火山豆包 语音合成 3.0', '{"path_rewrite":{"old":"/v1/audio/speech","new":"/api/v3/text-to-speech/${voice_id}/streaming"}}'),
             ('火山方舟 音频生成 1.5', '{"path_rewrite":{"old":"/v1/audio/speech","new":"/api/v3/contents/generations"}}'),
             ('阿里百炼 语音合成', '{"path_rewrite":{"old":"/v1/audio/speech","new":"/api/v1/services/audio/tts/SpeechSynthesizer"}}'),
             ('阿里百炼 音频生成', '{"path_rewrite":{"old":"/v1/audio/speech","new":"/api/v1/services/audio/tts/SpeechSynthesizer"}}'),
             ('可灵 Omni 图片 (kling-v3-omni/image-o1)', '{"path_rewrite":{"old":"/v1/images/generations","new":"/v1/images/omni-image"}}'),
             ('腾讯云 TokenHub 混元生图 3.0', '{"path_rewrite":{"old":"/v1/images/generations","new":"/v1/wand/hunyuan-image/v3-generation"}}'),
             ('腾讯云 TokenHub 混元生图 3.5', '{"path_rewrite":{"old":"/v1/images/generations","new":"/v1/wand/hunyuan-image/v35-generation"}}')
           ) AS v(rule_name, routes)
           WHERE fr.name = v.rule_name
             AND fr.is_system IN (1, 2)
             AND COALESCE(TRIM(fr.config_json), '') LIKE '{%'
             AND fr.config_json::jsonb <> ((fr.config_json::jsonb - 'path_rewrite' - 'path_rewrites' - 'path_accept' - 'path_passthrough') || v.routes::jsonb)"#
    );

    // ── 升级热表视觉覆盖索引至 v5（INCLUDE 补齐 task_id）：消除视觉任务列表与计数回表慢查询 ──
    once_heavy_migration!(
        pool,
        done,
        "logs_vision_stat_covering_task_id_v5",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_vision_stat_covering_v5 ON logs (created_at DESC) INCLUDE (id, user_id, team_id, channel_id, channel_config_id, cost, pre_deduct_gift, pre_deduct_voucher, coupon_deduct, status_code, is_completed, prompt_tokens, completion_tokens, has_video, action_type, model, token_id, task_id) WHERE action_type = ANY(ARRAY['图片','视频','媒体工具'])",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_vision_stat_covering_v4",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_vision_stat_covering_v3",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_vision_stat_covering_v2",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_vision_stat_covering_v1",
        "ANALYZE logs",
    );

    // ── 第三方转发规则：新增 Ark V3 兼容无超时与 LoopToken Seedance 视频规则 ──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "third_party_volc_compat_rules_v1",
        r#"INSERT INTO forward_rules (name, rule_type, category, description, config_json, is_active, is_system, plugin_name, eid, sort_order)
           SELECT v.name, v.rule_type, '视频', v.description, v.config_json,
                  1, 2, 'third_party_forward_rules',
                  '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0'), 0
           FROM (VALUES
             ('Ark V3 兼容视频生成', 'ark_compat',
              '适配第三方 Ark V3 兼容视频通道，不传 execution_expires_after，支持跳过安全审核开关',
              '{"target_type":"volcengine_no_expires","path_rewrite":{"old":"/v1/video/generations","new":"/api/v3/contents/generations/tasks"},"auth_type":"bearer"}'),
             ('LoopToken Seedance 视频生成', 'looptoken',
              '适配 LoopToken Seedance 系列（/v1/videos/generations，含 -jm 通道），兼容 OpenAI 与火山方舟入口，轮询 /v1/tasks/${task_id}',
              '{"target_type":"volcengine","path_rewrite":{"old":"/v1/video/generations","new":"/v1/videos/generations"},"path_accept":["/api/v3/contents/generations/tasks"],"poll_path":"/v1/tasks/${task_id}","auth_type":"bearer"}')
           ) AS v(name, rule_type, description, config_json)
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.name = v.name)"#
    );

    // ── TKEAPI 模型源：源级「全源销售模型自动价格同步」开关（0=按单模型独立定价与护栏，1=默认及一键全源自动价格同步）──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_auto_price_sync_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS auto_price_sync BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN tkeapi_model_sources.auto_price_sync IS '全源销售模型自动价格同步开关（0=关闭，1=开启：新上架默认价格同步，支持一键将存量已上架模型同步为价格同步且保留单模型独立改价能力）'"
    );

    // ── TKEAPI 模型源：镜像计费规则按跨币种汇率直接折算为本站币种单价，追踪存量绑定归一化版本（0=旧未折算单价，1=已折算本站币种单价）──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_billing_fx_norm_v1",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS billing_currency_version BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN tkeapi_model_source_bindings.billing_currency_version IS '镜像计费规则币种版本（0=历史未按汇率折算原价，1=已按有效汇率折算为本站币种单价、模型倍率回归纯折扣口径）'"
    );

    // ── TKEAPI 模型源：单模型绑定支持独立定时同步周期与例外关闭自动同步（-1=跟随源站巡检，0=此模型例外关闭自动同步，>0=单模型独立同步间隔分钟）──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_binding_auto_sync_v1",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS auto_sync_minutes BIGINT NOT NULL DEFAULT -1",
        "ALTER TABLE tkeapi_model_source_bindings ADD COLUMN IF NOT EXISTS last_price_synced_at TIMESTAMPTZ",
        "COMMENT ON COLUMN tkeapi_model_source_bindings.auto_sync_minutes IS '单模型定时价格同步策略（-1=跟随上游源巡检频率，0=此模型例外关闭自动同步，1..1440=此模型独立同步间隔分钟数）'",
        "COMMENT ON COLUMN tkeapi_model_source_bindings.last_price_synced_at IS '单模型最近一次执行自动或手动价格对账同步的时间'"
    );

    // ── 支付二维码 60 秒时效：仅屏幕展示的扫码单写入，超时后旧码不可再入账 ──
    once_migration!(
        pool,
        done,
        "orders_qr_expires_at_v1",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS qr_expires_at TIMESTAMPTZ",
        "COMMENT ON COLUMN orders.qr_expires_at IS '屏幕支付二维码失效时间。NULL 表示非扫码单或历史订单；到期未支付的订单状态改为 expired，不再自动入账'"
    );

    once_migration!(
        pool,
        done,
        "merchant_email_sender_name_v1",
        "ALTER TABLE mc_merchants ADD COLUMN IF NOT EXISTS email_sender_name TEXT NOT NULL DEFAULT ''"
    );

    // ── 第三方转发规则：新增 Image Studio 自部署生图/编辑规则（Ming-Image-0.2-Design / H3-image）──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "third_party_image_studio_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, category, description, config_json, is_active, is_system, plugin_name, eid, sort_order)
           SELECT 'Image Studio 图片生成', 'image_studio', '图片',
                  '适配自部署 Image Studio 生图/编辑（Ming-Image-0.2-Design、H3-image），POST /api/generate 纯同步，Cookie 邀请码鉴权',
                  '{"target_type":"image_studio","path_rewrite":{"old":"/v1/images/generations","new":"/api/generate"},"auth_type":"cookie"}',
                  1, 2, 'third_party_forward_rules',
                  '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0'), 0
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.name = 'Image Studio 图片生成')"#
    );

    // ── 火山 MediaKit 图像画质增强：升级为按 tool_version 分档计费（standard=6 / professional=36 / max=240 元/千次）──
    once_migration!(
        pool,
        done,
        "volc_mediakit_image_enhance_version_billing_v1",
        r#"UPDATE billing_rules
           SET billing_type = 'requests', fixed_rate = 240.0, billing_rule = 'volc_image_enhance', pricing_tiers = '[]',
               extended_config = ((CASE WHEN BTRIM(COALESCE(extended_config, '')) LIKE '{%}' THEN extended_config::jsonb ELSE '{}'::jsonb END)
                                  || '{"request_unit":"per_1k","price_table":{"standard":6,"professional":36,"max":240}}'::jsonb)::text,
               updated_at = CURRENT_TIMESTAMP
           WHERE name = '火山 MediaKit 图像画质增强' AND is_system = 1 AND billing_rule <> 'volc_image_enhance'"#
    );

    // ── 第三方转发规则：新增 103Token 阿里百炼视频生成规则（edit+duration=-1 自动探测参考视频时长，终态补齐官方 usage）──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "third_party_token103_dashscope_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, category, description, config_json, is_active, is_system, plugin_name, eid, sort_order)
           SELECT '103Token 阿里百炼视频生成', '103token', '视频',
                  '适配 103Token 阿里百炼视频（HappyWan 等），复用 DashScope 参数转换，edit+duration=-1 自动探测参考视频时长，终态补齐官方 usage，轮询 /ali/api/v1/tasks/${task_id}',
                  '{"target_type":"token103_dashscope","path_rewrite":{"old":"/v1/video/generations","new":"/v1/videos"},"path_accept":["/api/v1/services/aigc/video-generation/video-synthesis"],"poll_path":"/ali/api/v1/tasks/${task_id}","auth_type":"bearer","fast_response":true}',
                  1, 2, 'third_party_forward_rules',
                  '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0'), 0
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.name = '103Token 阿里百炼视频生成')"#
    );

    // ── 开源版物理清理未编入的插件内置转发规则与插件记录（不再仅靠查询隐藏）──
    #[cfg(not(feature = "plugin_third_party_forward_rules"))]
    once_migration!(
        pool,
        done,
        "strip_third_party_forward_rules_os_v1",
        r#"DELETE FROM forward_rules
           WHERE (is_system = 2 AND plugin_name = 'third_party_forward_rules')
              OR (is_system IN (1, 2) AND name IN (
                '103Token 视频生成',
                '103Token MAGI-2 视频生成',
                '103Token 阿里百炼视频生成',
                'Image Studio 图片生成',
                'ATP Token 视频生成',
                'Bytefor 视频生成',
                'fal.ai MiniMax H3 Max 参考生视频',
                '腾讯云 EdgeOne MiniMax 视频生成',
                '腾讯云 VOD 可灵视频生成',
                '腾讯云 VOD 火山视频生成',
                '腾讯云 VOD Vidu 视频生成',
                '腾讯云 VOD MiniMax 视频生成',
                'Ark V3 兼容视频生成',
                'LoopToken Seedance 视频生成'
              ))"#,
        "DELETE FROM plugin_configs WHERE plugin_name = 'third_party_forward_rules'",
        "DELETE FROM plugins WHERE name = 'third_party_forward_rules'"
    );

    #[cfg(not(feature = "commercial_plugins"))]
    once_migration!(
        pool,
        done,
        "strip_upstream_asset_relay_os_v1",
        "DELETE FROM forward_rules WHERE is_system = 2 AND plugin_name = 'upstream_asset_relay'",
        "DELETE FROM plugin_configs WHERE plugin_name = 'upstream_asset_relay'",
        "DELETE FROM plugins WHERE name = 'upstream_asset_relay'"
    );

    // ── 用户账号激活/禁用变更历史：与 users.is_active 翻转写在同一事务，供管理端「用户详细」展示 ──
    once_migration!(
        pool,
        done,
        "user_status_logs_v1",
        r#"CREATE TABLE IF NOT EXISTS user_status_logs (
            id BIGSERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            old_status BIGINT NOT NULL DEFAULT 0,
            new_status BIGINT NOT NULL DEFAULT 0,
            operator TEXT NOT NULL DEFAULT '',
            operator_id TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'admin',
            remark TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE user_status_logs IS '用户账号激活/禁用变更历史'",
        "COMMENT ON COLUMN user_status_logs.old_status IS '变更前状态：1=激活，0=禁用'",
        "COMMENT ON COLUMN user_status_logs.new_status IS '变更后状态：1=激活，0=禁用'",
        "COMMENT ON COLUMN user_status_logs.source IS '变更来源: admin=管理员手动, marketing=推广负责人, system=系统自动'",
        "CREATE INDEX IF NOT EXISTS idx_user_status_logs_user_id ON user_status_logs(user_id)",
        "CREATE INDEX IF NOT EXISTS idx_user_status_logs_created_at ON user_status_logs(created_at DESC)"
    );

    // ── API 令牌显式类型列（standard=常规调用密钥，model_source=TKEAPI模型源插件专用密钥），移除单用户仅一把限制以支持多源独立签发与一次明文契约 ──
    once_migration!(
        pool,
        done,
        "api_tokens_token_type_v1",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS token_type TEXT NOT NULL DEFAULT 'standard'",
        "COMMENT ON COLUMN api_tokens.token_type IS '令牌类型: standard=常规调用密钥, model_source=TKEAPI模型源插件专用密钥'",
        r#"UPDATE api_tokens
           SET token_type = 'model_source'
           WHERE only_playground_2026 = 1
             AND name = 'TKEAPI模型源'
             AND token_type = 'standard'"#,
        "DROP INDEX IF EXISTS uidx_api_tokens_model_source_dedicated"
    );

    // ── 第三方存储插件（系统增强插件）：托管腾讯云 VOD 等商业扩展对象存储；已有 VOD 配置的站点自动启用，全新站点默认关闭 ──
    #[cfg(feature = "plugin_third_party_storage")]
    once_migration!(
        pool,
        done,
        "third_party_storage_plugin_v1",
        r#"INSERT INTO plugins (
             name, title, description, is_enabled, allowed_levels, category,
             show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab,
             created_at, updated_at
           )
           VALUES (
             'third_party_storage',
             '第三方存储',
             '扩展第三方对象存储引擎（如腾讯云 VOD 云点播零带宽拉取存储），开启后可在对象存储设置中添加并使用插件内置存储服务商。',
             CASE WHEN EXISTS (
               SELECT 1 FROM settings
               WHERE key = 'storage_settings'
                 AND COALESCE(value, '') ~ '"provider"\s*:\s*"vod"'
             ) OR EXISTS (
               SELECT 1 FROM plugin_configs
               WHERE (config_key = 'default_provider' AND LOWER(TRIM(config_value)) = 'vod')
                  OR (config_key = 'vod_bucket' AND TRIM(config_value) <> '')
             ) THEN 1 ELSE 0 END,
             'all',
             'system',
             0, 0, '第三方存储', 'providers',
             CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           )
           ON CONFLICT (name) DO UPDATE SET
             title = EXCLUDED.title,
             description = EXCLUDED.description,
             category = EXCLUDED.category,
             allowed_levels = EXCLUDED.allowed_levels,
             admin_menu_default_tab = EXCLUDED.admin_menu_default_tab"#
    );

    #[cfg(not(feature = "plugin_third_party_storage"))]
    once_migration!(
        pool,
        done,
        "strip_third_party_storage_os_v1",
        "DELETE FROM plugin_configs WHERE plugin_name = 'third_party_storage'",
        "DELETE FROM plugins WHERE name = 'third_party_storage'"
    );

    // ── 第三方转发规则：新增数眼 MAGI-2 视频生成 ──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "third_party_shuyan_magi_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, category, description, config_json, is_active, is_system, plugin_name, eid, sort_order)
           SELECT '数眼 MAGI-2 视频生成', 'shuyan', '视频',
                  '数眼 MAGI-2（渠道 https://platform.shuyanai.com），兼容 OpenAI、原生 /magi/v2/generations 与 Ark /api/v3/contents/generations/tasks，自动分流与轮询',
                  '{"target_type":"magi_video","path_accept":["/v2/generations"],"path_rewrites":[{"old":"/v1/video/generations","new":"/magi/v2/generations"},{"old":"/compatible/ark/api/v3/contents/generations/tasks","new":"/api/v3/contents/generations/tasks"}],"auth_type":"bearer"}',
                  1, 2, 'third_party_forward_rules',
                  '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0'), 0
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.name = '数眼 MAGI-2 视频生成')"#
    );

    // ── 第三方转发规则：新增 LoopToken 可灵 4.5 视频生成 ──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "third_party_looptoken_kling_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, category, description, config_json, is_active, is_system, plugin_name, eid, sort_order)
           SELECT 'LoopToken 可灵 4.5 视频生成', 'looptoken', '视频',
                  'LoopToken 可灵 4.5，兼容可灵原生与 OpenAI 入口及样片转正，转发 /v1/videos/generations，轮询 /v1/tasks/${task_id}',
                  '{"target_type":"looptoken_kling","path_rewrite":{"old":"/v1/video/generations","new":"/v1/videos/generations"},"path_accept":["/text-to-video/${model}","/image-to-video/${model}","/omni-video/${model}"],"poll_path":"/v1/tasks/${task_id}","auth_type":"bearer"}',
                  1, 2, 'third_party_forward_rules',
                  '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0'), 0
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.name = 'LoopToken 可灵 4.5 视频生成')"#
    );

    // ── TKEAPI 模型源：源站镜像模式（全站唯一互斥部分索引、镜像定价/屏蔽/防误杀/还原快照与异步任务进度表）──
    once_migration!(
        pool,
        done,
        "tkeapi_model_source_mirror_v1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS mirror_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS mirror_pricing_mode TEXT NOT NULL DEFAULT 'sync'",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS mirror_markup_value DOUBLE PRECISION NOT NULL DEFAULT 0.0",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS mirror_sync_metadata BIGINT NOT NULL DEFAULT 1",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS mirror_excluded_mids TEXT NOT NULL DEFAULT '[]'",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS mirror_empty_strike BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE tkeapi_model_sources ADD COLUMN IF NOT EXISTS mirror_backup_json TEXT NOT NULL DEFAULT ''",
        "CREATE UNIQUE INDEX IF NOT EXISTS uidx_tms_sources_mirror_enabled ON tkeapi_model_sources (mirror_enabled) WHERE mirror_enabled = 1",
        r#"CREATE TABLE IF NOT EXISTS tkeapi_model_source_mirror_jobs (
            id BIGSERIAL PRIMARY KEY,
            source_id BIGINT NOT NULL,
            action TEXT NOT NULL DEFAULT 'sync_mirror',
            trigger_type TEXT NOT NULL DEFAULT 'manual',
            status TEXT NOT NULL DEFAULT 'queued',
            phase TEXT NOT NULL DEFAULT 'queued',
            total_items BIGINT NOT NULL DEFAULT 0,
            processed_items BIGINT NOT NULL DEFAULT 0,
            created_count BIGINT NOT NULL DEFAULT 0,
            relisted_count BIGINT NOT NULL DEFAULT 0,
            updated_count BIGINT NOT NULL DEFAULT 0,
            delisted_count BIGINT NOT NULL DEFAULT 0,
            excluded_count BIGINT NOT NULL DEFAULT 0,
            skipped_count BIGINT NOT NULL DEFAULT 0,
            cleared_local_models BIGINT NOT NULL DEFAULT 0,
            disabled_other_sources BIGINT NOT NULL DEFAULT 0,
            disabled_manual_channels BIGINT NOT NULL DEFAULT 0,
            guard_triggered BIGINT NOT NULL DEFAULT 0,
            error_message TEXT NOT NULL DEFAULT '',
            warnings_json TEXT NOT NULL DEFAULT '[]',
            started_at TIMESTAMPTZ,
            heartbeat_at TIMESTAMPTZ,
            finished_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_tms_mirror_jobs_source_id ON tkeapi_model_source_mirror_jobs (source_id, id DESC)",
        "CREATE INDEX IF NOT EXISTS idx_tms_mirror_jobs_active ON tkeapi_model_source_mirror_jobs (status) WHERE status IN ('queued', 'running')"
    );

    // ── 模型广场：模型可用度 5 分钟分时增量汇总小表（抗高并发、全 BIGINT） ──
    once_migration!(
        pool,
        done,
        "marketplace_model_availability_buckets_v1",
        r#"CREATE TABLE IF NOT EXISTS marketplace_model_availability_buckets (
            bucket_start TIMESTAMPTZ NOT NULL,
            model_mid TEXT NOT NULL,
            total_count BIGINT NOT NULL DEFAULT 0,
            success_count BIGINT NOT NULL DEFAULT 0,
            rate_limit_count BIGINT NOT NULL DEFAULT 0,
            timeout_count BIGINT NOT NULL DEFAULT 0,
            upstream_error_count BIGINT NOT NULL DEFAULT 0,
            latency_sum_ms BIGINT NOT NULL DEFAULT 0,
            latency_count BIGINT NOT NULL DEFAULT 0,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (bucket_start, model_mid)
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mp_avail_buckets_mid_start ON marketplace_model_availability_buckets (model_mid, bucket_start DESC)"
    );

    // ── 模型管理：落盘 models.last_used_at，支持列表零扫日志表展示模型最后调用时间与闲置天数（一次性历史回填剥离至后台重队列） ──
    once_migration!(
        pool,
        done,
        "models_last_used_at_column_v1",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS last_used_at TIMESTAMPTZ",
        "COMMENT ON COLUMN models.last_used_at IS '模型最近一次调用时间（内存节流批量异步落库，不建索引保留 PG HOT 更新且不触碰 updated_at）'"
    );
    once_heavy_migration!(
        pool,
        done,
        "models_last_used_at_backfill_v1",
        // 1. 唯一 model_id 的上架模型：单次扫描近 30 天复用 idx_logs_stat_covering_v7，30 天前历史由第 3 步 usage_daily_stats 兜底
        r#"UPDATE models AS m
           SET last_used_at = GREATEST(COALESCE(m.last_used_at, l.ts), l.ts)
           FROM (
               SELECT s.id, agg.ts
               FROM (
                   SELECT id, model_id, COUNT(*) OVER (PARTITION BY model_id) AS cnt
                   FROM models
                   WHERE is_listed = 1 AND model_id <> ''
               ) s
               JOIN (
                   SELECT model, MAX(created_at) AS ts
                   FROM logs
                   WHERE created_at >= CURRENT_TIMESTAMP - INTERVAL '30 days'
                     AND token_id > 0
                   GROUP BY model
               ) agg ON agg.model = s.model_id
               WHERE s.cnt = 1
           ) l
           WHERE m.id = l.id
             AND (m.last_used_at IS NULL OR m.last_used_at < l.ts)"#,
        // 2. 同 model_id 多变体模型：限定近 30 天内按 model_mid 精确归属，避免跨变体串账与无索引全表扫描
        r#"UPDATE models AS m
           SET last_used_at = GREATEST(COALESCE(m.last_used_at, r.max_ts), r.max_ts)
           FROM (
               SELECT l.model_mid, MAX(l.created_at) AS max_ts
               FROM logs l
               WHERE l.model IN (
                   SELECT model_id
                   FROM models
                   WHERE is_listed = 1 AND model_id <> ''
                   GROUP BY model_id
                   HAVING COUNT(*) > 1
               )
                 AND l.created_at >= CURRENT_TIMESTAMP - INTERVAL '30 days'
                 AND l.token_id > 0
                 AND l.model_mid <> ''
               GROUP BY l.model_mid
           ) r
           WHERE m.is_listed = 1
             AND m.mid = r.model_mid
             AND (m.last_used_at IS NULL OR m.last_used_at < r.max_ts)"#,
        // 3. 热表日志已被冷归档的超期历史模型：兜底从 usage_daily_stats 按唯一 model_id 补齐最后调用日期
        r#"UPDATE models AS m
           SET last_used_at = LEAST((r.max_day::timestamp + INTERVAL '12 hours') AT TIME ZONE 'UTC', CURRENT_TIMESTAMP)
           FROM (
               SELECT model, MAX(stat_date) AS max_day
               FROM usage_daily_stats
               WHERE model IN (
                   SELECT model_id
                   FROM (
                       SELECT model_id, COUNT(*) OVER (PARTITION BY model_id) AS cnt, last_used_at
                       FROM models
                       WHERE is_listed = 1 AND model_id <> ''
                   ) s
                   WHERE s.cnt = 1 AND s.last_used_at IS NULL
               )
               GROUP BY model
           ) r
           WHERE m.is_listed = 1
             AND m.last_used_at IS NULL
             AND m.model_id = r.model"#
    );

    // ── 可灵官方视频与 LoopToken 可灵 4.5 规则补齐样片生正片路由 /draft-to-video/${model} ──
    once_migration!(
        pool,
        done,
        "kling_video_draft_route_v1",
        r#"UPDATE forward_rules fr
           SET config_json = jsonb_set(
                   fr.config_json::jsonb,
                   ARRAY[v.key],
                   (fr.config_json::jsonb -> v.key) || '["/draft-to-video/${model}"]'::jsonb,
                   true
               )::text,
               updated_at = CURRENT_TIMESTAMP
           FROM (VALUES
               ('可灵官方视频', 1, '', 'path_rewrites'),
               ('LoopToken 可灵 4.5 视频生成', 2, 'third_party_forward_rules', 'path_accept')
           ) AS v(name, is_system, plugin_name, key)
           WHERE fr.name = v.name
             AND fr.is_system = v.is_system
             AND fr.plugin_name = v.plugin_name
             AND jsonb_typeof(fr.config_json::jsonb -> v.key) = 'array'
             AND NOT ((fr.config_json::jsonb -> v.key) @> '["/draft-to-video/${model}"]'::jsonb)
             AND NOT ((fr.config_json::jsonb -> v.key) @> '[{"old":"/draft-to-video/${model}"}]'::jsonb)"#
    );

    // ── 第三方转发规则：新增 LoopToken PixVerse V7 视频生成 ──
    #[cfg(feature = "plugin_third_party_forward_rules")]
    once_migration!(
        pool,
        done,
        "third_party_looptoken_pixverse_v7_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, category, description, config_json, is_active, is_system, plugin_name, eid, sort_order)
           SELECT 'LoopToken PixVerse V7 视频生成', 'looptoken', '视频',
                  'LoopToken PixVerse V7（pixverse-v7-jm），OpenAI 入口转发 /v1/videos/generations，轮询 /v1/tasks/${task_id}',
                  '{"target_type":"volcengine","path_rewrite":{"old":"/v1/video/generations","new":"/v1/videos/generations"},"poll_path":"/v1/tasks/${task_id}","auth_type":"bearer"}',
                  1, 2, 'third_party_forward_rules',
                  '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0'), 0
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.name = 'LoopToken PixVerse V7 视频生成')"#
    );

    once_migration!(pool, done, "artsapi_merchant_ownership_v1",
        "ALTER TABLE arts_merchants ADD COLUMN IF NOT EXISTS owner_user_id TEXT REFERENCES users(id) ON DELETE SET NULL",
        "CREATE INDEX IF NOT EXISTS idx_arts_merchant_owner ON arts_merchants(owner_user_id)",
        "CREATE TABLE IF NOT EXISTS arts_owner_changes (
            id BIGSERIAL PRIMARY KEY, app_id TEXT NOT NULL, admin_user_id TEXT NOT NULL,
            previous_user_id TEXT, owner_user_id TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )"
    );
    once_heavy_migration!(pool, done, "artsapi_merchant_ledger_indexes_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_arts_order_created ON arts_orders(app_id,created_at)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_arts_order_paid ON arts_orders(app_id,paid_at) WHERE status='paid'",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_arts_refund_created ON arts_refunds(app_id,created_at)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_arts_refund_completed ON arts_refunds(app_id,completed_at) WHERE status='succeeded'",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_arts_event_order ON arts_events(app_id,(payload->>'platform_order_no'),event_type)"
    );
    once_migration!(pool, done, "artsapi_merchant_channel_fees_v1",
        "ALTER TABLE arts_merchants ADD COLUMN IF NOT EXISTS channel_fee_bps JSONB NOT NULL DEFAULT '{}'",
        "ALTER TABLE arts_orders ADD COLUMN IF NOT EXISTS merchant_fee_bps BIGINT CHECK (merchant_fee_bps BETWEEN 0 AND 10000)"
    );
    once_migration!(pool, done, "artsapi_merchant_allowed_ips_v1",
        "ALTER TABLE arts_merchants ADD COLUMN IF NOT EXISTS allowed_ips TEXT NOT NULL DEFAULT ''"
    );

    // ── 错误收集与替换独立系统增强插件（商业版门控：服务于中继调用、用户端日志与创作中心 2026） ──
    #[cfg(feature = "commercial_plugins")]
    once_migration!(
        pool,
        done,
        "error_mapping_system_plugin_v1",
        r#"INSERT INTO plugins (
             name, title, description, is_enabled, allowed_levels, category,
             show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab,
             created_at, updated_at
           )
           VALUES (
             'error_mapping',
             '错误收集与替换',
             '收集模型调用与创作中心报错，按规则精准替换用户端错误提示（后台保留原文）。',
             1,
             'all',
             'system',
             0, 0, '错误收集与替换', 'rules',
             CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           )
           ON CONFLICT (name) DO UPDATE SET
             title = EXCLUDED.title,
             description = EXCLUDED.description,
             category = EXCLUDED.category,
             admin_menu_title = CASE WHEN plugins.admin_menu_title IN ('', '异常映射') THEN EXCLUDED.admin_menu_title ELSE plugins.admin_menu_title END,
             admin_menu_default_tab = CASE WHEN plugins.admin_menu_default_tab IN ('', 'basic') THEN EXCLUDED.admin_menu_default_tab ELSE plugins.admin_menu_default_tab END"#,
        r#"CREATE TABLE IF NOT EXISTS error_mapping_rules (
             id BIGSERIAL PRIMARY KEY,
             code TEXT NOT NULL UNIQUE,
             title TEXT NOT NULL,
             hint TEXT NOT NULL DEFAULT '',
             relay_message TEXT NOT NULL DEFAULT '',
             relay_status_code BIGINT,
             patterns JSONB NOT NULL DEFAULT '[]'::jsonb,
             example TEXT NOT NULL DEFAULT '',
             apply_playground BIGINT NOT NULL DEFAULT 1,
             apply_relay BIGINT NOT NULL DEFAULT 1,
             enabled BIGINT NOT NULL DEFAULT 1,
             sort_order BIGINT NOT NULL DEFAULT 0,
             hit_count BIGINT NOT NULL DEFAULT 0,
             created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
             updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        r#"CREATE TABLE IF NOT EXISTS error_mapping_unmatched (
             id BIGSERIAL PRIMARY KEY,
             fingerprint TEXT NOT NULL UNIQUE,
             source TEXT NOT NULL DEFAULT 'relay',
             sample_message TEXT NOT NULL,
             last_status_code BIGINT NOT NULL DEFAULT 0,
             last_model TEXT NOT NULL DEFAULT '',
             hit_count BIGINT NOT NULL DEFAULT 1,
             first_seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
             last_seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
           )"#,
        "CREATE INDEX IF NOT EXISTS idx_error_mapping_unmatched_count_time ON error_mapping_unmatched (hit_count DESC, last_seen_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_error_mapping_unmatched_source ON error_mapping_unmatched (source)",
        r#"INSERT INTO plugin_configs (plugin_name, config_key, config_value, updated_at)
           VALUES ('error_mapping', 'relay_collect_enabled', 'true', CURRENT_TIMESTAMP),
                  ('error_mapping', 'relay_replace_enabled', 'true', CURRENT_TIMESTAMP)
           ON CONFLICT (plugin_name, config_key) DO NOTHING"#,
        "DELETE FROM sys_migration_history WHERE id IN ('error_mapping_plugin_v1', 'error_mapping_migrated_from_pg2026_v1', 'error_mapping_relay_preset_templates_v1', 'error_mapping_plugin_title_v2')"
    );
    #[cfg(feature = "commercial_plugins")]
    run_once_helper(pool, done, "error_mapping_seed_and_migrate_v1", || {
        crate::api::plugins::error_mapping::store::migrate_and_seed(pool)
    })
    .await;
    #[cfg(not(feature = "commercial_plugins"))]
    once_migration!(
        pool,
        done,
        "strip_error_mapping_os_v1",
        "DELETE FROM plugin_configs WHERE plugin_name = 'error_mapping'",
        "DELETE FROM plugins WHERE name = 'error_mapping'"
    );

    // ── 高频增长表核心缺失索引（推广佣金 / 团队令牌轮询 / 创作中心2026后台巡检）──
    once_migration!(
        pool,
        done,
        "perf_core_indexes_v1",
        "CREATE INDEX IF NOT EXISTS idx_commissions_user_created ON commissions (user_id, created_at DESC, id DESC)",
        "CREATE INDEX IF NOT EXISTS idx_commissions_user_from ON commissions (user_id, from_user_id)",
        "CREATE INDEX IF NOT EXISTS idx_api_tokens_team_id ON api_tokens (team_id) WHERE team_id > 0",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_assets_error_active ON playground_2026_assets (created_at) WHERE is_deleted = 0 AND status = 'error'",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_assets_b64_preview ON playground_2026_assets (id DESC) WHERE is_deleted = 0 AND preview_url LIKE 'data:%'",
    );

    // ── 系统内置模型类型「3D」及其预置转发规则（OpenAI 兼容原生通道 + 火山方舟 3D 生成）──
    once_migration!(
        pool,
        done,
        "model_type_and_forward_rules_3d_v1",
        r#"INSERT INTO model_types (name, name_en, sort_order, is_active, is_system, remark, default_features)
           VALUES (
               '3D',
               '3D',
               32,
               1,
               1,
               '3D 模型生成与资产构建模型',
               '["图生3D","文生3D","多视图3D","PBR材质"]'
           )
           ON CONFLICT (name) DO UPDATE SET
               is_system = 1,
               is_active = 1,
               name_en = CASE WHEN COALESCE(model_types.name_en, '') = '' THEN EXCLUDED.name_en ELSE model_types.name_en END,
               remark = CASE WHEN COALESCE(model_types.remark, '') = '' THEN EXCLUDED.remark ELSE model_types.remark END,
               default_features = CASE WHEN COALESCE(model_types.default_features, '') IN ('', '[]') THEN EXCLUDED.default_features ELSE model_types.default_features END,
               updated_at = CURRENT_TIMESTAMP"#,
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_active, is_system, eid)
           SELECT 'OpenAI 兼容原生通道 (3D)', 'openai',
                  '3D 生成原生通道',
                  '{"path_rewrite":"/v1/3d/generations"}',
                  '3D', 1, 1, '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0')
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = 'OpenAI 兼容原生通道 (3D)')"#,
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_active, is_system, eid)
           SELECT '火山方舟 3D生成', 'volcengine',
                  '适配火山方舟 tasks 3D 接口（Doubao-Seed3D / 影眸 Hyper3D / 数美 Hitem3D），支持 /v1/3d/generations 与 /api/v3/contents/generations/tasks',
                  '{"target_type":"volcengine_3d","path_rewrite":{"old":"/v1/3d/generations","new":"/api/v3/contents/generations/tasks"},"auth_type":"bearer"}',
                  '3D', 1, 1, '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0')
           WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = '火山方舟 3D生成')"#
    );

    // ── 商业版私有预设模型插件（系统增强插件）：托管蔚领时代 DetailX 等私有预置服务商、模型目录、转发与计费规则 ──
    #[cfg(feature = "commercial_plugins")]
    once_migration!(
        pool,
        done,
        "commercial_preset_models_plugin_v1",
        r#"INSERT INTO plugins (
             name, title, description, is_enabled, allowed_levels, category,
             show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab,
             created_at, updated_at
           )
           VALUES (
             'commercial_preset_models',
             '商业版私有预设模型',
             '托管商业版私有预置服务商、模型目录、转发规则与官方计费规则（如蔚领时代 DetailX 视频超清修复）；开启后才会在模型库、服务商、转发与计费规则中初始化与显示。',
             CASE WHEN EXISTS (
               SELECT 1 FROM models
               WHERE (mid IN ('310009', '310010') OR library_mid IN ('310009', '310010'))
                 AND is_listed = 1
             ) THEN 1 ELSE 0 END,
             'all',
             'system',
             0, 0, '商业版私有预设模型', 'models',
             CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           )
           ON CONFLICT (name) DO UPDATE SET
             title = EXCLUDED.title,
             description = EXCLUDED.description,
             category = EXCLUDED.category,
             allowed_levels = EXCLUDED.allowed_levels,
             admin_menu_default_tab = EXCLUDED.admin_menu_default_tab"#,
        r#"UPDATE forward_rules
           SET is_system = 2,
               plugin_name = 'commercial_preset_models',
               updated_at = CURRENT_TIMESTAMP
           WHERE name = 'DetailX 视频超清修复'
             AND (is_system <> 2 OR plugin_name <> 'commercial_preset_models')"#
    );

    #[cfg(not(feature = "commercial_plugins"))]
    once_migration!(
        pool,
        done,
        "strip_commercial_preset_models_os_v1",
        "DELETE FROM model_library WHERE mid IN ('310009', '310010')",
        r#"DELETE FROM forward_rules fr
           WHERE (
             (fr.is_system = 2 AND fr.plugin_name = 'commercial_preset_models')
             OR (fr.is_system IN (1, 2) AND fr.name = 'DetailX 视频超清修复')
           )
             AND NOT EXISTS (
               SELECT 1 FROM models m
               WHERE COALESCE(m.forward_rule_ids, '') ~ ('\m' || fr.id::text || '\M')
             )"#,
        r#"DELETE FROM billing_rules br
           WHERE br.is_system = 1
             AND br.name IN (
               'DetailX 视频超清修复 (Standard) 官方计费',
               'DetailX 视频超清修复 (Pro) 官方计费'
             )
             AND NOT EXISTS (SELECT 1 FROM models m WHERE m.billing_rule_id = br.id)"#,
        r#"DELETE FROM model_providers mp
           WHERE mp.is_system = 1
             AND lower(btrim(mp.name)) IN ('蔚领时代', 'arklin')
             AND NOT EXISTS (SELECT 1 FROM models m WHERE m.provider_id = mp.id)
             AND NOT EXISTS (SELECT 1 FROM model_library ml WHERE ml.provider_id = mp.id)
             AND NOT EXISTS (SELECT 1 FROM billing_rules br WHERE br.provider_id = mp.id)"#,
        r#"DELETE FROM model_api_providers mp
           WHERE mp.is_system = 1
             AND lower(btrim(mp.name)) IN ('蔚领时代', 'arklin')
             AND NOT EXISTS (SELECT 1 FROM models m WHERE m.api_provider_id = mp.id)
             AND NOT EXISTS (SELECT 1 FROM model_library ml WHERE ml.api_provider_id = mp.id)"#,
        "DELETE FROM plugin_configs WHERE plugin_name = 'commercial_preset_models'",
        "DELETE FROM plugins WHERE name = 'commercial_preset_models'"
    );

    Ok(())
}

pub(crate) const MERCHANT_SNAPSHOT_EVIDENCE_SQL: &str = r#"CREATE OR REPLACE FUNCTION mc_has_merchant_snapshot_evidence(source TEXT) RETURNS BOOLEAN
LANGUAGE plpgsql IMMUTABLE STRICT AS $$
BEGIN
    IF POSITION(chr(34) || 'locked_merchant' || chr(34) IN source) > 0 THEN RETURN TRUE; END IF;
    IF POSITION(chr(92) || 'u' IN source) = 0 THEN RETURN FALSE; END IF;
    RETURN source::jsonb ? 'locked_merchant';
EXCEPTION WHEN data_exception THEN RETURN FALSE;
END $$"#;

async fn merchant_snapshot_evidence(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_snapshot_evidence_v1", MERCHANT_SNAPSHOT_EVIDENCE_SQL);
}

async fn comfyui_merchant_submit_guard(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_submit_guard_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_submit_started BIGINT NOT NULL DEFAULT 0",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'comfyui_request_queue'::regclass AND conname = 'comfyui_mc_submit_started_check') THEN ALTER TABLE comfyui_request_queue ADD CONSTRAINT comfyui_mc_submit_started_check CHECK (mc_submit_started IN (0, 1)) NOT VALID; END IF; END $$"#
    );
}

async fn comfyui_merchant_submit_recovery(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_submit_recovery_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_submit_token UUID",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_recovered_at TIMESTAMPTZ",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_comfyui_mc_submit_token ON comfyui_request_queue(mc_submit_token) WHERE mc_submit_token IS NOT NULL",
        "CREATE INDEX IF NOT EXISTS idx_comfyui_mc_submit_recovery ON comfyui_request_queue(id) WHERE status = 'running' AND mc_submit_started = 1 AND mc_submit_token IS NOT NULL AND COALESCE(prompt_id, '') = ''"
    );
}

async fn comfyui_merchant_submit_protocol(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_submit_protocol_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_submit_guard_version BIGINT NOT NULL DEFAULT 0",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'comfyui_request_queue'::regclass AND conname = 'comfyui_mc_submit_guard_version_check') THEN ALTER TABLE comfyui_request_queue ADD CONSTRAINT comfyui_mc_submit_guard_version_check CHECK (mc_submit_guard_version IN (0, 1)) NOT VALID; END IF; END $$"#
    );
}

async fn comfyui_merchant_delivery_review(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_delivery_review_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_delivery_review BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_delivery_review_at TIMESTAMPTZ",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_delivery_review_task_id TEXT",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'comfyui_request_queue'::regclass AND conname = 'comfyui_mc_delivery_review_check') THEN ALTER TABLE comfyui_request_queue ADD CONSTRAINT comfyui_mc_delivery_review_check CHECK (mc_delivery_review IN (0, 1)) NOT VALID; END IF; END $$"#,
        "CREATE INDEX IF NOT EXISTS idx_comfyui_mc_delivery_review ON comfyui_request_queue(id DESC) WHERE mc_delivery_review <> 0"
    );
}

async fn comfyui_merchant_audit_guard(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_audit_guard_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_audit_submit_started BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_audit_guard_version BIGINT NOT NULL DEFAULT 0",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'comfyui_request_queue'::regclass AND conname = 'comfyui_mc_audit_guard_check') THEN ALTER TABLE comfyui_request_queue ADD CONSTRAINT comfyui_mc_audit_guard_check CHECK (mc_audit_submit_started IN (0, 1) AND mc_audit_guard_version IN (0, 1)) NOT VALID; END IF; END $$"#
    );
}

async fn comfyui_merchant_audit_snapshot(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_audit_snapshot_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_video_audit_snapshot BIGINT",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'comfyui_request_queue'::regclass AND conname = 'comfyui_mc_video_audit_snapshot_check') THEN ALTER TABLE comfyui_request_queue ADD CONSTRAINT comfyui_mc_video_audit_snapshot_check CHECK (mc_video_audit_snapshot IN (0, 1)) NOT VALID; END IF; END $$"#
    );
}

async fn comfyui_merchant_accept_guard(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_accept_guard_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_accept_guard_version BIGINT NOT NULL DEFAULT 0",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'comfyui_request_queue'::regclass AND conname = 'comfyui_mc_accept_guard_check') THEN ALTER TABLE comfyui_request_queue ADD CONSTRAINT comfyui_mc_accept_guard_check CHECK (mc_accept_guard_version IN (0, 1)) NOT VALID; END IF; END $$"#
    );
}

async fn comfyui_merchant_manual_recovery(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_manual_recovery_v1",
        "CREATE TABLE IF NOT EXISTS mc_comfy_manual_recoveries (log_id BIGINT PRIMARY KEY, queue_id BIGINT NOT NULL UNIQUE, merchant_id BIGINT NOT NULL, actor TEXT NOT NULL, charge DOUBLE PRECISION NOT NULL, gift_paid DOUBLE PRECISION NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP)"
    );
}

async fn comfyui_merchant_recovery_source(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_recovery_source_v1",
        "ALTER TABLE mc_comfy_manual_recoveries ADD COLUMN IF NOT EXISTS source TEXT NOT NULL DEFAULT 'manual'",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_comfy_manual_recoveries'::regclass AND conname = 'mc_comfy_recovery_source_check') THEN ALTER TABLE mc_comfy_manual_recoveries ADD CONSTRAINT mc_comfy_recovery_source_check CHECK ((source = 'automatic' AND actor = '') OR (source = 'manual' AND length(trim(actor)) > 0)) NOT VALID; END IF; END $$"#
    );
}

async fn comfyui_merchant_cancel_recovery(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_cancel_recovery_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_cancel_recovery BIGINT NOT NULL DEFAULT 0",
        r#"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'comfyui_request_queue'::regclass AND conname = 'comfyui_mc_cancel_recovery_check') THEN ALTER TABLE comfyui_request_queue ADD CONSTRAINT comfyui_mc_cancel_recovery_check CHECK (mc_cancel_recovery IN (0, 1)) NOT VALID; END IF; END $$"#,
        "CREATE INDEX IF NOT EXISTS idx_comfyui_cancel_recovery ON comfyui_request_queue (id) WHERE mc_cancel_recovery = 1 AND status = 'cancelled' AND log_id IS NOT NULL"
    );
}

async fn comfyui_merchant_submit_route(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "comfyui_merchant_submit_route_v1",
        "ALTER TABLE comfyui_request_queue ADD COLUMN IF NOT EXISTS mc_submit_route BYTEA"
    );
}

#[cfg(test)]
mod comfyui_merchant_submit_migration_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn merchant_submit_guard_migration_is_idempotent() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).connect(&url).await.unwrap();
        let schema = format!("mc_submit_{}", ulid::Ulid::new().to_string().to_lowercase());
        sqlx::raw_sql(&format!("CREATE SCHEMA {schema}; CREATE TABLE {schema}.sys_migration_history (id TEXT PRIMARY KEY); CREATE TABLE {schema}.comfyui_request_queue (id BIGINT PRIMARY KEY, status TEXT NOT NULL DEFAULT 'running', prompt_id TEXT, log_id BIGINT); INSERT INTO {schema}.comfyui_request_queue (id) VALUES (1)")).execute(&pool).await.unwrap();
        let path = schema.clone();
        let isolated = sqlx::postgres::PgPoolOptions::new().max_connections(1).after_connect(move |conn, _| {
            let sql = format!("SET search_path TO {path}");
            Box::pin(async move { sqlx::query(&sql).execute(conn).await?; Ok(()) })
        }).connect(&url).await.unwrap();
        let mut done = HashSet::new();
        comfyui_merchant_submit_guard(&isolated, &mut done).await;
        comfyui_merchant_submit_recovery(&isolated, &mut done).await;
        comfyui_merchant_submit_protocol(&isolated, &mut done).await;
        comfyui_merchant_delivery_review(&isolated, &mut done).await;
        comfyui_merchant_audit_guard(&isolated, &mut done).await;
        comfyui_merchant_audit_snapshot(&isolated, &mut done).await;
        comfyui_merchant_accept_guard(&isolated, &mut done).await;
        comfyui_merchant_manual_recovery(&isolated, &mut done).await;
        sqlx::query("INSERT INTO mc_comfy_manual_recoveries (log_id,queue_id,merchant_id,actor,charge,gift_paid) VALUES (1,1,1,'admin',1,0)").execute(&isolated).await.unwrap();
        comfyui_merchant_recovery_source(&isolated, &mut done).await;
        comfyui_merchant_cancel_recovery(&isolated, &mut done).await;
        comfyui_merchant_submit_route(&isolated, &mut done).await;
        done.clear();
        comfyui_merchant_submit_guard(&isolated, &mut done).await;
        comfyui_merchant_submit_recovery(&isolated, &mut done).await;
        comfyui_merchant_submit_protocol(&isolated, &mut done).await;
        comfyui_merchant_delivery_review(&isolated, &mut done).await;
        comfyui_merchant_audit_guard(&isolated, &mut done).await;
        comfyui_merchant_audit_snapshot(&isolated, &mut done).await;
        comfyui_merchant_accept_guard(&isolated, &mut done).await;
        comfyui_merchant_manual_recovery(&isolated, &mut done).await;
        comfyui_merchant_recovery_source(&isolated, &mut done).await;
        comfyui_merchant_cancel_recovery(&isolated, &mut done).await;
        comfyui_merchant_submit_route(&isolated, &mut done).await;
        let old_source: String = sqlx::query_scalar("SELECT source FROM mc_comfy_manual_recoveries WHERE log_id = 1").fetch_one(&isolated).await.unwrap();
        assert_eq!(old_source, "manual");
        assert!(sqlx::query("UPDATE mc_comfy_manual_recoveries SET source = 'unknown' WHERE log_id = 1").execute(&isolated).await.is_err());
        assert!(sqlx::query("UPDATE mc_comfy_manual_recoveries SET source = 'automatic' WHERE log_id = 1").execute(&isolated).await.is_err());
        let legacy_route: Option<Vec<u8>> = sqlx::query_scalar("SELECT mc_submit_route FROM comfyui_request_queue WHERE id = 1").fetch_one(&isolated).await.unwrap();
        assert!(legacy_route.is_none());
        let cancel_recovery: i64 = sqlx::query_scalar("SELECT mc_cancel_recovery FROM comfyui_request_queue WHERE id = 1").fetch_one(&isolated).await.unwrap();
        assert_eq!(cancel_recovery, 0);
        assert!(sqlx::query("UPDATE comfyui_request_queue SET mc_cancel_recovery = 2 WHERE id = 1").execute(&isolated).await.is_err());
        let value: i64 = sqlx::query_scalar("SELECT mc_submit_started FROM comfyui_request_queue WHERE id = 1").fetch_one(&isolated).await.unwrap();
        assert_eq!(value, 0);
        assert!(sqlx::query("UPDATE comfyui_request_queue SET mc_submit_started = 2 WHERE id = 1").execute(&isolated).await.is_err());
        assert!(sqlx::query("UPDATE comfyui_request_queue SET mc_submit_guard_version = 2 WHERE id = 1").execute(&isolated).await.is_err());
        assert!(sqlx::query("UPDATE comfyui_request_queue SET mc_delivery_review = 2 WHERE id = 1").execute(&isolated).await.is_err());
        assert!(sqlx::query("UPDATE comfyui_request_queue SET mc_audit_submit_started = 2 WHERE id = 1").execute(&isolated).await.is_err());
        let snapshot: Option<i64> = sqlx::query_scalar("SELECT mc_video_audit_snapshot FROM comfyui_request_queue WHERE id = 1").fetch_one(&isolated).await.unwrap();
        assert_eq!(snapshot, None);
        sqlx::query("UPDATE comfyui_request_queue SET mc_video_audit_snapshot = 1 WHERE id = 1").execute(&isolated).await.unwrap();
        assert!(sqlx::query("UPDATE comfyui_request_queue SET mc_video_audit_snapshot = 2 WHERE id = 1").execute(&isolated).await.is_err());
        assert!(sqlx::query("UPDATE comfyui_request_queue SET mc_accept_guard_version = 2 WHERE id = 1").execute(&isolated).await.is_err());
        let token = uuid::Uuid::new_v4();
        sqlx::query("UPDATE comfyui_request_queue SET mc_submit_token = $1 WHERE id = 1").bind(token).execute(&isolated).await.unwrap();
        assert!(sqlx::query("INSERT INTO comfyui_request_queue (id, mc_submit_token) VALUES (2, $1)").bind(token).execute(&isolated).await.is_err());
        isolated.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&pool).await.unwrap();
    }
}

async fn merchant_profit_allocation_policy_snapshot(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(
        pool,
        done,
        "merchant_profit_allocation_policy_snapshot_v1",
        "ALTER TABLE mc_profit_allocations ADD COLUMN IF NOT EXISTS freeze_days BIGINT",
        "ALTER TABLE mc_profit_allocations ADD COLUMN IF NOT EXISTS settlement_timezone TEXT",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_profit_allocations'::regclass AND conname = 'mc_profit_allocation_policy_snapshot_check') THEN
                ALTER TABLE mc_profit_allocations ADD CONSTRAINT mc_profit_allocation_policy_snapshot_check CHECK (
                    (freeze_days IS NULL AND settlement_timezone IS NULL) OR
                    (freeze_days IS NOT NULL AND freeze_days BETWEEN 0 AND 3650 AND settlement_timezone IS NOT NULL AND settlement_timezone <> '')
                ) NOT VALID;
            END IF;
        END $$"#
    );
}

#[cfg(test)]
mod merchant_policy_snapshot_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn migration_registers_and_is_idempotent_with_legacy_rows() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        sqlx::query("CREATE TEMP TABLE sys_migration_history (id TEXT PRIMARY KEY)").execute(&pool).await.unwrap();
        sqlx::query("CREATE TEMP TABLE mc_profit_allocations (event_id BIGINT PRIMARY KEY)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_profit_allocations VALUES (1)").execute(&pool).await.unwrap();
        let mut done = HashSet::new();
        merchant_profit_allocation_policy_snapshot(&pool, &mut done).await;
        assert!(done.contains("merchant_profit_allocation_policy_snapshot_v1"));
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sys_migration_history WHERE id = 'merchant_profit_allocation_policy_snapshot_v1'").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
        let legacy: (Option<i64>, Option<String>) = sqlx::query_as("SELECT freeze_days, settlement_timezone FROM mc_profit_allocations WHERE event_id = 1").fetch_one(&pool).await.unwrap();
        assert_eq!(legacy, (None, None));
        sqlx::query("INSERT INTO mc_profit_allocations (event_id, freeze_days, settlement_timezone) VALUES (2, 3, 'UTC')").execute(&pool).await.unwrap();
        assert!(sqlx::query("INSERT INTO mc_profit_allocations (event_id, freeze_days, settlement_timezone) VALUES (3, NULL, 'UTC')").execute(&pool).await.is_err());
        assert!(sqlx::query("INSERT INTO mc_profit_allocations (event_id, freeze_days, settlement_timezone) VALUES (4, 1, NULL)").execute(&pool).await.is_err());
        assert!(sqlx::query("INSERT INTO mc_profit_allocations (event_id, freeze_days, settlement_timezone) VALUES (5, 3651, 'UTC')").execute(&pool).await.is_err());
        merchant_profit_allocation_policy_snapshot(&pool, &mut done).await;
        done.clear();
        merchant_profit_allocation_policy_snapshot(&pool, &mut done).await;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sys_migration_history WHERE id = 'merchant_profit_allocation_policy_snapshot_v1'").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
    }
}

async fn merchant_profit_report_snapshots(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_profit_report_snapshots_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_profit_report_build_slots (slot BIGINT PRIMARY KEY CHECK (slot BETWEEN 1 AND 4))"#,
        "INSERT INTO mc_profit_report_build_slots (slot) SELECT n FROM generate_series(1, 4) AS n ON CONFLICT DO NOTHING",
        r#"CREATE TABLE IF NOT EXISTS mc_profit_report_slots (slot BIGINT PRIMARY KEY CHECK (slot BETWEEN 1 AND 1000))"#,
        "INSERT INTO mc_profit_report_slots (slot) SELECT n FROM generate_series(1, 1000) AS n ON CONFLICT DO NOTHING",
        r#"CREATE TABLE IF NOT EXISTS mc_profit_report_snapshots (
            id UUID PRIMARY KEY, slot BIGINT NOT NULL UNIQUE REFERENCES mc_profit_report_slots(slot), viewer_id TEXT NOT NULL, merchant_id BIGINT, timezone TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            expires_at TIMESTAMPTZ NOT NULL, from_date DATE, to_date DATE, model_filter TEXT, merchant_filter BIGINT,
            CHECK (merchant_id IS NULL OR merchant_id > 0), CHECK (merchant_filter IS NULL OR merchant_filter > 0),
            CHECK ((merchant_id IS NULL AND model_filter IS NULL) OR (merchant_id IS NOT NULL AND merchant_filter IS NULL)),
            CHECK (from_date IS NULL OR to_date IS NULL OR from_date <= to_date)
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_profit_report_snapshot_rows (
            snapshot_id UUID NOT NULL REFERENCES mc_profit_report_snapshots(id) ON DELETE CASCADE,
            ordinal BIGINT NOT NULL CHECK (ordinal > 0), stat_date DATE NOT NULL, merchant_id BIGINT NOT NULL,
            model_mid TEXT NOT NULL, merchant_name TEXT NOT NULL, charge NUMERIC NOT NULL, base_cost NUMERIC NOT NULL,
            profit NUMERIC NOT NULL, unprocessed BIGINT NOT NULL, PRIMARY KEY (snapshot_id, ordinal)
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mc_profit_report_snapshots_expiry ON mc_profit_report_snapshots(expires_at)",
        "CREATE INDEX IF NOT EXISTS idx_mc_profit_report_owner_cursor ON mc_profit_report_snapshot_rows(snapshot_id, stat_date, md5(model_mid))",
        "CREATE INDEX IF NOT EXISTS idx_mc_profit_report_admin_cursor ON mc_profit_report_snapshot_rows(snapshot_id, stat_date, merchant_id)"
    );
}

async fn merchant_token_quota_reservations(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_token_quota_reservations_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_token_quota_reservations (
            log_id BIGINT PRIMARY KEY CHECK (log_id > 0), token_id BIGINT NOT NULL CHECK (token_id > 0),
            user_id TEXT NOT NULL CHECK (user_id <> ''), merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            amount NUMERIC NOT NULL CHECK (amount >= 0 AND amount < 'Infinity'::numeric AND amount = round(amount, 6)),
            day TEXT NOT NULL CHECK (day <> ''), week TEXT NOT NULL CHECK (week <> ''), month TEXT NOT NULL CHECK (month <> ''),
            token_timezone TEXT NOT NULL CHECK (token_timezone <> ''), timezone_revision BIGINT NOT NULL CHECK (timezone_revision >= 0),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0",
        "CREATE INDEX IF NOT EXISTS idx_mc_token_quota_reservations_token ON mc_token_quota_reservations(token_id)"
    );
}

// Shared by direct and merchant traffic. State: 0 held, 1 review, 2 converted, 3 released;
// target kind: 1 channel, 2 config. Review remains reserved. This schema alone does not enable reservations.
async fn channel_quota_reservation_schema(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "channel_quota_reservation_schema_v1",
        r#"CREATE TABLE IF NOT EXISTS channel_quota_reservation_attempts (
            id BIGSERIAL PRIMARY KEY,
            log_id BIGINT NOT NULL CHECK (log_id > 0), attempt_no BIGINT NOT NULL CHECK (attempt_no > 0),
            user_id TEXT NOT NULL CHECK (user_id <> ''), merchant_id BIGINT NOT NULL CHECK (merchant_id >= 0),
            state BIGINT NOT NULL CHECK (state IN (0, 1, 2, 3)),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (log_id, attempt_no)
        )"#,
        "ALTER SEQUENCE channel_quota_reservation_attempts_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        r#"CREATE TABLE IF NOT EXISTS channel_quota_reservation_targets (
            id BIGSERIAL PRIMARY KEY,
            attempt_id BIGINT NOT NULL REFERENCES channel_quota_reservation_attempts(id),
            target_kind BIGINT NOT NULL CHECK (target_kind IN (1, 2)), target_id BIGINT NOT NULL CHECK (target_id > 0),
            amount NUMERIC NOT NULL CHECK (amount >= 0 AND amount < 'Infinity'::numeric AND amount = round(amount, 6)),
            total_epoch BIGINT NOT NULL CHECK (total_epoch >= 0), daily_epoch BIGINT NOT NULL CHECK (daily_epoch >= 0),
            weekly_epoch BIGINT NOT NULL CHECK (weekly_epoch >= 0), monthly_epoch BIGINT NOT NULL CHECK (monthly_epoch >= 0),
            day TEXT NOT NULL CHECK (day <> ''), week TEXT NOT NULL CHECK (week <> ''), month TEXT NOT NULL CHECK (month <> ''),
            site_timezone TEXT NOT NULL CHECK (site_timezone <> ''), site_timezone_revision BIGINT NOT NULL CHECK (site_timezone_revision >= 0),
            config_reset_hour BIGINT, config_reset_minute BIGINT, config_reset_cooldown BIGINT, config_reset_revision BIGINT,
            UNIQUE (attempt_id, target_kind, target_id)
        )"#,
        "ALTER SEQUENCE channel_quota_reservation_targets_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE INDEX IF NOT EXISTS idx_channel_quota_reservation_targets_target ON channel_quota_reservation_targets (target_kind, target_id, attempt_id)",
        "CREATE INDEX IF NOT EXISTS idx_channel_quota_reservation_attempts_state ON channel_quota_reservation_attempts (state, created_at, id)"
    );
    once_migration!(pool, done, "channel_quota_reservation_state_guard_v2",
        r#"DO $migration$
        BEGIN
            PERFORM pg_advisory_xact_lock(hashtext('channel_quota_reservation_state_guard_v2')::bigint);
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION channel_quota_reservation_state_guard() RETURNS trigger LANGUAGE plpgsql AS $body$
                BEGIN
                    IF TG_OP = 'INSERT' THEN
                        IF NEW.state <> 0 THEN RAISE EXCEPTION 'channel quota reservation must start held'; END IF;
                    ELSE
                        IF (NEW.id, NEW.log_id, NEW.attempt_no, NEW.user_id, NEW.merchant_id, NEW.created_at)
                           IS DISTINCT FROM (OLD.id, OLD.log_id, OLD.attempt_no, OLD.user_id, OLD.merchant_id, OLD.created_at) THEN
                            RAISE EXCEPTION 'channel quota reservation identity is immutable';
                        END IF;
                        IF NEW.state <> OLD.state AND NOT ((OLD.state = 0 AND NEW.state IN (1, 2, 3)) OR (OLD.state = 1 AND NEW.state IN (2, 3))) THEN
                            RAISE EXCEPTION 'invalid channel quota reservation state transition';
                        END IF;
                    END IF;
                    RETURN NEW;
                END
                $body$
            $function$;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_state_guard' AND NOT tgisinternal) THEN
                CREATE TRIGGER channel_quota_reservation_state_guard BEFORE INSERT OR UPDATE ON channel_quota_reservation_attempts FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_state_guard();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_state_guard' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 23 AND tgfoid = 'channel_quota_reservation_state_guard()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid channel quota reservation state guard';
            END IF;
        END $migration$"#
    );
    once_migration!(pool, done, "channel_quota_reservation_evidence_guard_v3",
        r#"DO $migration$
        BEGIN
            PERFORM pg_advisory_xact_lock(hashtext('channel_quota_reservation_evidence_guard_v3')::bigint);
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION channel_quota_reservation_target_guard() RETURNS trigger LANGUAGE plpgsql AS $body$
                DECLARE parent_state BIGINT;
                BEGIN
                    IF TG_OP <> 'INSERT' THEN RAISE EXCEPTION 'channel quota reservation target is immutable'; END IF;
                    SELECT state INTO parent_state FROM channel_quota_reservation_attempts WHERE id = NEW.attempt_id FOR UPDATE;
                    IF parent_state IS DISTINCT FROM 0 THEN RAISE EXCEPTION 'channel quota reservation target requires a held attempt'; END IF;
                    RETURN NEW;
                END
                $body$
            $function$;
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION channel_quota_reservation_no_delete() RETURNS trigger LANGUAGE plpgsql AS $body$
                BEGIN
                    RAISE EXCEPTION 'channel quota reservation evidence cannot be deleted';
                END
                $body$
            $function$;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_targets'::regclass AND tgname = 'channel_quota_reservation_target_guard' AND NOT tgisinternal) THEN
                CREATE TRIGGER channel_quota_reservation_target_guard BEFORE INSERT OR UPDATE OR DELETE ON channel_quota_reservation_targets FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_target_guard();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_attempt_no_delete' AND NOT tgisinternal) THEN
                CREATE TRIGGER channel_quota_reservation_attempt_no_delete BEFORE DELETE ON channel_quota_reservation_attempts FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_no_delete();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_attempt_no_truncate' AND NOT tgisinternal) THEN
                CREATE TRIGGER channel_quota_reservation_attempt_no_truncate BEFORE TRUNCATE ON channel_quota_reservation_attempts FOR EACH STATEMENT EXECUTE FUNCTION channel_quota_reservation_no_delete();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_targets'::regclass AND tgname = 'channel_quota_reservation_target_no_truncate' AND NOT tgisinternal) THEN
                CREATE TRIGGER channel_quota_reservation_target_no_truncate BEFORE TRUNCATE ON channel_quota_reservation_targets FOR EACH STATEMENT EXECUTE FUNCTION channel_quota_reservation_no_delete();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_targets'::regclass AND tgname = 'channel_quota_reservation_target_guard' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 31 AND tgfoid = 'channel_quota_reservation_target_guard()'::regprocedure)
                OR NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_attempt_no_delete' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 11 AND tgfoid = 'channel_quota_reservation_no_delete()'::regprocedure)
                OR NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_attempt_no_truncate' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 34 AND tgfoid = 'channel_quota_reservation_no_delete()'::regprocedure)
                OR NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_targets'::regclass AND tgname = 'channel_quota_reservation_target_no_truncate' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 34 AND tgfoid = 'channel_quota_reservation_no_delete()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid channel quota reservation evidence guard';
            END IF;
        END $migration$"#
    );
    once_migration!(pool, done, "channel_quota_reservation_complete_targets_v4",
        r#"DO $migration$
        BEGIN
            PERFORM pg_advisory_xact_lock(hashtext('channel_quota_reservation_complete_targets_v4')::bigint);
            ALTER TABLE channel_quota_reservation_attempts ADD COLUMN IF NOT EXISTS protocol_version BIGINT NOT NULL DEFAULT 0,
                ADD COLUMN IF NOT EXISTS expected_channel_id BIGINT, ADD COLUMN IF NOT EXISTS expected_config_id BIGINT,
                ADD COLUMN IF NOT EXISTS expected_amount NUMERIC;
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION channel_quota_reservation_protocol_guard() RETURNS trigger LANGUAGE plpgsql AS $body$
                BEGIN
                    IF TG_OP = 'INSERT' THEN
                        IF NEW.protocol_version <> 1 OR NEW.expected_channel_id IS NULL OR NEW.expected_channel_id <= 0
                           OR NEW.expected_config_id IS NULL OR NEW.expected_config_id < 0 OR NEW.expected_amount IS NULL
                           OR NEW.expected_amount < 0 OR NEW.expected_amount >= 'Infinity'::numeric
                           OR NEW.expected_amount <> round(NEW.expected_amount, 6) OR NEW.expected_amount > 18446744073709.551615::numeric THEN
                            RAISE EXCEPTION 'invalid channel quota reservation protocol evidence';
                        END IF;
                    ELSE
                        IF (NEW.protocol_version, NEW.expected_channel_id, NEW.expected_config_id, NEW.expected_amount)
                           IS DISTINCT FROM (OLD.protocol_version, OLD.expected_channel_id, OLD.expected_config_id, OLD.expected_amount) THEN
                            RAISE EXCEPTION 'channel quota reservation protocol evidence is immutable';
                        END IF;
                        IF OLD.protocol_version = 0 AND NEW.state <> OLD.state AND NEW.state IN (2, 3) THEN
                            RAISE EXCEPTION 'legacy channel quota reservation requires review';
                        END IF;
                    END IF;
                    RETURN NEW;
                END
                $body$
            $function$;
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION channel_quota_reservation_target_guard() RETURNS trigger LANGUAGE plpgsql AS $body$
                DECLARE parent_state BIGINT; parent_version BIGINT;
                BEGIN
                    IF TG_OP <> 'INSERT' THEN RAISE EXCEPTION 'channel quota reservation target is immutable'; END IF;
                    SELECT state, protocol_version INTO parent_state, parent_version FROM channel_quota_reservation_attempts WHERE id = NEW.attempt_id FOR UPDATE;
                    IF parent_state IS DISTINCT FROM 0 OR parent_version IS DISTINCT FROM 1 THEN RAISE EXCEPTION 'channel quota reservation target requires a held protocol attempt'; END IF;
                    RETURN NEW;
                END
                $body$
            $function$;
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION channel_quota_reservation_complete_targets() RETURNS trigger LANGUAGE plpgsql AS $body$
                DECLARE attempt_row channel_quota_reservation_attempts%ROWTYPE; target_count BIGINT; channel_count BIGINT; config_count BIGINT;
                BEGIN
                    IF TG_TABLE_NAME = 'channel_quota_reservation_attempts' THEN
                        SELECT * INTO attempt_row FROM channel_quota_reservation_attempts WHERE id = NEW.id;
                    ELSE
                        SELECT * INTO attempt_row FROM channel_quota_reservation_attempts WHERE id = NEW.attempt_id;
                    END IF;
                    IF NOT FOUND THEN RAISE EXCEPTION 'channel quota reservation attempt missing'; END IF;
                    IF attempt_row.protocol_version <> 1 THEN RAISE EXCEPTION 'legacy channel quota reservation targets are frozen'; END IF;
                    SELECT count(*), count(*) FILTER (WHERE target_kind = 1 AND target_id = attempt_row.expected_channel_id AND amount = attempt_row.expected_amount),
                           count(*) FILTER (WHERE target_kind = 2 AND target_id = attempt_row.expected_config_id AND amount = attempt_row.expected_amount)
                    INTO target_count, channel_count, config_count FROM channel_quota_reservation_targets WHERE attempt_id = attempt_row.id;
                    IF channel_count <> 1 OR config_count <> (CASE WHEN attempt_row.expected_config_id > 0 THEN 1 ELSE 0 END)
                       OR target_count <> (CASE WHEN attempt_row.expected_config_id > 0 THEN 2 ELSE 1 END) THEN
                        RAISE EXCEPTION 'channel quota reservation targets incomplete or inconsistent';
                    END IF;
                    RETURN NULL;
                END
                $body$
            $function$;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_protocol_guard' AND NOT tgisinternal) THEN
                CREATE TRIGGER channel_quota_reservation_protocol_guard BEFORE INSERT OR UPDATE ON channel_quota_reservation_attempts FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_protocol_guard();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_attempt_complete' AND NOT tgisinternal) THEN
                CREATE CONSTRAINT TRIGGER channel_quota_reservation_attempt_complete AFTER INSERT ON channel_quota_reservation_attempts DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_complete_targets();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_targets'::regclass AND tgname = 'channel_quota_reservation_target_complete' AND NOT tgisinternal) THEN
                CREATE CONSTRAINT TRIGGER channel_quota_reservation_target_complete AFTER INSERT ON channel_quota_reservation_targets DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_complete_targets();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_protocol_guard' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 23 AND tgfoid = 'channel_quota_reservation_protocol_guard()'::regprocedure)
                OR NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_attempts'::regclass AND tgname = 'channel_quota_reservation_attempt_complete' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 5 AND tgdeferrable AND tginitdeferred AND tgfoid = 'channel_quota_reservation_complete_targets()'::regprocedure)
                OR NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'channel_quota_reservation_targets'::regclass AND tgname = 'channel_quota_reservation_target_complete' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 5 AND tgdeferrable AND tginitdeferred AND tgfoid = 'channel_quota_reservation_complete_targets()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid channel quota reservation complete targets guard';
            END IF;
        END $migration$"#
    );
}

// Pre-transform cascade S1 adapter bodies can contain signed URLs. Keep identity,
// hash, size, and numeric usage only. No log foreign key: deleting a hot log must not drop the row.
async fn merchant_cascade_s1_observations(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_cascade_s1_observations_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_cascade_s1_observations (
            id BIGSERIAL PRIMARY KEY,
            log_id BIGINT NOT NULL CHECK (log_id > 0),
            user_id TEXT NOT NULL CHECK (user_id <> ''),
            merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            gateway_task_id TEXT NOT NULL CHECK (gateway_task_id <> ''),
            poll_task_id TEXT NOT NULL CHECK (poll_task_id <> ''),
            poll_source TEXT NOT NULL CHECK (poll_source IN ('poll_target', 'gateway_fallback')),
            body_sha256 TEXT NOT NULL CHECK (body_sha256 ~ '^[0-9a-f]{64}$'),
            body_bytes BIGINT NOT NULL CHECK (body_bytes >= 0),
            usage_excerpt TEXT NOT NULL CHECK (octet_length(usage_excerpt) <= 1024),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (log_id, body_sha256)
        )"#,
        "ALTER SEQUENCE mc_cascade_s1_observations_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE INDEX IF NOT EXISTS idx_mc_cascade_s1_observations_log ON mc_cascade_s1_observations (log_id, id DESC)",
        r#"CREATE OR REPLACE FUNCTION mc_cascade_s1_observation_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN RAISE EXCEPTION 'cascade s1 observation is immutable'; END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_cascade_s1_observations'::regclass AND tgname = 'mc_cascade_s1_observations_immutable' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_cascade_s1_observations_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON mc_cascade_s1_observations
                FOR EACH STATEMENT EXECUTE FUNCTION mc_cascade_s1_observation_immutable();
            END IF;
        END $$"#
    );
}

#[cfg(test)]
mod merchant_reservation_migration_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_MIGRATION_URL"]
    async fn merchant_task_poll_claims_bind_immutable_attempts() {
        let url = std::env::var("MERCHANT_RESERVATION_MIGRATION_URL").unwrap();
        let parsed = reqwest::Url::parse(&url).unwrap();
        assert_eq!(parsed.host_str(), Some("127.0.0.1"));
        assert!(parsed.path().trim_start_matches('/').starts_with("merchant_goal_reserve_"));
        assert!(parsed.query().is_none());
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).connect(&url).await.unwrap();
        let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = current_schema() AND c.relkind IN ('r', 'p', 'v', 'm', 'f')").fetch_one(&pool).await.unwrap();
        assert_eq!(tables, 0);
        sqlx::query("CREATE TABLE sys_migration_history (id TEXT PRIMARY KEY)").execute(&pool).await.unwrap();
        let mut done = HashSet::new();
        merchant_task_poll_attempts(&pool, &mut done).await;
        done.clear(); merchant_task_poll_attempts(&pool, &mut done).await;
        let attempt = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id, log_id, merchant_id, user_id, gateway_task_id, upstream_task_id, model_mid, channel_id, stage, source, snapshot_sha256) VALUES ($1, 1, 1, 'user', 'gateway', 'upstream', 'model', 1, 0, 'task_status', $2)")
            .bind(attempt).bind("a".repeat(64)).execute(&pool).await.unwrap();
        let other_attempt = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id, log_id, merchant_id, user_id, gateway_task_id, upstream_task_id, model_mid, channel_id, stage, source, snapshot_sha256) SELECT $1, log_id, merchant_id, user_id, gateway_task_id, upstream_task_id, model_mid, channel_id, stage, source, snapshot_sha256 FROM mc_task_poll_attempts WHERE attempt_id = $2")
            .bind(other_attempt).bind(attempt).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_task_poll_claims (log_id, attempt_id) VALUES (1, $1)").bind(attempt).execute(&pool).await.unwrap();
        assert!(sqlx::query("INSERT INTO mc_task_poll_claims (log_id, attempt_id) VALUES (2, $1)").bind(other_attempt).execute(&pool).await.is_err());
        assert!(sqlx::query("INSERT INTO mc_task_poll_claims (log_id, attempt_id) VALUES (1, $1)").bind(other_attempt).execute(&pool).await.is_err());
        sqlx::query("INSERT INTO mc_task_poll_nonterminal_results (attempt_id, status, response_sha256, response_bytes) VALUES ($1, 'pending', $2, 12)")
            .bind(attempt).bind("b".repeat(64)).execute(&pool).await.unwrap();
        assert!(sqlx::query("INSERT INTO mc_task_poll_nonterminal_results (attempt_id, status, response_sha256, response_bytes) VALUES ($1, 'succeeded', $2, 12)")
            .bind(other_attempt).bind("b".repeat(64)).execute(&pool).await.is_err());
        assert!(sqlx::query("UPDATE mc_task_poll_nonterminal_results SET status = 'in_progress' WHERE attempt_id = $1").bind(attempt).execute(&pool).await.is_err());
        assert!(sqlx::query("DELETE FROM mc_task_poll_nonterminal_results WHERE attempt_id = $1").bind(attempt).execute(&pool).await.is_err());
        assert!(sqlx::query("TRUNCATE mc_task_poll_nonterminal_results").execute(&pool).await.is_err());
        assert!(sqlx::query("UPDATE mc_task_poll_attempts SET user_id = 'other' WHERE attempt_id = $1").bind(attempt).execute(&pool).await.is_err());
        assert!(sqlx::query("DELETE FROM mc_task_poll_attempts WHERE attempt_id = $1").bind(attempt).execute(&pool).await.is_err());
        assert!(sqlx::query("TRUNCATE mc_task_poll_attempts CASCADE").execute(&pool).await.is_err());
        done.clear(); merchant_comfyui_review_events(&pool, &mut done).await;
        done.clear(); merchant_comfyui_review_events(&pool, &mut done).await;
        let event = "INSERT INTO mc_comfyui_review_events (log_id, merchant_id, user_id, queue_id, server_id, prompt_id, task_id, kind, fingerprint) VALUES (1,1,'user',1,1,'prompt','task','output_conflict',$1) ON CONFLICT (log_id, queue_id, kind, fingerprint) DO NOTHING";
        assert_eq!(sqlx::query(event).bind("a".repeat(64)).execute(&pool).await.unwrap().rows_affected(), 1);
        assert_eq!(sqlx::query(event).bind("a".repeat(64)).execute(&pool).await.unwrap().rows_affected(), 0);
        assert!(sqlx::query(event).bind("invalid").execute(&pool).await.is_err());
        assert!(sqlx::query("UPDATE mc_comfyui_review_events SET user_id = 'other'").execute(&pool).await.is_err());
        assert!(sqlx::query("DELETE FROM mc_comfyui_review_events").execute(&pool).await.is_err());
        assert!(sqlx::query("TRUNCATE mc_comfyui_review_events").execute(&pool).await.is_err());
    }

    #[tokio::test]
    #[ignore = "requires disposable MERCHANT_RESERVATION_MIGRATION_URL"]
    async fn reservation_schema_is_idempotent_and_rejects_invalid_values() {
        let url = std::env::var("MERCHANT_RESERVATION_MIGRATION_URL").unwrap();
        let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
        assert!(name.starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        sqlx::raw_sql("CREATE TABLE sys_migration_history (id TEXT PRIMARY KEY); CREATE TABLE logs (id BIGINT PRIMARY KEY); CREATE TABLE logs_archive (id BIGINT PRIMARY KEY)").execute(&pool).await.unwrap();
        let mut done = HashSet::new();
        merchant_token_quota_reservations(&pool, &mut done).await;
        done.clear(); merchant_token_quota_reservations(&pool, &mut done).await;
        let history: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sys_migration_history WHERE id = 'merchant_token_quota_reservations_v1'").fetch_one(&pool).await.unwrap();
        assert_eq!(history, 1);
        let insert = "INSERT INTO mc_token_quota_reservations VALUES ($1, 1, 'user', 7, $2::text::numeric, '2026-11-09', '2026-46', '2026-11', 'UTC', 0, now())";
        sqlx::query(insert).bind(1_i64).bind("1.000001").execute(&pool).await.unwrap();
        for (id, amount) in [(2_i64, "-1"), (3, "NaN"), (4, "Infinity"), (5, "0.0000001")] {
            assert!(sqlx::query(insert).bind(id).bind(amount).execute(&pool).await.is_err());
        }
        assert!(sqlx::query(insert).bind(1_i64).bind("1").execute(&pool).await.is_err());
        let indexed: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_indexes WHERE schemaname = current_schema() AND indexname = 'idx_mc_token_quota_reservations_token')").fetch_one(&pool).await.unwrap();
        assert!(indexed);
    }
}

async fn merchant_profit_legacy_insert(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_profit_legacy_insert_v1",
        r#"DO $migration$
        BEGIN
            PERFORM pg_advisory_xact_lock(hashtext('merchant_profit_legacy_insert_v1')::bigint);
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION mc_profit_legacy_insert_guard() RETURNS trigger LANGUAGE plpgsql AS $body$
                BEGIN
                    PERFORM pg_advisory_xact_lock_shared(hashtext('merchant_profit_consumer')::bigint);
                    IF NEW.event_type = '' THEN
                        NEW.event_type := CASE WHEN NEW.charge < 0 THEN 'refund' ELSE 'sale' END;
                    END IF;
                    RETURN NEW;
                END
                $body$
            $function$;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_profit_events'::regclass AND tgname = 'mc_profit_legacy_insert_guard' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_profit_legacy_insert_guard BEFORE INSERT ON mc_profit_events FOR EACH ROW EXECUTE FUNCTION mc_profit_legacy_insert_guard();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_profit_events'::regclass AND tgname = 'mc_profit_legacy_insert_guard' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 7 AND tgfoid = 'mc_profit_legacy_insert_guard()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid merchant profit insert guard';
            END IF;
            ALTER TABLE mc_profit_events ALTER COLUMN event_type SET DEFAULT '';
        END
        $migration$"#
    );
}

#[cfg(test)]
mod merchant_legacy_profit_insert_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn immutable_events_allow_only_processing_and_identity_completion() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
        let control = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let schema = format!("merchant_immutable_{}", ulid::Ulid::new().to_string().to_lowercase());
        sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&control).await.unwrap();
        let search_path = schema.clone();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(move |conn, _| {
            let statement = format!("SET search_path TO {search_path}");
            Box::pin(async move { sqlx::query(&statement).execute(conn).await?; Ok(()) })
        }).connect(&url).await.unwrap();
        sqlx::raw_sql("CREATE TABLE sys_migration_history (id TEXT PRIMARY KEY); CREATE TABLE mc_profit_events (id BIGSERIAL PRIMARY KEY, merchant_id BIGINT NOT NULL, source_log_id BIGINT NOT NULL, state_version BIGINT NOT NULL, model_mid TEXT NOT NULL, charge FLOAT8 NOT NULL, base_cost FLOAT8 NOT NULL, profit FLOAT8 NOT NULL, occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(), processed_at TIMESTAMPTZ, source_user_id TEXT, event_type TEXT NOT NULL DEFAULT 'sale', UNIQUE (source_log_id, state_version))").execute(&pool).await.unwrap();
        let mut done = HashSet::new();
        merchant_profit_legacy_insert(&pool, &mut done).await;
        merchant_profit_event_immutable(&pool, &mut done).await;
        done.clear(); merchant_profit_event_immutable(&pool, &mut done).await;
        let insert = "INSERT INTO mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 10, 1, 'model', 2, 1, 0.5) ON CONFLICT (source_log_id, state_version) DO UPDATE SET source_log_id = EXCLUDED.source_log_id RETURNING id";
        let id: i64 = sqlx::query_scalar(insert).fetch_one(&pool).await.unwrap();
        assert_eq!(sqlx::query_scalar::<_, i64>(insert).fetch_one(&pool).await.unwrap(), id);
        sqlx::query("UPDATE mc_profit_events SET source_user_id = 'buyer', processed_at = now() WHERE id = $1").bind(id).execute(&pool).await.unwrap();
        sqlx::query("UPDATE mc_profit_events SET source_log_id = source_log_id WHERE id = $1").bind(id).execute(&pool).await.unwrap();
        for statement in ["UPDATE mc_profit_events SET charge = 3", "UPDATE mc_profit_events SET source_user_id = 'other'", "UPDATE mc_profit_events SET processed_at = NULL", "UPDATE mc_profit_events SET occurred_at = occurred_at - interval '1 day'", "DELETE FROM mc_profit_events", "TRUNCATE mc_profit_events"] {
            assert!(sqlx::query(statement).execute(&pool).await.is_err(), "{statement}");
        }
        let state: (f64, String, bool) = sqlx::query_as("SELECT charge, source_user_id, processed_at IS NOT NULL FROM mc_profit_events WHERE id = $1").bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(state, (2.0, "buyer".into(), true));
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&control).await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn migration_is_idempotent_and_rejects_disabled_guard() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
        let control = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let schema = format!("merchant_legacy_guard_{}", ulid::Ulid::new().to_string().to_lowercase());
        sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&control).await.unwrap();
        let search_path = schema.clone();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(move |conn, _| {
            let statement = format!("SET search_path TO {search_path}");
            Box::pin(async move { sqlx::query(&statement).execute(conn).await?; Ok(()) })
        }).connect(&url).await.unwrap();
        sqlx::raw_sql("CREATE TABLE sys_migration_history (id TEXT PRIMARY KEY); CREATE TABLE mc_profit_events (id BIGSERIAL PRIMARY KEY, charge FLOAT8 NOT NULL, event_type TEXT NOT NULL DEFAULT 'sale', CHECK ((event_type = 'sale' AND charge >= 0) OR (event_type = 'refund' AND charge <= 0)))").execute(&pool).await.unwrap();
        let mut done = HashSet::new();
        merchant_profit_legacy_insert(&pool, &mut done).await;
        done.clear(); merchant_profit_legacy_insert(&pool, &mut done).await;
        let history: i64 = sqlx::query_scalar("SELECT count(*) FROM sys_migration_history WHERE id = 'merchant_profit_legacy_insert_v1'").fetch_one(&pool).await.unwrap();
        assert_eq!(history, 1);
        let kind: String = sqlx::query_scalar("INSERT INTO mc_profit_events (charge) VALUES (-1) RETURNING event_type").fetch_one(&pool).await.unwrap();
        assert_eq!(kind, "refund");
        sqlx::query("ALTER TABLE mc_profit_events DISABLE TRIGGER mc_profit_legacy_insert_guard").execute(&pool).await.unwrap();
        let worker_pool = pool.clone();
        let worker = tokio::spawn(async move { let mut done = HashSet::new(); merchant_profit_legacy_insert(&worker_pool, &mut done).await; });
        assert!(worker.await.is_err());
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&control).await.unwrap();
    }
}

async fn merchant_profit_event_immutable(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_profit_event_immutable_v1",
        r#"DO $migration$
        BEGIN
            PERFORM pg_advisory_xact_lock(hashtext('merchant_profit_event_immutable_v1')::bigint);
            EXECUTE $function$
                CREATE OR REPLACE FUNCTION mc_profit_event_immutable_guard() RETURNS trigger LANGUAGE plpgsql AS $body$
                BEGIN
                    IF TG_OP <> 'UPDATE' THEN RAISE EXCEPTION 'merchant profit events cannot be deleted'; END IF;
                    IF ROW(NEW.id, NEW.merchant_id, NEW.source_log_id, NEW.state_version, NEW.model_mid, NEW.charge, NEW.base_cost, NEW.profit, NEW.occurred_at, NEW.event_type)
                        IS DISTINCT FROM ROW(OLD.id, OLD.merchant_id, OLD.source_log_id, OLD.state_version, OLD.model_mid, OLD.charge, OLD.base_cost, OLD.profit, OLD.occurred_at, OLD.event_type) THEN
                        RAISE EXCEPTION 'merchant profit event is immutable';
                    END IF;
                    IF OLD.processed_at IS NOT NULL AND NEW.processed_at IS DISTINCT FROM OLD.processed_at THEN
                        RAISE EXCEPTION 'merchant profit processing cannot be reset';
                    END IF;
                    IF NEW.source_user_id IS DISTINCT FROM OLD.source_user_id AND NOT ((OLD.source_user_id IS NULL OR OLD.source_user_id = '') AND NEW.source_user_id IS NOT NULL AND NEW.source_user_id <> '') THEN
                        RAISE EXCEPTION 'merchant profit source identity is immutable';
                    END IF;
                    RETURN NEW;
                END
                $body$
            $function$;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_profit_events'::regclass AND tgname = 'mc_profit_event_immutable_guard' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_profit_event_immutable_guard BEFORE UPDATE OR DELETE ON mc_profit_events FOR EACH ROW EXECUTE FUNCTION mc_profit_event_immutable_guard();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_profit_events'::regclass AND tgname = 'mc_profit_event_truncate_guard' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_profit_event_truncate_guard BEFORE TRUNCATE ON mc_profit_events FOR EACH STATEMENT EXECUTE FUNCTION mc_profit_event_immutable_guard();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_profit_events'::regclass AND tgname = 'mc_profit_event_immutable_guard' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 27 AND tgfoid = 'mc_profit_event_immutable_guard()'::regprocedure)
                OR NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_profit_events'::regclass AND tgname = 'mc_profit_event_truncate_guard' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 34 AND tgfoid = 'mc_profit_event_immutable_guard()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid merchant profit immutable guard';
            END IF;
        END
        $migration$"#
    );
}

async fn merchant_application_review_fields(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_application_review_fields_v1",
        "ALTER TABLE mc_merchants ADD COLUMN IF NOT EXISTS review_reason TEXT NOT NULL DEFAULT '', ADD COLUMN IF NOT EXISTS application_version BIGINT NOT NULL DEFAULT 1"
    );
}

// An attempt is a durable identity, not proof of an upstream result or a bill.
// Claims have no timeout: unknown outcomes need reconciliation before release.
async fn merchant_task_poll_attempts(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_task_poll_attempts_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_task_poll_attempts (
            attempt_id UUID PRIMARY KEY,
            log_id BIGINT NOT NULL CHECK (log_id > 0),
            merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            user_id TEXT NOT NULL CHECK (octet_length(user_id) BETWEEN 1 AND 256),
            gateway_task_id TEXT NOT NULL CHECK (octet_length(gateway_task_id) BETWEEN 1 AND 1024),
            upstream_task_id TEXT NOT NULL CHECK (octet_length(upstream_task_id) BETWEEN 1 AND 1024),
            model_mid TEXT NOT NULL CHECK (octet_length(model_mid) BETWEEN 1 AND 256),
            channel_id BIGINT NOT NULL CHECK (channel_id > 0),
            channel_config_id BIGINT,
            stage BIGINT NOT NULL CHECK (stage BETWEEN 0 AND 2),
            source TEXT NOT NULL CHECK (source IN ('task_status', 'task_sync', 'image_sync', 'image_review', 'cancel_check', 'media_tool', 'comfyui')),
            protocol_version BIGINT NOT NULL DEFAULT 1 CHECK (protocol_version = 1),
            snapshot_sha256 TEXT NOT NULL CHECK (snapshot_sha256 ~ '^[0-9a-f]{64}$'),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (log_id, attempt_id)
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mc_task_poll_attempts_log ON mc_task_poll_attempts (log_id, created_at, attempt_id)",
        r#"CREATE TABLE IF NOT EXISTS mc_task_poll_claims (
            log_id BIGINT PRIMARY KEY,
            attempt_id UUID NOT NULL UNIQUE,
            FOREIGN KEY (log_id, attempt_id) REFERENCES mc_task_poll_attempts (log_id, attempt_id)
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_task_poll_nonterminal_results (
            attempt_id UUID PRIMARY KEY REFERENCES mc_task_poll_attempts (attempt_id),
            status TEXT NOT NULL CHECK (status IN ('pending', 'in_progress')),
            response_sha256 TEXT NOT NULL CHECK (response_sha256 ~ '^[0-9a-f]{64}$'),
            response_bytes BIGINT NOT NULL CHECK (response_bytes >= 0),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE OR REPLACE FUNCTION mc_task_poll_attempt_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN RAISE EXCEPTION 'merchant task poll attempt is immutable'; END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_task_poll_attempts'::regclass AND tgname = 'mc_task_poll_attempts_immutable' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_task_poll_attempts_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON mc_task_poll_attempts
                FOR EACH STATEMENT EXECUTE FUNCTION mc_task_poll_attempt_immutable();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_task_poll_attempts'::regclass AND tgname = 'mc_task_poll_attempts_immutable' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 58 AND tgfoid = 'mc_task_poll_attempt_immutable()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid merchant task poll immutable guard';
            END IF;
        END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_task_poll_nonterminal_results'::regclass AND tgname = 'mc_task_poll_nonterminal_results_immutable' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_task_poll_nonterminal_results_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON mc_task_poll_nonterminal_results
                FOR EACH STATEMENT EXECUTE FUNCTION mc_task_poll_attempt_immutable();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_task_poll_nonterminal_results'::regclass AND tgname = 'mc_task_poll_nonterminal_results_immutable' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 58 AND tgfoid = 'mc_task_poll_attempt_immutable()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid merchant task poll result immutable guard';
            END IF;
        END $$"#
    );
}

pub(crate) const CHANNEL_RESERVATION_SETTLEMENT_SQL: &str = r#"
DO $migration$ BEGIN
ALTER TABLE channel_quota_reservation_attempts ADD COLUMN IF NOT EXISTS settled_amount NUMERIC;
CREATE OR REPLACE FUNCTION channel_quota_reservation_settlement_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.settled_amount IS NOT NULL THEN RAISE EXCEPTION 'reservation starts unsettled'; END IF;
    ELSE
        IF OLD.state IN (2,3) AND NEW.settled_amount IS DISTINCT FROM OLD.settled_amount THEN
            RAISE EXCEPTION 'reservation settlement is immutable';
        END IF;
        IF NEW.protocol_version = 1 AND ((NEW.state IN (0,1) AND NEW.settled_amount IS NOT NULL)
           OR (NEW.state = 2 AND (NEW.settled_amount IS NULL OR NEW.settled_amount < 0
               OR NEW.settled_amount >= 'Infinity'::numeric OR NEW.settled_amount <> round(NEW.settled_amount,6)))
           OR (NEW.state = 3 AND NEW.settled_amount IS DISTINCT FROM 0::numeric)) THEN
            RAISE EXCEPTION 'invalid reservation settlement evidence';
        END IF;
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS channel_quota_reservation_settlement_guard ON channel_quota_reservation_attempts;
CREATE TRIGGER channel_quota_reservation_settlement_guard BEFORE INSERT OR UPDATE ON channel_quota_reservation_attempts
FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_settlement_guard();
END $migration$;
"#;

pub(crate) const CASCADE_COST_SCHEMA_SQL: &str = r#"
DO $migration$ BEGIN
CREATE TABLE IF NOT EXISTS mc_cascade_media_manifests (
    log_id BIGINT PRIMARY KEY CHECK (log_id > 0),
    merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
    user_id TEXT NOT NULL CHECK (user_id <> ''),
    gateway_task_id TEXT NOT NULL CHECK (gateway_task_id <> ''),
    protocol_version BIGINT NOT NULL CHECK (protocol_version = 1),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS mc_cascade_media_operations (
    operation_id UUID PRIMARY KEY,
    log_id BIGINT NOT NULL REFERENCES mc_cascade_media_manifests(log_id),
    phase TEXT NOT NULL CHECK (phase IN ('submit', 'postprocess')),
    attempt_version BIGINT NOT NULL CHECK (attempt_version > 0),
    source_post_sha256 TEXT NOT NULL CHECK (source_post_sha256 ~ '^[0-9a-f]{64}$'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (log_id, attempt_version)
);
CREATE TABLE IF NOT EXISTS mc_cascade_media_operation_results (
    operation_id UUID PRIMARY KEY REFERENCES mc_cascade_media_operations(operation_id),
    outcome TEXT NOT NULL CHECK (outcome IN ('accepted', 'not_accepted')),
    evidence TEXT NOT NULL CHECK (evidence <> ''),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS mc_cascade_media_operation_tools (
    operation_id UUID NOT NULL REFERENCES mc_cascade_media_operations(operation_id),
    provider TEXT NOT NULL CHECK (provider IN ('volc', 'tencent')),
    tool_log_id BIGINT NOT NULL CHECK (tool_log_id > 0),
    task_id TEXT NOT NULL CHECK (task_id <> ''),
    source_type TEXT NOT NULL CHECK (source_type <> ''),
    PRIMARY KEY (provider, tool_log_id),
    UNIQUE (provider, task_id, source_type)
);
CREATE INDEX IF NOT EXISTS mc_cascade_media_operation_tools_operation_idx
    ON mc_cascade_media_operation_tools(operation_id);
CREATE TABLE IF NOT EXISTS mc_cascade_s1_cost_receipts (
    log_id BIGINT PRIMARY KEY CHECK (log_id > 0),
    attempt_id UUID NOT NULL UNIQUE REFERENCES mc_task_poll_results(attempt_id),
    cost_micro BIGINT NOT NULL CHECK (cost_micro >= 0),
    billing_sha256 TEXT NOT NULL CHECK (billing_sha256 ~ '^[0-9a-f]{64}$'),
    features_json TEXT NOT NULL CHECK (jsonb_typeof(features_json::jsonb) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE OR REPLACE FUNCTION mc_cascade_cost_evidence_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND NEW IS NOT DISTINCT FROM OLD THEN RETURN NEW; END IF;
    RAISE EXCEPTION 'cascade cost evidence is immutable';
END $$;
DO $$ DECLARE t TEXT; BEGIN
    FOREACH t IN ARRAY ARRAY['mc_cascade_media_manifests', 'mc_cascade_media_operations',
        'mc_cascade_media_operation_results', 'mc_cascade_media_operation_tools', 'mc_cascade_s1_cost_receipts'] LOOP
        IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = t::regclass AND tgname = 'mc_cascade_cost_immutable' AND NOT tgisinternal) THEN
            EXECUTE format('CREATE TRIGGER mc_cascade_cost_immutable BEFORE UPDATE OR DELETE ON %I FOR EACH ROW EXECUTE FUNCTION mc_cascade_cost_evidence_immutable()', t);
        END IF;
        IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = t::regclass AND tgname = 'mc_cascade_cost_no_truncate' AND NOT tgisinternal) THEN
            EXECUTE format('CREATE TRIGGER mc_cascade_cost_no_truncate BEFORE TRUNCATE ON %I FOR EACH STATEMENT EXECUTE FUNCTION mc_cascade_cost_evidence_immutable()', t);
        END IF;
    END LOOP;
END $$;
END $migration$;
"#;

pub(crate) const CASCADE_MEDIA_ARTIFACTS_SQL: &str = r#"
DO $migration$ BEGIN
CREATE TABLE IF NOT EXISTS mc_cascade_media_artifacts (
    operation_id UUID PRIMARY KEY REFERENCES mc_cascade_media_operation_results(operation_id),
    encrypted_payload TEXT NOT NULL CHECK (encrypted_payload LIKE 'v1:%'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS mc_cascade_media_applications (
    operation_id UUID PRIMARY KEY REFERENCES mc_cascade_media_artifacts(operation_id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
DO $$ DECLARE t TEXT; BEGIN
    FOREACH t IN ARRAY ARRAY['mc_cascade_media_artifacts','mc_cascade_media_applications'] LOOP
        IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = t::regclass AND tgname = 'mc_cascade_cost_immutable' AND NOT tgisinternal) THEN
            EXECUTE format('CREATE TRIGGER mc_cascade_cost_immutable BEFORE UPDATE OR DELETE ON %I FOR EACH ROW EXECUTE FUNCTION mc_cascade_cost_evidence_immutable()', t);
        END IF;
        IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = t::regclass AND tgname = 'mc_cascade_cost_no_truncate' AND NOT tgisinternal) THEN
            EXECUTE format('CREATE TRIGGER mc_cascade_cost_no_truncate BEFORE TRUNCATE ON %I FOR EACH STATEMENT EXECUTE FUNCTION mc_cascade_cost_evidence_immutable()', t);
        END IF;
    END LOOP;
END $$;
END $migration$;
"#;

async fn merchant_task_poll_results(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_task_poll_results_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_task_poll_results (
            attempt_id UUID PRIMARY KEY REFERENCES mc_task_poll_attempts(attempt_id),
            status TEXT NOT NULL CHECK (status IN ('pending', 'in_progress', 'succeeded', 'failed')),
            response_sha256 TEXT NOT NULL CHECK (response_sha256 ~ '^[0-9a-f]{64}$'),
            response_bytes BIGINT NOT NULL CHECK (response_bytes >= 0),
            encrypted_response TEXT NOT NULL CHECK (encrypted_response LIKE 'v1:%'),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE OR REPLACE FUNCTION mc_task_poll_result_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN
                IF TG_OP = 'UPDATE' AND NEW IS NOT DISTINCT FROM OLD THEN RETURN NEW; END IF;
                RAISE EXCEPTION 'merchant task poll result is immutable';
            END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_task_poll_results'::regclass AND tgname = 'mc_task_poll_result_immutable' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_task_poll_result_immutable BEFORE UPDATE OR DELETE ON mc_task_poll_results
                FOR EACH ROW EXECUTE FUNCTION mc_task_poll_result_immutable();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_task_poll_results'::regclass AND tgname = 'mc_task_poll_result_no_truncate' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_task_poll_result_no_truncate BEFORE TRUNCATE ON mc_task_poll_results
                FOR EACH STATEMENT EXECUTE FUNCTION mc_task_poll_attempt_immutable();
            END IF;
        END $$"#
    );
}

async fn merchant_ark_settlement_jobs(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_ark_settlement_jobs_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_settlement_jobs (
            event_id BIGINT PRIMARY KEY REFERENCES mc_ark_observation_events(id),
            state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'retry', 'manual_review', 'applied', 'superseded')),
            attempts BIGINT NOT NULL DEFAULT 0 CHECK (attempts >= 0),
            next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            last_reason TEXT,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mc_ark_settlement_jobs_pending ON mc_ark_settlement_jobs(next_attempt_at, event_id) WHERE state IN ('pending', 'retry', 'manual_review')"
    );
}

async fn merchant_ark_billing_authorizations(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_ark_billing_authorizations_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_billing_authorizations (
            id BIGSERIAL PRIMARY KEY,
            binding_id BIGINT NOT NULL,
            account_id BIGINT NOT NULL,
            endpoint_id TEXT NOT NULL CHECK (endpoint_id <> ''),
            user_id TEXT NOT NULL,
            merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            binding_revision BIGINT NOT NULL CHECK (binding_revision > 0),
            key_revision BIGINT NOT NULL,
            region_revision BIGINT NOT NULL,
            owner_revision BIGINT NOT NULL,
            cutoff TIMESTAMPTZ NOT NULL,
            actor TEXT NOT NULL,
            pricing_policy TEXT NOT NULL CHECK (pricing_policy = 'first_sync_v1'),
            created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
            revoked_at TIMESTAMPTZ,
            CHECK (cutoff > created_at),
            CHECK (cutoff = date_trunc('second', cutoff))
        )"#,
        "ALTER SEQUENCE mc_ark_billing_authorizations_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_mc_ark_billing_authorization_active ON mc_ark_billing_authorizations(account_id, endpoint_id) WHERE revoked_at IS NULL"
    );
}

async fn merchant_ark_task_ownership(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_ark_task_ownership_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_dedup_scopes (
            account_id BIGINT NOT NULL REFERENCES ark_accounts(id),
            endpoint_id TEXT NOT NULL CHECK (endpoint_id <> ''),
            protocol_version BIGINT NOT NULL DEFAULT 1 CHECK (protocol_version = 1),
            enabled BIGINT NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
            PRIMARY KEY (account_id, endpoint_id)
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mc_ark_channel_mappings (
            id BIGSERIAL PRIMARY KEY,
            channel_config_id BIGINT NOT NULL REFERENCES channel_configs(id),
            account_id BIGINT NOT NULL REFERENCES ark_accounts(id),
            endpoint_id TEXT NOT NULL CHECK (endpoint_id <> ''),
            credential_fingerprint TEXT NOT NULL CHECK (credential_fingerprint ~ '^[0-9a-f]{64}$'),
            verified_by TEXT NOT NULL,
            verification_evidence TEXT NOT NULL CHECK (length(btrim(verification_evidence)) > 0),
            created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
            revoked_at TIMESTAMPTZ
        )"#,
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_mc_ark_channel_mapping_active ON mc_ark_channel_mappings(channel_config_id, endpoint_id) WHERE revoked_at IS NULL",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_submission_intents (
            id BIGSERIAL PRIMARY KEY,
            request_key TEXT NOT NULL UNIQUE CHECK (request_key <> ''),
            source_log_id BIGINT NOT NULL UNIQUE CHECK (source_log_id > 0),
            mapping_id BIGINT NOT NULL REFERENCES mc_ark_channel_mappings(id),
            account_id BIGINT NOT NULL REFERENCES ark_accounts(id),
            endpoint_id TEXT NOT NULL CHECK (endpoint_id <> ''),
            channel_config_id BIGINT NOT NULL REFERENCES channel_configs(id),
            credential_fingerprint TEXT NOT NULL CHECK (credential_fingerprint ~ '^[0-9a-f]{64}$'),
            state TEXT NOT NULL DEFAULT 'prepared' CHECK (state IN ('prepared', 'accepted', 'rejected')),
            task_id TEXT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
            CHECK ((state = 'accepted' AND task_id IS NOT NULL AND task_id <> '') OR (state IN ('prepared', 'rejected') AND task_id IS NULL))
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_mc_ark_submission_intents_unresolved ON mc_ark_submission_intents(account_id, endpoint_id) WHERE state = 'prepared'",
        r#"CREATE TABLE IF NOT EXISTS mc_ark_task_claims (
            account_id BIGINT NOT NULL REFERENCES ark_accounts(id),
            task_id TEXT NOT NULL CHECK (task_id <> ''),
            endpoint_id TEXT NOT NULL CHECK (endpoint_id <> ''),
            source_kind TEXT NOT NULL CHECK (source_kind IN ('relay', 'monitor')),
            source_log_id BIGINT NOT NULL UNIQUE CHECK (source_log_id > 0),
            authorization_id BIGINT REFERENCES mc_ark_billing_authorizations(id),
            mapping_id BIGINT REFERENCES mc_ark_channel_mappings(id),
            created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
            PRIMARY KEY (account_id, task_id),
            CHECK ((source_kind = 'monitor' AND authorization_id IS NOT NULL AND mapping_id IS NULL) OR (source_kind = 'relay' AND authorization_id IS NULL AND mapping_id IS NOT NULL))
        )"#,
        "ALTER SEQUENCE mc_ark_channel_mappings_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "ALTER SEQUENCE mc_ark_submission_intents_id_seq AS BIGINT MAXVALUE 9223372036854775807"
    );
}

pub(crate) const ARK_ENCRYPTED_ACCEPTANCE_RECOVERY_SQL: &str = r#"
DO $migration$ BEGIN
ALTER TABLE mc_ark_acceptance_evidence ADD COLUMN IF NOT EXISTS acceptance_tag_encrypted TEXT;
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_ark_acceptance_evidence'::regclass AND conname = 'mc_ark_acceptance_tag_ciphertext_check') THEN
        ALTER TABLE mc_ark_acceptance_evidence ADD CONSTRAINT mc_ark_acceptance_tag_ciphertext_check
            CHECK (acceptance_tag_encrypted IS NULL OR acceptance_tag_encrypted ~ '^arkenc1:[0-9a-f]{24}:([0-9a-f]{2}){16,}$') NOT VALID;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'mc_ark_acceptance_evidence'::regclass AND conname = 'mc_ark_acceptance_response_ciphertext_check') THEN
        ALTER TABLE mc_ark_acceptance_evidence ADD CONSTRAINT mc_ark_acceptance_response_ciphertext_check
            CHECK (acceptance_tag_encrypted IS NULL OR response ~ '^arkenc1:[0-9a-f]{24}:([0-9a-f]{2}){16,}$') NOT VALID;
    END IF;
END $$;
CREATE TABLE IF NOT EXISTS mc_ark_acceptance_recovery (
    intent_id BIGINT PRIMARY KEY REFERENCES mc_ark_submission_intents(id),
    state TEXT NOT NULL DEFAULT 'retry' CHECK (state IN ('retry','applied')),
    attempts BIGINT NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    lease_token TEXT,
    last_reason TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX IF NOT EXISTS idx_mc_ark_acceptance_recovery_due
    ON mc_ark_acceptance_recovery(next_attempt_at,intent_id) WHERE state = 'retry';
END $migration$;
"#;

pub(crate) const ARK_ACCEPTANCE_EVIDENCE_SQL: &str = r#"
DO $migration$ BEGIN
ALTER TABLE mc_ark_submission_intents DROP CONSTRAINT IF EXISTS mc_ark_submission_intents_source_log_id_key;
CREATE UNIQUE INDEX IF NOT EXISTS idx_mc_ark_submission_intents_active_log
    ON mc_ark_submission_intents(source_log_id) WHERE state <> 'rejected';
CREATE TABLE IF NOT EXISTS mc_ark_acceptance_evidence (
    intent_id BIGINT PRIMARY KEY REFERENCES mc_ark_submission_intents(id),
    task_id TEXT NOT NULL CHECK (task_id <> ''),
    response TEXT NOT NULL CHECK (response <> ''),
    actor TEXT,
    evidence TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CHECK ((actor IS NULL AND evidence IS NULL) OR
        (actor IS NOT NULL AND length(btrim(actor)) > 0 AND evidence IS NOT NULL AND length(btrim(evidence)) > 0))
);
CREATE OR REPLACE FUNCTION mc_ark_ownership_evidence_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND NEW IS NOT DISTINCT FROM OLD THEN RETURN NEW; END IF;
    IF TG_OP <> 'UPDATE' THEN RAISE EXCEPTION 'Ark ownership evidence cannot be removed'; END IF;
    IF TG_TABLE_NAME = 'mc_ark_channel_mappings' THEN
        IF (to_jsonb(NEW) - 'revoked_at') IS DISTINCT FROM (to_jsonb(OLD) - 'revoked_at')
           OR OLD.revoked_at IS NOT NULL OR NEW.revoked_at IS NULL THEN
            RAISE EXCEPTION 'Ark credential mapping is immutable except first revocation';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_TABLE_NAME = 'mc_ark_submission_intents' THEN
        IF (to_jsonb(NEW) - ARRAY['state','task_id','updated_at'])
           IS DISTINCT FROM (to_jsonb(OLD) - ARRAY['state','task_id','updated_at']) THEN
            RAISE EXCEPTION 'Ark submission identity is immutable';
        END IF;
        IF OLD.state IN ('accepted','rejected') AND
           (NEW.state IS DISTINCT FROM OLD.state OR NEW.task_id IS DISTINCT FROM OLD.task_id) THEN
            RAISE EXCEPTION 'Ark submission terminal state is immutable';
        END IF;
        IF NEW.state = 'accepted' AND NOT EXISTS (
            SELECT 1 FROM mc_ark_acceptance_evidence e JOIN mc_ark_task_claims c
              ON c.account_id = NEW.account_id AND c.task_id = e.task_id
             AND c.endpoint_id = NEW.endpoint_id AND c.source_kind = 'relay'
             AND c.source_log_id = NEW.source_log_id AND c.mapping_id = NEW.mapping_id
            WHERE e.intent_id = NEW.id AND e.task_id = NEW.task_id
        ) THEN RAISE EXCEPTION 'Ark acceptance requires response and task claim'; END IF;
        IF NEW.state = 'rejected' AND EXISTS (
            SELECT 1 FROM mc_ark_acceptance_evidence WHERE intent_id = NEW.id
        ) THEN RAISE EXCEPTION 'Ark observed acceptance cannot be rejected'; END IF;
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'Ark ownership evidence is immutable';
END $$;
DO $$ DECLARE t TEXT; BEGIN
    FOREACH t IN ARRAY ARRAY['mc_ark_channel_mappings','mc_ark_submission_intents',
        'mc_ark_task_claims','mc_ark_acceptance_evidence'] LOOP
        IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = t::regclass AND tgname = 'mc_ark_ownership_evidence_guard' AND NOT tgisinternal) THEN
            EXECUTE format('CREATE TRIGGER mc_ark_ownership_evidence_guard BEFORE UPDATE OR DELETE ON %I FOR EACH ROW EXECUTE FUNCTION mc_ark_ownership_evidence_guard()', t);
        END IF;
        IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = t::regclass AND tgname = 'mc_ark_ownership_no_truncate' AND NOT tgisinternal) THEN
            EXECUTE format('CREATE TRIGGER mc_ark_ownership_no_truncate BEFORE TRUNCATE ON %I FOR EACH STATEMENT EXECUTE FUNCTION mc_ark_ownership_evidence_guard()', t);
        END IF;
    END LOOP;
END $$;
END $migration$;
"#;

async fn merchant_comfyui_review_events(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_comfyui_review_events_v1",
        r#"CREATE TABLE IF NOT EXISTS mc_comfyui_review_events (
            id BIGSERIAL PRIMARY KEY,
            log_id BIGINT NOT NULL CHECK (log_id > 0),
            merchant_id BIGINT NOT NULL CHECK (merchant_id > 0),
            user_id TEXT NOT NULL,
            queue_id BIGINT NOT NULL CHECK (queue_id > 0),
            server_id BIGINT CHECK (server_id > 0),
            prompt_id TEXT NOT NULL,
            task_id TEXT NOT NULL,
            kind TEXT NOT NULL CHECK (kind IN ('output_conflict', 'audit_unknown', 'audit_rejected')),
            fingerprint TEXT NOT NULL CHECK ((kind = 'output_conflict' AND fingerprint ~ '^[0-9a-f]{64}$') OR (kind IN ('audit_unknown', 'audit_rejected') AND fingerprint = '')),
            protocol_version BIGINT NOT NULL DEFAULT 1 CHECK (protocol_version = 1),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (log_id, queue_id, kind, fingerprint)
        )"#,
        "ALTER SEQUENCE mc_comfyui_review_events_id_seq AS BIGINT MAXVALUE 9223372036854775807",
        "CREATE INDEX IF NOT EXISTS idx_mc_comfyui_review_events_queue ON mc_comfyui_review_events (queue_id, log_id, id)",
        r#"CREATE OR REPLACE FUNCTION mc_comfyui_review_event_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN RAISE EXCEPTION 'merchant comfyui review event is immutable'; END $$"#,
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_comfyui_review_events'::regclass AND tgname = 'mc_comfyui_review_events_immutable' AND NOT tgisinternal) THEN
                CREATE TRIGGER mc_comfyui_review_events_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON mc_comfyui_review_events FOR EACH STATEMENT EXECUTE FUNCTION mc_comfyui_review_event_immutable();
            END IF;
            IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgrelid = 'mc_comfyui_review_events'::regclass AND tgname = 'mc_comfyui_review_events_immutable' AND NOT tgisinternal AND tgenabled = 'O' AND tgtype = 58 AND tgfoid = 'mc_comfyui_review_event_immutable()'::regprocedure) THEN
                RAISE EXCEPTION 'invalid merchant comfyui review event guard';
            END IF;
        END $$"#
    );
}

// Keep legacy range columns during the rollback window; new code never reads or writes them.
async fn merchant_independent_discount(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_independent_discount_v1",
        "ALTER TABLE mc_pool_models ALTER COLUMN default_ratio SET DEFAULT 1.0",
        "COMMENT ON COLUMN mc_pool_models.default_ratio IS '默认商户折扣，相对计费规则基础价；新商户模型初始值不低于拿货折扣'",
        "COMMENT ON COLUMN mc_merchant_models.ratio IS '独立商户折扣，不低于拿货成本折扣，不参与平台 API 与全站限价'"
    );
}

async fn merchant_follow_global_discount(pool: &PgPool, done: &mut HashSet<String>) {
    once_migration!(pool, done, "merchant_follow_global_discount_v1",
        "ALTER TABLE mc_merchants ALTER COLUMN cost_discount DROP NOT NULL, ALTER COLUMN cost_discount DROP DEFAULT",
        "UPDATE mc_merchants SET cost_discount = NULL WHERE cost_discount = 1.0",
        "COMMENT ON COLUMN mc_merchants.cost_discount IS 'NULL 跟随模型全站折扣（关闭时为 1），正数为固定拿货折扣'"
    );
}

pub(crate) const CHANNEL_RESERVATION_SPLIT_SQL: &str = r#"
DO $migration$ BEGIN
ALTER TABLE channel_quota_reservation_attempts ADD COLUMN IF NOT EXISTS settled_config_amount NUMERIC
    CHECK (settled_config_amount IS NULL OR (state = 2 AND settled_config_amount >= 0 AND settled_config_amount < 'Infinity'::numeric AND settled_config_amount = round(settled_config_amount, 6)));
CREATE OR REPLACE FUNCTION channel_quota_config_settlement_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.state IN (2,3) AND NEW.settled_config_amount IS DISTINCT FROM OLD.settled_config_amount THEN
        RAISE EXCEPTION 'reservation config settlement is immutable';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS channel_quota_config_settlement_guard ON channel_quota_reservation_attempts;
CREATE TRIGGER channel_quota_config_settlement_guard BEFORE UPDATE OF settled_config_amount ON channel_quota_reservation_attempts
FOR EACH ROW EXECUTE FUNCTION channel_quota_config_settlement_guard();
END $migration$;
"#;
