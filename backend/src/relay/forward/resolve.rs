/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 转发规则解析、EID 快照查询与渠道域名智能推断。

use super::{
    collect_rewrites, default_openai_forward, make_forward, parse_forward_config, path_accept_hit,
    path_matches, path_passthrough_hit, ResolvedForward,
};
use crate::AppState;

// ── 转发规则解析 ──────────────────────────────────────────────

fn effective_forward_mid(m: &crate::models::Model) -> String {
    m.library_mid.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&m.mid).to_string()
}

#[inline]
fn is_tkeapi_config(config: &serde_json::Value) -> bool {
    config
        .get("target_type")
        .and_then(|v| v.as_str())
        .is_some_and(|s| s.trim() == "tkeapi")
}

/// 判断转发规则是否属于「TKEAPI 模型源直通」规则（匹配 `rule_type` 或 `config_json.target_type`）。
#[inline]
pub fn is_tkeapi_forward_rule(rule_type: &str, config_json: &str) -> bool {
    rule_type.trim() == "tkeapi"
        || serde_json::from_str::<serde_json::Value>(config_json)
            .ok()
            .is_some_and(|v| is_tkeapi_config(&v))
}

/// 构造「TKEAPI 模型源直通」转发配置（供生产中继兜底与渠道测试共用，零临时 JSON 分配）。
pub fn build_tkeapi_passthrough_forward(
    request_path: &str,
    model_id: &str,
    model: Option<&crate::models::Model>,
) -> ResolvedForward {
    let mut resolved = make_forward(
        "tkeapi",
        &super::rewrite_tkeapi_path_model_placeholder(request_path, model_id),
        "bearer",
    );
    resolved.poll_path = Some("/v1/tasks/${task_id}".to_string());
    resolved.mid = model.map(effective_forward_mid);
    resolved
}

/// 单条规则对当前入口的匹配分。
/// 3：path_passthrough / path_accept，或非 OpenAI 入口精确命中某条 path_rewrite。
/// 2：OpenAI 入口且规则为纯透传（old==new）。
/// 1：OpenAI 兼容入口上的转换规则。规则未声明的其它路径为 0，调用方拦截。
pub(crate) fn score_forward_config(
    config: &serde_json::Value,
    request_path: &str,
    openai_path: &str,
) -> u8 {
    if is_tkeapi_config(config)
        || path_passthrough_hit(config, request_path)
        || path_accept_hit(config, request_path)
    {
        return 3;
    }
    let req_clean = request_path.trim_start_matches('/');
    let openai_clean = openai_path.trim_start_matches('/');
    let is_openai_req = req_clean == openai_clean || req_clean.ends_with(openai_clean);
    let mut max_s = 0u8;
    for (old_path, new_path) in collect_rewrites(config) {
        let old_clean = old_path.trim_start_matches('/');
        let new_clean = new_path.trim_start_matches('/');
        let rule_supports_openai =
            old_clean.is_empty() || old_clean == openai_clean || openai_clean.ends_with(old_clean);
        let match_new = path_matches(request_path, new_path);
        let match_old = path_matches(request_path, old_path);
        let s = if !is_openai_req && (match_new || match_old) {
            3
        } else if is_openai_req && rule_supports_openai && old_clean == new_clean {
            2
        } else if is_openai_req && rule_supports_openai {
            1
        } else {
            0
        };
        if s > max_s {
            max_s = s;
            if max_s == 3 {
                break;
            }
        }
    }
    max_s
}

