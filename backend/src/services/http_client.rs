/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 全局出站 HTTP 客户端：连接层容错 + 连接池复用。
//! 不设 Client 级总超时，避免切断长流式；非流式在请求级使用 [`with_upstream_timeout`]。

use std::sync::OnceLock;
use std::time::Duration;

fn env_secs(key: &str, default: u64) -> Duration {
    Duration::from_secs(
        std::env::var(key)
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|&n| n > 0)
            .unwrap_or(default),
    )
}

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(default)
}

pub(crate) fn download_timeout() -> Duration {
    static TIMEOUT: OnceLock<Duration> = OnceLock::new();
    *TIMEOUT.get_or_init(|| env_secs("HTTP_DOWNLOAD_TIMEOUT_SECS", 600))
}

fn is_forbidden_hostname(clean_host: &str) -> bool {
    clean_host.is_empty()
        || clean_host.eq_ignore_ascii_case("localhost")
        || clean_host.ends_with(".local")
        || clean_host.ends_with(".internal")
        || clean_host.ends_with(".lan")
        || (!clean_host.contains('.') && clean_host.parse::<std::net::IpAddr>().is_err())
}

fn is_safe_redirect_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "http" && url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if allow_private_outbound() {
        return true;
    }
    let clean_host = host.trim_matches(['[', ']']).trim_end_matches('.');
    if is_forbidden_hostname(clean_host) {
        return false;
    }
    if let Ok(ip) = clean_host.parse::<std::net::IpAddr>() {
        return !is_private_ip(ip);
    }
    true
}

fn safe_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("too many redirects");
        }
        if !is_safe_redirect_url(attempt.url()) {
            return attempt.error("redirect to private or unsafe host blocked");
        }
        attempt.follow()
    })
}

/// 出站 Client 公共基线（低延迟、建连超时、keepalive、空闲回收、防重定向 SSRF）。
pub fn outbound_client_builder() -> reqwest::ClientBuilder {
    let keepalive = env_secs("HTTP_TCP_KEEPALIVE_SECS", 15);
    let builder = reqwest::Client::builder()
        .redirect(safe_redirect_policy())
        .tcp_nodelay(true)
        .tcp_keepalive(keepalive)
        .tcp_keepalive_interval(Duration::from_secs(5))
        .tcp_keepalive_retries(6)
        .connect_timeout(env_secs("HTTP_CONNECT_TIMEOUT_SECS", 10))
        .pool_idle_timeout(env_secs("HTTP_POOL_IDLE_TIMEOUT_SECS", 45))
        .pool_max_idle_per_host(env_usize("HTTP_POOL_MAX_IDLE_PER_HOST", 100));

    // 覆盖 reqwest 0.12 默认的 15s/15s/3 + Linux TCP_USER_TIMEOUT=30s（单次探测丢包即在 30s 被内核 RST）：
    // Linux 下 TCP_USER_TIMEOUT 会覆盖 TCP_KEEPCNT，按 keepalive + 5s*6 派生（默认 45s）保证发满 6 次探测，
    // 且无论 HTTP_TCP_KEEPALIVE_SECS 如何调整都不会再次退化为单包误杀。
    #[cfg(any(target_os = "android", target_os = "fuchsia", target_os = "linux"))]
    let builder = builder.tcp_user_timeout(keepalive.saturating_add(Duration::from_secs(30)));

    builder
}

