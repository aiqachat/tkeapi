/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use axum::{
    extract::{Path, State},
    Json,
};
use std::collections::HashMap;
use std::sync::Arc;

use crate::api::forward_rules_presets;
use crate::api::plugins::{is_plugin_compiled, is_plugin_enabled};
use crate::error::{AppError, AppResult};
use crate::models::{
    CreateRuleRequest, ForwardRule, UpdateRuleRequest, FORWARD_SOURCE_CUSTOM,
    FORWARD_SOURCE_PLUGIN, FORWARD_SOURCE_SYSTEM,
};
use crate::AppState;

/// 系统默认转发规则 → 依赖的站点插件（未编译或未启用则不展示）。
const PLUGIN_GATED_SYSTEM_RULES: &[(&str, &str)] = &[
    ("火山方舟 级联视频生成", "volcengine_enhance"),
    ("火山方舟 视频素材转换", "asset_manager"),
    ("火山方舟 视频素材转换(国际版)", "asset_manager_intl"),
    ("火山方舟 视频素材免审核转换(国际版)", "asset_manager_intl"),
    ("ComfyUI", "comfyui_bridge"),
    ("DetailX 视频超清修复", "commercial_preset_models"),
];

const PLUGIN_GATED_PLUGIN_NAMES: &[&str] = &[
    "volcengine_enhance",
    "tencent_enhance",
    "asset_manager",
    "asset_manager_intl",
    "comfyui_bridge",
    "commercial_preset_models",
];

fn config_flag_on(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_i64() == Some(1),
        serde_json::Value::String(s) => s == "1" || s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// 级联规则依赖阶段二插件：`cascade_engine=tencent` 走腾讯云增强，其余走火山 MediaKit。
fn cascade_required_plugin(cfg: &serde_json::Value) -> Option<&'static str> {
    let on = cfg.get("is_cascade").is_some_and(config_flag_on);
    if !on {
        return None;
    }
    let engine = cfg
        .get("cascade_engine")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if engine.eq_ignore_ascii_case("tencent") {
        Some("tencent_enhance")
    } else {
        Some("volcengine_enhance")
    }
}

/// 解析规则依赖的插件名；无依赖返回 `None`。
/// 火山 MediaKit 规则按 target_type / 名称 / 级联引擎精准管控，不将整个「媒体工具」分类绑死火山插件。
fn required_plugin_for_forward_rule(name: &str, config_json: &str) -> Option<&'static str> {
    for (rule_name, plugin) in PLUGIN_GATED_SYSTEM_RULES {
        if name == *rule_name {
            return Some(*plugin);
        }
    }
    if let Ok(cfg) = serde_json::from_str::<serde_json::Value>(config_json) {
        if let Some(plugin) = cascade_required_plugin(&cfg) {
            return Some(plugin);
        }
        if cfg.get("asset_convert_ns").and_then(|v| v.as_str()) == Some("asset_manager_intl") {
            return Some("asset_manager_intl");
        }
        if cfg.get("target_type").and_then(|v| v.as_str()) == Some("volcengine_media_enhance") {
            return Some("volcengine_enhance");
        }
        if cfg.get("target_type").and_then(|v| v.as_str()) == Some("arklin_video_sr") {
            return Some("commercial_preset_models");
        }
    }
    if name.contains("MediaKit") {
        return Some("volcengine_enhance");
    }
    None
}

/// 判定自定义规则是否受其他专项插件门控（用于「第三方转发规则」迁入列表排除受控规则）。
#[cfg(any(feature = "plugin_third_party_forward_rules", test))]
pub(crate) fn is_other_plugin_gated(name: &str, config_json: &str) -> bool {
    required_plugin_for_forward_rule(name, config_json).is_some()
}

/// `plugin_available(name)`：插件已编译且已启用时返回 true。
fn should_hide_plugin_gated_rule(
    name: &str,
    config_json: &str,
    plugin_available: &HashMap<String, bool>,
) -> bool {
    match required_plugin_for_forward_rule(name, config_json) {
        Some(plugin) => !plugin_available.get(plugin).copied().unwrap_or(false),
        None => false,
    }
}

