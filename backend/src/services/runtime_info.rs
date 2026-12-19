/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 进程/主机运行时指标，供管理端「系统关于」页展示。

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use md5::{Digest, Md5};
use serde::Deserialize;
use serde_json::{json, Value};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

static PROCESS_STARTED_AT: OnceLock<DateTime<Utc>> = OnceLock::new();

/// 在 `main` 尽早调用，锁定进程启动时间。
pub fn mark_process_start() {
    let _ = PROCESS_STARTED_AT.set(Utc::now());
}

fn started_at() -> DateTime<Utc> {
    *PROCESS_STARTED_AT.get_or_init(Utc::now)
}

pub fn process_started_at_utc() -> String {
    started_at().format("%Y-%m-%d %H:%M:%S (UTC)").to_string()
}

pub fn process_uptime_secs() -> i64 {
    (Utc::now() - started_at()).num_seconds().max(0)
}

fn instance_name() -> String {
    std::env::var("INSTANCE_NAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("HOSTNAME")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| System::host_name().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "tokensbyte".to_string())
}

fn instance_id(name: &str) -> String {
    // Docker 默认 hostname 多为 12 位 hex；否则取名称哈希短码
    let trimmed = name.trim();
    if trimmed.len() == 12 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return trimmed.to_lowercase();
    }
    let digest = Md5::digest(trimmed.as_bytes());
    format!("{:x}", digest)[..12].to_string()
}

fn local_outbound_ipv4() -> Option<String> {
    for target in ["223.5.5.5:53", "8.8.8.8:80"] {
        if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let std::net::IpAddr::V4(v4) = addr.ip() {
                        if !v4.is_loopback() && !v4.is_unspecified() {
                            return Some(v4.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

fn env_host_ip() -> Option<String> {
    for key in ["SERVER_IP", "HOST_IP"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn current_host_ip() -> Option<String> {
    env_host_ip().or_else(local_outbound_ipv4)
}

/// 解析宿主机/服务器 IPv4 地址（仅读环境变量 SERVER_IP/HOST_IP，其次本机出网网卡 IP，不发起公网探测）。
pub async fn resolve_host_ip() -> Option<String> {
    current_host_ip()
}

/// 覆盖当前工作目录的磁盘：占用百分比、已用容量与总容量（字节）。
fn disk_snapshot() -> (f64, u64, u64) {
    let disks = Disks::new_with_refreshed_list();
    let cwd = std::env::current_dir().ok();
    // (mount_len, available, total) — 优先覆盖 cwd 的最长挂载点
    let mut best: Option<(usize, u64, u64)> = None;

    for disk in disks.list() {
        let total = disk.total_space();
        if total == 0 {
            continue;
        }
        let mount = disk.mount_point();
        let covers_cwd = cwd
            .as_ref()
            .is_some_and(|cwd_path| cwd_path.starts_with(mount));
        if !covers_cwd {
            continue;
        }
        let mount_len = mount.as_os_str().len();
        let avail = disk.available_space();
        if best.is_none_or(|(len, _, _)| mount_len >= len) {
            best = Some((mount_len, avail, total));
        }
    }

    let (avail, total) = match best {
        Some((_, avail, total)) => (avail, total),
        None => match disks
            .list()
            .iter()
            .filter(|d| d.total_space() > 0)
            .max_by_key(|d| d.total_space())
        {
            Some(d) => (d.available_space(), d.total_space()),
            None => return (0.0, 0, 0),
        },
    };

    if total == 0 {
        return (0.0, 0, 0);
    }
    let used = total.saturating_sub(avail);
    (((used as f64) / (total as f64)) * 100.0, used, total)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn is_docker_env() -> bool {
    if Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists() {
        return true;
    }
    if std::env::var_os("KUBERNETES_SERVICE_HOST").is_some() {
        return true;
    }
    for path in ["/proc/1/cgroup", "/proc/self/cgroup"] {
        if let Ok(raw) = std::fs::read_to_string(path) {
            let lower = raw.to_ascii_lowercase();
            if lower.contains("docker")
                || lower.contains("containerd")
                || lower.contains("kubepods")
                || lower.contains("lxc")
            {
                return true;
            }
        }
    }
    false
}

fn cgroup_v2_file_path(file: &str) -> PathBuf {
    if let Ok(raw) = std::fs::read_to_string("/proc/self/cgroup") {
        for line in raw.lines() {
            if let Some(rel) = line.strip_prefix("0::/") {
                let rel = rel.trim().trim_start_matches('/');
                if !rel.is_empty() {
                    let candidate = Path::new("/sys/fs/cgroup").join(rel).join(file);
                    if candidate.exists() {
                        return candidate;
                    }
                }
            }
        }
    }
    Path::new("/sys/fs/cgroup").join(file)
}

fn cgroup_v1_file_path(controller: &str, file: &str) -> PathBuf {
    let mount_dirs: &[&str] = match controller {
        "cpu" | "cpuacct" => &[controller, "cpu,cpuacct"],
        _ => &[controller],
    };
    if let Ok(raw) = std::fs::read_to_string("/proc/self/cgroup") {
        for line in raw.lines() {
            let mut parts = line.splitn(3, ':');
            let _id = parts.next();
            let ctrls = parts.next().unwrap_or("");
            let rel = parts.next().unwrap_or("").trim().trim_start_matches('/');
            if ctrls.split(',').any(|c| c == controller) && !rel.is_empty() {
                for dir in mount_dirs {
                    let candidate = Path::new("/sys/fs/cgroup").join(dir).join(rel).join(file);
                    if candidate.exists() {
                        return candidate;
                    }
                }
            }
        }
    }
    for dir in mount_dirs {
        let candidate = Path::new("/sys/fs/cgroup").join(dir).join(file);
        if candidate.exists() {
            return candidate;
        }
    }
    Path::new("/sys/fs/cgroup").join(controller).join(file)
}

fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn parse_cpu_max(raw: &str) -> Option<f64> {
    let mut parts = raw.split_whitespace();
    let quota_str = parts.next()?;
    if quota_str.eq_ignore_ascii_case("max") {
        return None;
    }
    let quota = quota_str.parse::<u64>().ok()?;
    let period = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(100_000);
    if quota == 0 || period == 0 {
        return None;
    }
    Some(quota as f64 / period as f64)
}

fn parse_cfs_quota(quota_raw: &str, period_raw: &str) -> Option<f64> {
    let quota = quota_raw.trim().parse::<i64>().ok()?;
    let period = period_raw.trim().parse::<i64>().ok()?;
    if quota <= 0 || period <= 0 {
        return None;
    }
    Some(quota as f64 / period as f64)
}

fn parse_cpuset_cores(raw: &str) -> Option<usize> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut count = 0usize;
    for part in trimmed.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((start_s, end_s)) = part.split_once('-') {
            let start = start_s.trim().parse::<usize>().ok()?;
            let end = end_s.trim().parse::<usize>().ok()?;
            if end < start {
                return None;
            }
            count += end - start + 1;
        } else {
            let _ = part.parse::<usize>().ok()?;
            count += 1;
        }
    }
    (count > 0).then_some(count)
}

fn parse_cpu_stat_usage_usec(raw: &str) -> Option<u64> {
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some("usage_usec") {
            return parts.next()?.parse::<u64>().ok();
        }
    }
    None
}

fn parse_memory_limit(raw: &str, host_total: u64) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("max") {
        return None;
    }
    let val = trimmed.parse::<u64>().ok()?;
    // cgroup v1 未设上限时通常为接近 i64::MAX / 页对齐的极大值（>= 宿主机物理内存）
    if val == 0 || (host_total > 0 && val >= host_total) {
        return None;
    }
    Some(val)
}

fn parse_key_u64(raw: &str, target_key: &str) -> Option<u64> {
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some(target_key) {
            return parts.next()?.parse::<u64>().ok();
        }
    }
    None
}

fn parse_proc_stat_cpu_usec(raw: &str) -> Option<u64> {
    let (_, after_comm) = raw.rsplit_once(')')?;
    let fields: Vec<&str> = after_comm.split_whitespace().collect();
    if fields.len() <= 14 {
        return None;
    }
    let utime = fields[11].parse::<u64>().ok()?;
    let stime = fields[12].parse::<u64>().ok()?;
    let cutime = fields[13].parse::<i64>().ok().unwrap_or(0).max(0) as u64;
    let cstime = fields[14].parse::<i64>().ok().unwrap_or(0).max(0) as u64;
    let ticks = utime
        .saturating_add(stime)
        .saturating_add(cutime)
        .saturating_add(cstime);
    // Linux USER_HZ 标准为 100 (1 tick = 10_000 usec)
    Some(ticks.saturating_mul(10_000))
}

fn parse_proc_status_vmrss_bytes(raw: &str) -> Option<u64> {
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kib = rest.split_whitespace().next()?.parse::<u64>().ok()?;
            return Some(kib.saturating_mul(1024));
        }
    }
    None
}

fn host_boot_started_at_utc() -> String {
    let boot_secs = i64::try_from(System::boot_time()).unwrap_or(0);
    if boot_secs > 0 {
        if let Some(dt) = DateTime::<Utc>::from_timestamp(boot_secs, 0) {
            return dt.format("%Y-%m-%d %H:%M:%S (UTC)").to_string();
        }
    }
    process_started_at_utc()
}

fn parse_os_release_pretty(raw: &str) -> Option<String> {
    let mut pretty_name: Option<String> = None;
    let mut name: Option<String> = None;
    let mut version_id: Option<String> = None;

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim_matches('\'').trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "PRETTY_NAME" => pretty_name = Some(val.to_string()),
            "NAME" => name = Some(val.to_string()),
            "VERSION_ID" => version_id = Some(val.to_string()),
            _ => {}
        }
    }

    let raw_label = match (pretty_name, name, version_id) {
        (Some(p), _, _) => p,
        (None, Some(n), Some(v)) => {
            if n.contains(&v) {
                n
            } else {
                format!("{n} {v}")
            }
        }
        (None, Some(n), None) => n,
        _ => return None,
    };

    Some(clean_os_label(&raw_label))
}

fn clean_os_label(raw: &str) -> String {
    let mut s = raw
        .trim()
        .replace("Debian GNU/Linux", "Debian")
        .replace("CentOS Linux", "CentOS");

    // 去除末尾括号代号，如 "Debian 12 (bookworm)" / "CentOS 7 (Core)" / "Rocky Linux 9.4 (Blue Onyx)"
    if s.ends_with(')') {
        if let Some(idx) = s.rfind(" (") {
            let prefix = s[..idx].trim();
            if prefix.chars().any(|c| c.is_ascii_digit()) {
                s = prefix.to_string();
            }
        }
    }

    if let Some(rest) = s.strip_prefix("MacOS") {
        s = format!("macOS{rest}");
    }

    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_after_ci<'a>(haystack: &'a str, needle_lower: &str) -> Option<&'a str> {
    let lower = haystack.to_ascii_lowercase();
    let idx = lower.find(needle_lower)?;
    Some(&haystack[idx + needle_lower.len()..])
}

fn leading_version_token(s: &str) -> Option<&str> {
    let s = s.trim_start();
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let token = s[..end].trim_end_matches('.');
    (!token.is_empty() && token.chars().any(|c| c.is_ascii_digit())).then_some(token)
}

fn parse_el_version(osrelease: &str) -> Option<(&str, Option<&str>)> {
    let idx = osrelease.find(".el")?;
    let rest = &osrelease[idx + 3..];
    let major_len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if major_len == 0 {
        return None;
    }
    let major = &rest[..major_len];
    let after_major = &rest[major_len..];
    let minor = after_major.strip_prefix('_').and_then(|m| {
        let len = m.chars().take_while(|c| c.is_ascii_digit()).count();
        (len > 0).then_some(&m[..len])
    });
    Some((major, minor))
}

