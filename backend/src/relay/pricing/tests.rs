/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::models::BillingRule;
use crate::relay::usage_extractor::{ExtractedFeatures, UsageTokens};

#[test]
fn test_seedance2_mini_resolution_pricing_must_not_be_zero() {
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 74114, "name": "Seedance2.0mini官方计费", "billing_type": "tokens",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "seedance2.0",
        "pricing_tiers": "[]",
        "extended_config": r#"{"resolution_rates":{"480p":{"with_video":14,"without_video":23},"720p":{"with_video":14,"without_video":23}}}"#,
        "is_active": 1, "is_system": 1, "pid": "74114", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let u = UsageTokens {
        prompt: 0,
        completion: 42667,
        total: 42667,
        has_total_tokens: true,
        ..Default::default()
    };
    let feat = ExtractedFeatures {
        resolution: Some("720p".to_string()),
        has_video: false,
        ..Default::default()
    };
    let (cost, detail) = compute_cost_raw(None, Some(&rule), &u, 0.82, &feat);

    // 0输入*23 + 42667输出*23 = 981341 / 1_000_000 * 0.82 = 0.804700
    assert!(cost > 0.0, "Cost must not be zero! got {}", cost);
    assert!((cost - 0.804700).abs() < 1e-4, "Expected ~0.8047, got {}", cost);
    assert!(
        detail.contains("Seedance2规则(720p|无视频|基本单价:23)"),
        "Detail should mention Seedance2 rule, got: {}",
        detail
    );

    // 验证当未配置 720p（如仅开启 480p 与 1080p）且缺省分辨率时，自动兜底最高单价档位，绝不出现 0 元漏扣
    let rule_no_720p = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 74199, "name": "Seedance2自定义无720p", "billing_type": "tokens",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "seedance2.0",
        "pricing_tiers": "[]",
        "extended_config": r#"{"resolution_rates":{"480p":{"with_video":28,"without_video":46},"1080p":{"with_video":31,"without_video":51}},"web_search_rate":10.0}"#,
        "is_active": 1, "is_system": 0, "pid": "74199", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();
    let req_with_video_urls = serde_json::json!({
        "model": "doubao-seedance-2-0",
        "prompt": "重构镜头 --rs 1080P",
        "video_urls": ["https://example.com/ref.mp4"]
    });
    let extracted = crate::relay::usage_extractor::extract_request_features(&req_with_video_urls);
    assert!(extracted.has_video, "video_urls should mark has_video=true");
    assert_eq!(extracted.resolution.as_deref(), Some("1080p"));

    let u_ws = UsageTokens {
        prompt: 0,
        completion: 100_000,
        total: 100_000,
        has_total_tokens: true,
        web_search: 1,
        ..Default::default()
    };
    let feat_default_res = ExtractedFeatures {
        resolution: None,
        has_video: true,
        ..Default::default()
    };
    let (cost_fb, detail_fb) = compute_cost_raw(None, Some(&rule_no_720p), &u_ws, 1.0, &feat_default_res);
    // 100_000 * 31 / 1M (=3.1) + 1 * 10 / 1000 (=0.01) = 3.11
    assert!((cost_fb - 3.11).abs() < 1e-6, "Expected 3.11, got {}", cost_fb);
    assert!(
        detail_fb.contains("Seedance2规则(1080p|含视频|基本单价:31)"),
        "Detail should reflect fallback 1080p tier, got: {}",
        detail_fb
    );
    assert!(
        detail_fb.contains("联网搜索: 1次*10¤/千次"),
        "Detail should include web_search surcharge, got: {}",
        detail_fb
    );
}

#[test]
fn test_seedance1_5_and_seedance1_flex_pricing() {
    let rule_1_5 = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 74115, "name": "Seedance1.5Pro", "billing_type": "tokens",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "seedance1.5pro",
        "pricing_tiers": "[]",
        "extended_config": r#"{"base_rate":50.0,"audio_rate":80.0,"offline_discount":0.6}"#,
        "is_active": 1, "is_system": 1, "pid": "74115", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let u = UsageTokens { prompt: 1000, completion: 2000, ..Default::default() };
    let feat = ExtractedFeatures { has_audio: false, service_tier: Some("flex".into()), ..Default::default() };
    let (cost, detail) = compute_cost_raw(None, Some(&rule_1_5), &u, 1.0, &feat);
    // base_rate 50 * flex 0.6 = 30.0 -> (1000*30 + 2000*30)/1M = 0.09
    assert!((cost - 0.09).abs() < 1e-6);
    assert!(detail.contains("Seedance1.5规则(无语音单价:50) [离线推理 x0.6]"));
}

#[test]
fn test_kling_video_resolution_billing_modes() {
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 1, "name": "kling", "billing_type": "duration",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.2, "billing_rule": "kling_video",
        "pricing_tiers": "[]",
        "extended_config": r#"{"mode_multipliers":{"std":1.0,"pro":1.5,"4k":2.5}}"#,
        "is_active": 1, "is_system": 0, "pid": "p", "pricing_type": "duration",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let cases = [
        ("480p", 1.0),
        ("480P", 1.0),
        ("720p", 1.0),
        ("1080P", 1.5),
        ("4K", 2.5),
        ("", 1.0),
    ];
    for (res, expected) in cases {
        let feat = ExtractedFeatures {
            duration_seconds: Some(5.0),
            resolution: (!res.is_empty()).then(|| res.to_string()),
            ..Default::default()
        };
        let (cost, _) = compute_cost_raw(None, Some(&rule), &UsageTokens::default(), 1.0, &feat);
        assert!((cost - expected).abs() < 1e-6, "Failed for res: {}", res);
    }
}

#[test]
fn test_kling_video_price_table_480p_maps_to_std() {
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 1, "name": "kling_official", "billing_type": "duration",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "kling_video",
        "pricing_tiers": "[]",
        "extended_config": r#"{"price_table":{"std|off|no":0.2,"pro|off|no":0.4}}"#,
        "is_active": 1, "is_system": 0, "pid": "p", "pricing_type": "duration",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    // 480p 映射为 std，命中 std|off|no (单价 0.2)，时长 5 秒 => 1.0 元
    let feat = ExtractedFeatures {
        duration_seconds: Some(5.0),
        resolution: Some("480p".to_string()),
        sound: Some("off".to_string()),
        has_video: false,
        ..Default::default()
    };
    let (cost, detail) = compute_cost_raw(None, Some(&rule), &UsageTokens::default(), 1.0, &feat);
    assert!((cost - 1.0).abs() < 1e-6, "Expected cost 1.0, got {}", cost);
    assert!(
        detail.contains("可灵视频查表(标准|无声|无视频 单价:0.2)"),
        "Detail mismatch: {}",
        detail
    );
}

#[test]
fn test_standard_token_billing_hunyuan_total_tokens() {
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 2, "name": "hunyuan_rule", "billing_type": "tokens",
        "prompt_rate": 1.0, "completion_rate": 2.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "standard",
        "pricing_tiers": "[]", "extended_config": "{}",
        "is_active": 1, "is_system": 0, "pid": "p2", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let u = UsageTokens {
        prompt: 0,
        completion: 15000,
        total: 15000,
        has_total_tokens: true,
        ..Default::default()
    };
    let feat = ExtractedFeatures::default();
    let (cost, detail) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat);
    // (0输入*1 + 15000输出*2)/1M = 0.03
    assert!((cost - 0.03).abs() < 1e-6);
    assert!(detail.contains("0输入*1 + 15000输出*2"));
}

#[test]
fn test_no_rule_default_cost() {
    let u = UsageTokens {
        prompt: 500_000,
        completion: 500_000,
        ..Default::default()
    };
    let feat = ExtractedFeatures::default();
    let (cost, detail) = compute_cost_raw(None, None, &u, 1.0, &feat);
    assert!((cost - 1.0).abs() < 1e-6);
    assert!(detail.contains("无规则默认计费"));
}

#[test]
fn test_seedance2_tier_shared_by_price_and_discount() {
    use crate::relay::pricing::tokens::seedance2_rate_tier;
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 74200, "name": "Seedance2分档", "billing_type": "tokens",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "seedance2.0",
        "pricing_tiers": "[]",
        "extended_config": r#"{"resolution_rates":{"480p":{"with_video":28,"without_video":46},"720p":{"with_video":28,"without_video":46},"1080p":{"with_video":31,"without_video":51}}}"#,
        "is_active": 1, "is_system": 0, "pid": "74200", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();
    let u = UsageTokens {
        prompt: 0,
        completion: 1_000_000,
        total: 1_000_000,
        has_total_tokens: true,
        ..Default::default()
    };

    // 视频 size=1920x1080 被通用提取判成图片档 2k：Seedance 2 按像素面积换算为 1080p，不回落 720p 低价档
    let req = serde_json::json!({ "model": "doubao-seedance-2-0", "size": "1920x1080" });
    let feat = crate::relay::usage_extractor::extract_request_features(&req);
    assert_eq!(feat.resolution.as_deref(), Some("2k"));
    let (cost, detail) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat);
    assert!((cost - 51.0).abs() < 1e-6, "Expected 1080p tier 51, got {} ({})", cost, detail);
    assert_eq!(
        seedance2_rate_tier(&rule, feat.resolution.as_deref(), feat.size.as_deref(), false).as_deref(),
        Some("1080p")
    );
    // 1:1 方形 960x960 与 1280x720 同面积，归 720p
    let sq = ExtractedFeatures {
        resolution: Some("1k".into()),
        size: Some("960x960".into()),
        ..Default::default()
    };
    assert_eq!(
        seedance2_rate_tier(&rule, sq.resolution.as_deref(), sq.size.as_deref(), false).as_deref(),
        Some("720p")
    );

    // 显式但未配置/无法识别的分辨率取最高单价档，折扣档位与之一致
    let odd = ExtractedFeatures {
        resolution: Some("1440p".into()),
        ..Default::default()
    };
    let (cost_odd, _) = compute_cost_raw(None, Some(&rule), &u, 1.0, &odd);
    assert!((cost_odd - 51.0).abs() < 1e-6, "Expected max tier 51, got {}", cost_odd);
    assert_eq!(
        seedance2_rate_tier(&rule, odd.resolution.as_deref(), None, false).as_deref(),
        Some("1080p")
    );

    // 缺省分辨率按上游默认 720p；数字 1080 规范化为 1080p
    assert_eq!(seedance2_rate_tier(&rule, None, None, false).as_deref(), Some("720p"));
    assert_eq!(seedance2_rate_tier(&rule, Some("1080"), None, true).as_deref(), Some("1080p"));

    // 非 Seedance 2 规则不参与分辨率限时折扣
    let mut other = rule.clone();
    other.billing_rule = "standard".into();
    assert_eq!(seedance2_rate_tier(&other, Some("720p"), None, false), None);
}

#[test]
fn test_kimi_chat_ttl_5m_and_1h_pricing() {
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 99901, "name": "Kimi-k3.1-pro官方计费", "billing_type": "tokens",
        "prompt_rate": 13.0, "completion_rate": 68.0, "cached_rate": 1.3,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "kimi_chat",
        "pricing_tiers": "[]",
        "extended_config": r#"{"cache_write_rate":13.0,"cache_write_1h_rate":26.0}"#,
        "is_active": 1, "is_system": 1, "pid": "99901", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let u = UsageTokens {
        prompt: 10000,
        completion: 1000,
        total: 11000,
        has_total_tokens: true,
        cached: 6000,     // 6K 命中读取
        cache_write: 2000, // 2K 缓存写入
        ..Default::default()
    };
    // 剩余未缓存输入 = 10000 - 6000 - 2000 = 2000

    // 1. 测试 5 分钟 (默认)
    let feat_5m = ExtractedFeatures {
        cache_ttl: None, // 缺省默认为 5m
        ..Default::default()
    };
    let (cost_5m, detail_5m) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_5m);
    // 2000*13 + 1000*68 + 6000*1.3 + 2000*13 = 26000 + 68000 + 7800 + 26000 = 127800 / 1M = 0.1278
    assert!((cost_5m - 0.1278).abs() < 1e-6, "Expected 0.1278, got {}", cost_5m);
    assert!(detail_5m.contains("Token 缓存(5m写)"), "Detail mismatch: {}", detail_5m);
    assert!(detail_5m.contains("2000缓存写*13"), "Detail mismatch: {}", detail_5m);

    // 2. 测试 1 小时 (ttl = "1h")
    let feat_1h = ExtractedFeatures {
        cache_ttl: Some("1h".to_string()),
        ..Default::default()
    };
    let (cost_1h, detail_1h) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_1h);
    // 2000*13 + 1000*68 + 6000*1.3 + 2000*26 = 26000 + 68000 + 7800 + 52000 = 153800 / 1M = 0.1538
    assert!((cost_1h - 0.1538).abs() < 1e-6, "Expected 0.1538, got {}", cost_1h);
    assert!(detail_1h.contains("Token 缓存(1h写)"), "Detail mismatch: {}", detail_1h);
    assert!(detail_1h.contains("2000缓存写(1h)*26"), "Detail mismatch: {}", detail_1h);
}

#[test]
fn test_kimi_chat_defaults_and_zero_loss_guarantee() {
    // 验证在未显式配置缓存读写单价(<=0)时，系统统一回退按输入单价计费，绝不0计费或平台亏损
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 99902, "name": "Kimi-缺省配置测试", "billing_type": "tokens",
        "prompt_rate": 10.0, "completion_rate": 20.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "kimi_chat",
        "pricing_tiers": "[]",
        "extended_config": "{}",
        "is_active": 1, "is_system": 1, "pid": "99902", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let u = UsageTokens {
        prompt: 10000,
        completion: 1000,
        total: 11000,
        has_total_tokens: true,
        cached: 5000,
        cache_write: 3000,
        ..Default::default()
    };
    // 剩余未缓存输入 = 2000；读缓与写缓未填均回退输入价 10.0 => (2000*10 + 1000*20 + 5000*10 + 3000*10)/1M = 0.12
    let (cost_5m, _) = compute_cost_raw(None, Some(&rule), &u, 1.0, &ExtractedFeatures::default());
    assert!((cost_5m - 0.12).abs() < 1e-6, "Expected 0.12, got {}", cost_5m);

    let feat_1h = ExtractedFeatures {
        cache_ttl: Some("1h".into()),
        ..Default::default()
    };
    let (cost_1h, _) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_1h);
    assert!((cost_1h - 0.12).abs() < 1e-6, "Expected 0.12, got {}", cost_1h);
}

#[test]
fn test_standard_billing_isolation_from_cache_ttl() {
    // 验证普通的 standard 计费模型（如 DeepSeek-V3/GPT-4o）绝对不受 cache_ttl 参数干扰，费用 100% 一致
    let standard_rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 99903, "name": "标准GPT-4o计费", "billing_type": "tokens",
        "prompt_rate": 15.0, "completion_rate": 60.0, "cached_rate": 7.5,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "standard",
        "pricing_tiers": "[]",
        "extended_config": "{}",
        "is_active": 1, "is_system": 1, "pid": "99903", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let u = UsageTokens {
        prompt: 10000,
        completion: 2000,
        total: 12000,
        has_total_tokens: true,
        cached: 4000,
        ..Default::default()
    };

    // 无 TTL
    let feat_none = ExtractedFeatures::default();
    let (cost_none, detail_none) = compute_cost_raw(None, Some(&standard_rule), &u, 1.0, &feat_none);

    // 带有 1h TTL
    let feat_1h = ExtractedFeatures {
        cache_ttl: Some("1h".into()),
        ..Default::default()
    };
    let (cost_1h, detail_1h) = compute_cost_raw(None, Some(&standard_rule), &u, 1.0, &feat_1h);

    // 带有 5m TTL
    let feat_5m = ExtractedFeatures {
        cache_ttl: Some("5m".into()),
        ..Default::default()
    };
    let (cost_5m, detail_5m) = compute_cost_raw(None, Some(&standard_rule), &u, 1.0, &feat_5m);

    // 严格断言：三者费用与明细必须 100% 绝对相同，证明零交叉污染与零副作用
    assert_eq!(cost_none, cost_1h);
    assert_eq!(cost_none, cost_5m);
    assert_eq!(detail_none, detail_1h);
    assert_eq!(detail_none, detail_5m);
}

