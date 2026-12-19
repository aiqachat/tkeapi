/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 音频中继模块（`relay/audio/`）统一单元测试归集。

use super::dashscope::{
    count_dashscope_tts_characters, resolve_dashscope_tokens, take_dashscope_audio,
};
use super::passthrough::{
    estimate_binary_audio_duration, estimate_passthrough_audio_tokens,
    format_tkeapi_audio_usage_header, parse_tkeapi_audio_usage_header, TKEAPI_AUDIO_USAGE_HEADER,
};
use super::volc::{
    consume_volcengine_tts_sse, count_volc_tts_v3_characters, parse_volc_tts_v3_jsonl,
    scan_volcengine_tts_native, take_volc_ark_audio_gen, take_volc_audio_gen,
};
use super::{
    count_bill_chars, extract_audio_model, extract_request_text, extract_response_format,
    AudioProtocol,
};
use crate::relay::usage_extractor::UsageTokens;

#[test]
fn bills_original_duration_and_decodes_audio() {
    let payload =
        r#"{"audio":"YQ==","duration":10.0,"original_duration":82.8,"url":"https://example.invalid/a.mp3"}"#;
    let parsed = take_volc_audio_gen(payload, true).expect("payload");
    assert_eq!(parsed.bytes, b"a");
    assert_eq!(parsed.original_duration, 82.8);
    assert!(parsed.url.is_none() || parsed.bytes == b"a");

    // 原生透传跳过 Base64 解码，仅校验音频非空并保留 original_duration 计费
    let native = take_volc_audio_gen(payload, false).expect("native payload");
    assert!(native.bytes.is_empty());
    assert_eq!(native.original_duration, 82.8);
}

#[test]
fn rejects_missing_duration() {
    let err = take_volc_audio_gen(r#"{"audio":"YQ==","duration":10.0}"#, true).unwrap_err();
    assert!(err.contains("original_duration"));

    // 业务错误保留原 JSON，兼容路由可规整为标准 OpenAI 错误体
    let biz_err = r#"{"code":40001,"message":"invalid speaker"}"#;
    let raw = take_volc_audio_gen(biz_err, true).unwrap_err();
    assert_eq!(raw, biz_err);
    let compat = crate::relay::proxy::upstream_fail(400, &raw, None, "/v1/audio/speech");
    let parsed: serde_json::Value = serde_json::from_str(&compat.message()).unwrap();
    assert_eq!(parsed["error"]["code"], "40001");
    assert_eq!(parsed["error"]["message"], "invalid speaker");
}

#[test]
fn volc_tts_sse_parsing_and_error_detection() {
    let sse_ok = concat!(
        "data: {\"code\":0,\"message\":\"\",\"data\":\"SGVs\"}\n\n",
        "data:{\"code\":3000,\"message\":\"ok\",\"data\":\"bG8=\"}\n\n",
        "data: {\"code\":20000000,\"message\":\"done\",\"usage\":{\"text_words\":18}}\n\n"
    );
    assert_eq!(scan_volcengine_tts_native(sse_ok), Ok(Some(18)));
    let (audio, chars) = consume_volcengine_tts_sse(sse_ok, 5).expect("sse ok");
    assert_eq!(audio, b"Hello");
    assert_eq!(chars, 18);

    let sse_err = "data: {\"code\":40401,\"message\":\"invalid voice\"}\n";
    assert_eq!(
        scan_volcengine_tts_native(sse_err).unwrap_err(),
        "{\"code\":40401,\"message\":\"invalid voice\"}"
    );
    let err_msg = consume_volcengine_tts_sse(sse_err, 5).unwrap_err();
    assert!(err_msg.contains("code=40401"));
}

#[test]
fn dashscope_tts_cjk_character_count_and_response_parsing() {
    // 中文汉字计 2 字符，ASCII 字母/数字/标点计 1 字符："你好A1!" => 2+2+1+1+1 = 7
    assert_eq!(count_dashscope_tts_characters("你好A1!"), 7);

    let resp_ok = r#"{
        "output": {
            "audio": {
                "data": "SGVsbG8=",
                "url": "https://dashscope.oss.aliyuncs.com/test.mp3",
                "duration": 3.5
            }
        },
        "usage": {
            "characters": 14,
            "input_tokens": 12,
            "output_tokens": 180
        },
        "request_id": "req-123"
    }"#;
    let parsed = take_dashscope_audio(resp_ok, 7, true).expect("dashscope ok");
    assert_eq!(parsed.bytes, b"Hello");
    assert_eq!(parsed.characters, 14);
    assert_eq!(parsed.input_tokens, Some(12));
    assert_eq!(parsed.output_tokens, Some(180));
    assert_eq!(parsed.duration_seconds, Some(3.5));

    // 原生透传跳过 Base64 解码但仍正确提取全部计量字段
    let native = take_dashscope_audio(resp_ok, 7, false).expect("dashscope native ok");
    assert!(native.bytes.is_empty());
    assert_eq!(native.characters, 14);
    assert_eq!(native.output_tokens, Some(180));

    let resp_err = r#"{"code":"InvalidParameter","message":"voice is invalid"}"#;
    let err = take_dashscope_audio(resp_err, 7, true).unwrap_err();
    assert_eq!(err, resp_err);
    let compat_err = crate::relay::proxy::upstream_fail(400, &err, None, "/v1/audio/speech");
    let parsed_err: serde_json::Value = serde_json::from_str(&compat_err.message()).unwrap();
    assert_eq!(parsed_err["error"]["code"], "InvalidParameter");
    assert_eq!(parsed_err["error"]["message"], "voice is invalid");
}

