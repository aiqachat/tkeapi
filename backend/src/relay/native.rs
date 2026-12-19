/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: Native protocol passthrough (Gemini / Volcengine / DashScope).
//! Provides direct-path endpoints that mirror the vendor's own API surface,
//! while still running through the gateway's auth / billing / logging pipeline.

use super::proxy;
use super::upstream_headers;
use super::url_utils::join_url;
use crate::models::ApiToken;
use crate::{
    error::{AppError, AppResult},
    AppState,
};
use axum::{
    extract::{Extension, OriginalUri, Path, Query, State},
    response::Response,
    Json,
};
use std::collections::HashMap;
#[cfg(feature = "commercial_plugins")]
use std::collections::HashSet;
use std::sync::Arc;

#[inline]
fn sanitized_upstream_err(msg: &str) -> AppError {
    AppError::UpstreamError(proxy::sanitize_error_message(msg))
}

// ═══════════════════════════════════════════════════════════════
//  阿里百炼 DashScope Native:
//    POST /api/v1/services/aigc/multimodal-generation/generation
//    生图/多模态聊天共用官方路径；模型类型为聊天 → chat，否则 → image。
// ═══════════════════════════════════════════════════════════════

pub async fn dashscope_multimodal_generation(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    request: axum::http::Request<axum::body::Body>,
) -> AppResult<Response> {
    let (mut parts, body) = request.into_parts();
    let mut bytes = axum::body::to_bytes(body, 50 * 1024 * 1024)
        .await
        .map_err(|e| AppError::BadRequest(format!("Failed to read request body: {e}")))?;
    let is_chat = if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
        let raw = proxy::sanitize_base64(&String::from_utf8_lossy(&bytes));
        bytes = axum::body::Bytes::new();
        let chat = if let Some(model) = json["model"].as_str() {
            proxy::find_active_model_exact(&state, model, None, None)
                .await
                .and_then(|m| m.type_name)
                .is_some_and(|t| t == "聊天")
        } else {
            false
        };
        parts.extensions.insert(super::RawRequestContent(raw, json));
        chat
    } else {
        false
    };
    let req = axum::http::Request::from_parts(parts, axum::body::Body::from(bytes));
    if is_chat {
        super::chat::chat_completions(State(state), Extension(token), OriginalUri(uri), req).await
    } else {
        super::image::image_generations(State(state), Extension(token), OriginalUri(uri), req).await
    }
}

// ═══════════════════════════════════════════════════════════════
//  火山方舟 Volcengine Ark Native:
//    POST /api/v3/contents/generations/tasks
//    视频与 3D 生成共用官方路径；模型类型为 3D → threed，其余 → video。
// ═══════════════════════════════════════════════════════════════

pub async fn volcengine_content_tasks(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Response> {
    let is_3d = match body["model"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        Some(model) => sqlx::query_scalar::<_, bool>(&state.db.format_query(
            "SELECT EXISTS(SELECT 1 FROM models m \
             JOIN model_types t ON m.type_id = t.id \
             WHERE m.model_id = ? AND m.is_active = 1 AND m.is_listed = 1 AND t.name = '3D')",
        ))
        .bind(model)
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(false),
        None => false,
    };
    if is_3d {
        super::threed::threed_generations(
            State(state),
            Extension(token),
            OriginalUri(uri),
            headers,
            Json(body),
        )
        .await
    } else {
        super::video::video_generations(
            State(state),
            Extension(token),
            OriginalUri(uri),
            headers,
            Json(body),
        )
        .await
    }
}

// ═══════════════════════════════════════════════════════════════
//  Google Gemini Native Relay:
//    POST /v1/models/{model}:{action}
//    POST /v1beta/models/{model}:{action}
//  原生生图转入 image_generations，原生聊天转入 chat_completions；
//  原始请求体挂载至 Extensions，日志 100% 保持客户端纯净输入（零污染）。
// ═══════════════════════════════════════════════════════════════

/// 判定 `responseModalities` / `response_modalities` 是否声明为纯图片输出（仅含 IMAGE 且不含 TEXT，不误伤多模态聊天）
fn is_pure_image_modalities(val: Option<&serde_json::Value>) -> bool {
    let Some(arr) = val.and_then(|v| v.as_array()).filter(|a| !a.is_empty()) else {
        return false;
    };
    let mut has_image = false;
    for item in arr {
        let Some(s) = item.as_str() else {
            return false;
        };
        if s.eq_ignore_ascii_case("TEXT") {
            return false;
        }
        if s.eq_ignore_ascii_case("IMAGE") {
            has_image = true;
        }
    }
    has_image
}

/// 精准判定 Gemini 原生请求是否携带图片生成参数（支持 Google 原生、Interactions 与 OpenAI 兼容生图参数）
pub(crate) fn has_gemini_image_params(body: &serde_json::Value) -> bool {
    body.pointer("/generationConfig/imageConfig").is_some()
        || body.pointer("/generation_config/image_config").is_some()
        || is_pure_image_modalities(body.pointer("/generationConfig/responseModalities"))
        || is_pure_image_modalities(body.pointer("/generation_config/response_modalities"))
        || is_pure_image_modalities(body.get("responseModalities"))
        || is_pure_image_modalities(body.get("response_modalities"))
        || body
            .pointer("/response_format/type")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("image"))
        || (body.get("prompt").is_some() && body.get("messages").is_none())
}

async fn dispatch_gemini_relay(
    state: Arc<AppState>,
    token: ApiToken,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    raw_content: String,
    body_json: serde_json::Value,
    model: &str,
) -> AppResult<Response> {
    // 优先按图片参数识别（支持 Google 原生、Interactions 与 OpenAI 参数）；无参数时按模型类型兜底
    let is_image = has_gemini_image_params(&body_json)
        || proxy::find_active_model_exact(&state, model, None, None)
            .await
            .and_then(|m| m.type_name)
            .is_some_and(|t| t == "图片");

    let (mut parts, _) = axum::http::Request::builder().body(()).unwrap().into_parts();
    parts.headers = headers;
    parts
        .extensions
        .insert(super::RawRequestContent(raw_content, body_json));
    let req = axum::http::Request::from_parts(parts, axum::body::Body::empty());

    if is_image {
        super::image::image_generations(State(state), Extension(token), OriginalUri(uri), req).await
    } else {
        super::chat::chat_completions(State(state), Extension(token), OriginalUri(uri), req).await
    }
}

pub async fn gemini_native_relay(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Path(model_action): Path<String>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    body_bytes: axum::body::Bytes,
) -> AppResult<Response> {
    let (model, action) = model_action
        .split_once(':')
        .ok_or_else(|| AppError::BadRequest("Invalid path: expected {model}:{action}".into()))?;

    let mut body_json: serde_json::Value = serde_json::from_slice(&body_bytes)
        .map_err(|e| AppError::BadRequest(format!("Invalid JSON: {}", e)))?;
    let raw_content = proxy::sanitize_base64(&String::from_utf8_lossy(&body_bytes));
    drop(body_bytes);

    let is_stream = action.starts_with("streamGenerateContent");
    // 内部注入 model 与 stream 供下游模型权限校验与转发规则路由（不污染日志）
    body_json["model"] = serde_json::json!(model);
    if is_stream {
        body_json["stream"] = serde_json::json!(true);
    }

    dispatch_gemini_relay(state, token, uri, headers, raw_content, body_json, model).await
}

pub async fn gemini_interactions_relay(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    body_bytes: axum::body::Bytes,
) -> AppResult<Response> {
    let mut body_json: serde_json::Value = serde_json::from_slice(&body_bytes)
        .map_err(|e| AppError::BadRequest(format!("Invalid JSON: {}", e)))?;
    let raw_content = proxy::sanitize_base64(&String::from_utf8_lossy(&body_bytes));
    drop(body_bytes);

    let model = body_json
        .get("model")
        .or_else(|| body_json.get("agent"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("Missing required parameter: model".into()))?
        .to_string();

    if body_json.get("model").and_then(|v| v.as_str()).is_none() {
        body_json["model"] = serde_json::json!(&model);
    }

    dispatch_gemini_relay(state, token, uri, headers, raw_content, body_json, &model).await
}

// 素材代理 API 白名单（单资源读写删做归属校验；列表按本地归属过滤，确保数据隔离）
const ARK_ASSET_ACTIONS: &[&str] = &[
    "CreateAsset",
    "GetAsset",
    "UpdateAsset",
    "ListAssets",
    "CreateAssetGroup",
    "GetAssetGroup",
    "UpdateAssetGroup",
    "ListAssetGroups",
    "DeleteAsset",
    "DeleteAssetGroup",
];

#[cfg(feature = "commercial_plugins")]
/// 加载当前用户在本插件命名空间下拥有的 Ark 资源 ID 集合
async fn load_owned_ark_ids(
    state: &AppState,
    table: &str,
    id_col: &str,
    user_id: &str,
    plugin_ns: &str,
) -> HashSet<String> {
    // table/id_col 仅来自内部常量，禁止外部输入
    let sql = state.db.format_query(&format!(
        "SELECT {id_col} FROM {table} WHERE user_id = ? AND plugin_ns = ? \
         AND {id_col} IS NOT NULL AND {id_col} != ''"
    ));
    let rows: Vec<(String,)> = sqlx::query_as(&sql)
        .bind(user_id)
        .bind(plugin_ns)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();
    rows.into_iter().map(|(id,)| id).collect()
}

#[cfg(feature = "commercial_plugins")]
/// 将 List 请求的 Filter.GroupIds 收窄为当前用户拥有的组（与已有 GroupIds 取交集）
fn narrow_list_filter_group_ids(body: &mut serde_json::Value, owned_groups: &HashSet<String>) {
    if owned_groups.is_empty() {
        return;
    }
    let Some(obj) = body.as_object_mut() else {
        return;
    };
    let filter = obj
        .entry("Filter".to_string())
        .or_insert_with(|| serde_json::json!({}));
    let Some(fobj) = filter.as_object_mut() else {
        return;
    };

    let narrowed: Vec<serde_json::Value> =
        if let Some(existing) = fobj.get("GroupIds").and_then(|v| v.as_array()) {
            existing
                .iter()
                .filter_map(|v| v.as_str())
                .filter(|id| owned_groups.contains(*id))
                .map(|s| serde_json::json!(s))
                .collect()
        } else {
            owned_groups.iter().map(|s| serde_json::json!(s)).collect()
        };
    fobj.insert("GroupIds".to_string(), serde_json::Value::Array(narrowed));
}

#[cfg(feature = "commercial_plugins")]
struct ArkListFilter {
    owned: HashSet<String>,
    slice_cap: Option<usize>,
}

#[cfg(feature = "commercial_plugins")]
/// 过滤 Ark List 响应：仅保留 Id 属于 owned 的条目、按需截断共享组首页扩页结果，并校正 TotalCount
fn filter_ark_list_result(res: &mut serde_json::Value, f: &ArkListFilter) {
    let Some(result) = res.get_mut("Result") else {
        return;
    };
    for key in ["Items", "Assets", "AssetGroups"] {
        if let Some(arr) = result.get_mut(key).and_then(|v| v.as_array_mut()) {
            arr.retain(|item| {
                item.get("Id")
                    .and_then(|v| v.as_str())
                    .is_some_and(|id| f.owned.contains(id))
            });
            if let Some(cap) = f.slice_cap {
                arr.truncate(cap);
            }
            if let Some(obj) = result.as_object_mut() {
                obj.insert("TotalCount".to_string(), serde_json::json!(f.owned.len()));
            }
            return;
        }
    }
}

#[cfg(feature = "commercial_plugins")]
/// 解析并校验 Ark 素材代理查询参数中的 Action 白名单与 Version 字符集（零堆分配返回借用）
fn parse_ark_action_version(params: &HashMap<String, String>) -> AppResult<(&str, &str)> {
    let action = params
        .get("Action")
        .or_else(|| params.get("action"))
        .map(String::as_str)
        .unwrap_or("");
    if action.is_empty() {
        return Err(AppError::BadRequest("缺少必需参数 Action".into()));
    }
    if !ARK_ASSET_ACTIONS.contains(&action) {
        return Err(AppError::BadRequest(format!(
            "Unsupported Ark Asset Action: {action}"
        )));
    }
    let version = params
        .get("Version")
        .or_else(|| params.get("version"))
        .map(String::as_str)
        .unwrap_or("2024-01-01");
    if version.is_empty()
        || version.len() > 32
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return Err(AppError::BadRequest("非法的 Version 参数".into()));
    }
    Ok((action, version))
}

