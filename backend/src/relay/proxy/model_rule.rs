/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::AppState;

/// 请求内已锁定峰谷的计费规则；HA 环外建一份，`billing_rule_id` 未变则免重复查库。
pub type BillingRuleCache = Option<(i64, crate::models::BillingRule)>;

/// 查询模型关联计费规则并锁定峰谷倍率；`cache` 命中同 `billing_rule_id` 则直接借用复用。
pub async fn get_model_billing_rule<'a>(
    state: &AppState,
    db_model: Option<&crate::models::Model>,
    cache: &'a mut BillingRuleCache,
) -> Option<&'a crate::models::BillingRule> {
    let rule_id = db_model?.billing_rule_id?;
    if cache.as_ref().is_none_or(|(id, _)| *id != rule_id) {
        let mut rule: crate::models::BillingRule = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM billing_rules WHERE id = ? AND is_active = 1"),
        )
        .bind(rule_id)
        .fetch_optional(&state.db.pool)
        .await
        .unwrap_or(None)?;

        let default_site_tz =
            crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
        rule.lock_time_multiplier(&default_site_tz);
        *cache = Some((rule_id, rule));
    }
    cache.as_ref().map(|(_, r)| r)
}

/// 异步任务结算/轮询定位模型：优先按提交时记录的 `mid` 精确定位，不过滤启用/上架（任务进行中模型被禁用或下架仍按原模型结算，
/// 同 `model_id` 多变体不会串价）；无 `mid`（升级前旧记录）或已删除时回退 `find_active_model_exact`。
pub async fn find_task_model(
    state: &AppState,
    model_mid: &str,
    model_id: &str,
    category: Option<&str>,
    channel: Option<&crate::models::Channel>,
) -> Option<crate::models::Model> {
    if !model_mid.is_empty() {
        if let Some(m) = sqlx::query_as(&state.db.format_query(
            "SELECT m.*, t.name AS type_name FROM models m LEFT JOIN model_types t ON m.type_id = t.id WHERE m.mid = ? LIMIT 1",
        ))
        .bind(model_mid)
        .fetch_optional(&state.db.pool)
        .await
        .unwrap_or(None)
        {
            return Some(m);
        }
    }
    find_active_model_exact(state, model_id, category, channel).await
}

/// 按 model_id 查找活跃模型，可选传入 category 以区分同名但不同类型的模型。
/// category: Some("图片") / Some("视频") / Some("聊天") / None（不限类型）
pub async fn find_active_model_exact(
    state: &AppState,
    model_id: &str,
    category: Option<&str>,
    channel: Option<&crate::models::Channel>,
) -> Option<crate::models::Model> {
    // category 过滤条件（参数化绑定防止 SQL 注入）
    let cat_filter = if category.is_some() {
        " AND t.name = ?"
    } else {
        ""
    };

    let volc_filter = crate::api::models::volc_preset_hide_sql(state, "m.mid", true).await;

    // 1. 获取所有匹配的活跃模型候选（ORDER BY m.id 保证多候选时返回顺序确定性；同步剔除已关闭插件的 MediaKit 预置模型，避免遮蔽同 model_id 的模型源或自建模型）
    let sql = format!(
        "SELECT m.*, t.name AS type_name FROM models m LEFT JOIN model_types t ON m.type_id = t.id WHERE m.model_id = ? AND m.is_active = 1 AND m.is_listed = 1{}{} ORDER BY m.id",
        cat_filter, volc_filter
    );
    let formatted_sql = state.db.format_query(&sql);
    let mut query = sqlx::query_as(&formatted_sql).bind(model_id);
    if let Some(cat) = category {
        query = query.bind(cat);
    }
    let mut candidates: Vec<crate::models::Model> =
        query.fetch_all(&state.db.pool).await.unwrap_or_default();

    if candidates.is_empty() && category.is_some() {
        let fallback_sql = format!(
            "SELECT m.*, t.name AS type_name FROM models m LEFT JOIN model_types t ON m.type_id = t.id WHERE m.model_id = ? AND m.is_active = 1 AND m.is_listed = 1{} ORDER BY m.id",
            volc_filter
        );
        candidates = sqlx::query_as(&state.db.format_query(&fallback_sql))
            .bind(model_id)
            .fetch_all(&state.db.pool)
            .await
            .unwrap_or_default();
    }

    if candidates.is_empty() {
        return None;
    }

    // 2. 如果提供了渠道，优先匹配渠道模型列表命中的候选（兼容历史配置存 mid 或 model_id）
    if let Some(ch) = channel {
        let ch_models = ch.get_models();
        if let Some(idx) = candidates
            .iter()
            .position(|m| ch_models.contains(&m.mid) || ch_models.contains(&m.model_id))
        {
            return Some(candidates.swap_remove(idx));
        }
    }

    // 3. 默认返回第一个（ORDER BY m.id 保证确定性）
    candidates.into_iter().next()
}