pub(crate) fn rule_is_visible(
    source: i64, plugin_name: &str, name: &str, config_json: &str, availability: &HashMap<String, bool>,
) -> bool {
    if source == FORWARD_SOURCE_PLUGIN {
        !plugin_name.is_empty() && availability.get(plugin_name).copied().unwrap_or(false)
    } else {
        !should_hide_plugin_gated_rule(name, config_json, availability)
    }
}

async fn load_plugin_availability(state: &AppState) -> HashMap<String, bool> {
    let mut map = HashMap::new();
    for &name in PLUGIN_GATED_PLUGIN_NAMES {
        let ok = is_plugin_compiled(name) && is_plugin_enabled(state, name).await;
        map.insert(name.to_string(), ok);
    }
    map
}

async fn is_plugin_rule_available(state: &AppState, plugin_name: &str) -> bool {
    !plugin_name.is_empty()
        && is_plugin_compiled(plugin_name)
        && is_plugin_enabled(state, plugin_name).await
}

pub(crate) fn enrich_rule_flags(rule: &mut ForwardRule) {
    rule.has_default = rule.is_system == FORWARD_SOURCE_SYSTEM
        && forward_rules_presets::get_system_default_by_name(&rule.name).is_some();
}

pub(crate) async fn find_models_referencing_rule(
    state: &AppState,
    rule_id: i64,
) -> AppResult<Vec<String>> {
    let pattern = format!(r"\m{rule_id}\M");
    let rows: Vec<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT name FROM models WHERE COALESCE(forward_rule_ids, '') ~ ? \
         UNION \
         SELECT name FROM model_library WHERE COALESCE(forward_rule_ids, '') ~ ? \
         ORDER BY name LIMIT 10",
    ))
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.db.pool)
    .await?;
    Ok(rows)
}

fn validate_rule_json(raw: &str) -> AppResult<()> {
    serde_json::from_str::<serde_json::Value>(raw)
        .map(|_| ())
        .map_err(|_| AppError::BadRequest("配置内容不是合法的 JSON 格式".into()))
}

#[cfg(any(feature = "plugin_third_party_forward_rules", feature = "commercial_plugins"))]
pub(crate) async fn list_rules_by_plugin(
    state: &AppState,
    plugin_name: &str,
) -> AppResult<Vec<ForwardRule>> {
    let mut rules: Vec<ForwardRule> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM forward_rules WHERE is_system = ? AND plugin_name = ? ORDER BY sort_order DESC, id DESC",
    ))
    .bind(FORWARD_SOURCE_PLUGIN)
    .bind(plugin_name)
    .fetch_all(&state.db.pool)
    .await?;
    for r in &mut rules {
        enrich_rule_flags(r);
    }
    Ok(rules)
}

pub(crate) async fn create_rule_scoped(
    state: &AppState,
    mut req: CreateRuleRequest,
    is_system: i64,
    plugin_name: &str,
) -> AppResult<ForwardRule> {
    req.name = req.name.trim().to_string();
    req.rule_type = req.rule_type.trim().to_string();

    if req.name.is_empty() || req.rule_type.is_empty() {
        return Err(AppError::BadRequest("规则名和类型不能为空".to_string()));
    }

    let config_json = req.config_json.unwrap_or_else(|| "{}".to_string());
    validate_rule_json(&config_json)?;

    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM forward_rules WHERE name = ?"),
    )
    .bind(&req.name)
    .fetch_optional(&state.db.pool)
    .await?;

    if exists.is_some() {
        return Err(AppError::Conflict("规则名称已存在".to_string()));
    }

    let category_val = req
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("聊天")
        .to_string();

    let mut eid_val = req.eid.as_deref().unwrap_or("").trim().to_string();
    if eid_val.is_empty() {
        eid_val = state.db.generate_unique_forward_eid().await?;
    } else if state.db.forward_eid_taken(&eid_val, None).await? {
        return Err(AppError::Conflict("转发规则 EID 已存在".to_string()));
    }

    let sort_order_val = req.sort_order.unwrap_or(0);

    let mut rule: ForwardRule = sqlx::query_as(&state.db.format_query(
        "INSERT INTO forward_rules \
         (name, rule_type, category, description, config_json, is_active, is_system, plugin_name, eid, sort_order) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING *",
    ))
    .bind(&req.name)
    .bind(&req.rule_type)
    .bind(&category_val)
    .bind(&req.description)
    .bind(&config_json)
    .bind(req.is_active)
    .bind(is_system)
    .bind(plugin_name)
    .bind(&eid_val)
    .bind(sort_order_val)
    .fetch_one(&state.db.pool)
    .await?;
    enrich_rule_flags(&mut rule);
    Ok(rule)
}