/// 从宿主机共享的 `/proc/version` 与 `/proc/sys/kernel/osrelease` 推断宿主机发行版与版本。
/// 在 Docker 容器内无需挂载宿主机 `/etc/os-release` 也可准确识别宿主机系统。
fn parse_host_os_from_kernel(
    proc_version: Option<&str>,
    osrelease: Option<&str>,
) -> Option<String> {
    let pv = proc_version.unwrap_or("").trim();
    let rel = osrelease.unwrap_or("").trim();
    if pv.is_empty() && rel.is_empty() {
        return None;
    }
    let pv_lower = pv.to_ascii_lowercase();
    let rel_lower = rel.to_ascii_lowercase();

    // 1. Ubuntu: 优先提取 "1ubuntu1~22.04" / "6ubuntu2~24.04" 中的精确发行版号，其次按 GCC 主版本映射
    if pv_lower.contains("ubuntu") {
        let mut search = pv;
        while let Some(after_ub) = extract_after_ci(search, "ubuntu") {
            let token_end = after_ub
                .find(|c: char| c.is_whitespace() || c == ')')
                .unwrap_or(after_ub.len());
            let token = &after_ub[..token_end];
            if let Some((_, after_tilde)) = token.split_once('~') {
                if let Some(ver) = leading_version_token(after_tilde) {
                    if ver.contains('.') {
                        return Some(format!("Ubuntu {ver}"));
                    }
                }
            }
            search = &after_ub[token_end..];
        }
        if let Some(after) = extract_after_ci(pv, "(ubuntu ") {
            if let Some(ver) = leading_version_token(after) {
                let gcc_major = ver.split('.').next().unwrap_or("");
                let mapped = match gcc_major {
                    "15" => Some("Ubuntu 25.04"),
                    "14" => Some("Ubuntu 24.10"),
                    "13" => Some("Ubuntu 24.04"),
                    "11" | "12" => Some("Ubuntu 22.04"),
                    "9" | "10" => Some("Ubuntu 20.04"),
                    "7" | "8" => Some("Ubuntu 18.04"),
                    "5" => Some("Ubuntu 16.04"),
                    _ => None,
                };
                if let Some(label) = mapped {
                    return Some(label.to_string());
                }
            }
        }
        return Some("Ubuntu".to_string());
    }

    // 2. Debian: 识别 backports (~bpo12+1)、GCC 版本 "(Debian 12.2.0-14)" 或内核主版本
    if pv_lower.contains("debian") {
        for src in [pv, rel] {
            if let Some(after_bpo) = extract_after_ci(src, "~bpo") {
                let digits: String = after_bpo
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if !digits.is_empty() {
                    return Some(format!("Debian {digits}"));
                }
            }
        }
        if let Some(after) = extract_after_ci(pv, "(debian ") {
            if let Some(ver) = leading_version_token(after) {
                let gcc_major = ver.split('.').next().unwrap_or("");
                let mapped = match gcc_major {
                    "14" => Some("Debian 13"),
                    "12" => Some("Debian 12"),
                    "10" => Some("Debian 11"),
                    "8" => Some("Debian 10"),
                    "6" => Some("Debian 9"),
                    _ => None,
                };
                if let Some(label) = mapped {
                    return Some(label.to_string());
                }
            }
        }
        let kernel_src = if !rel.is_empty() { rel } else { pv };
        if kernel_src.contains("6.12.") {
            return Some("Debian 13".to_string());
        }
        if kernel_src.contains("6.1.") {
            return Some("Debian 12".to_string());
        }
        if kernel_src.contains("5.10.") {
            return Some("Debian 11".to_string());
        }
        if kernel_src.contains("4.19.") {
            return Some("Debian 10".to_string());
        }
        if kernel_src.contains("4.9.") {
            return Some("Debian 9".to_string());
        }
        return Some("Debian".to_string());
    }

    // 3. 国内云厂商与主流企业发行版内核特征
    if rel_lower.contains(".al8") {
        return Some("Alibaba Cloud Linux 3".to_string());
    }
    if rel_lower.contains(".al7") {
        return Some("Alibaba Cloud Linux 2".to_string());
    }
    if rel_lower.contains(".anolis23") {
        return Some("Anolis OS 23".to_string());
    }
    if rel_lower.contains(".anolis8") {
        return Some("Anolis OS 8".to_string());
    }
    if rel_lower.contains(".oc9") {
        return Some("OpenCloudOS 9".to_string());
    }
    if rel_lower.contains(".oc8") {
        return Some("OpenCloudOS 8".to_string());
    }
    if rel_lower.contains(".tl4") || pv_lower.contains("tlinux4") {
        return Some("TencentOS 4".to_string());
    }
    if rel_lower.contains(".tl3") || pv_lower.contains("tlinux3") {
        return Some("TencentOS 3".to_string());
    }
    if rel_lower.contains(".tl2") || pv_lower.contains("tlinux2") {
        return Some("TencentOS 2".to_string());
    }
    if rel_lower.contains(".oe2403") {
        return Some("openEuler 24.03".to_string());
    }
    if rel_lower.contains(".oe2203") {
        return Some("openEuler 22.03".to_string());
    }
    if rel_lower.contains(".oe2003") {
        return Some("openEuler 20.03".to_string());
    }
    if pv_lower.contains("euleros") {
        return Some("EulerOS".to_string());
    }

    // 4. RHEL / CentOS / Rocky / AlmaLinux / Oracle Linux (.el7 / .el8_10 / .el9_4)
    if let Some((major, minor)) =
        parse_el_version(&rel_lower).or_else(|| parse_el_version(&pv_lower))
    {
        let ver = match minor {
            Some(m) => format!("{major}.{m}"),
            None => major.to_string(),
        };
        let distro = if pv_lower.contains("rocky") {
            "Rocky Linux"
        } else if pv_lower.contains("alma") {
            "AlmaLinux"
        } else if pv_lower.contains("oracle") || rel_lower.contains("uek") {
            "Oracle Linux"
        } else if pv_lower.contains("centos") || major == "7" {
            "CentOS"
        } else {
            "RHEL"
        };
        return Some(format!("{distro} {ver}"));
    }

    // 5. Amazon Linux / Fedora / Docker Desktop / WSL2 / Arch / Alpine / SUSE
    if rel_lower.contains(".amzn2023") {
        return Some("Amazon Linux 2023".to_string());
    }
    if rel_lower.contains(".amzn2") {
        return Some("Amazon Linux 2".to_string());
    }
    if let Some(idx) = rel_lower.find(".fc") {
        let ver: String = rel_lower[idx + 3..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if !ver.is_empty() {
            return Some(format!("Fedora {ver}"));
        }
    }
    if rel_lower.contains("linuxkit") || pv_lower.contains("linuxkit") {
        let kver = leading_version_token(rel).unwrap_or("");
        return Some(if kver.is_empty() {
            "LinuxKit".to_string()
        } else {
            format!("LinuxKit {kver}")
        });
    }
    if rel_lower.contains("wsl2") || pv_lower.contains("microsoft") {
        let kver = leading_version_token(rel).unwrap_or("");
        return Some(if kver.is_empty() {
            "WSL2 Linux".to_string()
        } else {
            format!("WSL2 Linux {kver}")
        });
    }
    if rel_lower.contains("-arch") || pv_lower.contains("arch linux") {
        return Some("Arch Linux".to_string());
    }
    if pv_lower.contains("alpine") {
        return Some("Alpine Linux".to_string());
    }
    if pv_lower.contains("suse") {
        return Some("SUSE Linux".to_string());
    }

    // 6. 兜底提取 Linux 内核主版本（如 "Linux 6.1.0"）
    let kver = leading_version_token(rel)
        .or_else(|| extract_after_ci(pv, "linux version ").and_then(leading_version_token));
    kver.map(|v| format!("Linux {v}"))
}

fn detect_host_os(is_docker: bool) -> String {
    if let Ok(env_os) = std::env::var("HOST_OS") {
        let trimmed = env_os.trim();
        if !trimmed.is_empty() {
            return clean_os_label(trimmed);
        }
    }

    for path in [
        "/host/etc/os-release",
        "/host/usr/lib/os-release",
        "/run/host/os-release",
        "/app/data/.host-os-release",
    ] {
        if let Some(raw) = read_trimmed(Path::new(path)) {
            if let Some(pretty) = parse_os_release_pretty(&raw) {
                return pretty;
            }
        }
    }

    if !is_docker {
        for path in ["/etc/os-release", "/usr/lib/os-release"] {
            if let Some(raw) = read_trimmed(Path::new(path)) {
                if let Some(pretty) = parse_os_release_pretty(&raw) {
                    if pretty.starts_with("Debian ") {
                        if let Some(deb_ver) = read_trimmed(Path::new("/etc/debian_version")) {
                            if let Some(v) = leading_version_token(&deb_ver) {
                                if v.contains('.') {
                                    return format!("Debian {v}");
                                }
                            }
                        }
                    }
                    return pretty;
                }
            }
        }
        if let Some(long_os) = System::long_os_version().filter(|s| !s.trim().is_empty()) {
            return clean_os_label(&long_os);
        }
        if let Some(name) = System::name().filter(|s| !s.trim().is_empty()) {
            let ver = System::os_version().unwrap_or_default();
            let combined = if ver.trim().is_empty() {
                name
            } else {
                format!("{name} {}", ver.trim())
            };
            return clean_os_label(&combined);
        }
    }

    let proc_version = read_trimmed(Path::new("/proc/version"));
    let osrelease =
        read_trimmed(Path::new("/proc/sys/kernel/osrelease")).or_else(System::kernel_version);
    if let Some(from_kernel) =
        parse_host_os_from_kernel(proc_version.as_deref(), osrelease.as_deref())
    {
        return from_kernel;
    }

    if let Some(long_os) = System::long_os_version().filter(|s| !s.trim().is_empty()) {
        return clean_os_label(&long_os);
    }

    std::env::consts::OS.to_string()
}

fn read_cgroup_cpu_quota_cores(host_cores: f64) -> Option<f64> {
    let quota_cores = read_trimmed(&cgroup_v2_file_path("cpu.max"))
        .and_then(|raw| parse_cpu_max(&raw))
        .or_else(|| {
            let q = read_trimmed(&cgroup_v1_file_path("cpu", "cpu.cfs_quota_us"))?;
            let p = read_trimmed(&cgroup_v1_file_path("cpu", "cpu.cfs_period_us"))?;
            parse_cfs_quota(&q, &p)
        });

    let cpuset_cores = read_trimmed(&cgroup_v2_file_path("cpuset.cpus.effective"))
        .or_else(|| read_trimmed(&cgroup_v2_file_path("cpuset.cpus")))
        .or_else(|| read_trimmed(&cgroup_v1_file_path("cpuset", "cpuset.effective_cpus")))
        .or_else(|| read_trimmed(&cgroup_v1_file_path("cpuset", "cpuset.cpus")))
        .and_then(|raw| parse_cpuset_cores(&raw))
        .map(|c| c as f64)
        .filter(|&c| host_cores <= 0.0 || c < host_cores);

    let combined = match (quota_cores, cpuset_cores) {
        (Some(q), Some(s)) => Some(q.min(s)),
        (Some(q), None) => Some(q),
        (None, Some(s)) => Some(s),
        (None, None) => None,
    };

    combined.map(|c| {
        if host_cores > 0.0 {
            c.min(host_cores)
        } else {
            c
        }
    })
}

fn read_cgroup_cpu_usage_usec() -> Option<u64> {
    if let Some(raw) = read_trimmed(&cgroup_v2_file_path("cpu.stat")) {
        if let Some(usec) = parse_cpu_stat_usage_usec(&raw) {
            return Some(usec);
        }
    }
    for ctrl in ["cpuacct", "cpu"] {
        if let Some(raw) = read_trimmed(&cgroup_v1_file_path(ctrl, "cpuacct.usage")) {
            if let Ok(nsec) = raw.parse::<u64>() {
                return Some(nsec / 1_000);
            }
        }
    }
    if let Some(raw) = read_trimmed(Path::new("/proc/self/stat")) {
        if let Some(usec) = parse_proc_stat_cpu_usec(&raw) {
            return Some(usec);
        }
    }
    None
}

/// 读取容器 cgroup 内存：(容器当前工作集字节数, 容器内存配额上限 Option<u64>)。
/// 工作集扣除 inactive_file，与 `docker stats` 口径对齐。
fn read_cgroup_memory(host_total: u64) -> Option<(u64, Option<u64>)> {
    if let Some(cur_raw) = read_trimmed(&cgroup_v2_file_path("memory.current")) {
        if let Ok(cur) = cur_raw.parse::<u64>() {
            let limit = read_trimmed(&cgroup_v2_file_path("memory.max"))
                .and_then(|raw| parse_memory_limit(&raw, host_total));
            let inactive_file = read_trimmed(&cgroup_v2_file_path("memory.stat"))
                .and_then(|stat| parse_key_u64(&stat, "inactive_file"))
                .unwrap_or(0);
            let working_set = cur.saturating_sub(inactive_file);
            return Some((working_set, limit));
        }
    }

    if let Some(cur_raw) = read_trimmed(&cgroup_v1_file_path("memory", "memory.usage_in_bytes")) {
        if let Ok(cur) = cur_raw.parse::<u64>() {
            let limit = read_trimmed(&cgroup_v1_file_path("memory", "memory.limit_in_bytes"))
                .and_then(|raw| parse_memory_limit(&raw, host_total));
            let inactive_file = read_trimmed(&cgroup_v1_file_path("memory", "memory.stat"))
                .and_then(|stat| {
                    parse_key_u64(&stat, "total_inactive_file")
                        .or_else(|| parse_key_u64(&stat, "inactive_file"))
                })
                .unwrap_or(0);
            let working_set = cur.saturating_sub(inactive_file);
            return Some((working_set, limit));
        }
    }

    if let Some(raw) = read_trimmed(Path::new("/proc/self/status")) {
        if let Some(rss) = parse_proc_status_vmrss_bytes(&raw) {
            return Some((rss, None));
        }
    }

    None
}

/// 同步采集（应在 `spawn_blocking` 中调用；CPU 需短间隔二次刷新）。
pub fn collect(version: &str) -> Value {
    let name = instance_name();
    let id = instance_id(&name);
    let host_ip = current_host_ip();
    let is_docker = is_docker_env();

    // new_with_specifics 内部已完成首次 CPU 采样基线；同步记录容器 cgroup CPU 微秒基线
    let t0 = Instant::now();
    let cg_cpu_u0 = if is_docker {
        read_cgroup_cpu_usage_usec()
    } else {
        None
    };
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    );
    // 略大于 sysinfo::MINIMUM_CPU_UPDATE_INTERVAL (200ms)，确保二次采样必定触发更新
    std::thread::sleep(Duration::from_millis(210));
    let elapsed_usec = t0.elapsed().as_micros() as f64;
    let cg_cpu_u1 = if is_docker {
        read_cgroup_cpu_usage_usec()
    } else {
        None
    };
    sys.refresh_cpu_usage();
    sys.refresh_memory();

    // 宿主机（服务器）全局指标
    let raw_host_cpu_cores = sys.cpus().len().max(sys.physical_core_count().unwrap_or(0)) as f64;
    let host_cpu_cores = round2(raw_host_cpu_cores);
    let host_cpu_percent = round1(f64::from(sys.global_cpu_usage())).clamp(0.0, 100.0);
    let host_cpu_used_cores = round2(raw_host_cpu_cores * (host_cpu_percent / 100.0));

    let host_mem_total = sys.total_memory();
    let host_mem_used = sys.used_memory();
    let host_memory_percent = if host_mem_total > 0 {
        round1((host_mem_used as f64 / host_mem_total as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    // Docker 容器级指标
    let cg_cpu_quota = if is_docker {
        read_cgroup_cpu_quota_cores(raw_host_cpu_cores)
    } else {
        None
    };
    let docker_effective_cores = cg_cpu_quota.unwrap_or(raw_host_cpu_cores);
    let docker_cpu_cores = round2(docker_effective_cores);
    let docker_cpu_quota_cores = cg_cpu_quota.map(round2);

    let (docker_cpu_percent, docker_cpu_used_cores) = match (cg_cpu_u0, cg_cpu_u1) {
        (Some(u0), Some(u1)) if elapsed_usec > 0.0 && docker_effective_cores > 0.0 => {
            let used_cores =
                (u1.saturating_sub(u0) as f64 / elapsed_usec).min(docker_effective_cores);
            let pct = ((used_cores / docker_effective_cores) * 100.0).clamp(0.0, 100.0);
            (round1(pct), round2(used_cores))
        }
        _ => (
            host_cpu_percent,
            round2(docker_effective_cores * (host_cpu_percent / 100.0)),
        ),
    };
    let docker_host_cpu_percent = if raw_host_cpu_cores > 0.0 {
        round1(((docker_cpu_used_cores / raw_host_cpu_cores) * 100.0).clamp(0.0, 100.0))
    } else {
        0.0
    };

    let cg_mem = if is_docker {
        read_cgroup_memory(host_mem_total)
    } else {
        None
    };
    let (docker_mem_used, docker_mem_total, docker_mem_limit) = match cg_mem {
        Some((cg_used, cg_limit)) => {
            let total = cg_limit.unwrap_or(host_mem_total);
            let used = if total > 0 {
                cg_used.min(total)
            } else {
                cg_used
            };
            (used, total, cg_limit)
        }
        None => (host_mem_used, host_mem_total, None),
    };
    let docker_memory_percent = if docker_mem_total > 0 {
        round1((docker_mem_used as f64 / docker_mem_total as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let docker_host_memory_percent = if host_mem_total > 0 {
        round1((docker_mem_used as f64 / host_mem_total as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let (disk, disk_used, disk_total) = disk_snapshot();
    let disk = round1(disk);
    let (data_disk_info, data_dir_used) = data_volume_snapshot(disk_used, disk_total);
    let boot_id = read_boot_id();
    let container_short_id = short_container_id();

    let arch = std::env::consts::ARCH;
    let platform = format!("{}/{}", std::env::consts::OS, arch);
    let host_os = detect_host_os(is_docker);
    let host_platform = format!("{}/{}", host_os, arch);
    let role = std::env::var("NODE_ROLE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "master".to_string());
    let started_at_str = process_started_at_utc();
    let host_started_at_str = host_boot_started_at_utc();

    json!({
        "instance_name": name,
        "instance_id": id,
        "container_id": container_short_id,
        "boot_id": boot_id,
        "host_ip": host_ip,
        "status": "online",
        "role": role,
        "is_docker": is_docker,
        "cpu_percent": host_cpu_percent,
        "cpu_cores": host_cpu_cores,
        "cpu_used_cores": host_cpu_used_cores,
        "memory_percent": host_memory_percent,
        "memory_used_bytes": host_mem_used,
        "memory_total_bytes": host_mem_total,
        "host_cpu_percent": host_cpu_percent,
        "host_cpu_cores": host_cpu_cores,
        "host_cpu_used_cores": host_cpu_used_cores,
        "host_memory_percent": host_memory_percent,
        "host_memory_used_bytes": host_mem_used,
        "host_memory_total_bytes": host_mem_total,
        "host_started_at": host_started_at_str,
        "host_os": host_os,
        "host_platform": host_platform,
        "docker_cpu_percent": docker_cpu_percent,
        "docker_cpu_cores": docker_cpu_cores,
        "docker_cpu_used_cores": docker_cpu_used_cores,
        "docker_cpu_quota_cores": docker_cpu_quota_cores,
        "docker_host_cpu_percent": docker_host_cpu_percent,
        "docker_memory_percent": docker_memory_percent,
        "docker_memory_used_bytes": docker_mem_used,
        "docker_memory_total_bytes": docker_mem_total,
        "docker_memory_limit_bytes": docker_mem_limit,
        "docker_host_memory_percent": docker_host_memory_percent,
        "disk_percent": disk,
        "disk_used_bytes": disk_used,
        "disk_total_bytes": disk_total,
        "data_disk": data_disk_info,
        "data_dir_used_bytes": data_dir_used,
        "version": version,
        "platform": platform,
        "started_at": started_at_str,
    })
}

pub fn fallback(version: &str) -> Value {
    let name = instance_name();
    let id = instance_id(&name);
    let host_ip = current_host_ip();
    let is_docker = is_docker_env();
    let arch = std::env::consts::ARCH;
    let host_os = detect_host_os(is_docker);
    let host_platform = format!("{}/{}", host_os, arch);
    let started_at_str = process_started_at_utc();
    json!({
        "instance_name": name,
        "instance_id": id,
        "host_ip": host_ip,
        "status": "online",
        "role": std::env::var("NODE_ROLE").unwrap_or_else(|_| "master".to_string()),
        "is_docker": is_docker,
        "cpu_percent": 0.0,
        "cpu_cores": 0,
        "cpu_used_cores": 0.0,
        "memory_percent": 0.0,
        "memory_used_bytes": 0,
        "memory_total_bytes": 0,
        "host_cpu_percent": 0.0,
        "host_cpu_cores": 0,
        "host_cpu_used_cores": 0.0,
        "host_memory_percent": 0.0,
        "host_memory_used_bytes": 0,
        "host_memory_total_bytes": 0,
        "host_started_at": started_at_str,
        "host_os": host_os,
        "host_platform": host_platform,
        "docker_cpu_percent": 0.0,
        "docker_cpu_cores": 0,
        "docker_cpu_used_cores": 0.0,
        "docker_cpu_quota_cores": Value::Null,
        "docker_host_cpu_percent": 0.0,
        "docker_memory_percent": 0.0,
        "docker_memory_used_bytes": 0,
        "docker_memory_total_bytes": 0,
        "docker_memory_limit_bytes": Value::Null,
        "docker_host_memory_percent": 0.0,
        "disk_percent": 0.0,
        "disk_used_bytes": 0,
        "disk_total_bytes": 0,
        "version": version,
        "platform": format!("{}/{}", std::env::consts::OS, arch),
        "started_at": started_at_str,
    })
}

#[derive(Debug, Clone, Default)]
pub struct RequestPeerContext {
    pub peer_ip: Option<IpAddr>,
    pub fe_id_header: Option<String>,
    pub fe_server_header: Option<String>,
    pub forwarded_for: Option<String>,
}

fn read_boot_id() -> Option<String> {
    read_trimmed(Path::new("/proc/sys/kernel/random/boot_id")).map(|s| s.to_ascii_lowercase())
}

fn short_container_id() -> Option<String> {
    let raw = std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| read_trimmed(Path::new("/etc/hostname")))?;
    let trimmed = raw.trim();
    if trimmed.len() >= 12 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(trimmed[..12].to_ascii_lowercase());
    }
    Some(trimmed.to_string())
}

fn dir_size_bounded(root: &Path, max_entries: usize) -> u64 {
    if !root.exists() {
        return 0;
    }
    let mut total = 0u64;
    let mut visited = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > max_entries {
                return total;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if entry.file_type().is_ok_and(|ft| ft.is_symlink()) {
                continue;
            }
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    total
}

fn data_volume_snapshot(root_used: u64, root_total: u64) -> (Option<Value>, u64) {
    let data_dir = std::env::var("DATA_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if Path::new("/app/data").exists() {
                PathBuf::from("/app/data")
            } else {
                PathBuf::from("./data")
            }
        });
    let dir_used = dir_size_bounded(&data_dir, 10_000);
    let check_path = std::fs::canonicalize(&data_dir).unwrap_or(data_dir);

    let disks = Disks::new_with_refreshed_list();
    let mut best: Option<(usize, u64, u64, String)> = None;
    for disk in disks.list() {
        let total = disk.total_space();
        if total == 0 {
            continue;
        }
        let mount = disk.mount_point();
        if !check_path.starts_with(mount) {
            continue;
        }
        let mount_len = mount.as_os_str().len();
        if best.as_ref().is_none_or(|(len, _, _, _)| mount_len >= *len) {
            best = Some((
                mount_len,
                disk.available_space(),
                total,
                mount.to_string_lossy().to_string(),
            ));
        }
    }

    let Some((_, avail, total, mount)) = best else {
        return (None, dir_used);
    };
    let used = total.saturating_sub(avail);
    let is_separate =
        total > 0 && (total != root_total || used.abs_diff(root_used) > 64 * 1024 * 1024);
    if !is_separate {
        return (None, dir_used);
    }
    let pct = round1(((used as f64) / (total as f64)) * 100.0).clamp(0.0, 100.0);
    (
        Some(json!({
            "mount": mount,
            "label": "独立数据盘",
            "percent": pct,
            "used_bytes": used,
            "total_bytes": total,
        })),
        dir_used,
    )
}

fn parse_human_bytes(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let num_end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    if num_end == 0 {
        return None;
    }
    let num: f64 = s[..num_end].parse().ok()?;
    if !num.is_finite() || num <= 0.0 {
        return None;
    }
    let unit = s[num_end..].trim().to_ascii_uppercase();
    let mult: f64 = match unit.as_str() {
        "" | "B" => 1.0,
        "K" | "KB" | "KIB" => 1024.0,
        "M" | "MB" | "MIB" => 1024.0 * 1024.0,
        "G" | "GB" | "GIB" => 1024.0 * 1024.0 * 1024.0,
        "T" | "TB" | "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((num * mult).round() as u64)
}

fn parse_db_endpoint(raw_url: &str) -> Option<(String, u16)> {
    let trimmed = raw_url.trim();
    let after_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = after_scheme.split(['/', '?']).next().unwrap_or("").trim();
    if authority.is_empty() {
        return None;
    }
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority)
        .trim();
    if host_port.is_empty() {
        return None;
    }
    if let Some(rest) = host_port.strip_prefix('[') {
        let (ipv6, after_bracket) = rest.split_once(']')?;
        let port = after_bracket
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(5432);
        return (!ipv6.is_empty()).then(|| (ipv6.to_string(), port));
    }
    if let Some((h, p)) = host_port.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return (!h.trim().is_empty()).then(|| (h.trim().to_string(), port));
        }
    }
    Some((host_port.to_string(), 5432))
}

fn parse_proc_meminfo_bytes(raw: &str) -> Option<(u64, u64)> {
    let mut total_kb: Option<u64> = None;
    let mut avail_kb: Option<u64> = None;
    let mut free_kb = 0u64;
    let mut buffers_kb = 0u64;
    let mut cached_kb = 0u64;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        match key {
            "MemTotal:" => total_kb = Some(val),
            "MemAvailable:" => avail_kb = Some(val),
            "MemFree:" => free_kb = val,
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            _ => {}
        }
    }
    let total = total_kb?.saturating_mul(1024);
    if total == 0 {
        return None;
    }
    let avail = avail_kb
        .unwrap_or_else(|| free_kb.saturating_add(buffers_kb).saturating_add(cached_kb))
        .saturating_mul(1024)
        .min(total);
    Some((total.saturating_sub(avail), total))
}

fn parse_proc_stat_busy_total(raw: &str) -> Option<(u64, u64)> {
    for line in raw.lines() {
        let Some(rest) = line.strip_prefix("cpu ") else {
            continue;
        };
        let nums: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|s| s.parse::<u64>().ok())
            .collect();
        if nums.len() < 4 {
            return None;
        }
        let user = nums.first().copied().unwrap_or(0);
        let nice = nums.get(1).copied().unwrap_or(0);
        let system = nums.get(2).copied().unwrap_or(0);
        let idle = nums.get(3).copied().unwrap_or(0);
        let iowait = nums.get(4).copied().unwrap_or(0);
        let irq = nums.get(5).copied().unwrap_or(0);
        let softirq = nums.get(6).copied().unwrap_or(0);
        let steal = nums.get(7).copied().unwrap_or(0);
        let busy = user
            .saturating_add(nice)
            .saturating_add(system)
            .saturating_add(irq)
            .saturating_add(softirq)
            .saturating_add(steal);
        let total = busy.saturating_add(idle).saturating_add(iowait);
        return (total > 0).then_some((busy, total));
    }
    None
}

fn format_uptime_boot_utc(uptime_secs: u64) -> Option<String> {
    if uptime_secs == 0 {
        return None;
    }
    let now_ts = Utc::now().timestamp();
    let boot_ts = now_ts.saturating_sub(i64::try_from(uptime_secs).unwrap_or(0));
    DateTime::<Utc>::from_timestamp(boot_ts, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S (UTC)").to_string())
}

fn is_private_lan_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                v4.is_private()
            } else {
                (v6.segments()[0] & 0xfe00) == 0xfc00
            }
        }
    }
}

