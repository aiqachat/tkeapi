/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};

fn local_day_start(day: NaiveDate, tz: chrono_tz::Tz) -> DateTime<Utc> {
    let ndt = day.and_hms_opt(0, 0, 0).unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(1970, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    });
    match tz.from_local_datetime(&ndt).latest() {
        Some(dt) => dt.with_timezone(&Utc),
        None => DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc),
    }
}

fn format_timestamptz_bind(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%d %H:%M:%S%.3f%:z").to_string()
}

/// 无偏移本地墙钟（按 timedisplay 解释）
const NAIVE_LOCAL_DT_FORMATS: &[&str] = &[
    "%Y-%m-%dT%H:%M:%S%.f",
    "%Y-%m-%dT%H:%M:%S",
    "%Y-%m-%dT%H:%M",
    "%Y-%m-%d %H:%M:%S%.f",
    "%Y-%m-%d %H:%M:%S",
    "%Y-%m-%d %H:%M",
];

fn parse_absolute_datetime(s: &str) -> Option<DateTime<Utc>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    let formats = [
        "%Y-%m-%d %H:%M:%S%.f%z",
        "%Y-%m-%d %H:%M:%S%z",
        "%Y-%m-%dT%H:%M:%S%.f%z",
        "%Y-%m-%dT%H:%M:%S%z",
        "%Y-%m-%d %H:%M:%S%.f%:z",
        "%Y-%m-%d %H:%M:%S%:z",
    ];
    for fmt in &formats {
        if let Ok(dt) = DateTime::parse_from_str(s, fmt) {
            return Some(dt.with_timezone(&Utc));
        }
    }
    None
}

fn naive_local_to_utc(ndt: NaiveDateTime, tz: chrono_tz::Tz) -> DateTime<Utc> {
    match ndt.and_local_timezone(tz).latest() {
        Some(dt) => dt.with_timezone(&Utc),
        None => DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc),
    }
}

/// 解析单侧边界为 UTC 绝对时刻。
/// `is_end=true` 时返回**半开上界**（不含）：纯日期为次日 00:00；
/// 无偏移时刻若已是 00:00:00 则视为次日半开上界，其余闭区间时刻 +1ms。
pub fn parse_instant_bound(raw_date: &str, is_end: bool, tz: chrono_tz::Tz) -> DateTime<Utc> {
    let s = raw_date.trim();
    if let Some(dt) = parse_absolute_datetime(s) {
        return if is_end {
            dt + Duration::milliseconds(1)
        } else {
            dt
        };
    }

    // 无偏移时刻：按 timedisplay 解释（含 `YYYY-MM-DD HH:mm:ss` 与 ISO 无 Z）
    for fmt in NAIVE_LOCAL_DT_FORMATS {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            let utc = naive_local_to_utc(ndt, tz);
            return if is_end {
                // 次日 00:00:00 已是自然日半开上界（与纯日期 end 对齐），不再 +1ms
                if ndt.num_seconds_from_midnight() == 0 && ndt.nanosecond() == 0 {
                    utc
                } else {
                    utc + Duration::milliseconds(1)
                }
            } else {
                utc
            };
        }
    }

    // 纯日期 YYYY-MM-DD（使用 get(..10) 防多字节 UTF-8 字符边界切分 panic）
    if let Some(prefix) = s.get(..10) {
        if let Ok(day) = NaiveDate::parse_from_str(prefix, "%Y-%m-%d") {
            // 仅当整段（或截到空白前）就是日期时，才按日历日半开；避免误吃 "2026-07-15 junk"
            let date_token = s.split(['T', ' ']).next().unwrap_or(s);
            if date_token.len() == 10 {
                return if is_end {
                    local_day_start(day + Duration::days(1), tz)
                } else {
                    local_day_start(day, tz)
                };
            }
        }
    }

    let fallback = Utc::now().date_naive();
    if is_end {
        local_day_start(fallback + Duration::days(1), tz)
    } else {
        local_day_start(fallback, tz)
    }
}

