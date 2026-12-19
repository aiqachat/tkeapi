/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::{AppError, AppResult};
use crate::models::{
    Channel, ChannelListResponse, ChannelSafe, CreateChannelRequest, SiteStorageBrief,
    SiteStorageProfileBrief, UpdateChannelRequest,
};
use crate::AppState;
use axum::{
    extract::{Path, State},
    Json,
};
use std::sync::Arc;

async fn ensure_ha_channel_rule(
    state: &AppState,
    provider_type: &str,
    config: &serde_json::Value,
) -> AppResult<()> {
    if provider_type != "high_availability_group" {
        return Ok(());
    }
    let Some(id) = config
        .get("rule")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    else {
        return Ok(());
    };
    let bundle = crate::relay::relay_settings::get_cached_ha_rules(&state.db).await;
    if bundle.has_id(id) {
        Ok(())
    } else {
        Err(AppError::BadRequest("所选高可用规则不存在".into()))
    }
}

fn validate_channel_upstream(
    provider_type: &str,
    preset_id: Option<i64>,
    config: &serde_json::Value,
) -> AppResult<()> {
    let has_preset = preset_id.is_some_and(|id| id > 0);
    let valid = match provider_type {
        "high_availability_group" => config
            .get("sub_channels")
            .and_then(|v| v.as_array())
            .is_some_and(|a| !a.is_empty()),
        "volcengine" => {
            config
                .get("volcengine_enhance_credential_id")
                .is_some_and(|v| {
                    v.as_str().is_some_and(|s| !s.trim().is_empty())
                        || v.as_i64().is_some_and(|id| id > 0)
                })
                || has_preset
        }
        "comfyui" => {
            config
                .get("comfyui_server_ids")
                .and_then(|v| v.as_array())
                .is_some_and(|a| !a.is_empty())
                || config
                    .get("comfyui_server_id")
                    .and_then(|v| v.as_i64())
                    .is_some_and(|id| id > 0)
                || has_preset
        }
        _ => has_preset,
    };
    if !valid {
        return Err(AppError::BadRequest("请选择上游渠道".to_string()));
    }
    Ok(())
}

/// 按渠道当前模式（高可用虚拟组 vs 普通单渠道）严格清洗并隔离映射字段：
/// - 高可用组 (`high_availability_group`)：清空单渠道 `model_mapping` (`"{}"`)，仅保留当前绑定 `sub_channels` 的 `ha_model_mapping` 与 `res_model_mapping`（剔除 `"default"` 及已解绑子渠道）；
/// - 普通单渠道：移除 `ha_model_mapping`，`res_model_mapping` 仅保留 `"default"` 作用域。
fn sanitize_channel_mappings_by_mode(
    provider_type: &str,
    model_mapping: &mut String,
    config_val: &mut serde_json::Value,
) {
    let is_ha = provider_type == "high_availability_group";
    if is_ha {
        *model_mapping = "{}".to_string();
    }
    let Some(cfg_obj) = config_val.as_object_mut() else {
        return;
    };
    let bound_subs: std::collections::HashSet<String> = if is_ha {
        cfg_obj
            .get("sub_channels")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        v.as_i64()
                            .map(|n| n.to_string())
                            .or_else(|| v.as_str().map(|s| s.trim().to_string()))
                    })
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        cfg_obj.remove("ha_model_mapping");
        cfg_obj.remove("ha_model_disabled_subs");
        std::collections::HashSet::new()
    };

    if is_ha {
        if let Some(ha_map) = cfg_obj
            .get_mut("ha_model_mapping")
            .and_then(|v| v.as_object_mut())
        {
            for obj in ha_map.values_mut().filter_map(|v| v.as_object_mut()) {
                obj.retain(|sub_id, alias| {
                    bound_subs.contains(sub_id)
                        && alias.as_str().is_some_and(|s| !s.trim().is_empty())
                });
            }
            ha_map.retain(|_, v| v.as_object().is_some_and(|o| !o.is_empty()));
            if ha_map.is_empty() {
                cfg_obj.remove("ha_model_mapping");
            }
        }
        if let Some(ovs) = cfg_obj
            .get_mut("upstream_overrides")
            .and_then(|v| v.as_object_mut())
        {
            ovs.retain(|sub_id, v| {
                if !bound_subs.contains(sub_id) {
                    return false;
                }
                let Some(o) = v.as_object_mut() else {
                    return false;
                };
                if o.get("status").and_then(|s| s.as_i64()) != Some(0) {
                    o.remove("disable_reason");
                }
                !o.is_empty()
            });
            if ovs.is_empty() {
                cfg_obj.remove("upstream_overrides");
            }
        }
        if let Some(dis_map) = cfg_obj
            .get_mut("ha_model_disabled_subs")
            .and_then(|v| v.as_object_mut())
        {
            for arr in dis_map.values_mut().filter_map(|v| v.as_array_mut()) {
                arr.retain(|x| {
                    x.as_i64()
                        .is_some_and(|id| bound_subs.contains(&id.to_string()))
                });
            }
            dis_map.retain(|_, v| v.as_array().is_some_and(|a| !a.is_empty()));
            if dis_map.is_empty() {
                cfg_obj.remove("ha_model_disabled_subs");
            }
        }
    }

    if let Some(res_map) = cfg_obj
        .get_mut("res_model_mapping")
        .and_then(|v| v.as_object_mut())
    {
        for obj in res_map.values_mut().filter_map(|v| v.as_object_mut()) {
            obj.retain(|scope, tiers| {
                let valid_scope = if is_ha {
                    scope != "default" && bound_subs.contains(scope)
                } else {
                    scope == "default"
                };
                valid_scope
                    && tiers.as_object().is_some_and(|t| {
                        t.values()
                            .any(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
                    })
            });
        }
        res_map.retain(|_, v| v.as_object().is_some_and(|o| !o.is_empty()));
        if res_map.is_empty() {
            cfg_obj.remove("res_model_mapping");
        }
    }
}

struct PrevChannelQuotaSnap {
    provider_type: String,
    preset_id: Option<i64>,
    status: i64,
    config: serde_json::Value,
}

/// 渠道分组创建/编辑保存时的上游预设额度状态对齐与守卫（直查 DB 杜绝多节点 5 秒旧缓存误拦/绕过）：
/// - 禁止在预设额度仍处于耗尽态时手动强行重新启用对应的单上游渠道分组、HA 子渠道或全子渠耗尽的 HA 分组；
/// - 新建或新绑定已耗尽预设时，自动以 `quota_exhausted:<dim>` 关闭该 HA 子渠道（若全子渠耗尽则暂停整组为 `quota_exhausted:ha_all`）或暂时禁用该单上游渠道分组；
/// - 启用、管理员主动禁用或显式 `clear_auto_disable_reason = true`（转为手动永久禁用）时，清理顶层 `disable_reason`，避免周期重置误恢复。
async fn load_preset_quota_exhausted(
    state: &AppState,
    preset_id: i64,
) -> AppResult<Option<(String, &'static str)>> {
    let cfg_opt: Option<crate::models::ChannelConfig> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM channel_configs WHERE id = ?"),
    )
    .bind(preset_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(cfg) = cfg_opt.filter(|c| c.has_any_quota_limit()) else {
        return Ok(None);
    };
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (_, now_week, now_month) = crate::models::quota_period_keys(&tz_name);
    Ok(cfg
        .quota_exhausted_reason(&tz_name, &now_week, &now_month)
        .map(|reason| (cfg.name, reason)))
}

async fn reconcile_channel_preset_quota(
    state: &AppState,
    prev: Option<&PrevChannelQuotaSnap>,
    provider_type: &str,
    preset_id: Option<i64>,
    status: &mut i64,
    config_val: &mut serde_json::Value,
    clear_auto_disable_reason: bool,
) -> AppResult<()> {
    use crate::models::channel::{extract_channel_disable_reason, extract_upstream_override};
    use crate::models::channel_quota::{
        is_quota_exhausted_reason, quota_exhausted_label_cn, QUOTA_EXHAUSTED_HA_ALL_REASON,
    };

    let old_reason = prev.and_then(|p| extract_channel_disable_reason(&p.config));

    if provider_type == "high_availability_group" {
        let sub_ids = crate::relay::channel_quota::extract_sub_channel_ids(config_val);
        let configs_map: std::collections::HashMap<i64, crate::models::ChannelConfig> =
            if sub_ids.is_empty() {
                std::collections::HashMap::new()
            } else {
                let rows: Vec<crate::models::ChannelConfig> = sqlx::query_as(
                    &state
                        .db
                        .format_query("SELECT * FROM channel_configs WHERE id = ANY(?)"),
                )
                .bind(&sub_ids)
                .fetch_all(&state.db.pool)
                .await?;
                rows.into_iter().map(|c| (c.id, c)).collect()
            };

        if sub_ids
            .iter()
            .any(|id| configs_map.get(id).is_some_and(|c| c.has_any_quota_limit()))
        {
            let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
            let (_, now_week, now_month) = crate::models::quota_period_keys(&tz_name);
            let old_ha_cfg = prev
                .filter(|p| p.provider_type == "high_availability_group")
                .map(|p| &p.config);
            for &sub_id in &sub_ids {
                let Some(cfg) = configs_map.get(&sub_id) else {
                    continue;
                };
                let Some(reason) = cfg.quota_exhausted_reason(&tz_name, &now_week, &now_month)
                else {
                    continue;
                };
                let new_disabled =
                    extract_upstream_override(config_val, sub_id).and_then(|o| o.status) == Some(0);
                if new_disabled {
                    // 注意：若管理员显式删去 disable_reason（转为手动永久关闭），plan_ha_sub_quota_override 会尊重手动关闭不覆写
                    crate::relay::channel_quota::plan_ha_sub_quota_override(
                        config_val,
                        sub_id,
                        Some(reason),
                    );
                    continue;
                }
                let was_disabled_in_prev = old_ha_cfg.is_some_and(|old_cfg| {
                    crate::relay::channel_quota::ha_sub_channels_contains(old_cfg, sub_id)
                        && extract_upstream_override(old_cfg, sub_id).and_then(|o| o.status)
                            == Some(0)
                });
                if was_disabled_in_prev {
                    return Err(AppError::BadRequest(format!(
                        "上游渠道配置「{}」{}，请先重置额度或提高限额后再启用",
                        cfg.name,
                        quota_exhausted_label_cn(reason)
                    )));
                }
                crate::relay::channel_quota::plan_ha_sub_quota_override(
                    config_val,
                    sub_id,
                    Some(reason),
                );
            }
        }

        // 评估 HA 整组可用性：若全部绑定子渠均关闭/不可用且存在额度耗尽关闭的子渠，整组自动暂停（quota_exhausted:ha_all）
        let has_any_usable_sub = sub_ids.iter().any(|&sid| {
            let not_closed =
                extract_upstream_override(config_val, sid).and_then(|o| o.status) != Some(0);
            let preset_active = configs_map.get(&sid).is_some_and(|c| c.status == 1);
            not_closed && preset_active
        });
        let has_any_quota_closed =
            crate::relay::channel_quota::ha_has_any_quota_closed_sub(config_val, &sub_ids);

        if *status != 0 {
            if let Some(obj) = config_val.as_object_mut() {
                obj.remove("disable_reason");
            }
            if !has_any_usable_sub && has_any_quota_closed {
                let re_enabling_ha = prev
                    .is_some_and(|p| p.status == 0 && p.provider_type == "high_availability_group");
                if re_enabling_ha {
                    return Err(AppError::BadRequest(
                        "该高可用渠道分组的所有上游渠道均已因额度耗尽关闭或不可用，请先重置/提高至少一个上游预设的额度，或新增可用上游后再启用".into(),
                    ));
                }
                *status = 0;
                if !config_val.is_object() {
                    *config_val = serde_json::json!({});
                }
                config_val["disable_reason"] = serde_json::json!(QUOTA_EXHAUSTED_HA_ALL_REASON);
            }
        } else if clear_auto_disable_reason {
            if let Some(obj) = config_val.as_object_mut() {
                obj.remove("disable_reason");
            }
        } else if let Some(p) = prev {
            if p.status == 1 {
                if let Some(obj) = config_val.as_object_mut() {
                    obj.remove("disable_reason");
                }
            } else if p.provider_type == "high_availability_group"
                && is_quota_exhausted_reason(old_reason.as_deref())
            {
                if has_any_usable_sub {
                    *status = 1;
                    if let Some(obj) = config_val.as_object_mut() {
                        obj.remove("disable_reason");
                    }
                } else if has_any_quota_closed {
                    if !config_val.is_object() {
                        *config_val = serde_json::json!({});
                    }
                    config_val["disable_reason"] = serde_json::json!(QUOTA_EXHAUSTED_HA_ALL_REASON);
                } else if let Some(obj) = config_val.as_object_mut() {
                    obj.remove("disable_reason");
                }
            } else if is_quota_exhausted_reason(extract_channel_disable_reason(config_val).as_deref())
            {
                if let Some(obj) = config_val.as_object_mut() {
                    obj.remove("disable_reason");
                }
            }
        } else if let Some(obj) = config_val.as_object_mut() {
            obj.remove("disable_reason");
        }
        return Ok(());
    }

    if *status != 0 {
        if let Some(obj) = config_val.as_object_mut() {
            obj.remove("disable_reason");
        }
        if let Some(pid) = preset_id {
            if let Some((cfg_name, reason)) = load_preset_quota_exhausted(state, pid).await? {
                let re_enabling_same_preset =
                    prev.is_some_and(|p| p.status == 0 && p.preset_id == Some(pid));
                if re_enabling_same_preset {
                    return Err(AppError::BadRequest(format!(
                        "绑定的上游渠道配置「{}」{}，请先重置额度或提高限额后再启用",
                        cfg_name,
                        quota_exhausted_label_cn(reason)
                    )));
                }
                *status = 0;
                if !config_val.is_object() {
                    *config_val = serde_json::json!({});
                }
                config_val["disable_reason"] = serde_json::json!(reason);
            }
        }
    } else if clear_auto_disable_reason {
        if let Some(obj) = config_val.as_object_mut() {
            obj.remove("disable_reason");
        }
    } else if let Some(p) = prev {
        if p.status == 1 {
            // 管理员主动禁用：清除系统自动禁用原因，避免周期刷新误恢复
            if let Some(obj) = config_val.as_object_mut() {
                obj.remove("disable_reason");
            }
        } else if p.preset_id == preset_id && is_quota_exhausted_reason(old_reason.as_deref()) {
            // 保持禁用态编辑名称/模型等字段：若预设仍耗尽则保留额度暂禁标记，否则清除
            let current_reason = match preset_id {
                Some(pid) => load_preset_quota_exhausted(state, pid)
                    .await?
                    .map(|(_, r)| r),
                None => None,
            };
            if let Some(reason) = current_reason {
                if !config_val.is_object() {
                    *config_val = serde_json::json!({});
                }
                config_val["disable_reason"] = serde_json::json!(reason);
            } else if let Some(obj) = config_val.as_object_mut() {
                obj.remove("disable_reason");
            }
        } else if is_quota_exhausted_reason(extract_channel_disable_reason(config_val).as_deref()) {
            if let Some(obj) = config_val.as_object_mut() {
                obj.remove("disable_reason");
            }
        }
    }

    Ok(())
}

