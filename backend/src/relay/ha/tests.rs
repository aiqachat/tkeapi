/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! HA 子模块单元测试归集（遵循 `DEVELOPMENT_RULES.md` 七节规范）。

use super::attempt::HaTimeoutCtx;
use super::bill::{fail_status_msg, is_access_side_err, match_err_keywords, DispatchEvidence};
use super::health::{
    find_disallowed_http_asset, is_async_fail_retryable, push_ha_async_attempt,
    record_node_failure_in, record_node_success_in,
};
use super::rule::{default_rule_arc, normalize_domains, parse_rule_id, HaRule};
use super::*;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn sample_sub_config(id: i64, rpm_limit: i64) -> crate::models::ChannelConfig {
    crate::models::ChannelConfig {
        id,
        name: format!("Sub {id}"),
        provider_type: "openai".into(),
        base_url: "https://api.example.com".into(),
        backup_base_urls: "[]".into(),
        api_key: "sk-test".into(),
        remark: None,
        created_at: crate::time_system::DbTs::default(),
        updated_at: crate::time_system::DbTs::default(),
        yid: format!("Y{id}"),
        sort_order: 0,
        rate: 1.0,
        priority: 10,
        weight: 1,
        quota_limit: -1.0,
        quota_used: 0.0,
        daily_quota_limit: -1.0,
        daily_quota_used: 0.0,
        weekly_quota_limit: -1.0,
        weekly_quota_used: 0.0,
        monthly_quota_limit: -1.0,
        monthly_quota_used: 0.0,
        last_reset_day: String::new(),
        last_reset_week: String::new(),
        last_reset_month: String::new(),
        daily_reset_hour: 0,
        daily_reset_minute: 0,
        daily_reset_cooldown_minutes: 0,
        quota_billing_mode: 0,
        status: 1,
        category_id: None,
        category_ids: "[]".into(),
        upstream_system: String::new(),
        upstream_group: String::new(),
        upstream_sync_interval_minutes: 0,
        upstream_sync_rate_add: 0.0,
        upstream_sync_mode: "apply".to_string(),
        upstream_synced_rate: None,
        upstream_currency: String::new(),
        site_currency: String::new(),
        upstream_currency_rate: 1.0,
        upstream_user_id: String::new(),
        upstream_access_token: String::new(),
        upstream_synced_at: None,
        volc_ak: String::new(),
        volc_sk: String::new(),
        upstream_balance: None,
        upstream_balance_updated_at: None,
        rpm_limit,
        hosting_account_id: None,
        hosting_owner_uid: String::new(),
    }
}

#[test]
fn test_ha_attempt_started_at_latency() {
    let past = Instant::now() - Duration::from_millis(50);
    let ha = HaAttempt::test_stub(past, 0, 1, None, default_rule_arc());
    let ms = ha.total_latency_ms();
    assert!(ms >= 50);
}

#[test]
fn test_fail_bill_http_preserves_upstream_status_vs_biz_inference() {
    // 1. HTTP 非 2xx：优先采纳上游真实 HTTP 状态码（如 503 过载绝不被未知短语兜底篡改为 400）
    let http_503 = FailBill::http(
        120,
        503,
        r#"{"error":{"message":"system cpu overloaded"}}"#,
        "{}",
        "{}",
    );
    assert_eq!(http_503.prefer_status, Some(503));
    assert_eq!(fail_status_msg(&http_503).0, 503);

    // 2. HTTP 200 业务失败：无 HTTP 错误码时才兜底从响应体推断业务状态码
    let biz_400 = FailBill::biz(
        80,
        r#"{"error":{"message":"content sensitive policy violation"}}"#,
        "content sensitive policy violation",
        "{}",
        "{}",
    );
    assert_eq!(biz_400.prefer_status, Some(400));
    assert_eq!(fail_status_msg(&biz_400).0, 400);
}

#[test]
fn test_min_hop_budget_gate_stops_doomed_retry() {
    // 预算 300s，已耗时 265s（仅剩 35s）
    let started_at = Instant::now() - Duration::from_secs(265);
    let mut rule = HaRule::default_rule("r2", "生图");
    rule.budget = 300;

    let mut ha = HaAttempt::test_stub(
        started_at,
        1,
        5,
        Some(Duration::from_secs(300)),
        Arc::new(rule.clone()),
    );

    // 1. 未配 min_hop (0) 时，沿用默认 5s 门槛，剩余 35s >= 5s 允许继续
    assert!(ha.has_budget_for_retry());
    assert!(ha.cont());

    // 2. 配置 min_hop = 60s 时，剩余 35s < 60s 立即拦截，不再发起必败的新一跳
    rule.min_hop = 60;
    ha.rule = Arc::new(rule);
    assert!(!ha.has_budget_for_retry());
    assert!(!ha.cont());
}

