/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use sqlx::PgPool;
use std::collections::HashSet;

#[allow(unused_imports)]
use crate::db::migrations::{once_heavy_migration, once_migration};

pub async fn run(pool: &PgPool, done: &mut HashSet<String>) -> anyhow::Result<()> {
    once_migration!(
        pool,
        done,
        "users_register_source_v1",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS register_source TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN users.register_source IS '用户首次注册来源（只读不可变）：system_add=系统添加, username/email/mobile/wechat/google=直接注册, invite_*=邀请注册'",
        r#"WITH classified AS (
            SELECT
                u.id,
                (
                    u.role = 'admin'
                    OR EXISTS (
                        SELECT 1 FROM recharge_records rr
                        WHERE rr.user_id = u.id
                          AND rr.recharge_type = 'manual'
                          AND rr.remark LIKE '管理员创建用户-%'
                    )
                ) AS is_system_add,
                (
                    COALESCE(u.referral_history, '') LIKE '%邀请注册%'
                    OR (
                        u.user_type = 'self_dev'
                        AND NOT EXISTS (
                            SELECT 1 FROM user_type_logs utl
                            WHERE utl.user_id = u.id AND utl.source = 'admin'
                        )
                    )
                ) AS is_invited,
                CASE
                    WHEN (LEFT(LOWER(COALESCE(u.email, '')), 3) = 'wx_' AND LOWER(COALESCE(u.email, '')) LIKE '%@tokensbyte.local')
                      OR LEFT(u.username, 3) = 'wx_'
                      OR EXISTS (
                          SELECT 1 FROM registration_gift_claims rgc
                          WHERE rgc.user_id = u.id
                            AND rgc.identity_type = 'wechat'
                            AND rgc.reward_kind IN ('registration', 'invite')
                      )
                      OR (
                          COALESCE(BTRIM(u.wechat_id), '') <> ''
                          AND LOWER(COALESCE(u.email, '')) LIKE '%@tokensbyte.local'
                          AND COALESCE(BTRIM(u.mobile), '') = ''
                      )
                        THEN 'wechat'
                    WHEN (LEFT(LOWER(COALESCE(u.email, '')), 2) = 'g_' AND LOWER(COALESCE(u.email, '')) LIKE '%@tokensbyte.local')
                      OR EXISTS (
                          SELECT 1 FROM registration_gift_claims rgc
                          WHERE rgc.user_id = u.id
                            AND rgc.identity_type = 'google'
                            AND rgc.reward_kind IN ('registration', 'invite')
                      )
                      OR (
                          COALESCE(BTRIM(u.google_id), '') <> ''
                          AND NOT EXISTS (
                              SELECT 1 FROM registration_gift_claims rgc
                              WHERE rgc.user_id = u.id
                                AND rgc.identity_type = 'google'
                                AND rgc.reward_kind = 'bind'
                          )
                      )
                        THEN 'google'
                    WHEN (LEFT(LOWER(COALESCE(u.email, '')), 2) = 'm_' AND LOWER(COALESCE(u.email, '')) LIKE '%@tokensbyte.local')
                      OR (LEFT(u.username, 2) = 'm_' AND COALESCE(BTRIM(u.mobile), '') <> '')
                      OR EXISTS (
                          SELECT 1 FROM registration_gift_claims rgc
                          WHERE rgc.user_id = u.id
                            AND rgc.identity_type = 'mobile'
                            AND rgc.reward_kind IN ('registration', 'invite')
                      )
                        THEN 'mobile'
                    WHEN EXISTS (
                          SELECT 1 FROM registration_gift_claims rgc
                          WHERE rgc.user_id = u.id
                            AND rgc.identity_type = 'email'
                            AND rgc.reward_kind IN ('registration', 'invite')
                      )
                      OR (
                          COALESCE(BTRIM(u.email), '') <> ''
                          AND LOWER(BTRIM(u.email)) NOT LIKE '%@tokensbyte.local'
                      )
                        THEN 'email'
                    WHEN LEFT(LOWER(COALESCE(u.email, '')), 2) = 'u_'
                      AND LOWER(COALESCE(u.email, '')) LIKE '%@tokensbyte.local'
                        THEN 'username'
                    ELSE ''
                END AS base_method
            FROM users u
            WHERE u.register_source = ''
        )
        UPDATE users u
        SET register_source = CASE
            WHEN c.is_system_add THEN 'system_add'
            WHEN c.is_invited AND c.base_method <> '' THEN 'invite_' || c.base_method
            WHEN c.is_invited THEN 'invite'
            ELSE c.base_method
        END
        FROM classified c
        WHERE u.id = c.id"#
    );

    once_migration!(
        pool,
        done,
        "users_language_preference_v1",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS language TEXT",
        "COMMENT ON COLUMN users.language IS '用户界面语言偏好（如 zh、zh-TW、en；NULL 表示未手动设置，跟随站点默认语言）'"
    );

    once_migration!(
        pool,
        done,
        "site_advanced_api_plugin_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
        VALUES (
            'site_advanced_api',
            '站点高级API接口',
            '在用户端设置菜单（通知下方）提供「高级接口」入口，可创建账户权限管理密钥（若站点安全开启 2FA 则须先绑定 2FA）；通过开放 REST API 获取首尾带星号脱敏的密钥列表与详情（不可反查既有原始密钥，仅新建密钥时返回一次明文），并完成创建、额度与有效期配置、状态启停、用量清零及销毁等全部网站可操作功能。',
            0,
            'all',
            'user',
            0,
            0,
            '站点高级API接口',
            'basic',
            CURRENT_TIMESTAMP,
            CURRENT_TIMESTAMP
        )
        ON CONFLICT (name) DO UPDATE SET
            category = 'user',
            title = EXCLUDED.title,
            description = EXCLUDED.description;"#
    );

    once_migration!(
        pool,
        done,
        "user_account_api_keys_table_v1",
        r#"CREATE TABLE IF NOT EXISTS user_account_api_keys (
            id BIGSERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            name TEXT NOT NULL,
            key_hash TEXT NOT NULL UNIQUE,
            key_prefix TEXT NOT NULL DEFAULT '',
            key_masked TEXT NOT NULL DEFAULT '',
            allowed_ips TEXT NOT NULL DEFAULT '',
            is_active BIGINT NOT NULL DEFAULT 1,
            expires_at TIMESTAMPTZ,
            last_used_at TIMESTAMPTZ,
            last_used_ip TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_user_account_api_keys_user_id ON user_account_api_keys (user_id, created_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_user_account_api_keys_active ON user_account_api_keys (user_id, is_active)",
        "COMMENT ON TABLE user_account_api_keys IS '站点高级API接口插件：用户账户权限管理密钥表（仅存 SHA-256 哈希与首尾脱敏展示串）'"
    );

    // ── 历史脏数据校准：收敛已完成日志残留的预扣冻结赠送金（pre_deduct_gift > 钱包实付）并同步校准日聚合表 ──
    once_heavy_migration!(
        pool,
        done,
        "calibrate_logs_and_daily_stats_gift_cost_v1",
        r#"WITH site_tz AS (
            SELECT COALESCE(
                (SELECT n.name FROM settings st
                 JOIN pg_timezone_names n ON LOWER(n.name) = LOWER(BTRIM(substring(st.value from '"default_timezone"\s*:\s*"([^"]+)"')))
                 WHERE st.key = 'site_settings' LIMIT 1),
                'Asia/Shanghai'
            ) AS tz_name
        ),
        fixed_logs AS (
            UPDATE logs l SET pre_deduct_gift = v.new_gift
            FROM (
                SELECT id, user_id, model,
                       COALESCE(token_id, -1::BIGINT) AS token_id,
                       COALESCE(channel_id, -1::BIGINT) AS channel_id,
                       COALESCE(action_type, '') AS action_type,
                       COALESCE(team_id, 0::BIGINT) AS team_id,
                       created_at, pre_deduct_gift AS old_gift,
                       ROUND(GREATEST(LEAST(cost - COALESCE(pre_deduct_voucher, 0.0) - COALESCE(coupon_deduct, 0.0), pre_deduct_gift), 0.0)::numeric, 6)::double precision AS new_gift
                FROM logs
                WHERE pre_deduct_gift > 0.0 AND is_completed = 1
                  AND pre_deduct_gift > GREATEST(cost - COALESCE(pre_deduct_voucher, 0.0) - COALESCE(coupon_deduct, 0.0), 0.0) + 1e-6
            ) v
            WHERE l.id = v.id
            RETURNING v.user_id, v.model, v.token_id, v.channel_id, v.action_type, v.team_id, v.created_at, (v.old_gift - v.new_gift) AS over_gift
        ),
        daily_deltas AS (
            SELECT (fl.created_at AT TIME ZONE tz.tz_name)::date AS stat_date,
                   fl.user_id, fl.model, fl.token_id, fl.channel_id, fl.action_type,
                   SUM(fl.over_gift) AS over_gift_sum
            FROM fixed_logs fl CROSS JOIN site_tz tz
            WHERE fl.team_id = 0
              AND (fl.created_at AT TIME ZONE tz.tz_name)::date < (CURRENT_TIMESTAMP AT TIME ZONE tz.tz_name)::date
            GROUP BY 1, 2, 3, 4, 5, 6
        )
        UPDATE usage_daily_stats s
        SET total_pre_deduct_gift = ROUND(GREATEST(LEAST(s.total_cost - COALESCE(s.total_pre_deduct_voucher, 0.0), s.total_pre_deduct_gift - d.over_gift_sum), 0.0)::numeric, 6)::double precision
        FROM daily_deltas d
        WHERE s.stat_date = d.stat_date AND s.user_id = d.user_id AND s.model = d.model
          AND s.token_id = d.token_id AND s.channel_id = d.channel_id AND s.action_type = d.action_type"#,
        r#"UPDATE usage_daily_stats
           SET total_pre_deduct_gift = ROUND(GREATEST(LEAST(total_cost - COALESCE(total_pre_deduct_voucher, 0.0), total_pre_deduct_gift), 0.0)::numeric, 6)::double precision
           WHERE total_pre_deduct_gift < 0.0
              OR total_pre_deduct_gift > GREATEST(total_cost - COALESCE(total_pre_deduct_voucher, 0.0), 0.0) + 1e-6"#
    );

    // ── 一次性原子剥离 users / user_teams 的 used_quota 中混入的赠送金消耗（gift_used_quota） ──
    once_migration!(
        pool,
        done,
        "separate_used_quota_from_gift_v1",
        r#"WITH guard AS (
            INSERT INTO sys_migration_history (id)
            VALUES ('separate_used_quota_from_gift_v1')
            ON CONFLICT (id) DO NOTHING
            RETURNING 1
        ),
        upd_users AS (
            UPDATE users
            SET used_quota = GREATEST(ROUND((used_quota - gift_used_quota)::numeric, 6)::double precision, 0.0)
            WHERE EXISTS (SELECT 1 FROM guard) AND gift_used_quota > 0.0
        )
        UPDATE user_teams
        SET used_quota = GREATEST(ROUND((used_quota - gift_used_quota)::numeric, 6)::double precision, 0.0)
        WHERE EXISTS (SELECT 1 FROM guard) AND gift_used_quota > 0.0"#
    );

    // ── 营销卡券订单列表关联子查询索引：后台异步 CONCURRENTLY 补齐 order_id 索引，消除按订单反查流水/面值/空间/订阅时的全表扫描 ──
    once_heavy_migration!(
        pool,
        done,
        "mkt_member_order_subquery_indexes_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mkt_ledger_order_id ON mkt_coupon_ledger (order_id, id DESC) WHERE order_id IS NOT NULL",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mkt_credits_order_id ON mkt_member_credits (order_id)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mkt_space_order_id ON mkt_member_space_grants (order_id)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_mkt_sub_last_order_id ON mkt_member_subscriptions (last_order_id) WHERE last_order_id IS NOT NULL",
        "ANALYZE mkt_coupon_ledger",
        "ANALYZE mkt_member_credits",
        "ANALYZE mkt_member_space_grants",
        "ANALYZE mkt_member_subscriptions",
    );

    once_migration!(
        pool,
        done,
        "plugin_docs_article_custom_slug_v1",
        "ALTER TABLE plugin_docs ADD COLUMN IF NOT EXISTS custom_slug_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE plugin_docs ADD COLUMN IF NOT EXISTS custom_slug TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN plugin_docs.custom_slug_enabled IS '文章自定义路由别名开关：0=默认按站点docXXXX规则展示，1=按custom_slug英文路由展示（目录忽略）'",
        "COMMENT ON COLUMN plugin_docs.custom_slug IS '文章独立英文路由别名（仅is_dir=0且custom_slug_enabled=1时作为URL后缀生效，与目录slug及预设slug隔离）'"
    );

    // ── 用户团队取消独立钱包，改为成员日/周/月限额分配并直扣创建者账户余额与卡券 ──
    once_migration!(
        pool,
        done,
        "user_team_member_quotas_and_retire_wallet_v1",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS daily_quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS weekly_quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS monthly_quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS daily_quota_used DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS weekly_quota_used DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS monthly_quota_used DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS last_reset_day TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS last_reset_week TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS last_reset_month TEXT NOT NULL DEFAULT ''",
        r#"DO $$
        DECLARE
            rec RECORD;
        BEGIN
            FOR rec IN
                SELECT id, name, owner_user_id, balance, gift_balance
                FROM user_teams
                WHERE balance <> 0 OR gift_balance <> 0
                FOR UPDATE
            LOOP
                UPDATE users
                SET balance = ROUND((balance + rec.balance)::numeric, 6)::double precision,
                    gift_balance = GREATEST(ROUND((gift_balance + rec.gift_balance)::numeric, 6)::double precision, 0),
                    updated_at = CURRENT_TIMESTAMP
                WHERE id = rec.owner_user_id;

                IF rec.balance <> 0 THEN
                    INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type)
                    VALUES (
                        rec.owner_user_id,
                        ROUND(rec.balance::numeric, 6)::double precision,
                        'team',
                        '团队独立钱包下线自动退回个人账户（' || rec.name || ' #' || rec.id || '）',
                        'system',
                        'system'
                    );
                END IF;

                IF rec.gift_balance > 0 THEN
                    INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type, order_no)
                    VALUES (
                        rec.owner_user_id,
                        ROUND(rec.gift_balance::numeric, 6)::double precision,
                        'team',
                        '团队独立钱包下线自动退回个人账户（' || rec.name || ' #' || rec.id || '）',
                        'system',
                        'gift',
                        'TMGIFT' || rec.id || '_' || to_char(clock_timestamp(), 'YYYYMMDDHH24MISSUS')
                    );
                END IF;

                UPDATE user_teams
                SET balance = 0,
                    gift_balance = 0,
                    updated_at = CURRENT_TIMESTAMP
                WHERE id = rec.id;
            END LOOP;
        END $$"#,
        "COMMENT ON TABLE user_teams IS '用户自建团队。调用受成员日/周/月配额约束，实付直接扣减创建者个人钱包与可用卡券'",
        "COMMENT ON COLUMN api_tokens.team_id IS '0=个人密钥；>0 时为团队密钥（受成员配额约束，计费直扣创建者账户）'",
        "COMMENT ON COLUMN logs.team_id IS '0=个人消费；>0 为团队消费（计费与退款直属团队创建者账户，日志与配额隔离统计）'"
    );

    // ── 用户团队邀请状态流转（UID/邮件定向邀请：邀请中/已拒绝3天保留/已加入）与邀请码入团审核开关 ──
    once_migration!(
        pool,
        done,
        "user_team_invite_workflow_v1",
        "ALTER TABLE user_teams ADD COLUMN IF NOT EXISTS join_approval BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN user_teams.join_approval IS '邀请码/邀请链接加入模式：0=直接加入，1=需创建者同意'",
        "ALTER TABLE user_team_invites ADD COLUMN IF NOT EXISTS kind TEXT NOT NULL DEFAULT 'invite'",
        "ALTER TABLE user_team_invites ADD COLUMN IF NOT EXISTS channel TEXT NOT NULL DEFAULT 'uid'",
        "ALTER TABLE user_team_invites ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP",
        "UPDATE user_team_invites SET channel = 'email' WHERE email <> '' AND channel = 'uid'",
        "COMMENT ON COLUMN user_team_invites.kind IS 'invite=创建者定向邀请，request=用户通过邀请码提交入团申请'",
        "COMMENT ON COLUMN user_team_invites.channel IS 'uid=用户UID邀请，email=邮件邀请，code=邀请码申请'",
        "COMMENT ON COLUMN user_team_invites.status IS '1=待处理（邀请中/待同意），2=已拒绝（保留3天可重邀），3=已加入，0=已撤回或失效'",
        "CREATE INDEX IF NOT EXISTS idx_user_team_invites_team_kind_status ON user_team_invites (team_id, kind, status)"
    );

    // ── 团队邀请码与成员邀请链接独立令牌及独立入团审核开关（0=直接加入，1=需审核） ──
    once_migration!(
        pool,
        done,
        "user_team_separate_code_and_link_approval_v1",
        "ALTER TABLE user_teams ADD COLUMN IF NOT EXISTS invite_link_code TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE user_teams ADD COLUMN IF NOT EXISTS link_join_approval BIGINT NOT NULL DEFAULT 0",
        r#"DO $$
        DECLARE
            rec RECORD;
            candidate TEXT;
        BEGIN
            FOR rec IN
                SELECT id, invite_code, COALESCE(join_approval, 0) AS join_approval
                FROM user_teams
                WHERE status = 1 AND (invite_link_code IS NULL OR invite_link_code = '')
                FOR UPDATE
            LOOP
                LOOP
                    candidate := substr(
                        translate(
                            md5(rec.id::text || '-' || clock_timestamp()::text || '-' || random()::text),
                            '01',
                            '89'
                        ),
                        1,
                        10
                    );
                    EXIT WHEN lower(candidate) <> lower(rec.invite_code)
                        AND NOT EXISTS (
                            SELECT 1 FROM user_teams
                            WHERE status = 1
                              AND (lower(invite_code) = lower(candidate) OR lower(invite_link_code) = lower(candidate))
                        );
                END LOOP;
                UPDATE user_teams
                SET invite_link_code = candidate,
                    link_join_approval = rec.join_approval
                WHERE id = rec.id;
            END LOOP;
        END $$"#,
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_user_teams_invite_link_code ON user_teams (invite_link_code) WHERE invite_link_code <> '' AND status = 1",
        "COMMENT ON COLUMN user_teams.join_approval IS '团队邀请码加入模式：0=直接加入，1=需创建者审核'",
        "COMMENT ON COLUMN user_teams.invite_link_code IS '成员邀请链接专属令牌（与团队邀请码独立，防跨渠道混用绕过审核）'",
        "COMMENT ON COLUMN user_teams.link_join_approval IS '成员邀请链接加入模式：0=直接加入，1=需创建者审核'",
        "COMMENT ON COLUMN user_team_invites.channel IS 'uid=用户UID邀请，email=邮件邀请，code=邀请码申请，link=邀请链接申请'"
    );

    // ── 冷归档日志大表 logs_archive：补齐单线程安全 BIGINT 兜底升级（修复此前并行 Worker 在容器 64MB /dev/shm 下分配失败残留 INT4/INT2 的库）
    //    并建立 (created_at DESC, id DESC) 统计与过滤覆盖索引，彻底消除无数据筛选或大跨度汇总时的千万行冷堆扫描与超时 ──
    once_heavy_migration!(
        pool,
        done,
        "logs_archive_stat_covering_and_bigint_fix_v2",
        r#"DO $$
DECLARE
    alter_clauses text;
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'logs_archive') THEN
        IF NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'logs_archive'::regclass AND attname = 'has_video' AND NOT attisdropped) THEN
            ALTER TABLE logs_archive ADD COLUMN has_video BIGINT NOT NULL DEFAULT 0;
        END IF;
        IF NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'logs_archive'::regclass AND attname = 'channel_config_id' AND NOT attisdropped) THEN
            ALTER TABLE logs_archive ADD COLUMN channel_config_id BIGINT;
        END IF;

        SELECT string_agg('ALTER COLUMN ' || quote_ident(column_name) || ' TYPE BIGINT', ', ')
        INTO alter_clauses
        FROM information_schema.columns
        WHERE table_schema = 'public'
          AND table_name = 'logs_archive'
          AND column_name IN (
              'id', 'channel_id', 'token_id',
              'prompt_tokens', 'completion_tokens', 'cached_tokens', 'latency_ms',
              'status_code', 'is_stream', 'is_ha', 'is_completed', 'has_video',
              'channel_config_id', 'commission_posted'
          )
          AND data_type IN ('integer', 'smallint');

        IF alter_clauses IS NOT NULL AND alter_clauses <> '' THEN
            PERFORM set_config('maintenance_work_mem', '256MB', true);
            PERFORM set_config('max_parallel_maintenance_workers', '0', true);
            EXECUTE 'ALTER TABLE logs_archive ' || alter_clauses;
        END IF;
    END IF;