async fn hydrate_channel_preset_schedule(state: &AppState, ch: &mut Channel) {
    if ch.provider_type == "high_availability_group" {
        return;
    }
    let Some(pid) = ch.preset_id else {
        return;
    };
    if let Ok(configs_map) = crate::relay::router::get_cached_channel_configs(&state.db).await {
        if let Some(preset) = configs_map.get(&pid) {
            let resolved = ch.resolve_upstream_config(preset);
            ch.rate = resolved.rate;
            ch.priority = resolved.priority;
            ch.weight = resolved.weight;
        }
    }
}

pub async fn list_channels(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
) -> AppResult<Json<ChannelListResponse>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(
        &ctx,
        "channels.groups|channels.configs|models.list|logs.usage|logs.requests|logs.tasks|plugin:high_availability_channel",
    ) {
        return Err(AppError::Forbidden("无权查看渠道列表".to_string()));
    }

    let mut channels: Vec<Channel> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM channels ORDER BY status DESC, sort_order DESC, priority DESC, id DESC",
    ))
    .fetch_all(&state.db.pool)
    .await?;
    for ch in &mut channels {
        crate::auth::upstream_crypto::decrypt_channel_in_place(ch);
    }

    let configs_map = crate::relay::router::get_cached_channel_configs(&state.db)
        .await
        .ok();
    if let Some(ref map) = configs_map {
        for ch in &mut channels {
            if ch.provider_type == "high_availability_group" {
                ch.model_mapping = "{}".to_string();
            } else if let Some(pid) = ch.preset_id {
                if let Some(preset) = map.get(&pid) {
                    let resolved = ch.resolve_upstream_config(preset);
                    ch.rate = resolved.rate;
                    ch.priority = resolved.priority;
                    ch.weight = resolved.weight;
                }
            }
        }
        channels.sort_by(|a, b| {
            b.status
                .cmp(&a.status)
                .then_with(|| b.sort_order.cmp(&a.sort_order))
                .then_with(|| b.priority.cmp(&a.priority))
                .then_with(|| b.id.cmp(&a.id))
        });
    }

    crate::relay::ha::scrub_failed_channels(&state);
    let now = std::time::Instant::now();
    let meltdown_map: std::collections::HashMap<i64, serde_json::Value> = channels
        .iter()
        .map(|ch| {
            (
                ch.id,
                build_channel_meltdown_value(&state, ch, configs_map.as_deref(), now),
            )
        })
        .collect();

    let managed_maps =
        crate::api::plugins::tkeapi_model_source::resale::load_managed_resource_maps(&state.db)
            .await;

    let safe_channels: Vec<ChannelSafe> = channels
        .into_iter()
        .map(|ch| {
            let managed = managed_maps.resolve_channel(ch.id, ch.group_aid.as_deref());
            // 列表响应始终脱敏上游 api_key，杜绝会话失陷时一键拖走全站上游官方密钥
            let mut safe = ChannelSafe::from(ch);
            if let Some((source_id, source_name)) = managed {
                safe.managed_by_plugin =
                    Some(crate::api::plugins::tkeapi_model_source::PLUGIN_NAME.to_string());
                safe.managed_source_id = Some(source_id);
                safe.managed_source_name = Some(source_name);
            }
            safe
        })
        .collect();
    let total = safe_channels.len() as i64;
    let site_storage = match crate::relay::tos_persist::load_storage_settings(&state).await {
        Some(s) => {
            let active_def = s
                .default_profile()
                .filter(|p| p.is_complete())
                .map(|p| (p.id.clone(), p.normalized_provider().to_string()));
            let default_profile_id = active_def
                .as_ref()
                .map(|(id, _)| id.clone())
                .unwrap_or_default();
            let default_provider = active_def
                .as_ref()
                .map(|(_, prov)| prov.clone())
                .unwrap_or_else(|| "none".to_string());
            let profiles: Vec<SiteStorageProfileBrief> = s
                .profiles
                .iter()
                .filter(|p| p.is_complete())
                .map(|p| SiteStorageProfileBrief {
                    id: p.id.clone(),
                    name: p.display_name(),
                    provider: p.normalized_provider().to_string(),
                    bucket: p.bucket.clone(),
                    region: p.region.clone(),
                    is_default: !default_profile_id.is_empty() && p.id == default_profile_id,
                })
                .collect();
            let configured_providers: Vec<&'static str> =
                crate::services::object_store::StoreKind::all()
                    .iter()
                    .copied()
                    .filter(|&k| profiles.iter().any(|p| p.provider == k.as_str()))
                    .map(|k| k.as_str())
                    .collect();
            SiteStorageBrief {
                default_provider,
                configured_providers,
                default_profile_id,
                profiles,
            }
        }
        None => SiteStorageBrief {
            default_provider: "none".to_string(),
            configured_providers: Vec::new(),
            default_profile_id: String::new(),
            profiles: Vec::new(),
        },
    };

    Ok(Json(ChannelListResponse {
        data: safe_channels,
        total,
        meltdown_map,
        site_storage,
    }))
}

pub async fn create_channel(
    State(state): State<Arc<AppState>>,
    Json(request): Json<CreateChannelRequest>,
) -> AppResult<Json<ChannelSafe>> {
    if request.name.trim().is_empty() {
        return Err(AppError::BadRequest("渠道名称不能为空".to_string()));
    }
    let mut config_val = request.config.clone().unwrap_or_else(|| serde_json::json!({}));
    validate_channel_upstream(&request.provider_type, request.preset_id, &config_val)?;

    let models_json = serde_json::to_string(&request.models).unwrap_or_else(|_| "[]".to_string());
    let mut mapping_json = serde_json::to_string(&request.model_mapping.unwrap_or_default())
        .unwrap_or_else(|_| "{}".to_string());
    sanitize_channel_mappings_by_mode(&request.provider_type, &mut mapping_json, &mut config_val);
    ensure_ha_channel_rule(&state, &request.provider_type, &config_val).await?;
    let mut initial_status: i64 = 1;
    reconcile_channel_preset_quota(
        &state,
        None,
        &request.provider_type,
        request.preset_id,
        &mut initial_status,
        &mut config_val,
        false,
    )
    .await?;
    let config_json = serde_json::to_string(&config_val).unwrap_or_else(|_| "{}".to_string());
    let groups_json = serde_json::to_string(&request.user_groups.unwrap_or_default())
        .unwrap_or_else(|_| "[]".to_string());
    let exclude_groups_json =
        serde_json::to_string(&request.exclude_user_groups.unwrap_or_default())
            .unwrap_or_else(|_| "[]".to_string());

    // Auto-generate unique 4-digit group_aid
    let mut group_aid_val = String::new();
    use rand::Rng;
    for _ in 0..10 {
        let aid: i64 = rand::thread_rng().gen_range(1000..10000);
        let aid_str = aid.to_string();
        let exists: i64 = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT COUNT(*) FROM channels WHERE group_aid = ?"),
        )
        .bind(&aid_str)
        .fetch_one(&state.db.pool)
        .await?;
        if exists == 0 {
            group_aid_val = aid_str;
            break;
        }
    }
    if group_aid_val.is_empty() {
        group_aid_val = rand::thread_rng().gen_range(1000i64..10000).to_string(); // fallback
    }

    let enc_api_key = crate::auth::upstream_crypto::encrypt_secret(request.api_key.trim())?;
    let quota_billing_mode = crate::models::channel_quota::normalize_quota_billing_mode(
        request.quota_billing_mode.unwrap_or(0),
    );
    let sql = r#"INSERT INTO channels (name, provider_type, base_url, api_key, models, model_mapping, user_groups, exclude_user_groups, group_aid, preset_id, category_id, sort_order, priority, weight, status, max_rps, quota_limit, quota_used, daily_quota_limit, weekly_quota_limit, monthly_quota_limit, quota_billing_mode, config, rate)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id"#;

    let id: i64 = sqlx::query_scalar::<_, i64>(&state.db.format_query(sql))
        .bind(&request.name)
        .bind(&request.provider_type)
        .bind(&request.base_url)
        .bind(&enc_api_key)
        .bind(&models_json)
        .bind(&mapping_json)
        .bind(&groups_json)
        .bind(&exclude_groups_json)
        .bind(&group_aid_val)
        .bind(request.preset_id)
        .bind(request.category_id)
        .bind(request.sort_order.unwrap_or(0))
        .bind(request.priority.unwrap_or(0))
        .bind(request.weight.unwrap_or(1))
        .bind(initial_status)
        .bind(request.max_rps.unwrap_or(0))
        .bind(request.quota_limit.unwrap_or(-1.0))
        .bind(request.quota_used.unwrap_or(0.0))
        .bind(request.daily_quota_limit.unwrap_or(-1.0))
        .bind(request.weekly_quota_limit.unwrap_or(-1.0))
        .bind(request.monthly_quota_limit.unwrap_or(-1.0))
        .bind(quota_billing_mode)
        .bind(&config_json)
        .bind(request.rate)
        .fetch_one(&state.db.pool)
        .await?;

    let mut channel: Channel =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channels WHERE id = ?"))
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;
    crate::auth::upstream_crypto::decrypt_channel_in_place(&mut channel);

    hydrate_channel_preset_schedule(&state, &mut channel).await;

    crate::relay::router::invalidate_channel_cache();
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(ChannelSafe::from(channel)))
}