pub(crate) async fn update_rule_scoped(
    state: &AppState,
    id: i64,
    mut req: UpdateRuleRequest,
    plugin_scope: Option<&str>,
) -> AppResult<ForwardRule> {
    let existing: Option<(i64, String, String)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT is_system, plugin_name, name FROM forward_rules WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((existing_is_system, existing_plugin, existing_name)) = existing else {
        return Err(AppError::NotFound("规则不存在".to_string()));
    };

    match plugin_scope {
        None => {
            if existing_is_system == FORWARD_SOURCE_PLUGIN {
                return Err(AppError::Forbidden("插件内置规则请前往对应插件页修改".to_string()));
            }
        }
        Some(expected) => {
            if existing_is_system != FORWARD_SOURCE_PLUGIN || existing_plugin != expected {
                return Err(AppError::Forbidden("无权通过当前插件修改其他规则".to_string()));
            }
        }
    }

    if let Some(name) = &mut req.name {
        *name = name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest("规则名称不能为空".to_string()));
        }
        if existing_is_system == FORWARD_SOURCE_SYSTEM && name != &existing_name {
            return Err(AppError::BadRequest(
                "内置规则名称锁定，如需改名请先复制".to_string(),
            ));
        }
        let exists: Option<i64> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT id FROM forward_rules WHERE name = ? AND id != ?"),
        )
        .bind(&*name)
        .bind(id)
        .fetch_optional(&state.db.pool)
        .await?;
        if exists.is_some() {
            return Err(AppError::Conflict("规则名称已经被占用".to_string()));
        }
    }

    if let Some(rtype) = &mut req.rule_type {
        *rtype = rtype.trim().to_string();
        if rtype.is_empty() {
            return Err(AppError::BadRequest("规则类型不能为空".to_string()));
        }
    }

    if let Some(config) = &req.config_json {
        validate_rule_json(config)?;
    }

    if let Some(eid) = &mut req.eid {
        *eid = eid.trim().to_string();
        if !eid.is_empty() && state.db.forward_eid_taken(eid, Some(id)).await? {
            return Err(AppError::Conflict("转发规则 EID 已存在".to_string()));
        }
    }

    let mut rule: ForwardRule = sqlx::query_as(&state.db.format_query(
        "UPDATE forward_rules \
         SET name = COALESCE(?, name), \
             rule_type = COALESCE(?, rule_type), \
             category = COALESCE(?, category), \
             config_json = COALESCE(?, config_json), \
             description = COALESCE(?, description), \
             is_active = COALESCE(?, is_active), \
             sort_order = COALESCE(?, sort_order), \
             eid = COALESCE(?, eid), \
             updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? RETURNING *",
    ))
    .bind(req.name.as_deref())
    .bind(req.rule_type.as_deref())
    .bind(req.category.as_deref())
    .bind(req.config_json.as_deref())
    .bind(req.description.as_deref())
    .bind(req.is_active)
    .bind(req.sort_order)
    .bind(req.eid.as_deref())
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;
    enrich_rule_flags(&mut rule);
    Ok(rule)
}