#[cfg(feature = "commercial_plugins")]
/// 截断修正 Create/Update Asset(Group) 的 Name 长度上限（64 字符）
fn clamp_ark_request_name(action: &str, body: &mut serde_json::Value) {
    if let Some(serde_json::Value::String(n)) = body.get_mut("Name") {
        match action {
            "CreateAsset" | "UpdateAsset" => {
                *n = crate::services::volcengine::clamp_create_asset_name(n);
            }
            "CreateAssetGroup" | "UpdateAssetGroup" => {
                *n = crate::services::volcengine::clamp_ark_name(n);
            }
            _ => {}
        }
    }
}

#[cfg(feature = "commercial_plugins")]
fn ark_body_id(b: &serde_json::Value) -> Option<&str> {
    b.get("Id")
        .or_else(|| b.get("id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

#[cfg(feature = "commercial_plugins")]
fn ark_need_id(b: &serde_json::Value) -> AppResult<&str> {
    ark_body_id(b).ok_or_else(|| AppError::BadRequest("缺少必需参数 Id".into()))
}

#[cfg(feature = "commercial_plugins")]
/// 素材代理调用方上下文（状态、用户、插件命名空间），中继 API Key 一律按本人归属隔离，不做管理员全站豁免
#[derive(Clone, Copy)]
struct ArkCaller<'a> {
    state: &'a AppState,
    user_id: &'a str,
    plugin_ns: &'a str,
}

#[cfg(feature = "commercial_plugins")]
/// 统一执行用户级素材与素材组归属隔离预检（防止共享 Project/渠道默认组下跨用户遍历、篡改或误删他人素材及共享默认组）。
/// `shared_default_gid = None` 代表无绑定默认组（`ark_asset_proxy`，`CreateAsset` 必传 `GroupId`）；
/// `Some(gid)` 代表具备绑定级共享默认组机制（`upstream_asset_proxy`）。
/// 返回 `Ok(Err(resp))` 表示用户无本地归属记录，直接短路返回空列表响应。
async fn precheck_ark_asset_ownership(
    c: ArkCaller<'_>,
    action: &str,
    version: &str,
    region: &str,
    shared_default_gid: Option<&str>,
    body: &mut serde_json::Value,
) -> AppResult<Result<Option<ArkListFilter>, Response>> {
    let ArkCaller {
        state,
        user_id,
        plugin_ns,
    } = c;
    let shared_gid = shared_default_gid.map(str::trim).filter(|s| !s.is_empty());
    match action {
        "GetAsset" | "UpdateAsset" | "DeleteAsset" => {
            ensure_ark_owned(state, "asset", ark_need_id(body)?, user_id, plugin_ns).await?;
        }
        "GetAssetGroup" => {
            let id = ark_need_id(body)?;
            if shared_gid != Some(id) {
                ensure_ark_owned(state, "group", id, user_id, plugin_ns).await?;
            }
        }
        "UpdateAssetGroup" | "DeleteAssetGroup" => {
            let id = ark_need_id(body)?;
            if shared_gid == Some(id) {
                return Err(AppError::Forbidden(
                    "无权修改或删除渠道默认共享素材组".into(),
                ));
            }
            ensure_ark_owned(state, "group", id, user_id, plugin_ns).await?;
        }
        "CreateAsset" => {
            if shared_default_gid.is_some() {
                if let Some(u) = body
                    .get("URL")
                    .or_else(|| body.get("url"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if !crate::services::http_client::is_safe_outbound_url(u).await {
                        return Err(AppError::BadRequest(
                            "素材 URL 地址受限，请提供合法公网 HTTP/HTTPS 链接".into(),
                        ));
                    }
                }
            }
            let gid_opt = body
                .get("GroupId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if shared_default_gid.is_none() {
                let gid =
                    gid_opt.ok_or_else(|| AppError::BadRequest("缺少必需参数 GroupId".into()))?;
                ensure_ark_owned(state, "group", gid, user_id, plugin_ns).await?;
            } else if let Some(custom_gid) = gid_opt.filter(|g| shared_gid != Some(*g)) {
                ensure_ark_owned(state, "group", custom_gid, user_id, plugin_ns).await?;
            }
        }
        "ListAssets" => {
            let owned =
                load_owned_ark_ids(state, "plugin_assets", "asset_id", user_id, plugin_ns).await;
            if owned.is_empty() {
                return Ok(Err(empty_ark_list_response(action, version, region)));
            }
            let mut allowed_groups =
                load_owned_ark_ids(state, "plugin_asset_groups", "group_id", user_id, plugin_ns)
                    .await;
            if let Some(sg) = shared_gid {
                allowed_groups.insert(sg.to_string());
            }
            narrow_list_filter_group_ids(body, &allowed_groups);
            let slice_cap = if shared_gid.is_some()
                && body.get("PageNumber").and_then(|v| v.as_i64()).unwrap_or(1) == 1
            {
                let req_sz = body
                    .get("PageSize")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(20)
                    .clamp(1, 100) as usize;
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("PageSize".to_string(), serde_json::json!(100));
                }
                Some(req_sz)
            } else {
                None
            };
            return Ok(Ok(Some(ArkListFilter { owned, slice_cap })));
        }
        "ListAssetGroups" => {
            let owned =
                load_owned_ark_ids(state, "plugin_asset_groups", "group_id", user_id, plugin_ns)
                    .await;
            if owned.is_empty() {
                return Ok(Err(empty_ark_list_response(action, version, region)));
            }
            return Ok(Ok(Some(ArkListFilter {
                owned,
                slice_cap: None,
            })));
        }
        _ => {}
    }
    Ok(Ok(None))
}

#[cfg(feature = "commercial_plugins")]
/// 创建或删除素材/素材组成功后，统一同步本地归属记录（供后续免转复用与跨用户越权隔离）
async fn sync_ark_asset_mutation(
    c: ArkCaller<'_>,
    action: &str,
    req_body: &serde_json::Value,
    res_json: Option<&serde_json::Value>,
    is_upstream_relay: bool,
) {
    let ArkCaller {
        state,
        user_id,
        plugin_ns,
    } = c;
    fn ok_res_id(r: &serde_json::Value) -> Option<&str> {
        (r.pointer("/ResponseMetadata/Error").is_none())
            .then(|| crate::api::plugins::upstream_asset_relay::client::extract_result_field(r, "Id"))
            .flatten()
            .filter(|s| !s.is_empty())
    }
    match action {
        "CreateAsset" => {
            let Some(aid) = res_json.and_then(ok_res_id) else {
                return;
            };
            let url_val = req_body.get("URL").and_then(|v| v.as_str()).unwrap_or("");
            let last_seg = url_val.rsplit('/').next().filter(|s| !s.is_empty());
            let raw_type = req_body.get("AssetType").and_then(|v| v.as_str());
            let (source, category, fname, at) = if is_upstream_relay {
                (
                    "upstream_relay_convert",
                    "API转换素材",
                    last_seg.unwrap_or("api_asset"),
                    raw_type.unwrap_or("Image").to_string(),
                )
            } else {
                (
                    "api_proxy",
                    "API素材",
                    url_val.rsplit('/').next().unwrap_or("unknown"),
                    raw_type.map_or_else(|| "image".to_string(), str::to_lowercase),
                )
            };
            let _ = sqlx::query(&state.db.format_query(
                "INSERT INTO plugin_assets (user_id, asset_type, source, status, file_name, file_url, asset_id, category, plugin_ns) \
                 VALUES (?, ?, ?, 'approved', ?, ?, ?, ?, ?)"
            ))
            .bind(user_id)
            .bind(&at)
            .bind(source)
            .bind(fname)
            .bind(url_val)
            .bind(aid)
            .bind(category)
            .bind(plugin_ns)
            .execute(&state.db.pool)
            .await;
        }
        "CreateAssetGroup" => {
            let Some(gid) = res_json.and_then(ok_res_id) else {
                return;
            };
            let name = req_body
                .get("Name")
                .and_then(|v| v.as_str())
                .unwrap_or("未命名");
            let desc = req_body.get("Description").and_then(|v| v.as_str());
            let _ = sqlx::query(&state.db.format_query(
                "INSERT INTO plugin_asset_groups (user_id, group_id, name, description, plugin_ns) VALUES (?, ?, ?, ?, ?)"
            ))
            .bind(user_id)
            .bind(gid)
            .bind(name)
            .bind(desc)
            .bind(plugin_ns)
            .execute(&state.db.pool)
            .await;
        }
        "DeleteAsset" => {
            let Some(id) = ark_body_id(req_body) else { return };
            let sql = if is_upstream_relay {
                "DELETE FROM plugin_assets WHERE asset_id = ? AND plugin_ns = ? AND user_id = ?"
            } else {
                "DELETE FROM plugin_assets WHERE asset_id = ? AND plugin_ns = ? AND user_id = ? AND source = 'api_proxy'"
            };
            let _ = sqlx::query(&state.db.format_query(sql))
                .bind(id)
                .bind(plugin_ns)
                .bind(user_id)
                .execute(&state.db.pool)
                .await;
        }
        "DeleteAssetGroup" => {
            let Some(id) = ark_body_id(req_body) else { return };
            let _ = sqlx::query(&state.db.format_query(
                "DELETE FROM plugin_asset_groups WHERE group_id = ? AND plugin_ns = ? AND user_id = ?",
            ))
            .bind(id)
            .bind(plugin_ns)
            .bind(user_id)
            .execute(&state.db.pool)
            .await;
        }
        _ => {}
    }
}

#[cfg(feature = "commercial_plugins")]
/// 构造空的 List 成功响应（用户无本地归属时短路，避免泄露全量）
fn empty_ark_list_response(action: &str, version: &str, region: &str) -> Response {
    let body = serde_json::json!({
        "ResponseMetadata": {
            "Action": action,
            "Version": version,
            "Service": "ark",
            "Region": region,
        },
        "Result": {
            "Items": [],
            "TotalCount": 0,
        }
    });
    Response::builder()
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap()
}

#[cfg(feature = "commercial_plugins")]
/// 严格校验资源归属本人（禁止通过 Get 自动认领未知上游资产 ID，防止跨用户抢注与后续删改劫持）
async fn ensure_ark_owned(
    state: &AppState,
    kind: &str, // "asset" | "group"
    id: &str,
    user_id: &str,
    plugin_ns: &str,
) -> AppResult<()> {
    let (owned_sql, forbidden_msg) = match kind {
        "asset" => (
            "SELECT COUNT(*) FROM plugin_assets WHERE asset_id = ? AND user_id = ? AND plugin_ns = ?",
            "无权操作此素材，仅可操作自己创建的素材",
        ),
        _ => (
            "SELECT COUNT(*) FROM plugin_asset_groups WHERE group_id = ? AND user_id = ? AND plugin_ns = ?",
            "无权操作此素材组，仅可操作自己创建的素材组",
        ),
    };

    let owned: i64 = sqlx::query_scalar(&state.db.format_query(owned_sql))
        .bind(id)
        .bind(user_id)
        .bind(plugin_ns)
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(0);
    if owned > 0 {
        return Ok(());
    }
    Err(AppError::Forbidden(forbidden_msg.into()))
}

/// 统一校验素材代理接口（`ark_asset_proxy` / `upstream_asset_proxy`）的用户角色、可用资金、
/// 插件启用状态、用户等级白名单以及 `is_asset_api_enabled` 开关。
#[cfg(feature = "commercial_plugins")]
async fn verify_asset_plugin_access(
    state: &AppState,
    token: &ApiToken,
    plugin_name: &str,
    not_installed_label: &str,
    feature_label: &str,
) -> AppResult<String> {
    let (user_id, user_role, user_group, user_level_id, merchant_id): (String, String, String, Option<i64>, i64) =
        sqlx::query_as(&state.db.format_query(
            "SELECT u.id, u.role, u.user_group, ul.id as level_id, u.merchant_id FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?"
        ))
        .bind(&token.user_id)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::Unauthorized)?;

    if merchant_id < 0 {
        return Err(AppError::Forbidden("商户归属无效".into()));
    }

    if user_role != "admin" {
        if token.team_id > 0 {
            let info = proxy::team_wallet::check_team_access(state, token).await?;
            proxy::ensure_user_has_funds(state, &info.owner_user_id).await?;
        } else {
            // 白号与欠费账户拦截：禁止零资金账户通过网关透传火山付费实人认证与素材上传
            proxy::ensure_user_has_funds(state, &token.user_id).await?;
        }

        let plugin_info: Option<(i64, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT is_enabled, allowed_levels FROM plugins WHERE name = ? AND is_enabled = 1",
        ))
        .bind(plugin_name)
        .fetch_optional(&state.db.pool)
        .await?;

        let Some((_, ref allowed_levels)) = plugin_info else {
            return Err(AppError::Forbidden(format!(
                "{not_installed_label}未安装或未启用"
            )));
        };

        if allowed_levels != "all" {
            let allowed: Vec<&str> = allowed_levels.split(',').collect();
            let level_id_str = user_level_id.unwrap_or(0).to_string();
            if !allowed.contains(&user_group.as_str()) && !allowed.contains(&level_id_str.as_str())
            {
                return Err(AppError::Forbidden(format!(
                    "您当前的用户等级无权使用{feature_label}功能"
                )));
            }
        }

        let configs = crate::api::plugins::load_plugin_configs_pub(state, plugin_name)
            .await
            .unwrap_or_default();
        if !crate::api::plugins::is_asset_api_enabled(
            &configs,
            &user_id,
            &user_group,
            user_level_id,
        ) {
            return Err(AppError::Forbidden(
                "您当前无权使用素材 API 接口调用".to_string(),
            ));
        }
    }

    Ok(user_role)
}

