/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use axum::body::Bytes;
use base64::Engine;
use hmac::{Hmac, Mac};
use md5::Md5;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

fn tos_http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(super::http_client::build_outbound_client)
}

type HmacSha256 = Hmac<Sha256>;

/// TOS4 空 body SHA256；Authorization 签名恒用此值（对齐 SDK sign_header，非预签名）
const EMPTY_PAYLOAD_HASH: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn hmac_sign(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC key error");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

/// TOS4 派生签名（Authorization / 预签名共用）
fn tos4_signature(
    secret_key: &str,
    date_short: &str,
    region: &str,
    string_to_sign: &str,
) -> String {
    let k_date = hmac_sign(secret_key.as_bytes(), date_short.as_bytes());
    let k_region = hmac_sign(&k_date, region.as_bytes());
    let k_service = hmac_sign(&k_region, b"tos");
    let k_signing = hmac_sign(&k_service, b"request");
    hex::encode(hmac_sign(&k_signing, string_to_sign.as_bytes()))
}

/// 去掉 http(s):// 与尾部 `/`，得到 host 或裸域名
fn endpoint_host(endpoint: &str) -> &str {
    let ep = endpoint.trim().trim_end_matches('/');
    ep.strip_prefix("https://")
        .or_else(|| ep.strip_prefix("http://"))
        .unwrap_or(ep)
}

/// TOS 存储配置
#[derive(Debug, Clone)]
pub struct TosConfig {
    pub access_key: String,
    pub secret_key: String,
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub path_prefix: String,
    pub custom_domain: String,
}

impl TosConfig {
    pub fn from_map(map: &HashMap<String, String>) -> Option<Self> {
        let ak = map.get("tos_access_key")?.trim().to_string();
        let sk = map.get("tos_secret_key")?.trim().to_string();
        let endpoint = map.get("tos_endpoint")?.trim().to_string();
        let raw_region = map.get("tos_region")?.trim();
        let region = raw_region.strip_prefix("bp-").unwrap_or(raw_region).to_string();
        let bucket = map.get("tos_bucket")?.trim().to_string();

        if ak.is_empty()
            || sk.is_empty()
            || endpoint.is_empty()
            || region.is_empty()
            || bucket.is_empty()
        {
            return None;
        }

        Some(Self {
            access_key: ak,
            secret_key: sk,
            endpoint,
            region,
            bucket,
            path_prefix: map
                .get("tos_path_prefix")
                .map(|s| s.trim().trim_matches('/').to_string())
                .unwrap_or_default(),
            custom_domain: map
                .get("tos_custom_domain")
                .map(|s| s.trim().to_string())
                .unwrap_or_default(),
        })
    }

    /// 将配置的 Endpoint 归一化为对外可访问的官方外网主机名：
    /// - 火山引擎国内内网 `*.ivolces.com` → `*.volces.com`
    /// - BytePlus 内网 `*.ibytepluses.com` / `*.ibytepluses.com.cn` → `*.bytepluses.com` / `*.bytepluses.com.cn`
    /// - 其余已为外网地址原样返回
    pub fn public_endpoint_host(&self) -> String {
        let ep = endpoint_host(&self.endpoint);
        let lower = ep.to_ascii_lowercase();
        if let Some(prefix) = lower.strip_suffix(".ivolces.com") {
            format!("{prefix}.volces.com")
        } else if let Some(prefix) = lower.strip_suffix(".ibytepluses.com") {
            format!("{prefix}.bytepluses.com")
        } else if let Some(prefix) = lower.strip_suffix(".ibytepluses.com.cn") {
            format!("{prefix}.bytepluses.com.cn")
        } else {
            ep.to_string()
        }
    }

    /// 配置是否指向内网上传端点（与外网读取域名不同）
    pub fn is_internal_endpoint(&self) -> bool {
        !endpoint_host(&self.endpoint).eq_ignore_ascii_case(&self.public_endpoint_host())
    }

    /// 生成文件的公开访问 URL（优先自定义域名 / CDN，否则恒走官方外网域名，绝不返回内网地址）
    pub fn file_url(&self, object_key: &str) -> String {
        let key = object_key.trim_start_matches('/');
        if !self.custom_domain.is_empty() {
            let raw = self.custom_domain.trim().trim_end_matches('/');
            let (scheme, host) = if let Some(h) = raw.strip_prefix("https://") {
                ("https", h.trim_end_matches('/'))
            } else if let Some(h) = raw.strip_prefix("http://") {
                ("http", h.trim_end_matches('/'))
            } else {
                ("https", raw)
            };
            return format!("{}://{}/{}", scheme, host, key);
        }
        self.public_request_target(key).2
    }

    /// Virtual-Hosted / Path-Style（桶名含 `.` 时走 Path-Style，避免证书不匹配）
    /// `object_key` 为空时为桶级路径（ListObjects 对象列表等）
    fn request_host_path_for(&self, ep: &str, object_key: &str) -> (String, String) {
        if self.bucket.contains('.') {
            let path = if object_key.is_empty() {
                format!("/{}", self.bucket)
            } else {
                format!("/{}/{}", self.bucket, object_key)
            };
            (ep.to_string(), path)
        } else if object_key.is_empty() {
            (format!("{}.{}", self.bucket, ep), "/".to_string())
        } else {
            (
                format!("{}.{}", self.bucket, ep),
                format!("/{}", object_key),
            )
        }
    }

    /// 服务端写/删专用：走配置的 endpoint（内网模式走内网省流量），返回 `(host, path, url)`
    fn official_request_target(&self, key: &str) -> (String, String, String) {
        let ep = endpoint_host(&self.endpoint);
        let (host, path) = self.request_host_path_for(ep, key);
        let url = format!("https://{}{}", host, path);
        (host, path, url)
    }

    /// 对外访问 / 预签名 / 服务端读取统一目标：恒走官方外网域名，返回 `(host, path, url)`
    fn public_request_target(&self, key: &str) -> (String, String, String) {
        let ep = self.public_endpoint_host();
        let (host, path) = self.request_host_path_for(&ep, key);
        let url = format!("https://{}{}", host, path);
        (host, path, url)
    }

    /// ListObjects 等桶级读取路径：恒走官方外网域名
    fn public_bucket_request_target(&self) -> (String, String) {
        let ep = self.public_endpoint_host();
        self.request_host_path_for(&ep, "")
    }

    /// 生成完整的 object key（含路径前缀）
    pub fn full_key(&self, filename: &str) -> String {
        super::object_store::join_object_key(&self.path_prefix, filename)
    }

    /// 从 file_url 反推 object key（同时兼容自定义域名、官方外网域名及历史可能落库的内网域名）
    pub fn extract_object_key(&self, file_url: &str) -> Option<String> {
        let try_base = |base: &str| -> Option<String> {
            let prefix = format!("{}/", base.trim_end_matches('/'));
            file_url.strip_prefix(&prefix).map(|s| s.to_string())
        };

        if let Some(key) = try_base(&self.file_url("")) {
            return Some(key);
        }
        if !self.custom_domain.is_empty() {
            if let Some(key) = try_base(&self.public_request_target("").2) {
                return Some(key);
            }
        }
        if self.is_internal_endpoint() {
            if let Some(key) = try_base(&self.official_request_target("").2) {
                return Some(key);
            }
        }
        None
    }
}

/// 额外重试次数（总尝试 = 1 + N）
const TOS_MAX_RETRY: u32 = 1;

#[inline]
fn tos_retryable_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 408 | 429) || status.is_server_error()
}

