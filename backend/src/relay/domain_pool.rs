/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 上游多域名容灾池（SSOT）：备用域名规范化/去重、无锁健康状态机、阶梯冷却、单飞探测与自动切域重试。
//!
//! 设计约束：
//! - 单域名渠道（`backup_base_urls.is_empty()`）走零分配、零锁短路路径，0 性能开销；
//! - 同一源站配置多个域名时，正常期始终优先主域名；主域名出现网络传输故障（建连失败/建连超时/断连空回复/重置）或网关不可达状态码
//!   （502/503/520-523/525/526/530，幂等请求另含 504/524 与响应超时）时，当前请求立即无缝切换备用域名；
//!   非幂等 POST 遇建连后的响应等待超时或 504/524 仅降权冷却不盲目重发防双扣，并将故障域名置入阶梯冷却（60s → 180s → 300s），
//!   冷却期内后续请求直连健康备域免重复等待超时；
//! - 冷却到期后仅放行单个请求做单飞探测（15s 锁），恢复即自动回切主域名，杜绝并发惊群。

use std::collections::HashSet;
use std::future::Future;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use dashmap::DashMap;

/// 单个上游源 / 上游渠道预设最多绑定的备用域名数量
pub const MAX_BACKUP_BASE_URLS: usize = 10;

const HEALTH_MAP_SOFT_CAP: usize = 4096;
const PROBE_IN_FLIGHT_TTL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
struct DomainHealth {
    unhealthy_until: Instant,
    fail_streak: u8,
    probe_started_at: Option<Instant>,
}

impl DomainHealth {
    #[inline]
    fn is_probe_busy(&self, now: Instant) -> bool {
        self.probe_started_at
            .is_some_and(|t| now.saturating_duration_since(t) < PROBE_IN_FLIGHT_TTL)
    }
}

static DOMAIN_HEALTH: OnceLock<DashMap<String, DomainHealth>> = OnceLock::new();

#[inline]
fn health_map() -> &'static DashMap<String, DomainHealth> {
    DOMAIN_HEALTH.get_or_init(DashMap::new)
}

#[inline]
fn cooldown_secs(fail_streak: u8) -> u64 {
    match fail_streak {
        0 | 1 => 60,
        2 => 180,
        _ => 300,
    }
}

/// 将域名/基础地址归一化为去重与健康状态查表键（小写 scheme+host+显式端口，保留路径并去尾斜杠）
pub fn canonical_base_url_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    let Ok(url) = reqwest::Url::parse(trimmed) else {
        return trimmed.to_ascii_lowercase();
    };
    let scheme = url.scheme().to_ascii_lowercase();
    let host = url
        .host_str()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "https" => Some(443),
        "http" => Some(80),
        _ => None,
    };
    let port_part = match url.port() {
        Some(p) if Some(p) != default_port => format!(":{p}"),
        _ => String::new(),
    };
    let path = url.path().trim_end_matches('/');
    format!("{scheme}://{host}{port_part}{path}")
}

/// 规范化单个基础地址；`strip_api_suffix = true` 时同步剥离 `/api/open/v1`、`/v1` 等常见后缀（供 TKEAPI 模型源使用）
pub fn normalize_single_base_url(raw: &str, strip_api_suffix: bool) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("站点地址不能为空".to_string());
    }
    if trimmed.len() > 256 || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("站点地址格式无效：{trimmed}"));
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(format!(
            "站点地址必须以 http:// 或 https:// 开头：{trimmed}"
        ));
    }
    let mut origin = trimmed.to_string();
    if strip_api_suffix {
        loop {
            let lower = origin.to_ascii_lowercase();
            let stripped = ["/api/open/v1", "/api/open", "/api/v1", "/v1", "/api"]
                .iter()
                .find_map(|suffix| {
                    if origin.len() > suffix.len() && lower.ends_with(suffix) {
                        Some(
                            origin[..origin.len() - suffix.len()]
                                .trim_end_matches('/')
                                .to_string(),
                        )
                    } else {
                        None
                    }
                });
            match stripped {
                Some(next) => origin = next,
                None => break,
            }
        }
    }
    let parsed = reqwest::Url::parse(&origin)
        .map_err(|_| format!("站点地址格式无效：{trimmed}"))?;
    if parsed.host_str().is_none() {
        return Err(format!("站点地址缺少有效域名或主机：{trimmed}"));
    }
    if parsed.query().is_some()
        || parsed.fragment().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(format!("站点地址不能包含查询参数、锚点或认证信息：{trimmed}"));
    }
    Ok(origin)
}

