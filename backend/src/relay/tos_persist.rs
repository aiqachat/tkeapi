/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 渠道级对象存储资源持久化模块
//! 将响应中的 base64/URL 媒体资源上传到已配置的对象存储（系统内置及第三方存储插件），返回替换后的响应字符串。
//! 兼容 OpenAI 标准格式和各厂商原生格式（可灵、火山方舟、阿里百炼、Gemini 等）。
//! 供 image.rs、video.rs、task.rs 共同调用。

use crate::services::object_store::{FetchUrlOutcome, ObjectStore, SiteFolder, StoreKind};
use crate::time_system::DbTs;
use crate::AppState;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use sha2::Digest;

/// 从已加载的站点存储设置解析目标 `(profile_id, ObjectStore)`：
/// 渠道指定了具体配置 ID（或旧版厂商名 `tos`/`cos`）时优先命中该实例（即使站点默认已停用）；未指定或指定项已失效时回退站点默认项。
fn resolve_object_store_from_settings(
    s: &crate::models::StorageSettings,
    prefer: Option<&str>,
) -> Option<(String, ObjectStore)> {
    if let Some(p) = prefer.map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(found) = ObjectStore::from_settings_by_ref(s, p) {
            return Some(found);
        }
        crate::relay_debug!("[TosPersist] 渠道指定存储 {} 未配置，回退站点默认", p);
    }
    ObjectStore::from_settings_default_with_id(s)
}

/// 从系统存储设置加载 `(profile_id, ObjectStore)`。
/// `prefer` 支持具体配置项 ID（如 `tos_xxx`）或旧版厂商名（`tos`/`cos`）；空或未配置时回退站点默认项。
pub async fn load_object_store_with_id(
    state: &AppState,
    prefer: Option<&str>,
) -> Option<(String, ObjectStore)> {
    let s = load_storage_settings(state).await?;
    resolve_object_store_from_settings(&s, prefer)
}

/// 从系统存储设置加载 ObjectStore。
/// `prefer` 为渠道指定配置 ID 或厂商（`tos`/`cos`）；空则用站点默认；指定未配置时回退默认。
pub async fn load_object_store(state: &AppState, prefer: Option<&str>) -> Option<ObjectStore> {
    load_object_store_with_id(state, prefer)
        .await
        .map(|(_, st)| st)
}

/// 从系统存储设置加载当前默认 ObjectStore
pub async fn load_system_object_store(state: &AppState) -> Option<ObjectStore> {
    load_object_store(state, None).await
}

pub(crate) async fn load_storage_settings(
    state: &AppState,
) -> Option<crate::models::StorageSettings> {
    let val: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'storage_settings'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    .ok()??;
    let mut s: crate::models::StorageSettings = serde_json::from_str(&val).ok()?;
    s.ensure_legacy_migrated();
    Some(s)
}

