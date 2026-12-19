/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 对象存储门面：系统内置（TOS / COS）与插件内置第三方存储共用上传、删除、预签名、列举，调用方与核心层均不绑定具体第三方厂商。

use chrono::{DateTime, Utc};
use std::collections::HashMap;

#[cfg(feature = "plugin_third_party_storage")]
use crate::api::plugins::third_party_storage::{ThirdPartyKind, ThirdPartyStore};
use crate::models::{StorageProfile, StorageSettings};
use crate::services::cos::{self, CosConfig};
use crate::services::tos::{self, TosConfig, TosObject};

/// 编译期静态存储厂商描述符：全系统唯一的厂商字段、校验规则与文案真源（零运行时分配）
#[derive(Debug, Clone, Copy)]
pub struct StoreVendorSpec {
    pub key: &'static str,
    pub display_name: &'static str,
    pub missing_cred_msg: &'static str,
    pub key_id_field: &'static str,
    pub key_secret_field: &'static str,
    pub key_secret_masked_field: &'static str,
    pub endpoint_field: &'static str,
    pub region_field: &'static str,
    pub bucket_field: &'static str,
    pub path_prefix_field: &'static str,
    pub custom_domain_field: &'static str,
    pub region_optional: bool,
    pub numeric_bucket: bool,
    /// 归属插件标识：`None` 表示系统内置，`Some(...)` 表示插件内置
    pub plugin_name: Option<&'static str>,
    /// 归属插件展示名称（用于报错与提示文案）
    pub plugin_title: Option<&'static str>,
}

impl StoreVendorSpec {
    pub const fn non_secret_fields(&self) -> [&'static str; 6] {
        [
            self.key_id_field,
            self.endpoint_field,
            self.region_field,
            self.bucket_field,
            self.path_prefix_field,
            self.custom_domain_field,
        ]
    }
}

const TOS_SPEC: StoreVendorSpec = StoreVendorSpec {
    key: "tos",
    display_name: "火山引擎 TOS",
    missing_cred_msg: "请先填写 Access Key 和 Secret Key",
    key_id_field: "tos_access_key",
    key_secret_field: "tos_secret_key",
    key_secret_masked_field: "tos_secret_key_masked",
    endpoint_field: "tos_endpoint",
    region_field: "tos_region",
    bucket_field: "tos_bucket",
    path_prefix_field: "tos_path_prefix",
    custom_domain_field: "tos_custom_domain",
    region_optional: false,
    numeric_bucket: false,
    plugin_name: None,
    plugin_title: None,
};

const COS_SPEC: StoreVendorSpec = StoreVendorSpec {
    key: "cos",
    display_name: "腾讯云 COS",
    missing_cred_msg: "请先填写 SecretId 和 SecretKey",
    key_id_field: "cos_secret_id",
    key_secret_field: "cos_secret_key",
    key_secret_masked_field: "cos_secret_key_masked",
    endpoint_field: "cos_endpoint",
    region_field: "cos_region",
    bucket_field: "cos_bucket",
    path_prefix_field: "cos_path_prefix",
    custom_domain_field: "cos_custom_domain",
    region_optional: false,
    numeric_bucket: false,
    plugin_name: None,
    plugin_title: None,
};

/// 全站对象存储服务商类型：系统内置直接在此注册，插件扩展统一走 `ThirdParty(...)` 零侵入接入
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreKind {
    Tos,
    Cos,
    #[cfg(feature = "plugin_third_party_storage")]
    ThirdParty(ThirdPartyKind),
}

const BUILTIN_STORE_KINDS: [StoreKind; 2] = [StoreKind::Tos, StoreKind::Cos];

#[derive(Debug, Clone)]
pub struct StoredObject {
    pub url: String,
    pub key: String,
}

pub enum FetchUrlOutcome {
    Fetched(StoredObject),
    Unsupported,
    FailedRetryStream(String),
    FailedNoFallback(String),
}

/// 插件 `default_provider=global`：上传跟随站点设置，不是一个独立厂商。
pub fn is_global_storage_default(s: &str) -> bool {
    s.eq_ignore_ascii_case("global")
}

/// 上传文件名的扩展名：小写、仅字母数字且不超过 8 位，否则用 `fallback`
pub fn upload_ext(file_name: &str, fallback: &str) -> String {
    file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_else(|| fallback.to_string())
}

/// 校验 SVG 文本安全性：拒绝脚本、XXE 实体、嵌入框架、动画、事件处理器与外部 href 引用。
pub fn validate_safe_svg(svg: &str) -> Result<(), &'static str> {
    if svg.len() > 512 * 1024 {
        return Err("SVG 内容过大 (最大 512KB)");
    }
    let lower = svg.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|&c| c > '\x20').collect();
    if lower.contains("<!doctype")
        || lower.contains("<!entity")
        || lower.contains("<script")
        || lower.contains("<foreignobject")
        || lower.contains("<iframe")
        || lower.contains("<object")
        || lower.contains("<embed")
        || lower.contains("<set")
        || lower.contains("<animate")
        || lower.contains("<style")
        || compact.contains("javascript:")
        || compact.contains("data:text/html")
        || compact.contains("data:image/svg")
        || compact.contains("vbscript:")
    {
        return Err("SVG 含有不安全脚本或嵌入标签");
    }
    static RE_EVENT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"[\s"'/<]+on[a-z0-9_]+\s*="#).unwrap()
    });
    static RE_HREF: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?:^|[\s"'/])(?:xlink:)?href\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"']+))"#)
            .unwrap()
    });
    if RE_EVENT.is_match(&lower) {
        return Err("SVG 含有不安全的事件处理器");
    }
    for cap in RE_HREF.captures_iter(&lower) {
        let val = cap
            .get(1)
            .or_else(|| cap.get(2))
            .or_else(|| cap.get(3))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if !val.is_empty() && !val.starts_with('#') {
            return Err("SVG 含有不安全的外部引用属性");
        }
    }
    Ok(())
}

