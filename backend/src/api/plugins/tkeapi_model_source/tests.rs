/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! TKEAPI模型源运营插件核心单元测试归集。

use axum::http::HeaderMap;
use chrono::Datelike;
use serde_json::json;

use super::billing_sync::{
    extract_upstream_billing_fields, format_source_billing_pid, format_source_local_mid,
    is_custom_billing_rule, is_source_owned_billing_pid, resolve_expected_source_billing_pid,
    scale_billing_price,
};
use super::client::{
    is_allowed_source_url, looks_like_api_request_token, mask_source_key,
    normalize_account_api_key, normalize_tkeapi_origin, parse_remote_account_payload,
    parse_remote_models_payload, pick_matching_remote_model, reject_self_origin,
    WRONG_ACCOUNT_KEY_TYPE_MSG,
};
use super::managed::{
    build_managed_channel_model_mapping, build_managed_channel_model_mapping_with_aliases,
    canonicalize_group_ids_against_levels, channel_models_cover, channel_models_cover_binding,
    match_managed_billing_rule_source, parse_prefixed_source_id, resolve_effective_access_scope,
    resolve_synced_model_alias, validate_and_normalize_binding_access,
    validate_and_normalize_source_access, EffectiveAccessScope, ManagedResourceMaps,
};
use super::pricing_guard::{
    build_local_discount_schedule_from_upstream, compute_effective_floor_rate,
    compute_guarded_discount, compute_local_cost_rate, compute_price_sync_cache_read_target,
    compute_upstream_base_rate_inflation, compute_upstream_billing_inflation,
    compute_upstream_billing_inflation_with_fx, compute_upstream_billing_inflation_with_tz,
    effective_cache_read_floor_pair, evaluate_local_pricing_guard,
    extract_upstream_discount_profile, is_auto_raise_both_effective, is_binding_auto_sync_due,
    is_chat_cache_read_floor_inverted, is_floor_inverted, is_price_sync_mode,
    is_remote_chat_cache_read, is_source_synced_schedule, min_active_schedule_floor,
    normalize_auto_raise_both_mode, normalize_binding_auto_sync_minutes,
    normalize_legacy_fx_discounts, normalize_markup_mode, normalize_price_guard_mode,
    reconcile_binding_pricing_step, requires_auto_sync_patrol,
    resolve_binding_effective_sync_minutes, resolve_currency_context_with_loaded,
    resolve_currency_symbol, resolve_effective_auto_sync_interval, resolve_effective_price_guard,
    resolve_next_binding_active_on_edit, sanitize_fx_rate,
    shift_billing_extended_config_timezone, shift_wall_datetime_between_tz, shift_weekly_window,
    supports_auto_raise_both, EffectivePriceGuard, LocalBillingSnapshot, LocalPricingRow,
};
use super::publish::resolve_default_publish_markup_mode;
use super::remote_token::{
    ensure_verified_same_account, is_remote_token_detail_usable, is_verified_token_usable,
    llm_token_allows_model, parse_created_or_reset_token_response, parse_remote_llm_token_detail,
    parse_remote_token_expires_at, sanitize_legacy_remote_token_name,
};
use super::sources;
use super::types::{
    LlmKeyVerifyResult, LocalUserLevelOption, RemoteLlmTokenDetail, VerifiedLlmTokenInfo,
    AUTO_RAISE_BOTH_INHERIT, AUTO_RAISE_BOTH_OFF, AUTO_RAISE_BOTH_ON, BINDING_ACCESS_ALL,
    BINDING_ACCESS_ALLOW, BINDING_ACCESS_EXCLUDE, BINDING_ACCESS_INHERIT,
    EFFECTIVE_ACCESS_BLOCKED_EMPTY_WHITELIST, MANAGED_CHANNEL_GROUP_AID_PREFIX, MARKUP_ADD,
    MARKUP_FIXED, MARKUP_MUL, MARKUP_SYNC, PRICE_GUARD_AUTO_PAUSE, PRICE_GUARD_AUTO_RAISE,
    PRICE_GUARD_AUTO_RAISE_BOTH, PRICE_GUARD_WARN, SOURCE_ACCESS_ALL, SOURCE_ACCESS_ALLOW,
};

    #[test]
    fn normalize_origin_strips_common_api_suffixes() {
        assert_eq!(
            normalize_tkeapi_origin("https://api.example.com/").unwrap(),
            "https://api.example.com"
        );
        assert_eq!(
            normalize_tkeapi_origin("https://api.example.com/v1").unwrap(),
            "https://api.example.com"
        );
        assert_eq!(
            normalize_tkeapi_origin("https://api.example.com/api/open/v1/").unwrap(),
            "https://api.example.com"
        );
        assert_eq!(
            normalize_tkeapi_origin("http://source.demo.org:8080/api/v1").unwrap(),
            "http://source.demo.org:8080"
        );
        assert!(normalize_tkeapi_origin("").is_err());
        assert!(normalize_tkeapi_origin("ftp://example.com").is_err());
        assert!(normalize_tkeapi_origin("https://example.com/foo bar").is_err());
    }

    #[test]
    fn mask_source_key_hides_middle_secret() {
        let key = "tb_acct_0123456789abcdef0123456789abcdef0123456789abcdef";
        let masked = mask_source_key(key);
        assert!(masked.starts_with("tb_acct_0123"));
        assert!(masked.ends_with("cdef"));
        assert!(masked.contains("****"));
        assert!(!masked.contains("89abcdef0123"));

        assert_eq!(mask_source_key("short"), "********");
    }

    #[test]
    fn parse_remote_account_and_models_payloads() {
        let acct_json = json!({
            "uid": "10086",
            "username": "ops_buyer",
            "level_name": "代理商",
            "level_discount": 0.75,
            "balance": 1200.5,
            "gift_balance": 50.0,
            "credit_limit": 0.0,
            "available_funds": 1250.5,
            "cash_in_arrears": false,
            "used_quota": 320.25,
            "currency": "CNY",
            "currency_symbol": "¥",
            "currency_unit": "元",
            "site_name": "源站 A"
        });
        let acct = parse_remote_account_payload(&acct_json).unwrap();
        assert_eq!(acct.uid, "10086");
        assert_eq!(acct.user_id, "10086");
        assert_eq!(acct.username, "ops_buyer");
        assert_eq!(acct.available_funds, Some(1250.5));
        assert_eq!(acct.cash_in_arrears, 0);
        assert_eq!(acct.site_name, "源站 A");

        // 缺省 available_funds 时自动用资金三元组与穿仓规则推导
        let arrears_json = json!({
            "id": "u_arrears",
            "balance": -15.0,
            "gift_balance": 100.0,
            "credit_limit": 0.0
        });
        let arrears = parse_remote_account_payload(&arrears_json).unwrap();
        assert_eq!(arrears.user_id, "u_arrears");
        assert_eq!(arrears.available_funds, Some(-15.0));
        assert_eq!(arrears.cash_in_arrears, 1);

        let models_json = json!({
            "data": [
                { "mid": "301001", "model_id": "gpt-4o" },
                { "mid": "301002", "model_id": "claude-sonnet-4-6" }
            ],
            "total": 2
        });
        let models = parse_remote_models_payload(&models_json).unwrap();
        assert_eq!(models.len(), 2);
    }

    #[test]
    fn source_url_allows_lan_and_blocks_cloud_metadata() {
        for ok_url in [
            "https://api.example.com",
            "http://198.51.100.2:8080",
            "http://192.168.10.11",
            "http://192.168.10.11:8080",
            "http://10.0.0.5:3000",
            "http://172.16.1.8:8080",
            "http://127.0.0.1:8080",
            "http://localhost:8080",
        ] {
            let parsed = reqwest::Url::parse(ok_url).unwrap();
            assert!(is_allowed_source_url(&parsed), "should allow {ok_url}");
        }

        for blocked_url in [
            "http://169.254.169.254/latest/meta-data",
            "http://100.100.100.200/latest/meta-data",
            "http://100.96.0.96/latest/meta-data",
            "http://0.0.0.0:8080",
            "http://metadata.google.internal",
            "http://[fd00:ec2::254]",
            "http://[::ffff:169.254.169.254]",
        ] {
            let parsed = reqwest::Url::parse(blocked_url).unwrap();
            assert!(!is_allowed_source_url(&parsed), "should block {blocked_url}");
        }
    }

    #[test]
    fn reject_self_origin_prevents_loopback_to_same_host_and_port() {
        let mut headers = HeaderMap::new();
        headers.insert("host", "api.my-site.com".parse().unwrap());
        headers.insert("x-forwarded-proto", "https".parse().unwrap());
        assert!(reject_self_origin(&headers, "https://api.my-site.com").is_err());
        assert!(reject_self_origin(&headers, "https://upstream.other.com").is_ok());

        let mut local_headers = HeaderMap::new();
        local_headers.insert("host", "127.0.0.1:8080".parse().unwrap());
        assert!(reject_self_origin(&local_headers, "http://localhost:8080").is_err());
        assert!(reject_self_origin(&local_headers, "http://localhost:8081").is_ok());
    }

    #[test]
    fn cost_and_guard_math_handles_currency_and_markup_modes() {
        // 上游 0.70 美元 × 7.2 汇率 = 5.04 人民币口径倍率
        let cost = compute_local_cost_rate(0.7, 7.2);
        assert!((cost - 5.04).abs() < 1e-6);

        assert!((compute_guarded_discount(0.7, MARKUP_ADD, 0.15) - 0.85).abs() < 1e-6);
        assert!((compute_guarded_discount(0.7, MARKUP_MUL, 1.2) - 0.84).abs() < 1e-6);
        assert!((compute_guarded_discount(0.7, MARKUP_FIXED, 0.5) - 0.7).abs() < 1e-6);
    }

    #[test]
    fn llm_token_whitelist_matching() {
        assert!(llm_token_allows_model("[]", "gpt-4o"));
        assert!(llm_token_allows_model("", "gpt-4o"));
        assert!(llm_token_allows_model(r#"["*"]"#, "seedance-2.0"));
        assert!(llm_token_allows_model(r#"["gpt-4o","claude-4"]"#, "gpt-4o"));
        assert!(!llm_token_allows_model(r#"["gpt-4o"]"#, "claude-4"));
    }

    #[test]
    fn channel_models_cover_matches_wildcard_mid_and_model_id() {
        assert!(channel_models_cover(r#"["*"]"#, "m1001", "gpt-4o"));
        assert!(channel_models_cover(r#"["m1001","m1002"]"#, "m1001", "gpt-4o"));
        assert!(channel_models_cover(r#"["gpt-4o"]"#, "m1001", "gpt-4o"));
        assert!(!channel_models_cover(r#"["m10010"]"#, "m1001", "gpt-4o"));
        assert!(!channel_models_cover("[]", "m1001", "gpt-4o"));
    }

    #[test]
    fn strict_same_account_verification_rejects_mismatch_and_unsupported() {
        let unsupported = LlmKeyVerifyResult {
            supported: false,
            exists: false,
            same_account: false,
            usable: false,
            reason: "unsupported".into(),
            token: None,
        };
        assert!(ensure_verified_same_account(&unsupported).is_err());

        let diff_acct = LlmKeyVerifyResult {
            supported: true,
            exists: true,
            same_account: false,
            usable: false,
            reason: "diff".into(),
            token: None,
        };
        assert!(ensure_verified_same_account(&diff_acct).is_err());

        let ok = LlmKeyVerifyResult {
            supported: true,
            exists: true,
            same_account: true,
            usable: true,
            reason: String::new(),
            token: Some(VerifiedLlmTokenInfo {
                id: 7,
                kid: Some("k1".into()),
                name: "prod".into(),
                is_active: 1,
                usable: Some(true),
                expires_at: None,
                quota_limit: -1.0,
                quota_used: 0.0,
                daily_quota_limit: -1.0,
                daily_quota_used: 0.0,
                weekly_quota_limit: -1.0,
                weekly_quota_used: 0.0,
                monthly_quota_limit: -1.0,
                monthly_quota_used: 0.0,
                usage_limit: -1,
                usage_used: 0,
                allowed_models: vec![],
                allowed_ips: String::new(),
                rpm_limit: 0,
                rps_limit: 0,
                key_masked: "sk-1234****9999".into(),
            }),
        };
        assert_eq!(ensure_verified_same_account(&ok).unwrap().id, 7);
    }

    #[test]
    fn managed_resource_maps_resolve_and_unlock_deleted_sources() {
        let mut maps = ManagedResourceMaps::default();
        maps.configs.insert(101, (7, "上游A".to_string()));
        maps.channels.insert(202, (7, "上游A".to_string()));
        maps.sources_by_id.insert(7, "上游A".to_string());

        assert_eq!(
            maps.resolve_config(101, "tms_src_7"),
            Some((7, "上游A".to_string()))
        );
        assert_eq!(
            maps.resolve_config(999, "tms_src_7"),
            Some((7, "上游A".to_string()))
        );
        assert_eq!(
            maps.resolve_channel(202, Some("tms_grp_7")),
            Some((7, "上游A".to_string()))
        );
        assert_eq!(
            maps.resolve_channel(888, Some("tms_grp_7")),
            Some((7, "上游A".to_string()))
        );
        // 源已删除（不在 maps.sources_by_id 中）时，即便保留了旧前缀也自动解锁为普通配置
        assert_eq!(maps.resolve_config(303, "tms_src_99"), None);
        assert_eq!(maps.resolve_channel(404, Some("tms_grp_99")), None);
        assert_eq!(maps.resolve_config(505, "31234"), None);
    }

    #[test]
    fn source_code_and_prefixed_local_mid_avoid_cross_source_collisions() {
        assert_eq!(format_source_local_mid("a3", "308750"), "A3-308750");
        assert_eq!(format_source_local_mid("B7", "A3-308750"), "B7-A3-308750");
        assert_ne!(
            format_source_local_mid("A3", "308750"),
            format_source_local_mid("B7", "308750")
        );
        // 计费规则 PID 采用对称的 `{source_code}-{remote_pid}` 命名空间隔离（缺省回退 remote_mid）
        assert_eq!(format_source_billing_pid("k0", "73412", "308833"), "K0-73412");
        assert_eq!(format_source_billing_pid("K0", "", "308833"), "K0-308833");
        assert_eq!(format_source_billing_pid("B7", "K0-73412", "308833"), "B7-K0-73412");
        assert_ne!(
            format_source_billing_pid("A3", "73412", "308833"),
            format_source_billing_pid("B7", "73412", "308833")
        );
        for _ in 0..64 {
            let code = sources::random_source_code();
            let bytes = code.as_bytes();
            assert_eq!(bytes.len(), 2);
            assert!(bytes[0].is_ascii_uppercase());
            assert!(bytes[1].is_ascii_uppercase() || bytes[1].is_ascii_digit());
            assert_ne!(bytes[0], b'I');
            assert_ne!(bytes[0], b'O');
            assert_ne!(bytes[1], b'I');
            assert_ne!(bytes[1], b'O');
        }
    }

    #[test]
    fn effective_floor_and_base_rate_inflation_prevent_silent_loss() {
        // 未开启底价保护一律无托底，任何正成本均判定倒挂风险
        assert_eq!(compute_effective_floor_rate(0, 0.9, 0, 1.0), None);
        assert!(is_floor_inverted(None, 0.8));
        assert!(is_floor_inverted(None, 5.76));

        // 开启底价保护但卡券独立限价更低时，真实下界取 min(site, voucher)
        assert_eq!(compute_effective_floor_rate(1, 0.9, 1, 0.7), Some(0.7));
        assert!(is_floor_inverted(Some(0.7), 0.8));
        assert!(!is_floor_inverted(Some(0.9), 0.8));

        // 上游基础单价翻倍（0.5 -> 1.0）时检测到 2.0x 膨胀
        let rm = json!({
            "billing": { "prompt_rate": 0.0, "completion_rate": 0.0, "fixed_rate": 1.0, "duration_rate": 0.0 }
        });
        assert_eq!(
            compute_upstream_base_rate_inflation(&rm, Some((0.0, 0.0, 0.5, 0.0))),
            Some(2.0)
        );
        // 本站单价为 0 但上游已开始收费 -> 返回 None 强制判定倒挂
        assert_eq!(
            compute_upstream_base_rate_inflation(&rm, Some((0.0, 0.0, 0.0, 0.0))),
            None
        );
    }

    #[test]
    fn effective_floor_respects_disabled_schedule_and_voucher_floor() {
        let dt = chrono::NaiveDate::from_ymd_opt(2026, 11, 25)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let wd = dt.weekday();
        let base = LocalPricingRow {
            site_discount: 0.8,
            site_discount_enabled: 1,
            global_discount: 0.9,
            global_discount_enabled: 1,
            discount_schedule: String::new(),
            voucher_site_discount: 1.0,
            voucher_site_discount_enabled: 0,
        };

        // 1. 未开启模型折扣限价：无底价防线 -> 0.0
        assert_eq!(LocalPricingRow { site_discount_enabled: 0, ..base.clone() }.effective_floor(dt, wd), 0.0);
        // 2. 常规开启：返回 site_discount
        assert!((base.effective_floor(dt, wd) - 0.8).abs() < 1e-6);
        // 3. 生效中的限时折扣拉低了活动限价 -> 捕获更低的活动底价 0.45
        let sched = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"discount":0.5,"site_discount":0.45}}"#.to_string();
        assert!((LocalPricingRow { discount_schedule: sched, ..base.clone() }.effective_floor(dt, wd) - 0.45).abs() < 1e-6);
        // 4. 独立卡券限价更低 -> 取 min
        assert!((LocalPricingRow { voucher_site_discount: 0.35, voucher_site_discount_enabled: 1, ..base }.effective_floor(dt, wd) - 0.35).abs() < 1e-6);
    }

#[test]
fn remote_token_detail_usability_checks_quota_usage_expiry_and_status() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-11-25T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let base = RemoteLlmTokenDetail {
        id: 1,
        kid: Some("100123".into()),
        name: crate::api::tokens::MODEL_SOURCE_TOKEN_NAME.into(),
        key_masked: "sk-1234****9999".into(),
        is_active: 1,
        is_system_locked: true,
        quota_limit: 100.0,
        quota_used: 20.0,
        daily_quota_limit: -1.0,
        daily_quota_used: 0.0,
        weekly_quota_limit: -1.0,
        weekly_quota_used: 0.0,
        monthly_quota_limit: -1.0,
        monthly_quota_used: 0.0,
        usage_limit: 100,
        usage_used: 5,
        rpm_limit: 0,
        rps_limit: 0,
        expires_at: Some("2026-12-31T23:59:59Z".into()),
        allowed_models: vec![],
        allowed_ips: String::new(),
        last_used_at: None,
        unavailable_reason: None,
        supports_manage: true,
    };

    assert!(is_remote_token_detail_usable(&base, now));
    assert!(!is_remote_token_detail_usable(
        &RemoteLlmTokenDetail { is_active: 0, ..base.clone() },
        now,
    ));
    assert!(!is_remote_token_detail_usable(
        &RemoteLlmTokenDetail { quota_used: 100.0, ..base.clone() },
        now,
    ));
    assert!(!is_remote_token_detail_usable(
        &RemoteLlmTokenDetail { usage_used: 100, ..base.clone() },
        now,
    ));
    assert!(!is_remote_token_detail_usable(
        &RemoteLlmTokenDetail {
            expires_at: Some("2026-11-24T00:00:00Z".into()),
            ..base.clone()
        },
        now,
    ));
    assert!(!is_remote_token_detail_usable(
        &RemoteLlmTokenDetail {
            unavailable_reason: Some("quota_daily".into()),
            ..base.clone()
        },
        now,
    ));
    // 无限额 + 永不过期 -> 可用
    assert!(is_remote_token_detail_usable(
        &RemoteLlmTokenDetail {
            quota_limit: -1.0,
            quota_used: 9999.0,
            usage_limit: -1,
            usage_used: 9999,
            expires_at: None,
            ..base
        },
        now,
    ));
}

#[test]
fn parse_remote_llm_token_detail_prefers_current_period_usage_and_locks_dedicated() {
    let val = json!({
        "kid": "888123",
        "name": "TKEAPI模型源",
        "only_playground_2026": 1,
        "token_key": "sk-abcd****1234",
        "is_active": 1,
        "quota_limit": 50.0,
        "quota_used": 12.5,
        "daily_quota_limit": 10.0,
        "daily_quota_used": 99.0,
        "current_daily_quota_used": 2.5,
        "usage_limit": 500,
        "usage_used": 18,
        "allowed_models": ["gpt-4o", "claude-4"]
    });
    let detail = parse_remote_llm_token_detail(&val, "fallback", true);
    assert_eq!(detail.id, 0);
    assert_eq!(detail.kid.as_deref(), Some("888123"));
    assert!(detail.is_system_locked);
    assert_eq!(detail.key_masked, "sk-abcd****1234");
    assert!((detail.daily_quota_used - 2.5).abs() < 1e-9);
    assert_eq!(detail.allowed_models, vec!["gpt-4o", "claude-4"]);

    // 验证上游 /tokens/verify 不再返回数字 id 时，VerifiedLlmTokenInfo 仍可正常反序列化
    let verified: VerifiedLlmTokenInfo = serde_json::from_value(json!({
        "kid": "888123",
        "name": "TKEAPI模型源",
        "is_active": 1,
        "expires_at": null,
        "quota_limit": -1.0,
        "quota_used": 0.0,
        "allowed_models": [],
        "allowed_ips": "",
        "rpm_limit": 0,
        "rps_limit": 0,
        "key_masked": "sk-abcd****1234"
    }))
    .unwrap();
    assert_eq!(verified.id, 0);
    assert_eq!(verified.kid.as_deref(), Some("888123"));
}

#[test]
fn resolve_next_binding_active_preserves_manual_pause_and_resumes_fixed_inversion() {
    // 手动软下架（未倒挂）：改价/编辑后保持下架，绝不误上线
    assert_eq!(resolve_next_binding_active_on_edit(0, 0, 0), 0);
    // 因倒挂自动暂停，本次调价已解除倒挂 -> 自动恢复上架
    assert_eq!(resolve_next_binding_active_on_edit(0, 1, 0), 1);
    // 依然倒挂 -> 保持暂停
    assert_eq!(resolve_next_binding_active_on_edit(0, 1, 1), 0);
    // 正常售卖中 -> 保持开启
    assert_eq!(resolve_next_binding_active_on_edit(1, 0, 0), 1);
}

#[test]
fn upstream_discount_profile_supports_new_and_legacy_payloads_with_ab_costs() {
    // 1. 新版上游下发完整 effective_discount_schedule + regular/peak：
    //    夜间当前生效 0.5x，白天常规 0.8x，高峰加价时段 1.2x
    let new_rm = json!({
        "model_id": "deepseek-r1",
        "discounts": {
            "effective_discount": 0.5,
            "regular_effective_discount": 0.8,
            "peak_effective_discount": 1.2,
            "site_timezone": "Asia/Shanghai",
            "effective_discount_schedule": r#"{"enabled":true,"timezone":"Asia/Shanghai","end_at":"2026-12-31 23:59:59","slots":[{"all_day":false,"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.5},{"all_day":false,"start":"19:00","end":"22:00","days":[1,2,3,4,5],"global_discount":1.2}]}"#
        }
    });
    let p = extract_upstream_discount_profile(&new_rm);
    assert!(p.has_dynamic_schedule());
    assert_eq!(p.slots.len(), 2);
    // B 模式（同步分时段）按常规成本 0.8x 定常规基准；A 模式（不同步）按峰值 1.2x 保底防亏
    assert!((p.base_cost_rate(true, 1.0) - 0.8).abs() < 1e-6);
    assert!((p.base_cost_rate(false, 1.0) - 1.2).abs() < 1e-6);

    // 2. 老版上游（无 effective_discount_schedule / peak_effective_discount）优雅回退
    let legacy_rm = json!({
        "model_id": "gpt-4o",
        "discounts": {
            "global_discount_enabled": 1,
            "global_discount": 0.5,
            "base_global_discount": 1.0,
            "user_level_discount": 0.85,
            "effective_discount": 0.5,
            "discount_schedule": r#"{"enabled":true,"slots":[{"all_day":false,"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.5}]}"#
        }
    });
    let lp = extract_upstream_discount_profile(&legacy_rm);
    assert!(lp.has_dynamic_schedule());
    assert!((lp.regular_effective_discount - 0.85).abs() < 1e-6);
    assert!((lp.peak_effective_discount - 0.85).abs() < 1e-6);
    assert!((lp.base_cost_rate(false, 1.0) - 0.85).abs() < 1e-6);
}

#[test]
fn build_local_discount_schedule_maps_slots_limited_and_resolutions_with_markup() {
    // 1. 分时段 slots 按加点 +0.1 同步生成本站 discount_schedule，并验证 Relay 引擎可直接解析命中
    let rm_slots = json!({
        "discounts": {
            "effective_discount": 0.5,
            "regular_effective_discount": 0.8,
            "peak_effective_discount": 0.8,
            "site_timezone": "Asia/Shanghai",
            "effective_discount_schedule": r#"{"enabled":true,"timezone":"Asia/Shanghai","end_at":"2026-12-31 23:59:59","slots":[{"all_day":false,"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.5}]}"#
        }
    });
    let profile = extract_upstream_discount_profile(&rm_slots);
    let local_sched = build_local_discount_schedule_from_upstream(
        &profile,
        1.0,
        1.0,
        0.9,
        0.9,
        MARKUP_ADD,
        0.1,
        "Asia/Shanghai",
    );
    assert!(is_source_synced_schedule(&local_sched));
    // 验证夜间 02:00 命中 0.6x（0.5 + 0.1），白天 12:00 走常规 0.9x（0.8 + 0.1）
    let night = chrono::NaiveDate::from_ymd_opt(2026, 11, 20)
        .unwrap()
        .and_hms_opt(2, 0, 0)
        .unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 20)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let (night_floor, night_global) = crate::models::effective_model_discounts_at_datetime(
        0.9,
        0.9,
        1,
        1,
        &local_sched,
        night,
        night.weekday(),
        None,
    );
    assert!((night_floor - 0.6).abs() < 1e-6);
    assert!((night_global - 0.6).abs() < 1e-6);
    let (day_floor, day_global) = crate::models::effective_model_discounts_at_datetime(
        0.9,
        0.9,
        1,
        1,
        &local_sched,
        day,
        day.weekday(),
        None,
    );
    assert!((day_floor - 0.9).abs() < 1e-6);
    assert!((day_global - 0.9).abs() < 1e-6);

    // 2. Seedance 2.0 限时分辨率折扣按乘数 ×1.2 同步映射所有分辨率档位
    let rm_lim = json!({
        "discounts": {
            "effective_discount": 0.5,
            "regular_effective_discount": 0.9,
            "peak_effective_discount": 0.9,
            "site_timezone": "Asia/Shanghai",
            "effective_discount_schedule": r#"{"enabled":false,"timezone":"Asia/Shanghai","limited":{"enabled":true,"end_at":"2026-12-01 00:00:00","resolution_discounts":{"480p":0.5,"720p":0.7}}}"#
        }
    });
    let p_lim = extract_upstream_discount_profile(&rm_lim);
    let lim_sched = build_local_discount_schedule_from_upstream(
        &p_lim,
        1.0,
        1.0,
        1.08,
        1.08,
        MARKUP_MUL,
        1.2,
        "Asia/Shanghai",
    );
    let parsed: serde_json::Value = serde_json::from_str(&lim_sched).unwrap();
    assert_eq!(parsed["source_synced"], true);
    assert_eq!(parsed["limited"]["enabled"], true);
    assert!((parsed["limited"]["resolution_site_discounts"]["480p"].as_f64().unwrap() - 0.6).abs() < 1e-6);
    assert!((parsed["limited"]["resolution_discounts"]["720p"].as_f64().unwrap() - 0.84).abs() < 1e-6);
}

#[test]
fn cross_timezone_schedule_and_billing_multipliers_shift_accurately() {
    // UTC 2026-12-01 00:00:00 -> Asia/Shanghai 2026-12-01 08:00:00
    assert_eq!(
        shift_wall_datetime_between_tz("2026-12-01 00:00:00", "UTC", "Asia/Shanghai"),
        "2026-12-01 08:00:00"
    );
    // UTC 18:00~22:00 周五 [5] + 8h -> Asia/Shanghai 次日 02:00~06:00 周六 [6]
    let shifted = shift_weekly_window(false, "18:00", "22:00", &[5], 480);
    assert_eq!(shifted.len(), 1);
    assert_eq!(shifted[0].1, "02:00");
    assert_eq!(shifted[0].2, "06:00");
    assert_eq!(shifted[0].3, vec![6]);

    // UTC 周六全天 [6] + 8h -> 拆分为周六 [08:00, 00:00) + 周日 [00:00, 08:00) 零遗漏覆盖
    let all_day_shifted = shift_weekly_window(true, "", "", &[6], 480);
    assert_eq!(all_day_shifted.len(), 2);
    assert_eq!((all_day_shifted[0].1.as_str(), all_day_shifted[0].2.as_str(), all_day_shifted[0].3.as_slice()), ("08:00", "00:00", &[6u8][..]));
    assert_eq!((all_day_shifted[1].1.as_str(), all_day_shifted[1].2.as_str(), all_day_shifted[1].3.as_slice()), ("00:00", "08:00", &[7u8][..]));

    // 计费规则 extended_config.time_multipliers 同步平移
    let raw_ext = r#"{"enable_time_multipliers":true,"time_multipliers":[{"start":"00:00","end":"08:00","multiplier":0.5,"days":[1,2,3,4,5,6,7],"all_day":false}]}"#;
    let shifted_ext = shift_billing_extended_config_timezone(raw_ext, "UTC", "Asia/Shanghai");
    let v: serde_json::Value = serde_json::from_str(&shifted_ext).unwrap();
    assert_eq!(v["time_multipliers"][0]["start"], "08:00");
    assert_eq!(v["time_multipliers"][0]["end"], "16:00");
}

#[test]
fn tkeapi_backup_origins_normalize_and_dedup_against_primary() {
    let normalized = super::client::normalize_tkeapi_backup_origins(
        "https://main.example.com/v1/",
        &[
            "https://MAIN.example.com/api/open/v1".into(),
            "https://backup1.example.com/v1/".into(),
            "https://backup1.example.com".into(),
            "https://backup2.example.com:8443/api/v1".into(),
            "".into(),
        ],
    )
    .expect("backup origins should normalize");
    assert_eq!(
        normalized,
        vec![
            "https://backup1.example.com".to_string(),
            "https://backup2.example.com:8443".to_string(),
        ]
    );
}

#[test]
fn tkeapi_model_alias_sync_rules() {
    // 同名不写别名
    assert_eq!(
        resolve_synced_model_alias("gpt-4o", "", &["gpt-4o"], None),
        None
    );
    // 改名后自动写入上游原始模型 ID
    assert_eq!(
        resolve_synced_model_alias("my-gpt-4o", "", &["gpt-4o"], None),
        Some("gpt-4o".to_string())
    );
    // 改回与上游同名后自动清空原托管别名
    assert_eq!(
        resolve_synced_model_alias("gpt-4o", "gpt-4o", &["gpt-4o"], None),
        Some(String::new())
    );
    // 上游自身改名时同步更新已托管别名
    assert_eq!(
        resolve_synced_model_alias("my-gpt-4o", "gpt-4o", &["gpt-4o-2026"], Some("gpt-4o")),
        Some("gpt-4o-2026".to_string())
    );
    // 管理员为其他手动渠道专门设置了异名别名时不被静默覆盖
    assert_eq!(
        resolve_synced_model_alias("my-gpt-4o", "manual-upstream-id", &["gpt-4o"], None),
        None
    );
    // 多源指向不同上游模型 ID 时不抢写模型全局别名（各源由托管渠道 model_mapping 独立映射）
    assert_eq!(
        resolve_synced_model_alias("my-gpt-4o", "", &["gpt-4o", "openai/gpt-4o"], None),
        None
    );
}

#[test]
fn tkeapi_managed_channel_mapping_disambiguates_same_local_model_id_by_mid() {
    // 未改名且无同源冲突：不写冗余条目
    let unchanged = build_managed_channel_model_mapping(&[(
        "X9-310003".into(),
        "doubao-seedance-2-5-260628".into(),
        "doubao-seedance-2-5-260628".into(),
    )]);
    assert!(unchanged.is_empty());

    // 单模型改名：统一按唯一 local_mid -> remote_model_id 写入，不向 model_mapping 泄漏 model_id
    let single = build_managed_channel_model_mapping(&[(
        "X9-303114".into(),
        "doubao-seedance-2-5-260628".into(),
        "doubao-seedance-2-5-260628-6-8".into(),
    )]);
    assert!(!single.contains_key("doubao-seedance-2-5-260628"));
    assert_eq!(
        single.get("X9-303114").map(String::as_str),
        Some("doubao-seedance-2-5-260628-6-8")
    );

    // 同源下两个不同上游模型同时使用相同本站 model_id：各自按唯一 local_mid 精确映射，绝不互相覆盖
    let shared = build_managed_channel_model_mapping(&[
        (
            "X9-310003".into(),
            "doubao-seedance-2-5-260628".into(),
            "doubao-seedance-2-5-260628".into(),
        ),
        (
            "X9-303114".into(),
            "doubao-seedance-2-5-260628".into(),
            "doubao-seedance-2-5-260628-6-8".into(),
        ),
    ]);
    assert!(!shared.contains_key("doubao-seedance-2-5-260628"));
    assert_eq!(
        shared.get("X9-310003").map(String::as_str),
        Some("doubao-seedance-2-5-260628")
    );
    assert_eq!(
        shared.get("X9-303114").map(String::as_str),
        Some("doubao-seedance-2-5-260628-6-8")
    );

    // 本源专属带前缀 mid 仅认其他渠道显式绑定该 mid，不被同名 model_id 或通配 "*" 误判阻断软下架/移除
    assert!(!channel_models_cover_binding(
        r#"["*"]"#,
        "X9",
        "X9-303114",
        "doubao-seedance-2-5-260628"
    ));
    assert!(!channel_models_cover_binding(
        r#"["doubao-seedance-2-5-260628"]"#,
        "X9",
        "X9-303114",
        "doubao-seedance-2-5-260628"
    ));
    assert!(channel_models_cover_binding(
        r#"["X9-303114"]"#,
        "X9",
        "X9-303114",
        "doubao-seedance-2-5-260628"
    ));
    // 复用的站内既有模型仍受历史 model_id / "*" 渠道保护
    assert!(channel_models_cover_binding(
        r#"["doubao-seedance-2-5-260628"]"#,
        "X9",
        "300001",
        "doubao-seedance-2-5-260628"
    ));

    // 本站模型带异名 model_id_alias 时，即使 local_model_id == remote_model_id 也必须写入 local_mid -> remote_model_id
    let with_alias = build_managed_channel_model_mapping_with_aliases(&[(
        "X9-310003".into(),
        "gpt-4o".into(),
        "gpt-4o".into(),
        "openai/gpt-4o".into(),
    )]);
    assert_eq!(with_alias.get("X9-310003").map(String::as_str), Some("gpt-4o"));
}

#[test]
fn parse_remote_token_expires_at_supports_utc_offset_suffix_and_sanitizes_legacy_name() {
    let ts_cn = parse_remote_token_expires_at(Some("2026-12-31 23:59:59 (UTC+8)"))
        .and_then(|t| t.to_utc())
        .expect("UTC+8 display format should parse");
    assert_eq!(ts_cn.to_rfc3339(), "2026-12-31T15:59:59+00:00");

    let ts_half = parse_remote_token_expires_at(Some("2026-12-31 12:30:00 (UTC+05:30)"))
        .and_then(|t| t.to_utc())
        .expect("UTC+05:30 display format should parse");
    assert_eq!(ts_half.to_rfc3339(), "2026-12-31T07:00:00+00:00");

    let ts_utc = parse_remote_token_expires_at(Some("2026-12-31 23:59:59 (UTC)"))
        .and_then(|t| t.to_utc())
        .expect("UTC display format should parse");
    assert_eq!(ts_utc.to_rfc3339(), "2026-12-31T23:59:59+00:00");

    let clean = sanitize_legacy_remote_token_name("TKEAPI模型源·超长名称/测试(2026)#1234567890");
    assert!(clean.chars().count() <= 24);
    assert!(!clean.contains('·') && !clean.contains('/') && !clean.contains('#'));
}

#[test]
fn compute_upstream_billing_inflation_checks_all_rates_tiers_ext_and_schedule_floor() {
    let remote = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "seedance2.0",
            "prompt_rate": 2.0,
            "completion_rate": 8.0,
            "cached_rate": 0.5,
            "extended_config": {
                "tax_mode": "included",
                "tax_rate": 6.0,
                "resolution_rates": {
                    "720p": { "without_video": 30.0, "with_video": 60.0 }
                }
            }
        }
    });
    let local_ok = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "seedance2.0".into(),
        prompt_rate: 2.0,
        completion_rate: 8.0,
        cached_rate: 0.25,
        extended_config: r#"{"resolution_rates":{"720p":{"without_video":20.0,"with_video":60.0}}}"#.into(),
        ..Default::default()
    };
    // cached_rate 涨了 2.0x（高于 resolution 1.5x），tax_rate 不误判
    let ratio = compute_upstream_billing_inflation(&remote, Some(&local_ok)).unwrap();
    assert!((ratio - 2.0).abs() < 1e-6);

    // billing_rule 不一致 -> None（无法靠倍率覆盖）
    let wrong_rule = LocalBillingSnapshot {
        billing_rule: "standard".into(),
        ..local_ok.clone()
    };
    assert!(compute_upstream_billing_inflation(&remote, Some(&wrong_rule)).is_none());

    // 本地缺少上游新增分辨率键 -> None
    let missing_res = LocalBillingSnapshot {
        extended_config: r#"{"resolution_rates":{"480p":{"without_video":20.0}}}"#.into(),
        ..local_ok
    };
    assert!(compute_upstream_billing_inflation(&remote, Some(&missing_res)).is_none());

    // 夜间手工低价槽位在白天同步时也应被 min_active_schedule_floor 检出
    let now = chrono::NaiveDate::from_ymd_opt(2026, 11, 20)
        .unwrap()
        .and_hms_opt(14, 0, 0)
        .unwrap();
    let active_sched = r#"{"enabled":true,"end_at":"2026-12-31 23:59:59","slots":[{"start":"00:00","end":"06:00","site_discount":0.45}]}"#;
    assert_eq!(min_active_schedule_floor(active_sched, 1, 0.9, now), Some(0.45));
    let expired_sched = r#"{"enabled":true,"end_at":"2026-11-01 00:00:00","slots":[{"start":"00:00","end":"06:00","site_discount":0.45}]}"#;
    assert_eq!(min_active_schedule_floor(expired_sched, 1, 0.9, now), None);
}

#[test]
fn upstream_billing_inflation_detects_cache_tiers_and_extended_tables_without_false_positives() {
    let local = LocalBillingSnapshot {
        prompt_rate: 2.0,
        completion_rate: 8.0,
        cached_rate: 0.5,
        claude_cache_creation_rate: 2.5,
        claude_cache_read_rate: 0.2,
        pricing_tiers: r#"[{"resolution":"720p","rate":0.5,"enabled":true},{"resolution":"1080p","rate":1.0,"enabled":true}]"#.into(),
        extended_config: r#"{"resolution_rates":{"480p":{"base_rate":10.0,"audio_rate":20.0,"offline_discount":0.6},"720p":{"no_input":1.0,"with_input":0.6}},"price_table":{"image_720p":0.4},"free_image_count":5,"time_multipliers":[{"start":"00:00","end":"08:00","multiplier":0.5}]}"#.into(),
        ..Default::default()
    };

    // 1. 仅非单价字段变化不误报
    let unchanged = json!({
        "billing": {
            "prompt_rate": 2.0, "completion_rate": 8.0, "cached_rate": 0.5,
            "claude_cache_creation_rate": 2.5, "claude_cache_read_rate": 0.2,
            "pricing_tiers": r#"[{"resolution":"720p","rate":0.5,"enabled":true}]"#,
            "extended_config": r#"{"resolution_rates":{"480p":{"base_rate":10.0,"audio_rate":20.0,"offline_discount":0.9}},"price_table":{"image_720p":0.4},"free_image_count":10,"time_multipliers":[{"start":"02:00","end":"10:00","multiplier":1.5}]}"#
        }
    });
    assert_eq!(compute_upstream_billing_inflation(&unchanged, Some(&local)), Some(1.0));

    // 2. 缓存读取单价涨价 2 倍
    let cache_up = json!({ "billing": { "prompt_rate": 2.0, "completion_rate": 8.0, "cached_rate": 1.0 } });
    assert_eq!(compute_upstream_billing_inflation(&cache_up, Some(&local)), Some(2.0));

    // 3. pricing_tiers 分辨率阶梯涨价 1.5 倍
    let tier_up = json!({ "billing": { "pricing_tiers": r#"[{"resolution":"720p","rate":0.75,"enabled":true}]"# } });
    assert_eq!(compute_upstream_billing_inflation(&tier_up, Some(&local)), Some(1.5));

    // 4. extended_config.resolution_rates 与 price_table 涨价
    let ext_up = json!({ "billing": { "extended_config": r#"{"resolution_rates":{"480p":{"base_rate":15.0,"audio_rate":20.0},"720p":{"no_input":1.2,"with_input":0.6}},"price_table":{"image_720p":0.7}}"# } });
    let ratio = compute_upstream_billing_inflation(&ext_up, Some(&local)).unwrap();
    assert!((ratio - 1.75).abs() < 1e-6);

    // 5. 上游新增本地缺失收费档位 -> None 强制倒挂防护
    let missing_tier = json!({ "billing": { "pricing_tiers": r#"[{"resolution":"4k","rate":2.0,"enabled":true}]"# } });
    assert_eq!(compute_upstream_billing_inflation(&missing_tier, Some(&local)), None);
}

#[test]
fn publish_remote_model_item_deserializes_three_state_classifications() {
    use super::types::PublishRemoteModelItem;

    // 1. 缺省分类字段 -> None（保留既有本地分类或按源站名称自动匹配）
    let omitted: PublishRemoteModelItem = serde_json::from_value(json!({
        "remote_mid": "308750",
        "site_discount": 1.0,
        "global_discount": 1.0
    }))
    .unwrap();
    assert_eq!(omitted.provider_id, None);
    assert_eq!(omitted.api_provider_id, None);
    assert_eq!(omitted.type_id, None);

    // 2. 显式传 null -> Some(None)（清空分类），传整数 -> Some(Some(i64))（指定分类）
    let explicit: PublishRemoteModelItem = serde_json::from_value(json!({
        "remote_mid": "308750",
        "provider_id": 12,
        "api_provider_id": null,
        "type_id": 5,
        "site_discount": 1.0,
        "global_discount": 1.0
    }))
    .unwrap();
    assert_eq!(explicit.provider_id, Some(Some(12)));
    assert_eq!(explicit.api_provider_id, Some(None));
    assert_eq!(explicit.type_id, Some(Some(5)));
}

#[test]
fn evaluate_local_pricing_guard_covers_inflation_mismatch_and_future_schedule_floor() {
    let rm = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "standard",
            "prompt_rate": 4.0,
            "completion_rate": 16.0
        },
        "discounts": {
            "effective_discount": 0.8,
            "regular_effective_discount": 0.8,
            "peak_effective_discount": 1.0
        }
    });
    let profile = extract_upstream_discount_profile(&rm);
    let now = chrono::NaiveDate::from_ymd_opt(2026, 11, 20)
        .unwrap()
        .and_hms_opt(14, 0, 0)
        .unwrap();

    // 1. 本站自定义计费单价仅为上游一半（膨胀系数 2.0）：常规拿货 0.8 * 2.0 = 1.6x，本站底价 1.0x 必然判定倒挂
    let half_local = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "standard".into(),
        prompt_rate: 2.0,
        completion_rate: 8.0,
        ..Default::default()
    };
    let inf = compute_upstream_billing_inflation(&rm, Some(&half_local));
    assert_eq!(inf, Some(2.0));
    let low_pricing = LocalPricingRow {
        site_discount: 1.0,
        site_discount_enabled: 1,
        global_discount: 1.0,
        global_discount_enabled: 1,
        discount_schedule: String::new(),
        voucher_site_discount: 1.0,
        voucher_site_discount_enabled: 0,
    };
    let (eff_c, _, inv_low) =
        evaluate_local_pricing_guard(&profile, true, inf, 1.0, &low_pricing, now, now.weekday());
    assert_eq!(eff_c, Some(1.6));
    assert!(inv_low);

    // 调高底价至 1.6x 后倒挂解除
    let safe_pricing = LocalPricingRow {
        site_discount: 1.6,
        global_discount: 1.6,
        ..low_pricing.clone()
    };
    let (_, _, inv_safe) =
        evaluate_local_pricing_guard(&profile, true, inf, 1.0, &safe_pricing, now, now.weekday());
    assert!(!inv_safe);

    // 2. 本站计费规则清空或类型不兼容（inflation = None）：即使底价设到 10x 也强制判定倒挂
    let high_pricing = LocalPricingRow {
        site_discount: 10.0,
        global_discount: 10.0,
        ..low_pricing.clone()
    };
    let (_, _, inv_mismatch) = evaluate_local_pricing_guard(
        &profile,
        true,
        None,
        1.0,
        &high_pricing,
        now,
        now.weekday(),
    );
    assert!(inv_mismatch);

    // 3. 白天常规底价 1.0x >= 成本 0.8x，但手工配置了夜间 0.5x 低价时段 -> 提前检出未来时段倒挂
    let night_loss_pricing = LocalPricingRow {
        site_discount: 1.0,
        site_discount_enabled: 1,
        global_discount: 1.0,
        global_discount_enabled: 1,
        discount_schedule: r#"{"enabled":true,"end_at":"2026-12-31 23:59:59","slots":[{"start":"00:00","end":"06:00","site_discount":0.5,"global_discount":0.5}]}"#.into(),
        voucher_site_discount: 1.0,
        voucher_site_discount_enabled: 0,
    };
    let (_, _, inv_night) = evaluate_local_pricing_guard(
        &profile,
        true,
        Some(1.0),
        1.0,
        &night_loss_pricing,
        now,
        now.weekday(),
    );
    assert!(inv_night);
}

#[test]
fn verified_token_usability_checks_periodic_quotas_usage_limit_and_legacy_defaults() {
    let now = chrono::Utc::now();
    // 1. 旧版上游 JSON 不含周期额度与 usable 字段时，默认不限额且正常可用
    let legacy_tok: VerifiedLlmTokenInfo = serde_json::from_value(json!({
        "kid": "086421",
        "name": "TKEAPI模型源",
        "is_active": 1,
        "expires_at": null,
        "quota_limit": -1.0,
        "quota_used": 12.5,
        "allowed_models": [],
        "allowed_ips": "",
        "rpm_limit": 0,
        "rps_limit": 0,
        "key_masked": "sk-12****89"
    }))
    .unwrap();
    assert_eq!(legacy_tok.daily_quota_limit, -1.0);
    assert_eq!(legacy_tok.usage_limit, -1);
    assert!(is_verified_token_usable(&legacy_tok, now));

    // 2. 日额度、周额度、月额度、次数上限耗尽或 usable=false 均判定不可用
    let mut daily_exhausted = legacy_tok.clone();
    daily_exhausted.daily_quota_limit = 5.0;
    daily_exhausted.daily_quota_used = 5.0;
    assert!(!is_verified_token_usable(&daily_exhausted, now));

    let mut count_exhausted = legacy_tok.clone();
    count_exhausted.usage_limit = 100;
    count_exhausted.usage_used = 100;
    assert!(!is_verified_token_usable(&count_exhausted, now));

    let mut upstream_unusable = legacy_tok;
    upstream_unusable.usable = Some(false);
    assert!(!is_verified_token_usable(&upstream_unusable, now));
}

#[test]
fn match_managed_billing_rule_source_identifies_active_source_mirror_rules_only() {
    let mut codes = std::collections::HashMap::new();
    codes.insert("A3".to_string(), "主站源".to_string());
    assert_eq!(
        match_managed_billing_rule_source("A3-73412", 0, &codes),
        Some("主站源")
    );
    assert_eq!(
        match_managed_billing_rule_source("a3-60001", 0, &codes),
        Some("主站源")
    );
    // 系统内置规则、手动 6xxxx 规则与已解绑源编号均不拦截
    assert_eq!(match_managed_billing_rule_source("A3-73412", 1, &codes), None);
    assert_eq!(match_managed_billing_rule_source("60123", 0, &codes), None);
    assert_eq!(match_managed_billing_rule_source("Z9-73412", 0, &codes), None);
}

#[test]
fn currency_symbol_and_cross_currency_fx_resolution_stay_accurate() {
    use crate::models::CurrencySettings;
    use crate::services::fx_rates::FxSnapshot;
    use std::collections::BTreeMap;

    // 1. 符号解析：显式符号优先，缺省按标准目录推导，空币种留空由前端按本站货币兜底
    assert_eq!(resolve_currency_symbol("$", "USD"), "$");
    assert_eq!(resolve_currency_symbol("", "usd"), "$");
    assert_eq!(resolve_currency_symbol("", "CNY"), "¥");
    assert_eq!(resolve_currency_symbol("", "EUR"), "€");
    assert_eq!(resolve_currency_symbol("", ""), "");

    // 上游账户 payload 只传 currency 未传 currency_symbol 时自动补齐符号与大写代码
    let acct = parse_remote_account_payload(&json!({
        "uid": "u_usd",
        "balance": 605.26,
        "currency": "usd"
    }))
    .unwrap();
    assert_eq!(acct.currency, "USD");
    assert_eq!(acct.currency_symbol, "$");
    assert_eq!(acct.currency_unit, "USD");

    // 2. 跨币种汇率上下文：CNY 本站 + USD 上游 -> 1 USD = 7.2 CNY；USD 本站 + CNY 上游 -> 1 CNY = 0.1389 USD
    let mut rates = BTreeMap::new();
    rates.insert("USD".to_string(), 1.0);
    rates.insert("CNY".to_string(), 7.2);
    rates.insert("VND".to_string(), 25_500.0);
    let snap = FxSnapshot {
        base: "USD".to_string(),
        rates,
        source: "test".to_string(),
        provider_updated_at: 1_700_000_000,
        fetched_at: 1_700_000_000,
    };

    let mut cny_site = CurrencySettings {
        default_currency: "CNY".to_string(),
        currency_symbol: "¥".to_string(),
        currency_unit: "元".to_string(),
        token_ratio: 1.0,
        auxiliary_currencies: vec![],
        fx: Default::default(),
        quick_amounts: vec![],
        allow_custom_recharge_amount: true,
        min_recharge_amount: 1.0,
        max_recharge_amount: 1000.0,
    };
    cny_site.fx.live_enabled = true;

    let usd_to_cny = resolve_currency_context_with_loaded(
        &cny_site,
        Some(&snap),
        "usd",
        "auto",
        1.0,
        1_700_000_100,
    );
    assert!(!usd_to_cny.currency_same);
    assert_eq!(usd_to_cny.remote_currency, "USD");
    assert_eq!(usd_to_cny.site_currency, "CNY");
    assert_eq!(usd_to_cny.site_currency_symbol, "¥");
    assert!((usd_to_cny.effective_currency_rate - 7.2).abs() < 1e-4);

    // 手动模式严格遵循手填汇率
    let manual = resolve_currency_context_with_loaded(
        &cny_site,
        Some(&snap),
        "USD",
        "manual",
        7.35,
        1_700_000_100,
    );
    assert!((manual.effective_currency_rate - 7.35).abs() < 1e-6);

    // 上游未返回币种时按本站默认同币种 1:1
    let fallback_same = resolve_currency_context_with_loaded(
        &cny_site,
        Some(&snap),
        "",
        "auto",
        7.35,
        1_700_000_100,
    );
    assert!(fallback_same.currency_same);
    assert!((fallback_same.effective_currency_rate - 1.0).abs() < 1e-9);

    // 弱币种极小汇率（VND -> USD ≈ 0.00003922）不归零也不误回落 1.0
    let mut usd_site = cny_site;
    usd_site.default_currency = "USD".to_string();
    usd_site.currency_symbol = "$".to_string();
    let vnd_to_usd = resolve_currency_context_with_loaded(
        &usd_site,
        Some(&snap),
        "VND",
        "auto",
        1.0,
        1_700_000_100,
    );
    assert!(vnd_to_usd.effective_currency_rate > 0.0 && vnd_to_usd.effective_currency_rate < 0.001);
    assert!((sanitize_fx_rate(0.00003922, 1.0) - 0.00003922).abs() < 1e-8);
}

#[test]
fn auto_raise_both_eligibility_and_override_matrix_cover_all_combinations() {
    assert_eq!(
        normalize_price_guard_mode(Some("auto_raise_both")),
        PRICE_GUARD_AUTO_RAISE_BOTH
    );
    assert_eq!(
        normalize_price_guard_mode(Some("AUTO_RAISE")),
        PRICE_GUARD_AUTO_RAISE
    );
    assert_eq!(
        normalize_price_guard_mode(Some("auto_pause")),
        PRICE_GUARD_AUTO_PAUSE
    );
    assert_eq!(normalize_price_guard_mode(Some("unknown")), PRICE_GUARD_WARN);

    // 仅加点 / 系数支持自动提底价和销售价；原价/手动(fixed)一律不支持且覆写归零
    assert!(supports_auto_raise_both(MARKUP_ADD));
    assert!(supports_auto_raise_both(MARKUP_MUL));
    assert!(!supports_auto_raise_both(MARKUP_FIXED));
    assert_eq!(
        normalize_auto_raise_both_mode(AUTO_RAISE_BOTH_ON, MARKUP_FIXED),
        AUTO_RAISE_BOTH_INHERIT
    );
    assert_eq!(
        normalize_auto_raise_both_mode(AUTO_RAISE_BOTH_OFF, MARKUP_FIXED),
        AUTO_RAISE_BOTH_INHERIT
    );
    assert_eq!(
        normalize_auto_raise_both_mode(AUTO_RAISE_BOTH_ON, MARKUP_ADD),
        AUTO_RAISE_BOTH_ON
    );
    assert_eq!(
        normalize_auto_raise_both_mode(AUTO_RAISE_BOTH_OFF, MARKUP_MUL),
        AUTO_RAISE_BOTH_OFF
    );

    // 1. 全源开启(auto_raise_both)：加点/系数默认继承开启，单模型关闭则排除(回落仅预警)，原价/手动回落仅提底价防亏
    assert!(is_auto_raise_both_effective(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        AUTO_RAISE_BOTH_INHERIT
    ));
    assert_eq!(
        resolve_effective_price_guard(
            PRICE_GUARD_AUTO_RAISE_BOTH,
            MARKUP_MUL,
            AUTO_RAISE_BOTH_INHERIT
        ),
        EffectivePriceGuard::AutoRaiseBoth
    );
    assert!(!is_auto_raise_both_effective(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        AUTO_RAISE_BOTH_OFF
    ));
    assert_eq!(
        resolve_effective_price_guard(PRICE_GUARD_AUTO_RAISE_BOTH, MARKUP_ADD, AUTO_RAISE_BOTH_OFF),
        EffectivePriceGuard::Warn
    );
    assert!(!is_auto_raise_both_effective(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_FIXED,
        AUTO_RAISE_BOTH_INHERIT
    ));
    assert_eq!(
        resolve_effective_price_guard(
            PRICE_GUARD_AUTO_RAISE_BOTH,
            MARKUP_FIXED,
            AUTO_RAISE_BOTH_INHERIT
        ),
        EffectivePriceGuard::AutoRaiseFloor
    );

    // 2. 源为 warn / auto_raise / auto_pause 时，单模型可强制开启(仅加点/系数生效)
    for src_mode in [PRICE_GUARD_WARN, PRICE_GUARD_AUTO_RAISE, PRICE_GUARD_AUTO_PAUSE] {
        assert!(is_auto_raise_both_effective(
            src_mode,
            MARKUP_ADD,
            AUTO_RAISE_BOTH_ON
        ));
        assert_eq!(
            resolve_effective_price_guard(src_mode, MARKUP_MUL, AUTO_RAISE_BOTH_ON),
            EffectivePriceGuard::AutoRaiseBoth
        );
        // fixed 即便传 1 也不生效，严格按源策略执行
        assert!(!is_auto_raise_both_effective(
            src_mode,
            MARKUP_FIXED,
            AUTO_RAISE_BOTH_ON
        ));
    }
    assert_eq!(
        resolve_effective_price_guard(PRICE_GUARD_AUTO_PAUSE, MARKUP_FIXED, AUTO_RAISE_BOTH_ON),
        EffectivePriceGuard::AutoPause
    );
    assert_eq!(
        resolve_effective_price_guard(PRICE_GUARD_AUTO_RAISE, MARKUP_ADD, AUTO_RAISE_BOTH_INHERIT),
        EffectivePriceGuard::AutoRaiseFloor
    );
    assert_eq!(
        resolve_effective_price_guard(PRICE_GUARD_WARN, MARKUP_ADD, AUTO_RAISE_BOTH_INHERIT),
        EffectivePriceGuard::Warn
    );
}

#[test]
fn reconcile_binding_pricing_step_handles_auto_raise_both_floor_only_and_opt_out() {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 3)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let wd = now.weekday();
    let make_profile = |rate: f64| {
        extract_upstream_discount_profile(&json!({
            "discounts": {
                "effective_discount": rate,
                "regular_effective_discount": rate,
                "peak_effective_discount": rate
            }
        }))
    };
    let base_pricing = LocalPricingRow {
        site_discount: 0.7,
        site_discount_enabled: 1,
        global_discount: 0.7,
        global_discount_enabled: 1,
        discount_schedule: String::new(),
        voucher_site_discount: 0.65,
        voucher_site_discount_enabled: 1,
    };

    // 1. AutoRaiseBoth（加点 +0.10）：上游 0.6 -> 0.8（倒挂），底价/销售价/卡券底价同步抬升至 0.9
    let mut p_both = base_pricing.clone();
    let out_both = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        false,
        1,
        0,
        &make_profile(0.8),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_both,
    );
    assert!(out_both.model_pricing_dirty);
    assert_eq!(out_both.cost_inverted, 0);
    assert_eq!(out_both.next_active, 1);
    assert!((p_both.site_discount - 0.9).abs() < 1e-6);
    assert!((p_both.global_discount - 0.9).abs() < 1e-6);
    assert!((p_both.voucher_site_discount - 0.9).abs() < 1e-6);

    // 幂等性校验：成本不变再跑一次 0 脏写
    let out_both_repeat = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        false,
        1,
        0,
        &make_profile(0.8),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_both,
    );
    assert!(!out_both_repeat.model_pricing_dirty);

    // 2. AutoRaiseBoth（系数 ×1.20，源仅预警但单模型单独开启）：涨价未倒挂(0.6 -> 0.65 < 0.7)仍同步抬升底价与销售价至 0.78 保毛利
    let mut p_single_on = LocalPricingRow {
        voucher_site_discount_enabled: 0,
        ..base_pricing.clone()
    };
    let out_single_on = reconcile_binding_pricing_step(
        PRICE_GUARD_WARN,
        MARKUP_MUL,
        1.2,
        AUTO_RAISE_BOTH_ON,
        false,
        1,
        0,
        &make_profile(0.65),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_single_on,
    );
    assert!(out_single_on.model_pricing_dirty);
    assert_eq!(out_single_on.cost_inverted, 0);
    assert!((p_single_on.site_discount - 0.78).abs() < 1e-6);
    assert!((p_single_on.global_discount - 0.78).abs() < 1e-6);

    // 3. AutoRaiseBoth 绝不静默下砍管理员高于公式的零售溢价（global = 1.2 > target = 0.9 -> 保持 1.2）
    let mut p_premium = LocalPricingRow {
        global_discount: 1.2,
        voucher_site_discount_enabled: 0,
        ..base_pricing.clone()
    };
    let out_premium = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &make_profile(0.8),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_premium,
    );
    assert!(out_premium.model_pricing_dirty);
    assert!((p_premium.site_discount - 0.9).abs() < 1e-6);
    assert!((p_premium.global_discount - 1.2).abs() < 1e-6);

    // 4. AutoRaiseFloor（仅自动提底价）：
    //    4a) 原售价高于成本(global=1.0, site=0.7)，成本涨到 0.8 倒挂 -> 仅保本提底价至 0.8，原售价 1.0 完全不动；
    //    4b) 原售价等于底价(0.7/0.7)，成本涨到 0.8 倒挂 -> 保本提底价至 0.8（不套用 +0.1 溢价），同时对齐全站折扣至 0.8 维持 global >= site 系统约束；
    //        升级到 AutoRaiseBoth 后立即可按加点公式同步抬升底价与销售价至 0.9！
    let mut p_floor_high_retail = LocalPricingRow {
        global_discount: 1.0,
        voucher_site_discount_enabled: 0,
        ..base_pricing.clone()
    };
    let out_floor_high = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &make_profile(0.8),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_floor_high_retail,
    );
    assert!(out_floor_high.model_pricing_dirty);
    assert_eq!(out_floor_high.cost_inverted, 0);
    assert!((p_floor_high_retail.site_discount - 0.8).abs() < 1e-6);
    assert!((p_floor_high_retail.global_discount - 1.0).abs() < 1e-6);

    let mut p_floor = LocalPricingRow {
        voucher_site_discount_enabled: 0,
        ..base_pricing.clone()
    };
    let out_floor = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &make_profile(0.8),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_floor,
    );
    assert!(out_floor.model_pricing_dirty);
    assert_eq!(out_floor.cost_inverted, 0);
    assert!((p_floor.site_discount - 0.8).abs() < 1e-6);
    assert!((p_floor.global_discount - 0.8).abs() < 1e-6);

    let out_upgrade = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &make_profile(0.8),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_floor,
    );
    assert!(out_upgrade.model_pricing_dirty);
    assert!((p_floor.site_discount - 0.9).abs() < 1e-6);
    assert!((p_floor.global_discount - 0.9).abs() < 1e-6);

    // 5. 全源开启(auto_raise_both)但单模型单独关闭(AUTO_RAISE_BOTH_OFF)：无论是否倒挂均不自动改价，倒挂仅预警
    let mut p_opt_out = LocalPricingRow {
        voucher_site_discount_enabled: 0,
        ..base_pricing.clone()
    };
    let out_opt_out_rise = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_OFF,
        true,
        1,
        0,
        &make_profile(0.65),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_opt_out,
    );
    assert!(!out_opt_out_rise.model_pricing_dirty);
    assert!((p_opt_out.site_discount - 0.7).abs() < 1e-6);
    assert!((p_opt_out.global_discount - 0.7).abs() < 1e-6);

    let out_opt_out_inv = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_OFF,
        true,
        1,
        0,
        &make_profile(0.85),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_opt_out,
    );
    assert!(!out_opt_out_inv.model_pricing_dirty);
    assert_eq!(out_opt_out_inv.cost_inverted, 1);
    assert_eq!(out_opt_out_inv.next_active, 1);
    assert!((p_opt_out.site_discount - 0.7).abs() < 1e-6);
    assert!((p_opt_out.global_discount - 0.7).abs() < 1e-6);

    // 6. 全源开启(auto_raise_both)下的原价/手动(fixed)模型：倒挂按成本保本提底价至 1.2，并维持 global >= site 约束
    let mut p_fixed = LocalPricingRow {
        site_discount: 1.0,
        global_discount: 1.0,
        voucher_site_discount_enabled: 0,
        ..base_pricing.clone()
    };
    let out_fixed = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_FIXED,
        0.0,
        AUTO_RAISE_BOTH_INHERIT,
        false,
        1,
        0,
        &make_profile(1.2),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_fixed,
    );
    assert!(out_fixed.model_pricing_dirty);
    assert_eq!(out_fixed.cost_inverted, 0);
    assert!((p_fixed.site_discount - 1.2).abs() < 1e-6);
    assert!((p_fixed.global_discount - 1.2).abs() < 1e-6);

    // 7. 手动软下架模型(prev_active=0, prev_cost_inverted=0)在自动提底价后绝不误复活上线
    let mut p_manual_off = LocalPricingRow {
        voucher_site_discount_enabled: 0,
        ..base_pricing
    };
    let out_manual_off = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        false,
        0,
        0,
        &make_profile(0.85),
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_manual_off,
    );
    assert_eq!(out_manual_off.cost_inverted, 0);
    assert_eq!(out_manual_off.next_active, 0);
}

