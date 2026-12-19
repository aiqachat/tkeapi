/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::models::ApiToken;
use crate::AppState;
use regex::Regex;
use std::sync::{Arc, LazyLock};

static RE_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(https?://)([^/\s"'\\)\]},]+)"#).unwrap());
static RE_BARE_DOMAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(^|\\[nrt]|\\\\|[^a-z0-9_\\.-])(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+(?:com|cn|net|org|io|ai|co|dev|cloud|top|xyz|cc)(?::\d{2,5})?($|\.(?:[^a-z0-9]|$)|[^a-z0-9_.-])",
    )
    .unwrap()
});
static RE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:sk-[a-z0-9_-]{8,}|tb_acct_[a-z0-9_-]{8,}|AIza[0-9a-z_-]{20,}|AKLT[a-z0-9]{16,}|AKID[0-9a-z]{16,}|LTAI[0-9a-z]{12,}|AKIA[0-9a-z]{16}|ASIA[0-9a-z]{16}|Bearer\s+[a-z0-9._-]{16,})\b").unwrap()
});
static RE_QUERY_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)([?&](?:key|api_key|apikey|access_token|token|secret|x-tos-signature|x-amz-signature|x-cos-security-token|q-signature|signature)=)[^&\s"'\]}),]+"#,
    )
    .unwrap()
});
static RE_PRIVATE_IP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:\b(?:10\.\d{1,3}\.\d{1,3}\.\d{1,3}|127\.\d{1,3}\.\d{1,3}\.\d{1,3}|169\.254\.\d{1,3}\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3}|192\.168\.\d{1,3}\.\d{1,3})(?::\d{1,5})?\b|\[(?:fe80:[0-9a-f:]+|f[cd][0-9a-f]{2}:[0-9a-f:]+|::1)\](?::\d{1,5})?)",
    )
    .unwrap()
});

/// 剥离 API Key 与查询参数中的鉴权密钥（保留 URL 宿主/路径以保留诊断价值及规则匹配）。
pub fn strip_secret_keys(msg: &str) -> String {
    let s = RE_QUERY_KEY.replace_all(msg, "${1}***");
    RE_KEY.replace_all(&s, "***").into_owned()
}

/// 错误信息敏感词脱敏：URL 域名、裸域名、内网 IP 与各类密钥/签名查询参数替换为 ***（URL 保留协议和路径）。
/// 仅用于普通用户端返回和日志展示，管理员端保留原始信息用于排查。
pub fn sanitize_error_message(msg: &str) -> String {
    let s = strip_secret_keys(msg);
    // URL 域名脱敏：https://api.example.com/v1/... → https://***/v1/...
    let result = RE_URL.replace_all(&s, "${1}***");
    let result = RE_BARE_DOMAIN.replace_all(&result, "${1}***${2}");
    // 内网 IP 脱敏，并清理纯文本末尾换行
    RE_PRIVATE_IP.replace_all(&result, "***").trim().to_string()
}

/// 面向普通用户展示的错误文本统一收口：
/// 1. 用户自身 402 预检欠费：保留欠费提示（仅脱敏 URL/Key）；
/// 2. 开启异常映射替换且命中规则：返回脱敏后的精准替换文案并同步可选覆盖状态码；
/// 3. 默认回退：屏蔽系统内部鉴权/欠费/存储桶诊断词（防上游 402 误导自动纠偏为 502）并还原映射后的上游模型名。
pub fn format_user_error_text(
    err: &str,
    is_own_arrears: bool,
    requested_model: &str,
    upstream_model: Option<&str>,
    status_code: &mut i64,
) -> String {
    if is_own_arrears {
        return sanitize_error_message(err);
    }
    #[cfg(feature = "commercial_plugins")]
    if let Some(rw) = crate::api::plugins::error_mapping::rewrite_relay_text_only(err) {
        if let Some(sc) = rw.status_code {
            *status_code = sc as i64;
        }
        return sanitize_error_message(&rw.text);
    }
    let redacted = redact_user_error_message(err);
    if redacted == "生成失败" && err.trim() != "生成失败" && *status_code == 402 {
        *status_code = 502;
    }
    replace_upstream_model_in_error(&redacted, requested_model, upstream_model)
}

