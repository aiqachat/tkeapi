/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::AppError;
use crate::models::{
    AgreementSettings, SiteSettings, DEFAULT_PRIVACY_EN, DEFAULT_PRIVACY_ZH, DEFAULT_TOS_EN,
    DEFAULT_TOS_ZH,
};
use crate::AppState;
use axum::{
    extract::{Query, State},
    http::header,
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use std::collections::HashMap;
use std::sync::Arc;

/// 站点协议静态页面公开路由
pub fn legal_pages_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/terms", get(serve_terms))
        .route("/terms.html", get(serve_terms))
        .route("/terms_zh.html", get(serve_terms_zh))
        .route("/terms_en.html", get(serve_terms_en))
        .route("/tos", get(serve_terms))
        .route("/tos.html", get(serve_terms))
        .route("/tos_zh.html", get(serve_terms_zh))
        .route("/tos_en.html", get(serve_terms_en))
        .route("/privacy", get(serve_privacy))
        .route("/privacy.html", get(serve_privacy))
        .route("/privacy_zh.html", get(serve_privacy_zh))
        .route("/privacy_en.html", get(serve_privacy_en))
}

async fn serve_terms(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    serve_legal_page(&state, "terms", &params, &headers).await
}

async fn serve_terms_zh(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let mut params = HashMap::new();
    params.insert("lang".to_string(), "zh".to_string());
    serve_legal_page(&state, "terms", &params, &headers).await
}

async fn serve_terms_en(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let mut params = HashMap::new();
    params.insert("lang".to_string(), "en".to_string());
    serve_legal_page(&state, "terms", &params, &headers).await
}

async fn serve_privacy(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    serve_legal_page(&state, "privacy", &params, &headers).await
}

async fn serve_privacy_zh(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let mut params = HashMap::new();
    params.insert("lang".to_string(), "zh".to_string());
    serve_legal_page(&state, "privacy", &params, &headers).await
}

async fn serve_privacy_en(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let mut params = HashMap::new();
    params.insert("lang".to_string(), "en".to_string());
    serve_legal_page(&state, "privacy", &params, &headers).await
}

async fn serve_legal_page(
    state: &Arc<AppState>,
    page_type: &str,
    params: &HashMap<String, String>,
    headers: &axum::http::HeaderMap,
) -> Response {
    let lang_suffix = legal_lang_suffix(
        params.get("lang").map(String::as_str),
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok()),
    );

    // 确保静态页面文件已存在
    let legal_dir = format!("{}/legal", state.config.data_dir);
    let file_path = format!("{}/{}_{}.html", legal_dir, page_type, lang_suffix);

    if !std::path::Path::new(&file_path).exists() {
        if let Err(e) = ensure_legal_static_files(state).await {
            tracing::error!("生成站点协议静态文件失败: {:?}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to generate legal static page",
            )
                .into_response();
        }
    }

    // 直接读取静态 HTML 文件返回，不消耗数据库查询与动态渲染性能
    // 使用 no-cache, no-store 杜绝管理员在后台修改协议后因浏览器强缓存导致预览仍为旧内容的问题
    match tokio::fs::read_to_string(&file_path).await {
        Ok(html_content) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (
                    header::CACHE_CONTROL,
                    "no-cache, no-store, must-revalidate",
                ),
                (header::PRAGMA, "no-cache"),
                (header::EXPIRES, "0"),
            ],
            Html(html_content),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("读取协议静态文件失败 [{}]: {:?}", file_path, e);
            (
                axum::http::StatusCode::NOT_FOUND,
                "Legal page not found",
            )
                .into_response()
        }
    }
}

/// 确保站点协议静态文件存在（如不存在则读取配置并生成）
pub async fn ensure_legal_static_files(state: &Arc<AppState>) -> Result<(), AppError> {
    let agreement: AgreementSettings = crate::api::settings::get_setting(
        state,
        "agreement_settings",
        crate::api::settings::default_agreement_settings(),
    )
    .await?;

    let site: SiteSettings = crate::api::settings::get_setting(
        state,
        "site_settings",
        crate::api::settings::default_site_settings(),
    )
    .await?;

    generate_and_save_legal_static_files(&state.config.data_dir, &agreement, &site).await
}