pub async fn ark_asset_proxy(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Query(params): Query<HashMap<String, String>>,
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))] Json(mut body): Json<
        serde_json::Value,
    >,
) -> AppResult<Response> {
    #[cfg(feature = "commercial_plugins")]
    {
        // 1. 解析并校验 Action 白名单与 Version 参数
        let (action, version) = parse_ark_action_version(&params)?;

        // 通过 ns 参数指定插件命名空间，默认 asset_manager（国内版）
        let plugin_ns = params
            .get("ns")
            .map(|s| s.as_str())
            .filter(|s| *s == "asset_manager" || *s == "asset_manager_intl")
            .unwrap_or("asset_manager");

        if !crate::api::plugins::is_plugin_compiled(plugin_ns) {
            return Err(AppError::Forbidden(format!(
                "素材资产管理插件({})未安装或未启用",
                plugin_ns
            )));
        }

        // 2. 用户及插件等级权限检查
        verify_asset_plugin_access(
            &state,
            &token,
            plugin_ns,
            &format!("素材资产管理插件({plugin_ns})"),
            "素材资产管理",
        )
        .await?;

        // 3. 获取火山引擎配置并强制设置 ProjectName 为系统配置项
        let volc_config = crate::api::plugins::get_volc_config(&state, plugin_ns)
            .await
            .ok_or_else(|| {
                AppError::BadRequest(format!("系统未配置素材管理凭证({})", plugin_ns))
            })?;

        if let Some(obj) = body.as_object_mut() {
            let proj = if volc_config.project_name.is_empty() {
                "default"
            } else {
                volc_config.project_name.as_str()
            };
            obj.insert("ProjectName".to_string(), serde_json::json!(proj));
        }
        clamp_ark_request_name(action, &mut body);

        // 4. 用户归属校验 + List 预过滤准备
        let caller = ArkCaller {
            state: &state,
            user_id: &token.user_id,
            plugin_ns,
        };
        let list_filter = match precheck_ark_asset_ownership(
            caller,
            action,
            version,
            &volc_config.region,
            None,
            &mut body,
        )
        .await?
        {
            Ok(f) => f,
            Err(short_resp) => return Ok(short_resp),
        };

        let region = volc_config.region.clone();
        let client = crate::services::volcengine::VolcClient::new(volc_config)
            .with_logger(state.db.clone(), token.user_id.clone())
            .with_source("api_proxy")
            .with_plugin_name(plugin_ns);

        // 5. 转发请求并同步本地归属
        match client
            .call_api::<_, serde_json::Value>("ark", &region, action, version, &body)
            .await
        {
            Ok(mut res) => {
                if let Some(ref f) = list_filter {
                    filter_ark_list_result(&mut res, f);
                } else {
                    sync_ark_asset_mutation(caller, action, &body, Some(&res), false)
                    .await;
                }
                let res_bytes = serde_json::to_vec(&res).unwrap_or_default();
                Ok(Response::builder()
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(res_bytes))
                    .unwrap())
            }
            Err(e) => {
                crate::relay_debug!(
                    "[ArkAssetProxy] {} 失败 命名空间={}: {}",
                    action,
                    plugin_ns,
                    e
                );
                Err(sanitized_upstream_err(&e.to_string()))
            }
        }
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = state;
        let _ = token;
        let _ = params;
        let _ = body;
        Err(AppError::Forbidden("素材资产管理插件未安装".to_string()))
    }
}

#[cfg(feature = "commercial_plugins")]
fn resolve_asset_type<'a>(explicit: Option<&'a str>, url: &str) -> &'a str {
    if let Some(t) = explicit {
        match t.trim().to_ascii_lowercase().as_str() {
            "video" => return "Video",
            "audio" => return "Audio",
            "image" => return "Image",
            _ => {}
        }
    }
    let bare = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    if bare.ends_with(".mp4") || bare.ends_with(".mov") || bare.ends_with(".webm") || bare.ends_with(".mkv") {
        "Video"
    } else if bare.ends_with(".mp3") || bare.ends_with(".wav") || bare.ends_with(".ogg") || bare.ends_with(".m4a") || bare.ends_with(".aac") {
        "Audio"
    } else {
        "Image"
    }
}


// ═══════════════════════════════════════════════════════════════
//  火山视频转素材ID: POST /v1/plugin/{rid}/assets?Action=...&Version=...
//  按 5 位唯一标识 rid 精确路由上游渠道，入参与出参与火山官方保持 100% 一致性，直接透传上游结果
// ═══════════════════════════════════════════════════════════════