#[test]
fn managed_channel_multi_bucket_prefix_and_access_scope_resolution() {
    // 1. parse_prefixed_source_id 与 ManagedResourceMaps 兼容默认组及权限分桶后缀
    assert_eq!(
        parse_prefixed_source_id("tms_grp_7", MANAGED_CHANNEL_GROUP_AID_PREFIX),
        Some(7)
    );
    assert_eq!(
        parse_prefixed_source_id("tms_grp_7_a1b2c3d4e5", MANAGED_CHANNEL_GROUP_AID_PREFIX),
        Some(7)
    );
    assert_eq!(
        parse_prefixed_source_id("tms_grp_7_", MANAGED_CHANNEL_GROUP_AID_PREFIX),
        None
    );

    let mut maps = ManagedResourceMaps::default();
    maps.sources_by_id.insert(7, "主上游".to_string());
    assert_eq!(
        maps.resolve_channel(9001, Some("tms_grp_7_a1b2c3d4e5")),
        Some((7, "主上游".to_string()))
    );

    let levels = vec![
        LocalUserLevelOption {
            id: 1,
            name: "普通用户".into(),
            group_key: "default".into(),
            is_default: 1,
            sort_order: 100,
        },
        LocalUserLevelOption {
            id: 2,
            name: "VIP".into(),
            group_key: "vip".into(),
            is_default: 0,
            sort_order: 80,
        },
        LocalUserLevelOption {
            id: 10,
            name: "企业版".into(),
            group_key: "enterprise".into(),
            is_default: 0,
            sort_order: 60,
        },
    ];
    let names: std::collections::HashMap<String, String> = levels
        .iter()
        .map(|lv| (lv.id.to_string(), lv.name.clone()))
        .collect();

    // 2. 输入乱序、补零、group_key 均归一化为唯一数字 ID 排序序列，同集合生成相同分桶签名
    let c1 = canonicalize_group_ids_against_levels(
        &["enterprise".into(), "0002".into(), "2".into(), "999".into()],
        &levels,
    );
    let c2 = canonicalize_group_ids_against_levels(&["2".into(), "10".into()], &levels);
    assert_eq!(c1, vec!["2".to_string(), "10".to_string()]);
    assert_eq!(c1, c2);

    let s1 = EffectiveAccessScope::Allow(c1);
    let s2 = EffectiveAccessScope::Allow(c2);
    assert_eq!(s1.bucket_group_aid(7), s2.bucket_group_aid(7));
    assert!(s1
        .bucket_group_aid(7)
        .unwrap()
        .starts_with("tms_grp_7_"));
    assert_eq!(
        s1.format_channel_name("主上游", &names),
        "模型源专卖 · 主上游 [仅 VIP、企业版]"
    );

    // 3. 源/模型写入校验：白名单/黑名单不可为空
    assert!(
        validate_and_normalize_source_access(SOURCE_ACCESS_ALLOW, &[], &[], &levels).is_err()
    );
    assert!(
        validate_and_normalize_binding_access(BINDING_ACCESS_EXCLUDE, &[], &[], &levels).is_err()
    );
    assert_eq!(
        validate_and_normalize_source_access(
            SOURCE_ACCESS_ALLOW,
            &["vip".into()],
            &["1".into()],
            &levels
        )
        .unwrap(),
        (SOURCE_ACCESS_ALLOW, r#"["2"]"#.into(), "[]".into())
    );

    // 4. 继承、单模型全员覆盖、黑名单及「已删除用户组导致白名单为空严禁降级全员」安全红线
    let inherited = resolve_effective_access_scope(
        SOURCE_ACCESS_ALLOW,
        &["2".into()],
        &[],
        BINDING_ACCESS_INHERIT,
        &[],
        &[],
        &levels,
    );
    assert_eq!(inherited, EffectiveAccessScope::Allow(vec!["2".into()]));

    let override_all = resolve_effective_access_scope(
        SOURCE_ACCESS_ALLOW,
        &["2".into()],
        &[],
        BINDING_ACCESS_ALL,
        &[],
        &[],
        &levels,
    );
    assert_eq!(override_all, EffectiveAccessScope::AllUsers);
    assert_eq!(override_all.bucket_group_aid(7).as_deref(), Some("tms_grp_7"));

    let blocked_deleted_whitelist = resolve_effective_access_scope(
        SOURCE_ACCESS_ALL,
        &[],
        &[],
        BINDING_ACCESS_ALLOW,
        &["999".into()],
        &[],
        &levels,
    );
    assert_eq!(
        blocked_deleted_whitelist,
        EffectiveAccessScope::BlockedEmptyWhitelist
    );
    assert_eq!(blocked_deleted_whitelist.bucket_group_aid(7), None);
    assert_eq!(
        blocked_deleted_whitelist.as_view_fields().0,
        EFFECTIVE_ACCESS_BLOCKED_EMPTY_WHITELIST
    );

    // 黑名单中唯一组已被删除 -> 等价排除空集 = 全员可用
    let deleted_exclude = resolve_effective_access_scope(
        SOURCE_ACCESS_ALL,
        &[],
        &[],
        BINDING_ACCESS_EXCLUDE,
        &[],
        &["999".into()],
        &levels,
    );
    assert_eq!(deleted_exclude, EffectiveAccessScope::AllUsers);
}

#[test]
fn normalize_account_api_key_detects_api_request_tokens_with_friendly_hint() {
    // 合法账户权限密钥：历史 tb_acct_ 与现行 44~64 位纯字母数字 Base62 均正常通过
    assert!(
        normalize_account_api_key("tb_acct_0123456789abcdef0123456789abcdef0123456789abcdef")
            .is_ok()
    );
    assert!(
        normalize_account_api_key("AbCdEfGhIjKlMnOpQrStUvWxYz0123456789AbCdEfGh").is_ok()
    );

    // 误填 API 令牌请求密钥（sk- 前缀、带连接符分段形态、40~43 位短令牌）均精准提示
    let bad_sk = format!("{}{}", "sk-", "0000000000abcdef0000000000abcdef00000000");
    let bad_proj = format!("{}{}", "Bearer sk-", "proj_0000000000abcdef");
    for wrong in [
        bad_sk.as_str(),
        bad_proj.as_str(),
        "AbCdEfGh-1234567890AbCdEfGhIjKlMnOpQrStUvWxYz",
        "XyZw_1234567890_AbCdEfGhIjKlMnOpQrStUvWxYz",
        "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789AbCdEf", // 42 chars (< 44)
    ] {
        assert!(looks_like_api_request_token(
            wrong.trim_start_matches("Bearer ")
        ));
        let err = normalize_account_api_key(wrong).unwrap_err().to_string();
        assert!(
            err.contains(WRONG_ACCOUNT_KEY_TYPE_MSG),
            "unexpected error for {wrong}: {err}"
        );
    }
}

#[test]
fn source_owned_billing_pid_and_cache_read_detection_work_accurately() {
    assert!(is_source_owned_billing_pid("K0", "K0-70001", 0));
    assert!(is_source_owned_billing_pid("k0", "K0-70001", 0));
    assert!(!is_source_owned_billing_pid("K0", "K0-70001", 1));
    assert!(!is_source_owned_billing_pid("K0", "B2-70001", 0));
    assert!(!is_source_owned_billing_pid("K0", "70001", 0));
    assert!(!is_source_owned_billing_pid("K0", "K0-", 0));

    let rm_with_pid = json!({ "mid": "308750", "billing": { "pid": "70002" } });
    assert_eq!(
        resolve_expected_source_billing_pid("k0", &rm_with_pid),
        "K0-70002"
    );
    let rm_no_pid = json!({ "mid": "308750", "billing": { "pid": "" } });
    assert_eq!(
        resolve_expected_source_billing_pid("K0", &rm_no_pid),
        "K0-308750"
    );

    // 自定义计费识别：仅本源镜像且与当前上游期望 PID 一致时不标自定义；系统/自有/他源/异 PID 规则均标自定义
    assert!(!is_custom_billing_rule("K0", true, "K0-70002", 0, Some(&rm_with_pid)));
    assert!(!is_custom_billing_rule("K0", true, "k0-70002", 0, Some(&rm_with_pid)));
    assert!(is_custom_billing_rule("K0", true, "70002", 1, Some(&rm_with_pid)));
    assert!(is_custom_billing_rule("K0", true, "60001", 0, Some(&rm_with_pid)));
    assert!(is_custom_billing_rule("K0", true, "B2-70002", 0, Some(&rm_with_pid)));
    assert!(is_custom_billing_rule("K0", true, "K0-99999", 0, Some(&rm_with_pid)));
    assert!(is_custom_billing_rule("K0", true, "60001", 0, None));
    assert!(!is_custom_billing_rule("K0", true, "K0-70002", 0, None));
    assert!(!is_custom_billing_rule("K0", false, "60001", 0, Some(&rm_with_pid)));
    assert!(!is_custom_billing_rule("", true, "60001", 0, Some(&rm_with_pid)));

    // 同步后新增缓存读取单价：LocalBillingSnapshot::has_cache_read 与中继 SSOT 同源实时识别
    let snap_no_cache = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "standard".into(),
        prompt_rate: 2.0,
        completion_rate: 8.0,
        ..Default::default()
    };
    assert!(!snap_no_cache.has_cache_read());
    let snap_with_cache = LocalBillingSnapshot {
        cached_rate: 0.3,
        ..snap_no_cache.clone()
    };
    assert!(snap_with_cache.has_cache_read());
    let snap_doubao_tier_cache = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "doubao_chat".into(),
        pricing_tiers: r#"[{"max_prompt_tokens":32,"prompt_rate":0.8,"completion_rate":2.0,"fast_audio_cached_rate":0.5}]"#.into(),
        ..Default::default()
    };
    assert!(snap_doubao_tier_cache.has_cache_read());
}