/// 立即编译并落盘生成站点协议全套静态 HTML 页面
pub async fn generate_and_save_legal_static_files(
    data_dir: &str,
    agreement: &AgreementSettings,
    site: &SiteSettings,
) -> Result<(), AppError> {
    let legal_dir = format!("{}/legal", data_dir);
    tokio::fs::create_dir_all(&legal_dir)
        .await
        .map_err(|e| AppError::Internal(format!("创建 legal 静态目录失败: {}", e)))?;

    let mut target_dirs = vec![legal_dir.clone()];
    for candidate in &["../frontend/public/legal", "frontend/public/legal"] {
        if let Some(parent) = std::path::Path::new(candidate).parent() {
            if parent.exists() {
                target_dirs.push(candidate.to_string());
            }
        }
    }

    let write_file = |filename: &str, content: &str| {
        let targets = target_dirs.clone();
        let filename = filename.to_string();
        let content = content.to_string();
        async move {
            for (idx, dir) in targets.iter().enumerate() {
                let _ = tokio::fs::create_dir_all(dir).await;
                let file_path = format!("{}/{}", dir, filename);
                if tokio::fs::read_to_string(&file_path).await.ok().as_deref()
                    == Some(content.as_str())
                {
                    continue;
                }
                let res = tokio::fs::write(&file_path, &content).await;
                if idx == 0 {
                    res.map_err(|e| AppError::Internal(format!("写入 {} 失败: {}", file_path, e)))?;
                }
            }
            Ok::<(), AppError>(())
        }
    };

    let copyright = site.copyright.trim();
    let site_title = site.title.trim();

    // 1. 服务条款 (中文)
    let terms_zh_html = if agreement.tos_mode == "link" && !agreement.tos_link.trim().is_empty() {
        build_redirect_html("服务条款", &agreement.tos_link, site_title)
    } else {
        let content = if agreement.tos_content.trim().is_empty() {
            DEFAULT_TOS_ZH
        } else {
            &agreement.tos_content
        };
        build_static_html(
            "服务条款 (Terms of Service)",
            content,
            copyright,
            "zh",
            "terms",
            site_title,
        )
    };
    write_file("terms_zh.html", &terms_zh_html).await?;
    write_file("terms.html", &terms_zh_html).await?;
    write_file("tos_zh.html", &terms_zh_html).await?;
    write_file("tos.html", &terms_zh_html).await?;

    // 2. 服务条款 (英文)
    let terms_en_html = if agreement.tos_mode_en == "link" {
        let link = if !agreement.tos_link_en.trim().is_empty() {
            &agreement.tos_link_en
        } else {
            &agreement.tos_link
        };
        if !link.trim().is_empty() {
            build_redirect_html("Terms of Service", link, site_title)
        } else {
            let content = if agreement.tos_content_en.trim().is_empty() {
                DEFAULT_TOS_EN
            } else {
                &agreement.tos_content_en
            };
            build_static_html("Terms of Service", content, copyright, "en", "terms", site_title)
        }
    } else {
        let content = if agreement.tos_content_en.trim().is_empty() {
            DEFAULT_TOS_EN
        } else {
            &agreement.tos_content_en
        };
        build_static_html("Terms of Service", content, copyright, "en", "terms", site_title)
    };
    write_file("terms_en.html", &terms_en_html).await?;
    write_file("tos_en.html", &terms_en_html).await?;

    // 3. 隐私协议 (中文)
    let privacy_zh_html =
        if agreement.privacy_mode == "link" && !agreement.privacy_link.trim().is_empty() {
            build_redirect_html("隐私政策", &agreement.privacy_link, site_title)
        } else {
            let content = if agreement.privacy_content.trim().is_empty() {
                DEFAULT_PRIVACY_ZH
            } else {
                &agreement.privacy_content
            };
            build_static_html(
                "隐私政策 (Privacy Policy)",
                content,
                copyright,
                "zh",
                "privacy",
                site_title,
            )
        };
    write_file("privacy_zh.html", &privacy_zh_html).await?;
    write_file("privacy.html", &privacy_zh_html).await?;

    // 4. 隐私协议 (英文)
    let privacy_en_html = if agreement.privacy_mode_en == "link" {
        let link = if !agreement.privacy_link_en.trim().is_empty() {
            &agreement.privacy_link_en
        } else {
            &agreement.privacy_link
        };
        if !link.trim().is_empty() {
            build_redirect_html("Privacy Policy", link, site_title)
        } else {
            let content = if agreement.privacy_content_en.trim().is_empty() {
                DEFAULT_PRIVACY_EN
            } else {
                &agreement.privacy_content_en
            };
            build_static_html("Privacy Policy", content, copyright, "en", "privacy", site_title)
        }
    } else {
        let content = if agreement.privacy_content_en.trim().is_empty() {
            DEFAULT_PRIVACY_EN
        } else {
            &agreement.privacy_content_en
        };
        build_static_html("Privacy Policy", content, copyright, "en", "privacy", site_title)
    };
    write_file("privacy_en.html", &privacy_en_html).await?;

    tracing::info!(
        "✅ 站点协议静态页面已全部生成并同步至 {:?}",
        target_dirs
    );
    Ok(())
}