END $$;"#,
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_archive_stat_covering_v1 ON logs_archive (created_at DESC, id DESC) INCLUDE (user_id, channel_id, channel_config_id, token_id, status_code, is_completed, cost, pre_deduct_gift, prompt_tokens, completion_tokens, has_video, action_type, model)",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_archive_created_id",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_archive_created_at",
        "ANALYZE logs_archive",
    );

    once_migration!(
        pool,
        done,
        "pg2026_assets_file_hash_v1",
        "ALTER TABLE playground_2026_assets ADD COLUMN IF NOT EXISTS file_hash TEXT",
        "COMMENT ON COLUMN playground_2026_assets.file_hash IS '资料库文件 SHA-256（小写 hex）。NULL/空串不参与去重，避免历史空值互相命中'",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pg2026_assets_user_file_hash ON playground_2026_assets (user_id, file_hash) WHERE is_deleted = 0 AND file_hash IS NOT NULL AND char_length(file_hash) = 64"
    );

    once_migration!(
        pool,
        done,
        "user_team_model_permissions_v1",
        "ALTER TABLE user_teams ADD COLUMN IF NOT EXISTS model_limit_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE user_teams ADD COLUMN IF NOT EXISTS allowed_models TEXT NOT NULL DEFAULT '[]'",
        "COMMENT ON COLUMN user_teams.model_limit_enabled IS '团队默认模型权限开关：0=不限（继承创建者全部可用模型），1=仅允许团队 allowed_models 内的模型'",
        "COMMENT ON COLUMN user_teams.allowed_models IS '团队默认允许调用的模型 model_id JSON 数组'",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS model_limit_mode BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE user_team_members ADD COLUMN IF NOT EXISTS allowed_models TEXT NOT NULL DEFAULT '[]'",
        "COMMENT ON COLUMN user_team_members.model_limit_mode IS '成员模型权限模式：0=跟随团队配置，1=单独指定允许模型，2=不限（继承创建者全部可用模型）'",
        "COMMENT ON COLUMN user_team_members.allowed_models IS '成员单独配置允许调用的模型 model_id JSON 数组'"
    );

    once_migration!(
        pool,
        done,
        "user_team_max_members_v1",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS team_max_members BIGINT NOT NULL DEFAULT 10",
        "COMMENT ON COLUMN user_levels.team_max_members IS '该等级创建的单团队默认总人数上限（含创建者），-1=不限，0或1=不可邀请其他成员'",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS team_max_members_override BIGINT",
        "COMMENT ON COLUMN users.team_max_members_override IS '个人创建的单团队总人数上限（含创建者）；NULL=跟随等级，-1=不限，0或1=不可邀请其他成员'"
    );

    // 可灵官方视频一条规则覆盖文生、图生、Omni；Vidu / 腾讯云 / 可灵图片同步多路径。本地已跑过的旧迁移 ID 不再使用。
    once_migration!(
        pool,
        done,
        "kling_vidu_native_forward_rules_v1",
        r#"UPDATE forward_rules SET updated_at = CURRENT_TIMESTAMP, config_json = ((config_json::jsonb - 'path_rewrite') || '{"path_rewrites":[{"old":"/v1/video/generations","new":"/text-to-video/${model}"},{"old":"/text-to-video/${model}","new":"/text-to-video/${model}"},{"old":"/image-to-video/${model}","new":"/image-to-video/${model}"},{"old":"/omni-video/${model}","new":"/omni-video/${model}"}]}'::jsonb)::text WHERE name IN ('可灵视频 3.0（文/图·推荐）', '可灵官方视频')"#,
        r#"UPDATE forward_rules SET updated_at = CURRENT_TIMESTAMP, config_json = ((config_json::jsonb - 'path_rewrite' - 'path_accept') || '{"path_rewrites":[{"old":"/v1/video/generations","new":"/"},{"old":"/text-to-video/${model}","new":"/"},{"old":"/image-to-video/${model}","new":"/"},{"old":"/omni-video/${model}","new":"/"}]}'::jsonb)::text WHERE name = '腾讯云 VOD 可灵视频生成'"#,
        r#"UPDATE forward_rules SET updated_at = CURRENT_TIMESTAMP, config_json = ((config_json::jsonb - 'path_rewrite') || '{"path_rewrites":[{"old":"/v1/video/generations","new":"/ent/v2/img2video"},{"old":"/ent/v2/text2video","new":"/ent/v2/text2video"},{"old":"/ent/v2/img2video","new":"/ent/v2/img2video"},{"old":"/ent/v2/start-end2video","new":"/ent/v2/start-end2video"},{"old":"/ent/v2/reference2video","new":"/ent/v2/reference2video"}]}'::jsonb)::text WHERE name = 'Vidu 官方旗舰视频生成'"#,
        r#"UPDATE forward_rules SET updated_at = CURRENT_TIMESTAMP, config_json = ((config_json::jsonb - 'path_rewrite') || '{"path_rewrites":[{"old":"/v1/images/generations","new":"/v1/images/generations"},{"old":"/v1/images/multi-image2image","new":"/v1/images/multi-image2image"}]}'::jsonb)::text WHERE name = '可灵 图片生成'"#,
        r#"UPDATE forward_rules SET updated_at = CURRENT_TIMESTAMP, config_json = ((config_json::jsonb - 'path_rewrite') || '{"path_rewrites":[{"old":"/v1/images/generations","new":"/v1/images/omni-image"},{"old":"/v1/images/omni-image","new":"/v1/images/omni-image"}]}'::jsonb)::text WHERE name = '可灵 Omni 图片 (kling-v3-omni/image-o1)'"#,
        r#"UPDATE models m
        SET forward_rule_ids = (
            SELECT json_agg(DISTINCT CASE WHEN elem::text::bigint = del.id THEN n.id ELSE elem::text::bigint END)::text
            FROM jsonb_array_elements_text(m.forward_rule_ids::jsonb) AS elem
        ), updated_at = CURRENT_TIMESTAMP
        FROM (SELECT id FROM forward_rules WHERE name IN ('可灵视频 3.0（文/图·推荐）', '可灵官方视频') LIMIT 1) n,
             (SELECT id FROM forward_rules WHERE name = '可灵 Omni 视频 3.0（推荐）' LIMIT 1) del
        WHERE m.forward_rule_ids IS NOT NULL
          AND m.forward_rule_ids LIKE '[%]'
          AND m.forward_rule_ids::jsonb @> to_jsonb(del.id)"#,
        r#"UPDATE model_library ml
        SET forward_rule_ids = (
            SELECT json_agg(DISTINCT CASE WHEN elem::text::bigint = del.id THEN n.id ELSE elem::text::bigint END)::text
            FROM jsonb_array_elements_text(ml.forward_rule_ids::jsonb) AS elem
        ), updated_at = CURRENT_TIMESTAMP
        FROM (SELECT id FROM forward_rules WHERE name IN ('可灵视频 3.0（文/图·推荐）', '可灵官方视频') LIMIT 1) n,
             (SELECT id FROM forward_rules WHERE name = '可灵 Omni 视频 3.0（推荐）' LIMIT 1) del
        WHERE ml.forward_rule_ids IS NOT NULL
          AND ml.forward_rule_ids LIKE '[%]'
          AND ml.forward_rule_ids::jsonb @> to_jsonb(del.id)"#,
        r#"UPDATE forward_rules
        SET name = '可灵官方视频',
            description = '可灵官方视频。兼容入口默认 /text-to-video/${model}：无媒体保持文生，首帧或首尾帧改为 /image-to-video/${model}，参考图、参考视频、主体或音色改为 /omni-video/${model}。原生三条路径原样转发。轮询 /tasks?task_ids=${task_id}。渠道密钥填官方 API Key（Authorization: Bearer）。',
            updated_at = CURRENT_TIMESTAMP
        WHERE name IN ('可灵视频 3.0（文/图·推荐）', '可灵官方视频')"#,
        r#"DELETE FROM forward_rules WHERE name = '可灵 Omni 视频 3.0（推荐）'"#
    );

    // ── 存量站点升级补齐微信/谷歌注册开关：仅在 registration_settings 缺少对应键时按既有 login_settings 继承，绝不覆盖管理员已保存状态 ──
    once_migration!(
        pool,
        done,
        "registration_settings_oauth_backfill_from_login_v1",
        r#"UPDATE settings AS reg
           SET value = (
               jsonb_build_object(
                   'enable_wechat_registration',
                   COALESCE((
                       SELECT CASE
                           WHEN jsonb_typeof(login.value::jsonb) = 'object'
                            AND (login.value::jsonb ->> 'enable_wechat_login') IN ('true', 'false')
                           THEN (login.value::jsonb ->> 'enable_wechat_login')::boolean
                           ELSE false
                       END
                       FROM settings AS login
                       WHERE login.key = 'login_settings'
                         AND login.value IS NOT NULL
                         AND BTRIM(login.value) <> ''
                       LIMIT 1
                   ), false),
                   'enable_google_registration',
                   COALESCE((
                       SELECT CASE
                           WHEN jsonb_typeof(login.value::jsonb) = 'object'
                            AND (login.value::jsonb ->> 'enable_google_login') IN ('true', 'false')
                           THEN (login.value::jsonb ->> 'enable_google_login')::boolean
                           ELSE false
                       END
                       FROM settings AS login
                       WHERE login.key = 'login_settings'
                         AND login.value IS NOT NULL
                         AND BTRIM(login.value) <> ''
                       LIMIT 1
                   ), false)
               ) || reg.value::jsonb
           )::text
           WHERE reg.key = 'registration_settings'
             AND reg.value IS NOT NULL
             AND BTRIM(reg.value) <> ''
             AND jsonb_typeof(reg.value::jsonb) = 'object'
             AND (
                 NOT (reg.value::jsonb ? 'enable_wechat_registration')
                 OR NOT (reg.value::jsonb ? 'enable_google_registration')
             )"#
    );

    // ── 渠道分类支持二级分类（parent_id 指向一级分类，同父级下名称唯一）──
    once_migration!(
        pool,
        done,
        "channel_categories_parent_id_v1",
        "ALTER TABLE channel_categories ADD COLUMN IF NOT EXISTS parent_id BIGINT NULL REFERENCES channel_categories(id) ON DELETE SET NULL",
        "ALTER TABLE channel_categories DROP CONSTRAINT IF EXISTS channel_categories_name_key",
        "CREATE INDEX IF NOT EXISTS idx_channel_categories_parent_id ON channel_categories (parent_id)",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_channel_categories_parent_name ON channel_categories (COALESCE(parent_id, 0), name)"
    );

    // ── 清理卡券组合支付已释放占用的历史「占用余额 + 退回占用余额」噪音流水（仅保留 balance_hold > 0 订单的负向占用记录）──
    once_migration!(
        pool,
        done,
        "cleanup_paired_coupon_balance_hold_records_v1",
        r#"DELETE FROM recharge_records rr
           WHERE rr.wallet_type = 'system'
             AND rr.remark LIKE '%占用余额%'
             AND (
                 rr.amount > 0
                 OR NOT EXISTS (
                     SELECT 1 FROM mkt_member_orders mo
                     WHERE mo.user_id = rr.user_id
                       AND mo.order_no = rr.order_no
                       AND mo.balance_hold > 0
                 )
             )"#
    );

    // ── 级联按分辨率算 Token 新增倍率参与：将存量已开 pixel 规则曾隐藏残留的 res_mul 归 1，防上线瞬间翻倍扣费 ──
    once_migration!(
        pool,
        done,
        "cascade_pixel_reset_res_mul_v1",
        r#"UPDATE forward_rules
           SET config_json = jsonb_set(
               config_json::jsonb,
               '{res_mul}',
               COALESCE(
                   (SELECT jsonb_object_agg(k, to_jsonb(1))
                    FROM jsonb_object_keys(config_json::jsonb -> 'res_mul') AS k),
                   '{}'::jsonb
               ),
               true
           )::text
           WHERE config_json IS NOT NULL
             AND BTRIM(config_json) LIKE '{%'
             AND (config_json::jsonb ->> 'is_cascade') = 'true'
             AND LOWER(COALESCE(config_json::jsonb ->> 'cascade_token_mode', '')) = 'pixel'
             AND jsonb_typeof(config_json::jsonb -> 'res_mul') = 'object'"#
    );

    // ── logs 覆盖索引 v6：INCLUDE 补齐 coupon_deduct（全站 7 条实时消费汇总 SQL 均读取 pre_deduct_voucher + coupon_deduct，v5 缺该列导致被迫回表）；
    //    先建后删：v5 / v4 / v3 及历史冗余索引全部排在 v6 创建之后，任意时刻零无索引窗口 ──
    once_heavy_migration!(
        pool,
        done,
        "logs_and_stats_covering_index_fix_v6",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_stat_covering_v6 ON logs (created_at DESC) INCLUDE (id, user_id, team_id, cost, pre_deduct_gift, pre_deduct_voucher, coupon_deduct, status_code, is_completed, prompt_tokens, completion_tokens, has_video, action_type, model, token_id)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_user_stat_covering_v6 ON logs (user_id, created_at DESC) INCLUDE (id, team_id, cost, pre_deduct_gift, pre_deduct_voucher, coupon_deduct, status_code, is_completed, prompt_tokens, completion_tokens, has_video, action_type, model, token_id)",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_stat_covering_v5",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_stat_covering_v5",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_stat_covering_v4",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_stat_covering_v4",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_stat_covering_v3",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_stat_covering_v3",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_admin_dashboard_covering_v2",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_stat_covering",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_dashboard_covering_v2",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_dashboard_covering",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_action_created",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_vision_created_v2",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_vision_created_at_v2",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_id",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_user_created",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_created_at",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_created_at_agg",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_channel_created",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_model_created",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_token_created",
        "ANALYZE logs",
    );

    Ok(())
}