/// 半开边界 → 可绑定的 timestamptz 文本（起点含 / 终点 exclusive）。
pub fn parse_timestamptz_bind(raw_date: &str, is_end: bool, tz: chrono_tz::Tz) -> String {
    format_timestamptz_bind(parse_instant_bound(raw_date, is_end, tz))
}

/// 按指定时区将闭区间日期 `[start_date, end_date]` 转为半开 `timestamptz` 绑定边界 `[start 00:00, (end+1) 00:00)`。
pub fn date_range_timestamptz_bounds(
    start_date: NaiveDate,
    end_date: NaiveDate,
    tz: chrono_tz::Tz,
) -> (String, String) {
    (
        format_timestamptz_bind(local_day_start(start_date, tz)),
        format_timestamptz_bind(local_day_start(end_date + Duration::days(1), tz)),
    )
}

pub fn default_timedisplay_tz() -> chrono_tz::Tz {
    crate::time_system::parse_timedisplay(crate::time_system::DEFAULT_TIMEDISPLAY)
}

/// 半开谓词（无前导 AND）：`(field >=| < ?::timestamptz, bind)`。
pub fn timestamptz_bound_pred(
    field: &str,
    raw: &str,
    is_end: bool,
    tz: chrono_tz::Tz,
) -> (String, String) {
    let precise = parse_timestamptz_bind(raw, is_end, tz);
    let pred = if is_end {
        format!("{field} < ?::timestamptz")
    } else {
        format!("{field} >= ?::timestamptz")
    };
    (pred, precise)
}

/// `AND field >=| < ?::timestamptz`（终点半开）。
pub fn push_timestamptz_bound(
    sql: &mut String,
    binds: &mut Vec<String>,
    field: &str,
    raw: &str,
    is_end: bool,
    tz: chrono_tz::Tz,
) {
    let (pred, precise) = timestamptz_bound_pred(field, raw, is_end, tz);
    sql.push_str(" AND ");
    sql.push_str(&pred);
    binds.push(precise);
}

/// 使用默认 timedisplay 的半开边界推送（日志/财务等无请求时区上下文时）。
pub fn push_timestamptz_bound_default(
    sql: &mut String,
    binds: &mut Vec<String>,
    field: &str,
    raw: &str,
    is_end: bool,
) {
    push_timestamptz_bound(sql, binds, field, raw, is_end, default_timedisplay_tz());
}

/// 将可选日期字符串安全解析为 NaiveDate（ISO/带偏移 → timedisplay 当地日；纯日期原样）。
pub fn parse_to_naive_date(
    raw_date: Option<&str>,
    default_date: NaiveDate,
    tz: chrono_tz::Tz,
) -> NaiveDate {
    raw_date
        .and_then(|s| {
            let s = s.trim();
            if let Some(dt) = parse_absolute_datetime(s) {
                return Some(dt.with_timezone(&tz).date_naive());
            }
            for fmt in NAIVE_LOCAL_DT_FORMATS {
                if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
                    return Some(naive_local_to_utc(ndt, tz).with_timezone(&tz).date_naive());
                }
            }
            if s.len() >= 10 {
                let date_token = s.split(['T', ' ']).next().unwrap_or(s);
                if date_token.len() == 10 {
                    if let Ok(naive_date) = NaiveDate::parse_from_str(date_token, "%Y-%m-%d") {
                        return Some(naive_date);
                    }
                }
            }
            None
        })
        .unwrap_or(default_date)
}

/// 时区时间范围边界结构体，便于多维度复用与对齐
pub struct TimeBounds {
    pub today: chrono::NaiveDate,
    pub yesterday: chrono::NaiveDate,
    pub today_start_ts: String,
}

