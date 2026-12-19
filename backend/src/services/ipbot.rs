/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! IPBot 公开接口（https://ipbot.net/docs/api）服务端查询与内存缓存。
//!
//! 官方契约要点：
//! - 浏览器仅支持 ipbot.net 同源调用，第三方站点必须经自身服务端发起请求；
//! - 限流：单 IP 30 次/分钟、3000 次/天，触发 429 时响应携带 `Retry-After`；
//! - 私有、回环或保留地址上游直接返回 400，本模块在本地前置识别并直接返回归属说明。

use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;

const DEFAULT_API_BASE: &str = "https://api.ipbot.net/api";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const CACHE_TTL_SUCCESS: Duration = Duration::from_secs(6 * 3600);
const CACHE_TTL_CLIENT_ERR: Duration = Duration::from_secs(3600);
const CACHE_TTL_TRANSIENT_ERR: Duration = Duration::from_secs(60);
const MANUAL_REFRESH_MIN_AGE: Duration = Duration::from_secs(10);
const MAX_CACHE_ENTRIES: usize = 10_000;
/// 预留少量配额给单点详情点击，避免整页批量拉取顶满上游 30 次/分钟硬限流
const BATCH_RPM_SOFT_LIMIT: usize = 25;
const SINGLE_RPM_SOFT_LIMIT: usize = 29;
const BATCH_MAX_UNIQUE_IPS: usize = 100;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct IpbotFlags {
    pub residential: Option<bool>,
    pub datacenter: Option<bool>,
    pub mobile: Option<bool>,
    pub vpn: Option<bool>,
    pub proxy: Option<bool>,
    pub tor: Option<bool>,
    pub crawler: Option<bool>,
    pub abuser: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpbotHealthInfo {
    pub ip: String,
    pub checked_at: Option<String>,
    pub score: Option<i64>,
    pub status: String,
    pub country: Option<String>,
    pub region: Option<String>,
    pub city: Option<String>,
    pub isp: Option<String>,
    pub asn: Option<i64>,
    pub flags: IpbotFlags,
    pub region_label: String,
    pub is_private: bool,
    #[serde(default)]
    pub rate_limited: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpstreamHealthPayload {
    ip: Option<String>,
    checked_at: Option<String>,
    score: Option<i64>,
    status: Option<String>,
    country: Option<String>,
    region: Option<String>,
    city: Option<String>,
    isp: Option<String>,
    asn: Option<i64>,
    #[serde(default)]
    flags: IpbotFlags,
}

#[derive(Debug, Deserialize)]
struct UpstreamErrorPayload {
    error: Option<String>,
    message: Option<String>,
}

#[derive(Clone)]
struct CachedEntry {
    info: IpbotHealthInfo,
    fetched_at: Instant,
    ttl: Duration,
}

static HEALTH_CACHE: LazyLock<DashMap<String, CachedEntry>> = LazyLock::new(DashMap::new);
static UPSTREAM_SEMAPHORE: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(4));
static RPM_WINDOW: LazyLock<Mutex<VecDeque<Instant>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(32)));
static COOLDOWN_UNTIL_MS: AtomicI64 = AtomicI64::new(0);

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn api_base_url() -> String {
    std::env::var("IPBOT_API_BASE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_API_BASE.to_string())
}

pub fn normalize_lookup_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn parse_normalized_ip(raw: &str) -> Option<IpAddr> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let addr = trimmed
        .parse::<IpAddr>()
        .or_else(|_| {
            trimmed
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .ok_or(())
                .and_then(|inner| inner.parse::<IpAddr>().map_err(|_| ()))
        })
        .or_else(|_| trimmed.parse::<SocketAddr>().map(|sa| sa.ip()))
        .ok()?;

    match addr {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => Some(IpAddr::V4(v4)),
            None => Some(IpAddr::V6(v6)),
        },
        IpAddr::V4(v4) => Some(IpAddr::V4(v4)),
    }
}