pub async fn update_channel(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(request): Json<UpdateChannelRequest>,
) -> AppResult<Json<ChannelSafe>> {
    // Current channel for partial updates
    let mut channel: Channel =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channels WHERE id = ?"))
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;
    let raw_api_key = channel.api_key.clone();
    crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel(
        &state.db,
        channel.id,
        channel.group_aid.as_deref(),
    )
    .await?;
    let expected_quota_used = channel.quota_used;
    let old_config_str = channel.config.clone();
    let prev_quota_snap = PrevChannelQuotaSnap {
        provider_type: channel.provider_type.clone(),
        preset_id: channel.preset_id,
        status: channel.status,
        config: serde_json::from_str(&old_config_str).unwrap_or_else(|_| serde_json::json!({})),
    };
    let is_config_only_update = request.name.is_none()
        && request.provider_type.is_none()
        && request.models.is_none()
        && request.status.is_none()
        && request.preset_id.is_none();

    if let Some(name) = request.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest("渠道名称不能为空".to_string()));
        }
        channel.name = trimmed.to_string();
    }
    if let Some(provider_type) = request.provider_type {
        channel.provider_type = provider_type;
    }
    if let Some(base_url) = request.base_url {
        channel.base_url = base_url;
    }
    let (enc_api_key, next_api_key) = crate::auth::upstream_crypto::resolve_secret_update(
        &raw_api_key,
        request.api_key.as_deref(),
        false,
    )?;
    channel.api_key = next_api_key;
    let old_models = channel.get_models();
    if let Some(ref models) = request.models {
        channel.models = serde_json::to_string(models).unwrap_or_else(|_| "[]".to_string());
    }
    if let Some(mapping) = request.model_mapping {
        channel.model_mapping =
            serde_json::to_string(&mapping).unwrap_or_else(|_| "{}".to_string());
    } else if let Some(ref new_models) = request.models {
        // 局部解绑模型时（如通过列表气泡或模型渠道显示矩阵移除模型），自动清理已移除模型的孤儿别名与分辨率映射
        let new_set: std::collections::HashSet<&str> =
            new_models.iter().map(|s| s.as_str()).collect();
        let removed_keys: Vec<String> = old_models
            .into_iter()
            .filter(|m| !new_set.contains(m.as_str()))
            .collect();
        if !removed_keys.is_empty() {
            let mut drop_keys: std::collections::HashSet<String> =
                removed_keys.iter().cloned().collect();
            let placeholders = removed_keys
                .iter()
                .map(|_| "?")
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "SELECT mid, model_id FROM models WHERE mid IN ({}) OR model_id IN ({})",
                placeholders, placeholders
            );
            let formatted = state.db.format_query(&sql);
            let mut query = sqlx::query_as::<_, (String, String)>(&formatted);
            for k in &removed_keys {
                query = query.bind(k);
            }
            for k in &removed_keys {
                query = query.bind(k);
            }
            if let Ok(rows) = query.fetch_all(&state.db.pool).await {
                for (mid, model_id) in rows {
                    drop_keys.insert(mid);
                    drop_keys.insert(model_id);
                }
            }
            if let Ok(mut map) =
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(
                    &channel.model_mapping,
                )
            {
                let before = map.len();
                map.retain(|k, _| !drop_keys.contains(k));
                if map.len() != before {
                    channel.model_mapping =
                        serde_json::to_string(&map).unwrap_or_else(|_| "{}".to_string());
                }
            }
            if request.config.is_none() {
                if let Ok(mut cfg_val) =
                    serde_json::from_str::<serde_json::Value>(&channel.config)
                {
                    let mut cfg_changed = false;
                    for field in [
                        "ha_model_mapping",
                        "res_model_mapping",
                        "ha_model_disabled_subs",
                    ] {
                        if let Some(obj) = cfg_val.get_mut(field).and_then(|v| v.as_object_mut()) {
                            let before = obj.len();
                            obj.retain(|k, _| !drop_keys.contains(k));
                            if obj.len() != before {
                                cfg_changed = true;
                            }
                            if obj.is_empty() {
                                cfg_val.as_object_mut().map(|o| o.remove(field));
                                cfg_changed = true;
                            }
                        }
                    }
                    if cfg_changed {
                        channel.config =
                            serde_json::to_string(&cfg_val).unwrap_or_else(|_| "{}".to_string());
                    }
                }
            }
        }
    }
    if let Some(user_groups) = request.user_groups {
        channel.user_groups =
            serde_json::to_string(&user_groups).unwrap_or_else(|_| "[]".to_string());
    }
    if let Some(exclude_user_groups) = request.exclude_user_groups {
        channel.exclude_user_groups =
            serde_json::to_string(&exclude_user_groups).unwrap_or_else(|_| "[]".to_string());
    }
    if let Some(group_aid) = request.group_aid {
        channel.group_aid = Some(group_aid);
    }
    if let Some(sort_order) = request.sort_order {
        channel.sort_order = sort_order;
    }
    if let Some(priority) = request.priority {
        channel.priority = priority;
    }
    if let Some(weight) = request.weight {
        channel.weight = weight;
    }
    if let Some(status) = request.status {
        channel.status = status;
    }
    if let Some(max_rps) = request.max_rps {
        channel.max_rps = Some(max_rps);
    }
    if let Some(quota_limit) = request.quota_limit {
        channel.quota_limit = quota_limit;
    }
    if let Some(quota_used) = request.quota_used {
        channel.quota_used = quota_used;
    }
    if let Some(daily) = request.daily_quota_limit {
        channel.daily_quota_limit = daily;
    }
    if let Some(weekly) = request.weekly_quota_limit {
        channel.weekly_quota_limit = weekly;
    }
    if let Some(monthly) = request.monthly_quota_limit {
        channel.monthly_quota_limit = monthly;
    }
    if let Some(mode) = request.quota_billing_mode {
        channel.quota_billing_mode =
            crate::models::channel_quota::normalize_quota_billing_mode(mode);
    }
    if let Some(ref config) = request.config {
        ensure_ha_channel_rule(&state, &channel.provider_type, config).await?;
        channel.config = serde_json::to_string(config).unwrap_or_else(|_| "{}".to_string());
    }
    if let Some(rate) = request.rate {
        channel.rate = rate;
    }
    if let Some(category_id) = request.category_id {
        channel.category_id = category_id;
    }

    if let Some(preset_id) = request.preset_id {
        channel.preset_id = preset_id;
    }

    if request.preset_id.is_some() || request.config.is_some() {
        let config_val: serde_json::Value =
            serde_json::from_str(&channel.config).unwrap_or_default();
        validate_channel_upstream(&channel.provider_type, channel.preset_id, &config_val)?;
    }

    {
        let mut config_val: serde_json::Value =
            serde_json::from_str(&channel.config).unwrap_or_else(|_| serde_json::json!({}));
        sanitize_channel_mappings_by_mode(
            &channel.provider_type,
            &mut channel.model_mapping,
            &mut config_val,
        );
        reconcile_channel_preset_quota(
            &state,
            Some(&prev_quota_snap),
            &channel.provider_type,
            channel.preset_id,
            &mut channel.status,
            &mut config_val,
            request.clear_auto_disable_reason.unwrap_or(false),
        )
        .await?;
        channel.config = serde_json::to_string(&config_val).unwrap_or_else(|_| "{}".to_string());
    }

    let mut group_aid_val = channel.group_aid.clone().unwrap_or_default();
    if group_aid_val.is_empty() {
        use rand::Rng;
        for _ in 0..10 {
            let aid: i64 = rand::thread_rng().gen_range(1000..10000);
            let aid_str = aid.to_string();
            let exists: i64 = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT COUNT(*) FROM channels WHERE group_aid = ?"),
            )
            .bind(&aid_str)
            .fetch_one(&state.db.pool)
            .await?;
            if exists == 0 {
                group_aid_val = aid_str;
                break;
            }
        }
        if group_aid_val.is_empty() {
            group_aid_val = rand::thread_rng().gen_range(1000i64..10000).to_string();
            // fallback
        }
    }

    // 诊断日志：记录关键字段变更，帮助排查上游切换后持续报错的问题
    {
        let old_ch: Option<(Option<i64>, String)> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT preset_id, base_url FROM channels WHERE id = ?"),
        )
        .bind(id)
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten();
        let (old_preset, old_base) = old_ch.unwrap_or((None, String::new()));
        let sibling_count: i64 = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT COUNT(*) FROM channels WHERE group_aid = ? AND id != ?"),
        )
        .bind(&group_aid_val)
        .bind(id)
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(0);
        crate::relay_debug!(
            "[Channel Update Debug] id={}, group_aid={}, preset_id: {:?} -> {:?}, base_url: '{}' -> '{}', 同组其他渠道数: {}",
            id, group_aid_val, old_preset, channel.preset_id, old_base, channel.base_url, sibling_count
        );
        if sibling_count > 0 {
            tracing::warn!(
                "[Channel Update Debug] ⚠️ 渠道 {} 所在分组 group_aid={} 存在 {} 条其他渠道记录，修改上游不会同步到它们！",
                id, group_aid_val, sibling_count
            );
        }
    }

    let current_quota_used: Option<f64> = sqlx::query_scalar(
        &state.db.format_query(r#"UPDATE channels SET name = ?, provider_type = ?, base_url = ?, api_key = ?, models = ?, 
           model_mapping = ?, user_groups = ?, exclude_user_groups = ?, preset_id = ?, category_id = ?, sort_order = ?, priority = ?, weight = ?, status = ?, max_rps = ?, quota_limit = ?, quota_used = COALESCE(?::double precision, quota_used), mc_total_epoch = mc_total_epoch + CASE WHEN ?::double precision IS NULL OR ?::double precision = quota_used THEN 0 ELSE 1 END, daily_quota_limit = ?, weekly_quota_limit = ?, monthly_quota_limit = ?, quota_billing_mode = ?, config = ?, group_aid = ?, rate = ?, updated_at = CURRENT_TIMESTAMP
           WHERE id = ? AND (?::double precision IS NULL OR quota_used = ?::double precision) RETURNING quota_used"#)
    )
    .bind(&channel.name)
    .bind(&channel.provider_type)
    .bind(&channel.base_url)
    .bind(&enc_api_key)
    .bind(&channel.models)
    .bind(&channel.model_mapping)
    .bind(&channel.user_groups)
    .bind(&channel.exclude_user_groups)
    .bind(channel.preset_id)
    .bind(channel.category_id)
    .bind(channel.sort_order)
    .bind(channel.priority)
    .bind(channel.weight)
    .bind(channel.status)
    .bind(channel.max_rps)
    .bind(channel.quota_limit)
    .bind(request.quota_used)
    .bind(request.quota_used)
    .bind(request.quota_used)
    .bind(channel.daily_quota_limit)
    .bind(channel.weekly_quota_limit)
    .bind(channel.monthly_quota_limit)
    .bind(channel.quota_billing_mode)
    .bind(&channel.config)
    .bind(&group_aid_val)
    .bind(channel.rate)
    .bind(id)
    .bind(request.quota_used)
    .bind(expected_quota_used)
    .fetch_optional(&state.db.pool)
    .await?;
    channel.quota_used = current_quota_used.ok_or_else(|| AppError::Conflict("渠道已用额度已变化，请刷新后重试".into()))?;

    if !group_aid_val.is_empty() {
        sqlx::query(&state.db.format_query(
            "UPDATE channels SET sort_order = ?, category_id = ? WHERE group_aid = ? AND id != ?",
        ))
        .bind(channel.sort_order)
        .bind(channel.category_id)
        .bind(&group_aid_val)
        .bind(id)
        .execute(&state.db.pool)
        .await
        .ok();
    }

    // 渠道配置变更后清除熔断记录，防止旧熔断阻止修正后的渠道被选中
    if !group_aid_val.is_empty() {
        crate::relay::ha::clear_melted_and_wake(&state, &group_aid_val);
        let old_cfg: serde_json::Value = serde_json::from_str(&old_config_str).unwrap_or_default();
        let new_cfg: serde_json::Value = serde_json::from_str(&channel.config).unwrap_or_default();
        let same_rule = old_cfg.get("rule") == new_cfg.get("rule");
        if is_config_only_update && channel.provider_type == "high_availability_group" && same_rule
        {
            let new_subs: std::collections::HashSet<i64> = new_cfg
                .get("sub_channels")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect())
                .unwrap_or_default();
            let ha_prefix = format!("ha_group_{}_config_", id);
            crate::relay::ha::retain_melted_and_wake(&state, |k| {
                let Some(rest) = k.strip_prefix(&ha_prefix) else {
                    return true;
                };
                let Ok(sub_id) = rest.parse::<i64>() else {
                    return false;
                };
                if !new_subs.contains(&sub_id) {
                    return false;
                }
                let old_ov = crate::models::channel::extract_upstream_override(&old_cfg, sub_id);
                let new_ov = crate::models::channel::extract_upstream_override(&new_cfg, sub_id);
                let is_disabled = new_ov.as_ref().and_then(|o| o.status) == Some(0);
                let status_changed =
                    old_ov.as_ref().and_then(|o| o.status) != new_ov.as_ref().and_then(|o| o.status);
                !(is_disabled || status_changed)
            });
        } else {
            // 全量保存或切换高可用策略时，清除该渠道所有 HA 子渠道熔断记录
            let ha_prefix = format!("ha_group_{}_", id);
            crate::relay::ha::retain_melted_and_wake(&state, |k| !k.starts_with(&ha_prefix));
        }
        tracing::info!(
            "[Channel Update] 渠道 {} (group_aid={}) 配置已更新，已同步清理关联的熔断记录",
            id,
            group_aid_val
        );
    }

    hydrate_channel_preset_schedule(&state, &mut channel).await;

    crate::relay::router::invalidate_channel_cache();
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(ChannelSafe::from(channel)))
}