/// 构造 TOS URL：`query_pairs` 须已按 key 字母序；编码与签名共用同一 `Url`，避免 `/`↔`%2F` 不一致。
fn tos_request_url(
    host: &str,
    path: &str,
    query_pairs: &[(&str, &str)],
) -> Result<reqwest::Url, String> {
    let path = if path.is_empty() { "/" } else { path };
    let mut url = reqwest::Url::parse(&format!("https://{}{}", host, path))
        .map_err(|e| format!("TOS URL 无效: {}", e))?;
    if !query_pairs.is_empty() {
        let mut q = url.query_pairs_mut();
        for &(k, v) in query_pairs {
            q.append_pair(k, v);
        }
    }
    Ok(url)
}

/// TOS4 签名请求（list/put/delete/tagging 共用）。
/// SignedHeaders：host / content-type / x-tos-*；payload 恒 empty hash。
/// 网络错与 408/429/5xx 短退避重试，预签名不走此路径。
async fn signed_request(
    config: &TosConfig,
    method: reqwest::Method,
    host: &str,
    path: &str,
    query_pairs: &[(&str, &str)],
    extra_headers: &[(&str, &str)],
    body: Option<Bytes>,
    timeout: Duration,
) -> Result<reqwest::Response, String> {
    let url = tos_request_url(host, path, query_pairs)?;
    let mut attempt = 0u32;
    loop {
        if attempt > 0 {
            let ms = (100u64 << (attempt - 1)).min(1000);
            tokio::time::sleep(Duration::from_millis(ms)).await;
        }
        match signed_request_once(
            config,
            method.clone(),
            url.clone(),
            extra_headers,
            body.clone(),
            timeout,
        )
        .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() || !tos_retryable_status(status) || attempt >= TOS_MAX_RETRY
                {
                    return Ok(resp);
                }
                let _ = resp.bytes().await;
            }
            Err(e) if attempt >= TOS_MAX_RETRY => return Err(e),
            Err(_) => {}
        }
        attempt += 1;
    }
}