fn classify_non_public_ip(ip: IpAddr) -> Option<(&'static str, &'static str, &'static str)> {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            if v4.is_loopback() {
                Some(("本地回环", "本地网络", "回环地址 (127.0.0.0/8)"))
            } else if v4.is_private() {
                Some(("内网地址", "局域网", "私有网段 (RFC 1918)"))
            } else if v4.is_link_local() {
                Some(("链路本地", "局域网", "链路本地地址 (169.254.0.0/16)"))
            } else if octets[0] == 100 && (octets[1] & 0xc0) == 64 {
                Some(("内网/保留", "专用网络", "运营商级 NAT (100.64.0.0/10)"))
            } else if octets[0] == 198 && (octets[1] & 0xfe) == 18 {
                Some((
                    "保留地址",
                    "专用网络",
                    "基准测试/代理虚拟网段 (198.18.0.0/15)",
                ))
            } else if v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || octets[0] == 0
                || octets[0] >= 240
            {
                Some(("保留地址", "保留网络", "特殊保留地址"))
            } else {
                None
            }
        }
        IpAddr::V6(v6) => {
            let seg0 = v6.segments()[0];
            let seg1 = v6.segments()[1];
            if v6.is_loopback() {
                Some(("本地回环", "本地网络", "IPv6 回环地址 (::1)"))
            } else if (seg0 & 0xfe00) == 0xfc00 {
                Some(("内网地址", "局域网", "IPv6 唯一本地地址 (fc00::/7)"))
            } else if v6.is_unicast_link_local() {
                Some(("链路本地", "局域网", "IPv6 链路本地地址 (fe80::/10)"))
            } else if v6.is_unspecified() || v6.is_multicast() || (seg0 == 0x2001 && seg1 == 0x0db8)
            {
                Some(("保留地址", "保留网络", "IPv6 特殊保留地址"))
            } else {
                None
            }
        }
    }
}

pub fn translate_country_zh(country: &str) -> &str {
    match country.trim() {
        "China" | "CN" => "中国",
        "Hong Kong" | "Hong Kong SAR" | "HK" => "中国香港",
        "Taiwan" | "Taiwan, Province of China" | "TW" => "中国台湾",
        "Macao" | "Macau" | "Macao SAR" | "MO" => "中国澳门",
        "United States" | "United States of America" | "US" => "美国",
        "Japan" | "JP" => "日本",
        "Singapore" | "SG" => "新加坡",
        "South Korea" | "Korea" | "Republic of Korea" | "KR" => "韩国",
        "United Kingdom" | "Great Britain" | "GB" | "UK" => "英国",
        "Germany" | "DE" => "德国",
        "France" | "FR" => "法国",
        "Canada" | "CA" => "加拿大",
        "Australia" | "AU" => "澳大利亚",
        "Russia" | "Russian Federation" | "RU" => "俄罗斯",
        "Netherlands" | "NL" => "荷兰",
        "Switzerland" | "CH" => "瑞士",
        "Sweden" | "SE" => "瑞典",
        "Finland" | "FI" => "芬兰",
        "Norway" | "NO" => "挪威",
        "Ireland" | "IE" => "爱尔兰",
        "Italy" | "IT" => "意大利",
        "Spain" | "ES" => "西班牙",
        "India" | "IN" => "印度",
        "Malaysia" | "MY" => "马来西亚",
        "Thailand" | "TH" => "泰国",
        "Vietnam" | "Viet Nam" | "VN" => "越南",
        "Indonesia" | "ID" => "印尼",
        "Philippines" | "PH" => "菲律宾",
        "United Arab Emirates" | "AE" => "阿联酋",
        "Saudi Arabia" | "SA" => "沙特",
        "Turkey" | "Türkiye" | "TR" => "土耳其",
        "Brazil" | "BR" => "巴西",
        "Mexico" | "MX" => "墨西哥",
        "Argentina" | "AR" => "阿根廷",
        "South Africa" | "ZA" => "南非",
        "New Zealand" | "NZ" => "新西兰",
        other => other,
    }
}