/// 清洗正文开头与页眉重复的大标题，防止页面顶部出现两行重叠的协议标题
fn sanitize_redundant_heading(content: &str, page_type: &str) -> String {
    let trimmed = content.trim();
    if !trimmed.starts_with("<h1") && !trimmed.starts_with("<h2") {
        return content.to_string();
    }
    let close_tag = if trimmed.starts_with("<h1") { "</h1" } else { "</h2" };
    if let Some(pos) = trimmed.find(close_tag) {
        if let Some(end_pos) = trimmed[pos..].find('>') {
            let heading_end = pos + end_pos + 1;
            let heading_text = trimmed[..heading_end].to_lowercase();
            let is_match = match page_type {
                "terms" | "tos" => {
                    heading_text.contains("服务条款")
                        || heading_text.contains("terms of service")
                        || heading_text.contains("terms")
                }
                "privacy" => {
                    heading_text.contains("隐私政策")
                        || heading_text.contains("隐私协议")
                        || heading_text.contains("privacy policy")
                        || heading_text.contains("privacy")
                }
                _ => false,
            };
            if is_match {
                return trimmed[heading_end..].trim_start().to_string();
            }
        }
    }
    content.to_string()
}

fn decode_basic_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';').filter(|&p| p <= 10) {
            let ent = &after[..semi];
            let decoded = if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
            } else if let Some(dec) = ent.strip_prefix('#') {
                dec.parse::<u32>().ok().and_then(char::from_u32)
            } else {
                match ent.to_ascii_lowercase().as_str() {
                    "colon" => Some(':'),
                    "tab" => Some('\t'),
                    "newline" => Some('\n'),
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => None,
                }
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn sanitize_legal_href(raw: &str) -> Option<String> {
    let decoded = decode_basic_html_entities(raw);
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        return None;
    }
    let compact: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_control() && !c.is_ascii_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    let allowed = compact.starts_with("https://")
        || compact.starts_with("http://")
        || compact.starts_with("mailto:")
        || compact.starts_with('#')
        || (compact.starts_with('/') && !compact.starts_with("//"));
    allowed.then(|| trimmed.to_string())
}