/// 根据模型 ID、请求类别、入口路径，从 DB 查找匹配的转发规则。
///
/// 逻辑：
/// 1. 查 models 表取 forward_rule_ids（JSON 数组如 [1,5,8]）
/// 2. 查 forward_rules 表，筛选 category 匹配且 is_active=1
/// 3. 如果有多条同类别规则，从 config_json.path_rewrite.old 匹配入口路径
/// 4. 找不到 → 返回 None，调用方按 OpenAI 格式透传
///
/// db_model: 调用方已查询的模型记录（如来自 check_access_with_model），避免重复查 models 表。
///           传 None 时内部自行查询。
pub async fn resolve_forward_rule(
    state: &AppState,
    model_id: &str,
    category: &str,
    request_path: &str,
    channel: Option<&crate::models::Channel>,
    db_model: Option<&crate::models::Model>,
) -> Option<ResolvedForward> {
    // 根据模型类别定义标准的 OpenAI 基准路径
    let openai_path = crate::relay::proxy::category_endpoint(Some(category));

    // 1. 复用调用方已查询的 Model，或自行查库
    let owned_model;
    let model = if let Some(m) = db_model {
        m
    } else {
        owned_model =
            crate::relay::proxy::find_active_model_exact(state, model_id, Some(category), channel)
                .await;
        match owned_model.as_ref() {
            Some(m) => m,
            None => {
                crate::relay_debug!("[Forward] 未找到模型 模型='{}' 类别={}", model_id, category);
                return None;
            }
        }
    };

    let rule_ids_str = model.forward_rule_ids.as_deref().unwrap_or("[]");
    let rule_ids: Vec<i64> = serde_json::from_str(rule_ids_str).unwrap_or_default();

    // 2. 查所有关联的转发规则（= ANY($1) 固定单条 SQL，避免动态拼 IN 占位符挤占连接池 Prepared Statement 缓存）
    let mut rules: Vec<crate::models::ForwardRule> = Vec::new();
    if !rule_ids.is_empty() {
        rules = sqlx::query_as::<_, crate::models::ForwardRule>(
            "SELECT * FROM forward_rules WHERE id = ANY($1) AND is_active = 1",
        )
        .bind(&rule_ids)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();
        if rules.is_empty() {
            crate::relay_debug!(
                "[Forward] 未找到规则 模型='{}' 规则IDs={:?}",
                model_id,
                rule_ids
            );
        }
    } else {
        crate::relay_debug!("[Forward] 未绑定规则 模型='{}' (按协议回退)", model_id);
    }

    // 3. 按 category 筛选（兼容绑定了「媒体工具」或全品类「通用」规则的模型）
    let category_matched: Vec<&crate::models::ForwardRule> = rules
        .iter()
        .filter(|r| {
            r.category == category
                || r.category == "媒体工具"
                || r.category == "通用"
        })
        .collect();

    let candidates = if category_matched.is_empty() {
        rules.iter().collect::<Vec<_>>()
    } else {
        category_matched
    };

    // 4. 按精确度打分匹配：当模型绑定了多条规则时，优先选择与请求路径最精确匹配的规则
    //    3 分 — path_passthrough / path_accept，或原生路径精确命中 path_rewrite
    //    2 分 — OpenAI 请求 + 规则为纯透传(old==new)
    //    1 分 — OpenAI 兼容入口上的转换规则。未声明的路径为 0，不放行
    //    渠道感知隔离（防混挂断流）：
    //    - 命中 TKEAPI 托管渠道时：仅走 `target_type == "tkeapi"` 直通规则（模型仅绑官方规则时自动兜底直通，不拿官方签名打上游 TKEAPI）；
    //    - 命中非托管渠道时：优先匹配常规官方/兼容规则，`tkeapi` 直通仅在无其他匹配规则时作为兜底，绝不劫持官方转换规则。
    let is_tkeapi_managed = channel.is_some_and(crate::models::Channel::is_tkeapi_model_source_managed);
    let mut best: Option<&crate::models::ForwardRule> = None;
    let mut best_score: u8 = 0;
    let mut tkeapi_fallback: Option<&crate::models::ForwardRule> = None;
    for rule in &candidates {
        if let Ok(config) = serde_json::from_str::<serde_json::Value>(&rule.config_json) {
            let is_tkeapi_rule = rule.rule_type.trim() == "tkeapi" || is_tkeapi_config(&config);
            if is_tkeapi_managed {
                if !is_tkeapi_rule {
                    continue;
                }
                best = Some(rule);
                break;
            }
            if channel.is_some() && is_tkeapi_rule {
                if tkeapi_fallback.is_none() {
                    tkeapi_fallback = Some(rule);
                }
                continue;
            }
            let score = score_forward_config(&config, request_path, openai_path);

            if score > best_score {
                best_score = score;
                best = Some(rule);
                if score == 3 {
                    break;
                }
            }
        }
    }
    if best.is_none() {
        best = tkeapi_fallback;
    }
    let resolved = if let Some(rule) = best {
        // 5. 统一通过 parse_forward_config 解析 config_json → ResolvedForward
        let config: serde_json::Value = serde_json::from_str(&rule.config_json).unwrap_or_default();
        let mut r = parse_forward_config(
            &config,
            openai_path,
            request_path,
            &rule.eid,
            Some(effective_forward_mid(model)),
        );
        if r.target_type == "tkeapi" {
            r.upstream_path =
                super::rewrite_tkeapi_path_model_placeholder(&r.upstream_path, model_id);
        }
        r
    } else if is_tkeapi_managed {
        // 模型原绑官方规则并挂载了 TKEAPI 托管渠道（未显式附加直通规则）：自动兜底 TKEAPI 直通
        build_tkeapi_passthrough_forward(request_path, model_id, Some(model))
    } else {
        // 如果未找到与请求路径严格匹配的规则，则拒绝匹配（不再兜底回落到第一条规则）
        return None;
    };
    let asset_convert_label = if resolved.upstream_asset_convert {
        format!(
            "上游(绑定#{})",
            resolved.upstream_asset_binding_id.unwrap_or(0)
        )
    } else if resolved.asset_convert {
        format!("true({})", resolved.asset_convert_ns)
    } else {
        "false".to_string()
    };
    crate::relay_debug!(
        "[Forward] 命中规则 模型='{}' 路径={} 名称='{}' EID={}: 目标类型={} 上游路径={} 鉴权类型={} \
         素材转换={} 轮询路径={:?} 素材审核={} \
         级联={} 快返={} 裁剪480={} 提示词转换={} 关联MID='{}'",
        model_id,
        request_path,
        best.map(|r| r.name.as_str()).unwrap_or("TKEAPI直通兜底"),
        best.map(|r| r.eid.as_str()).unwrap_or(""),
        resolved.target_type,
        resolved.upstream_path,
        resolved.auth_type,
        asset_convert_label,
        resolved.poll_path,
        resolved.asset_moderation,
        resolved.is_cascade,
        resolved.fast_response,
        resolved.crop_480p,
        resolved.content_to_prompt,
        model.mid
    );
    Some(resolved)
}