#[test]
fn billing_inflation_covers_doubao_completion_tiers_time_multipliers_and_ext_knobs() {
    // 1. 豆包/阶梯同 max_prompt_tokens 不同 max_completion_tokens 防撞键（档位 0 涨价 3.5x 必检出）
    let local_doubao = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "doubao_chat".into(),
        pricing_tiers: r#"[
            {"max_prompt_tokens":32.0,"max_completion_tokens":0.2,"prompt_rate":0.8,"completion_rate":2.0},
            {"max_prompt_tokens":32.0,"max_completion_tokens":null,"prompt_rate":0.8,"completion_rate":8.0}
        ]"#.into(),
        ..Default::default()
    };
    let remote_doubao_hiked = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "doubao_chat",
            "pricing_tiers": r#"[
                {"max_prompt_tokens":32,"max_completion_tokens":0.2,"prompt_rate":0.8,"completion_rate":7.0},
                {"max_prompt_tokens":32,"max_completion_tokens":null,"prompt_rate":0.8,"completion_rate":8.0}
            ]"#
        }
    });
    let ratio = compute_upstream_billing_inflation(&remote_doubao_hiked, Some(&local_doubao)).unwrap();
    assert!((ratio - 3.5).abs() < 1e-6, "expected 3.5x, got {ratio}");

    // 2. 启用 time_multipliers：跨时区镜像零误报；上游新增高峰加价/取消谷时折扣精准检出
    let ny_ext = r#"{"enable_time_multipliers":true,"time_multipliers":[{"start":"09:00","end":"17:00","multiplier":2.0,"days":[1,2,3,4,5],"all_day":false}]}"#;
    let sh_ext = shift_billing_extended_config_timezone(ny_ext, "America/New_York", "Asia/Shanghai");
    let remote_tm = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "standard",
            "prompt_rate": 2.0,
            "completion_rate": 8.0,
            "extended_config": ny_ext
        },
        "discounts": { "site_timezone": "America/New_York" }
    });
    let local_tm_mirrored = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "standard".into(),
        prompt_rate: 2.0,
        completion_rate: 8.0,
        extended_config: sh_ext,
        ..Default::default()
    };
    assert_eq!(
        compute_upstream_billing_inflation_with_tz(&remote_tm, Some(&local_tm_mirrored), Some("Asia/Shanghai")),
        Some(1.0)
    );
    let local_no_tm = LocalBillingSnapshot {
        extended_config: "{}".into(),
        ..local_tm_mirrored.clone()
    };
    assert_eq!(
        compute_upstream_billing_inflation_with_tz(&remote_tm, Some(&local_no_tm), Some("Asia/Shanghai")),
        Some(2.0)
    );
    // 上游取消 0.5x 夜间谷时折扣（回 1.0x）而本地仍留 0.5x -> 检出 2.0x 膨胀
    let remote_tm_removed = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "standard",
            "prompt_rate": 2.0,
            "completion_rate": 8.0,
            "extended_config": "{}"
        }
    });
    let local_offpeak = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "standard".into(),
        prompt_rate: 2.0,
        completion_rate: 8.0,
        extended_config: r#"{"enable_time_multipliers":true,"time_multipliers":[{"start":"00:00","end":"08:00","multiplier":0.5,"days":[1,2,3,4,5,6,7],"all_day":false}]}"#.into(),
        ..Default::default()
    };
    assert_eq!(
        compute_upstream_billing_inflation(&remote_tm_removed, Some(&local_offpeak)),
        Some(2.0)
    );

    // 3. price_table 大小写兼容 + 本地 price_table_disabled 禁用项不可被当作有效价
    let remote_pt = json!({
        "billing": {
            "billing_type": "duration",
            "billing_rule": "vidu_video",
            "extended_config": { "price_table": { "text|720P": 0.5 } }
        }
    });
    let local_pt_ci = LocalBillingSnapshot {
        billing_type: "duration".into(),
        billing_rule: "vidu_video".into(),
        extended_config: r#"{"price_table":{"text|720p":0.5}}"#.into(),
        ..Default::default()
    };
    assert_eq!(compute_upstream_billing_inflation(&remote_pt, Some(&local_pt_ci)), Some(1.0));
    let local_pt_disabled = LocalBillingSnapshot {
        extended_config: r#"{"price_table":{"text|720p":0.5},"price_table_disabled":["text|720p"]}"#.into(),
        ..local_pt_ci
    };
    assert_eq!(compute_upstream_billing_inflation(&remote_pt, Some(&local_pt_disabled)), None);

    // 4. 专项倍率（offline_discount 取消、service_tier_fast_multiplier 上调）与免费额度缩水（free_image_count）
    let local_flex = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "standard".into(),
        prompt_rate: 2.0,
        completion_rate: 8.0,
        extended_config: r#"{"offline_discount":0.5}"#.into(),
        ..Default::default()
    };
    assert_eq!(compute_upstream_billing_inflation(&remote_tm_removed, Some(&local_flex)), Some(2.0));

    let remote_doubao_flex_up = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "doubao_chat",
            "pricing_tiers": [{
                "max_prompt_tokens": 32.0,
                "prompt_rate": 0.8,
                "completion_rate": 2.0,
                "flex_prompt_rate": 0.8,
                "flex_completion_rate": 1.0
            }],
            "extended_config": "{}"
        }
    });
    let local_doubao_flex = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "doubao_chat".into(),
        pricing_tiers: r#"[{"max_prompt_tokens":32.0,"prompt_rate":0.8,"completion_rate":2.0,"flex_prompt_rate":0.4,"flex_completion_rate":1.0}]"#.into(),
        extended_config: "{}".into(),
        ..Default::default()
    };
    assert_eq!(
        compute_upstream_billing_inflation(&remote_doubao_flex_up, Some(&local_doubao_flex)),
        Some(2.0)
    );
    assert_eq!(
        compute_upstream_billing_inflation(
            &remote_doubao_flex_up,
            Some(&LocalBillingSnapshot {
                pricing_tiers: r#"[{"max_prompt_tokens":32.0,"prompt_rate":0.8,"completion_rate":2.0,"flex_prompt_rate":0.8,"flex_completion_rate":1.0}]"#.into(),
                ..local_doubao_flex.clone()
            })
        ),
        Some(1.0)
    );
    let snap_doubao_flex_cache = LocalBillingSnapshot {
        pricing_tiers: r#"[{"max_prompt_tokens":32.0,"prompt_rate":0.8,"completion_rate":2.0,"flex_cached_rate":0.12}]"#.into(),
        ..local_doubao_flex.clone()
    };
    assert!(snap_doubao_flex_cache.has_cache_read());
    // 上游取消 Flex 折扣（缺省回退常规 0.8），本地仍留 0.4 必检出 2.0x 亏损
    let remote_doubao_flex_removed = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "doubao_chat",
            "pricing_tiers": [{ "max_prompt_tokens": 32.0, "prompt_rate": 0.8, "completion_rate": 2.0 }],
            "extended_config": "{}"
        }
    });
    assert_eq!(
        compute_upstream_billing_inflation(&remote_doubao_flex_removed, Some(&local_doubao_flex)),
        Some(2.0)
    );
    // 上游开启 Flex（0.4/1.0），本地未开 Flex 按常规高价（0.8/2.0）售卖不亏损，绝不误熔断
    let remote_doubao_flex_added = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "doubao_chat",
            "pricing_tiers": [{
                "max_prompt_tokens": 32.0,
                "prompt_rate": 0.8,
                "completion_rate": 2.0,
                "flex_prompt_rate": 0.4,
                "flex_completion_rate": 1.0
            }],
            "extended_config": "{}"
        }
    });
    assert_eq!(
        compute_upstream_billing_inflation(
            &remote_doubao_flex_added,
            Some(&LocalBillingSnapshot {
                pricing_tiers: r#"[{"max_prompt_tokens":32.0,"prompt_rate":0.8,"completion_rate":2.0}]"#.into(),
                ..local_doubao_flex
            })
        ),
        Some(1.0)
    );

    let remote_free_cut = json!({
        "billing": {
            "billing_type": "duration",
            "billing_rule": "minimax_h3",
            "prompt_rate": 0.2,
            "duration_rate": 0.5,
            "extended_config": { "free_image_count": 0 }
        }
    });
    let local_free_5 = LocalBillingSnapshot {
        billing_type: "duration".into(),
        billing_rule: "minimax_h3".into(),
        prompt_rate: 0.2,
        duration_rate: 0.5,
        extended_config: r#"{"free_image_count":5}"#.into(),
        ..Default::default()
    };
    assert_eq!(compute_upstream_billing_inflation(&remote_free_cut, Some(&local_free_5)), None);
}