#[test]
fn test_sub_rpm_sliding_window_slots_and_eviction() {
    let windows: dashmap::DashMap<SubRpmKey, VecDeque<Instant>> = dashmap::DashMap::new();
    let key: SubRpmKey = (7, 42);
    let t0 = Instant::now();

    // 1. rpm_limit = 0 表示不限制，返回 None 且不占用窗口内存
    assert_eq!(sub_rpm_remaining_in(&windows, key, 0, t0), None);
    sub_rpm_record_in(&windows, key, 0, t0);
    assert!(windows.is_empty());

    // 2. rpm_limit = 3：初始剩余 3 个槽位，每次派发递减
    assert_eq!(sub_rpm_remaining_in(&windows, key, 3, t0), Some(3));
    sub_rpm_record_in(&windows, key, 3, t0);
    assert_eq!(
        sub_rpm_remaining_in(&windows, key, 3, t0 + Duration::from_secs(10)),
        Some(2)
    );
    sub_rpm_record_in(&windows, key, 3, t0 + Duration::from_secs(10));
    sub_rpm_record_in(&windows, key, 3, t0 + Duration::from_secs(20));

    // 3. 60 秒窗口内打满 3 次后剩余槽位为 0（触发本轮跳过）
    assert_eq!(
        sub_rpm_remaining_in(&windows, key, 3, t0 + Duration::from_secs(59)),
        Some(0)
    );

    // 4. 满 60 秒后最早一次请求自动滑出窗口，立即恢复 1 个可用槽位
    assert_eq!(
        sub_rpm_remaining_in(&windows, key, 3, t0 + Duration::from_secs(60)),
        Some(1)
    );
    // 满 75 秒后前两次请求均滑出窗口，恢复 2 个可用槽位
    assert_eq!(
        sub_rpm_remaining_in(&windows, key, 3, t0 + Duration::from_secs(75)),
        Some(2)
    );
}

#[test]
fn test_ha_node_demotion_backoff_single_probe_and_self_healing() {
    let map: dashmap::DashMap<String, HaNodeState> = dashmap::DashMap::new();
    let key = "ha_group_7_config_42";
    let t0 = Instant::now();

    // 1. 初始正常态
    assert_eq!(classify_node_in(&map, key, t0), HaSubTier::Primary);

    // 2. 第 1 次 503 软故障：仅记 1/2 观察计数，保持 Primary 不误杀
    let r1 = record_node_failure_in(&map, key, 503, 60, t0);
    assert_eq!(r1, Some((HaNodeKind::Healthy, 0, 0)));
    assert_eq!(classify_node_in(&map, key, t0), HaSubTier::Primary);

    // 3. 连续第 2 次 503 软故障：触发第 1 阶梯降级（60s），排入 DemotedFallback 兜底池
    let t1 = t0 + Duration::from_secs(5);
    let r2 = record_node_failure_in(&map, key, 503, 60, t1);
    assert_eq!(r2, Some((HaNodeKind::Demoted, 60, 1)));
    assert_eq!(
        classify_node_in(&map, key, t1 + Duration::from_secs(30)),
        HaSubTier::DemotedFallback
    );

    // 4. 60s 冷却到期后开放单飞探测：首个请求看到 Primary 并挂载单飞探测锁，并发其余请求仍看到 DemotedFallback
    let t_probe1 = t1 + Duration::from_secs(60);
    assert_eq!(classify_node_in(&map, key, t_probe1), HaSubTier::Primary);
    mark_node_selected_in(&map, key, t_probe1);
    assert_eq!(
        classify_node_in(&map, key, t_probe1 + Duration::from_secs(1)),
        HaSubTier::DemotedFallback
    );

    // 5. 若探测失败：退避阶梯升至第 2 档（180s），重置冷却计时器（即使规则 m503=0 也按 60s 基准退避）
    let t_fail_probe = t_probe1 + Duration::from_secs(2);
    let r3 = record_node_failure_in(&map, key, 503, 0, t_fail_probe);
    assert_eq!(r3, Some((HaNodeKind::Demoted, 180, 2)));
    assert_eq!(
        classify_node_in(&map, key, t_fail_probe + Duration::from_secs(100)),
        HaSubTier::DemotedFallback
    );

    // 5b. 冷却期内（如 t_fail_probe + 10s）若有降级前发出的历史在途慢请求滞后完成，绝不提前清零 180s 冷却或累加恢复计数
    assert!(!record_node_success_in(
        &map,
        key,
        t_fail_probe + Duration::from_secs(10),
        None,
        false,
    ));
    assert!(!record_node_success_in(
        &map,
        key,
        t_fail_probe + Duration::from_secs(20),
        None,
        false,
    ));
    assert_eq!(
        classify_node_in(&map, key, t_fail_probe + Duration::from_secs(100)),
        HaSubTier::DemotedFallback
    );

    // 5c. 冷却期内（如 t_fail_probe + 15s）若有降级前发出的历史并发在途慢请求滞后返回失败，绝不击穿退避阶梯或重置冷却
    assert_eq!(
        record_node_failure_in(&map, key, 503, 60, t_fail_probe + Duration::from_secs(15)),
        None
    );
    assert_eq!(
        classify_node_in(&map, key, t_fail_probe + Duration::from_secs(100)),
        HaSubTier::DemotedFallback
    );

    // 6. 180s 冷却到期后再次探测：第 1 次探测成功保持待确认，第 2 次连续成功后彻底恢复 Healthy 并清零阶梯
    let t_probe2 = t_fail_probe + Duration::from_secs(180);
    assert_eq!(classify_node_in(&map, key, t_probe2), HaSubTier::Primary);
    let (probe_generation, probe_owner) = mark_node_selected_in(&map, key, t_probe2);
    assert!(probe_owner);
    assert!(!record_node_success_in(
        &map,
        key,
        t_probe2 + Duration::from_secs(1),
        probe_generation,
        true,
    ));
    assert!(map.contains_key(key)); // 1/2 成功，仍在观察
    assert!(!record_node_success_in(&map, key, t_probe2 + Duration::from_secs(1), probe_generation, false));
    assert!(!record_node_success_in(&map, key, t_probe2 + Duration::from_secs(1), Some(0), true));
    assert!(map.contains_key(key));
    assert!(record_node_success_in(
        &map,
        key,
        t_probe2 + Duration::from_secs(2),
        probe_generation,
        true,
    ));
    assert_eq!(map.get(key).map(|st| st.kind), Some(HaNodeKind::Retired));
    assert_eq!(map.get(key).map(|st| st.generation), probe_generation);
    assert_eq!(classify_node_in(&map, key, t_probe2), HaSubTier::Primary);
    record_node_failure_in(&map, key, 500, 60, t_probe2);
    let next_generation = probe_generation.map(|generation| generation.saturating_add(1));
    assert_eq!(map.get(key).map(|st| st.generation), next_generation);
    assert!(!record_node_success_in(&map, key, t_probe2, probe_generation, true));
    insert_hard_melted(&map, key, t_probe2 + Duration::from_secs(600));
    assert_eq!(map.get(key).map(|st| st.generation), next_generation.map(|generation| generation.saturating_add(1)));
    assert!(!record_node_success_in(&map, key, t_probe2, probe_generation, true));
    assert_eq!(map.get(key).map(|st| st.kind), Some(HaNodeKind::HardMelted));

    // 7. 401/402 硬故障：单次直接触发 HardMelted 隔离（Blocked）
    let key = "fresh-hard-melt-node";
    let r_hard = record_node_failure_in(&map, key, 401, 600, t0);
    assert_eq!(r_hard, Some((HaNodeKind::HardMelted, 600, 0)));
    assert_eq!(
        classify_node_in(&map, key, t0 + Duration::from_secs(10)),
        HaSubTier::Blocked
    );
    // 冷却期内重复触发 401：续期至 t0+20s+60s=t0+80s 且返回 None 抑制重复熔断告警
    assert_eq!(
        record_node_failure_in(&map, key, 401, 60, t0 + Duration::from_secs(20)),
        None
    );
    assert_eq!(
        classify_node_in(&map, key, t0 + Duration::from_secs(70)),
        HaSubTier::Blocked
    );
    // 冷却过期后再次触发 401：重新返回 Some 记入一次熔断告警
    assert_eq!(
        record_node_failure_in(&map, key, 401, 60, t0 + Duration::from_secs(81)),
        Some((HaNodeKind::HardMelted, 60, 0))
    );
}

