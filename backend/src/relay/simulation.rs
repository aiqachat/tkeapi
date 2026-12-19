/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::{AppError, AppResult};
use crate::models::{BillingRule, Channel, ChannelConfig, UserLevel};
use crate::relay::proxy::{find_active_model_exact, parse_user_model_discount_pair_at};
use crate::relay::usage_extractor::{ExtractedFeatures, UsageTokens};
use crate::AppState;
use chrono::{Datelike, Timelike};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SimulateUsage {
    #[serde(default)]
    pub prompt_tokens: i64,
    #[serde(default)]
    pub completion_tokens: i64,
    #[serde(default)]
    pub cached_tokens: i64,
    #[serde(default)]
    pub cache_write_tokens: i64,
    #[serde(default)]
    pub cache_write_30m_tokens: i64,
    #[serde(default)]
    pub cache_write_12h_tokens: i64,
    #[serde(default)]
    pub audio_tokens: i64,
    #[serde(default)]
    pub audio_cached_tokens: i64,
    #[serde(default)]
    pub image_tokens: i64,
    #[serde(default)]
    pub output_image_tokens: i64,
    #[serde(default)]
    pub reasoning_tokens: i64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SimulateFeatures {
    #[serde(default)]
    pub web_search: Option<i32>,
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub duration_seconds: Option<f64>,
    #[serde(default)]
    pub has_video: Option<bool>,
    #[serde(default)]
    pub image_count: Option<i32>,
    #[serde(default)]
    pub image_ref_count: Option<i32>,
    #[serde(default)]
    pub has_image_ref: Option<bool>,
    #[serde(default)]
    pub prompt_extend: Option<bool>,
    #[serde(default)]
    pub hdr: Option<bool>,
    #[serde(default)]
    pub layer_decomposition: Option<bool>,
    #[serde(default)]
    pub video_ref_seconds: Option<f64>,
    #[serde(default)]
    pub audio_ref_seconds: Option<f64>,
    #[serde(default)]
    pub has_audio: Option<bool>,
    #[serde(default)]
    pub sound: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub text_characters: Option<i32>,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub service_tier: Option<String>,
    #[serde(default)]
    pub cache_ttl: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SimulateBillingRequest {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub sub_channel_id: Option<i64>,
    #[serde(default)]
    pub user_level_id: Option<i64>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub custom_discount: Option<f64>,
    #[serde(default)]
    pub custom_upstream_rate: Option<f64>,
    #[serde(default)]
    pub simulated_time: Option<String>,
    #[serde(default)]
    pub usage: Option<SimulateUsage>,
    #[serde(default)]
    pub features: Option<SimulateFeatures>,
    #[serde(default)]
    pub mock_user_balance: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineTraceStep {
    pub step: u32,
    pub stage: String,
    pub title: String,
    pub formula: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    pub status: String, // "normal" | "pass" | "warn" | "danger"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementSummary {
    pub pre_deducted: f64,
    pub actual_cost: f64,
    pub refund_amount: f64,
    pub additional_deduct: f64,
    pub billing_detail_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostAndMarginAnalysis {
    pub upstream_name: String,
    pub upstream_rate: f64,
    pub upstream_cost: f64,
    pub gross_profit: f64,
    pub margin_percent: f64,
    pub is_loss_making: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelSimInfo {
    pub channel_id: i64,
    pub channel_name: String,
    pub channel_rate: f64,
    pub provider_type: String,
    pub group_aid: Option<String>,
    pub status: i64,
    pub is_disabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingSimInfo {
    pub requested_model: String,
    pub resolved_model: String,
    pub model_mapping_hit: bool,
    pub mapping_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillingRuleSimInfo {
    pub rule_id: Option<i64>,
    pub rule_name: String,
    pub pricing_type: String,
    pub billing_type: String,
    pub billing_rule: String,
    pub is_default_fallback: bool,
    pub rates: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubChannelOption {
    pub id: i64,
    pub name: String,
    pub rate: f64,
    pub status: i64,
    pub provider_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulateBillingResponse {
    pub success: bool,
    pub channel_info: ChannelSimInfo,
    pub available_sub_channels: Vec<SubChannelOption>,
    pub routing: RoutingSimInfo,
    pub billing_rule: BillingRuleSimInfo,
    pub pipeline_trace: Vec<PipelineTraceStep>,
    pub settlement: SettlementSummary,
    pub cost_and_margin: CostAndMarginAnalysis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// 构造仿真路由分辨率+场景键（与 `ExtractedFeatures::mapping_scene()` 同口径：video > image > text）
fn build_sim_mapping_res(
    features: Option<&SimulateFeatures>,
    usage: Option<&SimulateUsage>,
) -> Option<String> {
    let f = features?;
    let r = f
        .resolution
        .as_deref()
        .or(f.size.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    if r.contains(':') {
        return Some(r.to_string());
    }
    let has_video =
        f.has_video.unwrap_or(false) || f.video_ref_seconds.is_some_and(|d| d > 0.0);
    let has_image_ref = f.has_image_ref.unwrap_or(false)
        || f.image_ref_count.is_some_and(|c| c > 0)
        || usage.is_some_and(|u| u.image_tokens > 0);
    let scene = if has_video {
        "video"
    } else if has_image_ref {
        "image"
    } else {
        "text"
    };
    Some(format!("{}:{}", r, scene))
}

/// 解析模拟调用时刻：支持 RFC3339、`YYYY-MM-DD HH:MM[:SS]` 与纯时间 `HH:MM[:SS]`；空值或非法格式回退站点当前时刻
fn parse_simulated_time(
    raw: Option<&str>,
    site_tz: Tz,
    now_in_tz: chrono::DateTime<Tz>,
) -> (chrono::NaiveDateTime, chrono::NaiveTime, chrono::Weekday) {
    let Some(time_str) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (now_in_tz.naive_local(), now_in_tz.time(), now_in_tz.weekday());
    };
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(time_str) {
        let local = dt.with_timezone(&site_tz);
        (local.naive_local(), local.time(), local.weekday())
    } else if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(time_str, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(time_str, "%Y-%m-%d %H:%M"))
    {
        (dt, dt.time(), dt.weekday())
    } else if let Ok(t) = chrono::NaiveTime::parse_from_str(time_str, "%H:%M:%S")
        .or_else(|_| chrono::NaiveTime::parse_from_str(time_str, "%H:%M"))
    {
        (now_in_tz.date_naive().and_time(t), t, now_in_tz.weekday())
    } else {
        (now_in_tz.naive_local(), now_in_tz.time(), now_in_tz.weekday())
    }
}

/// 执行渠道调用计费全链路内存仿真试算
pub async fn simulate_channel_billing(
    state: &AppState,
    channel_id: i64,
    req: SimulateBillingRequest,
) -> AppResult<SimulateBillingResponse> {
    // 1. 查询目标渠道
    let mut channel: Channel =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channels WHERE id = ?"))
            .bind(channel_id)
            .fetch_optional(&state.db.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("指定的渠道分组不存在".into()))?;

    // 2. 检查渠道可用性与配额（只告警，不拦截沙盒推演）
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&tz_name);
    let mut channel_quota_warn: Option<String> = None;
    if let Err(msg) = channel.check_quota_limits(&now_day, &now_week, &now_month) {
        channel_quota_warn = Some(format!("{msg}，线上真实调用将被拦截"));
    }

    let is_disabled = channel.status != 1;
    let mut general_warning: Option<String> = None;
    if is_disabled {
        general_warning =
            Some("当前渠道处于禁用状态，线上调用将被拦截；此处仅演算理论计费。".into());
    } else if let Some(ref q_warn) = channel_quota_warn {
        general_warning = Some(format!("{}；此处仅演算理论计费。", q_warn));
    }

    // 3. 上游与采购费率推导（支持高可用组子渠道下拉及自定义覆盖）
    let mut available_sub_channels = Vec::new();
    let mut resolved_upstream_name = "自定义上游".to_string();
    let mut resolved_upstream_rate = 1.0;
    let mut selected_sub_id: Option<i64> = None;

    if channel.provider_type == "high_availability_group" {
        let config: serde_json::Value =
            serde_json::from_str(&channel.config).unwrap_or(serde_json::json!({}));
        let model_disabled_subs = crate::models::channel::extract_ha_model_disabled_subs(
            &config,
            req.model.trim(),
            &[],
        );
        let sub_ids: Vec<i64> = config
            .get("sub_channels")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect())
            .unwrap_or_default();

        if !sub_ids.is_empty() {
            let placeholders = sub_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            let sql = format!(
                "SELECT id, name, rate, status, provider_type, priority FROM channel_configs WHERE id IN ({})",
                placeholders
            );
            let formatted = state.db.format_query(&sql);
            let mut query = sqlx::query_as::<_, (i64, String, f64, i64, String, i64)>(&formatted);
            for sid in &sub_ids {
                query = query.bind(sid);
            }
            if let Ok(rows) = query.fetch_all(&state.db.pool).await {
                let mut rows_with_order: Vec<(i64, usize, SubChannelOption)> = rows
                    .into_iter()
                    .map(|(id, name, rate, status, provider_type, def_priority)| {
                        let ov = crate::models::channel::extract_upstream_override(&config, id);
                        let eff_priority = ov
                            .as_ref()
                            .and_then(|o| o.priority)
                            .unwrap_or(def_priority);
                        let eff_status = if status != 1
                            || ov.as_ref().and_then(|o| o.status) == Some(0)
                            || model_disabled_subs.contains(&id)
                        {
                            0
                        } else {
                            1
                        };
                        let pos = sub_ids
                            .iter()
                            .position(|&sid| sid == id)
                            .unwrap_or(usize::MAX);
                        (
                            eff_priority,
                            pos,
                            SubChannelOption {
                                id,
                                name,
                                rate,
                                status: eff_status,
                                provider_type,
                            },
                        )
                    })
                    .collect();
                rows_with_order.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, _, opt) in rows_with_order {
                    available_sub_channels.push(opt);
                }
            }
        }

        // 高可用下支持下拉任意切换子渠道测试，默认按最高优先级可用首项（单渠道残留 model_mapping 先归零）
        channel.model_mapping = "{}".to_string();
        if let Some(matched) = req
            .sub_channel_id
            .and_then(|target_sub_id| available_sub_channels.iter().find(|s| s.id == target_sub_id))
        {
            resolved_upstream_name = format!("HA子渠道: {}", matched.name);
            resolved_upstream_rate = matched.rate;
            channel.rate = matched.rate;
            selected_sub_id = Some(matched.id);
        } else if let Some(first_sub) = available_sub_channels
            .iter()
            .find(|s| s.status == 1)
            .or_else(|| available_sub_channels.first())
        {
            resolved_upstream_name = format!("HA子渠道(默认首项): {}", first_sub.name);
            resolved_upstream_rate = first_sub.rate;
            channel.rate = first_sub.rate;
            selected_sub_id = Some(first_sub.id);
        }
        if let Some(sid) = selected_sub_id {
            crate::relay::router::apply_ha_model_mapping(&mut channel, sid);
        }
    } else if let Some(preset_id) = channel.preset_id {
        if let Ok(Some(preset)) = sqlx::query_as::<_, ChannelConfig>(
            &state
                .db
                .format_query("SELECT * FROM channel_configs WHERE id = ?"),
        )
        .bind(preset_id)
        .fetch_optional(&state.db.pool)
        .await
        {
            let resolved = channel.resolve_upstream_config(&preset);
            channel.rate = resolved.rate;
            channel.priority = resolved.priority;
            channel.weight = resolved.weight;
            resolved_upstream_name = format!("上游预设: {}", preset.name);
            resolved_upstream_rate = resolved.rate;
        }
    }

    // 若请求显式传入自定义上游费率（覆盖默认），以管理员指定为准，并同步更新 channel.rate 供折扣比对使用
    if let Some(custom_rate) = req.custom_upstream_rate {
        if custom_rate >= 0.0 {
            resolved_upstream_rate = custom_rate;
            channel.rate = custom_rate;
            resolved_upstream_name = format!("{} (手动指定倍率)", resolved_upstream_name);
        }
    }

    // 4. 路由与模型映射推导 (Single Source of Truth: router::resolve_model)
    let requested_model = if req.model.trim().is_empty() {
        channel
            .get_models()
            .into_iter()
            .next()
            .unwrap_or_else(|| "gpt-4o".into())
    } else {
        req.model.trim().to_string()
    };

    let db_model = find_active_model_exact(state, &requested_model, None, Some(&channel)).await;

    let orig_group_aid = channel.group_aid.clone();
    if let Some(sid) = selected_sub_id {
        channel.group_aid = Some(format!("ha_group_{}_config_{}", channel.id, sid));
    }
    let sim_res = build_sim_mapping_res(req.features.as_ref(), req.usage.as_ref());
    let (resolved_model, map_src_opt) = crate::relay::router::resolve_model(
        &channel,
        &requested_model,
        db_model.as_ref(),
        sim_res.as_deref(),
    );
    channel.group_aid = orig_group_aid;

    let mapping_map = channel.get_model_mapping();
    let (mapping_hit, mapping_source) = match map_src_opt.as_deref() {
        Some(src) if src.starts_with("分辨率映射@") => {
            (true, format!("渠道按{}映射", src))
        }
        Some("渠道映射") => {
            let is_exact = mapping_map.contains_key(&requested_model)
                || db_model.as_ref().is_some_and(|m| {
                    let mid = m.mid.trim();
                    !mid.is_empty() && mapping_map.contains_key(mid)
                });
            if is_exact {
                (true, "渠道模型映射(精确匹配)".to_string())
            } else {
                (true, "渠道模型映射(正则规则匹配)".to_string())
            }
        }
        Some("模型映射") => (true, "全局模型库别名映射".to_string()),
        Some(other) => (true, other.to_string()),
        None => (false, "无映射(直通模型名)".to_string()),
    };

    let mut active_model = if db_model.is_some() {
        db_model
    } else if requested_model != resolved_model {
        find_active_model_exact(state, &resolved_model, None, Some(&channel)).await
    } else {
        None
    };

    let mut db_rule: Option<BillingRule> = None;
    let mut disabled_rule_name: Option<String> = None;
    if let Some(ref m) = active_model {
        if let Some(rule_id) = m.billing_rule_id {
            if let Some(rule) = sqlx::query_as::<_, BillingRule>(
                &state
                    .db
                    .format_query("SELECT * FROM billing_rules WHERE id = ?"),
            )
            .bind(rule_id)
            .fetch_optional(&state.db.pool)
            .await
            .unwrap_or(None)
            {
                if rule.is_active == 1 {
                    db_rule = Some(rule);
                } else {
                    disabled_rule_name = Some(rule.name);
                }
            }
        }
    }
    if let Some(ref rname) = disabled_rule_name {
        let rule_warn = format!(
            "模型关联的计费模板 [{}] 已停用，线上真实调用将被 403 拦截；此处仅按系统默认兜底公式推演。",
            rname
        );
        general_warning = Some(match general_warning {
            Some(existing) => format!("{} {}", existing, rule_warn),
            None => rule_warn,
        });
    }

    // 6. 解析模拟时段并计算峰谷波段倍率 (单点真理: multiplier_at_local_time)
    let site_tz_parsed: Tz = tz_name.parse().unwrap_or(chrono_tz::Asia::Shanghai);
    let now_in_tz = chrono::Utc::now().with_timezone(&site_tz_parsed);
    let (sim_naive_dt, sim_local_time, sim_weekday) =
        parse_simulated_time(req.simulated_time.as_deref(), site_tz_parsed, now_in_tz);
    let mut site_changed = false;
    let mut global_changed = false;
    let mut is_limited_discount = false;
    let mut sim_site_floor: Option<f64> = None;
    if let Some(model) = active_model.as_mut() {
        is_limited_discount = crate::models::limited_discount_enabled(&model.discount_schedule);
        let before_site = model.site_discount;
        let before_global = model.global_discount;
        // 与正式计费同口径：Seedance 2 按单价命中档位取分辨率限时折扣与对应限价，其它规则只认单值
        let sim_feat = req.features.as_ref();
        let sim_tier = db_rule.as_ref().and_then(|rule| {
            crate::relay::pricing::tokens::seedance2_rate_tier(
                rule,
                sim_feat.and_then(|f| f.resolution.as_deref()),
                sim_feat.and_then(|f| f.size.as_deref().or(f.resolution.as_deref())),
                sim_feat.is_some_and(|f| {
                    f.has_video.unwrap_or(false) || f.video_ref_seconds.is_some_and(|d| d > 0.0)
                }),
            )
        });
        let sim_mode = sim_tier.as_deref().map_or(
            crate::models::LimitedResolutionMode::Single,
            crate::models::LimitedResolutionMode::Tier,
        );
        sim_site_floor = Some(model.strict_site_floor_with_mode_at(sim_naive_dt, sim_weekday, sim_mode));
        model.apply_discount_schedule_at_datetime(sim_naive_dt, sim_weekday, sim_mode);
        site_changed = (model.site_discount - before_site).abs() > 1e-6;
        global_changed = (model.global_discount - before_global).abs() > 1e-6;
    }

    let time_multiplier = if let Some(ref rule) = db_rule {
        rule.multiplier_at_local_datetime(sim_local_time, sim_weekday)
    } else {
        1.0
    };

    // 7. 用户身份折扣与余额上下文推导
    let mut resolved_level_discount = 1.0;
    let mut resolved_discount_type = 0;
    let mut user_model_discounts: Option<String> = None;
    let mut user_context_balance = 0.0;
    let mut user_identity_desc = "默认标准用户".to_string();
    let mut resolved_real_user_id = String::new();

    let default_level_opt: Option<UserLevel> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM user_levels WHERE is_default = 1 OR group_key = 'default' ORDER BY is_default DESC, id ASC LIMIT 1",
    ))
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or(None);

    if let Some(ref def_lvl) = default_level_opt {
        resolved_level_discount = def_lvl.discount;
        resolved_discount_type = def_lvl.discount_type;
        user_identity_desc = format!(
            "默认等级: {} (折扣: {}x)",
            def_lvl.name,
            crate::relay::fmt_discount_rate(def_lvl.discount)
        );
    }

    if let Some(ref uid_or_name) = req.user_id {
        if !uid_or_name.trim().is_empty() {
            type SimUserRow = (
                String,
                String,
                f64,
                f64,
                f64,
                Option<String>,
                i64,
                String,
                f64,
                i64,
            );
            let u_row: Option<SimUserRow> = sqlx::query_as(
                &state.db.format_query(
                    "SELECT u.id, u.user_group, u.balance, u.gift_balance, COALESCE(u.credit_limit, 0.0), u.model_discounts, \
                     COALESCE(ul.id, 0), COALESCE(ul.name, ''), COALESCE(ul.discount, 1.0), COALESCE(ul.discount_type, 0) \
                     FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
                     WHERE u.id = ? OR u.uid = ? OR u.username = ?"
                )
            )
            .bind(uid_or_name.trim())
            .bind(uid_or_name.trim())
            .bind(uid_or_name.trim())
            .fetch_optional(&state.db.pool)
            .await
            .unwrap_or(None);

            if let Some((uid, u_grp, bal, gift, credit_limit, md, lid, l_name, d, dt)) = u_row {
                resolved_real_user_id = uid;
                user_context_balance = crate::money::user_available_funds(bal, gift, credit_limit);
                user_model_discounts = md;
                if lid > 0 {
                    resolved_level_discount = d;
                    resolved_discount_type = dt;
                    user_identity_desc = format!(
                        "真实用户: {} (分组: {}, 等级: {})",
                        uid_or_name, u_grp, l_name
                    );
                } else if let Some(ref def_lvl) = default_level_opt {
                    resolved_level_discount = def_lvl.discount;
                    resolved_discount_type = def_lvl.discount_type;
                    user_identity_desc = format!(
                        "真实用户: {} (原分组 {} 已失效，回退默认等级: {})",
                        uid_or_name, u_grp, def_lvl.name
                    );
                } else {
                    resolved_level_discount = d;
                    resolved_discount_type = dt;
                    user_identity_desc = format!("真实用户: {} (分组: {})", uid_or_name, u_grp);
                }
            }
        }
    } else if let Some(lid) = req.user_level_id {
        let l_row: Option<UserLevel> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM user_levels WHERE id = ?"),
        )
        .bind(lid)
        .fetch_optional(&state.db.pool)
        .await
        .unwrap_or(None);

        if let Some(level) = l_row {
            resolved_level_discount = level.discount;
            resolved_discount_type = level.discount_type;
            user_identity_desc = format!(
                "用户等级: {} (折扣: {}x)",
                level.name,
                crate::relay::fmt_discount_rate(level.discount)
            );
        }
    }

    if let Some(custom_d) = req.custom_discount {
        if custom_d > 0.0 {
            resolved_level_discount = custom_d;
            let cur_mask = crate::relay::proxy::normalize_discount_mask(resolved_discount_type);
            let next_mask = if cur_mask == crate::relay::proxy::DISC_SITE_FLOOR {
                crate::relay::proxy::DISC_LEVEL
            } else {
                cur_mask | crate::relay::proxy::DISC_LEVEL
            };
            resolved_discount_type = crate::relay::proxy::DISC_V2_FLAG | next_mask;
            user_identity_desc = format!(
                "{} [手动折率: {}x]",
                user_identity_desc,
                crate::relay::fmt_discount_rate(custom_d)
            );
        }
    }

    if let Some(mock_bal) = req.mock_user_balance {
        user_context_balance = mock_bal;
    }

    // 8. 构造算力特征参数与 UsageTokens
    let usage_req = req.usage.unwrap_or_default();
    let features_req = req.features.unwrap_or_default();

    let legacy_cache_creation = if db_rule
        .as_ref()
        .is_some_and(|r| r.claude_cache_creation_rate > 0.0 && r.billing_rule != "glm_5_3")
    {
        usage_req.cache_write_tokens as i32
    } else {
        0
    };

    let usage_tokens = UsageTokens {
        prompt: usage_req.prompt_tokens as i32,
        completion: usage_req.completion_tokens as i32,
        total: (usage_req.prompt_tokens + usage_req.completion_tokens) as i32,
        has_total_tokens: true,
        cached: usage_req.cached_tokens as i32,
        cache_write: usage_req.cache_write_tokens as i32,
        cache_write_30m: usage_req.cache_write_30m_tokens as i32,
        cache_write_12h: usage_req.cache_write_12h_tokens as i32,
        cache_creation: legacy_cache_creation,
        cache_creation_1h: 0,
        audio_tokens: usage_req.audio_tokens as i32,
        audio_cached_tokens: usage_req.audio_cached_tokens as i32,
        image_tokens: usage_req.image_tokens as i32,
        output_image_tokens: usage_req.output_image_tokens as i32,
        reasoning_tokens: usage_req.reasoning_tokens as i32,
        web_search: features_req.web_search.unwrap_or(0),
        service_tier: None,
    };

    let eff_resolution = features_req.resolution.clone();
    let eff_size = features_req.size.clone().or_else(|| eff_resolution.clone());
    let image_ref_count = features_req.image_ref_count.filter(|&c| c > 0);
    let has_image_ref = features_req.has_image_ref.unwrap_or(false)
        || image_ref_count.is_some()
        || usage_req.image_tokens > 0;
    let video_ref_seconds = features_req.video_ref_seconds.filter(|&d| d > 0.0);
    let audio_ref_seconds = features_req.audio_ref_seconds.filter(|&d| d > 0.0);
    let sound = features_req
        .sound
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let has_video = features_req.has_video.unwrap_or(false) || video_ref_seconds.is_some();
    let has_audio = features_req.has_audio.unwrap_or(false)
        || usage_req.audio_tokens > 0
        || features_req.text_characters.is_some()
        || audio_ref_seconds.is_some()
        || sound.as_deref() == Some("on");

    let extracted_features = ExtractedFeatures {
        has_video,
        has_audio,
        has_image_ref,
        duration_seconds: features_req.duration_seconds,
        resolution: eff_resolution,
        image_count: features_req.image_count,
        service_tier: features_req
            .service_tier
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty()),
        prompt_extend: features_req.prompt_extend.unwrap_or(false),
        hdr: features_req.hdr.unwrap_or(false),
        layer_decomposition: features_req.layer_decomposition.unwrap_or(false),
        sound,
        image_ref_count,
        size: eff_size,
        output_image_sizes: Vec::new(),
        quality: features_req.quality.clone(),
        text_characters: features_req.text_characters,
        audio_task: None,
        fps: features_req.fps,
        version: features_req
            .version
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty()),
        tool_version: None,
        web_search: features_req.web_search,
        time_multiplier: Some(time_multiplier),
        locked_site_discount: None,
        locked_merchant: None,
        merchant_settlement_price: None,
        locked_global_discount: None,
        locked_resolution_discounts: None,
        fal_reference_tokens: None,
        discount_at: None,
        video_ref_seconds,
        audio_ref_seconds,
        cache_ttl: features_req
            .cache_ttl
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty()),
        real_cached: None,
        real_usage: None,
    };

    // 9. 核心基准计费运算 (Single Source of Truth: compute_cost_raw)
    // 第一遍以 discount = 1.0 计算出纯净基准原始费用
    let (base_cost_raw, raw_base_detail) = crate::relay::compute_cost_raw(
        active_model.as_ref(),
        db_rule.as_ref(),
        &usage_tokens,
        1.0,
        &extracted_features,
    );

    // 10. 用户身份与渠道倍率统一折扣判定 (Single Source of Truth: resolve_discount)
    // 与正式计费同口径：限时折扣只对「全站折扣 / 站点折扣限价」来源放宽限价，未勾选时按原限价保底
    if (crate::relay::proxy::normalize_discount_mask(resolved_discount_type)
        & (crate::relay::proxy::DISC_GLOBAL | crate::relay::proxy::DISC_SITE_FLOOR))
        == 0
    {
        if let (Some(m), Some(floor)) = (active_model.as_mut(), sim_site_floor) {
            m.site_discount = m.site_discount.max(floor);
        }
    }
    let sim_user_tier = db_rule.as_ref().and_then(|rule| {
        crate::relay::pricing::tokens::seedance2_rate_tier(
            rule,
            extracted_features.resolution.as_deref(),
            extracted_features.size.as_deref(),
            extracted_features.has_video,
        )
    });
    let (user_mid_discount, user_mid_cache_read_discount) = active_model
        .as_ref()
        .map(|m| {
            parse_user_model_discount_pair_at(
                &user_model_discounts,
                &m.mid,
                sim_user_tier.is_some(),
                sim_user_tier.as_deref(),
                sim_naive_dt,
            )
        })
        .unwrap_or((None, None));
    let has_sim_user = !resolved_real_user_id.is_empty();
    let sim_ctx = crate::relay::proxy::UserContext {
        user_id: resolved_real_user_id,
        has_active_voucher: has_sim_user,
        has_active_coupon: has_sim_user,
        ..crate::relay::proxy::UserContext::from_discounts(
            resolved_level_discount,
            resolved_discount_type,
            None,
        )
    };
    let discounts = crate::relay::resolve_billing_discounts(
        state,
        (active_model.as_ref(), db_rule.as_ref()),
        &sim_ctx,
        (user_mid_discount, user_mid_cache_read_discount),
        channel.rate,
        (&requested_model, &resolved_model),
        None,
    )
    .await;
    let src_discount = discounts.src_d;
    let discount_source_name = discounts.src_name;
    let billing_discount = discounts.bill_d;
    let is_floor_hit = discounts.floor.is_some();

    // 12. 最终算力计费与时段倍率折算
    let split = crate::relay::compute_cost_raw_split(
        active_model.as_ref(),
        db_rule.as_ref(),
        &usage_tokens,
        billing_discount,
        discounts.cache_read_discount_arg(),
        &extracted_features,
    );
    let mut cost_after_discount = split.cost;
    let mut detail_str = split.detail;

    // 替换货币占位符为站点实际货币配置
    let currency_settings = crate::api::settings::get_currency_settings(state).await;
    let c_unit = &currency_settings.currency_unit;
    let c_sym = &currency_settings.currency_symbol;
    detail_str = detail_str.replace('¤', c_unit);
    discounts.replace_discount_label(&mut detail_str, split.cache_read_raw, "保底限价生效");

    // 峰谷时段倍率叠加
    let applied_tm = if (time_multiplier - 1.0).abs() > 0.00001 {
        cost_after_discount *= time_multiplier;
        detail_str = format!(
            "{} * {}倍(时段倍率)",
            detail_str,
            crate::relay::fmt_discount_rate(time_multiplier)
        );
        time_multiplier
    } else {
        1.0
    };

    discounts.append_floor_notes(&mut detail_str, split.cache_read_raw, "低于保底限价");

    if let Some(blended) = discounts.maybe_blend_partial_cost(
        cost_after_discount,
        split.regular_raw * applied_tm,
        split.cache_read_raw * applied_tm,
        active_model.as_ref(),
    ) {
        cost_after_discount = blended;
        detail_str.push_str(" | 卡券面值部分抵扣折算");
    }

    if mapping_hit {
        detail_str.push_str(&format!(
            " | 渠道映射: {} ➞ {}",
            requested_model, resolved_model
        ));
    }
    if ((is_floor_hit || discount_source_name == "站点折扣限价") && site_changed)
        || (discount_source_name == "全站折扣" && global_changed)
    {
        if is_limited_discount {
            detail_str.push_str(" | 限时折扣");
        } else {
            detail_str.push_str(" | 时段折扣");
        }
    }

    let actual_cost = crate::money::round_money(cost_after_discount);

    // 13. 预扣费冻结与差额退补（对齐生产环境：视频分类模型按秒动态预扣，防止透支）
    let is_video_model = active_model.as_ref().is_some_and(|m| {
        m.type_name.as_deref().unwrap_or("").contains("视频")
    }) || extracted_features.has_video;

    let unit_pre = active_model
        .as_ref()
        .map(|m| m.pre_deduction)
        .unwrap_or(0.0);
    let dur = crate::relay::pricing::pre_deduct_video_seconds(extracted_features.duration_seconds);
    let (pre_deducted, is_by_second) = if is_video_model && unit_pre > 0.0 {
        (crate::money::round_money(unit_pre * dur), true)
    } else {
        (crate::money::round_money(unit_pre), false)
    };

    let refund_amount = if pre_deducted > actual_cost {
        crate::money::round_money(pre_deducted - actual_cost)
    } else {
        0.0
    };
    let additional_deduct = if actual_cost > pre_deducted {
        crate::money::round_money(actual_cost - pre_deducted)
    } else {
        0.0
    };

    // 14. 上游成本与毛利率核算
    let upstream_cost = crate::money::round_money(base_cost_raw * resolved_upstream_rate);
    let gross_profit = crate::money::round_money(actual_cost - upstream_cost);
    let margin_percent = if actual_cost.abs() > 0.000001 {
        ((actual_cost - upstream_cost) / actual_cost * 10000.0).round() / 100.0
    } else {
        0.0
    };
    let is_loss_making = actual_cost < upstream_cost;
    let margin_warning_message = if is_loss_making {
        Some(format!(
            "⚠️ 严重风险：当前终端收费 {} {:.6} 低于上游采购成本 {} {:.6}，单次调用亏损 {} {:.6}（毛利率 {:.2}%）。请立即提高渠道倍率或提高模型保底限价！",
            c_sym, actual_cost, c_sym, upstream_cost, c_sym, (upstream_cost - actual_cost).abs(), margin_percent
        ))
    } else {
        None
    };

    // 15. 组装 Pipeline Trace 全链路分步演化详情
    let mut steps = Vec::new();

    // Step 1: 路由与别名解析
    steps.push(PipelineTraceStep {
        step: 1,
        stage: "routing".into(),
        title: "路由与模型映射解析".into(),
        formula: format!("{} ➞ {}", requested_model, resolved_model),
        description: if mapping_hit {
            format!(
                "成功命中{}，实际将请求上游真实模型名 {}",
                mapping_source, resolved_model
            )
        } else {
            "未配置模型重命名映射，直接按请求模型名直通转发上游".into()
        },
        value: None,
        status: "normal".into(),
    });

    // Step 2: 预扣费冻结校验（对齐生产：本模型可用卡券优先承担，账户只需覆盖卡券盖不住的部分）
    let sim_card_cap = crate::money::round_money(discounts.blend_credits.iter().map(|c| c.0).sum());
    let sim_card_take = crate::money::round_money(sim_card_cap.min(pre_deducted.max(0.0)));
    let pre_deduct_pass = user_context_balance >= pre_deducted
        || (sim_card_cap > 0.0
            && user_context_balance >= 0.0
            && crate::money::round_money(user_context_balance + sim_card_cap) >= pre_deducted);
    let step2_formula = if is_by_second {
        format!(
            "按秒预扣冻结: {} {}/秒 × {:.0}秒 = {} {}",
            crate::money::format_clean_money(unit_pre),
            c_unit,
            dur,
            crate::money::format_clean_money(pre_deducted),
            c_unit
        )
    } else {
        format!("预扣冻结: {:.6} {}", pre_deducted, c_unit)
    };
    let step2_formula = if sim_card_take > 0.0 {
        format!(
            "{} | 卡券优先承担 {:.6} {}，账户冻结 {:.6} {}",
            step2_formula,
            sim_card_take,
            c_unit,
            crate::money::round_money(pre_deducted - sim_card_take),
            c_unit
        )
    } else {
        step2_formula
    };
    let step2_desc = if pre_deducted <= 0.0 {
        "该模型未配置固定或按秒预扣金额，请求前免冻结直接透传".into()
    } else if !pre_deduct_pass {
        if is_by_second {
            format!(
                "模拟用户可用余额 {:.4} {} 不足，无法满足按秒预扣要求 {:.4} {}（{} {}/秒 × {:.0}秒），线上将被拦截",
                user_context_balance, c_unit, pre_deducted, c_unit, crate::money::format_clean_money(unit_pre), c_unit, dur
            )
        } else {
            format!(
                "模拟用户可用余额 {:.4} {} 不足，无法满足预扣 {:.4} {}，线上将被拦截",
                user_context_balance, c_unit, pre_deducted, c_unit
            )
        }
    } else if is_by_second {
        format!(
            "检测到当前为视频生成任务，系统严格执行「每秒预扣单价 × 视频时长」动态预扣机制。模拟用户钱包可用余额 {:.4} {} ≥ 预扣要求 {:.4} {}，预扣冻结校验通过",
            user_context_balance, c_unit, pre_deducted, c_unit
        )
    } else {
        format!(
            "模拟用户钱包可用余额 {:.4} {} ≥ 预扣要求 {:.4} {}，预扣冻结校验通过",
            user_context_balance, c_unit, pre_deducted, c_unit
        )
    };
    steps.push(PipelineTraceStep {
        step: 2,
        stage: "pre_deduct".into(),
        title: if is_by_second {
            "预扣费冻结校验 (按秒预扣)".into()
        } else {
            "预扣费冻结校验".into()
        },
        formula: step2_formula,
        description: step2_desc,
        value: Some(pre_deducted),
        status: if pre_deduct_pass {
            "pass".into()
        } else {
            "danger".into()
        },
    });

    // Step 3: 基准算力费用
    let raw_base_with_unit = raw_base_detail.replace('¤', c_unit);
    let clean_base_detail = raw_base_with_unit
        .strip_suffix(" * 1.00倍率")
        .or_else(|| raw_base_with_unit.strip_suffix("*1.00倍率"))
        .map(str::to_string)
        .unwrap_or_else(|| raw_base_with_unit.replace(" * 1.00倍率", ""));
    steps.push(PipelineTraceStep {
        step: 3,
        stage: "base_cost".into(),
        title: "基准未折算算力费用".into(),
        formula: format!("基础算力原价 = {:.6} {}", base_cost_raw, c_unit),
        description: if let Some(ref rule) = db_rule {
            format!(
                "采用计费规则 [{}] 进行基础计费：{}",
                rule.name, clean_base_detail
            )
        } else if let Some(ref rname) = disabled_rule_name {
            format!(
                "原关联计费模板 [{}] 已停用（线上将被 403 拦截），当前仅按系统默认兜底公式（1M Tokens = 1.0 货币单位）演算",
                rname
            )
        } else {
            "未关联计费规则，触发系统统一默认兜底公式（1M Tokens = 1.0 货币单位）".into()
        },
        value: Some(base_cost_raw),
        status: if db_rule.is_some() {
            "normal".into()
        } else {
            "warn".into()
        },
    });

    // Step 4: 多维折扣策略判定
    let sim_mask = crate::relay::proxy::normalize_discount_mask(resolved_discount_type);
    let is_site_floor_mode = sim_mask == crate::relay::proxy::DISC_SITE_FLOOR;
    let step4_desc = if is_site_floor_mode {
        let model_site_on = active_model
            .as_ref()
            .is_some_and(|m| m.site_discount_enabled == 1);
        let cache_note = if discounts.cache_applicable {
            format!(
                "；缓存读取 = {}x（来源: {}）",
                crate::relay::fmt_discount_rate(discounts.cache_src_d),
                discounts.cache_src_name
            )
        } else {
            String::new()
        };
        if model_site_on {
            format!(
                "用户上下文: {}；该等级启用「模型站点折扣限价」（单选互斥，已忽略等级/专享/全站/渠道折扣），直接按当前模型 API 折扣限价 {}x 结算{}",
                user_identity_desc,
                crate::relay::fmt_discount_rate(src_discount),
                cache_note
            )
        } else {
            format!(
                "用户上下文: {}；该等级启用「模型站点折扣限价」（单选互斥），当前模型未开启 API 折扣限价，回退按{} {}x 结算{}",
                user_identity_desc,
                discount_source_name,
                crate::relay::fmt_discount_rate(src_discount),
                cache_note
            )
        }
    } else {
        let level_disc_str = if (sim_mask & crate::relay::proxy::DISC_LEVEL) != 0 {
            format!("{}x", crate::relay::fmt_discount_rate(resolved_level_discount))
        } else {
            format!("{}x(未勾选)", crate::relay::fmt_discount_rate(resolved_level_discount))
        };
        let umd_str = match user_mid_discount {
            Some(d) if (sim_mask & crate::relay::proxy::DISC_USER_MODEL) != 0 => {
                format!("{}x", crate::relay::fmt_discount_rate(d))
            }
            Some(d) => format!("{}x(未勾选)", crate::relay::fmt_discount_rate(d)),
            None => "无".into(),
        };
        let global_str = match active_model
            .as_ref()
            .filter(|m| m.global_discount_enabled == 1)
        {
            Some(m) if (sim_mask & crate::relay::proxy::DISC_GLOBAL) != 0 => {
                format!("{}x", crate::relay::fmt_discount_rate(m.global_discount))
            }
            Some(m) => format!("{}x(未勾选)", crate::relay::fmt_discount_rate(m.global_discount)),
            None => "未启用".into(),
        };
        let ch_rate_str = if (sim_mask & crate::relay::proxy::DISC_CHANNEL) != 0 {
            format!("{}x", crate::relay::fmt_discount_rate(channel.rate))
        } else {
            format!("{}x(未勾选)", crate::relay::fmt_discount_rate(channel.rate))
        };
        let cache_global_note = if discounts.cache_applicable {
            let cr_global = match active_model
                .as_ref()
                .filter(|m| m.global_discount_enabled == 1)
            {
                Some(m) => format!(
                    "{}x",
                    crate::relay::fmt_discount_rate(m.effective_cache_read_global_discount())
                ),
                None => "未启用".into(),
            };
            let cr_umd_part = match user_mid_cache_read_discount {
                Some(d) if user_mid_discount.is_none_or(|reg| (d - reg).abs() > 1e-6) => {
                    format!("，专享读缓: {}x", crate::relay::fmt_discount_rate(d))
                }
                _ => String::new(),
            };
            format!(
                "；缓存读取独立折扣（全站缓存读取倍率: {}{}）= {}x（来源: {}）",
                cr_global,
                cr_umd_part,
                crate::relay::fmt_discount_rate(discounts.cache_src_d),
                discounts.cache_src_name
            )
        } else {
            String::new()
        };
        format!(
            "用户上下文: {}；从已勾选折扣项中匹配最低值 MIN(等级折扣: {}, 专享折扣: {}, 全站折扣: {}, 渠道倍率: {}) = {}x{}",
            user_identity_desc,
            level_disc_str,
            umd_str,
            global_str,
            ch_rate_str,
            crate::relay::fmt_discount_rate(src_discount),
            cache_global_note
        )
    };
    steps.push(PipelineTraceStep {
        step: 4,
        stage: "discount".into(),
        title: "多维折扣比对判定".into(),
        formula: if discounts.cache_applicable {
            format!(
                "常规折扣 = {}x（来源: {}） | 缓存读取 = {}x（来源: {}）",
                crate::relay::fmt_discount_rate(src_discount),
                discount_source_name,
                crate::relay::fmt_discount_rate(discounts.cache_src_d),
                discounts.cache_src_name
            )
        } else {
            format!(
                "{} = {}x（来源: {}）",
                if is_site_floor_mode { "匹配折扣" } else { "最低匹配折扣" },
                crate::relay::fmt_discount_rate(src_discount),
                discount_source_name
            )
        },
        description: step4_desc,
        value: Some(src_discount),
        status: "normal".into(),
    });

    // Step 5: 保底限价拦截
    let cache_floor_hit = discounts.cache_applicable && discounts.cache_floor.is_some();
    let regular_floor_formula = if is_floor_hit {
        format!(
            "触碰保底: 匹配折扣 {}x ({}) < 保底 {}x ➞ 强制保底 {}x",
            crate::relay::fmt_discount_rate(src_discount),
            discount_source_name,
            crate::relay::fmt_discount_rate(billing_discount),
            crate::relay::fmt_discount_rate(billing_discount)
        )
    } else {
        format!(
            "最终有效倍率 = {}x（{}）",
            crate::relay::fmt_discount_rate(billing_discount),
            discount_source_name
        )
    };
    let step5_formula = if discounts.cache_applicable {
        let cache_part = if cache_floor_hit {
            format!(
                "缓存读取触碰限价 {}x ({}) ➞ 保底 {}x",
                crate::relay::fmt_discount_rate(discounts.cache_src_d),
                discounts.cache_src_name,
                crate::relay::fmt_discount_rate(discounts.cache_bill_d)
            )
        } else {
            format!(
                "缓存读取最终倍率 = {}x（{}）",
                crate::relay::fmt_discount_rate(discounts.cache_bill_d),
                discounts.cache_src_name
            )
        };
        format!("{} | {}", regular_floor_formula, cache_part)
    } else {
        regular_floor_formula
    };
    let step5_desc = match (is_floor_hit, cache_floor_hit) {
        (true, true) => format!(
            "⚠️ 常规与缓存读取均触及模型保底限价（常规 {}x，缓存读取 {}x），系统已自动触发安全拦截兜底",
            crate::relay::fmt_discount_rate(billing_discount),
            crate::relay::fmt_discount_rate(discounts.cache_bill_d)
        ),
        (true, false) => format!(
            "⚠️ 触及模型设置的保底限价（{}x），系统已自动触发安全拦截兜底，保护平台成本不倒贴",
            crate::relay::fmt_discount_rate(billing_discount)
        ),
        (false, true) => format!(
            "⚠️ 缓存读取折扣触及模型缓存读取保底限价（{}x），常规项仍按 {}x 结算",
            crate::relay::fmt_discount_rate(discounts.cache_bill_d),
            crate::relay::fmt_discount_rate(billing_discount)
        ),
        (false, false) => "折扣倍率未低于模型保底限价，按匹配到的最低折扣倍率结算".into(),
    };
    steps.push(PipelineTraceStep {
        step: 5,
        stage: "channel_rate_and_floor".into(),
        title: "折扣保底限价校验".into(),
        formula: step5_formula,
        description: step5_desc,
        value: Some(billing_discount),
        status: if is_floor_hit || cache_floor_hit {
            "warn".into()
        } else {
            "pass".into()
        },
    });

    // Step 6: 峰谷时段倍率折算
    steps.push(PipelineTraceStep {
        step: 6,
        stage: "time_multiplier".into(),
        title: "峰谷时段倍率折算".into(),
        formula: format!(
            "时段倍率 = {}x（模拟时钟: {:02}:{:02}:{:02}）",
            crate::relay::fmt_discount_rate(time_multiplier),
            sim_local_time.hour(),
            sim_local_time.minute(),
            sim_local_time.second()
        ),
        description: if (time_multiplier - 1.0).abs() > 0.00001 {
            format!(
                "当前模拟时间匹配到计费规则的时段波段系数，金额乘以 {} 倍",
                crate::relay::fmt_discount_rate(time_multiplier)
            )
        } else {
            "当前时段处于基准常价格区间或未启用时段倍率，无额外时段乘数".into()
        },
        value: Some(time_multiplier),
        status: "normal".into(),
    });

    // Step 7: 最终结算与退补对账
    let settlement_prefix = if is_by_second {
        "[按秒预扣结算] "
    } else {
        "[预扣结算] "
    };
    steps.push(PipelineTraceStep {
        step: 7,
        stage: "settlement".into(),
        title: if is_by_second {
            "最终结算与差额退补 (按秒结算)".into()
        } else {
            "最终结算与差额退补".into()
        },
        formula: format!(
            "{}实扣金额 = {:.6} {}（预扣差额: {}{:.6} {}）",
            settlement_prefix,
            actual_cost,
            c_unit,
            if refund_amount > 0.0 { "+" } else { "-" },
            if refund_amount > 0.0 {
                refund_amount
            } else {
                additional_deduct
            },
            c_unit
        ),
        description: if refund_amount > 0.0 {
            format!(
                "{}预扣 {:.6} {} 大于实际结算消费，将向用户原路退回余额 {:.6} {}",
                settlement_prefix, pre_deducted, c_unit, refund_amount, c_unit
            )
        } else if additional_deduct > 0.0 {
            format!(
                "{}实际结算金额超出预扣，将从用户余额中追加补扣 {:.6} {}",
                settlement_prefix, additional_deduct, c_unit
            )
        } else {
            format!(
                "{}预扣金额与实际消费完全一致，无需额外退补",
                settlement_prefix
            )
        },
        value: Some(actual_cost),
        status: "normal".into(),
    });

    // Step 8: 上游成本与毛利核算
    steps.push(PipelineTraceStep {
        step: 8,
        stage: "cost_and_margin".into(),
        title: "上游采购成本与毛利核算".into(),
        formula: format!(
            "平台实收 {:.6} - 上游成本 {:.6} = 毛利润 {}{:.6} {} (毛利率 {:.2}%)",
            actual_cost,
            upstream_cost,
            if gross_profit >= 0.0 { "+" } else { "" },
            gross_profit,
            c_unit,
            margin_percent
        ),
        description: if is_loss_making {
            format!(
                "⚠️ 出现负毛利倒贴！采购成本超出终端收取 {:.6} {}，建议调整渠道倍率至 ≥ {:.2}x",
                (upstream_cost - actual_cost).abs(),
                c_unit,
                if base_cost_raw > 0.0 {
                    upstream_cost / base_cost_raw
                } else {
                    1.0
                }
            )
        } else {
            format!(
                "平台盈利健康，当前单次调用毛利为 +{:.6} {}，利润率处于合理安全空间",
                gross_profit, c_unit
            )
        },
        value: Some(gross_profit),
        status: if is_loss_making {
            "danger".into()
        } else {
            "pass".into()
        },
    });

    // 16. 构建响应体
    let rates_json = if let Some(ref r) = db_rule {
        serde_json::json!({
            "prompt_rate": r.prompt_rate,
            "completion_rate": r.completion_rate,
            "cached_rate": r.cached_rate,
            "fixed_rate": r.fixed_rate,
            "duration_rate": r.duration_rate,
        })
    } else {
        serde_json::json!({
            "default_rate": 1.0,
            "per_million": 1.0
        })
    };

    Ok(SimulateBillingResponse {
        success: true,
        channel_info: ChannelSimInfo {
            channel_id: channel.id,
            channel_name: channel.name,
            channel_rate: channel.rate,
            provider_type: channel.provider_type,
            group_aid: channel.group_aid,
            status: channel.status,
            is_disabled,
            quota_warning: channel_quota_warn,
        },
        available_sub_channels,
        routing: RoutingSimInfo {
            requested_model,
            resolved_model,
            model_mapping_hit: mapping_hit,
            mapping_source,
        },
        billing_rule: BillingRuleSimInfo {
            rule_id: db_rule.as_ref().map(|r| r.id),
            rule_name: db_rule
                .as_ref()
                .map(|r| r.name.clone())
                .unwrap_or_else(|| "系统默认兜底规则".into()),
            pricing_type: db_rule
                .as_ref()
                .map(|r| r.pricing_type.clone())
                .unwrap_or_else(|| "token".into()),
            billing_type: db_rule
                .as_ref()
                .map(|r| r.billing_type.clone())
                .unwrap_or_else(|| "tokens".into()),
            billing_rule: db_rule
                .as_ref()
                .map(|r| r.billing_rule.clone())
                .unwrap_or_else(|| "standard".into()),
            is_default_fallback: db_rule.is_none(),
            rates: rates_json,
        },
        pipeline_trace: steps,
        settlement: SettlementSummary {
            pre_deducted,
            actual_cost,
            refund_amount,
            additional_deduct,
            billing_detail_text: detail_str,
        },
        cost_and_margin: CostAndMarginAnalysis {
            upstream_name: resolved_upstream_name,
            upstream_rate: resolved_upstream_rate,
            upstream_cost,
            gross_profit,
            margin_percent,
            is_loss_making,
            warning_message: margin_warning_message,
        },
        warning: general_warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_parse_simulated_time_formats_and_fallback() {
        let tz: Tz = "Asia/Shanghai".parse().unwrap();
        let now = tz.with_ymd_and_hms(2026, 11, 23, 10, 30, 0).unwrap();

        let (dt, t, wd) = parse_simulated_time(Some("02:30:00"), tz, now);
        assert_eq!(dt, chrono::NaiveDate::from_ymd_opt(2026, 11, 23).unwrap().and_hms_opt(2, 30, 0).unwrap());
        assert_eq!(t, chrono::NaiveTime::from_hms_opt(2, 30, 0).unwrap());
        assert_eq!(wd, chrono::Weekday::Mon);

        let (dt, t, _) = parse_simulated_time(Some("07:30"), tz, now);
        assert_eq!(dt, chrono::NaiveDate::from_ymd_opt(2026, 11, 23).unwrap().and_hms_opt(7, 30, 0).unwrap());
        assert_eq!(t, chrono::NaiveTime::from_hms_opt(7, 30, 0).unwrap());

        let (dt, t, wd) = parse_simulated_time(Some("2026-12-01 23:59:59"), tz, now);
        assert_eq!(dt, chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap().and_hms_opt(23, 59, 59).unwrap());
        assert_eq!(t, chrono::NaiveTime::from_hms_opt(23, 59, 59).unwrap());
        assert_eq!(wd, chrono::Weekday::Tue);

        let (dt, t, _) = parse_simulated_time(Some("2026-12-01 23:59"), tz, now);
        assert_eq!(dt, chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap().and_hms_opt(23, 59, 0).unwrap());
        assert_eq!(t, chrono::NaiveTime::from_hms_opt(23, 59, 0).unwrap());

        // 2026-12-01T15:30:00Z -> Asia/Shanghai 2026-12-01 23:30:00
        let (dt, t, wd) = parse_simulated_time(Some("2026-12-01T15:30:00Z"), tz, now);
        assert_eq!(dt, chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap().and_hms_opt(23, 30, 0).unwrap());
        assert_eq!(t, chrono::NaiveTime::from_hms_opt(23, 30, 0).unwrap());
        assert_eq!(wd, chrono::Weekday::Tue);

        let (dt_empty, _, _) = parse_simulated_time(Some("  "), tz, now);
        assert_eq!(dt_empty, now.naive_local());
        let (dt_bad, _, _) = parse_simulated_time(Some("not-a-time"), tz, now);
        assert_eq!(dt_bad, now.naive_local());
    }

    #[test]
    fn test_build_sim_mapping_res_scenes() {
        let base_feat = SimulateFeatures {
            resolution: Some("2k".into()),
            ..Default::default()
        };
        assert_eq!(build_sim_mapping_res(Some(&base_feat), None).as_deref(), Some("2k:text"));

        let by_ref_count = SimulateFeatures {
            resolution: Some("2k".into()),
            image_ref_count: Some(2),
            ..Default::default()
        };
        assert_eq!(build_sim_mapping_res(Some(&by_ref_count), None).as_deref(), Some("2k:image"));

        let by_flag = SimulateFeatures {
            size: Some("1080p".into()),
            has_image_ref: Some(true),
            ..Default::default()
        };
        assert_eq!(build_sim_mapping_res(Some(&by_flag), None).as_deref(), Some("1080p:image"));

        let by_img_tokens = SimulateUsage {
            image_tokens: 256,
            ..Default::default()
        };
        assert_eq!(
            build_sim_mapping_res(Some(&base_feat), Some(&by_img_tokens)).as_deref(),
            Some("2k:image")
        );

        // video 优先级高于 image
        let by_vid_ref = SimulateFeatures {
            resolution: Some("720p".into()),
            video_ref_seconds: Some(4.0),
            image_ref_count: Some(2),
            ..Default::default()
        };
        assert_eq!(build_sim_mapping_res(Some(&by_vid_ref), None).as_deref(), Some("720p:video"));

        let by_has_vid = SimulateFeatures {
            resolution: Some("1080p".into()),
            has_video: Some(true),
            has_image_ref: Some(true),
            ..Default::default()
        };
        assert_eq!(build_sim_mapping_res(Some(&by_has_vid), None).as_deref(), Some("1080p:video"));

        let pre_qualified = SimulateFeatures {
            resolution: Some("720p:image".into()),
            has_video: Some(true),
            ..Default::default()
        };
        assert_eq!(build_sim_mapping_res(Some(&pre_qualified), None).as_deref(), Some("720p:image"));
    }

    #[test]
    fn test_simulate_features_hdr_deserialize() {
        let def: SimulateFeatures = serde_json::from_str("{}").unwrap();
        assert_eq!(def.hdr, None);
        let enabled: SimulateFeatures = serde_json::from_str(r#"{"hdr":true}"#).unwrap();
        assert_eq!(enabled.hdr, Some(true));
    }
}