#[test]
fn chat_cache_read_floor_inversion_guard_detects_cache_read_loss_accurately() {
    let chat_rm = json!({ "category": "聊天对话" });
    let video_rm = json!({ "category": "视频生成" });
    let chat_billing = LocalBillingSnapshot {
        billing_type: "tokens".into(),
        billing_rule: "standard".into(),
        prompt_rate: 2.0,
        completion_rate: 8.0,
        cached_rate: 0.3,
        ..Default::default()
    };
    let chat_no_cache = LocalBillingSnapshot { cached_rate: 0.0, ..chat_billing.clone() };
    let profile = extract_upstream_discount_profile(&json!({
        "discounts": { "effective_discount": 0.5, "cache_read_effective_discount": 1.0 }
    }));
    let mut pricing = LocalPricingRow {
        site_discount: 0.6,
        site_discount_enabled: 1,
        global_discount: 0.8,
        global_discount_enabled: 0,
        discount_schedule: String::new(),
        voucher_site_discount: 1.0,
        voucher_site_discount_enabled: 0,
    };
    let inv = |rm, bl, inf, p: &LocalPricingRow, cr| {
        is_chat_cache_read_floor_inverted(rm, bl, &profile, inf, 1.0, p, cr)
    };

    assert!(inv(&chat_rm, &chat_billing, Some(1.0), &pricing, (0.6, 1.0))); // API 限价低于缓存读成本
    pricing.voucher_site_discount_enabled = 1;
    assert!(inv(&chat_rm, &chat_billing, Some(1.0), &pricing, (1.0, 0.8))); // 独立卡券限价低于缓存读成本
    assert!(!inv(&chat_rm, &chat_billing, Some(1.0), &pricing, (1.0, 1.0))); // 双达标不倒挂
    assert!(!inv(&video_rm, &chat_billing, Some(1.0), &pricing, (0.5, 0.5))); // 非聊天模型免误杀
    assert!(!inv(&chat_rm, &chat_no_cache, Some(1.0), &pricing, (0.5, 0.5))); // 无缓存读单价免误杀
    assert!(!inv(&chat_rm, &chat_billing, Some(1.0), &pricing, (0.0, 0.0))); // 历史 0.0 按 1.0 原价保底
    assert!(inv(&chat_rm, &chat_billing, None, &pricing, (1.0, 1.0))); // 计费项错配 None 必判倒挂
    // 独立开关关闭时跟随常规限价（0.6 / 1.0），开启时按独立读缓限价生效
    assert_eq!(
        effective_cache_read_floor_pair(&pricing, 1.0, 0, 0.9, 0),
        (0.6, 1.0)
    );
    assert_eq!(
        effective_cache_read_floor_pair(&pricing, 1.0, 1, 0.9, 1),
        (1.0, 0.9)
    );
    assert!(is_remote_chat_cache_read(&chat_rm, &chat_billing));
    assert!(!is_remote_chat_cache_read(&video_rm, &chat_billing));
    assert!(!is_remote_chat_cache_read(&chat_rm, &chat_no_cache));
}

