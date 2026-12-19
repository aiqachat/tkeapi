use super::PLUGIN;
use crate::{api::plugins::manager, auth::Claims, error::{AppError, AppResult}, AppState};
use axum::{body::Bytes, extract::{Extension, State}, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc};

#[derive(Deserialize, Serialize)]
pub(super) struct Link {
    label: String,
    href: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Contact {
    label: String,
    channel: String,
    value: String,
}

// 历史页脚只有简介、版权、联系方式开关和链接。缺失的展示字段由前台继承站点设置。
#[derive(Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct FooterDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    brand_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    company_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icp_number: Option<String>,
    company_address: String,
    links_title: String,
    news_title: String,
    news_description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    terms_enabled: Option<bool>,
    terms_text: String,
    terms_link: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    privacy_enabled: Option<bool>,
    privacy_text: String,
    privacy_link: String,
}

impl FooterDetails {
    fn is_empty(&self) -> bool { self == &Self::default() }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Section {
    Home { title: String, subtitle: String, cover: String },
    Navigation {
        brand: String, logo: String, search: bool, links: Vec<Link>,
        #[serde(default)]
        links_align: LinksAlign,
    },
    Contacts { items: Vec<Contact> },
    Footer {
        description: String, copyright: String, contacts: bool, links: Vec<Link>,
        #[serde(flatten, skip_serializing_if = "FooterDetails::is_empty")]
        details: FooterDetails,
    },
    Appearance { page_title: String, palette: Palette },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Palette { Indigo, Forest }

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum LinksAlign {
    Left,
    Center,
    #[default]
    Right,
}

fn valid_url(value: &str, anchor: bool) -> bool {
    !value.is_empty() && value.trim() == value && !value.contains('\\') && !value.chars().any(char::is_control)
        && ((value.starts_with('/') && !value.starts_with("//"))
            || (anchor && value.starts_with('#'))
            || reqwest::Url::parse(value).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host()))
}

impl Section {
    fn validate(&self) -> AppResult<()> {
        let (image, links): (&str, &[Link]) = match self {
            Self::Home { cover, .. } => (cover, &[]),
            Self::Navigation { logo, links, .. } => (logo, links),
            Self::Contacts { items } => {
                for item in items {
                    let value = item.value.trim();
                    if item.label.trim().is_empty() || item.channel.trim().is_empty() || value.is_empty() {
                        return Err(AppError::BadRequest("请填写每条联系方式的显示名称、渠道和账号或链接".into()));
                    }
                    let web_link = value.split_once("://").is_some_and(|(scheme, _)|
                        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"));
                    if web_link && !valid_url(value, false) {
                        return Err(AppError::BadRequest("商务咨询链接须为有效的 HTTP(S) 地址".into()));
                    }
                }
                return Ok(());
            }
            Self::Footer { links, details, .. } => {
                for url in [&details.terms_link, &details.privacy_link] {
                    if !url.is_empty() && !valid_url(url, false) {
                        return Err(AppError::BadRequest("法律信息链接须为站内路径或 HTTP(S) 地址".into()));
                    }
                }
                ("", links)
            }
            Self::Appearance { .. } => return Ok(()),
        };
        if !image.is_empty() && !valid_url(image, false) {
            return Err(AppError::BadRequest("图片地址须为站内路径或 HTTP(S) 地址".into()));
        }
        if links.iter().any(|link| link.label.trim().is_empty() || !valid_url(&link.href, true)) {
            return Err(AppError::BadRequest("请填写链接名称和有效的跳转地址".into()));
        }
        Ok(())
    }
}

// Both the editor and the public page see only display fields, never storage or access settings.
pub(super) fn from_configs(configs: &HashMap<String, String>) -> AppResult<Value> {
    let mut portal = json!({});
    for section in ["home", "navigation", "footer", "contacts", "appearance"] {
        if let Some(raw) = configs.get(&format!("portal_{section}")) {
            portal[section] = serde_json::from_str(raw)?;
        }
    }
    Ok(portal)
}

pub(super) async fn get(State(state): State<Arc<AppState>>, Extension(claims): Extension<Claims>) -> AppResult<Json<Value>> {
    manager::require_plugin_admin_view(&state, &claims, PLUGIN).await?;
    Ok(Json(from_configs(&manager::load_plugin_configs(&state, PLUGIN).await?)?))
}

pub(super) async fn save(State(state): State<Arc<AppState>>, Extension(claims): Extension<Claims>, Json(section): Json<Section>) -> AppResult<Json<Value>> {
    manager::require_plugin_admin_edit(&state, &claims, PLUGIN).await?;
    section.validate()?;
    // An externally tagged enum contains exactly one validated section per save.
    if let Value::Object(fields) = serde_json::to_value(section)? {
        for (key, data) in fields {
            manager::upsert_config(&state, PLUGIN, &format!("portal_{key}"), &data.to_string()).await?;
        }
    }
    Ok(Json(json!({ "success": true })))
}

pub(super) async fn upload(State(state): State<Arc<AppState>>, Extension(claims): Extension<Claims>, data: Bytes) -> AppResult<Json<Value>> {
    manager::require_plugin_admin_edit(&state, &claims, PLUGIN).await?;
    let Some((mime, ext)) = crate::api::users::sniff_image(&data) else {
        return Err(AppError::BadRequest("请选择 PNG、JPEG、GIF 或 WebP 图片".into()));
    };
    let store = crate::api::plugins::get_object_store(&state, PLUGIN).await
        .ok_or_else(|| AppError::BadRequest("请先完成门户存储配置".into()))?;
    let key = store.full_key(&format!("images/{}.{}", uuid::Uuid::new_v4().simple(), ext));
    let url = store.upload_file(&key, data.to_vec(), mime, None).await
        .map_err(|_| AppError::Internal("门户图片上传失败，请检查存储配置".into()))?;
    Ok(Json(json!({ "file_url": url })))
}