/// AppState 共享客户端：无全局 request timeout（流式安全）。
pub fn build_outbound_client() -> reqwest::Client {
    outbound_client_builder().build().unwrap_or_else(|e| {
        tracing::warn!("出站 HTTP Client 构建失败，降级为最小安全配置: {}", e);
        reqwest::Client::builder()
            .redirect(safe_redirect_policy())
            .tcp_nodelay(true)
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn pool_max_lifetime() -> Duration {
    static MAX_LIFE: OnceLock<Duration> = OnceLock::new();
    *MAX_LIFE.get_or_init(|| env_secs("HTTP_POOL_MAX_LIFETIME_SECS", 600))
}

struct RotatingClient {
    slot: std::sync::RwLock<(std::time::Instant, reqwest::Client)>,
    build: fn() -> reqwest::Client,
}

impl RotatingClient {
    fn new(build: fn() -> reqwest::Client) -> Self {
        Self {
            slot: std::sync::RwLock::new((std::time::Instant::now(), build())),
            build,
        }
    }

    /// 距上次建池已满 `min_age` 时原子切换新连接池，防并发惊群；旧池随在途流式请求自然排空。
    fn rotate_if_aged(&self, min_age: Duration) -> (reqwest::Client, bool) {
        if let Ok(guard) = self.slot.read() {
            if guard.0.elapsed() < min_age {
                return (guard.1.clone(), false);
            }
        }
        let mut guard = self.slot.write().unwrap_or_else(|e| e.into_inner());
        let rotated = guard.0.elapsed() >= min_age;
        if rotated {
            guard.1 = (self.build)();
            guard.0 = std::time::Instant::now();
        }
        (guard.1.clone(), rotated)
    }
}

fn relay_pool(safe_public: bool) -> &'static RotatingClient {
    static NORMAL: OnceLock<RotatingClient> = OnceLock::new();
    static SAFE: OnceLock<RotatingClient> = OnceLock::new();
    if safe_public {
        SAFE.get_or_init(|| RotatingClient::new(build_safe_outbound_client))
    } else {
        NORMAL.get_or_init(|| RotatingClient::new(build_outbound_client))
    }
}

/// 中继共享出站客户端：按 `HTTP_POOL_MAX_LIFETIME_SECS`（默认 600s）惰性换池防僵尸连接死保活。
#[inline]
pub fn relay_outbound_client(safe_public: bool) -> reqwest::Client {
    relay_pool(safe_public)
        .rotate_if_aged(pool_max_lifetime())
        .0
}

/// 上游疑似边缘节点切流/解绑（网关 5xx 或非 JSON 403）时按 30s 防抖间隔原子换池，强制重查 DNS 并新建连接。
pub fn evict_relay_pool_on_edge_error(safe_public: bool, status: u16, body: &str) {
    let is_edge = matches!(status, 502 | 503 | 504 | 520..=526 | 530)
        || (status == 403 && !body.trim_start().starts_with('{'));
    if is_edge
        && relay_pool(safe_public)
            .rotate_if_aged(Duration::from_secs(30))
            .1
    {
        crate::relay_debug!(
            "[HttpPool] 触发中继出站连接池刷新 safe_public={} status={}",
            safe_public,
            status
        );
    }
}

/// 非流式上游默认总超时（默认 1800s，`HTTP_UPSTREAM_TIMEOUT_SECS` 可覆盖）。
pub fn upstream_timeout_duration() -> Duration {
    static TIMEOUT: OnceLock<Duration> = OnceLock::new();
    *TIMEOUT.get_or_init(|| env_secs("HTTP_UPSTREAM_TIMEOUT_SECS", 1800))
}

/// 使用显式超时（HA 备渠按剩余墙钟预算收紧时用）。
#[inline]
pub fn with_timeout(
    builder: reqwest::RequestBuilder,
    timeout: Duration,
) -> reqwest::RequestBuilder {
    builder.timeout(timeout)
}

/// 非流式上游防挂死总超时（默认 1800s）。
#[inline]
pub fn with_upstream_timeout(builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    with_timeout(builder, upstream_timeout_duration())
}

/// 仅在 `apply` 为 true 时挂显式超时（流式传 false，避免切断 SSE）。
#[inline]
pub fn with_timeout_if(
    builder: reqwest::RequestBuilder,
    apply: bool,
    timeout: Duration,
) -> reqwest::RequestBuilder {
    if apply {
        with_timeout(builder, timeout)
    } else {
        builder
    }
}

/// 资源下载类请求超时（默认 600s，`HTTP_DOWNLOAD_TIMEOUT_SECS` 可覆盖）。
#[inline]
pub fn with_download_timeout(builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    with_timeout(builder, download_timeout())
}

fn max_download_bytes() -> usize {
    static MAX_BYTES: OnceLock<usize> = OnceLock::new();
    *MAX_BYTES.get_or_init(|| env_usize("HTTP_MAX_DOWNLOAD_MB", 300) * 1024 * 1024)
}

fn allow_private_outbound() -> bool {
    static ALLOW: OnceLock<bool> = OnceLock::new();
    *ALLOW.get_or_init(|| {
        std::env::var("SSRF_ALLOW_PRIVATE_IP")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

/// 检查 IP 是否为本地回环、内网私有地址或云元数据地址（杜绝 SSRF）
#[inline]
fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.octets()[0] == 0
                // RFC 6598 CGNAT (100.64.0.0/10)，涵盖阿里云 (100.100.100.200) 与火山引擎 (100.96.0.96) 云元数据服务
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64)
        }
        std::net::IpAddr::V6(v6) => {
            let seg = v6.segments();
            // 阻断 IPv4 兼容地址 (::/96)、NAT64 (64:ff9b::/96, 64:ff9b:1::/48)、Teredo (2001:0::/32) 与内嵌私网 IPv4 的 6to4 (2002::/16)
            let is_ipv4_compat = seg[0..6] == [0, 0, 0, 0, 0, 0];
            let is_nat64 = seg[0] == 0x0064
                && seg[1] == 0xff9b
                && (seg[2..6] == [0, 0, 0, 0] || seg[2] == 0x0001);
            let is_teredo = seg[0] == 0x2001 && seg[1] == 0x0000;
            let is_6to4_private = seg[0] == 0x2002 && {
                let embedded = std::net::Ipv4Addr::new(
                    (seg[1] >> 8) as u8,
                    (seg[1] & 0xff) as u8,
                    (seg[2] >> 8) as u8,
                    (seg[2] & 0xff) as u8,
                );
                is_private_ip(std::net::IpAddr::V4(embedded))
            };
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unicast_link_local()
                || (seg[0] & 0xfe00) == 0xfc00
                || is_ipv4_compat
                || is_nat64
                || is_teredo
                || is_6to4_private
                || v6
                    .to_ipv4_mapped()
                    .map(|v4| is_private_ip(std::net::IpAddr::V4(v4)))
                    .unwrap_or(false)
        }
    }
}

#[inline]
fn is_fake_ipv4(ip: std::net::IpAddr) -> bool {
    matches!(
        ip,
        std::net::IpAddr::V4(v4) if v4.octets()[0] == 198 && (v4.octets()[1] & 0xfe) == 18
    )
}

#[inline]
fn is_ula_ipv6(ip: std::net::IpAddr) -> bool {
    matches!(
        ip,
        std::net::IpAddr::V6(v6) if (v6.segments()[0] & 0xfe00) == 0xfc00
    )
}

struct SafePublicDnsResolver;

impl reqwest::dns::Resolve for SafePublicDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let clean_host = host.trim_matches(['[', ']']).trim_end_matches('.');
            if !allow_private_outbound() && is_forbidden_hostname(clean_host) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "unsafe outbound hostname blocked",
                )
                .into());
            }
            let resolved: Vec<std::net::SocketAddr> =
                tokio::net::lookup_host((clean_host, 0)).await?.collect();
            if allow_private_outbound() {
                let addrs: reqwest::dns::Addrs = Box::new(resolved.into_iter());
                return Ok(addrs);
            }
            let ips: Vec<std::net::IpAddr> = resolved.iter().map(|a| a.ip()).collect();
            if !hostname_addrs_are_safe(&ips) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "outbound target resolved to private or metadata IP",
                )
                .into());
            }
            let safe_addrs: Vec<std::net::SocketAddr> = resolved
                .into_iter()
                .filter(|a| !is_private_ip(a.ip()))
                .collect();
            if safe_addrs.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "no safe public IP available",
                )
                .into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(safe_addrs.into_iter());
            Ok(addrs)
        })
    }
}

