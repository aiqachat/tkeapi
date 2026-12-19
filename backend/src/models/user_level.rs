/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::time_system::DbTs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserLevel {
    pub id: i64,
    pub name: String,
    pub group_key: String,
    pub discount: f64,
    #[sqlx(default)]
    pub discount_type: i64,
    #[sqlx(default)]
    pub commission_ratio: f64,
    /// consumption=按系统钱包实际消费，recharge=按充值入账
    #[sqlx(default)]
    #[serde(default = "default_commission_basis")]
    pub commission_basis: String,
    /// 佣金钱包单次划转下限，0 为不限制
    #[sqlx(default)]
    pub commission_transfer_min: f64,
    /// 佣金钱包单次划转上限，0 为不限制
    #[sqlx(default)]
    pub commission_transfer_max: f64,
    #[sqlx(default)]
    pub invite_reward_inviter: f64,
    #[sqlx(default)]
    pub invite_reward_invitee: f64,
    #[sqlx(default)]
    pub daily_invite_limit: i64,
    #[sqlx(default)]
    pub marketing_enabled: i64,
    /// 专属推广模式下通过邀请链接注册自动分配的目标用户等级 group_key（空字符串表示跟随系统默认注册等级）
    #[sqlx(default)]
    #[serde(default)]
    pub invite_target_group_key: String,
    /// 受邀分配等级有效期模式: permanent=永久有效, days=按天有效, hours=按小时有效
    #[sqlx(default)]
    #[serde(default = "default_invite_target_duration_mode")]
    pub invite_target_duration_mode: String,
    #[sqlx(default)]
    #[serde(default)]
    pub invite_target_duration_days: i64,
    #[sqlx(default)]
    #[serde(default)]
    pub invite_target_duration_hours: i64,
    #[sqlx(default)]
    #[serde(default)]
    pub invite_allow_username_reg: i64,
    #[sqlx(default)]
    #[serde(default)]
    pub invite_allow_email_reg: i64,
    #[sqlx(default)]
    pub is_default: i64,
    /// 1=会员卡券方案可以把用户升到这个等级
    #[sqlx(default)]
    pub purchasable: i64,
    #[sqlx(default)]
    pub max_token_count: i64,
    /// 1=该等级可使用用户团队
    #[sqlx(default)]
    pub team_enabled: i64,
    #[sqlx(default)]
    pub team_max_owned: i64,
    #[sqlx(default)]
    pub team_max_joined: i64,
    #[sqlx(default)]
    pub team_max_members: i64,
    #[sqlx(default)]
    pub allow_view_log_details: Option<i64>,
    #[sqlx(default)]
    pub invoice_enabled: Option<i64>,
    #[sqlx(default)]
    pub invoice_mode: Option<String>,
    #[sqlx(default)]
    pub invoice_config: Option<String>,
    pub description: String,
    #[sqlx(default)]
    pub sort_order: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    #[sqlx(default)]
    pub user_count: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserLevelRequest {
    pub name: String,
    pub group_key: String,
    pub discount: f64,
    pub discount_type: Option<i64>,
    pub commission_ratio: Option<f64>,
    pub commission_basis: Option<String>,
    pub commission_transfer_min: Option<f64>,
    pub commission_transfer_max: Option<f64>,
    pub invite_reward_inviter: Option<f64>,
    pub invite_reward_invitee: Option<f64>,
    pub daily_invite_limit: Option<i64>,
    pub marketing_enabled: Option<i64>,
    pub invite_target_group_key: Option<String>,
    pub invite_target_duration_mode: Option<String>,
    pub invite_target_duration_days: Option<i64>,
    pub invite_target_duration_hours: Option<i64>,
    pub invite_allow_username_reg: Option<i64>,
    pub invite_allow_email_reg: Option<i64>,
    pub is_default: Option<i64>,
    pub purchasable: Option<i64>,
    pub max_token_count: Option<i64>,
    pub team_enabled: Option<i64>,
    pub team_max_owned: Option<i64>,
    pub team_max_joined: Option<i64>,
    pub team_max_members: Option<i64>,
    pub allow_view_log_details: Option<i64>,
    pub invoice_enabled: Option<i64>,
    pub invoice_mode: Option<String>,
    pub invoice_config: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserLevelRequest {
    pub name: Option<String>,
    pub group_key: Option<String>,
    pub discount: Option<f64>,
    pub discount_type: Option<i64>,
    pub commission_ratio: Option<f64>,
    pub commission_basis: Option<String>,
    pub commission_transfer_min: Option<f64>,
    pub commission_transfer_max: Option<f64>,
    pub invite_reward_inviter: Option<f64>,
    pub invite_reward_invitee: Option<f64>,
    pub daily_invite_limit: Option<i64>,
    pub marketing_enabled: Option<i64>,
    pub invite_target_group_key: Option<String>,
    pub invite_target_duration_mode: Option<String>,
    pub invite_target_duration_days: Option<i64>,
    pub invite_target_duration_hours: Option<i64>,
    pub invite_allow_username_reg: Option<i64>,
    pub invite_allow_email_reg: Option<i64>,
    pub is_default: Option<i64>,
    pub purchasable: Option<i64>,
    pub max_token_count: Option<i64>,
    pub team_enabled: Option<i64>,
    pub team_max_owned: Option<i64>,
    pub team_max_joined: Option<i64>,
    pub team_max_members: Option<i64>,
    pub allow_view_log_details: Option<i64>,
    pub invoice_enabled: Option<i64>,
    pub invoice_mode: Option<String>,
    pub invoice_config: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i64>,
}

fn default_commission_basis() -> String {
    "consumption".to_string()
}

fn default_invite_target_duration_mode() -> String {
    "permanent".to_string()
}

#[derive(Debug, Serialize)]
pub struct UserLevelListResponse {
    pub data: Vec<UserLevel>,
    pub total: i64,
}
