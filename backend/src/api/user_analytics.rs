/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    extract::{Extension, Query, State},
    Json,
};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::api::date_helper;
use crate::error::{AppError, AppResult};
use crate::AppState;

const TOP_N: usize = 10;
const MODEL_CUSTOMERS_TOP_N: usize = 20;
const DAILY_REG_DAYS: i64 = 30;
const MONTHLY_REG_MONTHS: i32 = 12;

#[derive(Debug, Serialize, Clone, sqlx::FromRow)]
pub struct DateCount {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct RankItem {
    pub name: String,
    pub amount: f64,
    /// 用户排行的用户 ID。模型排行留空，不参与点击下钻。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_id: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct UserAnalyticsResponse {
    pub daily_registrations: Vec<DateCount>,
    /// 最近 30 个自然日，每天新进入欠费的用户数。
    pub daily_new_arrears: Vec<DateCount>,
    pub daily_consumption_rank: Vec<RankItem>,
    pub monthly_consumption_rank: Vec<RankItem>,
    pub monthly_recharge_rank: Vec<RankItem>,
    pub total_recharge_rank: Vec<RankItem>,
    pub model_consumption_rank: Vec<RankItem>,
    pub model_user_rank: Vec<RankItem>,
    pub referral_user_rank: Vec<RankItem>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct AmountRow {
    user_id: String,
    amount: f64,
}

#[derive(Debug, Clone)]
struct RankDraft {
    user_id: String,
    name: String,
    amount: f64,
}

#[derive(Debug, sqlx::FromRow)]
struct NameRow {
    id: String,
    name: String,
}

fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let idx = year * 12 + (month as i32 - 1) + delta;
    let y = idx.div_euclid(12);
    let m = idx.rem_euclid(12) as u32 + 1;
    (y, m)
}

fn day_keys(end: NaiveDate, n: i64) -> Vec<String> {
    let start = end - Duration::days(n - 1);
    (0..n)
        .map(|i| (start + Duration::days(i)).format("%Y-%m-%d").to_string())
        .collect()
}

#[derive(Debug, Deserialize)]
pub struct AnalyticsQuery {
    /// 月排行月份，格式 YYYY-MM。缺省或非法时用请求时区的本月。
    pub month: Option<String>,
    /// 注册统计范围：30d（默认）、current_month（当月）、monthly（按月）、60d、90d。
    pub reg_range: Option<String>,
    /// 模型消费排行统计范围：month（默认跟随所选月份）、today（今日）、30d（最近30天）、all（累计）。
    pub model_range: Option<String>,
    /// 模型使用人数排行统计范围：3d（默认最近3天）、today（今天）、7d（最近7天）、30d（最近30天）。
    pub model_user_range: Option<String>,
    /// 推荐人关联用户数排行统计范围：all（默认累计）、month（跟随所选月份）、30d（最近30天）、today（今日）。
    pub referral_range: Option<String>,
    /// 按需刷新范围：all（默认全量）、reg（仅每日注册）、month（仅月排行）、model（仅模型消费排行）、model_user（仅模型使用人数排行）、referral（仅推荐人排行）。
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReferralRange {
    All,
    Month,
    Days30,
    Today,
}

impl ReferralRange {
    fn from_query(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("month") => Self::Month,
            Some("30d") => Self::Days30,
            Some("today") => Self::Today,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelRange {
    Month,
    Today,
    Days30,
    All,
}

impl ModelRange {
    fn from_query(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("today") => Self::Today,
            Some("30d") => Self::Days30,
            Some("all") => Self::All,
            _ => Self::Month,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelUserRange {
    Days3,
    Today,
    Days7,
    Days30,
}

impl ModelUserRange {
    fn from_query(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("today") => Self::Today,
            Some("7d") => Self::Days7,
            Some("30d") => Self::Days30,
            _ => Self::Days3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RegRange {
    Days30,
    CurrentMonth,
    Monthly,
    Days60,
    Days90,
}

impl RegRange {
    fn from_query(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("current_month") => Self::CurrentMonth,
            Some("monthly") => Self::Monthly,
            Some("60d") => Self::Days60,
            Some("90d") => Self::Days90,
            _ => Self::Days30,
        }
    }
}

fn resolve_reg_window(
    range: RegRange,
    today: NaiveDate,
) -> (Vec<String>, NaiveDate, NaiveDate, bool) {
    match range {
        RegRange::Days30 => {
            let keys = day_keys(today, DAILY_REG_DAYS);
            let start = NaiveDate::parse_from_str(&keys[0], "%Y-%m-%d").unwrap_or(today);
            (keys, start, today, false)
        }
        RegRange::Days60 => {
            let keys = day_keys(today, 60);
            let start = NaiveDate::parse_from_str(&keys[0], "%Y-%m-%d").unwrap_or(today);
            (keys, start, today, false)
        }
        RegRange::Days90 => {
            let keys = day_keys(today, 90);
            let start = NaiveDate::parse_from_str(&keys[0], "%Y-%m-%d").unwrap_or(today);
            (keys, start, today, false)
        }
        RegRange::CurrentMonth => {
            let (start, end) = month_range(today.year(), today.month(), today);
            let n = (end - start).num_days().max(0) + 1;
            let keys = day_keys(end, n);
            (keys, start, end, false)
        }
        RegRange::Monthly => {
            let keys = month_keys(today, MONTHLY_REG_MONTHS);
            let start =
                NaiveDate::parse_from_str(&format!("{}-01", keys[0]), "%Y-%m-%d").unwrap_or(today);
            (keys, start, today, true)
        }
    }
}

/// 月消费、月充值排行的闭区间。未来月份收回到本月，本月终点截到今天。
fn resolve_rank_month(raw: Option<&str>, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let current = month_range(today.year(), today.month(), today);
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return current;
    };
    let mut parts = raw.split('-');
    let year = parts.next().and_then(|s| s.parse::<i32>().ok());
    let month = parts.next().and_then(|s| s.parse::<u32>().ok());
    if parts.next().is_some() {
        return current;
    }
    let (Some(year), Some(month)) = (year, month) else {
        return current;
    };
    if !(1..=12).contains(&month) || !(2000..=2100).contains(&year) {
        return current;
    }
    let Some(start) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return current;
    };
    if start > today {
        return current;
    }
    month_range(year, month, today)
}

fn month_range(year: i32, month: u32, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let start = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(today);
    let (next_y, next_m) = shift_month(year, month, 1);
    let next = NaiveDate::from_ymd_opt(next_y, next_m, 1).unwrap_or(start);
    let end = (next - Duration::days(1)).min(today);
    (start, if end < start { start } else { end })
}

fn month_keys(today: NaiveDate, n: i32) -> Vec<String> {
    let (mut y, mut m) = shift_month(today.year(), today.month(), -(n - 1));
    let mut keys = Vec::with_capacity(n as usize);
    for _ in 0..n {
        keys.push(format!("{y:04}-{m:02}"));
        (y, m) = shift_month(y, m, 1);
    }
    keys
}

fn fill_counts(keys: &[String], rows: Vec<DateCount>) -> Vec<DateCount> {
    let map: HashMap<String, i64> = rows.into_iter().map(|r| (r.date, r.count)).collect();
    keys.iter()
        .map(|date| DateCount {
            date: date.clone(),
            count: map.get(date).copied().unwrap_or(0),
        })
        .collect()
}

/// 先按用户合并各段金额，再截取前 N。不能先截断再合并，否则跨日用户会被低估。
fn merge_amounts(parts: impl IntoIterator<Item = Vec<AmountRow>>) -> Vec<AmountRow> {
    let mut map: HashMap<String, f64> = HashMap::new();
    for part in parts {
        for row in part {
            if !row.amount.is_finite() || row.amount <= 0.0 {
                continue;
            }
            *map.entry(row.user_id).or_insert(0.0) += row.amount;
        }
    }
    let mut rows: Vec<AmountRow> = map
        .into_iter()
        .filter(|(_, amount)| *amount > 0.0)
        .map(|(user_id, amount)| AmountRow { user_id, amount })
        .collect();
    rows.sort_by(|a, b| {
        b.amount
            .partial_cmp(&a.amount)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.user_id.cmp(&b.user_id))
    });
    rows
}

fn top_amounts(rows: Vec<AmountRow>, limit: usize) -> Vec<AmountRow> {
    rows.into_iter().take(limit).collect()
}

fn label_ranks(rows: Vec<RankDraft>) -> Vec<RankItem> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for row in &rows {
        *counts.entry(row.name.clone()).or_insert(0) += 1;
    }
    rows.into_iter()
        .map(|row| {
            let dup = counts.get(&row.name).copied().unwrap_or(0) > 1;
            let name = if row.name.is_empty() {
                row.user_id.clone()
            } else if dup {
                let short: String = row.user_id.chars().take(8).collect();
                format!("{} ({})", row.name, short)
            } else {
                row.name
            };
            RankItem {
                name,
                amount: row.amount,
                user_id: row.user_id,
            }
        })
        .collect()
}

fn attach_names(rows: Vec<AmountRow>, names: &HashMap<String, String>) -> Vec<RankItem> {
    let drafts = rows
        .into_iter()
        .map(|row| {
            let name = names
                .get(&row.user_id)
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| row.user_id.clone());
            RankDraft {
                user_id: row.user_id,
                name,
                amount: row.amount,
            }
        })
        .collect();
    label_ranks(drafts)
}

/// 在线支付与系统钱包手动充值。赠送金、兑换、注册奖励不计入充值。
fn paid_recharge_where(alias: &str) -> String {
    let p = if alias.is_empty() {
        String::new()
    } else {
        format!("{alias}.")
    };
    format!(
        "{p}amount > 0 AND COALESCE({p}wallet_type, 'system') = 'system' AND {p}recharge_type NOT IN ('gift', 'registration', 'commission', 'redemption', 'redemption_refund', 'model_voucher', 'coupon_purchase', 'coupon_pack', 'coupon_subscription', 'ark_video_consume', 'ark_video_refund')"
    )
}

fn sql_month_bucket(ts_expr: &str, tz: chrono_tz::Tz) -> String {
    format!(
        "TO_CHAR({} AT TIME ZONE '{}', 'YYYY-MM')",
        ts_expr,
        date_helper::sql_safe_tz_name(tz)
    )
}

fn range_ts(
    start_day: NaiveDate,
    end_day_inclusive: NaiveDate,
    tz: chrono_tz::Tz,
) -> (String, String) {
    let start =
        date_helper::parse_timestamptz_bind(&start_day.format("%Y-%m-%d").to_string(), false, tz);
    let end = date_helper::parse_timestamptz_bind(
        &end_day_inclusive.format("%Y-%m-%d").to_string(),
        true,
        tz,
    );
    (start, end)
}

async fn query_counts(
    db: &crate::db::Database,
    bucket_sql: &str,
    start_ts: &str,
    end_ts: &str,
) -> AppResult<Vec<DateCount>> {
    let sql = format!(
        "SELECT {bucket_sql} AS date, CAST(COUNT(*) AS BIGINT) AS count \
         FROM users \
         WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz \
         GROUP BY 1"
    );
    let rows = sqlx::query_as::<_, DateCount>(&db.format_query(&sql))
        .bind(start_ts)
        .bind(end_ts)
        .fetch_all(&db.pool)
        .await?;
    Ok(rows)
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct ArrearsDeltaRow {
    user_id: String,
    day: String,
    cash_delta: f64,
    credit_delta: f64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct WalletSnap {
    id: String,
    balance: f64,
    credit_limit: f64,
}

/// 加载窗口内新增欠费计算所需的候选用户快照与每日现金/信控变动流水。
/// 历史自然日（`< today`）读取 `usage_daily_stats` 预聚合表，今日实时段读取 `logs` 热表，
/// 并先筛出「当前已欠费」或「窗口内正向入账后脱欠」的候选用户，彻底消除 30 天 `logs` 大表扫描。
async fn load_new_arrears_inputs(
    db: &crate::db::Database,
    day_bucket: &str,
    day_start: NaiveDate,
    today: NaiveDate,
    start_ts: &str,
    today_start_ts: &str,
    end_ts: &str,
) -> AppResult<(HashMap<String, (f64, f64)>, Vec<ArrearsDeltaRow>)> {
    let rech_sql = format!(
        "SELECT user_id, {day_bucket} AS day, \
            COALESCE(SUM(CASE WHEN COALESCE(wallet_type, 'system') = 'system' THEN amount ELSE 0.0 END), 0.0) AS cash_delta, \
            COALESCE(SUM(CASE WHEN wallet_type = 'credit' THEN amount ELSE 0.0 END), 0.0) AS credit_delta \
         FROM recharge_records \
         WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz \
           AND COALESCE(wallet_type, 'system') IN ('system', 'credit') \
         GROUP BY user_id, 2"
    );
    let arrears_users_sql =
        "SELECT id, COALESCE(balance, 0.0) AS balance, COALESCE(credit_limit, 0.0) AS credit_limit \
         FROM users \
         WHERE COALESCE(balance, 0.0) + COALESCE(credit_limit, 0.0) < -0.000001";

    let f_rech = db.format_query(&rech_sql);
    let f_arrears = db.format_query(arrears_users_sql);

    let (rech_rows, arrears_snaps_vec) = tokio::try_join!(
        sqlx::query_as::<_, ArrearsDeltaRow>(&f_rech)
            .bind(start_ts)
            .bind(end_ts)
            .fetch_all(&db.pool),
        sqlx::query_as::<_, WalletSnap>(&f_arrears).fetch_all(&db.pool),
    )?;

    let mut snaps: HashMap<String, (f64, f64)> = arrears_snaps_vec
        .into_iter()
        .map(|r| (r.id, (r.balance, r.credit_limit)))
        .collect();

    let mut pos_inflow: HashMap<String, f64> = HashMap::new();
    for row in &rech_rows {
        let net = row.cash_delta + row.credit_delta;
        if net.is_finite() && net > 0.0 {
            *pos_inflow.entry(row.user_id.clone()).or_insert(0.0) += net;
        }
    }

    let need_snap_ids: Vec<String> = pos_inflow
        .keys()
        .filter(|uid| !snaps.contains_key(*uid))
        .cloned()
        .collect();
    if !need_snap_ids.is_empty() {
        let extra = load_wallet_snaps(db, &need_snap_ids).await?;
        for (uid, (bal, cred)) in extra {
            let inflow = pos_inflow.get(&uid).copied().unwrap_or(0.0);
            if crate::money::is_cash_in_arrears(bal - inflow, cred) {
                snaps.insert(uid, (bal, cred));
            }
        }
    }

    if snaps.is_empty() {
        return Ok((snaps, Vec::new()));
    }

    let candidate_ids: Vec<String> = snaps.keys().cloned().collect();
    let hist_sql = "SELECT user_id, TO_CHAR(stat_date, 'YYYY-MM-DD') AS day, \
            -GREATEST( \
               COALESCE(SUM(total_cost), 0.0) \
               - LEAST( \
                  GREATEST(COALESCE(SUM(total_cost), 0.0), 0.0), \
                  GREATEST(COALESCE(SUM(total_pre_deduct_gift), 0.0), 0.0) \
               ) \
               - GREATEST(COALESCE(SUM(total_pre_deduct_voucher), 0.0), 0.0), \
               0.0 \
            ) AS cash_delta, \
            0.0::float8 AS credit_delta \
         FROM usage_daily_stats \
         WHERE user_id = ANY(?) \
           AND stat_date >= ? AND stat_date < ? \
         GROUP BY user_id, stat_date";
    let today_log_sql = format!(
        "SELECT user_id, {day_bucket} AS day, \
            -COALESCE(SUM(GREATEST( \
               cost \
               - LEAST( \
                  GREATEST(COALESCE(cost, 0.0), 0.0), \
                  GREATEST(COALESCE(pre_deduct_gift, 0.0), 0.0) \
               ) \
               - GREATEST(COALESCE(coupon_deduct, 0.0), 0.0) \
               - GREATEST(COALESCE(pre_deduct_voucher, 0.0), 0.0), \
               0.0 \
            )), 0.0) AS cash_delta, \
            0.0::float8 AS credit_delta \
         FROM logs \
         WHERE user_id = ANY(?) \
           AND COALESCE(team_id, 0) = 0 \
           AND created_at >= ?::timestamptz AND created_at < ?::timestamptz \
           AND cost > 0 \
           AND (status_code = 0 OR (status_code >= 200 AND status_code < 400)) \
         GROUP BY user_id, 2"
    );

    let f_hist = db.format_query(hist_sql);
    let f_today_log = db.format_query(&today_log_sql);

    let (hist_rows, today_log_rows) = tokio::try_join!(
        sqlx::query_as::<_, ArrearsDeltaRow>(&f_hist)
            .bind(&candidate_ids)
            .bind(day_start)
            .bind(today)
            .fetch_all(&db.pool),
        sqlx::query_as::<_, ArrearsDeltaRow>(&f_today_log)
            .bind(&candidate_ids)
            .bind(today_start_ts)
            .bind(end_ts)
            .fetch_all(&db.pool),
    )?;

    let mut deltas: Vec<ArrearsDeltaRow> = rech_rows
        .into_iter()
        .filter(|r| snaps.contains_key(&r.user_id))
        .collect();
    deltas.extend(hist_rows);
    deltas.extend(today_log_rows);

    Ok((snaps, deltas))
}

async fn query_new_arrears(
    db: &crate::db::Database,
    days: &[String],
    day_bucket: &str,
    day_start: NaiveDate,
    today: NaiveDate,
    start_ts: &str,
    today_start_ts: &str,
    end_ts: &str,
) -> AppResult<Vec<DateCount>> {
    let (snaps, deltas) = load_new_arrears_inputs(
        db,
        day_bucket,
        day_start,
        today,
        start_ts,
        today_start_ts,
        end_ts,
    )
    .await?;
    Ok(tally_new_arrears(days, &snaps, &deltas))
}

async fn load_wallet_snaps(
    db: &crate::db::Database,
    ids: &[String],
) -> AppResult<HashMap<String, (f64, f64)>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, WalletSnap>(&db.format_query(
        "SELECT id, COALESCE(balance, 0.0) AS balance, COALESCE(credit_limit, 0.0) AS credit_limit \
         FROM users WHERE id = ANY(?)",
    ))
    .bind(ids.to_vec())
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.id, (row.balance, row.credit_limit)))
        .collect())
}