pub(crate) async fn delete_rule_scoped(
    state: &AppState,
    id: i64,
    plugin_scope: Option<&str>,
) -> AppResult<()> {
    let existing: Option<(i64, String)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT is_system, plugin_name FROM forward_rules WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((sys, plugin_name)) = existing else {
        return Err(AppError::NotFound("规则不存在".to_string()));
    };

    match plugin_scope {
        None => {
            if sys == FORWARD_SOURCE_SYSTEM {
                return Err(AppError::Forbidden("系统内置规则禁止删除".to_string()));
            }
            if sys == FORWARD_SOURCE_PLUGIN {
                return Err(AppError::Forbidden("插件内置规则请前往对应插件页删除".to_string()));
            }
        }
        Some(expected) => {
            if sys != FORWARD_SOURCE_PLUGIN || plugin_name != expected {
                return Err(AppError::Forbidden("无权通过当前插件删除其他规则".to_string()));
            }
        }
    }

    let refs = find_models_referencing_rule(state, id).await?;
    if !refs.is_empty() {
        return Err(AppError::Conflict(format!(
            "规则正被模型使用，请先解绑：{}",
            refs.join("、")
        )));
    }

    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM forward_rules WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    Ok(())
}

pub async fn list_rules(State(state): State<Arc<AppState>>) -> AppResult<Json<Vec<ForwardRule>>> {
    let mut rules: Vec<ForwardRule> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM forward_rules ORDER BY sort_order DESC, id DESC"),
    )
    .fetch_all(&state.db.pool)
    .await?;
    let mut availability = load_plugin_availability(&state).await;
    for r in &rules {
        if r.is_system == FORWARD_SOURCE_PLUGIN
            && !r.plugin_name.is_empty()
            && !availability.contains_key(&r.plugin_name)
        {
            let ok = is_plugin_rule_available(&state, &r.plugin_name).await;
            availability.insert(r.plugin_name.clone(), ok);
        }
    }
    rules.retain(|r| rule_is_visible(r.is_system, &r.plugin_name, &r.name, &r.config_json, &availability));
    for r in &mut rules {
        enrich_rule_flags(r);
    }
    Ok(Json(rules))
}

pub async fn create_rule(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateRuleRequest>,
) -> AppResult<Json<ForwardRule>> {
    let rule = create_rule_scoped(&state, req, FORWARD_SOURCE_CUSTOM, "").await?;
    Ok(Json(rule))
}

pub async fn update_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateRuleRequest>,
) -> AppResult<Json<ForwardRule>> {
    let rule = update_rule_scoped(&state, id, req, None).await?;
    Ok(Json(rule))
}