pub(crate) fn response_format_from_request(request_content: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(request_content)
        .ok()?
        .get("response_format")?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 渠道已开启转存时上传媒体并替换 URL；未开启则原样返回。
/// 若用户请求显式指定 response_format（如 "url" 或 "b64_json"），优先遵循用户意图。
pub async fn persist_for_channel(
    state: &AppState,
    channel: &crate::models::Channel,
    response_str: &str,
    category: &str,
    user_response_format: Option<&str>,
) -> String {
    let Some((channel_id, days, provider)) = channel.storage_persist() else {
        return response_str.to_string();
    };
    let kind = if category.contains("视频") || category == "媒体工具" {
        "video"
    } else if category.contains("音频") {
        "audio"
    } else if category.eq_ignore_ascii_case("3d") {
        "3d"
    } else {
        "image"
    };
    let persist_b64 = match user_response_format.map(str::trim) {
        Some(rf) if rf.eq_ignore_ascii_case("url") => true,
        Some(rf) if rf.eq_ignore_ascii_case("b64_json") => false,
        _ => channel.tos_storage_b64(),
    };
    persist_response_resources(
        state,
        response_str,
        channel_id,
        days,
        Some(kind),
        provider.as_deref(),
        persist_b64,
        user_response_format,
    )
    .await
}

/// 单 URL 落桶（包装或直接直拉），成功返回新 URL。
pub async fn persist_url_for_storage(
    state: &AppState,
    url: &str,
    (channel_id, days, provider): (i64, i64, Option<String>),
    media_kind: &str,
) -> Option<String> {
    let (storage_ref, store) = load_object_store_with_id(state, provider.as_deref()).await?;
    persist_url_resource(
        state,
        &store,
        &storage_ref,
        url,
        channel_id,
        days,
        Some(media_kind),
    )
    .await
}

fn is_openai_media_items(items: &[serde_json::Value]) -> bool {
    items.iter().any(|it| {
        it["url"].as_str().is_some_and(|s| !s.is_empty())
            || it["b64_json"].as_str().is_some_and(|s| !s.is_empty())
    })
}

/// 将响应中的媒体 URL 和 base64 上传到对象存储并替换为永久 URL。
/// - URL 数据：只要开启了渠道转存就必须转存
/// - base64 数据：由 persist_b64 控制（开则转存，关则原样直接返回不受转存影响）
///
/// 兼容 OpenAI 标准格式和各厂商原生格式。
pub(crate) async fn persist_response_resources(
    state: &AppState,
    response_str: &str,
    channel_id: i64,
    storage_days: i64,
    fallback_type: Option<&str>,
    storage_provider: Option<&str>,
    persist_b64: bool,
    user_response_format: Option<&str>,
) -> String {
    let Some((storage_ref, store)) = load_object_store_with_id(state, storage_provider).await else {
        crate::relay_debug!("[TosPersist] 系统存储设置未配置，跳过渠道对象存储");
        return response_str.to_string();
    };
    let Ok(mut root) = serde_json::from_str::<serde_json::Value>(response_str) else {
        return response_str.to_string();
    };

    // 策略一：OpenAI 标准格式（data[].url / b64_json），失败或跳过时不落入策略二重复请求/空扫
    if let Some(items) = root
        .get_mut("data")
        .and_then(|d| d.as_array_mut())
        .filter(|items| is_openai_media_items(items))
    {
        let futs = items.iter_mut().map(|item| {
            persist_openai_item(
                state,
                &store,
                &storage_ref,
                item,
                channel_id,
                storage_days,
                fallback_type,
                persist_b64,
                user_response_format,
            )
        });
        if futures::future::join_all(futs).await.into_iter().any(|c| c) {
            return serde_json::to_string(&root).unwrap_or_else(|_| response_str.to_string());
        }
        return response_str.to_string();
    }

    // 策略二：非 OpenAI 格式 — 复用 response_formatter::find_urls 提取各厂商媒体 URL 和 base64
    let mut urls = super::response_formatter::find_urls(&root);
    drop(root);
    urls.sort_unstable();
    urls.dedup();
    if urls.is_empty() {
        return response_str.to_string();
    }
    let futs = urls.iter().map(|found| async {
        if found.starts_with("data:") {
            if !persist_b64 {
                return None;
            }
            let tos_url = persist_base64_resource(
                state,
                &store,
                &storage_ref,
                found,
                channel_id,
                storage_days,
            )
            .await?;
            Some((super::forward::b64_data(found).to_string(), tos_url))
        } else if found.starts_with("http://") || found.starts_with("https://") {
            if store.extract_object_key(found).is_some() {
                return None;
            }
            let tos_url = persist_url_resource(
                state,
                &store,
                &storage_ref,
                found,
                channel_id,
                storage_days,
                fallback_type,
            )
            .await?;
            Some((found.clone(), tos_url))
        } else {
            None
        }
    });
    let url_map: std::collections::HashMap<String, String> = futures::future::join_all(futs)
        .await
        .into_iter()
        .flatten()
        .collect();
    if url_map.is_empty() {
        return response_str.to_string();
    }
    // 基于 OrderedJson 结构精确替换（避免 BTreeMap 按字母序重排响应字段）
    let Ok(mut ordered) = serde_json::from_str::<crate::utils::OrderedJson>(response_str) else {
        return response_str.to_string();
    };
    replace_urls_in_json(&mut ordered, &url_map);
    serde_json::to_string(&ordered).unwrap_or_else(|_| response_str.to_string())
}

/// 仅当客户端显式要求 b64_json 时，将 data[].url 转换为 b64_json。
/// 未指定（或其它格式）一律原样返回，上游返回什么就是什么。
pub async fn align_response_format(response_str: &str, response_format: Option<&str>) -> String {
    if !response_format.is_some_and(|rf| rf.trim().eq_ignore_ascii_case("b64_json")) {
        return response_str.to_string();
    }
    let Ok(mut root) = serde_json::from_str::<serde_json::Value>(response_str) else {
        return response_str.to_string();
    };
    let Some(items) = root.get_mut("data").and_then(|d| d.as_array_mut()) else {
        return response_str.to_string();
    };

    let futs = items.iter_mut().map(|item| async {
        let b64 = item["b64_json"].as_str().unwrap_or("");
        let url = item["url"].as_str().unwrap_or("");
        if !b64.is_empty() || url.is_empty() || url == "base64数据" {
            return false;
        }
        let encoded = if url.starts_with("data:") {
            super::forward::b64_data(url).to_string()
        } else if let Some(data) = download_for_persist(url).await {
            B64.encode(&data)
        } else {
            return false;
        };
        item["b64_json"] = serde_json::json!(encoded);
        item.as_object_mut().map(|obj| obj.remove("url"));
        true
    });

    if futures::future::join_all(futs).await.into_iter().any(|c| c) {
        serde_json::to_string(&root).unwrap_or_else(|_| response_str.to_string())
    } else {
        response_str.to_string()
    }
}

/// 根据保留天数计算云端与本地统一的过期时间点（0=永久保留）
fn calc_expire_utc(storage_days: i64) -> Option<chrono::DateTime<chrono::Utc>> {
    (storage_days > 0).then(|| chrono::Utc::now() + chrono::Duration::days(storage_days))
}

/// 记录转存文件的过期追踪（`storage_provider` 存配置项 ID，兼容旧行厂商名）
async fn record_temp_file(
    pool: &sqlx::PgPool,
    store: &ObjectStore,
    storage_ref: &str,
    object_key: &str,
    channel_id: i64,
    expire_at_utc: Option<chrono::DateTime<chrono::Utc>>,
) {
    if let Some(exp) = expire_at_utc {
        let expire_at = DbTs::from_utc(exp);
        let target_ref = if storage_ref.trim().is_empty() {
            store.provider()
        } else {
            storage_ref.trim()
        };
        let _ = sqlx::query(
            "INSERT INTO tos_temp_files (object_key, channel_id, source, expire_at, storage_provider) VALUES ($1, $2, 'channel', $3, $4)"
        )
        .bind(object_key)
        .bind(channel_id)
        .bind(&expire_at)
        .bind(target_ref)
        .execute(pool)
        .await;
    }
}

async fn download_for_persist(url: &str) -> Option<Vec<u8>> {
    let safe_url = url.split(['?', '#']).next().unwrap_or(url);
    crate::services::http_client::download_bytes(url)
        .await
        .inspect_err(|e| tracing::warn!("[TosPersist] 下载失败 url={safe_url}: {e}"))
        .ok()
}

type PersistFlightKey = (i64, String, String, String);
type PersistRx = tokio::sync::watch::Receiver<Option<Option<String>>>;

const PERSIST_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(120);
const PERSIST_CACHE_MAX: usize = 1024;

static URL_PERSIST_FLIGHTS: std::sync::LazyLock<
    dashmap::DashMap<PersistFlightKey, (PersistRx, std::time::Instant)>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

/// 进程内单飞合并 + `tokio::spawn` 防客户端断连掐死 + 120s 成功短缓存（失败不缓存，panic 自动自愈）。
async fn run_url_persist_flight<F, Fut>(key: PersistFlightKey, work: F) -> Option<String>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Option<String>> + Send + 'static,
{
    let is_alive = |rx: &PersistRx, at: std::time::Instant| match &*rx.borrow() {
        Some(Some(_)) => at.elapsed() < PERSIST_CACHE_TTL,
        Some(None) => false,
        None => rx.has_changed().is_ok(),
    };
    if URL_PERSIST_FLIGHTS.len() > PERSIST_CACHE_MAX {
        URL_PERSIST_FLIGHTS.retain(|_, (rx, at)| is_alive(rx, *at));
    }

    let mut tx_to_run = None;
    let mut rx = {
        use dashmap::mapref::entry::Entry;
        match URL_PERSIST_FLIGHTS.entry(key.clone()) {
            Entry::Occupied(occ) if is_alive(&occ.get().0, occ.get().1) => occ.get().0.clone(),
            entry => {
                let (tx, rx) = tokio::sync::watch::channel(None);
                tx_to_run = Some(tx);
                entry.insert((rx.clone(), std::time::Instant::now()));
                rx
            }
        }
    };

    if let Some(tx) = tx_to_run {
        let tag = rx.clone();
        tokio::spawn(async move {
            let res = work().await;
            match &res {
                Some(_) => {
                    if let Some(mut slot) = URL_PERSIST_FLIGHTS.get_mut(&key) {
                        if slot.0.same_channel(&tag) {
                            slot.1 = std::time::Instant::now();
                        }
                    }
                }
                None => {
                    URL_PERSIST_FLIGHTS.remove_if(&key, |_, (r, _)| r.same_channel(&tag));
                }
            }
            let _ = tx.send(Some(res));
        });
    }

    let out = rx
        .wait_for(|v| v.is_some())
        .await
        .ok()
        .and_then(|v| v.clone().flatten());
    out
}

/// 转存单个网络 URL（并发单飞 + 防客户端断连中途掐死；优先原生直拉，失败则流式回退）
async fn persist_url_resource(
    state: &AppState,
    store: &ObjectStore,
    storage_ref: &str,
    url: &str,
    channel_id: i64,
    storage_days: i64,
    fallback_type: Option<&str>,
) -> Option<String> {
    let flight_key: PersistFlightKey = (
        channel_id,
        if storage_ref.trim().is_empty() {
            store.provider().to_string()
        } else {
            storage_ref.trim().to_string()
        },
        store.bucket().to_string(),
        url.to_string(),
    );
    let pool = state.db.pool.clone();
    let store = store.clone();
    let storage_ref = storage_ref.to_string();
    let url = url.to_string();
    let fallback = fallback_type.unwrap_or("image").to_string();

    run_url_persist_flight(flight_key, move || async move {
        let ext = guess_ext(&url, &fallback);
        let rand_id = &ulid::Ulid::new().to_string().to_lowercase()[16..];
        let key_suffix = format!(
            "{channel_id}/{}_{rand_id}.{ext}",
            chrono::Utc::now().timestamp()
        );
        let object_key = store.site_key(SiteFolder::ChannelCache, &key_suffix);
        let expire_at_utc = calc_expire_utc(storage_days);

        // 1. 优先尝试云厂商原生 Fetch / PullUpload 抓取（零服务器出入网带宽消耗）
        match store.fetch_from_url(&object_key, &url, expire_at_utc).await {
            FetchUrlOutcome::Fetched(stored) => {
                record_temp_file(&pool, &store, &storage_ref, &stored.key, channel_id, expire_at_utc)
                    .await;
                let safe_url = url.split(['?', '#']).next().unwrap_or(&url);
                let safe_stored = stored.url.split(['?', '#']).next().unwrap_or(&stored.url);
                crate::relay_debug!("[TosPersist] 云端原生直拉成功: {} => {}", safe_url, safe_stored);
                return Some(stored.url);
            }
            FetchUrlOutcome::FailedNoFallback(e) => {
                let safe_url = url.split(['?', '#']).next().unwrap_or(&url);
                tracing::warn!(
                    "[TosPersist] 云端直拉失败（守住带宽不回退本机下载）key={object_key} url={safe_url}: {e}"
                );
                return None;
            }
            FetchUrlOutcome::Unsupported => {}
            FetchUrlOutcome::FailedRetryStream(e) => {
                let safe_url = url.split(['?', '#']).next().unwrap_or(&url);
                tracing::warn!(
                    "[TosPersist] 云端 Fetch 失败，回退流式传输 key={object_key} url={safe_url}: {e}"
                );
            }
        }

        // 2. 平滑回退（Fallback）：服务器本地流式下载 + PUT 上传
        let file_data = download_for_persist(&url).await?;
        let real_ext = resolve_media_ext(&url, &file_data, &fallback);
        upload_and_record(
            &pool,
            &store,
            &storage_ref,
            file_data,
            real_ext,
            channel_id,
            storage_days,
            Some(&url),
        )
        .await
    })
    .await
}

/// 转存 Base64 数据到对象存储并返回永久 URL
async fn persist_base64_resource(
    state: &AppState,
    store: &ObjectStore,
    storage_ref: &str,
    b64_str: &str,
    channel_id: i64,
    storage_days: i64,
) -> Option<String> {
    let file_data = base64_decode(b64_str)
        .inspect_err(|e| tracing::warn!("[TosPersist] base64 解码失败: {e}"))
        .ok()?;
    let ext = detect_image_ext(&file_data);
    upload_and_record(
        &state.db.pool,
        store,
        storage_ref,
        file_data,
        ext,
        channel_id,
        storage_days,
        Some("base64_data"),
    )
    .await
}

/// 将 OpenAI data[] item 的 base64/URL 资源上传到 TOS，替换为 TOS URL
#[allow(clippy::too_many_arguments)]
async fn persist_openai_item(
    state: &AppState,
    store: &ObjectStore,
    storage_ref: &str,
    item: &mut serde_json::Value,
    channel_id: i64,
    storage_days: i64,
    fallback_type: Option<&str>,
    persist_b64: bool,
    user_response_format: Option<&str>,
) -> bool {
    let b64 = item["b64_json"].as_str().unwrap_or("").to_string();
    let url = item["url"].as_str().unwrap_or("").to_string();

    if (b64.is_empty() && url.is_empty())
        || b64 == "base64数据"
        || url == "base64数据"
        || (!url.is_empty() && store.extract_object_key(&url).is_some())
    {
        return false;
    }

    let is_base64_data = !b64.is_empty() || url.starts_with("data:");
    let raw_src = if !b64.is_empty() { &b64 } else { &url };
    let user_wants_b64 =
        user_response_format.is_some_and(|rf| rf.trim().eq_ignore_ascii_case("b64_json"));

    // 1. 若原始资源是 Base64 数据且无需转存落桶：遵循用户契约，保留原样
    if is_base64_data && !persist_b64 {
        if user_wants_b64 && raw_src.starts_with("data:") {
            item["b64_json"] = serde_json::json!(super::forward::b64_data(raw_src));
            item.as_object_mut().map(|obj| obj.remove("url"));
            return true;
        }
        return false;
    }

    // 2. 若用户显式要求 b64_json（但上游返回的是公网 URL）：转 base64 并异步落桶归档
    if user_wants_b64 {
        let Some(file_data) = download_for_persist(&url).await else {
            return false;
        };
        item["b64_json"] = serde_json::json!(B64.encode(&file_data));
        item.as_object_mut().map(|obj| obj.remove("url"));

        let ext = resolve_media_ext(&url, &file_data, fallback_type.unwrap_or("image"));
        let _ = upload_and_record(
            &state.db.pool,
            store,
            storage_ref,
            file_data,
            ext,
            channel_id,
            storage_days,
            Some(&url),
        )
        .await;

        return true;
    }

    // 3. 转存落桶为永久 URL（覆盖 Base64 转存与公网 URL 转存）
    let Some(tos_url) = (if is_base64_data {
        persist_base64_resource(state, store, storage_ref, raw_src, channel_id, storage_days).await
    } else {
        persist_url_resource(
            state,
            store,
            storage_ref,
            &url,
            channel_id,
            storage_days,
            fallback_type,
        )
        .await
    }) else {
        return false;
    };

    item.as_object_mut().map(|obj| obj.remove("b64_json"));
    item["url"] = serde_json::json!(tos_url);
    true
}

/// 上传文件到 TOS 并记录过期追踪，返回 TOS URL
/// source_url: 原始资源地址，用于日志输出追溯（base64 来源传 "base64_data"）
#[allow(clippy::too_many_arguments)]
async fn upload_and_record(
    pool: &sqlx::PgPool,
    store: &ObjectStore,
    storage_ref: &str,
    file_data: Vec<u8>,
    ext: &str,
    channel_id: i64,
    storage_days: i64,
    source_url: Option<&str>,
) -> Option<String> {
    let hash = &format!("{:x}", sha2::Sha256::digest(&file_data))[..8];
    let key_suffix = format!(
        "{channel_id}/{}_{hash}.{ext}",
        chrono::Utc::now().timestamp()
    );
    let object_key = store.site_key(SiteFolder::ChannelCache, &key_suffix);
    let expire_at_utc = calc_expire_utc(storage_days);
    let stored = store
        .upload_file_with_expire(&object_key, file_data, ext_to_mime(ext), None, expire_at_utc)
        .await
        .inspect_err(|e| tracing::warn!("[TosPersist] 对象存储上传失败 key={object_key}: {e}"))
        .ok()?;

    record_temp_file(pool, store, storage_ref, &stored.key, channel_id, expire_at_utc).await;

    let safe_src = source_url
        .map(|u| u.split(['?', '#']).next().unwrap_or(u))
        .unwrap_or("unknown");
    let safe_stored = stored.url.split(['?', '#']).next().unwrap_or(&stored.url);
    crate::relay_debug!("[TosPersist] {} => {}", safe_src, safe_stored);
    Some(stored.url)
}

fn ext_to_mime(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "zip" => "application/zip",
        "glb" => "model/gltf-binary",
        "usdz" => "model/vnd.usdz+zip",
        "obj" => "model/obj",
        "stl" => "model/stl",
        _ => "application/octet-stream",
    }
}