#[derive(Debug, Clone)]
struct ArrearsCrossingEntry {
    user_id: String,
    day_end_balance: f64,
    day_end_credit_limit: f64,
    day_end_arrears: f64,
    current_balance: f64,
    current_credit_limit: f64,
    current_arrears: f64,
    still_in_arrears: bool,
}

fn cash_arrears_amount(balance: f64, credit_limit: f64) -> f64 {
    if crate::money::is_cash_in_arrears(balance, credit_limit) {
        crate::money::round_money(-(balance + credit_limit)).max(0.0)
    } else {
        0.0
    }
}

/// 按自然日收集每个日终「由未欠费转入欠费」的用户及当日/当前欠费快照。
/// 欠费口径与 `money::is_cash_in_arrears` 相同：现金余额 + 信控 < 0。
/// 前一日结束未欠费、当日结束已欠费，计入当日；当天中间欠费、日终已结清的不计。
fn collect_new_arrears_events(
    days: &[String],
    snaps: &HashMap<String, (f64, f64)>,
    deltas: &[ArrearsDeltaRow],
) -> Vec<Vec<ArrearsCrossingEntry>> {
    let day_index: HashMap<&str, usize> = days
        .iter()
        .enumerate()
        .map(|(i, day)| (day.as_str(), i))
        .collect();
    let mut by_user: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    for row in deltas {
        let Some(&idx) = day_index.get(row.day.as_str()) else {
            continue;
        };
        let cash = if row.cash_delta.is_finite() {
            row.cash_delta
        } else {
            0.0
        };
        let credit = if row.credit_delta.is_finite() {
            row.credit_delta
        } else {
            0.0
        };
        let slots = by_user
            .entry(row.user_id.clone())
            .or_insert_with(|| vec![(0.0, 0.0); days.len()]);
        slots[idx].0 += cash;
        slots[idx].1 += credit;
    }

    let mut per_day: Vec<Vec<ArrearsCrossingEntry>> = vec![Vec::new(); days.len()];
    for (user_id, slots) in &by_user {
        let Some(&(current_balance, current_credit)) = snaps.get(user_id) else {
            continue;
        };
        let (sum_cash, sum_credit) = slots
            .iter()
            .fold((0.0, 0.0), |acc, slot| (acc.0 + slot.0, acc.1 + slot.1));
        let mut balance = current_balance - sum_cash;
        let mut credit = current_credit - sum_credit;
        let mut prev = crate::money::is_cash_in_arrears(balance, credit);
        let still_in_arrears = crate::money::is_cash_in_arrears(current_balance, current_credit);
        let current_arrears = cash_arrears_amount(current_balance, current_credit);
        for (i, (cash, credit_delta)) in slots.iter().enumerate() {
            balance += cash;
            credit += credit_delta;
            let now = crate::money::is_cash_in_arrears(balance, credit);
            if now && !prev {
                per_day[i].push(ArrearsCrossingEntry {
                    user_id: user_id.clone(),
                    day_end_balance: crate::money::round_money(balance),
                    day_end_credit_limit: crate::money::round_money(credit),
                    day_end_arrears: cash_arrears_amount(balance, credit),
                    current_balance: crate::money::round_money(current_balance),
                    current_credit_limit: crate::money::round_money(current_credit),
                    current_arrears,
                    still_in_arrears,
                });
            }
            prev = now;
        }
    }

    per_day
}

