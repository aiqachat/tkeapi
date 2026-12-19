/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::{history, portal, PLUGIN};
use crate::{
    api::plugins::manager,
    error::{AppError, AppResult},
    AppState,
};
use axum::{extract::{Request, State}, http::HeaderMap, Json};
use chrono::{Duration, SubsecRound};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::Arc};

pub(super) async fn get(
    State(state): State<Arc<AppState>>,
    request: Request,
) -> AppResult<(HeaderMap, Json<Value>)> {
    if !manager::is_plugin_enabled(&state, PLUGIN).await {
        return Err(AppError::NotFound("模型站点门户未启用".into()));
    }
    let auth = manager::resolve_marketplace_request_auth(&state, request.headers()).await;
    let configs = manager::load_plugin_configs(&state, PLUGIN).await?;
    match auth.as_ref() {
        None => {
            if !configs.get("mp_allow_guest").is_some_and(|value| value == "true") {
                return Err(AppError::Unauthorized);
            }
        }
        Some(admin) if admin.viewer.is_admin => {
            let allowed = configs.get("mp_allowed_admin_levels").map(String::as_str).unwrap_or("all");
            if !manager::mp_admin_level_matches(admin.viewer, allowed) {
                return Err(AppError::Forbidden("当前管理员等级无权访问模型站点门户".into()));
            }
        }
        _ => {}
    }
    let (status, catalog) = match manager::marketplace_public_catalog(state.clone(), request, auth, true, None).await {
        Ok(Some(catalog)) => ("available", Some(catalog)),
        Ok(None) => ("disabled", None),
        Err(AppError::Unauthorized) => ("login_required", None),
        Err(AppError::Forbidden(_)) => ("forbidden", None),
        Err(error) => return Err(error),
    };
    let as_of = crate::time_system::core::now_utc();
    let start = (as_of - Duration::days(7)).trunc_subsecs(3);
    let mut response = json!({
        "portal": portal::from_configs(&configs)?,
        "marketplace_status": status,
        "as_of": as_of.timestamp_millis(),
        "window_start": start.timestamp_millis(),
        "day_start": (as_of - Duration::hours(24)).timestamp_millis(),
        "models": [], "grouped_models": [],
        "current_discounts": {}, "history_enabled": false, "history": [], "baselines": [],
    });
    if let Some(mut catalog) = catalog {
        for key in ["models", "grouped_models"] {
            response[key] = catalog.data[key].take();
        }
        if !catalog.merchant_pricing {
            let mut discounts = BTreeMap::new();
            let mut ids = Vec::new();
            for model in response["models"].as_array().into_iter().flatten() {
                if let (Some(id), Some(current)) = (model["id"].as_i64(), manager::recorded_public_discount(model)) {
                    discounts.insert(id, current);
                    // 规划开启时广场下发 base_global_discount；巡检只采集基础折扣，无法回放时段切换。
                    if model.get("base_global_discount").is_none() {
                        ids.push(id);
                    }
                }
            }
            if catalog.data["price_history_config"]["enabled"] == true {
                let (events, baselines) = history::load(&state.db.pool, &ids, &discounts, start, as_of).await?;
                response["history"] = json!(events);
                response["baselines"] = json!(baselines);
                response["history_enabled"] = json!(true);
            }
            response["current_discounts"] = json!(discounts);
        }
    }
    Ok(manager::private_json(response))
}