/// 清理过期的临时对象（循环批处理，每批 100 条，直到全部清完；支持精确命中多实例 ID 与旧行厂商回退）
pub async fn cleanup_expired_files(state: &AppState) {
    let all_stores = match load_storage_settings(state).await {
        Some(s) => ObjectStore::all_from_settings(&s),
        None => Vec::new(),
    };
    if all_stores.is_empty() {
        crate::relay_debug!("[TosCleanup] 系统存储设置未配置，跳过过期文件清理");
        return;
    }

    let mut total_cleaned: u64 = 0;
    let mut total_failed: u64 = 0;
    let mut last_id: i64 = 0;

    // 游标按 id 递增分页（防某已移除/失败存储项残留 ≥100 条时队头阻塞其余正常存储的过期清理）
    for _ in 0..500 {
        let rows: Vec<(i64, String, String)> = match sqlx::query_as(
            "SELECT id, object_key, COALESCE(storage_provider, 'tos') \
             FROM tos_temp_files \
             WHERE expire_at <= NOW() AND id > $1 \
             ORDER BY id ASC LIMIT 100",
        )
        .bind(last_id)
        .fetch_all(&state.db.pool)
        .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[TosCleanup] 查询过期文件失败: {}", e);
                return;
            }
        };

        if rows.is_empty() {
            break;
        }

        let batch_size = rows.len();
        for (id, object_key, provider) in &rows {
            last_id = *id;
            let target_stores: Vec<&ObjectStore> = if let Some((_, exact)) = all_stores
                .iter()
                .find(|(pid, _)| pid == provider || pid.eq_ignore_ascii_case(provider))
            {
                vec![exact]
            } else if let Some(kind) = StoreKind::try_parse(provider) {
                all_stores
                    .iter()
                    .filter(|(_, st)| StoreKind::parse(st.provider()) == kind)
                    .map(|(_, st)| st)
                    .collect()
            } else {
                Vec::new()
            };
            if target_stores.is_empty() {
                crate::relay_debug!(
                    "[TosCleanup] 存储 {} 未配置或已移除，跳过 key={}",
                    provider,
                    object_key
                );
                total_failed += 1;
                continue;
            }
            let mut delete_ok = true;
            for store in target_stores {
                if let Err(e) = store.delete_file(object_key).await {
                    let err_lower = e.to_lowercase();
                    let is_not_found = err_lower.contains("404")
                        || err_lower.contains("nosuchkey")
                        || err_lower.contains("not found")
                        || err_lower.contains("no such key")
                        || err_lower.contains("resourcenotfound");
                    if !is_not_found {
                        tracing::warn!("[TosCleanup] 删除失败 key={}: {}", object_key, e);
                        delete_ok = false;
                    } else {
                        crate::relay_debug!(
                            "[TosCleanup] 对象已不存在 key={}，清理数据库记录",
                            object_key
                        );
                    }
                }
            }
            if !delete_ok {
                total_failed += 1;
                continue;
            }
            let _ = sqlx::query("DELETE FROM tos_temp_files WHERE id = $1")
                .bind(id)
                .execute(&state.db.pool)
                .await;
            total_cleaned += 1;
        }

        if batch_size < 100 {
            break;
        }
    }

    if total_cleaned > 0 || total_failed > 0 {
        crate::relay_debug!(
            "[TosCleanup] 过期文件清理完成: 成功={}, 失败={}",
            total_cleaned,
            total_failed
        );
    }
}