/// 按真实文件头魔数识别上传图片并返回 `(规范扩展名, 规范 MIME)`，彻底杜绝伪造 Content-Type 或任意扩展名上传。
pub fn sniff_safe_upload_image(
    data: &[u8],
    allow_ico: bool,
    allow_svg: bool,
) -> Result<(&'static str, &'static str), &'static str> {
    if data.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Ok(("png", "image/png"));
    }
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok(("jpg", "image/jpeg"));
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return Ok(("gif", "image/gif"));
    }
    if data.len() >= 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        return Ok(("webp", "image/webp"));
    }
    if allow_ico
        && data.len() >= 4
        && (data.starts_with(&[0x00, 0x00, 0x01, 0x00])
            || data.starts_with(&[0x00, 0x00, 0x02, 0x00]))
    {
        return Ok(("ico", "image/x-icon"));
    }
    if allow_svg {
        if let Ok(text) = std::str::from_utf8(data) {
            let trimmed = text.trim_start_matches('\u{feff}').trim_start();
            let lower_head = trimmed
                .get(..trimmed.len().min(256))
                .unwrap_or(trimmed)
                .to_ascii_lowercase();
            if (lower_head.starts_with("<svg") || lower_head.starts_with("<?xml"))
                && trimmed.to_ascii_lowercase().contains("<svg")
            {
                validate_safe_svg(trimmed)?;
                return Ok(("svg", "image/svg+xml"));
            }
        }
    }
    Err("图片内容格式校验失败，请上传有效的图片文件")
}

/// 站点存储里插件文件的统一根：`{path_prefix}/plugins/{插件名}/`
const PLUGINS_DIR: &str = "plugins";

/// 站点存储里用户数据的统一根：`{path_prefix}/users/{uid}/{UserFolder}/`
const USERS_DIR: &str = "users";

/// 站点自身文件在 `{path_prefix}/` 下的固定目录
#[derive(Debug, Clone, Copy)]
pub enum SiteFolder {
    /// 后台基础设置里的图片（站点 Logo 等）
    Settings,
    ChannelCache,
}

impl SiteFolder {
    fn as_str(self) -> &'static str {
        match self {
            SiteFolder::Settings => "settings",
            SiteFolder::ChannelCache => "channel_cache",
        }
    }
}

/// 单个用户名下的数据分类（`users/{uid}/` 下一级）
#[derive(Debug, Clone, Copy)]
pub enum UserFolder {
    Kyc,
    Avatar,
}

impl UserFolder {
    fn as_str(self) -> &'static str {
        match self {
            UserFolder::Kyc => "kyc",
            UserFolder::Avatar => "avatar",
        }
    }
}

impl StoreKind {
    /// 枚举当前编译包全部已注册的对象存储服务商（系统内置 + 插件内置）。
    /// 插件目录新增存储厂商时自动纳入，核心门面与业务模块零改动。
    pub fn all() -> &'static [Self] {
        #[cfg(feature = "plugin_third_party_storage")]
        {
            static ALL: std::sync::LazyLock<Vec<StoreKind>> = std::sync::LazyLock::new(|| {
                let mut list =
                    Vec::with_capacity(BUILTIN_STORE_KINDS.len() + ThirdPartyKind::ALL.len());
                list.extend_from_slice(&BUILTIN_STORE_KINDS);
                for &tp in ThirdPartyKind::ALL {
                    list.push(StoreKind::ThirdParty(tp));
                }
                list
            });
            ALL.as_slice()
        }
        #[cfg(not(feature = "plugin_third_party_storage"))]
        {
            &BUILTIN_STORE_KINDS
        }
    }

    pub const fn spec(self) -> &'static StoreVendorSpec {
        match self {
            StoreKind::Tos => &TOS_SPEC,
            StoreKind::Cos => &COS_SPEC,
            #[cfg(feature = "plugin_third_party_storage")]
            StoreKind::ThirdParty(tp) => tp.spec(),
        }
    }

    pub const fn as_str(self) -> &'static str {
        self.spec().key
    }

    pub const fn is_plugin_provider(self) -> bool {
        self.spec().plugin_name.is_some()
    }

    /// 零堆分配精确解析已注册的存储服务商标识
    pub fn try_parse(s: &str) -> Option<Self> {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        Self::all()
            .iter()
            .copied()
            .find(|k| t.eq_ignore_ascii_case(k.as_str()))
    }

    pub fn parse(s: &str) -> Self {
        Self::try_parse(s).unwrap_or(StoreKind::Tos)
    }

    pub fn is_plugin_secret_field(field: &str) -> bool {
        Self::all().iter().any(|k| k.spec().key_secret_field == field)
    }
}

#[derive(Debug, Clone)]
pub enum ObjectStore {
    Tos(TosConfig),
    Cos(CosConfig),
    #[cfg(feature = "plugin_third_party_storage")]
    ThirdParty(ThirdPartyStore),
}