fn sanitize_legal_html(html: &str) -> String {
    const ALLOWED_TAGS: &[&str] = &[
        "h1", "h2", "h3", "h4", "h5", "h6", "p", "br", "hr", "strong", "b", "em", "i", "u",
        "s", "del", "ins", "sub", "sup", "ul", "ol", "li", "blockquote", "pre", "code", "span",
        "div", "a", "table", "thead", "tbody", "tfoot", "tr", "th", "td", "caption", "colgroup",
        "col",
    ];
    const VOID_TAGS: &[&str] = &["br", "hr", "col"];
    const DROP_CONTENT_TAGS: &[&str] = &[
        "script", "style", "svg", "math", "iframe", "object", "embed", "applet", "template",
        "noscript", "textarea", "title", "form",
    ];

    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    let mut drop_depth = 0usize;

    while i < len {
        let Some(rel_lt) = html[i..].find('<') else {
            if drop_depth == 0 {
                out.push_str(&html[i..]);
            }
            break;
        };
        if drop_depth == 0 {
            out.push_str(&html[i..i + rel_lt]);
        }
        i += rel_lt;

        // 跳过注释 <!-- ... -->
        if html[i..].starts_with("<!--") {
            if let Some(end) = html[i + 4..].find("-->") {
                i += 4 + end + 3;
            } else {
                break;
            }
            continue;
        }

        // 查找标签结束符 '>'（忽略引号内 '>'）
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < len {
            let b = bytes[j];
            if let Some(q) = quote {
                if b == q {
                    quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                quote = Some(b);
            } else if b == b'>' {
                break;
            }
            j += 1;
        }
        if j >= len {
            break;
        }

        let inner = html[i + 1..j].trim();
        i = j + 1;

        if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
            continue;
        }

        let (is_close, rest) = if let Some(stripped) = inner.strip_prefix('/') {
            (true, stripped.trim_start())
        } else {
            (false, inner)
        };

        let name_end = rest
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        let tag = rest[..name_end].to_ascii_lowercase();
        if tag.is_empty() {
            continue;
        }

        if DROP_CONTENT_TAGS.contains(&tag.as_str()) {
            if is_close {
                drop_depth = drop_depth.saturating_sub(1);
            } else if !inner.ends_with('/') {
                drop_depth += 1;
            }
            continue;
        }
        if drop_depth > 0 || !ALLOWED_TAGS.contains(&tag.as_str()) {
            continue;
        }

        if is_close {
            if !VOID_TAGS.contains(&tag.as_str()) {
                out.push_str("</");
                out.push_str(&tag);
                out.push('>');
            }
            continue;
        }

        // 严格白名单解析属性，彻底免疫斜杠分隔/事件属性/样式/伪协议绕过
        let attr_str = &rest[name_end..];
        let ab = attr_str.as_bytes();
        let mut k = 0usize;
        let mut clean_attrs: Vec<(String, String)> = Vec::new();
        let mut has_blank_target = false;

        while k < ab.len() {
            while k < ab.len() && (ab[k].is_ascii_whitespace() || ab[k] == b'/') {
                k += 1;
            }
            if k >= ab.len() {
                break;
            }
            let name_start = k;
            while k < ab.len()
                && !ab[k].is_ascii_whitespace()
                && ab[k] != b'='
                && ab[k] != b'/'
            {
                k += 1;
            }
            let attr_name = attr_str[name_start..k].to_ascii_lowercase();
            while k < ab.len() && ab[k].is_ascii_whitespace() {
                k += 1;
            }
            let attr_val = if k < ab.len() && ab[k] == b'=' {
                k += 1;
                while k < ab.len() && ab[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < ab.len() && (ab[k] == b'"' || ab[k] == b'\'') {
                    let q = ab[k];
                    k += 1;
                    let val_start = k;
                    while k < ab.len() && ab[k] != q {
                        k += 1;
                    }
                    let val = &attr_str[val_start..k];
                    if k < ab.len() {
                        k += 1;
                    }
                    val
                } else {
                    let val_start = k;
                    while k < ab.len() && !ab[k].is_ascii_whitespace() {
                        k += 1;
                    }
                    &attr_str[val_start..k]
                }
            } else {
                ""
            };

            match attr_name.as_str() {
                "class" => {
                    let safe_class: String = attr_val
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, ' ' | '_' | '-'))
                        .collect();
                    let safe_class = safe_class.trim();
                    if !safe_class.is_empty() {
                        clean_attrs.push(("class".to_string(), safe_class.to_string()));
                    }
                }
                "href" if tag == "a" => {
                    if let Some(safe_href) = sanitize_legal_href(attr_val) {
                        clean_attrs.push(("href".to_string(), safe_href));
                    }
                }
                "target" if tag == "a" => {
                    let t = attr_val.trim();
                    if t == "_blank" {
                        has_blank_target = true;
                        clean_attrs.push(("target".to_string(), "_blank".to_string()));
                    } else if t == "_self" {
                        clean_attrs.push(("target".to_string(), "_self".to_string()));
                    }
                }
                "colspan" | "rowspan" if tag == "td" || tag == "th" => {
                    if let Ok(n) = attr_val.trim().parse::<u16>() {
                        if (1..=99).contains(&n) {
                            clean_attrs.push((attr_name, n.to_string()));
                        }
                    }
                }
                _ => {}
            }
        }

        if has_blank_target {
            clean_attrs.push(("rel".to_string(), "noopener noreferrer".to_string()));
        }

        out.push('<');
        out.push_str(&tag);
        for (k, v) in clean_attrs {
            out.push(' ');
            out.push_str(&k);
            out.push_str("=\"");
            out.push_str(&html_escape(&v));
            out.push('"');
        }
        if VOID_TAGS.contains(&tag.as_str()) {
            out.push_str(" />");
        } else {
            out.push('>');
        }
    }

    out
}