fn clean_opt(val: Option<String>) -> Option<String> {
    val.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn is_same_place(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let az = translate_country_zh(a);
    let bz = translate_country_zh(b);
    az == bz
        || (az == "中国香港" && b == "香港")
        || (az == "中国澳门" && b == "澳门")
        || (az == "中国台湾" && b == "台湾")
}

fn build_region_label(country: Option<&str>, region: Option<&str>, city: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(3);
    let mut raw_seen: Vec<&str> = Vec::with_capacity(3);

    if let Some(c) = country.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(translate_country_zh(c).to_string());
        raw_seen.push(c);
    }
    if let Some(r) = region.map(str::trim).filter(|s| !s.is_empty()) {
        if !raw_seen.iter().any(|prev| is_same_place(prev, r)) {
            parts.push(r.to_string());
            raw_seen.push(r);
        }
    }
    if let Some(ct) = city.map(str::trim).filter(|s| !s.is_empty()) {
        if !raw_seen.iter().any(|prev| is_same_place(prev, ct)) {
            parts.push(ct.to_string());
        }
    }

    if parts.is_empty() {
        "未知地区".to_string()
    } else {
        parts.join("·")
    }
}

fn try_acquire_rpm_slot(limit: usize) -> bool {
    if now_unix_ms() < COOLDOWN_UNTIL_MS.load(Ordering::Relaxed) {
        return false;
    }
    let Ok(mut guard) = RPM_WINDOW.lock() else {
        return true;
    };
    let now = Instant::now();
    let window = Duration::from_secs(60);
    while let Some(&front) = guard.front() {
        if now.duration_since(front) >= window {
            guard.pop_front();
        } else {
            break;
        }
    }
    if guard.len() >= limit {
        return false;
    }
    guard.push_back(now);
    true
}

fn mark_rate_limit_cooldown(retry_after_header: Option<&str>) {
    let secs: i64 = retry_after_header
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(10)
        .clamp(3, 120);
    // 叠加 2s 退避缓冲，符合官方文档 Retry-After + backoff 建议
    let until = now_unix_ms() + (secs + 2) * 1000;
    COOLDOWN_UNTIL_MS.fetch_max(until, Ordering::Relaxed);
}

fn maybe_prune_cache() {
    if HEALTH_CACHE.len() <= MAX_CACHE_ENTRIES {
        return;
    }
    HEALTH_CACHE.retain(|_, entry| entry.fetched_at.elapsed() < entry.ttl);
    if HEALTH_CACHE.len() > MAX_CACHE_ENTRIES {
        HEALTH_CACHE.clear();
    }
}

fn invalid_ip_info(raw: &str, msg: &str) -> IpbotHealthInfo {
    IpbotHealthInfo {
        ip: raw.trim().to_string(),
        checked_at: None,
        score: None,
        status: "unknown".to_string(),
        country: None,
        region: None,
        city: None,
        isp: None,
        asn: None,
        flags: IpbotFlags::default(),
        region_label: "未知地区".to_string(),
        is_private: false,
        rate_limited: false,
        error: Some(msg.to_string()),
    }
}

fn rate_limited_info(ip_str: &str) -> IpbotHealthInfo {
    IpbotHealthInfo {
        ip: ip_str.to_string(),
        checked_at: None,
        score: None,
        status: "unknown".to_string(),
        country: None,
        region: None,
        city: None,
        isp: None,
        asn: None,
        flags: IpbotFlags::default(),
        region_label: "待查询".to_string(),
        is_private: false,
        rate_limited: true,
        error: Some("IPBot 接口请求较频繁，请稍后重试".to_string()),
    }
}