fn build_safe_outbound_client() -> reqwest::Client {
    outbound_client_builder()
        .dns_resolver(std::sync::Arc::new(SafePublicDnsResolver))
        .build()
        .expect("SafePublicDnsResolver HTTP client initialization failed")
}

/// 严格公网隔离出站客户端：挂载自定义 DNS 解析器与重定向守卫，在每次建连及每次 30x 跳转解析时
/// 原子校验并锁定已通过校验的公网 SocketAddr，根除 DNS Rebinding 与域名跳转 SSRF。
pub fn safe_outbound_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(build_safe_outbound_client)
}

/// 支付签名绑定请求路径和已登记端点，禁止 30x 将签名或收款数据带往其他目的地。
pub fn signed_endpoint_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| outbound_client_builder()
        .dns_resolver(std::sync::Arc::new(SafePublicDnsResolver))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build().expect("signed endpoint client initialization failed"))
}

/// 统一出站 URL 快速静态预检（零网络 DNS 开销）：校验 HTTP/HTTPS 协议、禁用主机名及字面量私网 IP。
/// 专供紧接 `safe_outbound_client()` 的调用路径使用——字面量 IP 不会经过 reqwest 的 DNS 解析器，
/// 因此由此函数在纳秒级拦截字面量私网 IP，而域名则交由 `SafePublicDnsResolver` 单次原子解析并校验。
#[inline]
pub fn is_safe_outbound_url_fast(url_str: &str) -> bool {
    reqwest::Url::parse(url_str).is_ok_and(|u| is_safe_redirect_url(&u))
}