/// 按 EID 直接查询转发规则（任务在途轮询快照优先机制）。
/// 当任务已记录 forward_eid 时优先调用，避免模型/子渠热切换对在途任务造成干扰。
pub async fn resolve_forward_rule_by_eid(
    state: &AppState,
    eid: &str,
    category: &str,
    request_path: &str,
    db_model: Option<&crate::models::Model>,
) -> Option<ResolvedForward> {
    let eid_trimmed = eid.trim();
    if eid_trimmed.is_empty() {
        return None;
    }
    let query_str = state.db.format_query(
        "SELECT eid, config_json FROM forward_rules WHERE eid = ? AND is_active = 1 LIMIT 1",
    );
    let (rule_eid, config_json): (String, String) = sqlx::query_as(&query_str)
        .bind(eid_trimmed)
        .fetch_optional(&state.db.pool)
        .await
        .ok()??;

    let openai_path = crate::relay::proxy::category_endpoint(Some(category));
    let config: serde_json::Value = serde_json::from_str(&config_json).unwrap_or_default();
    Some(parse_forward_config(
        &config,
        openai_path,
        request_path,
        &rule_eid,
        db_model.map(effective_forward_mid),
    ))
}

/// 快速检查模型是否绑定了转发规则（不做路径匹配）。
/// 配合 resolve_forward_rule 使用：当 resolve 返回 None 时，
/// 若此函数返回 true 说明模型绑定了规则但入口路径不匹配，应拒绝请求。
pub async fn model_has_forward_rules(
    state: &AppState,
    model_id: &str,
    db_model: Option<&crate::models::Model>,
) -> bool {
    if let Some(m) = db_model {
        return m
            .forward_rule_ids
            .as_deref()
            .and_then(|s| serde_json::from_str::<Vec<i64>>(s).ok())
            .is_some_and(|arr| !arr.is_empty());
    }

    let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
    let sql = format!(
        "SELECT forward_rule_ids FROM models WHERE model_id = ? AND is_active = 1 AND is_listed = 1{volc_filter}"
    );
    let ids: Option<String> = sqlx::query_scalar(&state.db.format_query(&sql))
        .bind(model_id)
        .fetch_optional(&state.db.pool)
        .await
        .unwrap_or(None);

    match ids {
        Some(s) => {
            let arr: Vec<i64> = serde_json::from_str(&s).unwrap_or_default();
            !arr.is_empty()
        }
        None => false,
    }
}