fn build_static_html(
    title: &str,
    content: &str,
    copyright: &str,
    lang: &str,
    page_type: &str,
    site_title: &str,
) -> String {
    let is_zh = lang == "zh";
    let html_lang = if is_zh { "zh-CN" } else { "en" };

    let footer_html = if !copyright.is_empty() {
        format!(r#"<footer class="footer">{}</footer>"#, html_escape(copyright))
    } else {
        String::new()
    };

    let cleaned_content = sanitize_legal_html(&sanitize_redundant_heading(content, page_type));
    let normalized_content = cleaned_content.replace("&nbsp;", " ");

    let head_title = if site_title.trim().is_empty() {
        title.to_string()
    } else {
        format!("{}-{}", title, site_title.trim())
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="{html_lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Cache-Control" content="no-cache, no-store, must-revalidate">
  <meta http-equiv="Pragma" content="no-cache">
  <meta http-equiv="Expires" content="0">
  <title>{head_title_escaped}</title>
  <style>
    *, *::before, *::after {{ box-sizing: border-box; margin: 0; padding: 0; }}
    html, body {{
      width: 100%;
      overflow-x: hidden;
    }}
    body {{
      min-height: 100vh;
      background-color: #09090b;
      color: #e4e4e7;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif;
      line-height: 1.8;
      display: flex;
      flex-direction: column;
      align-items: center;
      -webkit-font-smoothing: antialiased;
    }}
    .container {{
      max-width: 860px;
      width: 100%;
      margin: 0 auto;
      padding: 48px 24px 40px;
      flex: 1;
      box-sizing: border-box;
    }}
    .page-title {{
      color: #ffffff;
      font-size: 26px;
      font-weight: 600;
      text-align: center;
      margin-bottom: 36px;
      letter-spacing: -0.01em;
      word-break: break-word;
      overflow-wrap: break-word;
    }}
    .ql-editor {{
      font-size: 15px;
      line-height: 1.85;
      color: rgba(255, 255, 255, 0.85);
      word-break: break-word;
      overflow-wrap: anywhere;
      word-wrap: break-word;
      white-space: normal;
      width: 100%;
      max-width: 100%;
      box-sizing: border-box;
    }}
    .ql-editor h1, .ql-editor h2, .ql-editor h3, .ql-editor h4 {{
      color: #ffffff;
      margin-top: 30px;
      margin-bottom: 12px;
      font-weight: 600;
      word-break: break-word;
      overflow-wrap: anywhere;
      white-space: normal;
    }}
    .ql-editor h1 {{ font-size: 24px; }}
    .ql-editor h2 {{ font-size: 20px; }}
    .ql-editor h3 {{ font-size: 17px; }}
    .ql-editor h4 {{ font-size: 15px; }}
    .ql-editor p {{
      margin-bottom: 14px;
      word-break: break-word;
      overflow-wrap: anywhere;
      white-space: normal;
    }}
    .ql-editor ul, .ql-editor ol {{
      padding-left: 24px;
      margin-bottom: 16px;
      word-break: break-word;
      overflow-wrap: anywhere;
      white-space: normal;
    }}
    .ql-editor li {{
      margin-bottom: 6px;
      word-break: break-word;
      overflow-wrap: anywhere;
      white-space: normal;
    }}
    .ql-editor strong {{
      color: #ffffff;
      font-weight: 600;
    }}
    .ql-editor a {{
      color: #60a5fa;
      text-decoration: underline;
      word-break: break-all;
      overflow-wrap: anywhere;
    }}
    .ql-editor a:hover {{
      color: #93c5fd;
    }}
    .ql-editor blockquote {{
      border-left: 3px solid #3b82f6;
      padding: 10px 16px;
      margin: 18px 0;
      color: rgba(255, 255, 255, 0.75);
      background: rgba(255, 255, 255, 0.03);
      border-radius: 0 6px 6px 0;
      word-break: break-word;
      overflow-wrap: anywhere;
      white-space: normal;
    }}
    .ql-editor table {{
      width: 100%;
      border-collapse: collapse;
      margin: 18px 0;
      font-size: 14px;
      word-break: break-word;
    }}
    .ql-editor th, .ql-editor td {{
      border: 1px solid rgba(255, 255, 255, 0.12);
      padding: 10px 14px;
      word-break: break-word;
      overflow-wrap: anywhere;
    }}
    .ql-editor th {{
      background: rgba(255, 255, 255, 0.05);
      font-weight: 600;
      color: #ffffff;
    }}

    /* Quill 对齐扩展支持 */
    .ql-editor .ql-align-center {{ text-align: center; }}
    .ql-editor .ql-align-right {{ text-align: right; }}
    .ql-editor .ql-align-justify {{ text-align: justify; }}

    /* Quill 缩进扩展支持 */
    .ql-editor .ql-indent-1 {{ padding-left: 2em; }}
    .ql-editor .ql-indent-2 {{ padding-left: 4em; }}
    .ql-editor .ql-indent-3 {{ padding-left: 6em; }}
    .ql-editor .ql-indent-4 {{ padding-left: 8em; }}
    .ql-editor .ql-indent-5 {{ padding-left: 10em; }}
    .ql-editor .ql-indent-6 {{ padding-left: 12em; }}
    .ql-editor .ql-indent-7 {{ padding-left: 14em; }}
    .ql-editor .ql-indent-8 {{ padding-left: 16em; }}

    /* Quill 字号扩展支持 */
    .ql-editor .ql-size-small {{ font-size: 13px; }}
    .ql-editor .ql-size-large {{ font-size: 18px; }}
    .ql-editor .ql-size-huge {{ font-size: 22px; }}

    /* Quill 代码块支持 */
    .ql-editor pre, .ql-editor pre.ql-syntax {{
      background: rgba(255, 255, 255, 0.05);
      border: 1px solid rgba(255, 255, 255, 0.1);
      border-radius: 6px;
      padding: 12px 16px;
      font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
      font-size: 13px;
      line-height: 1.6;
      overflow-x: auto;
      margin: 14px 0;
      color: #93c5fd;
    }}
    .ql-editor code {{
      background: rgba(255, 255, 255, 0.08);
      padding: 2px 6px;
      border-radius: 4px;
      font-size: 13px;
      font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    }}

    .footer {{
      width: 100%;
      text-align: center;
      font-size: 13px;
      line-height: 1.6;
      color: rgba(255, 255, 255, 0.45);
      padding: 24px 24px 36px;
      user-select: none;
      border-top: 1px solid rgba(255, 255, 255, 0.06);
      box-sizing: border-box;
    }}
    @media (max-width: 640px) {{
      .container {{ padding: 32px 16px 24px; }}
      .page-title {{ font-size: 21px; margin-bottom: 24px; }}
    }}
  </style>
</head>
<body>
  <div class="container">
    <h1 class="page-title">{title_escaped}</h1>
    <div class="ql-editor">
      {content}
    </div>
  </div>
  {footer_html}
</body>
</html>
"#,
        html_lang = html_lang,
        head_title_escaped = html_escape(&head_title),
        title_escaped = html_escape(title),
        content = normalized_content,
        footer_html = footer_html
    )
}

fn build_redirect_html(title: &str, target_url: &str, site_title: &str) -> String {
    let clean_url = target_url
        .trim()
        .chars()
        .filter(|c| !c.is_ascii_control())
        .collect::<String>();
    let lower = clean_url.to_ascii_lowercase();
    let url_with_proto = if lower.starts_with("http://") || lower.starts_with("https://") {
        clean_url
    } else if clean_url.starts_with('/') && !clean_url.starts_with("//") {
        clean_url
    } else if clean_url.starts_with("//")
        || clean_url.is_empty()
        || clean_url
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .contains(':')
    {
        "/".to_string()
    } else {
        format!("https://{}", clean_url)
    };
    let js_url_literal = serde_json::to_string(&url_with_proto)
        .unwrap_or_else(|_| "\"/\"".to_string())
        .replace("</", "<\\/")
        .replace("<!--", "<\\!--");

    let head_title = if site_title.trim().is_empty() {
        title.to_string()
    } else {
        format!("{}-{}", title, site_title.trim())
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Cache-Control" content="no-cache, no-store, must-revalidate">
  <meta http-equiv="Pragma" content="no-cache">
  <meta http-equiv="Expires" content="0">
  <meta http-equiv="refresh" content="0;url={url}">
  <title>{head_title}</title>
  <script>window.location.replace({js_url});</script>
  <style>
    body {{
      background: #09090b;
      color: rgba(255, 255, 255, 0.6);
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      display: flex;
      align-items: center;
      justify-content: center;
      height: 100vh;
      margin: 0;
      padding: 20px;
      box-sizing: border-box;
      text-align: center;
    }}
    a {{ color: #3b82f6; text-decoration: underline; word-break: break-all; }}
  </style>
</head>
<body>
  <p>正在跳转至 <a href="{url}">{title}</a> ...</p>
</body>
</html>
"#,
        head_title = html_escape(&head_title),
        title = html_escape(title),
        url = html_escape(&url_with_proto),
        js_url = js_url_literal
    )
}

/// 中文界面用中文协议，其余语言用英文协议。未带 lang 时看浏览器首选语言。
fn legal_lang_suffix(explicit: Option<&str>, accept_language: Option<&str>) -> &'static str {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return if is_chinese_lang(raw) { "zh" } else { "en" };
    }
    match accept_language.map(str::trim).filter(|s| !s.is_empty()) {
        Some(accept) => {
            let primary = accept
                .split(',')
                .next()
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("")
                .trim();
            if primary.is_empty() || is_chinese_lang(primary) {
                "zh"
            } else {
                "en"
            }
        }
        None => "zh",
    }
}

fn is_chinese_lang(lang: &str) -> bool {
    let lang = lang.trim().to_ascii_lowercase();
    lang == "zh" || lang.starts_with("zh-") || lang.starts_with("zh_")
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_static_html() {
        let html = build_static_html(
            "测试协议",
            "<p>正文内容</p>",
            "© 2026 Test",
            "zh",
            "terms",
            "测试站点",
        );
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("<title>测试协议-测试站点</title>"));
        assert!(html.contains("测试协议"));
        assert!(html.contains("<p>正文内容</p>"));
        assert!(html.contains("© 2026 Test"));
        assert!(!html.contains("lang-switch"));
    }

    #[test]
    fn legal_content_follows_ui_language() {
        assert_eq!(legal_lang_suffix(Some("zh"), None), "zh");
        assert_eq!(legal_lang_suffix(Some("zh-TW"), None), "zh");
        assert_eq!(legal_lang_suffix(Some("en"), None), "en");
        assert_eq!(legal_lang_suffix(Some("ja"), None), "en");
        assert_eq!(legal_lang_suffix(Some("ko"), None), "en");
        assert_eq!(legal_lang_suffix(None, Some("ja,en;q=0.8")), "en");
        assert_eq!(legal_lang_suffix(None, Some("zh-CN,en;q=0.8")), "zh");
    }

    #[test]
    fn test_sanitize_redundant_heading() {
        let raw = "<h2>服务条款 (Terms of Service)</h2>\n<p>正文内容</p>";
        let cleaned = sanitize_redundant_heading(raw, "terms");
        assert_eq!(cleaned, "<p>正文内容</p>");

        let raw_en = "<h2>Terms of Service</h2><p>Content</p>";
        let cleaned_en = sanitize_redundant_heading(raw_en, "terms");
        assert_eq!(cleaned_en, "<p>Content</p>");

        let raw_other = "<h2>一、服务内容与范围</h2><p>正文内容</p>";
        let cleaned_other = sanitize_redundant_heading(raw_other, "terms");
        assert_eq!(cleaned_other, raw_other);
    }

    #[test]
    fn test_build_redirect_html() {
        let html = build_redirect_html("外部条款", "example.com/terms", "测试站点");
        assert!(html.contains("<title>外部条款-测试站点</title>"));
        assert!(html.contains("https://example.com/terms"));
        assert!(html.contains("meta http-equiv=\"refresh\""));
    }
}