pub async fn delete_channel(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let target_aid: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COALESCE(group_aid, '') FROM channels WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(group_aid) = target_aid.as_deref() {
        let aid_opt = (!group_aid.is_empty()).then_some(group_aid);
        crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel(
            &state.db, id, aid_opt,
        )
        .await?;
    }

    sqlx::query(&state.db.format_query("DELETE FROM channels WHERE id = ?"))
        .bind(id)
        .execute(&state.db.pool)
        .await?;

    crate::relay::channel_quota::clear_channel_quota_buffer(id);
    crate::relay::router::invalidate_channel_cache();
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(serde_json::json!({ "success": true })))
}

fn merge_custom_body(base: &mut serde_json::Value, custom: Option<&serde_json::Value>) {
    if let Some(serde_json::Value::Object(custom_obj)) = custom {
        if let Some(base_obj) = base.as_object_mut() {
            for (k, v) in custom_obj {
                base_obj.insert(k.clone(), v.clone());
            }
        }
    }
}

#[inline]
fn should_override_test_category(rule_category: &str, is_image_tool: bool) -> bool {
    let cat = rule_category.trim();
    !is_image_tool && !cat.is_empty() && cat != "通用"
}

fn build_default_test_body(
    category: &str,
    model: &str,
    scenario: Option<&str>,
    resolution: &str,
    rule_is_stream: bool,
    is_image_tool: bool,
) -> serde_json::Value {
    let is_image = category == "图片" || is_image_tool;
    let is_video = category == "视频" || (category == "媒体工具" && !is_image);

    if is_image {
        if scenario == Some("image_i2i") {
            serde_json::json!({
                "model": model,
                "prompt": "A cute white cat wearing sunglasses",
                "image": "https://dummyimage.com/1024x1024/333/fff.png",
                "n": 1
            })
        } else {
            serde_json::json!({
                "model": model,
                "prompt": "Draw a picture of a cute white cat. 请画一只可爱的白色小猫。",
                "size": "1024x1024",
                "n": 1
            })
        }
    } else if is_video {
        let mut v_body = serde_json::json!({
            "model": model,
            "prompt": "A short video of a cute white cat walking",
            "resolution": if resolution.is_empty() { "480p" } else { resolution },
            "duration": 5
        });
        if scenario == Some("video_i2v") {
            v_body["image_url"] =
                serde_json::json!("https://dummyimage.com/1024x1024/333/fff.png");
        }
        v_body
    } else if category == "3D" {
        if scenario == Some("3d_t2m") {
            serde_json::json!({
                "model": model,
                "prompt": "A low-poly cartoon fox figurine"
            })
        } else {
            serde_json::json!({
                "model": model,
                "image_url": "https://arkdocs.tos-cn-beijing.volces.com/images/domain-models/seed3d_imageTo3d.png"
            })
        }
    } else if category == "音频" {
        if model.to_lowercase().contains("whisper") || scenario == Some("stt") {
            serde_json::json!({
                "model": model,
                "file": "https://dummyimage.com/test.mp3"
            })
        } else {
            serde_json::json!({
                "model": model,
                "input": "你好，TokensByte 渠道拨测中。",
                "voice": "alloy"
            })
        }
    } else if category == "向量" {
        serde_json::json!({
            "model": model,
            "input": "TokensByte embedding test prompt"
        })
    } else if category == "排序" {
        serde_json::json!({
            "model": model,
            "query": "TokensByte test query",
            "documents": ["TokensByte ranking doc 1", "TokensByte ranking doc 2"]
        })
    } else {
        let st = rule_is_stream || scenario == Some("stream");
        if scenario == Some("openai_responses") {
            serde_json::json!({
                "model": model,
                "input": "hi",
                "stream": st
            })
        } else if scenario == Some("gemini_native") {
            serde_json::json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
            })
        } else if scenario == Some("anthropic_messages") {
            serde_json::json!({
                "model": model,
                "messages": [{"role": "user", "content": "hi"}],
                "max_tokens": 1024,
                "stream": st
            })
        } else {
            serde_json::json!({
                "model": model,
                "messages": [{"role": "user", "content": "hi"}],
                "stream": st
            })
        }
    }
}

