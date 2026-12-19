/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 同源下载中转：CDN 无 CORS 时浏览器无法 fetch→blob 强制下载。

use axum::{
    body::Body,
    extract::{Extension, Query, State},
    http::{header, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::{
    auth,
    error::{AppError, AppResult},
    services::download_signer::{
        validate_download_url, DownloadSignMode, DownloadSignRequest, DownloadSignResponse,
    },
    AppState,
};

#[derive(Debug, Deserialize)]
pub(crate) struct DownloadFileQuery {
    pub(crate) url: String,
    pub(crate) filename: Option<String>,
    #[serde(default)]
    pub(crate) exp: Option<i64>,
    #[serde(default)]
    pub(crate) sig: Option<String>,
}

fn sanitize_filename(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let mut t = s.trim().to_string();
    if t.len() >= 5 && t.as_bytes()[t.len() - 5..].eq_ignore_ascii_case(b".jpeg") {
        t.replace_range(t.len() - 5.., ".jpg");
    }
    if t.is_empty() {
        "file.bin".into()
    } else {
        t.chars().take(120).collect()
    }
}

fn guess_content_type(filename: &str) -> &'static str {
    let (_, ext) = filename.rsplit_once('.').unwrap_or(("", ""));
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

fn content_disposition(filename: &str) -> String {
    let ascii: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // 纯非 ASCII 名（如中文）时 ascii 会变成 ____.jpg，改为 file.ext 以免部分客户端误用
    let ascii_fallback = if ascii.chars().all(|c| c == '_' || c == '.') {
        let ext = filename
            .rsplit('.')
            .next()
            .filter(|e| {
                !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric())
            })
            .unwrap_or("bin");
        format!("file.{}", ext.to_lowercase())
    } else {
        ascii
    };
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_fallback,
        urlencoding::encode(filename)
    )
}

pub(crate) async fn stream_download_attachment(
    state: &AppState,
    user_id: &str,
    rate_prefix: &str,
    q: &DownloadFileQuery,
) -> AppResult<Response> {
    if !state
        .rate_limiter
        .check_heavy_query(&format!("{rate_prefix}:{user_id}"), 20)
    {
        return Err(AppError::TooManyRequests("下载请求过于频繁，请稍后再试".into()));
    }
    let url = validate_download_url(&q.url)?;
    match state.download_signer.mode() {
        DownloadSignMode::Enforce => {
            if let Err(reason) = state.download_signer.verify_signature(
                user_id,
                &url,
                q.exp,
                q.sig.as_deref(),
            ) {
                tracing::warn!(
                    "[DownloadSignReject] prefix={} user_id={} reason={}",
                    rate_prefix,
                    user_id,
                    reason
                );
                return Err(AppError::Forbidden(
                    "下载签名无效或已过期，请刷新后重试".into(),
                ));
            }
        }
        DownloadSignMode::Warn => {
            if let Err(reason) = state.download_signer.verify_signature(
                user_id,
                &url,
                q.exp,
                q.sig.as_deref(),
            ) {
                tracing::warn!(
                    "[DownloadSignWarn] prefix={} user_id={} reason={}",
                    rate_prefix,
                    user_id,
                    reason
                );
            }
        }
        DownloadSignMode::Off => {}
    }
    let filename = sanitize_filename(q.filename.as_deref().unwrap_or("file.bin"));
    let resp = crate::services::http_client::open_safe_download_stream(&url)
        .await
        .map_err(|e| AppError::BadRequest(format!("拉取文件失败: {e}")))?;
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, guess_content_type(&filename))
        .header(header::CONTENT_DISPOSITION, content_disposition(&filename))
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    if let Some(len) = resp.content_length() {
        builder = builder.header(header::CONTENT_LENGTH, len.to_string());
    }
    builder
        .body(Body::from_stream(resp.bytes_stream()))
        .map_err(|e| AppError::Internal(format!("构建响应失败: {e}")))
}

async fn download_file(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Query(q): Query<DownloadFileQuery>,
) -> AppResult<Response> {
    if claims.role != "admin" {
        super::ensure_user_can_query_task(&state, &claims.sub).await?;
    }
    stream_download_attachment(&state, &claims.sub, "pg_dl", &q).await
}

pub(crate) async fn sign_download_attachment(
    state: &AppState,
    claims: &auth::Claims,
    rate_prefix: &str,
    req: &DownloadSignRequest,
) -> AppResult<Json<DownloadSignResponse>> {
    if !state
        .rate_limiter
        .check_heavy_query(&format!("{rate_prefix}_sign:{}", claims.sub), 60)
    {
        return Err(AppError::TooManyRequests(
            "签名请求过于频繁，请稍后再试".into(),
        ));
    }
    let canonical_url = validate_download_url(&req.url)?;
    let verified = state
        .download_signer
        .verify_url_ownership(
            state,
            claims,
            &canonical_url,
            req.source_type.as_deref(),
            req.source_id.as_deref(),
        )
        .await?;
    if !verified {
        tracing::warn!(
            "[DownloadSignDenied] prefix={} user_id={} source_type={:?}",
            rate_prefix,
            claims.sub,
            req.source_type
        );
        return Err(AppError::Forbidden(
            "该下载地址未通过平台归属校验，无法代理下载".into(),
        ));
    }
    let signed = state.download_signer.sign_url(&claims.sub, &canonical_url);
    Ok(Json(signed))
}

async fn download_sign(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(req): Json<DownloadSignRequest>,
) -> AppResult<Json<DownloadSignResponse>> {
    if claims.role != "admin" {
        super::ensure_user_can_query_task(&state, &claims.sub).await?;
    }
    sign_download_attachment(&state, &claims, "pg_dl", &req).await
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/download-file", get(download_file))
        .route("/download-sign", post(download_sign))
}