pub async fn upstream_asset_proxy(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Path(rid): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
    Json(mut body): Json<serde_json::Value>,
) -> AppResult<Response> {
    #[cfg(feature = "commercial_plugins")]
    {
        use crate::api::plugins::upstream_asset_relay::client as uac;

        // 1. 解析并校验 Action 白名单与 Version 参数
        let (action, version) = parse_ark_action_version(&params)?;

        // 2. 用户及插件等级权限检查（对齐《素材资产管理》权限体系）
        verify_asset_plugin_access(
            &state,
            &token,
            uac::PLUGIN_NAME,
            "火山视频转素材ID插件",
            "素材转换",
        )
        .await?;

        // 3. 通过 rid 索引单查渠道绑定信息
        #[derive(sqlx::FromRow)]
        struct BindingChannelRow {
            id: i64,
            name: String,
            group_id: Option<String>,
            asset_base_path: String,
            asset_protocol: Option<String>,
            config_json: String,
            is_active: i64,
            channel_config_id: i64,
            source_type: String,
            volc_ak: String,
            volc_sk: String,
            volc_project_name: String,
            volc_region: String,
            base_url: Option<String>,
            api_key: Option<String>,
            config_status: Option<i64>,
        }

        let row: Option<BindingChannelRow> = sqlx::query_as(&state.db.format_query(
            "SELECT b.id, b.name, b.group_id, b.asset_base_path, COALESCE(b.asset_protocol, 'ark_action') AS asset_protocol, \
                    COALESCE(b.config_json, '{}') AS config_json, \
                    CAST(b.is_active AS BIGINT) AS is_active, b.channel_config_id, \
                    COALESCE(b.source_type, 'channel') AS source_type, \
                    COALESCE(b.volc_ak, '') AS volc_ak, \
                    COALESCE(b.volc_sk, '') AS volc_sk, \
                    COALESCE(b.volc_project_name, 'default') AS volc_project_name, \
                    COALESCE(b.volc_region, 'cn-beijing') AS volc_region, \
                    c.base_url, c.api_key, c.status as config_status \
             FROM upstream_asset_bindings b \
             LEFT JOIN channel_configs c ON c.id = b.channel_config_id \
             WHERE b.rid = ?",
        ))
        .bind(&rid)
        .fetch_optional(&state.db.pool)
        .await?;

        let row = match row {
            Some(r) => r,
            None => {
                return Err(AppError::NotFound(format!(
                    "找不到指定的素材上游渠道 [rid: {}]",
                    rid
                )))
            }
        };

        if row.is_active != 1 {
            return Err(AppError::BadRequest(format!(
                "上游素材渠道[{}]已被停用",
                row.name
            )));
        }

        let cred = uac::ResolvedBindingCred::resolve(uac::RawBindingCred {
            binding_id: row.id,
            source_type: &row.source_type,
            asset_base_path: &row.asset_base_path,
            asset_protocol: row.asset_protocol.as_deref().unwrap_or(""),
            config_json: &row.config_json,
            volc_ak: &row.volc_ak,
            volc_sk: &row.volc_sk,
            volc_project_name: &row.volc_project_name,
            volc_region: &row.volc_region,
            channel_config_id: row.channel_config_id,
            base_url: row.base_url.as_deref(),
            api_key: row.api_key.as_deref(),
            config_status: row.config_status,
        })
        .map_err(AppError::BadRequest)?;

        let mut group_id = row.group_id.unwrap_or_default();
        let plugin_ns = uac::binding_ns(row.id);
        let protocol = cred.protocol.as_str();
        let call_ctx = cred.as_call_ctx(&state.http_client, &state.db, &token.user_id, &plugin_ns);

        // 4. 非 Action 协议（Portrait REST / 腾讯云 VOD 等）统一转接适配
        if !uac::is_action_passthrough(protocol) {
            if action != "CreateAsset" {
                return Err(AppError::BadRequest(format!("当前协议[{protocol}]仅支持 CreateAsset 动作")));
            }
            let url_val = body
                .get("URL")
                .or_else(|| body.get("url"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if url_val.is_empty() {
                return Err(AppError::BadRequest("缺少必需参数 URL".into()));
            }
            if !crate::services::http_client::is_safe_outbound_url(url_val).await {
                return Err(AppError::BadRequest("素材 URL 地址受限，请提供合法公网 HTTP/HTTPS 链接".into()));
            }

            let explicit_type = body
                .get("AssetType")
                .or_else(|| body.get("asset_type"))
                .and_then(|v| v.as_str());
            let asset_type = resolve_asset_type(explicit_type, url_val);

            let body_gid = body
                .get("GroupId")
                .or_else(|| body.get("group_id"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(custom_gid) = body_gid.filter(|g| *g != group_id.trim()) {
                ensure_ark_owned(&state, "group", custom_gid, &token.user_id, &plugin_ns).await?;
            }
            let existing_gid = body_gid.or(if group_id.trim().is_empty() { None } else { Some(&group_id) });

            let gid = uac::ensure_binding_group_id(
                &state,
                &call_ctx,
                row.id,
                protocol,
                existing_gid,
            )
            .await
            .map_err(AppError::BadRequest)?;

            let (asset_id, _) = crate::relay::asset_convert::convert_url_via_binding(
                &state,
                &call_ctx,
                row.id,
                &gid,
                url_val,
                asset_type,
                protocol,
            )
            .await
            .map_err(|e| AppError::Internal(format!("素材转换失败: {e}")))?;

            let resp_json = serde_json::json!({
                "ResponseMetadata": {
                    "RequestId": uuid::Uuid::new_v4().to_string(),
                    "Action": "CreateAsset",
                    "Version": "2024-01-01",
                    "Service": "volcengine",
                    "Region": "cn-north-1"
                },
                "Result": {
                    "Id": asset_id,
                    "Status": "Active",
                    "GroupId": gid,
                    "AssetType": asset_type,
                    "URL": url_val
                },
                "Id": asset_id,
                "Status": "Active"
            });

            return Response::builder()
                .status(axum::http::StatusCode::OK)
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(resp_json.to_string()))
                .map_err(|e| AppError::Internal(e.to_string()));
        }

        // 5. 默认火山方舟 Action / 火山官方账号 / 百度云 / 筷子 AI / Seedance Open 协议透传
        if row.source_type == "volc_account" {
            if let Some(obj) = body.as_object_mut() {
                let proj = if row.volc_project_name.trim().is_empty() {
                    "default"
                } else {
                    row.volc_project_name.trim()
                };
                obj.insert("ProjectName".to_string(), serde_json::json!(proj));
            }
        }

        // 5.1 用户级素材与素材组归属隔离（防止共享渠道/组下跨用户遍历、篡改或误删他人素材及共享默认组）
        let caller = ArkCaller {
            state: &state,
            user_id: &token.user_id,
            plugin_ns: &plugin_ns,
        };
        let list_filter = match precheck_ark_asset_ownership(
            caller,
            action,
            version,
            &row.volc_region,
            Some(&group_id),
            &mut body,
        )
        .await?
        {
            Ok(f) => f,
            Err(short_resp) => return Ok(short_resp),
        };

        let mut auto_filled_gid = false;
        if action == "CreateAsset" {
            let body_group_id = body
                .get("GroupId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if body_group_id.is_empty() {
                if group_id.trim().is_empty() {
                    group_id = uac::ensure_upstream_group_id(&state, &call_ctx, row.id)
                        .await
                        .map_err(AppError::BadRequest)?;
                } else {
                    auto_filled_gid = true;
                }
                if let Some(obj) = body.as_object_mut() {
                    obj.insert(
                        "GroupId".to_string(),
                        serde_json::Value::String(group_id.clone()),
                    );
                }
            }
        }
        clamp_ark_request_name(action, &mut body);

        let (mut status_u16, mut text) =
            uac::send_action_raw_logged(&call_ctx, action, version, &body)
                .await
                .map_err(|e| AppError::Internal(format!("请求上游素材接口失败: {e}")))?;

        // 若因历史缓存的 GroupId 失效导致 CreateAsset 报错，自动重新获取 GroupId 并重试一次
        if action == "CreateAsset"
            && auto_filled_gid
            && (!(200..300).contains(&status_u16) || text.contains("\"Error\""))
            && uac::is_group_not_found_err(&text)
        {
            if let Ok(new_gid) =
                uac::ensure_upstream_group_id(&state, &call_ctx, row.id).await
            {
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("GroupId".to_string(), serde_json::Value::String(new_gid));
                }
                if let Ok((retry_status, retry_text)) =
                    uac::send_action_raw_logged(&call_ctx, action, version, &body).await
                {
                    status_u16 = retry_status;
                    text = retry_text;
                }
            }
        }

        let status_code = axum::http::StatusCode::from_u16(status_u16)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);

        if status_code.is_success() {
            if let Some(ref f) = list_filter {
                if let Ok(mut json_res) = serde_json::from_str::<serde_json::Value>(&text) {
                    filter_ark_list_result(&mut json_res, f);
                    if let Ok(filtered) = serde_json::to_string(&json_res) {
                        text = filtered;
                    }
                }
            } else if matches!(
                action,
                "CreateAsset" | "CreateAssetGroup" | "DeleteAsset" | "DeleteAssetGroup"
            ) {
                let parsed = matches!(action, "CreateAsset" | "CreateAssetGroup")
                    .then(|| serde_json::from_str::<serde_json::Value>(&text).ok())
                    .flatten();
                sync_ark_asset_mutation(caller, action, &body, parsed.as_ref(), true)
                .await;
            }
        }

        // 直接透传上游响应
        Response::builder()
            .status(status_code)
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(text))
            .map_err(|e| AppError::Internal(e.to_string()))
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = state;
        let _ = token;
        let _ = rid;
        let _ = params;
        let _ = body;
        Err(AppError::Forbidden("商业版插件未启用".into()))
    }
}

// ═══════════════════════════════════════════════════════════════
//  Volcengine: DELETE /api/v3/contents/generations/tasks/{task_id}
//  取消/删除火山方舟视频生成任务（用户级鉴权隔离）
// ═══════════════════════════════════════════════════════════════

/// 从日志 `upstream_url` 提取创建任务路径（兼容 OpenAI 路由转火山及筷子 AI `/ai-open-platform-api/...`、百度云 `/v3/aigc/seedance/...` 等前缀），缺省回退火山官方路径。
pub(crate) fn volc_tasks_path_from_upstream_url(upstream_url: &str) -> &str {
    let u = upstream_url
        .split('?')
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches('/');
    u.strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .and_then(|s| s.find('/').map(|i| &s[i..]))
        .filter(|p| p.contains("contents/generations/tasks"))
        .unwrap_or("/api/v3/contents/generations/tasks")
}