fn is_loopback_or_unspecified(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_unspecified(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                v4.is_loopback() || v4.is_unspecified()
            } else {
                v6.is_loopback() || v6.is_unspecified()
            }
        }
    }
}

fn normalize_ip_str(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(|v4| v4.to_string())
            .unwrap_or_else(|| v6.to_string()),
        IpAddr::V4(v4) => v4.to_string(),
    }
}

fn same_v4_slash16(a: &str, b: &str) -> bool {
    let (Ok(ip_a), Ok(ip_b)) = (
        a.parse::<std::net::Ipv4Addr>(),
        b.parse::<std::net::Ipv4Addr>(),
    ) else {
        return false;
    };
    let oa = ip_a.octets();
    let ob = ip_b.octets();
    ip_a.is_private() && ip_b.is_private() && oa[0] == ob[0] && oa[1] == ob[1]
}

#[derive(Debug, Deserialize)]
struct FeProbePayload {
    #[serde(default)]
    boot_id: String,
    #[serde(default)]
    container_id: String,
    #[serde(default)]
    is_docker: bool,
    #[serde(default)]
    nginx_version: String,
    #[serde(default)]
    arch: String,
    #[serde(default)]
    started_at: String,
    #[serde(default)]
    uptime_secs: u64,
    #[serde(default)]
    proc_version: String,
    #[serde(default)]
    osrelease: String,
    #[serde(default)]
    host_cpu_cores: usize,
    #[serde(default)]
    host_cpu_busy_delta: u64,
    #[serde(default)]
    host_cpu_total_delta: u64,
    #[serde(default)]
    cg_cpu_max: String,
    #[serde(default)]
    cg_cfs_quota: String,
    #[serde(default)]
    cg_cfs_period: String,
    #[serde(default)]
    cg_cpu_usec_delta: u64,
    #[serde(default)]
    sample_usec: u64,
    #[serde(default)]
    mem_total_kb: u64,
    #[serde(default)]
    mem_avail_kb: u64,
    #[serde(default)]
    cg_mem_max: String,
    #[serde(default)]
    cg_mem_cur: String,
    #[serde(default)]
    cg_mem_inactive_file: String,
    #[serde(default)]
    disk_total_kb: u64,
    #[serde(default)]
    disk_used_kb: u64,
    #[serde(default)]
    web_bundle_kb: u64,
}