#[test]
fn dashscope_ignores_usage_duration_and_flags_token_fallback_accurately() {
    // 官方文档注明 usage.duration 不用于 Token 计费：仅 output.audio.duration 有效
    let resp_missing_tokens = r#"{
        "output": {
            "audio": {
                "url": "https://dashscope.oss.aliyuncs.com/test.mp3"
            }
        },
        "usage": {
            "characters": 14,
            "duration": 12.5
        }
    }"#;
    let parsed = take_dashscope_audio(resp_missing_tokens, 10, false).expect("parsed");
    assert_eq!(parsed.duration_seconds, None);
    assert_eq!(parsed.input_tokens, None);
    assert_eq!(parsed.output_tokens, None);

    // Token 计费模型（如 flash / next）缺上游 Token 时走字符数保守下限并打估算标
    let (tok_usage, tok_est) = resolve_dashscope_tokens(&parsed, 10, true);
    assert_eq!((tok_usage.prompt, tok_usage.completion, tok_usage.total), (10, 10, 20));
    assert!(tok_est);

    // 按字符计费模型（如 plus）不依赖 Token，不应误打 Token 估算标
    let (_, char_est) = resolve_dashscope_tokens(&parsed, 10, false);
    assert!(!char_est);
}

#[test]
fn tkeapi_audio_usage_header_roundtrip_and_stripped_for_end_clients() {
    let val = format_tkeapi_audio_usage_header(
        Some(6.25),
        14,
        Some(&UsageTokens {
            prompt: 12,
            completion: 180,
            total: 192,
            ..Default::default()
        }),
    )
    .expect("encoded header");
    let mut hdrs = axum::http::HeaderMap::new();
    hdrs.insert(
        axum::http::header::HeaderName::from_static(TKEAPI_AUDIO_USAGE_HEADER),
        val,
    );
    let (secs, chars, usage) = parse_tkeapi_audio_usage_header(&hdrs);
    assert_eq!((secs, chars), (Some(6.25), Some(14)));
    let u = usage.expect("usage tokens");
    assert_eq!((u.prompt, u.completion, u.total), (12, 180, 192));
    let client_resp =
        crate::relay::upstream_headers::with_content_type(&hdrs, "audio/mpeg", Vec::new());
    assert!(client_resp.headers().get(TKEAPI_AUDIO_USAGE_HEADER).is_none());
}