#[test]
fn formula_discount_drop_syncs_in_both_schedule_modes_and_preserves_retail_premium() {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 8)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let wd = now.weekday();
    let profile_dropped = extract_upstream_discount_profile(&json!({
        "discounts": {
            "effective_discount": 0.5,
            "regular_effective_discount": 0.7,
            "peak_effective_discount": 0.75
        }
    }));

    // 1. A 模式（sync_sched = false）下按峰值成本 0.75 + 0.1 = 0.85 同步上游折扣下调，卡券底价原先对齐底价时一并下调
    let mut p_peak_mode = LocalPricingRow {
        site_discount: 1.1,
        site_discount_enabled: 1,
        global_discount: 1.1,
        global_discount_enabled: 1,
        discount_schedule: String::new(),
        voucher_site_discount: 1.1,
        voucher_site_discount_enabled: 1,
    };
    let out_peak = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        false,
        1,
        0,
        &profile_dropped,
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_peak_mode,
    );
    assert!(out_peak.model_pricing_dirty);
    assert!((p_peak_mode.site_discount - 0.85).abs() < 1e-6);
    assert!((p_peak_mode.global_discount - 0.85).abs() < 1e-6);
    assert!((p_peak_mode.voucher_site_discount - 0.85).abs() < 1e-6);

    // 2. 仅预警护栏 + 公式加价模型（非 AutoRaiseBoth）且 sync_sched = false：同步降价但保留管理员高于原底价的零售溢价 1.5x
    let mut p_warn_premium = LocalPricingRow {
        site_discount: 1.1,
        site_discount_enabled: 1,
        global_discount: 1.5,
        global_discount_enabled: 1,
        discount_schedule: String::new(),
        voucher_site_discount: 0.9,
        voucher_site_discount_enabled: 1,
    };
    let out_warn = reconcile_binding_pricing_step(
        PRICE_GUARD_WARN,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        false,
        1,
        0,
        &profile_dropped,
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut p_warn_premium,
    );
    assert!(out_warn.model_pricing_dirty);
    assert!((p_warn_premium.site_discount - 0.85).abs() < 1e-6);
    assert!((p_warn_premium.global_discount - 1.5).abs() < 1e-6);
    assert!((p_warn_premium.voucher_site_discount - 0.9).abs() < 1e-6);
}

