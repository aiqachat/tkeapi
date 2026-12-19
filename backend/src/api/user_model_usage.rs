/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 管理端用户模型消费。历史天读 `usage_daily_stats`，今日读已完成的个人 `logs`。
//! 见 `.agents/notes/implemented/feature/2026-12-12-admin-user-model-usage.md`。

use std::collections::HashMap;

use axum::{
    extract::{Extension, Query, State},
    Json,
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::api::date_helper::{self, RealtimeSlice};
use crate::error::{AppError, AppResult};
use crate::AppState;

const USER_RANK_LIMIT: usize = 100;

#[derive(Debug, Deserialize)]
pub struct AdminModelUsageQuery {
    pub start_date: String,
    pub end_date: String,
    #[serde(default)]
    pub user_id: String,
}

#[derive(Debug, Deserialize)]
pub struct AdminUserSearchQuery {
    #[serde(default)]
    pub q: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct UserMeta {
    id: String,
    username: String,
    uid: String,
    remark: String,
}

#[derive(Debug, sqlx::FromRow)]
struct ModelAgg {
    model: String,
    requests: i64,
    tokens: i64,
    cost: f64,
    gift_cost: f64,
    voucher_cost: f64,
}

#[derive(Debug, sqlx::FromRow)]
struct UserAgg {
    user_id: String,
    requests: i64,
    tokens: i64,
    cost: f64,
    gift_cost: f64,
    voucher_cost: f64,
}

#[derive(Debug, sqlx::FromRow)]
struct DailyAgg {
    date: String,
    model: String,
    cost: f64,
}

#[derive(Debug, sqlx::FromRow)]
struct ModelLabelRow {
    name: String,
    model_id: String,
    original_id: String,
    model_id_alias: String,
}

#[derive(Default)]
struct Acc {
    requests: i64,
    tokens: i64,
    cost: f64,
    gift_cost: f64,
    voucher_cost: f64,
}

fn system_portion(cost: f64, gift: f64, voucher: f64) -> f64 {
    (cost - gift - voucher).max(0.0)
}

fn add_acc(acc: &mut Acc, requests: i64, tokens: i64, cost: f64, gift: f64, voucher: f64) {
    acc.requests += requests;
    acc.tokens += tokens;
    if cost.is_finite() {
        acc.cost += cost;
    }
    if gift.is_finite() {
        acc.gift_cost += gift;
    }
    if voucher.is_finite() {
        acc.voucher_cost += voucher;
    }
}

fn and_user(scoped: bool) -> &'static str {
    if scoped {
        " AND user_id = ?"
    } else {
        ""
    }
}

fn logs_filter(slice: &RealtimeSlice, scoped: bool) -> String {
    format!(
        "COALESCE(team_id, 0) = 0 AND is_completed = 1 AND {}{}",
        slice.sql_cond("created_at"),
        and_user(scoped)
    )
}

fn like_contains(q: &str) -> String {
    let mut out = String::from("%");
    for ch in q.chars() {
        if ch == '\\' || ch == '%' || ch == '_' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

async fn fetch_models(
    db: &crate::db::Database,
    sql: &str,
    dates: Option<(NaiveDate, NaiveDate)>,
    slice: Option<&RealtimeSlice>,
    date_label: Option<&str>,
    user_id: Option<&str>,
) -> AppResult<Vec<ModelAgg>> {
    let formatted = db.format_query(sql);
    let mut q = sqlx::query_as::<_, ModelAgg>(&formatted);
    if let Some(label) = date_label {
        q = q.bind(label);
    }
    if let Some((start, end)) = dates {
        q = q.bind(start).bind(end);
    }
    if let Some(slice) = slice {
        q = q.bind(&slice.start).bind(&slice.end);
    }
    let rows = if let Some(id) = user_id {
        q.bind(id).fetch_all(&db.pool).await?
    } else {
        q.fetch_all(&db.pool).await?
    };
    Ok(rows)
}

async fn fetch_users(
    db: &crate::db::Database,
    sql: &str,
    dates: Option<(NaiveDate, NaiveDate)>,
    slice: Option<&RealtimeSlice>,
) -> AppResult<Vec<UserAgg>> {
    let formatted = db.format_query(sql);
    let mut q = sqlx::query_as::<_, UserAgg>(&formatted);
    if let Some((start, end)) = dates {
        q = q.bind(start).bind(end);
    }
    if let Some(slice) = slice {
        q = q.bind(&slice.start).bind(&slice.end);
    }
    Ok(q.fetch_all(&db.pool).await?)
}

async fn fetch_daily(
    db: &crate::db::Database,
    sql: &str,
    dates: Option<(NaiveDate, NaiveDate)>,
    slice: Option<&RealtimeSlice>,
    date_label: Option<&str>,
    user_id: Option<&str>,
) -> AppResult<Vec<DailyAgg>> {
    let formatted = db.format_query(sql);
    let mut q = sqlx::query_as::<_, DailyAgg>(&formatted);
    if let Some(label) = date_label {
        q = q.bind(label);
    }
    if let Some((start, end)) = dates {
        q = q.bind(start).bind(end);
    }
    if let Some(slice) = slice {
        q = q.bind(&slice.start).bind(&slice.end);
    }
    let rows = if let Some(id) = user_id {
        q.bind(id).fetch_all(&db.pool).await?
    } else {
        q.fetch_all(&db.pool).await?
    };
    Ok(rows)
}

fn fold_models(map: &mut HashMap<String, Acc>, rows: Vec<ModelAgg>) {
    for row in rows {
        let acc = map.entry(row.model).or_default();
        add_acc(
            acc,
            row.requests,
            row.tokens,
            row.cost,
            row.gift_cost,
            row.voucher_cost,
        );
    }
}

fn fold_users(map: &mut HashMap<String, Acc>, rows: Vec<UserAgg>) {
    for row in rows {
        if row.user_id.is_empty() {
            continue;
        }
        let acc = map.entry(row.user_id).or_default();
        add_acc(
            acc,
            row.requests,
            row.tokens,
            row.cost,
            row.gift_cost,
            row.voucher_cost,
        );
    }
}

fn fold_daily(map: &mut HashMap<(String, String), f64>, rows: Vec<DailyAgg>) {
    for row in rows {
        if !row.cost.is_finite() {
            continue;
        }
        *map.entry((row.date, row.model)).or_insert(0.0) += row.cost;
    }
}

async fn collect_models(
    db: &crate::db::Database,
    plan: &date_helper::DailyStatsPlan,
    user_id: Option<&str>,
) -> AppResult<HashMap<String, Acc>> {
    let scoped = user_id.is_some();
    let mut map = HashMap::new();
    if plan.slices.has_history_days {
        if let (Some(start), Some(end)) = (plan.slices.hist_start_date, plan.slices.hist_end_date) {
            let sql = format!(
                "SELECT COALESCE(NULLIF(model, ''), '未知模型') AS model, \
                        CAST(COALESCE(SUM(total_requests), 0) AS BIGINT) AS requests, \
                        CAST(COALESCE(SUM(total_tokens), 0) AS BIGINT) AS tokens, \
                        COALESCE(SUM(total_cost), 0.0) AS cost, \
                        COALESCE(SUM(total_pre_deduct_gift), 0.0) AS gift_cost, \
                        COALESCE(SUM(COALESCE(total_pre_deduct_voucher, 0.0)), 0.0) AS voucher_cost \
                 FROM usage_daily_stats \
                 WHERE stat_date >= ? AND stat_date <= ?{user} \
                 GROUP BY 1",
                user = and_user(scoped)
            );
            fold_models(
                &mut map,
                fetch_models(db, &sql, Some((start, end)), None, None, user_id).await?,
            );
        }
    }
    for slice in plan.slices.realtime_slices() {
        let sql = format!(
            "SELECT COALESCE(NULLIF(model, ''), '未知模型') AS model, \
                    CAST(COUNT(*) AS BIGINT) AS requests, \
                    CAST(COALESCE(SUM(prompt_tokens + completion_tokens), 0) AS BIGINT) AS tokens, \
                    COALESCE(SUM(cost), 0.0) AS cost, \
                    COALESCE(SUM(pre_deduct_gift), 0.0) AS gift_cost, \
                    COALESCE(SUM(COALESCE(pre_deduct_voucher, 0.0) + COALESCE(coupon_deduct, 0.0)), 0.0) AS voucher_cost \
             FROM logs \
             WHERE {filter} \
             GROUP BY 1",
            filter = logs_filter(&slice, scoped)
        );
        fold_models(
            &mut map,
            fetch_models(db, &sql, None, Some(&slice), None, user_id).await?,
        );
    }
    Ok(map)
}

async fn collect_daily(
    db: &crate::db::Database,
    plan: &date_helper::DailyStatsPlan,
    user_id: Option<&str>,
) -> AppResult<HashMap<(String, String), f64>> {
    let scoped = user_id.is_some();
    let mut map = HashMap::new();
    if plan.slices.has_history_days {
        if let (Some(start), Some(end)) = (plan.slices.hist_start_date, plan.slices.hist_end_date) {
            let sql = format!(
                "SELECT stat_date::text AS date, \
                        COALESCE(NULLIF(model, ''), '未知模型') AS model, \
                        COALESCE(SUM(total_cost), 0.0) AS cost \
                 FROM usage_daily_stats \
                 WHERE stat_date >= ? AND stat_date <= ?{user} \
                 GROUP BY 1, 2",
                user = and_user(scoped)
            );
            fold_daily(
                &mut map,
                fetch_daily(db, &sql, Some((start, end)), None, None, user_id).await?,
            );
        }
    }
    if let Some((label, slice)) = &plan.slices.yesterday_fallback {
        let sql = format!(
            "SELECT ? AS date, \
                    COALESCE(NULLIF(model, ''), '未知模型') AS model, \
                    COALESCE(SUM(cost), 0.0) AS cost \
             FROM logs \
             WHERE {filter} \
             GROUP BY 2",
            filter = logs_filter(slice, scoped)
        );
        fold_daily(
            &mut map,
            fetch_daily(db, &sql, None, Some(slice), Some(label.as_str()), user_id).await?,
        );
    }
    if plan.slices.has_today {
        if let (Some(start), Some(end)) = (
            plan.slices.today_start_ts.clone(),
            plan.slices.today_end_ts.clone(),
        ) {
            let slice = RealtimeSlice {
                start,
                end,
                is_inclusive_end: true,
            };
            let today_label = plan.bounds.today.format("%Y-%m-%d").to_string();
            let sql = format!(
                "SELECT ? AS date, \
                        COALESCE(NULLIF(model, ''), '未知模型') AS model, \
                        COALESCE(SUM(cost), 0.0) AS cost \
                 FROM logs \
                 WHERE {filter} \
                 GROUP BY 2",
                filter = logs_filter(&slice, scoped)
            );
            fold_daily(
                &mut map,
                fetch_daily(
                    db,
                    &sql,
                    None,
                    Some(&slice),
                    Some(today_label.as_str()),
                    user_id,
                )
                .await?,
            );
        }
    }
    for slice in plan.slices.fragment_slices() {
        let bucket = date_helper::sql_date_bucket("created_at", plan.tz);
        let sql = format!(
            "SELECT {bucket} AS date, \
                    COALESCE(NULLIF(model, ''), '未知模型') AS model, \
                    COALESCE(SUM(cost), 0.0) AS cost \
             FROM logs \
             WHERE {filter} \
             GROUP BY 1, 2",
            filter = logs_filter(&slice, scoped)
        );
        fold_daily(
            &mut map,
            fetch_daily(db, &sql, None, Some(&slice), None, user_id).await?,
        );
    }
    Ok(map)
}

async fn collect_users(
    db: &crate::db::Database,
    plan: &date_helper::DailyStatsPlan,
) -> AppResult<HashMap<String, Acc>> {
    let mut map = HashMap::new();
    if plan.slices.has_history_days {
        if let (Some(start), Some(end)) = (plan.slices.hist_start_date, plan.slices.hist_end_date) {
            let sql = "SELECT user_id, \
                              CAST(COALESCE(SUM(total_requests), 0) AS BIGINT) AS requests, \
                              CAST(COALESCE(SUM(total_tokens), 0) AS BIGINT) AS tokens, \
                              COALESCE(SUM(total_cost), 0.0) AS cost, \
                              COALESCE(SUM(total_pre_deduct_gift), 0.0) AS gift_cost, \
                              COALESCE(SUM(COALESCE(total_pre_deduct_voucher, 0.0)), 0.0) AS voucher_cost \
                       FROM usage_daily_stats \
                       WHERE stat_date >= ? AND stat_date <= ? \
                       GROUP BY user_id";
            fold_users(
                &mut map,
                fetch_users(db, sql, Some((start, end)), None).await?,
            );
        }
    }
    for slice in plan.slices.realtime_slices() {
        let sql = format!(
            "SELECT user_id, \
                    CAST(COUNT(*) AS BIGINT) AS requests, \
                    CAST(COALESCE(SUM(prompt_tokens + completion_tokens), 0) AS BIGINT) AS tokens, \
                    COALESCE(SUM(cost), 0.0) AS cost, \
                    COALESCE(SUM(pre_deduct_gift), 0.0) AS gift_cost, \
                    COALESCE(SUM(COALESCE(pre_deduct_voucher, 0.0) + COALESCE(coupon_deduct, 0.0)), 0.0) AS voucher_cost \
             FROM logs \
             WHERE {filter} \
             GROUP BY user_id",
            filter = logs_filter(&slice, false)
        );
        fold_users(&mut map, fetch_users(db, &sql, None, Some(&slice)).await?);
    }
    Ok(map)
}

fn rank_users(map: HashMap<String, Acc>) -> (Vec<(String, Acc)>, usize) {
    let count = map.len();
    let mut rows: Vec<(String, Acc)> = map.into_iter().collect();
    rows.sort_by(|a, b| {
        b.1.cost
            .partial_cmp(&a.1.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.1.requests.cmp(&a.1.requests))
            .then(a.0.cmp(&b.0))
    });
    rows.truncate(USER_RANK_LIMIT);
    (rows, count)
}

async fn load_focus(db: &crate::db::Database, user_id: &str) -> AppResult<Option<UserMeta>> {
    if user_id.is_empty() {
        return Ok(None);
    }
    if user_id.chars().count() > 64 {
        return Err(AppError::NotFound("用户不存在".into()));
    }
    let sql = db.format_query(
        "SELECT id, \
                COALESCE(username, '') AS username, \
                COALESCE(uid, '') AS uid, \
                COALESCE(NULLIF(btrim(COALESCE(admin_remark, '')), ''), NULLIF(btrim(COALESCE(remark, '')), ''), '') AS remark \
         FROM users WHERE id = ?",
    );
    let row = sqlx::query_as::<_, UserMeta>(&sql)
        .bind(user_id)
        .fetch_optional(&db.pool)
        .await?;
    match row {
        Some(user) => Ok(Some(user)),
        None => Err(AppError::NotFound("用户不存在".into())),
    }
}

async fn load_user_meta(
    db: &crate::db::Database,
    ids: &[String],
) -> AppResult<HashMap<String, UserMeta>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let sql = db.format_query(
        "SELECT id, \
                COALESCE(username, '') AS username, \
                COALESCE(uid, '') AS uid, \
                COALESCE(NULLIF(btrim(COALESCE(admin_remark, '')), ''), NULLIF(btrim(COALESCE(remark, '')), ''), '') AS remark \
         FROM users WHERE id = ANY(?)",
    );
    let rows = sqlx::query_as::<_, UserMeta>(&sql)
        .bind(ids.to_vec())
        .fetch_all(&db.pool)
        .await?;
    Ok(rows.into_iter().map(|row| (row.id.clone(), row)).collect())
}

fn remember_model_label(
    map: &mut HashMap<String, (String, String)>,
    key: &str,
    name: &str,
    model_id: &str,
) {
    let key = key.trim();
    if key.is_empty() || map.contains_key(key) {
        return;
    }
    let id = if model_id.trim().is_empty() {
        key.to_string()
    } else {
        model_id.trim().to_string()
    };
    let label = if name.trim().is_empty() {
        id.clone()
    } else {
        name.trim().to_string()
    };
    map.insert(key.to_string(), (label, id));
}

async fn attach_model_labels(db: &crate::db::Database, models: &mut [Value]) -> AppResult<()> {
    if models.is_empty() {
        return Ok(());
    }
    let sql = db.format_query(
        "SELECT name, \
                model_id, \
                COALESCE(original_id, '') AS original_id, \
                COALESCE(model_id_alias, '') AS model_id_alias \
         FROM models \
         ORDER BY is_listed DESC, is_active DESC, id ASC",
    );
    let catalog = sqlx::query_as::<_, ModelLabelRow>(&sql)
        .fetch_all(&db.pool)
        .await?;
    let mut labels = HashMap::new();
    for row in &catalog {
        remember_model_label(&mut labels, &row.model_id, &row.name, &row.model_id);
        remember_model_label(&mut labels, &row.original_id, &row.name, &row.model_id);
        remember_model_label(&mut labels, &row.model_id_alias, &row.name, &row.model_id);
    }
    for row in models.iter_mut() {
        let key = row
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let (name, id) = labels
            .get(&key)
            .cloned()
            .unwrap_or_else(|| (key.clone(), key.clone()));
        if let Some(obj) = row.as_object_mut() {
            obj.insert("model_name".to_string(), Value::String(name));
            obj.insert("model_id".to_string(), Value::String(id));
        }
    }
    Ok(())
}

fn acc_json(acc: &Acc) -> Value {
    json!({
        "requests": acc.requests,
        "tokens": acc.tokens,
        "cost": acc.cost,
        "system_cost": system_portion(acc.cost, acc.gift_cost, acc.voucher_cost),
        "gift_cost": acc.gift_cost,
        "voucher_cost": acc.voucher_cost,
    })
}

pub async fn get_admin_model_usage(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
    Query(params): Query<AdminModelUsageQuery>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_view(
        &state,
        &claims,
        "users.analytics",
        "无用户数据分析查看权限",
    )
    .await?;

    let user_id = params.user_id.trim().to_string();
    let scope = if user_id.is_empty() {
        None
    } else {
        Some(user_id.as_str())
    };
    let db = &state.db;
    let focus = load_focus(db, &user_id).await?;
    let plan = date_helper::plan_daily_stats_slices(
        db,
        Some(params.start_date.trim()),
        Some(params.end_date.trim()),
    )
    .await;

    let (models, daily, users) = tokio::try_join!(
        collect_models(db, &plan, scope),
        collect_daily(db, &plan, scope),
        collect_users(db, &plan),
    )?;

    let mut total = Acc::default();
    let mut model_rows: Vec<(String, Acc)> = models.into_iter().collect();
    for (_, acc) in &model_rows {
        add_acc(
            &mut total,
            acc.requests,
            acc.tokens,
            acc.cost,
            acc.gift_cost,
            acc.voucher_cost,
        );
    }
    model_rows.sort_by(|a, b| {
        b.1.cost
            .partial_cmp(&a.1.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.1.requests.cmp(&a.1.requests))
            .then(a.0.cmp(&b.0))
    });
    let mut models_json: Vec<Value> = model_rows
        .iter()
        .map(|(model, acc)| {
            let mut row = acc_json(acc);
            if let Some(obj) = row.as_object_mut() {
                obj.insert("model".to_string(), Value::String(model.clone()));
            }
            row
        })
        .collect();
    attach_model_labels(db, &mut models_json).await?;

    let (ranked, user_count) = rank_users(users);
    let ids: Vec<String> = ranked.iter().map(|(id, _)| id.clone()).collect();
    let metas = load_user_meta(db, &ids).await?;
    let users_json: Vec<Value> = ranked
        .iter()
        .map(|(id, acc)| {
            let meta = metas.get(id);
            let mut row = acc_json(acc);
            if let Some(obj) = row.as_object_mut() {
                obj.insert("user_id".to_string(), Value::String(id.clone()));
                obj.insert(
                    "username".to_string(),
                    Value::String(meta.map(|m| m.username.clone()).unwrap_or_default()),
                );
                obj.insert(
                    "uid".to_string(),
                    Value::String(meta.map(|m| m.uid.clone()).unwrap_or_default()),
                );
                obj.insert(
                    "remark".to_string(),
                    Value::String(meta.map(|m| m.remark.clone()).unwrap_or_default()),
                );
            }
            row
        })
        .collect();

    let mut daily_rows: Vec<((String, String), f64)> = daily.into_iter().collect();
    daily_rows.sort_by(|a, b| a.0 .0.cmp(&b.0 .0).then(a.0 .1.cmp(&b.0 .1)));
    let daily_json: Vec<Value> = daily_rows
        .iter()
        .map(|((date, model), cost)| {
            json!({
                "date": date,
                "model": model,
                "cost": cost,
            })
        })
        .collect();

    let mut payload = json!({
        "total_cost": total.cost,
        "total_requests": total.requests,
        "total_tokens": total.tokens,
        "total_system_cost": system_portion(total.cost, total.gift_cost, total.voucher_cost),
        "total_gift_cost": total.gift_cost,
        "total_voucher_cost": total.voucher_cost,
        "user_count": user_count,
        "models": models_json,
        "users": users_json,
        "details": [],
        "details_truncated": false,
        "daily": daily_json,
    });
    if let Some(user) = focus {
        payload["focus_user"] = json!({
            "id": user.id,
            "username": user.username,
            "uid": user.uid,
            "remark": user.remark,
        });
    }
    Ok(Json(payload))
}

pub async fn search_admin_users(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
    Query(params): Query<AdminUserSearchQuery>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_view(
        &state,
        &claims,
        "users.analytics",
        "无用户数据分析查看权限",
    )
    .await?;
    let q = params.q.trim();
    if q.is_empty() || q.chars().count() > 64 {
        return Ok(Json(json!({ "users": [] })));
    }
    let pattern = like_contains(q);
    let sql = state.db.format_query(
        "SELECT u.id, \
                COALESCE(u.username, '') AS username, \
                COALESCE(u.uid, '') AS uid, \
                COALESCE(NULLIF(btrim(COALESCE(u.admin_remark, '')), ''), NULLIF(btrim(COALESCE(u.remark, '')), ''), '') AS remark \
         FROM users u \
         WHERE u.username ILIKE ? ESCAPE '\\' \
            OR u.uid ILIKE ? ESCAPE '\\' \
            OR COALESCE(u.admin_remark, '') ILIKE ? ESCAPE '\\' \
            OR COALESCE(u.remark, '') ILIKE ? ESCAPE '\\' \
         ORDER BY u.updated_at DESC \
         LIMIT 10",
    );
    let rows = sqlx::query_as::<_, UserMeta>(&sql)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .fetch_all(&state.db.pool)
        .await?;
    let users: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "username": row.username,
                "uid": row.uid,
                "remark": row.remark,
            })
        })
        .collect();
    Ok(Json(json!({ "users": users })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acc(cost: f64, requests: i64) -> Acc {
        Acc {
            requests,
            tokens: 0,
            cost,
            gift_cost: 0.0,
            voucher_cost: 0.0,
        }
    }

    #[test]
    fn system_portion_never_goes_negative() {
        assert!((system_portion(1.7, 0.7, 2.0) - 0.0).abs() < 1e-9);
        assert!((system_portion(3.0, 1.0, 0.5) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn model_slices_merge_before_display() {
        let mut map = HashMap::new();
        fold_models(
            &mut map,
            vec![
                ModelAgg {
                    model: "gpt".into(),
                    requests: 2,
                    tokens: 10,
                    cost: 1.0,
                    gift_cost: 0.25,
                    voucher_cost: 0.0,
                },
                ModelAgg {
                    model: "gpt".into(),
                    requests: 1,
                    tokens: 4,
                    cost: 0.5,
                    gift_cost: 0.25,
                    voucher_cost: 0.0,
                },
            ],
        );
        let row = map.get("gpt").unwrap();
        assert_eq!(row.requests, 3);
        assert_eq!(row.tokens, 14);
        assert!((row.cost - 1.5).abs() < 1e-9);
        assert!((system_portion(row.cost, row.gift_cost, row.voucher_cost) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn user_rank_orders_by_spend_and_caps() {
        let mut map = HashMap::new();
        map.insert("b".into(), acc(2.0, 1));
        map.insert("a".into(), acc(9.0, 1));
        map.insert("c".into(), acc(2.0, 8));
        let (rows, count) = rank_users(map);
        assert_eq!(count, 3);
        assert_eq!(rows[0].0, "a");
        assert_eq!(rows[1].0, "c");
        assert_eq!(rows[2].0, "b");
    }

    #[test]
    fn like_contains_escapes_wildcards() {
        assert_eq!(like_contains("a_b%"), "%a\\_b\\%%");
    }
}