#[test]
fn protocol_resolve_prefers_target_type_and_handles_tkeapi_native_routes() {
    let empty = serde_json::json!({});
    assert_eq!(
        AudioProtocol::resolve("volcengine_tts", "/v1/audio/speech", &empty),
        AudioProtocol::VolcTts { is_sse: false }
    );
    assert_eq!(
        AudioProtocol::resolve("volcengine_tts", "/api/v3/tts/unidirectional/sse", &empty),
        AudioProtocol::VolcTts { is_sse: true }
    );
    assert_eq!(
        AudioProtocol::resolve("volcengine_audio_gen", "/custom/v4/path", &empty),
        AudioProtocol::VolcAudioGen
    );
    assert_eq!(
        AudioProtocol::resolve("dashscope_tts", "/v1/audio/speech", &empty),
        AudioProtocol::Dashscope { is_audio_gen: false }
    );
    assert_eq!(
        AudioProtocol::resolve("dashscope_audio_gen", "/v1/audio/speech", &empty),
        AudioProtocol::Dashscope { is_audio_gen: true }
    );
    // TKEAPI 原生路径按入口精准还原，兼容路径走二进制透传
    assert_eq!(
        AudioProtocol::resolve("tkeapi", "/api/v3/tts/create", &empty),
        AudioProtocol::VolcAudioGen
    );
    assert_eq!(
        AudioProtocol::resolve("tkeapi", "/api/v3/tts/unidirectional/sse", &empty),
        AudioProtocol::VolcTts { is_sse: true }
    );
    let gen_body = serde_json::json!({ "input": { "text_prompt": "海浪声" } });
    assert_eq!(
        AudioProtocol::resolve("tkeapi", "/api/v1/services/audio/tts/SpeechSynthesizer", &gen_body),
        AudioProtocol::Dashscope { is_audio_gen: true }
    );
    assert_eq!(
        AudioProtocol::resolve("tkeapi", "/v1/audio/speech", &empty),
        AudioProtocol::BinaryPassthrough { is_tkeapi: true }
    );
    assert_eq!(
        AudioProtocol::resolve("openai", "/v1/audio/speech", &empty),
        AudioProtocol::BinaryPassthrough { is_tkeapi: false }
    );
}

#[test]
fn extract_audio_model_respects_route_priority() {
    let mut hdrs = axum::http::HeaderMap::new();
    hdrs.insert("x-api-resource-id", "seed-tts-3.0".parse().unwrap());
    let body = serde_json::json!({ "model": "seed-audio-1.0" });

    // 火山 TTS 原生单向流优先 Header
    assert_eq!(
        extract_audio_model("/api/v3/tts/unidirectional/sse", true, &hdrs, &body),
        Some("seed-tts-3.0")
    );
    // /api/v3/tts/create 与百炼原生优先 body.model，防止误带 Header 劫持模型
    assert_eq!(
        extract_audio_model("/api/v3/tts/create", true, &hdrs, &body),
        Some("seed-audio-1.0")
    );
    // OpenAI 兼容入口只认 body.model
    assert_eq!(
        extract_audio_model("/v1/audio/speech", false, &hdrs, &serde_json::json!({})),
        None
    );
}

#[test]
fn passthrough_wav_exact_vs_compressed_estimated_duration() {
    // 构造合法 WAV 头：byte_rate = 16000 B/s，数据区 32000 字节 → 精确 2.0 秒且不标估算
    let mut wav = vec![0u8; 44 + 32_000];
    wav[0..4].copy_from_slice(b"RIFF");
    wav[8..12].copy_from_slice(b"WAVE");
    wav[28..32].copy_from_slice(&16_000u32.to_le_bytes());
    assert_eq!(estimate_binary_audio_duration(&wav), (2.0, false));

    // 非 WAV（MP3 等）按 64kbps（8KB/s）保守估算并显式标记 estimated = true
    let mp3 = vec![0xFFu8; 48_000];
    assert_eq!(estimate_binary_audio_duration(&mp3), (6.0, true));

    // Token 计费二进制透传保底：prompt >= 1，completion 至少按 50 tokens/s 估算防击穿
    let tok = estimate_passthrough_audio_tokens(&mp3, 12);
    assert_eq!((tok.prompt, tok.completion, tok.total), (12, 300, 312));
}