/// 用户端日志/任务列表 `error_message` 字段统一清洗（处理中置 `None`，已结束统一走 [`format_user_error_text`]）。
pub fn sanitize_user_log_error_field(
    is_completed: i64,
    status_code: &mut i64,
    is_own_arrears: bool,
    requested_model: &str,
    upstream_model: Option<&str>,
    error_message: &mut Option<String>,
) {
    if is_completed == 0 {
        *error_message = None;
    } else if let Some(ref err) = *error_message {
        *error_message = Some(format_user_error_text(
            err,
            is_own_arrears,
            requested_model,
            upstream_model,
            status_code,
        ));
    }
}

static RE_INTERNAL_REDACT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)阶段二|\bs2[\s_]|底座视频|封装渠道|封装插件|预置封装|存储桶|cosoutputstorage|cosbucket|secretid|secretkey|invalidapikey|accessdenied|unauthorizedoperation|authfailure|arrears|余额不足|余额不够|账户欠费|额度不足|预扣冻结",
    )
    .unwrap()
});

/// 普通用户展示专用错误脱敏（未开启异常映射中继替换或规则留空时的零配置防泄密底线）：
/// 在 URL/Key 脱敏基础上，单遍屏蔽系统内部阶段二、封装配置及平台上游鉴权/欠费诊断信息。
pub fn redact_user_error_message(msg: &str) -> String {
    let s = sanitize_error_message(msg);
    let stripped = s
        .strip_prefix("[S2_BACKOFF:")
        .and_then(|rest| rest.split_once(']').map(|(_, tail)| tail.trim()))
        .unwrap_or(s.as_str());
    if RE_INTERNAL_REDACT.is_match(stripped) {
        "生成失败".to_string()
    } else if stripped.len() == s.len() {
        s
    } else {
        stripped.to_string()
    }
}

/// 上游失败对外 HTTP 状态：仅保留 4xx/5xx，其余按 502（含非 HTTP 业务码）。
#[inline]
pub fn normalize_error_http_status(status: u16) -> u16 {
    if (400..600).contains(&status) {
        status
    } else {
        502
    }
}

/// 异步轮询传输层可重试 HTTP（业务失败走 body.status=failed，不经此判定）。
/// 含 401/403：任务已提交扣费后查进度遇鉴权错（切流/换 Key 抖动）绝不代表任务失败，严禁立即退费。
#[inline]
pub fn is_poll_transport_retryable(status: u16) -> bool {
    matches!(
        normalize_error_http_status(status),
        401 | 403 | 429 | 500 | 502 | 503 | 504
    )
}

static RE_DATE_VER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-(?:\d{6}|\d{8}|\d{4}-\d{2}-\d{2})$").unwrap());
static RE_MODEL_CTX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:\bmodel(?:\s*[:=]\s*|\s+)(?:\\?["'`])?|"model"\s*:\s*"|\bmodels/)([a-z0-9][a-z0-9._-]*[a-z0-9])"#,
    )
    .unwrap()
});