/// 规范化并去重备用域名列表（自动忽略空行、与主域名重复或内部重复的条目，上限 `MAX_BACKUP_BASE_URLS`）
pub fn normalize_backup_base_urls(
    primary: &str,
    raw_list: &[String],
    strip_api_suffix: bool,
) -> Result<Vec<String>, String> {
    let mut seen: HashSet<String> = HashSet::new();
    let primary_trimmed = primary.trim();
    if !primary_trimmed.is_empty() {
        let primary_norm = normalize_single_base_url(primary_trimmed, strip_api_suffix)
            .unwrap_or_else(|_| primary_trimmed.trim_end_matches('/').to_string());
        seen.insert(canonical_base_url_key(&primary_norm));
    }

    let mut out = Vec::new();
    for raw in raw_list {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let normalized = normalize_single_base_url(trimmed, strip_api_suffix)?;
        let key = canonical_base_url_key(&normalized);
        if seen.insert(key) {
            if out.len() >= MAX_BACKUP_BASE_URLS {
                return Err(format!("最多支持绑定 {MAX_BACKUP_BASE_URLS} 个备用域名"));
            }
            out.push(normalized);
        }
    }
    Ok(out)
}

/// 从数据库 JSON 字符串解析备用域名列表（容错处理空值或非法 JSON）
pub fn parse_backup_base_urls(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Vec::new();
    }
    serde_json::from_str::<Vec<String>>(trimmed)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| {
            let t = s.trim().trim_end_matches('/');
            (!t.is_empty()).then(|| t.to_string())
        })
        .collect()
}

/// 合并主域名与备用域名（保持配置顺序并去重）
pub fn combine_base_urls(primary: &str, backups: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(1 + backups.len());
    let mut seen = HashSet::with_capacity(1 + backups.len());
    let p = primary.trim().trim_end_matches('/');
    if !p.is_empty() && seen.insert(canonical_base_url_key(p)) {
        out.push(p.to_string());
    }
    for b in backups {
        let t = b.trim().trim_end_matches('/');
        if !t.is_empty() && seen.insert(canonical_base_url_key(t)) {
            out.push(t.to_string());
        }
    }
    out
}

/// 判定 HTTP 状态码是否属于「边缘/网关不可达」（适合自动切换备用域名）：
/// - 始终切域：502/503（网关/反代不可达）及 520/521/522/523/525/526/530（Cloudflare 源站/SSL 故障）；
/// - 幂等请求（GET / 任务轮询 / 同步）：额外包含 504/524（网关超时）；
/// - 非幂等 POST 遇到 504/524 时不盲目重发（防上游已受理扣费导致双扣），仅由调用方降权该域名供后续请求避开。
#[inline]
pub fn is_gateway_unreachable_status(status: u16, idempotent: bool) -> bool {
    matches!(status, 502 | 503 | 520 | 521 | 522 | 523 | 525 | 526 | 530)
        || (idempotent && matches!(status, 504 | 524))
}

/// 判定状态码是否应将域名记为故障降权（含非幂等 POST 的 504/524，保护后续请求）
#[inline]
pub fn is_domain_degrade_status(status: u16) -> bool {
    matches!(
        status,
        502 | 503 | 504 | 520 | 521 | 522 | 523 | 524 | 525 | 526 | 530
    )
}

