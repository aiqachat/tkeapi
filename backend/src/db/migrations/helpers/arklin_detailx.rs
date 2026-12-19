/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 历史冻结迁移 `ledger/19_totp_covering_teams.rs` 的兼容空桩。
//!
//! 私有视频超分预设模型、服务商、转发规则与计费规则已迁至商业版插件
//! `api::plugins::commercial_preset_models`，默认初始化不再写入任何相关数据。

pub(crate) async fn seed_arklin_detailx(_pool: &sqlx::PgPool) -> anyhow::Result<()> {
    Ok(())
}