impl ObjectStore {
    pub fn provider(&self) -> &'static str {
        match self {
            ObjectStore::Tos(_) => StoreKind::Tos.as_str(),
            ObjectStore::Cos(_) => StoreKind::Cos.as_str(),
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.provider(),
        }
    }

    /// 是否优先走云端 URL 直拉（免服务器中转带宽）
    pub fn prefers_cloud_pull(&self) -> bool {
        match self {
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.prefers_cloud_pull(),
            ObjectStore::Tos(_) | ObjectStore::Cos(_) => false,
        }
    }

    /// 是否直接返回已落库公开/CDN 播放 URL（无需临时预签名 GET，删除时优先从 URL 反推云端文件标识）
    pub fn uses_direct_media_url(&self) -> bool {
        match self {
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.uses_direct_media_url(),
            ObjectStore::Tos(_) | ObjectStore::Cos(_) => false,
        }
    }

    pub fn bucket(&self) -> &str {
        match self {
            ObjectStore::Tos(c) => &c.bucket,
            ObjectStore::Cos(c) => &c.bucket,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.bucket(),
        }
    }

    pub fn endpoint(&self) -> &str {
        match self {
            ObjectStore::Tos(c) => &c.endpoint,
            ObjectStore::Cos(c) => &c.endpoint,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.endpoint(),
        }
    }

    /// 归一化后的对外官方外网主机名（内网端点自动映射为对应公网域名）
    pub fn public_endpoint_host(&self) -> String {
        match self {
            ObjectStore::Tos(c) => c.public_endpoint_host(),
            ObjectStore::Cos(c) => c.public_endpoint_host(),
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.public_endpoint_host(),
        }
    }

    pub fn path_prefix(&self) -> &str {
        match self {
            ObjectStore::Tos(c) => &c.path_prefix,
            ObjectStore::Cos(c) => &c.path_prefix,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.path_prefix(),
        }
    }

    pub fn region(&self) -> &str {
        match self {
            ObjectStore::Tos(c) => &c.region,
            ObjectStore::Cos(c) => &c.region,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.region(),
        }
    }

    pub fn from_profile(p: &StorageProfile) -> Option<Self> {
        let ak = p.access_key.trim();
        let sk = p.secret_key.trim();
        let endpoint = p.endpoint.trim();
        let region = p.region.trim();
        let bucket = p.bucket.trim();
        if ak.is_empty() || sk.is_empty() || endpoint.is_empty() || bucket.is_empty() {
            return None;
        }
        let kind = if p.provider.trim().is_empty() {
            StoreKind::Tos
        } else {
            StoreKind::try_parse(&p.provider)?
        };
        match kind {
            StoreKind::Tos => {
                if region.is_empty() {
                    return None;
                }
                Some(ObjectStore::Tos(TosConfig {
                    access_key: ak.to_string(),
                    secret_key: sk.to_string(),
                    endpoint: endpoint.to_string(),
                    region: region.strip_prefix("bp-").unwrap_or(region).to_string(),
                    bucket: bucket.to_string(),
                    path_prefix: p.path_prefix.trim().trim_matches('/').to_string(),
                    custom_domain: p.custom_domain.trim().to_string(),
                }))
            }
            StoreKind::Cos => CosConfig::from_fields(
                ak,
                sk,
                endpoint,
                region,
                bucket,
                &p.path_prefix,
                &p.custom_domain,
            )
            .map(ObjectStore::Cos),
            #[cfg(feature = "plugin_third_party_storage")]
            StoreKind::ThirdParty(tp) => ThirdPartyStore::from_fields(
                tp,
                ak,
                sk,
                endpoint,
                region,
                bucket,
                &p.path_prefix,
                &p.custom_domain,
            )
            .map(ObjectStore::ThirdParty),
        }
    }

    pub fn from_settings_default_with_id(s: &StorageSettings) -> Option<(String, Self)> {
        let eff = s.effective();
        let p = eff.default_profile()?;
        Self::from_profile(p).map(|st| (p.id.clone(), st))
    }

    /// 按配置项 ID（优先精确命中）或旧版厂商标识（同厂商默认项优先，否则取首个完整项）解析站点存储
    pub fn from_settings_by_ref(s: &StorageSettings, target: &str) -> Option<(String, Self)> {
        let key = target.trim();
        if key.is_empty() || key.eq_ignore_ascii_case("none") {
            return None;
        }
        let eff = s.effective();
        if let Some(p) = eff.find_profile(key) {
            return Self::from_profile(p).map(|st| (p.id.clone(), st));
        }
        if let Some(kind) = StoreKind::try_parse(key) {
            let vendor = kind.as_str();
            if let Some(def) = eff
                .default_profile()
                .filter(|p| p.normalized_provider() == vendor)
            {
                if let Some(st) = Self::from_profile(def) {
                    return Some((def.id.clone(), st));
                }
            }
            for p in &eff.profiles {
                if p.normalized_provider() == vendor {
                    if let Some(st) = Self::from_profile(p) {
                        return Some((p.id.clone(), st));
                    }
                }
            }
        }
        None
    }

    pub fn from_settings_for(s: &StorageSettings, kind: StoreKind) -> Option<Self> {
        Self::from_settings_by_ref(s, kind.as_str()).map(|(_, st)| st)
    }

    /// 枚举站点所有已配齐凭证的对象存储（默认项置顶，其余按列表顺序），供列举/签名/历史清理跨多桶查找
    pub fn all_from_settings(s: &StorageSettings) -> Vec<(String, Self)> {
        let eff = s.effective();
        let mut out = Vec::new();
        let def_id = eff.default_profile_id.trim();
        if let Some(def) = eff.default_profile() {
            if let Some(st) = Self::from_profile(def) {
                out.push((def.id.clone(), st));
            }
        }
        for p in &eff.profiles {
            if !def_id.is_empty() && p.id == def_id {
                continue;
            }
            if let Some(st) = Self::from_profile(p) {
                out.push((p.id.clone(), st));
            }
        }
        out
    }

    pub fn from_plugin_map_for(map: &HashMap<String, String>, kind: StoreKind) -> Option<Self> {
        match kind {
            StoreKind::Tos => TosConfig::from_map(map).map(ObjectStore::Tos),
            StoreKind::Cos => CosConfig::from_map(map).map(ObjectStore::Cos),
            #[cfg(feature = "plugin_third_party_storage")]
            StoreKind::ThirdParty(tp) => {
                ThirdPartyStore::from_plugin_map(tp, map).map(ObjectStore::ThirdParty)
            }
        }
    }

    pub fn full_key(&self, filename: &str) -> String {
        join_object_key(self.path_prefix(), filename)
    }

    pub fn site_key(&self, folder: SiteFolder, relative: &str) -> String {
        self.full_key(&format!(
            "{}/{}",
            folder.as_str(),
            relative.trim_start_matches('/')
        ))
    }

    pub fn user_key(&self, uid: &str, folder: UserFolder, relative: &str) -> String {
        self.full_key(&format!(
            "{USERS_DIR}/{}/{}/{}",
            uid.trim(),
            folder.as_str(),
            relative.trim_start_matches('/')
        ))
    }

    fn path_prefix_mut(&mut self) -> &mut String {
        match self {
            ObjectStore::Tos(c) => &mut c.path_prefix,
            ObjectStore::Cos(c) => &mut c.path_prefix,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.path_prefix_mut(),
        }
    }

    pub fn clear_path_prefix(&mut self) {
        self.path_prefix_mut().clear();
    }

    /// 站点存储交给插件用时，前缀下沉到 `plugins/{插件名}`；插件独立配置的存储不走这里。
    pub fn scoped_to_plugin(mut self, plugin_name: &str) -> Self {
        let name: String = plugin_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let prefix = self.path_prefix_mut();
        *prefix = join_object_key(prefix, &format!("{PLUGINS_DIR}/{name}"));
        self
    }

    pub fn file_url(&self, object_key: &str) -> String {
        match self {
            ObjectStore::Tos(c) => c.file_url(object_key),
            ObjectStore::Cos(c) => c.file_url(object_key),
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.file_url(object_key),
        }
    }

    pub fn extract_object_key(&self, file_url: &str) -> Option<String> {
        match self {
            ObjectStore::Tos(c) => c.extract_object_key(file_url),
            ObjectStore::Cos(c) => c.extract_object_key(file_url),
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.extract_object_key(file_url),
        }
    }

    pub async fn test_connection(&self) -> Result<String, String> {
        match self {
            ObjectStore::Tos(c) => tos::test_connection(c).await,
            ObjectStore::Cos(c) => cos::test_connection(c).await,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.test_connection().await,
        }
    }

    pub async fn upload_file(
        &self,
        object_key: &str,
        data: Vec<u8>,
        content_type: &str,
        tags: Option<&str>,
    ) -> Result<String, String> {
        self.upload_file_with_expire(object_key, data, content_type, tags, None)
            .await
            .map(|o| o.url)
    }

    pub async fn upload_file_with_expire(
        &self,
        object_key: &str,
        data: Vec<u8>,
        content_type: &str,
        tags: Option<&str>,
        #[allow(unused_variables)] expire_at: Option<DateTime<Utc>>,
    ) -> Result<StoredObject, String> {
        match self {
            ObjectStore::Tos(c) => tos::upload_file(c, object_key, data, content_type, tags)
                .await
                .map(|url| StoredObject {
                    url,
                    key: object_key.to_string(),
                }),
            ObjectStore::Cos(c) => cos::upload_file(c, object_key, data, content_type, tags)
                .await
                .map(|url| StoredObject {
                    url,
                    key: object_key.to_string(),
                }),
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => {
                tp.upload_file_with_expire(object_key, data, content_type, tags, expire_at)
                    .await
            }
        }
    }

    /// 通过网络 URL 由云厂商原生直拉落库（免服务器中转带宽）
    pub async fn fetch_from_url(
        &self,
        object_key: &str,
        source_url: &str,
        #[allow(unused_variables)] expire_at: Option<DateTime<Utc>>,
    ) -> FetchUrlOutcome {
        match self {
            ObjectStore::Tos(c) => match tos::fetch_file_from_url(c, object_key, source_url).await {
                Ok(url) => FetchUrlOutcome::Fetched(StoredObject {
                    url,
                    key: object_key.to_string(),
                }),
                Err(e) => FetchUrlOutcome::FailedRetryStream(e),
            },
            ObjectStore::Cos(_) => FetchUrlOutcome::Unsupported,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.fetch_from_url(object_key, source_url, expire_at).await,
        }
    }

    pub async fn delete_file(&self, object_key: &str) -> Result<(), String> {
        match self {
            ObjectStore::Tos(c) => tos::delete_file(c, object_key).await,
            ObjectStore::Cos(c) => cos::delete_file(c, object_key).await,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.delete_file(object_key).await,
        }
    }

    /// 双阶段预签名 PUT 第一步：TOS/COS 同步直出；插件扩展存储可按协议换取临时凭证
    pub async fn prepare_presigned_put(
        &self,
        object_key: &str,
        expires_secs: u64,
        content_length: i64,
    ) -> Result<String, String> {
        match self {
            ObjectStore::Tos(c) => Ok(tos::generate_presigned_put_url_with_size(
                c,
                object_key,
                expires_secs,
                content_length,
            )),
            ObjectStore::Cos(c) => Ok(cos::generate_presigned_put_url_with_size(
                c,
                object_key,
                expires_secs,
                content_length,
            )),
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => {
                tp.prepare_presigned_put(object_key, expires_secs, content_length)
                    .await
            }
        }
    }

    /// 双阶段预签名 PUT 第二步：TOS/COS 为 no-op；需要确认提交的扩展存储在此提交并返回最终播放 URL
    pub async fn finalize_presigned_put(
        &self,
        #[allow(unused_variables)] object_key: &str,
    ) -> Result<Option<String>, String> {
        match self {
            ObjectStore::Tos(_) | ObjectStore::Cos(_) => Ok(None),
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.finalize_presigned_put(object_key).await,
        }
    }

    pub fn generate_presigned_get_url_with_query(
        &self,
        object_key: &str,
        expires_secs: u64,
        extra_query: &[(&str, &str)],
    ) -> String {
        match self {
            ObjectStore::Tos(c) => {
                tos::generate_presigned_get_url_with_query(c, object_key, expires_secs, extra_query)
            }
            ObjectStore::Cos(c) => {
                cos::generate_presigned_get_url_with_query(c, object_key, expires_secs, extra_query)
            }
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => {
                tp.generate_presigned_get_url_with_query(object_key, expires_secs, extra_query)
            }
        }
    }

    pub async fn head_object(&self, object_key: &str) -> Result<Option<(i64, String)>, String> {
        match self {
            ObjectStore::Tos(c) => tos::head_object(c, object_key).await,
            ObjectStore::Cos(c) => cos::head_object(c, object_key).await,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.head_object(object_key).await,
        }
    }

    pub async fn get_object_head_bytes(
        &self,
        object_key: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, String> {
        match self {
            ObjectStore::Tos(c) => tos::get_object_head_bytes(c, object_key, max_bytes).await,
            ObjectStore::Cos(c) => cos::get_object_head_bytes(c, object_key, max_bytes).await,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.get_object_head_bytes(object_key, max_bytes).await,
        }
    }

    pub async fn update_object_tags(
        &self,
        object_key: &str,
        tags: HashMap<String, String>,
    ) -> Result<(), String> {
        match self {
            ObjectStore::Tos(c) => tos::update_object_tags(c, object_key, tags).await,
            ObjectStore::Cos(c) => cos::update_object_tags(c, object_key, tags).await,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.update_object_tags(object_key, tags).await,
        }
    }

    pub async fn list_folder(&self, folder_prefix: &str) -> Result<(Vec<TosObject>, i64), String> {
        match self {
            ObjectStore::Tos(c) => tos::list_folder(c, folder_prefix).await,
            ObjectStore::Cos(c) => cos::list_folder(c, folder_prefix).await,
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.list_folder(folder_prefix).await,
        }
    }

    /// 删除 `users/{uid}/{folder}/` 下除 `keep` 以外的全部对象；单个对象删除失败只记日志
    pub async fn prune_user_folder(
        &self,
        uid: &str,
        folder: UserFolder,
        keep: Option<&str>,
    ) -> Result<(), String> {
        let prefix = format!("{USERS_DIR}/{}/{}", uid.trim(), folder.as_str());
        let (objects, _) = self.list_folder(&prefix).await?;
        let keep = keep.map(|k| match self {
            #[cfg(feature = "plugin_third_party_storage")]
            ObjectStore::ThirdParty(tp) => tp.normalize_prune_keep(k),
            ObjectStore::Tos(_) | ObjectStore::Cos(_) => {
                k.trim().trim_start_matches('/').to_string()
            }
        });
        for obj in objects {
            let key = obj.key.trim().trim_start_matches('/');
            if key.is_empty() || keep.as_deref() == Some(key) {
                continue;
            }
            if let Err(e) = self.delete_file(key).await {
                tracing::warn!("用户目录对象删除失败 {}: {}", key, e);
            }
        }
        Ok(())
    }

    pub fn collect_object_keys(
        &self,
        keys_and_urls: impl IntoIterator<Item = (String, String)>,
    ) -> Vec<String> {
        collect_keys_with(self, keys_and_urls)
    }

    pub fn spawn_purge(
        self,
        relative_prefix: String,
        extra_keys: Vec<String>,
        label: &'static str,
        id: i64,
    ) {
        match self {
            ObjectStore::Tos(c) => tos::spawn_purge(c, relative_prefix, extra_keys, label, id),
            store => {
                tokio::spawn(async move {
                    let report = store.purge_prefix(&relative_prefix, extra_keys).await;
                    if report.ok {
                        crate::relay_debug!("{} {} 对象存储清理成功 {}", label, id, report.detail);
                    } else {
                        tracing::warn!("{} {} 对象存储清理异常 {}", label, id, report.detail);
                    }
                });
            }
        }
    }

    async fn purge_prefix(&self, relative_prefix: &str, extra_keys: Vec<String>) -> PurgeReport {
        let prefix = relative_prefix.trim().trim_matches('/').to_string();
        let mut keys = std::collections::HashSet::<String>::new();
        for key in &extra_keys {
            let key = key.trim().trim_start_matches('/');
            if !key.is_empty() {
                keys.insert(key.to_string());
            }
        }
        match self.list_folder(&format!("{prefix}/")).await {
            Ok((objects, _)) => {
                for obj in objects {
                    let key = obj.key.trim().trim_start_matches('/');
                    if !key.is_empty() {
                        keys.insert(key.to_string());
                    }
                }
            }
            Err(e) => {
                return PurgeReport {
                    ok: false,
                    detail: format!(
                        "prefix={} list=ERR {}",
                        self.full_key(&format!("{prefix}/")),
                        e
                    ),
                };
            }
        }
        keys.insert(self.full_key(&format!("{prefix}/.keep")));
        let mut fail = 0usize;
        let mut errs = Vec::new();
        for key in &keys {
            if let Err(e) = self.delete_file(key).await {
                fail += 1;
                if errs.len() < 5 {
                    errs.push(format!("{key}: {e}"));
                }
            }
        }
        let detail = format!(
            "prefix={} list=ok keys={} fail={}{}",
            self.full_key(&format!("{prefix}/")),
            keys.len(),
            fail,
            if errs.is_empty() {
                String::new()
            } else {
                format!(" errs={}", errs.join(" | "))
            }
        );
        PurgeReport {
            ok: fail == 0,
            detail,
        }
    }
}