/// 火山方舟视频任务统一安全取消收口：
/// 1. 反解快返 (`plugin_tag.upstream_task`) 与级联阶段一 (`cascade.s1_task_id`) 真实上游 ID，未落盘真实 ID 或已进 S2 拒绝取消；
/// 2. 处于预扣冻结态时，DELETE 前强制先 GET 实时核查上游状态：已 `succeeded` 严禁删单与退款（交由轮询正常扣费结算），终态拒绝取消；
/// 3. 严格要求 DELETE 返回 2xx 成功状态码（移除 `404` 误退费逻辑），确认上游真正取消后才执行原子退费。
pub(crate) async fn cancel_volcengine_video_by_log_id(
    state: &Arc<AppState>,
    log_id: i64,
    require_frozen: bool,
    actor_id: &str,
) -> AppResult<bool> {
    type VolcCancelRow = (
        String,
        String,
        i64,
        Option<String>,
        String,
        String,
        Option<i64>,
        f64,
        f64,
        Option<i64>,
        i64,
        String,
        i64,
        String,
        Option<i64>,
        String,
    );
    let row: Option<VolcCancelRow> = sqlx::query_as(&state.db.format_query(
        "SELECT user_id, COALESCE(task_id, ''), channel_id, billing_detail, COALESCE(endpoint, ''), \
                COALESCE(upstream_url, ''), channel_config_id, cost, pre_deduct_gift, token_id, \
                COALESCE(team_id, 0), COALESCE(plugin_tag, ''), COALESCE(is_completed, 0), \
                COALESCE(hosting_mode, ''), hosting_account_id, COALESCE(action_type, '视频') \
         FROM logs WHERE id = ?",
    ))
    .bind(log_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((
        user_id,
        client_task_id,
        channel_id,
        billing_detail,
        endpoint,
        upstream_url,
        log_cfg_id,
        pre_deduction,
        pre_deduct_gift,
        token_id_opt,
        team_id,
        plugin_tag,
        is_completed,
        hosting_mode,
        hosting_account_id,
        action_type,
    )) = row
    else {
        return Err(AppError::NotFound("任务不存在".to_string()));
    };

    if !endpoint.contains("contents/generations") && !upstream_url.contains("contents/generations")
    {
        return Err(AppError::BadRequest(
            "此任务不支持取消操作，仅火山方舟异步任务可取消".to_string(),
        ));
    }

    let is_frozen = is_completed == 0
        && billing_detail
            .as_deref()
            .is_some_and(|d| d.contains("冻结"));
    if require_frozen && !is_frozen {
        return Err(AppError::BadRequest(
            "任务已完成或已取消，无法再次操作".to_string(),
        ));
    }

    let tag_val: Option<serde_json::Value> = serde_json::from_str(&plugin_tag).ok();
    if is_frozen
        && tag_val
            .as_ref()
            .and_then(|v| v.pointer("/cascade/s2_task_id"))
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty())
    {
        return Err(AppError::BadRequest(
            "任务已进入画质增强阶段，无法取消".to_string(),
        ));
    }

    let real_task_id = tag_val
        .as_ref()
        .and_then(|v| {
            v.pointer("/cascade/s1_task_id")
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    v.get("upstream_task")
                        .and_then(|x| x.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
        })
        .map(str::to_string)
        .unwrap_or_else(|| {
            if super::forward::tag_is_video_accept(&plugin_tag) {
                String::new()
            } else {
                client_task_id.trim().to_string()
            }
        });

    if real_task_id.is_empty() {
        return Err(AppError::BadRequest(
            "任务正在提交至上游，请稍后再试".to_string(),
        ));
    }
    if real_task_id.contains(['/', '\\', '?', '#']) || real_task_id.contains("..") {
        return Err(AppError::BadRequest("非法的上游任务ID".to_string()));
    }

    #[cfg(feature = "commercial_plugins")]
    let merchant_checked = is_frozen && crate::api::task_logs::merchant_task_evidence(state, log_id).await?;
    #[cfg(feature = "commercial_plugins")]
    if merchant_checked && super::cascade::merchant_cascade_refund_requires_review(&plugin_tag, 200) {
        // The merchant refund transaction needs stage-specific evidence.
        // Do not send DELETE when the generic cancellation receipt cannot close it.
        return Err(AppError::Conflict("商户级联任务须按阶段核对，不能通过通用取消入口关闭".into()));
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let merchant_checked = false;
    // Hold the same cross-instance lane from pre-cancel query through durable
    // cancel claim/receipt creation. Poll dispatch uses its nonblocking peer.
    #[cfg(feature = "commercial_plugins")]
    let _merchant_cancel_lane = if merchant_checked {
        let mut guard = state.db.pool.begin().await?;
        let available: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended('merchant_cancel_lane:' || $1::bigint::text, 0))")
            .bind(log_id).fetch_one(&mut *guard).await?;
        if !available { return Err(AppError::Conflict("任务查询或取消正在执行，请稍后重试".into())); }
        Some(guard)
    } else { None };

    #[cfg(feature = "commercial_plugins")]
    if merchant_checked {
        let receipt: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id = $1)")
            .bind(log_id).fetch_one(&state.db.pool).await?;
        if receipt {
            crate::api::task_logs::cancel_merchant_volc_task(state, crate::api::task_logs::MerchantVolcCancel {
                log_id, user_id: &user_id, task_id: &client_task_id, channel_id,
                channel_config_id: log_cfg_id, token_id: token_id_opt, cost: pre_deduction,
                gift: pre_deduct_gift, actor_id, upstream_task_id: &real_task_id, upstream_url: &upstream_url, plugin_tag: &plugin_tag, target: None,
            }).await?;
            return Ok(true);
        }
        let unresolved: Option<uuid::Uuid> = sqlx::query_scalar("SELECT claim_token FROM mc_volc_cancel_claims WHERE log_id = $1")
            .bind(log_id).fetch_optional(&state.db.pool).await?;
        if let Some(claim) = unresolved {
            // Re-observe the frozen account only: never retry DELETE or use
            // current channel credentials for an old task with the same ID.
            let (frozen_url, frozen_key) = super::task::frozen_cancel_target(
                state, claim, log_id, &user_id, channel_id, log_cfg_id, &real_task_id,
            ).await?;
            let response = state.http_client.get(&frozen_url).bearer_auth(&frozen_key)
                .timeout(std::time::Duration::from_secs(10)).send().await
                .map_err(|_| AppError::Conflict("取消核对查询失败，保留领取".into()))?;
            if !response.status().is_success() {
                return Err(AppError::Conflict("取消核对未返回可信任务原文，保留领取".into()));
            }
            let body = response.text().await.map_err(|_| AppError::Conflict("取消核对原文读取失败，保留领取".into()))?;
            super::task::recover_cancel_terminal(state, log_id, claim, &real_task_id, &frozen_url, body).await?;
            drop(_merchant_cancel_lane);
            let settled = super::task::sync_single_task(state, log_id, false).await
                .map_err(|_| AppError::Conflict("取消核对终态已持久保存，结算待重试".into()))?;
            return if settled == "失败已退费" { Ok(true) }
                else { Err(AppError::Conflict("任务已成功，已恢复正常结算，无法取消".into())) };
        }
    }

    #[cfg(feature = "commercial_plugins")]
    let original_channel = if merchant_checked {
        let log = sqlx::query_as::<_, super::task::TaskRelayLogRow>(&super::task::format_task_relay_sql(state, "id = ?"))
            .bind(log_id).fetch_one(&state.db.pool).await?;
        if let Some(original) = super::task::load_accepted_poll_route(state, &log).await
            .map_err(|_| AppError::Conflict("原任务查询凭证待核对".into()))?
        {
            if original.upstream_task_id != real_task_id || original.resolved.target_type != "volcengine"
                || original.resolved.auth_type != "bearer" || original.channel.id != channel_id
            {
                return Err(AppError::Conflict("原取消目标无法验证".into()));
            }
            Some(original.channel)
        } else { None }
    } else { None };
    #[cfg(not(feature = "commercial_plugins"))]
    let original_channel = None;
    let channel = if let Some(channel) = original_channel {
        channel
    } else {
        super::task::hydrate_channel_from_log(state, channel_id, log_cfg_id, &hosting_mode, hosting_account_id, "", None)
            .await.ok_or_else(|| AppError::BadRequest("任务对应的渠道不存在或已被删除".to_string()))?
    };

    // 构建上游查询/取消路径（从 upstream_url 还原真实上游创建路径前缀，兼容筷子 AI / 百度云等非标前缀）
    let task_rel_path = format!(
        "{}/{}",
        volc_tasks_path_from_upstream_url(&upstream_url),
        real_task_id
    );
    let auth_header = format!("Bearer {}", channel.api_key);
    let send_task = |method: reqwest::Method, secs: u64| {
        let channel = &channel;
        let path = &task_rel_path;
        let auth = &auth_header;
        super::domain_pool::send_channel(channel, true, move |b| {
            super::outbound_request(channel, method.clone(), &join_url(b, path))
                .header("Authorization", auth)
                .timeout(std::time::Duration::from_secs(secs))
        })
    };

    #[cfg(feature = "commercial_plugins")]
    if merchant_checked {
        if !super::task::registered_cancel_check(
            state, log_id, &channel,
            volc_tasks_path_from_upstream_url(&upstream_url), &real_task_id,
        ).await? {
            drop(_merchant_cancel_lane);
            let _ = super::task::sync_single_task(state, log_id, false).await;
            return Err(AppError::Conflict("上游任务已处于终态，请刷新结算状态".into()));
        }
    }
    // 冻结态下先 GET 核验上游实时状态：防止已完成任务被 DELETE 删记录后 204 误退费
    if is_frozen && !merchant_checked {
        let get_resp = send_task(reqwest::Method::GET, 10)
            .await
            .map_err(|e| sanitized_upstream_err(&format!("查询上游任务状态失败: {e}")))?
            .1;

        if !get_resp.status().is_success() {
            let st = get_resp.status().as_u16();
            return Err(AppError::UpstreamError(format!(
                "无法确认上游任务状态 (HTTP {})，暂不可取消",
                st
            )));
        }

        let get_body = get_resp.text().await.unwrap_or_default();
        let up_status = serde_json::from_str::<serde_json::Value>(&get_body)
            .ok()
            .and_then(|v| {
                v.get("status")
                    .or_else(|| v.pointer("/data/status"))
                    .and_then(|s| s.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
            })
            .unwrap_or_default();

        if matches!(up_status.as_str(), "succeeded" | "completed" | "success") {
            let state_bg = Arc::clone(state);
            tokio::spawn(async move {
                let _ = super::task::sync_single_task(&state_bg, log_id, false).await;
            });
            return Err(AppError::BadRequest(
                "任务已生成完成，无法取消".to_string(),
            ));
        }
        if matches!(up_status.as_str(), "failed" | "canceled" | "cancelled") {
            return Err(AppError::BadRequest(
                "上游任务已处于终态，请等待系统自动结算".to_string(),
            ));
        }
        // 仅支持取消尚未开始渲染的排队态任务（兼容火山 queued 及筷子/百度等兼容渠道 pending/submitted）；running 状态强发 DELETE 易引发免单退费
        if !matches!(up_status.as_str(), "queued" | "pending" | "submitted") {
            if matches!(up_status.as_str(), "running" | "processing" | "in_progress") {
                return Err(AppError::BadRequest(
                    "任务已开始生成，无法取消".to_string(),
                ));
            }
            return Err(AppError::UpstreamError(
                "无法识别上游任务状态，暂不可取消".to_string(),
            ));
        }
    }

    #[cfg(feature = "commercial_plugins")]
    if crate::api::task_logs::merchant_task_evidence(state, log_id).await? {
        if !is_frozen { return Err(AppError::Conflict("商户任务冻结状态无法确认，请核对".into())); }
        let url = join_url(&channel.base_url, &task_rel_path);
        crate::api::task_logs::cancel_merchant_volc_task(state, crate::api::task_logs::MerchantVolcCancel {
            log_id, user_id: &user_id, task_id: &client_task_id, channel_id,
            channel_config_id: log_cfg_id, token_id: token_id_opt, cost: pre_deduction,
            gift: pre_deduct_gift, actor_id, upstream_task_id: &real_task_id, upstream_url: &upstream_url, plugin_tag: &plugin_tag, target: Some((&url, channel.api_key.as_str())),
        }).await?;
        return Ok(true);
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = actor_id;
    let (hit_base, resp) = send_task(reqwest::Method::DELETE, 15)
        .await
        .map_err(|e| sanitized_upstream_err(&format!("请求上游失败: {e}")))?;

    crate::relay_debug!(
        "[Volcengine Cancel] 用户ID={} 客户端ID={} 上游ID={} URL={}",
        user_id,
        client_task_id,
        real_task_id,
        join_url(&hit_base, &task_rel_path)
    );

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        crate::relay_debug!(
            "[Volcengine Cancel] 上游返回错误 状态码={} 响应体={}",
            status,
            err_body
        );
        let detail = serde_json::from_str::<serde_json::Value>(&err_body)
            .ok()
            .and_then(|v| {
                v.pointer("/error/message")
                    .or(v.get("message"))
                    .and_then(|m| m.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| format!("上游返回错误状态码: {}", status));
        return Err(sanitized_upstream_err(&detail));
    }

    if is_frozen {
        const CANCEL_MSG: &str = "Task cancelled";
        // DELETE 成功后补调一次上游 GET 获取真实取消终态体（如火山 {"status":"cancelled"}）；
        // 兼容物理删单(404)/超时/主从延迟仍返回 queued 等情况：绝不回滚取消，降级写入标准 499 终态体。
        let mut terminal_body = match send_task(reqwest::Method::GET, 5).await {
            Ok((_, r)) if r.status().is_success() => {
                let body = r.text().await.unwrap_or_default();
                serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .filter(super::response_formatter::is_failed_task_status)
                    .map(|_| body)
            }
            _ => None,
        }
        .unwrap_or_else(|| {
            super::response_formatter::format_async_task_failed(
                super::task::category_to_entry_path(&action_type, &endpoint),
                &action_type,
                &client_task_id,
                CANCEL_MSG,
                Some(499),
            )
        });
        if !client_task_id.is_empty() && real_task_id != client_task_id {
            super::response_formatter::force_json_task_id(&mut terminal_body, &client_task_id);
        }
        // 须先于 execute_refund_tx 落库（persist_terminal_failure 带 is_completed = 0 守卫）
        super::task::persist_terminal_failure(state, log_id, CANCEL_MSG, &terminal_body).await;

        let failure_meta = super::task::SettleFailureMeta {
            cost: pre_deduction,
            pre_deduct_gift,
            user_id: &user_id,
            token_id: token_id_opt,
            channel_id: Some(channel_id),
            channel_config_id: log_cfg_id,
            task_identity: None,
            team_id,
        };
        if !super::task::execute_refund_tx(
            state,
            log_id,
            &failure_meta,
            "用户主动取消任务，预扣费已退回",
            499,
            Some(CANCEL_MSG),
        )
        .await {
            return Err(AppError::Conflict("退款未完成，请刷新任务状态后重试".into()));
        }
        crate::relay_debug!(
            "[Volcengine Cancel] 预扣费已退还 日志ID={} 退款金额={:.6}",
            log_id,
            pre_deduction
        );
        Ok(true)
    } else {
        let _ = sqlx::query(&state.db.format_query(
            "UPDATE logs SET error_message = '用户已删除此任务记录' WHERE id = ?",
        ))
        .bind(log_id)
        .execute(&state.db.pool)
        .await;
        Ok(false)
    }
}

/// DELETE /api/v3/contents/generations/tasks/{task_id}
/// 通过 api_key_middleware 鉴权后，校验 task_id 归属当前用户，转发 DELETE 到上游火山方舟。
/// 若任务处于冻结状态（pending），成功取消后自动退还预扣费。
pub async fn volcengine_task_cancel(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Path(task_id): Path<String>,
) -> AppResult<Response> {
    let log_id = crate::relay::task::find_owned_task_log_id(&state.db, &task_id, &token).await?;

    cancel_volcengine_video_by_log_id(&state, log_id, false, &token.user_id).await?;

    Ok(Response::builder()
        .status(200)
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(
            serde_json::json!({"message": "任务已取消"}).to_string(),
        ))
        .unwrap())
}

// ═══════════════════════════════════════════════════════════════
//  Volcengine: GET /api/v3/contents/generations/tasks
//  查询火山方舟视频任务列表（用户级鉴权隔离）
// ═══════════════════════════════════════════════════════════════

/// 脱敏未完成本地计费结算（`is_completed == 0`）的火山列表项，防止通过列表接口绕过单任务结算提取成片 URL 或泄露级联 S1 半成品
pub(crate) fn sanitize_volcengine_task_list_response(
    val: &mut serde_json::Value,
    settled_map: &HashMap<String, bool>,
    total_tasks: usize,
    page_num: usize,
    page_size: usize,
) {
    let Some(obj) = val.as_object_mut() else {
        return;
    };
    obj.insert("total".into(), total_tasks.into());
    obj.insert("page_num".into(), page_num.into());
    obj.insert("page_size".into(), page_size.into());

    let Some(items) = obj.get_mut("items").and_then(|v| v.as_array_mut()) else {
        return;
    };
    for item in items {
        let Some(item_obj) = item.as_object_mut() else {
            continue;
        };
        item_obj.remove("official_task_id");
        item_obj.remove("vendor_task_id");
        let is_settled = item_obj
            .get("id")
            .and_then(|v| v.as_str())
            .and_then(|id| settled_map.get(id))
            .copied()
            .unwrap_or(false);
        if !is_settled {
            item_obj.remove("content");
            item_obj.remove("video_url");
            item_obj.remove("file_url");
            if item_obj
                .get("status")
                .and_then(|v| v.as_str())
                .is_some_and(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "succeeded" | "completed" | "success"
                    )
                })
            {
                item_obj.insert("status".into(), "running".into());
            }
        }
    }
}

