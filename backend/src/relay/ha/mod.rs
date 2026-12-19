/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 高可用（HA）failover 策略：端点只碰 [`HaAttempt`] + 少量选渠/落库辅助。
//! 语义：仅当「插件启用 AND 令牌 high_availability≠0」时可选 HA 组并做子渠切换。
//!
//! 终态对齐规则：
//! - **全部上游失败**：客户端错误 + 日志的 status/error/`channel_config_id` 按规则 `err`（首败/末败）
//! - **某次成功**：日志 channel_id / `channel_config_id` / 上游 URL 使用**成功那一次**的子渠
//! - HA 中间失败不 UPDATE `logs`；环结束一次记账；插件表 `ha_usage_logs` 记全量子渠过程
//! - 展示用 YID：读路径 JOIN `channel_configs`，日志表不落 `yid` 列
//! - 展示用 HA：写路径快照 `logs.is_ha`（见 [`channel_is_ha_flag`]），禁止 JOIN 当前 `channels.provider_type`
//! - **墙钟预算**（仅 failover 开启）：备渠切换受规则 `budget` 约束，避免嵌套转发被入口 Nginx 切成 504 HTML
//! - **终态错误**：规则 `err=first` 对外首败；`err=last` 对外末次上游失败；`ha_usage_logs` 仍记全过程
//! - **停切原因**：写入末次 `attempts[].end`（无新列），解释未打满最大尝试的原因

mod attempt;
mod bill;
mod health;
mod rpm;
pub mod rule;

pub use attempt::{DispatchError, resolve_budget_secs, HaAttempt, HaFailBuf, HaPoolSnap, HaTimeoutCtx};
pub(crate) use bill::DispatchEvidence;
pub use bill::{FailBill, HaBillCtx};
pub use health::{
    build_ha_async_snap, channel_is_ha_flag, check_asset_domains, classify_node_in,
    ha_sub_channel_key, is_melted_down, mark_node_selected_in, on_async_task_failed,
    record_async_poll_auth_failure, record_ha_async_attempts, resolve_log_config_id,
    scrub_failed_channels, yid_label, AssetDomainHit, AsyncFailRetryPlan, HaNodeKind, HaNodeState,
    HaSubTier, SubKeyBuf, ASSET_DOMAIN_CLIENT_MSG, ASSET_DOMAIN_DISABLE_CODE,
};
pub(crate) use health::{
    clear_melted_and_wake, confirm_selected_node_success, ha_config_id_from_aid, insert_hard_melted,
    is_ha_aid, resolve_config_id, retire_all_failed_channels, retire_failed_channel,
    retain_melted_and_wake,
};
pub use rpm::{
    effective_queue_wait_secs, engine_overloaded_429, sub_rpm_record_in, sub_rpm_remaining_in,
    try_reserve_earliest_rpm_slot_in, RpmReservationGuard, SubRpmKey,
};

#[cfg(test)]
mod tests;