/// 根据特定时区获取今日、昨日、今日零点包含时区的绝对时间戳字符串
pub fn get_timezone_time_bounds(tz: chrono_tz::Tz) -> TimeBounds {
    let now = chrono::Utc::now().with_timezone(&tz);
    let today = now.date_naive();
    let yesterday = today - chrono::Duration::days(1);
    let offset = now.format("%z").to_string();
    let today_start_ts = format!("{} 00:00:00{}", today.format("%Y-%m-%d"), offset);
    TimeBounds {
        today,
        yesterday,
        today_start_ts,
    }
}

/// 站点运营时区（计费/额度/统计自然日）。忽略请求展示时区。
pub async fn resolve_site_operation_timezone(db: &crate::db::Database) -> chrono_tz::Tz {
    let name = crate::relay::relay_settings::get_cached_site_timezone(db).await;
    crate::time_system::parse_timedisplay(&name)
}

/// 统一解析列表/筛选展示时区。
/// 管理端：请求头 > 管理后台展示时区。用户端：请求头 / 个人时区合法 IANA，否则 timesystem UTC。
pub async fn resolve_user_timezone(
    db: &crate::db::Database,
    is_admin: bool,
    user_id: &str,
    header_tz: &str,
) -> Result<chrono_tz::Tz, sqlx::Error> {
    let header = if header_tz.trim().is_empty() {
        None
    } else {
        Some(header_tz)
    };

    if is_admin {
        let admin_tz = crate::relay::relay_settings::get_cached_admin_display_timezone(db).await;
        return Ok(crate::time_system::resolve_timedisplay(
            header,
            None,
            Some(admin_tz.as_ref()),
        ));
    }

    let user_tz: Option<String> = if user_id.is_empty() {
        None
    } else {
        sqlx::query_scalar::<_, String>(&db.format_query("SELECT timezone FROM users WHERE id = ?"))
            .bind(user_id)
            .fetch_optional(&db.pool)
            .await?
    };

    Ok(crate::time_system::resolve_user_end_timedisplay(
        header,
        user_tz.as_deref(),
    ))
}

/// 按 user_id 解析用户端 timedisplay IANA 名（无请求头时供网关计费使用）。
/// 个人时区非法或缺失时回退 timesystem UTC。
pub async fn resolve_user_timedisplay_name(db: &crate::db::Database, user_id: &str) -> String {
    crate::relay::relay_settings::get_cached_user_timedisplay(db, user_id)
        .await
        .to_string()
}

#[derive(Debug, Clone)]
pub struct QueryTimeSlice {
    // 历史归档天段 (直接查汇总表)
    pub has_history_days: bool,
    pub hist_start_date: Option<NaiveDate>,
    pub hist_end_date: Option<NaiveDate>,

    // 今日实时段 (直接查 logs 表今日数据)
    pub has_today: bool,
    pub today_start_ts: Option<String>,
    pub today_end_ts: Option<String>,

    // 首部未满一天的碎片时间段 (查 logs 实时表做时间戳补偿)
    pub has_head_slice: bool,
    pub head_start_ts: Option<String>,
    pub head_end_ts: Option<String>,

    // 尾部未满一天的碎片时间段 (查 logs 实时表做时间戳补偿)
    pub has_tail_slice: bool,
    pub tail_start_ts: Option<String>,
    pub tail_end_ts: Option<String>,

    // 昨日未归档回退段（00:00~日结任务完成前从历史段剥离昨日改查 logs，零重叠零漏算）
    pub yesterday_fallback: Option<(String, RealtimeSlice)>,
}

#[derive(Debug, Clone)]
pub struct RealtimeSlice {
    pub start: String,
    pub end: String,
    pub is_inclusive_end: bool, // true 表示 <=, false 表示 <
}

impl QueryTimeSlice {
    pub fn realtime_slices(&self) -> Vec<RealtimeSlice> {
        let mut list = Vec::new();
        if let Some((_, ref y_slice)) = self.yesterday_fallback {
            list.push(y_slice.clone());
        }
        if self.has_today {
            list.push(RealtimeSlice {
                start: self.today_start_ts.clone().unwrap(),
                end: self.today_end_ts.clone().unwrap(),
                is_inclusive_end: true,
            });
        }
        list.extend(self.fragment_slices());
        list
    }