pub async fn test_channel(
    State(state): State<Arc<AppState>>,
    options_claims: Option<axum::Extension<crate::auth::Claims>>,
    Path(id): Path<i64>,
    Json(req): Json<crate::models::TestChannelRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let mut channel = crate::relay::router::fetch_channel(&state, id, None)
        .await
        .ok_or_else(|| crate::error::AppError::NotFound("渠道不存在".to_string()))?;

    let mut channel_config_id: Option<i64> = None;

    if channel.provider_type == "high_availability_group" {
        let target_sub_id = if let Some(sub_id) = req.sub_channel_id {
            Some(sub_id)
        } else {
            let cfg_val: serde_json::Value =
                serde_json::from_str(&channel.config).unwrap_or_default();
            let sub_ids: Vec<i64> = cfg_val
                .get("sub_channels")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect())
                .unwrap_or_default();
            if let Ok(configs_map) = crate::relay::router::get_cached_channel_configs(&state.db).await
            {
                let test_model = req.model.as_deref().unwrap_or_default().trim();
                let model_disabled = crate::models::channel::extract_ha_model_disabled_subs(
                    &cfg_val,
                    test_model,
                    &[],
                );
                let mut candidates: Vec<(i64, usize, i64)> = sub_ids
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, sid)| {
                        let cfg = configs_map.get(sid)?;
                        let resolved = channel.resolve_upstream_config(cfg);
                        if resolved.status != 1 || model_disabled.contains(sid) {
                            return None;
                        }
                        Some((resolved.priority, pos, *sid))
                    })
                    .collect();
                candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                candidates.first().map(|c| c.2).or_else(|| sub_ids.first().copied())
            } else {
                sub_ids.first().copied()
            }
        };

        if let Some(sub_id) = target_sub_id {
            let sub_config: Option<crate::models::ChannelConfig> = sqlx::query_as(
                &state
                    .db
                    .format_query("SELECT * FROM channel_configs WHERE id = ?"),
            )
            .bind(sub_id)
            .fetch_optional(&state.db.pool)
            .await
            .unwrap_or(None);

            if let Some(mut cfg) = sub_config {
                crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut cfg);
                // 测试指定子上游时校验其启用状态与额度（站点时区，与线上扣费一致）
                let site_tz =
                    crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
                let (_, now_week, now_month) = crate::models::quota_period_keys(&site_tz);
                let resolved = channel.resolve_upstream_config(&cfg);
                if resolved.status != 1 {
                    let disable_reason = channel
                        .get_upstream_override(cfg.id)
                        .and_then(|ov| ov.disable_reason);
                    return Err(crate::error::AppError::Forbidden(
                        if cfg.status != 1 {
                            "指定的上游渠道配置已禁用，测试请求被拦截".into()
                        } else if crate::models::channel_quota::is_quota_exhausted_reason(
                            disable_reason.as_deref(),
                        ) {
                            "该上游渠道因额度耗尽在当前渠道分组中已自动关闭，测试请求被拦截".into()
                        } else {
                            "该上游渠道在当前渠道分组中已关闭，测试请求被拦截".into()
                        },
                    ));
                }
                if let Err(msg) = cfg.check_quota_limits(&site_tz, &now_week, &now_month) {
                    return Err(crate::error::AppError::Forbidden(format!(
                        "{msg}，测试请求被拦截"
                    )));
                }
                crate::relay::router::apply_ha_sub_mapped(&mut channel, &cfg);
                crate::relay::router::apply_volcengine_credential(&state, &mut channel).await;
                crate::relay::router::apply_comfyui_channel(&state, &mut channel).await;
                channel_config_id = Some(sub_id);
            } else {
                return Err(crate::error::AppError::NotFound(
                    "指定的高可用子上游渠道不存在".into(),
                ));
            }
        } else {
            return Err(crate::error::AppError::BadRequest(
                "高可用渠道组未绑定任何可用子渠道".into(),
            ));
        }
    }

    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&tz_name);
    if let Err(msg) = channel.check_quota_limits(&now_day, &now_week, &now_month) {
        return Err(crate::error::AppError::Forbidden(format!(
            "{msg}，测试请求被拦截"
        )));
    }

    // 绑定上游预设时同步校验预设状态与额度
    if let Some(pid) = channel.preset_id {
        if let Ok(Some(preset)) = sqlx::query_as::<_, crate::models::ChannelConfig>(
            &state
                .db
                .format_query("SELECT * FROM channel_configs WHERE id = ?"),
        )
        .bind(pid)
        .fetch_optional(&state.db.pool)
        .await
        {
            if preset.status != 1 {
                return Err(crate::error::AppError::Forbidden(
                    "绑定的上游渠道配置已禁用，测试请求被拦截".into(),
                ));
            }
            if let Err(msg) = preset.check_quota_limits(&tz_name, &now_week, &now_month) {
                return Err(crate::error::AppError::Forbidden(format!(
                    "{msg}，测试请求被拦截"
                )));
            }
        } else {
            return Err(crate::error::AppError::NotFound(
                "绑定的上游渠道配置不存在，测试请求被拦截".into(),
            ));
        }
    }

    // preset / volc 已由 fetch_channel（及上方 HA 子配）水合，勿再查空父行覆盖
    let explicit_model = req
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let requested_mid = req
        .model_mid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            explicit_model
                .is_none()
                .then(|| channel.get_models().into_iter().next())
                .flatten()
        });
    let lookup_model = explicit_model
        .as_deref()
        .or(requested_mid.as_deref())
        .unwrap_or("gpt-3.5-turbo");

    // ── 获取该测试模型关联记录（优先按 mid 精确定位，避免同源同 model_id 多模型串位） ──
    let db_model = crate::relay::proxy::find_task_model(
        &state,
        requested_mid.as_deref().unwrap_or(""),
        lookup_model,
        None,
        Some(&channel),
    )
    .await;
    let test_model = explicit_model
        .or_else(|| db_model.as_ref().map(|m| m.model_id.clone()))
        .or(requested_mid)
        .unwrap_or_else(|| "gpt-3.5-turbo".to_string());

    // 计算映射后的上游模型 ID（基础映射，进入循环后按 resolution 动态微调）
    #[cfg(feature = "plugin_volcengine_enhance")]
    let (resolved_model, _) =
        crate::relay::router::resolve_model(&channel, &test_model, db_model.as_ref(), None);

    let start = std::time::Instant::now();

    // ── 获取该测试模型关联的计费规则（请求开始锁定峰谷倍率） ──
    let db_rule =
        crate::relay::proxy::get_model_billing_rule(&state, db_model.as_ref(), &mut None)
            .await
            .cloned();

    // ── 解析转发规则 ──
    let mut resolved: Option<crate::relay::forward::ResolvedForward> = None;
    let mut category = db_model
        .as_ref()
        .and_then(|m| m.type_name.clone())
        .unwrap_or_else(|| "聊天".to_string());
    let is_image_tool = db_model.as_ref().is_some_and(crate::api::plugins::is_plugin_image_tool);
    if is_image_tool {
        category = "图片".to_string();
    }
    let mut rule_is_stream = false;
    let mut db_forward_rule: Option<crate::models::ForwardRule> = None;

    let is_tkeapi_managed = channel.is_tkeapi_model_source_managed();

    if let Some(fid) = req.forward_rule_id {
        let rule: Option<crate::models::ForwardRule> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM forward_rules WHERE id = ?"),
        )
        .bind(fid)
        .fetch_optional(&state.db.pool)
        .await?;
        if let Some(r) = rule {
            // 与生产中继 `resolve_forward_rule` 保持同源隔离：
            // TKEAPI 模型源托管渠道仅走 `target_type == "tkeapi"` 直通规则（防混绑官方签名/路径打上游 TKEAPI）；
            // 且 `category == "通用"` 的跨品类规则不得覆盖模型真实分类（图片/视频/音频/向量/排序）。
            if !is_tkeapi_managed
                || crate::relay::forward::is_tkeapi_forward_rule(&r.rule_type, &r.config_json)
            {
                if should_override_test_category(&r.category, is_image_tool) {
                    category = r.category.clone();
                }
                if r.name.contains("流式") || r.name.to_lowercase().contains("stream") {
                    rule_is_stream = true;
                }
                db_forward_rule = Some(r);
            }
        }
    }

    // 确定真实的测试入口路径（显式入参优先，其次按场景与类别推导，确保分类隔离与 path_rewrite 精准命中）
    let entry_path = if let Some(ep) = req.entry_path.as_deref().filter(|s| !s.trim().is_empty()) {
        ep.trim().to_string()
    } else {
        match req.scenario.as_deref() {
            Some("anthropic_messages") if category == "聊天" => "/v1/messages".to_string(),
            Some("gemini_native") if category == "聊天" => "/v1beta/models/${model}:generateContent".to_string(),
            Some("openai_responses") if category == "聊天" => "/v1/responses".to_string(),
            _ => crate::relay::proxy::category_endpoint(Some(&category)).to_string(),
        }
    };

    if let Some(ref r) = db_forward_rule {
        if let Ok(config) = serde_json::from_str::<serde_json::Value>(&r.config_json) {
            // 统一通过 parse_forward_config 解析，传入真实的 entry_path 供 path_rewrite / path_passthrough 匹配
            let category_path = crate::relay::proxy::category_endpoint(Some(&category));
            let mid = db_model.as_ref().map(|m| m.mid.clone());
            let mut res = crate::relay::forward::parse_forward_config(
                &config,
                category_path,
                &entry_path,
                &r.eid,
                mid,
            );
            if res.target_type == "tkeapi" {
                res.upstream_path = crate::relay::forward::rewrite_tkeapi_path_model_placeholder(
                    &res.upstream_path,
                    &test_model,
                );
            }
            resolved = Some(res);
        }
    } else {
        // 如果没有指定 forward_rule_id，自动根据真实 entry_path 精准打分匹配
        resolved = crate::relay::forward::resolve_forward_rule(
            &state,
            &test_model,
            &category,
            &entry_path,
            Some(&channel),
            db_model.as_ref(),
        )
        .await;
    }

    let mut fwd = resolved.unwrap_or_else(|| {
        if is_tkeapi_managed {
            crate::relay::forward::build_tkeapi_passthrough_forward(
                &entry_path,
                &test_model,
                db_model.as_ref(),
            )
        } else {
            crate::relay::forward::infer_forward_from_base_url(
                &channel.base_url,
                &category,
                db_model.as_ref(),
            )
        }
    });

    // ── 修正并校正 target_type 与 MediaKit 专向上游路径 ──
    crate::relay::forward::refine_target_type(&mut fwd, &channel.base_url);
    crate::relay::forward::apply_channel_provider(&mut fwd, &channel);
    #[cfg(feature = "plugin_volcengine_enhance")]
    if !is_tkeapi_managed && fwd.target_type != "tkeapi" {
        crate::api::plugins::apply_volc_enhance_path(&mut fwd, &resolved_model);
    }

    let is_image = category == "图片" || is_image_tool;
    let is_video = category == "视频" || (category == "媒体工具" && !is_image);
    let is_3d = category == "3D";

    let cur_resolution = if is_video {
        req.custom_body
            .as_ref()
            .and_then(|c| c.get("resolution")?.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::trim)
            .unwrap_or(match req.scenario.as_deref() {
                Some("video_1080p") => "1080p",
                Some("video_720p") => "720p",
                _ => "480p",
            })
    } else {
        ""
    };

    // 构造贴合场景的标准化基础请求体，并应用用户自定义微调参数（单次执行，无隐式重试）
    let mut cur_body = build_default_test_body(
        &category,
        &test_model,
        req.scenario.as_deref(),
        cur_resolution,
        rule_is_stream,
        is_image_tool,
    );
    merge_custom_body(&mut cur_body, req.custom_body.as_ref());

    // 从当前实际请求体提取分辨率，精确执行渠道高级分分辨率别名映射
    let (resolved_model, _) = crate::relay::router::resolve_model_body(
        &channel,
        &test_model,
        db_model.as_ref(),
        Some(&cur_body),
    );
    if cur_body.get("model").is_some() {
        cur_body["model"] = serde_json::json!(&resolved_model);
    }
    let openai_body = cur_body;

    crate::relay::forward::resolve_magi_dynamic_path(&mut fwd, &openai_body, &entry_path);

    let mut request_data = crate::relay::forward::transform_request_body(
        &fwd,
        &resolved_model,
        &openai_body,
        &category,
        db_rule.as_ref(),
        Some(&state.http_client),
    )
    .await;

    let masked_endpoint;
    let mut curl_cmd;
    #[cfg_attr(not(feature = "plugin_comfyui"), allow(unused_mut))]
    let mut request_json;
    let raw_response_text;
    let response_res: Result<serde_json::Value, crate::error::AppError>;
    #[cfg(feature = "plugin_comfyui")]
    let mut comfy_ack: Option<crate::api::plugins::comfyui_bridge::ComfySubmitAck> = None;

    // 可灵视频/图片动态路由路径匹配
    crate::relay::forward::resolve_kling_dynamic_path(&mut fwd, &request_data);

    if fwd.target_type == "comfyui" {
        #[cfg(feature = "plugin_comfyui")]
        {
            let target = crate::api::plugins::comfyui_bridge::resolve_submit_target(
                &state,
                &openai_body,
                &channel,
            )
            .await?;
            request_json = serde_json::to_string(&openai_body).unwrap_or_default();
            curl_cmd = format!(
                "# 本地视频上游 workflow={} servers={:?}",
                target.workflow_id, target.eligible_server_ids
            );
            match crate::api::plugins::comfyui_bridge::submit_video(
                Arc::clone(&state),
                &openai_body,
                &target,
                None,
                None,
            )
            .await
            {
                Ok(ack) => {
                    channel.base_url = ack.base_url.clone();
                    raw_response_text = ack.openai_body();
                    response_res = Ok(serde_json::from_str(&raw_response_text)
                        .unwrap_or_else(|_| serde_json::json!({"id": ack.task_id})));
                    request_json = ack.prompt_json.clone();
                    comfy_ack = Some(ack);
                }
                Err(e) => {
                    let msg = e.error.to_string();
                    if !e.prompt_json.is_empty() {
                        request_json = e.prompt_json;
                    }
                    raw_response_text = msg.clone();
                    response_res = Ok(serde_json::json!({
                        "_upstream_status": e.error.http_status(),
                        "_upstream_error": {"error": msg}
                    }));
                }
            }
            masked_endpoint = format!("{}/prompt", channel.base_url.trim_end_matches('/'));
        }
        #[cfg(not(feature = "plugin_comfyui"))]
        {
            return Err(crate::error::AppError::BadRequest(
                "当前服务暂不可用".into(),
            ));
        }
    } else {
        // ── 构建 URL 与预序列化请求体（支持多域名容灾自动切换） ──
        let raw_base = channel.base_url.trim();
        if !raw_base.starts_with("http://") && !raw_base.starts_with("https://") {
            return Err(crate::error::AppError::BadRequest(
                "渠道 Base URL 格式无效（必须以 http:// 或 https:// 开头）".into(),
            ));
        }

        let body_bytes = crate::relay::forward::prepare_request_auth_bytes(
            &fwd,
            &channel.api_key,
            &mut request_data,
        );
        request_json = serde_json::to_string(&request_data).unwrap_or_default();

        let send_res = crate::relay::domain_pool::send_channel(&channel, false, |base_url| {
            let endpoint = crate::relay::forward::build_upstream_url(
                base_url,
                &fwd,
                &resolved_model,
                &channel.api_key,
            );
            let mut req_builder = crate::services::http_client::relay_outbound_client(false)
                .post(&endpoint)
                .header("Content-Type", "application/json")
                .header("X-TokensByte-Internal-Test", "1");
            if is_tkeapi_managed {
                req_builder =
                    req_builder.header(crate::api::tokens::MODEL_SOURCE_RELAY_HEADER, "1");
            }
            crate::services::http_client::with_upstream_timeout(
                crate::relay::forward::apply_request_auth_bytes(
                    req_builder,
                    &fwd,
                    &channel.api_key,
                    body_bytes.clone(),
                    base_url,
                ),
            )
        })
        .await;

        let actual_endpoint = crate::relay::forward::build_upstream_url(
            send_res
                .as_ref()
                .map_or(channel.base_url.as_str(), |r| r.0.as_str()),
            &fwd,
            &resolved_model,
            &channel.api_key,
        );
        // ── 生成 cURL 命令（反映实际命中的域名与包含 SubAppId 的请求体）──
        masked_endpoint =
            crate::relay::forward::mask_key_in_string(&actual_endpoint, &channel.api_key);
        let auth_headers_for_curl =
            crate::relay::forward::build_auth_headers(&fwd, &channel.api_key, true);
        curl_cmd = format!("curl -X POST '{}' \\\n", masked_endpoint);
        curl_cmd.push_str("  -H 'Content-Type: application/json' \\\n");
        if is_tkeapi_managed {
            curl_cmd.push_str(&format!(
                "  -H '{}: 1' \\\n",
                crate::api::tokens::MODEL_SOURCE_RELAY_HEADER
            ));
        }
        for (k, v) in &auth_headers_for_curl {
            let masked_v = crate::relay::forward::mask_key_in_string(v, &channel.api_key);
            curl_cmd.push_str(&format!("  -H '{}: {}' \\\n", k, masked_v));
        }
        curl_cmd.push_str(&format!("  -d '{}'", request_json.replace("'", "\\'")));

        response_res = match send_res.map(|r| r.1) {
            Ok(r) => {
                let status = r.status();
                let headers = r.headers().clone();
                let is_stream_resp = headers
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.contains("text/event-stream"))
                    .unwrap_or(false);

                if status.is_success() {
                    let text = r.text().await.unwrap_or_default();
                    raw_response_text = text.clone();
                    if (is_stream_resp || text.contains("data: "))
                        && text.lines().any(|l| l.trim().starts_with("data: "))
                    {
                        let mut accumulated_text = String::new();
                        let mut sse_usage = None;
                        for line in text.lines() {
                            let line = line.trim();
                            if let Some(chunk_json_str) = crate::relay::forward::transform_sse_line(
                                &fwd.target_type,
                                line,
                                &resolved_model,
                            ) {
                                if let Ok(chunk_val) =
                                    serde_json::from_str::<serde_json::Value>(&chunk_json_str)
                                {
                                    if let Some(delta) = chunk_val
                                        .pointer("/choices/0/delta/content")
                                        .and_then(|c| c.as_str())
                                    {
                                        accumulated_text.push_str(delta);
                                    }
                                    if let Some(u) = chunk_val.get("usage") {
                                        sse_usage = Some(u.clone());
                                    }
                                }
                            }
                        }
                        let mut resp_obj = serde_json::json!({
                            "status": "success",
                            "stream": true,
                            "text": accumulated_text,
                        });
                        if let Some(u) = sse_usage {
                            resp_obj["usage"] = u;
                        }
                        Ok(resp_obj)
                    } else {
                        match serde_json::from_str::<serde_json::Value>(&text) {
                            Ok(v) => Ok(v),
                            Err(_) => Ok(serde_json::json!({
                                "status": "success",
                                "raw": text.chars().take(500).collect::<String>()
                            })),
                        }
                    }
                } else {
                    let status_val = status.as_u16();
                    let err_body = r.text().await.unwrap_or_default();
                    raw_response_text = err_body.clone();
                    let upstream_json = serde_json::from_str::<serde_json::Value>(&err_body)
                        .unwrap_or_else(|_| serde_json::json!({"raw_error": err_body}));
                    Ok(serde_json::json!({
                        "_upstream_status": status_val,
                        "_upstream_error": upstream_json
                    }))
                }
            }
            Err(e) => {
                raw_response_text = format!(
                    "{{\"connection_error\":\"{}\"}}",
                    e.replace('"', "\\\"")
                );
                Ok(serde_json::json!({
                    "_upstream_status": 0,
                    "_upstream_error": {"connection_error": e}
                }))
            }
        };
    }

    // ── 响应格式转换（与 relay 保持一致，确保 task_id 可被正确提取）──
    let response_content_for_log = if crate::relay::forward::is_tencent_target(&fwd.target_type) {
        let (converted, _) =
            crate::relay::task::convert_tencent_post_response(&raw_response_text, &category);
        converted
    } else {
        raw_response_text
    };

    // ── 记录日志（字段与 relay 模块对齐，确保后续功能正常读取）──
    let mut latency_ms = start.elapsed().as_millis() as i64;
    let mut status_code: i64 = 200;
    let mut p_tokens: i64 = 0;
    let mut c_tokens: i64 = 0;
    let mut err_msg: Option<String> = None;

    match &response_res {
        Ok(v) => {
            if v.get("_upstream_error").is_some() {
                status_code = v
                    .get("_upstream_status")
                    .and_then(|s| s.as_i64())
                    .filter(|&s| (400..600).contains(&s))
                    .unwrap_or(502);
                err_msg = Some(serde_json::to_string(&v["_upstream_error"]).unwrap_or_default());
            } else if let Some(usage) = v.get("usage") {
                p_tokens = usage
                    .get("prompt_tokens")
                    .and_then(|t| t.as_i64())
                    .unwrap_or(0);
                c_tokens = usage
                    .get("completion_tokens")
                    .and_then(|t| t.as_i64())
                    .unwrap_or(0);
            }
        }
        Err(e) => {
            status_code = 500;
            err_msg = Some(e.to_string());
        }
    }

    let user_id_str = match &options_claims {
        Some(axum::Extension(c)) => c.sub.clone(),
        None => "0".to_string(),
    };

    // endpoint 格式与 relay 一致: "入口|上游路径"，便于正确推断类别
    let ep = format!(
        "test|{}",
        fwd.upstream_path.replace("${model}", &resolved_model)
    );
    let openai_body_str = serde_json::to_string(&openai_body).unwrap_or_default();
    let task_id =
        crate::relay::task::extract_task_id(&response_content_for_log).unwrap_or_default();

    // ── 预先计算渠道测试的计费明细依据（但不扣费） ──
    let preview_usage = crate::relay::usage_extractor::UsageTokens {
        prompt: p_tokens as i32,
        completion: c_tokens as i32,
        ..Default::default()
    };
    let (_, calc_detail) = crate::relay::compute_cost(
        db_model.as_ref(),
        db_rule.as_ref(),
        &preview_usage,
        if channel.rate > 0.0 {
            channel.rate
        } else {
            1.0
        },
        &crate::relay::usage_extractor::ExtractedFeatures::default(),
    );
    let calc_detail = calc_detail.replace(
        '¤',
        &crate::api::settings::get_currency_settings(&state)
            .await
            .currency_unit,
    );
    let mut final_billing_detail = format!("[测试渠道，不扣费] {}", calc_detail);
    if resolved_model != test_model {
        final_billing_detail.push_str(&format!(" | 渠道映射: {} ➞ {}", test_model, resolved_model));
    }
    let billing_pid = db_rule.as_ref().map(|r| r.pid.clone());
    let forward_eid = db_forward_rule.as_ref().map(|r| r.eid.clone()).or_else(|| {
        if fwd.eid.is_empty() {
            None
        } else {
            Some(fwd.eid.clone())
        }
    });

    // ── 存入日志前对内容进行 base64 脱敏（复用 relay 模块统一脱敏逻辑） ──
    let sanitized_req = crate::relay::proxy::sanitize_base64(&openai_body_str);
    let sanitized_resp = crate::relay::proxy::sanitize_base64(&response_content_for_log);
    let sanitized_upstream_req = crate::relay::proxy::sanitize_base64(&request_json);

    // 与 relay::record_pending_log 一致：任务类用 tsk_，其余用 log_
    let log_id_str = {
        let prefix = if !category.is_empty() && category != "聊天" {
            "tsk_"
        } else {
            "log_"
        };
        format!("{}{}", prefix, ulid::Ulid::new().to_string().to_lowercase())
    };

    // 异步图/视频测试：先写「冻结」进行中态，供任务列表展示刷新按钮；
    // 同步图响应即使携带 `id`（含 URL/b64_json）也已是终态，不可误判为待轮询任务；
    // is_completed=1 避免被 TaskPoller 捡起重复轮询（本函数内同步 poll）。
    let sync_has_media = is_image
        && (crate::relay::usage_extractor::count_response_images(&response_content_for_log)
            .unwrap_or(0)
            > 0
            || response_res
                .as_ref()
                .ok()
                .is_some_and(|v| !crate::relay::response_formatter::find_urls(v).is_empty()));
    let will_poll =
        !task_id.is_empty() && (is_image || is_video || is_3d) && !sync_has_media && status_code == 200;
    let insert_billing_detail = if will_poll {
        "[测试渠道，不扣费] 异步任务处理中(冻结)".to_string()
    } else {
        final_billing_detail.clone()
    };

    // INSERT 返回数字主键 id；同时写入业务 log_id（tsk_/log_）供列表展示与检索
    let db_row_id = sqlx::query_scalar::<_, i64>(&state.db.format_query(
        "INSERT INTO logs (log_id, user_id, channel_id, token_id, model, prompt_tokens, completion_tokens, \
         cost, latency_ms, status_code, endpoint, error_message, upstream_url, \
         request_content, response_content, upstream_req_content, billing_detail, action_type, task_id, \
         billing_pid, forward_eid, channel_config_id, is_ha, is_completed) \
         VALUES (?, ?, ?, 0, ?, ?, ?, 0.0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1) RETURNING id"
    ))
        .bind(&log_id_str).bind(&user_id_str).bind(id).bind(&test_model)
        .bind(p_tokens).bind(c_tokens).bind(latency_ms)
        .bind(status_code).bind(&ep).bind(&err_msg).bind(&masked_endpoint)
        .bind(&sanitized_req).bind(&sanitized_resp)
        .bind(&sanitized_upstream_req).bind(&insert_billing_detail).bind(&category).bind(&task_id)
        .bind(billing_pid).bind(forward_eid).bind(channel_config_id)
        .bind(crate::relay::ha::channel_is_ha_flag(&channel))
        .fetch_optional(&state.db.pool).await.unwrap_or(None);

    #[cfg(feature = "plugin_comfyui")]
    if let (Some(lid), Some(ack)) = (db_row_id, comfy_ack.as_ref()) {
        crate::api::plugins::comfyui_bridge::link_job(&state, lid, ack).await?;
    }

    // ── 异步任务自动轮询（统一支持所有厂商：火山/腾讯云/DashScope/可灵等）──
    let mut response_res = response_res;
    if will_poll {
        let poll_outcome = crate::relay::task::poll_task_result(
            &state,
            &channel,
            &fwd,
            &task_id,
            crate::relay::task::PollTaskOpts {
                model: &resolved_model,
                category: &category,
                timeout_secs: 180,
                jimeng_ctx: None,
                require_explicit_status: false,
            },
        )
        .await;

        latency_ms = start.elapsed().as_millis() as i64;

        if let Some(final_body) = poll_outcome.into_terminal_body() {
            // 更新日志：终态响应 + 最终计费明细（去掉冻结标记）+ 完整耗时
            if let Some(lid) = db_row_id {
                let sanitized_final = crate::relay::proxy::sanitize_base64(&final_body);
                let _ = sqlx::query(&state.db.format_query(
                    "UPDATE logs SET response_content = ?, billing_detail = ?, is_completed = 1, latency_ms = ? WHERE id = ?",
                ))
                .bind(&sanitized_final)
                .bind(&final_billing_detail)
                .bind(latency_ms)
                .bind(lid)
                .execute(&state.db.pool)
                .await;
            }
            // 更新前端展示的响应数据为终态结果
            response_res = match serde_json::from_str::<serde_json::Value>(&final_body) {
                Ok(v) => Ok(v),
                Err(_) => {
                    Ok(serde_json::json!({"raw": final_body.chars().take(500).collect::<String>()}))
                }
            };
        } else if let Some(lid) = db_row_id {
            // 轮询超时/无终态：保留响应，去掉冻结以免任务列表永久「进行中」，更新完整耗时
            let _ =
                sqlx::query(&state.db.format_query(
                    "UPDATE logs SET billing_detail = ?, is_completed = 1, latency_ms = ? WHERE id = ?",
                ))
                .bind(&final_billing_detail)
                .bind(latency_ms)
                .bind(lid)
                .execute(&state.db.pool)
                .await;
        }
    }

    let matched_rule = serde_json::json!({
        "eid": fwd.eid,
        "target_type": fwd.target_type,
        "upstream_path": fwd.upstream_path,
        "auth_type": fwd.auth_type,
        "is_cascade": fwd.is_cascade,
        "cascade_engine": fwd.cascade_engine,
        "asset_convert": fwd.asset_convert || fwd.upstream_asset_convert,
        "fast_response": fwd.fast_response,
    });

    let cascade_preflight = if fwd.is_cascade {
        let mut check_msg = format!("阶段二引擎: {}", fwd.cascade_engine);
        let mut is_ready = true;
        if fwd.cascade_engine == "tencent" {
            #[cfg(feature = "plugin_tencent_enhance")]
            {
                if let Ok(cfg) = crate::api::plugins::tencent_enhance::load_ready_config(&state).await {
                    check_msg.push_str(&format!(" (MPS 存储桶: {})", cfg.mps_cos_bucket));
                } else {
                    check_msg.push_str(" (警告: 腾讯云增强配置未就绪)");
                    is_ready = false;
                }
            }
            #[cfg(not(feature = "plugin_tencent_enhance"))]
            {
                check_msg.push_str(" (警告: 腾讯云增强特性未编译启用)");
                is_ready = false;
            }
        } else {
            #[cfg(feature = "plugin_volcengine_enhance")]
            {
                let volc_on = crate::api::plugins::is_plugin_enabled(&state, "volcengine_enhance").await;
                if volc_on {
                    check_msg.push_str(" (火山 MediaKit 插件已就绪)");
                } else {
                    check_msg.push_str(" (警告: 火山封装插件未启用)");
                    is_ready = false;
                }
            }
        }
        Some(serde_json::json!({
            "engine": fwd.cascade_engine,
            "ready": is_ready,
            "message": check_msg,
            "crop_480p": fwd.crop_480p,
        }))
    } else {
        None
    };

    // ── 返回结果 ──
    match response_res {
        Ok(response_value) => {
            let is_upstream_err = response_value.get("_upstream_error").is_some();
            if is_upstream_err {
                let upstream_status = response_value
                    .get("_upstream_status")
                    .and_then(|s| s.as_i64())
                    .filter(|&s| s > 0)
                    .unwrap_or(502);
                Ok(Json(serde_json::json!({
                    "success": false, "err_msg": format!("上游返回 HTTP {}", upstream_status),
                    "latency": latency_ms, "channel_id": id, "curl_command": curl_cmd,
                    "request_data": request_data, "response_data": response_value,
                    "matched_rule": matched_rule, "cascade_preflight": cascade_preflight,
                    "entry_path": entry_path, "scenario": req.scenario,
                })))
            } else {
                Ok(Json(serde_json::json!({
                    "success": true, "latency": latency_ms, "channel_id": id,
                    "curl_command": curl_cmd, "request_data": request_data, "response_data": response_value,
                    "matched_rule": matched_rule, "cascade_preflight": cascade_preflight,
                    "entry_path": entry_path, "scenario": req.scenario,
                })))
            }
        }
        Err(e) => {
            let err_str = e.to_string();
            Ok(Json(serde_json::json!({
                "success": false, "err_msg": err_str.clone(), "latency": latency_ms,
                "channel_id": id, "curl_command": curl_cmd, "request_data": request_data,
                "response_data": { "error": err_str },
                "matched_rule": matched_rule, "cascade_preflight": cascade_preflight,
                "entry_path": entry_path, "scenario": req.scenario,
            })))
        }
    }
}