fn ordered_base_urls_in(
    map: &DashMap<String, DomainHealth>,
    primary: &str,
    backups: &[String],
    now: Instant,
) -> Vec<String> {
    if backups.is_empty() {
        return vec![primary.to_string()];
    }

    // 备用域名已在写入侧规范化去重，请求热路径直接遍历不再重复建 Set 去重
    let mut healthy = Vec::with_capacity(1 + backups.len());
    let mut cooling = Vec::new();
    for url in std::iter::once(primary).chain(backups.iter().map(String::as_str)) {
        let key = canonical_base_url_key(url);
        let is_ready = if let Some(mut entry) = map.get_mut(&key) {
            let st = entry.value_mut();
            if st.unhealthy_until <= now && !st.is_probe_busy(now) {
                st.probe_started_at = Some(now);
                true
            } else {
                false
            }
        } else {
            true
        };
        if is_ready {
            healthy.push(url.to_string());
        } else {
            cooling.push(url.to_string());
        }
    }
    healthy.extend(cooling);
    healthy
}

/// 返回按当前健康状态排序的候选域名列表（健康域名优先、故障冷却域名兜底；冷却到期时抢占单飞探测锁）
pub fn ordered_base_urls(primary: &str, backups: &[String]) -> Vec<String> {
    ordered_base_urls_in(health_map(), primary, backups, Instant::now())
}

/// 返回当前首选域名（只读零写锁、不抢占探测锁，供预记日志 URL 等展示场景使用）
pub fn preferred_base_url(primary: &str, backups: &[String]) -> String {
    if backups.is_empty() {
        return primary.to_string();
    }
    let (map, now) = (health_map(), Instant::now());
    std::iter::once(primary)
        .chain(backups.iter().map(String::as_str))
        .find(|url| {
            map.get(&canonical_base_url_key(url))
                .map_or(true, |st| st.unhealthy_until <= now && !st.is_probe_busy(now))
        })
        .unwrap_or(primary)
        .to_string()
}

fn record_success_in(map: &DashMap<String, DomainHealth>, base_url: &str) {
    let key = canonical_base_url_key(base_url);
    if !key.is_empty() {
        map.remove(&key);
    }
}

fn record_failure_in(map: &DashMap<String, DomainHealth>, base_url: &str, now: Instant) -> Option<(u8, u64)> {
    let key = canonical_base_url_key(base_url);
    if key.is_empty() {
        return None;
    }
    if map.len() >= HEALTH_MAP_SOFT_CAP {
        map.retain(|_, st| st.unhealthy_until > now);
    }
    let mut out = None;
    map.entry(key)
        .and_modify(|st| {
            // 并发在途请求在冷却期内滞后失败时不重复升级冷却阶梯
            if st.unhealthy_until > now && st.probe_started_at.is_none() {
                return;
            }
            let streak = st.fail_streak.saturating_add(1).min(3);
            let secs = cooldown_secs(streak);
            *st = DomainHealth { unhealthy_until: now + Duration::from_secs(secs), fail_streak: streak, probe_started_at: None };
            out = Some((streak, secs));
        })
        .or_insert_with(|| {
            let secs = cooldown_secs(1);
            out = Some((1, secs));
            DomainHealth { unhealthy_until: now + Duration::from_secs(secs), fail_streak: 1, probe_started_at: None }
        });
    out
}

/// 标记域名本次访问健康（清除冷却与连续失败计数）
#[inline]
pub fn record_success(base_url: &str) {
    record_success_in(health_map(), base_url);
}

/// 标记域名本次访问不可达（置入阶梯冷却 60s -> 180s -> 300s；仅冷却状态跃迁时常驻 warn 落盘，防并发刷屏）
pub fn record_failure(
    base_url: &str,
    primary: &str,
    next_hop: Option<(usize, usize)>,
    reason: impl std::fmt::Display,
) {
    if let Some((streak, secs)) = record_failure_in(health_map(), base_url, Instant::now()) {
        let safe = crate::relay::proxy::sanitize_error_message(&reason.to_string());
        let p = if base_url == primary { String::new() } else { format!("(主域={primary})") };
        let hop = next_hop.map_or_else(String::new, |(n, t)| format!(" -> 切备域({n}/{t})"));
        tracing::warn!(
            "[DomainPool] 域名不可达降权(阶梯{streak}, 冷却{secs}s) 域名={base_url}{p}{hop} 原因={safe}"
        );
    }
}