/// 仅针对本次渠道实际请求的 `upstream_model` 做词边界替换，并在显式模型语境下兜底上游二次映射/关日志场景，还原为用户请求的 `requested_model`。
/// 未发生映射且无显式模型 ID 时零额外分配原样返回；不猜无关词、不破坏 JSON 结构，确保零误伤。
pub fn replace_upstream_model_in_error(
    msg: &str,
    requested_model: &str,
    upstream_model: Option<&str>,
) -> String {
    let req = requested_model.trim();
    if msg.is_empty() || req.is_empty() {
        return msg.to_string();
    }
    let up_ctx = upstream_model.map(str::trim).filter(|s| !s.is_empty());

    let mut stage1 = std::borrow::Cow::Borrowed(msg);
    if let Some(up) = up_ctx.filter(|u| !u.eq_ignore_ascii_case(req)) {
        let base = RE_DATE_VER
            .find(up)
            .map(|m| &up[..m.start()])
            .filter(|b| b.len() >= 4 && !b.eq_ignore_ascii_case(req));
        let core = base.unwrap_or(up);
        let mut patterns = Vec::with_capacity(3);
        if base.is_some() {
            patterns.push(regex::escape(up));
        }
        if core.contains('-') && core.bytes().any(|b| b.is_ascii_digit()) {
            let no_vendor = core
                .split_once('-')
                .map(|(_, t)| t)
                .filter(|t| t.len() >= 6 && t.bytes().any(|b| b.is_ascii_digit()) && !t.eq_ignore_ascii_case(req));
            for cand in [Some(core), no_vendor].into_iter().flatten() {
                let parts: Vec<_> = cand.split(['-', '_', '.']).filter(|p| !p.is_empty()).map(regex::escape).collect();
                if parts.len() >= 2 {
                    patterns.push(parts.join("[-_.]?"));
                }
            }
        }
        if patterns.is_empty() || (base.is_some() && patterns.len() == 1) {
            patterns.push(regex::escape(core));
        }

        if let Ok(re) = Regex::new(&format!("(?i)(?:{})", patterns.join("|"))) {
            let bytes = msg.as_bytes();
            let is_word = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
            let (mut out, mut last) = (None, 0usize);
            for m in re.find_iter(msg) {
                // 放行句末句号 `.`、冒号 `:` 与路径斜杠 `/`；仅紧邻词字符或小数点后接字母数字（如 gpt-4o.5）时拒绝截断匹配
                let left_ok = m.start() == 0 || !is_word(bytes[m.start() - 1]);
                let right_ok = bytes.get(m.end()).is_none_or(|&b| {
                    !is_word(b) && !(b == b'.' && bytes.get(m.end() + 1).is_some_and(u8::is_ascii_alphanumeric))
                });
                if left_ok && right_ok {
                    let buf = out.get_or_insert_with(|| String::with_capacity(msg.len() + 16));
                    buf.push_str(&msg[last..m.start()]);
                    buf.push_str(req);
                    last = m.end();
                }
            }
            if let Some(mut buf) = out {
                buf.push_str(&msg[last..]);
                stage1 = std::borrow::Cow::Owned(buf);
            }
        }
    }

    // 显式模型语境兜底：前置 ASCII 短路跳过无 `model` 报错，仅替换含字母+数字或已知上游后缀的模型 ID
    if !stage1.as_bytes().windows(5).any(|w| w.eq_ignore_ascii_case(b"model")) {
        return stage1.into_owned();
    }
    let (mut out, mut last) = (None, 0usize);
    for m in RE_MODEL_CTX.captures_iter(&stage1).filter_map(|c| c.get(1)) {
        let id = m.as_str();
        let is_model_id = (id.len() >= 4
            && id.bytes().any(|b| b.is_ascii_alphabetic())
            && id.bytes().any(|b| b.is_ascii_digit()))
            || up_ctx.is_some_and(|u| {
                id.len() > u.len()
                    && id.as_bytes()[u.len()] == b'-'
                    && id.as_bytes()[..u.len()].eq_ignore_ascii_case(u.as_bytes())
            });
        if !id.eq_ignore_ascii_case(req) && is_model_id {
            let buf = out.get_or_insert_with(|| String::with_capacity(stage1.len() + 16));
            buf.push_str(&stage1[last..m.start()]);
            buf.push_str(req);
            last = m.end();
        }
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&stage1[last..]);
            buf
        }
        None => stage1.into_owned(),
    }
}

/// 从上游请求体 JSON 零解析提取真实模型 ID（依次查根级 `model` / `req_key` / `ModelName`）。
pub fn extract_upstream_model_from_req(upstream_req: &str) -> Option<String> {
    if upstream_req.is_empty() {
        return None;
    }
    ["model", "req_key", "ModelName"].into_iter().find_map(|key| {
        let raw = crate::relay::response_formatter::json_root_raw_value(upstream_req, key)?;
        let s = serde_json::from_str::<String>(raw).ok()?;
        let t = s.trim();
        (!t.is_empty()).then(|| t.to_string())
    })
}