#[test]
fn test_kling4_video_all_scenarios_and_dynamic_resolution() {
    // 验证可灵 4.0 动态分辨率与时长阶梯算法
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 99904, "name": "可灵4.0视频测试", "billing_type": "duration",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 1.0, "billing_rule": "kling4_video",
        "pricing_tiers": "[]",
        "extended_config": serde_json::json!({
            "resolution_rates": {
                "720p": { "no_input": 1.0, "with_input": 0.6 },
                "1080p": { "no_input": 1.5, "with_input": 0.9, "hdr_rate": 0.3 },
                "4k": { "no_input": 2.5, "with_input": 1.5, "hdr_rate": 0.5 }
            }
        }).to_string(),
        "is_active": 1, "is_system": 1, "pid": "99904", "pricing_type": "duration",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let u = UsageTokens::default();

    // 场景 1：720p 无输入视频，输出 5s -> 费用 = 5 * 1.0 = 5.0
    let feat_no_in = ExtractedFeatures {
        resolution: Some("720p".into()),
        duration_seconds: Some(5.0),
        video_ref_seconds: None,
        has_video: false,
        ..Default::default()
    };
    let (cost_1, desc_1) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_no_in);
    assert!((cost_1 - 5.0).abs() < 1e-6, "Expected 5.0, got {}", cost_1);
    assert!(desc_1.contains("720p") && desc_1.contains("无视") && desc_1.contains("5秒 * 1单价"));

    // 场景 2：720p 有输入视频且入 <= 出 (输入 3s, 输出 5s) -> 计费时长 5*2=10s, 单价 0.6, 费用 = 6.0
    let feat_in_le_out = ExtractedFeatures {
        resolution: Some("720p".into()),
        duration_seconds: Some(5.0),
        video_ref_seconds: Some(3.0),
        has_video: true,
        ..Default::default()
    };
    let (cost_2, desc_2) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_in_le_out);
    assert!((cost_2 - 6.0).abs() < 1e-6, "Expected 6.0, got {}", cost_2);
    assert!(desc_2.contains("入<=出") && desc_2.contains("10秒 * 0.6单价"));

    // 场景 3：720p 有输入视频且入 > 出 (输入 8s, 输出 5s) -> 计费时长 8+5=13s, 单价 0.6, 费用 = 7.8
    let feat_in_gt_out = ExtractedFeatures {
        resolution: Some("720p".into()),
        duration_seconds: Some(5.0),
        video_ref_seconds: Some(8.0),
        has_video: true,
        ..Default::default()
    };
    let (cost_3, desc_3) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_in_gt_out);
    assert!((cost_3 - 7.8).abs() < 1e-6, "Expected 7.8, got {}", cost_3);
    assert!(desc_3.contains("入>出") && desc_3.contains("13秒 * 0.6单价"));

    // 场景 4：1080p 无输入视频，输出 10s -> 费用 = 10 * 1.5 = 15.0
    let feat_1080p = ExtractedFeatures {
        resolution: Some("1080P".into()), // 测试大写容错
        duration_seconds: Some(10.0),
        video_ref_seconds: None,
        has_video: false,
        ..Default::default()
    };
    let (cost_4, desc_4) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_1080p);
    assert!((cost_4 - 15.0).abs() < 1e-6, "Expected 15.0, got {}", cost_4);
    assert!(desc_4.contains("1080p") && desc_4.contains("10秒 * 1.5单价"));

    // 场景 5：动态新增 4k 分辨率，有输入视频 (输入 2s, 输出 5s) -> 计费时长 5*2=10s, 单价 1.5, 费用 = 15.0
    let feat_4k = ExtractedFeatures {
        resolution: Some("4k".into()),
        duration_seconds: Some(5.0),
        video_ref_seconds: Some(2.0),
        has_video: true,
        ..Default::default()
    };
    let (cost_5, desc_5) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_4k);
    assert!((cost_5 - 15.0).abs() < 1e-6, "Expected 15.0, got {}", cost_5);
    assert!(desc_5.contains("4k") && desc_5.contains("10秒 * 1.5单价"));

    // 场景 6：720p 输出 3s, 输入 2s -> 计费时长 3*2=6s，费用 3.6
    let feat_3s = ExtractedFeatures {
        resolution: Some("720p".into()),
        duration_seconds: Some(3.0),
        video_ref_seconds: Some(2.0),
        has_video: true,
        ..Default::default()
    };
    let (cost_6, desc_6) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_3s);
    assert!((cost_6 - 3.6).abs() < 1e-6, "Expected 3.6, got {}", cost_6);
    assert!(desc_6.contains("计费时长:6s[输出3s*2, 输入2s]"));
    assert!(desc_6.contains("6秒 * 0.6单价"));

    // 场景 7：直接输入真实腾讯云 DescribeTaskDetail 响应提取并完成计费闭环验证
    let tencent_real_resp = serde_json::json!({
        "Response": {
            "TaskType": "AigcVideoTask",
            "AigcVideoTask": {
                "Output": {
                    "Usage": {
                        "InputSeconds": 2.0,
                        "OutputSeconds": 3.0,
                        "TotalSeconds": 5.0
                    },
                    "FileInfos": [
                        {
                            "MetaData": {
                                "Duration": 3.041667,
                                "Width": 1280,
                                "Height": 720
                            }
                        }
                    ]
                }
            }
        }
    });
    let mut feat_from_tc = crate::relay::usage_extractor::extract_request_features(&tencent_real_resp);
    feat_from_tc.merge_settlement_response(&tencent_real_resp, "{}", "视频", true);
    feat_from_tc.has_video = true;
    let (cost_tc, desc_tc) = compute_cost_raw(None, Some(&rule), &u, 1.0, &feat_from_tc);
    assert!((cost_tc - 3.6).abs() < 1e-6, "Expected 3.6, got {}", cost_tc);
    assert!(desc_tc.contains("计费时长:6s[输出3s*2, 输入2s]"));
    assert!(desc_tc.contains("6秒 * 0.6单价"));

    // 场景 8：1080p 无视 + HDR（5s -> 5*1.5 + 5*0.3 = 9.0）
    let (cost_hdr_1080, desc_hdr_1080) = compute_cost_raw(
        None,
        Some(&rule),
        &u,
        1.0,
        &ExtractedFeatures {
            resolution: Some("1080p".into()),
            duration_seconds: Some(5.0),
            hdr: true,
            ..Default::default()
        },
    );
    assert!((cost_hdr_1080 - 9.0).abs() < 1e-6, "Expected 9.0, got {}", cost_hdr_1080);
    assert!(desc_hdr_1080.contains("1080p|HDR") && desc_hdr_1080.contains("HDR:5秒*0.3"));

    // 场景 9：1080p 含视 (入 8s, 出 5s) + HDR -> HDR 仅按输出时长 5s 加收：(8+5)*0.9 + 5*0.3 = 13.2
    let (cost_hdr_in, _) = compute_cost_raw(
        None,
        Some(&rule),
        &u,
        1.0,
        &ExtractedFeatures {
            resolution: Some("1080p".into()),
            duration_seconds: Some(5.0),
            video_ref_seconds: Some(8.0),
            has_video: true,
            hdr: true,
            ..Default::default()
        },
    );
    assert!((cost_hdr_in - 13.2).abs() < 1e-6, "Expected 13.2, got {}", cost_hdr_in);

    // 场景 10：4k 含视 (入 2s, 出 5s) + HDR -> 5*2*1.5 + 5*0.5 = 17.5
    let (cost_hdr_4k, _) = compute_cost_raw(
        None,
        Some(&rule),
        &u,
        1.0,
        &ExtractedFeatures {
            resolution: Some("4k".into()),
            duration_seconds: Some(5.0),
            video_ref_seconds: Some(2.0),
            has_video: true,
            hdr: true,
            ..Default::default()
        },
    );
    assert!((cost_hdr_4k - 17.5).abs() < 1e-6, "Expected 17.5, got {}", cost_hdr_4k);

    // 场景 11：720p 无 hdr_rate 即使传 hdr=true 不加费；未传/未知分辨率兜底最高单价阶梯 (4k)
    let (cost_720_hdr, _) = compute_cost_raw(
        None,
        Some(&rule),
        &u,
        1.0,
        &ExtractedFeatures {
            resolution: Some("720p".into()),
            duration_seconds: Some(5.0),
            hdr: true,
            ..Default::default()
        },
    );
    assert!((cost_720_hdr - 5.0).abs() < 1e-6);
    let (cost_miss_res, desc_miss_res) = compute_cost_raw(
        None,
        Some(&rule),
        &u,
        1.0,
        &ExtractedFeatures {
            resolution: None,
            duration_seconds: Some(5.0),
            ..Default::default()
        },
    );
    assert!((cost_miss_res - 12.5).abs() < 1e-6, "Expected 12.5, got {}", cost_miss_res);
    assert!(desc_miss_res.contains("4k"));

    // 场景 12：HDR 特征三入口提取防逃逸（settings.dynamic_range / 顶层 / 腾讯云 ExtInfo.AdditionalParameters）与 merge 保留
    assert!(crate::relay::usage_extractor::extract_request_features(&serde_json::json!({
        "settings": { "dynamic_range": "hdr", "resolution": "1080p" }
    })).hdr);
    assert!(crate::relay::usage_extractor::extract_request_features(&serde_json::json!({
        "dynamic_range": "HDR"
    })).hdr);
    assert!(crate::relay::usage_extractor::extract_request_features(&serde_json::json!({
        "ExtInfo": "{\"AdditionalParameters\":\"{\\\"dynamic_range\\\":\\\"hdr\\\"}\"}"
    })).hdr);
    assert!(!crate::relay::usage_extractor::extract_request_features(&serde_json::json!({
        "settings": { "dynamic_range": "sdr" }
    })).hdr);
    let mut merged = crate::relay::usage_extractor::extract_request_features(&serde_json::json!({
        "dynamic_range": "hdr"
    }));
    merged.merge(ExtractedFeatures::default());
    assert!(merged.hdr);
}