async fn query_ip_internal(
    client: &reqwest::Client,
    raw_ip: &str,
    force_refresh: bool,
    rpm_limit: usize,
) -> IpbotHealthInfo {
    let Some(parsed_ip) = parse_normalized_ip(raw_ip) else {
        return invalid_ip_info(raw_ip, "无效的 IP 地址格式");
    };
    let canonical_ip = parsed_ip.to_string();

    if let Some((label, country, region)) = classify_non_public_ip(parsed_ip) {
        return IpbotHealthInfo {
            ip: canonical_ip,
            checked_at: None,
            score: None,
            status: "unknown".to_string(),
            country: Some(country.to_string()),
            region: Some(region.to_string()),
            city: None,
            isp: None,
            asn: None,
            flags: IpbotFlags::default(),
            region_label: label.to_string(),
            is_private: true,
            rate_limited: false,
            error: None,
        };
    }

    if let Some(cached) = HEALTH_CACHE.get(&canonical_ip) {
        let age = cached.fetched_at.elapsed();
        if age < cached.ttl && (!force_refresh || age < MANUAL_REFRESH_MIN_AGE) {
            return cached.info.clone();
        }
    }

    if !try_acquire_rpm_slot(rpm_limit) {
        if let Some(stale) = HEALTH_CACHE.get(&canonical_ip) {
            return stale.info.clone();
        }
        return rate_limited_info(&canonical_ip);
    }

    let _permit = UPSTREAM_SEMAPHORE.acquire().await.ok();
    // 拿到并发许可后再复查一次缓存，合并同 IP 并发请求
    if !force_refresh {
        if let Some(cached) = HEALTH_CACHE.get(&canonical_ip) {
            if cached.fetched_at.elapsed() < cached.ttl {
                return cached.info.clone();
            }
        }
    }

    let url = format!("{}/ip/health", api_base_url());
    let resp = match client
        .get(&url)
        .query(&[("ip", canonical_ip.as_str())])
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::USER_AGENT, "TokensByte-Admin/1.0")
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("IPBot 查询请求异常 ({}): {}", canonical_ip, e);
            let info = invalid_ip_info(&canonical_ip, "连接 IPBot 服务超时或网络异常");
            maybe_prune_cache();
            HEALTH_CACHE.insert(
                canonical_ip,
                CachedEntry {
                    info: info.clone(),
                    fetched_at: Instant::now(),
                    ttl: CACHE_TTL_TRANSIENT_ERR,
                },
            );
            return info;
        }
    };

    let status = resp.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok());
        mark_rate_limit_cooldown(retry_after);
        if let Some(stale) = HEALTH_CACHE.get(&canonical_ip) {
            return stale.info.clone();
        }
        return rate_limited_info(&canonical_ip);
    }

    let body_bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!("IPBot 响应读取异常 ({}): {}", canonical_ip, e);
            return invalid_ip_info(&canonical_ip, "读取 IPBot 响应失败");
        }
    };

    if !status.is_success() {
        let upstream_msg = serde_json::from_slice::<UpstreamErrorPayload>(&body_bytes)
            .ok()
            .and_then(|p| p.error.or(p.message))
            .unwrap_or_else(|| format!("IPBot 返回 HTTP {}", status.as_u16()));
        let is_priv = status == reqwest::StatusCode::BAD_REQUEST
            && (upstream_msg.contains("私有")
                || upstream_msg.contains("回环")
                || upstream_msg.contains("保留"));
        let info = IpbotHealthInfo {
            ip: canonical_ip.clone(),
            checked_at: None,
            score: None,
            status: "unknown".to_string(),
            country: None,
            region: None,
            city: None,
            isp: None,
            asn: None,
            flags: IpbotFlags::default(),
            region_label: if is_priv {
                "保留地址".to_string()
            } else {
                "未知地区".to_string()
            },
            is_private: is_priv,
            rate_limited: false,
            error: Some(upstream_msg),
        };
        let ttl = if status.is_client_error() {
            CACHE_TTL_CLIENT_ERR
        } else {
            CACHE_TTL_TRANSIENT_ERR
        };
        maybe_prune_cache();
        HEALTH_CACHE.insert(
            canonical_ip,
            CachedEntry {
                info: info.clone(),
                fetched_at: Instant::now(),
                ttl,
            },
        );
        return info;
    }

    match serde_json::from_slice::<UpstreamHealthPayload>(&body_bytes) {
        Ok(payload) => {
            let country = clean_opt(payload.country);
            let region = clean_opt(payload.region);
            let city = clean_opt(payload.city);
            let isp = clean_opt(payload.isp);
            let region_label =
                build_region_label(country.as_deref(), region.as_deref(), city.as_deref());
            let info = IpbotHealthInfo {
                ip: clean_opt(payload.ip).unwrap_or_else(|| canonical_ip.clone()),
                checked_at: clean_opt(payload.checked_at),
                score: payload.score,
                status: clean_opt(payload.status).unwrap_or_else(|| "unknown".to_string()),
                country,
                region,
                city,
                isp,
                asn: payload.asn,
                flags: payload.flags,
                region_label,
                is_private: false,
                rate_limited: false,
                error: None,
            };
            maybe_prune_cache();
            HEALTH_CACHE.insert(
                canonical_ip,
                CachedEntry {
                    info: info.clone(),
                    fetched_at: Instant::now(),
                    ttl: CACHE_TTL_SUCCESS,
                },
            );
            info
        }
        Err(e) => {
            tracing::warn!("IPBot JSON 解析失败 ({}): {}", canonical_ip, e);
            invalid_ip_info(&canonical_ip, "解析 IPBot 数据格式失败")
        }
    }
}