#[derive(Debug, Clone)]
struct HostMetricsSnapshot {
    ip: Option<String>,
    os_platform: String,
    started_at: String,
    cpu_cores: f64,
    cpu_percent: f64,
    cpu_used_cores: f64,
    mem_total_bytes: u64,
    mem_used_bytes: u64,
    mem_percent: f64,
    disk_total_bytes: u64,
    disk_used_bytes: u64,
    disk_percent: f64,
    data_disk: Option<Value>,
}

#[derive(Debug, Clone)]
struct FrontendNodeRaw {
    boot_id: Option<String>,
    same_host_hint: bool,
    host_ip: Option<String>,
    remote_host: Option<HostMetricsSnapshot>,
    sub_id: String,
    is_docker: bool,
    online: bool,
    type_badge: String,
    metrics_available: bool,
    cpu_percent: Option<f64>,
    cpu_cores: Option<f64>,
    cpu_quota_cores: Option<f64>,
    cpu_used_cores: Option<f64>,
    mem_percent: Option<f64>,
    mem_used_bytes: Option<u64>,
    mem_total_bytes: Option<u64>,
    mem_limit_bytes: Option<u64>,
    disk_percent: Option<f64>,
    disk_used_bytes: Option<u64>,
    disk_total_bytes: Option<u64>,
    web_bundle_bytes: Option<u64>,
    started_at: String,
}

#[derive(Debug, Clone)]
struct DatabaseNodeRaw {
    boot_id: Option<String>,
    same_host_hint: bool,
    endpoint_label: Option<String>,
    remote_host: Option<HostMetricsSnapshot>,
    sub_id: String,
    db_name: String,
    is_docker: bool,
    online: bool,
    type_badge: String,
    metrics_available: bool,
    cpu_percent: Option<f64>,
    cpu_cores: Option<f64>,
    cpu_quota_cores: Option<f64>,
    cpu_used_cores: Option<f64>,
    mem_percent: Option<f64>,
    mem_used_bytes: Option<u64>,
    mem_total_bytes: Option<u64>,
    mem_limit_bytes: Option<u64>,
    shared_buffers_bytes: u64,
    effective_cache_bytes: u64,
    db_size_bytes: u64,
    active_connections: i64,
    max_connections: i64,
    started_at: String,
}

fn build_fe_from_payload(
    p: FeProbePayload,
    same_host_hint: bool,
    host_ip: Option<String>,
) -> FrontendNodeRaw {
    let raw_host_cores = (p.host_cpu_cores.max(1)) as f64;
    let host_cpu_pct = if p.host_cpu_total_delta > 0 {
        round1(
            ((p.host_cpu_busy_delta as f64 / p.host_cpu_total_delta as f64) * 100.0)
                .clamp(0.0, 100.0),
        )
    } else {
        0.0
    };
    let host_cpu_used = round2(raw_host_cores * (host_cpu_pct / 100.0));

    let host_mem_total = p.mem_total_kb.saturating_mul(1024);
    let host_mem_avail = p.mem_avail_kb.saturating_mul(1024).min(host_mem_total);
    let host_mem_used = host_mem_total.saturating_sub(host_mem_avail);
    let host_mem_pct = if host_mem_total > 0 {
        round1(((host_mem_used as f64 / host_mem_total as f64) * 100.0).clamp(0.0, 100.0))
    } else {
        0.0
    };

    let disk_total = p.disk_total_kb.saturating_mul(1024);
    let disk_used = p.disk_used_kb.saturating_mul(1024).min(disk_total);
    let disk_pct = if disk_total > 0 {
        round1(((disk_used as f64 / disk_total as f64) * 100.0).clamp(0.0, 100.0))
    } else {
        0.0
    };

    let arch = if p.arch.trim().is_empty() {
        std::env::consts::ARCH.to_string()
    } else {
        p.arch.trim().to_string()
    };
    let os_name = parse_host_os_from_kernel(
        (!p.proc_version.trim().is_empty()).then_some(p.proc_version.as_str()),
        (!p.osrelease.trim().is_empty()).then_some(p.osrelease.as_str()),
    )
    .unwrap_or_else(|| "Linux".to_string());
    let os_platform = format!("{os_name}/{arch}");
    let host_started =
        format_uptime_boot_utc(p.uptime_secs).unwrap_or_else(|| p.started_at.clone());

    let quota_cores = parse_cpu_max(&p.cg_cpu_max)
        .or_else(|| parse_cfs_quota(&p.cg_cfs_quota, &p.cg_cfs_period))
        .map(|q| q.min(raw_host_cores));
    let eff_cores = quota_cores.unwrap_or(raw_host_cores);
    let (fe_cpu_pct, fe_cpu_used) = if p.sample_usec > 0 && eff_cores > 0.0 {
        let used = (p.cg_cpu_usec_delta as f64 / p.sample_usec as f64).min(eff_cores);
        let pct = ((used / eff_cores) * 100.0).clamp(0.0, 100.0);
        (round1(pct), round2(used))
    } else {
        (0.0, 0.0)
    };

    let cg_limit = parse_memory_limit(&p.cg_mem_max, host_mem_total);
    let cg_cur = p.cg_mem_cur.trim().parse::<u64>().ok().unwrap_or(0);
    let cg_inact = p
        .cg_mem_inactive_file
        .trim()
        .parse::<u64>()
        .ok()
        .unwrap_or(0);
    let fe_mem_total = cg_limit.unwrap_or(host_mem_total);
    let fe_mem_used = cg_cur.saturating_sub(cg_inact).min(fe_mem_total.max(1));
    let fe_mem_pct = if fe_mem_total > 0 {
        round1(((fe_mem_used as f64 / fe_mem_total as f64) * 100.0).clamp(0.0, 100.0))
    } else {
        0.0
    };

    let short_id = {
        let cid = p.container_id.trim();
        if cid.len() >= 12 && cid.chars().all(|c| c.is_ascii_hexdigit()) {
            cid[..12].to_ascii_lowercase()
        } else if !cid.is_empty() {
            cid.to_string()
        } else {
            "frontend".to_string()
        }
    };
    let nginx_label = if p.nginx_version.trim().is_empty() {
        "nginx".to_string()
    } else {
        format!("nginx/{}", p.nginx_version.trim())
    };
    let type_badge = if p.is_docker {
        format!("{nginx_label} (Docker)")
    } else {
        nginx_label
    };

    let remote_host = (host_mem_total > 0).then_some(HostMetricsSnapshot {
        ip: host_ip.clone(),
        os_platform,
        started_at: host_started,
        cpu_cores: round2(raw_host_cores),
        cpu_percent: host_cpu_pct,
        cpu_used_cores: host_cpu_used,
        mem_total_bytes: host_mem_total,
        mem_used_bytes: host_mem_used,
        mem_percent: host_mem_pct,
        disk_total_bytes: disk_total,
        disk_used_bytes: disk_used,
        disk_percent: disk_pct,
        data_disk: None,
    });

    FrontendNodeRaw {
        boot_id: (!p.boot_id.trim().is_empty()).then(|| p.boot_id.trim().to_ascii_lowercase()),
        same_host_hint,
        host_ip,
        remote_host,
        sub_id: short_id,
        is_docker: p.is_docker,
        online: true,
        type_badge,
        metrics_available: fe_mem_total > 0,
        cpu_percent: Some(fe_cpu_pct),
        cpu_cores: Some(round2(eff_cores)),
        cpu_quota_cores: quota_cores.map(round2),
        cpu_used_cores: Some(fe_cpu_used),
        mem_percent: Some(fe_mem_pct),
        mem_used_bytes: Some(fe_mem_used),
        mem_total_bytes: Some(fe_mem_total),
        mem_limit_bytes: cg_limit,
        disk_percent: (disk_total > 0).then_some(disk_pct),
        disk_used_bytes: (disk_total > 0).then_some(disk_used),
        disk_total_bytes: (disk_total > 0).then_some(disk_total),
        web_bundle_bytes: (p.web_bundle_kb > 0).then_some(p.web_bundle_kb.saturating_mul(1024)),
        started_at: if p.started_at.trim().is_empty() {
            "-".to_string()
        } else {
            p.started_at
        },
    }
}

async fn probe_frontend(
    peer: &RequestPeerContext,
    local_is_docker: bool,
    backend_host_ip: Option<&str>,
) -> Option<FrontendNodeRaw> {
    let probe_key = std::env::var("FRONTEND_PROBE_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let explicit_probe_url = std::env::var("FRONTEND_PROBE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let explicit_fe_ip = std::env::var("FRONTEND_HOST_IP")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let env_cpu_hint = std::env::var("FRONTEND_CPU_LIMIT")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|&v| v > 0.0);
    let env_mem_hint = std::env::var("FRONTEND_MEM_LIMIT")
        .ok()
        .and_then(|s| parse_human_bytes(&s));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(450))
        .no_proxy()
        .user_agent("tokensbyte-probe/1.0")
        .build()
        .ok()?;

    // 1. 若显式配置了远程前端探针 URL（跨云/跨公网异机前端），优先探测
    if let Some(ref url) = explicit_probe_url {
        let url_host = reqwest::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(ToString::to_string));
        let host_ip = explicit_fe_ip.clone().or(url_host);
        let mut req = client.get(url);
        if let Some(ref k) = probe_key {
            req = req.header("X-TB-Probe-Key", k);
        }
        if let Ok(resp) = req.send().await {
            if resp.status().is_success() {
                if let Ok(payload) = resp.json::<FeProbePayload>().await {
                    return Some(build_fe_from_payload(payload, false, host_ip));
                }
            }
        }
    }

    // 2. 探测同 Docker Compose 网络的 `http://frontend:80/__tb_fe_runtime`
    if local_is_docker {
        let mut req = client.get("http://frontend:80/__tb_fe_runtime");
        if let Some(ref k) = probe_key {
            req = req.header("X-TB-Probe-Key", k);
        }
        if let Ok(resp) = req.send().await {
            let server_hdr = resp
                .headers()
                .get(reqwest::header::SERVER)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_string())
                .or_else(|| peer.fe_server_header.clone())
                .unwrap_or_else(|| "nginx".to_string());
            let ct = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();

            let is_ok = resp.status().is_success();
            if is_ok && ct.contains("json") {
                if let Ok(payload) = resp.json::<FeProbePayload>().await {
                    return Some(build_fe_from_payload(payload, true, None));
                }
            }

            if is_ok {
                // 兼容尚未重建的旧版 frontend 容器（SPA fallback 返回 HTML）：标记在线并读取已知配额提示
                let sub_id = peer
                    .fe_id_header
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("frontend")
                    .to_string();
                return Some(FrontendNodeRaw {
                    boot_id: None,
                    same_host_hint: true,
                    host_ip: None,
                    remote_host: None,
                    sub_id,
                    is_docker: true,
                    online: true,
                    type_badge: format!("{server_hdr} (Docker)"),
                    metrics_available: env_cpu_hint.is_some() || env_mem_hint.is_some(),
                    cpu_percent: env_cpu_hint.map(|_| 0.0),
                    cpu_cores: env_cpu_hint.map(round2),
                    cpu_quota_cores: env_cpu_hint.map(round2),
                    cpu_used_cores: env_cpu_hint.map(|_| 0.0),
                    mem_percent: env_mem_hint.map(|_| 0.0),
                    mem_used_bytes: None,
                    mem_total_bytes: env_mem_hint,
                    mem_limit_bytes: env_mem_hint,
                    disk_percent: None,
                    disk_used_bytes: None,
                    disk_total_bytes: None,
                    web_bundle_bytes: None,
                    started_at: "-".to_string(),
                });
            }
        }
    }

    // 3. 异机分离场景：本地无 `frontend:80` 容器，检查内网对端 IP 或反向代理请求头
    let local_out_ip = local_outbound_ipv4();
    if let Some(peer_ip) = peer.peer_ip {
        if !is_loopback_or_unspecified(peer_ip) {
            let peer_ip_str = normalize_ip_str(peer_ip);
            let same_docker_bridge = local_out_ip
                .as_deref()
                .is_some_and(|lip| local_is_docker && same_v4_slash16(&peer_ip_str, lip));
            let matches_be_public = backend_host_ip.is_some_and(|bip| bip == peer_ip_str);

            if !same_docker_bridge && !matches_be_public {
                // 若对端在同 VPC/局域网私网，自动尝试直探对端 80 端口 `/__tb_fe_runtime`
                if is_private_lan_ip(peer_ip) {
                    let probe_url = format!("http://{peer_ip_str}:80/__tb_fe_runtime");
                    let mut req = client.get(&probe_url);
                    if let Some(ref k) = probe_key {
                        req = req.header("X-TB-Probe-Key", k);
                    }
                    if let Ok(resp) = req.send().await {
                        let ct = resp
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if resp.status().is_success() && ct.contains("json") {
                            if let Ok(payload) = resp.json::<FeProbePayload>().await {
                                let ip_label = explicit_fe_ip.clone().or(Some(peer_ip_str.clone()));
                                return Some(build_fe_from_payload(payload, false, ip_label));
                            }
                        }
                    }
                }

                // 若携带前端网关特征头或反向代理转发头，识别为独立宿主机前端网关节点
                if peer.fe_id_header.is_some()
                    || explicit_fe_ip.is_some()
                    || peer.forwarded_for.is_some()
                {
                    let srv = peer
                        .fe_server_header
                        .clone()
                        .unwrap_or_else(|| "nginx (反向代理)".to_string());
                    let sub_id = peer
                        .fe_id_header
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("frontend-gateway")
                        .to_string();
                    let fe_ip = explicit_fe_ip.or(Some(peer_ip_str));
                    return Some(FrontendNodeRaw {
                        boot_id: None,
                        same_host_hint: false,
                        host_ip: fe_ip,
                        remote_host: None,
                        sub_id,
                        is_docker: peer.fe_id_header.is_some(),
                        online: true,
                        type_badge: srv,
                        metrics_available: env_cpu_hint.is_some() || env_mem_hint.is_some(),
                        cpu_percent: None,
                        cpu_cores: env_cpu_hint.map(round2),
                        cpu_quota_cores: env_cpu_hint.map(round2),
                        cpu_used_cores: None,
                        mem_percent: None,
                        mem_used_bytes: None,
                        mem_total_bytes: env_mem_hint,
                        mem_limit_bytes: env_mem_hint,
                        disk_percent: None,
                        disk_used_bytes: None,
                        disk_total_bytes: None,
                        web_bundle_bytes: None,
                        started_at: "-".to_string(),
                    });
                }
            }
        }
    }

    if let Some(fe_ip) = explicit_fe_ip {
        return Some(FrontendNodeRaw {
            boot_id: None,
            same_host_hint: false,
            host_ip: Some(fe_ip),
            remote_host: None,
            sub_id: "frontend".to_string(),
            is_docker: false,
            online: true,
            type_badge: "nginx (外部前端)".to_string(),
            metrics_available: false,
            cpu_percent: None,
            cpu_cores: env_cpu_hint.map(round2),
            cpu_quota_cores: env_cpu_hint.map(round2),
            cpu_used_cores: None,
            mem_percent: None,
            mem_used_bytes: None,
            mem_total_bytes: env_mem_hint,
            mem_limit_bytes: env_mem_hint,
            disk_percent: None,
            disk_used_bytes: None,
            disk_total_bytes: None,
            web_bundle_bytes: None,
            started_at: "-".to_string(),
        });
    }

    None
}