#[test]
fn test_rpm_fifo_reservation_queue_and_overload_429_retry_after() {
    let windows: dashmap::DashMap<SubRpmKey, VecDeque<Instant>> = dashmap::DashMap::new();
    let group_id = 7;
    let t0 = Instant::now();
    let key: SubRpmKey = (group_id, 42);
    let candidates = vec![sample_sub_config(42, 2)];

    // 模拟 t=0s 与 t=5s 已发出 2 个请求，窗口已满
    sub_rpm_record_in(&windows, key, 2, t0);
    sub_rpm_record_in(&windows, key, 2, t0 + Duration::from_secs(5));

    // 在 t=50s 时到达并发请求 A 和 B，规则最大排队等待阈值 W = 12s
    let now = t0 + Duration::from_secs(50);

    // 1. 请求 A 预计等待 E = 10s <= 12s：成功原子占座 ready_at = t0 + 60s
    let res_a = try_reserve_earliest_rpm_slot_in(&windows, group_id, &candidates, 12, now);
    assert!(res_a.is_ok());
    let (_, wait_a, ready_a) = res_a.unwrap();
    assert_eq!(wait_a, Duration::from_secs(10));
    assert_eq!(ready_a, t0 + Duration::from_secs(60));

    // 2. 紧随其后的请求 B 自动排在 A 之后，预计等待 E = 15s (t0 + 65s) > 12s：立即拒绝并返回 Retry-After = 15
    let res_b = try_reserve_earliest_rpm_slot_in(&windows, group_id, &candidates, 12, now);
    assert_eq!(res_b.unwrap_err(), 15);

    // 3. 若请求 A 在睡眠中途客户端断连（Guard 未 commit 即 Drop），自动退还预约槽位，请求 C 重试即可拿到 10s 槽位
    {
        let _guard_dropped = RpmReservationGuard::new(&windows, key, ready_a);
    }
    let res_c = try_reserve_earliest_rpm_slot_in(&windows, group_id, &candidates, 12, now);
    assert!(res_c.is_ok());
    assert_eq!(res_c.unwrap().1, Duration::from_secs(10));

    // 4. 验证 engine_overloaded_429 返回标准 429 状态码与 Retry-After 响应头
    let err_429 = engine_overloaded_429(15);
    assert_eq!(err_429.http_status(), 429);
    assert!(err_429
        .message()
        .contains("Engine is overloaded, please retry after 15s"));

    // 5. 验证 W = min(queue_wait, 剩余预算 - min_hop) 动态可等待阈值计算
    assert_eq!(effective_queue_wait_secs(12, 150, 25), 12);
    assert_eq!(effective_queue_wait_secs(12, 30, 25), 5);
    assert_eq!(effective_queue_wait_secs(12, 20, 25), 0);
    assert_eq!(effective_queue_wait_secs(0, 150, 25), 0);
}