// ── 熔断状态查询与重置 ────────────────────────────────────────────

fn build_channel_meltdown_value(
    state: &AppState,
    channel: &Channel,
    configs_map: Option<&std::collections::HashMap<i64, crate::models::ChannelConfig>>,
    now: std::time::Instant,
) -> serde_json::Value {
    let id = channel.id;

    // 1. 查询渠道自身的熔断状态
    let channel_meltdown = channel
        .group_aid
        .as_deref()
        .filter(|s| !s.is_empty())
        .and_then(|aid| {
            let st = state.failed_channels.get(aid)?;
            (st.kind == crate::relay::ha::HaNodeKind::HardMelted && st.until > now).then(|| {
                serde_json::json!({
                    "is_melted": true,
                    "remaining_seconds": st.until.duration_since(now).as_secs(),
                    "key": aid
                })
            })
        })
        .unwrap_or_else(|| serde_json::json!({ "is_melted": false, "remaining_seconds": 0 }));

    // 2. 查询 HA 子渠道的熔断状态
    let mut sub_channels = Vec::new();
    if channel.provider_type == "high_availability_group" {
        let config: serde_json::Value =
            serde_json::from_str(&channel.config).unwrap_or(serde_json::json!({}));

        let sub_ids: Vec<i64> = config
            .get("sub_channels")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect())
            .unwrap_or_default();

        for sub_id in &sub_ids {
            let ha_key = crate::relay::ha::ha_sub_channel_key(id, *sub_id);
            let name = configs_map
                .and_then(|m| m.get(sub_id))
                .map(|c| c.name.clone())
                .unwrap_or_else(|| format!("渠道 {}", sub_id));
            let is_group_disabled =
                crate::models::channel::extract_upstream_override(&config, *sub_id)
                    .and_then(|ov| ov.status)
                    == Some(0);
            if is_group_disabled {
                crate::relay::ha::retire_failed_channel(&state.failed_channels, &ha_key);
                sub_channels.push(serde_json::json!({
                    "config_id": sub_id,
                    "name": name,
                    "is_melted": false,
                    "remaining_seconds": 0,
                    "is_group_disabled": true,
                }));
                continue;
            }

            let item = match state.failed_channels.get(&ha_key).as_deref() {
                Some(st)
                    if st.kind == crate::relay::ha::HaNodeKind::HardMelted && st.until > now =>
                {
                    serde_json::json!({
                        "config_id": sub_id,
                        "name": name,
                        "is_melted": true,
                        "is_demoted": false,
                        "remaining_seconds": st.until.duration_since(now).as_secs(),
                        "key": ha_key,
                    })
                }
                Some(st) if st.kind == crate::relay::ha::HaNodeKind::Demoted => {
                    serde_json::json!({
                        "config_id": sub_id,
                        "name": name,
                        "is_melted": true,
                        "is_demoted": true,
                        "remaining_seconds": st.until.saturating_duration_since(now).as_secs(),
                        "key": ha_key,
                    })
                }
                _ => serde_json::json!({
                    "config_id": sub_id,
                    "name": name,
                    "is_melted": false,
                    "remaining_seconds": 0,
                }),
            };
            sub_channels.push(item);
        }
    }

    serde_json::json!({
        "channel_meltdown": channel_meltdown,
        "sub_channels": sub_channels,
    })
}