/// 统一出站 URL 安全检查：仅允许合法公网 HTTP/HTTPS 请求，严禁内网与私有 IP 探测。
/// 可通过环境变量 `SSRF_ALLOW_PRIVATE_IP=true` 临时放行内网（用于离线机房或纯内网环境）。
pub async fn is_safe_outbound_url(url_str: &str) -> bool {
    let Some(url) = reqwest::Url::parse(url_str).ok().filter(is_safe_redirect_url) else {
        return false;
    };
    let clean_host = url.host_str().unwrap_or("").trim_matches(['[', ']']).trim_end_matches('.');
    if allow_private_outbound() || clean_host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    let port = url.port_or_known_default().unwrap_or(80);
    tokio::net::lookup_host((clean_host, port))
        .await
        .is_ok_and(|addrs| hostname_addrs_are_safe(&addrs.map(|a| a.ip()).collect::<Vec<_>>()))
}

/// 常规公网域名要求全部解析结果（IPv4 与 IPv6）均为非私网公网地址；
/// 本机代理 TUN fake-ip 会同时给出 198.18.0.0/15 与 fc00::/7，特判放行 IPv4（建连层同时剥离私网 IPv6）。
fn hostname_addrs_are_safe(addrs: &[std::net::IpAddr]) -> bool {
    if addrs.is_empty() {
        return false;
    }
    let ipv4: Vec<std::net::IpAddr> = addrs.iter().copied().filter(|ip| ip.is_ipv4()).collect();
    let ipv6: Vec<std::net::IpAddr> = addrs.iter().copied().filter(|ip| ip.is_ipv6()).collect();
    if !ipv4.is_empty()
        && ipv4.iter().all(|ip| is_fake_ipv4(*ip))
        && ipv6.iter().all(|ip| is_ula_ipv6(*ip))
    {
        return true;
    }
    addrs.iter().all(|ip| !is_private_ip(*ip))
}