/// 清除指定一组域名的冷却记录（管理员修改/保存上游源或渠道预设时调用）
pub fn clear_health(urls: &[String]) {
    let map = health_map();
    for u in urls {
        let key = canonical_base_url_key(u);
        if !key.is_empty() {
            map.remove(&key);
        }
    }
}

/// 发送传输错误：`can_retry_post` 仅在「建连成功后的响应等待超时」时为 `false`（防慢模型 POST 重复提交双扣）；
/// 建连失败/建连超时及断连空回复/重置等网络故障均为 `true`，允许自动切备域容灾。
pub use super::ha::DispatchError as SendErr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SendPolicy {
    Idempotent,
    Post,
    MerchantPost,
}

impl SendPolicy {
    pub fn for_method(idempotent: bool) -> Self {
        if idempotent { Self::Idempotent } else { Self::Post }
    }
}

/// 跨主域名与备用域名自动容灾发送（单域名零开销短路，全站唯一切域入口）：
/// - `build` 按候选基址同步构建请求，`send` 执行发送（可挂 HA 超时，或直接传 [`plain_send`]）；成功返回实际命中基址与响应；
/// - 多域名按健康状态优先尝试，遇网关不可达状态码、网络传输故障（`can_retry_post`）或幂等超时自动标记冷却并切换下一域名；
///   非幂等 POST 遇响应等待超时或 504/524 仅降权不重发防双扣。
pub async fn send_built<B, S, Fut>(
    primary: &str,
    backups: &[String],
    policy: SendPolicy,
    mut build: B,
    send: S,
) -> Result<(String, reqwest::Response), SendErr>
where
    B: FnMut(&str) -> reqwest::RequestBuilder,
    S: Fn(reqwest::RequestBuilder) -> Fut,
    Fut: Future<Output = Result<reqwest::Response, SendErr>>,
{
    if backups.is_empty() {
        return send(build(primary))
            .await
            .map(|r| (primary.to_string(), r));
    }

    let idempotent = policy == SendPolicy::Idempotent;
    let candidates = ordered_base_urls(primary, backups);
    let total = candidates.len();
    let mut prior_dispatch = false;
    for (idx, base_url) in candidates.into_iter().enumerate() {
        let has_next = idx + 1 < total;
        match send(build(&base_url)).await {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if is_gateway_unreachable_status(code, idempotent) {
                    let switch = has_next && policy != SendPolicy::MerchantPost;
                    record_failure(&base_url, primary, switch.then_some((idx + 2, total)), format_args!("HTTP {code}"));
                    if switch {
                        prior_dispatch = true;
                        continue;
                    }
                    return Ok((base_url, resp));
                }
                if !idempotent && is_domain_degrade_status(code) {
                    // 非幂等 POST 遭遇 504/524 网关超时：不盲目重发防双扣，但降权该域名保护后续请求
                    record_failure(&base_url, primary, None, format_args!("HTTP {code}(非幂等POST降权不重发)"));
                    return Ok((base_url, resp));
                }
                record_success(&base_url);
                return Ok((base_url, resp));
            }
            Err(mut err) => {
                // 非响应等待超时的网络故障（建连失败/建连超时/断连空回复/重置）或幂等请求自动切域；非幂等 POST 响应等待超时仅降权不重发防双扣
                let will_retry = has_next && match policy {
                    SendPolicy::Idempotent => true,
                    SendPolicy::Post => err.can_retry_post,
                    SendPolicy::MerchantPost => err.not_sent,
                };
                record_failure(&base_url, primary, will_retry.then_some((idx + 2, total)), &err.message);
                if will_retry {
                    prior_dispatch |= !err.not_sent;
                    continue;
                }
                err.not_sent &= !prior_dispatch;
                return Err(err);
            }
        }
    }
    unreachable!("candidates is non-empty when backups is non-empty")
}

