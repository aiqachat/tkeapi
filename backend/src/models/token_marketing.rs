/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::time_system::DbTs;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TokenMarketingItem {
    pub id: i64,
    pub title: String,
    pub logo: String,
    pub call_url: String,
    pub description: String,
    pub video_tutorial: String,
    pub image_text_tutorial: String,
    pub mcp_call_url: String,
    pub mcp_video_tutorial: String,
    pub mcp_image_text_tutorial: String,
    pub sort_order: i64,
    pub is_active: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

#[derive(Debug, Deserialize)]
pub struct CreateTokenMarketingReq {
    pub title: String,
    pub logo: Option<String>,
    pub call_url: Option<String>,
    pub description: Option<String>,
    pub video_tutorial: Option<String>,
    pub image_text_tutorial: Option<String>,
    pub mcp_call_url: Option<String>,
    pub mcp_video_tutorial: Option<String>,
    pub mcp_image_text_tutorial: Option<String>,
    pub sort_order: Option<i64>,
    pub is_active: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTokenMarketingReq {
    pub title: Option<String>,
    pub logo: Option<String>,
    pub call_url: Option<String>,
    pub description: Option<String>,
    pub video_tutorial: Option<String>,
    pub image_text_tutorial: Option<String>,
    pub mcp_call_url: Option<String>,
    pub mcp_video_tutorial: Option<String>,
    pub mcp_image_text_tutorial: Option<String>,
    pub sort_order: Option<i64>,
    pub is_active: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTokenMarketingSettingsReq {
    pub enabled: bool,
}