async fn signed_request_once(
    config: &TosConfig,
    method: reqwest::Method,
    url: reqwest::Url,
    extra_headers: &[(&str, &str)],
    body: Option<Bytes>,
    timeout: Duration,
) -> Result<reqwest::Response, String> {
    let host = url
        .host_str()
        .ok_or_else(|| "TOS URL 缺少 host".to_string())?
        .to_string();
    let path = url.path().to_string();
    let query = url.query().unwrap_or("").to_string();

    let now = chrono::Utc::now();
    let date_str = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_short = now.format("%Y%m%d").to_string();

    let mut sign_hdrs: Vec<(String, String)> = vec![
        ("host".into(), host.clone()),
        ("x-tos-date".into(), date_str.clone()),
    ];
    for (k, v) in extra_headers {
        let lk = k.to_ascii_lowercase();
        if lk == "content-type" || lk.starts_with("x-tos-") {
            sign_hdrs.push((lk, (*v).to_string()));
        }
    }
    sign_hdrs.sort_by(|a, b| a.0.cmp(&b.0));

    let signed_headers = sign_hdrs
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let mut canonical_headers = String::new();
    for (k, v) in &sign_hdrs {
        canonical_headers.push_str(k);
        canonical_headers.push(':');
        canonical_headers.push_str(v.trim());
        canonical_headers.push('\n');
    }

    let canonical_request = format!(
        "{method}\n{path}\n{query}\n{canonical_headers}\n{signed_headers}\n{payload}",
        method = method.as_str(),
        payload = EMPTY_PAYLOAD_HASH,
    );
    let credential_scope = format!("{}/{}/tos/request", date_short, config.region);
    let canonical_hash = hex::encode(Sha256::digest(canonical_request.as_bytes()));
    let string_to_sign = format!(
        "TOS4-HMAC-SHA256\n{}\n{}\n{}",
        date_str, credential_scope, canonical_hash
    );
    let signature = tos4_signature(
        &config.secret_key,
        &date_short,
        &config.region,
        &string_to_sign,
    );

    let auth = format!(
        "TOS4-HMAC-SHA256 Credential={}/{},SignedHeaders={},Signature={}",
        config.access_key, credential_scope, signed_headers, signature
    );

    let mut builder = tos_http()
        .request(method, url)
        .header("Host", &host)
        .header("x-tos-date", &date_str)
        .header("Authorization", &auth)
        .timeout(timeout);
    for (k, v) in extra_headers {
        builder = builder.header(*k, *v);
    }
    if let Some(b) = body {
        builder = builder.body(b);
    }

    builder
        .send()
        .await
        .map_err(|e| format!("TOS 请求失败: {}", e))
}

/// 测试当前配置：按配置端点写入测试文件 → 按外网端点 HEAD 校验读取 → 删除清理
pub async fn test_connection(config: &TosConfig) -> Result<String, String> {
    let key = config.full_key(&format!(
        "_connection_test/{}.txt",
        chrono::Utc::now().timestamp_millis()
    ));
    upload_file(
        config,
        &key,
        b"tokensbyte storage connection test".to_vec(),
        "text/plain",
        None,
    )
    .await
    .map_err(|e| format!("写入测试文件失败: {e}"))?;
    let read_res = head_object(config, &key).await;
    let del_res = delete_file(config, &key).await;
    match read_res {
        Ok(Some(_)) => {}
        Ok(None) => return Err("写入成功，但外网读取未找到测试文件 (404)".to_string()),
        Err(e) => return Err(format!("写入成功，但外网读取校验失败: {e}")),
    }
    if let Err(e) = del_res {
        return Err(format!("测试文件已写入 {key}，但删除失败: {e}"));
    }
    if config.is_internal_endpoint() {
        Ok(format!(
            "内网写入与外网读取均正常（外网域名：{}），已清理测试文件 {key}",
            config.public_endpoint_host()
        ))
    } else {
        Ok(format!("读写正常，已写入并删除测试文件 {key}"))
    }
}

/// ListBuckets 返回的桶。地域与内外网域名用来自动填存储配置。
#[derive(Debug, Clone, serde::Serialize)]
pub struct TosListedBucket {
    pub name: String,
    pub location: String,
    pub extranet_endpoint: String,
    pub intranet_endpoint: String,
}