/// 记录转发规则不支持并返回 400 错误（统一收敛各路由，杜绝重复代码）
pub async fn record_unsupported_forward_error(
    state: &std::sync::Arc<AppState>,
    token: &crate::models::ApiToken,
    channel: &crate::models::Channel,
    model: &str,
    raw_path: &str,
    category: &str,
) -> crate::error::AppError {
    let msg = format!("模型 '{}' 不支持当前接口，请检查模型对应的转发规则", model);
    crate::relay::proxy::record_error_log(
        state,
        token,
        Some(channel),
        model,
        400,
        raw_path,
        category,
        &msg,
    )
    .await;
    crate::error::AppError::BadRequest(msg)
}

/// 根据渠道 base_url 修正已解析的 target_type。
/// 当转发规则返回默认的 "openai" 但实际渠道有特殊约束时，覆盖为精确的 target_type。
/// 例如 APIMart（api.apimart.ai）的 size 仅接受比例格式，需识别为 "apimart"。
pub fn refine_target_type(resolved: &mut ResolvedForward, base_url: &str) {
    if resolved.target_type == "openai" {
        let url_lower = base_url.to_lowercase();
        if url_lower.contains("apimart.ai") {
            resolved.target_type = "apimart".to_string();
        }
    }
}

/// 统一解析或推断转发规则（收口 `video`、`image`、`audio`、`generic` 四大入口的重复模板）：
/// 1. 优先查 DB 匹配的转发规则（`resolve_forward_rule`）
/// 2. 未命中时：若模型已绑定规则但当前请求路径不匹配，记录 400 错误日志并拦截
/// 3. 未绑定规则时：按渠道 `base_url` 自动推断转发配置（`infer_forward_from_base_url`）
/// 4. 统一执行 `refine_target_type` 修正特殊渠道的 `target_type`
#[allow(clippy::too_many_arguments)]
pub async fn resolve_or_infer_forward(
    state: &std::sync::Arc<AppState>,
    token: &crate::models::ApiToken,
    channel: &crate::models::Channel,
    model: &str,
    category: &str,
    request_path: &str,
    raw_path: &str,
    db_model: Option<&crate::models::Model>,
) -> Result<ResolvedForward, crate::error::AppError> {
    let mut resolved = match resolve_forward_rule(
        state,
        model,
        category,
        request_path,
        Some(channel),
        db_model,
    )
    .await
    {
        Some(r) => r,
        None => {
            if model_has_forward_rules(state, model, db_model).await {
                return Err(record_unsupported_forward_error(
                    state, token, channel, model, raw_path, category,
                )
                .await);
            }
            infer_forward_from_base_url(&channel.base_url, category, db_model)
        }
    };
    refine_target_type(&mut resolved, &channel.base_url);
    Ok(resolved)
}

