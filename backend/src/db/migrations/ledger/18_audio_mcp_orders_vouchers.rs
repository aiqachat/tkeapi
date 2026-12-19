/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use sqlx::PgPool;
use std::collections::HashSet;

#[allow(unused_imports)]
use crate::db::migrations::{helpers, once_heavy_migration, once_migration, run_once_helper};

pub async fn run(pool: &PgPool, done: &mut HashSet<String>) -> anyhow::Result<()> {
    // v1 只写了方案并绑定，启用创作仍是关。这个模型必须进创作中心，这里打开一次。
    run_once_helper(pool, done, "playground_2026_volc_image_enhance_scheme_v2", || helpers::volc_image_enhance_scheme::seed_playground_2026_volc_image_enhance_scheme(pool)).await;

    // 首页画质增强不再使用这条方案。删掉方案并解除绑定，启用创作保持打开。
    run_once_helper(pool, done, "playground_2026_volc_image_enhance_scheme_v3", || helpers::volc_image_enhance_scheme::drop_playground_2026_volc_image_enhance_scheme(pool)).await;

    run_once_helper(pool, done, "playground_2026_lipsync_attr_v1", || helpers::lipsync_attr::seed_playground_2026_lipsync_attr(pool)).await;

    once_migration!(
        pool,
        done,
        "marketing_games_plugin_v5",
        "ALTER TABLE mkt_game_campaigns ADD COLUMN IF NOT EXISTS multi_spin_counts_json TEXT NOT NULL DEFAULT '[5,10,20]'",
        "COMMENT ON COLUMN mkt_game_campaigns.multi_spin_counts_json IS '多次连抽档位配置 JSON 数组（默认 [5,10,20] 表示 5连抽/10连抽/20连抽，空数组 [] 表示关闭连抽）'"
    );

    once_migration!(
        pool,
        done,
        "mkt_member_plan_sale_limits_v1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS sale_limit_total BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mkt_member_plans.sale_limit_total IS '方案全站总销售次数限制（0=不限）'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS sale_limit_daily BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mkt_member_plans.sale_limit_daily IS '方案全站单日销售次数限制（自然日每日 00:00 重置，0=不限）'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS sale_limit_window_days BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mkt_member_plans.sale_limit_window_days IS '方案全站 N 天销售限制窗口天数 N（0=不开启）'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS sale_limit_window_count BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mkt_member_plans.sale_limit_window_count IS '方案全站近 N 天内销售次数限制（0=不限）'",
        "CREATE INDEX IF NOT EXISTS idx_mkt_orders_plan_paid_at ON mkt_member_orders (plan_id, COALESCE(paid_at, created_at) DESC) WHERE pay_status = 'paid'"
    );

    // ── 火山视频转素材ID：渠道绑定增加 5 位唯一路由标识 rid 与存量数据平滑补齐 ──
    once_migration!(
        pool,
        done,
        "upstream_asset_bindings_rid_v2",
        "ALTER TABLE upstream_asset_bindings ADD COLUMN IF NOT EXISTS rid TEXT",
        "UPDATE upstream_asset_bindings SET rid = substr(md5(random()::text || id::text || clock_timestamp()::text), 1, 5) WHERE rid IS NULL OR length(rid) <> 5",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_upstream_asset_bindings_rid ON upstream_asset_bindings(rid) WHERE rid IS NOT NULL AND rid <> ''",
        "COMMENT ON COLUMN upstream_asset_bindings.rid IS '渠道绑定的 5 位唯一路由标识(Route ID)'"
    );

    // ── 阿里百炼 DashScope 视频生成 (无审核/国外版) 内置规则 ──
    once_migration!(
        pool,
        done,
        "system_preset_dashscope_video_no_moderation_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT '阿里百炼 DashScope 视频生成 (无审核)', 'aliyun',
               '将标准视频生成请求（/v1/video/generations）转换为阿里百炼 DashScope 格式，禁用输入输出内容审核（国外无审核版），异步任务自动注入 X-DashScope-Async 与 X-DashScope-DataInspection Header',
               '{"target_type":"dashscope","moderation":true,"path_rewrite":{"old":"/v1/video/generations","new":"/api/v1/services/aigc/video-generation/video-synthesis"},"auth_type":"bearer","poll_path":"/api/v1/tasks/${task_id}"}',
               '视频', 1, '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = '阿里百炼 DashScope 视频生成 (无审核)' AND category = '视频')"#
    );

    // ── 移除菜单配置中已废弃的用户端「资产素材」(/assets) 与「素材资产管理国际版」(/assets-intl) ──
    once_migration!(
        pool,
        done,
        "remove_user_asset_menus_from_menu_config_v1",
        r#"UPDATE settings SET value = (
              SELECT COALESCE(
                jsonb_set(
                  value::jsonb,
                  '{items}',
                  COALESCE((
                    SELECT jsonb_agg(elem)
                    FROM jsonb_array_elements(COALESCE(value::jsonb->'items', '[]'::jsonb)) elem
                    WHERE elem->>'key' NOT IN ('/assets', '/assets-intl')
                  ), '[]'::jsonb)
                )::text,
                value
              )
            )
            WHERE key = 'menu_config_settings'
              AND value IS NOT NULL
              AND value <> ''
              AND (
                value::jsonb->'items' @> '[{"key":"/assets"}]'::jsonb
                OR value::jsonb->'items' @> '[{"key":"/assets-intl"}]'::jsonb
              )"#
    );

    // ── 微信多账号共享绑定上限支持（contact_bind_limits 放行 wechat，补齐 users.wechat_id 索引） ──
    once_migration!(
        pool,
        done,
        "contact_bind_limits_wechat_v1",
        "ALTER TABLE contact_bind_limits DROP CONSTRAINT IF EXISTS contact_bind_limits_kind_check",
        "ALTER TABLE contact_bind_limits ADD CONSTRAINT contact_bind_limits_kind_check CHECK (kind IN ('email', 'mobile', 'wechat'))",
        "CREATE INDEX IF NOT EXISTS idx_users_wechat_id ON users (wechat_id) WHERE wechat_id IS NOT NULL AND btrim(wechat_id) <> ''"
    );

    // ── 同步管理后台普通用户备注(admin_remark)与推广用户备注(remark)存量数据 ──
    once_migration!(
        pool,
        done,
        "sync_users_admin_remark_and_remark_v1",
        r#"UPDATE users
           SET admin_remark = COALESCE(NULLIF(btrim(COALESCE(admin_remark, '')), ''), NULLIF(btrim(COALESCE(remark, '')), ''), ''),
               remark = COALESCE(NULLIF(btrim(COALESCE(admin_remark, '')), ''), NULLIF(btrim(COALESCE(remark, '')), ''))
           WHERE COALESCE(btrim(admin_remark), '') <> COALESCE(btrim(remark), '')"#
    );

    // ── 支付订单对账与人工平账支持：增加审核备注、审核人与最后轮询时间（部分索引由下方 order_reconcile_poll_idx_v2 一步到位建立） ──
    once_migration!(
        pool,
        done,
        "order_reconcile_audit_and_poll_v1",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS audit_remark TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS audited_by TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS last_polled_at TIMESTAMPTZ",
        "COMMENT ON COLUMN orders.audit_remark IS '订单人工确认或平账备注说明'",
        "COMMENT ON COLUMN orders.audited_by IS '订单人工处理人'",
        "COMMENT ON COLUMN orders.last_polled_at IS '最后一次向第三方支付机构查单时间'"
    );

    run_once_helper(pool, done, "seed_audio_1_v1", || helpers::seed_audio_1::seed_seed_audio_1(pool)).await;

    run_once_helper(pool, done, "playground_2026_audio_feature_attrs_v1", || helpers::seed_audio_1::seed_audio_feature_attrs(pool)).await;

    run_once_helper(pool, done, "seed_audio_1_scheme_v2", || helpers::seed_audio_1::refresh_seed_audio_scheme(pool)).await;

    // seed-audio-1.0 不自动挂上游。v1 若已写进「火山语音模型」，这里摘掉。
    run_once_helper(pool, done, "seed_audio_1_unbind_channel_v1", || helpers::seed_audio_1::unbind_seed_audio_speech_channel(pool)).await;

    // Doubao-音频生成-1.0 改为手动计费规则，并补 6 开头的 PID。重启后本地和生产都会执行一次。
    run_once_helper(pool, done, "seed_audio_1_billing_manual_v1", || helpers::seed_audio_1::mark_seed_audio_billing_manual(pool)).await;

    // ── 站点设置注册 IP 白名单默认含 127.0.0.0/24 已由代码 default_registration_ip_whitelist() 保障，
    // 系统更新不再改写管理员已保存的 site_settings.ip_whitelist ──

    run_once_helper(pool, done, "playground_2026_duration_stops_v1", || helpers::playground::seed_playground_2026_duration_stops(pool)).await;

    run_once_helper(pool, done, "playground_2026_seedance_duration_optional_v1", || helpers::playground::seed_playground_2026_seedance_duration_optional(pool)).await;

    run_once_helper(pool, done, "playground_2026_official_omit_optional_v1", || helpers::playground::seed_playground_2026_official_omit_optional(pool)).await;

    run_once_helper(pool, done, "playground_2026_scheme_required_preset_v1", || helpers::playground::seed_playground_2026_scheme_required_preset(pool)).await;

    // ── 补齐 api_tokens(user_id) 索引并同步历史已禁用用户的令牌状态 ──
    once_migration!(
        pool,
        done,
        "sync_disabled_users_api_tokens_and_index_v1",
        "CREATE INDEX IF NOT EXISTS idx_api_tokens_user_id ON api_tokens (user_id)",
        r#"UPDATE api_tokens t
           SET is_active = 0, updated_at = CURRENT_TIMESTAMP
           FROM users u
           WHERE t.user_id = u.id AND u.is_active = 0 AND t.is_active <> 0"#
    );

    // ── 营销卡券专题页面：新增结尾路由标识 route_key（默认生成 tek+4位随机数，支持自定义英文名） ──
    once_migration!(
        pool,
        done,
        "mkt_campaigns_route_key_v1",
        "ALTER TABLE mkt_campaigns ADD COLUMN IF NOT EXISTS route_key TEXT NOT NULL DEFAULT ''",
        "UPDATE mkt_campaigns SET route_key = 'tek' || lpad((((floor(random() * 9000)::BIGINT + id) % 9000) + 1000)::text, 4, '0') WHERE route_key = '' OR route_key IS NULL",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_mkt_campaigns_route_key ON mkt_campaigns (LOWER(route_key)) WHERE route_key <> ''",
        "COMMENT ON COLUMN mkt_campaigns.route_key IS '专题页面结尾路由标识（支持自定义英文名，默认生成 tek+4位随机数）'"
    );

    // ── 营销卡券专题页面：新增底部活动详细免责说明 disclaimer ──
    once_migration!(
        pool,
        done,
        "mkt_campaigns_disclaimer_v1",
        "ALTER TABLE mkt_campaigns ADD COLUMN IF NOT EXISTS disclaimer TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN mkt_campaigns.disclaimer IS '活动详细免责说明（在活动页面底部展示的活动规则）'"
    );

    // ── 营销卡券会员方案：限定模型支持独立排序权重 credit_model_sorts（数值越大越靠前） ──
    once_migration!(
        pool,
        done,
        "mkt_member_plans_credit_model_sorts_v1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS credit_model_sorts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN mkt_member_plans.credit_model_sorts IS '卡券指定模型排序权重 JSON({\"mid\": 10})，数值越大越靠前'"
    );

    // ── 模型表与预设模型库预扣费兜底修正：默认 1.0，修复历史 <= 0 的模型记录防零预扣透支 ──
    once_migration!(
        pool,
        done,
        "models_pre_deduction_enforce_positive_v1",
        "ALTER TABLE models ALTER COLUMN pre_deduction SET DEFAULT 1.0",
        "ALTER TABLE model_library ALTER COLUMN pre_deduction SET DEFAULT 1.0",
        "UPDATE models SET pre_deduction = 1.0 WHERE pre_deduction IS NULL OR pre_deduction <= 0",
        "UPDATE model_library SET pre_deduction = 1.0 WHERE pre_deduction IS NULL OR pre_deduction <= 0"
    );

    // ── ComfyUI 接入插件 全面升级整型字段为 BIGINT / INT8 (i64) 对齐系统统一规范 ──
    // 仅升级仍为 integer / smallint 的列（幂等）；均为小配置表，ALTER TYPE 瞬时完成。
    once_migration!(
        pool,
        done,
        "comfyui_bridge_tables_to_bigint_v1",
        r#"DO $$
DECLARE
    t text;
    alter_clauses text;
BEGIN
    FOREACH t IN ARRAY ARRAY['comfyui_servers', 'comfyui_workflows', 'comfyui_dispatch_rules'] LOOP
        SELECT string_agg('ALTER COLUMN ' || quote_ident(column_name) || ' TYPE BIGINT', ', ')
        INTO alter_clauses
        FROM information_schema.columns
        WHERE table_schema = 'public'
          AND table_name = t
          AND column_name IN (
              'timeout_secs', 'is_active', 'priority', 'weight', 'sort_order',
              'max_pending_tasks', 'content_audit'
          )
          AND data_type IN ('integer', 'smallint');

        IF alter_clauses IS NOT NULL AND alter_clauses <> '' THEN
            EXECUTE 'ALTER TABLE ' || quote_ident(t) || ' ' || alter_clauses;
        END IF;
    END LOOP;
END $$;"#
    );

    // ── 令牌启用/禁用三态隔离：0=用户手动禁用，1=启用，2=随归属用户禁用而系统连带禁用（解封用户时仅恢复 2→1） ──
    once_migration!(
        pool,
        done,
        "api_tokens_owner_switch_restore_v1",
        r#"UPDATE api_tokens t
           SET is_active = 2, updated_at = CURRENT_TIMESTAMP
           FROM users u
           WHERE t.user_id = u.id AND u.is_active = 0 AND t.is_active <> 2"#
    );

    // ── 用户端「令牌管理」路由由 /tokens 更名为 /apikeys：仅迁移失效路由 key，绝不改写管理员已配置的中英文名称、排序或开关 ──
    once_migration!(
        pool,
        done,
        "menu_config_tokens_to_apikeys_v1",
        r#"UPDATE settings SET value = (
              SELECT COALESCE(
                jsonb_set(
                  value::jsonb,
                  '{items}',
                  COALESCE((
                    SELECT jsonb_agg(
                      CASE WHEN elem->>'key' = '/tokens' THEN
                        jsonb_set(elem, '{key}', '"/apikeys"'::jsonb)
                      ELSE elem END
                      ORDER BY ord
                    )
                    FROM jsonb_array_elements(COALESCE(value::jsonb->'items', '[]'::jsonb)) WITH ORDINALITY AS a(elem, ord)
                  ), '[]'::jsonb)
                )::text,
                value
              )
            )
            WHERE key = 'menu_config_settings'
              AND value IS NOT NULL
              AND value <> ''
              AND value::jsonb->'items' @> '[{"key":"/tokens"}]'::jsonb"#
    );

    // ── 用户昵称数据库层强校验数据清洗：放宽至 VARCHAR(30)，允许 NULL，对齐 v4 最低 4 字符规则清洗异常历史数据（CHECK 约束由下方 v4 一次性施加，避免重复全表正则扫描及误清 4-5 字昵称） ──
    once_migration!(
        pool,
        done,
        "users_nickname_validate_constraint_v3",
        "ALTER TABLE users DROP CONSTRAINT IF EXISTS chk_users_nickname",
        "ALTER TABLE users ALTER COLUMN nickname TYPE VARCHAR(30)",
        r#"UPDATE users
           SET nickname = CASE
               WHEN char_length(
                   SUBSTRING(
                       REGEXP_REPLACE(
                           nickname,
                           '[\x00-\x25\x27-\x2C\x2E-\x2F\x3A-\x40\x5B-\x5E\x60\x7B-\x7F[:space:][:cntrl:]\u0080-\u00BF\u00D7\u00F7\u2000-\u2BFF\u2E00-\u2E7F\u3000-\u303F\uE000-\uF8FF\uFE00-\uFE6F\uFF00-\uFF0F\uFF1A-\uFF20\uFF3B-\uFF40\uFF5B-\uFF65\uFFE0-\uFFFF\U0001F000-\U0001FAFF]+',
                           '',
                           'g'
                       )
                       FROM 1 FOR 30
                   )
               ) >= 4
               AND SUBSTRING(
                   REGEXP_REPLACE(
                       nickname,
                       '[\x00-\x25\x27-\x2C\x2E-\x2F\x3A-\x40\x5B-\x5E\x60\x7B-\x7F[:space:][:cntrl:]\u0080-\u00BF\u00D7\u00F7\u2000-\u2BFF\u2E00-\u2E7F\u3000-\u303F\uE000-\uF8FF\uFE00-\uFE6F\uFF00-\uFF0F\uFF1A-\uFF20\uFF3B-\uFF40\uFF5B-\uFF65\uFFE0-\uFFFF\U0001F000-\U0001FAFF]+',
                       '',
                       'g'
                   )
                   FROM 1 FOR 30
               ) !~ '^[-_&]+$'
               THEN SUBSTRING(
                   REGEXP_REPLACE(
                       nickname,
                       '[\x00-\x25\x27-\x2C\x2E-\x2F\x3A-\x40\x5B-\x5E\x60\x7B-\x7F[:space:][:cntrl:]\u0080-\u00BF\u00D7\u00F7\u2000-\u2BFF\u2E00-\u2E7F\u3000-\u303F\uE000-\uF8FF\uFE00-\uFE6F\uFF00-\uFF0F\uFF1A-\uFF20\uFF3B-\uFF40\uFF5B-\uFF65\uFFE0-\uFFFF\U0001F000-\U0001FAFF]+',
                       '',
                       'g'
                   )
                   FROM 1 FOR 30
               )
               ELSE NULL
           END
           WHERE nickname IS NOT NULL
             AND (
                 char_length(nickname) < 4
                 OR char_length(nickname) > 30
                 OR nickname ~ '^[-_&]+$'
                 OR nickname ~ '[\x00-\x25\x27-\x2C\x2E-\x2F\x3A-\x40\x5B-\x5E\x60\x7B-\x7F[:space:][:cntrl:]\u0080-\u00BF\u00D7\u00F7\u2000-\u2BFF\u2E00-\u2E7F\u3000-\u303F\uE000-\uF8FF\uFE00-\uFE6F\uFF00-\uFF0F\uFF1A-\uFF20\uFF3B-\uFF40\uFF5B-\uFF65\uFFE0-\uFFFF\U0001F000-\U0001FAFF]'
             )"#
    );

    // ── 上游渠道配置：支持 NewAPI 系统访问令牌 + 上游用户 ID 拉取账号私有/VIP 专属分组倍率 ──
    once_migration!(
        pool,
        done,
        "channel_configs_newapi_user_access_token_v1",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS upstream_user_id TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS upstream_access_token TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN channel_configs.upstream_user_id IS 'NewAPI 等上游用户数字 ID（作为 New-Api-User 请求头拉取私有分组倍率）'",
        "COMMENT ON COLUMN channel_configs.upstream_access_token IS 'NewAPI 等上游安全设置中的系统访问令牌（拉取 /api/user/self/groups 专属分组倍率）'"
    );

    // ── MCP 图片服务：系统内置，默认关闭。开放模型存在 plugin_configs，不在这里写死。
    once_migration!(
        pool,
        done,
        "mcp_service_plugin_v1",
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
        VALUES (
            'mcp_service',
            'MCP 服务',
            '把已上架的图片模型接到 Cursor 等客户端。地址为 /mcp，使用现有中继密钥。出图与扣费走图片中继，不另计费。',
            0,
            'admin',
            'system_builtin',
            1,
            86,
            'MCP 服务',
            'access',
            CURRENT_TIMESTAMP,
            CURRENT_TIMESTAMP
        )
        ON CONFLICT (name) DO UPDATE SET
            category = 'system_builtin',
            title = EXCLUDED.title,
            description = EXCLUDED.description,
            show_in_admin_menu = EXCLUDED.show_in_admin_menu,
            admin_menu_title = EXCLUDED.admin_menu_title,
            admin_menu_default_tab = EXCLUDED.admin_menu_default_tab;"#
    );

    once_migration!(
        pool,
        done,
        "mcp_dedicated_token_unique_v1",
        r#"UPDATE api_tokens SET only_playground_2026 = 1
           WHERE name = 'MCP服务' AND COALESCE(only_playground_2026, 0) = 0"#,
        r#"DELETE FROM api_tokens a
           WHERE a.name = 'MCP服务'
             AND EXISTS (
               SELECT 1 FROM api_tokens b
               WHERE b.name = 'MCP服务'
                 AND b.user_id = a.user_id
                 AND b.id < a.id
             )"#,
        r#"CREATE UNIQUE INDEX IF NOT EXISTS uidx_api_tokens_mcp_dedicated
           ON api_tokens (user_id)
           WHERE name = 'MCP服务'"#
    );

    // ChatGPT 自定义 MCP：OAuth 客户端、一次性授权码、刷新令牌。访问令牌仍用「MCP服务」密钥。
    once_migration!(
        pool,
        done,
        "mcp_oauth_chatgpt_v1",
        r#"CREATE TABLE IF NOT EXISTS mcp_oauth_clients (
            id BIGSERIAL PRIMARY KEY,
            client_id TEXT NOT NULL UNIQUE,
            client_name TEXT NOT NULL DEFAULT '',
            redirect_uris TEXT NOT NULL DEFAULT '[]',
            token_endpoint_auth_method TEXT NOT NULL DEFAULT 'none',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mcp_oauth_codes (
            id BIGSERIAL PRIMARY KEY,
            code TEXT NOT NULL UNIQUE,
            client_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            redirect_uri TEXT NOT NULL,
            code_challenge TEXT NOT NULL,
            expires_at TIMESTAMPTZ NOT NULL,
            used BIGINT NOT NULL DEFAULT 0
        )"#,
        r#"CREATE TABLE IF NOT EXISTS mcp_oauth_refresh (
            id BIGSERIAL PRIMARY KEY,
            token TEXT NOT NULL UNIQUE,
            client_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            expires_at TIMESTAMPTZ NOT NULL,
            revoked BIGINT NOT NULL DEFAULT 0
        )"#
    );

    // ── 站点安全 IP 防刷默认值（3/30/10）已由 RegistrationSettings #[serde(default)] 保障并自动忽略废弃字段，
    // 系统更新不再改写已存在的 registration_settings ──

    // ── 用户等级专属推广模式：支持配置通过邀请链接注册的新用户自动分配的目标用户等级 ──
    once_migration!(
        pool,
        done,
        "user_levels_invite_target_group_key_v1",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS invite_target_group_key TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN user_levels.invite_target_group_key IS '专属推广模式下通过该等级用户邀请链接注册的新用户自动分配的目标等级 group_key，空字符串表示跟随系统默认注册等级'"
    );

    // ── 营销卡券会员：卡券模型折扣倍率独立开关（0=默认不开启跟随站点模型，(0, 1]=开启开关固定按卡券倍率计费，含 1.0 原价倍率不跟随站点折扣） ──
    once_migration!(
        pool,
        done,
        "marketing_membership_credit_discount_switch_v1",
        "ALTER TABLE mkt_member_plans ALTER COLUMN credit_discount SET DEFAULT 0.0",
        "COMMENT ON COLUMN mkt_member_plans.credit_discount IS '卡券模型折扣倍率（0=未开启开关默认跟随站点模型折扣；(0, 1]=开启开关固定按卡券倍率计费，1.0代表固定1倍率不跟随站点折扣）'",
        "ALTER TABLE mkt_member_credits ALTER COLUMN credit_discount SET DEFAULT 0.0",
        "COMMENT ON COLUMN mkt_member_credits.credit_discount IS '卡券模型折扣倍率（0=未开启开关默认跟随站点模型折扣；(0, 1]=开启开关固定按卡券倍率计费，1.0代表固定1倍率不跟随站点折扣）'",
        "UPDATE mkt_member_plans SET credit_discount = 0.0 WHERE ABS(credit_discount - 1.0) < 0.000001 AND (credit_model_discounts IS NULL OR credit_model_discounts = '' OR credit_model_discounts = '{}')",
        "UPDATE mkt_member_credits SET credit_discount = 0.0 WHERE ABS(credit_discount - 1.0) < 0.000001 AND (model_discounts IS NULL OR model_discounts = '' OR model_discounts = '{}')"
    );

    // ── 用户等级专属推广模式：受邀新用户分配等级支持有效期（永久有效 / 按天 / 按小时）及到期自动回退 ──
    once_migration!(
        pool,
        done,
        "user_levels_invite_target_duration_v1",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS invite_target_duration_mode TEXT NOT NULL DEFAULT 'permanent'",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS invite_target_duration_days BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS invite_target_duration_hours BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN user_levels.invite_target_duration_mode IS '受邀分配等级有效期模式: permanent=永久有效, days=按天有效, hours=按小时有效'",
        "COMMENT ON COLUMN user_levels.invite_target_duration_days IS '受邀分配等级有效天数（mode=days 时生效）'",
        "COMMENT ON COLUMN user_levels.invite_target_duration_hours IS '受邀分配等级有效小时数（mode=hours 时生效）'",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS invite_level_target_group TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS invite_level_expires_at TIMESTAMPTZ",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS invite_level_reverted BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN users.invite_level_target_group IS '受邀注册时自动分配的临时目标等级 group_key'",
        "COMMENT ON COLUMN users.invite_level_expires_at IS '受邀注册分配等级的到期时间，NULL 表示永久有效或未分配'",
        "COMMENT ON COLUMN users.invite_level_reverted IS '受邀注册临时等级是否已到期回退（0=未回退，1=已回退）'",
        "CREATE INDEX IF NOT EXISTS idx_users_invite_level_expiry ON users (invite_level_expires_at) WHERE invite_level_expires_at IS NOT NULL AND invite_level_reverted = 0"
    );

    // ── 营销卡券会员订阅周期续费开关（按月/按季/按年分别独立控制是否允许续费） ──
    once_migration!(
        pool,
        done,
        "marketing_membership_cycle_renew_enabled_v1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS renew_enabled_month BIGINT NOT NULL DEFAULT 1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS renew_enabled_quarter BIGINT NOT NULL DEFAULT 1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS renew_enabled_year BIGINT NOT NULL DEFAULT 1",
        "COMMENT ON COLUMN mkt_member_plans.renew_enabled_month IS '按月订阅是否支持续费（1=支持续费，0=仅限首次开通不支持续费）'",
        "COMMENT ON COLUMN mkt_member_plans.renew_enabled_quarter IS '按季订阅是否支持续费（1=支持续费，0=仅限首次开通不支持续费）'",
        "COMMENT ON COLUMN mkt_member_plans.renew_enabled_year IS '按年订阅是否支持续费（1=支持续费，0=仅限首次开通不支持续费）'"
    );

    // ── 用户等级专属推广模式：支持配置通过邀请专属链接进入注册页时单独开启用户名注册、邮箱注册（无视全局注册关闭开关，仍遵循站点安全配置） ──
    once_migration!(
        pool,
        done,
        "user_levels_invite_allow_reg_methods_v1",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS invite_allow_username_reg BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS invite_allow_email_reg BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN user_levels.invite_allow_username_reg IS '专属推广模式下通过该等级用户邀请链接进入注册页时是否支持用户名注册（1=支持，0=跟随全局注册设置）'",
        "COMMENT ON COLUMN user_levels.invite_allow_email_reg IS '专属推广模式下通过该等级用户邀请链接进入注册页时是否支持邮箱注册（1=支持，0=跟随全局注册设置）'"
    );

    // ── 火山视频转素材ID插件：支持绑定项既可选择上游渠道预设(channel)，又可直连配置多火山官方账号(volc_account: AK/SK/ProjectName/Region) ──
    once_migration!(
        pool,
        done,
        "upstream_asset_bindings_volc_account_v1",
        "ALTER TABLE upstream_asset_bindings ALTER COLUMN is_active TYPE BIGINT",
        "ALTER TABLE upstream_asset_bindings ALTER COLUMN channel_config_id SET DEFAULT 0",
        "ALTER TABLE upstream_asset_bindings ADD COLUMN IF NOT EXISTS source_type TEXT NOT NULL DEFAULT 'channel'",
        "ALTER TABLE upstream_asset_bindings ADD COLUMN IF NOT EXISTS volc_ak TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE upstream_asset_bindings ADD COLUMN IF NOT EXISTS volc_sk TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE upstream_asset_bindings ADD COLUMN IF NOT EXISTS volc_project_name TEXT NOT NULL DEFAULT 'default'",
        "ALTER TABLE upstream_asset_bindings ADD COLUMN IF NOT EXISTS volc_region TEXT NOT NULL DEFAULT 'cn-beijing'",
        "COMMENT ON COLUMN upstream_asset_bindings.source_type IS '绑定来源模式：channel=关联上游渠道预设，volc_account=直连火山官方账号(AK/SK)'",
        "COMMENT ON COLUMN upstream_asset_bindings.volc_ak IS '直连火山官方账号 AccessKey ID'",
        "COMMENT ON COLUMN upstream_asset_bindings.volc_sk IS '直连火山官方账号 SecretAccessKey'",
        "COMMENT ON COLUMN upstream_asset_bindings.volc_project_name IS '直连火山官方账号所属方舟项目名称(ProjectName)，默认 default'",
        "COMMENT ON COLUMN upstream_asset_bindings.volc_region IS '直连火山官方账号接入地域：cn-beijing(国内版) / ap-southeast-1(国际版)'"
    );

    // ── 异步任务按提交时模型 mid 精确结算（不受模型下架/禁用、同 model_id 多变体影响）；百行级小配置表 models 直接建索引避免 CONCURRENTLY 等待全库长事务快照 ──
    once_migration!(
        pool,
        done,
        "logs_model_mid_and_models_model_id_idx_v1",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS model_mid TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN logs.model_mid IS '提交时解析到的模型 mid；异步任务终态按此精确定位模型结算，空串为升级前旧记录（回退按 model 查找）'",
        "CREATE INDEX IF NOT EXISTS idx_models_model_id ON models (model_id)"
    );

    // ── 支付渠道手续费：下单时按渠道百分比计算（默认货币），计入渠道应收 pay_amount，不计入入账 amount ──
    once_migration!(
        pool,
        done,
        "orders_channel_fee_amount_v1",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS fee_amount DOUBLE PRECISION NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN orders.fee_amount IS '支付渠道手续费（站点默认货币），已计入 pay_amount，不入余额；0 表示无手续费'"
    );

    // ── 升级待支付订单轮询部分索引：后台异步 CONCURRENTLY 原地替换旧索引为 (last_polled_at ASC NULLS FIRST, created_at ASC)，启动零阻塞且不留旧索引垃圾 ──
    once_heavy_migration!(
        pool,
        done,
        "order_reconcile_poll_idx_v2",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_orders_pending_poll",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_orders_pending_poll ON orders (last_polled_at ASC NULLS FIRST, created_at ASC) WHERE status = 'pending'"
    );

    // ── Google Gemini 原生生图转发规则补齐 :streamGenerateContent 流式路径重写映射 ──
    once_migration!(
        pool,
        done,
        "google_gemini_image_stream_forward_rules_v1",
        r#"UPDATE forward_rules
           SET config_json = jsonb_set(
               config_json::jsonb,
               '{path_rewrites}',
               jsonb_path_query_array(
                   COALESCE(config_json::jsonb->'path_rewrites', '[]'::jsonb),
                   '$[*] ? (@.old != "/v1/models/${model}:streamGenerateContent" && @.old != "/v1beta/models/${model}:streamGenerateContent")'
               ) || '[{"old":"/v1/models/${model}:streamGenerateContent","new":"/v1/models/${model}:streamGenerateContent"},{"old":"/v1beta/models/${model}:streamGenerateContent","new":"/v1beta/models/${model}:streamGenerateContent"}]'::jsonb
           )::text
           WHERE name = 'Google Gemini 原生生图'"#
    );

    // ── 上游渠道配置预设：支持配置火山引擎 Access Key ID / Secret Access Key 并查询缓存账户余额 ──
    once_migration!(
        pool,
        done,
        "channel_configs_volc_credentials_balance_v1",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS volc_ak TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS volc_sk TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS upstream_balance DOUBLE PRECISION",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS upstream_balance_updated_at TIMESTAMPTZ",
        "COMMENT ON COLUMN channel_configs.volc_ak IS '火山引擎 Access Key ID（用于查询上游账户余额）'",
        "COMMENT ON COLUMN channel_configs.volc_sk IS '火山引擎 Secret Access Key（用于查询上游账户余额）'",
        "COMMENT ON COLUMN channel_configs.upstream_balance IS '最近一次查询到的上游账户可用余额（如火山引擎现金/可用余额）'",
        "COMMENT ON COLUMN channel_configs.upstream_balance_updated_at IS '最近一次查询上游账户余额的时间'"
    );

    // ── 创作中心2026 内容审核异常映射增量补齐 safety system / 安全策略等上游拦截特征 ──
    run_once_helper(pool, done, "playground_2026_error_mappings_v5", || {
        helpers::error_mappings::merge_playground_2026_error_mapping_patterns(
            pool,
            &["moderation"],
        )
    })
    .await;

    // ── 创作中心2026 版权异常映射：只补 copyright 代号，不覆盖已有规则 ──
    run_once_helper(pool, done, "playground_2026_error_mappings_v6", || {
        helpers::error_mappings::ensure_playground_2026_error_mapping_codes(
            pool,
            &["copyright"],
        )
    })
    .await;

    // ── 创作中心2026：Seedance 2.5 任务类型不符时，卡片告诉用户改去编辑或延长 ──
    run_once_helper(pool, done, "playground_2026_error_mappings_v9", || {
        helpers::error_mappings::replace_playground_2026_error_mapping_rules(
            pool,
            &["seedance25_extend", "seedance25_task"],
        )
    })
    .await;

    // ── 创作中心2026：已保存的 Seedance 2.5 预设改绑 seedance2.5，不改方案文档 ──
    run_once_helper(pool, done, "playground_2026_seedance25_preset_rebind_v1", || {
        helpers::playground::rebind_playground_2026_seedance25_presets(pool)
    })
    .await;

    // ── 模型渠道分组与上游渠道配置预设：落盘 last_used_at 字段，消除列表查询对 logs 大表的关联子查询全表扫描（近 48h 慢回填剥离至后台重队列，已升级站点自动跳过） ──
    let had_channels_last_used_v1 = done.contains("channels_and_configs_last_used_at_column_v1");
    once_migration!(
        pool,
        done,
        "channels_and_configs_last_used_at_column_v1",
        "ALTER TABLE channels ADD COLUMN IF NOT EXISTS last_used_at TIMESTAMPTZ",
        "ALTER TABLE channel_configs ADD COLUMN IF NOT EXISTS last_used_at TIMESTAMPTZ",
        "COMMENT ON COLUMN channels.last_used_at IS '渠道分组最近一次调用时间'",
        "COMMENT ON COLUMN channel_configs.last_used_at IS '上游渠道配置最近一次调用时间'",
        "UPDATE channels SET last_used_at = updated_at WHERE last_used_at IS NULL AND quota_used > 0",
        "UPDATE channel_configs SET last_used_at = updated_at WHERE last_used_at IS NULL AND quota_used > 0"
    );
    if !had_channels_last_used_v1 {
        once_heavy_migration!(
            pool,
            done,
            "channels_last_used_at_logs_backfill_v1",
            r#"UPDATE channels c
               SET last_used_at = GREATEST(COALESCE(c.last_used_at, r.max_ts), r.max_ts)
               FROM (
                   SELECT channel_id, MAX(created_at) AS max_ts
                   FROM logs
                   WHERE created_at >= CURRENT_TIMESTAMP - INTERVAL '48 hours'
                     AND channel_id > 0
                   GROUP BY channel_id
               ) r
               WHERE c.id = r.channel_id"#
        );
    }

    // ── 模型卡券按次兑换码支持：热表 logs 同步加列确保请求零报错；冷表 logs_archive 移入后台串行重队列（pg_attribute 零锁判存兼容已升级库） ──
    once_migration!(
        pool,
        done,
        "model_voucher_count_redemption_v1",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS voucher_type TEXT NOT NULL DEFAULT 'amount'",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS voucher_count_deduct BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN user_model_vouchers.voucher_type IS '卡券类型：amount=面额卡券，count=按次卡券'",
        "COMMENT ON COLUMN logs.voucher_count_deduct IS '模型按次卡券抵扣次数（0=未使用，1=按次抵扣1次）'"
    );
    once_heavy_migration!(
        pool,
        done,
        "logs_archive_voucher_count_deduct_v1",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'logs_archive'::regclass AND attname = 'voucher_count_deduct' AND NOT attisdropped) THEN
                ALTER TABLE logs_archive ADD COLUMN voucher_count_deduct BIGINT NOT NULL DEFAULT 0;
                COMMENT ON COLUMN logs_archive.voucher_count_deduct IS '模型按次卡券抵扣次数（0=未使用，1=按次抵扣1次）';
            END IF;
        END $$;"#
    );

    // ── 令牌按次使用限制：api_tokens 增加 usage_limit 与 usage_used（BIGINT） ──
    once_migration!(
        pool,
        done,
        "api_tokens_usage_count_limit_v1",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS usage_limit BIGINT NOT NULL DEFAULT -1",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS usage_used BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN api_tokens.usage_limit IS '令牌总使用次数上限（-1=不限制，>=0=限制最大调用次数）'",
        "COMMENT ON COLUMN api_tokens.usage_used IS '令牌已使用次数累计'"
    );

    // ── 营销小游戏活动：增加配音与音效开关 enable_sound（BIGINT，1=开启，0=关闭并隐藏游戏界面声音按钮） ──
    once_migration!(
        pool,
        done,
        "marketing_games_plugin_v6_enable_sound",
        "ALTER TABLE mkt_game_campaigns ADD COLUMN IF NOT EXISTS enable_sound BIGINT NOT NULL DEFAULT 1",
        "COMMENT ON COLUMN mkt_game_campaigns.enable_sound IS '是否开启游戏配音与背景音效（1=开启并展示声音按钮，0=关闭配音且隐藏游戏界面声音按钮）'"
    );

    // ── 在线充值订单：落盘第三方支付渠道原始详情 JSON 缓存字段 ──
    once_migration!(
        pool,
        done,
        "orders_channel_detail_json_v1",
        "ALTER TABLE orders ADD COLUMN IF NOT EXISTS channel_detail_json TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN orders.channel_detail_json IS '第三方支付渠道原始详情JSON（回调或查单落库缓存）'"
    );

    // ── 103Token 视频生成预置转发规则（兼容 OpenAI、多模态 content[] 及可灵官方 contents/settings/options 格式） ──
    once_migration!(
        pool,
        done,
        "system_preset_token103_video_rule_v1",
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT '103Token 视频生成', '103token',
               '将标准视频生成请求（/v1/video/generations、/v1/videos）或可灵官方原生请求（/text-to-video、/image-to-video、/omni-video 及 contents/settings/options）转换为 103Token 视频网关格式（POST /v1/videos），自动支持 GET /v1/videos/${task_id} 异步轮询',
               '{"target_type":"token103_video","path_rewrite":{"old":"/v1/video/generations","new":"/v1/videos"},"auth_type":"bearer","poll_path":"/v1/videos/${task_id}"}',
               '视频', 1, '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = '103Token 视频生成' AND category = '视频')"#
    );

    // ── 补齐 Qwen-Audio-3.1 三条计费规则为手动添加（6 开头 PID）、上架运营模型表并绑定创作中心 2026 方案 ──
    run_once_helper(pool, done, "qwen_audio_3_1_models_v1", || helpers::qwen_audio_3_1::seed_qwen_audio_3_1(pool)).await;

    // ── 火山视频转素材ID插件：新增通用协议扩展配置 JSON 字段（收纳 asset_model、skip_moderation 等协议专属设置，避免表字段膨胀） ──
    once_migration!(
        pool,
        done,
        "upstream_asset_bindings_config_json_v1",
        "ALTER TABLE upstream_asset_bindings ADD COLUMN IF NOT EXISTS config_json TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN upstream_asset_bindings.config_json IS '绑定协议通用扩展配置 JSON（如 open_asset 协议的 asset_model、skip_moderation 等）'"
    );

    // ── 模型管理：新增独立「卡券折扣限价」字段（未开启时回退遵循 API 折扣限价） ──
    once_migration!(
        pool,
        done,
        "models_voucher_site_discount_v1",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS voucher_site_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE models ADD COLUMN IF NOT EXISTS voucher_site_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS voucher_site_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "ALTER TABLE model_library ADD COLUMN IF NOT EXISTS voucher_site_discount_enabled BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN models.voucher_site_discount IS '卡券折扣限价倍率（开启时兑换卡券/营销卡券会员配置折扣不低于此值，1.0=原价）'",
        "COMMENT ON COLUMN models.voucher_site_discount_enabled IS '卡券折扣限价开关（0=未设置回退遵循API折扣限价，1=独立启用）'"
    );

    Ok(())
}