pub async fn delete_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    delete_rule_scoped(&state, id, None).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn restore_default_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<ForwardRule>> {
    let current: Option<(String, i64)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT name, is_system FROM forward_rules WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((name, is_system)) = current else {
        return Err(AppError::NotFound("规则不存在".to_string()));
    };
    if is_system != FORWARD_SOURCE_SYSTEM {
        return Err(AppError::BadRequest(
            "仅系统内置转发规则支持恢复默认".to_string(),
        ));
    }
    let Some(preset) = forward_rules_presets::get_system_default_by_name(&name) else {
        return Err(AppError::BadRequest(
            "未找到该系统内置规则的默认配置".to_string(),
        ));
    };

    let mut rule: ForwardRule = sqlx::query_as(&state.db.format_query(
        "UPDATE forward_rules \
         SET rule_type = ?, category = ?, description = ?, config_json = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? RETURNING *",
    ))
    .bind(preset.rule_type)
    .bind(preset.category)
    .bind(preset.description)
    .bind(preset.config_json)
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;
    enrich_rule_flags(&mut rule);
    Ok(Json(rule))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    fn avail(volc: bool, tencent: bool) -> HashMap<String, bool> {
        let mut map = HashMap::new();
        map.insert("volcengine_enhance".into(), volc);
        map.insert("tencent_enhance".into(), tencent);
        map.insert("asset_manager".into(), true);
        map.insert("asset_manager_intl".into(), true);
        map.insert("comfyui_bridge".into(), true);
        map.insert("commercial_preset_models".into(), false);
        map
    }

    #[test]
    fn hides_volc_cascade_when_mediakit_off() {
        let cfg = r#"{"is_cascade":true,"target_type":"volcengine"}"#;
        assert!(should_hide_plugin_gated_rule("自定义级联", cfg, &avail(false, true)));
        assert!(!should_hide_plugin_gated_rule("自定义级联", cfg, &avail(true, false)));
    }

    #[test]
    fn hides_tencent_cascade_when_plugin_off() {
        let cfg = r#"{"is_cascade":true,"cascade_engine":"tencent"}"#;
        assert!(should_hide_plugin_gated_rule("腾讯级联", cfg, &avail(true, false)));
        assert!(!should_hide_plugin_gated_rule("腾讯级联", cfg, &avail(false, true)));
    }

    #[test]
    fn keeps_plain_rule_when_enhance_plugins_off() {
        let cfg = r#"{"target_type":"openai"}"#;
        assert!(!should_hide_plugin_gated_rule("普通转发", cfg, &avail(false, false)));
    }

    #[test]
    fn hides_mediakit_rules_when_plugin_off_but_keeps_third_party_media_tools() {
        let cfg = r#"{"target_type":"volcengine_media_enhance"}"#;
        assert!(should_hide_plugin_gated_rule(
            "火山 MediaKit 视频画质增强",
            cfg,
            &avail(false, true),
        ));
        assert!(!should_hide_plugin_gated_rule(
            "火山 MediaKit 视频画质增强",
            cfg,
            &avail(true, false),
        ));
        // 第三方媒体工具转发规则不依赖火山插件，关闭火山插件时必须保持可见
        assert!(!should_hide_plugin_gated_rule(
            "自定义超分规则",
            "{}",
            &avail(false, true),
        ));
    }

    #[test]
    fn presets_have_valid_json_and_unique_names() {
        let mut names = HashSet::new();
        for p in forward_rules_presets::SYSTEM_FORWARD_PRESETS {
            assert!(!p.name.trim().is_empty());
            assert!(!p.rule_type.trim().is_empty());
            assert!(!p.category.trim().is_empty());
            assert!(
                serde_json::from_str::<serde_json::Value>(p.config_json).is_ok(),
                "invalid json in system preset {}",
                p.name
            );
            assert!(names.insert(p.name), "duplicate preset name: {}", p.name);
        }
        #[cfg(feature = "plugin_third_party_forward_rules")]
        for p in crate::api::plugins::third_party_forward_rules::THIRD_PARTY_FORWARD_PRESETS {
            assert!(!p.name.trim().is_empty());
            assert!(!p.rule_type.trim().is_empty());
            assert!(!p.category.trim().is_empty());
            assert!(
                serde_json::from_str::<serde_json::Value>(p.config_json).is_ok(),
                "invalid json in third-party preset {}",
                p.name
            );
            assert!(names.insert(p.name), "duplicate preset name: {}", p.name);
        }
        #[cfg(feature = "commercial_plugins")]
        for p in crate::api::plugins::commercial_preset_models::COMMERCIAL_FORWARD_PRESETS {
            assert!(!p.name.trim().is_empty());
            assert!(!p.rule_type.trim().is_empty());
            assert!(!p.category.trim().is_empty());
            assert!(
                serde_json::from_str::<serde_json::Value>(p.config_json).is_ok(),
                "invalid json in commercial preset {}",
                p.name
            );
            assert!(names.insert(p.name), "duplicate preset name: {}", p.name);
        }
        assert!(forward_rules_presets::get_system_default_by_name("Anthropic 原生转化").is_some());
        assert!(forward_rules_presets::get_system_default_by_name("火山方舟 语音合成").is_some());
        assert!(forward_rules_presets::get_system_default_by_name("103Token 视频生成").is_none());
        assert!(forward_rules_presets::get_system_default_by_name("DetailX 视频超清修复").is_none());
    }

    #[test]
    fn enrich_rule_flags_only_marks_matching_system_rules() {
        let mut rule: ForwardRule = serde_json::from_value(serde_json::json!({
            "id": 1,
            "name": "Anthropic 原生转化",
            "rule_type": "anthropic",
            "category": "聊天",
            "config_json": "{}",
            "description": null,
            "is_active": 1,
            "is_system": FORWARD_SOURCE_SYSTEM,
            "eid": "10001",
            "sort_order": 0,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        }))
        .unwrap();
        enrich_rule_flags(&mut rule);
        assert!(rule.has_default);

        rule.is_system = FORWARD_SOURCE_CUSTOM;
        enrich_rule_flags(&mut rule);
        assert!(!rule.has_default);
    }

    #[test]
    fn other_plugin_gated_excludes_comfyui_and_mediakit_but_allows_custom() {
        assert!(is_other_plugin_gated("ComfyUI", r#"{"target_type":"comfyui"}"#));
        assert!(is_other_plugin_gated("任意名称", r#"{"is_cascade":true}"#));
        assert!(!is_other_plugin_gated("自定义 103Token", r#"{"target_type":"token103_video"}"#));
    }

    fn assert_preset_routes_minimal(p: &forward_rules_presets::ForwardRulePreset) {
        let v: serde_json::Value = serde_json::from_str(p.config_json).unwrap();
        let mut seen = HashSet::new();
        let mut push_unique = |s: &str| {
            let clean = s.trim();
            assert!(!clean.is_empty(), "empty route string in {}", p.name);
            assert!(
                seen.insert(clean.to_string()),
                "duplicate route string '{}' in preset {}",
                clean,
                p.name
            );
        };

        if let Some(rw) = v.get("path_rewrite") {
            if let Some(s) = rw.as_str() {
                push_unique(s);
            } else {
                let o = rw.get("old").and_then(|x| x.as_str()).unwrap_or("");
                let n = rw.get("new").and_then(|x| x.as_str()).unwrap_or("");
                assert_ne!(
                    o.trim(),
                    n.trim(),
                    "preset {} has redundant {{old: \"{}\", new: \"{}\"}} in path_rewrite; use string shorthand",
                    p.name,
                    o,
                    n
                );
                if !o.is_empty() {
                    push_unique(o);
                }
                if !n.is_empty() {
                    push_unique(n);
                }
            }
        }

        if let Some(arr) = v.get("path_rewrites").and_then(|x| x.as_array()) {
            assert!(
                arr.len() > 1,
                "preset {} uses 1-element path_rewrites; use path_rewrite instead",
                p.name
            );
            for item in arr {
                if let Some(s) = item.as_str() {
                    push_unique(s);
                } else {
                    let o = item.get("old").and_then(|x| x.as_str()).unwrap_or("");
                    let n = item.get("new").and_then(|x| x.as_str()).unwrap_or("");
                    assert_ne!(
                        o.trim(),
                        n.trim(),
                        "preset {} has redundant {{old: \"{}\", new: \"{}\"}} in path_rewrites; use string shorthand",
                        p.name,
                        o,
                        n
                    );
                    if !o.is_empty() {
                        push_unique(o);
                    }
                    if !n.is_empty() {
                        push_unique(n);
                    }
                }
            }
        }

        for list_key in ["path_accept", "path_passthrough"] {
            if let Some(arr) = v.get(list_key).and_then(|x| x.as_array()) {
                for item in arr {
                    let s = item.as_str().expect("route list element must be string");
                    push_unique(s);
                }
            }
        }
    }

    #[test]
    fn presets_have_minimal_non_redundant_routes() {
        for p in forward_rules_presets::SYSTEM_FORWARD_PRESETS {
            assert_preset_routes_minimal(p);
        }
        #[cfg(feature = "plugin_third_party_forward_rules")]
        for p in crate::api::plugins::third_party_forward_rules::THIRD_PARTY_FORWARD_PRESETS {
            assert_preset_routes_minimal(p);
        }
        #[cfg(feature = "commercial_plugins")]
        for p in crate::api::plugins::commercial_preset_models::COMMERCIAL_FORWARD_PRESETS {
            assert_preset_routes_minimal(p);
        }
    }
}