/// 用 AK/SK 列举账号下的桶。未指定接入点时先走火山引擎公网，失败再试 BytePlus。
pub async fn list_buckets(
    access_key: &str,
    secret_key: &str,
    prefer_endpoint: &str,
) -> Result<Vec<TosListedBucket>, String> {
    let targets: [(&str, &str); 2] = if prefer_endpoint.contains("bytepluses.com") {
        [
            ("ap-southeast-1", "tos-ap-southeast-1.bytepluses.com"),
            ("cn-beijing", "tos-cn-beijing.volces.com"),
        ]
    } else {
        [
            ("cn-beijing", "tos-cn-beijing.volces.com"),
            ("ap-southeast-1", "tos-ap-southeast-1.bytepluses.com"),
        ]
    };
    let mut last_err = String::new();
    for (region, host) in targets {
        let config = TosConfig {
            access_key: access_key.to_string(),
            secret_key: secret_key.to_string(),
            endpoint: host.to_string(),
            region: region.to_string(),
            bucket: "list".to_string(),
            path_prefix: String::new(),
            custom_domain: String::new(),
        };
        match list_buckets_at(&config, host).await {
            Ok(buckets) => return Ok(buckets),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

async fn list_buckets_at(config: &TosConfig, host: &str) -> Result<Vec<TosListedBucket>, String> {
    let resp = signed_request(
        config,
        reqwest::Method::GET,
        host,
        "/",
        &[],
        &[],
        None,
        Duration::from_secs(15),
    )
    .await?;
    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("读取存储桶列表失败: {}", e))?;
    if !status.is_success() {
        let snippet: String = body.chars().take(300).collect();
        return Err(format!("列举存储桶失败 ({}): {}", status, snippet));
    }
    Ok(parse_buckets(&body))
}

/// ListBuckets：文档示例为 JSON；REST 也可能是 XML。
fn parse_buckets(body: &str) -> Vec<TosListedBucket> {
    let trimmed = body.trim_start();
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(arr) = v.get("Buckets").and_then(|b| b.as_array()) {
                return arr.iter().filter_map(bucket_from_json).collect();
            }
        }
    }
    let mut buckets = Vec::new();
    for block in body.split("<Bucket>").skip(1) {
        let Some(name) = extract_xml_value(block, "Name").filter(|s| !s.is_empty()) else {
            continue;
        };
        buckets.push(TosListedBucket {
            name,
            location: extract_xml_value(block, "Location")
                .or_else(|| extract_xml_value(block, "LocationConstraint"))
                .unwrap_or_default(),
            extranet_endpoint: extract_xml_value(block, "ExtranetEndpoint").unwrap_or_default(),
            intranet_endpoint: extract_xml_value(block, "IntranetEndpoint").unwrap_or_default(),
        });
    }
    buckets
}

fn bucket_from_json(v: &serde_json::Value) -> Option<TosListedBucket> {
    let name = v.get("Name")?.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    Some(TosListedBucket {
        name: name.to_string(),
        location: v
            .get("Location")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        extranet_endpoint: v
            .get("ExtranetEndpoint")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
        intranet_endpoint: v
            .get("IntranetEndpoint")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

/// 上传文件到 TOS（显式设置 x-tos-acl: default 继承桶 ACL）
pub async fn upload_file(
    config: &TosConfig,
    object_key: &str,
    data: Vec<u8>,
    content_type: &str,
    tags: Option<&str>,
) -> Result<String, String> {
    let key = object_key.trim_start_matches('/');
    let (host, path, _) = config.official_request_target(key);

    let mut extras: Vec<(String, String)> = vec![("x-tos-acl".into(), "default".into())];
    if !content_type.is_empty() {
        extras.push(("Content-Type".into(), content_type.to_string()));
    }
    // 对齐 SDK set_tagging → header x-tos-tagging
    if let Some(t) = tags.filter(|s| !s.is_empty()) {
        extras.push(("x-tos-tagging".into(), t.to_string()));
    }
    let extra_refs: Vec<(&str, &str)> = extras
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();

    let resp = signed_request(
        config,
        reqwest::Method::PUT,
        &host,
        &path,
        &[],
        &extra_refs,
        Some(Bytes::from(data)),
        super::http_client::download_timeout(),
    )
    .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("上传失败 ({}): {}", status, body));
    }
    Ok(config.file_url(object_key))
}

/// 通过网络 URL 由 TOS 直接抓取落桶（火山官方 FetchObject 接口，零服务器出入网带宽消耗）。
/// 跨区抓取 >~6s 时 TOS 会先发 HTTP 200 头保活、抓完再吐 JSON 体（失败也在 200 体内返错误 JSON），
/// 必须完整读完响应体并校验有效 ETag，严禁只看状态码提前 drop 响应断连。
pub async fn fetch_file_from_url(
    config: &TosConfig,
    object_key: &str,
    source_url: &str,
) -> Result<String, String> {
    let key = object_key.trim_start_matches('/');
    let (host, path, _) = config.official_request_target(key);

    let body_json = serde_json::json!({ "URL": source_url }).to_string();

    let resp = signed_request(
        config,
        reqwest::Method::POST,
        &host,
        &path,
        &[("fetch", "")],
        &[("Content-Type", "application/json")],
        Some(Bytes::from(body_json)),
        super::http_client::download_timeout(),
    )
    .await?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("TOS Fetch 读取响应失败 ({status}): {e}"))?;
    validate_fetch_response(status, &body)?;
    Ok(config.file_url(object_key))
}

fn validate_fetch_response(status: reqwest::StatusCode, body: &str) -> Result<(), String> {
    let trimmed = body.trim();
    let ok = status.is_success()
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok_and(|v| {
            let has_err = v["Code"].as_str().is_some_and(|c| !c.trim().is_empty());
            let has_etag = v
                .get("ETag")
                .or_else(|| v.get("Etag"))
                .and_then(|e| e.as_str())
                .is_some_and(|e| !e.trim().trim_matches('"').trim().is_empty());
            !has_err && has_etag
        });
    if ok {
        return Ok(());
    }
    let snippet: String = trimmed.chars().take(300).collect();
    Err(format!("TOS Fetch 失败 ({status}): {snippet}"))
}