    /// 仅返回首尾未满整日碎片段（不含 `yesterday_fallback` 与 `has_today`），避免重复扫昨日。
    pub fn fragment_slices(&self) -> Vec<RealtimeSlice> {
        let mut list = Vec::new();
        if self.has_head_slice {
            list.push(RealtimeSlice {
                start: self.head_start_ts.clone().unwrap(),
                end: self.head_end_ts.clone().unwrap(),
                is_inclusive_end: false,
            });
        }
        if self.has_tail_slice {
            list.push(RealtimeSlice {
                start: self.tail_start_ts.clone().unwrap(),
                end: self.tail_end_ts.clone().unwrap(),
                is_inclusive_end: true,
            });
        }
        list
    }

    /// 去掉今日 realtime，保留归档天与首尾碎片（避免今日 logs 被扫两遍）。
    pub fn excluding_today(&self) -> Self {
        Self {
            has_today: false,
            today_start_ts: None,
            today_end_ts: None,
            ..self.clone()
        }
    }

    /// 自动生成历史归档表检索的时间范围 SQL 条件片段
    /// 示例：stat_date >= ? AND stat_date <= ?
    pub fn history_cond(&self, field_name: &str) -> String {
        format!("{} >= ? AND {} <= ?", field_name, field_name)
    }
}

impl RealtimeSlice {
    /// Logs 实时区间：`created_at >= ?::timestamptz AND created_at {<=|<} ?::timestamptz`。
    /// 新热路径优先用 `push_timestamptz_bound`（终点半开 `<`）；本方法保留切片兼容。
    pub fn sql_cond(&self, field_name: &str) -> String {
        let op = if self.is_inclusive_end { "<=" } else { "<" };
        format!(
            "{field} >= ?::timestamptz AND {field} {op} ?::timestamptz",
            field = field_name,
            op = op
        )
    }
}

/// 根据用户传入的日期范围和目标 timedisplay，切分历史归档天与实时 logs 段。
/// 日切边界一律按参数 `tz`（不再硬编码 Asia/Shanghai）。
pub fn calculate_query_slices(
    start_date_str: Option<&str>,
    end_date_str: Option<&str>,
    tz: chrono_tz::Tz,
) -> QueryTimeSlice {
    calculate_query_slices_at(start_date_str, end_date_str, tz, Utc::now())
}