#[test]
fn test_note_pool_preserves_initial_counts_and_updates_sub_skip_reasons() {
    let mut ha = HaAttempt::test_stub(Instant::now(), 0, 3, None, default_rule_arc());

    // 首跳：绑定 3，可调度 2，软降级 1，excl=0
    ha.note_pool(Some(HaPoolSnap {
        bind: 3,
        live: 2,
        demote: 1,
        excl: 0,
        ..Default::default()
    }));

    // 第 2 跳：102 已在首跳排除 (excl=1)，103 经历了 120ms 排队后选中
    ha.note_pool(Some(HaPoolSnap {
        bind: 3,
        live: 1,
        demote: 1,
        excl: 1,
        wait_ms: 120,
        ..Default::default()
    }));

    let p = ha.pool.as_ref().unwrap();
    // 顶部概览保持首跳全局统计（bind=3, live=2, demote=1, excl=0），不被后续跳数的 excl 污染
    assert_eq!(p.bind, 3);
    assert_eq!(p.live, 2);
    assert_eq!(p.demote, 1);
    assert_eq!(p.excl, 0);
    assert_eq!(p.wait_ms, 120);

    // 验证普通单渠道（ttfb = None）流式请求在等待响应头阶段回退至 resolve() 宏观兜底防永久挂死
    let non_ha_ctx = HaTimeoutCtx {
        started_at: Instant::now(),
        budget: None,
        ttfb: None,
    };
    assert_eq!(
        non_ha_ctx
            .single_attempt_timeout()
            .or_else(|| true.then(|| non_ha_ctx.resolve())),
        Some(crate::services::http_client::upstream_timeout_duration())
    );
}

#[test]
fn test_ha_unconfigured_client_4xx_does_not_demote_node() {
    let map = dashmap::DashMap::new();
    let (key, key_rl, t0) = ("ha_group_66_config_13", "ha_group_66_config_42", Instant::now());
    let dt = |s| t0 + Duration::from_secs(s);

    // 1. 规则未配置熔断（0）的客户端 4xx：连续失败绝不降级污染健康池
    for (code, sec) in [(400, 0), (400, 1), (403, 2)] {
        assert_eq!(record_node_failure_in(&map, key, code, 0, dt(sec)), None);
    }
    assert_eq!(classify_node_in(&map, key, t0), HaSubTier::Primary);
    assert!(!map.contains_key(key));

    // 2. 规则显式配置了 400 秒数：照常软降级
    assert_eq!(
        record_node_failure_in(&map, key, 400, 60, t0),
        Some((HaNodeKind::Healthy, 0, 0))
    );
    assert_eq!(
        record_node_failure_in(&map, key, 400, 60, dt(1)),
        Some((HaNodeKind::Demoted, 60, 1))
    );
    assert_eq!(
        classify_node_in(&map, key, dt(10)),
        HaSubTier::DemotedFallback
    );

    // 3. 429 即使规则未配熔断（0），仍保留 60s 基准软降级兜底
    assert_eq!(
        record_node_failure_in(&map, key_rl, 429, 0, t0),
        Some((HaNodeKind::Healthy, 0, 0))
    );
    assert_eq!(
        record_node_failure_in(&map, key_rl, 429, 0, dt(1)),
        Some((HaNodeKind::Demoted, 60, 1))
    );

    // 4. 显式短秒数配置（404=3s）严格按 3s -> 9s -> 30s 退避，不被放大到 60s
    let key_404 = "ha_group_66_config_54";
    assert_eq!(record_node_failure_in(&map, key_404, 404, 3, t0), Some((HaNodeKind::Healthy, 0, 0)));
    assert_eq!(record_node_failure_in(&map, key_404, 404, 3, dt(1)), Some((HaNodeKind::Demoted, 3, 1)));
    mark_node_selected_in(&map, key_404, dt(4));
    assert_eq!(record_node_failure_in(&map, key_404, 404, 3, dt(5)), Some((HaNodeKind::Demoted, 9, 2)));
    mark_node_selected_in(&map, key_404, dt(15));
    assert_eq!(record_node_failure_in(&map, key_404, 404, 3, dt(16)), Some((HaNodeKind::Demoted, 30, 3)));
    // 阶梯 3 冷却到期探测仍失败：续期 30s，阶梯未升（3->3）返回 None 防重复告警
    mark_node_selected_in(&map, key_404, dt(47));
    assert_eq!(record_node_failure_in(&map, key_404, 404, 3, dt(48)), None);
    assert_eq!(
        classify_node_in(&map, key_404, dt(70)),
        HaSubTier::DemotedFallback
    );
    assert_eq!(classify_node_in(&map, key_404, dt(78)), HaSubTier::Primary);
}