/// 上游失败对外错误：根据客户端请求路径决定是否格式化为 OpenAI 错误
/// - OpenAI 兼容路由：经 norm_err_msg 收成标准 OpenAI 错误结构
/// - 官方原生路由：直接透传上游原始错误响应体，绝不擅自包装
pub fn upstream_fail(
    status: u16,
    raw_msg: &str,
    headers: Option<axum::http::HeaderMap>,
    raw_path: &str,
) -> crate::error::AppError {
    upstream_fail_with_model(status, raw_msg, headers, raw_path, "", None)
}

/// 上游失败对外错误（带模型上下文）：除 URL/Key 脱敏与协议格式化外，将错误体中真实映射后的 `upstream_model` 还原为 `requested_model`。
/// 并接入系统异常映射插件：收集命中/未匹配，开启替换时精准原位替换错误文本与可选状态码。
pub fn upstream_fail_with_model(
    status: u16,
    raw_msg: &str,
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
    mut headers: Option<axum::http::HeaderMap>,
    raw_path: &str,
    requested_model: &str,
    upstream_model: Option<&str>,
) -> crate::error::AppError {
    let norm_status = normalize_error_http_status(status);
    let base_raw = if crate::relay::response_formatter::is_openai_compatible_path(raw_path) {
        std::borrow::Cow::Owned(norm_err_msg(raw_msg))
    } else {
        std::borrow::Cow::Borrowed(raw_msg)
    };
    #[cfg(feature = "commercial_plugins")]
    if let Some(rewritten) = crate::api::plugins::error_mapping::process_relay_error(
        raw_msg,
        &base_raw,
        norm_status,
        requested_model,
    ) {
        let final_status = rewritten.status_code.unwrap_or(norm_status);
        let msg = sanitize_error_message(&rewritten.text);
        crate::api::plugins::error_mapping::insert_mapping_header(
            headers.get_or_insert_with(axum::http::HeaderMap::new),
            &rewritten.code,
        );
        return crate::error::AppError::UpstreamHttpError(final_status, msg, headers);
    }
    let base = sanitize_error_message(&base_raw);
    let msg = replace_upstream_model_in_error(&base, requested_model, upstream_model);
    crate::error::AppError::UpstreamHttpError(norm_status, msg, headers)
}

/// 零费用/失败结算参数（检测仍由调用方完成；本结构负责记账，可选再包成 `upstream_fail`）。
///
/// - `prefer_http_status = Some(s)`：传输失败 / HTTP 非 2xx / 调用方已定码，状态用 `s`，日志文案用 `upstream_error_text`
/// - `prefer_http_status = None`：HTTP 200 业务失败，状态码与日志文案从 `response_body` 推断/提取
/// - `client_msg`：客户端文案；`None` 时与日志 `error_msg` 相同
/// - `pre_deducted` / `pre_deduct_gift`：预扣后失败退费场景传入已预扣额；上游失败尚未预扣时保持 `0.0`
pub struct ZeroCostUpstreamFail<'a> {
    pub state: &'a Arc<AppState>,
    pub token: &'a ApiToken,
    pub channel: &'a crate::models::Channel,
    pub model: &'a str,
    pub prefer_http_status: Option<u16>,
    pub endpoint: &'a str,
    pub latency_ms: u32,
    pub is_stream: i64,
    pub request_content: String,
    pub response_body: String,
    pub response_content: Option<String>,
    pub upstream_req_content: Option<String>,
    pub billing_detail: Option<String>,
    pub hint_category: Option<&'a str>,
    pub pending_log_id: Option<i64>,
    pub db_model: Option<&'a crate::models::Model>,
    pub client_msg: Option<&'a str>,
    pub pre_deducted: f64,
    pub pre_deduct_gift: f64,
    pub upstream_request_id: Option<String>,
}