#[test]
fn pick_matching_remote_model_matches_exact_mid_or_model_id_without_false_hits() {
    let items = vec![
        json!({ "mid": "308750", "model_id": "gpt-4o" }),
        json!({ "mid": "3087501", "model_id": "gpt-4o-mini" }),
    ];
    let hit = pick_matching_remote_model(items.clone(), "308750", "gpt-4o").unwrap();
    assert_eq!(hit["mid"], "308750");
    assert_eq!(hit["model_id"], "gpt-4o");

    // 指定了 mid 但上游列表仅有相似前缀 mid 时绝不误匹配
    assert!(pick_matching_remote_model(
        vec![json!({ "mid": "3087501", "model_id": "gpt-4o" })],
        "308750",
        "gpt-4o",
    )
    .is_none());

    // 无 mid 时回退按 model_id 大小写不敏感精确匹配
    let by_id = pick_matching_remote_model(items, "", "GPT-4O-MINI").unwrap();
    assert_eq!(by_id["mid"], "3087501");
}

#[test]
fn price_sync_mode_bidirectionally_tracks_upstream_public_retail_and_effective_floor() {
    assert_eq!(normalize_markup_mode(" SYNC "), MARKUP_SYNC);
    assert!(is_price_sync_mode(MARKUP_SYNC));
    assert!(!supports_auto_raise_both(MARKUP_SYNC));
    assert_eq!(
        normalize_auto_raise_both_mode(AUTO_RAISE_BOTH_OFF, MARKUP_SYNC),
        AUTO_RAISE_BOTH_INHERIT
    );
    // 无论上游源护栏为仅预警或自动暂停，「价格同步」均无条件走双向自动同步
    for src_guard in [
        PRICE_GUARD_WARN,
        PRICE_GUARD_AUTO_PAUSE,
        PRICE_GUARD_AUTO_RAISE,
        PRICE_GUARD_AUTO_RAISE_BOTH,
    ] {
        assert_eq!(
            resolve_effective_price_guard(src_guard, MARKUP_SYNC, AUTO_RAISE_BOTH_OFF),
            EffectivePriceGuard::AutoRaiseBoth
        );
    }

    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 9)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let wd = now.weekday();

    // 1. 源站开启公开全站折扣 0.85x（夜间时段公开 0.65x、读缓公开 0.5x），本账号生效拿货 0.69x（夜间生效 0.48x、读缓生效 0.35x）：
    //    本站销售价同步源站公开售价 0.85x（夜间 0.65x），本站限价同步源站生效拿货价 0.69x（夜间 0.48x）
    let profile_pub_disc = extract_upstream_discount_profile(&json!({
        "discounts": {
            "global_discount_enabled": 1,
            "global_discount": 0.85,
            "base_global_discount": 0.85,
            "cache_read_global_discount": 0.5,
            "effective_discount": 0.69,
            "regular_effective_discount": 0.69,
            "peak_effective_discount": 0.69,
            "cache_read_effective_discount": 0.35,
            "site_timezone": "Asia/Shanghai",
            "discount_schedule": r#"{"enabled":true,"slots":[{"all_day":false,"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.65}]}"#,
            "effective_discount_schedule": r#"{"enabled":true,"timezone":"Asia/Shanghai","slots":[{"all_day":false,"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.48}]}"#
        }
    }));
    let mut pricing = LocalPricingRow {
        site_discount: 0.55,
        site_discount_enabled: 1,
        global_discount: 0.75,
        global_discount_enabled: 1,
        discount_schedule: String::new(),
        voucher_site_discount: 0.55,
        voucher_site_discount_enabled: 1,
    };
    let out_sync = reconcile_binding_pricing_step(
        PRICE_GUARD_WARN,
        MARKUP_SYNC,
        0.0,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &profile_pub_disc,
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut pricing,
    );
    assert!(out_sync.model_pricing_dirty);
    assert_eq!(out_sync.cost_inverted, 0);
    assert_eq!(out_sync.next_active, 1);
    assert!((pricing.site_discount - 0.69).abs() < 1e-6);
    assert!((pricing.global_discount - 0.85).abs() < 1e-6);
    assert!((pricing.voucher_site_discount - 0.69).abs() < 1e-6);
    let sched_val: serde_json::Value = serde_json::from_str(&pricing.discount_schedule).unwrap();
    assert_eq!(sched_val["source_synced"], true);
    assert!((sched_val["slots"][0]["site_discount"].as_f64().unwrap() - 0.48).abs() < 1e-6);
    assert!((sched_val["slots"][0]["global_discount"].as_f64().unwrap() - 0.65).abs() < 1e-6);

    let cr_distinct = compute_price_sync_cache_read_target(
        &profile_pub_disc,
        1.0,
        1.0,
        pricing.site_discount,
        pricing.global_discount,
    );
    assert_eq!(cr_distinct.site_enabled, 1);
    assert!((cr_distinct.site_discount - 0.35).abs() < 1e-6);
    assert_eq!(cr_distinct.global_enabled, 1);
    assert!((cr_distinct.global_discount - 0.5).abs() < 1e-6);

    // 2. 源站随后关闭全站公开折扣（恢复 1.0x 刊例原价）且本账号专属拿货降为 0.62x、取消分时段计划：
    //    本站销售价自动恢复 1.0x 刊例原价，本站限价同步降为 0.62x，缓存读自动关闭独立开关跟随常规双轨
    let profile_list_price = extract_upstream_discount_profile(&json!({
        "discounts": {
            "global_discount_enabled": 0,
            "global_discount": 1.0,
            "cache_read_global_discount": 1.0,
            "effective_discount": 0.62,
            "regular_effective_discount": 0.62,
            "peak_effective_discount": 0.62,
            "cache_read_effective_discount": 0.62
        }
    }));
    let out_list = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_PAUSE,
        MARKUP_SYNC,
        0.0,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &profile_list_price,
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        true,
        &mut pricing,
    );
    assert!(out_list.model_pricing_dirty);
    assert_eq!(out_list.cost_inverted, 0);
    assert!((pricing.site_discount - 0.62).abs() < 1e-6);
    assert!((pricing.global_discount - 1.0).abs() < 1e-6);
    assert!((pricing.voucher_site_discount - 0.62).abs() < 1e-6);
    assert!(pricing.discount_schedule.is_empty());

    let cr_same = compute_price_sync_cache_read_target(
        &profile_list_price,
        1.0,
        1.0,
        pricing.site_discount,
        pricing.global_discount,
    );
    assert_eq!(cr_same.site_enabled, 0);
    assert!((cr_same.site_discount - 0.62).abs() < 1e-6);
    assert_eq!(cr_same.global_enabled, 0);
    assert!((cr_same.global_discount - 1.0).abs() < 1e-6);
}

