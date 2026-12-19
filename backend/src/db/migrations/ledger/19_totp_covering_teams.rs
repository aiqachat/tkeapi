/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use sqlx::PgPool;
use std::collections::HashSet;

#[allow(unused_imports)]
use crate::db::migrations::{helpers, once_heavy_migration, once_migration};

pub async fn run(pool: &PgPool, done: &mut HashSet<String>) -> anyhow::Result<()> {
    // ── 日用量统计覆盖索引补 token_id / total_tokens 列（logs 覆盖索引已演进至 logs_and_stats_covering_index_fix_v5，本迁移不再重复构建） ──
    once_heavy_migration!(
        pool,
        done,
        "logs_and_stats_covering_index_fix_v4",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_usage_daily_stats_user_covering_v3 ON usage_daily_stats (user_id, stat_date) INCLUDE (model, token_id, total_cost, total_pre_deduct_gift, total_pre_deduct_voucher, total_requests, total_tokens, success_count)",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_usage_daily_stats_user_covering_v2",
        "ANALYZE usage_daily_stats",
    );

    // ── 用户两步验证（2FA / TOTP）：新增 totp_enabled（BIGINT）、totp_secret（AES-GCM 密文）、totp_backup_codes（SHA-256 哈希数组 JSON） ──
    once_migration!(
        pool,
        done,
        "users_totp_2fa_v1",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS totp_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS totp_secret TEXT",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS totp_backup_codes TEXT",
        "COMMENT ON COLUMN users.totp_enabled IS '是否已启用两步验证 2FA/TOTP（0=未启用，1=已启用）'",
        "COMMENT ON COLUMN users.totp_secret IS 'AES-256-GCM 加密后的 Base32 TOTP 密钥'",
        "COMMENT ON COLUMN users.totp_backup_codes IS '一次性备用恢复码 SHA-256 哈希 JSON 数组'"
    );

    // ── 两步验证（2FA / TOTP）默认关闭：仅在 login_settings 缺失时初始化，已存在时保持 0 改写（缺键由 serde default=false 兜底） ──
    once_migration!(
        pool,
        done,
        "login_settings_totp_default_false_v1",
        r#"INSERT INTO settings (key, value) VALUES (
            'login_settings',
            '{"enable_username_login":true,"enable_mobile_login":false,"enable_email_login":false,"enable_wechat_login":false,"enable_google_login":false,"enable_totp":false}'
        ) ON CONFLICT (key) DO NOTHING"#
    );

    // ── 营销卡券会员方案与卡券账本支持「模型卡次数券」（按次抵扣权益） ──
    once_migration!(
        pool,
        done,
        "mkt_member_plan_count_voucher_v1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_amount BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_duration_mode TEXT NOT NULL DEFAULT 'permanent'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_duration_days BIGINT NOT NULL DEFAULT 30",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_duration_hours BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_grant_mode TEXT NOT NULL DEFAULT 'per_cycle'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_model_ids TEXT NOT NULL DEFAULT '[]'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_model_sorts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN mkt_member_plans.count_enabled IS '是否开启模型卡次数券权益（0=关闭，1=开启）'",
        "COMMENT ON COLUMN mkt_member_plans.count_amount IS '发放的模型调用次数（整数，大于 0）'",
        "COMMENT ON COLUMN mkt_member_plans.count_duration_mode IS '次数券有效期模式（permanent=永久，days=按天，hours=按小时，cycle=随订阅周期）'",
        "COMMENT ON COLUMN mkt_member_plans.count_duration_days IS '次数券有效天数（count_duration_mode=days 时生效）'",
        "COMMENT ON COLUMN mkt_member_plans.count_duration_hours IS '次数券有效小时数（count_duration_mode=hours 时生效）'",
        "COMMENT ON COLUMN mkt_member_plans.count_grant_mode IS '订阅次数券发放频率（monthly/quarterly/per_cycle/once_monthly/once_quarterly/once）'",
        "COMMENT ON COLUMN mkt_member_plans.count_model_ids IS '次数券可用模型列表 JSON 数组（[] 表示全部模型可用）'",
        "COMMENT ON COLUMN mkt_member_plans.count_model_sorts IS '次数券指定模型排序权重 JSON({\"mid\": 10})，数值越大越靠前'",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS voucher_type TEXT NOT NULL DEFAULT 'amount'",
        "COMMENT ON COLUMN mkt_member_credits.voucher_type IS '卡券类型：amount=消费额度券，count=模型卡次数券'"
    );

    // ── 令牌营销（Token Marketing）：第三方软件对接指引配置表 ──
    once_migration!(
        pool,
        done,
        "token_marketing_items_v1",
        r#"CREATE TABLE IF NOT EXISTS token_marketing_items (
            id BIGSERIAL PRIMARY KEY,
            title TEXT NOT NULL DEFAULT '',
            logo TEXT NOT NULL DEFAULT '',
            call_url TEXT NOT NULL DEFAULT '',
            description TEXT NOT NULL DEFAULT '',
            video_tutorial TEXT NOT NULL DEFAULT '',
            image_text_tutorial TEXT NOT NULL DEFAULT '',
            sort_order BIGINT NOT NULL DEFAULT 0,
            is_active BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )"#,
        "CREATE INDEX IF NOT EXISTS idx_token_marketing_items_sort ON token_marketing_items (is_active, sort_order DESC, id ASC)",
        "COMMENT ON TABLE token_marketing_items IS '令牌营销配置表（令牌管理页第三方软件对接导航与教程弹窗）'",
        "COMMENT ON COLUMN token_marketing_items.title IS '第三方软件名称标题'",
        "COMMENT ON COLUMN token_marketing_items.logo IS '第三方软件 Logo 图标 URL 或图标标识'",
        "COMMENT ON COLUMN token_marketing_items.call_url IS '调用网址 / 对接地址'",
        "COMMENT ON COLUMN token_marketing_items.description IS '文字说明描述'",
        "COMMENT ON COLUMN token_marketing_items.video_tutorial IS '视频教程地址（支持直链视频或嵌入链接）'",
        "COMMENT ON COLUMN token_marketing_items.image_text_tutorial IS '图文教程（富文本 HTML）'",
        "COMMENT ON COLUMN token_marketing_items.sort_order IS '排序权重（数值越大越靠前）'",
        "COMMENT ON COLUMN token_marketing_items.is_active IS '是否启用（1=启用，0=停用）'"
    );

    // ── 模型卡次数券（会员方案 + 兑换码）：支持单模型独立调用次数上限与可选无总调用次数限制 ──
    once_migration!(
        pool,
        done,
        "count_voucher_per_model_limits_v1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_total_unlimited BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS count_model_amounts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN mkt_member_plans.count_total_unlimited IS '次数券是否不限总调用次数（0=限制总调用次数，1=不限总次数仅按各模型独立次数）'",
        "COMMENT ON COLUMN mkt_member_plans.count_model_amounts IS '次数券单模型独立调用次数上限 JSON({\"mid\": 30})'",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS total_unlimited BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS model_counts TEXT NOT NULL DEFAULT '{}'",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS model_remaining TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN mkt_member_credits.total_unlimited IS '次数券是否不限总调用次数（0=限制总次数，1=不限总次数仅按各模型独立次数）'",
        "COMMENT ON COLUMN mkt_member_credits.model_counts IS '次数券各模型初始调用次数上限 JSON({\"mid\": 30})'",
        "COMMENT ON COLUMN mkt_member_credits.model_remaining IS '次数券各模型剩余可用调用次数 JSON({\"mid\": 30})'",
        "ALTER TABLE mkt_coupon_holds ADD COLUMN IF NOT EXISTS model_key TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN mkt_coupon_holds.model_key IS '次数券单模型限次预扣命中的模型键（用于失败原路退回对应模型剩余次数）'",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS total_unlimited BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS model_counts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN redemptions.total_unlimited IS '按次模型卡券兑换码是否不限总调用次数（0=限制总次数，1=不限总次数仅按各模型独立次数）'",
        "COMMENT ON COLUMN redemptions.model_counts IS '按次模型卡券兑换码单模型调用次数上限 JSON({\"mid\": 30})'",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS total_unlimited BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS model_counts TEXT NOT NULL DEFAULT '{}'",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS model_remaining TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN user_model_vouchers.total_unlimited IS '按次模型卡券是否不限总调用次数（0=限制总次数，1=不限总次数仅按各模型独立次数）'",
        "COMMENT ON COLUMN user_model_vouchers.model_counts IS '按次模型卡券各模型初始调用次数上限 JSON({\"mid\": 30})'",
        "COMMENT ON COLUMN user_model_vouchers.model_remaining IS '按次模型卡券各模型剩余可用调用次数 JSON({\"mid\": 30})'",
        "ALTER TABLE user_model_voucher_holds ADD COLUMN IF NOT EXISTS model_key TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN user_model_voucher_holds.model_key IS '按次模型卡券单模型限次预扣命中的模型键（用于失败原路退回对应模型剩余次数）'"
    );

    // ── 令牌营销默认预设：WorkBuddy 自定义模型接入教程 ──
    once_migration!(
        pool,
        done,
        "token_marketing_preset_workbuddy_v1",
        r#"INSERT INTO token_marketing_items (
            title,
            logo,
            call_url,
            description,
            video_tutorial,
            image_text_tutorial,
            sort_order,
            is_active
        )
        SELECT
            'WorkBuddy',
            '/assets/icons/lobe/workbuddy.svg',
            '{{base_url}}/v1/chat/completions',
            E'1. 前置准备：在本页点击「创建 API 令牌」生成并复制 sk- 开头的密钥；前往「模型广场」复制所需调用的模型名称（如 doubao-seed-2-1-lite-260915）。\n2. 添加模型：打开 WorkBuddy 客户端，在左侧「功能 -> 模型」页面右上角点击「添加模型」，将供应商下拉框滚动到底部，选择「其他 -> 自定义」。\n3. 填写参数：在「接口地址」填入 {{base_url}}/v1/chat/completions（务必包含 /v1/chat/completions 后缀），粘贴 API Key 后点击「测试连接」验证成功，填入模型名称并保存即可在对话中切换使用。',
            '',
            '<h3>一、前置准备</h3><p>在配置 WorkBuddy 前，请先在本站控制台获取以下三项对接凭证：</p><ol><li><strong>API 接口地址</strong>：使用上方调用网址 <code>{{base_url}}/v1/chat/completions</code>（注意必须在站点域名后补全 <code>/v1/chat/completions</code>）。</li><li><strong>API 令牌（API Key）</strong>：在当前「令牌管理」页面点击 <strong>「创建 API 令牌」</strong>，复制生成的以 <code>sk-</code> 开头的密钥。</li><li><strong>模型名称（Model ID）</strong>：前往顶部导航栏 <strong>「模型广场」</strong> 找到所需模型，点击复制完整模型 ID（例如 <code>doubao-seed-2-1-lite-260915</code>）。</li></ol><hr/><h3>二、图文接入步骤</h3><h4>步骤 1：打开设置，进入模型管理</h4><p>1. 打开 WorkBuddy 客户端，在左侧导航栏的 <strong>「功能」</strong> 分类下点击 <strong>「模型」</strong>。<br/>2. 在右侧 <strong>「自定义模型」</strong> 区域，点击右上角的 <strong>「添加模型」</strong> 按钮（配置会自动保存至本地 <code>~/.workbuddy/models.json</code> 或 <code>%USERPROFILE%\.workbuddy\models.json</code>）。</p><p><img src="/assets/docs/workbuddy/image1.png" alt="进入模型设置并添加模型" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><h4>步骤 2：选择供应商为「自定义」</h4><p>1. 在弹出的 <strong>「添加模型」</strong> 窗口中，点击 <strong>「供应商（仅支持 OpenAI 兼容协议 API）」</strong> 下拉框。<br/>2. 将下拉列表滚动到底部 <strong>「其他」</strong> 分类，点击选择 <strong>「自定义」</strong>。</p><p><img src="/assets/docs/workbuddy/image2.png" alt="选择供应商为自定义" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><h4>步骤 3：配置接口地址、密钥与模型参数</h4><p>参考下图指引，将控制台获取的信息依次填入对应输入框：</p><p><img src="/assets/docs/workbuddy/image3.png" alt="配置接口与模型参数" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><ol><li><strong>接口地址</strong>：填入完整对话端点地址 <code>{{base_url}}/v1/chat/completions</code>（<strong>重要：末尾必须补全 <code>/v1/chat/completions</code></strong>）。</li><li><strong>API Key</strong>：粘贴在「令牌管理」中复制的 <code>sk-</code> 密钥。</li><li><strong>连通性校验</strong>：填写地址与密钥后，点击右侧 <strong>「测试连接」</strong>，弹出 <strong>「连接成功」</strong> 提示后再继续。</li><li><strong>模型名称</strong>：粘贴从「模型广场」复制的标准模型名称（如 <code>doubao-seed-2-1-lite-260915</code>）。</li><li><strong>高级配置</strong>（按需勾选）：支持 Function Calling 勾选「工具调用」；多模态视觉模型勾选「图片输入」；DeepSeek-R1 / Thinking 等推理模型勾选「思考模式 / 允许关闭思考」。</li><li>点击右下角 <strong>「保存」</strong> 完成添加。</li></ol><h4>步骤 4：在会话中选择模型并开始使用</h4><p>1. 回到 WorkBuddy 对话界面，在底部输入框右下角的模型切换下拉框中，选择刚刚添加的自定义模型。<br/>2. 发送任意消息（如“你好”），即可通过本站高速网关调用大模型。</p><p><img src="/assets/docs/workbuddy/image4.png" alt="在对话中选择模型并验证使用" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>点击「测试连接」报错或无响应？</strong> 请确认接口地址末尾已补全 <code>/v1/chat/completions</code>，且无多余空格。</li><li><strong>提示 401 Unauthorized？</strong> 请确认复制的 <code>sk-</code> 令牌处于启用状态、未过期且账户余额充足。</li><li><strong>返回 404 Not Found 或 Model Not Found？</strong> 请核对填写的「模型名称」是否与本站「模型广场」中的模型 ID 严格一致（区分大小写与连字符）。</li></ul>',
            100,
            1
        WHERE NOT EXISTS (
            SELECT 1 FROM token_marketing_items WHERE LOWER(title) = 'workbuddy'
        )"#
    );

    // ── 用户昵称数据库层强校验：最低长度放宽至 4 个字符（4-30 个字符，支持各国语言、数字及英文符号 - _ &，禁止其他标点、空白或纯符号） ──
    once_migration!(
        pool,
        done,
        "users_nickname_validate_constraint_v4",
        "ALTER TABLE users DROP CONSTRAINT IF EXISTS chk_users_nickname",
        r#"ALTER TABLE users ADD CONSTRAINT chk_users_nickname CHECK (
            nickname IS NULL
            OR (
                char_length(nickname) >= 4
                AND char_length(nickname) <= 30
                AND nickname !~ '^[-_&]+$'
                AND nickname !~ '[\x00-\x25\x27-\x2C\x2E-\x2F\x3A-\x40\x5B-\x5E\x60\x7B-\x7F[:space:][:cntrl:]\u0080-\u00BF\u00D7\u00F7\u2000-\u2BFF\u2E00-\u2E7F\u3000-\u303F\uE000-\uF8FF\uFE00-\uFE6F\uFF00-\uFF0F\uFF1A-\uFF20\uFF3B-\uFF40\uFF5B-\uFF65\uFFE0-\uFFFF\U0001F000-\U0001FAFF]'
            )
        )"#
    );

    // ── 清理存量用户钱包字段的浮点数精度残差（如 -1e-17 导致前端展示 -0.000000）并统一四舍五入至 6 位小数 ──
    once_migration!(
        pool,
        done,
        "users_wallet_float_epsilon_cleanup_v1",
        r#"UPDATE users
           SET balance = CASE WHEN ABS(balance) < 0.0000005 THEN 0 ELSE ROUND(balance::numeric, 6)::double precision END,
               gift_balance = CASE WHEN gift_balance < 0.0000005 THEN 0 ELSE ROUND(gift_balance::numeric, 6)::double precision END,
               commission_balance = CASE WHEN commission_balance < 0.0000005 THEN 0 ELSE ROUND(commission_balance::numeric, 6)::double precision END,
               credit_limit = CASE WHEN credit_limit < 0.0000005 THEN 0 ELSE ROUND(credit_limit::numeric, 6)::double precision END,
               used_quota = CASE WHEN used_quota < 0.0000005 THEN 0 ELSE ROUND(used_quota::numeric, 6)::double precision END,
               gift_used_quota = CASE WHEN gift_used_quota < 0.0000005 THEN 0 ELSE ROUND(gift_used_quota::numeric, 6)::double precision END
           WHERE (ABS(balance) < 0.0000005 AND balance <> 0)
              OR (gift_balance < 0.0000005 AND gift_balance <> 0)
              OR (commission_balance < 0.0000005 AND commission_balance <> 0)
              OR (credit_limit < 0.0000005 AND credit_limit <> 0)
              OR (used_quota < 0.0000005 AND used_quota <> 0)
              OR (gift_used_quota < 0.0000005 AND gift_used_quota <> 0)"#
    );

    // ── logs 表高频 Autovacuum：每笔请求先 INSERT 后 UPDATE（is_completed 在部分索引谓词内，无法 HOT），默认 20% 比例在千万行大表上要积压数百万死元组才清理，
    //    导致 Visibility Map 失效（Index Only Scan 退化为百万次回表）与在途部分索引膨胀；改为固定 5 万行触发。排在索引构建之前，使其在长耗时构建期间即生效 ──
    once_heavy_migration!(
        pool,
        done,
        "logs_autovacuum_tuning_v1",
        "ALTER TABLE logs SET (autovacuum_vacuum_scale_factor = 0.0, autovacuum_vacuum_threshold = 50000, autovacuum_analyze_scale_factor = 0.0, autovacuum_analyze_threshold = 50000, autovacuum_vacuum_cost_limit = 2000, autovacuum_vacuum_cost_delay = 2)",
    );

    // ── 视觉部分覆盖索引（原 v5 的全局/用户覆盖索引已由尾部 v6 补齐 coupon_deduct 取代，此处保留迁移 ID 与视觉索引，旧索引卸载后移至 v6 尾部确保零无索引窗口） ──
    once_heavy_migration!(
        pool,
        done,
        "logs_and_stats_covering_index_fix_v5",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_vision_stat_covering_v1 ON logs (created_at DESC) INCLUDE (id, user_id, team_id, cost, pre_deduct_gift, pre_deduct_voucher, status_code, is_completed, prompt_tokens, completion_tokens, has_video, action_type, model, token_id) WHERE action_type = ANY(ARRAY['图片','视频','封装'])",
        "ANALYZE logs",
    );

    // ── 卸载残留的半覆盖旧索引 idx_logs_action_created_stats（避免按 action_type 汇总统计时劫持执行计划引发大量 Heap Fetch 回表慢查询，统一走 idx_logs_stat_covering_v5 / idx_logs_user_stat_covering_v5 纯内存 Index Only Scan；
    //    须排在 v5 之后：保证视觉部分覆盖索引建好后才卸载，避免出现无 action_type 索引窗口） ──
    once_heavy_migration!(
        pool,
        done,
        "logs_drop_legacy_action_created_stats_v1",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_action_created_stats",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_action_type_created",
        "ANALYZE logs",
    );

    // ── 创作中心2026：模型级临时存储生命周期（10分钟自动清理作品记录与云存储文件） ──
    once_migration!(
        pool,
        done,
        "playground_2026_temp_storage_v1",
        "ALTER TABLE playground_2026_assets ADD COLUMN IF NOT EXISTS is_temporary BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE playground_2026_assets ADD COLUMN IF NOT EXISTS expire_at TIMESTAMPTZ",
        "COMMENT ON COLUMN playground_2026_assets.is_temporary IS '是否为临时存储（0=永久保存，1=临时存储按期清理）'",
        "COMMENT ON COLUMN playground_2026_assets.expire_at IS '临时存储过期销毁时间（到期后物理删除云存储并软删记录）'",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_assets_temp_expire ON playground_2026_assets (is_temporary, expire_at) WHERE is_deleted = 0 AND is_temporary = 1",
        "ALTER TABLE playground_2026_project_assets ADD COLUMN IF NOT EXISTS is_temporary BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE playground_2026_project_assets ADD COLUMN IF NOT EXISTS expire_at TIMESTAMPTZ",
        "COMMENT ON COLUMN playground_2026_project_assets.is_temporary IS '是否为临时存储（0=永久保存，1=临时存储）'",
        "COMMENT ON COLUMN playground_2026_project_assets.expire_at IS '临时存储过期销毁时间'"
    );

    // ── 模型广场：模型价格变动历史表（按配置周期巡检记录模型价格与折扣变动快照） ──
    once_migration!(
        pool,
        done,
        "model_price_history_v1",
        r#"CREATE TABLE IF NOT EXISTS model_price_history (
            id BIGSERIAL PRIMARY KEY,
            model_id BIGINT NOT NULL DEFAULT 0,
            mid TEXT NOT NULL DEFAULT '',
            model_key TEXT NOT NULL DEFAULT '',
            original_id TEXT NOT NULL DEFAULT '',
            model_name TEXT NOT NULL DEFAULT '',
            provider_name TEXT NOT NULL DEFAULT '',
            type_name TEXT NOT NULL DEFAULT '',
            change_type TEXT NOT NULL DEFAULT 'initial',
            change_summary TEXT NOT NULL DEFAULT '',
            previous_snapshot TEXT NOT NULL DEFAULT '',
            current_snapshot TEXT NOT NULL DEFAULT '{}',
            fingerprint TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE model_price_history IS '模型广场价格变动历史记录表'",
        "COMMENT ON COLUMN model_price_history.change_type IS '变动类型：initial=初始收录, down=价格下调, up=价格上调, changed=计费调整'",
        "CREATE INDEX IF NOT EXISTS idx_model_price_history_model_id ON model_price_history (model_id, id DESC)",
        "CREATE INDEX IF NOT EXISTS idx_model_price_history_mid ON model_price_history (mid, id DESC)",
        "CREATE INDEX IF NOT EXISTS idx_model_price_history_orig_id ON model_price_history (original_id, id DESC)",
        "CREATE INDEX IF NOT EXISTS idx_model_price_history_created ON model_price_history (created_at DESC, id DESC)"
    );

    // ── 归档日志冷表：将旧默认 0 天升级为默认 60 天（游标索引已演进至下方 idx_logs_archive_stat_covering_v1 一步到位创建，避免未升级站点白建再删） ──
    once_heavy_migration!(
        pool,
        done,
        "logs_archive_cursor_index_v1",
        r#"UPDATE settings
           SET value = jsonb_set(value::jsonb, '{log_row_retention_days}', '60'::jsonb, true)::text
           WHERE key = 'log_cleanup_settings'
             AND COALESCE((value::jsonb ->> 'log_row_retention_days')::bigint, 0) = 0"#,
    );

    // ── 用户团队：等级开关与名额、团队钱包、令牌/日志/创作中心2026 空间隔离 ──
    once_migration!(
        pool,
        done,
        "user_teams_v1",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS team_enabled BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS team_max_owned BIGINT NOT NULL DEFAULT 2",
        "ALTER TABLE user_levels ADD COLUMN IF NOT EXISTS team_max_joined BIGINT NOT NULL DEFAULT 5",
        "COMMENT ON COLUMN user_levels.team_enabled IS '1=该等级可使用用户团队'",
        "COMMENT ON COLUMN user_levels.team_max_owned IS '该等级默认可创建的团队数，0=不能创建'",
        "COMMENT ON COLUMN user_levels.team_max_joined IS '该等级默认可加入的团队数，0=不能加入'",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS team_max_owned_override BIGINT",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS team_max_joined_override BIGINT",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS current_team_id BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN users.team_max_owned_override IS '个人可创建团队数；NULL 跟随等级'",
        "COMMENT ON COLUMN users.team_max_joined_override IS '个人可加入团队数；NULL 跟随等级'",
        "COMMENT ON COLUMN users.current_team_id IS '当前控制台身份：0=个人，>0=user_teams.id'",
        "ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN api_tokens.team_id IS '0=个人密钥；>0 时扣 user_teams 钱包'",
        "ALTER TABLE logs ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN logs.team_id IS '0=个人消费；>0 时预扣与退款走团队钱包'",
        r#"CREATE TABLE IF NOT EXISTS user_teams (
            id BIGSERIAL PRIMARY KEY,
            name TEXT NOT NULL DEFAULT '',
            owner_user_id TEXT NOT NULL DEFAULT '',
            balance DOUBLE PRECISION NOT NULL DEFAULT 0,
            gift_balance DOUBLE PRECISION NOT NULL DEFAULT 0,
            used_quota DOUBLE PRECISION NOT NULL DEFAULT 0,
            gift_used_quota DOUBLE PRECISION NOT NULL DEFAULT 0,
            invite_code TEXT NOT NULL DEFAULT '',
            status BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE user_teams IS '用户自建团队。余额只有现金和赠送金，无信控，不能为负'",
        "COMMENT ON COLUMN user_teams.status IS '1=使用中，0=已解散'",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_user_teams_invite_code ON user_teams (invite_code) WHERE invite_code <> '' AND status = 1",
        "CREATE INDEX IF NOT EXISTS idx_user_teams_owner ON user_teams (owner_user_id, status)",
        r#"CREATE TABLE IF NOT EXISTS user_team_members (
            id BIGSERIAL PRIMARY KEY,
            team_id BIGINT NOT NULL DEFAULT 0,
            user_id TEXT NOT NULL DEFAULT '',
            role BIGINT NOT NULL DEFAULT 0,
            status BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON COLUMN user_team_members.role IS '1=创建者，0=成员'",
        "COMMENT ON COLUMN user_team_members.status IS '1=在团队中，0=已退出或被移除'",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_user_team_members_active ON user_team_members (team_id, user_id) WHERE status = 1",
        "CREATE INDEX IF NOT EXISTS idx_user_team_members_user ON user_team_members (user_id, status)",
        r#"CREATE TABLE IF NOT EXISTS user_team_invites (
            id BIGSERIAL PRIMARY KEY,
            team_id BIGINT NOT NULL DEFAULT 0,
            code TEXT NOT NULL DEFAULT '',
            email TEXT NOT NULL DEFAULT '',
            status BIGINT NOT NULL DEFAULT 1,
            created_by TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON COLUMN user_team_invites.email IS '空=开放链接；非空=只允许该邮箱的站内账号接受'",
        "COMMENT ON COLUMN user_team_invites.status IS '1=有效，0=已作废或已使用'",
        "CREATE INDEX IF NOT EXISTS idx_user_team_invites_code ON user_team_invites (code, status)",
        "ALTER TABLE playground_2026_workflows ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE playground_2026_assets ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE playground_2026_project_assets ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE playground_2026_projects ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE playground_2026_albums ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE playground_2026_conversations ADD COLUMN IF NOT EXISTS team_id BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN playground_2026_workflows.team_id IS '0=个人空间；>0=该团队空间，与个人内容分开'",
        "DROP INDEX IF EXISTS idx_pg2026_albums_user_favorites",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pg2026_albums_user_team_favorites ON playground_2026_albums (user_id, team_id) WHERE kind = 'favorites'",
        "CREATE INDEX IF NOT EXISTS idx_api_tokens_user_team ON api_tokens (user_id, team_id)",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_workflows_user_team ON playground_2026_workflows (user_id, team_id) WHERE is_deleted = 0"
    );

    once_heavy_migration!(
        pool,
        done,
        "logs_team_id_index_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_team_created ON logs (team_id, created_at DESC) WHERE team_id > 0",
        "ANALYZE logs",
    );

    // 团队在途并发门禁与解散校验按 team_id 查未结日志：只索引团队在途行（个人行与已完成行不入索引，零额外写放大）。
    // 查询里须显式带 `team_id > 0` 常量条件，参数化的通用计划才能证明命中此部分索引。
    once_heavy_migration!(
        pool,
        done,
        "logs_inflight_team_index_v1",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_inflight_team ON logs (team_id) WHERE is_completed = 0 AND status_code IN (0, 200) AND team_id > 0"
    );

    once_migration!(
        pool,
        done,
        "user_teams_enabled_override_v1",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS team_enabled_override BIGINT",
        "COMMENT ON COLUMN users.team_enabled_override IS '个人团队开关：NULL 跟随等级，1 单独开启，0 单独关闭'"
    );

    // 冷表与热表列保持一致：logs_archive 补 team_id，归档不再丢团队归属。
    // 同步迁移完成后在后台串行执行（pg_attribute 零锁判存 + 2s 短锁探针重试）；列未就绪期间归档 SQL 整条失败回滚、热表数据原样保留，迁移完成后自动恢复。
    once_heavy_migration!(
        pool,
        done,
        "logs_archive_team_id_v1",
        r#"DO $$ BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'logs_archive'::regclass AND attname = 'team_id' AND NOT attisdropped) THEN
                ALTER TABLE logs_archive ADD COLUMN team_id BIGINT NOT NULL DEFAULT 0;
                COMMENT ON COLUMN logs_archive.team_id IS '0=个人消费；>0 为团队消费（与 logs.team_id 一致）';
            END IF;
        END $$;"#
    );

    once_migration!(
        pool,
        done,
        "users_user_type_v1",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS user_type TEXT NOT NULL DEFAULT 'official'",
        "COMMENT ON COLUMN users.user_type IS '普通用户类型：self_dev=自拓，existing=存量，official=官网，assigned=指派'",
        "UPDATE users SET user_type = 'self_dev' WHERE role = 'user' AND user_type = 'official' AND ((referred_by IS NOT NULL AND btrim(referred_by) <> '') OR COALESCE(referral_history, '') LIKE '%邀请注册%')"
    );

    once_migration!(
        pool,
        done,
        "user_type_logs_v1",
        r#"CREATE TABLE IF NOT EXISTS user_type_logs (
            id BIGSERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            old_type TEXT NOT NULL DEFAULT '',
            new_type TEXT NOT NULL DEFAULT '',
            operator TEXT NOT NULL DEFAULT '',
            operator_id TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'admin',
            remark TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE user_type_logs IS '用户类型变更历史日志'",
        "COMMENT ON COLUMN user_type_logs.source IS '变更来源: admin=管理员手动, system=系统自动'",
        "CREATE INDEX IF NOT EXISTS idx_user_type_logs_user_id ON user_type_logs(user_id)",
        "CREATE INDEX IF NOT EXISTS idx_user_type_logs_created_at ON user_type_logs(created_at DESC)"
    );

    once_migration!(
        pool,
        done,
        "user_team_invites_target_user_v1",
        "ALTER TABLE user_team_invites ADD COLUMN IF NOT EXISTS target_user_id TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN user_team_invites.target_user_id IS '站内定向邀请目标用户 users.id；空表示开放或仅按邮箱限制'",
        "CREATE INDEX IF NOT EXISTS idx_user_team_invites_target_user ON user_team_invites (target_user_id, status) WHERE target_user_id <> ''"
    );

    once_migration!(
        pool,
        done,
        "usage_daily_stats_autovacuum_tuning_v1",
        "ALTER TABLE usage_daily_stats SET (autovacuum_vacuum_scale_factor = 0.02, autovacuum_vacuum_threshold = 1000, autovacuum_analyze_scale_factor = 0.02, autovacuum_analyze_threshold = 500)"
    );

    once_migration!(
        pool,
        done,
        "registration_gift_claims_v1",
        r#"CREATE TABLE IF NOT EXISTS registration_gift_claims (
            id BIGSERIAL PRIMARY KEY,
            identity_type TEXT NOT NULL DEFAULT '',
            identity_key TEXT NOT NULL DEFAULT '',
            user_id TEXT NOT NULL DEFAULT '',
            reward_kind TEXT NOT NULL DEFAULT 'registration',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE (identity_type, identity_key)
        )"#,
        "COMMENT ON TABLE registration_gift_claims IS '真实身份（邮箱/手机/微信/Google）注册及拉新赠金永久单次领取台账，防解绑重绑与多子号重复套现'",
        "CREATE INDEX IF NOT EXISTS idx_reg_gift_claims_user ON registration_gift_claims (user_id)",
        r#"INSERT INTO registration_gift_claims (identity_type, identity_key, user_id, reward_kind)
           SELECT 'email', LOWER(BTRIM(email)), MIN(id), 'historical'
           FROM users
           WHERE email IS NOT NULL AND BTRIM(email) <> '' AND LOWER(BTRIM(email)) NOT LIKE '%@tokensbyte.local'
           GROUP BY LOWER(BTRIM(email))
           ON CONFLICT (identity_type, identity_key) DO NOTHING"#,
        r#"INSERT INTO registration_gift_claims (identity_type, identity_key, user_id, reward_kind)
           SELECT 'mobile', BTRIM(mobile), MIN(id), 'historical'
           FROM users
           WHERE mobile IS NOT NULL AND BTRIM(mobile) <> ''
           GROUP BY BTRIM(mobile)
           ON CONFLICT (identity_type, identity_key) DO NOTHING"#,
        r#"INSERT INTO registration_gift_claims (identity_type, identity_key, user_id, reward_kind)
           SELECT 'wechat', BTRIM(wechat_id), MIN(id), 'historical'
           FROM users
           WHERE wechat_id IS NOT NULL AND BTRIM(wechat_id) <> ''
           GROUP BY BTRIM(wechat_id)
           ON CONFLICT (identity_type, identity_key) DO NOTHING"#,
        r#"INSERT INTO registration_gift_claims (identity_type, identity_key, user_id, reward_kind)
           SELECT 'google', BTRIM(google_id), MIN(id), 'historical'
           FROM users
           WHERE google_id IS NOT NULL AND BTRIM(google_id) <> ''
           GROUP BY BTRIM(google_id)
           ON CONFLICT (identity_type, identity_key) DO NOTHING"#
    );

    once_migration!(
        pool,
        done,
        "users_ip_regions_v1",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS register_ip_region TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE users ADD COLUMN IF NOT EXISTS last_active_ip_region TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN users.register_ip_region IS '注册 IP 归属地摘要（由 IPBot 解析持久化）'",
        "COMMENT ON COLUMN users.last_active_ip_region IS '最后活跃 IP 归属地摘要（由 IPBot 解析持久化）'",
        "UPDATE users SET last_active_ip = BTRIM(register_ip) WHERE (last_active_ip IS NULL OR BTRIM(last_active_ip) = '') AND register_ip IS NOT NULL AND BTRIM(register_ip) <> ''"
    );

    // ── MCP 服务管理后台配置自愈与 OAuth 索引补齐
    once_migration!(
        pool,
        done,
        "mcp_service_admin_and_oauth_fix_v1",
        r#"UPDATE plugins
           SET description = '将已上架的聊天、图片、视频、音频与向量模型开放为标准 MCP 协议服务（/mcp），提供独立接入单页与 OAuth 授权，调用与计费统一走网关中继。',
               allowed_levels = CASE
                   WHEN allowed_levels = 'admin' OR BTRIM(COALESCE(allowed_levels, '')) = '' THEN 'all'
                   ELSE allowed_levels
               END,
               admin_menu_default_tab = CASE
                   WHEN admin_menu_default_tab IN ('access', 'open_models') OR BTRIM(COALESCE(admin_menu_default_tab, '')) = '' THEN 'basic'
                   ELSE admin_menu_default_tab
               END
           WHERE name = 'mcp_service'"#,
        "CREATE INDEX IF NOT EXISTS idx_mcp_oauth_codes_expires_at ON mcp_oauth_codes (expires_at)",
        "CREATE INDEX IF NOT EXISTS idx_mcp_oauth_refresh_user_id ON mcp_oauth_refresh (user_id)",
        "CREATE INDEX IF NOT EXISTS idx_mcp_oauth_refresh_expires_at ON mcp_oauth_refresh (expires_at)",
        "CREATE INDEX IF NOT EXISTS idx_mcp_oauth_clients_created_at ON mcp_oauth_clients (created_at)",
        "CREATE INDEX IF NOT EXISTS idx_mcp_oauth_clients_dedup ON mcp_oauth_clients (client_name, redirect_uris)"
    );

    // ── ArkLin DetailX 生成式视频超清修复（Standard / Pro 双模型、计费规则、转发规则与服务商分类） ──
    if !done.contains("seed_arklin_detailx_video_sr_v1") {
        helpers::arklin_detailx::seed_arklin_detailx(pool).await?;
        let _ = sqlx::query(
            "INSERT INTO sys_migration_history (id) VALUES ($1) ON CONFLICT (id) DO NOTHING",
        )
        .bind("seed_arklin_detailx_video_sr_v1")
        .execute(pool)
        .await;
        done.insert("seed_arklin_detailx_video_sr_v1".to_string());
    }

    // ── 站点协议（服务条款与隐私协议）默认开启：仅首次安装键缺失时初始化，系统更新绝不改写管理员已保存的 agreement_settings ──
    once_migration!(
        pool,
        done,
        "agreement_settings_default_enabled_v1",
        r#"INSERT INTO settings (key, value) VALUES (
            'agreement_settings',
            '{"tos_mode":"text","tos_mode_en":"text","privacy_mode":"text","privacy_mode_en":"text","tos_enabled":true,"privacy_enabled":true}'
        ) ON CONFLICT (key) DO NOTHING"#
    );

    Ok(())
}