/// 失败记账（cost=0）：返回 `(status_code, client_msg)`，由调用方决定 `upstream_fail` / `BadRequest` 等。
/// `status_code` 已经过 `normalize_error_http_status`，与后续 `upstream_fail` / HA first_fail 一致。
pub async fn record_zero_cost_fail(p: ZeroCostUpstreamFail<'_>) -> (u16, String) {
    let raw_status = p
        .prefer_http_status
        .unwrap_or_else(|| infer_error_status_code_from_str(&p.response_body));
    let status_code = normalize_error_http_status(raw_status);
    let error_msg = match p.prefer_http_status {
        Some(_) => upstream_error_text(status_code, &p.response_body),
        None => extract_error_message(&p.response_body),
    };
    let client_owned = p.client_msg.unwrap_or(&error_msg).to_string();
    record_and_bill_inner(BillRecord {
        ctx: crate::relay::ha::HaBillCtx {
            hint_category: p.hint_category,
            ..crate::relay::ha::HaBillCtx::new(p.state, p.token, p.model, p.endpoint).db(p.db_model)
        },
        channel: p.channel,
        log_id: p.pending_log_id,
        usage: Default::default(),
        cost: 0.0,
        pre_deducted: p.pre_deducted,
        pre_deduct_gift: p.pre_deduct_gift,
        latency_ms: p.latency_ms,
        is_stream: p.is_stream,
        status_code,
        error_msg: Some(&error_msg),
        request: Some(p.request_content),
        response: p.response_content,
        upstream_req: p.upstream_req_content,
        detail: p.billing_detail,
        features: Some(Default::default()),
        time_multiplier: None,
        db_rule: None,
        plugin_tag: None,
        upstream_request_id: p.upstream_request_id,
    })
    .await;
    (status_code, client_owned)
}

/// JSON 则走统一 OpenAI 错误规范化；非 JSON 原样返回
fn norm_err_msg(raw_msg: &str) -> String {
    let raw = raw_msg.find('{').map(|i| &raw_msg[i..]).unwrap_or(raw_msg);
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| crate::relay::response_formatter::format_as_openai_error(&v))
        .unwrap_or_else(|| raw_msg.to_string())
}

/// 上游错误文案：空 body 时补默认句，供日志与 `upstream_fail` 共用
#[inline]
pub fn upstream_error_text(status: u16, body: &str) -> String {
    if body.trim().is_empty() {
        format!("Upstream HTTP error {}", status)
    } else {
        body.to_string()
    }
}

/// 若响应体为 HTML 网关错误页（如 Nginx/Cloudflare 502/504），提取 `<title>` 文本；否则原样返回。
pub(crate) fn strip_html_error_title(s: &str) -> &str {
    if s.starts_with('<') || s.contains("<html") || s.contains("<HTML") {
        let lower = s.to_ascii_lowercase();
        lower
            .find("<title>")
            .and_then(|i| {
                let rest = &lower[i + 7..];
                rest.find("</title>").map(|end| s[i + 7..i + 7 + end].trim())
            })
            .filter(|t| !t.is_empty())
            .unwrap_or("HTML error page")
    } else {
        s
    }
}

/// 从错误响应体中提取最核心的错误文本信息（兼容 JSON、HTML 网页与纯文本，单行规整与 500 字符安全截断）
pub fn extract_error_message(resp_body: &str) -> String {
    let s = resp_body.trim();
    if s.is_empty() {
        return String::new();
    }
    // 兼容 HTML 错误页提取 <title>
    let raw = strip_html_error_title(s);
    // 兼容 JSON 提取业务报错
    let msg = raw
        .find('{')
        .and_then(|i| serde_json::from_str::<serde_json::Value>(&raw[i..]).ok())
        .and_then(|v| crate::relay::response_formatter::extract_error_message_from_value(&v))
        .unwrap_or_else(|| raw.to_string());

    // 压缩空格单行化与 500 字符安全截断
    let clean = if msg.contains('\n') || msg.contains('\r') {
        msg.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        msg
    };
    if clean.chars().count() > 500 {
        format!("{} ...[截断]", clean.chars().take(500).collect::<String>())
    } else {
        clean
    }
}