/// 每个自然日结束时新进入欠费的人数（复用 `collect_new_arrears_events` 单一事实来源）。
fn tally_new_arrears(
    days: &[String],
    snaps: &HashMap<String, (f64, f64)>,
    deltas: &[ArrearsDeltaRow],
) -> Vec<DateCount> {
    let events = collect_new_arrears_events(days, snaps, deltas);
    days.iter()
        .zip(events)
        .map(|(date, entries)| DateCount {
            date: date.clone(),
            count: entries.len() as i64,
        })
        .collect()
}

async fn query_recharge_rank(
    db: &crate::db::Database,
    start_ts: Option<&str>,
    end_ts: Option<&str>,
) -> AppResult<Vec<AmountRow>> {
    let pred = paid_recharge_where("r");
    let mut sql = format!(
        "SELECT r.user_id, COALESCE(SUM(r.amount), 0.0) AS amount \
         FROM recharge_records r \
         WHERE {pred}"
    );
    if start_ts.is_some() {
        sql.push_str(" AND r.created_at >= ?::timestamptz");
    }
    if end_ts.is_some() {
        sql.push_str(" AND r.created_at < ?::timestamptz");
    }
    sql.push_str(&format!(
        " GROUP BY r.user_id HAVING COALESCE(SUM(r.amount), 0.0) > 0 ORDER BY amount DESC LIMIT {TOP_N}"
    ));
    let f_sql = db.format_query(&sql);
    let mut q = sqlx::query_as::<_, AmountRow>(&f_sql);
    if let Some(start) = start_ts {
        q = q.bind(start);
    }
    if let Some(end) = end_ts {
        q = q.bind(end);
    }
    Ok(q.fetch_all(&db.pool).await?)
}

async fn query_today_consumption_rows(
    db: &crate::db::Database,
    today: NaiveDate,
    tz: chrono_tz::Tz,
) -> AppResult<Vec<AmountRow>> {
    let (start_ts, end_ts) = range_ts(today, today, tz);
    let sql = "SELECT user_id, COALESCE(SUM(cost), 0.0) AS amount \
               FROM logs \
               WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz \
                 AND cost > 0 \
               GROUP BY user_id";
    let rows = sqlx::query_as::<_, AmountRow>(&db.format_query(sql))
        .bind(start_ts)
        .bind(end_ts)
        .fetch_all(&db.pool)
        .await?;
    Ok(rows)
}

/// 历史自然日消费汇总（不含今日），配合 `today_rows` 复用避免重复扫今日 `logs`。
async fn query_history_consumption_rows(
    db: &crate::db::Database,
    start_day: NaiveDate,
    end_day: NaiveDate,
) -> AppResult<(Vec<Vec<AmountRow>>, bool)> {
    let slices = date_helper::plan_daily_stats_slices(
        db,
        Some(&start_day.format("%Y-%m-%d").to_string()),
        Some(&end_day.format("%Y-%m-%d").to_string()),
    )
    .await
    .slices;
    let has_today = slices.has_today;
    let hist_slices = slices.excluding_today();
    let mut parts: Vec<Vec<AmountRow>> = Vec::new();
    if let (true, Some(start), Some(end)) = (
        hist_slices.has_history_days,
        hist_slices.hist_start_date,
        hist_slices.hist_end_date,
    ) {
        let sql = format!(
            "SELECT user_id, COALESCE(SUM(total_cost), 0.0) AS amount \
             FROM usage_daily_stats WHERE {} GROUP BY user_id",
            hist_slices.history_cond("stat_date")
        );
        let rows = sqlx::query_as::<_, AmountRow>(&db.format_query(&sql))
            .bind(start)
            .bind(end)
            .fetch_all(&db.pool)
            .await?;
        parts.push(rows);
    }
    for slice in hist_slices.realtime_slices() {
        let sql = format!(
            "SELECT user_id, COALESCE(SUM(cost), 0.0) AS amount \
             FROM logs WHERE {} AND cost > 0 GROUP BY user_id",
            slice.sql_cond("created_at")
        );
        let rows = sqlx::query_as::<_, AmountRow>(&db.format_query(&sql))
            .bind(&slice.start)
            .bind(&slice.end)
            .fetch_all(&db.pool)
            .await?;
        parts.push(rows);
    }
    Ok((parts, has_today))
}

async fn query_today_model_rows(
    db: &crate::db::Database,
    today: NaiveDate,
    tz: chrono_tz::Tz,
) -> AppResult<Vec<AmountRow>> {
    let (start_ts, end_ts) = range_ts(today, today, tz);
    let sql = "SELECT BTRIM(model) AS user_id, COALESCE(SUM(cost), 0.0) AS amount \
               FROM logs \
               WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz \
                 AND cost > 0 AND BTRIM(model) <> '' \
               GROUP BY BTRIM(model)";
    let rows = sqlx::query_as::<_, AmountRow>(&db.format_query(sql))
        .bind(start_ts)
        .bind(end_ts)
        .fetch_all(&db.pool)
        .await?;
    Ok(rows)
}

async fn query_history_model_rows(
    db: &crate::db::Database,
    start_day: NaiveDate,
    end_day: NaiveDate,
) -> AppResult<(Vec<Vec<AmountRow>>, bool)> {
    let slices = date_helper::plan_daily_stats_slices(
        db,
        Some(&start_day.format("%Y-%m-%d").to_string()),
        Some(&end_day.format("%Y-%m-%d").to_string()),
    )
    .await
    .slices;
    let has_today = slices.has_today;
    let hist_slices = slices.excluding_today();
    let mut parts: Vec<Vec<AmountRow>> = Vec::new();
    if let (true, Some(start), Some(end)) = (
        hist_slices.has_history_days,
        hist_slices.hist_start_date,
        hist_slices.hist_end_date,
    ) {
        let sql = format!(
            "SELECT BTRIM(model) AS user_id, COALESCE(SUM(total_cost), 0.0) AS amount \
             FROM usage_daily_stats \
             WHERE {} AND total_cost > 0 AND BTRIM(model) <> '' \
             GROUP BY BTRIM(model)",
            hist_slices.history_cond("stat_date")
        );
        let rows = sqlx::query_as::<_, AmountRow>(&db.format_query(&sql))
            .bind(start)
            .bind(end)
            .fetch_all(&db.pool)
            .await?;
        parts.push(rows);
    }
    for slice in hist_slices.realtime_slices() {
        let sql = format!(
            "SELECT BTRIM(model) AS user_id, COALESCE(SUM(cost), 0.0) AS amount \
             FROM logs \
             WHERE {} AND cost > 0 AND BTRIM(model) <> '' \
             GROUP BY BTRIM(model)",
            slice.sql_cond("created_at")
        );
        let rows = sqlx::query_as::<_, AmountRow>(&db.format_query(&sql))
            .bind(&slice.start)
            .bind(&slice.end)
            .fetch_all(&db.pool)
            .await?;
        parts.push(rows);
    }
    Ok((parts, has_today))
}

async fn query_all_history_model_rows(
    db: &crate::db::Database,
    today: NaiveDate,
) -> AppResult<Vec<AmountRow>> {
    let sql = "SELECT BTRIM(model) AS user_id, COALESCE(SUM(total_cost), 0.0) AS amount \
               FROM usage_daily_stats \
               WHERE stat_date < ? AND total_cost > 0 AND BTRIM(model) <> '' \
               GROUP BY BTRIM(model)";
    let rows = sqlx::query_as::<_, AmountRow>(&db.format_query(sql))
        .bind(today)
        .fetch_all(&db.pool)
        .await?;
    Ok(rows)
}