#[test]
fn test_video_res_ref_output_seconds_and_max_fallback() {
    let rule: BillingRule = serde_json::from_value(serde_json::json!({
        "id": 99905, "name": "分辨率+参考视频测试", "billing_type": "duration",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 2.0, "billing_rule": "video_res_ref",
        "pricing_tiers": "[]",
        "extended_config": serde_json::json!({
            "resolution_rates": {
                "720p": { "no_input": 1.0, "with_input": 1.5 },
                "1080p": { "no_input": 1.5, "with_input": 2.25 }
            }
        }).to_string(),
        "is_active": 1, "is_system": 1, "pid": "99905", "pricing_type": "duration",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();
    let u = UsageTokens::default();
    let calc = |res: &str, dur: f64, in_dur: Option<f64>, has_video: bool, disc: f64| {
        let f = ExtractedFeatures {
            resolution: Some(res.into()),
            duration_seconds: Some(dur),
            video_ref_seconds: in_dur,
            has_video,
            ..Default::default()
        };
        compute_cost_raw(None, Some(&rule), &u, disc, &f)
    };

    let (c1, d1) = calc("720p", 4.0, None, false, 1.0);
    assert!((c1 - 4.0).abs() < 1e-6 && d1.contains("分辨率+参考视频[720p|无参考视频]") && d1.contains("4秒 * 1单价"));

    let (c2, d2) = calc("720p", 4.0, None, true, 1.0);
    assert!((c2 - 6.0).abs() < 1e-6 && d2.contains("720p|含参考视频") && d2.contains("4秒 * 1.5单价"));

    let (c3, _) = calc("720p", 4.2, Some(10.0), true, 1.0);
    assert!((c3 - 7.5).abs() < 1e-6);

    let (c4, _) = calc("1080P", 5.0, None, false, 0.8);
    assert!((c4 - 6.0).abs() < 1e-6);

    let (c5, d5) = calc("2k", 4.0, None, true, 1.0);
    assert!((c5 - 9.0).abs() < 1e-6 && d5.contains("2k未命中,兜底1080p|含参考视频"));
}

#[test]
fn test_claude_dedicated_billing_rule() {
    let rule: BillingRule = serde_json::from_value(serde_json::json!({
        "id": 88001, "name": "Claude 3.5 Sonnet 专属模板", "billing_type": "tokens",
        "prompt_rate": 3.0, "completion_rate": 15.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 3.75, "claude_cache_read_rate": 0.3,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "claude",
        "extended_config": serde_json::json!({
            "claude_cache_creation_1h_rate": 6.0
        }).to_string(),
        "pricing_tiers": "[]",
        "is_active": 1, "is_system": 1, "pid": "88001", "pricing_type": "official",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    let feat = ExtractedFeatures::default();

    // 场景 1：基础对话（无缓存）
    let u1 = UsageTokens {
        prompt: 1000,
        completion: 200,
        ..Default::default()
    };
    let (cost_1, desc_1) = compute_cost_raw(None, Some(&rule), &u1, 1.0, &feat);
    // 1000 * 3.0 / 1M + 200 * 15.0 / 1M = 0.003 + 0.003 = 0.006
    assert!((cost_1 - 0.006).abs() < 1e-6);
    assert!(desc_1.contains("Token 计费"));

    // 场景 2：带 5m 缓存创建与缓存读取
    let u2 = UsageTokens {
        prompt: 500,
        completion: 100,
        cache_creation: 10_000,
        cached: 20_000,
        ..Default::default()
    };
    let (cost_2, desc_2) = compute_cost_raw(None, Some(&rule), &u2, 1.0, &feat);
    // 500*3 + 100*15 + 10000*3.75 + 20000*0.3 = 1500 + 1500 + 37500 + 6000 = 46500 / 1M = 0.0465
    assert!((cost_2 - 0.0465).abs() < 1e-6);
    assert!(desc_2.contains("创建*3.75") && desc_2.contains("读取*0.3"));

    // 场景 3：1h TTL 缓存创建
    let feat_1h = ExtractedFeatures {
        cache_ttl: Some("1h".into()),
        ..Default::default()
    };
    let (cost_3, desc_3) = compute_cost_raw(None, Some(&rule), &u2, 1.0, &feat_1h);
    // 500*3 + 100*15 + 10000*6.0 + 20000*0.3 = 1500 + 1500 + 60000 + 6000 = 69000 / 1M = 0.069
    assert!((cost_3 - 0.069).abs() < 1e-6);
    assert!(desc_3.contains("创建(1h)*6"));

    // 场景 4：同请求混合 5m 与 1h 缓存创建（如 system 块 5m + 文档块 1h），分别按对应费率拆分计费
    let u_mix = UsageTokens { cache_creation: 3000, cache_creation_1h: 1000, ..u2 };
    let (cost_4, desc_4) = compute_cost_raw(None, Some(&rule), &u_mix, 1.0, &feat);
    // 500*3 + 100*15 + 2000*3.75 + 1000*6.0 + 20000*0.3 = 1500 + 1500 + 7500 + 6000 + 6000 = 22500 / 1M = 0.0225
    assert!((cost_4 - 0.0225).abs() < 1e-6);
    assert!(desc_4.contains("2000创建*3.75") && desc_4.contains("1000创建(1h)*6"));
    assert_eq!(super::tokens::parse_cache_creation(&desc_4), 3000);
}

#[test]
fn test_seedance2_draft_stage1_and_stage2_end_to_end_billing_and_logs() {
    use crate::relay::forward::{build_volcengine_content_body, remember_upstream_task};
    use crate::relay::task::build_poll_settlement_features;
    use crate::relay::usage_extractor::{
        build_billing_features, enrich_features_from_usage, features_from_values, parse_usage,
    };

    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 74120, "name": "Seedance2.0官方计费", "billing_type": "tokens",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "seedance2.0",
        "pricing_tiers": "[]",
        "extended_config": r#"{"resolution_rates":{"480p":{"with_video":28,"without_video":46},"720p":{"with_video":28,"without_video":46},"1080p":{"with_video":31,"without_video":51}}}"#,
        "is_active": 1, "is_system": 1, "pid": "74120", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    // ── 阶段 1（含参考视频 + 快返）：验证 480p 含视频计费与 plugin_tag.upstream_task 落盘 ──
    let s1_user_body = serde_json::json!({
        "model": "doubao-seedance-2-0",
        "prompt": "参考视频运镜生成样片",
        "video_url": "https://example.com/ref.mp4",
        "draft": true
    });
    let s1_upstream_body = build_volcengine_content_body("doubao-seedance-2-0", &s1_user_body);
    assert_eq!(s1_upstream_body["resolution"], "480p");
    assert_eq!(s1_upstream_body["draft"], true);

    let s1_req_features = features_from_values(Some(&s1_user_body), Some(&s1_upstream_body), None);
    assert!(s1_req_features.has_video);
    assert_eq!(s1_req_features.resolution.as_deref(), Some("480p"));

    // 模拟快返记录 upstream_task：客户端拿 cgt-client-draft-001，上游真实 ID 为 cgt-volc-real-888
    let mut s1_plugin_tag = Some(r#"{"la":1}"#.to_string());
    remember_upstream_task(&mut s1_plugin_tag, "cgt-volc-real-888");
    let s1_billed_feat = build_billing_features(
        Some(&s1_user_body.to_string()),
        Some(&s1_upstream_body.to_string()),
        Some(r#"{"id":"cgt-client-draft-001","status":"queued"}"#),
        None,
        Some(1.0),
    );
    assert!(s1_billed_feat.has_video);
    let s1_db_has_video: i64 = if s1_billed_feat.has_video { 1 } else { 0 };
    assert_eq!(s1_db_has_video, 1);

    // 阶段 1 轮询完成结算（480p | 含视频 | 单价 28）
    let s1_poll_resp = r#"{"id":"cgt-volc-real-888","status":"succeeded","usage":{"completion_tokens":50000,"total_tokens":50000}}"#;
    let s1_poll_json: serde_json::Value = serde_json::from_str(s1_poll_resp).unwrap();
    let s1_bf_str = serde_json::to_string(&s1_billed_feat).unwrap_or_default();
    let (mut s1_settle_feat, _) = build_poll_settlement_features(&s1_bf_str, &s1_poll_json, s1_poll_resp, "视频", true);
    let s1_usage = parse_usage(s1_poll_resp);
    enrich_features_from_usage(&mut s1_settle_feat, &s1_usage);
    let (s1_cost, s1_detail) = compute_cost_raw(None, Some(&rule), &s1_usage, 1.0, &s1_settle_feat);
    // 50_000 * 28 / 1_000_000 = 1.4
    assert!((s1_cost - 1.4).abs() < 1e-6);
    assert!(s1_detail.contains("Seedance2规则(480p|含视频|基本单价:28)"));

    // ── 阶段 2（正片 1080p，基于阶段 1 快返任务 ID）：
    //    验证：①用户 body 原样不变；②upstream_body 替换为真实任务 ID；③继承阶段 1 has_video=true 并按 1080p 计费 ──
    let s2_user_body = serde_json::json!({
        "model": "doubao-seedance-2-0",
        "draft_task_id": "cgt-client-draft-001",
        "resolution": "1080p"
    });
    let s2_user_body_snapshot = s2_user_body.clone();
    let mut s2_upstream_body = build_volcengine_content_body("doubao-seedance-2-0", &s2_user_body);

    // 从阶段 1 的 plugin_tag 与 has_video 恢复
    let draft_real_id = s1_plugin_tag
        .as_deref()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .and_then(|v| v["upstream_task"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string));
    let draft_has_video = s1_db_has_video != 0;
    assert_eq!(draft_real_id.as_deref(), Some("cgt-volc-real-888"));
    assert!(draft_has_video);

    if let Some(ref real_id) = draft_real_id {
        if s2_upstream_body.get("draft_task_id").is_some() {
            s2_upstream_body["draft_task_id"] = serde_json::json!(real_id);
        }
        if let Some(arr) = s2_upstream_body["content"].as_array_mut() {
            for item in arr.iter_mut().filter(|x| x["type"] == "draft_task") {
                item["draft_task"]["id"] = serde_json::json!(real_id);
            }
        }
    }
    // 用户原始请求体分毫不改（落库 logs.request_content）
    assert_eq!(s2_user_body, s2_user_body_snapshot);
    assert_eq!(s2_user_body["draft_task_id"], "cgt-client-draft-001");
    // 上游请求体已替换为火山真实任务 ID（落库 logs.upstream_req_content）
    assert_eq!(
        s2_upstream_body["content"][0]["draft_task"]["id"],
        "cgt-volc-real-888"
    );
    assert_eq!(s2_upstream_body["resolution"], "1080p");

    // 阶段 2 特征合并与落库快照
    let mut s2_req_features = features_from_values(Some(&s2_user_body), Some(&s2_upstream_body), None);
    s2_req_features.has_video |= draft_has_video;
    let s2_pre_features = draft_has_video.then_some(s2_req_features);
    let s2_billed_feat = build_billing_features(
        Some(&s2_user_body.to_string()),
        Some(&s2_upstream_body.to_string()),
        Some(r#"{"id":"cgt-volc-s2-999","status":"queued"}"#),
        s2_pre_features,
        Some(1.0),
    );
    assert!(s2_billed_feat.has_video);
    assert_eq!(s2_billed_feat.resolution.as_deref(), Some("1080p"));

    // 阶段 2 轮询完成结算（1080p | 含视频 | 单价 31，而非无视频的 51）
    let s2_poll_resp = r#"{"id":"cgt-volc-s2-999","status":"succeeded","usage":{"completion_tokens":100000,"total_tokens":100000}}"#;
    let s2_poll_json: serde_json::Value = serde_json::from_str(s2_poll_resp).unwrap();
    let s2_bf_str = serde_json::to_string(&s2_billed_feat).unwrap_or_default();
    let (mut s2_settle_feat, _) = build_poll_settlement_features(&s2_bf_str, &s2_poll_json, s2_poll_resp, "视频", true);
    let s2_usage = parse_usage(s2_poll_resp);
    enrich_features_from_usage(&mut s2_settle_feat, &s2_usage);
    let (s2_cost, s2_detail) = compute_cost_raw(None, Some(&rule), &s2_usage, 1.0, &s2_settle_feat);
    // 100_000 * 31 / 1_000_000 = 3.1
    assert!((s2_cost - 3.1).abs() < 1e-6);
    assert!(s2_detail.contains("Seedance2规则(1080p|含视频|基本单价:31)"));

    // ── 对照：阶段 1 无视频 + 关闭快返（无 upstream_task）→ 阶段 2 1080p 按无视频单价 51 计费，且保留原任务 ID ──
    let mut s2_no_vid_up = build_volcengine_content_body("doubao-seedance-2-0", &s2_user_body);
    let no_fast_real_id: Option<String> = None;
    if let Some(ref real_id) = no_fast_real_id {
        s2_no_vid_up["content"][0]["draft_task"]["id"] = serde_json::json!(real_id);
    }
    assert_eq!(
        s2_no_vid_up["content"][0]["draft_task"]["id"],
        "cgt-client-draft-001"
    );
    let mut s2_no_vid_req_feat = features_from_values(Some(&s2_user_body), Some(&s2_no_vid_up), None);
    s2_no_vid_req_feat.has_video |= false;
    let s2_no_vid_billed = build_billing_features(
        Some(&s2_user_body.to_string()),
        Some(&s2_no_vid_up.to_string()),
        Some(r#"{"id":"cgt-volc-s2-1000","status":"queued"}"#),
        false.then_some(s2_no_vid_req_feat),
        Some(1.0),
    );
    assert!(!s2_no_vid_billed.has_video);
    assert_eq!(s2_no_vid_billed.resolution.as_deref(), Some("1080p"));
    let s2_no_vid_bf_str = serde_json::to_string(&s2_no_vid_billed).unwrap_or_default();
    let (s2_no_vid_settle, _) = build_poll_settlement_features(&s2_no_vid_bf_str, &s2_poll_json, s2_poll_resp, "视频", true);
    let (s2_no_vid_cost, s2_no_vid_detail) =
        compute_cost_raw(None, Some(&rule), &s2_usage, 1.0, &s2_no_vid_settle);
    // 100_000 * 51 / 1_000_000 = 5.1
    assert!((s2_no_vid_cost - 5.1).abs() < 1e-6);
    assert!(s2_no_vid_detail.contains("Seedance2规则(1080p|无视频|基本单价:51)"));
}

#[test]
fn test_image_resolution_io_detail_and_pricing() {
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 60599, "name": "Kling-v3图片双向分辨率计费", "billing_type": "requests",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.1, "duration_rate": 0.0, "billing_rule": "image_resolution_io",
        "pricing_tiers": r#"[{"resolution":"1k","rate":0.1,"input_rate":0.02,"enabled":true},{"resolution":"2k","rate":0.2,"input_rate":0.04,"enabled":true}]"#,
        "extended_config": "{}",
        "is_active": 1, "is_system": 1, "pid": "60599", "pricing_type": "requests",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();

    // 1. 命中 1k 分辨率
    let feat_1k = ExtractedFeatures {
        resolution: Some("1k".to_string()),
        image_count: Some(1),
        image_ref_count: Some(0),
        ..Default::default()
    };
    let (cost_1k, detail_1k) =
        compute_cost_raw(None, Some(&rule), &UsageTokens::default(), 0.75, &feat_1k);
    assert!((cost_1k - 0.075).abs() < 1e-6);
    assert_eq!(
        detail_1k,
        "命中分辨率 1k -> (输入:0张*0.02 + 生成:1张*0.1) * 0.75倍率"
    );

    // 2. 未命中 4k 分辨率，自动兜底最高阶梯 2k
    let feat_4k = ExtractedFeatures {
        resolution: Some("4k".to_string()),
        image_count: Some(2),
        image_ref_count: Some(1),
        ..Default::default()
    };
    let (cost_4k, detail_4k) =
        compute_cost_raw(None, Some(&rule), &UsageTokens::default(), 1.0, &feat_4k);
    assert!((cost_4k - 0.44).abs() < 1e-6);
    assert_eq!(
        detail_4k,
        "命中分辨率 2k -> (输入:1张*0.04 + 生成:2张*0.2) * 1.00倍率"
    );
}

#[test]
fn test_requests_rules_exact_baseline_matrix() {
    let make_rule = |billing_rule: &str, tiers: &str, ext: &str| -> BillingRule {
        serde_json::from_value(serde_json::json!({
            "id": 99100, "name": billing_rule, "billing_type": "requests",
            "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
            "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
            "fixed_rate": 0.5, "duration_rate": 0.0, "billing_rule": billing_rule,
            "pricing_tiers": tiers, "extended_config": ext,
            "is_active": 1, "is_system": 1, "pid": "99100", "pricing_type": "requests",
            "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
            "applied_multiplier": 1.0,
        }))
        .unwrap()
    };

    // 1. per_image：提示词扩写 + 图生图倍率
    let r_per_img = make_rule(
        "per_image",
        "[]",
        r#"{"prompt_extend_multiplier":1.5,"image_ref_multiplier":2.0}"#,
    );
    let f_per_img = ExtractedFeatures {
        image_count: Some(2),
        prompt_extend: true,
        has_image_ref: true,
        ..Default::default()
    };
    let (c1, d1) = compute_cost_raw(None, Some(&r_per_img), &UsageTokens::default(), 0.8, &f_per_img);
    assert!((c1 - 2.4).abs() < 1e-6);
    assert_eq!(
        d1,
        "按张返回计费 [提示词扩写 x1.5] [图生图 x2] -> (2量 * 1.5单价 * 0.80倍率)"
    );

    // 2. image_resolution：命中 + 图生图 + 扩写；未命中兜底最高阶梯
    let r_img_res = make_rule(
        "image_resolution",
        r#"[{"resolution":"1k","rate":0.2,"image_ref_multiplier":1.5,"enabled":true},{"resolution":"2k","rate":0.4,"enabled":true}]"#,
        r#"{"prompt_extend_multiplier":1.2}"#,
    );
    let f_res_hit = ExtractedFeatures {
        resolution: Some("1k".into()),
        image_count: Some(2),
        has_image_ref: true,
        prompt_extend: true,
        ..Default::default()
    };
    let (c2, d2) = compute_cost_raw(None, Some(&r_img_res), &UsageTokens::default(), 1.0, &f_res_hit);
    assert!((c2 - 0.72).abs() < 1e-6);
    assert_eq!(
        d2,
        "命中分辨率阶梯 1k 单价: 0.2 [图生图 x1.5] [提示词扩写 x1.2] -> (2量 * 0.36单价 * 1.00倍率)"
    );

    let f_res_miss = ExtractedFeatures {
        resolution: Some("4k".into()),
        image_count: Some(1),
        ..Default::default()
    };
    let (c3, d3) = compute_cost_raw(None, Some(&r_img_res), &UsageTokens::default(), 1.0, &f_res_miss);
    assert!((c3 - 0.4).abs() < 1e-6);
    assert_eq!(
        d3,
        "分辨率4k未命中,兜底最高阶梯(2k 单价:0.4) -> (1量 * 0.4单价 * 1.00倍率)"
    );

    // 3. image_size_pixel：命中(画质独立定价+图生图+扩写) / 像素未命中兜底 / size无法解析兜底
    let r_pixel = make_rule(
        "image_size_pixel",
        r#"[{"size":"1024x1024","rate":0.2,"quality_pricing":true,"rate_low":0.1,"rate_medium":0.2,"rate_high":0.3,"image_ref_multiplier":2.0,"enabled":true},{"size":"2048x2048","rate":0.5,"quality_pricing":false,"enabled":true}]"#,
        r#"{"prompt_extend_multiplier":1.5}"#,
    );
    let f_px_hit = ExtractedFeatures {
        size: Some("1024*1024".into()),
        quality: Some("high".into()),
        image_count: Some(1),
        has_image_ref: true,
        prompt_extend: true,
        ..Default::default()
    };
    let (c4, d4) = compute_cost_raw(None, Some(&r_pixel), &UsageTokens::default(), 1.0, &f_px_hit);
    assert!((c4 - 0.9).abs() < 1e-6);
    assert_eq!(
        d4,
        "命中分辨率像素 1024x1024 画质:high 单价: 0.3 [图生图 x2] [提示词扩写 x1.5] -> (1量 * 0.9单价 * 1.00倍率)"
    );

    let f_px_miss = ExtractedFeatures {
        size: Some("1536x1536".into()),
        image_count: Some(1),
        ..Default::default()
    };
    let (c5, d5) = compute_cost_raw(None, Some(&r_pixel), &UsageTokens::default(), 1.0, &f_px_miss);
    assert!((c5 - 0.5).abs() < 1e-6);
    assert_eq!(
        d5,
        "分辨率像素1536x1536未命中,兜底最高阶梯(2048x2048 单价:0.5) -> (1量 * 0.5单价 * 1.00倍率)"
    );

    let f_px_invalid = ExtractedFeatures {
        size: Some("auto".into()),
        image_count: Some(1),
        ..Default::default()
    };
    let (c6, d6) = compute_cost_raw(None, Some(&r_pixel), &UsageTokens::default(), 1.0, &f_px_invalid);
    assert!((c6 - 0.5).abs() < 1e-6);
    assert_eq!(
        d6,
        "size(auto)无法解析,兜底最高阶梯(2048x2048 单价:0.5) -> (1量 * 0.5单价 * 1.00倍率)"
    );

    // 4. vidu_image：查表命中与未命中同属性最高价兜底
    let r_vidu = make_rule(
        "vidu_image",
        "[]",
        r#"{"price_table":{"text|1k":0.15,"text|2k":0.35,"img2img|1k":0.25}}"#,
    );
    let f_vidu_miss = ExtractedFeatures {
        resolution: Some("4k".into()),
        has_image_ref: false,
        image_count: Some(2),
        ..Default::default()
    };
    let (c7, d7) = compute_cost_raw(None, Some(&r_vidu), &UsageTokens::default(), 1.0, &f_vidu_miss);
    assert!((c7 - 0.7).abs() < 1e-6);
    assert_eq!(
        d7,
        "Vidu图片文生|4k未命中,兜底最高价(文生|2k 单价:0.35) -> (2量 * 0.35单价 * 1.00倍率)"
    );
}

#[test]
fn test_duration_and_doubao_rules_exact_baseline_matrix() {
    let make_dur_rule = |billing_rule: &str, tiers: &str, ext: &str| -> BillingRule {
        serde_json::from_value(serde_json::json!({
            "id": 99200, "name": billing_rule, "billing_type": "duration",
            "prompt_rate": 0.1, "completion_rate": 0.0, "cached_rate": 0.0,
            "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
            "fixed_rate": 0.0, "duration_rate": 0.5, "billing_rule": billing_rule,
            "pricing_tiers": tiers, "extended_config": ext,
            "is_active": 1, "is_system": 1, "pid": "99200", "pricing_type": "duration",
            "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
            "applied_multiplier": 1.0,
        }))
        .unwrap()
    };

    let tiers_json = r#"[{"resolution":"720p","rate":0.4,"input_rate":0.1,"rate_ref":0.5,"input_rate_ref":0.2,"rate_no_ref":0.3,"enabled":true},{"resolution":"1080p","rate":0.8,"input_rate":0.2,"rate_ref":0.9,"input_rate_ref":0.3,"rate_no_ref":0.7,"enabled":true}]"#;

    // 1. minimax_h3
    let r_h3 = make_dur_rule("minimax_h3", tiers_json, r#"{"free_image_count":3}"#);
    let f_h3 = ExtractedFeatures {
        duration_seconds: Some(5.0),
        resolution: Some("720p".into()),
        image_ref_count: Some(5),
        ..Default::default()
    };
    let (c_h3, d_h3) = compute_cost_raw(None, Some(&r_h3), &UsageTokens::default(), 1.0, &f_h3);
    assert!((c_h3 - 2.2).abs() < 1e-6);
    assert_eq!(
        d_h3,
        "视频秒价+输入图 命中分辨率 720p 单价: 0.4 -> (5秒*0.4 + 输入图超额:2张(共5张,免费3张)*0.1¤/张)*1.00倍率"
    );

    // 2. video_seconds_io（命中与未命中兜底）
    let r_vio = make_dur_rule("video_seconds_io", tiers_json, r#"{"free_image_count":5}"#);
    let f_vio_hit = ExtractedFeatures {
        duration_seconds: Some(5.0),
        video_ref_seconds: Some(2.0),
        resolution: Some("720p".into()),
        image_ref_count: Some(6),
        ..Default::default()
    };
    let (c_vio1, d_vio1) = compute_cost_raw(None, Some(&r_vio), &UsageTokens::default(), 1.0, &f_vio_hit);
    assert!((c_vio1 - 2.3).abs() < 1e-6);
    assert_eq!(
        d_vio1,
        "视频秒价(输入/生成)+输入图 命中分辨率 720p -> (生成:5秒*0.4 + 输入:2秒*0.1 + 输入图超额:1张(共6张,免费5张)*0.1¤/张)*1.00倍率"
    );

    let f_vio_miss = ExtractedFeatures {
        duration_seconds: Some(4.0),
        video_ref_seconds: Some(1.0),
        resolution: Some("4k".into()),
        image_ref_count: Some(2),
        ..Default::default()
    };
    let (c_vio2, d_vio2) = compute_cost_raw(None, Some(&r_vio), &UsageTokens::default(), 1.0, &f_vio_miss);
    assert!((c_vio2 - 3.4).abs() < 1e-6);
    assert_eq!(
        d_vio2,
        "视频秒价(输入/生成)+输入图 分辨率4k未命中，兜底最高阶梯(1080p) -> (生成:4秒*0.8 + 输入:1秒*0.2 + 输入图超额:0张(共2张,免费5张)*0.1¤/张)*1.00倍率"
    );

    // 3. video_seconds_ref（有参考视频命中 / 无分辨率兜底）
    let r_vref = make_dur_rule("video_seconds_ref", tiers_json, r#"{"enable_video_ref":true,"free_image_count":5}"#);
    let f_vref_hit = ExtractedFeatures {
        duration_seconds: Some(5.0),
        video_ref_seconds: Some(2.0),
        has_video: true,
        resolution: Some("720p".into()),
        image_ref_count: Some(7),
        ..Default::default()
    };
    let (c_vref1, d_vref1) = compute_cost_raw(None, Some(&r_vref), &UsageTokens::default(), 1.0, &f_vref_hit);
    assert!((c_vref1 - 3.1).abs() < 1e-6);
    assert_eq!(
        d_vref1,
        "双向秒价+参考视频(有参考视频): 命中分辨率 720p -> (生成:5秒*0.5 + 输入:2秒*0.2 + 输入图超额:2张(共7张,免费5张)*0.1¤/张)*1.00倍率"
    );

    let f_vref_no_res = ExtractedFeatures {
        duration_seconds: Some(5.0),
        video_ref_seconds: Some(0.0),
        has_video: false,
        resolution: None,
        image_ref_count: Some(1),
        ..Default::default()
    };
    let (c_vref2, d_vref2) = compute_cost_raw(None, Some(&r_vref), &UsageTokens::default(), 1.0, &f_vref_no_res);
    assert!((c_vref2 - 3.5).abs() < 1e-6);
    assert_eq!(
        d_vref2,
        "双向秒价+参考视频(无参考视频): 无分辨率，兜底最高阶梯(1080p) -> (生成:5秒*0.7 + 输入:0秒*0 + 输入图超额:0张(共1张,免费5张)*0.1¤/张)*1.00倍率"
    );

    // 4. doubao_chat（常规 + fast 低延迟降级）
    let r_doubao: BillingRule = serde_json::from_value(serde_json::json!({
        "id": 99300, "name": "doubao_chat", "billing_type": "tokens",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "doubao_chat",
        "pricing_tiers": r#"[{"max_prompt_tokens":32.0,"max_completion_tokens":4.0,"prompt_rate":0.8,"completion_rate":2.0,"cached_rate":0.16,"audio_prompt_rate":10.0,"audio_cached_rate":2.0,"fast_prompt_rate":1.6,"fast_completion_rate":4.0,"fast_cached_rate":0.0,"fast_audio_prompt_rate":0.0,"fast_audio_cached_rate":0.0}]"#,
        "extended_config": "{}",
        "is_active": 1, "is_system": 1, "pid": "99300", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();
    let u_db = UsageTokens {
        prompt: 10000,
        completion: 1000,
        total: 11000,
        has_total_tokens: true,
        cached: 2000,
        audio_tokens: 1000,
        audio_cached_tokens: 500,
        ..Default::default()
    };
    let f_db_fast = ExtractedFeatures {
        service_tier: Some("fast".into()),
        ..Default::default()
    };
    let (c_db, d_db) = compute_cost_raw(None, Some(&r_doubao), &u_db, 1.0, &f_db_fast);
    // eff_prompt = 8000, non_audio_prompt = 7000, non_audio_cached = 1500
    // fast: pr=1.6, cr=4.0, cache_r=0.16(fallback), audio_pr=10.0(fallback), audio_cache_r=2.0(fallback)
    // (7000*1.6 + 1000*10 + 1500*0.16 + 500*2 + 1000*4)/1M = (11200 + 10000 + 240 + 1000 + 4000)/1M = 0.02644
    assert!((c_db - 0.02644).abs() < 1e-8);
    assert_eq!(
        d_db,
        "Token 阶梯[低延迟](≤32K输入|≤4K输出) -> (7000非音频输入*1.6 + 1000音频输入*10 + 1500非音频缓存*0.16 + 500音频缓存*2 + 1000输出*4)/1M * 1.00倍率"
    );
}

#[tokio::test]
async fn test_live_db_all_rules_and_real_logs_verification() {
    let Ok(db_url) = std::env::var("DATABASE_URL") else { return; };
    let Ok(pool) = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&db_url)
        .await
    else {
        return;
    };

    // 1. 拉取真实数据库中全部计费规则
    let all_rules: Vec<BillingRule> = sqlx::query_as("SELECT * FROM billing_rules ORDER BY id ASC")
        .fetch_all(&pool)
        .await
        .unwrap_or_default();
    assert!(!all_rules.is_empty(), "真实数据库 billing_rules 不能为空");

    // 2. 拉取真实 logs 表中最近的调用记录（含截图中的 kling-v3 16:03:23 记录）进行实盘回放
    let recent_logs: Vec<(i64, String, String, String, f64, String)> = sqlx::query_as(
        "SELECT id, model, COALESCE(billing_pid,''), COALESCE(billing_features,''), cost, COALESCE(billing_detail,'') \
         FROM logs WHERE status_code = 200 AND cost > 0 ORDER BY id DESC LIMIT 30",
    )
    .fetch_all(&pool)
    .await
    .unwrap_or_default();

    for (log_id, model, pid_str, bf_str, logged_cost, logged_detail) in &recent_logs {
        if let Some(rule) = all_rules
            .iter()
            .find(|r| r.pid == *pid_str || r.id.to_string() == *pid_str)
        {
            if rule.billing_rule == "image_resolution_io" {
                let feat: ExtractedFeatures = serde_json::from_str(bf_str).unwrap_or_default();
                let (new_cost, new_detail) =
                    compute_cost(None, Some(rule), &UsageTokens::default(), 0.75, &feat);
                println!(
                    "[Real Log Verify] log_id={}, model={}, pid={}: 原落库金额={}, 新引擎金额={} | 新计算依据: {}",
                    log_id, model, pid_str, logged_cost, new_cost, new_detail
                );
                println!("  └─ 原落库明细: {}", logged_detail);
                assert!((new_cost - logged_cost).abs() < 1e-6);
                assert!(new_detail.starts_with("命中分辨率 "));
            }
        }
    }

    // 3. 构造多样化真实请求特征组合，遍历真实数据库全部计费规则进行全量校验
    let feature_matrix = vec![
        ExtractedFeatures {
            resolution: Some("1k".into()),
            size: Some("1024x1024".into()),
            quality: Some("high".into()),
            image_count: Some(1),
            image_ref_count: Some(0),
            duration_seconds: Some(5.0),
            ..Default::default()
        },
        ExtractedFeatures {
            resolution: Some("720p".into()),
            size: Some("1280x720".into()),
            image_count: Some(2),
            image_ref_count: Some(2),
            has_image_ref: true,
            prompt_extend: true,
            duration_seconds: Some(5.0),
            video_ref_seconds: Some(2.0),
            has_video: true,
            ..Default::default()
        },
        ExtractedFeatures {
            resolution: Some("1080p".into()),
            size: Some("1920x1080".into()),
            service_tier: Some("fast".into()),
            cache_ttl: Some("1h".into()),
            duration_seconds: Some(10.0),
            ..Default::default()
        },
        ExtractedFeatures {
            resolution: Some("4k".into()),
            size: Some("auto".into()),
            service_tier: Some("flex".into()),
            image_count: Some(1),
            image_ref_count: Some(6),
            has_image_ref: true,
            duration_seconds: Some(8.0),
            ..Default::default()
        },
    ];
    let usage_sample = UsageTokens {
        prompt: 12000,
        completion: 3000,
        total: 15000,
        has_total_tokens: true,
        cached: 4000,
        cache_write: 1000,
        audio_tokens: 500,
        audio_cached_tokens: 200,
        web_search: 1,
        ..Default::default()
    };

    let mut verified_cases = 0usize;
    for rule in &all_rules {
        for feat in &feature_matrix {
            let (cost, detail) = compute_cost(None, Some(rule), &usage_sample, 0.85, feat);
            assert!(
                cost >= 0.0 && cost.is_finite(),
                "规则 [{} / {}] 算费结果异常: {}",
                rule.pid,
                rule.name,
                cost
            );
            assert!(
                !detail.is_empty(),
                "规则 [{} / {}] 计费明细不能为空",
                rule.pid,
                rule.name
            );
            verified_cases += 1;
        }
    }
    println!(
        "[Real DB Verify] 成功遍历真实数据库 {} 条计费规则 × {} 组特征 = {} 次真实算费校验，0 异常！",
        all_rules.len(),
        feature_matrix.len(),
        verified_cases
    );
}

#[test]
fn platform_raw_pricing_keeps_existing_clamp_and_fallback_behavior() {
    let mut rule: BillingRule = serde_json::from_value(serde_json::json!({
        "id": 1, "name": "request", "billing_type": "requests", "prompt_rate": 0.0,
        "completion_rate": 0.0, "cached_rate": 0.0, "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0, "fixed_rate": 1.0, "duration_rate": 0.0,
        "billing_rule": "", "pricing_tiers": "[]", "extended_config": "{}", "is_active": 1,
        "is_system": 1, "pid": "1", "pricing_type": "requests", "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0
    })).unwrap();
    let usage = UsageTokens { prompt: 1_000_000, ..Default::default() };
    let features = ExtractedFeatures::default();
    assert_eq!(compute_cost_raw(None, None, &usage, -1.0, &features).0, -1.0);
    rule.fixed_rate = -1.0;
    assert_eq!(compute_cost_raw(None, Some(&rule), &usage, 1.0, &features).0, 0.0);
    rule.fixed_rate = f64::NAN;
    assert_eq!(compute_cost_raw(None, Some(&rule), &usage, 1.0, &features).0, 0.0);
    assert!(compute_cost_unclamped(None, Some(&rule), &usage, 1.0, &features).0.is_nan());
}

#[test]
fn test_parse_cache_creation_from_detail() {
    use super::tokens::parse_cache_creation;
    // 1h、5m 单段及 5m+1h 混合段均可解析；读取不误识别为创建
    assert_eq!(parse_cache_creation("计算依据: Claude 计费 -> (6输入*40 + 54输出*185 + 504创建(1h)*0.3 + 2368读取*0.1)/1M * 1.00倍率"), 504);
    assert_eq!(parse_cache_creation("Claude 计费 -> (6输入*40 + 54输出*185 + 120创建*0.3)/1M"), 120);
    assert_eq!(parse_cache_creation("Claude 计费 -> (6输入*40 + 54输出*185 + 2000创建*3.75 + 1000创建(1h)*6 + 2368读取*0.3)/1M"), 3000);
    assert_eq!(parse_cache_creation("Claude 计费 -> (6输入*40 + 54输出*185 + 2368读取*0.1)/1M"), 0);
    assert_eq!(parse_cache_creation("标准 -> (10输入*1 + 5输出*2 + 3缓存写*4)/1M"), 0);
    assert_eq!(parse_cache_creation("计算依据: GPT计费(≤272K输入) -> (3输入*9 + 4435写缓(12h)*4 + 139输出*56)/1M * 0.82倍率(用户等级折扣)"), 4435);
    assert_eq!(parse_cache_creation("GPT计费[Priority*2] -> (4000输入*2 + 2000缓存*0.2 + 3000写缓(30m)*2.5 + 1000写缓(12h)*5 + 1000输出*10)/1M"), 4000);
    assert_eq!(parse_cache_creation("Token 计费(≤100K输入) -> (6输入*40 + 54输出*185 + 504创建(1h)*0.3 + 2368读取*0.1)/1M * 1.00倍率"), 504);
    assert_eq!(parse_cache_creation("Token 计费[Priority*2] -> (4000输入*2 + 2000缓存*0.2 + 3000写缓(30m)*2.5 + 1000写缓(12h)*5 + 1000输出*10)/1M"), 4000);
    assert_eq!(parse_cache_creation(""), 0);
}

#[test]
fn test_volc_seedream_pro_null_layer_rate_fallback_to_single_image() {
    // 复现前端开启「图层拆分」但留空图层价格时落库 "layer_rate": null 的场景，必须正常反序列化并回退单图计费
    let rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 60067,
        "name": "火山 Seedream 5.0 Pro",
        "billing_type": "requests",
        "billing_rule": "volc_seedream_pro",
        "prompt_rate": 0.2,
        "completion_rate": 0.0,
        "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0,
        "duration_rate": 0.0,
        "pricing_tiers": r#"[{"max_pixels_wan":261,"rate":0.3,"layer_rate":null,"enabled":true},{"max_pixels_wan":500,"rate":0.6,"layer_rate":0.3,"enabled":true}]"#,
        "extended_config": r#"{"free_image_count":1,"layer_pricing_enabled":true}"#,
        "is_active": 1,
        "is_system": 1,
        "pid": "60067",
        "pricing_type": "requests",
        "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0
    }))
    .unwrap();

    let usage = UsageTokens::default();
    let feat = ExtractedFeatures {
        size: Some("1248x832".into()),
        image_count: Some(1),
        image_ref_count: Some(0),
        layer_decomposition: true,
        ..Default::default()
    };
    let (cost, detail) = compute_cost(None, Some(&rule), &usage, 1.0, &feat);
    assert!((cost - 0.3).abs() < 1e-6);
    assert!(detail.contains("命中阶梯(<= 261万像素 单图 单价: 0.3)"));

    // 命中设置了 layer_rate 的高像素档且 layer_decomposition=true 时走图层价
    let feat_layer = ExtractedFeatures {
        size: Some("2048x2048".into()),
        image_count: Some(1),
        image_ref_count: Some(2),
        layer_decomposition: true,
        ..Default::default()
    };
    let (cost_layer, detail_layer) = compute_cost(None, Some(&rule), &usage, 1.0, &feat_layer);
    assert!((cost_layer - 0.5).abs() < 1e-6); // 输入超额1张*0.2 + 输出1张*0.3图层价 = 0.5
    assert!(detail_layer.contains("命中阶梯(<= 500万像素 图层 单价: 0.3)"));

    // 纯比例("16:9")或自适应字面量("adaptive")无法折算真实像素时，强制兜底最高阶梯防低价击穿
    for unpriced_size in ["16:9", "adaptive", "4K"] {
        let feat_high = ExtractedFeatures {
            size: Some(unpriced_size.into()),
            image_count: Some(1),
            ..Default::default()
        };
        let (c_high, _) = compute_cost(None, Some(&rule), &usage, 1.0, &feat_high);
        assert!(
            (c_high - 0.6).abs() < 1e-6,
            "size={} 应命中最高档 0.6，实际={}",
            unpriced_size,
            c_high
        );
    }
}

#[test]
fn test_flex_tier_does_not_discount_without_explicit_offline_discount() {
    let rule_no_off = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 90001,
        "name": "Standard Chat",
        "billing_type": "tokens",
        "billing_rule": "standard",
        "prompt_rate": 10.0,
        "completion_rate": 20.0,
        "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0,
        "duration_rate": 0.0,
        "pricing_tiers": "[]",
        "extended_config": "{}",
        "is_active": 1,
        "is_system": 1,
        "pid": "90001",
        "pricing_type": "tokens",
        "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0
    }))
    .unwrap();
    let usage = UsageTokens {
        prompt: 100_000,
        completion: 50_000,
        total: 150_000,
        ..Default::default()
    };
    let feat_flex = ExtractedFeatures {
        service_tier: Some("flex".into()),
        ..Default::default()
    };
    // 未配置 offline_discount 时，严禁默认触发 0.5 半价（应全价：(100k*10 + 50k*20)/1M = 2.0）
    let (cost_full, detail_full) = compute_cost(None, Some(&rule_no_off), &usage, 1.0, &feat_flex);
    assert!((cost_full - 2.0).abs() < 1e-6);
    assert!(!detail_full.contains("离线折扣"));

    // 显式配置了有效 offline_discount (0.5) 时才允许打折
    let mut rule_with_off = rule_no_off;
    rule_with_off.extended_config = r#"{"offline_discount":0.5}"#.into();
    let (cost_half, detail_half) = compute_cost(None, Some(&rule_with_off), &usage, 1.0, &feat_flex);
    assert!((cost_half - 1.0).abs() < 1e-6);
    assert!(detail_half.contains("叠加Flex离线折扣: 0.5倍"));
}

#[test]
fn test_zero_rate_misconfig_fallbacks_for_quality_pixel_and_gpt_billing() {
    // 1. image_size_pixel 开启画质定价但漏填 rate_high 时，回退档位基础价 rate 而非 0 元免单
    let pixel_rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 90011,
        "name": "Pixel Missing High Rate",
        "billing_type": "requests",
        "billing_rule": "image_size_pixel",
        "prompt_rate": 0.0,
        "completion_rate": 0.0,
        "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.25,
        "duration_rate": 0.0,
        "pricing_tiers": r#"[{"size":"1024x1024","rate":0.35,"quality_pricing":true,"rate_low":0.15,"rate_medium":0.25,"rate_high":null,"enabled":true}]"#,
        "extended_config": "{}",
        "is_active": 1,
        "is_system": 1,
        "pid": "90011",
        "pricing_type": "requests",
        "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0
    }))
    .unwrap();
    let feat_px = ExtractedFeatures {
        size: Some("1024x1024".into()),
        quality: Some("high".into()),
        image_count: Some(2),
        ..Default::default()
    };
    let (c_px, _) = compute_cost(None, Some(&pixel_rule), &UsageTokens::default(), 1.0, &feat_px);
    assert!((c_px - 0.70).abs() < 1e-6);

    // 2. gpt_billing 未启用任何计费子项但真实消耗了 Tokens 时，回退基础输入/输出价或保底价而非 0 元
    let gpt_rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 90012,
        "name": "GPT Empty Subitems",
        "billing_type": "tokens",
        "billing_rule": "gpt_billing",
        "prompt_rate": 5.0,
        "completion_rate": 40.0,
        "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0,
        "duration_rate": 0.0,
        "pricing_tiers": "[]",
        "extended_config": r#"{"gpt_config":{"input_text":{"enabled":false,"rate":5.0}}}"#,
        "is_active": 1,
        "is_system": 1,
        "pid": "90012",
        "pricing_type": "tokens",
        "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0
    }))
    .unwrap();
    let usage = UsageTokens {
        prompt: 10_000,
        completion: 2_000,
        total: 12_000,
        ..Default::default()
    };
    let (c_gpt, d_gpt) = compute_cost(None, Some(&gpt_rule), &usage, 1.0, &ExtractedFeatures::default());
    // (10_000 * 5 + 2_000 * 40) / 1M = 0.13
    assert!((c_gpt - 0.13).abs() < 1e-6);
    assert!(d_gpt.contains("兜底保底"));

    // 3. 子项已启用且显式配置 0 元（免费活动）必须保持 0 元，不得被兜底价覆盖
    let mut free_rule = gpt_rule.clone();
    free_rule.extended_config =
        r#"{"gpt_config":{"input_text":{"enabled":true,"rate":0.0},"output_image":{"enabled":true,"rate":0.0}}}"#
            .to_string();
    let (c_free, d_free) = compute_cost(None, Some(&free_rule), &usage, 1.0, &ExtractedFeatures::default());
    assert!(c_free.abs() < 1e-9);
    assert!(!d_free.contains("兜底保底"));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn test_arklin_detailx_standard_and_pro_video_quality_pricing() {
    let std_rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 79001,
        "name": "DetailX 视频超清修复 (Standard) 官方计费",
        "billing_type": "duration",
        "prompt_rate": 0.0,
        "completion_rate": 0.0,
        "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0,
        "billing_rule": "video_quality",
        "duration_rate": 0.025,
        "pricing_tiers": crate::api::plugins::commercial_preset_models::STANDARD_PRICING_TIERS,
        "extended_config": r#"{"supported_models":["ark-video-sr-standard"]}"#,
        "is_active": 1,
        "is_system": 1,
        "pid": "79001",
        "pricing_type": "duration",
        "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0
    }))
    .unwrap();

    let pro_rule = serde_json::from_value::<BillingRule>(serde_json::json!({
        "id": 79002,
        "name": "DetailX 视频超清修复 (Pro) 官方计费",
        "billing_type": "duration",
        "prompt_rate": 0.0,
        "completion_rate": 0.0,
        "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0,
        "billing_rule": "video_quality",
        "duration_rate": 0.175,
        "pricing_tiers": crate::api::plugins::commercial_preset_models::PRO_PRICING_TIERS,
        "extended_config": r#"{"supported_models":["ark-video-sr-pro"]}"#,
        "is_active": 1,
        "is_system": 1,
        "pid": "79002",
        "pricing_type": "duration",
        "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0
    }))
    .unwrap();

    let usage = UsageTokens::default();

    // 1. Standard 1080p <=30fps (24fps), 10s => 0.025 * 10 = 0.25 元
    let feat_std_1080_24 = ExtractedFeatures {
        resolution: Some("1080p".into()),
        fps: Some(24.0),
        duration_seconds: Some(10.0),
        has_video: true,
        ..Default::default()
    };
    let (cost1, _) = compute_cost(None, Some(&std_rule), &usage, 1.0, &feat_std_1080_24);
    assert!((cost1 - 0.25).abs() < 1e-6);

    // 2. Standard 4k >30fps (60fps), 8s => 0.20 * 8 = 1.60 元
    let feat_std_4k_60 = ExtractedFeatures {
        resolution: Some("4k".into()),
        fps: Some(60.0),
        duration_seconds: Some(8.0),
        has_video: true,
        ..Default::default()
    };
    let (cost2, _) = compute_cost(None, Some(&std_rule), &usage, 1.0, &feat_std_4k_60);
    assert!((cost2 - 1.60).abs() < 1e-6);

    // 3. Pro 720p <=30fps (30fps), 10s => 0.0875 * 10 = 0.875 元
    let feat_pro_720_30 = ExtractedFeatures {
        resolution: Some("720p".into()),
        fps: Some(30.0),
        duration_seconds: Some(10.0),
        has_video: true,
        ..Default::default()
    };
    let (cost3, _) = compute_cost(None, Some(&pro_rule), &usage, 1.0, &feat_pro_720_30);
    assert!((cost3 - 0.875).abs() < 1e-6);

    // 4. Pro 4k >30fps (120fps), 5s => 1.40 * 5 = 7.00 元
    let feat_pro_4k_120 = ExtractedFeatures {
        resolution: Some("4k".into()),
        fps: Some(120.0),
        duration_seconds: Some(5.0),
        has_video: true,
        ..Default::default()
    };
    let (cost4, _) = compute_cost(None, Some(&pro_rule), &usage, 1.0, &feat_pro_4k_120);
    assert!((cost4 - 7.00).abs() < 1e-6);

    // 5. resolution 缺失或后台保存将 duration_rate 置 0 时，依然兜底 pricing_tiers 最高单价防 0 计费
    let mut zero_base_rule = std_rule.clone();
    zero_base_rule.duration_rate = 0.0;
    let feat_no_res = ExtractedFeatures {
        resolution: None,
        fps: Some(60.0),
        duration_seconds: Some(5.0),
        has_video: true,
        ..Default::default()
    };
    let (cost5, detail5) = compute_cost(None, Some(&zero_base_rule), &usage, 1.0, &feat_no_res);
    assert!((cost5 - 1.00).abs() < 1e-6); // 0.20 * 5 = 1.00
    assert!(detail5.contains("兜底最高阶梯"));

    // 6. 前置门禁：禁用 4k >30fps 后，4K 60fps 被拦截，而 4K 30fps 与 1920x1080 60fps 正常放行
    let mut custom_rule = std_rule.clone();
    custom_rule.pricing_tiers = r#"[{"resolution":"1080p","fps_range":"<=30","rate":0.025,"enabled":true},{"resolution":"1080p","fps_range":">30","rate":0.05,"enabled":true},{"resolution":"4k","fps_range":"<=30","rate":0.10,"enabled":true},{"resolution":"4k","fps_range":">30","rate":0.20,"enabled":false}]"#.to_string();
    assert!(crate::relay::cascade::cascade_check_resolution(Some(&custom_rule), "", "1920x1080").is_ok());
    assert!(crate::relay::cascade::cascade_check_video_quality_fps(
        Some(&custom_rule),
        Some("1920x1080"),
        Some(60.0)
    )
    .is_ok());
    assert!(crate::relay::cascade::cascade_check_video_quality_fps(
        Some(&custom_rule),
        Some("4K"),
        Some(30.0)
    )
    .is_ok());
    assert!(crate::relay::cascade::cascade_check_video_quality_fps(
        Some(&custom_rule),
        Some("4K"),
        Some(60.0)
    )
    .is_err());
}

#[test]
fn test_video_quality_three_tier_fps_and_no_res_gate() {
    let vfi_rule: BillingRule = serde_json::from_value(serde_json::json!({
        "id": 99011,
        "name": "火山 MediaKit 视频插帧",
        "billing_type": "duration",
        "prompt_rate": 0.0,
        "completion_rate": 0.0,
        "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0,
        "duration_rate": 0.6,
        "billing_rule": "video_quality",
        "pricing_tiers": crate::db::migrations::helpers::volc_mediakit_image::VFI_PRICING_TIERS,
        "extended_config": crate::db::migrations::helpers::volc_mediakit_image::DURATION_UNIT_MINUTE_EXT,
        "is_active": 1,
        "is_system": 1,
        "pid": "78251",
        "pricing_type": "official",
        "sort_order": 0,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z"
    }))
    .unwrap();
    let usage = UsageTokens::default();

    // 1. 三档帧率精确计费（按官方元/分钟）：1080p × 10s（30fps=1.2/分→0.20, 60fps=2.4/分→0.40, 120fps=4.8/分→0.80）
    let (c30, _) = compute_cost(
        None,
        Some(&vfi_rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            resolution: Some("1080p".to_string()),
            fps: Some(30.0),
            duration_seconds: Some(10.0),
            has_video: true,
            ..Default::default()
        },
    );
    let (c60, _) = compute_cost(
        None,
        Some(&vfi_rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            resolution: Some("1080p".to_string()),
            fps: Some(60.0),
            duration_seconds: Some(10.0),
            has_video: true,
            ..Default::default()
        },
    );
    let (c120, _) = compute_cost(
        None,
        Some(&vfi_rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            resolution: Some("1080p".to_string()),
            fps: Some(120.0),
            duration_seconds: Some(10.0),
            has_video: true,
            ..Default::default()
        },
    );
    assert!((c30 - 0.20).abs() < 1e-6);
    assert!((c60 - 0.40).abs() < 1e-6);
    assert!((c120 - 0.80).abs() < 1e-6);

    // 2. 低分辨率（480p）归入 720p 档，4K 120fps 命中最高 32x（19.2 元/分钟 → 10s = 3.20 元）
    let (c480, _) = compute_cost(
        None,
        Some(&vfi_rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            resolution: Some("480p".to_string()),
            fps: Some(60.0),
            duration_seconds: Some(10.0),
            has_video: true,
            ..Default::default()
        },
    );
    let (c4k120, _) = compute_cost(
        None,
        Some(&vfi_rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            resolution: Some("4k".to_string()),
            fps: Some(120.0),
            duration_seconds: Some(10.0),
            has_video: true,
            ..Default::default()
        },
    );
    assert!((c480 - 0.20).abs() < 1e-6);
    assert!((c4k120 - 3.20).abs() < 1e-6);

    // 3. 前置门禁：插帧无 resolution 入参时，仅开启 720p 不应因默认假想 1080p 被误杀；关闭 >60 档时 120fps 应被拦截
    let mut only_720_rule = vfi_rule.clone();
    only_720_rule.pricing_tiers = r#"[{"resolution":"720p","fps_range":"<=30","rate":0.6,"enabled":true},{"resolution":"720p","fps_range":"30-60","rate":1.2,"enabled":true},{"resolution":"720p","fps_range":">60","rate":2.4,"enabled":false},{"resolution":"1080p","fps_range":"30-60","rate":2.4,"enabled":false}]"#.to_string();
    assert!(crate::relay::cascade::cascade_check_video_quality_fps(
        Some(&only_720_rule),
        None,
        Some(60.0)
    )
    .is_ok());
    assert!(crate::relay::cascade::cascade_check_video_quality_fps(
        Some(&only_720_rule),
        None,
        Some(120.0)
    )
    .is_err());

    // 4. 画质增强大模型版 2k / 4k 及 120fps 三档单价与官方一致（基准 2.5 元/分 → 4k 120fps = 80 元/分，1 分钟精确 80.0 元）
    let mut gen_rule = vfi_rule.clone();
    gen_rule.pricing_tiers =
        crate::db::migrations::helpers::volc_mediakit_image::VVE_GEN_PRICING_TIERS.to_string();
    assert!(crate::relay::cascade::cascade_check_video_quality_fps(
        Some(&gen_rule),
        Some("2k"),
        Some(60.0)
    )
    .is_ok());
    let (gen_4k_120, _) = compute_cost(
        None,
        Some(&gen_rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            resolution: Some("4k".to_string()),
            fps: Some(120.0),
            duration_seconds: Some(60.0),
            has_video: true,
            ..Default::default()
        },
    );
    assert!((gen_4k_120 - 80.0).abs() < 1e-6);
}

#[test]
fn test_volc_mediakit_official_billing_units_and_6k_8k_tiers() {
    use crate::db::migrations::helpers::volc_mediakit_image::{
        DURATION_UNIT_MINUTE_EXT, REQUEST_UNIT_PER_1K_EXT, VFI_PRICING_TIERS,
        VVE_FAST_PRICING_TIERS, VVE_GEN_PRICING_TIERS, VVE_PRO_PRICING_TIERS,
        VVE_STANDARD_PRICING_TIERS,
    };

    let usage = UsageTokens::default();
    let mk_rule = |btype: &str, brule: &str, fixed: f64, dur: f64, tiers: &str, ext: &str| {
        let mut r = make_rule(btype, brule);
        r.fixed_rate = fixed;
        r.duration_rate = dur;
        r.pricing_tiers = tiers.to_string();
        r.extended_config = ext.to_string();
        r
    };

    // 1. 标准版 vve-sd：10 分钟 1080P 25fps = 15 元；短边 1920x800 归入 1080P；6K(6144x3456) 60fps = 24 元/分；8K(7680x4320) 120fps = 96 元/分；小数秒 5.967s 向上取整为 6s@30.168fps(1080p 30-60=3元/分) = 0.30 元
    let sd = mk_rule("duration", "video_quality", 0.0, 0.75, VVE_STANDARD_PRICING_TIERS, DURATION_UNIT_MINUTE_EXT);
    let (c_sd_10m, d_sd) = compute_cost(None, Some(&sd), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("1080p".into()), fps: Some(25.0), duration_seconds: Some(600.0), ..Default::default()
    });
    assert!((c_sd_10m - 15.0).abs() < 1e-6);
    assert!(d_sd.contains("/分钟"));
    let (c_sd_800, _) = compute_cost(None, Some(&sd), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("1920x800".into()), fps: Some(30.0), duration_seconds: Some(60.0), ..Default::default()
    });
    assert!((c_sd_800 - 1.5).abs() < 1e-6);
    let (c_sd_6k, _) = compute_cost(None, Some(&sd), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("6144x3456".into()), fps: Some(60.0), duration_seconds: Some(60.0), ..Default::default()
    });
    assert!((c_sd_6k - 24.0).abs() < 1e-6);
    let (c_sd_8k, _) = compute_cost(None, Some(&sd), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("7680x4320".into()), fps: Some(120.0), duration_seconds: Some(60.0), ..Default::default()
    });
    assert!((c_sd_8k - 96.0).abs() < 1e-6);
    let (c_sd_ms, d_sd_ms) = compute_cost(None, Some(&sd), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("1080p".into()), fps: Some(30.168), duration_seconds: Some(5.967), ..Default::default()
    });
    assert!((c_sd_ms - 0.3).abs() < 1e-6);
    assert!(d_sd_ms.contains("6秒÷60"));

    // 2. 专业版 vve-pf：10 分钟 1080P 25fps = 150 元；1 分钟 6K 60fps = 240 元；1 分钟 8K 120fps = 960 元
    let pf = mk_rule("duration", "video_quality", 0.0, 7.5, VVE_PRO_PRICING_TIERS, DURATION_UNIT_MINUTE_EXT);
    let (c_pf_10m, _) = compute_cost(None, Some(&pf), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("1080p".into()), fps: Some(25.0), duration_seconds: Some(600.0), ..Default::default()
    });
    assert!((c_pf_10m - 150.0).abs() < 1e-6);
    let (c_pf_8k, _) = compute_cost(None, Some(&pf), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("8k".into()), fps: Some(120.0), duration_seconds: Some(60.0), ..Default::default()
    });
    assert!((c_pf_8k - 960.0).abs() < 1e-6);

    // 3. 极速版 vve-ft（最高 4K）：10 分钟 1080P 60fps = 8 元；前置门禁拦截 8K
    let ft = mk_rule("duration", "video_quality", 0.0, 0.2, VVE_FAST_PRICING_TIERS, DURATION_UNIT_MINUTE_EXT);
    let (c_ft_10m, _) = compute_cost(None, Some(&ft), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("1080p".into()), fps: Some(60.0), duration_seconds: Some(600.0), ..Default::default()
    });
    assert!((c_ft_10m - 8.0).abs() < 1e-6);
    assert!(crate::relay::cascade::cascade_check_video_quality_fps(Some(&ft), Some("8k"), Some(30.0)).is_err());

    // 4. 大模型版 vve-gt：10 分钟 1080P 25fps = 50 元
    let gt = mk_rule("duration", "video_quality", 0.0, 2.5, VVE_GEN_PRICING_TIERS, DURATION_UNIT_MINUTE_EXT);
    let (c_gt_10m, _) = compute_cost(None, Some(&gt), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("1080p".into()), fps: Some(25.0), duration_seconds: Some(600.0), ..Default::default()
    });
    assert!((c_gt_10m - 50.0).abs() < 1e-6);

    // 5. 字幕擦除标准版 vvs-er (0.4元/分)：90秒 = 1.5分 × 0.4 = 0.6 元；精细版 vvs-ep (1元/分)：120秒 = 2 元
    let er = mk_rule("duration", "standard", 0.0, 0.4, "[]", DURATION_UNIT_MINUTE_EXT);
    let (c_er, _) = compute_cost(None, Some(&er), &usage, 1.0, &ExtractedFeatures {
        duration_seconds: Some(90.0), ..Default::default()
    });
    assert!((c_er - 0.6).abs() < 1e-6);
    let ep = mk_rule("duration", "standard", 0.0, 1.0, "[]", DURATION_UNIT_MINUTE_EXT);
    let (c_ep, _) = compute_cost(None, Some(&ep), &usage, 1.0, &ExtractedFeatures {
        duration_seconds: Some(120.0), ..Default::default()
    });
    assert!((c_ep - 2.0).abs() < 1e-6);

    // 6. 视频插帧 vvi-fi：10 分钟 1080P 60fps = 24 元
    let vfi = mk_rule("duration", "video_quality", 0.0, 0.6, VFI_PRICING_TIERS, DURATION_UNIT_MINUTE_EXT);
    let (c_vfi, _) = compute_cost(None, Some(&vfi), &usage, 1.0, &ExtractedFeatures {
        resolution: Some("1080p".into()), fps: Some(60.0), duration_seconds: Some(600.0), ..Default::default()
    });
    assert!((c_vfi - 24.0).abs() < 1e-6);

    // 7. 深度动作捕捉 vvd-mc (0.1元/分)：10 分钟 = 1 元
    let depth = mk_rule("duration", "standard", 0.0, 0.1, "[]", DURATION_UNIT_MINUTE_EXT);
    let (c_depth, _) = compute_cost(None, Some(&depth), &usage, 1.0, &ExtractedFeatures {
        duration_seconds: Some(600.0), ..Default::default()
    });
    assert!((c_depth - 1.0).abs() < 1e-6);

    // 8. 图像画质增强 vie-en (6元/千次) 与 图像背景移除 vir-bg (1.38元/千次)
    let img_en = mk_rule("requests", "standard", 6.0, 0.0, "[]", REQUEST_UNIT_PER_1K_EXT);
    let (c_en, d_en) = compute_cost(None, Some(&img_en), &usage, 1.0, &ExtractedFeatures::default());
    assert!((c_en - 0.006).abs() < 1e-6);
    assert!(d_en.contains("/千次"));
    let img_bg = mk_rule("requests", "standard", 1.38, 0.0, "[]", REQUEST_UNIT_PER_1K_EXT);
    let (c_bg, _) = compute_cost(None, Some(&img_bg), &usage, 1.0, &ExtractedFeatures::default());
    assert!((c_bg - 0.00138).abs() < 1e-6);

    // 9. 向后兼容：不带 duration_unit / request_unit 的老规则仍按秒 / 按次结算；小数秒统一向上取整为整秒
    let old_sec = mk_rule("duration", "standard", 0.0, 0.5, "[]", "{}");
    let (c_old_sec, _) = compute_cost(None, Some(&old_sec), &usage, 1.0, &ExtractedFeatures {
        duration_seconds: Some(10.0), ..Default::default()
    });
    assert!((c_old_sec - 5.0).abs() < 1e-6);
    let (c_frac_301, _) = compute_cost(None, Some(&old_sec), &usage, 1.0, &ExtractedFeatures {
        duration_seconds: Some(3.01), ..Default::default()
    });
    assert!((c_frac_301 - 2.0).abs() < 1e-6);
    let (c_frac_324, _) = compute_cost(None, Some(&old_sec), &usage, 1.0, &ExtractedFeatures {
        duration_seconds: Some(3.24), ..Default::default()
    });
    assert!((c_frac_324 - 2.0).abs() < 1e-6);
    // 浮点防抖：3.0000000000000004 不误进位为 4s
    assert_eq!(ceil_billable_seconds(3.0000000000000004), 3.0);
    assert_eq!(ceil_billable_seconds(3.01), 4.0);
    assert_eq!(ceil_billable_seconds(3.24), 4.0);
    assert_eq!(ceil_billable_seconds(0.0), 0.0);
    assert_eq!(ceil_billable_seconds(-1.0), 0.0);
    let old_req = mk_rule("requests", "standard", 0.2, 0.0, "[]", "{}");
    let (c_old_req, _) = compute_cost(None, Some(&old_req), &usage, 1.0, &ExtractedFeatures::default());
    assert!((c_old_req - 0.2).abs() < 1e-6);
}