/// 基于 JSON 结构精确替换 URL 值（替代全局字符串替换，防止输入字段中的 URL 被污染）。
/// 跳过 input/request/task_input/original_input 等请求输入相关字段。
fn replace_urls_in_json(
    v: &mut crate::utils::OrderedJson,
    url_map: &std::collections::HashMap<String, String>,
) {
    static RE_MD: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"!\[.*?\]\(data:[^;]+;base64,(https?://[^\)]+)\)").unwrap()
    });
    match v {
        crate::utils::OrderedJson::String(s) => {
            // 精确匹配：整个字符串值是映射中的 key
            if let Some(tos_url) = url_map.get(s.as_str()) {
                *s = tos_url.clone();
            } else if s.starts_with("data:") {
                // 精确匹配：纯 base64 部分匹配 url_map，避免前缀残留
                let raw_b64 = super::forward::b64_data(s);
                if raw_b64 != s.trim() {
                    if let Some(tos_url) = url_map.get(raw_b64) {
                        *s = tos_url.clone();
                    }
                }
            } else if url_map.keys().any(|k| s.contains(k.as_str())) {
                // 子串替换：字符串中嵌入了映射中的 key（如 base64 内容、Markdown 文本）
                // 长度降序排序替换，先替换长键，防止先替换短子串造成前缀等信息残留
                let mut sorted_keys: Vec<&String> = url_map.keys().collect();
                sorted_keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
                for old in sorted_keys {
                    if s.contains(old.as_str()) {
                        *s = s.replace(old.as_str(), &url_map[old]);
                    }
                }
                // 书虫格式清理：替换后 ![...](data:...;base64,TOS_URL) → TOS_URL
                if s.contains("data:") && s.contains(";base64,http") {
                    *s = RE_MD.replace_all(s, "$1").into_owned();
                }
            }
        }
        crate::utils::OrderedJson::Array(arr) => {
            for item in arr.iter_mut() {
                replace_urls_in_json(item, url_map);
            }
        }
        crate::utils::OrderedJson::Object(entries) => {
            for (k, val) in entries.iter_mut() {
                // 跳过请求输入相关字段，避免将用户原始图片替换为 TOS 地址
                if !matches!(
                    k.as_str(),
                    "request" | "input" | "task_input" | "original_input"
                ) {
                    replace_urls_in_json(val, url_map);
                }
            }
        }
        _ => {}
    }
}