pub async fn lookup_single(
    client: &reqwest::Client,
    raw_ip: &str,
    force_refresh: bool,
) -> IpbotHealthInfo {
    query_ip_internal(client, raw_ip, force_refresh, SINGLE_RPM_SOFT_LIMIT).await
}

pub async fn lookup_batch(
    client: &reqwest::Client,
    raw_ips: &[String],
) -> HashMap<String, IpbotHealthInfo> {
    let mut unique_keys: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for raw in raw_ips {
        let key = normalize_lookup_key(raw);
        if key.is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        unique_keys.push((key, raw.trim().to_string()));
        if unique_keys.len() >= BATCH_MAX_UNIQUE_IPS {
            break;
        }
    }

    let mut handles = Vec::with_capacity(unique_keys.len());
    for (key, raw) in unique_keys {
        let client_clone = client.clone();
        handles.push(tokio::spawn(async move {
            let info = query_ip_internal(&client_clone, &raw, false, BATCH_RPM_SOFT_LIMIT).await;
            (key, info)
        }));
    }

    let mut result = HashMap::with_capacity(handles.len());
    for handle in handles {
        if let Ok((key, info)) = handle.await {
            result.insert(key, info);
        }
    }
    result
}

/// 提取适合落库持久化的有效归属地标签（排除限流占位、瞬时报错与未知空标签）。
pub fn persistable_region_from_info(info: &IpbotHealthInfo) -> Option<String> {
    if info.rate_limited {
        return None;
    }
    if info.error.is_some() && !info.is_private {
        return None;
    }
    let label = info.region_label.trim();
    if label.is_empty() || label == "未知地区" || label == "待查询" {
        return None;
    }
    Some(label.to_string())
}

pub async fn resolve_persistable_region(
    client: &reqwest::Client,
    raw_ip: &str,
    force_refresh: bool,
) -> Option<String> {
    let info = lookup_single(client, raw_ip, force_refresh).await;
    persistable_region_from_info(&info)
}