async fn query_model_consumption_rank(
    db: &crate::db::Database,
    range: ModelRange,
    today: NaiveDate,
    day_start: NaiveDate,
    rank_start: NaiveDate,
    rank_end: NaiveDate,
    tz: chrono_tz::Tz,
) -> AppResult<Vec<RankItem>> {
    let parts = match range {
        ModelRange::Today => vec![query_today_model_rows(db, today, tz).await?],
        ModelRange::Month => {
            let (mut parts, has_today) =
                query_history_model_rows(db, rank_start, rank_end).await?;
            if has_today {
                parts.push(query_today_model_rows(db, today, tz).await?);
            }
            parts
        }
        ModelRange::Days30 => {
            let (mut parts, has_today) = query_history_model_rows(db, day_start, today).await?;
            if has_today {
                parts.push(query_today_model_rows(db, today, tz).await?);
            }
            parts
        }
        ModelRange::All => {
            let (hist, today_rows) = tokio::try_join!(
                query_all_history_model_rows(db, today),
                query_today_model_rows(db, today, tz),
            )?;
            vec![hist, today_rows]
        }
    };
    Ok(top_amounts(merge_amounts(parts), TOP_N)
        .into_iter()
        .map(|row| RankItem {
            name: row.user_id,
            amount: row.amount,
            user_id: String::new(),
        })
        .collect())
}

async fn query_model_user_rank(
    db: &crate::db::Database,
    range: ModelUserRange,
    today: NaiveDate,
    today_start_ts: &str,
    today_end_ts: &str,
) -> AppResult<Vec<RankItem>> {
    let rows = match range {
        ModelUserRange::Today => {
            let sql = format!(
                "SELECT BTRIM(model) AS user_id, \
                        CAST(COUNT(DISTINCT BTRIM(user_id)) AS DOUBLE PRECISION) AS amount \
                 FROM logs \
                 WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz \
                   AND BTRIM(model) <> '' AND BTRIM(user_id) <> '' \
                 GROUP BY BTRIM(model) \
                 HAVING COUNT(DISTINCT BTRIM(user_id)) > 0 \
                 ORDER BY amount DESC, user_id ASC \
                 LIMIT {TOP_N}"
            );
            sqlx::query_as::<_, AmountRow>(&db.format_query(&sql))
                .bind(today_start_ts)
                .bind(today_end_ts)
                .fetch_all(&db.pool)
                .await?
        }
        ModelUserRange::Days3 | ModelUserRange::Days7 | ModelUserRange::Days30 => {
            let days = match range {
                ModelUserRange::Days3 => 3,
                ModelUserRange::Days7 => 7,
                ModelUserRange::Days30 => 30,
                ModelUserRange::Today => 1,
            };
            let hist_start = today - Duration::days(days - 1);
            let sql = format!(
                "SELECT model_id AS user_id, \
                        CAST(COUNT(DISTINCT uid) AS DOUBLE PRECISION) AS amount \
                 FROM ( \
                     SELECT BTRIM(model) AS model_id, BTRIM(user_id) AS uid \
                     FROM usage_daily_stats \
                     WHERE stat_date >= ? AND stat_date < ? \
                       AND total_requests > 0 \
                       AND BTRIM(model) <> '' AND BTRIM(user_id) <> '' \
                     UNION ALL \
                     SELECT BTRIM(model) AS model_id, BTRIM(user_id) AS uid \
                     FROM logs \
                     WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz \
                       AND BTRIM(model) <> '' AND BTRIM(user_id) <> '' \
                 ) u \
                 GROUP BY model_id \
                 HAVING COUNT(DISTINCT uid) > 0 \
                 ORDER BY amount DESC, user_id ASC \
                 LIMIT {TOP_N}"
            );
            sqlx::query_as::<_, AmountRow>(&db.format_query(&sql))
                .bind(hist_start)
                .bind(today)
                .bind(today_start_ts)
                .bind(today_end_ts)
                .fetch_all(&db.pool)
                .await?
        }
    };
    Ok(rows
        .into_iter()
        .map(|row| RankItem {
            name: row.user_id,
            amount: row.amount,
            user_id: String::new(),
        })
        .collect())
}

async fn query_referral_user_rank(
    db: &crate::db::Database,
    range: ReferralRange,
    today_start_ts: &str,
    day_start_ts: &str,
    day_end_ts: &str,
    rank_start_ts: &str,
    rank_end_ts: &str,
) -> AppResult<Vec<AmountRow>> {
    let bounds: Option<(&str, &str)> = match range {
        ReferralRange::All => None,
        ReferralRange::Month => Some((rank_start_ts, rank_end_ts)),
        ReferralRange::Days30 => Some((day_start_ts, day_end_ts)),
        ReferralRange::Today => Some((today_start_ts, day_end_ts)),
    };
    let mut where_sql = String::from("referred_by IS NOT NULL AND BTRIM(referred_by) <> ''");
    if bounds.is_some() {
        where_sql.push_str(" AND created_at >= ?::timestamptz AND created_at < ?::timestamptz");
    }
    let sql = format!(
        "WITH raw_ref AS ( \
             SELECT BTRIM(referred_by) AS ref_key, CAST(COUNT(*) AS BIGINT) AS cnt \
             FROM users \
             WHERE {where_sql} \
             GROUP BY BTRIM(referred_by) \
         ) \
         SELECT COALESCE(inv.id, r.ref_key) AS user_id, \
                CAST(SUM(r.cnt) AS DOUBLE PRECISION) AS amount \
         FROM raw_ref r \
         LEFT JOIN users inv ON (inv.id = r.ref_key OR inv.uid = r.ref_key) \
         GROUP BY 1 \
         HAVING SUM(r.cnt) > 0 \
         ORDER BY amount DESC, user_id ASC \
         LIMIT {TOP_N}"
    );
    let f_sql = db.format_query(&sql);
    let mut q = sqlx::query_as::<_, AmountRow>(&f_sql);
    if let Some((start, end)) = bounds {
        q = q.bind(start).bind(end);
    }
    Ok(q.fetch_all(&db.pool).await?)
}

async fn load_names(
    db: &crate::db::Database,
    ids: &[String],
) -> AppResult<HashMap<String, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, NameRow>(&db.format_query(
        "SELECT id, COALESCE(NULLIF(BTRIM(nickname), ''), NULLIF(BTRIM(username), ''), id) AS name \
         FROM users WHERE id = ANY(?)",
    ))
    .bind(ids.to_vec())
    .fetch_all(&db.pool)
    .await?;
    Ok(rows.into_iter().map(|row| (row.id, row.name)).collect())
}

