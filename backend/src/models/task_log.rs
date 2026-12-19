/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::time_system::DbTs;
use serde::{Deserialize, Serialize};

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}

/// 任务日志 — 直接映射 logs 表 JOIN channels/users 的结果集
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaskLog {
    pub id: i64,
    #[sqlx(default)]
    pub log_id: Option<String>,
    pub user_id: String,
    /// 0=个人消费
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub team_id: i64,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_name: Option<String>,
    /// 团队内调用身份："owner"=团队创建者，"member"=团队成员（仅 team_id > 0）
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_role: Option<String>,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub team_disbanded: i64,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub team_member_left: i64,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_owner_nickname: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_owner_uid: Option<String>,
    pub channel_id: Option<i64>,
    pub model: String,
    pub endpoint: String,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    #[sqlx(default)]
    pub cached_tokens: i64,
    pub cost: f64,
    pub latency_ms: i64,
    pub status_code: i64,
    #[sqlx(default)]
    pub error_message: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream_request_id: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_content: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_content: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post_response: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_detail: Option<String>,
    /// 列表结算标记（不传 billing_detail 全文）
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_false")]
    pub billing_failed: bool,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_false")]
    pub billing_frozen: bool,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_false")]
    pub billing_present: bool,
    /// 未结案且存在商户归属或资金凭证时，不把上游阶段结果当作最终结算状态。
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_false")]
    pub merchant_unsettled: bool,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_name: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_group_aid: Option<String>,
    /// 请求当时是否走 HA 组（写路径快照）
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub is_ha: i64,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_nickname: Option<String>,
    /// 用户管理员备注（仅管理端列表展示）
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_admin_remark: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_uid: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_type: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yid: Option<String>, // JOIN channel_configs.yid，非 logs 列
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mid: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_pid: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forward_eid: Option<String>,
    /// 列表直接返回产物媒体地址，供预览；不受 allow_view_log_details 限制
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preview_urls: Vec<String>,
    /// 任务是否已终结(1=已终结, 0=进行中)
    #[sqlx(default)]
    pub is_completed: i64,
    /// 视频模型输入是否包含视频(1=含视频, 0=无视频)
    #[sqlx(default)]
    pub has_video: i64,
    /// 模型按次卡券抵扣次数（0=未使用，1=按次抵扣1次）
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub voucher_count_deduct: i64,
    pub created_at: DbTs,
}

#[derive(Debug, Deserialize, Clone)]
pub struct TaskLogQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub user_id: Option<String>,
    pub user_group: Option<String>,
    /// 类型筛选: chat / image / video
    pub action_type: Option<String>,
    pub model: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub log_id: Option<String>,
    pub task_id: Option<String>,
    pub token_kid: Option<String>,
    pub search_keyword: Option<String>,
    pub status: Option<String>,
    pub known_total: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct TaskLogListResponse {
    pub data: Vec<TaskLog>,
    pub total: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processing_count: Option<i64>,
    pub allow_details: bool,
}

/// 纯用户端任务列表查询参数（白名单：物理不含 user_id / user_group 等管理端入参）
#[derive(Debug, Deserialize, Clone)]
pub struct UserTaskLogQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    /// 类型筛选: chat / image / video
    pub action_type: Option<String>,
    pub model: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub log_id: Option<String>,
    pub task_id: Option<String>,
    pub token_kid: Option<String>,
    pub search_keyword: Option<String>,
    pub status: Option<String>,
    pub known_total: Option<i64>,
}

/// 纯用户端任务列表行（白名单 DTO：编译期物理排除渠道、子渠道、规则 ID、HA、管理员备注、厂商排查 ID 等管理端内部字段）
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct UserTaskLog {
    pub id: i64,
    #[sqlx(default)]
    pub log_id: Option<String>,
    pub user_id: String,
    /// 0=个人消费
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub team_id: i64,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_name: Option<String>,
    /// 团队内调用身份："owner"=团队创建者，"member"=团队成员（仅 team_id > 0）
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_role: Option<String>,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub team_disbanded: i64,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub team_member_left: i64,
    pub model: String,
    pub endpoint: String,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    #[sqlx(default)]
    pub cached_tokens: i64,
    pub cost: f64,
    pub latency_ms: i64,
    pub status_code: i64,
    #[sqlx(default)]
    pub error_message: Option<String>,
    /// 仅用于在内存抽取 preview_urls 后清空，绝不序列化下发
    #[sqlx(default)]
    #[serde(skip_serializing)]
    pub response_content: Option<String>,
    /// 仅失败行在服务端抽取真实映射模型用于错误文本还原，绝不序列化下发
    #[sqlx(default)]
    #[serde(skip_serializing)]
    pub upstream_model: Option<String>,
    /// 列表结算标记（不传 billing_detail 全文）
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_false")]
    pub billing_failed: bool,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_false")]
    pub billing_frozen: bool,
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_false")]
    pub billing_present: bool,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_nickname: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_uid: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_name: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_kid: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_type: Option<String>,
    /// 列表直接返回产物媒体地址，供预览；不受 allow_view_log_details 限制
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preview_urls: Vec<String>,
    /// 任务是否已终结（仅用于后端脱敏判断，不序列化）
    #[sqlx(default)]
    #[serde(skip_serializing)]
    pub is_completed: i64,
    /// 视频模型输入是否包含视频(1=含视频, 0=无视频)
    #[sqlx(default)]
    pub has_video: i64,
    /// 模型按次卡券抵扣次数（0=未使用，1=按次抵扣1次）
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub voucher_count_deduct: i64,
    pub created_at: DbTs,
}

#[derive(Debug, Serialize)]
pub struct UserTaskLogListResponse {
    pub data: Vec<UserTaskLog>,
    pub total: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processing_count: Option<i64>,
    pub allow_details: bool,
}