#[test]
fn volc_tts_v3_character_counting_matches_official_rules() {
    // 汉字(含日文汉字)=2；英文、数字、日文假名、全角/半角标点、空格、回车、Emoji=1
    assert_eq!(count_volc_tts_v3_characters("你好，world!"), 11);
    assert_eq!(count_volc_tts_v3_characters("日本のアニメ"), 8);
    assert_eq!(count_volc_tts_v3_characters("Hello 123\n😊"), 11);
    assert_eq!(count_volc_tts_v3_characters(""), 0);
}

#[test]
fn volc_tts_v3_jsonl_parsing_and_error_mapping() {
    let jsonl_ok = concat!(
        "{\"event\":\"ready\",\"request_id\":\"req-1\"}\n",
        "{\"event\":\"audio\",\"audio\":\"SGVs\"}\n",
        "{\"event\":\"alignment\",\"alignment\":{\"chars\":[\"H\"]}}\n",
        "{\"event\":\"audio\",\"audio\":\"bG8=\"}\n",
        "{\"event\":\"final\",\"request_id\":\"req-1\"}\n"
    );
    // 兼容模式解码并拼接 Base64 音频块
    assert_eq!(parse_volc_tts_v3_jsonl(jsonl_ok, true).unwrap(), b"Hello");
    // 原生透传模式跳过 Base64 解码直接放行
    assert!(parse_volc_tts_v3_jsonl(jsonl_ok, false).unwrap().is_empty());

    // 兼容模式无音频块时报错（中性文案，不暴露上游厂商名）
    let jsonl_empty = "{\"event\":\"ready\"}\n{\"event\":\"final\"}\n";
    let (status_empty, msg_empty) = parse_volc_tts_v3_jsonl(jsonl_empty, true).unwrap_err();
    assert_eq!(status_empty, 502);
    assert!(msg_empty.contains("未返回音频数据"));
    assert!(!msg_empty.contains("火山"));

    // 流内 error 事件按官方 error.type 精准映射状态码，并保留原始 JSON 供下游 OpenAI 规范化与原生透传
    let cases = [
        ("validation_error", "invalid_voice", 400),
        ("authentication_error", "invalid_api_key", 401),
        ("rate_limit_error", "too_many_requests", 429),
    ];
    for (err_type, code, expected_status) in cases {
        let line = format!(
            "{{\"event\":\"error\",\"error\":{{\"type\":\"{err_type}\",\"code\":\"{code}\",\"message\":\"boom\",\"param\":\"\",\"request_id\":\"req-up\"}}}}"
        );
        let (status, payload) = parse_volc_tts_v3_jsonl(&line, true).unwrap_err();
        assert_eq!(status, expected_status);
        assert_eq!(payload, line);

        // 兼容路由经 upstream_fail 转为纯净标准 OpenAI 错误体（剥离 event/request_id，无厂商前缀）
        let compat_err = crate::relay::proxy::upstream_fail(status, &payload, None, "/v1/audio/speech");
        assert_eq!(compat_err.http_status(), expected_status);
        let parsed: serde_json::Value = serde_json::from_str(&compat_err.message()).unwrap();
        assert_eq!(parsed["error"]["message"], "boom");
        assert_eq!(parsed["error"]["type"], err_type);
        assert_eq!(parsed["error"]["code"], code);
        assert!(parsed.get("event").is_none());
        assert!(parsed["error"].get("request_id").is_none());
    }
}

#[test]
fn volc_tts_v3_protocol_resolve_and_model_extraction() {
    let empty = serde_json::json!({});
    let v3_path = "/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming";
    assert_eq!(
        AudioProtocol::resolve("volcengine_tts_v3", "/v1/audio/speech", &empty),
        AudioProtocol::VolcTtsV3
    );
    assert_eq!(
        AudioProtocol::resolve("tkeapi", v3_path, &empty),
        AudioProtocol::VolcTtsV3
    );

    let hdrs = axum::http::HeaderMap::new();
    // 3.0 原生路由优先读 body.model_id，缺省回落官方默认模型 doubao-seed-tts-3.0
    assert_eq!(
        extract_audio_model(v3_path, true, &hdrs, &serde_json::json!({ "model_id": "doubao-seed-tts-3.0-custom" })),
        Some("doubao-seed-tts-3.0-custom")
    );
    assert_eq!(
        extract_audio_model(v3_path, true, &hdrs, &serde_json::json!({ "text": "hello" })),
        Some("doubao-seed-tts-3.0")
    );
}