// ── 辅助函数 ──────────────────────────────────────────────────

/// Base64 解码（支持 data:xxx;base64, 前缀）
fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    B64.decode(super::forward::b64_data(input))
        .map_err(|e| format!("Base64 解码失败: {e}"))
}

/// 从文件头字节检测媒体格式（图片/音视频）
fn detect_media_ext(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, 0x50, 0x4E, 0x47, ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => Some("wav"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [_, _, _, _, b'f', b't', b'y', b'p', b'q', b't', b' ', b' ', ..] => Some("mov"),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] if data.len() >= 12 => Some("mp4"),
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Some("webm"),
        [b'I', b'D', b'3', ..] => Some("mp3"),
        [0xFF, b1, ..] if (b1 & 0xE0) == 0xE0 => Some("mp3"),
        [b'O', b'g', b'g', b'S', ..] => Some("ogg"),
        [b'f', b'L', b'a', b'C', ..] => Some("flac"),
        [b'g', b'l', b'T', b'F', ..] => Some("glb"),
        [0x50, 0x4B, 0x03, 0x04, ..] => Some("zip"),
        [b'K', b'a', b'y', b'd', b'a', b'r', b'a', b' ', b'F', b'B', b'X', ..] => Some("fbx"),
        _ if matches!(
            data.trim_ascii_start(),
            [b'<', b's', b'v', b'g', ..] | [b'<', b'?', b'x', b'm', b'l', ..]
        ) =>
        {
            Some("svg")
        }
        _ => None,
    }
}