fn calculate_query_slices_at(
    start_date_str: Option<&str>,
    end_date_str: Option<&str>,
    tz: chrono_tz::Tz,
    now_utc: DateTime<Utc>,
) -> QueryTimeSlice {
    let tz_now = now_utc.with_timezone(&tz);
    let tz_today = tz_now.date_naive();

    let start_naive = parse_to_naive_date(start_date_str, tz_today - Duration::days(29), tz);
    let query_start_dt = resolve_local_dt(tz, start_naive, 0, 0, 0, 0);
    let end_naive = parse_to_naive_date(end_date_str, tz_today, tz);
    let query_end_dt = resolve_local_dt(tz, end_naive, 23, 59, 59, 999);

    // 归档/实时分界：timedisplay 下「今日」零点
    let today_start = resolve_local_dt(tz, tz_today, 0, 0, 0, 0);

    let mut slice = QueryTimeSlice {
        has_history_days: false,
        hist_start_date: None,
        hist_end_date: None,
        has_today: false,
        today_start_ts: None,
        today_end_ts: None,
        has_head_slice: false,
        head_start_ts: None,
        head_end_ts: None,
        has_tail_slice: false,
        tail_start_ts: None,
        tail_end_ts: None,
        yesterday_fallback: None,
    };

    // 今日实时段：∩ [today_start, +∞)
    if query_end_dt >= today_start {
        slice.has_today = true;
        let t_start = if query_start_dt >= today_start {
            query_start_dt
        } else {
            today_start
        };
        slice.today_start_ts = Some(fmt_ts(t_start));
        slice.today_end_ts = Some(fmt_ts(query_end_dt));
    }

    // 历史段：∩ (-∞, today_start)
    if query_start_dt < today_start {
        let hist_abs_start = query_start_dt;
        let hist_abs_end = if query_end_dt < today_start {
            query_end_dt
        } else {
            today_start - Duration::milliseconds(1)
        };

        if hist_abs_start <= hist_abs_end {
            let start_day = hist_abs_start.date_naive();
            let start_day_start = resolve_local_dt(tz, start_day, 0, 0, 0, 0);
            let full_start = if hist_abs_start <= start_day_start {
                start_day
            } else {
                start_day + Duration::days(1)
            };

            let end_day = hist_abs_end.date_naive();
            let end_day_end = resolve_local_dt(tz, end_day, 23, 59, 59, 999);
            let full_end = if hist_abs_end >= end_day_end {
                end_day
            } else {
                end_day - Duration::days(1)
            };

            if full_start <= full_end {
                slice.has_history_days = true;
                slice.hist_start_date = Some(full_start);
                slice.hist_end_date = Some(full_end);

                let full_start_start = resolve_local_dt(tz, full_start, 0, 0, 0, 0);
                if hist_abs_start < full_start_start {
                    slice.has_head_slice = true;
                    slice.head_start_ts = Some(fmt_ts(hist_abs_start));
                    slice.head_end_ts = Some(fmt_ts(full_start_start));
                }

                let full_end_end = resolve_local_dt(tz, full_end, 23, 59, 59, 999);
                if hist_abs_end > full_end_end {
                    slice.has_tail_slice = true;
                    let limit_start = full_end_end + Duration::milliseconds(1);
                    slice.tail_start_ts = Some(fmt_ts(limit_start));
                    slice.tail_end_ts = Some(fmt_ts(hist_abs_end));
                }
            } else {
                slice.has_head_slice = true;
                slice.head_start_ts = Some(fmt_ts(hist_abs_start));
                slice.head_end_ts = Some(fmt_ts(hist_abs_end));
            }
        }
    }

    slice
}

/// 单个自然日的 logs 半开区间 `[当日 00:00, 次日 00:00)`。
/// 仅在 `usage_daily_stats` 还没有这一天时使用，避免汇总落地后仍扫热表。
pub fn logs_calendar_day_slice(day: NaiveDate, tz: chrono_tz::Tz) -> QueryTimeSlice {
    let start = resolve_local_dt(tz, day, 0, 0, 0, 0);
    let end = resolve_local_dt(tz, day + Duration::days(1), 0, 0, 0, 0);
    QueryTimeSlice {
        has_history_days: false,
        hist_start_date: None,
        hist_end_date: None,
        has_today: false,
        today_start_ts: None,
        today_end_ts: None,
        has_head_slice: true,
        head_start_ts: Some(fmt_ts(start)),
        head_end_ts: Some(fmt_ts(end)),
        has_tail_slice: false,
        tail_start_ts: None,
        tail_end_ts: None,
        yesterday_fallback: None,
    }
}

/// 基于站点运营时区生成的双轨日统计查询规划（含昨日未归档自动回退切片）
pub struct DailyStatsPlan {
    pub tz: chrono_tz::Tz,
    pub bounds: TimeBounds,
    pub slices: QueryTimeSlice,
}