/// 删除 TOS 文件（对象不存在视为成功，便于幂等清理）
pub async fn delete_file(config: &TosConfig, object_key: &str) -> Result<(), String> {
    delete_file_inner(config, object_key).await.map(|_| ())
}

/// Ok(true)=已删除；Ok(false)=本来就不存在(404)
async fn delete_file_inner(config: &TosConfig, object_key: &str) -> Result<bool, String> {
    let key = object_key.trim_start_matches('/');
    let (host, path, _) = config.official_request_target(key);

    let resp = signed_request(
        config,
        reqwest::Method::DELETE,
        &host,
        &path,
        &[],
        &[],
        None,
        Duration::from_secs(10),
    )
    .await?;

    let status = resp.status();
    if status.is_success() {
        return Ok(true);
    }
    if status.as_u16() == 404 {
        return Ok(false);
    }
    let body = resp.text().await.unwrap_or_default();
    Err(format!("删除失败 ({}): {}", status, body))
}

/// `purge_prefix` 结果：`success` = list 成功且无删除失败（list=0 仍可 success）。
#[derive(Debug)]
struct PurgeReport {
    prefix: String,
    listed: Option<usize>,
    deleted_ok: usize,
    missing: usize,
    fail: usize,
    errs: Vec<String>,
}

impl PurgeReport {
    fn success(&self) -> bool {
        self.fail == 0 && self.listed.is_some()
    }
}

impl std::fmt::Display for PurgeReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "prefix={}", self.prefix)?;
        match self.listed {
            Some(n) => write!(f, " list={n}")?,
            None => write!(f, " list=ERR")?,
        }
        write!(
            f,
            " deleted_ok={} missing={} fail={}",
            self.deleted_ok, self.missing, self.fail
        )?;
        if !self.errs.is_empty() {
            write!(f, " errs={}", self.errs.join(" | "))?;
        }
        Ok(())
    }
}

fn purge_push_key(keys: &mut std::collections::HashSet<String>, key: &str) {
    let key = key.trim().trim_start_matches('/');
    if !key.is_empty() {
        keys.insert(key.to_string());
    }
}

/// 清理相对前缀：合并 `extra_keys` + list 残留 + `.keep`，再并行删除。
async fn purge_prefix(
    config: &TosConfig,
    relative_prefix: &str,
    extra_keys: Vec<String>,
) -> PurgeReport {
    let prefix = relative_prefix.trim().trim_matches('/').to_string();
    let mut report = PurgeReport {
        prefix: config.full_key(&format!("{prefix}/")),
        listed: None,
        deleted_ok: 0,
        missing: 0,
        fail: 0,
        errs: Vec::new(),
    };
    let mut keys = std::collections::HashSet::<String>::new();

    for key in &extra_keys {
        purge_push_key(&mut keys, key);
    }

    match list_folder(config, &format!("{prefix}/")).await {
        Ok((objects, _)) => {
            report.listed = Some(objects.len());
            for obj in &objects {
                purge_push_key(&mut keys, &obj.key);
            }
        }
        Err(e) => {
            report.fail += 1;
            report.errs.push(format!("list: {e}"));
        }
    }

    purge_push_key(&mut keys, &config.full_key(&format!("{prefix}/.keep")));

    let key_list: Vec<String> = keys.into_iter().collect();
    let results =
        futures::future::join_all(key_list.iter().map(|k| delete_file_inner(config, k))).await;
    for (key, res) in key_list.iter().zip(results) {
        match res {
            Ok(true) => report.deleted_ok += 1,
            Ok(false) => report.missing += 1,
            Err(e) => {
                report.fail += 1;
                if report.errs.len() < 5 {
                    report.errs.push(format!("{key}: {e}"));
                }
            }
        }
    }
    report
}

/// 后台清理并打真实成功/失败日志（创作中心项目/工作流共用）。
pub fn spawn_purge(
    config: TosConfig,
    relative_prefix: String,
    extra_keys: Vec<String>,
    label: &'static str,
    id: i64,
) {
    tokio::spawn(async move {
        let report = purge_prefix(&config, &relative_prefix, extra_keys).await;
        if report.success() {
            tracing::info!("{} {} TOS 清理成功 {}", label, id, report);
        } else {
            tracing::warn!("{} {} TOS 清理异常 {}", label, id, report);
        }
    });
}