/// 直接发送（无 HA 超时包装），供 `send_built` 作为 `send` 参数
pub async fn plain_send(b: reqwest::RequestBuilder) -> Result<reqwest::Response, SendErr> {
    b.send().await.map_err(SendErr::from)
}

/// 渠道直接发送（无 HA 超时包装），复用 [`send_built`]
pub async fn send_channel<B: FnMut(&str) -> reqwest::RequestBuilder>(
    ch: &crate::models::Channel,
    idempotent: bool,
    build: B,
) -> Result<(String, reqwest::Response), String> {
    send_built(&ch.base_url, &ch.backup_base_urls, SendPolicy::for_method(idempotent), build, plain_send).await.map_err(Into::into)
}

/// 主中继 HA 渠道发送（强制非幂等 `idempotent = false` 防 POST 双扣），复用 [`send_built`]；
/// 多域名尝试结束后将最终发出的 `hit_url` 写入 `fail_buf`，同步外层 HA 轨迹与终败主日志。
pub async fn send_ha<B: FnMut(&str) -> (String, reqwest::RequestBuilder)>(
    ch: &crate::models::Channel,
    timeout_ctx: super::ha::HaTimeoutCtx,
    is_stream: bool,
    merchant_id: i64,
    fail_buf: &super::ha::HaFailBuf,
    mut build: B,
) -> Result<(String, String, reqwest::Response), SendErr> {
    let (mut last_url, mut switched) = (String::new(), false);
    let res = send_built(
        &ch.base_url,
        &ch.backup_base_urls,
        if merchant_id > 0 { SendPolicy::MerchantPost } else { SendPolicy::Post },
        |base| {
            switched |= !last_url.is_empty() || base != ch.base_url;
            let (u, req) = build(base);
            last_url = u;
            req
        },
        |b| timeout_ctx.send(b, is_stream),
    )
    .await;
    if switched && !last_url.is_empty() {
        let u = if res.is_ok() { last_url.clone() } else { std::mem::take(&mut last_url) };
        super::ha::HaAttempt::note_hit_url(fail_buf, u);
    }
    res.map(|(hit_base, resp)| (hit_base, last_url, resp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_backup_urls_dedups_strips_and_limits() {
        let backups = normalize_backup_base_urls(
            "https://API.example.com/v1/",
            &[
                "https://api.example.com".into(),       // duplicates primary after suffix strip
                "https://api2.example.com/api/v1/".into(),
                "https://API2.EXAMPLE.COM/".into(),     // duplicates backup #1
                "  ".into(),
                "https://api3.example.com:8443/v1".into(),
            ],
            true,
        )
        .expect("should normalize");
        assert_eq!(
            backups,
            vec![
                "https://api2.example.com".to_string(),
                "https://api3.example.com:8443".to_string(),
            ]
        );

        // Non-strip mode preserves custom path prefix for general channel_configs
        let general = normalize_backup_base_urls(
            "https://proxy1.example.com/openai",
            &[
                "https://proxy1.example.com/openai/".into(),
                "https://proxy2.example.com/openai/".into(),
            ],
            false,
        )
        .expect("general normalize");
        assert_eq!(general, vec!["https://proxy2.example.com/openai".to_string()]);

        // Invalid scheme rejected
        assert!(normalize_backup_base_urls("https://a.com", &["ftp://b.com".into()], false).is_err());

        // Over max cap rejected
        let too_many: Vec<String> = (1..=11).map(|i| format!("https://b{i}.example.com")).collect();
        assert!(normalize_backup_base_urls("https://a.example.com", &too_many, false).is_err());
    }

    #[test]
    fn health_state_machine_failover_single_flight_and_recovery() {
        let map = DashMap::new();
        let primary = "https://api1.example.com";
        let backups = vec![
            "https://api2.example.com".to_string(),
            "https://api3.example.com".to_string(),
        ];
        let t0 = Instant::now();

        // Initially healthy -> primary first
        assert_eq!(
            ordered_base_urls_in(&map, primary, &backups, t0),
            vec![
                "https://api1.example.com",
                "https://api2.example.com",
                "https://api3.example.com",
            ]
        );

        // Primary fails -> enters 60s cooldown, backup #1 moves to front, primary pushed to tail
        record_failure_in(&map, primary, t0);
        assert_eq!(
            ordered_base_urls_in(&map, primary, &backups, t0 + Duration::from_secs(10)),
            vec![
                "https://api2.example.com",
                "https://api3.example.com",
                "https://api1.example.com",
            ]
        );

        // After 61s cooldown expires -> first caller acquires single-flight probe for primary
        let t_probe = t0 + Duration::from_secs(61);
        assert_eq!(
            ordered_base_urls_in(&map, primary, &backups, t_probe),
            vec![
                "https://api1.example.com",
                "https://api2.example.com",
                "https://api3.example.com",
            ]
        );
        // Concurrent second caller sees probe busy -> stays on healthy backup #1 (no thundering herd)
        assert_eq!(
            ordered_base_urls_in(&map, primary, &backups, t_probe + Duration::from_secs(1)),
            vec![
                "https://api2.example.com",
                "https://api3.example.com",
                "https://api1.example.com",
            ]
        );

        // Probe succeeds -> primary fully restored
        record_success_in(&map, primary);
        assert_eq!(
            ordered_base_urls_in(&map, primary, &backups, t_probe + Duration::from_secs(2)),
            vec![
                "https://api1.example.com",
                "https://api2.example.com",
                "https://api3.example.com",
            ]
        );
    }

    #[test]
    fn gateway_status_classification_protects_non_idempotent_post() {
        assert!(is_gateway_unreachable_status(502, false));
        assert!(is_gateway_unreachable_status(503, false));
        assert!(is_gateway_unreachable_status(521, false));
        assert!(is_gateway_unreachable_status(522, false));
        assert!(is_gateway_unreachable_status(525, false));
        assert!(!is_gateway_unreachable_status(504, false));
        assert!(is_gateway_unreachable_status(504, true));
        assert!(!is_gateway_unreachable_status(524, false));
        assert!(is_gateway_unreachable_status(524, true));
        assert!(is_domain_degrade_status(504));
        assert!(!is_gateway_unreachable_status(400, true));
        assert!(!is_gateway_unreachable_status(401, true));
        assert!(!is_gateway_unreachable_status(429, true));
        assert!(!is_gateway_unreachable_status(500, true));
    }

    #[tokio::test]
    async fn send_built_retries_connect_err_but_not_timeout_on_post() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        const PRIMARY: &str = "https://post-retry-test-p1.invalid";
        const BACKUP: &str = "https://post-retry-test-b1.invalid";
        async fn run(policy: SendPolicy, can_retry_post: bool, msg: &'static str) -> (String, usize) {
            clear_health(&[PRIMARY.into(), BACKUP.into()]);
            let (client, hits) = (reqwest::Client::new(), AtomicUsize::new(0));
            let err = send_built(
                PRIMARY,
                &[BACKUP.into()],
                policy,
                |u| if policy == SendPolicy::Idempotent { client.get(u) } else { client.post(u) },
                |_| {
                    hits.fetch_add(1, Ordering::SeqCst);
                    async move { Err(SendErr { can_retry_post, ..msg.into() }) }
                },
            )
            .await
            .unwrap_err();
            (err.to_string(), hits.load(Ordering::SeqCst))
        }
        // 1. POST 建连失败切备域；2. POST 超时禁重发防双扣并降权主域；3. GET 超时立即切备域
        assert_eq!(run(SendPolicy::Post, true, "connect refused").await, ("connect refused".into(), 2));
        assert_eq!(run(SendPolicy::Post, false, "read timeout").await, ("read timeout".into(), 1));
        assert_eq!(preferred_base_url(PRIMARY, &[BACKUP.into()]), BACKUP);
        assert_eq!(run(SendPolicy::Idempotent, false, "read timeout").await, ("read timeout".into(), 2));
        assert_eq!(run(SendPolicy::MerchantPost, true, "connection reset").await, ("connection reset".into(), 1));
        clear_health(&[PRIMARY.into(), BACKUP.into()]);
    }
}