/// 查询渠道及其 HA 子渠道的熔断状态
pub async fn get_meltdown_status(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let channel: Channel =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channels WHERE id = ?"))
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;

    let now = std::time::Instant::now();
    // 顺带清掉已过期熔断项，避免管理端展示与内存堆积
    crate::relay::ha::scrub_failed_channels(&state);
    let configs_map = crate::relay::router::get_cached_channel_configs(&state.db)
        .await
        .ok();

    Ok(Json(build_channel_meltdown_value(
        &state,
        &channel,
        configs_map.as_deref(),
        now,
    )))
}

/// 手动重置渠道及其 HA 子渠道的熔断状态
pub async fn reset_meltdown(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let channel: Channel =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channels WHERE id = ?"))
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;
    crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel(
        &state.db,
        channel.id,
        channel.group_aid.as_deref(),
    )
    .await?;

    let group_aid = channel.group_aid.clone().unwrap_or_default();
    let ha_prefix = format!("ha_group_{}_", id);
    let cleared_count = i64::from(crate::relay::ha::clear_melted_and_wake(&state, &group_aid))
        + crate::relay::ha::retain_melted_and_wake(&state, |k| !k.starts_with(&ha_prefix));

    tracing::info!(
        "[Meltdown Reset] 管理员手动重置渠道 {} (group_aid={}) 的熔断状态，共清除 {} 条记录",
        id,
        group_aid,
        cleared_count
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "cleared_count": cleared_count,
    })))
}

#[derive(serde::Deserialize)]
pub struct SetSubMeltdownRequest {
    pub config_id: i64,
    pub melted: bool,
}