#[test]
fn source_level_auto_price_sync_lock_and_patrol_linkage_rules() {
    // 1. 全源开启自动价格同步（source_auto_price_sync = 1）：
    //    无论新上架缺省、编辑既有加价模型还是请求误传加价/手动模式，一律强制统一锁定为 MARKUP_SYNC
    assert_eq!(
        resolve_default_publish_markup_mode(None, None, 1),
        MARKUP_SYNC
    );
    assert_eq!(
        resolve_default_publish_markup_mode(None, Some("add"), 1),
        MARKUP_SYNC
    );
    assert_eq!(
        resolve_default_publish_markup_mode(Some("mul"), Some("fixed"), 1),
        MARKUP_SYNC
    );
    assert_eq!(
        resolve_default_publish_markup_mode(Some("fixed"), None, 1),
        MARKUP_SYNC
    );

    // 2. 全源关闭自动价格同步（source_auto_price_sync = 0）：
    //    按单模型独立定价——显式传参优先，编辑缺省保留既有单模型模式，新上架缺省默认 fixed
    assert_eq!(
        resolve_default_publish_markup_mode(None, None, 0),
        MARKUP_FIXED
    );
    assert_eq!(
        resolve_default_publish_markup_mode(None, Some("add"), 0),
        MARKUP_ADD
    );
    assert_eq!(
        resolve_default_publish_markup_mode(None, Some("sync"), 0),
        MARKUP_SYNC
    );
    assert_eq!(
        resolve_default_publish_markup_mode(Some("mul"), Some("sync"), 0),
        MARKUP_MUL
    );

    // 3. 定时巡检必开联动：
    //    - 仅在「未开全源价格同步(0) + 护栏为仅预警(warn)」时允许关闭定时巡检（0）
    assert!(!requires_auto_sync_patrol(0, PRICE_GUARD_WARN));
    assert_eq!(resolve_effective_auto_sync_interval(0, 0, PRICE_GUARD_WARN), 0);
    assert_eq!(resolve_effective_auto_sync_interval(240, 0, PRICE_GUARD_WARN), 240);

    //    - 开启全源价格同步(1) 或 任一自动护栏(auto_raise / auto_raise_both / auto_pause)时必须开启巡检（0 自动保底 60 分钟）
    assert!(requires_auto_sync_patrol(1, PRICE_GUARD_WARN));
    assert_eq!(resolve_effective_auto_sync_interval(0, 1, PRICE_GUARD_WARN), 60);
    assert_eq!(resolve_effective_auto_sync_interval(30, 1, PRICE_GUARD_WARN), 30);
    for guard in [
        PRICE_GUARD_AUTO_RAISE,
        PRICE_GUARD_AUTO_RAISE_BOTH,
        PRICE_GUARD_AUTO_PAUSE,
    ] {
        assert!(requires_auto_sync_patrol(0, guard));
        assert_eq!(resolve_effective_auto_sync_interval(0, 0, guard), 60);
        assert_eq!(resolve_effective_auto_sync_interval(480, 0, guard), 480);
    }
}

#[test]
fn parse_dedicated_token_reset_response_extracts_plain_key_and_detail() {
    // 新版 POST /api/open/v1/tokens 与 POST /api/open/v1/tokens/reset 标准 ApiToken 响应：
    // token_key 为一次性明文、allowed_models 为 JSON 字符串、显式携带 token_type = "model_source"
    let payload = json!({
        "only_playground_2026": 1,
        "token_type": "model_source",
        "unavailable_reason": null,
        "token_key": "sk-newrotatedkey1234567890abcdef",
        "kid": "124895",
        "name": "TKEAPI模型源-spg01",
        "is_active": 1,
        "quota_limit": 500.0,
        "quota_used": 12.5,
        "daily_quota_limit": 100.0,
        "current_daily_quota_used": 3.2,
        "weekly_quota_limit": -1.0,
        "current_weekly_quota_used": 0.0,
        "monthly_quota_limit": -1.0,
        "current_monthly_quota_used": 0.0,
        "usage_limit": -1,
        "usage_used": 7,
        "allowed_models": "[\"gpt-4o\"]",
        "allowed_ips": "",
        "rpm_limit": 60,
        "rps_limit": 5
    });
    let (plain, info) = parse_created_or_reset_token_response(&payload, "fallback").unwrap();
    assert_eq!(plain, "sk-newrotatedkey1234567890abcdef");
    assert_eq!(info.kid.as_deref(), Some("124895"));
    assert_eq!(info.name, "TKEAPI模型源-spg01");
    assert!(info.key_masked.contains('*'));
    assert_ne!(info.key_masked, plain);
    assert_eq!(info.quota_limit, 500.0);
    assert_eq!(info.daily_quota_used, 3.2);
    assert_eq!(info.allowed_models, vec!["gpt-4o"]);
    assert!(is_verified_token_usable(&info, chrono::Utc::now()));

    // parse_remote_llm_token_detail 必须自动脱敏明文 token_key，绝不将明文泄漏给前端详情
    let detail = parse_remote_llm_token_detail(&payload, &info.key_masked, true);
    assert_eq!(detail.kid.as_deref(), Some("124895"));
    assert!(detail.key_masked.contains('*'));
    assert_ne!(detail.key_masked, plain);
    assert!(!detail.is_system_locked);
    assert!(detail.supports_manage);
    assert!(is_remote_token_detail_usable(&detail, chrono::Utc::now()));

    // 脱敏星号或空 token_key 必须拒绝，防止将掩码写坏本地密文
    let masked_bad = json!({
        "token_key": "sk-newr****cdef",
        "kid": "124895"
    });
    assert!(parse_created_or_reset_token_response(&masked_bad, "fallback").is_err());
}

#[test]
fn cross_currency_billing_rule_scaling_and_fx_inflation_stay_exact() {
    // 1. 常规 + 阶梯 + 扩展配置跨币种（1 USD = 6.80 CNY）全字段单价折算，非货币系数/阈值保持不变
    let remote = json!({
        "billing": {
            "billing_type": "tokens",
            "billing_rule": "claude",
            "prompt_rate": 3.0,
            "completion_rate": 15.0,
            "cached_rate": 0.0,
            "claude_cache_creation_rate": 3.75,
            "claude_cache_read_rate": 0.3,
            "pricing_tiers": [
                {
                    "max_prompt_tokens": 200,
                    "prompt_rate": 3.0,
                    "completion_rate": 15.0,
                    "cached_rate": 0.3,
                    "cache_write_rate": 3.75
                }
            ],
            "extended_config": {
                "claude_cache_creation_1h_rate": 6.0,
                "web_search_rate": 10.0,
                "tax_rate": 0.06,
                "service_tier_fast_multiplier": 2.0,
                "offline_discount": 0.5,
                "resolution_rates": {
                    "720p": { "without_video": 2.0, "with_video": 1.0 }
                },
                "gpt_config": {
                    "input_text": { "enabled": true, "rate": 5.0 }
                }
            }
        }
    });
    let scaled = extract_upstream_billing_fields(
        remote.get("billing").unwrap(),
        "Asia/Shanghai",
        "Asia/Shanghai",
        6.8,
    );
    assert_eq!(scaled.prompt_rate, 20.4);
    assert_eq!(scaled.completion_rate, 102.0);
    assert_eq!(scaled.claude_cache_creation_rate, 25.5);
    assert_eq!(scaled.claude_cache_read_rate, 2.04);

    let tiers_val: serde_json::Value = serde_json::from_str(&scaled.pricing_tiers).unwrap();
    assert_eq!(tiers_val[0]["max_prompt_tokens"].as_i64(), Some(200));
    assert_eq!(tiers_val[0]["prompt_rate"].as_f64(), Some(20.4));
    assert_eq!(tiers_val[0]["completion_rate"].as_f64(), Some(102.0));
    assert_eq!(tiers_val[0]["cached_rate"].as_f64(), Some(2.04));
    assert_eq!(tiers_val[0]["cache_write_rate"].as_f64(), Some(25.5));

    let ext_val: serde_json::Value = serde_json::from_str(&scaled.extended_config).unwrap();
    assert_eq!(ext_val["claude_cache_creation_1h_rate"].as_f64(), Some(40.8));
    assert_eq!(ext_val["web_search_rate"].as_f64(), Some(68.0));
    assert_eq!(ext_val["tax_rate"].as_f64(), Some(0.06));
    assert_eq!(ext_val["service_tier_fast_multiplier"].as_f64(), Some(2.0));
    assert_eq!(ext_val["offline_discount"].as_f64(), Some(0.5));
    assert_eq!(ext_val["resolution_rates"]["720p"]["without_video"].as_f64(), Some(13.6));
    assert_eq!(ext_val["gpt_config"]["input_text"]["rate"].as_f64(), Some(34.0));

    // 同口径已折算规则比对膨胀系数严格为 1.0（模型折扣回归纯 0.8x）
    assert_eq!(
        compute_upstream_billing_inflation_with_fx(&remote, Some(&scaled), None, 6.8),
        Some(1.0)
    );

    // 若本地挂的是未折算 USD 规则（prompt_rate = 3.0），自动检出 6.8x 膨胀系数兜底防亏
    let unscaled = extract_upstream_billing_fields(
        remote.get("billing").unwrap(),
        "Asia/Shanghai",
        "Asia/Shanghai",
        1.0,
    );
    let inf_unscaled =
        compute_upstream_billing_inflation_with_fx(&remote, Some(&unscaled), None, 6.8).unwrap();
    assert!((inf_unscaled - 6.8).abs() < 1e-6);

    // fal_ref_video 缺省 ref_token_rate_per_1k = 0.02 跨币种自动落盘折算值防少收
    let fal_remote = json!({
        "billing": {
            "billing_type": "duration",
            "billing_rule": "fal_ref_video",
            "duration_rate": 0.1,
            "extended_config": { "free_ref_tokens": 4096 }
        }
    });
    let fal_scaled = extract_upstream_billing_fields(
        fal_remote.get("billing").unwrap(),
        "Asia/Shanghai",
        "Asia/Shanghai",
        6.8,
    );
    let fal_ext: serde_json::Value = serde_json::from_str(&fal_scaled.extended_config).unwrap();
    assert_eq!(fal_scaled.duration_rate, 0.68);
    assert_eq!(fal_ext["free_ref_tokens"].as_i64(), Some(4096));
    assert_eq!(
        fal_ext["ref_token_rate_per_1k"].as_f64(),
        Some(scale_billing_price(0.02, 6.8))
    );
    assert_eq!(
        compute_upstream_billing_inflation_with_fx(&fal_remote, Some(&fal_scaled), None, 6.8),
        Some(1.0)
    );
}

#[test]
fn legacy_fx_discount_normalization_preserves_exact_effective_price() {
    // 历史跨币种模型：旧计费规则为 USD 原值 3.0，旧模型倍率为 5.44x（0.8 * 6.8），手工活动时段为 4.76x（0.7 * 6.8）
    let mut pricing = LocalPricingRow {
        site_discount: 5.44,
        site_discount_enabled: 1,
        global_discount: 6.8,
        global_discount_enabled: 1,
        voucher_site_discount: 5.44,
        voucher_site_discount_enabled: 1,
        discount_schedule: json!({
            "enabled": true,
            "slots": [
                { "all_day": false, "start": "00:00", "end": "08:00", "days": [1,2,3,4,5,6,7], "site_discount": 4.76, "global_discount": 5.44 }
            ]
        })
        .to_string(),
    };
    let mut markup_val = 0.68;
    let mut cr_site = 3.4;
    let mut cr_global = 4.08;
    let mut cr_voucher = 1.0;

    let changed = normalize_legacy_fx_discounts(
        6.8,
        &mut pricing,
        MARKUP_ADD,
        &mut markup_val,
        &mut cr_site,
        1,
        &mut cr_global,
        1,
        &mut cr_voucher,
        0, // 未启用且为缺省 1.0 的卡券读缓限价，不应被除小
    );
    assert!(changed);
    assert!((pricing.site_discount - 0.8).abs() < 1e-6);
    assert!((pricing.global_discount - 1.0).abs() < 1e-6);
    assert!((pricing.voucher_site_discount - 0.8).abs() < 1e-6);
    assert!((markup_val - 0.1).abs() < 1e-6);
    assert!((cr_site - 0.5).abs() < 1e-6);
    assert!((cr_global - 0.6).abs() < 1e-6);
    assert!((cr_voucher - 1.0).abs() < 1e-6);

    // 若某未启用开关残留旧跨币种放大值（如 > 1.0 的 6.8），迁移时同步归位至 1.0 防日后开启冒出旧汇率倍数
    let mut dormant_stale = 6.8;
    let mut dummy_pricing = pricing.clone();
    dummy_pricing.global_discount_enabled = 0;
    dummy_pricing.global_discount = 6.8;
    let mut zero_markup = 0.0;
    let mut cr_s = 1.0;
    let mut cr_g = 1.0;
    normalize_legacy_fx_discounts(
        6.8,
        &mut dummy_pricing,
        MARKUP_ADD,
        &mut zero_markup,
        &mut cr_s,
        0,
        &mut cr_g,
        0,
        &mut dormant_stale,
        0,
    );
    assert!((dummy_pricing.global_discount - 1.0).abs() < 1e-6);
    assert!((dormant_stale - 1.0).abs() < 1e-6);

    let sched: serde_json::Value = serde_json::from_str(&pricing.discount_schedule).unwrap();
    assert_eq!(sched["slots"][0]["site_discount"].as_f64(), Some(0.7));
    assert_eq!(sched["slots"][0]["global_discount"].as_f64(), Some(0.8));
}