/// 探测指定自然日（站点运营时区）是否已写入 `usage_daily_stats`。
/// 归档表按日递增不删历史日，记录已落档最高日期水位以消除全天重复 EXISTS 查库。
pub async fn usage_daily_stat_ready(db: &crate::db::Database, day: NaiveDate) -> bool {
    use std::sync::atomic::{AtomicI32, Ordering};
    static LAST_READY_DAY: AtomicI32 = AtomicI32::new(0);

    let day_num = day.num_days_from_ce();
    if day_num <= LAST_READY_DAY.load(Ordering::Relaxed) {
        return true;
    }
    let sql = db.format_query("SELECT EXISTS(SELECT 1 FROM usage_daily_stats WHERE stat_date = ?)");
    let ready = sqlx::query_scalar::<_, bool>(&sql)
        .bind(day)
        .fetch_one(&db.pool)
        .await
        .unwrap_or(false);
    if ready {
        LAST_READY_DAY.fetch_max(day_num, Ordering::Relaxed);
    }
    ready
}

fn apply_yesterday_fallback(slices: &mut QueryTimeSlice, yesterday: NaiveDate, tz: chrono_tz::Tz) {
    if !slices.has_history_days {
        return;
    }
    let (Some(hist_start), Some(hist_end)) = (slices.hist_start_date, slices.hist_end_date) else {
        return;
    };
    if hist_end < yesterday {
        return;
    }
    let y_slice = RealtimeSlice {
        start: fmt_ts(resolve_local_dt(tz, yesterday, 0, 0, 0, 0)),
        end: fmt_ts(resolve_local_dt(
            tz,
            yesterday + Duration::days(1),
            0,
            0,
            0,
            0,
        )),
        is_inclusive_end: false,
    };
    slices.yesterday_fallback = Some((yesterday.format("%Y-%m-%d").to_string(), y_slice));
    let prev_day = yesterday - Duration::days(1);
    if hist_start <= prev_day {
        slices.hist_end_date = Some(prev_day);
    } else {
        slices.has_history_days = false;
        slices.hist_start_date = None;
        slices.hist_end_date = None;
    }
}

/// 读取 `usage_daily_stats` 的双轨日统计唯一切片入口：锁定站点运营时区，并在昨日未归档时拆出昨日回退查 `logs`。
pub async fn plan_daily_stats_slices(
    db: &crate::db::Database,
    start_date: Option<&str>,
    end_date: Option<&str>,
) -> DailyStatsPlan {
    let tz = resolve_site_operation_timezone(db).await;
    let bounds = get_timezone_time_bounds(tz);
    let mut slices = calculate_query_slices(start_date, end_date, tz);
    if slices.has_history_days
        && slices
            .hist_end_date
            .is_some_and(|hist_end| hist_end >= bounds.yesterday)
        && !usage_daily_stat_ready(db, bounds.yesterday).await
    {
        apply_yesterday_fallback(&mut slices, bounds.yesterday, tz);
    }
    DailyStatsPlan { tz, bounds, slices }
}

fn resolve_local_dt(
    tz: chrono_tz::Tz,
    day: NaiveDate,
    h: u32,
    mi: u32,
    s: u32,
    milli: u32,
) -> chrono::DateTime<chrono_tz::Tz> {
    use chrono::{TimeZone, Utc};
    let naive = if milli == 0 {
        day.and_hms_opt(h, mi, s).unwrap()
    } else {
        day.and_hms_milli_opt(h, mi, s, milli).unwrap()
    };
    match tz.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) | chrono::LocalResult::Ambiguous(_, dt) => dt,
        chrono::LocalResult::None => Utc.from_utc_datetime(&naive).with_timezone(&tz),
    }
}

fn fmt_ts(dt: chrono::DateTime<chrono_tz::Tz>) -> String {
    dt.format("%Y-%m-%d %H:%M:%S%.3f%z").to_string()
}

/// 将 IANA 时区名过滤为可安全嵌入 SQL `AT TIME ZONE '...'` 的字符串。
pub fn sql_safe_tz_name(tz: chrono_tz::Tz) -> String {
    tz.name()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-'))
        .collect()
}