/// 文案中的显式 HTTP 码（`上游素材接口错误: 404` / `status 404` / `HTTP error 404` / `状态码: 404`）。只认 3 位 4xx/5xx，避免厂商业务码如 40004。
fn http_status_in_text(s: &str) -> Option<u16> {
    let lower = s.to_ascii_lowercase();
    for kw in ["上游素材接口错误", "status", "http error", "状态码"] {
        let mut rest = lower.as_str();
        while let Some(i) = rest.find(kw) {
            let after = rest[i + kw.len()..].trim_start_matches([' ', '\t', ':', '：', '=', '-']);
            let digits = &after[..after.bytes().take_while(u8::is_ascii_digit).count()];
            if digits.len() == 3 {
                if let Some(n) = digits.parse::<u16>().ok().filter(|n| (400..600).contains(n)) {
                    return Some(n);
                }
            }
            rest = &rest[i + kw.len()..];
        }
    }
    None
}

/// A complete standalone provider rejection before generation. HTTP status
/// and free-text errors alone cannot distinguish rejection from lost delivery.
pub(crate) fn merchant_pre_generation_rejection(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    let Some(envelope) = value.as_object() else {
        return false;
    };
    if envelope.keys().any(|key| !matches!(key.as_str(), "error" | "type" | "request_id")) {
        return false;
    }
    let Some(error) = value.get("error") else {
        return false;
    };
    matches!(
        error.get("code").and_then(serde_json::Value::as_str),
        Some("invalid_api_key" | "insufficient_quota" | "model_not_found")
    ) || matches!(
        error.get("type").and_then(serde_json::Value::as_str),
        Some("authentication_error" | "permission_error")
    )
}

/// 推断业务 HTTP 状态码：文案里的 `status 404` 优先于厂商 `InternalError` 等笼统码。
pub fn infer_error_status_code(body: &serde_json::Value) -> u16 {
    if crate::relay::response_formatter::is_cancelled_task_status(
        &crate::relay::response_formatter::extract_raw_status(body),
    ) {
        return 499;
    }
    let msg = crate::relay::response_formatter::extract_error_message_from_value(body).unwrap_or_default();
    let raw = http_status_in_text(&msg)
        .or_else(|| {
            crate::relay::response_formatter::extract_error_code_from_value(body)
                .and_then(|c| classify_error_code(&c))
        })
        .unwrap_or_else(|| classify_error_text(&msg));
    normalize_error_http_status(raw)
}

/// 文本错误快捷推断：尝试 JSON，否则文案关键词；结果保证 4xx/5xx。
pub fn infer_error_status_code_from_str(err: &str) -> u16 {
    let raw = err.find('{').map(|i| &err[i..]).unwrap_or(err);
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
        return infer_error_status_code(&v);
    }
    normalize_error_http_status(
        http_status_in_text(err).unwrap_or_else(|| classify_error_text(err)),
    )
}