/// GET 下载完整响应体（带 SSRF 安全检查、瞬时故障重试/断点续传与流式大小上限防护，防止 OOM）。Playground / TOS 等共用。
/// 默认上限 300 MB，可通过环境变量 `HTTP_MAX_DOWNLOAD_MB` 自定义配置。
pub async fn download_bytes(url: &str) -> Result<Vec<u8>, String> {
    if !is_safe_outbound_url_fast(url) {
        return Err("出站目标地址受限".to_string());
    }
    let max_bytes = max_download_bytes();
    let limit_err = || format!("远程资源超出大小限制 (最大 {} MB)", max_bytes / 1024 / 1024);
    let mut buf = Vec::new();
    const MAX_RETRY: u32 = 2;

    for attempt in 0..=MAX_RETRY {
        if attempt > 0 {
            let backoff_ms = if attempt == 1 { 300 } else { 800 };
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
        }
        let mut req = with_download_timeout(safe_outbound_client().get(url));
        if !buf.is_empty() {
            req = req.header(reqwest::header::RANGE, format!("bytes={}-", buf.len()));
        }
        let mut resp = match req.send().await {
            Ok(r) => r,
            Err(_) if attempt < MAX_RETRY => continue,
            Err(e) => return Err(format!("请求失败: {:?}", e.without_url())),
        };
        let status = resp.status();
        if !status.is_success() {
            if (matches!(status.as_u16(), 408 | 429) || status.is_server_error())
                && attempt < MAX_RETRY
            {
                continue;
            }
            return Err(format!("HTTP {status}"));
        }
        if status != reqwest::StatusCode::PARTIAL_CONTENT {
            buf.clear();
        }
        let rem = resp.content_length().unwrap_or(0) as usize;
        if buf.len() + rem > max_bytes {
            return Err(limit_err());
        }
        if buf.is_empty() && rem > 0 {
            buf.reserve(rem.min(16 * 1024 * 1024));
        }
        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if buf.len() + chunk.len() > max_bytes {
                        return Err(limit_err());
                    }
                    buf.extend_from_slice(&chunk);
                }
                Ok(None) => return Ok(buf),
                Err(_) if attempt < MAX_RETRY => break,
                Err(e) => return Err(format!("{:?}", e.without_url())),
            }
        }
    }
    unreachable!()
}

/// 流式打开安全的公网下载响应（带 SSRF 校验与 Content-Length 上限检查，不将整文件缓冲到堆内存防 OOM）。
pub async fn open_safe_download_stream(url: &str) -> Result<reqwest::Response, String> {
    if !is_safe_outbound_url_fast(url) {
        return Err("出站目标地址受限".to_string());
    }
    let max_bytes = max_download_bytes() as u64;
    let resp = with_download_timeout(safe_outbound_client().get(url))
        .send()
        .await
        .map_err(|e| format!("请求失败: {:?}", e.without_url()))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    if resp.content_length().is_some_and(|len| len > max_bytes) {
        return Err(format!(
            "远程资源超出大小限制 (最大 {} MB)",
            max_bytes / 1024 / 1024
        ));
    }
    Ok(resp)
}