/// `TO_CHAR(expr AT TIME ZONE 'tz', 'YYYY-MM-DD')` 日桶表达式。
pub fn sql_date_bucket(ts_expr: &str, tz: chrono_tz::Tz) -> String {
    format!(
        "TO_CHAR({} AT TIME ZONE '{}', 'YYYY-MM-DD')",
        ts_expr,
        sql_safe_tz_name(tz)
    )
}

/// 仪表盘模型明细「近几日」日期列表：锚定区间末日（≤ today），向前固定取 3 个自然日。
/// 与排行筛选区间解耦——短区间（如「今日」）仍展示末日近 3 天对照；排行/进度条仍用筛选区间。
/// `end` 为 None（全部）时锚定今天。
pub fn model_detail_days(end: Option<NaiveDate>, today: NaiveDate) -> Vec<NaiveDate> {
    let range_end = end.map(|d| d.min(today)).unwrap_or(today);
    (0i64..3)
        .rev()
        .map(|i| range_end - Duration::days(i))
        .collect()
}

/// 严格双轨汇总指定用户的历史与实时消费金额 (总消耗, 赠送金消耗, 现金实付消耗)
/// 按站点运营时区切分并自动回退未归档昨日，确保跨时区与跨零点财务数据精准。
/// 两侧均仅计终态，不按状态码排除失败计费或退款；历史保留归档消费，跨日终态随日汇总刷新。
pub async fn query_user_consumption_summary(
    db: &crate::db::Database,
    user_id: &str,
) -> (f64, f64, f64) {
    let tz = resolve_site_operation_timezone(db).await;
    let bounds = get_timezone_time_bounds(tz);
    let yesterday_ready = usage_daily_stat_ready(db, bounds.yesterday).await;
    let history_end = if yesterday_ready {
        bounds.yesterday
    } else {
        bounds.yesterday - Duration::days(1)
    };
    let realtime_start_day = if yesterday_ready {
        bounds.today
    } else {
        bounds.yesterday
    };
    let realtime_start_ts = format_timestamptz_bind(local_day_start(realtime_start_day, tz));

    // 1. 历史自然日汇总 (usage_daily_stats)
    let hist_sql = db.format_query(
        "SELECT COALESCE(SUM(total_cost), 0.0), COALESCE(SUM(total_pre_deduct_gift), 0.0), \
                COALESCE(SUM(total_pre_deduct_voucher), 0.0) \
         FROM usage_daily_stats WHERE user_id = ? AND stat_date <= ?",
    );
    let hist: (f64, f64, f64) = sqlx::query_as(&hist_sql)
        .bind(user_id)
        .bind(history_end)
        .fetch_one(&db.pool)
        .await
        .unwrap_or((0.0, 0.0, 0.0));

    // 2. 实时终态调用汇总 (logs)，覆盖今日及未归档的昨日，排除在途预扣。
    let realtime_sql = db.format_query(
        "SELECT COALESCE(SUM(cost), 0.0), COALESCE(SUM(pre_deduct_gift), 0.0), \
                COALESCE(SUM(COALESCE(pre_deduct_voucher, 0.0) + COALESCE(coupon_deduct, 0.0)), 0.0) \
         FROM logs WHERE user_id = ? AND COALESCE(team_id, 0) = 0 AND is_completed = 1 AND created_at >= ?::timestamptz",
    );
    let realtime: (f64, f64, f64) = sqlx::query_as(&realtime_sql)
        .bind(user_id)
        .bind(&realtime_start_ts)
        .fetch_one(&db.pool)
        .await
        .unwrap_or((0.0, 0.0, 0.0));

    let total_cost = hist.0 + realtime.0;
    let total_gift = hist.1 + realtime.1;
    let total_voucher = hist.2 + realtime.2;
    let total_real = (total_cost - total_gift - total_voucher).max(0.0);

    (total_cost, total_gift, total_real)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_slice_boundary_has_no_overlap_across_site_timezones() {
        // 模拟 UTC+8 2026-12-16 09:15 (= UTC 2026-12-16 01:15)
        let now_utc = Utc.with_ymd_and_hms(2026, 12, 16, 1, 15, 0).unwrap();
        for tz in [chrono_tz::UTC, chrono_tz::Asia::Shanghai] {
            let slices =
                calculate_query_slices_at(Some("2026-12-01"), Some("2026-12-31"), tz, now_utc);
            assert!(slices.has_history_days);
            assert_eq!(
                slices.hist_start_date,
                Some(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap())
            );
            assert_eq!(
                slices.hist_end_date,
                Some(NaiveDate::from_ymd_opt(2026, 12, 15).unwrap())
            );
            assert!(slices.has_today);

            // 历史段截止日的次日 00:00 必须严格等于实时段今日起点的 UTC 时刻
            let hist_end = slices.hist_end_date.unwrap();
            let hist_exclusive_utc = local_day_start(hist_end + Duration::days(1), tz);
            let today_start_utc =
                parse_absolute_datetime(slices.today_start_ts.as_deref().unwrap()).unwrap();
            assert_eq!(hist_exclusive_utc, today_start_utc);
        }
    }

    #[test]
    fn apply_yesterday_fallback_peels_yesterday_without_duplication() {
        let now_utc = Utc.with_ymd_and_hms(2026, 12, 16, 0, 30, 0).unwrap();
        let tz = chrono_tz::Asia::Shanghai;
        let yesterday = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();

        // 1. 多日区间（含昨日与今日）：昨日拆到 yesterday_fallback，hist_end 回退到前日 12-14
        let mut month_slices =
            calculate_query_slices_at(Some("2026-12-01"), Some("2026-12-31"), tz, now_utc);
        apply_yesterday_fallback(&mut month_slices, yesterday, tz);
        assert!(month_slices.has_history_days);
        assert_eq!(
            month_slices.hist_end_date,
            Some(NaiveDate::from_ymd_opt(2026, 12, 14).unwrap())
        );
        let (y_label, y_slice) = month_slices.yesterday_fallback.as_ref().unwrap();
        assert_eq!(y_label, "2026-12-15");
        assert!(!y_slice.is_inclusive_end);
        assert_eq!(
            parse_absolute_datetime(&y_slice.end).unwrap(),
            parse_absolute_datetime(month_slices.today_start_ts.as_deref().unwrap()).unwrap()
        );
        // realtime_slices 包含 [昨日, 今日]，excluding_today 仅含 [昨日]，fragment_slices 为空
        assert_eq!(month_slices.realtime_slices().len(), 2);
        assert_eq!(month_slices.excluding_today().realtime_slices().len(), 1);
        assert!(month_slices.fragment_slices().is_empty());

        // 2. 仅查询昨日单日：剥离昨日后历史段清空
        let mut single_y =
            calculate_query_slices_at(Some("2026-12-15"), Some("2026-12-15"), tz, now_utc);
        apply_yesterday_fallback(&mut single_y, yesterday, tz);
        assert!(!single_y.has_history_days);
        assert!(single_y.hist_start_date.is_none());
        assert!(single_y.hist_end_date.is_none());
        assert_eq!(single_y.realtime_slices().len(), 1);

        // 3. 仅查询今日或远期历史（不含昨日）：不产生 fallback
        let mut today_only =
            calculate_query_slices_at(Some("2026-12-16"), Some("2026-12-16"), tz, now_utc);
        apply_yesterday_fallback(&mut today_only, yesterday, tz);
        assert!(today_only.yesterday_fallback.is_none());

        let mut old_hist =
            calculate_query_slices_at(Some("2026-12-01"), Some("2026-12-10"), tz, now_utc);
        apply_yesterday_fallback(&mut old_hist, yesterday, tz);
        assert!(old_hist.yesterday_fallback.is_none());
        assert_eq!(
            old_hist.hist_end_date,
            Some(NaiveDate::from_ymd_opt(2026, 12, 10).unwrap())
        );
    }
}