/// GET /api/v3/contents/generations/tasks
/// 从 logs 表查出当前用户近 7 天的火山视频 task_id，按客户端入参切片后传给上游，杜绝 URL 超长 (414)。
pub async fn volcengine_task_list(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Query(params): Query<HashMap<String, String>>,
) -> AppResult<Response> {
    let (bal, credit): (f64, f64) = sqlx::query_as(&state.db.format_query(
        "SELECT COALESCE(balance, 0.0), COALESCE(credit_limit, 0.0) FROM users WHERE id = ?",
    ))
    .bind(&token.user_id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or(AppError::Unauthorized)?;
    if crate::money::is_cash_in_arrears(bal, credit) {
        return Err(AppError::PaymentRequired(
            "账户已欠费，请先充值补齐欠款后再发起调用".to_string(),
        ));
    }

    let page_num = params.get("page_num").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
    let page_size = params.get("page_size").and_then(|v| v.parse().ok()).unwrap_or(20).clamp(1, 30);

    // 1. 查出当前令牌（或创作中心同账号空间）近 7 天火山视频任务 ID 及其本地结算完成态
    let isolated_tid = token.isolated_task_token_id();
    let token_clause = if isolated_tid.is_some() { " AND token_id = ?" } else { "" };
    let list_sql = state.db.format_query(&format!(
        "SELECT task_id, MAX(COALESCE(is_completed, 0))::BIGINT FROM logs \
         WHERE user_id = ?{token_clause} AND task_id IS NOT NULL AND task_id != '' \
         AND action_type IN ('视频', '3D') AND upstream_url LIKE '%contents/generations%' \
         AND created_at > CURRENT_TIMESTAMP - INTERVAL '7 days' \
         GROUP BY task_id ORDER BY task_id DESC LIMIT 500"
    ));
    let mut list_q = sqlx::query_as(&list_sql).bind(&token.user_id);
    if let Some(tid) = isolated_tid {
        list_q = list_q.bind(tid);
    }
    let task_rows: Vec<(String, i64)> = list_q.fetch_all(&state.db.pool).await?;

    let total_tasks = task_rows.len();
    let start_idx = (page_num - 1) * page_size;

    // 2. 本地快速短路：任务为空或页码越界直接返回空列表，免打上游
    if task_rows.is_empty() || start_idx >= total_tasks {
        return Ok(Response::builder()
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(
                serde_json::json!({
                    "items": [],
                    "total": total_tasks,
                    "page_num": page_num,
                    "page_size": page_size
                }).to_string()
            ))
            .unwrap());
    }

    let paged_rows = &task_rows[start_idx..(start_idx + page_size).min(total_tasks)];
    let settled_map: HashMap<String, bool> = paged_rows
        .iter()
        .map(|(tid, done)| (tid.clone(), *done == 1))
        .collect();

    // 3. 按最新任务 ID 走 (task_id, id DESC) 覆盖索引点查还原渠道及创建路径前缀，避免二次扫近 7 天 logs 表
    let ch_row: Option<(i64, Option<i64>, String, String, Option<i64>)> =
        sqlx::query_as(&state.db.format_query(
            "SELECT channel_id, channel_config_id, COALESCE(upstream_url, ''), \
                    COALESCE(hosting_mode, ''), hosting_account_id \
             FROM logs \
             WHERE task_id = ? AND user_id = ? \
             ORDER BY id DESC LIMIT 1",
        ))
        .bind(&task_rows[0].0)
        .bind(&token.user_id)
        .fetch_optional(&state.db.pool)
        .await?;

    let Some((cid, log_cfg_id, upstream_url, h_mode, h_acc)) = ch_row else {
        return Err(AppError::BadRequest("未找到可用的任务渠道".to_string()));
    };
    let Some(channel) =
        super::task::hydrate_channel_from_log(&state, cid, log_cfg_id, &h_mode, h_acc, "", None)
            .await
    else {
        return Err(AppError::BadRequest("渠道不存在或已被删除".to_string()));
    };

    // 4. 构建上游 URL：排除分页入参避免上游二次分页，固定 page_num=1 全量拉取当前切片
    let mut query_parts = Vec::with_capacity(params.len() + paged_rows.len() + 2);
    for (k, v) in &params {
        if k != "filter.task_ids" && k != "page_num" && k != "page_size" {
            query_parts.push(format!("{}={}", k, urlencoding::encode(v)));
        }
    }
    query_parts.push("page_num=1".to_string());
    query_parts.push(format!("page_size={}", paged_rows.len()));
    for (tid, _) in paged_rows {
        query_parts.push(format!("filter.task_ids={}", tid));
    }

    let tasks_rel_path = volc_tasks_path_from_upstream_url(&upstream_url);
    let query_str = query_parts.join("&");

    // 5. 转发请求（多域名预设自动容灾切域）
    let (hit_base, resp) = super::domain_pool::send_channel(&channel, true, |b| {
        let req_url = format!("{}?{}", join_url(b, tasks_rel_path), query_str);
        super::outbound_request(&channel, reqwest::Method::GET, &req_url)
            .header("Authorization", format!("Bearer {}", channel.api_key))
            .timeout(std::time::Duration::from_secs(15))
    })
    .await
    .map_err(|e| sanitized_upstream_err(&format!("请求上游失败: {e}")))?;

    crate::relay_debug!(
        "[Volcengine TaskList] 用户ID={} 任务总数={} 当前页={} 切片数={} URL长度={}",
        token.user_id,
        total_tasks,
        page_num,
        paged_rows.len(),
        join_url(&hit_base, tasks_rel_path).len() + 1 + query_str.len()
    );

    let upstream_hdrs = resp.headers().clone();
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(proxy::upstream_fail(
            status,
            &err_body,
            Some(upstream_hdrs),
            "/api/v3/contents/generations/tasks",
        ));
    }

    // 6. 修正响应总数、分页元数据并脱敏未完成本地结算的任务成片链接
    let mut body = resp.bytes().await.unwrap_or_default();
    if let Ok(mut val) = serde_json::from_slice::<serde_json::Value>(&body) {
        sanitize_volcengine_task_list_response(
            &mut val,
            &settled_map,
            total_tasks,
            page_num,
            page_size,
        );
        if let Ok(b) = serde_json::to_vec(&val) {
            body = b.into();
        }
    }

    let log_id = upstream_headers::resolve_request_log_id(Some("任务"));
    Ok(upstream_headers::with_request_id(
        upstream_headers::json_with_upstream_headers(&upstream_hdrs, body),
        &log_id,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_ASSET_GATE_TEST_URL"]
    async fn merchant_asset_gate_rechecks_database_owner_on_both_routes() {
        let url = std::env::var("MERCHANT_ASSET_GATE_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_asset_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role, merchant_id, balance) VALUES ('asset-admin', '911001', 'asset_admin', 'admin@asset.test', 'unused', 'admin', 0, 10), ('asset-user', '911002', 'asset_user', 'user@asset.test', 'unused', 'user', 7, 10), ('asset-merchant-admin', '911003', 'asset_merchant_admin', 'merchant@asset.test', 'unused', 'admin', 7, 10), ('asset-direct', '911004', 'asset_direct', 'direct@asset.test', 'unused', 'user', 0, 10)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('asset-admin', 'asset-gate-test-admin', now()), ('asset-user', 'asset-gate-test-user', now()), ('asset-merchant-admin', 'asset-gate-test-merchant-admin', now())").execute(&pool).await.unwrap();
        let state = Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let mut admin_token = crate::relay::proxy::tests::sample_quota_token(1, -1.0, 0.0);
        admin_token.user_id = "asset-admin".into();
        let mut direct_token = admin_token.clone();
        direct_token.user_id = "asset-direct".into();
        assert_eq!(verify_asset_plugin_access(&state, &admin_token, "asset_manager", "asset", "asset").await.unwrap(), "admin");
        assert!(matches!(verify_asset_plugin_access(&state, &direct_token, "test_missing_plugin", "asset", "asset").await, Err(AppError::Forbidden(message)) if message == "asset未安装或未启用"));
        let mut merchant_token = admin_token.clone();
        merchant_token.user_id = "asset-user".into();
        sqlx::query("UPDATE plugins SET is_enabled = 1, allowed_levels = 'all' WHERE name IN ('asset_manager','upstream_asset_relay')").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO plugin_configs (plugin_name,config_key,config_value) VALUES ('asset_manager','api_enabled','true'), ('upstream_asset_relay','api_enabled','true') ON CONFLICT (plugin_name,config_key) DO UPDATE SET config_value = EXCLUDED.config_value").execute(&pool).await.unwrap();
        let wallet_before: (f64,f64,i64) = sqlx::query_as("SELECT balance,gift_balance,(SELECT COUNT(*) FROM logs WHERE user_id='asset-user') FROM users WHERE id='asset-user'").fetch_one(&pool).await.unwrap();
        for plugin in ["asset_manager", "upstream_asset_relay"] {
            crate::api::plugins::invalidate_plugin_configs_cache(plugin);
            assert_eq!(verify_asset_plugin_access(&state, &merchant_token, plugin, "asset", "asset").await.unwrap(), "user");
        }
        let wallet_after: (f64,f64,i64) = sqlx::query_as("SELECT balance,gift_balance,(SELECT COUNT(*) FROM logs WHERE user_id='asset-user') FROM users WHERE id='asset-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(wallet_after,wallet_before);
        sqlx::query("UPDATE plugins SET is_enabled = 0 WHERE name IN ('asset_manager','upstream_asset_relay')").execute(&pool).await.unwrap();
        let app = axum::Router::new().route("/api", axum::routing::post(ark_asset_proxy))
            .route("/plugin/{rid}/assets", axum::routing::post(upstream_asset_proxy))
            .route("/v1beta/models/{model_action}", axum::routing::post(gemini_native_relay))
            .route("/v1beta/interactions", axum::routing::post(gemini_interactions_relay))
            .route("/api/v1/services/aigc/multimodal-generation/generation", axum::routing::post(dashscope_multimodal_generation))
            .route("/mcp", axum::routing::post(crate::api::plugins::mcp_service::mcp_post))
            .layer(axum::middleware::from_fn_with_state(state.clone(), crate::middleware::api_key_middleware)).with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for (key, admin) in [("asset-gate-test-user", false), ("asset-gate-test-merchant-admin", true)] {
            let response = client.post(format!("{base}/api?Action=CreateAsset")).bearer_auth(key).json(&serde_json::json!({})).send().await.unwrap();
            assert_eq!(response.status(), if admin { reqwest::StatusCode::BAD_REQUEST } else { reqwest::StatusCode::FORBIDDEN });
            let payload: serde_json::Value = response.json().await.unwrap();
            assert_eq!(payload["error"]["type"], "api_error");
            assert_eq!(payload["error"]["message"], if admin { "系统未配置素材管理凭证(asset_manager)" } else { "素材资产管理插件(asset_manager)未安装或未启用" });
            let response = client.post(format!("{base}/plugin/12345/assets?Action=CreateAsset")).bearer_auth(key).json(&serde_json::json!({})).send().await.unwrap();
            assert_eq!(response.status(), if admin { reqwest::StatusCode::NOT_FOUND } else { reqwest::StatusCode::FORBIDDEN });
            let payload: serde_json::Value = response.json().await.unwrap();
            assert_eq!(payload["error"]["type"], "api_error");
            assert_eq!(payload["error"]["message"], if admin { "找不到指定的素材上游渠道 [rid: 12345]" } else { "火山视频转素材ID插件未安装或未启用" });
        }
        let limited_token: i64 = sqlx::query_scalar("UPDATE api_tokens SET quota_limit = 1, quota_used = 1 WHERE token_key = 'asset-gate-test-user' RETURNING id").fetch_one(&pool).await.unwrap();
        crate::relay::relay_settings::invalidate_api_token_key("asset-gate-test-user");
        state.quota_memory.invalidate_token(limited_token);
        let response = client.post(format!("{base}/api?Action=CreateAsset")).bearer_auth("asset-gate-test-user").json(&serde_json::json!({})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        assert_eq!(response.json::<serde_json::Value>().await.unwrap()["error"]["message"], "总额度已耗尽");
        sqlx::query("UPDATE api_tokens SET quota_used = 0 WHERE id = $1").bind(limited_token).execute(&pool).await.unwrap();
        crate::relay::relay_settings::invalidate_api_token_key("asset-gate-test-user");
        state.quota_memory.invalidate_token(limited_token);
        for (path, message) in [("/api?Action=CreateAsset", "素材资产管理插件(asset_manager)未安装或未启用"), ("/plugin/12345/assets?Action=CreateAsset", "火山视频转素材ID插件未安装或未启用")] {
            let response = client.post(format!("{base}{path}")).bearer_auth("asset-gate-test-user").json(&serde_json::json!({})).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
            assert_eq!(response.json::<serde_json::Value>().await.unwrap()["error"]["message"], message);
        }
        sqlx::query("INSERT INTO logs (user_id, merchant_id, task_id, model, status_code, is_completed, cost, pre_deduct_gift, billing_detail) VALUES ('asset-user', 7, 'mcp-own-task', 'test-model', 0, 0, 2, 0.5, '预扣冻结'), ('asset-direct', 0, 'mcp-other-task', 'test-model', 0, 0, 2, 0.5, '预扣冻结')").execute(&pool).await.unwrap();
        let tasks_before: Vec<(String, i64, f64, f64)> = sqlx::query_as("SELECT task_id, status_code, cost, pre_deduct_gift FROM logs WHERE task_id IN ('mcp-own-task', 'mcp-other-task') ORDER BY task_id").fetch_all(&pool).await.unwrap();
        let native_before: (f64, f64, i64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT COUNT(*) FROM logs WHERE user_id = 'asset-user'), (SELECT COALESCE(MAX(id), 0) FROM logs WHERE user_id = 'asset-user') FROM users WHERE id = 'asset-user'").fetch_one(&pool).await.unwrap();
        for (path, body) in [
            ("/v1beta/models/test-model:generateContent", serde_json::json!({"contents":[{"parts":[{"text":"hello"}]}]})),
            ("/v1beta/models/test-model:generateContent", serde_json::json!({"generationConfig":{"imageConfig":{}},"contents":[{"parts":[{"text":"hello"}]}]})),
            ("/v1beta/interactions", serde_json::json!({"model":"test-model","input":"hello"})),
            ("/api/v1/services/aigc/multimodal-generation/generation", serde_json::json!({"model":"test-model","prompt":"hello"})),
        ] {
            let response = client.post(format!("{base}{path}")).bearer_auth("asset-gate-test-user").json(&body).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
            let error: serde_json::Value = response.json().await.unwrap();
            assert_eq!(error["error"]["type"], "api_error");
            assert_eq!(error["error"]["message"], "模型不存在: test-model");
        }
        // The normal model lookup failures write completed, zero-cost error logs.
        let native_logs: Vec<(String, i64, i64, f64, f64)> = sqlx::query_as("SELECT model, status_code, is_completed, cost, pre_deduct_gift FROM logs WHERE user_id = 'asset-user' AND id > $1 ORDER BY id").bind(native_before.3).fetch_all(&pool).await.unwrap();
        assert_eq!(native_logs, vec![("test-model".to_string(), 404, 1, 0.0, 0.0); 4]);
        let before: (f64, f64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT COUNT(*) FROM logs WHERE user_id = 'asset-user') FROM users WHERE id = 'asset-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(before, (native_before.0, native_before.1, native_before.2 + 4));
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'mcp_service'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO plugin_configs (plugin_name, config_key, config_value) VALUES ('mcp_service', 'allowed_model_ids', $1) ON CONFLICT (plugin_name, config_key) DO UPDATE SET config_value = EXCLUDED.config_value")
            .bind(r#"["mcp-chat","mcp-image","mcp-video","mcp-audio","mcp-embed"]"#).execute(&pool).await.unwrap();
        for (name, mid) in [("聊天", "mcp-chat"), ("图片", "mcp-image"), ("视频", "mcp-video"), ("音频", "mcp-audio"), ("向量", "mcp-embed")] {
            sqlx::query("INSERT INTO model_types (name) VALUES ($1) ON CONFLICT (name) DO NOTHING").bind(name).execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO models (mid, name, model_id, type_id, is_active, is_listed) SELECT $1, $1, $1, id, 1, 1 FROM model_types WHERE name = $2")
                .bind(mid).bind(name).execute(&pool).await.unwrap();
        }
        for (tool, args) in [
            ("chat", serde_json::json!({"model":"mcp-chat","prompt":"hello"})),
            ("generate_image", serde_json::json!({"model":"mcp-image","prompt":"hello"})),
            ("edit_image", serde_json::json!({"model":"mcp-image","prompt":"hello","image":"https://example.test/image.png"})),
            ("generate_video", serde_json::json!({"model":"mcp-video","prompt":"hello"})),
            ("generate_audio", serde_json::json!({"model":"mcp-audio","input":"hello"})),
            ("embed", serde_json::json!({"model":"mcp-embed","input":"hello"})),
        ] {
            let rpc = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":args}});
            let response = client.post(format!("{base}/mcp")).bearer_auth("asset-gate-test-user").json(&rpc).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK);
            let payload: serde_json::Value = response.json().await.unwrap();
            assert_eq!(payload["result"]["isError"], true, "{tool}: {payload}");
            assert_eq!(payload["result"]["content"][0]["type"], "text");
            assert_eq!(payload["result"]["content"][0]["text"], "当前账户或密钥无权调用该模型", "{tool}: {payload}");
        }
        for (tool, task, message) in [("get_task", "mcp-other-task", "任务不存在"), ("cancel_task", "mcp-other-task", "无权操作此任务或任务不存在"), ("cancel_task", "mcp-own-task", "此任务不支持取消操作")] {
            let rpc = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":{"task_id":task}}});
            let response = client.post(format!("{base}/mcp")).bearer_auth("asset-gate-test-user").json(&rpc).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK);
            let payload: serde_json::Value = response.json().await.unwrap();
            assert_eq!(payload["result"]["isError"], true, "{tool}: {payload}");
            assert!(payload.to_string().contains(message), "{tool}: {payload}");
        }
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('asset-direct', 'asset-direct-mcp-cancel', now())").execute(&pool).await.unwrap();
        let ambiguous: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, task_id, model, status_code, is_completed, cost, billing_detail, mc_quota_reservation_version) VALUES ('asset-direct', 0, 'mcp-ambiguous-task', 'test-model', 0, 0, 2, '预扣冻结', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (server_id, workflow_id, log_id, status) VALUES (NULL, 1, $1, 'queued') RETURNING id").bind(ambiguous).fetch_one(&pool).await.unwrap();
        let rpc = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"cancel_task","arguments":{"task_id":"mcp-ambiguous-task"}}});
        let response = client.post(format!("{base}/mcp")).bearer_auth("asset-direct-mcp-cancel").json(&rpc).send().await.unwrap();
        let payload: serde_json::Value = response.json().await.unwrap();
        assert_eq!(payload["result"]["isError"], true, "{payload}");
        let queue_status: String = sqlx::query_scalar("SELECT status FROM comfyui_request_queue WHERE id = $1").bind(queue).fetch_one(&pool).await.unwrap();
        assert_eq!(queue_status, "queued");
        let race_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, task_id, model, status_code, is_completed, cost, billing_detail) VALUES ('asset-direct', 0, 'mcp-race-task', 'test-model', 0, 0, 2, '预扣冻结') RETURNING id").fetch_one(&pool).await.unwrap();
        let race_queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (server_id, workflow_id, log_id, status) VALUES (NULL, 1, $1, 'queued') RETURNING id").bind(race_log).fetch_one(&pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("UPDATE logs SET mc_quota_reservation_version = 1 WHERE id = $1").bind(race_log).execute(&mut *writer).await.unwrap();
        let race_client = client.clone(); let race_url = format!("{base}/mcp");
        let mut pending = tokio::spawn(async move {
            race_client.post(race_url).bearer_auth("asset-direct-mcp-cancel").json(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"cancel_task","arguments":{"task_id":"mcp-race-task"}}})).send().await.unwrap().json::<serde_json::Value>().await.unwrap()
        });
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut pending).await.is_err());
        writer.commit().await.unwrap();
        let result = pending.await.unwrap();
        assert_eq!(result["result"]["isError"], true);
        let race_status: String = sqlx::query_scalar("SELECT status FROM comfyui_request_queue WHERE id = $1").bind(race_queue).fetch_one(&pool).await.unwrap();
        assert_eq!(race_status, "queued");
        let tasks_after: Vec<(String, i64, f64, f64)> = sqlx::query_as("SELECT task_id, status_code, cost, pre_deduct_gift FROM logs WHERE task_id IN ('mcp-own-task', 'mcp-other-task') ORDER BY task_id").fetch_all(&pool).await.unwrap();
        assert_eq!(tasks_before, tasks_after);
        let after: (f64, f64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT COUNT(*) FROM logs WHERE user_id = 'asset-user') FROM users WHERE id = 'asset-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(before, after);
        let response = client.post(format!("{base}/api?Action=CreateAsset")).bearer_auth("asset-gate-test-admin").json(&serde_json::json!({})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
        assert_eq!(response.json::<serde_json::Value>().await.unwrap()["error"]["message"], "系统未配置素材管理凭证(asset_manager)");
        sqlx::query("UPDATE users SET merchant_id = 7 WHERE id = 'asset-admin'").execute(&pool).await.unwrap();
        for (path, status, message) in [
            ("/api?Action=CreateAsset", reqwest::StatusCode::BAD_REQUEST, "系统未配置素材管理凭证(asset_manager)"),
            ("/plugin/12345/assets?Action=CreateAsset", reqwest::StatusCode::NOT_FOUND, "找不到指定的素材上游渠道 [rid: 12345]"),
        ] {
            let response = client.post(format!("{base}{path}")).bearer_auth("asset-gate-test-admin").json(&serde_json::json!({})).send().await.unwrap();
            assert_eq!(response.status(), status);
            assert_eq!(response.json::<serde_json::Value>().await.unwrap()["error"]["message"], message);
        }
        sqlx::query("UPDATE users SET merchant_id = -7 WHERE id = 'asset-admin'").execute(&pool).await.unwrap();
        assert!(matches!(verify_asset_plugin_access(&state, &admin_token, "asset_manager", "asset", "asset").await, Err(AppError::Forbidden(message)) if message == "商户归属无效"));
        for path in ["/api?Action=CreateAsset", "/plugin/12345/assets?Action=CreateAsset"] {
            let response = client.post(format!("{base}{path}")).bearer_auth("asset-gate-test-admin").json(&serde_json::json!({})).send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
            assert_eq!(response.json::<serde_json::Value>().await.unwrap()["error"]["message"], "商户归属无效");
        }
        crate::api::plugins::invalidate_plugin_configs_cache("asset_manager");
        crate::api::plugins::invalidate_plugin_configs_cache("upstream_asset_relay");
        for key in ["asset-gate-test-admin", "asset-gate-test-user", "asset-gate-test-merchant-admin"] { crate::relay::relay_settings::invalidate_api_token_key(key); }
        server.abort();
    }

    #[test]
    fn test_has_gemini_image_params() {
        // 1. 驼峰 imageConfig
        let camel = serde_json::json!({
            "generationConfig": {
                "imageConfig": { "aspectRatio": "16:9", "imageSize": "2K" }
            }
        });
        assert!(has_gemini_image_params(&camel));

        // 2. 下划线 image_config
        let snake = serde_json::json!({
            "generation_config": {
                "image_config": { "aspect_ratio": "16:9", "image_size": "2K" },
                "thinking_config": { "thinking_level": "MEDIUM" }
            }
        });
        assert!(has_gemini_image_params(&snake));

        // 3. OpenAI 兼容生图参数（带 prompt 且无 messages）
        let openai_img = serde_json::json!({
            "prompt": "Draw a cheeseburger",
            "size": "1024x1024"
        });
        assert!(has_gemini_image_params(&openai_img));

        // 4. OpenAI 兼容聊天参数（带 messages）不被误判为生图
        let openai_chat = serde_json::json!({
            "messages": [{"role": "user", "content": "hello"}]
        });
        assert!(!has_gemini_image_params(&openai_chat));

        // 5. 多模态对话（无 image_config，同时含 TEXT+IMAGE）不被误判
        let chat_multimodal = serde_json::json!({
            "contents": [{"parts": [{"text": "hello"}]}],
            "generation_config": {
                "response_modalities": ["TEXT", "IMAGE"]
            }
        });
        assert!(!has_gemini_image_params(&chat_multimodal));

        // 5b. 纯图片模态输出（仅 IMAGE 不含 TEXT，无 imageConfig）识别为生图请求
        let pure_image_camel = serde_json::json!({
            "contents": [{"parts": [{"text": "draw a cat"}]}],
            "generationConfig": {
                "responseModalities": ["IMAGE"]
            }
        });
        assert!(has_gemini_image_params(&pure_image_camel));

        // 6. 普通纯文本
        let chat_plain = serde_json::json!({
            "contents": [{"parts": [{"text": "hello"}]}]
        });
        assert!(!has_gemini_image_params(&chat_plain));
    }
    #[test]
    fn test_volcengine_task_list_slice_and_patch() {
        // 模拟 45 个火山视频任务 ID
        let task_ids: Vec<String> = (1..=45).map(|i| format!("cgt-{i:02}")).collect();
        let total_tasks = task_ids.len();

        // 1. 第 1 页测试 (每页 20 条，应取 1..=20)
        let page_num = 1;
        let page_size = 20;
        let start_idx = (page_num - 1) * page_size;
        let end_idx = (start_idx + page_size).min(total_tasks);
        let paged_1 = &task_ids[start_idx..end_idx];
        assert_eq!(paged_1.len(), 20);
        assert_eq!(paged_1[0], "cgt-01");
        assert_eq!(paged_1[19], "cgt-20");

        // 2. 第 2 页测试 (每页 20 条，应取 21..=40)
        let page_num = 2;
        let start_idx = (page_num - 1) * page_size;
        let end_idx = (start_idx + page_size).min(total_tasks);
        let paged_2 = &task_ids[start_idx..end_idx];
        assert_eq!(paged_2.len(), 20);
        assert_eq!(paged_2[0], "cgt-21");
        assert_eq!(paged_2[19], "cgt-40");

        // 3. 第 3 页尾页测试 (取 41..=45，共 5 条)
        let page_num = 3;
        let start_idx = (page_num - 1) * page_size;
        let end_idx = (start_idx + page_size).min(total_tasks);
        let paged_3 = &task_ids[start_idx..end_idx];
        assert_eq!(paged_3.len(), 5);
        assert_eq!(paged_3[0], "cgt-41");
        assert_eq!(paged_3[4], "cgt-45");

        // 4. 第 4 页越界测试 (应短路)
        let page_num = 4;
        let start_idx = (page_num - 1) * page_size;
        assert!(start_idx >= total_tasks);

        // 5. 验证上游响应总数、分页元数据修正及未结算任务成片 URL 脱敏防护
        let mut val = serde_json::json!({
            "items": [
                {
                    "id": "cgt-21",
                    "status": "succeeded",
                    "content": {"video_url": "https://cdn.example.com/settled.mp4"}
                },
                {
                    "id": "cgt-22",
                    "status": "succeeded",
                    "content": {"video_url": "https://cdn.example.com/unsettled-secret.mp4"}
                }
            ],
            "total": 20,
            "page_num": 1,
            "page_size": 20
        });
        let settled_map = HashMap::from([
            ("cgt-21".to_string(), true),
            ("cgt-22".to_string(), false),
        ]);
        sanitize_volcengine_task_list_response(&mut val, &settled_map, total_tasks, 2, 20);
        assert_eq!(val["total"], 45);
        assert_eq!(val["page_num"], 2);
        assert_eq!(val["page_size"], 20);
        assert_eq!(val["items"][0]["status"], "succeeded");
        assert_eq!(
            val["items"][0]["content"]["video_url"],
            "https://cdn.example.com/settled.mp4"
        );
        // 未完成本地计费结算的任务严禁在列表接口提前暴露 succeeded 与 video_url
        assert_eq!(val["items"][1]["status"], "running");
        assert!(val["items"][1].get("content").is_none());
    }

    #[test]
    fn test_volc_tasks_path_from_upstream_url() {
        assert_eq!(
            volc_tasks_path_from_upstream_url(
                "https://vendor.example.invalid/ai-open-platform-api/api/v3/contents/generations/tasks"
            ),
            "/ai-open-platform-api/api/v3/contents/generations/tasks"
        );
        assert_eq!(
            volc_tasks_path_from_upstream_url(
                "https://vod.bj.baidubce.com/v3/aigc/seedance/api/v3/contents/generations/tasks/"
            ),
            "/v3/aigc/seedance/api/v3/contents/generations/tasks"
        );
        assert_eq!(
            volc_tasks_path_from_upstream_url(
                "https://ark.cn-beijing.volces.com/api/v3/contents/generations/tasks"
            ),
            "/api/v3/contents/generations/tasks"
        );
        assert_eq!(
            volc_tasks_path_from_upstream_url(""),
            "/api/v3/contents/generations/tasks"
        );
    }

}