/// 手动熔断或恢复高可用组内单个上游
pub async fn set_sub_meltdown(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<SetSubMeltdownRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let channel: Channel =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channels WHERE id = ?"))
            .bind(id)
            .fetch_one(&state.db.pool)
            .await?;
    crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel(
        &state.db,
        channel.id,
        channel.group_aid.as_deref(),
    )
    .await?;

    if channel.provider_type != "high_availability_group" {
        return Err(AppError::BadRequest(
            "仅高可用渠道组支持子渠道熔断操作".into(),
        ));
    }

    let config: serde_json::Value =
        serde_json::from_str(&channel.config).unwrap_or(serde_json::json!({}));
    let sub_ids: Vec<i64> = config
        .get("sub_channels")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect())
        .unwrap_or_default();
    if !sub_ids.contains(&req.config_id) {
        return Err(AppError::BadRequest("该上游不在此高可用组内".into()));
    }

    let key = crate::relay::ha::ha_sub_channel_key(id, req.config_id);
    if req.melted {
        let bundle = crate::relay::relay_settings::get_cached_ha_rules(&state.db).await;
        let rule =
            bundle.resolve_arc(crate::relay::ha_rule::parse_rule_id(&channel.config).as_deref());
        let secs = match rule.melt_secs(503) {
            0 => 300,
            n => n,
        };
        let until = std::time::Instant::now() + std::time::Duration::from_secs(secs as u64);
        crate::relay::ha::insert_hard_melted(&state.failed_channels, &key, until);
        tracing::info!(
            "[Meltdown] 管理员手动熔断渠道 {} 子渠 {}，冷却 {} 秒",
            id,
            req.config_id,
            secs
        );
        Ok(Json(serde_json::json!({
            "success": true,
            "melted": true,
            "remaining_seconds": secs,
            "key": key,
        })))
    } else {
        let cleared = crate::relay::ha::clear_melted_and_wake(&state, &key);
        tracing::info!(
            "[Meltdown] 管理员手动恢复渠道 {} 子渠 {}",
            id,
            req.config_id
        );
        Ok(Json(serde_json::json!({
            "success": true,
            "melted": false,
            "cleared": cleared,
            "key": key,
        })))
    }
}

/// 手动清零渠道分组已用额度（总/日/月）
pub async fn reset_quota(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let target_aid: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COALESCE(group_aid, '') FROM channels WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(group_aid) = target_aid.as_deref() {
        let aid_opt = (!group_aid.is_empty()).then_some(group_aid);
        crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel(
            &state.db, id, aid_opt,
        )
        .await?;
    }

    let result = sqlx::query(
        &state
            .db
            .format_query(&crate::models::channel_quota::reset_quota_sql("channels")),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(crate::error::AppError::NotFound("渠道不存在".into()));
    }

    crate::relay::channel_quota::clear_channel_quota_buffer(id);
    crate::relay::router::invalidate_channel_cache();
    tracing::info!("[Channel Quota Reset] 管理员手动清零渠道 {} 的已用额度", id);
    Ok(Json(serde_json::json!({ "success": true })))
}

/// 渠道调用计费全链路模拟仿真试算
pub async fn simulate_channel_billing(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<crate::relay::simulation::SimulateBillingRequest>,
) -> AppResult<Json<crate::relay::simulation::SimulateBillingResponse>> {
    let result = crate::relay::simulation::simulate_channel_billing(&state, id, req).await?;
    Ok(Json(result))
}

#[cfg(test)]
mod tests {
    use super::{
        build_default_test_body, sanitize_channel_mappings_by_mode, should_override_test_category,
        validate_channel_upstream,
    };
    use crate::relay::forward::is_tkeapi_forward_rule;
    use serde_json::json;

    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn channel_update_without_quota_preserves_concurrent_consumption() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).after_connect(|conn, _| Box::pin(async move {
            sqlx::query("SET default_transaction_isolation = 'read committed'").execute(conn).await?;
            Ok(())
        })).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        let id: i64 = sqlx::query_scalar("INSERT INTO channels (name, provider_type, base_url, api_key, models, quota_used) VALUES ('before', 'openai', 'https://example.invalid', 'test', '[]', 0) RETURNING id").fetch_one(&pool).await.unwrap();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let mut consumption = pool.begin().await.unwrap();
        let blocker: i64 = sqlx::query_scalar("SELECT pg_backend_pid()::bigint").fetch_one(&mut *consumption).await.unwrap();
        sqlx::query("UPDATE channels SET quota_used = 1 WHERE id = $1").bind(id).execute(&mut *consumption).await.unwrap();
        let update_state = state.clone();
        let mut update = tokio::spawn(async move {
            let request = serde_json::from_value(json!({"name": "after"})).unwrap();
            super::update_channel(axum::extract::State(update_state), axum::extract::Path(id), axum::Json(request)).await
        });
        tokio::time::timeout(std::time::Duration::from_secs(3), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE channels SET name = %' AND $1 = ANY(pg_blocking_pids(pid)::bigint[]))").bind(blocker).fetch_one(&pool).await.unwrap();
            if waiting { break; } tokio::task::yield_now().await;
        }}).await.unwrap();
        consumption.commit().await.unwrap();
        let axum::Json(saved) = (&mut update).await.unwrap().unwrap();
        assert_eq!(saved.quota_used, 1.0);
        let stored: (String, f64) = sqlx::query_as("SELECT name, quota_used FROM channels WHERE id = $1").bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(stored, ("after".into(), 1.0));
        let request = serde_json::from_value(json!({"quota_used": 2.0})).unwrap();
        let axum::Json(explicit) = super::update_channel(axum::extract::State(state.clone()), axum::extract::Path(id), axum::Json(request)).await.unwrap();
        assert_eq!(explicit.quota_used, 2.0);
        let mut consumption = pool.begin().await.unwrap();
        let blocker: i64 = sqlx::query_scalar("SELECT pg_backend_pid()::bigint").fetch_one(&mut *consumption).await.unwrap();
        sqlx::query("UPDATE channels SET quota_used = 3 WHERE id = $1").bind(id).execute(&mut *consumption).await.unwrap();
        let mut explicit_update = tokio::spawn(async move {
            let request = serde_json::from_value(json!({"quota_used": 4.0})).unwrap();
            super::update_channel(axum::extract::State(state), axum::extract::Path(id), axum::Json(request)).await
        });
        tokio::time::timeout(std::time::Duration::from_secs(3), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE channels SET name = %' AND $1 = ANY(pg_blocking_pids(pid)::bigint[]))").bind(blocker).fetch_one(&pool).await.unwrap();
            if waiting { break; } tokio::task::yield_now().await;
        }}).await.unwrap();
        consumption.commit().await.unwrap();
        assert!(matches!((&mut explicit_update).await.unwrap(), Err(crate::error::AppError::Conflict(_))));
        let used: f64 = sqlx::query_scalar("SELECT quota_used FROM channels WHERE id = $1").bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(used, 3.0);
    }

    #[test]
    fn sanitize_mappings_clears_single_mapping_when_switching_to_ha() {
        let mut mapping = r#"{"gpt-4o":"legacy-alias"}"#.to_string();
        let mut cfg = json!({
            "sub_channels": [10, 20],
            "ha_model_mapping": {
                "gpt-4o": { "10": "sub10-alias", "99": "unbound-alias" }
            },
            "res_model_mapping": {
                "seedance": {
                    "default": { "1080p": "legacy-default" },
                    "10": { "720p": "sub10-720p" },
                    "99": { "720p": "unbound-720p" }
                }
            },
            "ha_model_disabled_subs": {
                "gpt-4o": [10, 99],
                "empty-model": [99]
            }
        });
        sanitize_channel_mappings_by_mode("high_availability_group", &mut mapping, &mut cfg);
        assert_eq!(mapping, "{}");
        assert_eq!(cfg["ha_model_mapping"], json!({ "gpt-4o": { "10": "sub10-alias" } }));
        assert_eq!(
            cfg["res_model_mapping"],
            json!({ "seedance": { "10": { "720p": "sub10-720p" } } })
        );
        assert_eq!(cfg["ha_model_disabled_subs"], json!({ "gpt-4o": [10] }));
    }

    #[test]
    fn sanitize_mappings_clears_ha_fields_when_switching_to_single_channel() {
        let mut mapping = r#"{"gpt-4o":"single-alias"}"#.to_string();
        let mut cfg = json!({
            "ha_model_mapping": {
                "gpt-4o": { "10": "sub10-alias" }
            },
            "ha_model_disabled_subs": {
                "gpt-4o": [10]
            },
            "res_model_mapping": {
                "seedance": {
                    "default": { "1080p": "single-1080p" },
                    "10": { "720p": "sub10-720p" }
                }
            }
        });
        sanitize_channel_mappings_by_mode("openai", &mut mapping, &mut cfg);
        assert_eq!(mapping, r#"{"gpt-4o":"single-alias"}"#);
        assert!(cfg.get("ha_model_mapping").is_none());
        assert!(cfg.get("ha_model_disabled_subs").is_none());
        assert_eq!(
            cfg["res_model_mapping"],
            json!({ "seedance": { "default": { "1080p": "single-1080p" } } })
        );
    }

    #[test]
    fn validate_upstream_accepts_volcengine_string_credential_id() {
        let cfg = json!({ "volcengine_enhance_credential_id": "k3j9a2x1l8z" });
        assert!(validate_channel_upstream("volcengine", None, &cfg).is_ok());

        let empty_cfg = json!({ "volcengine_enhance_credential_id": "   " });
        assert!(validate_channel_upstream("volcengine", None, &empty_cfg).is_err());

        assert!(validate_channel_upstream("volcengine", Some(5), &json!({})).is_ok());
    }

    #[test]
    fn validate_upstream_checks_ha_comfyui_and_preset() {
        assert!(validate_channel_upstream(
            "high_availability_group",
            None,
            &json!({ "sub_channels": [1, 2] })
        )
        .is_ok());
        assert!(validate_channel_upstream(
            "high_availability_group",
            None,
            &json!({ "sub_channels": [] })
        )
        .is_err());

        assert!(
            validate_channel_upstream("comfyui", None, &json!({ "comfyui_server_ids": [1] }))
                .is_ok()
        );
        assert!(validate_channel_upstream("comfyui", None, &json!({})).is_err());

        assert!(validate_channel_upstream("custom", Some(1), &json!({})).is_ok());
        assert!(validate_channel_upstream("custom", None, &json!({})).is_err());
    }

    #[test]
    fn default_image_t2i_test_body_uses_1024x1024() {
        let body = build_default_test_body("图片", "doubao-seedream-3.0-t2i", None, "", false, false);
        assert_eq!(body["size"], json!("1024x1024"));
        assert_eq!(body["n"], json!(1));
    }

    #[test]
    fn tkeapi_generic_rule_preserves_model_category_and_isolation() {
        assert!(!should_override_test_category("通用", false));
        assert!(!should_override_test_category("  ", false));
        assert!(!should_override_test_category("视频", true));
        assert!(should_override_test_category("图片", false));

        assert!(is_tkeapi_forward_rule("tkeapi", "{}"));
        assert!(is_tkeapi_forward_rule(
            "custom",
            r#"{"target_type":"tkeapi","auth_type":"bearer"}"#
        ));
        assert!(!is_tkeapi_forward_rule(
            "volcengine",
            r#"{"target_type":"volcengine","auth_type":"bearer"}"#
        ));
    }

    #[test]
    fn default_native_chat_test_bodies_match_protocol_requirements() {
        let gemini = build_default_test_body("聊天", "gemini-2.5-pro", Some("gemini_native"), "", false, false);
        assert!(gemini.get("model").is_none());
        assert_eq!(gemini["contents"][0]["parts"][0]["text"], json!("hi"));

        let anthropic = build_default_test_body(
            "聊天",
            "claude-sonnet-4",
            Some("anthropic_messages"),
            "",
            false,
            false,
        );
        assert_eq!(anthropic["model"], json!("claude-sonnet-4"));
        assert_eq!(anthropic["max_tokens"], json!(1024));
    }
}