pub async fn get_user_analytics(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
    Query(query): Query<AnalyticsQuery>,
) -> AppResult<Json<UserAnalyticsResponse>> {
    crate::admin_permission::require_admin_view(
        &state,
        &claims,
        "users.analytics",
        "无用户数据分析查看权限",
    )
    .await?;
    let tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;
    let today = date_helper::get_timezone_time_bounds(tz).today;
    let days = day_keys(today, DAILY_REG_DAYS);
    let day_start = NaiveDate::parse_from_str(&days[0], "%Y-%m-%d").unwrap_or(today);
    let (rank_start, rank_end) = resolve_rank_month(query.month.as_deref(), today);
    let model_range = ModelRange::from_query(query.model_range.as_deref());
    let model_user_range = ModelUserRange::from_query(query.model_user_range.as_deref());
    let referral_range = ReferralRange::from_query(query.referral_range.as_deref());

    let (day_start_ts, day_end_ts) = range_ts(day_start, today, tz);
    let (today_start_ts, today_end_ts) = range_ts(today, today, tz);
    let (rank_start_ts, rank_end_ts) = range_ts(rank_start, rank_end, tz);

    let day_bucket = date_helper::sql_date_bucket("created_at", tz);
    let reg_range = RegRange::from_query(query.reg_range.as_deref());
    let (reg_keys, reg_start, reg_end, reg_is_monthly) = resolve_reg_window(reg_range, today);
    let (reg_start_ts, reg_end_ts) = range_ts(reg_start, reg_end, tz);
    let reg_bucket = if reg_is_monthly {
        sql_month_bucket("created_at", tz)
    } else {
        day_bucket.clone()
    };

    let db = &state.db;
    let scope = query.scope.as_deref().map(str::trim).unwrap_or("all");

    if scope == "reg" {
        let daily_reg = query_counts(db, &reg_bucket, &reg_start_ts, &reg_end_ts).await?;
        return Ok(Json(UserAnalyticsResponse {
            daily_registrations: fill_counts(&reg_keys, daily_reg),
            daily_new_arrears: Vec::new(),
            daily_consumption_rank: Vec::new(),
            monthly_consumption_rank: Vec::new(),
            monthly_recharge_rank: Vec::new(),
            total_recharge_rank: Vec::new(),
            model_consumption_rank: Vec::new(),
            model_user_rank: Vec::new(),
            referral_user_rank: Vec::new(),
        }));
    }

    if scope == "model" {
        let model_rank = query_model_consumption_rank(
            db,
            model_range,
            today,
            day_start,
            rank_start,
            rank_end,
            tz,
        )
        .await?;
        return Ok(Json(UserAnalyticsResponse {
            daily_registrations: Vec::new(),
            daily_new_arrears: Vec::new(),
            daily_consumption_rank: Vec::new(),
            monthly_consumption_rank: Vec::new(),
            monthly_recharge_rank: Vec::new(),
            total_recharge_rank: Vec::new(),
            model_consumption_rank: model_rank,
            model_user_rank: Vec::new(),
            referral_user_rank: Vec::new(),
        }));
    }

    if scope == "model_user" {
        let model_user_rank =
            query_model_user_rank(db, model_user_range, today, &today_start_ts, &today_end_ts)
                .await?;
        return Ok(Json(UserAnalyticsResponse {
            daily_registrations: Vec::new(),
            daily_new_arrears: Vec::new(),
            daily_consumption_rank: Vec::new(),
            monthly_consumption_rank: Vec::new(),
            monthly_recharge_rank: Vec::new(),
            total_recharge_rank: Vec::new(),
            model_consumption_rank: Vec::new(),
            model_user_rank,
            referral_user_rank: Vec::new(),
        }));
    }

    if scope == "referral" {
        let referral_rows = query_referral_user_rank(
            db,
            referral_range,
            &today_start_ts,
            &day_start_ts,
            &day_end_ts,
            &rank_start_ts,
            &rank_end_ts,
        )
        .await?;
        let mut ids: Vec<String> = referral_rows.iter().map(|r| r.user_id.clone()).collect();
        ids.sort();
        ids.dedup();
        let names = load_names(db, &ids).await?;
        return Ok(Json(UserAnalyticsResponse {
            daily_registrations: Vec::new(),
            daily_new_arrears: Vec::new(),
            daily_consumption_rank: Vec::new(),
            monthly_consumption_rank: Vec::new(),
            monthly_recharge_rank: Vec::new(),
            total_recharge_rank: Vec::new(),
            model_consumption_rank: Vec::new(),
            model_user_rank: Vec::new(),
            referral_user_rank: attach_names(referral_rows, &names),
        }));
    }

    if scope == "month" {
        let ((mut month_parts, month_has_today), monthly_pay, model_rank, referral_rows) = tokio::try_join!(
            query_history_consumption_rows(db, rank_start, rank_end),
            query_recharge_rank(db, Some(&rank_start_ts), Some(&rank_end_ts)),
            async {
                if model_range == ModelRange::Month {
                    query_model_consumption_rank(
                        db,
                        ModelRange::Month,
                        today,
                        day_start,
                        rank_start,
                        rank_end,
                        tz,
                    )
                    .await
                } else {
                    Ok(Vec::new())
                }
            },
            async {
                if referral_range == ReferralRange::Month {
                    query_referral_user_rank(
                        db,
                        ReferralRange::Month,
                        &today_start_ts,
                        &day_start_ts,
                        &day_end_ts,
                        &rank_start_ts,
                        &rank_end_ts,
                    )
                    .await
                } else {
                    Ok(Vec::new())
                }
            },
        )?;
        if month_has_today {
            let today_rows = query_today_consumption_rows(db, today, tz).await?;
            month_parts.push(today_rows);
        }
        let monthly_spend = top_amounts(merge_amounts(month_parts), TOP_N);
        let mut ids: Vec<String> = monthly_spend
            .iter()
            .chain(monthly_pay.iter())
            .chain(referral_rows.iter())
            .map(|r| r.user_id.clone())
            .collect();
        ids.sort();
        ids.dedup();
        let names = load_names(db, &ids).await?;
        return Ok(Json(UserAnalyticsResponse {
            daily_registrations: Vec::new(),
            daily_new_arrears: Vec::new(),
            daily_consumption_rank: Vec::new(),
            monthly_consumption_rank: attach_names(monthly_spend, &names),
            monthly_recharge_rank: attach_names(monthly_pay, &names),
            total_recharge_rank: Vec::new(),
            model_consumption_rank: model_rank,
            model_user_rank: Vec::new(),
            referral_user_rank: attach_names(referral_rows, &names),
        }));
    }

    let (
        daily_reg,
        daily_new_arrears,
        today_spend_rows,
        (mut month_parts, month_has_today),
        monthly_pay,
        total_pay,
        model_rank,
        model_user_rank,
        referral_rows,
    ) = tokio::try_join!(
        query_counts(db, &reg_bucket, &reg_start_ts, &reg_end_ts),
        query_new_arrears(
            db,
            &days,
            &day_bucket,
            day_start,
            today,
            &day_start_ts,
            &today_start_ts,
            &day_end_ts,
        ),
        query_today_consumption_rows(db, today, tz),
        query_history_consumption_rows(db, rank_start, rank_end),
        query_recharge_rank(db, Some(&rank_start_ts), Some(&rank_end_ts)),
        query_recharge_rank(db, None, None),
        query_model_consumption_rank(db, model_range, today, day_start, rank_start, rank_end, tz),
        query_model_user_rank(db, model_user_range, today, &today_start_ts, &today_end_ts),
        query_referral_user_rank(
            db,
            referral_range,
            &today_start_ts,
            &day_start_ts,
            &day_end_ts,
            &rank_start_ts,
            &rank_end_ts,
        ),
    )?;

    if month_has_today {
        month_parts.push(today_spend_rows.clone());
    }
    let daily_spend = top_amounts(merge_amounts([today_spend_rows]), TOP_N);
    let monthly_spend = top_amounts(merge_amounts(month_parts), TOP_N);

    let mut ids: Vec<String> = Vec::new();
    for row in daily_spend
        .iter()
        .chain(monthly_spend.iter())
        .chain(monthly_pay.iter())
        .chain(total_pay.iter())
        .chain(referral_rows.iter())
    {
        ids.push(row.user_id.clone());
    }
    ids.sort();
    ids.dedup();
    let names = load_names(db, &ids).await?;

    Ok(Json(UserAnalyticsResponse {
        daily_registrations: fill_counts(&reg_keys, daily_reg),
        daily_new_arrears,
        daily_consumption_rank: attach_names(daily_spend, &names),
        monthly_consumption_rank: attach_names(monthly_spend, &names),
        monthly_recharge_rank: attach_names(monthly_pay, &names),
        total_recharge_rank: attach_names(total_pay, &names),
        model_consumption_rank: model_rank,
        model_user_rank,
        referral_user_rank: attach_names(referral_rows, &names),
    }))
}