fn make_rule(billing_type: &str, billing_rule: &str) -> BillingRule {
    serde_json::from_value(serde_json::json!({
        "id": 99200, "name": billing_rule, "billing_type": billing_type,
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": billing_rule,
        "pricing_tiers": "[]", "extended_config": "{}",
        "is_active": 1, "is_system": 1, "pid": "99200", "pricing_type": billing_type,
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap()
}


#[test]
fn test_gpt_chat_billing_single_and_tiered_with_cache_ttl_and_service_tier() {
    // 1. 单级费率模式（显式配置读缓 0.2，30m 写缓 2.5，12h 写缓 5.0）
    let mut rule = make_rule("tokens", "gpt_chat");
    rule.prompt_rate = 2.0;
    rule.completion_rate = 10.0;
    rule.cached_rate = 0.2;
    rule.extended_config = r#"{"cache_write_rate":2.5,"cache_write_12h_rate":5.0,"web_search_rate":10.0}"#.to_string();

    // 场景 A: Responses API 拆分返回 30m 与 12h 缓存写入明细 + priority 服务档位 (2.0x) + 1 次 web_search
    // prompt=10000 (其中 cached=2000, w_30m=3000, w_12h=1000 => eff_prompt=4000), completion=1000
    // base = (4000*2.0 + 2000*0.2 + 3000*2.5 + 1000*5.0 + 1000*10.0) / 1M = (8000 + 400 + 7500 + 5000 + 10000)/1M = 0.0309
    // priority * 2.0 = 0.0618; + web_search (1 * 10 / 1000 = 0.01) = 0.0718
    let u_split = UsageTokens {
        prompt: 10000,
        completion: 1000,
        total: 11000,
        has_total_tokens: true,
        cached: 2000,
        cache_write: 4000,
        cache_write_30m: 3000,
        cache_write_12h: 1000,
        web_search: 1,
        ..Default::default()
    };
    let feat_priority = ExtractedFeatures {
        service_tier: Some("priority".into()),
        web_search: Some(1),
        ..Default::default()
    };
    let (cost_a, detail_a) = compute_cost_raw(None, Some(&rule), &u_split, 1.0, &feat_priority);
    assert!((cost_a - 0.0718).abs() < 1e-6, "cost_a={}", cost_a);
    assert!(detail_a.contains("[Priority*2]"), "detail_a={}", detail_a);
    assert!(detail_a.contains("3000写缓(30m)*2.5"), "detail_a={}", detail_a);
    assert!(detail_a.contains("1000写缓(12h)*5"), "detail_a={}", detail_a);
    assert!(detail_a.contains("联网搜索: 1次"), "detail_a={}", detail_a);

    // 场景 B: Chat Completions 仅返回总 cache_write=2000，通过请求特征 cache_ttl="12h" 归入 12h 写缓，且 flex (0.5x)
    let u_chat_12h = UsageTokens {
        prompt: 5000,
        completion: 500,
        total: 5500,
        has_total_tokens: true,
        cached: 1000,
        cache_write: 2000,
        ..Default::default()
    };
    let feat_flex_12h = ExtractedFeatures {
        service_tier: Some("flex".into()),
        cache_ttl: Some("12h".into()),
        ..Default::default()
    };
    // eff_prompt=2000*2.0=4000, cached=1000*0.2=200, w_12h=2000*5.0=10000, comp=500*10.0=5000 => 19200/1M = 0.0192 * 0.5 = 0.0096
    let (cost_b, detail_b) = compute_cost_raw(None, Some(&rule), &u_chat_12h, 1.0, &feat_flex_12h);
    assert!((cost_b - 0.0096).abs() < 1e-6, "cost_b={}", cost_b);
    assert!(detail_b.contains("[Flex*0.5]"), "detail_b={}", detail_b);
    assert!(detail_b.contains("2000写缓(12h)*5"), "detail_b={}", detail_b);

    // 2. 272K 长上下文阶梯模式（如 GPT-5.4：≤272K 输入 2.5/输出 15，>272K 输入 5.0/输出 22.5）
    let mut tiered_rule = make_rule("tokens", "gpt_chat");
    tiered_rule.pricing_tiers = serde_json::json!([
        {
            "max_prompt_tokens": 272.0,
            "prompt_rate": 2.5,
            "completion_rate": 15.0,
            "cached_rate": 0.25,
            "cache_write_rate": 3.125,
            "cache_write_12h_rate": 6.25
        },
        {
            "max_prompt_tokens": 999999.0,
            "prompt_rate": 5.0,
            "completion_rate": 22.5,
            "cached_rate": 0.5,
            "cache_write_rate": 6.25,
            "cache_write_12h_rate": 12.5
        }
    ])
    .to_string();

    let u_long = UsageTokens {
        prompt: 300_000,
        completion: 10_000,
        total: 310_000,
        has_total_tokens: true,
        cached: 100_000,
        ..Default::default()
    };
    // >272K 命中第二档：eff_prompt=200_000*5.0=1_000_000, cached=100_000*0.5=50_000, comp=10_000*22.5=225_000 => 1.275
    let (cost_long, detail_long) =
        compute_cost_raw(None, Some(&tiered_rule), &u_long, 1.0, &ExtractedFeatures::default());
    assert!((cost_long - 1.275).abs() < 1e-6, "cost_long={}", cost_long);
    assert!(detail_long.contains("(>272K输入)"), "detail_long={}", detail_long);

    // 3. 读写缓存均未填(0)且显式设倍率为 1.0 时，缓存统一回退输入单价(2.0)且不乘极速倍率
    let mut plain_gpt = make_rule("tokens", "gpt_chat");
    (plain_gpt.prompt_rate, plain_gpt.completion_rate) = (2.0, 10.0);
    plain_gpt.extended_config = r#"{"service_tier_fast_multiplier":1.0,"service_tier_flex_multiplier":1.0}"#.to_string();
    let (cost_plain, detail_plain) = compute_cost_raw(None, Some(&plain_gpt), &UsageTokens { web_search: 0, ..u_split }, 1.0, &ExtractedFeatures { web_search: Some(0), ..feat_priority });
    // prompt 全量 10000*2.0 + completion 1000*10.0 = 30000 / 1M = 0.03
    assert!((cost_plain - 0.03).abs() < 1e-6, "cost_plain={}", cost_plain);
    assert!(!detail_plain.contains("[Priority"), "detail_plain={}", detail_plain);
}

#[test]
fn test_volc_seedream_pro_mixed_layer_tiers_zero_free_and_moderation_zero() {
    let make_rule = |ext_cfg: &str| {
        serde_json::from_value::<BillingRule>(serde_json::json!({
            "id": 60068,
            "name": "火山Seedream",
            "billing_type": "requests",
            "billing_rule": "volc_seedream_pro",
            "prompt_rate": 0.02,
            "completion_rate": 0.0,
            "cached_rate": 0.0,
            "claude_cache_creation_rate": 0.0,
            "claude_cache_read_rate": 0.0,
            "fixed_rate": 0.0,
            "duration_rate": 0.0,
            "pricing_tiers": r#"[{"max_pixels_wan":261,"rate":0.3,"layer_rate":0.15,"enabled":true},{"max_pixels_wan":500,"rate":0.6,"layer_rate":0.3,"enabled":true}]"#,
            "extended_config": ext_cfg,
            "is_active": 1,
            "is_system": 1,
            "pid": "60068",
            "pricing_type": "requests",
            "sort_order": 0,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z",
            "applied_multiplier": 1.0
        }))
        .unwrap()
    };

    let usage = UsageTokens::default();
    let rule_default_free1 = make_rule(r#"{"free_image_count":1,"layer_pricing_enabled":true}"#);

    // 1. 图层拆分跨像素档：1 张 2K 底图(419.43万->0.30) + 6 张常规子图层 + 1 张细长文字条 420x48(<64px, 2.02万->0.15)
    // 输入 2 张（首张免费，超额 1 张 * 0.02）+ 输出 (0.30 + 7 * 0.15 = 1.35) = 1.37
    let feat_mixed = ExtractedFeatures {
        size: Some("2048x2048".into()),
        output_image_sizes: vec![
            "2048x2048".into(),
            "844x171".into(),
            "744x242".into(),
            "1268x264".into(),
            "1219x162".into(),
            "556x303".into(),
            "932x257".into(),
            "420x48".into(),
        ],
        image_count: Some(8),
        image_ref_count: Some(2),
        layer_decomposition: true,
        ..Default::default()
    };
    let (cost_mixed, detail_mixed) =
        compute_cost_raw(None, Some(&rule_default_free1), &usage, 1.0, &feat_mixed);
    assert!((cost_mixed - 1.37).abs() < 1e-6, "cost_mixed={}", cost_mixed);
    assert!(detail_mixed.starts_with("火山Seedream计费 -> "));
    assert!(detail_mixed.contains("输入图超额:1张(共2张,免费1张)*0.02¤/张"));
    assert!(detail_mixed.contains("1张*命中阶梯(<= 500万像素 图层 单价: 0.3)"));
    assert!(detail_mixed.contains("7张*命中阶梯(<= 261万像素 图层 单价: 0.15)"));

    // 2. free_image_count = 0 时每张输入图均计费，且明细不含“免费0张”
    let rule_free0 = make_rule(r#"{"free_image_count":0,"layer_pricing_enabled":true}"#);
    let (cost_free0, detail_free0) =
        compute_cost_raw(None, Some(&rule_free0), &usage, 1.0, &feat_mixed);
    assert!((cost_free0 - 1.39).abs() < 1e-6, "cost_free0={}", cost_free0);
    assert!(detail_free0.contains("输入图:2张*0.02¤/张"), "detail_free0={}", detail_free0);
    assert!(!detail_free0.contains("免费0张"));

    // 3. 审核拦截未成功输出图片（image_count = Some(0)）时不计费
    let feat_blocked = ExtractedFeatures {
        size: Some("2048x2048".into()),
        image_count: Some(0),
        image_ref_count: Some(2),
        layer_decomposition: true,
        ..Default::default()
    };
    let (cost_blocked, detail_blocked) =
        compute_cost_raw(None, Some(&rule_default_free1), &usage, 1.0, &feat_blocked);
    assert!(cost_blocked.abs() < 1e-9, "cost_blocked={}", cost_blocked);
    assert!(detail_blocked.contains("未成功输出图片"));
}

#[test]
fn test_claude_tiered_haiku_5_5_and_fast_mode_and_web_search() {
    use crate::relay::usage_extractor::enrich_features_from_response;
    let default_feat = ExtractedFeatures::default();
    let eval = |r: &_, u: &_, f: &_| compute_cost_raw(None, Some(r), u, 1.0, f);

    // 1. Claude Haiku 5.5 官方 100K 输入上下文阶梯（≤100K 与 >100K 全项 5 倍跳升）
    let mut haiku = make_rule("tokens", "claude");
    haiku.pricing_tiers = r#"[
        {"max_prompt_tokens":100,"prompt_rate":0.1,"completion_rate":0.5,"cached_rate":0.01,"cache_write_rate":0.125,"cache_write_1h_rate":0.2},
        {"max_prompt_tokens":1000,"prompt_rate":0.5,"completion_rate":2.5,"cached_rate":0.05,"cache_write_rate":0.625,"cache_write_1h_rate":1.0}
    ]"#
    .to_string();

    // 场景 A：总输入 = 20K 未缓存 + 30K 读缓 + 10K 写缓 = 60K (≤100K 命中首档)
    let u_short = UsageTokens {
        prompt: 20_000,
        completion: 2_000,
        cached: 30_000,
        cache_creation: 10_000,
        cache_creation_1h: 4_000,
        ..Default::default()
    };
    let (cost_short, desc_short) = eval(&haiku, &u_short, &default_feat);
    assert!((cost_short - 0.00485).abs() < 1e-8, "cost={cost_short}");
    assert!(desc_short.contains("Token 计费(≤100K输入)"), "{desc_short}");
    assert_eq!(super::tokens::parse_cache_creation(&desc_short), 10_000);

    // 场景 B：Anthropic 原生语义 input=10K + 读缓80K + 写缓20K = 110K (>100K 命中第二档)
    let u_long = UsageTokens {
        prompt: 10_000,
        completion: 4_000,
        cached: 80_000,
        cache_creation: 20_000,
        cache_creation_1h: 5_000,
        ..Default::default()
    };
    let (cost_long, desc_long) = eval(&haiku, &u_long, &default_feat);
    assert!((cost_long - 0.033375).abs() < 1e-8, "cost={cost_long}");
    assert!(desc_long.contains("Token 计费(>100K输入)"), "{desc_long}");
    assert_eq!(super::tokens::parse_cache_creation(&desc_long), 20_000);

    // 场景 C：OpenAI 聚合子集语义（prompt_tokens=110K 含子集），结果与场景 B 完全一致
    let u_oai = UsageTokens {
        prompt: 110_000,
        total: 114_000,
        has_total_tokens: true,
        ..u_long
    };
    assert!((eval(&haiku, &u_oai, &default_feat).0 - cost_long).abs() < 1e-9);

    // 2. Claude Opus 5.5 Fast Mode (2.0x) + 原生 server_tool_use.web_search_requests + 未填写缓回退输入单价
    let mut opus = make_rule("tokens", "claude");
    (opus.prompt_rate, opus.completion_rate, opus.claude_cache_read_rate) = (4.0, 20.0, 0.2);
    opus.extended_config = r#"{"web_search_rate":10.0}"#.to_string();

    let resp_fast = r#"{"usage":{"input_tokens":1000,"output_tokens":500,"cache_read_input_tokens":10000,"cache_creation_input_tokens":2000,"cache_creation":{"ephemeral_1h_input_tokens":1000},"speed":"fast","server_tool_use":{"web_search_requests":2}}}"#;
    let mut feat_fast = ExtractedFeatures::default();
    let u_fast = enrich_features_from_response(&mut feat_fast, resp_fast);
    assert_eq!(feat_fast.service_tier.as_deref(), Some("fast"));
    assert_eq!(feat_fast.web_search, Some(2));

    let (cost_fast, desc_fast) = eval(&opus, &u_fast, &feat_fast);
    assert!((cost_fast - 0.068).abs() < 1e-8, "cost={cost_fast}");
    assert!(desc_fast.contains("[Fast*2]") && desc_fast.contains("联网搜索: 2次"), "{desc_fast}");
    assert!(desc_fast.contains("1000创建*4") && desc_fast.contains("1000创建(1h)*4"), "{desc_fast}");

    // 3. 显式将极速倍率设为 1.0（界面清空关闭倍率）时按原价结算且不附带 [Fast*1]
    opus.extended_config = r#"{"service_tier_fast_multiplier":1.0}"#.to_string();
    feat_fast.web_search = Some(0);
    let (cost_no_mult, desc_no_mult) = eval(&opus, &UsageTokens { web_search: 0, ..u_fast }, &feat_fast);
    assert!((cost_no_mult - 0.024).abs() < 1e-8, "cost={cost_no_mult}");
    assert!(!desc_no_mult.contains("[Fast"), "{desc_no_mult}");
}

#[test]
fn test_all_token_rules_unset_cache_fallback_to_input_rate_zero_loss() {
    let default_feat = ExtractedFeatures::default();

    // OpenAI 子集格式：总输入 10_000（含 4_000 读缓 + 3_000 写缓，纯新输入 3_000），输出 1_000
    let u_oai = UsageTokens {
        prompt: 10_000,
        completion: 1_000,
        total: 11_000,
        has_total_tokens: true,
        cached: 4_000,
        cache_write: 3_000,
        cache_write_30m: 2_000,
        cache_write_12h: 1_000,
        ..Default::default()
    };
    // Anthropic 分离格式：新输入 3_000 + 独立读缓 4_000 + 独立写缓 3_000(含 1_000 1h) = 总输入 10_000，输出 1_000
    let u_ant = UsageTokens {
        prompt: 3_000,
        completion: 1_000,
        has_total_tokens: false,
        cached: 4_000,
        cache_creation: 3_000,
        cache_creation_1h: 1_000,
        ..Default::default()
    };

    // 当输入价 = 10.0/1M、输出价 = 30.0/1M 且所有缓存费率均未填(0)时：
    // 无论哪种规则、哪种协议，总费用必须严格等于 (10_000 * 10 + 1_000 * 30) / 1M = 0.13 元，绝不少收 1 分钱！
    let expected = 0.13;

    // 1) standard / claude / gpt_chat / gemini / kimi_chat / glm_5_3 单级模式（缓存全未填，倍率关停为 1.0）
    for rule_name in ["standard", "claude", "gpt_chat", "gemini", "kimi_chat", "glm_5_3"] {
        let mut r = make_rule("tokens", rule_name);
        (r.prompt_rate, r.completion_rate) = (10.0, 30.0);
        r.extended_config = r#"{"service_tier_fast_multiplier":1.0,"service_tier_flex_multiplier":1.0}"#.into();

        let (c_oai, d_oai) = compute_cost_raw(None, Some(&r), &u_oai, 1.0, &default_feat);
        assert!((c_oai - expected).abs() < 1e-8, "rule={rule_name} oai cost={c_oai} detail={d_oai}");

        if rule_name != "glm_5_3" {
            let (c_ant, d_ant) = compute_cost_raw(None, Some(&r), &u_ant, 1.0, &default_feat);
            assert!((c_ant - expected).abs() < 1e-8, "rule={rule_name} ant cost={c_ant} detail={d_ant}");
        }
    }

    // 2) tiered / claude(阶梯) / gpt_chat(阶梯) / gemini(阶梯) / doubao_chat(阶梯)：缓存与音频费率全留空(0)
    let u_with_audio = UsageTokens { audio_tokens: 1_000, audio_cached_tokens: 500, ..u_oai };
    for rule_name in ["tiered", "claude", "gpt_chat", "gemini", "doubao_chat"] {
        let mut r = make_rule("tokens", rule_name);
        r.pricing_tiers = r#"[{"max_prompt_tokens":5.0,"prompt_rate":2.0,"completion_rate":6.0,"cached_rate":0.0,"cache_write_rate":0.0,"cache_write_1h_rate":0.0,"cache_write_12h_rate":0.0,"audio_prompt_rate":0.0,"audio_cached_rate":0.0},{"max_prompt_tokens":100.0,"prompt_rate":10.0,"completion_rate":30.0,"cached_rate":0.0,"cache_write_rate":0.0,"cache_write_1h_rate":0.0,"cache_write_12h_rate":0.0,"audio_prompt_rate":0.0,"audio_cached_rate":0.0}]"#.into();

        let (c_oai, d_oai) = compute_cost_raw(None, Some(&r), &u_with_audio, 1.0, &default_feat);
        // 总输入 10K > 5K 命中第二档(10/30)，缓存与音频未填均回退 10.0 => 0.13
        assert!((c_oai - expected).abs() < 1e-8, "tiered rule={rule_name} oai cost={c_oai} detail={d_oai}");

        // Anthropic 分离语义下总输入 3K+4K+3K=10K > 5K 同样命中第二档(10/30)且独立缓存全额按输入价计费 => 0.13
        let (c_ant, d_ant) = compute_cost_raw(None, Some(&r), &u_ant, 1.0, &default_feat);
        assert!((c_ant - expected).abs() < 1e-8, "tiered rule={rule_name} ant cost={c_ant} detail={d_ant}");
    }

    // 3) gpt_billing：仅启用文本/图片输入与图片输出，未启用缓存开关时，命中缓存仍按输入价全额计费
    let mut r_gpt_img = make_rule("tokens", "gpt_billing");
    r_gpt_img.extended_config = r#"{"gpt_config":{"input_text":{"enabled":true,"rate":10.0},"input_image":{"enabled":true,"rate":20.0},"cached_input_text":{"enabled":false,"rate":0.0},"cached_input_image":{"enabled":false,"rate":0.0},"output_image":{"enabled":true,"rate":30.0}}}"#.into();
    let u_img_cached = UsageTokens {
        prompt: 10_000,
        image_tokens: 4_000, // 文本 6_000，图片 4_000
        cached: 3_000,       // 命中缓存 3_000
        completion: 1_000,
        total: 11_000,
        has_total_tokens: true,
        ..Default::default()
    };
    // 无参考图时 3_000 缓存在文本侧：因 cached_input_text 未启用，6_000 文本输入全按 10.0 + 4_000 图片输入*20.0 + 1_000 输出*30.0 = 0.17
    let (c_txt_cache, _) = compute_cost_raw(None, Some(&r_gpt_img), &u_img_cached, 1.0, &default_feat);
    assert!((c_txt_cache - 0.17).abs() < 1e-8, "gpt_billing unset text cache cost={c_txt_cache}");
    // 有参考图时 3_000 缓存在图片侧：因 cached_input_image 未启用，仍按图片输入 20.0 全额计费 = 0.17
    let feat_img_ref = ExtractedFeatures { has_image_ref: true, ..Default::default() };
    let (c_img_cache, _) = compute_cost_raw(None, Some(&r_gpt_img), &u_img_cached, 1.0, &feat_img_ref);
    assert!((c_img_cache - 0.17).abs() < 1e-8, "gpt_billing unset image cache cost={c_img_cache}");
}

#[test]
fn test_gemini_billing_full_dimensions() {
    // 1) Gemini 4 Neon：单级 + 0.05x 读缓 + 1.25x 写缓 + Priority 1.8x + Grounding per_query($14/1k)
    let mut r4 = make_rule("tokens", "gemini");
    (r4.prompt_rate, r4.completion_rate, r4.cached_rate) = (3.0, 15.0, 0.15);
    r4.extended_config = serde_json::json!({
        "cache_write_rate": 3.75,
        "service_tier_fast_multiplier": 1.8,
        "service_tier_flex_multiplier": 0.5,
        "web_search_rate": 14.0,
        "grounding_billing_mode": "per_query"
    })
    .to_string();
    let u4 = UsageTokens {
        prompt: 100_000, // 含 40K 读缓 + 20K 写缓 → 40K 纯输入
        completion: 10_000,
        total: 110_000,
        has_total_tokens: true,
        cached: 40_000,
        cache_write: 20_000,
        web_search: 3,
        ..Default::default()
    };
    let feat_prio = ExtractedFeatures {
        service_tier: Some("priority".to_string()),
        web_search: Some(3),
        ..Default::default()
    };
    let (c4, d4) = compute_cost_raw(None, Some(&r4), &u4, 1.0, &feat_prio);
    // Token 基准 = (40K*3 + 40K*0.15 + 20K*3.75 + 10K*15)/1M = (0.12 + 0.006 + 0.075 + 0.15) = 0.351
    // 乘 Priority 1.8x = 0.6318；加联网搜索 3*14/1000 = 0.042（不乘档位倍率）=> 0.6738
    assert!((c4 - 0.6738).abs() < 1e-8, "c4={c4} d4={d4}");
    assert!(d4.contains("[Priority*1.8]") && d4.contains("20000写缓*3.75"));
    assert_eq!(crate::relay::pricing::tokens::parse_cache_creation(&d4), 20_000);

    // 2) Gemini 3.1 Pro：200K 上下文阶梯 + Flex 0.5x
    let mut r3 = make_rule("tokens", "gemini");
    r3.pricing_tiers = serde_json::json!([
        { "max_prompt_tokens": 200.0, "prompt_rate": 2.0, "completion_rate": 12.0, "cached_rate": 0.2 },
        { "max_prompt_tokens": 1000.0, "prompt_rate": 4.0, "completion_rate": 18.0, "cached_rate": 0.4 }
    ])
    .to_string();
    r3.extended_config = r#"{"service_tier_flex_multiplier":0.5}"#.into();
    let u3_long = UsageTokens {
        prompt: 250_000,
        completion: 10_000,
        total: 260_000,
        has_total_tokens: true,
        cached: 100_000,
        ..Default::default()
    };
    let feat_flex = ExtractedFeatures {
        service_tier: Some("flex".to_string()),
        ..Default::default()
    };
    let (c3, d3) = compute_cost_raw(None, Some(&r3), &u3_long, 1.0, &feat_flex);
    // >200K 档位：(150K*4 + 100K*0.4 + 10K*18)/1M * 0.5 = 0.82 * 0.5 = 0.41
    assert!((c3 - 0.41).abs() < 1e-8, "c3={c3} d3={d3}");
    assert!(d3.contains("(>200K输入)") && d3.contains("[Flex*0.5]"));

    // 3) Gemini 2.5 Flash：音频输入/缓存分离 + Grounding per_prompt($35/1k，3 条查询钳制为 1 次)
    let mut r25 = make_rule("tokens", "gemini");
    (r25.prompt_rate, r25.completion_rate, r25.cached_rate) = (0.3, 2.5, 0.03);
    r25.extended_config = serde_json::json!({
        "audio_prompt_rate": 1.0,
        "audio_cached_rate": 0.1,
        "web_search_rate": 35.0,
        "grounding_billing_mode": "per_prompt"
    })
    .to_string();
    let u25 = UsageTokens {
        prompt: 100_000, // 读缓 30K（含 10K 音频缓存），非缓存 70K（含 20K 音频输入 → 50K 文本输入）
        completion: 10_000,
        total: 110_000,
        has_total_tokens: true,
        cached: 30_000,
        audio_tokens: 20_000,
        audio_cached_tokens: 10_000,
        web_search: 3,
        ..Default::default()
    };
    let feat_ws = ExtractedFeatures { web_search: Some(3), ..Default::default() };
    let (c25, d25) = compute_cost_raw(None, Some(&r25), &u25, 1.0, &feat_ws);
    // (50K*0.3 + 20K*1.0 + 20K*0.03 + 10K*0.1 + 10K*2.5)/1M + 1*35/1000 = 0.0616 + 0.035 = 0.0966
    assert!((c25 - 0.0966).abs() < 1e-8, "c25={c25} d25={d25}");
    assert!(d25.contains("联网搜索: 1次*35¤/千次"));

    // 4) Nano Banana 2：读缓 + 文本/思考输出 + 图片输出($60/1M) + Priority 1.8x
    let mut r_nb = make_rule("tokens", "gemini");
    (r_nb.prompt_rate, r_nb.completion_rate, r_nb.cached_rate) = (0.5, 3.0, 0.05);
    r_nb.extended_config = serde_json::json!({
        "image_completion_rate": 60.0,
        "service_tier_fast_multiplier": 1.8
    })
    .to_string();
    let u_nb = UsageTokens {
        prompt: 20_000, // 10K 读缓 + 10K 输入
        completion: 2_680, // 1K 文本/思考 + 1680 图片输出
        total: 22_680,
        has_total_tokens: true,
        cached: 10_000,
        output_image_tokens: 1_680,
        reasoning_tokens: 500,
        ..Default::default()
    };
    let (c_nb, d_nb) = compute_cost_raw(None, Some(&r_nb), &u_nb, 1.0, &feat_prio);
    // (10K*0.5 + 10K*0.05 + 1000*3.0 + 1680*60.0)/1M * 1.8 = 0.1093 * 1.8 = 0.19674
    assert!((c_nb - 0.19674).abs() < 1e-8, "c_nb={c_nb} d_nb={d_nb}");
    assert!(d_nb.contains("1680图片输出*60"));
}

#[test]
fn test_multimodal_merges_text_and_reasoning_completion_detail() {
    let mut rule = make_rule("tokens", "multimodal");
    rule.prompt_rate = 0.1;
    rule.completion_rate = 0.05;
    rule.extended_config = serde_json::json!({
        "image_prompt_rate": 0.2,
        "image_completion_rate": 0.4
    })
    .to_string();

    let usage = UsageTokens {
        prompt: 23,
        completion: 489 + 980 + 1120,
        total: 23 + 489 + 980 + 1120,
        has_total_tokens: true,
        output_image_tokens: 1120,
        reasoning_tokens: 980,
        ..Default::default()
    };

    let (cost, detail) = compute_cost_raw(None, Some(&rule), &usage, 1.0, &ExtractedFeatures::default());
    let expected = (23.0 * 0.1 + 1469.0 * 0.05 + 1120.0 * 0.4) / 1_000_000.0;
    assert!((cost - expected).abs() < 1e-10, "cost={cost} detail={detail}");
    assert!(detail.contains("23文本输入*0.1"), "detail={detail}");
    assert!(detail.contains("1469文本输出*0.05"), "detail={detail}");
    assert!(detail.contains("1120图片输出*0.4"), "detail={detail}");
    assert!(!detail.contains("思考"), "detail={detail}");
}

#[test]
fn test_billing_rule_has_cache_read_and_split_discount() {
    // 1. 探测规则是否包含显式缓存读取项
    let mut std_plain = make_rule("tokens", "standard");
    std_plain.prompt_rate = 3.0;
    std_plain.completion_rate = 15.0;
    assert!(!billing_rule_has_cache_read(&std_plain));

    let mut std_cached = std_plain.clone();
    std_cached.cached_rate = 0.3;
    assert!(billing_rule_has_cache_read(&std_cached));

    let mut claude_rule = make_rule("tokens", "claude");
    claude_rule.prompt_rate = 3.0;
    claude_rule.completion_rate = 15.0;
    claude_rule.claude_cache_read_rate = 0.3;
    claude_rule.claude_cache_creation_rate = 3.75;
    assert!(billing_rule_has_cache_read(&claude_rule));

    let mut gpt_rule = make_rule("tokens", "gpt_chat");
    gpt_rule.prompt_rate = 2.0;
    gpt_rule.completion_rate = 8.0;
    gpt_rule.cached_rate = 0.5;
    assert!(billing_rule_has_cache_read(&gpt_rule));

    let mut req_rule = make_rule("requests", "standard");
    req_rule.cached_rate = 0.5;
    assert!(!billing_rule_has_cache_read(&req_rule));

    // 2. Claude 独立缓存读取折扣：常规项 0.5x，缓存读取 1.0x（不打折）
    let u_claude = UsageTokens {
        prompt: 1_000_000,
        completion: 500_000,
        cached: 2_000_000,
        cache_write: 100_000,
        total: 3_600_000,
        has_total_tokens: true,
        cache_creation: 100_000,
        ..Default::default()
    };
    let split = compute_cost_raw_split(
        None,
        Some(&claude_rule),
        &u_claude,
        0.5,
        Some(1.0),
        &ExtractedFeatures::default(),
    );
    // regular_raw = 1M*3.0 + 0.5M*15.0 + 0.1M*3.75 = 10.875; cache_read_raw = 2M*0.3 = 0.6
    assert!((split.regular_raw - 10.875).abs() < 1e-9);
    assert!((split.cache_read_raw - 0.6).abs() < 1e-9);
    let expected = 10.875 * 0.5 + 0.6 * 1.0;
    assert!((split.cost - expected).abs() < 1e-9, "cost={}", split.cost);

    // 3. GPT-Chat 含服务等级加速倍率 (fast 2.0x) 时，常规与缓存读取独立折扣同样生效
    gpt_rule.extended_config = serde_json::json!({
        "service_tier_priority_multiplier": 2.0
    })
    .to_string();
    let u_gpt = UsageTokens {
        prompt: 1_500_000, // OpenAI 口径：含 500K 读缓 -> 净输入 1M
        completion: 500_000,
        cached: 500_000,
        total: 2_000_000,
        has_total_tokens: true,
        ..Default::default()
    };
    let feat_prio = ExtractedFeatures {
        service_tier: Some("priority".into()),
        ..Default::default()
    };
    let split_gpt = compute_cost_raw_split(None, Some(&gpt_rule), &u_gpt, 0.6, Some(0.9), &feat_prio);
    // regular_raw = (1M*2 + 0.5M*8) * 2 = 12.0; cache_read_raw = (0.5M*0.5) * 2 = 0.5
    assert!((split_gpt.regular_raw - 12.0).abs() < 1e-9);
    assert!((split_gpt.cache_read_raw - 0.5).abs() < 1e-9);
    assert!((split_gpt.cost - (12.0 * 0.6 + 0.5 * 0.9)).abs() < 1e-9);

    // 4. 未配缓存读取单价（回退按输入价计费）时，读缓归入常规项、不走缓存读取独立折扣
    let u_fallback = UsageTokens {
        prompt: 1_000_000,
        completion: 0,
        cached: 500_000,
        total: 1_000_000,
        has_total_tokens: true,
        ..Default::default()
    };
    let split_fb = compute_cost_raw_split(
        None,
        Some(&std_plain),
        &u_fallback,
        0.5,
        Some(1.0),
        &ExtractedFeatures::default(),
    );
    assert!((split_fb.cache_read_raw).abs() < 1e-9);
    assert!((split_fb.cost - 3.0 * 0.5).abs() < 1e-9);
}

#[test]
fn test_volc_audio_gen_1_5_task_pricing_and_fallback_guard() {
    let mut rule = make_rule("duration", "volc_audio_gen");
    rule.duration_rate = 6.0;
    rule.extended_config = serde_json::json!({
        "duration_unit": "minute",
        "price_table": {
            "text": 1.0,
            "ref_no_video": 1.0,
            "ref_video": 6.0,
            "dubbing": 4.0,
            "separate": 0.35
        }
    })
    .to_string();
    let usage = UsageTokens::default();

    // 1. 5 类官方任务精确命中 + 整秒向上取整 ÷ 60
    let (c_text, d_text) = compute_cost(
        None,
        Some(&rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            duration_seconds: Some(60.0),
            audio_task: Some("text".into()),
            ..Default::default()
        },
    );
    assert!((c_text - 1.0).abs() < 1e-6, "c_text={c_text} d={d_text}");
    assert!(d_text.contains("/分钟"), "d={d_text}");

    // 3200ms (3.2s) 向上取整为 4s，参考含视频 6 元/分 → 4/60 * 6.0 = 0.4 元
    let (c_vid, d_vid) = compute_cost(
        None,
        Some(&rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            duration_seconds: Some(3.2),
            audio_task: Some("ref_video".into()),
            ..Default::default()
        },
    );
    assert!((c_vid - 0.4).abs() < 1e-6, "c_vid={c_vid} d={d_vid}");
    assert!(d_vid.contains("参考(含视频)"), "d={d_vid}");

    // 视频翻配 4 元/分，30 秒 → 2.0 元
    let (c_dub, _) = compute_cost(
        None,
        Some(&rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            duration_seconds: Some(30.0),
            audio_task: Some("dubbing".into()),
            ..Default::default()
        },
    );
    assert!((c_dub - 2.0).abs() < 1e-6, "c_dub={c_dub}");

    // 音频分轨 0.35 元/分，3 轨合计 180 秒 (3 分钟) → 1.05 元
    let (c_sep, _) = compute_cost(
        None,
        Some(&rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            duration_seconds: Some(180.0),
            audio_task: Some("separate".into()),
            ..Default::default()
        },
    );
    assert!((c_sep - 1.05).abs() < 1e-6, "c_sep={c_sep}");

    // 2. 未知/缺失任务类型强制兜底全表最高价（6.00 元/分）防击穿
    let (c_unk, d_unk) = compute_cost(
        None,
        Some(&rule),
        &usage,
        0.5,
        &ExtractedFeatures {
            duration_seconds: Some(60.0),
            audio_task: None,
            ..Default::default()
        },
    );
    assert!((c_unk - 3.0).abs() < 1e-6, "c_unk={c_unk} d={d_unk}");
    assert!(d_unk.contains("兜底最高价"), "d={d_unk}");
}

#[test]
fn test_happywan_video_seconds_io_billing() {
    let std_tiers = r#"[
        {"resolution":"480P","input_rate":0.3,"rate":0.3,"enabled":true},
        {"resolution":"720P","input_rate":0.6,"rate":0.6,"enabled":true},
        {"resolution":"1080P","input_rate":1.2,"rate":1.2,"enabled":true}
    ]"#;
    let prime_tiers = r#"[
        {"resolution":"480P","input_rate":0.27,"rate":0.45,"enabled":true},
        {"resolution":"720P","input_rate":0.54,"rate":0.9,"enabled":true},
        {"resolution":"1080P","input_rate":1.08,"rate":1.8,"enabled":true}
    ]"#;
    let ext = r#"{"free_image_count":0}"#;
    let mut r_std = make_rule("duration", "video_seconds_io");
    r_std.pricing_tiers = std_tiers.to_string();
    r_std.extended_config = ext.to_string();
    let mut r_prime = make_rule("duration", "video_seconds_io");
    r_prime.pricing_tiers = prime_tiers.to_string();
    r_prime.extended_config = ext.to_string();

    // 1. HappyWan 标准版无输入视频（720p, 10s）：prompt_rate=0 且无输入视频时，不输出冗余输入图与输入秒文案
    let f_no_in = ExtractedFeatures {
        duration_seconds: Some(10.0),
        resolution: Some("720p".into()),
        image_ref_count: Some(5),
        ..Default::default()
    };
    let (c1, d1) = compute_cost(None, Some(&r_std), &UsageTokens::default(), 1.0, &f_no_in);
    assert!((c1 - 6.0).abs() < 1e-6, "c1={c1} d1={d1}");
    assert_eq!(d1, "视频秒价(输入/生成) 命中分辨率 720P -> (生成:10秒*0.6)*1.00倍率");

    // 2. HappyWan-Prime 有输入视频（1080p, 输入 3.2s->4s, 输出 7.4s->8s）
    let f_with_in = ExtractedFeatures {
        duration_seconds: Some(7.4),
        video_ref_seconds: Some(3.2),
        has_video: true,
        resolution: Some("1080p".into()),
        ..Default::default()
    };
    let (c2, d2) = compute_cost(None, Some(&r_prime), &UsageTokens::default(), 1.0, &f_with_in);
    // 8*1.8 + 4*1.08 = 14.4 + 4.32 = 18.72
    assert!((c2 - 18.72).abs() < 1e-6, "c2={c2} d2={d2}");
    assert_eq!(
        d2,
        "视频秒价(输入/生成) 命中分辨率 1080P -> (生成:8秒*1.8 + 输入:4秒*1.08)*1.00倍率"
    );

    // 3. 未命中/缺省分辨率：强制兜底最高阶梯（1080P）防击穿
    let f_none_res = ExtractedFeatures {
        duration_seconds: Some(5.0),
        resolution: None,
        ..Default::default()
    };
    let (c3, d3) = compute_cost(None, Some(&r_prime), &UsageTokens::default(), 1.0, &f_none_res);
    assert!((c3 - 9.0).abs() < 1e-6, "c3={c3} d3={d3}");
    assert!(d3.contains("兜底最高阶梯(1080P)"), "d3={d3}");

    // 4. 自适应时长 -1 预扣上限 10s
    assert_eq!(pre_deduct_video_seconds(Some(-1.0)), 10.0);
}

#[test]
fn test_doubao_chat_flex_and_messages_separate_cache() {
    let mut r = make_rule("tokens", "doubao_chat");
    r.pricing_tiers = serde_json::json!([
        {
            "max_prompt_tokens": 32.0,
            "prompt_rate": 0.8,
            "completion_rate": 2.0,
            "cached_rate": 0.16,
            "audio_prompt_rate": 10.0,
            "audio_cached_rate": 2.0
        },
        {
            "max_prompt_tokens": 256.0,
            "prompt_rate": 1.6,
            "completion_rate": 4.0,
            "cached_rate": 0.32,
            "audio_prompt_rate": 20.0,
            "audio_cached_rate": 4.0
        }
    ])
    .to_string();

    let u_oai = UsageTokens {
        prompt: 10_000,
        completion: 1_000,
        total: 11_000,
        has_total_tokens: true,
        cached: 2_000,
        audio_tokens: 1_000,
        audio_cached_tokens: 500,
        web_search: 1,
        ..Default::default()
    };
    let f_flex = ExtractedFeatures {
        service_tier: Some("flex".into()),
        web_search: Some(1),
        ..Default::default()
    };

    // 1. 未配置 flex_*_rate 时缺省降级为常规费率（零静默低优折扣）
    let (cost_default, detail_default) = compute_cost_raw(None, Some(&r), &u_oai, 1.0, &f_flex);
    // (7000*0.8 + 1000*10 + 1500*0.16 + 500*2 + 1000*2) / 1M = 0.01884
    assert!((cost_default - 0.01884).abs() < 1e-8, "cost={cost_default}");
    assert!(detail_default.contains("Token 阶梯[常规]"), "detail={detail_default}");

    // 2. 配置独立 flex_*_rate（缓存未填时自动继承常规 cached_rate），配合 web_search 与双轨拆账精准
    r.pricing_tiers = serde_json::json!([
        {
            "max_prompt_tokens": 32.0,
            "prompt_rate": 0.8,
            "completion_rate": 2.0,
            "cached_rate": 0.16,
            "audio_prompt_rate": 10.0,
            "audio_cached_rate": 2.0,
            "flex_prompt_rate": 0.4,
            "flex_completion_rate": 1.0,
            "flex_audio_prompt_rate": 5.0
        },
        {
            "max_prompt_tokens": 256.0,
            "prompt_rate": 1.6,
            "completion_rate": 4.0,
            "cached_rate": 0.32,
            "audio_prompt_rate": 20.0,
            "audio_cached_rate": 4.0
        }
    ])
    .to_string();
    r.extended_config = r#"{"web_search_rate":20.0}"#.into();
    let split = compute_cost_raw_split(None, Some(&r), &u_oai, 0.8, Some(1.0), &f_flex);
    // regular_raw = (7000*0.4 + 1000*5 + 1000*1) / 1M + 0.02 = 0.0288
    // cache_read_raw = (1500*0.16 + 500*2) / 1M = 0.00124
    // cost = 0.0288 * 0.8 + 0.00124 * 1.0 = 0.02428
    assert!((split.regular_raw - 0.0288).abs() < 1e-8, "regular_raw={}", split.regular_raw);
    assert!((split.cache_read_raw - 0.00124).abs() < 1e-8, "cache_read_raw={}", split.cache_read_raw);
    assert!((split.cost - 0.02428).abs() < 1e-8, "cost={}", split.cost);
    assert!(split.detail.contains("Token 阶梯[低优]"), "detail={}", split.detail);
    assert!(split.detail.contains("联网搜索: 1次*20"), "detail={}", split.detail);

    // 3. 显式配置 flex_cached_rate / flex_audio_cached_rate 独立生效且被读缓存开关识别
    let mut r_flex_cache = make_rule("tokens", "doubao_chat");
    r_flex_cache.pricing_tiers = serde_json::json!([{
        "max_prompt_tokens": 32.0,
        "prompt_rate": 0.8,
        "completion_rate": 2.0,
        "flex_prompt_rate": 0.4,
        "flex_completion_rate": 1.0,
        "flex_cached_rate": 0.12,
        "flex_audio_prompt_rate": 5.0,
        "flex_audio_cached_rate": 1.5
    }])
    .to_string();
    assert!(billing_rule_has_cache_read(&r_flex_cache));
    let split_fc = compute_cost_raw_split(None, Some(&r_flex_cache), &u_oai, 1.0, None, &f_flex);
    assert!((split_fc.regular_raw - 0.0088).abs() < 1e-8, "regular={}", split_fc.regular_raw);
    assert!((split_fc.cache_read_raw - 0.00093).abs() < 1e-8, "cache={}", split_fc.cache_read_raw);
    assert!((split_fc.cost - 0.00973).abs() < 1e-8, "cost={}", split_fc.cost);

    // 4. 常规与低优读缓均未填(0)时，回退当档低优输入价防漏收
    let mut r_no_cache = make_rule("tokens", "doubao_chat");
    r_no_cache.pricing_tiers = serde_json::json!([{
        "max_prompt_tokens": 32.0,
        "prompt_rate": 0.8,
        "completion_rate": 2.0,
        "audio_prompt_rate": 10.0,
        "flex_prompt_rate": 0.4,
        "flex_completion_rate": 1.0,
        "flex_audio_prompt_rate": 5.0
    }])
    .to_string();
    let (cost_no_cache, _) = compute_cost_raw(None, Some(&r_no_cache), &u_oai, 1.0, &f_flex);
    // (7000*0.4 + 1000*5 + 1500*0.4 + 500*5 + 1000*1) / 1M = 0.0119
    assert!((cost_no_cache - 0.0119).abs() < 1e-8, "cost_no_cache={cost_no_cache}");

    // 5. Messages API 分离缓存语义（has_total_tokens=false）：总输入 = 10K + 50K = 60K 命中第二档，且未缓存 10K 绝不归零
    let u_msg = UsageTokens {
        prompt: 10_000,
        completion: 2_000,
        cached: 50_000,
        has_total_tokens: false,
        ..Default::default()
    };
    let (cost_msg, detail_msg) = compute_cost_raw(None, Some(&r), &u_msg, 1.0, &ExtractedFeatures::default());
    // (10000*1.6 + 50000*0.32 + 2000*4) / 1M = 0.04
    assert!((cost_msg - 0.04).abs() < 1e-8, "cost_msg={cost_msg} detail={detail_msg}");
    assert!(detail_msg.contains("(≤256K输入)"), "detail={detail_msg}");
    assert!(detail_msg.contains("10000非音频输入*1.6") && detail_msg.contains("50000非音频缓存*0.32"), "detail={detail_msg}");
}

#[test]
fn test_volc_image_enhance_version_pricing_and_guard() {
    let mut rule = make_rule("requests", "volc_image_enhance");
    rule.fixed_rate = 240.0;
    rule.extended_config = crate::db::migrations::helpers::volc_mediakit_image::VIE_ENHANCE_EXT_CONFIG.to_string();
    let usage = UsageTokens::default();

    // 1. 缺省 tool_version 走 standard（6 元/千次 = 0.006）
    let (c_def, d_def) = compute_cost(None, Some(&rule), &usage, 1.0, &ExtractedFeatures::default());
    assert!((c_def - 0.006).abs() < 1e-6, "c_def={c_def} d={d_def}");
    assert!(d_def.contains("/千次") && d_def.contains("标准"), "d={d_def}");

    // 2. professional（36 元/千次 = 0.036）与 max（240 元/千次 = 0.24），含大小写归一与折扣乘法
    let (c_pro, d_pro) = compute_cost(
        None,
        Some(&rule),
        &usage,
        1.0,
        &ExtractedFeatures {
            tool_version: Some("PROFESSIONAL".into()),
            ..Default::default()
        },
    );
    assert!((c_pro - 0.036).abs() < 1e-6, "c_pro={c_pro} d={d_pro}");
    assert!(d_pro.contains("专业版"), "d={d_pro}");

    let (c_max, d_max) = compute_cost(
        None,
        Some(&rule),
        &usage,
        0.5,
        &ExtractedFeatures {
            tool_version: Some("max".into()),
            ..Default::default()
        },
    );
    assert!((c_max - 0.12).abs() < 1e-6, "c_max={c_max} d={d_max}");
    assert!(d_max.contains("大模型增强版"), "d={d_max}");

    // 3. 未知档位兜底全表未禁用最高价防击穿（禁用 max 后最高为 professional=36）
    let mut rule_no_max = rule.clone();
    rule_no_max.extended_config = serde_json::json!({
        "request_unit": "per_1k",
        "price_table": { "standard": 6, "professional": 36, "max": 240 },
        "price_table_disabled": ["max"]
    })
    .to_string();
    let (c_unk, d_unk) = compute_cost(
        None,
        Some(&rule_no_max),
        &usage,
        1.0,
        &ExtractedFeatures {
            tool_version: Some("ultra".into()),
            ..Default::default()
        },
    );
    assert!((c_unk - 0.036).abs() < 1e-6, "c_unk={c_unk} d={d_unk}");
    assert!(d_unk.contains("兜底最高价"), "d={d_unk}");

    // 4. 前置启用门禁：默认/启用档放行，禁用档与未知档拦截，非该规则直接放行
    assert!(super::requests::check_tool_version_enabled(Some(&rule), None).is_ok());
    assert!(super::requests::check_tool_version_enabled(Some(&rule), Some("MAX")).is_ok());
    assert!(super::requests::check_tool_version_enabled(Some(&rule_no_max), Some("professional")).is_ok());
    assert!(super::requests::check_tool_version_enabled(Some(&rule_no_max), Some("max")).is_err());
    assert!(super::requests::check_tool_version_enabled(Some(&rule_no_max), Some("ultra")).is_err());
    let std_rule = make_rule("requests", "standard");
    assert!(super::requests::check_tool_version_enabled(Some(&std_rule), Some("max")).is_ok());

    // 5. 特征提取隔离 version 与 tool_version，响应体 tool_version 不被采信
    let req_feats = crate::relay::usage_extractor::extract_request_features(&serde_json::json!({
        "version": "standard",
        "tool_version": " MAX "
    }));
    assert_eq!(req_feats.version.as_deref(), Some("standard"));
    assert_eq!(req_feats.tool_version.as_deref(), Some("max"));
    let merged = crate::relay::usage_extractor::features_from_exchange(
        Some(r#"{"version":"standard"}"#),
        None,
        Some(r#"{"tool_version":"standard","success":true}"#),
    );
    assert_eq!(merged.tool_version, None);
}
