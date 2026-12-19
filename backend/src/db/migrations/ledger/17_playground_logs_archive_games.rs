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
    // v1 已在像素尺寸版本上记过完成。这里再跑一遍，把仍是 WxH 的尺寸表改成 1K/2K/4K。
    run_once_helper(pool, done, "playground_2026_gemini_nano_banana_21_scheme_v2", || helpers::gemini_nano_banana_21::seed_playground_2026_gemini_nano_banana_21_scheme(pool)).await;

    run_once_helper(pool, done, "playground_2026_error_mappings_v3", || {
        helpers::error_mappings::ensure_playground_2026_error_mapping_codes(
            pool,
            &["need_image"],
        )
    })
    .await;

    run_once_helper(pool, done, "playground_2026_error_mappings_v4", || {
        helpers::error_mappings::sync_playground_2026_error_mapping_copy(
            pool,
            &["need_image"],
        )
    })
    .await;

    run_once_helper(pool, done, "playground_2026_viduq3_schemes_v1", || helpers::viduq3::seed_playground_2026_viduq3_schemes(pool)).await;

    // v2 把分辨率改成了计费表里的 480p。官方是 540p/720p/1080p/2K/4K，这里改回。
    run_once_helper(pool, done, "playground_2026_viduq4_preview_scheme_v3", || helpers::viduq4_preview::seed_playground_2026_viduq4_preview_scheme(pool)).await;

    // ── 大表慢任务收拢至更新最末尾：保证前面主线程所有表的 once_migration 全部串行成功落地后，才在后台无锁构建 ──
    // 1. 请求日志大表 logs 在途与孤儿扫描部分索引 后台并发无锁构建（已淘汰的过渡覆盖索引交由后续 v4 一步到位创建，避免未升级库白建再删）
    once_heavy_migration!(
        pool,
        done,
        "logs_table_pending_indexes_rebuild_v2",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_inflight_user_action ON logs (user_id, action_type) WHERE is_completed = 0 AND status_code IN (0, 200)",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_orphan_scan ON logs (created_at) WHERE is_completed = 0 AND status_code = 0"
    );

    // 3. 请求日志与统计大表索引终极优化与瘦身清理（v3 覆盖索引已演进至下方 v4 一步到位创建，此处保留现役部分索引与旧索引卸载，消除写放大）
    once_heavy_migration!(
        pool,
        done,
        "logs_and_stats_indexes_optimize_and_prune_v3",
        // 异步任务轮询与超期退款终极二分部分索引（将 created_at 纳入索引前缀，超期扫描 0ms 二分命中）
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_pending_poll_v3 ON logs (created_at ASC, id ASC) WHERE is_completed = 0 AND status_code = 200",
        // Playground 画布 loading 状态部分索引（消除对大文本 TOAST 字段的 LIKE 全表解压扫描）
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_playground_projects_loading ON playground_projects (id) WHERE is_deleted = 0 AND canvas_data LIKE '%\"status\":\"loading\"%'",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_playground_2026_workflows_loading ON playground_2026_workflows (id) WHERE is_deleted = 0 AND canvas_data LIKE '%\"status\":\"loading\"%'",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_playground_2026_projects_loading ON playground_2026_projects (id) WHERE is_deleted = 0 AND canvas_data LIKE '%\"status\":\"loading\"%'",
        // 日用量统计表按日期+模型覆盖索引（消除模型大盘统计的回表）
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_usage_daily_stats_date_model_covering ON usage_daily_stats (stat_date, model) INCLUDE (total_requests, total_tokens, total_cost)",
        // 已由上方 idx_logs_pending_poll_v3 取代的旧轮询索引（取代它们的 logs 覆盖索引在 v5 建好后才卸载，避免出现无索引窗口）
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_pending_poll",
        "DROP INDEX CONCURRENTLY IF EXISTS idx_logs_is_completed_pending",
        // ── 【刷新统计信息】 ──
        "ANALYZE logs",
        "ANALYZE usage_daily_stats",
        "ANALYZE playground_projects",
    );

    // ── 腾讯云 MPS AI 换装规则收敛与火山方舟语音合成参考谷歌多路由整理 ──
    once_migration!(
        pool,
        done,
        "consolidate_tencent_tryon_and_volc_tts_forward_rules_v1",
        // 1. 火山方舟语音合成升级为多路由自适应规则（参考 Google 范式注入 path_rewrites）
        r#"UPDATE forward_rules
        SET name = '火山方舟 语音合成', category = '音频', rule_type = 'volcengine',
            description = 'OpenAI 语音合成（/v1/audio/speech）转火山方舟 TTS V3 SSE，支持官方原生 /api/v3/tts/unidirectional(sse) 自适应透传。渠道地址: openspeech.bytedance.com，密钥为 X-Api-Key，模型ID通过 X-Api-Resource-Id 传递',
            config_json = '{"target_type":"volcengine_tts","auth_type":"volcengine_tts","path_rewrites":[{"old":"/v1/audio/speech","new":"/api/v3/tts/unidirectional/sse"},{"old":"/api/v3/tts/unidirectional/sse","new":"/api/v3/tts/unidirectional/sse"},{"old":"/api/v3/tts/unidirectional","new":"/api/v3/tts/unidirectional"}]}'
        WHERE name IN ('火山方舟 语音合成', '火山方舟 语音合成 (TTS V3)') AND category = '音频' AND is_system = 1"#,
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT '火山方舟 语音合成', 'volcengine',
               'OpenAI 语音合成（/v1/audio/speech）转火山方舟 TTS V3 SSE，支持官方原生 /api/v3/tts/unidirectional(sse) 自适应透传。渠道地址: openspeech.bytedance.com，密钥为 X-Api-Key，模型ID通过 X-Api-Resource-Id 传递',
               '{"target_type":"volcengine_tts","auth_type":"volcengine_tts","path_rewrites":[{"old":"/v1/audio/speech","new":"/api/v3/tts/unidirectional/sse"},{"old":"/api/v3/tts/unidirectional/sse","new":"/api/v3/tts/unidirectional/sse"},{"old":"/api/v3/tts/unidirectional","new":"/api/v3/tts/unidirectional"}]}',
               '音频', 1, '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = '火山方舟 语音合成' AND category = '音频')"#,
        // 2. 关联模型重定向（将旧换装与旧 Chunked 规则平滑指向新规则）
        r#"UPDATE models m
        SET forward_rule_ids = (
            SELECT json_agg(DISTINCT CASE WHEN elem::text::bigint = del.id THEN n.id ELSE elem::text::bigint END)::text
            FROM jsonb_array_elements_text(m.forward_rule_ids::jsonb) AS elem
        ), updated_at = CURRENT_TIMESTAMP
        FROM (SELECT id FROM forward_rules WHERE name = '腾讯云 MPS AI 换装 (同步轮询)' LIMIT 1) n,
             (SELECT id FROM forward_rules WHERE name = '腾讯云 MPS AI 换装' LIMIT 1) del
        WHERE m.forward_rule_ids IS NOT NULL AND m.forward_rule_ids LIKE '[%]' AND m.forward_rule_ids::jsonb @> to_jsonb(del.id)"#,
        r#"UPDATE models m
        SET forward_rule_ids = (
            SELECT json_agg(DISTINCT CASE WHEN elem::text::bigint = del.id THEN n.id ELSE elem::text::bigint END)::text
            FROM jsonb_array_elements_text(m.forward_rule_ids::jsonb) AS elem
        ), updated_at = CURRENT_TIMESTAMP
        FROM (SELECT id FROM forward_rules WHERE name = '火山方舟 语音合成' AND category = '音频' LIMIT 1) n,
             (SELECT id FROM forward_rules WHERE name = '火山方舟 语音合成 (TTS V3 Chunked)' LIMIT 1) del
        WHERE m.forward_rule_ids IS NOT NULL AND m.forward_rule_ids LIKE '[%]' AND m.forward_rule_ids::jsonb @> to_jsonb(del.id)"#,
        // 3. 模型库重定向（model_library 同步对齐）
        r#"UPDATE model_library ml
        SET forward_rule_ids = (
            SELECT json_agg(DISTINCT CASE WHEN elem::text::bigint = del.id THEN n.id ELSE elem::text::bigint END)::text
            FROM jsonb_array_elements_text(ml.forward_rule_ids::jsonb) AS elem
        ), updated_at = CURRENT_TIMESTAMP
        FROM (SELECT id FROM forward_rules WHERE name = '腾讯云 MPS AI 换装 (同步轮询)' LIMIT 1) n,
             (SELECT id FROM forward_rules WHERE name = '腾讯云 MPS AI 换装' LIMIT 1) del
        WHERE ml.forward_rule_ids IS NOT NULL AND ml.forward_rule_ids LIKE '[%]' AND ml.forward_rule_ids::jsonb @> to_jsonb(del.id)"#,
        r#"UPDATE model_library ml
        SET forward_rule_ids = (
            SELECT json_agg(DISTINCT CASE WHEN elem::text::bigint = del.id THEN n.id ELSE elem::text::bigint END)::text
            FROM jsonb_array_elements_text(ml.forward_rule_ids::jsonb) AS elem
        ), updated_at = CURRENT_TIMESTAMP
        FROM (SELECT id FROM forward_rules WHERE name = '火山方舟 语音合成' AND category = '音频' LIMIT 1) n,
             (SELECT id FROM forward_rules WHERE name = '火山方舟 语音合成 (TTS V3 Chunked)' LIMIT 1) del
        WHERE ml.forward_rule_ids IS NOT NULL AND ml.forward_rule_ids LIKE '[%]' AND ml.forward_rule_ids::jsonb @> to_jsonb(del.id)"#,
        // 4. 彻底删除已淘汰的老旧系统规则
        "DELETE FROM forward_rules WHERE name IN ('腾讯云 MPS AI 换装', '火山方舟 语音合成 (TTS V3 Chunked)') AND is_system = 1"
    );

    // ── 腾讯云 TokenHub 混元生图 3.0 与 3.5 转发规则 ──
    once_migration!(
        pool,
        done,
        "tencent_tokenhub_hunyuan_image_v3_and_v35_forward_rules_v1",
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT '腾讯云 TokenHub 混元生图 3.0', 'tencent',
               '腾讯云 TokenHub 混元生图 3.0（hy-image-v3）同步文生图/参考生图原生通道。渠道地址: tokenhub.tencentmaas.com，鉴权头: Authorization: Bearer YOUR_API_KEY',
               '{"target_type":"tencent_tokenhub_image","auth_type":"bearer","path_rewrites":[{"old":"/v1/images/generations","new":"/v1/wand/hunyuan-image/v3-generation"},{"old":"/v1/wand/hunyuan-image/v3-generation","new":"/v1/wand/hunyuan-image/v3-generation"}]}',
               '图片', 1, '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = '腾讯云 TokenHub 混元生图 3.0' AND category = '图片')"#,
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
        SELECT '腾讯云 TokenHub 混元生图 3.5', 'tencent',
               '腾讯云 TokenHub 混元生图 3.5（hy-image-v3.5-preview）同步生图/多轮编辑/4K原生通道。渠道地址: tokenhub.tencentmaas.com，鉴权头: Authorization: Bearer YOUR_API_KEY',
               '{"target_type":"tencent_tokenhub_v35_image","auth_type":"bearer","path_rewrites":[{"old":"/v1/images/generations","new":"/v1/wand/hunyuan-image/v35-generation"},{"old":"/v1/wand/hunyuan-image/v35-generation","new":"/v1/wand/hunyuan-image/v35-generation"}]}',
               '图片', 1, '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
        WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = '腾讯云 TokenHub 混元生图 3.5' AND category = '图片')"#
    );

    // ── 归档日志冷表字段全量对齐、排查索引补充与系统内置插件注册 ──
    once_heavy_migration!(
        pool,
        done,
        "logs_archive_plugin_and_indexes_v1",
        // 1. 字段对齐（在建索引之前）：补齐 logs 历史追加缺失字段
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS commission_posted BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS coupon_deduct DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE logs_archive ADD COLUMN IF NOT EXISTS pre_deduct_voucher DOUBLE PRECISION NOT NULL DEFAULT 0",
        // 2. 补建冷库高频排查索引（无锁并发建立，消除全表扫描）
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_archive_log_id ON logs_archive (log_id) WHERE log_id IS NOT NULL AND log_id <> ''",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_logs_archive_task_id ON logs_archive (task_id) WHERE task_id IS NOT NULL AND task_id <> ''",
        // 3. 注册 logs_archive 系统内置插件
        r#"INSERT INTO plugins (name, title, description, is_enabled, allowed_levels, category, show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab, created_at, updated_at)
        VALUES (
            'logs_archive',
            '归档日志',
            '系统冷归档日志管理中心。专为历史超期请求日志（logs_archive）提供高性能查询、多维过滤、明细审计与对账分析，保护热表性能的同时杜绝历史数据断层。',
            1,
            'admin',
            'system_builtin',
            1,
            88,
            '归档日志',
            'archive_list',
            CURRENT_TIMESTAMP,
            CURRENT_TIMESTAMP
        )
        ON CONFLICT (name) DO UPDATE SET
            category = 'system_builtin',
            title = EXCLUDED.title,
            description = EXCLUDED.description;"#
    );

    // ── 火山 MediaKit 转发规则合并、多路由兼容与所属分类统一为「画质增强」 ──
    run_once_helper(pool, done, "volc_mediakit_forward_rules_unify_v1", || {
        helpers::volc_mediakit_image::sync_mediakit_forward_rules(pool)
    })
    .await;

    // ── Google Gemini 预设转发规则幂等追加 /v1beta/interactions 与 /v1/interactions 直达映射 ──
    let mig_key = "google_gemini_interactions_forward_rules_v1";
    if !done.contains(mig_key) {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, config_json FROM forward_rules WHERE name IN ('Google Gemini 原生生图', 'Google Gemini 格式转换 (聊天)')",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        for (id, cfg_str) in rows {
            if let Ok(mut cfg) = serde_json::from_str::<serde_json::Value>(&cfg_str) {
                if let Some(arr) = cfg.get_mut("path_rewrites").and_then(|v| v.as_array_mut()) {
                    let mut changed = false;
                    for path in ["/v1beta/interactions", "/v1/interactions"] {
                        if !arr
                            .iter()
                            .any(|r| r.get("old").and_then(|v| v.as_str()) == Some(path))
                        {
                            arr.push(serde_json::json!({ "old": path, "new": path }));
                            changed = true;
                        }
                    }
                    if changed {
                        if let Ok(new_cfg) = serde_json::to_string(&cfg) {
                            let _ = sqlx::query(
                                "UPDATE forward_rules SET config_json = $1 WHERE id = $2",
                            )
                            .bind(new_cfg)
                            .bind(id)
                            .execute(pool)
                            .await;
                        }
                    }
                }
            }
        }
        let _ = sqlx::query(
            "INSERT INTO sys_migration_history (id) VALUES ($1) ON CONFLICT DO NOTHING",
        )
        .bind(mig_key)
        .execute(pool)
        .await;
        done.insert(mig_key.into());
    }

    once_migration!(
        pool,
        done,
        "playground_2026_space_grants_v1",
        r#"CREATE TABLE IF NOT EXISTS playground_2026_space_grants (
            id BIGSERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            redemption_id BIGINT NOT NULL REFERENCES redemptions(id) ON DELETE RESTRICT,
            redemption_log_id BIGINT NOT NULL REFERENCES redemption_logs(id) ON DELETE RESTRICT,
            space_mb BIGINT NOT NULL,
            expires_at TIMESTAMPTZ,
            status BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE playground_2026_space_grants IS '创作空间兑换码发放的创作中心2026存储。单位 MB。status 1=生效，0=已收回。到期看 expires_at'",
        "COMMENT ON COLUMN playground_2026_space_grants.space_mb IS '这一次兑换增加的存储空间，单位 MB'",
        "COMMENT ON COLUMN playground_2026_space_grants.status IS '1=计入配额，0=已收回。过期仍保持 1，由 expires_at 判断'",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pg2026_space_grants_log ON playground_2026_space_grants (redemption_log_id)",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_space_grants_redemption ON playground_2026_space_grants (redemption_id)",
        "CREATE INDEX IF NOT EXISTS idx_pg2026_space_grants_user_active ON playground_2026_space_grants (user_id) WHERE status = 1"
    );

    once_migration!(
        pool,
        done,
        "redemption_eligibility_v1",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS condition_match BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS cond_min_balance DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS cond_month_spend DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS cond_total_spend DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS cond_month_recharge DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS cond_total_recharge DOUBLE PRECISION NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN redemptions.condition_match IS '0=已启用的兑换条件全部满足，1=满足其中一项。金额为 0 的条件不启用'",
        "COMMENT ON COLUMN redemptions.cond_min_balance IS '兑换前系统余额需达到的金额。0=不要求。不含赠送余额'",
        "COMMENT ON COLUMN redemptions.cond_month_spend IS '站点时区当月已结算消费需达到的金额。0=不要求'",
        "COMMENT ON COLUMN redemptions.cond_total_spend IS '累计已结算消费需达到的金额。0=不要求'",
        "COMMENT ON COLUMN redemptions.cond_month_recharge IS '站点时区当月充值需达到的金额。0=不要求。只算在线支付和管理员充入系统余额'",
        "COMMENT ON COLUMN redemptions.cond_total_recharge IS '累计充值需达到的金额。0=不要求。口径与当月充值相同'"
    );

    once_migration!(
        pool,
        done,
        "user_model_vouchers_log_id_v1",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS redemption_log_id BIGINT",
        "COMMENT ON COLUMN user_model_vouchers.redemption_log_id IS '关联 redemption_logs.id，用于按单次兑换作废与核销明细状态同步'",
        r#"WITH v_ranked AS (
            SELECT id, redemption_id, user_id,
                   ROW_NUMBER() OVER (PARTITION BY redemption_id, user_id ORDER BY id ASC) AS rn
            FROM user_model_vouchers
            WHERE redemption_log_id IS NULL
        ),
        l_ranked AS (
            SELECT id, redemption_id, user_id,
                   ROW_NUMBER() OVER (PARTITION BY redemption_id, user_id ORDER BY id ASC) AS rn
            FROM redemption_logs
        )
        UPDATE user_model_vouchers AS v
        SET redemption_log_id = l.id
        FROM v_ranked vr
        JOIN l_ranked l ON l.redemption_id = vr.redemption_id AND l.user_id = vr.user_id AND l.rn = vr.rn
        WHERE v.id = vr.id"#,
        "UPDATE redemption_logs AS l SET refunded = 1 FROM user_model_vouchers AS v WHERE v.redemption_log_id = l.id AND v.status <> 1 AND l.refunded = 0",
        "CREATE INDEX IF NOT EXISTS idx_user_model_vouchers_log_id ON user_model_vouchers (redemption_log_id)",
        "CREATE INDEX IF NOT EXISTS idx_user_model_vouchers_redemption_id ON user_model_vouchers (redemption_id)"
    );

    once_migration!(
        pool,
        done,
        "redemptions_desc_and_remark_v1",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS description TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS remark TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN redemptions.description IS '活动简介/广告语，发放与用户兑换时展示说明'",
        "COMMENT ON COLUMN redemptions.remark IS '管理员备注说明，仅后台管理者可见，支持在兑换管理列表快速编辑'"
    );

    run_once_helper(pool, done, "volc_mediakit_encapsulation_unify_v1", || helpers::volc_mediakit_image::seed(pool)).await;

    once_migration!(
        pool,
        done,
        "mkt_plan_offer_snapshot_v2",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS starts_at TIMESTAMPTZ",
        "COMMENT ON COLUMN mkt_member_credits.starts_at IS '下一期额度的开始时间。到点前 status=scheduled，不计入当前周期'",
        "ALTER TABLE mkt_member_orders ADD COLUMN IF NOT EXISTS tier_starts_at TIMESTAMPTZ",
        "COMMENT ON COLUMN mkt_member_orders.tier_starts_at IS '下一期会员等级的开始时间。到点才改用户等级，当前周期的等级保持不变'"
    );

    once_migration!(
        pool,
        done,
        "marketing_games_plugin_v1",
        r#"INSERT INTO plugins (
            name, title, description, is_enabled, allowed_levels, category,
            show_in_admin_menu, admin_menu_sort, admin_menu_title, admin_menu_default_tab
        ) VALUES (
            'marketing_games', '营销小游戏',
            '配置3D大转盘等互动抽奖游戏活动，支持多页面延时弹窗、360°立体旋转视角、卡券与余额奖品自用或分享好友兑换。',
            0, 'all', 'user',
            0, 48, '', 'campaigns'
        ) ON CONFLICT (name) DO NOTHING"#,
        r#"CREATE TABLE IF NOT EXISTS mkt_game_campaigns (
            id BIGSERIAL PRIMARY KEY,
            name TEXT NOT NULL DEFAULT '',
            game_type TEXT NOT NULL DEFAULT 'lucky_wheel',
            theme_style TEXT NOT NULL DEFAULT 'cartoon_vibrant',
            headline TEXT NOT NULL DEFAULT '',
            subtitle TEXT NOT NULL DEFAULT '',
            rules_text TEXT NOT NULL DEFAULT '',
            is_enabled BIGINT NOT NULL DEFAULT 1,
            placements_json TEXT NOT NULL DEFAULT '["playground_2026"]',
            popup_delay_seconds BIGINT NOT NULL DEFAULT 10,
            popup_frequency TEXT NOT NULL DEFAULT 'once_per_day',
            show_floating_entry BIGINT NOT NULL DEFAULT 1,
            daily_free_spins BIGINT NOT NULL DEFAULT 1,
            total_free_spins BIGINT NOT NULL DEFAULT 0,
            share_reward_spins BIGINT NOT NULL DEFAULT 1,
            share_reward_daily_limit BIGINT NOT NULL DEFAULT 3,
            condition_match BIGINT NOT NULL DEFAULT 0,
            cond_min_balance DOUBLE PRECISION NOT NULL DEFAULT 0,
            cond_month_spend DOUBLE PRECISION NOT NULL DEFAULT 0,
            cond_total_spend DOUBLE PRECISION NOT NULL DEFAULT 0,
            cond_month_recharge DOUBLE PRECISION NOT NULL DEFAULT 0,
            cond_total_recharge DOUBLE PRECISION NOT NULL DEFAULT 0,
            starts_at TIMESTAMPTZ,
            expires_at TIMESTAMPTZ,
            sort_order BIGINT NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE mkt_game_campaigns IS '营销小游戏活动配置表（如3D大转盘）'",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_campaigns_enabled_sort ON mkt_game_campaigns (is_enabled, sort_order DESC, id DESC)",
        r#"CREATE TABLE IF NOT EXISTS mkt_game_prizes (
            id BIGSERIAL PRIMARY KEY,
            campaign_id BIGINT NOT NULL REFERENCES mkt_game_campaigns(id) ON DELETE CASCADE,
            slot_index BIGINT NOT NULL DEFAULT 0,
            name TEXT NOT NULL DEFAULT '',
            badge_text TEXT NOT NULL DEFAULT '',
            color_hex TEXT NOT NULL DEFAULT '',
            icon_key TEXT NOT NULL DEFAULT 'gift',
            prize_type TEXT NOT NULL DEFAULT 'none',
            member_plan_id BIGINT NOT NULL DEFAULT 0,
            member_plan_cycle TEXT NOT NULL DEFAULT '',
            redemption_group_name TEXT NOT NULL DEFAULT '',
            quota_amount DOUBLE PRECISION NOT NULL DEFAULT 0,
            space_mb BIGINT NOT NULL DEFAULT 0,
            allowed_models TEXT NOT NULL DEFAULT '[]',
            valid_days BIGINT NOT NULL DEFAULT 0,
            extra_spins BIGINT NOT NULL DEFAULT 1,
            custom_instructions TEXT NOT NULL DEFAULT '',
            probability_weight BIGINT NOT NULL DEFAULT 100,
            total_stock BIGINT NOT NULL DEFAULT -1,
            used_stock BIGINT NOT NULL DEFAULT 0,
            per_user_win_limit BIGINT NOT NULL DEFAULT -1,
            allow_share BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE mkt_game_prizes IS '营销小游戏大转盘扇区奖品表'",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_prizes_campaign ON mkt_game_prizes (campaign_id, slot_index ASC, id ASC)",
        r#"CREATE TABLE IF NOT EXISTS mkt_game_records (
            id BIGSERIAL PRIMARY KEY,
            campaign_id BIGINT NOT NULL,
            campaign_name TEXT NOT NULL DEFAULT '',
            prize_id BIGINT NOT NULL,
            slot_index BIGINT NOT NULL DEFAULT 0,
            winner_user_id TEXT NOT NULL,
            prize_name TEXT NOT NULL DEFAULT '',
            prize_type TEXT NOT NULL DEFAULT 'none',
            prize_snapshot_json TEXT NOT NULL DEFAULT '{}',
            claim_code TEXT NOT NULL DEFAULT '',
            claim_status TEXT NOT NULL DEFAULT 'none',
            allow_share BIGINT NOT NULL DEFAULT 1,
            claimed_by_user_id TEXT NOT NULL DEFAULT '',
            claimed_at TIMESTAMPTZ,
            share_rewarded BIGINT NOT NULL DEFAULT 0,
            is_bonus_spin BIGINT NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE mkt_game_records IS '营销小游戏抽奖中奖记录与奖品兑换码核销表'",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_records_campaign_user ON mkt_game_records (campaign_id, winner_user_id, created_at DESC)",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_records_claimed_by ON mkt_game_records (claimed_by_user_id, claimed_at DESC)",
        "CREATE UNIQUE INDEX IF NOT EXISTS uidx_mkt_game_records_claim_code ON mkt_game_records (claim_code) WHERE claim_code <> ''",
        r#"CREATE TABLE IF NOT EXISTS mkt_game_bonus_spins (
            id BIGSERIAL PRIMARY KEY,
            campaign_id BIGINT NOT NULL,
            user_id TEXT NOT NULL,
            spins_granted BIGINT NOT NULL DEFAULT 1,
            spins_used BIGINT NOT NULL DEFAULT 0,
            source_type TEXT NOT NULL DEFAULT 'extra_spin',
            source_record_id BIGINT NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE mkt_game_bonus_spins IS '营销小游戏用户额外获赠抽奖次数（再来一次/好友核销裂变奖励）'",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_bonus_spins_campaign_user ON mkt_game_bonus_spins (campaign_id, user_id, created_at DESC)"
    );

    // ── 余额兑换码支持赠送金余额面值（gift_quota / gift_amount） ──
    once_migration!(
        pool,
        done,
        "redemptions_gift_quota_v1",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS gift_quota DOUBLE PRECISION NOT NULL DEFAULT 0",
        "ALTER TABLE redemption_logs ADD COLUMN IF NOT EXISTS gift_amount DOUBLE PRECISION NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN redemptions.gift_quota IS '余额兑换码的赠送金余额面值（计入 users.gift_balance）'",
        "COMMENT ON COLUMN redemption_logs.gift_amount IS '本次兑换入账的赠送金余额金额'"
    );

    // ── 营销小游戏增量补齐字段（兼容已执行早期 marketing_games_plugin_v1 的数据库） ──
    once_migration!(
        pool,
        done,
        "marketing_games_plugin_v2",
        "ALTER TABLE mkt_game_records ADD COLUMN IF NOT EXISTS is_bonus_spin BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE mkt_game_bonus_spins ADD COLUMN IF NOT EXISTS spins_used BIGINT NOT NULL DEFAULT 0"
    );

    // ── 营销小游戏 v3：游戏券套餐与购买记录完整闭环 ──
    once_migration!(
        pool,
        done,
        "marketing_games_plugin_v3",
        "ALTER TABLE mkt_game_campaigns ADD COLUMN IF NOT EXISTS allow_ticket_purchase BIGINT NOT NULL DEFAULT 1",
        "COMMENT ON COLUMN mkt_game_campaigns.allow_ticket_purchase IS '1=允许使用账户系统余额购买游戏券增加抽奖次数，0=关闭购券'",
        "ALTER TABLE mkt_game_records ADD COLUMN IF NOT EXISTS ticket_order_id BIGINT NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mkt_game_records.ticket_order_id IS '若使用游戏券抽奖(is_bonus_spin=2)，关联 mkt_game_ticket_orders.id'",
        r#"CREATE TABLE IF NOT EXISTS mkt_game_ticket_packages (
            id BIGSERIAL PRIMARY KEY,
            campaign_id BIGINT NOT NULL DEFAULT 0,
            name TEXT NOT NULL DEFAULT '',
            badge_text TEXT NOT NULL DEFAULT '',
            price DOUBLE PRECISION NOT NULL DEFAULT 10,
            spins_count BIGINT NOT NULL DEFAULT 20,
            valid_days BIGINT NOT NULL DEFAULT 0,
            per_user_limit BIGINT NOT NULL DEFAULT -1,
            total_stock BIGINT NOT NULL DEFAULT -1,
            sold_count BIGINT NOT NULL DEFAULT 0,
            sort_order BIGINT NOT NULL DEFAULT 10,
            is_enabled BIGINT NOT NULL DEFAULT 1,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE mkt_game_ticket_packages IS '营销小游戏游戏券套餐表（campaign_id=0为通用套餐，>0为指定活动专属套餐；valid_days=0长期有效，>0为购买后N天有效）'",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_ticket_packages_campaign ON mkt_game_ticket_packages (campaign_id, is_enabled, sort_order DESC, id ASC)",
        r#"CREATE TABLE IF NOT EXISTS mkt_game_ticket_orders (
            id BIGSERIAL PRIMARY KEY,
            order_no TEXT NOT NULL DEFAULT '',
            user_id TEXT NOT NULL,
            package_id BIGINT NOT NULL DEFAULT 0,
            package_name TEXT NOT NULL DEFAULT '',
            campaign_id BIGINT NOT NULL DEFAULT 0,
            source_campaign_id BIGINT NOT NULL DEFAULT 0,
            campaign_name TEXT NOT NULL DEFAULT '',
            price_paid DOUBLE PRECISION NOT NULL DEFAULT 0,
            spins_granted BIGINT NOT NULL DEFAULT 1,
            spins_used BIGINT NOT NULL DEFAULT 0,
            valid_days BIGINT NOT NULL DEFAULT 0,
            expires_at TIMESTAMPTZ,
            status TEXT NOT NULL DEFAULT 'active',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE mkt_game_ticket_orders IS '营销小游戏用户游戏券购买订单与剩余次数表（仅扣减账户系统余额 users.balance）'",
        "CREATE UNIQUE INDEX IF NOT EXISTS uidx_mkt_game_ticket_orders_order_no ON mkt_game_ticket_orders (order_no) WHERE order_no <> ''",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_ticket_orders_user_active ON mkt_game_ticket_orders (user_id, campaign_id, status, expires_at ASC)",
        "CREATE INDEX IF NOT EXISTS idx_mkt_game_ticket_orders_created ON mkt_game_ticket_orders (created_at DESC, id DESC)",
        r#"INSERT INTO mkt_game_ticket_packages (campaign_id, name, badge_text, price, spins_count, valid_days, per_user_limit, total_stock, sort_order, is_enabled)
        SELECT 0, '畅玩游戏券 · 20次', '热门体验', 10, 20, 0, -1, -1, 30, 1
        WHERE NOT EXISTS (SELECT 1 FROM mkt_game_ticket_packages LIMIT 1)"#,
        r#"INSERT INTO mkt_game_ticket_packages (campaign_id, name, badge_text, price, spins_count, valid_days, per_user_limit, total_stock, sort_order, is_enabled)
        SELECT 0, '超值游戏券 · 100次', '热销推荐', 50, 100, 0, -1, -1, 20, 1
        WHERE (SELECT COUNT(*) FROM mkt_game_ticket_packages) = 1"#,
        r#"INSERT INTO mkt_game_ticket_packages (campaign_id, name, badge_text, price, spins_count, valid_days, per_user_limit, total_stock, sort_order, is_enabled)
        SELECT 0, '至尊游戏券 · 300次', '多送100次·钜惠', 100, 300, 0, -1, -1, 10, 1
        WHERE (SELECT COUNT(*) FROM mkt_game_ticket_packages) = 2"#
    );

    // ── 营销小游戏 v4：单活动玩一次消耗游戏券张数 (tickets_per_spin) 与游戏券张数语义升级 ──
    once_migration!(
        pool,
        done,
        "marketing_games_plugin_v4",
        "ALTER TABLE mkt_game_campaigns ADD COLUMN IF NOT EXISTS tickets_per_spin BIGINT NOT NULL DEFAULT 1",
        "COMMENT ON COLUMN mkt_game_campaigns.tickets_per_spin IS '玩一次该小游戏需要消耗的游戏券张数（BIGINT，默认 1 张/次）'",
        "UPDATE mkt_game_ticket_packages SET name = REPLACE(name, '· 20次', '· 20张') WHERE name LIKE '%· 20次%'",
        "UPDATE mkt_game_ticket_packages SET name = REPLACE(name, '· 100次', '· 100张') WHERE name LIKE '%· 100次%'",
        "UPDATE mkt_game_ticket_packages SET name = REPLACE(name, '· 300次', '· 300张'), badge_text = REPLACE(badge_text, '多送100次', '多送100张') WHERE name LIKE '%· 300次%' OR badge_text LIKE '%多送100次%'"
    );

    // ── 上游渠道配置预设服务商字典表 (channel_providers) 与存量 provider_type 回填 ──
    once_migration!(
        pool,
        done,
        "channel_providers_v1",
        r#"CREATE TABLE IF NOT EXISTS channel_providers (
            id BIGSERIAL PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            name_en TEXT NOT NULL DEFAULT '',
            sort_order BIGINT NOT NULL DEFAULT 0,
            is_active BIGINT NOT NULL DEFAULT 1,
            is_system BIGINT NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE channel_providers IS '上游渠道配置预设服务商字典表'",
        r#"INSERT INTO channel_providers (name, name_en, sort_order, is_active, is_system)
           SELECT DISTINCT BTRIM(provider_type), '', 0, 1, 0
           FROM channel_configs
           WHERE provider_type IS NOT NULL
             AND BTRIM(provider_type) <> ''
             AND BTRIM(provider_type) <> 'high_availability_group'
           ON CONFLICT (name) DO NOTHING"#,
        r#"INSERT INTO channel_providers (name, name_en, sort_order, is_active, is_system)
           SELECT 'openai', 'OpenAI', 20, 1, 0
           WHERE NOT EXISTS (SELECT 1 FROM channel_providers LIMIT 1)"#,
        r#"INSERT INTO channel_providers (name, name_en, sort_order, is_active, is_system)
           SELECT 'custom', 'Custom', 10, 1, 0
           WHERE (SELECT COUNT(*) FROM channel_providers) = 1
             AND NOT EXISTS (SELECT 1 FROM channel_providers WHERE name = 'custom')"#
    );

    // ── 上游渠道配置分组倍率同步历史记录表 ──
    once_migration!(
        pool,
        done,
        "channel_config_sync_logs_v1",
        r#"CREATE TABLE IF NOT EXISTS channel_config_sync_logs (
            id BIGSERIAL PRIMARY KEY,
            config_id BIGINT NOT NULL,
            upstream_system TEXT NOT NULL DEFAULT 'newapi',
            upstream_group TEXT NOT NULL DEFAULT '',
            upstream_ratio DOUBLE PRECISION NOT NULL DEFAULT 0,
            rate_add DOUBLE PRECISION NOT NULL DEFAULT 0,
            upstream_currency TEXT NOT NULL DEFAULT '',
            site_currency TEXT NOT NULL DEFAULT '',
            currency_rate DOUBLE PRECISION NOT NULL DEFAULT 1,
            previous_rate DOUBLE PRECISION NOT NULL DEFAULT 1,
            applied_rate DOUBLE PRECISION NOT NULL DEFAULT 1,
            sync_interval_minutes BIGINT NOT NULL DEFAULT 0,
            trigger_type TEXT NOT NULL DEFAULT 'auto',
            status BIGINT NOT NULL DEFAULT 1,
            error_message TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
        "COMMENT ON TABLE channel_config_sync_logs IS '上游渠道配置分组倍率同步历史记录表'",
        "CREATE INDEX IF NOT EXISTS idx_channel_config_sync_logs_config_created ON channel_config_sync_logs (config_id, created_at DESC, id DESC)"
    );

    // ── 营销卡券会员：消费额度面额价值（展示价值）与卡券模型折扣价格 ──
    once_migration!(
        pool,
        done,
        "marketing_membership_credit_worth_discount_v1",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS credit_worth DOUBLE PRECISION NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mkt_member_plans.credit_worth IS '消费额度面额价值（展示价值，0=不单独展示，实际可消费金额仍为 credit_amount）'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS credit_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "COMMENT ON COLUMN mkt_member_plans.credit_discount IS '卡券有效期内消耗该卡券面值时可享的默认模型折扣倍率（1.0=原价）'",
        "ALTER TABLE mkt_member_plans ADD COLUMN IF NOT EXISTS credit_model_discounts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN mkt_member_plans.credit_model_discounts IS '卡券指定模型单独折扣倍率 JSON({\"mid\": 0.7})，优先于 credit_discount，受模型最低限价兜底约束'",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS worth_value DOUBLE PRECISION NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN mkt_member_credits.worth_value IS '卡券发放时的面额价值（展示价值），实际可消费面额仍为 face_value'",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS credit_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "COMMENT ON COLUMN mkt_member_credits.credit_discount IS '卡券有效期内且剩余面值大于 0 时可享的默认模型折扣倍率'",
        "ALTER TABLE mkt_member_credits ADD COLUMN IF NOT EXISTS model_discounts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN mkt_member_credits.model_discounts IS '卡券有效期内且剩余面值大于 0 时指定模型的单独折扣倍率 JSON({\"mid\": 0.7})'"
    );

    // ── 模型卡券兑换码：面额价值（展示价值）与卡券模型折扣价格 ──
    once_migration!(
        pool,
        done,
        "model_voucher_redemption_worth_discount_v1",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS worth_quota DOUBLE PRECISION NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN redemptions.worth_quota IS '模型卡券兑换码的面额价值（展示价值，0=不单独展示，实际可消费金额仍为 quota）'",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS voucher_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "COMMENT ON COLUMN redemptions.voucher_discount IS '模型卡券有效期内消耗该卡券面值时可享的默认模型折扣倍率（1.0=原价）'",
        "ALTER TABLE redemptions ADD COLUMN IF NOT EXISTS model_discounts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN redemptions.model_discounts IS '模型卡券指定固定模型的单独折扣倍率 JSON({\"mid\": 0.7})，优先于 voucher_discount，受模型最低限价兜底约束'",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS worth_value DOUBLE PRECISION NOT NULL DEFAULT 0",
        "COMMENT ON COLUMN user_model_vouchers.worth_value IS '兑换卡券发放时的面额价值（展示价值），实际可消费面额仍为 face_value'",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS credit_discount DOUBLE PRECISION NOT NULL DEFAULT 1.0",
        "COMMENT ON COLUMN user_model_vouchers.credit_discount IS '兑换卡券有效期内且剩余面值大于 0 时可享的默认模型折扣倍率'",
        "ALTER TABLE user_model_vouchers ADD COLUMN IF NOT EXISTS model_discounts TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN user_model_vouchers.model_discounts IS '兑换卡券有效期内且剩余面值大于 0 时指定模型的单独折扣倍率 JSON({\"mid\": 0.7})'"
    );

    once_migration!(
        pool,
        done,
        "mkt_campaign_plan_sorts_v1",
        "ALTER TABLE mkt_campaigns ADD COLUMN IF NOT EXISTS plan_sorts_json TEXT NOT NULL DEFAULT '{}'",
        "COMMENT ON COLUMN mkt_campaigns.plan_sorts_json IS '手动选择参与方案时的页面排序映射(JSON对象: plan_id -> sort_order)'"
    );

    once_migration!(
        pool,
        done,
        "mkt_campaign_description_v1",
        "ALTER TABLE mkt_campaigns ADD COLUMN IF NOT EXISTS description TEXT NOT NULL DEFAULT ''",
        "COMMENT ON COLUMN mkt_campaigns.description IS '活动详细说明描述'"
    );

    Ok(())
}