/// 异步将已解析出的 `(ip, region)` 批量回写至 `users` 表的注册地址与最后活跃地址字段。
pub fn spawn_backfill_ip_regions(db: crate::db::Database, pairs: Vec<(String, String)>) {
    if pairs.is_empty() {
        return;
    }
    tokio::spawn(async move {
        let sql_reg = db.format_query(
            "UPDATE users SET register_ip_region = ? \
             WHERE LOWER(BTRIM(COALESCE(register_ip, ''))) = LOWER(?) AND COALESCE(register_ip_region, '') <> ?",
        );
        let sql_active = db.format_query(
            "UPDATE users SET last_active_ip_region = ? \
             WHERE LOWER(BTRIM(COALESCE(last_active_ip, ''))) = LOWER(?) AND COALESCE(last_active_ip_region, '') <> ?",
        );
        for (ip, region) in pairs {
            let trimmed_ip = ip.trim();
            if trimmed_ip.is_empty() || region.is_empty() {
                continue;
            }
            let _ = sqlx::query(&sql_reg)
                .bind(&region)
                .bind(trimmed_ip)
                .bind(&region)
                .execute(&db.pool)
                .await;
            let _ = sqlx::query(&sql_active)
                .bind(&region)
                .bind(trimmed_ip)
                .bind(&region)
                .execute(&db.pool)
                .await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_normalized_ip_handles_ipv4_ipv6_mapped_and_ports() {
        assert_eq!(
            parse_normalized_ip("223.5.5.5").map(|ip| ip.to_string()),
            Some("223.5.5.5".to_string())
        );
        assert_eq!(
            parse_normalized_ip(" ::ffff:223.5.5.5 ").map(|ip| ip.to_string()),
            Some("223.5.5.5".to_string())
        );
        assert_eq!(
            parse_normalized_ip("223.5.5.5:8080").map(|ip| ip.to_string()),
            Some("223.5.5.5".to_string())
        );
        assert_eq!(
            parse_normalized_ip("[2400:3200::1]:443").map(|ip| ip.to_string()),
            Some("2400:3200::1".to_string())
        );
        assert_eq!(parse_normalized_ip("not-an-ip"), None);
    }

    #[test]
    fn classify_non_public_ip_identifies_local_and_private_ranges() {
        for priv_ip in [
            "127.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "192.168.1.5",
            "10.0.0.8",
            "172.16.10.2",
            "100.64.0.1",
            "198.18.0.5",
            "fc00::1",
            "fe80::1",
        ] {
            let parsed = parse_normalized_ip(priv_ip).expect(priv_ip);
            assert!(
                classify_non_public_ip(parsed).is_some(),
                "expected {priv_ip} to be classified as non-public"
            );
        }
        for pub_ip in ["223.5.5.5", "8.8.8.8", "2400:3200::1"] {
            let parsed = parse_normalized_ip(pub_ip).expect(pub_ip);
            assert!(
                classify_non_public_ip(parsed).is_none(),
                "expected {pub_ip} to be classified as public"
            );
        }
    }

    #[test]
    fn build_region_label_translates_and_deduplicates_segments() {
        assert_eq!(
            build_region_label(Some("China"), Some("浙江省"), Some("杭州市")),
            "中国·浙江省·杭州市"
        );
        assert_eq!(
            build_region_label(Some("China"), Some("北京市"), Some("北京市")),
            "中国·北京市"
        );
        assert_eq!(
            build_region_label(Some("Singapore"), Some("Singapore"), Some("Singapore")),
            "新加坡"
        );
        assert_eq!(
            build_region_label(Some("Hong Kong"), Some("Hong Kong"), Some("香港")),
            "中国香港"
        );
        assert_eq!(
            build_region_label(
                Some("United States"),
                Some("California"),
                Some("Mountain View")
            ),
            "美国·California·Mountain View"
        );
        assert_eq!(build_region_label(None, None, None), "未知地区");
    }

    #[test]
    fn upstream_health_payload_deserializes_full_and_nullable_fields() {
        let sample = r#"{
            "asn": 37963,
            "checked_at": "2026-11-10T19:43:53.9666732Z",
            "city": "杭州市",
            "country": "China",
            "flags": {
                "abuser": false,
                "crawler": false,
                "datacenter": true,
                "mobile": false,
                "proxy": false,
                "residential": false,
                "tor": false,
                "vpn": false
            },
            "ip": "223.5.5.5",
            "isp": "阿里",
            "region": "浙江省",
            "score": 100,
            "status": "good"
        }"#;
        let parsed: UpstreamHealthPayload = serde_json::from_str(sample).unwrap();
        assert_eq!(parsed.asn, Some(37963_i64));
        assert_eq!(parsed.score, Some(100_i64));
        assert_eq!(parsed.flags.datacenter, Some(true));
        assert_eq!(parsed.flags.vpn, Some(false));

        let unknown_sample = r#"{
            "asn": null,
            "checked_at": "2026-11-10T19:43:53Z",
            "city": null,
            "country": null,
            "flags": {
                "abuser": null,
                "crawler": null,
                "datacenter": null,
                "mobile": null,
                "proxy": null,
                "residential": null,
                "tor": null,
                "vpn": null
            },
            "ip": "203.0.113.9",
            "isp": null,
            "region": null,
            "score": null,
            "status": "unknown"
        }"#;
        let parsed_unknown: UpstreamHealthPayload = serde_json::from_str(unknown_sample).unwrap();
        assert_eq!(parsed_unknown.score, None);
        assert_eq!(parsed_unknown.asn, None);
        assert_eq!(parsed_unknown.flags.vpn, None);
    }

    #[test]
    fn persistable_region_filters_placeholders_and_keeps_valid_labels() {
        let mut info = invalid_ip_info("8.8.8.8", "timeout");
        assert_eq!(persistable_region_from_info(&info), None);

        info.error = None;
        info.region_label = "未知地区".to_string();
        assert_eq!(persistable_region_from_info(&info), None);

        info.region_label = "中国·北京市".to_string();
        assert_eq!(
            persistable_region_from_info(&info),
            Some("中国·北京市".to_string())
        );

        let limited = rate_limited_info("8.8.8.8");
        assert_eq!(persistable_region_from_info(&limited), None);
    }
}