/// 语义分词归一化：将 PascalCase/snake_case/标点符号统一转换为带前后词界的纯净小写空格序列
fn normalize_error_phrase(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    out.push(' ');
    let chars: Vec<char> = s.chars().collect();
    for i in 0..chars.len() {
        let c = chars[i];
        if c.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fa5}').contains(&c) {
            if c.is_ascii_uppercase() {
                let prev_is_lower = i > 0 && chars[i - 1].is_ascii_lowercase();
                let next_is_lower = i + 1 < chars.len() && chars[i + 1].is_ascii_lowercase();
                let prev_is_upper = i > 0 && chars[i - 1].is_ascii_uppercase();
                if (prev_is_lower || (prev_is_upper && next_is_lower)) && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push(c.to_ascii_lowercase());
            } else {
                out.push(c.to_ascii_lowercase());
            }
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

/// 全局统一业务错误码推断规则表（严格自上而下匹配，避免任何单个简短词误伤）
const STATUS_PHRASE_RULES: &[(u16, &[&str])] = &[
    // 1. 账户欠费与额度耗尽（402：最高优先级，避免被普通限流截胡）
    (
        402,
        &[
            "insufficient quota",
            "insufficient balance",
            "insufficient fund",
            "out of budget",
            "payment required",
            "account overdue",
            "余额不足",
            "余额不够",
            "账户欠费",
            "额度不足",
        ],
    ),
    // 2. 客户端载荷/尺寸超限与内容风控（400：优先于 429 拦截，彻底根治数据过大误判）
    (
        400,
        &[
            "request size",
            "payload too large",
            "entity too large",
            "file too large",
            "size limit",
            "size exceeded",
            "exceeds the maximum",
            "exceeds maximum",
            "context length",
            "max tokens",
            "prompt too long",
            "dimension limit",
            "invalid parameter",
            "validation failed",
            "failed to parse",
            "bad request",
            "content filter",
            "sensitive",
            "copyright",
            "policy violation",
            "safety",
            "moderation",
            "censor",
            "请求体过大",
            "文件过大",
            "超出最大",
            "敏感",
            "违规",
            "版权",
            "素材转换失败",
        ],
    ),
    // 3. 权限不足（403）
    (
        403,
        &[
            "permission denied",
            "forbidden",
            "not authorized",
            "access denied",
            "无权限",
            "没有权限",
        ],
    ),
    // 4. 身份认证失败（401）
    (
        401,
        &[
            "invalid key",
            "api key",
            "unauthorized",
            "unauthenticated",
            "authentication",
            "bad key",
            "credential",
            "revoked key",
            "鉴权失败",
            "密钥无效",
            "未授权",
        ],
    ),
    // 5. 超时与网关断开（504：优先于限流判定）
    (
        504,
        &[
            "timed out",
            "timeout",
            "deadline exceeded",
            "context deadline",
            "read body err",
            "gateway timeout",
            "connection refused",
            "connection reset",
            "unreachable",
            "超时",
            "连接重置",
        ],
    ),
    // 6. 真正的调用频次与并发超限（429：必须有明确的限流专有短语）
    (
        429,
        &[
            "rate limit",
            "too many requests",
            "concurrency limit",
            "concurrent request",
            "quota exceeded",
            "requests per minute",
            "requests per second",
            "throttled",
            "throttling",
            "限流",
            "频率限制",
            "并发限制",
            "调用过于频繁",
        ],
    ),
    // 7. 上游明确的服务端内部崩溃（500：必须是系统级内部故障，绝不误伤一般业务报错）
    (
        500,
        &[
            "internal server error",
            "internal service error",
            "internal error",
            "server panic",
            "upstream error",
            "server error",
            "backend error",
            "bad gateway",
            "service unavailable",
            "crash",
            "服务器内部错误",
            "服务不可用",
            "上游服务故障",
        ],
    ),
];

/// 基于统一静态短语表推断状态码
fn match_status_by_phrases(norm: &str) -> Option<u16> {
    for &(status, phrases) in STATUS_PHRASE_RULES {
        for phrase in phrases {
            if norm.contains(phrase) {
                return Some(status);
            }
        }
    }
    None
}

/// 按 error.code 字符串分类 HTTP 状态码。
/// 数字仅在合法 HTTP 错误区间（400–599）时采纳；厂商业务码（如 MiniMax 2013）返回 None，
/// 由调用方按 message 再分级。
pub(crate) fn classify_error_code(code: &str) -> Option<u16> {
    code.parse::<u16>()
        .ok()
        .filter(|n| (400..=599).contains(n))
        .or_else(|| match_status_by_phrases(&normalize_error_phrase(code)))
}

/// message 文本关键词分类（无 error.code 时）。`status 404` 已在入口先判。
fn classify_error_text(msg: &str) -> u16 {
    match_status_by_phrases(&normalize_error_phrase(msg)).unwrap_or(400)
}