#[derive(sqlx::FromRow)]
struct PgBaseProbeRow {
    db_name: String,
    server_version: String,
    full_version: String,
    started_at_utc: String,
    db_size_bytes: i64,
    active_connections: i64,
    max_connections: i64,
    shared_buffers_bytes: i64,
    effective_cache_bytes: i64,
    max_parallel_workers: i64,
    server_ip: String,
    client_ip: String,
    can_read_files: bool,
}

#[derive(sqlx::FromRow)]
struct PgSysSample0Row {
    boot_id: String,
    hostname: String,
    is_docker: bool,
    proc_version: String,
    osrelease: String,
    uptime_raw: String,
    meminfo: String,
    cpu_cores_count: i64,
    proc_stat_0: String,
    v2_dir: String,
    v1_acct_dir: String,
    cg_cpu_max: String,
    cg_cfs_quota: String,
    cg_cfs_period: String,
    cg_cpu_stat_0: String,
    cg_cpuacct_0: String,
    cg_mem_max: String,
    cg_mem_limit_v1: String,
    cg_mem_cur: String,
    cg_mem_cur_v1: String,
    cg_mem_stat: String,
    cg_mem_stat_v1: String,
    disk_sectors: i64,
}

#[derive(sqlx::FromRow)]
struct PgSysSample1Row {
    proc_stat_1: String,
    cg_cpu_stat_1: String,
    cg_cpuacct_1: String,
}

fn extract_pg_arch(full_version: &str) -> &str {
    let lower = full_version.to_ascii_lowercase();
    if lower.contains("aarch64") || lower.contains("arm64") {
        "aarch64"
    } else if lower.contains("x86_64") || lower.contains("amd64") {
        "x86_64"
    } else {
        std::env::consts::ARCH
    }
}

async fn probe_database(pool: &sqlx::PgPool) -> Option<DatabaseNodeRaw> {
    let db_url = std::env::var("DATABASE_URL").unwrap_or_default();
    let endpoint = parse_db_endpoint(&db_url);
    let local_host_names = [
        "postgres",
        "localhost",
        "127.0.0.1",
        "::1",
        "host.docker.internal",
    ];
    let url_is_local_service = endpoint
        .as_ref()
        .is_some_and(|(h, _)| local_host_names.iter().any(|k| h.eq_ignore_ascii_case(k)));

    let base: PgBaseProbeRow = sqlx::query_as(
        "SELECT \
            current_database()::text AS db_name, \
            current_setting('server_version')::text AS server_version, \
            version()::text AS full_version, \
            COALESCE(to_char(pg_postmaster_start_time() AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS'), '')::text AS started_at_utc, \
            COALESCE(pg_database_size(current_database()), 0)::bigint AS db_size_bytes, \
            COALESCE((SELECT count(*)::bigint FROM pg_stat_activity), 0)::bigint AS active_connections, \
            COALESCE(NULLIF(current_setting('max_connections', true), ''), '0')::bigint AS max_connections, \
            COALESCE(pg_size_bytes(NULLIF(current_setting('shared_buffers', true), '')), 0)::bigint AS shared_buffers_bytes, \
            COALESCE(pg_size_bytes(NULLIF(current_setting('effective_cache_size', true), '')), 0)::bigint AS effective_cache_bytes, \
            COALESCE(NULLIF(current_setting('max_parallel_workers', true), ''), '0')::bigint AS max_parallel_workers, \
            COALESCE(host(inet_server_addr()), '')::text AS server_ip, \
            COALESCE(host(inet_client_addr()), '')::text AS client_ip, \
            COALESCE(( \
                SELECT (r.rolsuper OR pg_has_role(current_user, 'pg_read_server_files', 'MEMBER')) \
                FROM pg_roles r WHERE r.rolname = current_user \
            ), false) AS can_read_files",
    )
    .fetch_one(pool)
    .await
    .ok()?;

    let same_subnet = !base.server_ip.is_empty()
        && !base.client_ip.is_empty()
        && same_v4_slash16(&base.server_ip, &base.client_ip);
    let same_host_by_net = url_is_local_service
        || base.server_ip == "127.0.0.1"
        || base.server_ip == "::1"
        || same_subnet;

    let endpoint_ip_or_host = endpoint
        .as_ref()
        .filter(|(h, _)| !local_host_names.iter().any(|k| h.eq_ignore_ascii_case(k)))
        .map(|(h, p)| {
            if *p == 5432 {
                h.clone()
            } else {
                format!("{h}:{p}")
            }
        })
        .or_else(|| {
            (!base.server_ip.is_empty() && !same_host_by_net).then(|| base.server_ip.clone())
        });

    let started_at = if base.started_at_utc.trim().is_empty() {
        "-".to_string()
    } else {
        format!("{} (UTC)", base.started_at_utc.trim())
    };
    let pg_ver_short = base
        .server_version
        .split_whitespace()
        .next()
        .unwrap_or(&base.server_version);
    let db_size_u64 = u64::try_from(base.db_size_bytes.max(0)).unwrap_or(0);
    let sb_u64 = u64::try_from(base.shared_buffers_bytes.max(0)).unwrap_or(0);
    let eff_cache_u64 = u64::try_from(base.effective_cache_bytes.max(0)).unwrap_or(0);

    if base.can_read_files {
        let t0 = Instant::now();
        let s0_res: Result<PgSysSample0Row, _> = sqlx::query_as(
            "WITH raw_cg AS ( \
                SELECT CASE WHEN (pg_stat_file('/proc/self/cgroup', true)).size IS NOT NULL \
                            THEN pg_read_file('/proc/self/cgroup') ELSE '' END AS txt \
            ), \
            rel AS ( \
                SELECT \
                    txt, \
                    trim(both '/' from COALESCE((regexp_match(txt, E'(?:^|\\n)0::/([^\\r\\n]+)'))[1], '')) AS v2, \
                    trim(both '/' from COALESCE((regexp_match(txt, E'(?:^|\\n)[0-9]+:[^:\\r\\n]*cpu[^:\\r\\n]*:/([^\\r\\n]+)'))[1], '')) AS v1_cpu, \
                    trim(both '/' from COALESCE((regexp_match(txt, E'(?:^|\\n)[0-9]+:memory:/([^\\r\\n]+)'))[1], '')) AS v1_mem \
                FROM raw_cg \
            ), \
            cgp AS ( \
                SELECT \
                    txt, \
                    CASE WHEN v2 <> '' AND v2 !~ '\\.\\.' AND (pg_stat_file('/sys/fs/cgroup/' || v2 || '/cpu.max', true)).size IS NOT NULL \
                         THEN '/sys/fs/cgroup/' || v2 ELSE '/sys/fs/cgroup' END AS v2_dir, \
                    CASE WHEN v1_cpu <> '' AND v1_cpu !~ '\\.\\.' AND (pg_stat_file('/sys/fs/cgroup/cpu/' || v1_cpu || '/cpu.cfs_quota_us', true)).size IS NOT NULL \
                         THEN '/sys/fs/cgroup/cpu/' || v1_cpu ELSE '/sys/fs/cgroup/cpu' END AS v1_cpu_dir, \
                    CASE WHEN v1_cpu <> '' AND v1_cpu !~ '\\.\\.' AND (pg_stat_file('/sys/fs/cgroup/cpuacct/' || v1_cpu || '/cpuacct.usage', true)).size IS NOT NULL \
                         THEN '/sys/fs/cgroup/cpuacct/' || v1_cpu ELSE '/sys/fs/cgroup/cpuacct' END AS v1_acct_dir, \
                    CASE WHEN v1_mem <> '' AND v1_mem !~ '\\.\\.' AND (pg_stat_file('/sys/fs/cgroup/memory/' || v1_mem || '/memory.limit_in_bytes', true)).size IS NOT NULL \
                         THEN '/sys/fs/cgroup/memory/' || v1_mem ELSE '/sys/fs/cgroup/memory' END AS v1_mem_dir \
                FROM rel \
            ) \
            SELECT \
                CASE WHEN (pg_stat_file('/proc/sys/kernel/random/boot_id', true)).size IS NOT NULL THEN pg_read_file('/proc/sys/kernel/random/boot_id') ELSE '' END::text AS boot_id, \
                CASE WHEN (pg_stat_file('/etc/hostname', true)).size IS NOT NULL THEN pg_read_file('/etc/hostname') ELSE '' END::text AS hostname, \
                ((pg_stat_file('/.dockerenv', true)).size IS NOT NULL OR (pg_stat_file('/run/.containerenv', true)).size IS NOT NULL OR cgp.txt ILIKE '%docker%' OR cgp.txt ILIKE '%containerd%' OR cgp.txt ILIKE '%kubepods%') AS is_docker, \
                CASE WHEN (pg_stat_file('/proc/version', true)).size IS NOT NULL THEN pg_read_file('/proc/version') ELSE '' END::text AS proc_version, \
                CASE WHEN (pg_stat_file('/proc/sys/kernel/osrelease', true)).size IS NOT NULL THEN pg_read_file('/proc/sys/kernel/osrelease') ELSE '' END::text AS osrelease, \
                CASE WHEN (pg_stat_file('/proc/uptime', true)).size IS NOT NULL THEN pg_read_file('/proc/uptime') ELSE '' END::text AS uptime_raw, \
                CASE WHEN (pg_stat_file('/proc/meminfo', true)).size IS NOT NULL THEN pg_read_file('/proc/meminfo') ELSE '' END::text AS meminfo, \
                CASE WHEN (pg_stat_file('/proc/cpuinfo', true)).size IS NOT NULL THEN (length(pg_read_file('/proc/cpuinfo')) - length(replace(pg_read_file('/proc/cpuinfo'), 'processor', ''))) / 9 ELSE 0 END::bigint AS cpu_cores_count, \
                CASE WHEN (pg_stat_file('/proc/stat', true)).size IS NOT NULL THEN pg_read_file('/proc/stat', 0, 512) ELSE '' END::text AS proc_stat_0, \
                cgp.v2_dir::text AS v2_dir, \
                cgp.v1_acct_dir::text AS v1_acct_dir, \
                CASE WHEN (pg_stat_file(cgp.v2_dir || '/cpu.max', true)).size IS NOT NULL THEN pg_read_file(cgp.v2_dir || '/cpu.max') ELSE '' END::text AS cg_cpu_max, \
                CASE WHEN (pg_stat_file(cgp.v1_cpu_dir || '/cpu.cfs_quota_us', true)).size IS NOT NULL THEN pg_read_file(cgp.v1_cpu_dir || '/cpu.cfs_quota_us') ELSE '' END::text AS cg_cfs_quota, \
                CASE WHEN (pg_stat_file(cgp.v1_cpu_dir || '/cpu.cfs_period_us', true)).size IS NOT NULL THEN pg_read_file(cgp.v1_cpu_dir || '/cpu.cfs_period_us') ELSE '' END::text AS cg_cfs_period, \
                CASE WHEN (pg_stat_file(cgp.v2_dir || '/cpu.stat', true)).size IS NOT NULL THEN pg_read_file(cgp.v2_dir || '/cpu.stat') ELSE '' END::text AS cg_cpu_stat_0, \
                CASE WHEN (pg_stat_file(cgp.v1_acct_dir || '/cpuacct.usage', true)).size IS NOT NULL THEN pg_read_file(cgp.v1_acct_dir || '/cpuacct.usage') ELSE '' END::text AS cg_cpuacct_0, \
                CASE WHEN (pg_stat_file(cgp.v2_dir || '/memory.max', true)).size IS NOT NULL THEN pg_read_file(cgp.v2_dir || '/memory.max') ELSE '' END::text AS cg_mem_max, \
                CASE WHEN (pg_stat_file(cgp.v1_mem_dir || '/memory.limit_in_bytes', true)).size IS NOT NULL THEN pg_read_file(cgp.v1_mem_dir || '/memory.limit_in_bytes') ELSE '' END::text AS cg_mem_limit_v1, \
                CASE WHEN (pg_stat_file(cgp.v2_dir || '/memory.current', true)).size IS NOT NULL THEN pg_read_file(cgp.v2_dir || '/memory.current') ELSE '' END::text AS cg_mem_cur, \
                CASE WHEN (pg_stat_file(cgp.v1_mem_dir || '/memory.usage_in_bytes', true)).size IS NOT NULL THEN pg_read_file(cgp.v1_mem_dir || '/memory.usage_in_bytes') ELSE '' END::text AS cg_mem_cur_v1, \
                CASE WHEN (pg_stat_file(cgp.v2_dir || '/memory.stat', true)).size IS NOT NULL THEN pg_read_file(cgp.v2_dir || '/memory.stat') ELSE '' END::text AS cg_mem_stat, \
                CASE WHEN (pg_stat_file(cgp.v1_mem_dir || '/memory.stat', true)).size IS NOT NULL THEN pg_read_file(cgp.v1_mem_dir || '/memory.stat') ELSE '' END::text AS cg_mem_stat_v1, \
                COALESCE(( \
                    SELECT sum((trim(pg_read_file('/sys/block/' || d || '/size')))::bigint) \
                    FROM pg_ls_dir('/sys/block', true, false) AS d \
                    WHERE d !~ '^(loop|ram|dm-|sr|fd|zram|md)' \
                      AND (pg_stat_file('/sys/block/' || d || '/size', true)).size IS NOT NULL \
                ), 0)::bigint AS disk_sectors \
            FROM cgp",
        )
        .fetch_one(pool)
        .await;

        if let Ok(s0) = s0_res {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let elapsed_usec = t0.elapsed().as_micros() as f64;
            let v2_stat_path = format!("{}/cpu.stat", s0.v2_dir);
            let v1_acct_path = format!("{}/cpuacct.usage", s0.v1_acct_dir);
            let s1_opt: Option<PgSysSample1Row> = sqlx::query_as(
                "SELECT \
                    CASE WHEN (pg_stat_file('/proc/stat', true)).size IS NOT NULL THEN pg_read_file('/proc/stat', 0, 512) ELSE '' END::text AS proc_stat_1, \
                    CASE WHEN (pg_stat_file($1, true)).size IS NOT NULL THEN pg_read_file($1) ELSE '' END::text AS cg_cpu_stat_1, \
                    CASE WHEN (pg_stat_file($2, true)).size IS NOT NULL THEN pg_read_file($2) ELSE '' END::text AS cg_cpuacct_1",
            )
            .bind(&v2_stat_path)
            .bind(&v1_acct_path)
            .fetch_one(pool)
            .await
            .ok();

            let raw_host_cores = (s0.cpu_cores_count.max(1)) as f64;
            let host_cpu_pct = match (
                parse_proc_stat_busy_total(&s0.proc_stat_0),
                s1_opt
                    .as_ref()
                    .and_then(|s1| parse_proc_stat_busy_total(&s1.proc_stat_1)),
            ) {
                (Some((b0, t0_c)), Some((b1, t1_c))) if t1_c > t0_c => round1(
                    ((b1.saturating_sub(b0) as f64 / t1_c.saturating_sub(t0_c) as f64) * 100.0)
                        .clamp(0.0, 100.0),
                ),
                _ => 0.0,
            };
            let host_cpu_used = round2(raw_host_cores * (host_cpu_pct / 100.0));
            let (host_mem_used, host_mem_total) =
                parse_proc_meminfo_bytes(&s0.meminfo).unwrap_or((0, 0));
            let host_mem_pct = if host_mem_total > 0 {
                round1(((host_mem_used as f64 / host_mem_total as f64) * 100.0).clamp(0.0, 100.0))
            } else {
                0.0
            };

            let quota_cores = parse_cpu_max(&s0.cg_cpu_max)
                .or_else(|| parse_cfs_quota(&s0.cg_cfs_quota, &s0.cg_cfs_period))
                .map(|q| q.min(raw_host_cores));
            let eff_cores = quota_cores.unwrap_or(raw_host_cores);

            let cg_u0 = parse_cpu_stat_usage_usec(&s0.cg_cpu_stat_0).or_else(|| {
                s0.cg_cpuacct_0
                    .trim()
                    .parse::<u64>()
                    .ok()
                    .map(|ns| ns / 1_000)
            });
            let cg_u1 = s1_opt.as_ref().and_then(|s1| {
                parse_cpu_stat_usage_usec(&s1.cg_cpu_stat_1).or_else(|| {
                    s1.cg_cpuacct_1
                        .trim()
                        .parse::<u64>()
                        .ok()
                        .map(|ns| ns / 1_000)
                })
            });
            let (pg_cpu_pct, pg_cpu_used) = match (cg_u0, cg_u1) {
                (Some(u0), Some(u1)) if elapsed_usec > 0.0 && eff_cores > 0.0 => {
                    let used = (u1.saturating_sub(u0) as f64 / elapsed_usec).min(eff_cores);
                    let pct = ((used / eff_cores) * 100.0).clamp(0.0, 100.0);
                    (round1(pct), round2(used))
                }
                _ => (host_cpu_pct, round2(eff_cores * (host_cpu_pct / 100.0))),
            };

            let cg_limit = parse_memory_limit(&s0.cg_mem_max, host_mem_total)
                .or_else(|| parse_memory_limit(&s0.cg_mem_limit_v1, host_mem_total));
            let cg_cur = s0
                .cg_mem_cur
                .trim()
                .parse::<u64>()
                .ok()
                .or_else(|| s0.cg_mem_cur_v1.trim().parse::<u64>().ok());
            let cg_inact = parse_key_u64(&s0.cg_mem_stat, "inactive_file")
                .or_else(|| parse_key_u64(&s0.cg_mem_stat_v1, "total_inactive_file"))
                .or_else(|| parse_key_u64(&s0.cg_mem_stat_v1, "inactive_file"))
                .unwrap_or(0);

            let (pg_mem_used, pg_mem_total) = match cg_cur {
                Some(cur) => {
                    let tot = cg_limit.unwrap_or(host_mem_total);
                    let used = cur.saturating_sub(cg_inact);
                    (if tot > 0 { used.min(tot) } else { used }, tot)
                }
                None => (host_mem_used, host_mem_total),
            };
            let pg_mem_pct = if pg_mem_total > 0 {
                round1(((pg_mem_used as f64 / pg_mem_total as f64) * 100.0).clamp(0.0, 100.0))
            } else {
                0.0
            };

            let arch = extract_pg_arch(&base.full_version);
            let os_name = parse_host_os_from_kernel(
                (!s0.proc_version.trim().is_empty()).then_some(s0.proc_version.as_str()),
                (!s0.osrelease.trim().is_empty()).then_some(s0.osrelease.as_str()),
            )
            .unwrap_or_else(|| "Linux".to_string());
            let os_platform = format!("{os_name}/{arch}");
            let uptime_secs = s0
                .uptime_raw
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
                .map(|v| v.max(0.0) as u64)
                .unwrap_or(0);
            let host_started =
                format_uptime_boot_utc(uptime_secs).unwrap_or_else(|| started_at.clone());

            let remote_disk_total = u64::try_from(s0.disk_sectors.max(0))
                .unwrap_or(0)
                .saturating_mul(512);
            let remote_disk_pct = if remote_disk_total > 0 {
                round1(((db_size_u64 as f64 / remote_disk_total as f64) * 100.0).clamp(0.0, 100.0))
            } else {
                0.0
            };

            let sub_id = {
                let h = s0.hostname.trim();
                if h.len() >= 12 && h.chars().all(|c| c.is_ascii_hexdigit()) {
                    h[..12].to_ascii_lowercase()
                } else if !h.is_empty() {
                    h.to_string()
                } else {
                    base.db_name.clone()
                }
            };

            let boot_id_opt =
                (!s0.boot_id.trim().is_empty()).then(|| s0.boot_id.trim().to_ascii_lowercase());
            let remote_host = (host_mem_total > 0).then_some(HostMetricsSnapshot {
                ip: endpoint_ip_or_host.clone(),
                os_platform,
                started_at: host_started,
                cpu_cores: round2(raw_host_cores),
                cpu_percent: host_cpu_pct,
                cpu_used_cores: host_cpu_used,
                mem_total_bytes: host_mem_total,
                mem_used_bytes: host_mem_used,
                mem_percent: host_mem_pct,
                disk_total_bytes: remote_disk_total,
                disk_used_bytes: db_size_u64,
                disk_percent: remote_disk_pct,
                data_disk: None,
            });

            let type_badge = if s0.is_docker {
                format!("PostgreSQL {pg_ver_short} (Docker)")
            } else {
                format!("PostgreSQL {pg_ver_short}")
            };

            return Some(DatabaseNodeRaw {
                boot_id: boot_id_opt,
                same_host_hint: same_host_by_net,
                endpoint_label: endpoint_ip_or_host,
                remote_host,
                sub_id,
                db_name: base.db_name,
                is_docker: s0.is_docker,
                online: true,
                type_badge,
                metrics_available: pg_mem_total > 0,
                cpu_percent: Some(pg_cpu_pct),
                cpu_cores: Some(round2(eff_cores)),
                cpu_quota_cores: quota_cores.map(round2),
                cpu_used_cores: Some(pg_cpu_used),
                mem_percent: Some(pg_mem_pct),
                mem_used_bytes: Some(pg_mem_used),
                mem_total_bytes: Some(pg_mem_total),
                mem_limit_bytes: cg_limit,
                shared_buffers_bytes: sb_u64,
                effective_cache_bytes: eff_cache_u64,
                db_size_bytes: db_size_u64,
                active_connections: base.active_connections,
                max_connections: base.max_connections,
                started_at,
            });
        }
    }

    // 云托管 RDS 或非 superuser 账号兜底（零权限报错）
    let env_pg_cpu = std::env::var("POSTGRES_CPU_LIMIT")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|&v| v > 0.0)
        .or_else(|| (base.max_parallel_workers > 0).then_some(base.max_parallel_workers as f64));
    let env_pg_mem = std::env::var("POSTGRES_MEM_LIMIT")
        .ok()
        .and_then(|s| parse_human_bytes(&s))
        .or_else(|| (eff_cache_u64 > 0).then_some(eff_cache_u64));

    Some(DatabaseNodeRaw {
        boot_id: None,
        same_host_hint: same_host_by_net,
        endpoint_label: endpoint_ip_or_host,
        remote_host: None,
        sub_id: base.db_name.clone(),
        db_name: base.db_name,
        is_docker: same_host_by_net,
        online: true,
        type_badge: if same_host_by_net {
            format!("PostgreSQL {pg_ver_short} (Docker)")
        } else {
            format!("PostgreSQL {pg_ver_short} (远程/RDS)")
        },
        metrics_available: false,
        cpu_percent: None,
        cpu_cores: env_pg_cpu.map(round2),
        cpu_quota_cores: env_pg_cpu.map(round2),
        cpu_used_cores: None,
        mem_percent: None,
        mem_used_bytes: (sb_u64 > 0).then_some(sb_u64),
        mem_total_bytes: env_pg_mem,
        mem_limit_bytes: None,
        shared_buffers_bytes: sb_u64,
        effective_cache_bytes: eff_cache_u64,
        db_size_bytes: db_size_u64,
        active_connections: base.active_connections,
        max_connections: base.max_connections,
        started_at,
    })
}