#[inline]
pub(crate) fn join_object_key(prefix: &str, filename: &str) -> String {
    let (p, f) = (prefix.trim().trim_matches('/'), filename.trim_start_matches('/'));
    if p.is_empty() { f.to_string() } else { format!("{p}/{f}") }
}

struct PurgeReport {
    ok: bool,
    detail: String,
}

fn collect_keys_with(
    store: &ObjectStore,
    keys_and_urls: impl IntoIterator<Item = (String, String)>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (key, url) in keys_and_urls {
        for candidate in [key, url] {
            let k = candidate.trim().trim_start_matches('/');
            if k.is_empty() {
                continue;
            }
            let resolved = if k.contains("://") {
                let Some(r) = store.extract_object_key(k).filter(|s| !s.is_empty()) else {
                    continue;
                };
                r
            } else {
                k.to_string()
            };
            if seen.insert(resolved.clone()) {
                out.push(resolved);
            }
        }
    }
    out
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct ListBucketsQuery {
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub access_key: Option<String>,
    #[serde(default)]
    pub secret_key: Option<String>,
    #[serde(default)]
    pub endpoint: Option<String>,
    /// 各厂商扁平配置字段（按 `StoreVendorSpec` 动态取值，新增存储桶无需改结构体）
    #[serde(default, flatten)]
    pub vendor_fields: HashMap<String, serde_json::Value>,
}

impl ListBucketsQuery {
    pub(crate) fn vendor_str(&self, key: &str) -> Option<&str> {
        self.vendor_fields
            .get(key)
            .and_then(serde_json::Value::as_str)
    }
}

fn resolve_cred(input: Option<&str>, saved: Option<&str>, is_secret: bool) -> String {
    let mut val = input.unwrap_or_default().trim();
    if val.is_empty() || (is_secret && (val == "******" || val.contains("****"))) {
        if let Some(s) = saved {
            val = s.trim();
        }
    }
    val.to_string()
}

fn pick_non_empty<'a>(primary: Option<&'a str>, fallback: Option<&'a str>) -> Option<&'a str> {
    primary
        .filter(|s| !s.trim().is_empty())
        .or_else(|| fallback.filter(|s| !s.trim().is_empty()))
}

/// 校验对象存储 Endpoint 主机名合法性（全站站点存储与插件存储唯一 SSOT）：
/// 空值放行；非空仅允许纯服务域名（含云厂商内外网域名），严禁字面量 IP、端口、路径、凭据或本机后缀，阻断 SSRF。
pub fn validate_storage_endpoint_host(endpoint: &str) -> Result<(), String> {
    let raw = endpoint.trim().trim_end_matches('/');
    if raw.is_empty() {
        return Ok(());
    }
    let host = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .unwrap_or(raw);
    let clean = host.trim_end_matches('.');
    let lower = clean.to_ascii_lowercase();
    let forbidden_local = lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
        || lower.ends_with(".lan");
    if clean.is_empty()
        || clean.contains('/')
        || clean.contains('@')
        || clean.contains('?')
        || clean.contains('#')
        || clean.contains(':')
        || clean.contains('[')
        || clean.contains(']')
        || clean.chars().any(|c| c.is_whitespace() || c.is_control())
        || !clean.contains('.')
        || clean.parse::<std::net::IpAddr>().is_ok()
        || forbidden_local
    {
        return Err(
            "网络请求地址（Endpoint）格式无效，请填写合法的服务域名（如 https://tos-cn-beijing.volces.com）"
                .to_string(),
        );
    }
    Ok(())
}

/// 校验指定存储服务商在当前运行时是否允许新增/配置/测试：
/// 系统内置恒放行；插件内置须归属插件已编译且处于启用状态。
pub async fn ensure_storage_kind_available(
    state: &crate::AppState,
    kind: StoreKind,
) -> Result<(), String> {
    let spec = kind.spec();
    let Some(plugin_name) = spec.plugin_name else {
        return Ok(());
    };
    if crate::api::plugins::is_plugin_enabled(state, plugin_name).await {
        return Ok(());
    }
    let plugin_title = spec.plugin_title.unwrap_or(plugin_name);
    Err(format!(
        "「{}」属于「{}」插件内置存储，请先在插件中心启用「{}」插件后再使用",
        spec.display_name, plugin_title, plugin_title
    ))
}

/// 解析列桶 / 列应用请求的目标服务商（显式传入未注册/未编译服务商时拒绝，避免静默回退到 TOS）
pub fn resolve_list_buckets_kind(req: &ListBucketsQuery) -> Result<StoreKind, String> {
    match req
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => {
            StoreKind::try_parse(p).ok_or_else(|| format!("不支持的对象存储服务商: {p}"))
        }
        None if req.access_key.is_none()
            && req.vendor_str(StoreKind::Tos.spec().key_id_field).is_none() =>
        {
            Ok(StoreKind::all()
                .iter()
                .copied()
                .rev()
                .find(|k| {
                    *k != StoreKind::Tos && req.vendor_str(k.spec().key_id_field).is_some()
                })
                .unwrap_or(StoreKind::Tos))
        }
        None => Ok(StoreKind::Tos),
    }
}