/// 从文件头字节检测图片格式
fn detect_image_ext(data: &[u8]) -> &'static str {
    detect_media_ext(data).unwrap_or("png")
}

fn fallback_ext(fallback_type: &str) -> &'static str {
    match fallback_type {
        "video" => "mp4",
        "audio" => "mp3",
        "3d" => "zip",
        _ => "png",
    }
}

/// 从 URL 路径末段提取已知媒体扩展名（忽略 query 与 fragment）
fn ext_from_url(url: &str) -> Option<&'static str> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let (_, ext) = path.rsplit('/').next().unwrap_or(path).rsplit_once('.')?;
    [
        "png", "jpg", "jpeg", "webp", "gif", "svg", "mp4", "webm", "mov", "mp3", "wav", "m4a",
        "aac", "ogg", "flac", "zip", "glb", "obj", "usd", "usdz", "fbx", "stl",
    ]
    .into_iter()
    .find(|&known| ext.eq_ignore_ascii_case(known))
}

/// 从 URL 推断文件扩展名
fn guess_ext(url: &str, fallback_type: &str) -> &'static str {
    ext_from_url(url).unwrap_or_else(|| fallback_ext(fallback_type))
}

fn resolve_media_ext(url: &str, data: &[u8], fallback_type: &str) -> &'static str {
    ext_from_url(url)
        .or_else(|| detect_media_ext(data))
        .unwrap_or_else(|| fallback_ext(fallback_type))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_response_format_from_request() {
        let req_b64 = r#"{"model":"dall-e-3","prompt":"cat","response_format":"b64_json"}"#;
        assert_eq!(
            response_format_from_request(req_b64),
            Some("b64_json".to_string())
        );

        let req_url = r#"{"model":"dall-e-3","prompt":"cat","response_format":"url"}"#;
        assert_eq!(
            response_format_from_request(req_url),
            Some("url".to_string())
        );

        let req_empty = r#"{"model":"dall-e-3","prompt":"cat"}"#;
        assert_eq!(response_format_from_request(req_empty), None);

        let req_invalid = "not a json";
        assert_eq!(response_format_from_request(req_invalid), None);
    }

    #[test]
    fn test_guess_ext() {
        assert_eq!(guess_ext("https://example.com/test.png", "image"), "png");
        assert_eq!(guess_ext("https://example.com/test.jpg?foo=bar", "image"), "jpg");
        assert_eq!(
            guess_ext("https://example.com/icon.svg?sig=1", "image"),
            "svg"
        );
        assert_eq!(guess_ext("https://example.com/video.mp4?auth=abc", "image"), "mp4");
        assert_eq!(guess_ext("https://example.com/noext", "video"), "mp4");
        assert_eq!(guess_ext("https://example.com/noext", "image"), "png");
    }

    #[test]
    fn test_detect_image_ext() {
        assert_eq!(detect_image_ext(&[0x89, 0x50, 0x4E, 0x47, 0x00]), "png");
        assert_eq!(detect_image_ext(&[0xFF, 0xD8, 0xFF, 0xE0]), "jpg");
        assert_eq!(detect_image_ext(b"RIFF\x00\x00\x00\x00WEBPVP8 "), "webp");
        assert_eq!(detect_image_ext(b"GIF89a..."), "gif");
        assert_eq!(
            detect_image_ext(b"  <svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
            "svg"
        );
        assert_eq!(
            detect_image_ext(b"<?xml version=\"1.0\"?><svg></svg>"),
            "svg"
        );
        assert_eq!(ext_to_mime("svg"), "image/svg+xml");
    }

    #[test]
    fn test_replace_urls_in_json_preserves_inputs() {
        let raw = r#"{"id":"gen_1","status":"succeeded","output":{"videoUrl":"https://source.com/original.png","urlExpiresAt":null},"error":null,"createdAt":"2026-12-18T00:00:00.000Z","request":{"prompt":"image of cat","image_url":"https://source.com/original.png"},"data":[{"url":"https://source.com/original.png"}]}"#;
        let mut data: crate::utils::OrderedJson = serde_json::from_str(raw).unwrap();

        let mut url_map = std::collections::HashMap::new();
        url_map.insert(
            "https://source.com/original.png".to_string(),
            "https://tos.mycloud.com/channel/cache/1.png".to_string(),
        );

        replace_urls_in_json(&mut data, &url_map);

        // request 输入字段不受污染
        assert_eq!(
            data.get("request")
                .and_then(|v| v.get("image_url"))
                .and_then(|v| v.as_str())
                .unwrap(),
            "https://source.com/original.png"
        );
        // 输出响应字段被替换为对象存储地址
        assert_eq!(
            data.get("output")
                .and_then(|v| v.get("videoUrl"))
                .and_then(|v| v.as_str())
                .unwrap(),
            "https://tos.mycloud.com/channel/cache/1.png"
        );
        let serialized = serde_json::to_string(&data).unwrap();
        let val: serde_json::Value = serde_json::from_str(&serialized).unwrap();
        assert_eq!(
            val["data"][0]["url"].as_str().unwrap(),
            "https://tos.mycloud.com/channel/cache/1.png"
        );
        // 严格保持原始 JSON 字段顺序，不被按字母序重排
        let positions: Vec<usize> = [
            "\"id\":",
            "\"status\":",
            "\"output\":",
            "\"error\":",
            "\"createdAt\":",
            "\"request\":",
            "\"data\":",
        ]
        .iter()
        .map(|k| serialized.find(k).unwrap())
        .collect();
        assert!(positions.windows(2).all(|w| w[0] < w[1]));
    }

    #[tokio::test]
    async fn test_align_response_format_data_uri_handling() {
        let resp = serde_json::json!({
            "data": [
                {
                    "url": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
                }
            ]
        }).to_string();

        let aligned = align_response_format(&resp, Some("b64_json")).await;
        let v: serde_json::Value = serde_json::from_str(&aligned).unwrap();
        assert!(v["data"][0].get("url").is_none());
        assert_eq!(
            v["data"][0]["b64_json"].as_str().unwrap(),
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
        );
    }

    #[test]
    fn test_audio_and_mov_ext_mime_and_magic_detection() {
        for (url, fb, ext, mime) in [
            ("https://example.com/clip.mov#frag", "video", "mov", "video/quicktime"),
            ("https://example.com/voice.mp3?sig=1", "audio", "mp3", "audio/mpeg"),
            ("https://example.com/voice.wav?sig=1", "audio", "wav", "audio/wav"),
            ("https://example.com/noext", "audio", "mp3", "audio/mpeg"),
        ] {
            assert_eq!(guess_ext(url, fb), ext);
            assert_eq!(ext_to_mime(ext), mime);
        }
        assert_eq!(ext_to_mime("flac"), "audio/flac");
        for (bytes, expected) in [
            (b"\x00\x00\x00\x18ftypmp42".as_slice(), Some("mp4")),
            (b"\x00\x00\x00\x14ftypqt  ".as_slice(), Some("mov")),
            (b"\x1A\x45\xDF\xA3\x9F".as_slice(), Some("webm")),
            (b"RIFF\x00\x00\x00\x00WAVEfmt ".as_slice(), Some("wav")),
            (b"ID3\x03\x00".as_slice(), Some("mp3")),
            (b"\xFF\xFB\x90\x00".as_slice(), Some("mp3")),
            (b"OggS\x00\x02".as_slice(), Some("ogg")),
            (b"fLaC\x00\x00".as_slice(), Some("flac")),
        ] {
            assert_eq!(detect_media_ext(bytes), expected);
        }
    }

    #[tokio::test]
    async fn test_singleflight_dedups_concurrent_and_caches_success_only() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        let key = |u: &str| {
            (
                9001,
                "tos".to_string(),
                "test-bucket".to_string(),
                u.to_string(),
            )
        };
        let ok_runs = Arc::new(AtomicUsize::new(0));
        let ok_key = key("https://example.com/singleflight-ok.mp4");
        let results = futures::future::join_all((0..5).map(|_| {
            let (runs, k) = (Arc::clone(&ok_runs), ok_key.clone());
            run_url_persist_flight(k, move || async move {
                runs.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                Some("https://tos.example.com/ok.mp4".to_string())
            })
        }))
        .await;
        assert_eq!(ok_runs.load(Ordering::SeqCst), 1);
        assert!(results
            .iter()
            .all(|r| r.as_deref() == Some("https://tos.example.com/ok.mp4")));

        // 命中 120s 成功短缓存，不再触发执行
        let cached = run_url_persist_flight(ok_key, || async {
            panic!("should hit cache without re-running")
        })
        .await;
        assert_eq!(cached.as_deref(), Some("https://tos.example.com/ok.mp4"));

        // 失败与 panic 均不留死锁槽位，下次调用可自愈重试
        let fail_key = key("https://example.com/singleflight-fail.mp4");
        assert_eq!(run_url_persist_flight(fail_key.clone(), || async { None }).await, None);
        assert_eq!(
            run_url_persist_flight(fail_key.clone(), || async { panic!("boom") }).await,
            None
        );
        let recovered = run_url_persist_flight(fail_key, || async {
            Some("https://tos.example.com/recovered.mp4".to_string())
        })
        .await;
        assert_eq!(
            recovered.as_deref(),
            Some("https://tos.example.com/recovered.mp4")
        );
    }

    #[test]
    fn test_is_openai_media_data_routing() {
        for (items, expected) in [
            (vec![serde_json::json!({"url": "https://a.com/1.png"})], true),
            (vec![serde_json::json!({"b64_json": "iVBOR..."})], true),
            (vec![serde_json::json!({"video_url": "https://a.com/1.mp4"})], false),
            (vec![serde_json::json!({"outputs": [{"url": "https://a.com/1.mp4"}]})], false),
            (vec![], false),
        ] {
            assert_eq!(is_openai_media_items(&items), expected);
        }
    }

    #[test]
    fn test_channel_storage_profile_routing_and_default_fallback() {
        let make_profile = |id: &str, provider: &str, bucket: &str| crate::models::StorageProfile {
            id: id.to_string(),
            name: format!("{id}-name"),
            provider: provider.to_string(),
            access_key: "ak".to_string(),
            secret_key: "sk".to_string(),
            endpoint: if provider == "cos" {
                "https://cos.ap-guangzhou.myqcloud.com".to_string()
            } else {
                "https://tos-cn-beijing.volces.com".to_string()
            },
            region: if provider == "cos" {
                "ap-guangzhou".to_string()
            } else {
                "cn-beijing".to_string()
            },
            bucket: bucket.to_string(),
            path_prefix: String::new(),
            custom_domain: String::new(),
        };

        let mut settings = crate::models::StorageSettings {
            default_profile_id: "tos_bj".to_string(),
            profiles: vec![
                make_profile("tos_bj", "tos", "bucket-bj"),
                make_profile("tos_HK_02", "tos", "bucket-hk"),
                make_profile("cos_gz", "cos", "bucket-gz-1250000"),
            ],
            ..Default::default()
        };
        settings.sync_legacy_mirrors();

        // 1. 渠道未指定：使用站点默认
        let (id, st) = resolve_object_store_from_settings(&settings, None).unwrap();
        assert_eq!(id, "tos_bj");
        assert_eq!(st.bucket(), "bucket-bj");

        // 2. 渠道指定非默认实例（含大写 ID）：精确命中指定实例
        let (id, st) = resolve_object_store_from_settings(&settings, Some("tos_HK_02")).unwrap();
        assert_eq!(id, "tos_HK_02");
        assert_eq!(st.bucket(), "bucket-hk");

        // 3. 渠道指定跨厂商实例（COS）：精确命中 COS 实例
        let (id, st) = resolve_object_store_from_settings(&settings, Some("cos_gz")).unwrap();
        assert_eq!(id, "cos_gz");
        assert_eq!(st.bucket(), "bucket-gz-1250000");

        // 4. 渠道指定的实例已被删除：自动回退站点默认
        let (id, st) = resolve_object_store_from_settings(&settings, Some("tos_removed")).unwrap();
        assert_eq!(id, "tos_bj");
        assert_eq!(st.bucket(), "bucket-bj");

        // 5. 站点默认已停用时：渠道未指定不生效，但渠道显式指定某实例仍精确生效
        settings.default_profile_id.clear();
        settings.sync_legacy_mirrors();
        assert!(resolve_object_store_from_settings(&settings, None).is_none());
        let (id, st) = resolve_object_store_from_settings(&settings, Some("tos_HK_02")).unwrap();
        assert_eq!(id, "tos_HK_02");
        assert_eq!(st.bucket(), "bucket-hk");
    }

    #[test]
    fn test_3d_ext_mime_and_magic_detection() {
        assert_eq!(fallback_ext("3d"), "zip");
        assert_eq!(detect_media_ext(b"glTF\x02\x00\x00\x00"), Some("glb"));
        assert_eq!(detect_media_ext(b"PK\x03\x04\x14\x00"), Some("zip"));
        assert_eq!(detect_media_ext(b"Kaydara FBX Binary  \x00"), Some("fbx"));

        for (url, expected_ext, expected_mime) in [
            ("https://cdn.example.com/out/mesh.zip?sig=1", "zip", "application/zip"),
            ("https://cdn.example.com/out/mesh.glb", "glb", "model/gltf-binary"),
            ("https://cdn.example.com/out/mesh.usdz", "usdz", "model/vnd.usdz+zip"),
            ("https://cdn.example.com/out/mesh.obj", "obj", "model/obj"),
            ("https://cdn.example.com/out/mesh.stl", "stl", "model/stl"),
        ] {
            assert_eq!(ext_from_url(url), Some(expected_ext));
            assert_eq!(ext_to_mime(expected_ext), expected_mime);
        }

        // URL 带已知 .usdz 扩展名时优先保留（不被内部 ZIP 魔数覆盖）
        assert_eq!(
            resolve_media_ext("https://cdn.example.com/mesh.usdz?token=abc", b"PK\x03\x04\x14\x00", "3d"),
            "usdz"
        );
    }
}