/// 判断文件头部字节是否疑似可执行标记语言（HTML / SVG / XML / Script），
/// 用于阻断直传或代理上传时将恶意脚本伪装成媒体文件托管至对象存储（防存储型 XSS）。
pub fn looks_like_active_markup(bytes: &[u8]) -> bool {
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let head = trimmed.trim_ascii_start();
    if head.is_empty() {
        return false;
    }
    let sample = &head[..head.len().min(512)];
    let lower = String::from_utf8_lossy(sample).to_ascii_lowercase();
    lower.starts_with("<!doctype")
        || lower.starts_with("<html")
        || lower.starts_with("<svg")
        || lower.starts_with("<script")
        || lower.starts_with("<?xml")
        || lower.starts_with("<iframe")
        || lower.starts_with("<body")
        || lower.contains("<script")
        || lower.contains("<svg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_private_ip() {
        assert!(is_private_ip("127.0.0.1".parse().unwrap()));
        assert!(is_private_ip("10.0.0.1".parse().unwrap()));
        assert!(is_private_ip("192.168.1.1".parse().unwrap()));
        assert!(is_private_ip("169.254.169.254".parse().unwrap()));
        assert!(is_private_ip("100.100.100.200".parse().unwrap()));
        assert!(is_private_ip("100.96.0.96".parse().unwrap()));
        assert!(!is_private_ip("8.8.8.8".parse().unwrap()));

        assert!(is_private_ip("::1".parse().unwrap()));
        assert!(is_private_ip("::".parse().unwrap()));
        assert!(is_private_ip("fe80::1".parse().unwrap()));
        assert!(is_private_ip("fc00::1".parse().unwrap()));
        assert!(is_private_ip("fd12:3456:789a::1".parse().unwrap()));
        assert!(is_private_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(is_private_ip("::ffff:192.168.1.1".parse().unwrap()));
        assert!(!is_private_ip("2001:4860:4860::8888".parse().unwrap()));
    }

    #[test]
    fn fake_ip_ipv6_does_not_veto_public_ipv4() {
        let fake_v4: std::net::IpAddr = "198.18.0.141".parse().unwrap();
        let fake_v6: std::net::IpAddr = "fdfe:dcba:9876::8c".parse().unwrap();
        assert!(hostname_addrs_are_safe(&[fake_v4, fake_v6]));
        assert!(!hostname_addrs_are_safe(&[
            "10.1.2.3".parse().unwrap(),
            fake_v6,
        ]));
        assert!(!hostname_addrs_are_safe(&[fake_v6]));
        assert!(hostname_addrs_are_safe(&["8.8.8.8".parse().unwrap()]));
        // 公网 IPv4 混入私网/回环 IPv6 必须拦截（防止双栈 A+AAAA 绕过）
        assert!(!hostname_addrs_are_safe(&[
            "8.8.8.8".parse().unwrap(),
            "::1".parse().unwrap(),
        ]));
        assert!(!hostname_addrs_are_safe(&[
            "8.8.8.8".parse().unwrap(),
            "fd00::1".parse().unwrap(),
        ]));
        assert!(hostname_addrs_are_safe(&[
            "8.8.8.8".parse().unwrap(),
            "2001:4860:4860::8888".parse().unwrap(),
        ]));
        assert!(is_forbidden_hostname("postgres"));
        assert!(is_forbidden_hostname("metadata.internal"));
        assert!(!is_forbidden_hostname("example.com"));
        assert!(!is_safe_outbound_url_fast("http://127.0.0.1:8080/a.mp4"));
        assert!(!is_safe_outbound_url_fast("http://169.254.169.254/latest"));
        assert!(!is_safe_outbound_url_fast("http://[::1]/cb"));
        assert!(!is_safe_outbound_url_fast("file:///etc/passwd"));
        assert!(!is_safe_outbound_url_fast("http://postgres:5432/"));
        assert!(is_safe_outbound_url_fast("https://8.8.8.8/a.mp4"));
        assert!(is_safe_outbound_url_fast("https://cdn.example.com/v.mp4"));
    }

    #[test]
    fn rotating_client_debounces_and_rotates_when_aged() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static BUILDS: AtomicUsize = AtomicUsize::new(0);
        fn count_build() -> reqwest::Client {
            BUILDS.fetch_add(1, Ordering::SeqCst);
            reqwest::Client::new()
        }

        let pool = RotatingClient::new(count_build);
        assert_eq!(BUILDS.load(Ordering::SeqCst), 1);

        assert!(!pool.rotate_if_aged(Duration::from_secs(30)).1);
        assert_eq!(BUILDS.load(Ordering::SeqCst), 1);

        assert!(pool.rotate_if_aged(Duration::ZERO).1);
        assert_eq!(BUILDS.load(Ordering::SeqCst), 2);
    }
}