fn format_short_bytes_zh(bytes: u64) -> String {
    if bytes == 0 {
        return "0M".to_string();
    }
    let g = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if g >= 10.0 {
        return format!("{}G", g.round() as u64);
    }
    if g >= 1.0 {
        let r = (g * 10.0).round() / 10.0;
        if (r - r.trunc()).abs() < 0.05 {
            return format!("{}G", r as u64);
        }
        return format!("{r:.1}G");
    }
    let m = (bytes as f64 / (1024.0 * 1024.0)).round() as u64;
    if m >= 1 {
        return format!("{m}M");
    }
    let k = (bytes as f64 / 1024.0).round() as u64;
    format!("{}K", k.max(1))
}

fn finalize_host_group(
    key: &str,
    host: Option<&HostMetricsSnapshot>,
    fallback_ip: Option<String>,
    mut services: Vec<Value>,
) -> Value {
    services.sort_by_key(|s| match s.get("component").and_then(|v| v.as_str()) {
        Some("frontend") => 0,
        Some("backend") => 1,
        Some("database") => 2,
        _ => 3,
    });

    let has_fe = services
        .iter()
        .any(|s| s.get("component").and_then(|v| v.as_str()) == Some("frontend"));
    let has_be = services
        .iter()
        .any(|s| s.get("component").and_then(|v| v.as_str()) == Some("backend"));
    let has_db = services
        .iter()
        .any(|s| s.get("component").and_then(|v| v.as_str()) == Some("database"));

    let (host_name, topology_badge) = match (has_fe, has_be, has_db) {
        (true, true, true) => (
            "服务器 (宿主机)",
            format!("一体式 · {} 实例", services.len()),
        ),
        (true, true, false) => ("应用服务器 (宿主机)", "前后端同机".to_string()),
        (false, true, true) => ("后端与数据库宿主机", "后库同机".to_string()),
        (true, false, true) => ("前端与数据库宿主机", "前库同机".to_string()),
        (true, false, false) => {
            if host.is_some() {
                ("前端服务器 (宿主机)", "独立前端节点".to_string())
            } else {
                ("前端网关节点 (外部)", "独立前端节点".to_string())
            }
        }
        (false, true, false) => ("后端服务器 (宿主机)", "独立后端节点".to_string()),
        (false, false, true) => {
            if host.is_some() {
                ("数据库服务器 (宿主机)", "独立数据库节点".to_string())
            } else {
                ("远程数据库节点 (RDS/外部)", "独立数据库节点".to_string())
            }
        }
        _ => ("服务器 (宿主机)", "运行节点".to_string()),
    };

    let host_cores = host.map(|h| h.cpu_cores).unwrap_or(0.0);
    let host_mem_total = host.map(|h| h.mem_total_bytes).unwrap_or(0);

    let mut alloc_cpu_sum = 0.0f64;
    let mut has_alloc_cpu = false;
    let mut alloc_mem_sum = 0u64;
    let mut has_alloc_mem = false;
    let mut service_data_sum = 0u64;

    for svc in &mut services {
        if let Some(q) = svc.get("cpu_quota_cores").and_then(|v| v.as_f64()) {
            if q > 0.0 {
                alloc_cpu_sum += q;
                has_alloc_cpu = true;
            }
        }
        if let Some(lim) = svc.get("memory_limit_bytes").and_then(|v| v.as_u64()) {
            if lim > 0 {
                alloc_mem_sum = alloc_mem_sum.saturating_add(lim);
                has_alloc_mem = true;
            }
        }
        if let Some(du) = svc.get("data_used_bytes").and_then(|v| v.as_u64()) {
            service_data_sum = service_data_sum.saturating_add(du);
        }

        if host_cores > 0.0 {
            if let Some(used_c) = svc.get("cpu_used_cores").and_then(|v| v.as_f64()) {
                let pct = round1(((used_c / host_cores) * 100.0).clamp(0.0, 100.0));
                svc["host_cpu_percent"] = json!(pct);
            }
        }
        if host_mem_total > 0 {
            if let Some(used_m) = svc.get("memory_used_bytes").and_then(|v| v.as_u64()) {
                let pct =
                    round1(((used_m as f64 / host_mem_total as f64) * 100.0).clamp(0.0, 100.0));
                svc["host_memory_percent"] = json!(pct);
            }
        }

        // 同宿主机子实例默认回填宿主机共享磁盘容量，同时保留各自独立业务数据目录/库体积标签
        if svc.get("disk_total_bytes").is_none_or(Value::is_null) {
            if let Some(h) = host {
                if h.disk_total_bytes > 0 {
                    svc["disk_total_bytes"] = json!(h.disk_total_bytes);
                    svc["disk_used_bytes"] = json!(h.disk_used_bytes);
                    svc["disk_percent"] = json!(h.disk_percent);
                }
            }
        }
    }

    let service_data_label = (service_data_sum > 0)
        .then(|| format!("业务数据 {}", format_short_bytes_zh(service_data_sum)));

    if let Some(h) = host {
        json!({
            "key": key,
            "name": host_name,
            "sub_id": "host",
            "ip": h.ip.clone().or(fallback_ip),
            "online": true,
            "status_text": "在线",
            "role_badge": "host",
            "type_badge": format!("{} (服务器)", h.os_platform),
            "topology_badge": topology_badge,
            "metrics_available": true,
            "cpu_percent": h.cpu_percent,
            "cpu_cores": h.cpu_cores,
            "cpu_used_cores": h.cpu_used_cores,
            "allocated_cpu_cores": has_alloc_cpu.then(|| round2(alloc_cpu_sum)),
            "memory_percent": h.mem_percent,
            "memory_used_bytes": h.mem_used_bytes,
            "memory_total_bytes": h.mem_total_bytes,
            "allocated_memory_bytes": has_alloc_mem.then_some(alloc_mem_sum),
            "disk_percent": h.disk_percent,
            "disk_used_bytes": h.disk_used_bytes,
            "disk_total_bytes": h.disk_total_bytes,
            "service_data_bytes": (service_data_sum > 0).then_some(service_data_sum),
            "service_data_label": service_data_label,
            "data_disk": h.data_disk,
            "started_at": h.started_at,
            "services": services,
        })
    } else {
        let role_badge = if has_db && !has_fe && !has_be {
            "remote-db"
        } else {
            "remote-host"
        };
        let type_badge = if has_db && !has_fe && !has_be {
            "外部数据库 / 云 RDS"
        } else {
            "独立网关服务器"
        };
        json!({
            "key": key,
            "name": host_name,
            "sub_id": "remote",
            "ip": fallback_ip,
            "online": true,
            "status_text": "在线",
            "role_badge": role_badge,
            "type_badge": type_badge,
            "topology_badge": topology_badge,
            "metrics_available": false,
            "cpu_percent": Value::Null,
            "cpu_cores": Value::Null,
            "cpu_used_cores": Value::Null,
            "allocated_cpu_cores": has_alloc_cpu.then(|| round2(alloc_cpu_sum)),
            "memory_percent": Value::Null,
            "memory_used_bytes": Value::Null,
            "memory_total_bytes": Value::Null,
            "allocated_memory_bytes": has_alloc_mem.then_some(alloc_mem_sum),
            "disk_percent": Value::Null,
            "disk_used_bytes": Value::Null,
            "disk_total_bytes": Value::Null,
            "service_data_bytes": (service_data_sum > 0).then_some(service_data_sum),
            "service_data_label": service_data_label,
            "data_disk": Value::Null,
            "started_at": "-",
            "services": services,
        })
    }
}