/// 生成预签名 PUT/GET URL（仅签 host，恒走官方外网 endpoint，确保前端直传与全网读取可达）
fn generate_presigned_url(
    config: &TosConfig,
    method: &str,
    object_key: &str,
    expires_secs: u64,
    extra_query: &[(&str, &str)],
    content_length: Option<i64>,
) -> String {
    let (host, path, base_url) = config.public_request_target(object_key.trim_start_matches('/'));
    let now = chrono::Utc::now();
    let date_str = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_short = now.format("%Y%m%d").to_string();
    let credential_scope = format!("{}/{}/tos/request", date_short, config.region);
    let credential_val = format!("{}/{}", config.access_key, credential_scope);

    // ASCII 字典序：content-length < host
    let (signed_headers, canonical_headers) = match content_length {
        Some(n) => (
            "content-length;host",
            format!("content-length:{}\nhost:{host}\n", n.max(1)),
        ),
        None => ("host", format!("host:{host}\n")),
    };

    let exp_str = expires_secs.max(1).to_string();
    let mut qparams: Vec<(&str, String)> = Vec::with_capacity(5 + extra_query.len());
    qparams.push(("X-Tos-Algorithm", "TOS4-HMAC-SHA256".into()));
    qparams.push(("X-Tos-Credential", credential_val));
    qparams.push(("X-Tos-Date", date_str.clone()));
    qparams.push(("X-Tos-Expires", exp_str));
    qparams.push(("X-Tos-SignedHeaders", signed_headers.into()));
    for (k, v) in extra_query {
        qparams.push((*k, (*v).to_string()));
    }
    qparams.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(&b.1)));

    let query = qparams
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");

    let canonical_request = format!(
        "{method}\n{path}\n{query}\n{canonical_headers}\n{signed_headers}\nUNSIGNED-PAYLOAD"
    );
    let canonical_hash = hex::encode(Sha256::digest(canonical_request.as_bytes()));
    let string_to_sign = format!(
        "TOS4-HMAC-SHA256\n{}\n{}\n{}",
        date_str, credential_scope, canonical_hash
    );
    let signature = tos4_signature(
        &config.secret_key,
        &date_short,
        &config.region,
        &string_to_sign,
    );

    format!("{}?{}&X-Tos-Signature={}", base_url, query, signature)
}

/// 生成预签名 PUT URL（前端/API 客户端直传；仅签 host，走官方 endpoint）
#[cfg(test)]
pub fn generate_presigned_put_url(
    config: &TosConfig,
    object_key: &str,
    expires_secs: u64,
) -> String {
    generate_presigned_url(config, "PUT", object_key, expires_secs, &[], None)
}

/// 生成锁定精确 `Content-Length` 的预签名 PUT URL（实传字节数不符时 TOS 网关直接 403 拒收）
pub fn generate_presigned_put_url_with_size(
    config: &TosConfig,
    object_key: &str,
    expires_secs: u64,
    content_length: i64,
) -> String {
    generate_presigned_url(
        config,
        "PUT",
        object_key,
        expires_secs,
        &[],
        Some(content_length),
    )
}

/// 生成带响应头覆盖（`response-content-disposition` / `response-content-type`）的限时签名 GET URL
pub fn generate_presigned_get_url_with_query(
    config: &TosConfig,
    object_key: &str,
    expires_secs: u64,
    extra_query: &[(&str, &str)],
) -> String {
    generate_presigned_url(config, "GET", object_key, expires_secs, extra_query, None)
}

/// 查询对象元信息（HEAD，统一走官方外网域名）：存在返回 `Ok(Some((size_bytes, content_type)))`，404 返回 `Ok(None)`
pub async fn head_object(
    config: &TosConfig,
    object_key: &str,
) -> Result<Option<(i64, String)>, String> {
    let key = object_key.trim_start_matches('/');
    let (host, path, _) = config.public_request_target(key);
    let resp = signed_request(
        config,
        reqwest::Method::HEAD,
        &host,
        &path,
        &[],
        &[],
        None,
        Duration::from_secs(10),
    )
    .await?;
    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("HEAD 失败 ({})", resp.status()));
    }
    let size = resp
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    Ok(Some((size, ct)))
}

/// 读取对象前 `max_bytes` 字节（统一走官方外网域名，用于直传完成后服务端魔数校验；空文件或 404 返回错误）
pub async fn get_object_head_bytes(
    config: &TosConfig,
    object_key: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let key = object_key.trim_start_matches('/');
    let (host, path, _) = config.public_request_target(key);
    let range = format!("bytes=0-{}", max_bytes.saturating_sub(1));
    let resp = signed_request(
        config,
        reqwest::Method::GET,
        &host,
        &path,
        &[],
        &[("Range", &range)],
        None,
        Duration::from_secs(15),
    )
    .await?;
    if !resp.status().is_success() {
        return Err(format!("读取对象头部失败 ({})", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| format!("读取对象失败: {e}"))?;
    Ok(bytes.to_vec())
}

/// 更新 TOS 文件标签（对齐 SDK：PUT ?tagging + JSON TagSet + Content-MD5）
pub async fn update_object_tags(
    config: &TosConfig,
    object_key: &str,
    tags: HashMap<String, String>,
) -> Result<(), String> {
    let key = object_key.trim_start_matches('/');
    let (host, path, _) = config.official_request_target(key);

    let tag_list: Vec<serde_json::Value> = tags
        .into_iter()
        .map(|(k, v)| serde_json::json!({"Key": k, "Value": v}))
        .collect();
    let body = serde_json::json!({"TagSet": {"Tags": tag_list}}).to_string();
    let body_bytes = body.into_bytes();

    let content_md5 = base64::engine::general_purpose::STANDARD.encode(Md5::digest(&body_bytes));

    let resp = signed_request(
        config,
        reqwest::Method::PUT,
        &host,
        &path,
        &[("tagging", "")],
        &[
            ("Content-Type", "application/json"),
            ("Content-MD5", &content_md5),
        ],
        Some(Bytes::from(body_bytes)),
        Duration::from_secs(10),
    )
    .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("设置标签失败 ({}): {}", status, text));
    }
    Ok(())
}