#[test]
fn volc_ark_audio_1_5_protocol_parse_and_model_extraction() {
    let empty = serde_json::json!({});
    let native_path = "/api/v3/contents/generations";
    assert_eq!(
        AudioProtocol::resolve("volcengine_ark_audio", "/v1/audio/speech", &empty),
        AudioProtocol::VolcArkAudioGen
    );
    assert_eq!(
        AudioProtocol::resolve("tkeapi", native_path, &empty),
        AudioProtocol::VolcArkAudioGen
    );

    let hdrs = axum::http::HeaderMap::new();
    let req = serde_json::json!({
        "model": "doubao-seed-audio-1-5-261128",
        "content": [{ "type": "text", "text": "欢迎体验音频生成 1.5" }],
        "output_format": "mp3"
    });
    assert_eq!(
        extract_audio_model(native_path, true, &hdrs, &req),
        Some("doubao-seed-audio-1-5-261128")
    );
    assert_eq!(
        extract_response_format(&req, AudioProtocol::VolcArkAudioGen),
        "mp3"
    );
    assert_eq!(
        extract_response_format(&empty, AudioProtocol::VolcArkAudioGen),
        "wav"
    );

    // 正常响应：严格按 usage.duration_ms 折算秒数（忽略 final_duration_ms）
    let ok_json = serde_json::json!({
        "id": "req-1",
        "model": "doubao-seed-audio-1-5-261128",
        "content": {
            "audios": [
                { "url": "https://example.com/track1.wav", "type": "speaker" },
                { "url": "https://example.com/track2.wav", "type": "bgm" }
            ]
        },
        "output_format": "wav",
        "usage": { "duration_ms": 60000, "final_duration_ms": 30000 }
    })
    .to_string();
    let parsed = take_volc_ark_audio_gen(&ok_json).expect("valid 1.5 response");
    assert!((parsed.duration_seconds - 60.0).abs() < 1e-6);
    assert_eq!(parsed.first_url, "https://example.com/track1.wav");
    assert_eq!(parsed.output_format.as_deref(), Some("wav"));
    assert_eq!(parsed.track_count, 2);

    // 审核/业务错误或缺少 duration_ms/音频 URL 必须报错触发 0 费退费
    assert!(take_volc_ark_audio_gen(r#"{"error":{"code":"ContentFilter","message":"blocked"}}"#).is_err());
    assert!(take_volc_ark_audio_gen(r#"{"content":{"audios":[]},"usage":{"duration_ms":5000}}"#).is_err());
    assert!(take_volc_ark_audio_gen(r#"{"content":{"audios":[{"url":"https://a.wav"}]},"usage":{"duration_ms":0}}"#).is_err());
}

#[tokio::test]
async fn finish_json_audio_keeps_json_urls_and_sanitizes_large_base64() {
    // 1.5 原生 JSON：签名 URL 与元数据完整保留
    let signed_url = "https://ark-acg-cn-beijing.tos-cn-beijing.volces.com/a/b.wav?X-Tos-Algorithm=TOS4-HMAC-SHA256&X-Tos-Signature=0123456789abcdef";
    let ark_raw = serde_json::json!({
        "id": "0217962787642969",
        "content": { "audios": [{ "url": signed_url }] },
        "usage": { "duration_ms": 4040 }
    })
    .to_string();
    let (raw, resp_log, url_fallback) = super::passthrough::finish_json_audio(
        true,
        ark_raw.clone(),
        Vec::new(),
        Some(signed_url),
        "wav",
        "方舟音频生成结果",
        axum::http::HeaderMap::new(),
    )
    .await;
    assert!(!url_fallback);
    assert_eq!(raw.body.as_ref(), ark_raw.as_bytes());
    let log_val: serde_json::Value = serde_json::from_str(&resp_log).expect("valid json log");
    assert_eq!(log_val["id"], "0217962787642969");
    assert_eq!(log_val["content"]["audios"][0]["url"], signed_url);

    // 兼容入口外链不可达时：不报错、不退费，降级直接透传含上游 URL 的原始 JSON
    let (fb_raw, _, fb_flag) = super::passthrough::finish_json_audio(
        false,
        ark_raw.clone(),
        Vec::new(),
        Some("http://127.0.0.1:1/unreachable.wav"),
        "wav",
        "方舟音频生成结果",
        axum::http::HeaderMap::new(),
    )
    .await;
    assert!(fb_flag);
    assert_eq!(fb_raw.content_type, "application/json");
    assert_eq!(fb_raw.body.as_ref(), ark_raw.as_bytes());

    // 1.0 / 百炼兼容入口（返回二进制音频）：日志存脱敏 JSON，大 Base64 自动压缩且保留合法 JSON 结构
    let big_b64 = "A".repeat(300);
    let b64_raw = serde_json::json!({
        "code": 0,
        "original_duration": 4.04,
        "audio": big_b64
    })
    .to_string();
    let (bin_raw, b64_log, bin_fb) = super::passthrough::finish_json_audio(
        false,
        b64_raw,
        vec![1, 2, 3, 4],
        None,
        "mp3",
        "音频生成结果",
        axum::http::HeaderMap::new(),
    )
    .await;
    assert!(!bin_fb);
    assert_eq!(bin_raw.body.as_ref(), &[1, 2, 3, 4]);
    let b64_val: serde_json::Value = serde_json::from_str(&b64_log).expect("valid sanitized json");
    assert_eq!(b64_val["original_duration"], 4.04);
    assert_eq!(b64_val["audio"], "base64数据");
}

#[test]
fn billing_guards_skip_empty_text_zero_usage_and_preserve_cjk2_on_passthrough() {
    // 空字符串字段不得短路后续真实文本，且覆盖火山 2.0 req_params.ssml
    assert_eq!(
        extract_request_text(&serde_json::json!({ "input": "", "text": "一万字" })),
        "一万字"
    );
    assert_eq!(
        extract_request_text(&serde_json::json!({ "input": "  ", "ssml": "<speak>你好</speak>" })),
        "<speak>你好</speak>"
    );
    assert_eq!(
        extract_request_text(&serde_json::json!({ "input": { "text": "", "text_prompt": "海浪声" } })),
        "海浪声"
    );
    assert_eq!(
        extract_request_text(&serde_json::json!({ "req_params": { "text": "", "ssml": "<speak>hi</speak>" } })),
        "<speak>hi</speak>"
    );
    // 命中非空文本后保留首尾空白，确保与发往上游原串（空格/换行均计 1 字符）一致
    let padded_body = serde_json::json!({ "text": " 你好\n" });
    let raw_padded = extract_request_text(&padded_body);
    assert_eq!(raw_padded, " 你好\n");
    assert_eq!(
        count_bill_chars(AudioProtocol::VolcTtsV3, raw_padded, "doubao-seed-tts-3.0", None),
        6
    );

    // 火山 TTS 2.0 usage.text_words = 0 视为无效，必须回退本地字符保底
    let zero_tw = concat!(
        "data: {\"code\":0,\"message\":\"\",\"data\":\"SGVsbG8=\"}\n",
        "data: {\"code\":20000000,\"message\":\"done\",\"usage\":{\"text_words\":0}}\n"
    );
    assert_eq!(scan_volcengine_tts_native(zero_tw), Ok(None));
    assert_eq!(consume_volcengine_tts_sse(zero_tw, 9).unwrap().1, 9);

    // BinaryPassthrough 缺计量头时：TTS 3.0 / 阿里 Plus 仍按汉字=2 计费，2.0 / OpenAI 按 1 计费
    let passthrough = AudioProtocol::BinaryPassthrough { is_tkeapi: false };
    assert_eq!(count_bill_chars(passthrough, "你好!", "doubao-seed-tts-3.0", None), 5);
    assert_eq!(
        count_bill_chars(passthrough, "你好!", "custom-alias", Some("qwen-audio-3.1-tts-plus")),
        5
    );
    assert_eq!(count_bill_chars(passthrough, "你好!", "seed-tts-2.0", None), 3);
}
