/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

interface LogExportField {
  key: string;
  labelKey: string;
  label: string;
}

/** 与后端 `LOG_EXPORT_COLUMNS` 顺序及 key 严格对齐（热表与归档日志导出单一事实来源） */
export const LOG_EXPORT_FIELDS: readonly LogExportField[] = [
  { key: 'created_at', labelKey: 'logs.time', label: '时间' },
  { key: 'log_id', labelKey: 'logs.export_field_log_id', label: '日志ID' },
  { key: 'task_id', labelKey: 'logs.export_field_task_id', label: '任务ID' },
  { key: 'upstream_request_id', labelKey: 'logs.upstream_request_id', label: '厂商排查ID' },
  { key: 'id', labelKey: 'logs.export_field_id', label: 'ID' },
  { key: 'channel_group_aid', labelKey: 'logs.export_field_channel_aid', label: '渠道AID' },
  { key: 'channel_name', labelKey: 'logs.export_field_channel_name', label: '渠道名称' },
  { key: 'is_ha', labelKey: 'logs.export_field_channel_ha', label: '渠道HA' },
  { key: 'yid', labelKey: 'logs.export_field_upstream_yid', label: '上游YID' },
  { key: 'sub_channel_name', labelKey: 'logs.export_field_actual_upstream', label: '实际上游' },
  { key: 'user_nickname', labelKey: 'logs.export_field_user_nickname', label: '用户昵称' },
  { key: 'user_uid', labelKey: 'logs.export_field_uid', label: 'UID' },
  { key: 'user_id', labelKey: 'logs.export_field_user_id', label: '用户ID' },
  { key: 'user_admin_remark', labelKey: 'logs.export_field_admin_remark', label: '管理员备注' },
  { key: 'token_id', labelKey: 'logs.export_field_token_id', label: '令牌ID' },
  { key: 'token_name', labelKey: 'logs.token', label: '令牌' },
  { key: 'token_kid', labelKey: 'logs.export_field_token_kid', label: '密钥KID' },
  { key: 'token_ha', labelKey: 'logs.export_field_token_ha', label: '令牌HA' },
  { key: 'token_pg', labelKey: 'logs.export_field_token_pg', label: '令牌PG' },
  { key: 'status_code', labelKey: 'logs.export_field_status_code', label: '状态码' },
  { key: 'model', labelKey: 'logs.model', label: '模型' },
  { key: 'billing_pid', labelKey: 'logs.export_field_billing_pid', label: '计费PID' },
  { key: 'forward_eid', labelKey: 'logs.export_field_forward_eid', label: '转发EID' },
  { key: 'latency_ms', labelKey: 'logs.export_field_latency_ms', label: '耗时(ms)' },
  { key: 'is_stream', labelKey: 'logs.type', label: '类型' },
  { key: 'total_tokens', labelKey: 'logs.export_field_total_tokens', label: '总Tokens' },
  { key: 'prompt_tokens', labelKey: 'logs.export_field_prompt_tokens', label: '输入Tokens' },
  { key: 'completion_tokens', labelKey: 'logs.export_field_completion_tokens', label: '输出Tokens' },
  { key: 'cached_tokens', labelKey: 'logs.export_field_cached_tokens', label: '缓存Tokens' },
  { key: 'cost', labelKey: 'task_logs.cost', label: '费用' },
  { key: 'billing_detail', labelKey: 'logs.billing_detail', label: '计费明细' },
  { key: 'error_message', labelKey: 'logs.error_msg', label: '错误信息' },
  { key: 'action_type', labelKey: 'logs.export_field_action_type', label: '动作类型' },
  { key: 'endpoint', labelKey: 'logs.export_field_endpoint', label: '请求路径' },
];

export const LOG_EXPORT_ALL_KEYS: string[] = LOG_EXPORT_FIELDS.map((f) => f.key);

/** 归档日志导出字段：前序与热表 1:1 完全对齐，末尾追加冷归档专属 `archived_at` */
export const ARCHIVE_EXPORT_FIELDS: readonly LogExportField[] = [
  ...LOG_EXPORT_FIELDS,
  { key: 'archived_at', labelKey: 'logs.export_field_archived_at', label: '归档时间' },
];

export const ARCHIVE_EXPORT_ALL_KEYS: string[] = ARCHIVE_EXPORT_FIELDS.map((f) => f.key);