/// TOS 文件夹中的对象信息
#[derive(Debug, Clone, serde::Serialize)]
pub struct TosObject {
    pub key: String,
    pub size: i64,
    pub last_modified: String,
}

/// ListObjectsV2 单页上限；超过则用 continuation-token 续页
const TOS_LIST_PAGE_SIZE: &str = "1000";
/// 防异常死循环（1000×100 = 10 万对象）
const TOS_LIST_MAX_PAGES: usize = 100;

/// 列出 TOS 文件夹下的所有文件（ListObjectsV2，自动续页）
pub async fn list_folder(
    config: &TosConfig,
    folder_prefix: &str,
) -> Result<(Vec<TosObject>, i64), String> {
    let full_prefix = config.full_key(folder_prefix);
    let prefix = if full_prefix.ends_with('/') {
        full_prefix
    } else {
        format!("{}/", full_prefix)
    };

    let (host, path) = config.public_bucket_request_target();
    let mut objects = Vec::new();
    let mut continuation: Option<String> = None;

    for _ in 0..TOS_LIST_MAX_PAGES {
        // 按字母序组装（continuation-token < list-type < max-keys < prefix）
        let mut query: Vec<(&str, &str)> = Vec::with_capacity(4);
        if let Some(token) = continuation.as_deref() {
            query.push(("continuation-token", token));
        }
        query.push(("list-type", "2"));
        query.push(("max-keys", TOS_LIST_PAGE_SIZE));
        query.push(("prefix", prefix.as_str()));

        let resp = signed_request(
            config,
            reqwest::Method::GET,
            &host,
            &path,
            &query,
            &[],
            None,
            Duration::from_secs(10),
        )
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("TOS ListObjects 失败 ({}): {}", status, body));
        }

        let body = resp
            .text()
            .await
            .map_err(|e| format!("读取响应失败: {}", e))?;

        objects.extend(parse_list_objects(&body));

        let truncated = extract_xml_value(&body, "IsTruncated")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if !truncated {
            break;
        }
        match extract_xml_value(&body, "NextContinuationToken") {
            Some(token) if !token.is_empty() => continuation = Some(token),
            _ => break,
        }
    }

    let mut total_size: i64 = 0;
    objects.retain(|o| {
        // 跳过零字节目录占位（非真实对象）
        if o.size == 0 && o.key.ends_with('/') {
            false
        } else {
            total_size += o.size;
            true
        }
    });

    Ok((objects, total_size))
}

fn parse_list_objects(body: &str) -> Vec<TosObject> {
    let mut objects = Vec::new();
    for content_block in body.split("<Contents").skip(1) {
        let Some((_, body_part)) = content_block.split_once('>') else {
            continue;
        };
        let Some(end) = body_part.find("</Contents>") else {
            continue;
        };
        let block = &body_part[..end];
        let Some(key) = extract_xml_value(block, "Key").filter(|k| !k.is_empty()) else {
            continue;
        };
        let size = extract_xml_value(block, "Size")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let last_modified = extract_xml_value(block, "LastModified").unwrap_or_default();
        objects.push(TosObject {
            key,
            size,
            last_modified,
        });
    }
    objects
}