fn assemble_topology(
    local: &Value,
    fe_opt: Option<FrontendNodeRaw>,
    db_opt: Option<DatabaseNodeRaw>,
) -> Vec<Value> {
    let be_is_docker = local
        .get("is_docker")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let be_boot_id = local
        .get("boot_id")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let be_host_key = be_boot_id
        .clone()
        .unwrap_or_else(|| "backend-host".to_string());

    let be_host_snapshot = HostMetricsSnapshot {
        ip: local
            .get("host_ip")
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
        os_platform: local
            .get("host_platform")
            .and_then(|v| v.as_str())
            .unwrap_or("-")
            .to_string(),
        started_at: local
            .get("host_started_at")
            .and_then(|v| v.as_str())
            .unwrap_or("-")
            .to_string(),
        cpu_cores: local
            .get("host_cpu_cores")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        cpu_percent: local
            .get("host_cpu_percent")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        cpu_used_cores: local
            .get("host_cpu_used_cores")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        mem_total_bytes: local
            .get("host_memory_total_bytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        mem_used_bytes: local
            .get("host_memory_used_bytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        mem_percent: local
            .get("host_memory_percent")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        disk_total_bytes: local
            .get("disk_total_bytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        disk_used_bytes: local
            .get("disk_used_bytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        disk_percent: local
            .get("disk_percent")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        data_disk: local.get("data_disk").cloned().filter(|v| !v.is_null()),
    };

    let be_sub_id = local
        .get("container_id")
        .and_then(|v| v.as_str())
        .or_else(|| local.get("instance_id").and_then(|v| v.as_str()))
        .unwrap_or("-");
    let be_role = local
        .get("role")
        .and_then(|v| v.as_str())
        .unwrap_or("master");
    let be_platform = local
        .get("platform")
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let be_data_dir_used = local
        .get("data_dir_used_bytes")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    // 若挂载了独立数据盘，后端实例存储列优先展示该独立数据盘的容量与使用率
    let (be_disk_pct, be_disk_used, be_disk_total) = match be_host_snapshot.data_disk.as_ref() {
        Some(dd) => (
            dd.get("percent").and_then(|v| v.as_f64()),
            dd.get("used_bytes").and_then(|v| v.as_u64()),
            dd.get("total_bytes").and_then(|v| v.as_u64()),
        ),
        None => (
            Some(be_host_snapshot.disk_percent),
            Some(be_host_snapshot.disk_used_bytes),
            Some(be_host_snapshot.disk_total_bytes),
        ),
    };

    let be_service = json!({
        "key": "backend",
        "component": "backend",
        "name": "后端服务",
        "sub_id": be_sub_id,
        "container_label": if be_is_docker {
            format!("容器 · {be_sub_id}")
        } else {
            format!("进程 · {be_sub_id}")
        },
        "online": true,
        "status_text": "在线",
        "role_badge": format!("backend · {be_role}"),
        "type_badge": if be_is_docker {
            format!("{be_platform} (Docker)")
        } else {
            be_platform.to_string()
        },
        "is_docker": be_is_docker,
        "metrics_available": true,
        "cpu_percent": local.get("docker_cpu_percent").and_then(|v| v.as_f64()),
        "cpu_cores": local.get("docker_cpu_cores").and_then(|v| v.as_f64()),
        "cpu_quota_cores": local.get("docker_cpu_quota_cores").and_then(|v| v.as_f64()),
        "cpu_used_cores": local.get("docker_cpu_used_cores").and_then(|v| v.as_f64()),
        "host_cpu_percent": local.get("docker_host_cpu_percent").and_then(|v| v.as_f64()),
        "memory_percent": local.get("docker_memory_percent").and_then(|v| v.as_f64()),
        "memory_used_bytes": local.get("docker_memory_used_bytes").and_then(|v| v.as_u64()),
        "memory_total_bytes": local.get("docker_memory_total_bytes").and_then(|v| v.as_u64()),
        "memory_limit_bytes": local.get("docker_memory_limit_bytes").and_then(|v| v.as_u64()),
        "host_memory_percent": local.get("docker_host_memory_percent").and_then(|v| v.as_f64()),
        "disk_percent": be_disk_pct,
        "disk_used_bytes": be_disk_used,
        "disk_total_bytes": be_disk_total,
        "data_used_bytes": be_data_dir_used,
        "data_label": format!("数据目录 {}", format_short_bytes_zh(be_data_dir_used)),
        "extra_info": Value::Null,
        "started_at": local.get("started_at").and_then(|v| v.as_str()).unwrap_or("-"),
    });

    // (group_key, Option<HostMetricsSnapshot>, fallback_ip, Vec<Value>)
    let mut groups: Vec<(
        String,
        Option<HostMetricsSnapshot>,
        Option<String>,
        Vec<Value>,
    )> = vec![(
        be_host_key.clone(),
        Some(be_host_snapshot),
        None,
        vec![be_service],
    )];

    if let Some(fe) = fe_opt {
        let fe_group_key = if let Some(ref bid) = fe.boot_id {
            bid.clone()
        } else if fe.same_host_hint {
            be_host_key.clone()
        } else {
            format!(
                "fe-host:{}",
                fe.host_ip.as_deref().unwrap_or(fe.sub_id.as_str())
            )
        };

        let fe_data_label = fe
            .web_bundle_bytes
            .map(|b| format!("静态资源 {}", format_short_bytes_zh(b)));
        let fe_service = json!({
            "key": "frontend",
            "component": "frontend",
            "name": "前端网关",
            "sub_id": fe.sub_id,
            "container_label": if fe.is_docker {
                format!("容器 · {}", fe.sub_id)
            } else {
                format!("网关 · {}", fe.sub_id)
            },
            "online": fe.online,
            "status_text": if fe.online { "在线" } else { "离线" },
            "role_badge": "frontend",
            "type_badge": fe.type_badge,
            "is_docker": fe.is_docker,
            "metrics_available": fe.metrics_available,
            "cpu_percent": fe.cpu_percent,
            "cpu_cores": fe.cpu_cores,
            "cpu_quota_cores": fe.cpu_quota_cores,
            "cpu_used_cores": fe.cpu_used_cores,
            "host_cpu_percent": Value::Null,
            "memory_percent": fe.mem_percent,
            "memory_used_bytes": fe.mem_used_bytes,
            "memory_total_bytes": fe.mem_total_bytes,
            "memory_limit_bytes": fe.mem_limit_bytes,
            "host_memory_percent": Value::Null,
            "disk_percent": fe.disk_percent,
            "disk_used_bytes": fe.disk_used_bytes,
            "disk_total_bytes": fe.disk_total_bytes,
            "data_used_bytes": fe.web_bundle_bytes,
            "data_label": fe_data_label,
            "extra_info": Value::Null,
            "started_at": fe.started_at,
        });

        if let Some(existing) = groups.iter_mut().find(|(k, _, _, _)| *k == fe_group_key) {
            existing.3.push(fe_service);
        } else {
            // 异机前端节点排在后端节点之前，符合请求链路（前端 -> 后端 -> 数据库）直觉
            groups.insert(
                0,
                (fe_group_key, fe.remote_host, fe.host_ip, vec![fe_service]),
            );
        }
    }

    if let Some(db) = db_opt {
        let db_group_key = if let Some(ref bid) = db.boot_id {
            bid.clone()
        } else if db.same_host_hint {
            be_host_key.clone()
        } else {
            format!(
                "db-host:{}",
                db.endpoint_label.as_deref().unwrap_or(db.db_name.as_str())
            )
        };

        let sb_note = (db.shared_buffers_bytes > 0)
            .then(|| format!("缓冲池 {}", format_short_bytes_zh(db.shared_buffers_bytes)));
        let conn_note = (db.max_connections > 0)
            .then(|| format!("连接 {} / {}", db.active_connections, db.max_connections));
        let extra_info = match (sb_note, conn_note) {
            (Some(a), Some(b)) => Some(format!("{a} · {b}")),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        let db_service = json!({
            "key": "database",
            "component": "database",
            "name": "数据库",
            "sub_id": db.sub_id,
            "container_label": if db.is_docker {
                format!("容器 · {}", db.sub_id)
            } else {
                format!("实例 · {}", db.db_name)
            },
            "online": db.online,
            "status_text": if db.online { "在线" } else { "离线" },
            "role_badge": "postgres",
            "type_badge": db.type_badge,
            "is_docker": db.is_docker,
            "metrics_available": db.metrics_available,
            "cpu_percent": db.cpu_percent,
            "cpu_cores": db.cpu_cores,
            "cpu_quota_cores": db.cpu_quota_cores,
            "cpu_used_cores": db.cpu_used_cores,
            "host_cpu_percent": Value::Null,
            "memory_percent": db.mem_percent,
            "memory_used_bytes": db.mem_used_bytes,
            "memory_total_bytes": db.mem_total_bytes,
            "memory_limit_bytes": db.mem_limit_bytes,
            "host_memory_percent": Value::Null,
            "shared_buffers_bytes": db.shared_buffers_bytes,
            "effective_cache_bytes": db.effective_cache_bytes,
            "disk_percent": Value::Null,
            "disk_used_bytes": Value::Null,
            "disk_total_bytes": Value::Null,
            "data_used_bytes": db.db_size_bytes,
            "data_label": format!("库数据 {}", format_short_bytes_zh(db.db_size_bytes)),
            "extra_info": extra_info,
            "started_at": db.started_at,
        });

        if let Some(existing) = groups.iter_mut().find(|(k, _, _, _)| *k == db_group_key) {
            existing.3.push(db_service);
        } else {
            groups.push((
                db_group_key,
                db.remote_host,
                db.endpoint_label,
                vec![db_service],
            ));
        }
    }

    groups
        .into_iter()
        .map(|(k, host_opt, fb_ip, svcs)| finalize_host_group(&k, host_opt.as_ref(), fb_ip, svcs))
        .collect()
}

/// 并发采集完整宿主机与前/后/库多实例拓扑（自动识别同机一体式与多机分离部署）。
pub async fn collect_full_topology(
    version: &str,
    db_pool: &sqlx::PgPool,
    peer: RequestPeerContext,
) -> Value {
    let ver_owned = version.to_string();
    let ver_fb = ver_owned.clone();
    let local_is_docker = is_docker_env();

    let (host_ip, local_res, db_opt) = tokio::join!(
        resolve_host_ip(),
        tokio::task::spawn_blocking(move || collect(&ver_owned)),
        probe_database(db_pool),
    );

    let mut val = local_res.unwrap_or_else(|_| fallback(&ver_fb));
    if let Some(ref ip) = host_ip {
        val["host_ip"] = Value::String(ip.clone());
    }

    let fe_opt = probe_frontend(&peer, local_is_docker, host_ip.as_deref()).await;
    let hosts = assemble_topology(&val, fe_opt, db_opt);
    val["hosts"] = Value::Array(hosts);
    val
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_cpu_max_and_cfs() {
        assert_eq!(parse_cpu_max("200000 100000\n"), Some(2.0));
        assert_eq!(parse_cpu_max("50000 100000"), Some(0.5));
        assert_eq!(parse_cpu_max("max 100000"), None);
        assert_eq!(parse_cfs_quota("150000", "100000"), Some(1.5));
        assert_eq!(parse_cfs_quota("-1", "100000"), None);
    }

    #[test]
    fn test_parse_cpuset_and_cpu_stat() {
        assert_eq!(parse_cpuset_cores("0-3,6,8-9"), Some(7));
        assert_eq!(parse_cpuset_cores("0"), Some(1));
        assert_eq!(parse_cpuset_cores(""), None);
        let stat = "usage_usec 482910\nuser_usec 300000\nsystem_usec 182910\n";
        assert_eq!(parse_cpu_stat_usage_usec(stat), Some(482_910));
    }

    #[test]
    fn test_parse_memory_limit_and_stat() {
        let host_16g = 16 * 1024 * 1024 * 1024u64;
        let limit_3g = 3 * 1024 * 1024 * 1024u64;
        assert_eq!(
            parse_memory_limit(&limit_3g.to_string(), host_16g),
            Some(limit_3g)
        );
        assert_eq!(parse_memory_limit("max", host_16g), None);
        assert_eq!(parse_memory_limit("9223372036854771712", host_16g), None);
        let mem_stat = "anon 104857600\nfile 52428800\ninactive_file 20971520\n";
        assert_eq!(parse_key_u64(mem_stat, "inactive_file"), Some(20_971_520));
    }

    #[test]
    fn test_parse_proc_fallbacks() {
        let proc_stat = "1 (tokensbyte-serv) S 0 1 1 0 -1 4194560 1200 0 10 0 150 50 10 5 20 0 8 0";
        assert_eq!(parse_proc_stat_cpu_usec(proc_stat), Some(2_150_000));
        let proc_status = "Name:\ttokensbyte-server\nVmSize:\t  512000 kB\nVmRSS:\t  102400 kB\n";
        assert_eq!(
            parse_proc_status_vmrss_bytes(proc_status),
            Some(102_400 * 1024)
        );
    }

    #[test]
    fn test_parse_os_release_and_kernel_distro() {
        let deb_os = "PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nNAME=\"Debian GNU/Linux\"\nVERSION_ID=\"12\"\n";
        assert_eq!(
            parse_os_release_pretty(deb_os).as_deref(),
            Some("Debian 12")
        );

        let ub_os = "PRETTY_NAME=\"Ubuntu 22.04.4 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"22.04\"\n";
        assert_eq!(
            parse_os_release_pretty(ub_os).as_deref(),
            Some("Ubuntu 22.04.4 LTS")
        );

        let ub_pv = "Linux version 5.15.0-105-generic (buildd@lcy02) (gcc (Ubuntu 11.4.0-1ubuntu1~22.04) 11.4.0) #115-Ubuntu SMP";
        assert_eq!(
            parse_host_os_from_kernel(Some(ub_pv), Some("5.15.0-105-generic")).as_deref(),
            Some("Ubuntu 22.04")
        );

        let ub24_pv = "Linux version 6.8.0-45-generic (buildd@lcy02) (x86_64-linux-gnu-gcc-13 (Ubuntu 13.2.0-23ubuntu4) 13.2.0) #45-Ubuntu SMP";
        assert_eq!(
            parse_host_os_from_kernel(Some(ub24_pv), Some("6.8.0-45-generic")).as_deref(),
            Some("Ubuntu 24.04")
        );

        let deb_pv = "Linux version 6.1.0-21-amd64 (debian-kernel@lists.debian.org) (gcc-12 (Debian 12.2.0-14) 12.2.0) #1 SMP PREEMPT_DYNAMIC Debian 6.1.90-1 (2024-05-03)";
        assert_eq!(
            parse_host_os_from_kernel(Some(deb_pv), Some("6.1.0-21-amd64")).as_deref(),
            Some("Debian 12")
        );

        let centos_pv = "Linux version 3.10.0-1160.119.1.el7.x86_64 (mockbuild@kbuilder.bsys.centos.org) (gcc version 4.8.5 (Red Hat 4.8.5-44))";
        assert_eq!(
            parse_host_os_from_kernel(Some(centos_pv), Some("3.10.0-1160.119.1.el7.x86_64"))
                .as_deref(),
            Some("CentOS 7")
        );

        let rocky_pv = "Linux version 5.14.0-427.13.1.el9_4.x86_64 (mockbuild@pb-rockylinux.org)";
        assert_eq!(
            parse_host_os_from_kernel(Some(rocky_pv), Some("5.14.0-427.13.1.el9_4.x86_64"))
                .as_deref(),
            Some("Rocky Linux 9.4")
        );
    }

    #[test]
    fn test_parse_human_bytes_and_db_endpoint() {
        assert_eq!(parse_human_bytes("2G"), Some(2 * 1024 * 1024 * 1024));
        assert_eq!(parse_human_bytes("512MB"), Some(512 * 1024 * 1024));
        assert_eq!(parse_human_bytes("1.5GiB"), Some(1610612736));
        assert_eq!(parse_human_bytes(""), None);
        assert_eq!(parse_human_bytes("max"), None);

        assert_eq!(
            parse_db_endpoint("postgres://tokensapi:p@ss@postgres:5432/tokensapi?sslmode=disable"),
            Some(("postgres".to_string(), 5432))
        );
        assert_eq!(
            parse_db_endpoint("postgresql://user:sec@ret@10.0.3.20:15432/db"),
            Some(("10.0.3.20".to_string(), 15432))
        );
        assert_eq!(
            parse_db_endpoint("postgres://user:pw@[::1]:5433/db"),
            Some(("::1".to_string(), 5433))
        );
        assert_eq!(
            parse_db_endpoint("postgres://rds.example.internal/tokensapi"),
            Some(("rds.example.internal".to_string(), 5432))
        );
    }

    #[test]
    fn test_parse_proc_meminfo_and_stat() {
        let meminfo =
            "MemTotal:       32882688 kB\nMemFree:         2048000 kB\nMemAvailable:   30000000 kB\n";
        assert_eq!(
            parse_proc_meminfo_bytes(meminfo),
            Some((2_882_688 * 1024, 32_882_688 * 1024))
        );

        let stat = "cpu  1000 20 300 8000 100 10 30 40 0 0\ncpu0 125 2 35 1000 12 1 4 5 0 0\n";
        assert_eq!(parse_proc_stat_busy_total(stat), Some((1400, 9500)));
    }

    #[test]
    fn test_assemble_topology_single_and_multi_host() {
        let gib = 1024 * 1024 * 1024u64;
        let mib = 1024 * 1024u64;
        let shared_boot = "f4723cac-89d0-4eb3-8786-eb990ce6e0b4";

        let be_local = json!({
            "instance_name": "57808b491a13",
            "instance_id": "57808b491a13",
            "container_id": "57808b491a13",
            "boot_id": shared_boot,
            "host_ip": "198.51.100.99",
            "status": "online",
            "role": "master",
            "is_docker": true,
            "host_cpu_percent": 5.0,
            "host_cpu_cores": 8.0,
            "host_cpu_used_cores": 0.4,
            "host_memory_percent": 10.0,
            "host_memory_used_bytes": 3 * gib,
            "host_memory_total_bytes": 32 * gib,
            "host_started_at": "2026-11-10 15:09:14 (UTC)",
            "host_platform": "Ubuntu 22.04/x86_64",
            "docker_cpu_percent": 10.0,
            "docker_cpu_cores": 3.5,
            "docker_cpu_quota_cores": 3.5,
            "docker_cpu_used_cores": 0.35,
            "docker_host_cpu_percent": 4.4,
            "docker_memory_percent": 2.0,
            "docker_memory_used_bytes": 360 * mib,
            "docker_memory_total_bytes": 18 * gib,
            "docker_memory_limit_bytes": 18 * gib,
            "docker_host_memory_percent": 1.1,
            "disk_percent": 34.3,
            "disk_used_bytes": 34 * gib,
            "disk_total_bytes": 98 * gib,
            "data_disk": Value::Null,
            "data_dir_used_bytes": 20 * mib,
            "platform": "linux/x86_64",
            "started_at": "2026-11-10 15:09:26 (UTC)",
        });

        let fe_same = FrontendNodeRaw {
            boot_id: Some(shared_boot.to_string()),
            same_host_hint: true,
            host_ip: None,
            remote_host: None,
            sub_id: "112233445566".to_string(),
            is_docker: true,
            online: true,
            type_badge: "nginx/1.27.4 (Docker)".to_string(),
            metrics_available: true,
            cpu_percent: Some(2.0),
            cpu_cores: Some(0.5),
            cpu_quota_cores: Some(0.5),
            cpu_used_cores: Some(0.01),
            mem_percent: Some(1.0),
            mem_used_bytes: Some(20 * mib),
            mem_total_bytes: Some(2 * gib),
            mem_limit_bytes: Some(2 * gib),
            disk_percent: Some(34.3),
            disk_used_bytes: Some(34 * gib),
            disk_total_bytes: Some(98 * gib),
            web_bundle_bytes: Some(16 * mib),
            started_at: "2026-11-10 15:09:20 (UTC)".to_string(),
        };

        let db_same = DatabaseNodeRaw {
            boot_id: Some(shared_boot.to_string()),
            same_host_hint: true,
            endpoint_label: None,
            remote_host: None,
            sub_id: "aabbccddeeff".to_string(),
            db_name: "tokensapi".to_string(),
            is_docker: true,
            online: true,
            type_badge: "PostgreSQL 18.4 (Docker)".to_string(),
            metrics_available: true,
            cpu_percent: Some(4.0),
            cpu_cores: Some(2.5),
            cpu_quota_cores: Some(2.5),
            cpu_used_cores: Some(0.1),
            mem_percent: Some(5.0),
            mem_used_bytes: Some(400 * mib),
            mem_total_bytes: Some(8 * gib),
            mem_limit_bytes: Some(8 * gib),
            shared_buffers_bytes: 2 * gib,
            effective_cache_bytes: 6 * gib,
            db_size_bytes: 64 * mib,
            active_connections: 6,
            max_connections: 300,
            started_at: "2026-11-10 15:09:18 (UTC)".to_string(),
        };

        // 1) 同机一体式：合并为 1 台宿主机，自动汇总已分配 6.5 核 / 28G 内存，子实例按前->后->库排序
        let single_hosts =
            assemble_topology(&be_local, Some(fe_same.clone()), Some(db_same.clone()));
        assert_eq!(single_hosts.len(), 1);
        let h0 = &single_hosts[0];
        assert_eq!(h0["name"], "服务器 (宿主机)");
        assert_eq!(h0["allocated_cpu_cores"], 6.5);
        assert_eq!(h0["allocated_memory_bytes"], 28 * gib);
        assert_eq!(h0["service_data_bytes"], 100 * mib);
        let svcs = h0["services"].as_array().expect("services array");
        assert_eq!(svcs.len(), 3);
        assert_eq!(svcs[0]["component"], "frontend");
        assert_eq!(svcs[1]["component"], "backend");
        assert_eq!(svcs[2]["component"], "database");
        assert_eq!(svcs[2]["disk_total_bytes"], 98 * gib);

        // 2) 三机分离式：前端、后端、数据库位于 3 台不同宿主机（boot_id 互不相同）
        let mut fe_sep = fe_same;
        fe_sep.boot_id = Some("11111111-1111-1111-1111-111111111111".to_string());
        fe_sep.same_host_hint = false;
        fe_sep.host_ip = Some("10.0.1.10".to_string());
        fe_sep.remote_host = Some(HostMetricsSnapshot {
            ip: Some("10.0.1.10".to_string()),
            os_platform: "Debian 12/x86_64".to_string(),
            started_at: "2026-11-10 12:00:00 (UTC)".to_string(),
            cpu_cores: 2.0,
            cpu_percent: 3.0,
            cpu_used_cores: 0.06,
            mem_total_bytes: 4 * gib,
            mem_used_bytes: 512 * mib,
            mem_percent: 12.5,
            disk_total_bytes: 40 * gib,
            disk_used_bytes: 8 * gib,
            disk_percent: 20.0,
            data_disk: None,
        });

        let mut db_sep = db_same;
        db_sep.boot_id = Some("33333333-3333-3333-3333-333333333333".to_string());
        db_sep.same_host_hint = false;
        db_sep.endpoint_label = Some("10.0.3.20".to_string());
        db_sep.remote_host = Some(HostMetricsSnapshot {
            ip: Some("10.0.3.20".to_string()),
            os_platform: "Ubuntu 24.04/x86_64".to_string(),
            started_at: "2026-11-10 11:00:00 (UTC)".to_string(),
            cpu_cores: 4.0,
            cpu_percent: 8.0,
            cpu_used_cores: 0.32,
            mem_total_bytes: 16 * gib,
            mem_used_bytes: 4 * gib,
            mem_percent: 25.0,
            disk_total_bytes: 200 * gib,
            disk_used_bytes: 50 * gib,
            disk_percent: 25.0,
            data_disk: None,
        });

        let multi_hosts = assemble_topology(&be_local, Some(fe_sep), Some(db_sep.clone()));
        assert_eq!(multi_hosts.len(), 3);
        assert_eq!(multi_hosts[0]["name"], "前端服务器 (宿主机)");
        assert_eq!(multi_hosts[0]["ip"], "10.0.1.10");
        assert_eq!(multi_hosts[0]["allocated_cpu_cores"], 0.5);
        assert_eq!(multi_hosts[1]["name"], "后端服务器 (宿主机)");
        assert_eq!(multi_hosts[1]["ip"], "198.51.100.99");
        assert_eq!(multi_hosts[1]["allocated_cpu_cores"], 3.5);
        assert_eq!(multi_hosts[2]["name"], "数据库服务器 (宿主机)");
        assert_eq!(multi_hosts[2]["ip"], "10.0.3.20");
        assert_eq!(multi_hosts[2]["allocated_cpu_cores"], 2.5);

        // 3) 云托管外部 RDS：无宿主机底层权限时独立渲染为远程数据库节点
        let mut db_rds = db_sep;
        db_rds.boot_id = None;
        db_rds.remote_host = None;
        db_rds.is_docker = false;
        db_rds.metrics_available = false;
        db_rds.endpoint_label = Some("rds.internal:5432".to_string());
        let rds_hosts = assemble_topology(&be_local, None, Some(db_rds));
        assert_eq!(rds_hosts.len(), 2);
        assert_eq!(rds_hosts[1]["name"], "远程数据库节点 (RDS/外部)");
        assert_eq!(rds_hosts[1]["metrics_available"], false);
    }
}