/// 渠道已绑定插件上游时覆盖转发目标（选流细节在插件内）。
pub fn apply_channel_provider(resolved: &mut ResolvedForward, ch: &crate::models::Channel) {
    #[cfg(feature = "plugin_comfyui")]
    crate::api::plugins::comfyui_bridge::apply_forward_provider(resolved, ch);
    #[cfg(not(feature = "plugin_comfyui"))]
    let _ = (resolved, ch);
}

// ── 域名智能推断（无转发规则时的自动识别）─────────────────────

/// 根据 channel base_url 域名自动推断正确的转发配置。
/// 当模型未绑定转发规则时使用，避免把火山/Google/Anthropic 请求
/// 错误地按 OpenAI 路径透传。
pub fn infer_forward_from_base_url(
    base_url: &str,
    category: &str,
    db_model: Option<&crate::models::Model>,
) -> ResolvedForward {
    #[cfg(not(feature = "plugin_volcengine_enhance"))]
    let _ = db_model;
    let url_lower = base_url.to_lowercase();

    // 阿里百炼 DashScope（含专属业务空间 *.maas.aliyuncs.com）
    if super::is_dashscope_base_url(&url_lower) {
        return match category {
            "视频" => {
                let mut r = make_forward(
                    "dashscope",
                    "/api/v1/services/aigc/video-generation/video-synthesis",
                    "bearer",
                );
                r.poll_path = Some("/api/v1/tasks/${task_id}".to_string());
                r
            }
            "图片" => make_forward(
                "dashscope_image",
                "/api/v1/services/aigc/multimodal-generation/generation",
                "bearer",
            ),
            "音频" => {
                let is_audio_gen = db_model.is_some_and(|m| {
                    m.model_id.contains("tts-next")
                        || m.feature_attributes
                            .as_deref()
                            .is_some_and(|a| a.contains("音频生成"))
                });
                make_forward(
                    if is_audio_gen {
                        "dashscope_audio_gen"
                    } else {
                        "dashscope_tts"
                    },
                    "/api/v1/services/audio/tts/SpeechSynthesizer",
                    "bearer",
                )
            }
            "向量" => make_forward("openai", "/compatible-mode/v1/embeddings", "bearer"),
            "排序" => make_forward("openai", "/compatible-api/v1/reranks", "bearer"),
            _ => default_openai_forward(match category {
                "聊天" => "/v1/chat/completions",
                "图片" => "/v1/images/generations",
                _ => "/v1/chat/completions",
            }),
        };
    }

    #[cfg(feature = "plugin_volcengine_enhance")]
    if let Some(r) = crate::api::plugins::infer_volc_media_enhance(&url_lower, db_model) {
        return r;
    }

    // 火山豆包语音合成 / 音频生成（openspeech.bytedance.com，独立域名）
    // 必须优先于通用 volcengine 匹配；音频生成模型走 /api/v3/tts/create
    if url_lower.contains("openspeech.bytedance.com") {
        let is_audio_gen = db_model.is_some_and(|m| {
            m.model_id.eq_ignore_ascii_case("seed-audio-1.0")
                || m.feature_attributes
                    .as_deref()
                    .is_some_and(|a| a.contains("音频生成"))
        });
        return if is_audio_gen {
            make_forward("volcengine_audio_gen", "/api/v3/tts/create", "volcengine_tts")
        } else {
            make_forward(
                "volcengine_tts",
                "/api/v3/tts/unidirectional/sse",
                "volcengine_tts",
            )
        };
    }

    // 即梦AI（火山引擎 CV 视觉服务）
    // 注意：visual.volcengineapi.com 包含 "volcengine" 子串，必须优先于火山方舟通用匹配
    if url_lower.contains("visual.volcengineapi.com") {
        return match category {
            "图片" => make_forward("jimeng_image", "/", "jimeng"),
            "视频" => make_forward("jimeng_video", "/", "jimeng"),
            _ => default_openai_forward("/v1/chat/completions"),
        };
    }

    if url_lower.contains("volces.com") || url_lower.contains("volcengine") {
        match category {
            "图片" => make_forward("volcengine_image", "/api/v3/images/generations", "bearer"),
            "视频" => make_forward("volcengine", "/api/v3/contents/generations/tasks", "bearer"),
            "3D" => make_forward("volcengine_3d", "/api/v3/contents/generations/tasks", "bearer"),
            "向量" => make_forward("openai", "/api/v3/embeddings/multimodal", "bearer"),
            _ => make_forward("volcengine_chat", "/api/v3/chat/completions", "bearer"),
        }
    } else if url_lower.contains("googleapis.com") || url_lower.contains("generativelanguage") {
        let tt = if category == "图片" {
            "gemini_image"
        } else {
            "gemini"
        };
        make_forward(tt, "/v1beta/models/${model}:generateContent", "query_key")
    } else if url_lower.contains("anthropic.com") {
        make_forward("anthropic", "/v1/messages", "x-api-key")
    } else if url_lower.contains("klingai.com") {
        match category {
            "视频" => make_forward("kling_video", "/text-to-video/${model}", "bearer"),
            "图片" => make_forward("kling", "/v1/images/generations", "bearer"),
            _ => default_openai_forward("/v1/chat/completions"),
        }
    } else if url_lower.contains("vidu.") {
        match category {
            "视频" => {
                let mut r = make_forward("vidu", "/ent/v2/img2video", "token");
                r.poll_path = Some("/ent/v2/tasks/${task_id}/creations".to_string());
                r
            }
            _ => default_openai_forward("/v1/chat/completions"),
        }
    } else if url_lower.contains("minimaxi.com") {
        match category {
            "视频" => {
                let mut r = make_forward("minimax_video", "/v2/video_generation", "bearer");
                r.poll_path = Some("/v2/query/video_generation/${task_id}".to_string());
                r
            }
            "图片" => make_forward("minimax_image", "/v1/image_generation", "bearer"),
            _ => default_openai_forward("/v1/chat/completions"),
        }
    } else if url_lower.contains("atptoken.ai") {
        if category == "视频" {
            let mut r = make_forward(
                "atp_video",
                "/omni/media/v1/contents/generations/tasks",
                "bearer",
            );
            r.poll_path = Some("/omni/media/v1/contents/generations/tasks/${task_id}".to_string());
            r
        } else {
            default_openai_forward(crate::relay::proxy::category_endpoint(Some(category)))
        }
    } else if url_lower.contains("arklin.cn") {
        if category == "视频" {
            let mut r = make_forward("arklin_video_sr", "/v1/generate", "bearer");
            r.poll_path = Some("/v1/task/${task_id}".to_string());
            r
        } else {
            default_openai_forward(crate::relay::proxy::category_endpoint(Some(category)))
        }
    } else if url_lower.contains("mps.") && url_lower.contains("tencentcloudapi.com") {
        match category {
            "图片" => make_forward("tencent_mps_image", "/", "tencent_mps"),
            _ => default_openai_forward("/v1/chat/completions"),
        }
    } else if url_lower.contains("tencentcloudapi.com") {
        match category {
            "图片" => make_forward("tencent_vod_image", "/", "tencent_vod"),
            "视频" => make_forward("tencent_vod_video", "/", "tencent_vod"),
            _ => default_openai_forward("/v1/chat/completions"),
        }
    } else if url_lower.contains("queue.fal.run") {
        // 无规则时与内置 MiniMax 参考生视频路径一致
        if category == "视频" {
            let mut r = make_forward("fal_video", "/minimax/${model}/reference-to-video", "key");
            r.poll_path = Some("/minimax/${model}/requests/${task_id}/status".to_string());
            r
        } else {
            default_openai_forward(crate::relay::proxy::category_endpoint(Some(category)))
        }
    } else {
        default_openai_forward(crate::relay::proxy::category_endpoint(Some(category)))
    }
}