/// 统一按 `StoreKind` 注册表调用云厂商列桶 / 列应用接口，自动补齐历史脱敏凭据并做入参校验
pub async fn list_buckets_auto<'a>(
    req: &ListBucketsQuery,
    saved_for: impl Fn(StoreKind) -> Option<(&'a str, &'a str)>,
) -> Result<Vec<crate::services::tos::TosListedBucket>, String> {
    let kind = resolve_list_buckets_kind(req)?;

    let spec = kind.spec();
    let (saved_id, saved_secret) = match saved_for(kind) {
        Some((id, sk)) => (Some(id), Some(sk)),
        None => (None, None),
    };
    let id = resolve_cred(
        pick_non_empty(req.access_key.as_deref(), req.vendor_str(spec.key_id_field)),
        saved_id,
        false,
    );
    let key = resolve_cred(
        pick_non_empty(
            req.secret_key.as_deref(),
            req.vendor_str(spec.key_secret_field),
        ),
        saved_secret,
        true,
    );
    if id.is_empty() || key.is_empty() {
        return Err(spec.missing_cred_msg.to_string());
    }
    let prefer = pick_non_empty(req.endpoint.as_deref(), req.vendor_str(spec.endpoint_field))
        .unwrap_or_default();
    validate_storage_endpoint_host(prefer)?;
    match kind {
        #[cfg(feature = "plugin_third_party_storage")]
        StoreKind::ThirdParty(tp) => ThirdPartyStore::list_buckets(tp, &id, &key, prefer).await,
        StoreKind::Cos => cos::list_buckets(&id, &key, prefer).await,
        StoreKind::Tos => tos::list_buckets(&id, &key, prefer).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_profile(id: &str, provider: &str, bucket: &str, prefix: &str) -> StorageProfile {
        StorageProfile {
            id: id.to_string(),
            name: format!("{provider}-{bucket}"),
            provider: provider.to_string(),
            access_key: format!("ak_{id}"),
            secret_key: format!("sk_{id}"),
            endpoint: if provider == "cos" {
                "https://cos.ap-beijing.myqcloud.com".to_string()
            } else {
                "https://tos-cn-beijing.volces.com".to_string()
            },
            region: if provider == "cos" {
                "ap-beijing".to_string()
            } else {
                "cn-beijing".to_string()
            },
            bucket: bucket.to_string(),
            path_prefix: prefix.to_string(),
            custom_domain: String::new(),
        }
    }

    #[test]
    fn legacy_flat_storage_migrates_lazily_and_respects_none_default() {
        let legacy: StorageSettings = serde_json::from_value(serde_json::json!({
            "default_provider": "cos",
            "tos_access_key": "ak_tos",
            "tos_secret_key": "sk_tos",
            "tos_endpoint": "https://tos-cn-beijing.volces.com",
            "tos_region": "bp-cn-beijing",
            "tos_bucket": "tos-bucket-1",
            "cos_secret_id": "id_cos",
            "cos_secret_key": "sk_cos",
            "cos_endpoint": "https://cos.ap-guangzhou.myqcloud.com",
            "cos_region": "ap-guangzhou",
            "cos_bucket": "cos-bucket-1-1250000000"
        }))
        .unwrap();

        let (def_id, store) =
            ObjectStore::from_settings_default_with_id(&legacy).expect("default cos resolved");
        assert_eq!(def_id, "legacy_cos");
        assert_eq!(store.provider(), "cos");
        assert_eq!(store.bucket(), "cos-bucket-1-1250000000");

        let (tos_id, tos_store) =
            ObjectStore::from_settings_by_ref(&legacy, "tos").expect("legacy tos vendor");
        assert_eq!(tos_id, "legacy_tos");
        assert_eq!(tos_store.region(), "cn-beijing");
        assert_eq!(tos_store.bucket(), "tos-bucket-1");

        let mut disabled = legacy.clone();
        disabled.default_provider = "none".to_string();
        disabled.ensure_legacy_migrated();
        assert!(disabled.default_profile_id.is_empty());
        assert!(ObjectStore::from_settings_default_with_id(&disabled).is_none());
        assert_eq!(ObjectStore::all_from_settings(&disabled).len(), 2);
    }

    #[test]
    fn multi_profile_same_vendor_resolves_default_exact_id_and_all_stores() {
        let mut s = StorageSettings {
            default_profile_id: "tos_hk".to_string(),
            profiles: vec![
                sample_profile("tos_bj", "tos", "bucket-bj", "bj"),
                sample_profile("tos_hk", "tos", "bucket-hk", "hk"),
                sample_profile("cos_gz", "cos", "bucket-gz-125000", ""),
                sample_profile("cos_sg", "cos", "bucket-sg-125000", "sg"),
            ],
            ..Default::default()
        };
        s.sync_legacy_mirrors();

        assert_eq!(s.default_provider, "tos");
        assert_eq!(s.tos_bucket, "bucket-hk");
        assert_eq!(s.cos_bucket, "bucket-gz-125000");

        let (def_id, def_store) = ObjectStore::from_settings_default_with_id(&s).unwrap();
        assert_eq!(def_id, "tos_hk");
        assert_eq!(def_store.bucket(), "bucket-hk");

        let (bj_id, bj_store) = ObjectStore::from_settings_by_ref(&s, "tos_bj").unwrap();
        assert_eq!(bj_id, "tos_bj");
        assert_eq!(bj_store.bucket(), "bucket-bj");

        let (sg_id, sg_store) = ObjectStore::from_settings_by_ref(&s, "cos_sg").unwrap();
        assert_eq!(sg_id, "cos_sg");
        assert_eq!(sg_store.bucket(), "bucket-sg-125000");

        // 旧厂商名解析：优先同厂商默认项，否则取该厂商首个完整项
        let (vendor_tos_id, _) = ObjectStore::from_settings_by_ref(&s, "tos").unwrap();
        assert_eq!(vendor_tos_id, "tos_hk");
        let (vendor_cos_id, _) = ObjectStore::from_settings_by_ref(&s, "cos").unwrap();
        assert_eq!(vendor_cos_id, "cos_gz");

        // all_from_settings 默认项置顶且覆盖全部 4 个存储
        let all = ObjectStore::all_from_settings(&s);
        let ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec!["tos_hk", "tos_bj", "cos_gz", "cos_sg"]);

        // 清空全部列表后镜像字段归零，不再复活
        s.profiles.clear();
        s.sync_legacy_mirrors();
        s.ensure_legacy_migrated();
        assert!(s.profiles.is_empty());
        assert!(s.default_profile_id.is_empty());
        assert_eq!(s.default_provider, "none");
        assert!(s.tos_bucket.is_empty());
        assert!(s.cos_bucket.is_empty());
    }

    #[test]
    fn scoped_plugin_and_site_user_keys_layout() {
        let store = ObjectStore::from_profile(&sample_profile("tos_1", "tos", "b1", "/root/"))
            .unwrap();
        assert_eq!(
            store.site_key(SiteFolder::Settings, "/logo.png"),
            "root/settings/logo.png"
        );
        assert_eq!(
            store.user_key("10086", UserFolder::Avatar, "a.png"),
            "root/users/10086/avatar/a.png"
        );
        let scoped = store.scoped_to_plugin("playground_2026/../bad");
        assert_eq!(scoped.path_prefix(), "root/plugins/playground_2026bad");
    }

    #[test]
    fn validate_storage_endpoint_host_accepts_cloud_and_rejects_ssrf_targets() {
        for ok in [
            "",
            "https://tos-cn-beijing.volces.com",
            "https://tos-cn-beijing.ivolces.com/",
            "https://tos-ap-southeast-1.ibytepluses.com",
            "https://tos-cn-beijing.ibytepluses.com.cn",
            "https://cos.ap-beijing.myqcloud.com",
            "https://cos-internal.ap-beijing.tencentcos.cn",
            "cos.accelerate.myqcloud.com",
        ] {
            assert!(validate_storage_endpoint_host(ok).is_ok(), "should accept {ok}");
        }
        for bad in [
            "https://127.0.0.1",
            "https://127.0.0.1:8443",
            "https://169.254.169.254",
            "https://10.0.0.1",
            "https://[::1]",
            "https://localhost",
            "https://sub.localhost",
            "https://svc.local",
            "https://meta.internal",
            "https://printer.lan",
            "https://tos-cn-beijing.volces.com:8443",
            "https://user@tos-cn-beijing.volces.com",
            "https://tos-cn-beijing.volces.com/path",
            "https://tos-cn-beijing.volces.com?x=1",
        ] {
            assert!(validate_storage_endpoint_host(bad).is_err(), "should reject {bad}");
        }
    }

    #[test]
    fn store_kind_registry_and_dynamic_buckets_query_deserialization() {
        assert!(!StoreKind::Tos.is_plugin_provider());
        assert!(!StoreKind::Cos.is_plugin_provider());
        assert_eq!(StoreKind::try_parse("tos"), Some(StoreKind::Tos));
        assert_eq!(StoreKind::try_parse(" COS "), Some(StoreKind::Cos));
        assert_eq!(StoreKind::try_parse("unknown"), None);
        assert!(StoreKind::is_plugin_secret_field("tos_secret_key"));
        assert!(StoreKind::is_plugin_secret_field("cos_secret_key"));
        assert!(!StoreKind::is_plugin_secret_field("volc_secret_key"));

        #[cfg(not(feature = "plugin_third_party_storage"))]
        {
            assert_eq!(StoreKind::all(), &[StoreKind::Tos, StoreKind::Cos]);
            assert!(!StoreKind::all().iter().any(|k| k.is_plugin_provider()));
        }

        let q: ListBucketsQuery = serde_json::from_value(serde_json::json!({
            "cos_secret_id": "sid_999",
            "cos_secret_key": null,
            "extra_num": 42
        }))
        .expect("dynamic ListBucketsQuery must deserialize cleanly");
        assert_eq!(q.vendor_str("cos_secret_id"), Some("sid_999"));
        assert_eq!(q.vendor_str("cos_secret_key"), None);
        assert_eq!(q.vendor_str("extra_num"), None);

        // 未知/未编译服务商 normalize 时保留原值，绝不静默改写为 tos，且 is_complete 为 false
        let mut unknown = sample_profile("u_1", "FutureVendor", "b1", "");
        unknown.normalize();
        assert_eq!(unknown.provider, "futurevendor");
        assert!(!unknown.is_complete());
        assert!(ObjectStore::from_profile(&unknown).is_none());
    }
}