#[test]
fn test_parse_rule_id_streaming_fast_path_and_edge_cases() {
    // 1. 无 "rule" 快速短路
    assert_eq!(parse_rule_id(r#"{"sub_channels":[1,2,3],"model_mapping":{}}"#), None);
    // 2. 正常顶层 rule（跳过无关大字段）
    assert_eq!(
        parse_rule_id(r#"{"sub_channels":[1,2],"rule":"r3","sub_overrides":{"1":{"priority":9}}}"#),
        Some("r3".to_string())
    );
    // 3. 带转义字符的 rule 正常还原
    assert_eq!(parse_rule_id(r#"{"rule":"r\u0032"}"#), Some("r2".to_string()));
    // 4. 空字符串、非字符串、仅嵌套子对象中的 rule 均返回 None
    assert_eq!(parse_rule_id(r#"{"rule":""}"#), None);
    assert_eq!(parse_rule_id(r#"{"rule":123}"#), None);
    assert_eq!(parse_rule_id(r#"{"nested":{"rule":"r2"}}"#), None);
}

#[test]
fn test_rule_melt_secs_and_keyword_matching() {
    let mut rule = HaRule::default_rule("r1", "测试规则");
    rule.melt = HashMap::from([("429".into(), 45), ("502".into(), 90), ("5xx".into(), 300)]);
    rule.deny = vec!["InvalidParameter".into(), "Policy Violation".into()];
    rule.allow = vec!["QuotaWarning".into(), "temporarily busy".into()];

    // 精确状态码优先于 5xx 通用桶，未配置状态码返回 0
    assert_eq!(rule.melt_secs(429), 45);
    assert_eq!(rule.melt_secs(502), 90);
    assert_eq!(rule.melt_secs(503), 300);
    assert_eq!(rule.melt_secs(400), 0);

    // 结构化错误码优先匹配（忽略大小写），兜底文本子串模糊匹配
    assert_eq!(
        match_err_keywords("some long body", Some("invalidparameter"), &rule.deny),
        Some("InvalidParameter")
    );
    assert_eq!(
        match_err_keywords("Upstream Temporarily Busy right now", None, &rule.allow),
        Some("temporarily busy")
    );
}

#[test]
fn test_sub_key_buf_matches_string_key_and_extreme_i64() {
    for &(gid, sid) in &[
        (0, 0),
        (7, 42),
        (123456789, 987654321),
        (i64::MAX, i64::MAX),
        (i64::MIN, i64::MIN),
    ] {
        let buf = SubKeyBuf::new(gid, sid);
        assert_eq!(buf.as_str(), ha_sub_channel_key(gid, sid));
    }
}

#[test]
fn test_rpm_reservation_recomputes_stale_entries_without_past_timestamp() {
    let windows: dashmap::DashMap<SubRpmKey, VecDeque<Instant>> = dashmap::DashMap::new();
    let group_id = 9;
    let key: SubRpmKey = (group_id, 88);
    let t0 = Instant::now();
    let candidates = vec![sample_sub_config(88, 2)];

    // 队列中存有已过期 2 条历史记录，未触发过清理
    sub_rpm_record_in(&windows, key, 2, t0);
    sub_rpm_record_in(&windows, key, 2, t0 + Duration::from_secs(2));

    // t0 + 70s 时两条记录均已滑出 60s 窗口，预约应立即获得 now（wait=0）而非早于 now 的旧时刻
    let now = t0 + Duration::from_secs(70);
    let (_, wait, ready_at) =
        try_reserve_earliest_rpm_slot_in(&windows, group_id, &candidates, 10, now).unwrap();
    assert_eq!(wait, Duration::ZERO);
    assert_eq!(ready_at, now);
    // 过期记录已在写锁内被清理，仅剩本次预约的 1 条
    assert_eq!(windows.get(&key).unwrap().len(), 1);
}

#[test]
fn test_asset_domain_whitelist_normalize_match_and_http_precondition() {
    // 1. 域名清洗：自动提取完整 URL host、去端口与末尾点、转小写、保留 *. 通配、过滤非法项并去重
    let domains = normalize_domains(vec![
        "https://CDN.Volces.com:8443/path/a.png".into(),
        "cdn.volces.com.".into(),
        "*.KlingAI.com".into(),
        "  ".into(),
        "bad host with space".into(),
    ]);
    assert_eq!(domains, vec!["cdn.volces.com", "*.klingai.com"]);

    // 2. 精确与通配子域匹配（严格点边界，防后缀伪造绕过）
    let mut rule = HaRule::default_rule("r2", "图像生成");
    assert!(rule.is_asset_host_allowed("any.host.com")); // 空列表默认不校验放行
    rule.asset_domains = domains;
    assert!(rule.is_asset_host_allowed("cdn.volces.com"));
    assert!(!rule.is_asset_host_allowed("sub.cdn.volces.com"));
    assert!(rule.is_asset_host_allowed("klingai.com"));
    assert!(rule.is_asset_host_allowed("a.b.klingai.com"));
    assert!(!rule.is_asset_host_allowed("evilklingai.com"));

    // 3. HTTP(S) 前置约束：data URI / base64 / 相对路径 / 非法串全部跳过，不误触关渠
    assert!(find_disallowed_http_asset(
        &rule,
        [
            "data:image/png;base64,iVBORw0KGgo=",
            "/local/files/a.png",
            "ftp://evil.com/a.mp4",
            "not-a-url",
            "https://cdn.volces.com/img/1.png?sig=abc",
            "http://s1.klingai.com/v/2.mp4",
        ],
    )
    .is_none());

    // 4. 命中非白名单 HTTP(S) URL 时精准检出首个违规 (url, host)
    let bad = find_disallowed_http_asset(
        &rule,
        [
            "https://cdn.volces.com/ok.png",
            "https://Proxy.Evil.net:443/fake.mp4?ref=cdn.volces.com",
        ],
    );
    assert_eq!(
        bad,
        Some((
            "https://Proxy.Evil.net:443/fake.mp4?ref=cdn.volces.com",
            "proxy.evil.net".to_string()
        ))
    );

    // 5. asset_domain_retry 默认关闭；白名单为空时归一化自动归 false，白名单非空时保留 true
    assert!(!HaRule::default_rule("r2", "图像生成").asset_domain_retry);
    let mut r_empty = HaRule::default_rule("r2", "图像生成");
    r_empty.asset_domain_retry = true;
    let b_empty = rule::sanitize_bundle(
        serde_json::from_value(serde_json::json!({ "def": "r2", "rules": [r_empty] })).unwrap(),
    )
    .unwrap();
    assert!(!b_empty.rules[0].asset_domain_retry);

    let mut r_with = HaRule::default_rule("r2", "图像生成");
    r_with.asset_domains = vec!["cdn.volces.com".into()];
    r_with.asset_domain_retry = true;
    let b_with = rule::sanitize_bundle(
        serde_json::from_value(serde_json::json!({ "def": "r2", "rules": [r_with] })).unwrap(),
    )
    .unwrap();
    assert!(b_with.rules[0].asset_domain_retry);
}

#[test]
fn self_hosting_on_channel_unlocks_retry_attempts_independent_of_site_ha() {
    let mut ha = HaAttempt::test_stub(Instant::now(), 0, 1, None, default_rule_arc());
    let mut self_ch = crate::models::Channel {
        id: 0,
        name: "[自用托管] Node 1".into(),
        provider_type: "openai".into(),
        base_url: "https://api.example.com".into(),
        api_key: "sk-test".into(),
        models: r#"["gpt-4o"]"#.into(),
        model_mapping: "{}".into(),
        user_groups: "[]".into(),
        exclude_user_groups: "[]".into(),
        group_aid: Some("hosting_self_10".into()),
        preset_id: None,
        category_id: None,
        yid: Some("hst_self_10".into()),
        sort_order: 0,
        priority: 10,
        weight: 10,
        status: 1,
        balance: None,
        max_rps: None,
        quota_limit: -1.0,
        quota_used: 0.0,
        daily_quota_limit: -1.0,
        daily_quota_used: 0.0,
        weekly_quota_limit: -1.0,
        weekly_quota_used: 0.0,
        monthly_quota_limit: -1.0,
        monthly_quota_used: 0.0,
        last_reset_day: String::new(),
        last_reset_week: String::new(),
        last_reset_month: String::new(),
        quota_billing_mode: 0,
        config: "{}".into(),
        rate: 1.0,
        created_at: crate::time_system::DbTs::default(),
        updated_at: crate::time_system::DbTs::default(),
        last_used_at: None,
        ha_probe_generation: None,
        ha_probe_owner: false,
        hosting_mode: "self_byok".into(),
        hosting_account_id: Some(10),
        hosting_owner_uid: Some("u1".into()),
        hosting_locked_discount: None,
        hosting_self_fee_rate: 0.0,
        hosting_max_retries: 2,
        backup_base_urls: Vec::new(),
    };

    // 即使站点高可用开关关闭 (failover_on=false)，自用托管路由也按 hosting_max_retries 解锁尝试次数
    ha.on_channel(&self_ch);
    assert_eq!(ha.max_attempts, 3);
    assert!(ha.cont());

    // 后续若再切到更低重试次数渠道，不缩减已解锁的尝试上限
    self_ch.hosting_max_retries = 0;
    ha.on_channel(&self_ch);
    assert_eq!(ha.max_attempts, 3);

    // mode=2 首跳自用失败(attempt=1)后首次绑定默认规则站点 HA 组(retries=3)：
    // 预算精准校准为 attempt(1) + retries(3) = 4，既不放大也不侵占站点 HA 切渠机会
    ha.attempt = 1;
    ha.max_attempts = 7; // 模拟用户自用配了高 max_retries
    ha.apply_rule(default_rule_arc(), true);
    assert_eq!(ha.max_attempts, 4);

    // 同组第 2 次换子渠(first_bind=false)命中同规则不再叠加 attempt
    ha.attempt = 2;
    ha.apply_rule(default_rule_arc(), false);
    assert_eq!(ha.max_attempts, 4);
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn formatted_generation_error_cannot_hide_conflicting_output_from_ha() {
    let rejected = r#"{"error":{"code":"invalid_api_key","message":"unauthorized"}}"#;
    let contradictory = r#"{"error":{"code":"invalid_api_key","message":"unauthorized"},"data":[{"b64_json":"AQID"}]}"#;
    let (formatted, _) = crate::relay::forward::check_upstream_post_error(contradictory, "图片", true);
    assert!(FailBill::biz(1, &formatted, "unauthorized", "{}", "{}").dispatch_evidence.proves_failure());
    assert!(!FailBill::biz(1, formatted, "unauthorized", "{}", "{}")
        .original_response(contradictory).dispatch_evidence.proves_failure());
    assert!(FailBill::biz(1, rejected, "unauthorized", "{}", "{}")
        .original_response(rejected).dispatch_evidence.proves_failure());
}

#[test]
fn dispatch_evidence_distinguishes_upstream_502_from_transport_502() {
    let transport = FailBill::transport(1, "connection reset", "{}", "{}");
    let http = FailBill::http(1, 502, "upstream rejected", "{}", "{}");
    let biz = FailBill::biz(1, r#"{"error":{"code":"invalid_parameter"}}"#, "invalid", "{}", "{}");
    assert_eq!(transport.prefer_status, http.prefer_status);
    assert_eq!(transport.dispatch_evidence, DispatchEvidence::Unknown);
    assert_eq!(http.dispatch_evidence, DispatchEvidence::ConfirmedFailure);
    assert_eq!(biz.dispatch_evidence, DispatchEvidence::ConfirmedFailure);
    assert_eq!(FailBill::default().dispatch_evidence, DispatchEvidence::Unknown);
}

#[tokio::test]
async fn only_a_proven_pre_dispatch_error_can_release_the_hold() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let timeout = HaTimeoutCtx { started_at: Instant::now(), budget: Some(Duration::from_secs(2)), ttfb: Some(Duration::from_secs(1)) };
    let invalid = timeout.send(client.post("invalid url"), false).await.unwrap_err();
    assert_eq!(FailBill::transport(1, invalid, "{}", "{}").dispatch_evidence, DispatchEvidence::NotSent);
    let redirected_to = format!("http://{address}/");
    let app = axum::Router::new().route("/", axum::routing::post(move || {
        let redirected_to = redirected_to.clone();
        async move { axum::response::Redirect::temporary(&redirected_to) }
    }));
    let redirect_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let redirect_source = redirect_listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(redirect_listener, app).await.unwrap(); });
    let error = timeout.send(client.post(format!("http://{redirect_source}/")), false).await.unwrap_err();
    assert_eq!(FailBill::transport(1, error, "{}", "{}").dispatch_evidence, DispatchEvidence::Unknown);
    server.abort();
    assert_eq!(FailBill::transport(1, "header timeout", "{}", "{}").dispatch_evidence, DispatchEvidence::Unknown);
}

#[test]
fn merchant_prepayment_errors_do_not_trigger_failover() {
    for message in ["商户预扣费金额无效", "预扣费归属校验失败", "预扣费日志或用户的商户归属不一致", "商户预扣费凭证存在卡券占用，需人工核对"] {
        assert!(is_access_side_err(&crate::error::AppError::Internal(message.into())));
    }
}

#[test]
fn test_async_fail_retry_rule_flag_and_status_eligibility() {
    let mut rule = HaRule::default_rule("r4", "音视频长任务");
    assert!(!rule.async_fail_retry);
    rule.async_fail_retry = true;
    rule.deny = vec!["SensitiveContent".into(), "invalid parameter".into()];
    rule.allow = vec!["asset rate limit".into()];

    let bundle = rule::sanitize_bundle(
        serde_json::from_value(serde_json::json!({ "def": "r4", "rules": [rule.clone()] })).unwrap(),
    )
    .unwrap();
    assert!(bundle.rules[0].async_fail_retry);

    // 429 / 5xx / 401 / 402 可重试；普通 400 与 499 不可重试；命中 allow 可重试；命中 deny 优先拦截
    assert!(is_async_fail_retryable(&rule, 429, "QuotaWriteQPMExceeded", None));
    assert!(is_async_fail_retryable(&rule, 503, "service unavailable", None));
    assert!(is_async_fail_retryable(&rule, 401, "invalid key", None));
    assert!(!is_async_fail_retryable(&rule, 400, "bad request", None));
    assert!(!is_async_fail_retryable(&rule, 499, "cancelled", None));
    assert!(is_async_fail_retryable(
        &rule,
        400,
        "upstream asset rate limit exceeded",
        None
    ));
    assert!(!is_async_fail_retryable(
        &rule,
        429,
        "blocked by policy",
        Some("SensitiveContent")
    ));

    // 异步轨迹合并：从空表顺序追加 A(失败) -> B(200)，再失败原地翻转 B 并保留其 url
    let a_fail = serde_json::json!({
        "n": 1, "yid": "y1", "name": "ChA", "status": 429, "ok": 0, "error": "rate limit", "end": "切换子渠 ChB"
    });
    let b_ok = serde_json::json!({
        "n": 1, "yid": "y2", "name": "ChB", "status": 200, "ok": 1, "url": "https://b/v1", "end": "已切至 ChB 重提"
    });
    let mut steps = Vec::new();
    push_ha_async_attempt(&mut steps, a_fail);
    assert_eq!(steps.len(), 1);
    push_ha_async_attempt(&mut steps, b_ok);
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[1]["n"], 2);
    assert_eq!(steps[1]["status"], 200);
    assert_eq!(steps[1]["ok"], 1);

    let b_fail = serde_json::json!({
        "n": 1, "yid": "y2", "name": "ChB", "status": 503, "ok": 0, "error": "upstream unavailable", "end": "upstream unavailable"
    });
    push_ha_async_attempt(&mut steps, b_fail);
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[1]["status"], 503);
    assert_eq!(steps[1]["ok"], 0);
    assert_eq!(steps[1]["url"], "https://b/v1");

    // 初始 POST 遗留的 n=0 未调度占位项应被剔除，并将前序成功节点 ChA 原地翻转为失败
    let mut flipped = vec![
        serde_json::json!({"n": 1, "yid": "y0", "name": "ChX", "status": 502, "ok": 0}),
        serde_json::json!({"n": 2, "yid": "y1", "name": "ChA", "status": 200, "ok": 1, "url": "https://a/v1", "ms": 120}),
        serde_json::json!({"n": 0, "yid": "y9", "name": "ChC", "status": 0, "ok": 0}),
    ];
    let a_async_fail = serde_json::json!({
        "n": 1, "yid": "y1", "name": "ChA", "status": 429, "ok": 0, "error": "rate limit", "end": "切换子渠 ChC"
    });
    push_ha_async_attempt(&mut flipped, a_async_fail);
    assert_eq!(flipped.len(), 2);
    assert_eq!(flipped[1]["n"], 2);
    assert_eq!(flipped[1]["status"], 429);
    assert_eq!(flipped[1]["ok"], 0);
    assert_eq!(flipped[1]["url"], "https://a/v1");
    assert_eq!(flipped[1]["ms"], 120);
}

#[test]
fn domain_failover_slot_preserves_hit_url_and_clears_on_bump() {
    let mut ha = HaAttempt::test_stub(Instant::now(), 0, 3, None, default_rule_arc());
    let buf = ha.buf();
    HaAttempt::note_hit_url(&buf, "http://198.51.100.73/api/v3/tasks?key=sk-secret-999".into());
    let _ = HaAttempt::park(&buf, FailBill::http(820, 403, "Account disabled", "{}", "{}"), None);
    let (bill, hit_url) = ha.take_slot();
    assert_eq!(bill.as_ref().and_then(|b| b.prefer_status), Some(403));
    assert_eq!(
        hit_url.as_deref().map(|u| crate::relay::forward::mask_key_in_string(u, "sk-secret-999")).as_deref(),
        Some("http://198.51.100.73/api/v3/tasks?key=sk-s******-999")
    );
    HaAttempt::note_hit_url(&buf, "http://198.51.100.73/x".into());
    ha.bump();
    assert!(matches!(ha.take_slot(), (None, None)));
}

#[tokio::test]
async fn ha_timeout_send_sets_identity_encoding_only_for_stream() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let srv = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (mut buf, mut tmp) = (Vec::with_capacity(512), [0u8; 512]);
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = sock.read(&mut tmp).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                buf.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.write_all(&buf).await.unwrap();
        }
    });

    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let ctx = HaAttempt::test_stub(Instant::now(), 0, 1, None, default_rule_arc()).timeout_ctx();
    let ae_of = |raw: &str| {
        raw.lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("accept-encoding")
                    .then(|| v.trim().to_ascii_lowercase())
            })
            .unwrap_or_default()
    };

    let stream_raw = ctx
        .send(client.post(&url), true)
        .await
        .map_err(|e| e.message)
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(ae_of(&stream_raw), "identity");

    let normal_raw = ctx
        .send(client.post(&url), false)
        .await
        .map_err(|e| e.message)
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(ae_of(&normal_raw).contains("gzip"));

    srv.await.unwrap();
}

#[test]
fn service_unavailable_is_access_side_error() {
    let err = crate::error::AppError::ServiceUnavailable("服务繁忙，请稍后重试".into());
    assert!(super::bill::is_access_side_err(&err));
}