#[test]
fn per_binding_auto_sync_override_and_exception_off_rules() {
    use super::types::{BINDING_AUTO_SYNC_FOLLOW_SOURCE, BINDING_AUTO_SYNC_OFF};
    use chrono::{Duration, TimeZone, Utc};

    // 1. normalize_binding_auto_sync_minutes: 负数统一归一为 -1（跟随源站），0 为单模型例外关闭，正数钳制在 1..=1440
    assert_eq!(
        normalize_binding_auto_sync_minutes(-99),
        BINDING_AUTO_SYNC_FOLLOW_SOURCE
    );
    assert_eq!(
        normalize_binding_auto_sync_minutes(-1),
        BINDING_AUTO_SYNC_FOLLOW_SOURCE
    );
    assert_eq!(
        normalize_binding_auto_sync_minutes(0),
        BINDING_AUTO_SYNC_OFF
    );
    assert_eq!(normalize_binding_auto_sync_minutes(30), 30);
    assert_eq!(normalize_binding_auto_sync_minutes(9999), 1440);

    // 2. resolve_binding_effective_sync_minutes:
    // - 单模型设为 0（例外关闭）时，即使源站全局巡检为 60 分钟，单模型生效同步间隔仍恒为 0（不自动同步）
    assert_eq!(resolve_binding_effective_sync_minutes(0, 60), 0);
    // - 单模型设为 -1（跟随源站）时，继承源站全局巡检频率（60 或 0）
    assert_eq!(resolve_binding_effective_sync_minutes(-1, 60), 60);
    assert_eq!(resolve_binding_effective_sync_minutes(-1, 0), 0);
    // - 单模型设为独立周期（如 30 分钟 / 240 分钟）时，覆盖源站全局周期（含源站未开全局巡检 0 的场景）
    assert_eq!(resolve_binding_effective_sync_minutes(30, 60), 30);
    assert_eq!(resolve_binding_effective_sync_minutes(240, 60), 240);
    assert_eq!(resolve_binding_effective_sync_minutes(30, 0), 30);

    // 3. is_binding_auto_sync_due: 到期窗口与 20 秒防漏拍抖动裕度校验
    let t0 = Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap();
    // 例外关闭（0）即使从未同步也绝不在后台巡检触发自动调价
    assert!(!is_binding_auto_sync_due(0, 60, None, t0));
    assert!(!is_binding_auto_sync_due(
        0,
        60,
        Some(t0 - Duration::hours(5)),
        t0
    ));
    // 跟随未开启巡检的源站（-1 + source=0）不触发自动巡检
    assert!(!is_binding_auto_sync_due(-1, 0, None, t0));
    // 有效周期 > 0 且尚无 last_price_synced_at 时立即到期
    assert!(is_binding_auto_sync_due(-1, 60, None, t0));
    assert!(is_binding_auto_sync_due(30, 0, None, t0));
    // 独立 240 分钟周期：源站每 60 分钟唤醒一次时，仅满 240m（含 20s 裕度）才同步该模型
    assert!(!is_binding_auto_sync_due(
        240,
        60,
        Some(t0 - Duration::minutes(60)),
        t0
    ));
    assert!(!is_binding_auto_sync_due(
        240,
        60,
        Some(t0 - Duration::seconds(240 * 60 - 21)),
        t0
    ));
    assert!(is_binding_auto_sync_due(
        240,
        60,
        Some(t0 - Duration::seconds(240 * 60 - 20)),
        t0
    ));
}

#[test]
fn shared_multi_source_pricing_step_prevents_drop_ping_pong_while_allowing_raise() {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let wd = now.weekday();

    let low_cost_profile = extract_upstream_discount_profile(&json!({
        "discounts": {
            "global_discount_enabled": 1,
            "global_discount": 0.7,
            "base_global_discount": 0.7,
            "effective_discount": 0.5,
            "regular_effective_discount": 0.5,
            "peak_effective_discount": 0.5,
            "site_timezone": "Asia/Shanghai",
            "discount_schedule": r#"{"enabled":true,"slots":[{"all_day":false,"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.6}]}"#,
            "effective_discount_schedule": r#"{"enabled":true,"timezone":"Asia/Shanghai","slots":[{"all_day":false,"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.4}]}"#
        }
    }));

    // 1. 多源共享且高成本源已把底价/售价抬到 0.80x：低成本「价格同步」源在 allow_price_drop = false 时绝不往下拉低定价或覆写排期
    let mut shared_sync_pricing = LocalPricingRow {
        site_discount: 0.8,
        site_discount_enabled: 1,
        global_discount: 0.8,
        global_discount_enabled: 1,
        discount_schedule: String::new(),
        voucher_site_discount: 0.8,
        voucher_site_discount_enabled: 1,
    };
    let out_low_sync = reconcile_binding_pricing_step(
        PRICE_GUARD_WARN,
        MARKUP_SYNC,
        0.0,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &low_cost_profile,
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        false,
        &mut shared_sync_pricing,
    );
    assert!(!out_low_sync.model_pricing_dirty);
    assert_eq!(out_low_sync.cost_inverted, 0);
    assert!((shared_sync_pricing.site_discount - 0.8).abs() < 1e-6);
    assert!((shared_sync_pricing.global_discount - 0.8).abs() < 1e-6);
    assert!((shared_sync_pricing.voucher_site_discount - 0.8).abs() < 1e-6);
    assert!(shared_sync_pricing.discount_schedule.is_empty());

    // 2. 低成本公式加价（+0.10 => 0.60x）源在 allow_price_drop = false 时同样不向下压低共享底价
    let mut shared_add_pricing = shared_sync_pricing.clone();
    let out_low_add = reconcile_binding_pricing_step(
        PRICE_GUARD_AUTO_RAISE_BOTH,
        MARKUP_ADD,
        0.1,
        AUTO_RAISE_BOTH_INHERIT,
        false,
        1,
        0,
        &low_cost_profile,
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        false,
        &mut shared_add_pricing,
    );
    assert!(!out_low_add.model_pricing_dirty);
    assert_eq!(out_low_add.cost_inverted, 0);
    assert!((shared_add_pricing.site_discount - 0.8).abs() < 1e-6);
    assert!((shared_add_pricing.global_discount - 0.8).abs() < 1e-6);

    // 3. 任意共享源成本涨到 0.90x 产生倒挂时，allow_price_drop = false 仍正常向上抬升底价、公开价与卡券底价保本防亏
    let high_cost_profile = extract_upstream_discount_profile(&json!({
        "discounts": {
            "global_discount_enabled": 1,
            "global_discount": 0.95,
            "base_global_discount": 0.95,
            "effective_discount": 0.9,
            "regular_effective_discount": 0.9,
            "peak_effective_discount": 0.9
        }
    }));
    let out_high_sync = reconcile_binding_pricing_step(
        PRICE_GUARD_WARN,
        MARKUP_SYNC,
        0.0,
        AUTO_RAISE_BOTH_INHERIT,
        true,
        1,
        0,
        &high_cost_profile,
        Some(1.0),
        1.0,
        "Asia/Shanghai",
        now,
        wd,
        false,
        &mut shared_sync_pricing,
    );
    assert!(out_high_sync.model_pricing_dirty);
    assert_eq!(out_high_sync.cost_inverted, 0);
    assert!((shared_sync_pricing.site_discount - 0.9).abs() < 1e-6);
    assert!((shared_sync_pricing.global_discount - 0.95).abs() < 1e-6);
    assert!((shared_sync_pricing.voucher_site_discount - 0.9).abs() < 1e-6);
}

#[test]
fn mirror_pricing_and_interval_normalization() {
    use super::mirror::{
        clamp_mirror_sync_interval, normalize_mirror_markup_value, normalize_mirror_pricing_mode,
    };

    assert_eq!(normalize_mirror_pricing_mode(None), "sync");
    assert_eq!(normalize_mirror_pricing_mode(Some("SYNC")), "sync");
    assert_eq!(normalize_mirror_pricing_mode(Some("add")), "add");
    assert_eq!(normalize_mirror_pricing_mode(Some("mul")), "mul");
    assert_eq!(normalize_mirror_pricing_mode(Some("unknown")), "sync");

    assert_eq!(normalize_mirror_markup_value("sync", 1.5), 0.0);
    assert_eq!(normalize_mirror_markup_value("add", 0.123456), 0.1235);
    assert_eq!(normalize_mirror_markup_value("add", -0.5), 0.0);
    assert_eq!(normalize_mirror_markup_value("mul", 0.0), 1.0);
    assert_eq!(normalize_mirror_markup_value("mul", -2.0), 1.0);
    assert_eq!(normalize_mirror_markup_value("mul", 1.15), 1.15);

    assert_eq!(clamp_mirror_sync_interval(0), 30);
    assert_eq!(clamp_mirror_sync_interval(-10), 30);
    assert_eq!(clamp_mirror_sync_interval(2), 5);
    assert_eq!(clamp_mirror_sync_interval(15), 15);
    assert_eq!(clamp_mirror_sync_interval(9999), 1440);
}

#[test]
fn mirror_excluded_mids_merge_and_deduplicate() {
    use super::mirror::{merge_mirror_excluded_mids, parse_mirror_excluded_mids};

    let init = parse_mirror_excluded_mids(r#"["301001", " 301002 ", "301001", ""]"#);
    assert_eq!(init, vec!["301001".to_string(), "301002".to_string()]);

    let added = merge_mirror_excluded_mids(
        &init,
        &[" 301003 ".into(), "301001".into(), "".into()],
        true,
    );
    assert_eq!(
        added,
        vec![
            "301001".to_string(),
            "301002".to_string(),
            "301003".to_string()
        ]
    );

    let removed = merge_mirror_excluded_mids(&added, &["301002".into(), "999999".into()], false);
    assert_eq!(removed, vec!["301001".to_string(), "301003".to_string()]);
}

#[test]
fn mirror_empty_and_steep_drop_guard_decisions() {
    use super::mirror::should_trigger_empty_drop_guard;

    // 1. 当前在架 > 0，上游返回 0 -> 强制拦截
    assert!(should_trigger_empty_drop_guard(15, 0, false).is_some());
    assert!(should_trigger_empty_drop_guard(1, 0, false).is_some());

    // 2. 当前在架 >= 10 且上游骤降超 80%（100 -> 15）-> 拦截
    assert!(should_trigger_empty_drop_guard(100, 15, false).is_some());
    assert!(should_trigger_empty_drop_guard(10, 1, false).is_some());

    // 3. 正常部分下架（100 -> 80，20 -> 12，小站点 5 -> 1）-> 正常放行
    assert!(should_trigger_empty_drop_guard(100, 80, false).is_none());
    assert!(should_trigger_empty_drop_guard(20, 12, false).is_none());
    assert!(should_trigger_empty_drop_guard(5, 1, false).is_none());

    // 4. 首次同步当前在架 0 -> 放行；显式 force_allow_empty -> 放行
    assert!(should_trigger_empty_drop_guard(0, 0, false).is_none());
    assert!(should_trigger_empty_drop_guard(100, 0, true).is_none());
    assert!(should_trigger_empty_drop_guard(100, 5, true).is_none());
}

#[test]
fn mirror_sort_order_and_backup_snapshot_roundtrip() {
    use super::mirror::{parse_mirror_backup, resolve_mirror_model_sort_order};
    use super::types::MirrorBackupSnapshot;

    let with_sort = json!({ "mid": "301", "sort_order": 88 });
    let legacy = json!({ "mid": "302" });
    assert_eq!(resolve_mirror_model_sort_order(&with_sort, 0, 50), 88);
    assert_eq!(resolve_mirror_model_sort_order(&legacy, 0, 50), 500);
    assert_eq!(resolve_mirror_model_sort_order(&legacy, 49, 50), 10);

    let snap = MirrorBackupSnapshot {
        unlisted_local_model_ids: vec![1, 2, 3],
        disabled_other_source_ids: vec![10],
        disabled_other_binding_ids: Some(vec![100, 101]),
        disabled_manual_channel_ids: vec![20, 21],
    };
    let raw = serde_json::to_string(&snap).unwrap();
    let decoded = parse_mirror_backup(&raw);
    assert_eq!(decoded, snap);
    assert!(!decoded.is_empty());
    let summary = decoded.summary();
    assert_eq!(summary.unlisted_local_models, 3);
    assert_eq!(summary.disabled_other_sources, 1);
    assert_eq!(summary.disabled_manual_channels, 2);

    // 旧版快照缺字段 -> None（回退全量恢复）；新版显式 [] -> Some([])（不误复活其他源手动停用绑定）
    let legacy_snap = parse_mirror_backup(
        r#"{"unlisted_local_model_ids":[1,2],"disabled_other_source_ids":[10],"disabled_manual_channel_ids":[20]}"#,
    );
    assert_eq!(legacy_snap.unlisted_local_model_ids, vec![1, 2]);
    assert_eq!(legacy_snap.disabled_other_source_ids, vec![10]);
    assert_eq!(legacy_snap.disabled_other_binding_ids, None);
    assert_eq!(legacy_snap.disabled_manual_channel_ids, vec![20]);

    let empty_bindings_snap = parse_mirror_backup(
        r#"{"unlisted_local_model_ids":[],"disabled_other_source_ids":[10],"disabled_other_binding_ids":[],"disabled_manual_channel_ids":[]}"#,
    );
    assert_eq!(empty_bindings_snap.disabled_other_binding_ids, Some(vec![]));
}

#[test]
fn copy_to_local_helpers_validate_mode_fx_and_forward_rules() {
    use super::publish::{
        is_auto_fx_unresolved, match_local_forward_rule_ids_from_upstream, normalize_copy_mode,
    };

    assert_eq!(normalize_copy_mode("full"), Some("full"));
    assert_eq!(normalize_copy_mode("  MODEL_ONLY "), Some("model_only"));
    assert_eq!(normalize_copy_mode("Billing_Only"), Some("billing_only"));
    assert_eq!(normalize_copy_mode("invalid"), None);
    assert_eq!(normalize_copy_mode(""), None);

    // 跨币种自动汇率缺失且仍停留在兜底 1.0 时阻止复制；同币种/手动汇率/已拿到实时汇率均放行
    assert!(is_auto_fx_unresolved(false, "auto", None, 1.0));
    assert!(!is_auto_fx_unresolved(true, "auto", None, 1.0));
    assert!(!is_auto_fx_unresolved(false, "manual", None, 1.0));
    assert!(!is_auto_fx_unresolved(false, "auto", Some(7.2), 7.2));
    assert!(!is_auto_fx_unresolved(false, "auto", None, 7.1));

    // 自动匹配转发规则：eid 优先、名称兜底、跳过 tkeapi 直通规则、去重保序
    let local_rules = vec![
        (10_i64, "tkeapi_pass".to_string(), "TKEAPI 模型源直通".to_string(), "tkeapi".to_string()),
        (20_i64, "openai_chat".to_string(), "OpenAI Chat".to_string(), "openai".to_string()),
        (30_i64, "".to_string(), "Gemini Native".to_string(), "gemini".to_string()),
    ];
    let remote_rules = vec![
        json!({ "eid": "tkeapi_pass", "name": "TKEAPI 模型源直通" }),
        json!({ "eid": "OPENAI_CHAT", "name": "Different Name" }),
        json!({ "eid": "", "name": "Gemini Native" }),
        json!({ "eid": "openai_chat", "name": "OpenAI Chat" }),
        json!({ "eid": "missing", "name": "Unknown" }),
    ];
    assert_eq!(
        match_local_forward_rule_ids_from_upstream(&remote_rules, &local_rules),
        vec![20_i64, 30_i64]
    );

    // 独立复制的 6xxxx 计费规则 PID 不被模型源判定为托管规则（不受巡检覆写或解绑清理影响）
    assert!(!is_source_owned_billing_pid("K0", "61234", 0));
    assert!(is_source_owned_billing_pid("K0", "K0-61234", 0));
}
