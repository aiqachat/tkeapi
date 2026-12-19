/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::error::AppResult;
use crate::models::{ApiToken, Channel};
use crate::AppState;
use std::sync::Arc;

/// 渠道选择（支持透传 Model 实体，提取其 mid 规避 select_channel 内部的查表动作）。
/// `log_miss`: 选渠失败时是否写入日志。failover 循环中若已有上游错误应传 false，终态为无可用渠道时传 true。
/// `action_type`: 调用方已知类别，选渠失败落库时透传。
pub async fn select_channel_with_db(
    state: &Arc<AppState>,
    token: &ApiToken,
    model: &str,
    ctx: &UserContext,
    endpoint: &str,
    db_model: Option<&crate::models::Model>,
    exclude_aids: &[String],
    log_miss: bool,
    action_type: Option<&str>,
    ha_pool: &mut Option<crate::relay::ha::HaPoolSnap>,
) -> AppResult<Channel> {
    if let Some(m) = db_model {
        crate::relay::channel_quota::note_model_pre_deduction(model, m.pre_deduction);
    }
    let mids = db_model.map(|m| std::slice::from_ref(&m.mid));

    // API接口托管路由：令牌开启「仅自用托管(1)」或「托管优先回退站点(2)」时，先从用户个人智能路由选渠
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
    let mut selected: Option<AppResult<Channel>> = None;
    #[cfg(feature = "commercial_plugins")]
    if token.hosting_route_mode == 1 || token.hosting_route_mode == 2 {
        match crate::api::plugins::api_hosting::select_self_hosting_channel(
            state,
            token,
            &ctx.user_group,
            ctx.level_id.parse().ok(),
            model,
            mids.unwrap_or(&[]),
            exclude_aids,
        )
        .await
        {
            Ok(Some(ch)) => return Ok(ch),
            Ok(None) if token.hosting_route_mode == 1 => {
                selected = Some(Err(crate::error::AppError::NotFound(format!(
                    "当前个人托管路由中无可用账号支持模型: {}",
                    model
                ))));
            }
            Err(e) if token.hosting_route_mode == 1 => selected = Some(Err(e)),
            // hosting_route_mode == 2：自用托管无可用节点或异常，平滑回退至站点公共渠道池
            Ok(None) | Err(_) => {}
        }
    }

    let result = match selected {
        Some(res) => res,
        None => {
            crate::relay::router::select_channel(
                state,
                model,
                &ctx.user_group,
                &ctx.level_id,
                exclude_aids,
                mids,
                ha_pool,
                Some((token.user_id.as_str(), token.team_id)),
            )
            .await
        }
    };
    if let Err(ref e) = result {
        if log_miss {
            let msg = e.message();
            record_error_log(
                state,
                token,
                None,
                model,
                e.http_status(),
                endpoint,
                action_type.unwrap_or_default(),
                &msg,
            )
            .await;
        }
    }
    result
}