fn extract_xml_value(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let start = xml.find(&open)? + open.len();
    let end = xml.find(&close)?;
    Some(xml[start..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::{parse_buckets, validate_fetch_response};

    #[test]
    fn list_buckets_json_keeps_location_and_endpoints() {
        let body = r#"{
            "Buckets": [{
                "Name": "buckettest001",
                "Location": "cn-beijing",
                "ExtranetEndpoint": "tos-cn-beijing.volces.com",
                "IntranetEndpoint": "tos-cn-beijing.ivolces.com"
            }]
        }"#;
        let buckets = parse_buckets(body);
        assert_eq!(buckets.len(), 1);
        assert_eq!(buckets[0].name, "buckettest001");
        assert_eq!(buckets[0].location, "cn-beijing");
        assert_eq!(buckets[0].extranet_endpoint, "tos-cn-beijing.volces.com");
        assert_eq!(buckets[0].intranet_endpoint, "tos-cn-beijing.ivolces.com");
    }

    #[test]
    fn list_buckets_xml_keeps_location_and_endpoints() {
        let body = r#"<ListAllMyBucketsResult><Buckets><Bucket>
            <Name>demo</Name><Location>ap-southeast-1</Location>
            <ExtranetEndpoint>tos-ap-southeast-1.bytepluses.com</ExtranetEndpoint>
            <IntranetEndpoint>tos-ap-southeast-1.ibytepluses.com</IntranetEndpoint>
        </Bucket></Buckets></ListAllMyBucketsResult>"#;
        let buckets = parse_buckets(body);
        assert_eq!(buckets.len(), 1);
        assert_eq!(buckets[0].name, "demo");
        assert_eq!(buckets[0].location, "ap-southeast-1");
        assert_eq!(
            buckets[0].extranet_endpoint,
            "tos-ap-southeast-1.bytepluses.com"
        );
    }

    #[test]
    fn fetch_response_requires_2xx_json_with_valid_etag_and_no_error_code() {
        use reqwest::StatusCode;
        for ok_body in [
            "\n\n{\"ETag\":\"\\\"d41d8cd98f00b204e9800998ecf8427e\\\"\"}",
            r#"{"Etag":"1b2cf535f27731c974343645a3985328-3"}"#,
        ] {
            assert!(validate_fetch_response(StatusCode::OK, ok_body).is_ok());
        }
        for (st, bad_body) in [
            (
                StatusCode::OK,
                r#"{"Code":"FetchObjectFailed","Message":"source timeout","EC":"0017-00000001"}"#,
            ),
            (StatusCode::OK, ""),
            (StatusCode::OK, r#"{"ETag":"\"\""}"#),
            (StatusCode::OK, "ok"),
            (StatusCode::BAD_GATEWAY, r#"{"ETag":"abc"}"#),
            (StatusCode::BAD_REQUEST, r#"{"Code":"InvalidArgument"}"#),
        ] {
            assert!(validate_fetch_response(st, bad_body).is_err());
        }
    }

    #[test]
    fn internal_tos_endpoint_keeps_internal_write_and_uses_external_for_public_urls_and_reads() {
        let cn = super::TosConfig {
            access_key: "ak".into(),
            secret_key: "sk".into(),
            endpoint: "https://tos-cn-beijing.ivolces.com".into(),
            region: "cn-beijing".into(),
            bucket: "my-bucket".into(),
            path_prefix: "site".into(),
            custom_domain: String::new(),
        };
        assert!(cn.is_internal_endpoint());
        assert_eq!(cn.public_endpoint_host(), "tos-cn-beijing.volces.com");
        // 服务端上传仍走内网
        assert_eq!(
            cn.official_request_target("site/a.png").0,
            "my-bucket.tos-cn-beijing.ivolces.com"
        );
        // 对外 URL 与预签名均走外网，绝不暴露 ivolces.com
        assert_eq!(
            cn.file_url("site/a.png"),
            "https://my-bucket.tos-cn-beijing.volces.com/site/a.png"
        );
        let put_url = super::generate_presigned_put_url(&cn, "site/a.png", 300);
        assert!(put_url.starts_with("https://my-bucket.tos-cn-beijing.volces.com/site/a.png?"));
        assert!(!put_url.contains("ivolces.com"));
        let get_url = super::generate_presigned_get_url_with_query(&cn, "site/a.png", 300, &[]);
        assert!(get_url.starts_with("https://my-bucket.tos-cn-beijing.volces.com/site/a.png?"));
        assert!(!get_url.contains("ivolces.com"));
        // extract_object_key 同时兼容外网与历史内网 URL
        assert_eq!(
            cn.extract_object_key("https://my-bucket.tos-cn-beijing.volces.com/site/a.png")
                .as_deref(),
            Some("site/a.png")
        );
        assert_eq!(
            cn.extract_object_key("https://my-bucket.tos-cn-beijing.ivolces.com/site/a.png")
                .as_deref(),
            Some("site/a.png")
        );

        // BytePlus 海外内网 & 国内 .com.cn 内网
        let bp_intl = super::TosConfig {
            endpoint: "https://tos-ap-southeast-1.ibytepluses.com".into(),
            region: "ap-southeast-1".into(),
            ..cn.clone()
        };
        assert_eq!(
            bp_intl.file_url("a.mp4"),
            "https://my-bucket.tos-ap-southeast-1.bytepluses.com/a.mp4"
        );
        let bp_cn = super::TosConfig {
            endpoint: "https://tos-cn-beijing.ibytepluses.com.cn".into(),
            ..cn
        };
        assert_eq!(
            bp_cn.file_url("a.mp4"),
            "https://my-bucket.tos-cn-beijing.bytepluses.com.cn/a.mp4"
        );
    }
}