#[derive(Debug, Deserialize)]
pub struct ModelCustomersQuery {
    /// 模型名（来自模型消费排行项 name，即 BTRIM(model)）。
    pub model: String,
    /// 统计范围：month（默认跟随所选月份）、today（今日）、30d（最近30天）、all（累计）。
    pub model_range: Option<String>,
    /// 月排行月份，格式 YYYY-MM。缺省或非法时用请求时区的本月。
    pub month: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ModelCustomerItem {
    pub user_id: String,
    pub name: String,
    pub username: String,
    pub uid: String,
    pub remark: String,
    pub requests: i64,
    pub tokens: i64,
    pub cost: f64,
    /// 占该模型当期总消费的百分比（0..=100）。
    pub share: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct ModelCustomersResponse {
    pub model: String,
    pub range: String,
    pub month: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub total_cost: f64,
    pub total_requests: i64,
    pub total_tokens: i64,
    pub total_users: i64,
    pub top_cost: f64,
    /// 前 20 客户合计消费占该模型当期总消费的百分比（0..=100）。
    pub top_share: f64,
    pub customers: Vec<ModelCustomerItem>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct ModelCustomerAggRow {
    user_id: String,
    requests: i64,
    tokens: i64,
    cost: f64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct UserBriefRow {
    id: String,
    username: String,
    nickname: String,
    uid: String,
    remark: String,
}

struct MergedModelCustomers {
    top: Vec<ModelCustomerAggRow>,
    total_cost: f64,
    total_requests: i64,
    total_tokens: i64,
    total_users: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelCustomersRange {
    Month,
    Today,
    Days3,
    Days7,
    Days30,
    All,
}

impl ModelCustomersRange {
    fn from_query(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("today") => Self::Today,
            Some("3d") => Self::Days3,
            Some("7d") => Self::Days7,
            Some("30d") => Self::Days30,
            Some("all") => Self::All,
            _ => Self::Month,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Today => "today",
            Self::Days3 => "3d",
            Self::Days7 => "7d",
            Self::Days30 => "30d",
            Self::All => "all",
        }
    }
}

/// 先按用户合并各段消费、调用次数与 Token，再统计全量汇总并截取前 `limit` 名。
fn merge_model_customers(
    parts: impl IntoIterator<Item = Vec<ModelCustomerAggRow>>,
    limit: usize,
) -> MergedModelCustomers {
    let mut map: HashMap<String, (i64, i64, f64)> = HashMap::new();
    for part in parts {
        for row in part {
            let uid = row.user_id.trim();
            let requests = row.requests.max(0);
            let cost = if row.cost.is_finite() && row.cost > 0.0 {
                row.cost
            } else {
                0.0
            };
            if uid.is_empty() || (requests == 0 && cost <= 0.0) {
                continue;
            }
            let entry = map.entry(uid.to_string()).or_insert((0, 0, 0.0));
            entry.0 += requests;
            entry.1 += row.tokens.max(0);
            entry.2 += cost;
        }
    }
    let mut total_cost = 0.0;
    let mut total_requests = 0i64;
    let mut total_tokens = 0i64;
    let mut rows: Vec<ModelCustomerAggRow> = map
        .into_iter()
        .filter(|(_, (requests, _, cost))| *requests > 0 || *cost > 0.0)
        .map(|(user_id, (requests, tokens, cost))| {
            total_cost += cost;
            total_requests += requests;
            total_tokens += tokens;
            ModelCustomerAggRow {
                user_id,
                requests,
                tokens,
                cost,
            }
        })
        .collect();
    let total_users = rows.len() as i64;
    rows.sort_by(|a, b| {
        b.cost
            .partial_cmp(&a.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.requests.cmp(&a.requests))
            .then_with(|| a.user_id.cmp(&b.user_id))
    });
    rows.truncate(limit);
    MergedModelCustomers {
        top: rows,
        total_cost,
        total_requests,
        total_tokens,
        total_users,
    }
}

fn resolve_disambiguated_names(
    ids: &[&str],
    briefs: &HashMap<String, UserBriefRow>,
) -> Vec<String> {
    let raw_names: Vec<String> = ids
        .iter()
        .map(|&uid| {
            briefs
                .get(uid)
                .map(|b| {
                    if !b.nickname.is_empty() {
                        b.nickname.clone()
                    } else if !b.username.is_empty() {
                        b.username.clone()
                    } else {
                        uid.to_string()
                    }
                })
                .unwrap_or_else(|| uid.to_string())
        })
        .collect();
    let is_dup: Vec<bool> = {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for name in &raw_names {
            *counts.entry(name.as_str()).or_insert(0) += 1;
        }
        raw_names
            .iter()
            .map(|name| counts.get(name.as_str()).copied().unwrap_or(0) > 1)
            .collect()
    };
    ids.iter()
        .zip(raw_names)
        .zip(is_dup)
        .map(|((&uid, base_name), dup)| {
            if dup && base_name != uid {
                let short: String = uid.chars().take(8).collect();
                format!("{base_name} ({short})")
            } else {
                base_name
            }
        })
        .collect()
}

fn build_model_customer_items(
    rows: Vec<ModelCustomerAggRow>,
    briefs: &HashMap<String, UserBriefRow>,
    total_cost: f64,
) -> Vec<ModelCustomerItem> {
    let ids: Vec<&str> = rows.iter().map(|r| r.user_id.as_str()).collect();
    let names = resolve_disambiguated_names(&ids, briefs);
    rows.into_iter()
        .zip(names)
        .map(|(row, name)| {
            let brief = briefs.get(&row.user_id);
            let share = if total_cost > 0.0 {
                (row.cost / total_cost * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            ModelCustomerItem {
                user_id: row.user_id,
                name,
                username: brief.map(|b| b.username.clone()).unwrap_or_default(),
                uid: brief.map(|b| b.uid.clone()).unwrap_or_default(),
                remark: brief.map(|b| b.remark.clone()).unwrap_or_default(),
                requests: row.requests,
                tokens: row.tokens,
                cost: row.cost,
                share,
            }
        })
        .collect()
}

async fn load_user_briefs(
    db: &crate::db::Database,
    ids: &[String],
) -> AppResult<HashMap<String, UserBriefRow>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, UserBriefRow>(&db.format_query(
        "SELECT id, \
                COALESCE(BTRIM(username), '') AS username, \
                COALESCE(BTRIM(nickname), '') AS nickname, \
                COALESCE(BTRIM(uid), '') AS uid, \
                COALESCE(NULLIF(BTRIM(COALESCE(admin_remark, '')), ''), NULLIF(BTRIM(COALESCE(remark, '')), ''), '') AS remark \
         FROM users WHERE id = ANY(?)",
    ))
    .bind(ids.to_vec())
    .fetch_all(&db.pool)
    .await?;
    Ok(rows.into_iter().map(|row| (row.id.clone(), row)).collect())
}

async fn query_today_model_customer_rows(
    db: &crate::db::Database,
    model: &str,
    today: NaiveDate,
    tz: chrono_tz::Tz,
) -> AppResult<Vec<ModelCustomerAggRow>> {
    let (start_ts, end_ts) = range_ts(today, today, tz);
    let sql = "SELECT BTRIM(user_id) AS user_id, \
                      CAST(COUNT(*) AS BIGINT) AS requests, \
                      CAST(COALESCE(SUM(prompt_tokens + completion_tokens), 0) AS BIGINT) AS tokens, \
                      COALESCE(SUM(GREATEST(COALESCE(cost, 0.0), 0.0)), 0.0) AS cost \
               FROM logs \
               WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz \
                 AND BTRIM(model) = ? AND BTRIM(user_id) <> '' \
               GROUP BY BTRIM(user_id)";
    let rows = sqlx::query_as::<_, ModelCustomerAggRow>(&db.format_query(sql))
        .bind(start_ts)
        .bind(end_ts)
        .bind(model)
        .fetch_all(&db.pool)
        .await?;
    Ok(rows)
}

async fn query_history_model_customer_rows(
    db: &crate::db::Database,
    model: &str,
    start_day: NaiveDate,
    end_day: NaiveDate,
) -> AppResult<(Vec<Vec<ModelCustomerAggRow>>, bool)> {
    let slices = date_helper::plan_daily_stats_slices(
        db,
        Some(&start_day.format("%Y-%m-%d").to_string()),
        Some(&end_day.format("%Y-%m-%d").to_string()),
    )
    .await
    .slices;
    let has_today = slices.has_today;
    let hist_slices = slices.excluding_today();
    let mut parts: Vec<Vec<ModelCustomerAggRow>> = Vec::new();
    if let (true, Some(start), Some(end)) = (
        hist_slices.has_history_days,
        hist_slices.hist_start_date,
        hist_slices.hist_end_date,
    ) {
        let sql = format!(
            "SELECT BTRIM(user_id) AS user_id, \
                    CAST(COALESCE(SUM(total_requests), 0) AS BIGINT) AS requests, \
                    CAST(COALESCE(SUM(total_tokens), 0) AS BIGINT) AS tokens, \
                    COALESCE(SUM(GREATEST(COALESCE(total_cost, 0.0), 0.0)), 0.0) AS cost \
             FROM usage_daily_stats \
             WHERE {} AND total_requests > 0 AND BTRIM(model) = ? AND BTRIM(user_id) <> '' \
             GROUP BY BTRIM(user_id)",
            hist_slices.history_cond("stat_date")
        );
        let rows = sqlx::query_as::<_, ModelCustomerAggRow>(&db.format_query(&sql))
            .bind(start)
            .bind(end)
            .bind(model)
            .fetch_all(&db.pool)
            .await?;
        parts.push(rows);
    }
    for slice in hist_slices.realtime_slices() {
        let sql = format!(
            "SELECT BTRIM(user_id) AS user_id, \
                    CAST(COUNT(*) AS BIGINT) AS requests, \
                    CAST(COALESCE(SUM(prompt_tokens + completion_tokens), 0) AS BIGINT) AS tokens, \
                    COALESCE(SUM(GREATEST(COALESCE(cost, 0.0), 0.0)), 0.0) AS cost \
             FROM logs \
             WHERE {} AND BTRIM(model) = ? AND BTRIM(user_id) <> '' \
             GROUP BY BTRIM(user_id)",
            slice.sql_cond("created_at")
        );
        let rows = sqlx::query_as::<_, ModelCustomerAggRow>(&db.format_query(&sql))
            .bind(&slice.start)
            .bind(&slice.end)
            .bind(model)
            .fetch_all(&db.pool)
            .await?;
        parts.push(rows);
    }
    Ok((parts, has_today))
}

async fn query_all_history_model_customer_rows(
    db: &crate::db::Database,
    model: &str,
    today: NaiveDate,
) -> AppResult<Vec<ModelCustomerAggRow>> {
    let sql = "SELECT BTRIM(user_id) AS user_id, \
                      CAST(COALESCE(SUM(total_requests), 0) AS BIGINT) AS requests, \
                      CAST(COALESCE(SUM(total_tokens), 0) AS BIGINT) AS tokens, \
                      COALESCE(SUM(GREATEST(COALESCE(total_cost, 0.0), 0.0)), 0.0) AS cost \
               FROM usage_daily_stats \
               WHERE stat_date < ? AND total_requests > 0 AND BTRIM(model) = ? AND BTRIM(user_id) <> '' \
               GROUP BY BTRIM(user_id)";
    let rows = sqlx::query_as::<_, ModelCustomerAggRow>(&db.format_query(sql))
        .bind(today)
        .bind(model)
        .fetch_all(&db.pool)
        .await?;
    Ok(rows)
}

/// 获取指定模型在所选统计范围内的前 20 位调用客户。
/// 兼容「模型消费排行」（month/today/30d/all）与「模型使用人数排行榜」（3d/today/7d/30d）全部时间窗口。
pub async fn get_model_customers(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
    Query(query): Query<ModelCustomersQuery>,
) -> AppResult<Json<ModelCustomersResponse>> {
    crate::admin_permission::require_admin_view(
        &state,
        &claims,
        "users.analytics",
        "无用户数据分析查看权限",
    )
    .await?;

    let model = query.model.trim();
    if model.is_empty() {
        return Err(AppError::BadRequest("模型名称不能为空".into()));
    }
    if model.chars().count() > 256 {
        return Err(AppError::BadRequest("模型名称过长".into()));
    }

    let tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;
    let today = date_helper::get_timezone_time_bounds(tz).today;
    let (rank_start, rank_end) = resolve_rank_month(query.month.as_deref(), today);
    let model_range = ModelCustomersRange::from_query(query.model_range.as_deref());
    let db = &state.db;

    let (parts, start_date, end_date) = match model_range {
        ModelCustomersRange::Today => (
            vec![query_today_model_customer_rows(db, model, today, tz).await?],
            Some(today.format("%Y-%m-%d").to_string()),
            Some(today.format("%Y-%m-%d").to_string()),
        ),
        ModelCustomersRange::Month => {
            let (mut parts, has_today) =
                query_history_model_customer_rows(db, model, rank_start, rank_end).await?;
            if has_today {
                parts.push(query_today_model_customer_rows(db, model, today, tz).await?);
            }
            (
                parts,
                Some(rank_start.format("%Y-%m-%d").to_string()),
                Some(rank_end.format("%Y-%m-%d").to_string()),
            )
        }
        ModelCustomersRange::Days3 | ModelCustomersRange::Days7 | ModelCustomersRange::Days30 => {
            let days = match model_range {
                ModelCustomersRange::Days3 => 3,
                ModelCustomersRange::Days7 => 7,
                _ => DAILY_REG_DAYS,
            };
            let start_day = today - Duration::days(days - 1);
            let (mut parts, has_today) =
                query_history_model_customer_rows(db, model, start_day, today).await?;
            if has_today {
                parts.push(query_today_model_customer_rows(db, model, today, tz).await?);
            }
            (
                parts,
                Some(start_day.format("%Y-%m-%d").to_string()),
                Some(today.format("%Y-%m-%d").to_string()),
            )
        }
        ModelCustomersRange::All => {
            let (hist, today_rows) = tokio::try_join!(
                query_all_history_model_customer_rows(db, model, today),
                query_today_model_customer_rows(db, model, today, tz),
            )?;
            (vec![hist, today_rows], None, None)
        }
    };

    let merged = merge_model_customers(parts, MODEL_CUSTOMERS_TOP_N);
    let ids: Vec<String> = merged.top.iter().map(|r| r.user_id.clone()).collect();
    let briefs = load_user_briefs(db, &ids).await?;
    let customers = build_model_customer_items(merged.top, &briefs, merged.total_cost);
    let top_cost: f64 = customers.iter().map(|c| c.cost).sum();
    let top_share = if merged.total_cost > 0.0 {
        (top_cost / merged.total_cost * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    Ok(Json(ModelCustomersResponse {
        model: model.to_string(),
        range: model_range.as_str().to_string(),
        month: rank_start.format("%Y-%m").to_string(),
        start_date,
        end_date,
        total_cost: merged.total_cost,
        total_requests: merged.total_requests,
        total_tokens: merged.total_tokens,
        total_users: merged.total_users,
        top_cost,
        top_share,
        customers,
    }))
}

#[derive(Debug, Deserialize)]
pub struct DailyArrearsUsersQuery {
    /// 目标日期，格式 YYYY-MM-DD（仅支持最近 30 个自然日）。
    pub date: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct ArrearsUserItem {
    pub user_id: String,
    pub name: String,
    pub username: String,
    pub uid: String,
    pub remark: String,
    /// 当日日终欠费金额（正数，即 -(balance + credit_limit)）。
    pub day_end_arrears: f64,
    /// 当日日终现金余额。
    pub day_end_balance: f64,
    /// 当日日终信控额度。
    pub day_end_credit_limit: f64,
    /// 当前实时欠费金额（正数；已结清则为 0）。
    pub current_arrears: f64,
    /// 当前实时现金余额。
    pub current_balance: f64,
    /// 当前实时信控额度。
    pub current_credit_limit: f64,
    /// 当前是否仍处于欠费状态。
    pub still_in_arrears: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct DailyArrearsUsersResponse {
    pub date: String,
    pub min_date: String,
    pub max_date: String,
    pub total_users: i64,
    pub still_in_arrears_users: i64,
    pub total_day_end_arrears: f64,
    pub total_current_arrears: f64,
    pub users: Vec<ArrearsUserItem>,
}

fn build_arrears_user_items(
    mut entries: Vec<ArrearsCrossingEntry>,
    briefs: &HashMap<String, UserBriefRow>,
) -> Vec<ArrearsUserItem> {
    entries.sort_by(|a, b| {
        b.day_end_arrears
            .partial_cmp(&a.day_end_arrears)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.current_arrears
                    .partial_cmp(&a.current_arrears)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.user_id.cmp(&b.user_id))
    });
    let ids: Vec<&str> = entries.iter().map(|e| e.user_id.as_str()).collect();
    let names = resolve_disambiguated_names(&ids, briefs);
    entries
        .into_iter()
        .zip(names)
        .map(|(entry, name)| {
            let brief = briefs.get(&entry.user_id);
            ArrearsUserItem {
                user_id: entry.user_id,
                name,
                username: brief.map(|b| b.username.clone()).unwrap_or_default(),
                uid: brief.map(|b| b.uid.clone()).unwrap_or_default(),
                remark: brief.map(|b| b.remark.clone()).unwrap_or_default(),
                day_end_arrears: entry.day_end_arrears,
                day_end_balance: entry.day_end_balance,
                day_end_credit_limit: entry.day_end_credit_limit,
                current_arrears: entry.current_arrears,
                current_balance: entry.current_balance,
                current_credit_limit: entry.current_credit_limit,
                still_in_arrears: entry.still_in_arrears,
            }
        })
        .collect()
}

/// 获取指定自然日日终新进入欠费状态的用户列表与欠费金额。
/// 与「每日新增欠费用户」柱状图共享同一候选集与跨越判定逻辑，确保人数 100% 一致。
pub async fn get_daily_arrears_users(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
    Query(query): Query<DailyArrearsUsersQuery>,
) -> AppResult<Json<DailyArrearsUsersResponse>> {
    crate::admin_permission::require_admin_view(
        &state,
        &claims,
        "users.analytics",
        "无用户数据分析查看权限",
    )
    .await?;

    let raw_date = query.date.trim();
    let target_date = NaiveDate::parse_from_str(raw_date, "%Y-%m-%d")
        .map_err(|_| AppError::BadRequest("日期格式无效，请使用 YYYY-MM-DD".into()))?;

    let tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;
    let today = date_helper::get_timezone_time_bounds(tz).today;
    let days = day_keys(today, DAILY_REG_DAYS);
    let day_start = NaiveDate::parse_from_str(&days[0], "%Y-%m-%d").unwrap_or(today);
    if target_date < day_start || target_date > today {
        return Err(AppError::BadRequest(format!(
            "仅支持查询最近 {} 天（{} ~ {}）内的新增欠费用户",
            DAILY_REG_DAYS,
            days[0],
            days[days.len() - 1]
        )));
    }

    let date_key = target_date.format("%Y-%m-%d").to_string();
    let Some(target_idx) = days.iter().position(|d| d == &date_key) else {
        return Err(AppError::BadRequest("目标日期不在统计窗口内".into()));
    };

    let (day_start_ts, day_end_ts) = range_ts(day_start, today, tz);
    let (today_start_ts, _) = range_ts(today, today, tz);
    let day_bucket = date_helper::sql_date_bucket("created_at", tz);
    let db = &state.db;

    let (snaps, deltas) = load_new_arrears_inputs(
        db,
        &day_bucket,
        day_start,
        today,
        &day_start_ts,
        &today_start_ts,
        &day_end_ts,
    )
    .await?;

    let mut per_day = collect_new_arrears_events(&days, &snaps, &deltas);
    let entries = std::mem::take(&mut per_day[target_idx]);
    let ids: Vec<String> = entries.iter().map(|e| e.user_id.clone()).collect();
    let briefs = load_user_briefs(db, &ids).await?;
    let users = build_arrears_user_items(entries, &briefs);

    let total_users = users.len() as i64;
    let still_in_arrears_users = users.iter().filter(|u| u.still_in_arrears).count() as i64;
    let total_day_end_arrears =
        crate::money::round_money(users.iter().map(|u| u.day_end_arrears).sum());
    let total_current_arrears =
        crate::money::round_money(users.iter().map(|u| u.current_arrears).sum());

    Ok(Json(DailyArrearsUsersResponse {
        date: date_key,
        min_date: days[0].clone(),
        max_date: days[days.len() - 1].clone(),
        total_users,
        still_in_arrears_users,
        total_day_end_arrears,
        total_current_arrears,
        users,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_month_defaults_and_clamps() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        assert_eq!(
            resolve_rank_month(None, today),
            (
                NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
            )
        );
        assert_eq!(
            resolve_rank_month(Some("2026-09"), today),
            (
                NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
            )
        );
        assert_eq!(resolve_rank_month(Some("2027-01"), today).0, today);
        assert_eq!(resolve_rank_month(Some("bad"), today).0, today);
    }

    #[test]
    fn month_keys_cross_year() {
        let today = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let keys = month_keys(today, 10);
        assert_eq!(keys.len(), 10);
        assert_eq!(keys[0], "2025-04");
        assert_eq!(keys[9], "2026-01");
    }

    #[test]
    fn month_keys_last_twelve() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 5).unwrap();
        let keys = month_keys(today, 12);
        assert_eq!(keys.len(), 12);
        assert_eq!(keys[0], "2025-11");
        assert_eq!(keys[11], "2026-10");
    }

    fn snap(id: &str, balance: f64, credit: f64) -> (String, (f64, f64)) {
        (id.to_string(), (balance, credit))
    }

    fn delta(id: &str, day: &str, cash: f64, credit: f64) -> ArrearsDeltaRow {
        ArrearsDeltaRow {
            user_id: id.into(),
            day: day.into(),
            cash_delta: cash,
            credit_delta: credit,
        }
    }

    #[test]
    fn new_arrears_counts_only_the_crossing_day() {
        let days = vec![
            "2026-10-01".into(),
            "2026-10-02".into(),
            "2026-10-03".into(),
        ];
        let snaps = HashMap::from([snap("u", -30.0, 0.0)]);
        let deltas = vec![
            delta("u", "2026-10-01", -10.0, 0.0),
            delta("u", "2026-10-02", -40.0, 0.0),
            delta("u", "2026-10-03", -5.0, 0.0),
        ];
        let rows = tally_new_arrears(&days, &snaps, &deltas);
        assert_eq!(rows[0].count, 0);
        assert_eq!(rows[1].count, 1);
        assert_eq!(rows[2].count, 0);
    }

    #[test]
    fn already_in_arrears_is_not_new() {
        let days = vec!["2026-10-01".into(), "2026-10-02".into()];
        let snaps = HashMap::from([snap("u", -80.0, 0.0)]);
        let deltas = vec![delta("u", "2026-10-02", -10.0, 0.0)];
        let rows = tally_new_arrears(&days, &snaps, &deltas);
        assert_eq!(rows[0].count, 0);
        assert_eq!(rows[1].count, 0);
    }

    #[test]
    fn repaid_user_counts_again_on_reentry() {
        let days = vec![
            "2026-10-01".into(),
            "2026-10-02".into(),
            "2026-10-03".into(),
        ];
        let snaps = HashMap::from([snap("u", -5.0, 0.0)]);
        let deltas = vec![
            delta("u", "2026-10-01", -20.0, 0.0),
            delta("u", "2026-10-02", 40.0, 0.0),
            delta("u", "2026-10-03", -25.0, 0.0),
        ];
        let rows = tally_new_arrears(&days, &snaps, &deltas);
        assert_eq!(rows[0].count, 1);
        assert_eq!(rows[1].count, 0);
        assert_eq!(rows[2].count, 1);
    }

    #[test]
    fn credit_cut_can_open_arrears() {
        let days = vec!["2026-10-01".into()];
        let snaps = HashMap::from([snap("u", -20.0, 0.0)]);
        let deltas = vec![delta("u", "2026-10-01", 0.0, -50.0)];
        let rows = tally_new_arrears(&days, &snaps, &deltas);
        assert_eq!(rows[0].count, 1);
    }

    #[test]
    fn credit_still_covering_cash_is_not_arrears() {
        let days = vec!["2026-10-01".into()];
        let snaps = HashMap::from([snap("u", -20.0, 100.0)]);
        let deltas = vec![delta("u", "2026-10-01", -20.0, 0.0)];
        let rows = tally_new_arrears(&days, &snaps, &deltas);
        assert_eq!(rows[0].count, 0);
    }

    #[test]
    fn day_keys_end_on_today() {
        let today = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let keys = day_keys(today, DAILY_REG_DAYS);
        assert_eq!(keys.len(), 30);
        assert_eq!(keys[0], "2026-09-01");
        assert_eq!(keys[29], "2026-09-30");
    }

    #[test]
    fn resolve_reg_window_covers_all_modes() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();

        let (k30, s30, e30, m30) = resolve_reg_window(RegRange::from_query(None), today);
        assert_eq!(k30.len(), 30);
        assert_eq!(k30[0], "2026-09-26");
        assert_eq!(k30[29], "2026-10-25");
        assert_eq!(s30, NaiveDate::from_ymd_opt(2026, 9, 26).unwrap());
        assert_eq!(e30, today);
        assert!(!m30);

        let (k_cm, s_cm, e_cm, m_cm) =
            resolve_reg_window(RegRange::from_query(Some("current_month")), today);
        assert_eq!(k_cm.len(), 25);
        assert_eq!(k_cm[0], "2026-10-01");
        assert_eq!(k_cm[24], "2026-10-25");
        assert_eq!(s_cm, NaiveDate::from_ymd_opt(2026, 10, 1).unwrap());
        assert_eq!(e_cm, today);
        assert!(!m_cm);

        let (k_m, s_m, e_m, m_m) = resolve_reg_window(RegRange::from_query(Some("monthly")), today);
        assert_eq!(k_m.len(), 12);
        assert_eq!(k_m[0], "2025-11");
        assert_eq!(k_m[11], "2026-10");
        assert_eq!(s_m, NaiveDate::from_ymd_opt(2025, 11, 1).unwrap());
        assert_eq!(e_m, today);
        assert!(m_m);

        let (k60, _, _, m60) = resolve_reg_window(RegRange::from_query(Some("60d")), today);
        assert_eq!(k60.len(), 60);
        assert!(!m60);

        let (k90, _, _, m90) = resolve_reg_window(RegRange::from_query(Some("90d")), today);
        assert_eq!(k90.len(), 90);
        assert!(!m90);
    }

    #[test]
    fn fill_counts_inserts_zero_days() {
        let keys = vec!["2026-09-21".into(), "2026-09-22".into()];
        let filled = fill_counts(
            &keys,
            vec![DateCount {
                date: "2026-09-22".into(),
                count: 3,
            }],
        );
        assert_eq!(filled[0].count, 0);
        assert_eq!(filled[1].count, 3);
    }

    #[test]
    fn merge_amounts_sums_before_top_cut() {
        let merged = top_amounts(
            merge_amounts([
                vec![
                    AmountRow {
                        user_id: "a".into(),
                        amount: 6.0,
                    },
                    AmountRow {
                        user_id: "b".into(),
                        amount: 9.0,
                    },
                ],
                vec![AmountRow {
                    user_id: "a".into(),
                    amount: 5.0,
                }],
            ]),
            1,
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].user_id, "a");
        assert!((merged[0].amount - 11.0).abs() < 1e-9);
    }

    #[test]
    fn label_ranks_disambiguates_duplicate_names() {
        let rows = label_ranks(vec![
            RankDraft {
                user_id: "aaaa1111-x".into(),
                name: "张三".into(),
                amount: 2.0,
            },
            RankDraft {
                user_id: "bbbb2222-y".into(),
                name: "张三".into(),
                amount: 1.0,
            },
        ]);
        assert_eq!(rows[0].name, "张三 (aaaa1111)");
        assert_eq!(rows[0].user_id, "aaaa1111-x");
        assert_eq!(rows[1].name, "张三 (bbbb2222)");
        assert_eq!(rows[1].user_id, "bbbb2222-y");
    }

    #[test]
    fn model_range_parses_with_fallback() {
        assert_eq!(ModelRange::from_query(None), ModelRange::Month);
        assert_eq!(ModelRange::from_query(Some("today")), ModelRange::Today);
        assert_eq!(ModelRange::from_query(Some(" 30d ")), ModelRange::Days30);
        assert_eq!(ModelRange::from_query(Some("all")), ModelRange::All);
        assert_eq!(ModelRange::from_query(Some("month")), ModelRange::Month);
        assert_eq!(ModelRange::from_query(Some("invalid")), ModelRange::Month);
        assert_eq!(ModelUserRange::from_query(None), ModelUserRange::Days3);
        assert_eq!(
            ModelUserRange::from_query(Some("3d")),
            ModelUserRange::Days3
        );
        assert_eq!(
            ModelUserRange::from_query(Some("today")),
            ModelUserRange::Today
        );
        assert_eq!(
            ModelUserRange::from_query(Some("7d")),
            ModelUserRange::Days7
        );
        assert_eq!(
            ModelUserRange::from_query(Some(" 30d ")),
            ModelUserRange::Days30
        );
        assert_eq!(
            ModelUserRange::from_query(Some("invalid")),
            ModelUserRange::Days3
        );
        assert_eq!(ReferralRange::from_query(None), ReferralRange::All);
        assert_eq!(
            ReferralRange::from_query(Some("month")),
            ReferralRange::Month
        );
        assert_eq!(
            ReferralRange::from_query(Some("30d")),
            ReferralRange::Days30
        );
        assert_eq!(
            ReferralRange::from_query(Some("today")),
            ReferralRange::Today
        );
    }

    #[test]
    fn merge_model_customers_sums_before_top_cut_and_keeps_totals() {
        let merged = merge_model_customers(
            [
                vec![
                    ModelCustomerAggRow {
                        user_id: "u1".into(),
                        requests: 4,
                        tokens: 1000,
                        cost: 6.0,
                    },
                    ModelCustomerAggRow {
                        user_id: "u2".into(),
                        requests: 2,
                        tokens: 500,
                        cost: 9.0,
                    },
                    ModelCustomerAggRow {
                        user_id: "u3".into(),
                        requests: 1,
                        tokens: 200,
                        cost: 1.0,
                    },
                ],
                vec![
                    ModelCustomerAggRow {
                        user_id: "u1".into(),
                        requests: 6,
                        tokens: 2000,
                        cost: 5.0,
                    },
                    ModelCustomerAggRow {
                        user_id: " ".into(),
                        requests: 10,
                        tokens: 10,
                        cost: 99.0,
                    },
                ],
            ],
            2,
        );
        assert_eq!(merged.total_users, 3);
        assert_eq!(merged.total_requests, 13);
        assert_eq!(merged.total_tokens, 3700);
        assert!((merged.total_cost - 21.0).abs() < 1e-9);
        assert_eq!(merged.top.len(), 2);
        assert_eq!(merged.top[0].user_id, "u1");
        assert_eq!(merged.top[0].requests, 10);
        assert_eq!(merged.top[0].tokens, 3000);
        assert!((merged.top[0].cost - 11.0).abs() < 1e-9);
        assert_eq!(merged.top[1].user_id, "u2");
    }

    #[test]
    fn build_model_customer_items_disambiguates_and_computes_share() {
        let rows = vec![
            ModelCustomerAggRow {
                user_id: "aaaa1111-x".into(),
                requests: 5,
                tokens: 500,
                cost: 15.0,
            },
            ModelCustomerAggRow {
                user_id: "bbbb2222-y".into(),
                requests: 3,
                tokens: 300,
                cost: 5.0,
            },
        ];
        let briefs = HashMap::from([
            (
                "aaaa1111-x".into(),
                UserBriefRow {
                    id: "aaaa1111-x".into(),
                    username: "alice".into(),
                    nickname: "张三".into(),
                    uid: "1001".into(),
                    remark: "VIP".into(),
                },
            ),
            (
                "bbbb2222-y".into(),
                UserBriefRow {
                    id: "bbbb2222-y".into(),
                    username: "bob".into(),
                    nickname: "张三".into(),
                    uid: "1002".into(),
                    remark: "".into(),
                },
            ),
        ]);
        let items = build_model_customer_items(rows, &briefs, 20.0);
        assert_eq!(items[0].name, "张三 (aaaa1111)");
        assert!((items[0].share - 75.0).abs() < 1e-9);
        assert_eq!(items[1].name, "张三 (bbbb2222)");
        assert!((items[1].share - 25.0).abs() < 1e-9);
    }

    #[test]
    fn collect_new_arrears_events_records_day_end_and_current_amounts() {
        let days = vec![
            "2026-10-01".into(),
            "2026-10-02".into(),
            "2026-10-03".into(),
        ];
        // u1: 当前余额 -30、信控 0；10-01(-10) -> -15(错，反推起点 +25)：
        //   起点 +25 -> 10-01 结束 +15 -> 10-02(-40) 结束 -25（欠费 25）-> 10-03(-5) 结束 -30（仍欠费 30）
        // u2: 当前余额 +10、信控 0（已结清）；10-02(-50) -> 结束 -30（欠费 30），10-03(+40) -> 结束 +10
        let snaps = HashMap::from([snap("u1", -30.0, 0.0), snap("u2", 10.0, 0.0)]);
        let deltas = vec![
            delta("u1", "2026-10-01", -10.0, 0.0),
            delta("u1", "2026-10-02", -40.0, 0.0),
            delta("u1", "2026-10-03", -5.0, 0.0),
            delta("u2", "2026-10-02", -50.0, 0.0),
            delta("u2", "2026-10-03", 40.0, 0.0),
        ];
        let events = collect_new_arrears_events(&days, &snaps, &deltas);
        assert!(events[0].is_empty());
        assert_eq!(events[1].len(), 2);
        assert!(events[2].is_empty());

        let items = build_arrears_user_items(events[1].clone(), &HashMap::new());
        // 按当日日终欠费倒序：u2 (30) 排在 u1 (25) 前
        assert_eq!(items[0].user_id, "u2");
        assert!((items[0].day_end_arrears - 30.0).abs() < 1e-6);
        assert!(!items[0].still_in_arrears);
        assert!((items[0].current_arrears - 0.0).abs() < 1e-6);

        assert_eq!(items[1].user_id, "u1");
        assert!((items[1].day_end_arrears - 25.0).abs() < 1e-6);
        assert!(items[1].still_in_arrears);
        assert!((items[1].current_arrears - 30.0).abs() < 1e-6);
    }
}
