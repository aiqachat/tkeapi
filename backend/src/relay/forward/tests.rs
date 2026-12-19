/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::relay::usage_extractor::ExtractedFeatures;
use serde_json::{json, Value};

#[test]
fn merchant_fal_preserves_reference_positions_after_conversion() {
    let request = json!({"videos": ["https://example.test/v.mp4", "https://example.test/v.mp4"], "audios": ["https://example.test/a.mp3", "https://example.test/a.mp3"]});
    let upstream = vendors::build_fal_video_body(&request);
    assert_eq!(upstream["reference_video_urls"].as_array().unwrap().len(), 2);
    assert_eq!(upstream["reference_audio_urls"].as_array().unwrap().len(), 2);
    assert_eq!(crate::relay::proxy::extract_request_video_urls(&upstream, true).unwrap().len(), 2);
    assert_eq!(crate::relay::proxy::extract_request_audio_urls(&upstream, true).unwrap().len(), 2);
}

#[tokio::test]
async fn merchant_fal_completed_requires_reliable_result_response() {
    use axum::response::IntoResponse;
    let app = axum::Router::new().route("/{kind}", axum::routing::get(|axum::extract::Path(kind): axum::extract::Path<String>| async move {
        match kind.as_str() {
            "accepted" => (axum::http::StatusCode::ACCEPTED, "{}").into_response(),
            "failure" => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "{\"error\":\"unavailable\"}").into_response(),
            "invalid" => (axum::http::StatusCode::OK, "{").into_response(),
            "empty" => (axum::http::StatusCode::OK, "{}").into_response(),
            "contradictory" => (axum::http::StatusCode::OK, "{\"status\":\"FAILED\"}").into_response(),
            "error" => (axum::http::StatusCode::OK, "{\"error\":\"unavailable\"}").into_response(),
            "matching_id" => (axum::http::StatusCode::OK, "{\"request_id\":\"task\",\"video\":{\"url\":\"https://example.test/result\"}}").into_response(),
            "conflicting_id" => (axum::http::StatusCode::OK, "{\"request_id\":\"other\",\"video\":{\"url\":\"https://example.test/result\"}}").into_response(),
            "invalid_id" => (axum::http::StatusCode::OK, "{\"request_id\":42,\"video\":{\"url\":\"https://example.test/result\"}}").into_response(),
            "null_id" => (axum::http::StatusCode::OK, "{\"request_id\":null,\"video\":{\"url\":\"https://example.test/result\"}}").into_response(),
            _ => (axum::http::StatusCode::OK, "{\"video\":{\"url\":\"https://example.test/result\"}}").into_response(),
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let status = r#"{"status":"COMPLETED","request_id":"task"}"#;
    for kind in ["accepted", "failure", "invalid", "empty", "contradictory", "error", "conflicting_id", "invalid_id", "null_id"] {
        let result = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/{kind}/status"), status.into(), true, "task").await;
        assert!(result.is_err(), "merchant result {kind} must remain unresolved");
    }
    let ok = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/ok/status"), status.into(), true, "task").await;
    assert_eq!(serde_json::from_str::<Value>(&ok.unwrap().1).unwrap()["request_id"], "task");
    let matching = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/matching_id/status"), status.into(), true, "task").await;
    assert_eq!(serde_json::from_str::<Value>(&matching.unwrap().1).unwrap()["request_id"], "task");
    let direct_mismatch = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/conflicting_id/status"), status.into(), false, "task").await;
    assert_eq!(serde_json::from_str::<Value>(&direct_mismatch.unwrap().1).unwrap()["request_id"], "other");
    let failed = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/ok/status"), r#"{"status":"COMPLETED","request_id":"task","error":"failed"}"#.into(), true, "task").await;
    assert!(failed.ok().unwrap().1.contains("FAILED"));
    let wrong_id = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/ok/status"), status.into(), true, "other").await;
    assert!(wrong_id.is_err());
    let wrong_failure = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/ok/status"), r#"{"status":"FAILED","request_id":"other"}"#.into(), true, "task").await;
    assert!(wrong_failure.is_err());
    let invalid_error = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/ok/status"), r#"{"status":"COMPLETED","request_id":"task","error":{}}"#.into(), true, "task").await;
    assert!(invalid_error.is_err());
    let direct = vendors::fal_enrich_queue_poll(&client, vec![], &format!("{base}/failure/status"), status.into(), false, "task").await;
    assert!(direct.is_ok());
    assert!(direct.ok().unwrap().1.contains("FAILED"));
    server.abort();
}

// ─────────────────────────────────────────────────────────────────────────────
// 1. 规则解析与路径匹配测试 (Rule & Path Parsing Tests)
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_forward_rule_fast_response_default_and_explicit() {
    let empty_cfg = json!({});
    let resolved_default = parse_forward_config(
        &empty_cfg,
        "/v1/video/generations",
        "/v1/video/generations",
        "eid-1",
        None,
    );
    assert!(!resolved_default.fast_response);

    let explicit_false = json!({
        "target_type": "volcengine",
        "fast_response": false
    });
    let resolved_false = parse_forward_config(
        &explicit_false,
        "/v1/video/generations",
        "/v1/video/generations",
        "eid-2",
        None,
    );
    assert!(!resolved_false.fast_response);

    let explicit_true = json!({
        "target_type": "volcengine",
        "asset_convert": true,
        "fast_response": true
    });
    let resolved_true = parse_forward_config(
        &explicit_true,
        "/v1/video/generations",
        "/v1/video/generations",
        "eid-3",
        None,
    );
    assert!(resolved_true.fast_response);
    assert!(resolved_true.asset_convert);

    // 级联规则未显式声明 fast_response 时，默认不自动开启快返（快返遵循字段 fast_response 为 true 才执行）
    let cascade_implicit = json!({
        "target_type": "volcengine",
        "is_cascade": true
    });
    let resolved_cascade_implicit = parse_forward_config(
        &cascade_implicit,
        "/v1/video/generations",
        "/v1/video/generations",
        "eid-4",
        None,
    );
    assert!(!resolved_cascade_implicit.fast_response);
    assert!(resolved_cascade_implicit.is_cascade);

    // 级联规则显式指定 fast_response: true 时，执行快返
    let cascade_explicit_true = json!({
        "target_type": "volcengine",
        "is_cascade": true,
        "fast_response": true
    });
    let resolved_cascade_true = parse_forward_config(
        &cascade_explicit_true,
        "/v1/video/generations",
        "/v1/video/generations",
        "eid-5",
        None,
    );
    assert!(resolved_cascade_true.fast_response);
    assert!(resolved_cascade_true.is_cascade);
}

#[test]
fn test_forward_auth_type_google_header() {
    let cfg = json!({
        "target_type": "gemini_image",
        "path_rewrite": {
            "old": "/v1/images/generations",
            "new": "/v1beta/models/${model}:generateContent"
        },
        "auth_type": "x-goog-api-key"
    });
    let resolved = parse_forward_config(
        &cfg,
        "/v1/images/generations",
        "/v1/images/generations",
        "eid-goog",
        None,
    );
    assert_eq!(resolved.target_type, "gemini_image");
    assert_eq!(resolved.auth_type, "x-goog-api-key");

    // 验证 URL 构建不携带 ?key=
    let upstream_url = build_upstream_url(
        "https://generativelanguage.googleapis.com",
        &resolved,
        "imagen-3.0-generate-002",
        "AIzaSyD-dummy-key",
    );
    assert_eq!(
        upstream_url,
        "https://generativelanguage.googleapis.com/v1beta/models/imagen-3.0-generate-002:generateContent"
    );
    assert!(!upstream_url.contains("key="));

    // 验证 Header 正确生成 x-goog-api-key
    let headers = build_auth_headers(&resolved, "  AIzaSyD-dummy-key  ", true);
    assert_eq!(
        headers,
        vec![("x-goog-api-key".to_string(), "AIzaSyD-dummy-key".to_string())]
    );
}

#[test]
fn test_forward_path_matches_with_model_macro() {
    assert!(path_matches(
        "/v1/models/gemini-nano-banana-2.1:generateContent",
        "/v1/models/${model}:generateContent"
    ));
    assert!(path_matches(
        "/v1/models/gemini-2.0-flash:streamGenerateContent",
        "/v1/models/${model}:streamGenerateContent"
    ));
    assert!(path_matches(
        "/v1beta/models/gemini-2.5-flash:generateContent",
        "/v1beta/models/${model}:generateContent"
    ));

    // 验证多路由 path_rewrites 解析能够根据真实请求路径精准匹配
    let cfg = json!({
        "target_type": "gemini_image",
        "path_rewrites": [
            { "old": "/v1/images/generations", "new": "/v1beta/models/${model}:generateContent" },
            { "old": "/v1/models/${model}:generateContent", "new": "/v1/models/${model}:generateContent" },
            { "old": "/v1beta/models/${model}:generateContent", "new": "/v1beta/models/${model}:generateContent" }
        ],
        "auth_type": "x-goog-api-key"
    });

    // 场景 A: 客户端调用新官方路由
    let req_a = "/v1/models/gemini-nano-banana-2.1:generateContent";
    let resolved_a = parse_forward_config(&cfg, "/v1/images/generations", req_a, "eid-goog-a", None);
    assert_eq!(resolved_a.upstream_path, "/v1/models/${model}:generateContent");
    let upstream_a = build_upstream_url(
        "https://generativelanguage.googleapis.com",
        &resolved_a,
        "gemini-nano-banana-2.1",
        "key123",
    );
    assert_eq!(
        upstream_a,
        "https://generativelanguage.googleapis.com/v1/models/gemini-nano-banana-2.1:generateContent"
    );

    // 场景 B: 客户端调用 OpenAI 兼容生图 (默认映射至最具兼容性的 /v1beta)
    let req_b = "/v1/images/generations";
    let resolved_b = parse_forward_config(&cfg, "/v1/images/generations", req_b, "eid-goog-b", None);
    assert_eq!(resolved_b.upstream_path, "/v1beta/models/${model}:generateContent");

    // 场景 C: 客户端调用老官方路由
    let req_c = "/v1beta/models/imagen-3.0-generate-002:generateContent";
    let resolved_c = parse_forward_config(&cfg, "/v1/images/generations", req_c, "eid-goog-c", None);
    assert_eq!(resolved_c.upstream_path, "/v1beta/models/${model}:generateContent");
}

#[test]
fn test_is_google_native_path() {
    assert!(is_google_native_path("/v1/models/gemini-3-pro-image:generateContent"));
    assert!(is_google_native_path("/v1beta/models/gemini-2.5-flash:generateContent"));
    assert!(is_google_native_path("/v1/models/gemini-2.0-flash:streamGenerateContent"));
    assert!(is_google_native_path("v1/models/imagen-3.0:generateContent?key=abc"));
    assert!(is_google_native_path("/v1beta/models/imagen-3.0:generateContent|/upstream"));

    // OpenAI 与其它路由应为 false
    assert!(!is_google_native_path("/v1/chat/completions"));
    assert!(!is_google_native_path("/v1/images/generations"));
    assert!(!is_google_native_path("/v1/messages"));
}

#[test]
fn test_volc_mediakit_merged_forward_rules_and_paths() {
    use crate::db::migrations::helpers::volc_mediakit_image::{
        SUBTITLE_ERASE_FORWARD_JSON, VIDEO_ENHANCE_FORWARD_JSON,
    };
    let sub_cfg: Value = serde_json::from_str(SUBTITLE_ERASE_FORWARD_JSON).expect("valid subtitle json");
    let enh_cfg: Value = serde_json::from_str(VIDEO_ENHANCE_FORWARD_JSON).expect("valid enhance json");

    // 1. 字幕擦除规则同时匹配 /v1/video/generations、/api/v1/tools/erase-video-subtitle 与 -pro
    let sub_rewrites = collect_rewrites(&sub_cfg);
    for path in [
        "/v1/video/generations",
        "/api/v1/tools/erase-video-subtitle",
        "/api/v1/tools/erase-video-subtitle-pro",
    ] {
        assert!(
            sub_rewrites
                .iter()
                .any(|(old, new)| path_matches(path, old) || path_matches(path, new)),
            "subtitle rule should match {path}"
        );
    }

    // 2. 合并后的视频画质增强规则同时匹配 OpenAI 与 5 个官方端点（含视频插帧与深度动作捕捉）
    let enh_rewrites = collect_rewrites(&enh_cfg);
    for path in [
        "/v1/video/generations",
        "/api/v1/tools/enhance-video",
        "/api/v1/tools/enhance-video-fast",
        "/api/v1/tools/enhance-video-generative",
        "/api/v1/tools/video-frame-interpolation",
        "/api/v1/tools/video-depth",
    ] {
        assert!(
            enh_rewrites
                .iter()
                .any(|(old, new)| path_matches(path, old) || path_matches(path, new)),
            "video enhance rule should match {path}"
        );
    }

    // 3. 验证 apply_volc_enhance_path 按 mid 与 model_id 精准覆写真实上游路径
    #[cfg(feature = "plugin_volcengine_enhance")]
    {
        let mut fwd_pro = parse_forward_config(
            &sub_cfg,
            "/v1/video/generations",
            "/v1/video/generations",
            "eid-sub",
            Some("vvs-ep".to_string()),
        );
        crate::api::plugins::apply_volc_enhance_path(
            &mut fwd_pro,
            "volc_video_subtitle_erase_pro",
        );
        assert_eq!(fwd_pro.upstream_path, "/api/v1/tools/erase-video-subtitle-pro");

        let mut fwd_fast = parse_forward_config(
            &enh_cfg,
            "/v1/video/generations",
            "/v1/video/generations",
            "eid-enh",
            None,
        );
        crate::api::plugins::apply_volc_enhance_path(&mut fwd_fast, "volc_video_enhance_fast");
        assert_eq!(fwd_fast.upstream_path, "/api/v1/tools/enhance-video-fast");

        let mut fwd_vfi = parse_forward_config(
            &enh_cfg,
            "/api/v1/tools/video-frame-interpolation",
            "/api/v1/tools/video-frame-interpolation",
            "eid-enh",
            Some("vvi-fi".to_string()),
        );
        crate::api::plugins::apply_volc_enhance_path(&mut fwd_vfi, "volc_video_frame_interpolation");
        assert_eq!(fwd_vfi.upstream_path, "/api/v1/tools/video-frame-interpolation");
        assert_eq!(fwd_vfi.poll_path.as_deref(), Some("/api/v1/tasks/${task_id}"));

        let mut fwd_depth = parse_forward_config(
            &enh_cfg,
            "/api/v1/tools/video-depth",
            "/api/v1/tools/video-depth",
            "eid-enh",
            Some("vvd-mc".to_string()),
        );
        crate::api::plugins::apply_volc_enhance_path(&mut fwd_depth, "volc_video_depth");
        assert_eq!(fwd_depth.upstream_path, "/api/v1/tools/video-depth");
        assert_eq!(fwd_depth.poll_path.as_deref(), Some("/api/v1/tasks/${task_id}"));

        // 4. 验证 build_volcengine_media_enhance_body 透传 media_output_destination 与 video-depth 的官方 model
        let depth_body = crate::api::plugins::build_volcengine_media_enhance_body(
            "vvd-mc",
            &serde_json::json!({
                "video_url": "https://example.com/a.mp4",
                "model": "standard",
                "media_output_destination": "tos://my-bucket/out"
            }),
        );
        assert_eq!(depth_body["model"], "standard");
        assert_eq!(depth_body["media_output_destination"], "tos://my-bucket/out");

        // 传入本系统 model_id 时不透传给火山 depth 接口
        let depth_sys = crate::api::plugins::build_volcengine_media_enhance_body(
            "vvd-mc",
            &serde_json::json!({
                "video_url": "https://example.com/a.mp4",
                "model": "volc_video_depth"
            }),
        );
        assert!(depth_sys.get("model").is_none());

        // 5. 模型库副本分配新数字 mid 时回退 model 保留预置参数构建
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let fw = |m: &str| super::ResolvedForward { target_type: "volcengine_media_enhance".into(), mid: Some(m.into()), ..Default::default() };
        let img = rt.block_on(super::transform_request_body(&fw("10086"), "volc_image_enhance", &serde_json::json!({"image_url": "https://e.com/x.png"}), "图片", None, None));
        assert_eq!(img["multiple"], 1);
        let vid = rt.block_on(super::transform_request_body(&fw("10086"), "volc_video_enhance_professional", &serde_json::json!({"video_url": "https://e.com/v.mp4", "color_style": "vivid"}), "视频", None, None));
        assert_eq!(vid["tool_version"], "professional");
        assert_eq!(vid["color_style"], "vivid");
    }
}

#[test]
fn test_res_limit_parsing() {
    let json_str = r#"{
        "is_cascade": true,
        "res_limit": {
            "720p": 960,
            "720p@1:1": 960,
            "720@3:4": 834,
            "1080p": 1440,
            "invalid": 0
        }
    }"#;
    let val: Value = serde_json::from_str(json_str).unwrap();
    let map = parse_res_i64_map(&val, "res_limit");
    assert_eq!(map.get("720p"), Some(&960));
    assert_eq!(map.get("720p@1:1"), Some(&960));
    assert_eq!(map.get("720p@3:4"), Some(&834));
    assert_eq!(map.get("1080p"), Some(&1440));
    assert_eq!(map.get("invalid"), None);
}

#[test]
fn test_dashscope_video_headers_with_moderation() {
    let normal_cfg = json!({
        "target_type": "dashscope",
        "path_rewrite": {
            "old": "/v1/video/generations",
            "new": "/api/v1/services/aigc/video-generation/video-synthesis"
        },
        "auth_type": "bearer",
        "poll_path": "/api/v1/tasks/${task_id}"
    });
    let no_mod_cfg = json!({
        "target_type": "dashscope",
        "moderation": true,
        "path_rewrite": {
            "old": "/v1/video/generations",
            "new": "/api/v1/services/aigc/video-generation/video-synthesis"
        },
        "auth_type": "bearer",
        "poll_path": "/api/v1/tasks/${task_id}"
    });

    let resolved_normal = parse_forward_config(&normal_cfg, "/v1/video/generations", "/v1/video/generations", "eid-normal", None);
    let resolved_no_mod = parse_forward_config(&no_mod_cfg, "/v1/video/generations", "/v1/video/generations", "eid-no-mod", None);

    assert!(!resolved_normal.asset_moderation);
    assert!(resolved_no_mod.asset_moderation);

    // 1. 普通规则 POST 阶段：包含 X-DashScope-Async，不包含 X-DashScope-DataInspection
    let headers_normal_post = build_auth_headers(&resolved_normal, "sk-test", true);
    assert!(headers_normal_post.iter().any(|(k, v)| k == "X-DashScope-Async" && v == "enable"));
    assert!(!headers_normal_post.iter().any(|(k, _)| k == "X-DashScope-DataInspection"));

    // 2. 无审核规则 POST 阶段：同时包含 X-DashScope-Async 与 X-DashScope-DataInspection
    let headers_no_mod_post = build_auth_headers(&resolved_no_mod, "sk-test", true);
    assert!(headers_no_mod_post.iter().any(|(k, v)| k == "X-DashScope-Async" && v == "enable"));
    assert!(headers_no_mod_post.iter().any(|(k, v)| k == "X-DashScope-DataInspection" && v == r#"{"input":"disable","output":"disable"}"#));

    // 3. GET 轮询阶段：两者均不包含 DashScope 异步提交专用头，仅保持 Bearer 鉴权
    let headers_normal_get = build_auth_headers(&resolved_normal, "sk-test", false);
    assert!(!headers_normal_get.iter().any(|(k, _)| k == "X-DashScope-Async" || k == "X-DashScope-DataInspection"));
    assert_eq!(headers_normal_get, vec![("Authorization".to_string(), "Bearer sk-test".to_string())]);

    let headers_no_mod_get = build_auth_headers(&resolved_no_mod, "sk-test", false);
    assert!(!headers_no_mod_get.iter().any(|(k, _)| k == "X-DashScope-Async" || k == "X-DashScope-DataInspection"));
    assert_eq!(headers_no_mod_get, vec![("Authorization".to_string(), "Bearer sk-test".to_string())]);
}

#[tokio::test]
async fn test_gpt_image_transform_removes_deprecated_response_format() {
    let resolved = ResolvedForward {
        target_type: "gpt".to_string(),
        ..Default::default()
    };
    let body = json!({
        "model": "gpt-image-2.5",
        "prompt": "a cute cat",
        "response_format": "url",
        "size": "1024x1024",
        "image": "https://example.com/test.png"
    });
    let res = transform_request_body(&resolved, "gpt-image-2.5", &body, "图片", None, None).await;
    assert_eq!(res["model"], "gpt-image-2.5");
    assert!(res.get("response_format").is_none(), "必须剔除已弃用的 response_format");
    assert!(res.get("image").is_none(), "原单图字段需被移出");
    assert_eq!(
        res["images"],
        json!([{ "image_url": "https://example.com/test.png" }])
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. 腾讯云 / 混元转发体测试 (Tencent & TokenHub Forward Body Tests)
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_build_tokenhub_image_v3_body() {
    let input = json!({
        "prompt": "orange cat on window",
        "size": "1024x1024",
        "n": 1,
        "response_format": "url",
        "images": [
            "https://example.com/ref1.png",
            "https://example.com/ref2.png",
            "https://example.com/ref3.png",
            "https://example.com/ref4.png"
        ],
        "revise": true
    });
    let body = build_tokenhub_image_v3_body("hy-image-v3", &input);
    assert_eq!(body["model"], "hy-image-v3");
    assert_eq!(body["prompt"], "orange cat on window");
    assert_eq!(body["size"], "1024x1024");
    assert_eq!(body["revise"], true);
    assert_eq!(
        body["images"],
        json!([
            "https://example.com/ref1.png",
            "https://example.com/ref2.png",
            "https://example.com/ref3.png"
        ])
    );
    assert!(body.get("n").is_none());
    assert!(body.get("response_format").is_none());
}

#[test]
fn test_build_tokenhub_image_v35_body() {
    let input = json!({
        "prompt": "golden retriever running on beach",
        "size": "4096x4096",
        "image": "https://example.com/ref.png",
        "seed": 123456
    });
    let body = build_tokenhub_image_v35_body("hy-image-v3.5-preview", &input);
    assert_eq!(body["model"], "hy-image-v3.5-preview");
    assert_eq!(body["size"], "4096x4096");
    assert_eq!(body["seed"], 123456);
    assert!(body.get("prompt").is_none());
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0]["role"], "user");
    let content = msgs[0]["content"].as_array().unwrap();
    assert_eq!(content[0]["type"], "text");
    assert_eq!(content[0]["text"], "golden retriever running on beach");
    assert_eq!(content[1]["type"], "image_url");
    assert_eq!(content[1]["image_url"]["url"], "https://example.com/ref.png");
    assert_eq!(body["extra"]["dialect"], "hy-image-3.5-api");

    // 已有 extra 其它字段但缺 dialect 时自动补齐；已有非空 dialect 时原样保留
    let b1 = build_tokenhub_image_v35_body("hy-image-v3.5-preview", &json!({ "prompt": "cat", "extra": { "foo": 1 } }));
    assert_eq!((&b1["extra"]["foo"], &b1["extra"]["dialect"]), (&json!(1), &json!("hy-image-3.5-api")));
    let b2 = build_tokenhub_image_v35_body("hy-image-v3.5-preview", &json!({ "prompt": "cat", "extra": { "dialect": "custom-api" } }));
    assert_eq!(b2["extra"]["dialect"], "custom-api");
}

#[test]
fn test_build_tencent_vod_video_body_vidu_params() {
    let input = json!({
        "prompt": "flying dragon in sky",
        "duration": 5,
        "resolution": "720p",
        "aspect_ratio": "16:9",
        "audio": true,
        "off_peak": true,
        "sounds": ["https://example.com/sound.mp3"],
        "images": [
            "https://example.com/start.png",
            "https://example.com/end.png"
        ]
    });

    let body = build_tencent_vod_video_body("Vidu@q3-pro", &input);
    assert_eq!(body["ModelName"], "Vidu");
    assert_eq!(body["ModelVersion"], "q3-pro");
    assert_eq!(body["Prompt"], "flying dragon in sky");
    assert_eq!(body["OutputConfig"]["Duration"], 5.0);
    assert_eq!(body["OutputConfig"]["Resolution"], "720P");
    assert_eq!(body["OutputConfig"]["AspectRatio"], "16:9");
    assert_eq!(body["OutputConfig"]["AudioGeneration"], "Enabled");
    assert_eq!(body["OutputConfig"]["OffPeak"], "Enabled");

    // 验证 2 张图默认参考生：无显式 role 时统一 Reference（不再自动首尾帧），音频仍进 FileInfos
    assert!(body.get("LastFrameUrl").is_none());
    let fi = body["FileInfos"].as_array().unwrap();
    assert_eq!(fi.len(), 3);
    assert!(fi.iter().any(|f| f["Category"] == "Audio" && f["Url"] == "https://example.com/sound.mp3"));
    assert!(fi.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "Reference" && f["Url"] == "https://example.com/start.png"));
    assert!(fi.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "Reference" && f["Url"] == "https://example.com/end.png"));

    // 显式 role 指定首尾帧时仍映射 FirstFrame / LastFrame（向前兼容）
    let input_frames = json!({
        "prompt": "flying dragon in sky",
        "images": [
            { "url": "https://example.com/start.png", "role": "first_frame" },
            { "url": "https://example.com/end.png", "role": "last_frame" }
        ]
    });
    let body_frames = build_tencent_vod_video_body("Vidu@q3-pro", &input_frames);
    let fi_fr = body_frames["FileInfos"].as_array().unwrap();
    assert!(fi_fr.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "FirstFrame" && f["Url"] == "https://example.com/start.png"));
    assert!(fi_fr.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "LastFrame" && f["Url"] == "https://example.com/end.png"));

    // 验证视频参考输入 Category 为 Video
    let input_with_video = json!({
        "prompt": "flying dragon",
        "videos": ["https://example.com/ref.mp4"]
    });
    let body_video = build_tencent_vod_video_body("Vidu@q3-pro", &input_with_video);
    let fi_v = body_video["FileInfos"].as_array().unwrap();
    assert!(fi_v.iter().any(|f| f["Category"] == "Video" && f["Usage"] == "Reference" && f["Url"] == "https://example.com/ref.mp4"));

    // 验证 OpenAI / contents 结构的多模态首尾帧转换
    let input_contents = json!({
        "contents": [
            { "type": "prompt", "text": "cat walking" },
            { "type": "first_frame", "url": "https://example.com/c1.png" },
            { "type": "last_frame", "url": "https://example.com/c2.png" }
        ]
    });
    let body_contents = build_tencent_vod_video_body("Vidu@q3-pro", &input_contents);
    assert!(body_contents.get("LastFrameUrl").is_none());
    let fi_c = body_contents["FileInfos"].as_array().unwrap();
    assert!(fi_c.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "FirstFrame" && f["Url"] == "https://example.com/c1.png"));
    assert!(fi_c.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "LastFrame" && f["Url"] == "https://example.com/c2.png"));

    // 验证腾讯云 Kling 模型视频参数转为 ReferenceType (base vs feature)
    let input_kling_contents = json!({
        "contents": [
            { "type": "prompt", "text": "kling omni video" },
            { "type": "base_video", "url": "https://example.com/base.mp4" },
            { "type": "feature_video", "url": "https://example.com/feature.mp4" }
        ]
    });
    let body_kling = build_tencent_vod_video_body("Kling@v1.5", &input_kling_contents);
    let fi_kling = body_kling["FileInfos"].as_array().unwrap();
    assert!(fi_kling.iter().any(|f| f["Category"] == "Video" && f["ReferenceType"] == "base" && f["Url"] == "https://example.com/base.mp4"));
    assert!(fi_kling.iter().any(|f| f["Category"] == "Video" && f["ReferenceType"] == "feature" && f["Url"] == "https://example.com/feature.mp4"));

    // 验证顶层 videos 显式指定角色或其它模型（GV 等）的 ReferenceType 注入，无 ref_type 则不注入保持向前兼容
    let input_kling_videos = json!({
        "prompt": "kling omni video",
        "videos": [
            { "url": "https://example.com/b.mp4", "role": "base" },
            { "url": "https://example.com/f.mp4", "role": "feature" },
            { "url": "https://example.com/plain.mp4" }
        ]
    });
    let body_kv = build_tencent_vod_video_body("Kling", &input_kling_videos);
    let fi_kv = body_kv["FileInfos"].as_array().unwrap();
    assert!(fi_kv.iter().any(|f| f["Category"] == "Video" && f["ReferenceType"] == "base" && f["Url"] == "https://example.com/b.mp4"));
    assert!(fi_kv.iter().any(|f| f["Category"] == "Video" && f["ReferenceType"] == "feature" && f["Url"] == "https://example.com/f.mp4"));
    assert!(fi_kv.iter().any(|f| f["Category"] == "Video" && f.get("ReferenceType").is_none() && f["Url"] == "https://example.com/plain.mp4"));

    // 验证豆包/火山 Seedance 2.0 在腾讯云上的透传参数（return_last_frame 与 omni_reference_task_type）注入 ExtInfo.AdditionalParameters
    let input_seedance = json!({
        "prompt": "seedance omni task",
        "return_last_frame": true,
        "omni_reference_task_type": "video_to_video"
    });
    let body_seedance = build_tencent_vod_video_body("Seedance@v2", &input_seedance);
    let ext_str = body_seedance["ExtInfo"].as_str().unwrap();
    let ext_map: Value = serde_json::from_str(ext_str).unwrap();
    let add_str = ext_map["AdditionalParameters"].as_str().unwrap();
    let add_map: Value = serde_json::from_str(add_str).unwrap();
    assert_eq!(add_map["return_last_frame"], true);
    assert_eq!(add_map["omni_reference_task_type"], "video_to_video");

    // 验证腾讯云 Kling 4.0 图生视频：中间帧 middle_frame 转换为 ReferenceType: middle_image (Usage: Reference)
    let input_kling_40 = json!({
        "contents": [
            { "type": "prompt", "text": "kling 4.0 car" },
            { "type": "first_frame", "url": "https://example.com/first.png" },
            { "type": "middle_frame", "url": "https://example.com/mid.png" },
            { "type": "last_frame", "url": "https://example.com/last.png" }
        ],
        "SubjectInfos": [
            { "Id": "324698887867107" }
        ]
    });
    let body_k40 = build_tencent_vod_video_body("Kling@4.0", &input_kling_40);
    assert_eq!(body_k40["ModelName"], "Kling");
    assert_eq!(body_k40["ModelVersion"], "4.0");
    assert_eq!(body_k40["SubjectInfos"][0]["Id"], "324698887867107");
    let fi_k40 = body_k40["FileInfos"].as_array().unwrap();
    assert!(fi_k40.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "FirstFrame" && f.get("ReferenceType").is_none() && f["Url"] == "https://example.com/first.png"));
    assert!(fi_k40.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "Reference" && f["ReferenceType"] == "middle_image" && f["Url"] == "https://example.com/mid.png"));
    assert!(fi_k40.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "LastFrame" && f.get("ReferenceType").is_none() && f["Url"] == "https://example.com/last.png"));

    // 验证腾讯云 Kling 4.0-Omni 全能参考生视频：元素参考图 refer_image (ReferenceType: refer_image) 与特征视频
    let input_kling_omni = json!({
        "contents": [
            { "type": "prompt", "text": "kling 4.0 omni" },
            { "type": "refer_image", "url": "https://example.com/ref.png" },
            { "type": "feature_video", "url": "https://example.com/feat.mp4" }
        ]
    });
    let body_omni = build_tencent_vod_video_body("Kling@4.0-Omni", &input_kling_omni);
    assert_eq!(body_omni["ModelName"], "Kling");
    assert_eq!(body_omni["ModelVersion"], "4.0-Omni");
    let fi_omni = body_omni["FileInfos"].as_array().unwrap();
    assert!(fi_omni.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "Reference" && f["ReferenceType"] == "refer_image" && f["Url"] == "https://example.com/ref.png"));
    assert!(fi_omni.iter().any(|f| f["Category"] == "Video" && f["Usage"] == "Reference" && f["ReferenceType"] == "feature" && f["Url"] == "https://example.com/feat.mp4"));

    let input_voice = json!({
        "contents": [
            { "type": "prompt", "text": "她说 @voice_1: 你好" },
            { "type": "voice", "voice_id": "829826751244537879", "id": "voice_1" }
        ]
    });
    let body_voice = build_tencent_vod_video_body("Kling@4.0-Omni", &input_voice);
    assert_eq!(body_voice["Prompt"], "她说 @voice_1: 你好");
    assert_eq!(body_voice["ModelVersion"], "4.0-Omni");
    let ext_voice: Value = serde_json::from_str(body_voice["ExtInfo"].as_str().unwrap()).unwrap();
    let add_voice: Value = serde_json::from_str(ext_voice["AdditionalParameters"].as_str().unwrap()).unwrap();
    assert_eq!(add_voice["voice_list"][0]["voice_id"], 829826751244537879i64);

    // 验证新版可灵 contents 主体/音色与 settings.multi_shot 映射（Prompt 保持原样透传）
    let input_kling_mixed = json!({
        "contents": [
            { "type": "prompt", "text": "让 @element_1 穿 @image_1 的衣服，用 @voice_1 说话" },
            { "type": "element", "element_id": "324698887867107", "id": "element_1" },
            { "type": "refer_image", "url": "https://example.com/cloth.png", "id": "image_1" },
            { "type": "voice", "voice_id": "942193199232594917", "id": "voice_1" }
        ],
        "settings": {
            "resolution": "1080p",
            "duration": 10,
            "audio": "native",
            "multi_shot": true
        }
    });
    let body_m4 = build_tencent_vod_video_body("Kling@4.0-Omni", &input_kling_mixed);
    assert_eq!(body_m4["SubjectInfos"], json!([{ "Id": "324698887867107" }]));
    assert_eq!(
        body_m4["Prompt"],
        "让 @element_1 穿 @image_1 的衣服，用 @voice_1 说话"
    );
    let ext_m4: Value = serde_json::from_str(body_m4["ExtInfo"].as_str().unwrap()).unwrap();
    let add_m4: Value = serde_json::from_str(ext_m4["AdditionalParameters"].as_str().unwrap()).unwrap();
    assert_eq!(add_m4["multi_shot"], true);
    assert_eq!(add_m4["shot_type"], "intelligence");
    assert_eq!(add_m4["voice_list"][0]["voice_id"], 942193199232594917i64);

    // 验证 settings.multi_shot=false 不写入分镜参数，显式 ExtInfo 自定义分镜透传不被覆盖
    let input_ms_false = json!({
        "prompt": "single shot",
        "settings": { "multi_shot": false }
    });
    let body_ms_false = build_tencent_vod_video_body("Kling@3.0", &input_ms_false);
    assert!(body_ms_false.get("ExtInfo").is_none());

    let input_ms_custom = json!({
        "prompt": "ignored",
        "settings": { "multi_shot": true },
        "ExtInfo": {
            "AdditionalParameters": {
                "multi_shot": true,
                "shot_type": "customize",
                "multi_prompt": [{ "index": 1, "prompt": "shot 1", "duration": "5" }]
            }
        }
    });
    let body_ms_custom = build_tencent_vod_video_body("Kling@3.0", &input_ms_custom);
    let ext_mc: Value = serde_json::from_str(body_ms_custom["ExtInfo"].as_str().unwrap()).unwrap();
    let add_mc: Value = serde_json::from_str(ext_mc["AdditionalParameters"].as_str().unwrap()).unwrap();
    assert_eq!(add_mc["shot_type"], "customize");
    assert_eq!(add_mc["multi_prompt"][0]["index"], 1);

    // 验证可灵 4.0 HDR (dynamic_range: "hdr") 与 4K 注入腾讯云 ExtInfo.AdditionalParameters 与 OutputConfig.Resolution，
    // sdr 不生成多余 ExtInfo，且与 voice_list / multi_shot 并存不覆盖
    let body_hdr_flat = build_tencent_vod_video_body(
        "Kling@4.0-Omni",
        &json!({
            "prompt": "太阳升起来了",
            "resolution": "4k",
            "aspect_ratio": "9:16",
            "duration": 15,
            "dynamic_range": "hdr"
        }),
    );
    assert_eq!(body_hdr_flat["OutputConfig"]["Resolution"], "4K");
    assert_eq!(
        body_hdr_flat["ExtInfo"],
        r#"{"AdditionalParameters":"{\"dynamic_range\":\"hdr\"}"}"#
    );

    let body_hdr_settings = build_tencent_vod_video_body(
        "Kling@4.0-Omni",
        &json!({
            "contents": [
                { "type": "prompt", "text": "日落" },
                { "type": "voice", "voice_id": "829826751244537879", "id": "v1" }
            ],
            "settings": {
                "resolution": "1080p",
                "dynamic_range": "HDR",
                "multi_shot": true
            }
        }),
    );
    let ext_hdr: Value = serde_json::from_str(body_hdr_settings["ExtInfo"].as_str().unwrap()).unwrap();
    let add_hdr: Value = serde_json::from_str(ext_hdr["AdditionalParameters"].as_str().unwrap()).unwrap();
    assert_eq!(add_hdr["dynamic_range"], "hdr");
    assert_eq!(add_hdr["multi_shot"], true);
    assert_eq!(add_hdr["voice_list"][0]["voice_id"], 829826751244537879i64);

    let body_sdr = build_tencent_vod_video_body(
        "Kling@4.0-Omni",
        &json!({ "prompt": "日出", "settings": { "dynamic_range": "sdr" } }),
    );
    assert!(body_sdr.get("ExtInfo").is_none());

    // 验证可灵 options.watermark_info.enabled 转换到腾讯云 OutputConfig.LogoAdd
    let input_kling_wm_dis = json!({
        "prompt": "kling no watermark",
        "options": {
            "watermark_info": { "enabled": false }
        }
    });
    let body_wm_dis = build_tencent_vod_video_body("Kling@v1.5", &input_kling_wm_dis);
    assert_eq!(body_wm_dis["OutputConfig"]["LogoAdd"], "Disabled");

    let input_kling_wm_en = json!({
        "prompt": "kling with watermark",
        "options": {
            "watermark_info": { "enabled": true }
        }
    });
    let body_wm_en = build_tencent_vod_video_body("Kling@v1.5", &input_kling_wm_en);
    assert_eq!(body_wm_en["OutputConfig"]["LogoAdd"], "Enabled");

    // 验证同 URL 不同角色（如首帧 + 元素参考图）双重保留，同 URL 同角色正确去重
    let input_same_url_diff_role = json!({
        "contents": [
            { "type": "prompt", "text": "parrot feathers color" },
            { "type": "first_frame", "url": "https://example.com/same.png" },
            { "type": "refer_image", "url": "https://example.com/same.png" },
            { "type": "refer_image", "url": "https://example.com/same.png" } // 相同 URL 相同角色，应去重
        ]
    });
    let body_same_url = build_tencent_vod_video_body("Kling@4.0", &input_same_url_diff_role);
    let fi_same = body_same_url["FileInfos"].as_array().unwrap();
    assert_eq!(fi_same.len(), 2);
    assert!(fi_same.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "FirstFrame" && f["Url"] == "https://example.com/same.png"));
    assert!(fi_same.iter().any(|f| f["Category"] == "Image" && f["Usage"] == "Reference" && f["ReferenceType"] == "refer_image" && f["Url"] == "https://example.com/same.png"));
}

#[test]
fn test_build_kling_v3_body_omni_and_frame_roles() {
    use super::vendors::build_kling_v3_body;

    // 1. 验证常规图片与视频转换（去掉冗余 if 判定后，只要有视频即解析入 contents）
    let input = json!({
        "prompt": "robot dance in city",
        "images": [
            "https://example.com/first.png",
            "https://example.com/last.png"
        ],
        "videos": [
            { "url": "https://example.com/edit.mp4", "role": "base" },
            { "url": "https://example.com/style.mp4", "role": "feature" }
        ],
        "settings": {
            "resolution": "1080p",
            "duration": 5
        }
    });

    let res = build_kling_v3_body(&input, "/text-to-video/${model}");
    let contents = res["contents"].as_array().unwrap();
    assert_eq!(contents[0]["type"], "prompt");
    assert_eq!(contents[0]["text"], "robot dance in city");
    // 2 张图无显式 role → 默认参考生（不再推断首尾帧）
    assert_eq!(contents[1]["type"], "refer_image");
    assert_eq!(contents[1]["url"], "https://example.com/first.png");
    assert_eq!(contents[2]["type"], "refer_image");
    assert_eq!(contents[2]["url"], "https://example.com/last.png");
    assert_eq!(contents[3]["type"], "base_video");
    assert_eq!(contents[3]["url"], "https://example.com/edit.mp4");
    assert_eq!(contents[4]["type"], "feature_video");
    assert_eq!(contents[4]["url"], "https://example.com/style.mp4");

    // 2. 验证 3 张未带 role 的图片时，第 0 张保持首帧 first_frame，第 1、2 张保持 refer_image（完全向前兼容）
    let input_3_imgs = json!({
        "prompt": "three images",
        "images": [
            "https://example.com/img1.png",
            "https://example.com/img2.png",
            "https://example.com/img3.png"
        ]
    });
    let res_3 = build_kling_v3_body(&input_3_imgs, "/v1/videos/omni-video");
    let c3 = res_3["contents"].as_array().unwrap();
    assert_eq!(c3[1]["type"], "first_frame");
    assert_eq!(c3[1]["url"], "https://example.com/img1.png");
    assert_eq!(c3[2]["type"], "refer_image");
    assert_eq!(c3[2]["url"], "https://example.com/img2.png");
    assert_eq!(c3[3]["type"], "refer_image");
    assert_eq!(c3[3]["url"], "https://example.com/img3.png");

    // 3. 验证可灵原厂 4.0 显式 middle_frame 角色透传
    let input_mid = json!({
        "prompt": "car with middle frame",
        "images": [
            { "url": "https://example.com/f.png", "role": "first_frame" },
            { "url": "https://example.com/m.png", "role": "middle_frame" },
            { "url": "https://example.com/l.png", "role": "last_frame" }
        ]
    });
    let res_mid = build_kling_v3_body(&input_mid, "/v1/videos/image-to-video");
    let cm = res_mid["contents"].as_array().unwrap();
    assert_eq!(cm[1]["type"], "first_frame");
    assert_eq!(cm[2]["type"], "middle_frame");
    assert_eq!(cm[2]["url"], "https://example.com/m.png");
    assert_eq!(cm[3]["type"], "last_frame");
}

#[test]
fn test_build_tencent_vod_image_body_gpt_image_edits() {
    // 1. 测试 OpenAI 官方 JSON images.image_url 格式及自定义像素尺寸与透明背景
    let input_json = json!({
        "prompt": "Create a lovely gift basket with these items",
        "model": "gpt-image-1.5",
        "size": "728x1024",
        "background": "transparent",
        "n": 1,
        "images": [
            { "image_url": "https://example.com/ref.png" },
            { "image_url": "data:image/png;base64,aGVsbG8=" }
        ]
    });

    let body_json = build_tencent_vod_image_body("HunyuanImage", &input_json);
    assert_eq!(body_json["ModelName"], "HunyuanImage");
    assert_eq!(body_json["Prompt"], "Create a lovely gift basket with these items");
    let fi_json = body_json["FileInfos"].as_array().unwrap();
    assert_eq!(fi_json.len(), 2);
    assert_eq!(fi_json[0]["Type"], "Url");
    assert_eq!(fi_json[0]["Url"], "https://example.com/ref.png");
    assert_eq!(fi_json[1]["Type"], "Base64");
    assert_eq!(fi_json[1]["Base64"], "aGVsbG8=");

    // 验证非比例像素 size 与 background 不转 AspectRatio，Resolution 保持默认 1K 兜底，直接进入 ExtInfo.AdditionalParameters
    assert!(body_json["OutputConfig"].get("AspectRatio").is_none());
    assert_eq!(body_json["OutputConfig"]["Resolution"], "1K");
    let ext_str = body_json["ExtInfo"].as_str().unwrap();
    let ext_obj: Value = serde_json::from_str(ext_str).unwrap();
    let add_str = ext_obj["AdditionalParameters"].as_str().unwrap();
    let add_obj: Value = serde_json::from_str(add_str).unwrap();
    assert_eq!(add_obj["size"], "728x1024");
    assert_eq!(add_obj["background"], "transparent");

    // 2. 测试纯比例格式（如 aspect_ratio: "16:9"）：正确转为 AspectRatio 并搭配默认 Resolution，不生成 ExtInfo
    let input_ratio = json!({
        "prompt": "scenery landscape",
        "aspect_ratio": "16:9"
    });
    let body_ratio = build_tencent_vod_image_body("HunyuanImage", &input_ratio);
    assert_eq!(body_ratio["OutputConfig"]["AspectRatio"], "16:9");
    assert_eq!(body_ratio["OutputConfig"]["Resolution"], "1K");
    assert!(body_ratio.get("ExtInfo").is_none());

    // 3. 测试 Multipart 表单 image[] 格式
    let input_multipart = json!({
        "prompt": "Edit image via multipart",
        "image[]": [
            "data:image/jpeg;base64,dGVzdA=="
        ]
    });
    let body_multipart = build_tencent_vod_image_body("HunyuanImage", &input_multipart);
    let fi_multipart = body_multipart["FileInfos"].as_array().unwrap();
    assert_eq!(fi_multipart.len(), 1);
    assert_eq!(fi_multipart[0]["Type"], "Base64");
    assert_eq!(fi_multipart[0]["Base64"], "dGVzdA==");

    // 4. 测试包含 k/K 的 size 兼容转为 Resolution（如 size: "2k"），且不泄露到 ExtInfo
    let input_k_size = json!({
        "prompt": "futuristic city",
        "size": "2k"
    });
    let body_k_size = build_tencent_vod_image_body("HunyuanImage", &input_k_size);
    assert_eq!(body_k_size["OutputConfig"]["Resolution"], "2K");
    assert!(body_k_size["OutputConfig"].get("AspectRatio").is_none());
    assert!(body_k_size.get("ExtInfo").is_none());

    // 5. 测试同时传 aspect_ratio 与 size 档位（如 aspect_ratio: "16:9", size: "4K"）
    let input_ratio_and_k = json!({
        "prompt": "sunset ocean",
        "aspect_ratio": "16:9",
        "size": "4K"
    });
    let body_ratio_and_k = build_tencent_vod_image_body("HunyuanImage", &input_ratio_and_k);
    assert_eq!(body_ratio_and_k["OutputConfig"]["AspectRatio"], "16:9");
    assert_eq!(body_ratio_and_k["OutputConfig"]["Resolution"], "4K");
    assert!(body_ratio_and_k.get("ExtInfo").is_none());
}

#[test]
fn test_build_tencent_mps_create_image_body_size_and_resolution() {
    // 1. 像素 size（如 "1536x864"）直接透传进 AdditionalParameters，互斥不传 Resolution 与 AspectRatio
    let input_pixel = json!({
        "image": ["https://example.com/input.jpg"],
        "model": "arts-image2-0901",
        "n": 1,
        "prompt": "把图片的背景变成纯红色",
        "response_format": "url",
        "size": "1536x864"
    });
    let body_pixel = build_tencent_mps_create_image_body("scene-image-lite-v2", &input_pixel);
    let cfg_pixel = &body_pixel["ImageTask"]["CreateImageConfig"];
    assert_eq!(cfg_pixel["Model"], "scene-image-lite-v2");
    assert_eq!(cfg_pixel["Prompt"], "把图片的背景变成纯红色");
    assert!(cfg_pixel.get("Resolution").is_none());
    assert!(cfg_pixel.get("AspectRatio").is_none());
    assert_eq!(cfg_pixel["AdditionalParameters"], "{\"size\":\"1536x864\"}");

    // 2. 档位 size（如 "2k"）与比例 aspect_ratio 正常映射为 Resolution 与 AspectRatio
    let input_tier = json!({
        "prompt": "scenery",
        "size": "2k",
        "aspect_ratio": "16:9"
    });
    let body_tier = build_tencent_mps_create_image_body("scene-image-lite-v2", &input_tier);
    let cfg_tier = &body_tier["ImageTask"]["CreateImageConfig"];
    assert_eq!(cfg_tier["Resolution"], "2K");
    assert_eq!(cfg_tier["AspectRatio"], "16:9");
    assert!(cfg_tier.get("AdditionalParameters").is_none());
}

#[test]
fn test_extract_tencent_host_and_intl_headers() {
    assert_eq!(
        extract_tencent_host("", "vod.tencentcloudapi.com"),
        "vod.tencentcloudapi.com"
    );
    assert_eq!(
        extract_tencent_host(
            "https://vod.intl.tencentcloudapi.com/",
            "vod.tencentcloudapi.com"
        ),
        "vod.intl.tencentcloudapi.com"
    );
    assert_eq!(
        extract_tencent_host(
            "https://mps.intl.tencentcloudapi.com",
            "mps.tencentcloudapi.com"
        ),
        "mps.intl.tencentcloudapi.com"
    );

    let vod_cn = build_tencent_vod_headers(
        "ak",
        "sk",
        "CreateAigcVideoTask",
        "{}",
        "https://vod.tencentcloudapi.com",
    );
    let vod_intl = build_tencent_vod_headers(
        "ak",
        "sk",
        "CreateAigcVideoTask",
        "{}",
        "https://vod.intl.tencentcloudapi.com",
    );
    let auth_cn = vod_cn
        .iter()
        .find(|(k, _)| *k == reqwest::header::AUTHORIZATION)
        .unwrap()
        .1
        .to_str()
        .unwrap();
    let auth_intl = vod_intl
        .iter()
        .find(|(k, _)| *k == reqwest::header::AUTHORIZATION)
        .unwrap()
        .1
        .to_str()
        .unwrap();
    assert!(auth_intl.contains("/vod/tc3_request, SignedHeaders=content-type;host, Signature="));
    // 国内站与国际站因 CanonicalHeaders 中的 host 不同，生成的 Signature 必须不同
    assert_ne!(auth_cn, auth_intl);

    // 验证国际站 MPS 域名自动推断不会误落入 VOD
    let inferred_mps_intl =
        infer_forward_from_base_url("https://mps.intl.tencentcloudapi.com", "图片", None);
    assert_eq!(inferred_mps_intl.target_type, "tencent_mps_image");
    assert_eq!(inferred_mps_intl.auth_type, "tencent_mps");

    let inferred_vod_intl =
        infer_forward_from_base_url("https://vod.intl.tencentcloudapi.com", "视频", None);
    assert_eq!(inferred_vod_intl.target_type, "tencent_vod_video");
    assert_eq!(inferred_vod_intl.auth_type, "tencent_vod");
}

// ─────────────────────────────────────────────────────────────────────────────
// 4. Vidu 视频生成与动态路径测试 (Vidu Video & Dynamic Path Tests)
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_build_vidu_video_body_official_passthrough() {
    let input = json!({
        "model": "viduq4-preview",
        "prompt": "sunset over ocean",
        "duration": 5,
        "resolution": "1080p",
        "aspect_ratio": "16:9",
        "audio": true,
        "seed": 123456,
        "images": ["https://example.com/1.png"],
        "sounds": ["https://example.com/bgm.mp3"]
    });
    let res = build_vidu_video_body("viduq4-preview", &input);
    assert_eq!(res["model"], "viduq4-preview");
    assert_eq!(res["prompt"], "sunset over ocean");
    assert_eq!(res["duration"], 5);
    assert_eq!(res["resolution"], "1080p");
    assert_eq!(res["aspect_ratio"], "16:9");
    assert_eq!(res["audio"], true);
    assert_eq!(res["seed"], 123456);
    assert_eq!(res["images"], json!(["https://example.com/1.png"]));
    assert_eq!(res["sounds"], json!(["https://example.com/bgm.mp3"]));
}

#[test]
fn test_build_vidu_video_body_openai_mapping_and_frame_sort() {
    let input = json!({
        "model": "viduq4-preview",
        "prompt": "a flying eagle",
        "ratio": "9:16",
        "generate_audio": true,
        "service_tier": "flex",
        "audios": ["https://example.com/ref.mp3"],
        "images": [
            {"url": "https://example.com/tail.png", "role": "last_frame"},
            {"url": "https://example.com/head.png", "role": "first_frame"}
        ]
    });
    let res = build_vidu_video_body("viduq4-preview", &input);
    assert_eq!(res["prompt"], "a flying eagle");
    assert_eq!(res["aspect_ratio"], "9:16");
    assert_eq!(res["audio"], true);
    assert_eq!(res["resolution"], "540p");
    assert_eq!(res["off_peak"], true);
    assert_eq!(res["sounds"], json!(["https://example.com/ref.mp3"]));
    // 首尾帧排序保证：首帧排第1，尾帧排第2
    assert_eq!(
        res["images"],
        json!(["https://example.com/head.png", "https://example.com/tail.png"])
    );
}

#[test]
fn test_resolve_vidu_dynamic_path() {
    let mut forward = crate::relay::forward::make_forward("vidu", "/v1/video/generations", "token");

    // 1. 文生视频 (0 图)
    forward.upstream_path = "/v1/video/generations".to_string();
    let body_text = json!({"prompt": "cat"});
    resolve_vidu_dynamic_path(&mut forward, &body_text, None);
    assert_eq!(forward.upstream_path, "/ent/v2/text2video");

    // 2. 首帧图生视频 (1 图 + generate_audio: true 不应误判为 reference2video)
    forward.upstream_path = "/v1/video/generations".to_string();
    let body_img = json!({"prompt": "cat", "images": ["https://example.com/1.png"], "generate_audio": true});
    let features_img = ExtractedFeatures {
        image_ref_count: Some(1),
        has_audio: true,
        ..Default::default()
    };
    resolve_vidu_dynamic_path(&mut forward, &body_img, Some(&features_img));
    assert_eq!(forward.upstream_path, "/ent/v2/img2video");

    // 3. 两张图无显式 role → 默认参考生（不再按数量推断首尾帧）
    forward.upstream_path = "/v1/video/generations".to_string();
    let body_start_end = json!({
        "prompt": "cat",
        "images": ["https://example.com/1.png", "https://example.com/2.png"]
    });
    let features_2 = ExtractedFeatures {
        image_ref_count: Some(2),
        ..Default::default()
    };
    resolve_vidu_dynamic_path(&mut forward, &body_start_end, Some(&features_2));
    assert_eq!(forward.upstream_path, "/ent/v2/reference2video");

    // 3.1 显式 role 首尾帧 → start-end2video
    forward.upstream_path = "/v1/video/generations".to_string();
    let body_explicit_frames = json!({
        "prompt": "cat",
        "images": [
            { "url": "https://example.com/1.png", "role": "first_frame" },
            { "url": "https://example.com/2.png", "role": "last_frame" }
        ]
    });
    resolve_vidu_dynamic_path(&mut forward, &body_explicit_frames, Some(&features_2));
    assert_eq!(forward.upstream_path, "/ent/v2/start-end2video");

    // 3.2 仅显式 first_frame（无 last_frame）→ 参考生
    forward.upstream_path = "/v1/video/generations".to_string();
    let body_first_only = json!({
        "prompt": "cat",
        "images": [
            { "url": "https://example.com/1.png", "role": "first_frame" },
            { "url": "https://example.com/2.png" }
        ]
    });
    resolve_vidu_dynamic_path(&mut forward, &body_first_only, Some(&features_2));
    assert_eq!(forward.upstream_path, "/ent/v2/reference2video");

    // 4. 参考生视频 (3 图主体参考)
    forward.upstream_path = "/v1/video/generations".to_string();
    let body_ref_3 = json!({
        "prompt": "cat",
        "images": ["https://example.com/1.png", "https://example.com/2.png", "https://example.com/3.png"]
    });
    let features_3 = ExtractedFeatures {
        image_ref_count: Some(3),
        ..Default::default()
    };
    resolve_vidu_dynamic_path(&mut forward, &body_ref_3, Some(&features_3));
    assert_eq!(forward.upstream_path, "/ent/v2/reference2video");

    // 5. 参考生视频 (单图且带 sounds / audios 参考音频)
    for audio_key in ["sounds", "audios"] {
        forward.upstream_path = "/v1/video/generations".to_string();
        let body_ref_audio = json!({
            "prompt": "cat",
            "images": ["https://example.com/1.png"],
            audio_key: ["https://example.com/sound.mp3"]
        });
        let features_sound = ExtractedFeatures {
            image_ref_count: Some(1),
            has_audio: true,
            ..Default::default()
        };
        resolve_vidu_dynamic_path(&mut forward, &body_ref_audio, Some(&features_sound));
        assert_eq!(forward.upstream_path, "/ent/v2/reference2video");
    }

    // 6. 原生端点已指定时，直接保持原样
    forward.upstream_path = "/ent/v2/start-end2video".to_string();
    let body_keep = json!({"prompt": "cat"});
    resolve_vidu_dynamic_path(&mut forward, &body_keep, None);
    assert_eq!(forward.upstream_path, "/ent/v2/start-end2video");

    // 7. 兼容入口规则默认落在 img2video，仍按载荷改路（0 图 → 文生）
    forward.upstream_path = "/ent/v2/img2video".to_string();
    resolve_vidu_dynamic_path(&mut forward, &body_text, None);
    assert_eq!(forward.upstream_path, "/ent/v2/text2video");

    forward.upstream_path = "/ent/v2/img2video".to_string();
    resolve_vidu_dynamic_path(&mut forward, &body_start_end, Some(&features_2));
    assert_eq!(forward.upstream_path, "/ent/v2/reference2video");

    forward.upstream_path = "/ent/v2/img2video".to_string();
    resolve_vidu_dynamic_path(&mut forward, &body_explicit_frames, Some(&features_2));
    assert_eq!(forward.upstream_path, "/ent/v2/start-end2video");

    forward.upstream_path = "/ent/v2/text2video".to_string();
    resolve_vidu_dynamic_path(&mut forward, &body_start_end, Some(&features_2));
    assert_eq!(forward.upstream_path, "/ent/v2/text2video");
}

fn kling_video_rule(openai_new: &str) -> Value {
    json!({
        "target_type": "kling_video",
        "path_rewrites": [
            { "old": "/v1/video/generations", "new": openai_new },
            { "old": "/text-to-video/${model}", "new": "/text-to-video/${model}" },
            { "old": "/image-to-video/${model}", "new": "/image-to-video/${model}" },
            { "old": "/omni-video/${model}", "new": "/omni-video/${model}" }
        ],
        "auth_type": "bearer",
        "poll_path": "/tasks?task_ids=${task_id}"
    })
}

#[test]
fn test_kling_native_path_passthrough_and_openai_three_way() {
    let cfg = kling_video_rule("/text-to-video/${model}");
    let openai = "/v1/video/generations";

    // 线上请求：地址是 /omni-video/kling-3.0-omni，模型是请求体里的 kling-4.0-flash，contents 为首帧。
    let incident = parse_forward_config(&cfg, openai, "/omni-video/kling-3.0-omni", "14645", None);
    assert_eq!(incident.upstream_path, "/omni-video/${model}");
    let incident_body = json!({
        "model": "kling-4.0-flash",
        "prompt": "参考主体生成",
        "contents": [
            {"type": "prompt", "text": "参考主体生成"},
            {"type": "first_frame", "url": "https://example.com/frame.png"},
            {"type": "refer_image", "url": "https://example.com/ref.png"}
        ]
    });
    let mut incident_fwd = incident;
    resolve_kling_dynamic_path(&mut incident_fwd, &incident_body);
    assert_eq!(incident_fwd.upstream_path, "/omni-video/${model}");
    assert_eq!(
        build_upstream_url("http://198.51.100.81:8091", &incident_fwd, "kling-4.0-flash", "key"),
        "http://198.51.100.81:8091/omni-video/kling-4.0-flash"
    );

    let omni = parse_forward_config(&cfg, openai, "/omni-video/kling-4.0", "e1", None);
    assert_eq!(omni.upstream_path, "/omni-video/${model}");
    let mut omni_fwd = omni;
    resolve_kling_dynamic_path(
        &mut omni_fwd,
        &json!({"contents": [{"type": "first_frame", "url": "https://example.com/a.png"}]}),
    );
    assert_eq!(omni_fwd.upstream_path, "/omni-video/${model}");

    let text = parse_forward_config(&cfg, openai, "/text-to-video/kling-4.0", "e2", None);
    assert_eq!(text.upstream_path, "/text-to-video/${model}");

    let mut dyn_fwd = make_forward("kling_video", "/text-to-video/${model}", "bearer");
    resolve_kling_dynamic_path(&mut dyn_fwd, &json!({"prompt": "cat"}));
    assert_eq!(dyn_fwd.upstream_path, "/text-to-video/${model}");

    resolve_kling_dynamic_path(
        &mut dyn_fwd,
        &json!({"contents": [{"type": "first_frame", "url": "https://example.com/a.png"}]}),
    );
    assert_eq!(dyn_fwd.upstream_path, "/image-to-video/${model}");

    dyn_fwd.upstream_path = "/text-to-video/${model}".to_string();
    resolve_kling_dynamic_path(
        &mut dyn_fwd,
        &json!({"contents": [
            {"type": "first_frame", "url": "https://example.com/a.png"},
            {"type": "last_frame", "url": "https://example.com/b.png"}
        ]}),
    );
    assert_eq!(dyn_fwd.upstream_path, "/image-to-video/${model}");

    dyn_fwd.upstream_path = "/text-to-video/${model}".to_string();
    resolve_kling_dynamic_path(
        &mut dyn_fwd,
        &json!({"contents": [{"type": "refer_image", "url": "https://example.com/r.png"}]}),
    );
    assert_eq!(dyn_fwd.upstream_path, "/omni-video/${model}");

    dyn_fwd.upstream_path = "/text-to-video/${model}".to_string();
    resolve_kling_dynamic_path(
        &mut dyn_fwd,
        &json!({"contents": [{"type": "feature_video", "url": "https://example.com/v.mp4"}]}),
    );
    assert_eq!(dyn_fwd.upstream_path, "/omni-video/${model}");

    dyn_fwd.upstream_path = "/text-to-video/${model}".to_string();
    let k45_draft = build_kling_v3_body(
        &json!({ "model": "kling-4.5", "draft_id": "959936926239691806", "duration": 10 }),
        "/text-to-video/${model}",
    );
    assert_eq!(k45_draft["draft_id"], "959936926239691806");
    assert_eq!(k45_draft["settings"], json!({ "resolution": "1080p" }));
    assert!(k45_draft.get("prompt").is_none());
    assert!(k45_draft.get("contents").is_none());
    resolve_kling_dynamic_path(&mut dyn_fwd, &k45_draft);
    assert_eq!(dyn_fwd.upstream_path, "/draft-to-video/${model}");

    let k45_draft_alias = build_kling_v3_body(
        &json!({ "draft_task_id": "vt_draft_9", "settings": { "resolution": "1080p" } }),
        "/draft-to-video/${model}",
    );
    assert_eq!(k45_draft_alias["draft_id"], "vt_draft_9");
    assert_eq!(k45_draft_alias["settings"], json!({ "resolution": "1080p" }));

    let legacy = json!({
        "target_type": "kling_video",
        "path_rewrite": {"old": "/v1/video/generations", "new": "/text-to-video/${model}"}
    });
    assert_eq!(
        score_forward_config(&legacy, "/omni-video/kling-4.0", openai),
        0
    );
    assert_eq!(
        score_forward_config(&legacy, "/api/v3/contents/generations/tasks", openai),
        0
    );
    assert_eq!(score_forward_config(&cfg, "/omni-video/kling-4.0", openai), 3);

    let vod = json!({
        "target_type": "tencent_vod_video",
        "path_rewrites": [
            {"old": "/v1/video/generations", "new": "/"},
            {"old": "/text-to-video/${model}", "new": "/"},
            {"old": "/image-to-video/${model}", "new": "/"},
            {"old": "/omni-video/${model}", "new": "/"}
        ]
    });
    assert_eq!(score_forward_config(&vod, "/omni-video/kling-4.0", openai), 3);
    let vod_resolved = parse_forward_config(&vod, openai, "/omni-video/kling-4.0", "vod", None);
    assert_eq!(vod_resolved.upstream_path, "/");
}

#[test]
fn test_vidu_native_path_rewrites() {
    let cfg = json!({
        "target_type": "vidu",
        "path_rewrites": [
            { "old": "/v1/video/generations", "new": "/ent/v2/img2video" },
            { "old": "/ent/v2/text2video", "new": "/ent/v2/text2video" },
            { "old": "/ent/v2/img2video", "new": "/ent/v2/img2video" },
            { "old": "/ent/v2/start-end2video", "new": "/ent/v2/start-end2video" },
            { "old": "/ent/v2/reference2video", "new": "/ent/v2/reference2video" }
        ]
    });
    let text = parse_forward_config(
        &cfg,
        "/v1/video/generations",
        "/ent/v2/text2video",
        "vidu",
        None,
    );
    assert_eq!(text.upstream_path, "/ent/v2/text2video");
    let openai = parse_forward_config(
        &cfg,
        "/v1/video/generations",
        "/v1/video/generations",
        "vidu",
        None,
    );
    assert_eq!(openai.upstream_path, "/ent/v2/img2video");
    assert_eq!(
        score_forward_config(&cfg, "/api/v3/contents/generations/tasks", "/v1/video/generations"),
        0
    );
    assert_eq!(
        score_forward_config(&cfg, "/v1/video/generations", "/v1/video/generations"),
        1
    );
}

#[test]
fn test_build_kling_v3_body_moves_top_level_prompt_into_contents() {
    use super::vendors::build_kling_v3_body;
    let input = json!({
        "prompt": "a cat",
        "contents": [{"type": "first_frame", "url": "https://example.com/a.png"}]
    });
    let res = build_kling_v3_body(&input, "/text-to-video/kling-4.0");
    assert!(res.get("prompt").is_none());
    assert_eq!(res["contents"][0]["type"], "prompt");
    assert_eq!(res["contents"][0]["text"], "a cat");
    assert_eq!(res["contents"][1]["type"], "first_frame");

    // 顶层 dynamic_range 与 4k 同步进入可灵官方 settings，未传不注入
    let res_hdr = build_kling_v3_body(
        &json!({
            "prompt": "sun",
            "resolution": "4k",
            "dynamic_range": "HDR"
        }),
        "/omni-video/kling-4.0",
    );
    assert_eq!(res_hdr["settings"]["resolution"], "4k");
    assert_eq!(res_hdr["settings"]["dynamic_range"], "hdr");
    assert!(res["settings"].get("dynamic_range").is_none());
}

// ─────────────────────────────────────────────────────────────────────────────
// 5. Google / Gemini 转发体测试 (Google Gemini Forward Body Tests)
// ─────────────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn test_gemini_image_openai_params() {
    let body = json!({
        "prompt": "Draw a banana astronaut",
        "size": "1024x1024",
        "n": 2,
        "seed": 9999,
        "temperature": 0.8
    });
    let res = build_gemini_image_body(&body, None).await;

    assert_eq!(res["contents"][0]["parts"][0]["text"], "Draw a banana astronaut");
    assert_eq!(res["generationConfig"]["responseModalities"][0], "IMAGE");
    assert_eq!(res["generationConfig"]["imageConfig"]["aspectRatio"], "1:1");
    assert_eq!(res["generationConfig"]["imageConfig"]["imageSize"], "1K");
    assert_eq!(res["generationConfig"]["candidateCount"], 2);
    assert_eq!(res["generationConfig"]["seed"], 9999);
    assert_eq!(res["generationConfig"]["temperature"], 0.8);
}

#[tokio::test]
async fn test_gemini_image_user_image_config_passthrough() {
    // 用户显式自传 imageConfig，原样透传保留
    let body = json!({
        "prompt": "High res photo",
        "generationConfig": {
            "imageConfig": {
                "aspectRatio": "16:9",
                "imageSize": "2K"
            },
            "seed": 1234
        }
    });
    let res = build_gemini_image_body(&body, None).await;

    assert_eq!(res["generationConfig"]["imageConfig"]["aspectRatio"], "16:9");
    assert_eq!(res["generationConfig"]["imageConfig"]["imageSize"], "2K");
    assert_eq!(res["generationConfig"]["seed"], 1234);
}

#[tokio::test]
async fn test_gemini_image_ratio_and_tier() {
    // 方案独立传 ratio + 分辨率档位 1K（如 gemini-nano-banana-2.1）
    let body = json!({
        "prompt": "Taoist girl studying math",
        "ratio": "1:1",
        "size": "1K"
    });
    let res = build_gemini_image_body(&body, None).await;

    assert_eq!(res["generationConfig"]["imageConfig"]["aspectRatio"], "1:1");
    assert_eq!(res["generationConfig"]["imageConfig"]["imageSize"], "1K");

    // 兼容 aspect_ratio 别名
    let body_alias = json!({
        "prompt": "Taoist girl studying math",
        "aspect_ratio": "16:9",
        "size": "2K"
    });
    let res_alias = build_gemini_image_body(&body_alias, None).await;
    assert_eq!(res_alias["generationConfig"]["imageConfig"]["aspectRatio"], "16:9");
    assert_eq!(res_alias["generationConfig"]["imageConfig"]["imageSize"], "2K");
}

#[test]
fn test_gemini_chat_conversion() {
    let body = json!({
        "messages": [
            {"role": "system", "content": "You are a helpful assistant"},
            {"role": "user", "content": "Hello"}
        ],
        "temperature": 0.7,
        "max_tokens": 100,
        "seed": 42,
        "stop": ["END"]
    });
    let res = build_gemini_chat_body(&body);

    assert_eq!(res["systemInstruction"]["parts"][0]["text"], "You are a helpful assistant");
    assert_eq!(res["contents"][0]["role"], "user");
    assert_eq!(res["contents"][0]["parts"][0]["text"], "Hello");
    assert_eq!(res["generationConfig"]["temperature"], 0.7);
    assert_eq!(res["generationConfig"]["maxOutputTokens"], 100);
    assert_eq!(res["generationConfig"]["seed"], 42);
    assert_eq!(res["generationConfig"]["stopSequences"], json!(["END"]));
}

#[test]
fn test_gemini_chat_with_max_completion_tokens() {
    let body = json!({
        "messages": [{"role": "user", "content": "Hi"}],
        "max_completion_tokens": 512
    });
    let res = build_gemini_chat_body(&body);
    assert_eq!(res["generationConfig"]["maxOutputTokens"], 512);
}

#[tokio::test]
async fn test_gemini_passthrough_all_official_fields() {
    let official_body = json!({
        "contents": [{"parts": [{"text": "Explain quantum computing"}], "role": "user"}],
        "generationConfig": {
            "temperature": 0.2,
            "topP": 0.95
        },
        "systemInstruction": {"parts": [{"text": "You are a physicist"}]},
        "tools": [{"google_search": {}}],
        "toolConfig": {
            "functionCallingConfig": {"mode": "AUTO"}
        },
        "safetySettings": [
            {"category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_LOW_AND_ABOVE"}
        ],
        "cachedContent": "cachedContents/sample123",
        "labels": {"environment": "production"}
    });

    // 验证聊天透传
    let chat_res = build_gemini_chat_body(&official_body);
    assert_eq!(chat_res["contents"][0]["parts"][0]["text"], "Explain quantum computing");
    assert_eq!(chat_res["generationConfig"]["temperature"], 0.2);
    assert_eq!(chat_res["systemInstruction"]["parts"][0]["text"], "You are a physicist");
    assert_eq!(chat_res["toolConfig"]["functionCallingConfig"]["mode"], "AUTO");
    assert_eq!(chat_res["safetySettings"][0]["category"], "HARM_CATEGORY_HATE_SPEECH");
    assert_eq!(chat_res["cachedContent"], "cachedContents/sample123");
    assert_eq!(chat_res["labels"]["environment"], "production");

    // 验证生图透传
    let img_res = build_gemini_image_body(&official_body, None).await;
    assert_eq!(img_res["generationConfig"]["responseModalities"][0], "IMAGE");
    assert_eq!(img_res["generationConfig"]["temperature"], 0.2);
    assert_eq!(img_res["toolConfig"]["functionCallingConfig"]["mode"], "AUTO");
    assert_eq!(img_res["safetySettings"][0]["category"], "HARM_CATEGORY_HATE_SPEECH");
    assert_eq!(img_res["cachedContent"], "cachedContents/sample123");
    assert_eq!(img_res["labels"]["environment"], "production");
}

#[tokio::test]
async fn test_gemini_snake_case_passthrough() {
    let snake_body = json!({
        "contents": {
            "role": "user",
            "parts": {
                "text": "Generate a cheeseburger"
            }
        },
        "generation_config": {
            "response_modalities": ["TEXT", "IMAGE"],
            "image_config": {
                "aspect_ratio": "16:9",
                "image_size": "2K"
            },
            "thinking_config": {
                "thinking_level": "MEDIUM",
                "include_thoughts": true
            }
        },
        "system_instruction": {"parts": [{"text": "You are a master chef"}]},
        "tool_config": {"function_calling_config": {"mode": "AUTO"}},
        "safety_settings": [{"category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_NONE"}],
        "cached_content": "cachedContents/snake123"
    });

    // 验证生图透传
    let img_res = build_gemini_image_body(&snake_body, None).await;
    assert!(img_res.get("generationConfig").is_none());
    let gen_cfg = &img_res["generation_config"];
    assert_eq!(gen_cfg["response_modalities"][0], "TEXT");
    assert_eq!(gen_cfg["response_modalities"][1], "IMAGE");
    assert_eq!(gen_cfg["image_config"]["aspect_ratio"], "16:9");
    assert_eq!(gen_cfg["image_config"]["image_size"], "2K");
    assert_eq!(gen_cfg["thinking_config"]["thinking_level"], "MEDIUM");
    assert_eq!(gen_cfg["thinking_config"]["include_thoughts"], true);
    assert_eq!(img_res["contents"]["parts"]["text"], "Generate a cheeseburger");
    assert_eq!(img_res["cached_content"], "cachedContents/snake123");

    // 验证聊天透传
    let chat_res = build_gemini_chat_body(&snake_body);
    assert!(chat_res.get("generationConfig").is_none());
    assert_eq!(chat_res["generation_config"]["thinking_config"]["thinking_level"], "MEDIUM");
    assert_eq!(chat_res["system_instruction"]["parts"][0]["text"], "You are a master chef");
    assert_eq!(chat_res["cached_content"], "cachedContents/snake123");
}

#[tokio::test]
async fn test_gemini_interactions_body_passthrough_and_conversion() {
    // 1. 原生 Interactions 生图透传
    let native_img = json!({
        "model": "gemini-3.1-flash-image-preview",
        "input": "A futuristic city at sunset",
        "response_format": {
            "type": "image",
            "aspect_ratio": "16:9",
            "image_size": "2K"
        }
    });
    let res = build_gemini_interactions_body(
        "gemini-3.1-flash-image-preview",
        &native_img,
        "图片",
        None,
    )
    .await;
    assert!(res.get("contents").is_none());
    assert!(res.get("generation_config").is_none());
    assert_eq!(res["model"], "gemini-3.1-flash-image-preview");
    assert_eq!(res["input"], "A futuristic city at sunset");
    assert_eq!(res["response_format"]["type"], "image");
    assert_eq!(res["response_format"]["aspect_ratio"], "16:9");
    assert_eq!(res["response_format"]["image_size"], "2K");

    // 2. OpenAI 兼容参数走 Interactions 生图
    let compat_img = json!({
        "prompt": "A cute cat",
        "size": "1024x1024",
        "resolution": "4k"
    });
    let res2 = build_gemini_interactions_body(
        "gemini-3.1-flash-image-preview",
        &compat_img,
        "图片",
        None,
    )
    .await;
    assert_eq!(res2["input"], "A cute cat");
    assert!(res2.get("response_modalities").is_none());
    assert!(res2.get("generation_config").is_none());
    assert_eq!(res2["response_format"]["type"], "image");
    assert_eq!(res2["response_format"]["aspect_ratio"], "1:1");
    assert_eq!(res2["response_format"]["image_size"], "4K");

    // 3. 原生 Interactions 聊天（含 thinking_level 与 previous_interaction_id）
    let native_chat = json!({
        "model": "gemini-3-flash-preview",
        "input": "Hello!",
        "previous_interaction_id": "v1_abc123",
        "generation_config": {
            "thinking_level": "medium",
            "thinking_summaries": "auto"
        }
    });
    let res3 = build_gemini_interactions_body(
        "gemini-3-flash-preview",
        &native_chat,
        "聊天",
        None,
    )
    .await;
    assert!(res3.get("contents").is_none());
    assert_eq!(res3["input"], "Hello!");
    assert_eq!(res3["previous_interaction_id"], "v1_abc123");
    assert_eq!(res3["generation_config"]["thinking_level"], "medium");
}

// ─────────────────────────────────────────────────────────────────────────────
// 8. 转发规则参数与规格约束校验测试 (Forward Constraints Tests)
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn test_forward_constraints_resolution_whitelist() {
    let allowed = vec!["1k".to_string(), "2k".to_string(), "1024x1024".to_string()];

    // 1. 白名单内放行（不区分大小写）
    assert!(constraints::resolve_resolution("1k", &allowed).is_ok());
    assert!(constraints::resolve_resolution("2K", &allowed).is_ok());
    assert!(constraints::resolve_resolution("1024x1024", &allowed).is_ok());

    // 2. 白名单外均严格报错，不进行任何自动降级兜底
    assert!(constraints::resolve_resolution("4k", &allowed).is_err());
    assert!(constraints::resolve_resolution("1024x1792", &allowed).is_err());
}

#[test]
fn test_forward_constraints_validate_image_request_flow() {
    let resolved = ResolvedForward {
        image_options: true,
        allowed_resolutions: vec!["1k".to_string(), "1024x1024".to_string()],
        allowed_qualities: vec!["standard".to_string(), "hd".to_string()],
        max_ref_images: Some(2),
        ..Default::default()
    };

    // 正常请求
    let mut body = json!({
        "size": "1k",
        "quality": "hd",
        "images": ["https://example.com/1.png"]
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body).is_ok());

    // 未在列表中的分辨率报错
    let mut bad_res = json!({
        "size": "4k",
        "quality": "hd"
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut bad_res).is_err());

    // 画质不支持报错
    let mut bad_quality = json!({
        "size": "1k",
        "quality": "ultra"
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut bad_quality).is_err());

    // 图片超限报错
    let mut too_many_images = json!({
        "size": "1k",
        "images": [
            "https://example.com/1.png",
            "https://example.com/2.png",
            "https://example.com/3.png"
        ]
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut too_many_images).is_err());
}

#[test]
fn test_forward_constraints_pixel_range_and_1k_tier() {
    // 模拟只设 1K 范围（上限 1.2 百万像素，下限 0.5 百万像素，支持 1k 档位及任意 1K 画幅）
    let resolved_1k = ResolvedForward {
        image_options: true,
        allowed_resolutions: vec!["1k".to_string(), "auto".to_string()],
        min_pixels: Some(0.5),
        max_pixels: Some(1.2),
        ..Default::default()
    };

    // 1. 档位 1k 和 auto 直接命中白名单放行
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "1k"})).is_ok());
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "auto"})).is_ok());

    // 2. 各种 1K 比例画幅（1024x1024、1280x720 等），总像素均在范围内，直接放行
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "1024x1024"})).is_ok());
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "1280x720"})).is_ok());
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "720x1280"})).is_ok());

    // 3. 超过 1K 的 2K 画幅（1536x864=1.33M、2560x1440=3.68M）自动精准拦截
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "1536x864"})).is_err());
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "2560x1440"})).is_err());

    // 4. 低于下限的极小图（512x512=0.26M）自动精准拦截
    assert!(constraints::validate_and_adjust_image_request(&resolved_1k, &mut json!({"size": "512x512"})).is_err());
}

#[test]
fn test_forward_constraints_edge_cases_and_multi_format() {
    let resolved = ResolvedForward {
        image_options: true,
        allowed_resolutions: vec![],
        min_pixels: Some(0.5),
        max_pixels: Some(1.6),
        ..Default::default()
    };

    // 1. 独立 width 与 height 字段提取与像素范围校验
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut json!({"width": 1024, "height": 768})).is_ok());
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut json!({"width": 1536, "height": 1024})).is_ok());
    // 超限拦截
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut json!({"width": 2560, "height": 1440})).is_err());

    // 2. 兼容 '*' 与 '×' 分隔符
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut json!({"size": "1024*1024"})).is_ok());
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut json!({"size": "1024×1024"})).is_ok());

    // 3. 封堵穿透漏洞：未配白名单仅有像素范围时，无法计算像素的非宽高字符串必须拦截
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut json!({"size": "invalid_res"})).is_err());
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut json!({"size": "4k"})).is_err());
}

#[test]
fn test_forward_constraints_step_and_aspect_ratio() {
    // 默认配置（未显式设 step 和 max_aspect_ratio，系统默认 step=16, aspect=3）
    let resolved_default = ResolvedForward {
        image_options: true,
        allowed_resolutions: vec![],
        min_pixels: Some(0.5),
        max_pixels: Some(2.0),
        ..Default::default()
    };

    // 1. 步长整除 16 校验：1024x1024 (16倍数) 通过；1000x1000 (非16倍数) 拦截
    assert!(constraints::validate_and_adjust_image_request(&resolved_default, &mut json!({"size": "1024x1024"})).is_ok());
    let bad_step = constraints::validate_and_adjust_image_request(&resolved_default, &mut json!({"size": "1000x1000"}));
    assert!(bad_step.is_err());
    assert!(bad_step.unwrap_err().contains("必须均为 16 的倍数"));

    // 2. 长宽比 [1/3, 3] 校验：1536x1024 (1.5:1) 通过；2400x320 (7.5:1) 拦截
    assert!(constraints::validate_and_adjust_image_request(&resolved_default, &mut json!({"size": "1536x1024"})).is_ok());
    let bad_ratio = constraints::validate_and_adjust_image_request(&resolved_default, &mut json!({"size": "2400x320"}));
    assert!(bad_ratio.is_err());
    assert!(bad_ratio.unwrap_err().contains("不能超过 3:1"));

    // 3. 火山方舟场景自定义配置：max_aspect_ratio = 16，允许达到 16:1
    let resolved_volc = ResolvedForward {
        image_options: true,
        allowed_resolutions: vec![],
        min_pixels: Some(0.5),
        max_pixels: Some(2.0),
        step: Some(16),
        max_aspect_ratio: Some(16),
        ..Default::default()
    };
    // 2400x320 (7.5:1 < 16:1) 在火山配置下成功通过！
    assert!(constraints::validate_and_adjust_image_request(&resolved_volc, &mut json!({"size": "2400x320"})).is_ok());
    // 超过 16:1（如 3200x160 = 20:1）在火山配置下拦截
    assert!(constraints::validate_and_adjust_image_request(&resolved_volc, &mut json!({"size": "3200x160"})).is_err());
}

#[test]
fn test_forward_constraints_downscale_to_1k_missing_res() {
    // 1. 开启 auto_downgrade：未传分辨率自动补齐 1024x1024
    let resolved_downscale = ResolvedForward {
        image_options: true,
        auto_downgrade: true,
        min_pixels: Some(0.5),
        max_pixels: Some(1.6),
        ..Default::default()
    };
    let mut empty_body = json!({
        "prompt": "a cute cat"
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved_downscale, &mut empty_body).is_ok());
    assert_eq!(empty_body["size"], "1024x1024", "未传分辨率应自动补齐为 1024x1024");

    // 2. 未开启 auto_downgrade：未传分辨率保持原样
    let resolved_normal = ResolvedForward {
        image_options: true,
        auto_downgrade: false,
        ..Default::default()
    };
    let mut empty_body_2 = json!({
        "prompt": "a dog"
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved_normal, &mut empty_body_2).is_ok());
    assert!(empty_body_2.get("size").is_none());
}

#[test]
fn test_forward_constraints_downscale_to_1k_high_resolutions() {
    let resolved = ResolvedForward {
        image_options: true,
        auto_downgrade: true,
        allowed_resolutions: vec!["1024x1024".to_string(), "1536x1024".to_string(), "1024x1536".to_string(), "1k".to_string()],
        min_pixels: Some(0.5),
        max_pixels: Some(1.6),
        step: Some(16),
        max_aspect_ratio: Some(3),
        ..Default::default()
    };

    // 1. 1:1 高分辨率（2048x2048 = 4.19M）等比例降级为 1024x1024
    let mut body_square = json!({ "size": "2048x2048" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_square).is_ok());
    assert_eq!(body_square["size"], "1024x1024");

    // 2. 16:9 高分辨率（3840x2160 = 8.29M 4K）等比例降级为 1344x768
    let mut body_169 = json!({ "size": "3840x2160" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_169).is_ok());
    assert_eq!(body_169["size"], "1344x768");

    // 3. 4:3 高分辨率（2048x1536 = 3.15M）等比例降级为 1152x864
    let mut body_43 = json!({ "size": "2048x1536" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_43).is_ok());
    assert_eq!(body_43["size"], "1152x864");

    // 4. 3:2 高分辨率（3072x2048 = 6.29M）等比例降级为 1536x1024
    let mut body_32 = json!({ "size": "3072x2048" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_32).is_ok());
    assert_eq!(body_32["size"], "1536x1024");

    // 5. 独立 width/height 格式（2560x1440 2K 16:9）等比例降级为 width: 1344, height: 768
    let mut body_dims = json!({ "width": 2560, "height": 1440 });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_dims).is_ok());
    assert_eq!(body_dims["width"], 1344);
    assert_eq!(body_dims["height"], 768);

    // 6. 纯档位 "4k" 在开启降级时等比例降级为 1024x1024
    let mut body_tier = json!({ "size": "4k" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_tier).is_ok());
    assert_eq!(body_tier["size"], "1024x1024");
}

#[test]
fn test_forward_constraints_downscale_disabled_blocks_high_res() {
    let resolved = ResolvedForward {
        image_options: true,
        auto_downgrade: false,
        allowed_resolutions: vec!["1024x1024".to_string(), "1536x1024".to_string(), "1024x1536".to_string(), "1k".to_string()],
        min_pixels: Some(0.5),
        max_pixels: Some(1.6),
        step: Some(16),
        max_aspect_ratio: Some(3),
        ..Default::default()
    };

    // 关闭降级开关时，超出 1.6 百万像素的 2048x2048 必须精准拦截 400
    let mut body_high = json!({ "size": "2048x2048" });
    let res = constraints::validate_and_adjust_image_request(&resolved, &mut body_high);
    assert!(res.is_err());
    assert!(res.unwrap_err().contains("超出允许上限"));
}

#[test]
fn test_gpt_official_preset_specs_and_auto_downgrade() {
    // 1. 开启 auto_downgrade：画质自动兜底为 low，参考图超限（如 7 张）自动截取前 5 张
    let resolved = ResolvedForward {
        image_options: true,
        auto_downgrade: true,
        allowed_resolutions: vec!["1024x1024".to_string()],
        allowed_qualities: vec!["low".to_string()],
        max_ref_images: Some(5),
        min_pixels: Some(0.5),
        max_pixels: Some(1.6),
        step: Some(16),
        max_aspect_ratio: Some(3),
        ..Default::default()
    };

    // 画质 low 放行
    let mut body_ok = json!({ "size": "1024x1024", "quality": "low", "image": "https://example.com/1.png" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_ok).is_ok());

    // 传入非允许画质（medium / high / hd）：自动原地改写为首选画质 low，不报错
    let mut body_high_q = json!({ "size": "1024x1024", "quality": "high" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_high_q).is_ok());
    assert_eq!(body_high_q["quality"], "low");

    // 未传画质：自动原地补齐首选画质 low
    let mut body_no_q = json!({ "size": "1024x1024" });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_no_q).is_ok());
    assert_eq!(body_no_q["quality"], "low");

    // 传入 7 张参考图：自动截断为 5 张，不报错，多余丢弃
    let mut body_7_imgs = json!({
        "size": "1024x1024",
        "images": ["1.png", "2.png", "3.png", "4.png", "5.png", "6.png", "7.png"]
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved, &mut body_7_imgs).is_ok());
    let remaining_imgs = body_7_imgs["images"].as_array().unwrap();
    assert_eq!(remaining_imgs.len(), 5);
    assert_eq!(remaining_imgs[4], "5.png");

    // 2. 未开启 auto_downgrade：严格报 400 拦截
    let resolved_strict = ResolvedForward {
        auto_downgrade: false,
        ..resolved
    };

    let mut body_strict_high = json!({ "size": "1024x1024", "quality": "high" });
    assert!(constraints::validate_and_adjust_image_request(&resolved_strict, &mut body_strict_high).is_err());

    let mut body_strict_imgs = json!({
        "size": "1024x1024",
        "images": ["1.png", "2.png", "3.png", "4.png", "5.png", "6.png"]
    });
    assert!(constraints::validate_and_adjust_image_request(&resolved_strict, &mut body_strict_imgs).is_err());
}
#[test]
fn test_volcengine_draft_mode_defaults_and_draft_task_conversion() {
    use super::vendors::{build_content_array, build_volcengine_content_body};

    // 1. draft: true 且未传分辨率时，默认兜底为 480p
    let draft_body = serde_json::json!({
        "prompt": "一只小猫在雪地玩耍",
        "draft": true
    });
    let transformed = build_volcengine_content_body("doubao-seedance-2-5", &draft_body);
    assert_eq!(transformed["resolution"], "480p");
    assert_eq!(transformed["draft"], true);

    // 2. 非 draft 且未传分辨率时，保持原有的 720p 兜底
    let normal_body = serde_json::json!({
        "prompt": "一只小猫在雪地玩耍"
    });
    let transformed_normal = build_volcengine_content_body("doubao-seedance-2-5", &normal_body);
    assert_eq!(transformed_normal["resolution"], "720p");

    // 3. draft: true 但显式指定分辨率（如 1080p），不强制改写，原样透传给火山
    let explicit_body = serde_json::json!({
        "prompt": "一只小猫在雪地玩耍",
        "draft": true,
        "resolution": "1080p"
    });
    let transformed_explicit = build_volcengine_content_body("doubao-seedance-2-5", &explicit_body);
    assert_eq!(transformed_explicit["resolution"], "1080p");

    // 4. 阶段 2：扁平参数 draft_task_id 自动打包为 content[draft_task]
    let step2_body = serde_json::json!({
        "draft_task_id": "cgt-volc-mock-001"
    });
    let content = build_content_array(&step2_body);
    let parts = content.as_array().expect("content must be array");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0]["type"], "draft_task");
    assert_eq!(parts[0]["draft_task"]["id"], "cgt-volc-mock-001");

    // 5. 阶段 2 正片：自动过滤多余的 prompt, images, duration, ratio, seed 等生成参数（官方约束）
    let step2_polluted_body = serde_json::json!({
        "prompt": "残留的提示词",
        "images": ["https://example.com/test.png"],
        "draft_task_id": "cgt-volc-mock-001",
        "resolution": "1080p",
        "duration": 5,
        "ratio": "16:9",
        "seed": 12345,
        "draft": false
    });
    let transformed_step2 = build_volcengine_content_body("doubao-seedance-2-5", &step2_polluted_body);
    assert_eq!(transformed_step2["resolution"], "1080p");
    assert!(transformed_step2.get("duration").is_none());
    assert!(transformed_step2.get("ratio").is_none());
    assert!(transformed_step2.get("seed").is_none());
    assert!(transformed_step2.get("draft").is_none());
    let step2_parts = transformed_step2["content"].as_array().expect("content must be array");
    assert_eq!(step2_parts.len(), 1);
    assert_eq!(step2_parts[0]["type"], "draft_task");
    assert_eq!(step2_parts[0]["draft_task"]["id"], "cgt-volc-mock-001");
}

#[test]
fn test_forward_resolve_and_request_decoupled_helpers() {
    use axum::http::{HeaderMap, HeaderValue};
    use crate::relay::upstream_headers::resolve_request_log_id_with_headers;

    // 1. x-log-id 提取与分类前缀兜底
    let mut headers = HeaderMap::new();
    let auto_vid_id = resolve_request_log_id_with_headers(&headers, Some("视频"));
    assert!(auto_vid_id.starts_with("tsk_"));
    assert!(resolve_request_log_id_with_headers(&headers, Some("聊天")).starts_with("log_"));
    headers.insert("x-log-id", HeaderValue::from_static("   "));
    assert!(resolve_request_log_id_with_headers(&headers, Some("图片")).starts_with("tsk_"));
    headers.insert("x-log-id", HeaderValue::from_static("  custom_req_99  "));
    assert_eq!(
        resolve_request_log_id_with_headers(&headers, Some("音频")),
        "custom_req_99"
    );

    // 2. infer_forward_from_base_url + refine_target_type + build_upstream_url + mask_key_in_string
    let mut apimart = infer_forward_from_base_url("https://api.apimart.ai/v1", "图片", None);
    assert_eq!(apimart.target_type, "openai");
    refine_target_type(&mut apimart, "https://api.apimart.ai/v1");
    assert_eq!(apimart.target_type, "apimart");

    let gemini = infer_forward_from_base_url(
        "https://generativelanguage.googleapis.com",
        "图片",
        None,
    );
    assert_eq!(gemini.target_type, "gemini_image");
    let url = build_upstream_url(
        "https://generativelanguage.googleapis.com",
        &gemini,
        "gemini-2.5-flash-image",
        "AIzaSyTestKey123456",
    );
    assert_eq!(
        url,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash-image:generateContent?key=AIzaSyTestKey123456"
    );
    let masked = mask_key_in_string(&url, "AIzaSyTestKey123456");
    assert!(masked.ends_with("AIza******3456"));
}

#[test]
fn omits_references_without_voice() {
    let body = serde_json::json!({
        "input": "雨声里远处有人说话",
        "response_format": "mp3",
        "sample_rate": 48000,
        "speech_rate": 0
    });
    let fwd = volcengine_audio_gen_body("seed-audio-1.0", &body);
    assert_eq!(fwd["model"], "seed-audio-1.0");
    assert_eq!(fwd["text_prompt"], "雨声里远处有人说话");
    assert!(fwd.get("references").is_none());
    assert_eq!(fwd["audio_config"]["format"], "mp3");
    assert_eq!(fwd["audio_config"]["sample_rate"], 48000);
}

#[test]
fn ogg_opus_forces_48k() {
    let body = serde_json::json!({
        "input": "雨声",
        "response_format": "ogg_opus",
        "sample_rate": 24000
    });
    let fwd = volcengine_audio_gen_body("seed-audio-1.0", &body);
    assert_eq!(fwd["audio_config"]["sample_rate"], 48000);
}

#[test]
fn wav_drops_rate_mp3_does_not_allow() {
    let body = serde_json::json!({
        "input": "雨声",
        "response_format": "mp3",
        "sample_rate": 40000
    });
    let fwd = volcengine_audio_gen_body("seed-audio-1.0", &body);
    assert_eq!(fwd["audio_config"]["sample_rate"], 44100);
}

#[test]
fn sends_speaker_when_voice_present() {
    let body = serde_json::json!({
        "input": "你好",
        "voice": "zh_female_vv_uranus_bigtts"
    });
    let fwd = volcengine_audio_gen_body("seed-audio-1.0", &body);
    assert_eq!(
        fwd["references"][0]["speaker"],
        "zh_female_vv_uranus_bigtts"
    );
}

#[test]
fn blocks_image_with_voice_or_audio() {
    let image_voice = volcengine_audio_gen_body(
        "seed-audio-1.0",
        &serde_json::json!({
            "input": "你好",
            "voice": "zh_female_vv_uranus_bigtts",
            "image_url": "https://example.com/a.png"
        }),
    );
    assert_eq!(
        seed_audio_ref_block_reason(&image_voice).as_deref(),
        Some("参考图和音色不能一起使用")
    );
    let image_audio = volcengine_audio_gen_body(
        "seed-audio-1.0",
        &serde_json::json!({
            "input": "你好",
            "image_url": "https://example.com/a.png",
            "audio_urls": ["https://example.com/a.mp3"]
        }),
    );
    assert_eq!(
        seed_audio_ref_block_reason(&image_audio).as_deref(),
        Some("参考图和参考音频不能一起使用")
    );
}

#[test]
fn test_parse_forward_config_s2_timeout_mins() {
    let default_cfg = parse_forward_config(
        &serde_json::json!({"is_cascade": true}),
        "",
        "",
        "",
        None,
    );
    assert_eq!(default_cfg.s2_timeout_mins, 20);

    let custom_cfg = parse_forward_config(
        &serde_json::json!({"is_cascade": true, "s2_timeout_mins": 15}),
        "",
        "",
        "",
        None,
    );
    assert_eq!(custom_cfg.s2_timeout_mins, 15);

    let invalid_cfg = parse_forward_config(
        &serde_json::json!({"is_cascade": true, "s2_timeout_mins": 0}),
        "",
        "",
        "",
        None,
    );
    assert_eq!(invalid_cfg.s2_timeout_mins, 20);
}

#[test]
fn test_transform_sse_line_supports_no_space_after_data_and_reuses_meta() {
    let line_no_space =
        r#"data:{"type":"content_block_delta","delta":{"type":"text_delta","text":"你好"}}"#;
    let out = super::transform_sse_line_with_meta(
        "anthropic",
        line_no_space,
        "claude-sonnet-4-5",
        "chatcmpl-fixed-id",
        1700000000,
    )
    .expect("should transform data: without space");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["id"], "chatcmpl-fixed-id");
    assert_eq!(v["created"], 1700000000);
    assert_eq!(v["choices"][0]["delta"]["content"], "你好");

    let msg_delta =
        r#"data: {"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":20}}"#;
    let end_out = super::transform_sse_line_with_meta(
        "anthropic",
        msg_delta,
        "claude-sonnet-4-5",
        "chatcmpl-fixed-id",
        1700000000,
    )
    .expect("should transform message_delta stop_reason");
    let end_v: serde_json::Value = serde_json::from_str(&end_out).unwrap();
    assert_eq!(end_v["choices"][0]["finish_reason"], "length");

    assert!(super::transform_sse_line("openai", "data:[DONE]", "gpt-4o").is_none());
    assert_eq!(
        super::transform_sse_line("openai", r#"data:{"id":"1"}"#, "gpt-4o").as_deref(),
        Some(r#"{"id":"1"}"#)
    );
}

#[test]
fn test_transform_gemini_sse_no_per_chunk_usage() {
    // 中间帧带不完整 usageMetadata：只下发正文，不下发 usage（由流结束统一补发）
    let mid = r#"data: {"candidates":[{"content":{"parts":[{"text":"你好"}]}}],"usageMetadata":{"promptTokenCount":8,"totalTokenCount":8}}"#;
    let out = super::transform_sse_line_with_meta("gemini", mid, "gemini-2.5-pro", "id", 1).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["choices"][0]["delta"]["content"], "你好");
    assert!(v.get("usage").is_none() && !out.contains("usage"));
    // 纯用量帧：不再单独下发
    let usage_only = r#"data: {"usageMetadata":{"promptTokenCount":8,"candidatesTokenCount":5,"totalTokenCount":13}}"#;
    assert!(super::transform_sse_line_with_meta("gemini", usage_only, "m", "id", 1).is_none());

    // 同帧思考 + 多段正文 + finishReason：不丢后续 part，思考进 reasoning_content，并映射 finish_reason
    let multi = r#"data: {"candidates":[{"content":{"parts":[{"text":"思路","thought":true},{"text":"你好"},{"text":"世界"}]},"finishReason":"STOP"}]}"#;
    let out_m = super::transform_sse_line_with_meta("gemini", multi, "gemini-2.5-pro", "id", 1).unwrap();
    let vm: serde_json::Value = serde_json::from_str(&out_m).unwrap();
    assert_eq!(vm["choices"][0]["delta"]["reasoning_content"], "思路");
    assert_eq!(vm["choices"][0]["delta"]["content"], "你好世界");
    assert_eq!(vm["choices"][0]["finish_reason"], "stop");

    // 纯终态尾帧（无新增 text，仅 MAX_TOKENS）：必须下发 finish_reason="length" 不得吞帧
    let tail_only = r#"data: {"candidates":[{"finishReason":"MAX_TOKENS"}]}"#;
    let out_t = super::transform_sse_line_with_meta("gemini", tail_only, "gemini-2.5-pro", "id", 1).unwrap();
    let vt: serde_json::Value = serde_json::from_str(&out_t).unwrap();
    assert_eq!(vt["choices"][0]["finish_reason"], "length");

    // 非终态占位 FINISH_REASON_UNSPECIFIED 且无正文：跳过不发空帧
    let unspec = r#"data: {"candidates":[{"finishReason":"FINISH_REASON_UNSPECIFIED"}]}"#;
    assert!(super::transform_sse_line_with_meta("gemini", unspec, "gemini-2.5-pro", "id", 1).is_none());

    // Anthropic thinking_delta 映射到 reasoning_content，避免思考阶段长时间 0 字节静默
    let anth_think = r#"data: {"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"先分析"}}"#;
    let out_th = super::transform_sse_line_with_meta("anthropic", anth_think, "claude-sonnet-4-5", "id", 1).unwrap();
    let vth: serde_json::Value = serde_json::from_str(&out_th).unwrap();
    assert_eq!(vth["choices"][0]["delta"]["reasoning_content"], "先分析");
}

#[test]
fn test_apply_gemini_stream_path_and_query_key_url() {
    let mut resolved = parse_forward_config(
        &serde_json::json!({
            "target_type": "gemini_image",
            "auth_type": "query_key"
        }),
        "/v1beta/models/${model}:streamGenerateContent",
        "/v1beta/models/${model}:streamGenerateContent",
        "18556",
        None,
    );
    // 1. 原生路径不带 alt=sse 时，保持原样不加 ?alt=sse
    assert!(super::apply_gemini_stream_path(
        &mut resolved,
        "/v1beta/models/gemini-3-pro-image:streamGenerateContent",
        None,
        true
    ));
    assert_eq!(
        resolved.upstream_path,
        "/v1beta/models/${model}:streamGenerateContent"
    );

    // 2. 原生路径携带 alt=sse 时，自动透传 ?alt=sse 且兼容 query_key (&key=...)
    assert!(super::apply_gemini_stream_path(
        &mut resolved,
        "/v1beta/models/gemini-3-pro-image:streamGenerateContent",
        Some("alt=sse"),
        true
    ));
    assert_eq!(
        resolved.upstream_path,
        "/v1beta/models/${model}:streamGenerateContent?alt=sse"
    );
    let url = super::build_upstream_url(
        "https://generativelanguage.googleapis.com",
        &resolved,
        "gemini-3-pro-image",
        "sk-test",
    );
    assert_eq!(
        url,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-3-pro-image:streamGenerateContent?alt=sse&key=sk-test"
    );

    // 3. OpenAI 兼容生图路径流式转发 gemini_image 时，自动将 :generateContent 改写为 :streamGenerateContent?alt=sse
    resolved.upstream_path = "/v1beta/models/${model}:generateContent".into();
    assert!(super::apply_gemini_stream_path(&mut resolved, "/v1/images/generations", None, true));
    assert_eq!(resolved.upstream_path, "/v1beta/models/${model}:streamGenerateContent?alt=sse");
}

#[tokio::test]
async fn test_anthropic_body_passthrough_and_openai_compat() {
    let resolved = make_forward("anthropic", "/v1/messages", "x-api-key");

    // 1. 原生 Messages：根级/块级 cache_control 与新参数原样透传，仅替换 model
    let native = json!({
        "model": "claude-opus-4-7",
        "max_tokens": 0,
        "cache_control": {"type": "ephemeral", "ttl": "1h"},
        "system": [{"type": "text", "text": "sys", "cache_control": {"type": "ephemeral"}}],
        "messages": [{"role": "user", "content": "warmup"}],
        "output_config": {"effort": "high"}
    });
    let res = transform_request_body(&resolved, "claude-opus-4-7-up", &native, "聊天", None, None).await;
    let mut expect = native.clone();
    expect["model"] = json!("claude-opus-4-7-up");
    assert_eq!(res, expect);

    // 2. OpenAI 入参：role=system 提取为顶层 system，缺 max_tokens 或显式 null 补 1024
    let mut openai = json!({
        "model": "claude",
        "stream": true,
        "messages": [
            {"role": "system", "content": "你是助手"},
            {"role": "user", "content": "hi"}
        ]
    });
    let res = transform_request_body(&resolved, "claude", &openai, "聊天", None, None).await;
    assert_eq!(res["system"], "你是助手");
    assert_eq!(res["messages"], json!([{"role": "user", "content": "hi"}]));
    assert_eq!(res["max_tokens"], 1024);
    assert_eq!(res["stream"], true);

    openai["max_tokens"] = json!(null);
    let res_null = transform_request_body(&resolved, "claude", &openai, "聊天", None, None).await;
    assert_eq!(res_null["max_tokens"], 1024);

    // 3. 顶层 system 优先，不被 messages 中 system 覆盖
    let both = json!({
        "system": "顶层",
        "messages": [{"role": "system", "content": "消息"}, {"role": "user", "content": "hi"}]
    });
    let res = transform_request_body(&resolved, "claude", &both, "聊天", None, None).await;
    assert_eq!(res["system"], "顶层");
    assert_eq!(res["messages"].as_array().unwrap().len(), 1);
}

#[test]
fn test_parse_forward_config_s2_fail_retry_max() {
    let default_cfg = json!({});
    let r_def = parse_forward_config(&default_cfg, "/v1/video/generations", "/v1/video/generations", "eid-1", None);
    assert_eq!(r_def.s2_timeout_mins, 20);
    assert_eq!(r_def.s2_fail_retry_max, 12);

    let zero_cfg = json!({ "s2_timeout_mins": 15, "s2_fail_retry_max": 0 });
    let r_zero = parse_forward_config(&zero_cfg, "/v1/video/generations", "/v1/video/generations", "eid-2", None);
    assert_eq!(r_zero.s2_timeout_mins, 15);
    assert_eq!(r_zero.s2_fail_retry_max, 0);

    let clamp_cfg = json!({ "s2_fail_retry_max": 99 });
    let r_clamp = parse_forward_config(&clamp_cfg, "/v1/video/generations", "/v1/video/generations", "eid-3", None);
    assert_eq!(r_clamp.s2_fail_retry_max, 30);
}

#[test]
fn test_build_token103_video_body_openai_and_kling_official() {
    use super::vendors::build_token103_video_body;

    // 1. OpenAI 文生视频 → /v1/wand/kling/text-to-video（顶层 model + prompt，默认 1080p，无 contents/audio）
    let t2v_in = json!({
        "prompt": "A cinematic shot of a city at sunset",
        "aspect_ratio": "16:9",
        "duration": 5,
        "watermark": false
    });
    let mut fwd = make_forward("token103_video", "/v1/wand/kling/text-to-video", "bearer");
    let out_t2v = build_token103_video_body("kling-video-v4", &t2v_in, &fwd.upstream_path);
    resolve_kling_dynamic_path(&mut fwd, &out_t2v);
    assert_eq!(fwd.upstream_path, "/v1/wand/kling/text-to-video");
    assert_eq!(out_t2v["model"], "kling-video-v4");
    assert_eq!(out_t2v["prompt"], "A cinematic shot of a city at sunset");
    assert!(out_t2v.get("contents").is_none());
    assert_eq!(out_t2v["settings"]["resolution"], "1080p");
    assert_eq!(out_t2v["settings"]["duration"], 5);
    assert_eq!(out_t2v["settings"]["aspect_ratio"], "16:9");
    assert!(out_t2v["settings"].get("audio").is_none());
    assert_eq!(out_t2v["options"]["watermark_info"]["enabled"], false);

    // 2. OpenAI 首尾帧 → 自动分流 /v1/wand/kling/image-to-video 且严格剔除 settings.aspect_ratio
    let i2v_in = json!({
        "prompt": "自然转身",
        "images": [
            {"url": "https://example.com/start.jpg", "role": "first_frame"},
            {"url": "https://example.com/end.jpg", "role": "last_frame"}
        ],
        "aspect_ratio": "16:9",
        "duration": 6
    });
    let mut fwd_i2v = make_forward("token103_video", "/v1/wand/kling/text-to-video", "bearer");
    let out_i2v = build_token103_video_body("kling-video-v4", &i2v_in, &fwd_i2v.upstream_path);
    resolve_kling_dynamic_path(&mut fwd_i2v, &out_i2v);
    assert_eq!(fwd_i2v.upstream_path, "/v1/wand/kling/image-to-video");
    assert!(out_i2v["settings"].get("aspect_ratio").is_none());
    assert_eq!(out_i2v["contents"].as_array().unwrap().len(), 3);
    assert_eq!(out_i2v["contents"][1]["type"], "first_frame");
    assert_eq!(out_i2v["contents"][2]["type"], "last_frame");

    // 3. 可灵官方 contents / settings / options → /v1/wand/kling/omni-video（归一 base_video→feature_video，剥离 audio）
    let kling_official = json!({
        "contents": [
            {"type": "prompt", "text": "kling 4.0 omni video"},
            {"type": "first_frame", "url": "https://example.com/first.png"},
            {"type": "refer_image", "url": "https://example.com/refer.png"},
            {"type": "base_video", "url": "https://example.com/ref.mp4"}
        ],
        "settings": {
            "duration": "10",
            "resolution": "720P",
            "aspect_ratio": "adaptive",
            "audio": "native",
            "multi_shot": true
        },
        "options": {
            "external_task_id": "ext-1",
            "watermark_info": {"enabled": true}
        }
    });
    let mut fwd_omni = make_forward("token103_video", "/v1/wand/kling/text-to-video", "bearer");
    let out_kling =
        build_token103_video_body("kling-video-v4", &kling_official, &fwd_omni.upstream_path);
    resolve_kling_dynamic_path(&mut fwd_omni, &out_kling);
    assert_eq!(fwd_omni.upstream_path, "/v1/wand/kling/omni-video");
    assert_eq!(out_kling["model"], "kling-video-v4");
    assert_eq!(out_kling["settings"]["duration"], 10);
    assert_eq!(out_kling["settings"]["resolution"], "720p");
    assert_eq!(out_kling["settings"]["aspect_ratio"], "adaptive");
    assert!(out_kling["settings"].get("audio").is_none());
    assert!(out_kling["settings"].get("multi_shot").is_none());
    assert_eq!(out_kling["options"]["external_task_id"], "ext-1");
    assert_eq!(out_kling["options"]["watermark_info"]["enabled"], true);
    let k_arr = out_kling["contents"].as_array().unwrap();
    assert_eq!(k_arr.len(), 4);
    assert_eq!(k_arr[3]["type"], "feature_video");
    let out_dur_s = build_token103_video_body("kling-video-v4", &json!({"prompt": "hi", "duration": "10s"}), "/v1/wand/kling/text-to-video");
    assert_eq!(out_dur_s["settings"]["duration"], 10);

    // 4. 可灵查询出口自动剥离 103Token 顶层 tokenhub_usage 与 usage，保留 data[0].usage
    let poll_raw = r#"{"code":0,"id":"vid-1","status":"succeeded","model":"kling-video-v4","created_at":1793473915,"error":null,"data":[{"id":"vid-1","status":"succeeded","outputs":[{"type":"video","id":"v1","duration":"9.04","url":"https://example.com/v.mp4"}],"usage":{"input_duration":"9.42","output_duration":"9"},"create_time":1793473915000,"update_time":1793474062000}],"tokenhub_usage":{"total_tokens":945000},"usage":{"total_tokens":945000}}"#;
    let wrapped_poll: Value =
        serde_json::from_str(&wrap_official_client("/tasks", poll_raw, "", "", "")).unwrap();
    for k in ["tokenhub_usage", "usage", "id", "status", "model", "created_at", "error"] {
        assert!(wrapped_poll.get(k).is_none());
    }
    assert_eq!(wrapped_poll["data"][0]["usage"]["input_duration"], "9.42");
}

#[test]
fn test_looptoken_kling_body_transform_and_official_wrap() {
    use super::poll_enrich::normalize_volcengine_poll_body;

    // 1. 可灵官方文生：settings.{duration,resolution,aspect_ratio,audio} + options.{callback_url,external_task_id}
    let kling_t2v = json!({
        "prompt": "海边日落",
        "settings": { "duration": 10, "resolution": "1080p", "aspect_ratio": "21:9", "audio": "native" },
        "options": { "callback_url": "https://client.example.com/cb", "external_task_id": "ext-45" }
    });
    let out_t2v = build_looptoken_kling_body("kling-4.5-preview-jm", &kling_t2v);
    assert_eq!(out_t2v["model"], "kling-4.5-preview-jm");
    assert_eq!(out_t2v["resolution"], "1080p");
    assert_eq!(out_t2v["ratio"], "21:9");
    assert_eq!(out_t2v["duration"], 10);
    assert_eq!(out_t2v["callback_url"], "https://client.example.com/cb");
    assert_eq!(out_t2v["content"], json!([{ "type": "text", "text": "海边日落" }]));
    assert!(out_t2v.get("audio").is_none());
    assert!(out_t2v.get("external_task_id").is_none());
    assert!(out_t2v.get("execution_expires_after").is_none());

    // 2. 可灵官方图生（contents[] + 缺省 resolution 补 1080p + 过滤 adaptive）
    let kling_i2v = json!({
        "prompt": "人物走入花园",
        "contents": [
            { "type": "first_frame", "url": "https://example.com/1.png" },
            { "type": "last_frame", "url": "https://example.com/2.png" }
        ],
        "settings": { "aspect_ratio": "adaptive", "duration": "8s" }
    });
    let out_i2v = build_looptoken_kling_body("kling-4.5-preview-jm", &kling_i2v);
    assert_eq!(out_i2v["resolution"], "1080p");
    assert_eq!(out_i2v["duration"], 8);
    assert!(out_i2v.get("ratio").is_none());
    assert_eq!(out_i2v["content"][0], json!({ "type": "text", "text": "人物走入花园" }));
    assert_eq!(out_i2v["content"][1]["role"], "first_frame");
    assert_eq!(out_i2v["content"][2]["role"], "last_frame");

    // 3. OpenAI 扁平单图（自动补 first_frame）、双图无 role（映射 first_frame/last_frame）及显式 reference_image 透传
    let oai_single = json!({ "prompt": "单图", "images": ["https://example.com/a.png"] });
    let out_single = build_looptoken_kling_body("kling-4.5-preview-jm", &oai_single);
    assert_eq!(out_single["content"][1]["role"], "first_frame");

    let oai_two = json!({
        "prompt": "首尾帧",
        "images": ["https://example.com/f.png", "https://example.com/l.png"]
    });
    let out_two = build_looptoken_kling_body("kling-4.5-preview-jm", &oai_two);
    assert_eq!(out_two["content"][1]["role"], "first_frame");
    assert_eq!(out_two["content"][2]["role"], "last_frame");

    let oai_ref = json!({
        "prompt": "显式参考图",
        "images": [
            { "url": "https://example.com/r1.png", "role": "reference_image" },
            { "url": "https://example.com/r2.png", "role": "reference_image" }
        ]
    });
    let out_ref = build_looptoken_kling_body("kling-4.5-preview-jm", &oai_ref);
    assert_eq!(out_ref["content"][1]["role"], "reference_image");
    assert_eq!(out_ref["content"][2]["role"], "reference_image");

    // 4. 样片模式（draft: true 或 resolution=480p 自动置 draft: true）与转正片（兼容 draft_task_id / 官方 draft_id）
    let draft_req = json!({ "prompt": "样片", "draft": true, "duration": 6, "ratio": "9:16" });
    let out_draft = build_looptoken_kling_body("kling-4.5-preview-jm", &draft_req);
    assert_eq!(out_draft["draft"], true);
    assert_eq!(out_draft["resolution"], "480p");
    assert_eq!(out_draft["duration"], 6);
    assert_eq!(out_draft["ratio"], "9:16");

    let official_480p = json!({ "prompt": "官方480p样片", "settings": { "resolution": "480p", "duration": 10 } });
    let out_off_480 = build_looptoken_kling_body("kling-4.5-preview-jm", &official_480p);
    assert_eq!(out_off_480["draft"], true);
    assert_eq!(out_off_480["resolution"], "480p");
    assert_eq!(out_off_480["duration"], 10);

    let flat_480p = json!({ "prompt": "OpenAI480p", "resolution": "480p" });
    let out_flat_480 = build_looptoken_kling_body("kling-4.5-preview-jm", &flat_480p);
    assert_eq!(out_flat_480["draft"], true);
    assert_eq!(out_flat_480["resolution"], "480p");

    let promote_req = json!({
        "draft_task_id": "vt_draft_1",
        "draft": true,
        "duration": 6,
        "ratio": "9:16",
        "generate_audio": true,
        "callback_url": "https://client.example.com/cb"
    });
    let out_promote = build_looptoken_kling_body("kling-4.5-preview-jm", &promote_req);
    assert_eq!(out_promote["resolution"], "1080p");
    assert_eq!(out_promote["callback_url"], "https://client.example.com/cb");
    assert_eq!(
        out_promote["content"],
        json!([{ "type": "draft_task", "draft_task": { "id": "vt_draft_1" } }])
    );
    for k in ["draft", "duration", "ratio", "generate_audio"] {
        assert!(out_promote.get(k).is_none(), "promote must omit {k}");
    }

    let official_promote = json!({
        "draft_id": "vt_draft_official",
        "settings": { "resolution": "1080p" }
    });
    let out_off_promote = build_looptoken_kling_body("kling-4.5-preview-jm", &official_promote);
    assert_eq!(out_off_promote["resolution"], "1080p");
    assert_eq!(
        out_off_promote["content"],
        json!([{ "type": "draft_task", "draft_task": { "id": "vt_draft_official" } }])
    );
    for k in ["draft", "duration", "ratio"] {
        assert!(out_off_promote.get(k).is_none(), "official promote must omit {k}");
    }

    // 5. 响应闭环：可灵官方提交/轮询包裹 + LoopToken 私有字段剥离
    assert!(needs_official_client_wrap("/text-to-video/kling-4.5", "looptoken_kling"));
    assert!(needs_official_client_wrap("/draft-to-video/kling-4.5", "looptoken_kling"));
    assert!(needs_official_client_wrap("/tasks", "looptoken_kling"));

    let submit_raw = r#"{"task_id":"vt_019c8d85","model":"kling-4.5-preview-jm","status":"pending","progress":0,"created_at":1783819200,"duration":5,"resolution":"1080p"}"#;
    let wrapped_submit: Value = serde_json::from_str(&wrap_official_client(
        "/text-to-video/kling-4.5",
        submit_raw,
        "kling-4.5-preview-jm",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(wrapped_submit["code"], 0);
    assert_eq!(wrapped_submit["data"]["id"], "vt_019c8d85");
    assert_eq!(wrapped_submit["data"]["status"], "submitted");
    assert_eq!(wrapped_submit["data"]["create_time"], 1783819200000i64);

    let poll_raw = r#"{"task_id":"vt_019c8d85","model":"kling-4.5-preview-jm","status":"succeeded","progress":100,"created_at":1783819200,"completed_at":1783819260,"video_url":"https://cdn.example.com/k45.mp4","expires_at":1784078460,"duration":8,"resolution":"1080p","ratio":"16:9","credits_charged":5.6}"#;
    let normalized = normalize_volcengine_poll_body(poll_raw.to_string());
    let norm_v: Value = serde_json::from_str(&normalized).unwrap();
    assert!(norm_v.get("credits_charged").is_none());
    assert!(norm_v.get("expires_at").is_none());
    assert_eq!(norm_v["content"]["video_url"], "https://cdn.example.com/k45.mp4");

    let wrapped_poll: Value = serde_json::from_str(&wrap_official_client(
        "/tasks",
        &normalized,
        "kling-4.5-preview-jm",
        "",
        r#"{"duration_seconds":8.0}"#,
    ))
    .unwrap();
    assert_eq!(wrapped_poll["code"], 0);
    assert_eq!(wrapped_poll["data"][0]["id"], "vt_019c8d85");
    assert_eq!(wrapped_poll["data"][0]["status"], "succeeded");
    assert_eq!(wrapped_poll["data"][0]["create_time"], 1783819200000i64);
    assert_eq!(wrapped_poll["data"][0]["update_time"], 1783819260000i64);
    assert_eq!(wrapped_poll["data"][0]["outputs"][0]["id"], "vt_019c8d85");
    assert_eq!(wrapped_poll["data"][0]["outputs"][0]["url"], "https://cdn.example.com/k45.mp4");
    assert_eq!(wrapped_poll["data"][0]["outputs"][0]["duration"], "8");
    assert_eq!(wrapped_poll["data"][0]["usage"]["output_duration"], "8");

    let fail_raw = r#"{"task_id":"vt_fail","status":"failed","created_at":1783819200,"error":{"code":"upstream_error","message":"内容审核未通过"}}"#;
    let fail_norm = normalize_volcengine_poll_body(fail_raw.to_string());
    let wrapped_fail: Value =
        serde_json::from_str(&wrap_official_client("/tasks", &fail_norm, "kling-4.5-preview-jm", "", "")).unwrap();
    assert_eq!(wrapped_fail["data"][0]["status"], "failed");
    assert_eq!(wrapped_fail["data"][0]["message"], "内容审核未通过");
}

#[test]
fn test_dashscope_tts_and_audio_gen_body_and_url() {
    // 1. 语音合成 OpenAI 兼容转换与默认音色回退
    let tts_in = json!({
        "model": "qwen-audio-3.1-tts-flash",
        "input": "欢迎使用阿里云百炼语音合成",
        "voice": "alloy",
        "response_format": "mp3",
        "sample_rate": 24000
    });
    let tts_out = dashscope_tts_body("qwen-audio-3.1-tts-flash", &tts_in);
    assert_eq!(tts_out["model"], "qwen-audio-3.1-tts-flash");
    assert_eq!(tts_out["input"]["text"], "欢迎使用阿里云百炼语音合成");
    assert_eq!(tts_out["input"]["voice"], "longanhuan_v3.1");
    assert_eq!(tts_out["input"]["format"], "mp3");
    assert_eq!(tts_out["input"]["sample_rate"], 24000);

    // 2. 音频生成 next：带参考音频 + @音频1 自动重写为 @voice1
    let gen_in = json!({
        "model": "qwen-audio-3.1-tts-next",
        "input": "@音频1 深夜电台温柔女声播报伴随雨声",
        "audio_urls": ["https://example.com/ref1.wav"],
        "response_format": "wav",
        "sample_rate": 48000,
        "channels": 2
    });
    let gen_out = dashscope_audio_gen_body("qwen-audio-3.1-tts-next", &gen_in);
    assert_eq!(gen_out["model"], "qwen-audio-3.1-tts-next");
    assert_eq!(
        gen_out["input"]["text_prompt"],
        "@voice1 深夜电台温柔女声播报伴随雨声"
    );
    assert_eq!(
        gen_out["input"]["references"],
        json!([{"audio_url": "https://example.com/ref1.wav"}])
    );
    assert_eq!(gen_out["input"]["format"], "wav");
    assert_eq!(gen_out["input"]["sample_rate"], 48000);
    assert_eq!(gen_out["input"]["channels"], 2);

    // 3. 音频生成 next：传了参考音频但未写 @voice1 时自动前置补齐
    let gen_auto_tag = json!({
        "input": "赛博朋克机械音警报",
        "audio_urls": ["https://example.com/a1.wav", "https://example.com/a2.wav"]
    });
    let gen_auto_out = dashscope_audio_gen_body("qwen-audio-3.1-tts-next", &gen_auto_tag);
    assert_eq!(
        gen_auto_out["input"]["text_prompt"],
        "@voice1 @voice2 赛博朋克机械音警报"
    );

    // 4. DashScope /compatible-mode/v1 渠道 URL 自动归一化
    let resolved = make_forward(
        "dashscope_tts",
        "/api/v1/services/audio/tts/SpeechSynthesizer",
        "bearer",
    );
    let url = build_upstream_url(
        "https://dashscope.aliyuncs.com/compatible-mode/v1",
        &resolved,
        "qwen-audio-3.1-tts-flash",
        "sk-test",
    );
    assert_eq!(
        url,
        "https://dashscope.aliyuncs.com/api/v1/services/audio/tts/SpeechSynthesizer"
    );
}

#[test]
fn test_arklin_detailx_video_body_and_mode_locking() {
    // 1. OpenAI 扁平格式请求 Standard 模型（哪怕客户端在 body 中恶意传 mode=professional，也必须按模型锁死为 standard）
    let req_std = json!({
        "model": "ark-video-sr-standard",
        "video_url": "https://example.com/in.mp4",
        "resolution": "2k",
        "fps": 60,
        "mode": "professional"
    });
    let out_std = vendors::build_arklin_video_body("ark-video-sr-standard", Some("310009"), &req_std);
    assert_eq!(
        out_std["model"],
        "Ark-Video-SuperResolution-With-FrameInterpolate"
    );
    assert_eq!(out_std["input"]["video_url"], "https://example.com/in.mp4");
    assert_eq!(out_std["params"]["resolution"], "2k");
    assert_eq!(out_std["params"]["mode"], "standard");
    assert_eq!(out_std["params"]["tarfps"], 60);

    // 2. ArkLin 原生嵌套格式请求 Pro 模型（哪怕渠道配置了 model_mapping 把 model 重写成了官方原名，通过 mid=310010 依然锁死 professional）
    let req_pro = json!({
        "model": "ark-video-sr-pro",
        "input": {
            "video_url": "https://example.com/pro.mp4"
        },
        "params": {
            "resolution": "4K",
            "mode": "standard"
        }
    });
    let out_pro = vendors::build_arklin_video_body(
        "Ark-Video-SuperResolution-With-FrameInterpolate",
        Some("310010"),
        &req_pro,
    );
    assert_eq!(
        out_pro["model"],
        "Ark-Video-SuperResolution-With-FrameInterpolate"
    );
    assert_eq!(out_pro["input"]["video_url"], "https://example.com/pro.mp4");
    assert_eq!(out_pro["params"]["resolution"], "4k");
    assert_eq!(out_pro["params"]["mode"], "professional");
    assert_eq!(out_pro["params"]["tarfps"], 24);

    // 3. 域名自动推断（https://api.arklin.cn）
    let inferred = infer_forward_from_base_url("https://api.arklin.cn", "视频", None);
    assert_eq!(inferred.target_type, "arklin_video_sr");
    assert_eq!(inferred.upstream_path, "/v1/generate");
    assert_eq!(inferred.poll_path.as_deref(), Some("/v1/task/${task_id}"));
}

#[test]
fn test_normalize_origin_video_url() {
    use super::poll_enrich::normalize_origin_video_url;

    // 1. 同时存在 origin_video_url 与 video_url：优先取 origin_video_url 写入 video_url 并移除 origin_video_url
    let raw_both = json!({
        "id": "cgt-20260101000000-fix01",
        "status": "succeeded",
        "content": {
            "origin_video_url": "https://ark-acg-cn-beijing.tos-cn-beijing.volces.com/doubao-seedance-2-0/origin.mp4",
            "video_url": "https://storage.example.com/media/mirror.mp4",
            "last_frame_url": "https://ark-acg-cn-beijing.tos-cn-beijing.volces.com/frame.jpg"
        }
    })
    .to_string();
    let out_both: Value = serde_json::from_str(&normalize_origin_video_url(raw_both)).unwrap();
    assert!(out_both["content"].get("origin_video_url").is_none());
    assert_eq!(
        out_both["content"]["video_url"],
        "https://ark-acg-cn-beijing.tos-cn-beijing.volces.com/doubao-seedance-2-0/origin.mp4"
    );
    assert_eq!(
        out_both["content"]["last_frame_url"],
        "https://ark-acg-cn-beijing.tos-cn-beijing.volces.com/frame.jpg"
    );

    // 2. origin_video_url 为空或 null 时：回退保留原 video_url 并移除 origin_video_url
    let raw_empty_origin = json!({
        "id": "cgt-2",
        "status": "succeeded",
        "content": {
            "origin_video_url": "",
            "video_url": "https://storage.example.com/media/mirror.mp4"
        }
    })
    .to_string();
    let out_empty: Value =
        serde_json::from_str(&normalize_origin_video_url(raw_empty_origin)).unwrap();
    assert!(out_empty["content"].get("origin_video_url").is_none());
    assert_eq!(
        out_empty["content"]["video_url"],
        "https://storage.example.com/media/mirror.mp4"
    );

    // 3. 标准火山响应（不含 origin_video_url）原样直通，同时自动剥离根级 official_task_id / vendor_task_id
    let raw_std =
        r#"{"id":"cgt-3","status":"succeeded","content":{"video_url":"https://std.mp4"}}"#;
    assert_eq!(normalize_origin_video_url(raw_std.to_string()), raw_std);

    let raw_with_official = r#"{"id":"cgt-4","official_task_id":"cgt-volc-real-999","status":"succeeded","content":{"video_url":"https://std.mp4"}}"#;
    assert_eq!(
        normalize_origin_video_url(raw_with_official.to_string()),
        r#"{"id":"cgt-4","status":"succeeded","content":{"video_url":"https://std.mp4"}}"#
    );

    let raw_with_vendor = "{\n    \"id\": \"cgt-20260101000000-fix02\",\n    \"model\": \"doubao-seedance-2-0-mini-260615\",\n    \"service_tier\": \"default\",\n    \"status\": \"running\",\n    \"updated_at\": 1794385645,\n    \"vendor_task_id\": \"cgt-20260101000000-ven02\"\n}";
    let expected_no_vendor = "{\n    \"id\": \"cgt-20260101000000-fix02\",\n    \"model\": \"doubao-seedance-2-0-mini-260615\",\n    \"service_tier\": \"default\",\n    \"status\": \"running\",\n    \"updated_at\": 1794385645\n}";
    assert_eq!(
        normalize_origin_video_url(raw_with_vendor.to_string()),
        expected_no_vendor
    );
    assert_eq!(
        wrap_official_client(
            "/api/v3/contents/generations/tasks/cgt-20260101000000-fix02",
            raw_with_vendor,
            "doubao-seedance-2-0-mini-260615",
            "",
            ""
        ),
        expected_no_vendor
    );

    // 4. 出口剥离根级非 null 空占位 error，保留官方规范的 "error": null（如 MAGI-2）与真实错误体
    let raw_empty_err = r#"{"id":"cgt-5","status":"succeeded","error":{"code":"","message":""},"content":{"video_url":"https://std.mp4"}}"#;
    assert_eq!(
        normalize_origin_video_url(raw_empty_err.to_string()),
        r#"{"id":"cgt-5","status":"succeeded","content":{"video_url":"https://std.mp4"}}"#
    );
    let raw_magi_null_err = r#"{"createdAt":"2026-12-05T02:42:07.000Z","error":null,"id":"cgt-magi-1","output":{"videoUrl":"https://cdn.example.com/v.mp4"},"status":"succeeded"}"#;
    assert_eq!(
        normalize_origin_video_url(raw_magi_null_err.to_string()),
        raw_magi_null_err
    );
    let raw_real_err = r#"{"id":"cgt-6","status":"failed","error":{"code":"ContentFilter","message":"blocked"}}"#;
    assert_eq!(
        normalize_origin_video_url(raw_real_err.to_string()),
        raw_real_err
    );
    let volc_null_fail: Value = serde_json::from_str(&wrap_official_client(
        "/api/v3/contents/generations/tasks/cgt-fail",
        r#"{"id":"cgt-fail","status":"failed","error":null,"message":"upstream err"}"#,
        "doubao-seedance-2-0",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(volc_null_fail["status"], "failed");
    assert_eq!(volc_null_fail["error"]["message"], "upstream err");

    // 5. 百炼 DashScope（wan3.0 等）嵌套 output.vendor_task_id / official_task_id 原位剥离，不误伤字符串值
    let dashscope_wan3 = "{\n  \"request_id\": \"00000000000000000000000000000001\",\n  \"output\": {\n    \"task_id\": \"cgt-20260101000000-fix03\",\n    \"task_status\": \"RUNNING\",\n    \"vendor_task_id\": \"00000000-0000-4000-8000-000000000003\"\n  }\n}";
    let dashscope_expected = "{\n  \"request_id\": \"00000000000000000000000000000001\",\n  \"output\": {\n    \"task_id\": \"cgt-20260101000000-fix03\",\n    \"task_status\": \"RUNNING\"\n  }\n}";
    assert_eq!(
        normalize_origin_video_url(dashscope_wan3.to_string()),
        dashscope_expected
    );
    assert_eq!(
        enrich_client_poll(
            "dashscope",
            dashscope_wan3,
            ClientPollCtx {
                path: "/api/v1/tasks/cgt-20260101000000-fix03",
                model: "wan3.0-video",
                task_id: "cgt-20260101000000-fix03",
                ..Default::default()
            }
        ),
        dashscope_expected
    );

    let dashscope_both = r#"{"request_id":"req-1","output":{"task_id":"cgt-1","official_task_id":"off-1","vendor_task_id":"ven-1","task_status":"SUCCEEDED","orig_prompt":"keep vendor_task_id literal"}}"#;
    assert_eq!(
        normalize_origin_video_url(dashscope_both.to_string()),
        r#"{"request_id":"req-1","output":{"task_id":"cgt-1","task_status":"SUCCEEDED","orig_prompt":"keep vendor_task_id literal"}}"#
    );

    let prompt_only = r#"{"request_id":"req-2","output":{"task_id":"cgt-2","orig_prompt":"vendor_task_id in text"}}"#;
    assert_eq!(
        normalize_origin_video_url(prompt_only.to_string()),
        prompt_only
    );
}

#[tokio::test]
async fn test_build_edits_multipart_encodes_markup_and_mask_as_binary_file_parts() {
    let png_1x1 = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let upstream_body = json!({
        "model": "gpt-image-2.6-sunburst",
        "prompt": "recolor inside circle",
        "complexity": "medium",
        "image": png_1x1,
        "mask": png_1x1,
        "markup": { "image_url": png_1x1 }
    });

    let form = super::build_edits_multipart(None, &upstream_body).await;
    let raw_req = axum::body::to_bytes(
        axum::body::Body::from_stream(form.into_stream()),
        1024 * 1024,
    )
    .await
    .unwrap();
    let raw_lossy = String::from_utf8_lossy(&raw_req);
    assert!(raw_lossy.contains("name=\"markup\"; filename=\"markup.png\""));
    assert!(raw_lossy.contains("name=\"mask\"; filename=\"mask.png\""));
    assert!(raw_lossy.contains("Content-Type: image/png"));
    assert!(!raw_lossy.contains("data:image/png;base64,"));
    assert!(raw_req.windows(8).any(|w| w == b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn invalid_cascade_multiplier_preserves_platform_lookup() {
    let config = serde_json::json!({"res_mul": {"720": 0, "1080p": -2, "1080": 1.5}});
    let rates = super::parse_res_mul(&config);
    assert_eq!(rates.get("720p"), None);
    assert_eq!(lookup_res_mul(&rates, "720"), 1.0);
    assert_eq!(rates.get("1080p"), Some(&1.5));
    assert_eq!(lookup_res_mul(&rates, "1080"), 1.5);
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_cascade_validation_retains_invalid_keys_and_container() {
    let config = serde_json::json!({"res_mul": {"720": "bad", "1080p": 0, "1080": 1.5}});
    assert_eq!(super::invalid_res_mul_keys(&config), Some(vec!["720p".to_string()]));
    assert_eq!(super::invalid_res_mul_keys(&serde_json::json!({"res_mul": []})), None);
    assert_eq!(super::invalid_res_mul_keys(&serde_json::json!({})), Some(vec![]));
}

#[tokio::test]
async fn test_tkeapi_passthrough_rule_routing_path_rewrite_and_body_transform() {
    let cfg = json!({
        "target_type": "tkeapi",
        "auth_type": "bearer",
        "poll_path": "/v1/tasks/${task_id}"
    });

    // 1. 全品类与原生路径统一给满分 3，不误拦截
    for (req, oai) in [
        ("/v1/chat/completions", "/v1/chat/completions"),
        ("/v1/messages", "/v1/chat/completions"),
        ("/v1beta/models/local-gemini:generateContent", "/v1/chat/completions"),
        ("/api/v3/contents/generations/tasks", "/v1/video/generations"),
        ("/text-to-video/local-kling", "/v1/video/generations"),
        ("/draft-to-video/local-kling", "/v1/video/generations"),
        ("/api/v3/tts/unidirectional/sse", "/v1/audio/speech"),
    ] {
        assert_eq!(score_forward_config(&cfg, req, oai), 3, "path={req}");
    }

    // 2. 解析保持原路径、Bearer 鉴权与统一异步轮询路径（即使路径是 Anthropic /v1/messages 也保持 Bearer）
    let anth = parse_forward_config(&cfg, "/v1/chat/completions", "/v1/messages", "18888", None);
    assert_eq!(anth.target_type, "tkeapi");
    assert_eq!(anth.auth_type, "bearer");
    assert_eq!(anth.upstream_path, "/v1/messages");
    assert_eq!(anth.poll_path.as_deref(), Some("/v1/tasks/${task_id}"));
    assert!(supports_multipart_edits(&anth.target_type));

    // 3. 仅对路径中嵌入模型名的原生端点重写为 ${model}，不误伤标准固定路径
    assert_eq!(
        rewrite_tkeapi_path_model_placeholder(
            "/v1beta/models/local-gemini:streamGenerateContent",
            "local-gemini"
        ),
        "/v1beta/models/${model}:streamGenerateContent"
    );
    assert_eq!(
        rewrite_tkeapi_path_model_placeholder("/text-to-video/local-kling", "local-kling"),
        "/text-to-video/${model}"
    );
    assert_eq!(
        rewrite_tkeapi_path_model_placeholder("/draft-to-video/local-kling", "local-kling"),
        "/draft-to-video/${model}"
    );
    assert_eq!(
        rewrite_tkeapi_path_model_placeholder("/v1/chat/completions", "chat"),
        "/v1/chat/completions"
    );

    // 4. Gemini 原生流式路径识别：透传 ?alt=sse 且返回 true 避免向 body 注入非法 stream 字段
    let mut gem = parse_forward_config(
        &cfg,
        "/v1/chat/completions",
        "/v1beta/models/local-gemini:streamGenerateContent",
        "18888",
        None,
    );
    gem.upstream_path =
        rewrite_tkeapi_path_model_placeholder(&gem.upstream_path, "local-gemini");
    assert!(apply_gemini_stream_path(
        &mut gem,
        "/v1beta/models/local-gemini:streamGenerateContent",
        Some("alt=sse"),
        true
    ));
    assert_eq!(
        gem.upstream_path,
        "/v1beta/models/${model}:streamGenerateContent?alt=sse"
    );

    // 5. 请求体透传：OpenAI 流式注入 stream_options，Anthropic 不注入，Gemini 原生不强塞未知 model 字段
    let oai_resolved = parse_forward_config(
        &cfg,
        "/v1/chat/completions",
        "/v1/chat/completions",
        "18888",
        None,
    );
    let oai_body = transform_request_body(
        &oai_resolved,
        "remote-gpt",
        &json!({ "model": "local-gpt", "messages": [], "stream": true }),
        "聊天",
        None,
        None,
    )
    .await;
    assert_eq!(oai_body["model"], "remote-gpt");
    assert_eq!(oai_body["stream_options"]["include_usage"], true);

    let anth_body = transform_request_body(
        &anth,
        "remote-claude",
        &json!({ "model": "local-claude", "messages": [], "stream": true }),
        "聊天",
        None,
        None,
    )
    .await;
    assert_eq!(anth_body["model"], "remote-claude");
    assert!(anth_body.get("stream_options").is_none());

    // 火山方舟聊天 /v1/messages 走 /api/compatible/v1/messages 流式不注入 stream_options；/api/v3/chat/completions 正常注入
    let volc_cfg = json!({
        "target_type": "volcengine_chat",
        "path_rewrites": [
            { "old": "/v1/chat/completions", "new": "/api/v3/chat/completions" },
            { "old": "/v1/messages", "new": "/api/compatible/v1/messages" }
        ],
        "auth_type": "bearer"
    });
    let volc_msg_resolved =
        parse_forward_config(&volc_cfg, "/v1/chat/completions", "/v1/messages", "volc", None);
    let volc_msg_body = transform_request_body(
        &volc_msg_resolved,
        "doubao-seed-2-1-pro",
        &json!({ "model": "doubao-seed-2-1-pro", "messages": [], "stream": true }),
        "聊天",
        None,
        None,
    )
    .await;
    assert!(volc_msg_body.get("stream_options").is_none());

    let volc_chat_resolved = parse_forward_config(
        &volc_cfg,
        "/v1/chat/completions",
        "/v1/chat/completions",
        "volc",
        None,
    );
    let volc_chat_body = transform_request_body(
        &volc_chat_resolved,
        "doubao-seed-2-1-pro",
        &json!({ "model": "doubao-seed-2-1-pro", "messages": [], "stream": true }),
        "聊天",
        None,
        None,
    )
    .await;
    assert_eq!(volc_chat_body["stream_options"]["include_usage"], true);

    let gem_body = transform_request_body(
        &gem,
        "remote-gemini",
        &json!({ "contents": [{ "parts": [{ "text": "hi" }] }] }),
        "聊天",
        None,
        None,
    )
    .await;
    assert!(gem_body.get("model").is_none());

    // 6. 可灵原生图片 /v1/images/omni-image（请求体带 model_name）与 Gemini Interactions（带 agent）精准替换且不污染未知字段
    let kling_resolved = parse_forward_config(
        &cfg,
        "/v1/images/omni-image",
        "/v1/images/omni-image",
        "18888",
        None,
    );
    let kling_body = transform_request_body(
        &kling_resolved,
        "kling-image-o1",
        &json!({ "model_name": "kling-local-alias", "prompt": "cyberpunk city" }),
        "图片",
        None,
        None,
    )
    .await;
    assert_eq!(kling_body["model_name"], "kling-image-o1");
    assert!(kling_body.get("model").is_none());

    // 7. 直连可灵原生图片通道时，请求体自带的 model_name 同样必须被映射后的上游模型名覆盖
    let kling_direct_cfg = json!({
        "target_type": "kling",
        "path_rewrites": [
            { "old": "/v1/images/omni-image", "new": "/v1/images/omni-image" }
        ]
    });
    let kling_direct = parse_forward_config(
        &kling_direct_cfg,
        "/v1/images/omni-image",
        "/v1/images/omni-image",
        "18888",
        None,
    );
    let kling_direct_body = transform_request_body(
        &kling_direct,
        "kling-image-o1",
        &json!({ "model_name": "kling-local-alias", "prompt": "cyberpunk city" }),
        "图片",
        None,
        None,
    )
    .await;
    assert_eq!(kling_direct_body["model_name"], "kling-image-o1");

    let agent_body = transform_request_body(
        &kling_resolved,
        "deep-research-pro",
        &json!({ "agent": "local-agent-alias", "input": "research topic" }),
        "聊天",
        None,
        None,
    )
    .await;
    assert_eq!(agent_body["agent"], "deep-research-pro");
    assert!(agent_body.get("model").is_none());
}

#[tokio::test]
async fn test_gemini_dual_passthrough_rule_openai_and_native() {
    let cfg = json!({
        "target_type": "gemini",
        "path_passthrough": ["/v1/chat/completions"],
        "path_rewrites": [
            { "old": "/v1beta/models/${model}:generateContent", "new": "/v1beta/models/${model}:generateContent" },
            { "old": "/v1beta/models/${model}:streamGenerateContent", "new": "/v1beta/models/${model}:streamGenerateContent" },
            { "old": "/v1beta/interactions", "new": "/v1beta/interactions" }
        ],
        "auth_type": "bearer"
    });

    // 1. /v1/chat/completions 命中 path_passthrough：切回 openai + bearer，原样透传请求体/SSE（含 thought_signature）
    assert_eq!(score_forward_config(&cfg, "/v1/chat/completions", "/v1/chat/completions"), 3);
    let mut oai = parse_forward_config(&cfg, "/v1/chat/completions", "/v1/chat/completions", "19001", None);
    assert_eq!((oai.target_type.as_str(), oai.upstream_path.as_str(), oai.auth_type.as_str()), ("openai", "/v1/chat/completions", "bearer"));
    assert_eq!(build_auth_headers(&oai, "sk-mr", true), vec![("Authorization".into(), "Bearer sk-mr".into())]);
    assert!(!apply_gemini_stream_path(&mut oai, "/v1/chat/completions", None, true));

    let oai_req = json!({
        "model": "gemini-4-neon",
        "messages": [{ "role": "assistant", "content": "", "tool_calls": [{ "extra_content": { "google": { "thought_signature": "SIG_ABC" } } }] }],
        "stream": true
    });
    let oai_body = transform_request_body(&oai, "google/gemini-4-neon", &oai_req, "聊天", None, None).await;
    assert_eq!(oai_body["model"], "google/gemini-4-neon");
    assert_eq!(oai_body["stream_options"]["include_usage"], true);
    assert_eq!(oai_body["messages"][0]["tool_calls"][0]["extra_content"]["google"]["thought_signature"], "SIG_ABC");
    assert!(oai_body.get("contents").is_none());

    let sse = r#"data: {"choices":[{"delta":{"content":"","extra_content":{"google":{"thought_signature":"AY89abc"}}}}]}"#;
    assert!(transform_sse_line_with_meta(&oai.target_type, sse, "gemini-4-neon", "id", 1).unwrap().contains("\"thought_signature\":\"AY89abc\""));

    // 2. Google 原生路由保持 target_type=gemini + bearer，流式正确拼 ?alt=sse；未声明路径拦截
    let nat_p = "/v1beta/models/gemini-4-neon:generateContent";
    assert_eq!(score_forward_config(&cfg, nat_p, "/v1/chat/completions"), 3);
    let nat = parse_forward_config(&cfg, "/v1/chat/completions", nat_p, "19001", None);
    assert_eq!((nat.target_type.as_str(), nat.auth_type.as_str()), ("gemini", "bearer"));
    assert_eq!(build_upstream_url("https://relay.example.com", &nat, "gemini-4-neon", "sk-mr"), "https://relay.example.com/v1beta/models/gemini-4-neon:generateContent");

    let mut nat_s = parse_forward_config(&cfg, "/v1/chat/completions", "/v1beta/models/gemini-4-neon:streamGenerateContent", "19001", None);
    assert!(apply_gemini_stream_path(&mut nat_s, "/v1beta/models/gemini-4-neon:streamGenerateContent", Some("alt=sse"), true));
    assert_eq!(nat_s.upstream_path, "/v1beta/models/${model}:streamGenerateContent?alt=sse");
    assert_eq!(score_forward_config(&cfg, "/v1/responses", "/v1/chat/completions"), 0);

    // 3. 存量 MiniMax Anthropic path_passthrough 回归验证
    let mm_cfg = json!({ "target_type": "anthropic", "auth_type": "x-api-key", "path_passthrough": ["/anthropic/v1/messages"] });
    let mm = parse_forward_config(&mm_cfg, "/v1/chat/completions", "/anthropic/v1/messages", "19002", None);
    assert_eq!((mm.target_type.as_str(), mm.auth_type.as_str()), ("anthropic", "x-api-key"));
}

#[tokio::test]
async fn test_gemini_native_passthrough_preserves_new_fields_and_strips_internal() {
    let native_req = json!({
        "model": "gemini-4-neon", "stream": true, "stream_options": { "include_usage": true },
        "contents": [{ "role": "user", "parts": [{ "text": "hi" }] }],
        "serviceTier": "PRIORITY", "modelArmorConfig": { "promptTemplateName": "t" }
    });
    let chat_res = build_gemini_chat_body(&native_req);
    assert_eq!((&chat_res["serviceTier"], &chat_res["modelArmorConfig"]["promptTemplateName"]), (&json!("PRIORITY"), &json!("t")));
    assert!(["model", "stream", "stream_options"].iter().all(|k| chat_res.get(*k).is_none()));

    let img_res = build_gemini_image_body(&native_req, None).await;
    assert_eq!((&img_res["serviceTier"], &img_res["generationConfig"]["responseModalities"][0]), (&json!("PRIORITY"), &json!("IMAGE")));
    assert!(["model", "stream", "stream_options"].iter().all(|k| img_res.get(*k).is_none()));

    // OpenAI 转换分支不透传非法 stream_options，同时保留 serviceTier
    let compat_res = build_gemini_chat_body(&json!({
        "messages": [{ "role": "user", "content": "hi" }],
        "stream_options": { "include_usage": true }, "serviceTier": "PRIORITY"
    }));
    assert!(compat_res.get("stream_options").is_none());
    assert_eq!(compat_res["serviceTier"], "PRIORITY");
}

#[test]
fn test_volcengine_audio_gen_native_create_route_and_domain_infer() {
    let cfg = json!({
        "target_type": "volcengine_audio_gen",
        "auth_type": "volcengine_tts",
        "path_rewrites": [
            { "old": "/v1/audio/speech", "new": "/api/v3/tts/create" },
            { "old": "/api/v3/tts/create", "new": "/api/v3/tts/create" }
        ]
    });

    // 原生入口命中满分 3，兼容入口命中 1，均重写至 /api/v3/tts/create
    assert_eq!(score_forward_config(&cfg, "/api/v3/tts/create", "/v1/audio/speech"), 3);
    assert_eq!(score_forward_config(&cfg, "/v1/audio/speech", "/v1/audio/speech"), 1);

    let native = parse_forward_config(&cfg, "/v1/audio/speech", "/api/v3/tts/create", "12950", None);
    assert_eq!(
        (native.target_type.as_str(), native.auth_type.as_str(), native.upstream_path.as_str()),
        ("volcengine_audio_gen", "volcengine_tts", "/api/v3/tts/create")
    );
    assert_eq!(
        build_upstream_url("https://openspeech.bytedance.com", &native, "seed-audio-1.0", "ak"),
        "https://openspeech.bytedance.com/api/v3/tts/create"
    );

    // 原生请求体含 text_prompt 时保持结构透传并应用渠道映射后的 model
    let native_body = json!({
        "model": "custom-audio-alias",
        "text_prompt": "先是一声手机震动的声音",
        "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
        "audio_config": { "format": "mp3", "sample_rate": 48000 }
    });
    let fwd = volcengine_audio_gen_body("seed-audio-1.0", &native_body);
    assert_eq!(fwd["model"], "seed-audio-1.0");
    assert_eq!(fwd["text_prompt"], "先是一声手机震动的声音");
    assert_eq!(fwd["references"][0]["speaker"], "zh_female_vv_uranus_bigtts");
    assert_eq!(fwd["audio_config"]["sample_rate"], 48000);
}

#[test]
fn test_normalize_volcengine_poll_body_kedang_envelopes() {
    use super::poll_enrich::normalize_volcengine_poll_body;
    use crate::relay::{response_formatter, usage_extractor};

    // 1. 可当真实双层 data.data 成功信封：拆包、对齐 task_id、剥离外层隐私字段、保障用量/时长/分辨率/视频 URL 精准提取
    let nested_ok = r#"{
        "code": "success",
        "message": "",
        "data": {
            "id": 999,
            "created_at": 1790580475,
            "updated_at": 1790580642,
            "task_id": "task_5OFwlVDO8fbWN2EWKaqpmO5jJtTsTc6t",
            "user_id": 42,
            "channel_id": 7,
            "quota": 12345,
            "status": "SUCCESS",
            "fail_reason": "",
            "result_url": "https://storage.example.com/api/storage/objects/100000000000000001?sig=1",
            "data": {
                "id": "162698278681828537",
                "model": "doubao-seedance-2.5",
                "ratio": "16:9",
                "usage": { "total_tokens": 40000, "completion_tokens": 40000 },
                "status": "succeeded",
                "content": {
                    "video_url": "https://storage.example.com/api/storage/objects/100000000000000001?sig=1",
                    "last_frame_url": "https://storage.example.com/api/storage/objects/100000000000000002?sig=2"
                },
                "duration": 4,
                "resolution": "480p",
                "framespersecond": 24
            }
        }
    }"#;
    let norm_ok = normalize_volcengine_poll_body(nested_ok.to_string());
    let v_ok: serde_json::Value = serde_json::from_str(&norm_ok).unwrap();
    assert_eq!(v_ok["id"], "task_5OFwlVDO8fbWN2EWKaqpmO5jJtTsTc6t");
    assert_eq!(v_ok["status"], "succeeded");
    assert!(v_ok.get("user_id").is_none());
    assert!(v_ok.get("channel_id").is_none());
    assert!(v_ok.get("quota").is_none());
    assert_eq!(usage_extractor::parse_usage_value(&v_ok).completion, 40000);
    assert_eq!(usage_extractor::extract_explicit_resolution(&v_ok).as_deref(), Some("480p"));
    assert_eq!(v_ok["duration"], 4);
    assert_eq!(
        response_formatter::find_urls(&v_ok),
        vec!["https://storage.example.com/api/storage/objects/100000000000000001?sig=1"]
    );

    // 2. 队列中（NOT_START + 内层仅含 id）与失败态（FAILURE + fail_reason）
    let nested_queued = r#"{"code":"success","message":"","data":{"task_id":"task_Z6ZYlQXk","status":"NOT_START","fail_reason":"","data":{"id":"cgt-20261201163209-gea73"}}}"#;
    let v_queued: serde_json::Value =
        serde_json::from_str(&normalize_volcengine_poll_body(nested_queued.to_string())).unwrap();
    assert_eq!(v_queued["id"], "task_Z6ZYlQXk");
    assert_eq!(v_queued["status"], "queued");

    let nested_fail = r#"{"code":"success","message":"","data":{"task_id":"task_f1","status":"FAILURE","fail_reason":"sensitive content","data":null}}"#;
    let v_fail: serde_json::Value =
        serde_json::from_str(&normalize_volcengine_poll_body(nested_fail.to_string())).unwrap();
    assert_eq!(v_fail["id"], "task_f1");
    assert_eq!(v_fail["status"], "failed");
    assert_eq!(v_fail["error"]["message"], "sensitive content");

    // 3. 标准火山方舟原生响应：原样直通不改写
    let native_volc = r#"{"id":"cgt-1","model":"doubao-seedance-2-0","status":"succeeded","content":{"video_url":"https://example.com/a.mp4"},"duration":5,"resolution":"720p"}"#;
    assert_eq!(
        normalize_volcengine_poll_body(native_volc.to_string()),
        native_volc
    );

    // 4. 扁平火山中转体同时返回 id + 非官方 task_id：剥离 task_id，且后续 force_json_task_id 可准确将 id 改写为系统任务 ID 且不误伤 URL
    let dual_id_volc = r#"{
        "content": {
            "last_frame_url": "https://ark.example.com/cgt-20261202111231-4encp.jpeg?sig=1",
            "video_url": "https://ark.example.com/cgt-20261202111231-4encp.mp4?sig=2"
        },
        "duration": 4,
        "id": "cgt-20261202111231-4encp",
        "model": "doubao-seedance-2-5-flash-261115-6-3",
        "status": "succeeded",
        "task_id": "cgt-20261202031221-hq1sq",
        "usage": { "completion_tokens": 38830, "total_tokens": 38830 }
    }"#;
    let mut norm_dual = normalize_volcengine_poll_body(dual_id_volc.to_string());
    let v_dual_raw: serde_json::Value = serde_json::from_str(&norm_dual).unwrap();
    assert!(v_dual_raw.get("task_id").is_none());
    assert_eq!(v_dual_raw["id"], "cgt-20261202111231-4encp");

    // 4a. 普通透传模式（系统 task_id 即上游 task_id）
    let mut norm_passthrough = norm_dual.clone();
    response_formatter::force_json_task_id(&mut norm_passthrough, "cgt-20261202031221-hq1sq");
    let v_pass: serde_json::Value = serde_json::from_str(&norm_passthrough).unwrap();
    assert!(v_pass.get("task_id").is_none());
    assert_eq!(v_pass["id"], "cgt-20261202031221-hq1sq");
    assert_eq!(
        v_pass["content"]["video_url"],
        "https://ark.example.com/cgt-20261202111231-4encp.mp4?sig=2"
    );

    // 4b. 快返/级联模式（系统自生成 task_id）
    response_formatter::force_json_task_id(&mut norm_dual, "cgt-20261202112000-sys01");
    let v_fast: serde_json::Value = serde_json::from_str(&norm_dual).unwrap();
    assert!(v_fast.get("task_id").is_none());
    assert_eq!(v_fast["id"], "cgt-20261202112000-sys01");
    assert_eq!(
        v_fast["content"]["last_frame_url"],
        "https://ark.example.com/cgt-20261202111231-4encp.jpeg?sig=1"
    );

    // 5. 扁平火山体含空占位 error（成功/运行中）落库前原位剥离；"error":null 与真实非空 error 完整保留
    let volc_empty_err = r#"{"content":{"video_url":"https://example.com/a.mp4"},"error":{"code":"","message":""},"id":"cgt-empty-1","status":"succeeded"}"#;
    assert_eq!(
        normalize_volcengine_poll_body(volc_empty_err.to_string()),
        r#"{"content":{"video_url":"https://example.com/a.mp4"},"id":"cgt-empty-1","status":"succeeded"}"#
    );
    let volc_running_null_err = r#"{"id":"cgt-empty-2","status":"running","error":null}"#;
    assert_eq!(
        normalize_volcengine_poll_body(volc_running_null_err.to_string()),
        volc_running_null_err
    );
    let volc_real_err = r#"{"id":"cgt-err-1","status":"succeeded","error":{"code":"ContentFilter","message":"blocked"}}"#;
    assert_eq!(
        normalize_volcengine_poll_body(volc_real_err.to_string()),
        volc_real_err
    );
}

#[test]
fn test_volcengine_tts_v3_route_voice_and_body_transform() {
    let cfg = json!({
        "target_type": "volcengine_tts_v3",
        "auth_type": "volcengine_tts",
        "path_rewrites": [
            { "old": "/v1/audio/speech", "new": "/api/v3/text-to-speech/${voice_id}/streaming" }
        ]
    });

    let native_path = "/api/v3/text-to-speech/multi_male_motivational-coach_v3_uranus_bigtts/streaming";
    assert_eq!(
        extract_volc_tts_v3_path_voice(native_path),
        Some("multi_male_motivational-coach_v3_uranus_bigtts")
    );
    assert_eq!(extract_volc_tts_v3_path_voice("/api/v3/text-to-speech//streaming"), None);
    assert_eq!(extract_volc_tts_v3_path_voice("/api/v3/text-to-speech/a/b/streaming"), None);

    // 原生动态占位符路径满分 3，OpenAI 兼容入口匹配 1
    assert_eq!(score_forward_config(&cfg, native_path, "/v1/audio/speech"), 3);
    assert_eq!(score_forward_config(&cfg, "/v1/audio/speech", "/v1/audio/speech"), 1);

    let parsed = parse_forward_config(&cfg, "/v1/audio/speech", native_path, "12960", None);
    assert_eq!(
        (parsed.target_type.as_str(), parsed.auth_type.as_str(), parsed.upstream_path.as_str()),
        ("volcengine_tts_v3", "volcengine_tts", "/api/v3/text-to-speech/${voice_id}/streaming")
    );

    // 音色归一化：拒绝 OpenAI 默认与 1.0/2.0 旧音色，保留 3.0 含连字符音色与自定义复刻音色
    assert_eq!(normalize_volc_tts_v3_voice(None), "multi_female_tuanzi_v3_uranus_bigtts");
    assert_eq!(normalize_volc_tts_v3_voice(Some("alloy")), "multi_female_tuanzi_v3_uranus_bigtts");
    assert_eq!(
        normalize_volc_tts_v3_voice(Some("zh_female_vv_uranus_bigtts")),
        "multi_female_tuanzi_v3_uranus_bigtts"
    );
    assert_eq!(
        normalize_volc_tts_v3_voice(Some("saturn_zh_female_cancan_tob")),
        "multi_female_tuanzi_v3_uranus_bigtts"
    );
    assert_eq!(
        normalize_volc_tts_v3_voice(Some("multi_male_motivational-coach_v3_uranus_bigtts")),
        "multi_male_motivational-coach_v3_uranus_bigtts"
    );
    assert_eq!(
        normalize_volc_tts_v3_voice(Some("multi_female_sichuandialectfemalevoicedb_3_uranus_bigtts")),
        "multi_female_sichuandialectfemalevoicedb_3_uranus_bigtts"
    );
    assert_eq!(normalize_volc_tts_v3_voice(Some("S_custom_clone_01")), "S_custom_clone_01");

    // OpenAI 兼容请求映射：wav 自动回落 mp3、instructions 字符串转数组、参数原样透传交官方上游校验
    let compat = json!({
        "model": "doubao-seed-tts-3.0",
        "input": "你好世界",
        "voice": "multi_female_tuanzi_v3_uranus_bigtts",
        "response_format": "wav",
        "sample_rate": 24000,
        "bit_rate": 160000,
        "speed": 1.2,
        "volume": 1.1,
        "pitch": 2,
        "instructions": "温柔自然",
        "dialect_boost": true,
        "language_code": "zh-CN-x-sichuan",
        "enable_subtitle": true
    });
    let fwd = vendors::build_volcengine_tts_v3_body("doubao-seed-tts-3.0", &compat);
    assert_eq!(fwd["text"], "你好世界");
    assert_eq!(fwd["model_id"], "doubao-seed-tts-3.0");
    assert_eq!(fwd["output_format"]["format"], "mp3");
    assert_eq!(fwd["output_format"]["sample_rate"], 24000);
    assert_eq!(fwd["output_format"]["bit_rate"], 160000);
    assert_eq!(fwd["voice_settings"]["speed"], 1.2);
    assert_eq!(fwd["voice_settings"]["volume"], 1.1);
    assert_eq!(fwd["voice_settings"]["pitch"], 2);
    assert_eq!(fwd["voice_settings"]["instructions"], json!(["温柔自然"]));
    assert_eq!(fwd["voice_settings"]["dialect_boost"], true);
    assert_eq!(fwd["language_code"], "zh-CN-x-sichuan");
    assert_eq!(fwd["enable_subtitle"], true);

    // ogg_opus 固定 48000Hz，pcm 省略 bit_rate
    let opus = vendors::build_volcengine_tts_v3_body(
        "doubao-seed-tts-3.0",
        &json!({ "input": "hi", "response_format": "ogg_opus", "sample_rate": 24000, "bit_rate": 160000 }),
    );
    assert_eq!(opus["output_format"]["sample_rate"], 48000);
    assert_eq!(opus["output_format"]["bit_rate"], 160000);
    let pcm = vendors::build_volcengine_tts_v3_body(
        "doubao-seed-tts-3.0",
        &json!({ "input": "hi", "response_format": "pcm", "bit_rate": 160000 }),
    );
    assert!(pcm["output_format"].get("bit_rate").is_none());

    // 原生 3.0 正文原样透传并覆写映射后的 model_id
    let native = vendors::build_volcengine_tts_v3_body(
        "doubao-seed-tts-3.0-mapped",
        &json!({ "text": "原生透传", "model_id": "alias", "enable_subtitle": true }),
    );
    assert_eq!(native["text"], "原生透传");
    assert_eq!(native["model_id"], "doubao-seed-tts-3.0-mapped");
    assert_eq!(native["enable_subtitle"], true);
}

#[tokio::test]
async fn test_tkeapi_transform_replaces_existing_model_id_only() {
    let fwd = make_forward("tkeapi", "/api/v3/text-to-speech/v/streaming", "bearer");
    let with_id = transform_request_body(
        &fwd,
        "doubao-seed-tts-3.0-upstream",
        &json!({ "text": "hello", "model_id": "alias" }),
        "音频",
        None,
        None,
    )
    .await;
    assert_eq!(with_id["model_id"], "doubao-seed-tts-3.0-upstream");

    let without_id = transform_request_body(
        &fwd,
        "doubao-seed-tts-3.0-upstream",
        &json!({ "text": "hello" }),
        "音频",
        None,
        None,
    )
    .await;
    assert!(without_id.get("model_id").is_none());
}

#[test]
fn test_volcengine_ark_audio_1_5_route_transform_and_task_detection() {
    let cfg = json!({
        "target_type": "volcengine_ark_audio",
        "auth_type": "bearer",
        "path_rewrites": [
            { "old": "/v1/audio/speech", "new": "/api/v3/contents/generations" },
            { "old": "/api/v3/contents/generations", "new": "/api/v3/contents/generations" }
        ]
    });
    assert_eq!(score_forward_config(&cfg, "/api/v3/contents/generations", "/v1/audio/speech"), 3);
    assert_eq!(score_forward_config(&cfg, "/v1/audio/speech", "/v1/audio/speech"), 1);

    let native = parse_forward_config(
        &cfg,
        "/v1/audio/speech",
        "/api/v3/contents/generations",
        "12951",
        None,
    );
    let compat = parse_forward_config(
        &cfg,
        "/v1/audio/speech",
        "/v1/audio/speech",
        "12951",
        None,
    );
    assert_eq!(
        (native.target_type.as_str(), native.auth_type.as_str(), native.upstream_path.as_str()),
        ("volcengine_ark_audio", "bearer", "/api/v3/contents/generations")
    );
    assert_eq!(compat.upstream_path, "/api/v3/contents/generations");
    assert_eq!(
        build_upstream_url(
            "https://ark.cn-beijing.volces.com",
            &native,
            "doubao-seed-audio-1-5-261128",
            "ark-key"
        ),
        "https://ark.cn-beijing.volces.com/api/v3/contents/generations"
    );

    // 1. 原生 content[] 请求整包透传，仅覆写映射后的 model
    let native_req = json!({
        "model": "alias-audio-1-5",
        "content": [
            { "type": "text", "text": "用 @音频1 配音" },
            { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
            { "type": "video_url", "video_url": { "url": "https://example.com/a.mp4" }, "role": "reference_video" }
        ],
        "output_format": "wav",
        "include": ["video_url", "subtitles.srt"]
    });
    let native_fwd = vendors::volcengine_ark_audio_body("doubao-seed-audio-1-5-261128", &native_req);
    assert_eq!(native_fwd["model"], "doubao-seed-audio-1-5-261128");
    assert_eq!(native_fwd["include"], json!(["video_url", "subtitles.srt"]));
    assert_eq!(
        vendors::detect_volc_ark_audio_task(&native_fwd),
        "ref_video"
    );

    // 2. OpenAI 兼容入口：自动补 speaker://、支持 audio_urls / sample_rate / speech_rate / watermark
    let compat_req = json!({
        "model": "doubao-seed-audio-1-5-261128",
        "input": "测试 @音频1 语音",
        "voice": "zh_female_vv_uranus_bigtts",
        "audio_urls": ["https://example.com/ref.wav"],
        "response_format": "mp3",
        "sample_rate": 44100,
        "speech_rate": 10,
        "watermark": true
    });
    let compat_fwd = vendors::volcengine_ark_audio_body("doubao-seed-audio-1-5-261128", &compat_req);
    assert_eq!(compat_fwd["output_format"], "mp3");
    assert_eq!(compat_fwd["audio_config"]["sample_rate"], 44100);
    assert_eq!(compat_fwd["audio_config"]["speech_rate"], 10);
    assert_eq!(compat_fwd["watermark"], true);
    assert_eq!(compat_fwd["content"][0], json!({ "type": "text", "text": "测试 @音频1 语音" }));
    assert_eq!(
        compat_fwd["content"][1]["audio_url"]["url"],
        "speaker://zh_female_vv_uranus_bigtts"
    );
    assert_eq!(compat_fwd["content"][1]["role"], "reference_audio");
    assert_eq!(
        compat_fwd["content"][2]["audio_url"]["url"],
        "https://example.com/ref.wav"
    );
    assert_eq!(vendors::detect_volc_ark_audio_task(&compat_fwd), "ref_no_video");

    // 3. 原生音频分轨与视频翻配：整包透传并精准识别任务类型
    let sep_fwd = vendors::volcengine_ark_audio_body(
        "doubao-seed-audio-1-5-261128",
        &json!({
            "model": "alias",
            "content": [
                { "type": "text", "text": "人声一轨，配乐一轨" },
                { "type": "audio_url", "audio_url": { "url": "https://example.com/mix.mp3" }, "role": "separate_audio" }
            ]
        }),
    );
    assert_eq!(sep_fwd["model"], "doubao-seed-audio-1-5-261128");
    assert_eq!(vendors::detect_volc_ark_audio_task(&sep_fwd), "separate");

    let dub_fwd = vendors::volcengine_ark_audio_body(
        "doubao-seed-audio-1-5-261128",
        &json!({
            "model": "alias",
            "content": [{ "type": "video_url", "video_url": { "url": "https://example.com/en.mp4" }, "role": "dubbing_video" }],
            "dubbing_config": { "target_language": "zh" }
        }),
    );
    assert_eq!(vendors::detect_volc_ark_audio_task(&dub_fwd), "dubbing");

    // 4. TKEAPI 模型源兼容直通（无 content[]）按平铺字段识别任务类型
    let tke_text = json!({ "model": "doubao-seed-audio-1-5-261128", "input": "纯文生音频" });
    assert_eq!(vendors::detect_volc_ark_audio_task(&tke_text), "text");
    let tke_vid = json!({ "model": "doubao-seed-audio-1-5-261128", "input": "配音", "video_url": "https://example.com/v.mp4" });
    assert_eq!(vendors::detect_volc_ark_audio_task(&tke_vid), "ref_video");
}

#[test]
fn test_magi_dynamic_path_routing_dmc_and_official() {
    const ARK: &str = "/compatible/ark/api/v3/contents/generations/tasks";
    for (rule, body, raw, expect) in [
        // 1. DMC（/miga 前缀）模式：按载荷自动区分原生 /miga/v2/generations 与 Ark /miga/compatible/ark/...
        ("/miga/v2/generations", json!({ "model": "magi-2", "prompt": "纯文生" }), "/v1/video/generations", "/miga/v2/generations"),
        ("/miga/v2/generations", json!({ "model": "magi-2", "prompt": "单图首帧", "images": ["https://example.com/a.png"] }), "/v1/video/generations", "/miga/compatible/ark/api/v3/contents/generations/tasks"),
        ("/miga/v2/generations", json!({ "model": "magi-2", "prompt": "首尾帧", "images": [{ "url": "https://example.com/first.png", "role": "first_frame" }, { "url": "https://example.com/last.png", "role": "last_frame" }] }), "/v1/video/generations", "/miga/compatible/ark/api/v3/contents/generations/tasks"),
        // OpenAI 传入 2 张纯 URL（无 role）默认按多图参考走原生端点
        ("/miga/v2/generations", json!({ "model": "magi-2", "prompt": "多图参考", "images": ["https://example.com/1.png", "https://example.com/2.png"] }), "/v1/video/generations", "/miga/v2/generations"),
        // 客户端走 Ark 官方路由但携带参考视频/reference_image，DMC 上游自动改道 /miga/v2/generations
        ("/miga/compatible/ark/api/v3/contents/generations/tasks", json!({ "model": "magi-2", "content": [{ "type": "text", "text": "带参考视频" }, { "type": "video_url", "video_url": { "url": "https://example.com/ref.mp4" } }] }), ARK, "/miga/v2/generations"),
        // 2. Sand.ai 官直连（无 /miga 前缀）：Ark 路由全模态直达官方 Ark 端点，原生路由直达 /v2/generations
        (ARK, json!({ "model": "magi-2", "content": [{ "type": "text", "text": "官方 Ark 多参直通" }, { "type": "video_url", "video_url": { "url": "https://example.com/ref.mp4" } }] }), ARK, ARK),
        ("/v2/generations", json!({ "model": "magi-2", "parts": [{ "type": "text", "text": "原生直通" }] }), "/v2/generations", "/v2/generations"),
    ] {
        let mut f = make_forward("magi_video", rule, "bearer");
        resolve_magi_dynamic_path(&mut f, &body, raw);
        assert_eq!(f.upstream_path, expect, "rule={rule} raw={raw}");
    }

    // 3. 以转发规则 path_rewrites 为主（官方规则 / 数眼第三方规则 / 自定义单原生规则）
    let official_cfg = json!({
        "target_type": "magi_video",
        "path_rewrites": [
            { "old": "/v1/video/generations", "new": "/v2/generations" },
            ARK
        ],
        "auth_type": "bearer"
    });
    let shuyan_cfg = json!({
        "target_type": "magi_video",
        "path_accept": ["/v2/generations"],
        "path_rewrites": [
            { "old": "/v1/video/generations", "new": "/magi/v2/generations" },
            { "old": ARK, "new": "/api/v3/contents/generations/tasks" }
        ],
        "auth_type": "bearer"
    });
    let native_only_cfg = json!({
        "target_type": "magi_video",
        "path_rewrites": [
            { "old": "/v1/video/generations", "new": "/v2/generations" }
        ],
        "auth_type": "bearer"
    });

    let t2v_body = json!({ "model": "magi-2", "prompt": "纯文生" });
    let first_frame_body = json!({ "model": "magi-2", "prompt": "单图首帧", "images": ["https://example.com/a.png"] });
    let fl_body = json!({
        "model": "magi-2",
        "prompt": "首尾帧",
        "images": [
            { "url": "https://example.com/first.png", "role": "first_frame" },
            { "url": "https://example.com/last.png", "role": "last_frame" }
        ]
    });
    let multi_img_body = json!({ "model": "magi-2", "prompt": "多图参考", "images": ["https://example.com/1.png", "https://example.com/2.png"] });

    for (label, cfg, entry, raw, body, expect) in [
        ("official-oai-t2v", &official_cfg, "/v1/video/generations", "/v1/video/generations", &t2v_body, "/v2/generations"),
        ("official-oai-ff", &official_cfg, "/v1/video/generations", "/v1/video/generations", &first_frame_body, ARK),
        ("official-oai-fl", &official_cfg, "/v1/video/generations", "/v1/video/generations", &fl_body, ARK),
        ("official-native", &official_cfg, "/v2/generations", "/v2/generations", &t2v_body, "/v2/generations"),
        ("official-ark-t2v", &official_cfg, ARK, ARK, &t2v_body, ARK),
        ("shuyan-oai-t2v", &shuyan_cfg, "/v1/video/generations", "/v1/video/generations", &t2v_body, "/magi/v2/generations"),
        ("shuyan-oai-multi", &shuyan_cfg, "/v1/video/generations", "/v1/video/generations", &multi_img_body, "/magi/v2/generations"),
        ("shuyan-oai-ff", &shuyan_cfg, "/v1/video/generations", "/v1/video/generations", &first_frame_body, "/api/v3/contents/generations/tasks"),
        ("shuyan-oai-fl", &shuyan_cfg, "/v1/video/generations", "/v1/video/generations", &fl_body, "/api/v3/contents/generations/tasks"),
        ("shuyan-videos-ff", &shuyan_cfg, "/v1/video/generations", "/v1/videos", &first_frame_body, "/api/v3/contents/generations/tasks"),
        ("shuyan-native", &shuyan_cfg, "/v2/generations", "/v2/generations", &t2v_body, "/magi/v2/generations"),
        ("shuyan-ark-t2v", &shuyan_cfg, ARK, ARK, &t2v_body, "/api/v3/contents/generations/tasks"),
        ("shuyan-apiv3-t2v", &shuyan_cfg, "/api/v3/contents/generations/tasks", "/api/v3/contents/generations/tasks", &t2v_body, "/api/v3/contents/generations/tasks"),
        ("native-only-ff", &native_only_cfg, "/v1/video/generations", "/v1/video/generations", &first_frame_body, "/v2/generations"),
    ] {
        let mut f = parse_forward_config(cfg, "/v1/video/generations", entry, "e", None);
        resolve_magi_dynamic_path(&mut f, body, raw);
        assert_eq!(f.upstream_path, expect, "case={label} entry={entry} raw={raw}");
    }
}

#[test]
fn test_magi_video_body_transform() {
    // 1. 原生 parts[] 直通并剥离禁传 watermark，仅替换模型名
    let native_in = json!({
        "model": "alias-magi",
        "parts": [
            { "type": "text", "text": "雨夜街头" },
            { "type": "reference_image", "image": { "url": "https://example.com/ref.png" } }
        ],
        "duration": 10,
        "aspectRatio": "16:9",
        "generateAudio": true,
        "watermark": false
    });
    let native_out = vendors::build_magi_video_body("magi-2", &native_in, "/miga/v2/generations");
    assert_eq!(native_out["model"], "magi-2");
    assert_eq!(native_out["duration"], 10);
    assert!(native_out.get("watermark").is_none());
    assert_eq!(native_out["parts"].as_array().unwrap().len(), 2);

    // 2. OpenAI 扁平多参转原生 parts[]，缺省补 duration=5 / aspectRatio="16:9"，过滤 watermark
    let oai_omni = json!({
        "model": "magi-2",
        "prompt": "多模态参考",
        "images": ["https://example.com/i1.png", "https://example.com/i2.png"],
        "videos": ["https://example.com/v1.mp4"],
        "audios": ["https://example.com/a1.mp3"],
        "generate_audio": false,
        "enhance_prompt": true,
        "safety_identifier": "user_hash_1",
        "watermark": false
    });
    let oai_omni_out =
        vendors::build_magi_video_body("magi-2", &oai_omni, "/miga/v2/generations");
    assert_eq!(oai_omni_out["duration"], 5);
    assert_eq!(oai_omni_out["aspectRatio"], "16:9");
    assert_eq!(oai_omni_out["generateAudio"], false);
    assert_eq!(oai_omni_out["enhancePrompt"], true);
    assert_eq!(oai_omni_out["safetyIdentifier"], "user_hash_1");
    assert!(oai_omni_out.get("watermark").is_none());
    assert_eq!(oai_omni_out["parts"].as_array().unwrap().len(), 5);
    assert_eq!(oai_omni_out["parts"][0]["type"], "text");
    assert_eq!(oai_omni_out["parts"][1]["type"], "reference_image");
    assert_eq!(oai_omni_out["parts"][3]["type"], "reference_video");
    assert_eq!(oai_omni_out["parts"][4]["type"], "reference_audio");

    // 3. Ark content[] 单图无 role 自动补 first_frame，且白名单剔除 watermark/frames/draft 等禁传键
    let ark_in = json!({
        "model": "alias",
        "content": [
            { "type": "text", "text": "单图首帧" },
            { "type": "image_url", "image_url": { "url": "https://example.com/f.png" } }
        ],
        "duration": 8,
        "ratio": "9:16",
        "safetyIdentifier": "user_hash_ark",
        "watermark": false,
        "frames": 120,
        "draft": true,
        "execution_expires_after": 3600
    });
    let ark_out = vendors::build_magi_video_body(
        "magi-2",
        &ark_in,
        "/miga/compatible/ark/api/v3/contents/generations/tasks",
    );
    assert_eq!(ark_out["model"], "magi-2");
    assert_eq!(ark_out["duration"], 8);
    assert_eq!(ark_out["ratio"], "9:16");
    assert_eq!(ark_out["content"][1]["role"], "first_frame");
    assert_eq!(ark_out["safety_identifier"], "user_hash_ark");
    assert!(ark_out.get("watermark").is_none());
    assert!(ark_out.get("frames").is_none());
    assert!(ark_out.get("draft").is_none());
    assert!(ark_out.get("execution_expires_after").is_none());

    // 4. OpenAI images[{role: first_frame / last_frame}] 转 Ark content[]
    let oai_fl = json!({
        "model": "magi-2",
        "prompt": "首尾帧过渡",
        "images": [
            { "url": "https://example.com/start.png", "role": "first_frame" },
            { "url": "https://example.com/end.png", "role": "last_frame" }
        ],
        "duration": 6
    });
    let oai_fl_out = vendors::build_magi_video_body(
        "magi-2",
        &oai_fl,
        "/miga/compatible/ark/api/v3/contents/generations/tasks",
    );
    assert_eq!(oai_fl_out["content"].as_array().unwrap().len(), 3);
    assert_eq!(oai_fl_out["content"][1]["role"], "first_frame");
    assert_eq!(oai_fl_out["content"][2]["role"], "last_frame");

    // 4b. 原生入口传 images[{role: first_frame / last_frame}] 及空串回退键时两张图均保留且 ratio 不被空串遮蔽
    let native_fl = json!({
        "prompt": "原生双图",
        "images": [
            { "url": "https://example.com/start.png", "role": "first_frame" },
            { "url": "https://example.com/end.png", "role": "last_frame" }
        ],
        "aspectRatio": "",
        "ratio": "9:16"
    });
    let native_fl_out =
        vendors::build_magi_video_body("magi-2", &native_fl, "/miga/v2/generations");
    assert_eq!(native_fl_out["aspectRatio"], "9:16");
    assert_eq!(native_fl_out["parts"].as_array().unwrap().len(), 3);
    assert_eq!(vendors::build_magi_video_body("magi-2", &json!({"prompt": "hi", "duration": "8"}), "/miga/v2/generations")["duration"], json!(8));

    // 6b. 独立 token103_magi：Sand.ai 原生 parts[] 转 103Token Ark content[]，默认 1080p 且保留 watermark；
    //     客户端走 /v2/generations 查询 token103_magi 时自动将火山格式转为原生 output.videoUrl
    let t103_magi_in = json!({
        "parts": [
            { "type": "text", "text": "海浪推镜" },
            { "type": "reference_image", "image": { "url": "https://example.com/r.png" } },
            { "type": "reference_video", "video": { "url": "https://example.com/r.mp4" } }
        ],
        "aspectRatio": "21:9",
        "generateAudio": true,
        "safetyIdentifier": "user_hash_103",
        "watermark": false
    });
    let t103_magi_out = vendors::build_token103_magi_body("magi-2", &t103_magi_in);
    assert_eq!(t103_magi_out["model"], "magi-2");
    assert_eq!(t103_magi_out["resolution"], "1080p");
    assert_eq!(t103_magi_out["ratio"], "21:9");
    assert_eq!(t103_magi_out["generate_audio"], true);
    assert_eq!(t103_magi_out["safety_identifier"], "user_hash_103");
    assert_eq!(t103_magi_out["watermark"], false);
    assert!(t103_magi_out.get("execution_expires_after").is_none());
    assert_eq!(t103_magi_out["content"].as_array().unwrap().len(), 3);
    assert_eq!(t103_magi_out["content"][1]["role"], "reference_image");
    assert_eq!(t103_magi_out["content"][2]["role"], "reference_video");
}

#[tokio::test]
async fn test_magi_enrich_video_poll_artifact_direct_url() {
    use axum::{http::HeaderMap, routing::get, Json, Router};

    let app = Router::new()
        .route(
            "/v1/tasks/ok_native/artifacts",
            get(|headers: HeaderMap| async move {
                assert_eq!(
                    headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok()),
                    Some("Bearer sk-upstream")
                );
                Json(json!({
                    "artifacts": [
                        { "key": "cover", "content_url": "https://cdn.example.com/cover.jpg" },
                        { "key": "video", "content_url": "https://cdn.example.com/signed_native.mp4?sig=1" }
                    ]
                }))
            }),
        )
        .route(
            "/v1/tasks/ok_ark/artifacts",
            get(|| async {
                Json(json!({
                    "artifacts": [
                        { "key": "video", "content_url": "https://cdn.example.com/signed_ark.mp4?sig=2" }
                    ]
                }))
            }),
        )
        .route(
            "/v1/tasks/err_500/artifacts",
            get(|| async { (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "upstream boom") }),
        )
        .route(
            "/v1/tasks/err_404/artifacts",
            get(|| async { (axum::http::StatusCode::NOT_FOUND, "not ready") }),
        )
        .route(
            "/v1/tasks/empty_art/artifacts",
            get(|| async { Json(json!({ "artifacts": [] })) }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let auth = vec![("Authorization".to_string(), "Bearer sk-upstream".to_string())];

    // 1. 原生响应相对路径：自动换取 key=="video" 的免鉴权直链并回填 output.videoUrl
    let native_poll_url = format!("http://{addr}/miga/v2/generations/ok_native");
    let native_body = json!({
        "id": "ok_native",
        "status": "succeeded",
        "output": { "videoUrl": "/v1/tasks/ok_native/artifacts/video/content" }
    })
    .to_string();
    let (_, enriched_native) =
        vendors::magi_enrich_video_poll(&client, auth.clone(), &native_poll_url, native_body)
            .await
            .unwrap();
    let v_native: Value = serde_json::from_str(&enriched_native).unwrap();
    assert_eq!(
        v_native["output"]["videoUrl"],
        "https://cdn.example.com/signed_native.mp4?sig=1"
    );

    // 2. Ark 响应相对路径：自动换取直链并回填 content.video_url
    let ark_poll_url =
        format!("http://{addr}/miga/compatible/ark/api/v3/contents/generations/tasks/ok_ark");
    let ark_body = json!({
        "id": "ok_ark",
        "status": "succeeded",
        "content": { "video_url": "/v1/tasks/ok_ark/artifacts/video/content" }
    })
    .to_string();
    let (_, enriched_ark) =
        vendors::magi_enrich_video_poll(&client, auth.clone(), &ark_poll_url, ark_body)
            .await
            .unwrap();
    let v_ark: Value = serde_json::from_str(&enriched_ark).unwrap();
    assert_eq!(
        v_ark["content"]["video_url"],
        "https://cdn.example.com/signed_ark.mp4?sig=2"
    );

    // 2a. 换链后保留原始 JSON 键顺序，不被字母重排
    let ordered_native = r#"{"id":"ok_native","status":"succeeded","output":{"videoUrl":"/v1/tasks/ok_native/artifacts/video/content","urlExpiresAt":null},"error":null,"createdAt":"2026-12-18T00:00:00.000Z"}"#.to_string();
    let (_, enriched_ordered) =
        vendors::magi_enrich_video_poll(&client, auth.clone(), &native_poll_url, ordered_native)
            .await
            .unwrap();
    assert!(enriched_ordered.contains("https://cdn.example.com/signed_native.mp4?sig=1"));
    let order_idx: Vec<usize> = [
        "\"id\":",
        "\"status\":",
        "\"output\":",
        "\"error\":",
        "\"createdAt\":",
    ]
    .iter()
    .map(|k| enriched_ordered.find(k).unwrap())
    .collect();
    assert!(order_idx.windows(2).all(|w| w[0] < w[1]));

    // 3. 官直连已是 https:// 直链：原样放行不额外请求
    let direct_body = json!({
        "id": "direct_1",
        "status": "succeeded",
        "output": { "videoUrl": "https://cdn.sand.ai/direct.mp4" }
    })
    .to_string();
    let (_, pass_body) =
        vendors::magi_enrich_video_poll(&client, auth.clone(), &native_poll_url, direct_body.clone())
            .await
            .unwrap();
    assert_eq!(pass_body, direct_body);

    // 4. 拒绝跨域名 //evil.example/... 防鉴权头泄露
    let evil_body = json!({
        "id": "evil_1",
        "status": "succeeded",
        "output": { "videoUrl": "//evil.example/v1/tasks/evil_1/artifacts/video/content" }
    })
    .to_string();
    let err_evil =
        vendors::magi_enrich_video_poll(&client, auth.clone(), &native_poll_url, evil_body)
            .await
            .unwrap_err();
    assert_eq!(err_evil.http_status, Some(502));

    // 5. artifacts 返回 500 / 404 / 空列表：均返回可重试 5xx Err，严禁提前落库或误退费
    for (tid, expect_status) in [("err_500", 500), ("err_404", 502), ("empty_art", 502)] {
        let poll_u = format!("http://{addr}/miga/v2/generations/{tid}");
        let b = json!({
            "id": tid,
            "status": "succeeded",
            "output": { "videoUrl": format!("/v1/tasks/{tid}/artifacts/video/content") }
        })
        .to_string();
        let err = vendors::magi_enrich_video_poll(&client, auth.clone(), &poll_u, b)
            .await
            .unwrap_err();
        assert_eq!(err.http_status, Some(expect_status));
    }

    server.abort();
}

#[test]
fn test_happywan_bailian_domain_and_video_body_transform() {
    // 1. 专属业务空间 *.maas.aliyuncs.com 域名识别与 /compatible-mode 后缀剥离
    assert!(is_dashscope_base_url("https://ws-12345.cn-beijing.maas.aliyuncs.com"));
    assert!(is_dashscope_base_url("https://dashscope.aliyuncs.com"));
    assert_eq!(
        normalize_dashscope_base_url(
            "https://ws-12345.cn-beijing.maas.aliyuncs.com/compatible-mode/v1",
            "/api/v1/tasks/task-1"
        ),
        "https://ws-12345.cn-beijing.maas.aliyuncs.com"
    );
    let inferred = infer_forward_from_base_url(
        "https://ws-12345.cn-beijing.maas.aliyuncs.com",
        "视频",
        None,
    );
    assert_eq!(inferred.target_type, "dashscope");
    assert_eq!(
        inferred.upstream_path,
        "/api/v1/services/aigc/video-generation/video-synthesis"
    );
    assert_eq!(inferred.poll_path.as_deref(), Some("/api/v1/tasks/${task_id}"));

    // 2. OpenAI 兼容 → HappyWan 官方格式：1 图 + 参考视频时图片自动归入 reference_image，不触发 first_frame 互斥；不写 input.audio_url
    let compat_ref = json!({
        "model": "happywan-prime",
        "prompt": "图1拿着音频1与视频1互动",
        "images": ["https://example.com/1.png"],
        "videos": ["https://example.com/v1.mp4"],
        "audio_url": "https://example.com/a1.mp3",
        "reference_task_type": "reference",
        "resolution": "1080p",
        "ratio": "16:9",
        "duration": 10,
        "return_last_frame": true,
        "output_format": "mov",
        "generate_audio": true
    });
    let out_ref = vendors::build_dashscope_video_body("happywan-prime", &compat_ref);
    assert_eq!(out_ref["model"], "happywan-prime");
    assert!(out_ref["input"].get("audio_url").is_none());
    let media = out_ref["input"]["media"].as_array().unwrap();
    assert_eq!(media[0]["type"], "reference_image");
    assert_eq!(media[1]["type"], "reference_video");
    assert_eq!(media[2]["type"], "reference_audio");
    assert_eq!(out_ref["parameters"]["reference_task_type"], "reference");
    assert_eq!(out_ref["parameters"]["resolution"], "1080P");
    assert_eq!(out_ref["parameters"]["return_last_frame"], true);
    assert_eq!(out_ref["parameters"]["output_format"], "mov");
    assert_eq!(out_ref["parameters"]["audio"], true);

    // 3. edit 模式不强塞旧版默认 duration=5 / resolution=720P，交由上游原生默认值处理
    let compat_edit = json!({
        "model": "happywan",
        "prompt": "转换为黏土风格",
        "videos": ["https://example.com/v.mp4"],
        "reference_task_type": "edit"
    });
    let out_edit = vendors::build_dashscope_video_body("happywan", &compat_edit);
    assert_eq!(out_edit["parameters"]["reference_task_type"], "edit");
    assert!(out_edit["parameters"].get("duration").is_none());
    assert!(out_edit["parameters"].get("resolution").is_none());

    // 4. 原生 input 请求体直通仅替换 model
    let native_req = json!({
        "model": "happywan",
        "input": {
            "prompt": "原生请求",
            "media": [{ "type": "first_frame", "url": "https://example.com/f.png" }]
        },
        "parameters": { "duration": -1 }
    });
    let out_native = vendors::build_dashscope_video_body("happywan-prime", &native_req);
    assert_eq!(out_native["model"], "happywan-prime");
    assert_eq!(out_native["input"], native_req["input"]);
    assert_eq!(out_native["parameters"], native_req["parameters"]);

    // 5. 兼容 HappyHorse（video role / r2v 单图参考 / i2v 首帧）与 Wan 3.0（files / links）
    let hh_edit = vendors::build_dashscope_video_body(
        "happyhorse-1.0-video-edit",
        &json!({
            "model": "happyhorse-1.0-video-edit",
            "prompt": "替换角色服饰",
            "images": ["https://example.com/ref.png"],
            "videos": ["https://example.com/src.mp4"]
        }),
    );
    let hh_edit_media = hh_edit["input"]["media"].as_array().unwrap();
    assert_eq!(hh_edit_media[0]["type"], "reference_image");
    assert_eq!(hh_edit_media[1]["type"], "video");

    let hh_r2v = vendors::build_dashscope_video_body(
        "happyhorse-1.0-r2v",
        &json!({
            "model": "happyhorse-1.0-r2v",
            "prompt": "参考主角生成动画",
            "images": ["https://example.com/role.png"]
        }),
    );
    assert_eq!(hh_r2v["input"]["media"][0]["type"], "reference_image");

    let hh_i2v = vendors::build_dashscope_video_body(
        "happyhorse-1.0-i2v",
        &json!({
            "model": "happyhorse-1.0-i2v",
            "prompt": "首帧动起来",
            "images": ["https://example.com/first.png"]
        }),
    );
    assert_eq!(hh_i2v["input"]["media"][0]["type"], "first_frame");

    let wan3_body = vendors::build_dashscope_video_body(
        "wan3.0-video",
        &json!({
            "model": "wan3.0-video",
            "prompt": "根据资料与参考图生成视频",
            "images": ["https://example.com/role.png"],
            "files": ["https://example.com/doc.pdf"],
            "links": ["https://example.com/page"]
        }),
    );
    let wan3_media = wan3_body["input"]["media"].as_array().unwrap();
    assert_eq!(wan3_media[0]["type"], "reference_image");
    assert_eq!(wan3_media[1]["type"], "file");
    assert_eq!(wan3_media[2]["type"], "link");
}

#[test]
fn test_compact_forward_presets_routes_and_macro_accept() {
    use crate::api::forward_rules_presets::SYSTEM_FORWARD_PRESETS;

    // 1. path_exact_or_macro_eq：命中 ${model}/${voice_id}，阻断空占位段与伪后缀
    assert!(path_exact_or_macro_eq("/text-to-video/kling-v4", "/text-to-video/${model}"));
    assert!(path_exact_or_macro_eq("/api/v3/text-to-speech/s1/streaming", "/api/v3/text-to-speech/${voice_id}/streaming"));
    assert!(!path_exact_or_macro_eq("/text-to-video/", "/text-to-video/${model}"));
    assert!(!path_exact_or_macro_eq("/foo/v1/videos", "/v1/videos"));

    // 2. 字符串简写与 path_passthrough 协议区分
    let find_sys = |n: &str| SYSTEM_FORWARD_PRESETS.iter().find(|p| p.name == n).unwrap();
    let parse_sys = |n: &str, ep: &str, req: &str| {
        let v: Value = serde_json::from_str(find_sys(n).config_json).unwrap();
        (score_forward_config(&v, req, ep), parse_forward_config(&v, ep, req, "e", None))
    };

    let (s_oai, r_oai) = parse_sys("OpenAI 兼容原生通道 (聊天)", "/v1/chat/completions", "/v1/responses");
    assert_eq!((s_oai, r_oai.target_type.as_str(), r_oai.upstream_path.as_str()), (3, "openai", "/v1/responses"));

    let (s_gem_pt, r_gem_pt) = parse_sys("Google Gemini 双协议直通 (OpenAI+原生 / Bearer)", "/v1/chat/completions", "/v1/chat/completions");
    assert_eq!((s_gem_pt, r_gem_pt.target_type.as_str(), r_gem_pt.auth_type.as_str()), (3, "openai", "bearer"));
    let (s_gem_nat, r_gem_nat) = parse_sys("Google Gemini 双协议直通 (OpenAI+原生 / Bearer)", "/v1/chat/completions", "/v1beta/models/g4:generateContent");
    assert_eq!((s_gem_nat, r_gem_nat.target_type.as_str(), r_gem_nat.upstream_path.as_str()), (3, "gemini", "/v1beta/models/${model}:generateContent"));

    // 3. 重点系统预设去重后全路由解析核验
    let cases: &[(&str, &str, &str, u8, &str, &str)] = &[
        ("Google Gemini 格式转换 (聊天)", "/v1/chat/completions", "/v1/responses", 3, "gemini", "/v1beta/models/${model}:generateContent"),
        ("Google Gemini 格式转换 (聊天)", "/v1/chat/completions", "/v1beta/models/g4:streamGenerateContent", 3, "gemini", "/v1beta/models/${model}:streamGenerateContent"),
        ("火山豆包 语音合成 2.0", "/v1/audio/speech", "/api/v3/tts/unidirectional", 3, "volcengine_tts", "/api/v3/tts/unidirectional"),
        ("可灵官方视频", "/v1/video/generations", "/omni-video/kling-v4", 3, "kling_video", "/omni-video/${model}"),
        ("可灵官方视频", "/v1/video/generations", "/draft-to-video/kling-4.5-preview", 3, "kling_video", "/draft-to-video/${model}"),
        ("MiniMax 聊天", "/v1/chat/completions", "/anthropic/v1/messages", 3, "openai", "/anthropic/v1/messages"),
        ("Vidu 官方旗舰视频生成", "/v1/video/generations", "/ent/v2/start-end2video", 3, "vidu", "/ent/v2/start-end2video"),
    ];
    for &(name, ep, req, exp_score, exp_tt, exp_up) in cases {
        let (score, fwd) = parse_sys(name, ep, req);
        assert_eq!(score, exp_score, "score mismatch: {name} on {req}");
        if exp_score > 0 {
            assert_eq!((fwd.target_type.as_str(), fwd.upstream_path.as_str()), (exp_tt, exp_up), "resolved mismatch: {name} on {req}");
        }
    }

    // 3b. 商业版私有预设去重后全路由解析核验
    #[cfg(feature = "commercial_plugins")]
    {
        use crate::api::plugins::commercial_preset_models::COMMERCIAL_FORWARD_PRESETS;
        let find_cp = |n: &str| COMMERCIAL_FORWARD_PRESETS.iter().find(|p| p.name == n).unwrap();
        let parse_cp = |n: &str, ep: &str, req: &str| {
            let v: Value = serde_json::from_str(find_cp(n).config_json).unwrap();
            (score_forward_config(&v, req, ep), parse_forward_config(&v, ep, req, "e", None))
        };
        let cp_cases: &[(&str, &str, &str, u8, &str, &str)] = &[
            ("DetailX 视频超清修复", "/v1/video/generations", "/v1/video/generations", 1, "arklin_video_sr", "/v1/generate"),
            ("DetailX 视频超清修复", "/v1/video/generations", "/v1/videos", 3, "arklin_video_sr", "/v1/generate"),
            ("DetailX 视频超清修复", "/v1/video/generations", "/v1/generate", 3, "arklin_video_sr", "/v1/generate"),
            ("DetailX 视频超清修复", "/v1/video/generations", "/v1/unknown", 0, "", ""),
        ];
        for &(name, ep, req, exp_score, exp_tt, exp_up) in cp_cases {
            let (score, fwd) = parse_cp(name, ep, req);
            assert_eq!(score, exp_score, "score mismatch: {name} on {req}");
            if exp_score > 0 {
                assert_eq!((fwd.target_type.as_str(), fwd.upstream_path.as_str()), (exp_tt, exp_up), "resolved mismatch: {name} on {req}");
            }
        }
    }

    // 4. 第三方插件预设去重后核验
    #[cfg(feature = "plugin_third_party_forward_rules")]
    {
        use crate::api::plugins::third_party_forward_rules::THIRD_PARTY_FORWARD_PRESETS;
        let tp_cases: &[(&str, &str, u8, &str, &str)] = &[
            ("103Token 视频生成", "/text-to-video/kling-v4", 3, "token103_video", "/v1/wand/kling/text-to-video"),
            ("103Token 视频生成", "/omni-video/kling-v4", 3, "token103_video", "/v1/wand/kling/omni-video"),
            ("103Token MAGI-2 视频生成", "/v2/generations", 3, "token103_magi", "/v1/videos"),
            ("103Token 阿里百炼视频生成", "/v1/video/generations", 1, "token103_dashscope", "/v1/videos"),
            ("103Token 阿里百炼视频生成", "/api/v1/services/aigc/video-generation/video-synthesis", 3, "token103_dashscope", "/v1/videos"),
            ("103Token 阿里百炼视频生成", "/v1/unknown", 0, "", ""),
            ("腾讯云 EdgeOne MiniMax 视频生成", "/v2/video_generation", 3, "minimax_video", "/minimax/v2/video_generation/tpl-3"),
            ("腾讯云 VOD 可灵视频生成", "/image-to-video/kling-v4", 3, "tencent_vod_video", "/"),
            ("腾讯云 VOD 可灵视频生成", "/v1/unknown", 0, "", ""),
            ("Ark V3 兼容视频生成", "/v1/video/generations", 1, "volcengine_no_expires", "/api/v3/contents/generations/tasks"),
            ("Ark V3 兼容视频生成", "/api/v3/contents/generations/tasks", 3, "volcengine_no_expires", "/api/v3/contents/generations/tasks"),
            ("LoopToken Seedance 视频生成", "/v1/video/generations", 1, "volcengine", "/v1/videos/generations"),
            ("LoopToken Seedance 视频生成", "/api/v3/contents/generations/tasks", 3, "volcengine", "/v1/videos/generations"),
            ("LoopToken Seedance 视频生成", "/v1/unknown", 0, "", ""),
            ("数眼 MAGI-2 视频生成", "/v1/video/generations", 1, "magi_video", "/magi/v2/generations"),
            ("数眼 MAGI-2 视频生成", "/v2/generations", 3, "magi_video", "/magi/v2/generations"),
            ("数眼 MAGI-2 视频生成", "/compatible/ark/api/v3/contents/generations/tasks", 3, "magi_video", "/api/v3/contents/generations/tasks"),
            ("数眼 MAGI-2 视频生成", "/api/v3/contents/generations/tasks", 3, "magi_video", "/api/v3/contents/generations/tasks"),
            ("数眼 MAGI-2 视频生成", "/v1/unknown", 0, "", ""),
            ("LoopToken 可灵 4.5 视频生成", "/v1/video/generations", 1, "looptoken_kling", "/v1/videos/generations"),
            ("LoopToken 可灵 4.5 视频生成", "/text-to-video/kling-4.5", 3, "looptoken_kling", "/v1/videos/generations"),
            ("LoopToken 可灵 4.5 视频生成", "/image-to-video/kling-4.5", 3, "looptoken_kling", "/v1/videos/generations"),
            ("LoopToken 可灵 4.5 视频生成", "/omni-video/kling-4.5", 3, "looptoken_kling", "/v1/videos/generations"),
            ("LoopToken 可灵 4.5 视频生成", "/draft-to-video/kling-4.5", 3, "looptoken_kling", "/v1/videos/generations"),
            ("LoopToken 可灵 4.5 视频生成", "/v1/unknown", 0, "", ""),
            ("LoopToken PixVerse V7 视频生成", "/v1/video/generations", 1, "volcengine", "/v1/videos/generations"),
            ("LoopToken PixVerse V7 视频生成", "/api/v3/contents/generations/tasks", 0, "", ""),
            ("LoopToken PixVerse V7 视频生成", "/v1/unknown", 0, "", ""),
        ];
        for &(name, req, exp_score, exp_tt, exp_up) in tp_cases {
            let p = THIRD_PARTY_FORWARD_PRESETS.iter().find(|x| x.name == name).unwrap();
            let v: Value = serde_json::from_str(p.config_json).unwrap();
            let score = score_forward_config(&v, req, "/v1/video/generations");
            assert_eq!(score, exp_score, "tp score mismatch: {name} on {req}");
            if exp_score > 0 {
                let fwd = parse_forward_config(&v, "/v1/video/generations", req, "e", None);
                assert_eq!((fwd.target_type.as_str(), fwd.upstream_path.as_str()), (exp_tt, exp_up), "tp resolved mismatch: {name} on {req}");
            }
        }
    }
}

#[tokio::test]
async fn test_volcengine_no_expires_parity_and_strips_timeout() {
    let fw_volc = make_forward("volcengine", "/api/v3/contents/generations/tasks", "bearer");
    let fw_no_exp = make_forward(
        "volcengine_no_expires",
        "/api/v3/contents/generations/tasks",
        "bearer",
    );

    // 1. OpenAI 扁平格式（含 web_search）：与 volcengine 对等，仅不含 execution_expires_after
    let openai_req = json!({
        "model": "doubao-seedance-2-5-260628",
        "prompt": "A red fox walks past a mossy log.",
        "images": [
            { "url": "https://example.com/first.png", "role": "first_frame" },
            { "url": "https://example.com/last.png", "role": "last_frame" }
        ],
        "resolution": "720p",
        "ratio": "adaptive",
        "duration": 4,
        "seed": 42,
        "generate_audio": true,
        "web_search": true
    });
    let mut out_volc = transform_request_body(
        &fw_volc,
        "doubao-seedance-2-5-260628",
        &openai_req,
        "视频",
        None,
        None,
    )
    .await;
    let out_no_exp = transform_request_body(
        &fw_no_exp,
        "doubao-seedance-2-5-260628",
        &openai_req,
        "视频",
        None,
        None,
    )
    .await;
    assert_eq!(out_volc["execution_expires_after"], 3600);
    assert!(out_no_exp.get("execution_expires_after").is_none());
    assert_eq!(out_no_exp["tools"], json!([{"type": "web_search"}]));
    out_volc.as_object_mut().unwrap().remove("execution_expires_after");
    assert_eq!(out_no_exp, out_volc);

    // 2. 原生 Ark V3 格式（显式传入 execution_expires_after 亦强制剥离，其余完整保留）
    let native_req = json!({
        "model": "doubao-seedance-2-5-260628",
        "content": [
            { "type": "text", "text": "Transition smoothly." },
            { "type": "image_url", "role": "first_frame", "image_url": { "url": "https://example.com/first.png" } },
            { "type": "image_url", "role": "last_frame", "image_url": { "url": "https://example.com/last.png" } }
        ],
        "resolution": "720p",
        "ratio": "adaptive",
        "duration": 4,
        "seed": 42,
        "generate_audio": true,
        "execution_expires_after": 7200
    });
    let native_out = transform_request_body(
        &fw_no_exp,
        "doubao-seedance-2-5-260628",
        &native_req,
        "视频",
        None,
        None,
    )
    .await;
    assert!(native_out.get("execution_expires_after").is_none());
    assert_eq!(native_out["ratio"], "adaptive");
    assert_eq!(native_out["content"][1]["role"], "first_frame");
    assert_eq!(native_out["content"][2]["role"], "last_frame");
    assert_eq!(native_out["generate_audio"], true);

    assert!(!needs_official_client_wrap("/api/v3/contents/generations/tasks", "volcengine_no_expires"));
    assert!(!needs_official_client_wrap("/api/v3/contents/generations/tasks/cgt-1", "volcengine_no_expires"));

    // 3. skip_content_safety 开关：关闭时剥离入参携带；开启时自动注入 true 且仍不传 execution_expires_after
    let req_with_skip = json!({
        "model": "doubao-seedance-2-5-260628",
        "prompt": "Action scene",
        "skip_content_safety": true
    });
    let stripped = transform_request_body(&fw_no_exp, "doubao-seedance-2-5-260628", &req_with_skip, "视频", None, None).await;
    assert!(stripped.get("skip_content_safety").is_none());

    let cfg_skip_on = json!({
        "target_type": "volcengine_no_expires",
        "path_rewrite": { "old": "/v1/video/generations", "new": "/api/v3/contents/generations/tasks" },
        "skip_content_safety": true
    });
    let fw_skip_on = parse_forward_config(&cfg_skip_on, "/v1/video/generations", "/v1/video/generations", "e", None);
    assert!(fw_skip_on.skip_content_safety);
    let injected = transform_request_body(
        &fw_skip_on,
        "doubao-seedance-2-5-260628",
        &json!({ "model": "doubao-seedance-2-5-260628", "prompt": "Action scene", "skip_content_safety": false }),
        "视频",
        None,
        None,
    )
    .await;
    assert_eq!(injected["skip_content_safety"], true);
    assert!(injected.get("execution_expires_after").is_none());
}

#[test]
fn test_normalize_volcengine_poll_body_flat_task_id() {
    use super::poll_enrich::normalize_volcengine_poll_body;
    use crate::relay::response_formatter;

    // 1. 进行中扁平响应（含 task_id、无 id）：task_id 转为火山官方 id，保留其余字段
    let running_raw = json!({
        "created_at": 1796813956,
        "duration": 4,
        "model": "doubao-seedance-2-5-260628",
        "progress": 50,
        "resolution": "480p",
        "status": "running",
        "task_id": "vt_01a25a75-2711-7881-9e65-af760febb038"
    })
    .to_string();
    let running_val: Value = serde_json::from_str(&normalize_volcengine_poll_body(running_raw)).unwrap();
    assert_eq!(running_val["id"], "vt_01a25a75-2711-7881-9e65-af760febb038");
    assert!(running_val.get("task_id").is_none());
    assert_eq!(running_val["status"], "running");
    assert_eq!(running_val["progress"], 50);
    assert_eq!(running_val["duration"], 4);
    assert_eq!(running_val["resolution"], "480p");

    // 2. pending 态转为火山标准 queued，同时将 task_id 转为 id
    let pending_raw = json!({
        "task_id": "vt_pending_1",
        "status": "pending",
        "progress": 0,
        "created_at": 1783819200
    })
    .to_string();
    let pending_val: Value = serde_json::from_str(&normalize_volcengine_poll_body(pending_raw)).unwrap();
    assert_eq!(pending_val["id"], "vt_pending_1");
    assert!(pending_val.get("task_id").is_none());
    assert_eq!(pending_val["status"], "queued");

    // 3. 成功态：task_id -> id，顶层 video_url -> content.video_url，剥离 jm_video_url / credits_charged / expires_at / 空 error，补齐 updated_at
    let succeeded_raw = json!({
        "task_id": "vt_1",
        "model": "seedance-2-5-jm",
        "status": "succeeded",
        "progress": 100,
        "created_at": 1783819200,
        "completed_at": 1783819268,
        "video_url": "https://cdn.example.com/video.mp4",
        "jm_video_url": "https://v3-dreamina.byteimg.com/orig.mp4",
        "expires_at": 1784078468,
        "draft": true,
        "duration": 5,
        "resolution": "720p",
        "ratio": "16:9",
        "usage": {"duration": 5, "video_count": 1, "SR": 720},
        "credits_charged": 3.214,
        "error": {"code": "", "message": ""}
    })
    .to_string();
    let normalized = normalize_volcengine_poll_body(succeeded_raw);
    let norm_val: Value = serde_json::from_str(&normalized).unwrap();
    assert_eq!(norm_val["id"], "vt_1");
    assert_eq!(norm_val["status"], "succeeded");
    assert_eq!(norm_val["content"]["video_url"], "https://cdn.example.com/video.mp4");
    assert_eq!(norm_val["updated_at"], 1783819268);
    assert_eq!(norm_val["draft"], true);
    assert_eq!(norm_val["duration"], 5);
    assert_eq!(norm_val["resolution"], "720p");
    assert_eq!(norm_val["ratio"], "16:9");
    for removed in ["task_id", "video_url", "jm_video_url", "credits_charged", "expires_at", "completed_at", "error"] {
        assert!(norm_val.get(removed).is_none(), "unexpected key: {removed}");
    }
    assert_eq!(response_formatter::find_urls(&norm_val), vec!["https://cdn.example.com/video.mp4"]);

    let openai_wrapped = response_formatter::format_openai("视频", &normalized, true, Some("vt_1"));
    let openai_val: Value = serde_json::from_str(&openai_wrapped).unwrap();
    assert_eq!(openai_val["status"], "completed");
    assert_eq!(openai_val["data"][0]["url"], "https://cdn.example.com/video.mp4");

    // 4. 缺失 video_url 仅带 jm_video_url 时回退写入 content.video_url
    let fallback_raw = json!({
        "task_id": "vt_2",
        "status": "succeeded",
        "jm_video_url": "https://v3-dreamina.byteimg.com/fallback.mp4",
        "credits_charged": 1.5
    })
    .to_string();
    let fb_val: Value = serde_json::from_str(&normalize_volcengine_poll_body(fallback_raw)).unwrap();
    assert_eq!(fb_val["id"], "vt_2");
    assert!(fb_val.get("task_id").is_none());
    assert!(fb_val.get("jm_video_url").is_none());
    assert!(fb_val.get("credits_charged").is_none());
    assert_eq!(fb_val["content"]["video_url"], "https://v3-dreamina.byteimg.com/fallback.mp4");
}

#[tokio::test]
async fn test_image_studio_transform_and_cookie_auth() {
    let resolved = make_forward("image_studio", "/api/generate", "cookie");

    // 1. Cookie 鉴权：纯邀请码自动拼接 eo_invite=；含 '=' 时原样发送
    assert_eq!(
        build_auth_headers(&resolved, "A8G9-Z9QW-GL3M", true),
        vec![("Cookie".to_string(), "eo_invite=A8G9-Z9QW-GL3M".to_string())]
    );
    assert_eq!(
        build_auth_headers(&resolved, "custom_ck=abc; foo=1", true),
        vec![("Cookie".to_string(), "custom_ck=abc; foo=1".to_string())]
    );

    // 2. 文生图（t2i）：兼容 output_format="jpg" -> format="jpeg"、negative_prompt、seed，并屏蔽 async/n/response_format
    let t2i_req = json!({
        "model": "alias-ming",
        "prompt": "minimalist poster design",
        "size": "2560x1440",
        "output_format": "jpg",
        "negative_prompt": "blurry",
        "seed": 42,
        "n": 2,
        "async": true,
        "response_format": "url"
    });
    let t2i_out =
        transform_request_body(&resolved, "ming-image-0.2-design", &t2i_req, "图片", None, None)
            .await;
    assert_eq!(t2i_out["mode"], "t2i");
    assert_eq!(t2i_out["model"], "ming-image-0.2-design");
    assert_eq!(t2i_out["prompt"], "minimalist poster design");
    assert_eq!(t2i_out["size"], "2560x1440");
    assert_eq!(t2i_out["format"], "jpeg");
    assert_eq!(t2i_out["negativePrompt"], "blurry");
    assert_eq!(t2i_out["seed"], 42);
    assert!(t2i_out.get("images").is_none());
    assert!(t2i_out.get("async").is_none());
    assert!(t2i_out.get("n").is_none());
    assert!(t2i_out.get("response_format").is_none());

    // 3. 图像编辑（edit）：从 image / image_urls 提取为 images[] 并自动推导 mode=edit，支持乘号尺寸归一化
    let edit_req = json!({
        "model": "h3-image",
        "prompt": "change background to studio white",
        "image_urls": ["https://example.com/1.png", "data:image/png;base64,AAAA"],
        "size": "4096×4096",
        "format": "WEBP"
    });
    let edit_out =
        transform_request_body(&resolved, "h3-image", &edit_req, "图片", None, None).await;
    assert_eq!(edit_out["mode"], "edit");
    assert_eq!(edit_out["model"], "h3-image");
    assert_eq!(
        edit_out["images"],
        json!(["https://example.com/1.png", "data:image/png;base64,AAAA"])
    );
    assert_eq!(edit_out["size"], "4096x4096");
    assert_eq!(edit_out["format"], "webp");
}

#[tokio::test]
async fn test_token103_dashscope_compat_and_edit_duration() {
    // 1. 仅 POST 阶段自动注入 X-DashScope-Async: enable，GET 轮询不注入
    let resolved = make_forward("token103_dashscope", "/v1/videos", "bearer");
    let post_headers = build_auth_headers(&resolved, "sk-103", true);
    assert!(post_headers
        .iter()
        .any(|(k, v)| k == "X-DashScope-Async" && v == "enable"));
    let get_headers = build_auth_headers(&resolved, "sk-103", false);
    assert!(!get_headers.iter().any(|(k, _)| k == "X-DashScope-Async"));

    // 2. 客户端走百炼官方入口时兼容双协议回包（原生百炼直通 / 第三方扁平体封装为百炼信封）
    assert!(needs_official_client_wrap(
        "/api/v1/services/aigc/video-generation/video-synthesis",
        "token103_dashscope"
    ));
    assert!(needs_official_client_wrap(
        "/api/v1/tasks/t-103",
        "token103_dashscope"
    ));
    let native_ok =
        r#"{"request_id":"req-1","output":{"task_id":"t-103","task_status":"PENDING"}}"#;
    assert_eq!(
        wrap_official_client(
            "/api/v1/services/aigc/video-generation/video-synthesis",
            native_ok,
            "happywan-tj",
            "",
            ""
        ),
        native_ok
    );
    let wrapped: Value = serde_json::from_str(&wrap_official_client(
        "/api/v1/tasks/t-103",
        r#"{"id":"t-103","status":"completed","data":[{"url":"https://cdn.example.com/out.mp4"}]}"#,
        "happywan-tj",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(wrapped["output"]["task_status"], "SUCCEEDED");
    assert_eq!(
        wrapped["output"]["video_url"],
        "https://cdn.example.com/out.mp4"
    );

    // 3. 含 type == "reference_video" 的 HTTP(S) 链接时触发探测；其余媒体类型零误触
    let native_edit = json!({
        "model": "happywan",
        "input": {
            "prompt": "给视频加入一条狗",
            "media": [{ "type": "reference_video", "url": "https://example.com/ref.mp4" }]
        },
        "parameters": {
            "reference_task_type": "edit",
            "duration": -1,
            "resolution": "480P",
            "ratio": "9:16"
        }
    });
    let out_native = vendors::build_dashscope_video_body("happywan", &native_edit);
    assert_eq!(
        vendors::token103_dashscope_ref_video_urls(&out_native),
        vec!["https://example.com/ref.mp4"]
    );

    let openai_edit = json!({
        "model": "happywan",
        "prompt": "给视频加入一条狗",
        "videos": ["https://example.com/oai.mp4"],
        "reference_task_type": "EDIT",
        "duration": -1.0
    });
    let out_openai = vendors::build_dashscope_video_body("happywan", &openai_edit);
    assert_eq!(
        vendors::token103_dashscope_ref_video_urls(&out_openai),
        vec!["https://example.com/oai.mp4"]
    );

    // 3a. edit+duration=-1 含 reference_video 时，探测不可达链接直接返回 Err（不回退 5s）
    let local_edit = json!({
        "model": "happywan",
        "input": {
            "prompt": "给视频加入一条狗",
            "media": [{ "type": "reference_video", "url": "http://127.0.0.1/ref.mp4" }]
        },
        "parameters": { "reference_task_type": "edit", "duration": -1 }
    });
    let mut out_local =
        transform_request_body(&resolved, "happywan", &local_edit, "视频", None, None).await;
    assert_eq!(out_local["parameters"]["duration"], -1);
    assert!(super::probe_token103_dashscope_ref_video(&reqwest::Client::new(), &mut out_local).await.is_err());
    assert_eq!(out_local["parameters"]["duration"], -1);

    // 3b. 无 reference_video 时零触发直接 Ok(None)；有 reference_video 时同样提取链接（非 edit+-1 不改 parameters.duration），转换输出与官方 dashscope 一致
    let wrong_media_type = json!({
        "model": "happywan",
        "input": {
            "prompt": "给视频加入一条狗",
            "media": [
                { "type": "video", "url": "https://example.com/non_ref.mp4" },
                { "type": "reference_image", "url": "https://example.com/img.png" }
            ]
        },
        "parameters": { "reference_task_type": "edit", "duration": -1 }
    });
    let edit_no_media = json!({
        "model": "happywan",
        "input": { "prompt": "给视频加入一条狗" },
        "parameters": { "reference_task_type": "edit", "duration": -1 }
    });
    let edit_explicit = json!({
        "model": "happywan",
        "prompt": "给视频加入一条狗",
        "videos": ["https://example.com/ref.mp4"],
        "reference_task_type": "edit",
        "duration": 8
    });
    let edit_omitted = json!({
        "model": "happywan",
        "prompt": "给视频加入一条狗",
        "videos": ["https://example.com/ref.mp4"],
        "reference_task_type": "edit"
    });
    let ref_auto = json!({
        "model": "happywan",
        "prompt": "参考视频1动作",
        "videos": ["https://example.com/ref.mp4"],
        "reference_task_type": "reference",
        "duration": -1,
        "resolution": "480p"
    });
    let fw_ds = make_forward(
        "dashscope",
        "/api/v1/services/aigc/video-generation/video-synthesis",
        "bearer",
    );
    for req in [wrong_media_type, edit_no_media] {
        let mut out_103 = transform_request_body(&resolved, "happywan", &req, "视频", None, None).await;
        assert!(vendors::token103_dashscope_ref_video_urls(&out_103).is_empty());
        assert_eq!(super::probe_token103_dashscope_ref_video(&reqwest::Client::new(), &mut out_103).await, Ok(None));
    }
    for req in [edit_explicit, edit_omitted, ref_auto] {
        let out_103 = transform_request_body(&resolved, "happywan", &req, "视频", None, None).await;
        assert_eq!(
            out_103,
            transform_request_body(&fw_ds, "happywan", &req, "视频", None, None).await
        );
        assert_eq!(
            vendors::token103_dashscope_ref_video_urls(&out_103),
            vec!["https://example.com/ref.mp4"]
        );
    }

    // 4. 模拟完整官方 HappyWan 7 字段 usage：上游正值优先，为 0/缺失时回落 billing_features.video_ref_seconds，不误减上游 duration
    let req_480_9_16 = native_edit.to_string();
    let req_adaptive = r#"{"model":"happywan","parameters":{"ratio":"adaptive","resolution":"720P"}}"#;
    let bf_5s_ref = r#"{"has_video":true,"duration_seconds":5.0,"video_ref_seconds":5.0,"resolution":"480p"}"#;
    let poll = |target: &str, path: &str, body: &str, req: &str, bf: &str| {
        enrich_client_poll(
            target,
            body,
            ClientPollCtx { path, model: "happywan", request_content: req, billing_features: bf, task_id: "t-1" },
        )
    };
    let cases = [
        // 4a. 4474797/4474802 样式：上游 input_video_duration=0 时用 bf.video_ref_seconds=5.0 补齐
        ("/api/v1/tasks/fb0103d0", r#"{"request_id":"fb0103d0","output":{"task_id":"fb0103d0","task_status":"SUCCEEDED","video_url":"https://cdn.example.com/a.mp4"},"usage":{"input_video_duration":0,"video_count":1}}"#, req_480_9_16.as_str(), bf_5s_ref, 5.0, 5.0, 480, "9:16", Some("mp4")),
        // 4b. 4474796 样式：缺 fps，adaptive 下优先保留上游 ratio
        ("/api/v1/tasks/9cbeb81b", r#"{"request_id":"9cbeb81b","output":{"task_id":"9cbeb81b","task_status":"SUCCEEDED","video_url":"https://cdn.example.com/b.mp4"},"usage":{"input_video_duration":0,"output_video_duration":5,"ratio":"9:16","SR":480,"video_count":1,"duration":5}}"#, req_adaptive, "", 0.0, 5.0, 480, "9:16", Some("mp4")),
        // 4c. 4474717 样式：仅含 output_video_duration/ratio/SR/video_count
        ("/api/v1/tasks/34c452cc", r#"{"request_id":"34c452cc","output":{"task_id":"34c452cc","task_status":"SUCCEEDED","video_url":"https://cdn.example.com/c.mp4"},"usage":{"output_video_duration":2,"ratio":"16:9","SR":720,"video_count":1}}"#, "", "", 0.0, 2.0, 720, "16:9", Some("mp4")),
        // 4c-2. 上游返回正数 input_video_duration 时优先采信上游值，不被 bf 覆盖
        ("/api/v1/tasks/u-in", r#"{"request_id":"u-in","output":{"task_id":"u-in","task_status":"SUCCEEDED","video_url":"https://cdn.example.com/ui.mp4"},"usage":{"input_video_duration":4,"output_video_duration":5,"video_count":1}}"#, req_480_9_16.as_str(), bf_5s_ref, 4.0, 5.0, 480, "9:16", Some("mp4")),
        // 4c-3. 上游仅返回 duration（input_video_duration=0）时，out_dur 采信上游 duration 且不被本地 video_ref_seconds 误减
        ("/api/v1/tasks/u-dur", r#"{"request_id":"u-dur","output":{"task_id":"u-dur","task_status":"SUCCEEDED","video_url":"https://cdn.example.com/u.mp4"},"usage":{"duration":8,"input_video_duration":0,"video_count":1}}"#, req_480_9_16.as_str(), bf_5s_ref, 5.0, 8.0, 480, "9:16", Some("mp4")),
        // 4d. 4474715 样式：完全无 usage
        ("/api/v1/tasks/a7cf2767", r#"{"request_id":"a7cf2767","output":{"task_id":"a7cf2767","task_status":"SUCCEEDED","video_url":"https://cdn.example.com/d.mp4"}}"#, req_480_9_16.as_str(), bf_5s_ref, 5.0, 5.0, 480, "9:16", Some("mp4")),
        // 4e. OpenAI 兼容入口轮询 /v1/tasks/{id}
        ("/v1/tasks/oai-1", r#"{"id":"oai-1","status":"completed","data":[{"url":"https://cdn.example.com/e.mp4"}],"usage":{"input_video_duration":0,"video_count":1}}"#, req_480_9_16.as_str(), bf_5s_ref, 5.0, 5.0, 480, "9:16", None),
    ];
    for (path, raw, req, bf, in_dur, out_dur, sr, ratio, fmt) in cases {
        let v: Value = serde_json::from_str(&poll("token103_dashscope", path, raw, req, bf)).unwrap();
        let u = &v["usage"];
        assert_eq!(u.as_object().unwrap().len(), 7);
        assert_eq!(u["video_count"], 1);
        assert_eq!(u["duration"], in_dur + out_dur);
        assert_eq!(u["input_video_duration"], in_dur);
        assert_eq!(u["output_video_duration"], out_dur);
        assert_eq!(u["fps"], 24);
        assert_eq!(u["SR"], sr);
        assert_eq!(u["ratio"], ratio);
        if let Some(f) = fmt {
            assert_eq!(v["output"]["output_format"], f);
        }
    }
    for (target, raw) in [
        ("token103_dashscope", r#"{"request_id":"r-1","output":{"task_id":"t-1","task_status":"RUNNING"}}"#),
        ("token103_dashscope", r#"{"request_id":"f-1","output":{"task_id":"t-1","task_status":"FAILED","code":"GENERATION_FAILED","message":"fail"}}"#),
        ("dashscope", r#"{"request_id":"off-1","output":{"task_id":"t-off","task_status":"SUCCEEDED","video_url":"https://cdn.example.com/off.mp4"}}"#),
    ] {
        assert_eq!(poll(target, "/api/v1/tasks/t-1", raw, "", ""), raw);
    }
}

#[tokio::test]
async fn test_mixed_native_and_openai_params_across_vendors() {
    // 1a. DashScope 视频：复现线上 input.media + 顶层 OpenAI 混参（480P 不回退 1080P、media 不重复、顶层净化）
    let ds_mixed = json!({
        "aspect_ratio": "9:16",
        "duration": 5,
        "images": ["https://media.example.invalid/media/dup.png"],
        "input": {
            "media": [{ "type": "first_frame", "url": "https://media.example.invalid/media/first.png" }]
        },
        "model": "wan3.0-video-tj",
        "prompt": "walking straight forward",
        "ratio": "9:16",
        "resolution": "480P",
        "seconds": 5,
        "size": "480P"
    });
    let ds_out = vendors::build_dashscope_video_body("wan3.0-video", &ds_mixed);
    assert_eq!(ds_out["model"], "wan3.0-video");
    assert_eq!(ds_out["input"]["prompt"], "walking straight forward");
    assert_eq!(ds_out["input"]["media"].as_array().unwrap().len(), 1);
    assert_eq!(
        ds_out["input"]["media"][0]["url"],
        "https://media.example.invalid/media/first.png"
    );
    assert_eq!(ds_out["parameters"]["resolution"], "480P");
    assert_eq!(ds_out["parameters"]["ratio"], "9:16");
    assert_eq!(ds_out["parameters"]["duration"], 5);
    assert_eq!(ds_out.as_object().unwrap().len(), 3);

    // 1b. DashScope 视频：原生 parameters 优先于顶层、旧版 input.img_url 保留且不重复、aspect_ratio/size 别名映射
    let ds_legacy = json!({
        "input": { "img_url": "https://example.com/legacy.png" },
        "images": ["https://example.com/ignored.png"],
        "prompt": "legacy wanx",
        "parameters": { "resolution": "720p" },
        "resolution": "480p",
        "aspect_ratio": "9:16",
        "duration": 8
    });
    let ds_legacy_out = vendors::build_dashscope_video_body("wan2.6-i2v", &ds_legacy);
    assert_eq!(
        ds_legacy_out["input"]["img_url"],
        "https://example.com/legacy.png"
    );
    assert!(ds_legacy_out["input"].get("media").is_none());
    assert_eq!(ds_legacy_out["parameters"]["resolution"], "720P");
    assert_eq!(ds_legacy_out["parameters"]["ratio"], "9:16");
    assert_eq!(ds_legacy_out["parameters"]["duration"], 8);

    let ds_size_res = vendors::build_dashscope_video_body(
        "wan3.0-video",
        &json!({ "prompt": "resolution from size", "size": "720p" }),
    );
    assert_eq!(ds_size_res["parameters"]["resolution"], "720P");

    // 2. DashScope 图片：input(messages / 旧版 prompt) 混顶层 size/n/watermark/negative_prompt 并入 parameters
    let ds_img_mixed = json!({
        "input": {
            "messages": [{ "role": "user", "content": [{ "text": "a blue cat" }] }]
        },
        "size": "1024x1024",
        "n": 2,
        "watermark": false,
        "negative_prompt": "blurry",
        "parameters": { "n": 4 }
    });
    let ds_img_out = vendors::build_dashscope_image_body("qwen-image-plus", &ds_img_mixed);
    assert_eq!(ds_img_out["model"], "qwen-image-plus");
    assert_eq!(ds_img_out["parameters"]["size"], "1024*1024");
    assert_eq!(ds_img_out["parameters"]["n"], 4);
    assert_eq!(ds_img_out["parameters"]["watermark"], false);
    assert_eq!(ds_img_out["parameters"]["negative_prompt"], "blurry");
    assert_eq!(ds_img_out.as_object().unwrap().len(), 3);

    let ds_img_legacy = json!({
        "input": { "prompt": "legacy image prompt" },
        "size": "720x1280"
    });
    let ds_img_legacy_out =
        vendors::build_dashscope_image_body("wanx2.1-t2i-turbo", &ds_img_legacy);
    assert_eq!(
        ds_img_legacy_out["input"]["prompt"],
        "legacy image prompt"
    );
    assert_eq!(ds_img_legacy_out["parameters"]["size"], "720*1280");

    // 3. Google Gemini 聊天与生图：contents 混顶层参数合并进 generationConfig，保留新字段且剥离顶层 OpenAI 键
    let gem_img_mixed = json!({
        "contents": [{ "role": "user", "parts": [{ "text": "draw a lotus" }] }],
        "serviceTier": "PRIORITY",
        "modelArmorConfig": { "promptTemplateName": "t1" },
        "ratio": "9:16",
        "size": "2K",
        "n": 2,
        "seed": 7,
        "temperature": 0.5
    });
    let gem_img_out = vendors::build_gemini_image_body(&gem_img_mixed, None).await;
    assert_eq!(gem_img_out["serviceTier"], "PRIORITY");
    assert_eq!(
        gem_img_out["modelArmorConfig"]["promptTemplateName"],
        "t1"
    );
    assert_eq!(
        gem_img_out["generationConfig"]["imageConfig"]["aspectRatio"],
        "9:16"
    );
    assert_eq!(
        gem_img_out["generationConfig"]["imageConfig"]["imageSize"],
        "2K"
    );
    assert_eq!(gem_img_out["generationConfig"]["candidateCount"], 2);
    assert_eq!(gem_img_out["generationConfig"]["seed"], 7);
    assert_eq!(gem_img_out["generationConfig"]["temperature"], 0.5);
    for k in ["ratio", "size", "n", "seed", "temperature"] {
        assert!(gem_img_out.get(k).is_none(), "top-level {k} must be stripped");
    }

    let gem_chat_mixed = json!({
        "contents": [{ "role": "user", "parts": [{ "text": "hi" }] }],
        "serviceTier": "PRIORITY",
        "temperature": 0.3,
        "max_tokens": 256,
        "seed": 99
    });
    let gem_chat_out = vendors::build_gemini_chat_body(&gem_chat_mixed);
    assert_eq!(gem_chat_out["serviceTier"], "PRIORITY");
    assert_eq!(gem_chat_out["generationConfig"]["temperature"], 0.3);
    assert_eq!(gem_chat_out["generationConfig"]["maxOutputTokens"], 256);
    assert_eq!(gem_chat_out["generationConfig"]["seed"], 99);
    for k in ["temperature", "max_tokens", "seed"] {
        assert!(gem_chat_out.get(k).is_none(), "top-level {k} must be stripped");
    }

    let gem_snake_mixed = json!({
        "contents": [{ "role": "user", "parts": [{ "text": "hi" }] }],
        "generation_config": { "temperature": 0.1 },
        "temperature": 0.9,
        "max_tokens": 512,
        "top_p": 0.8
    });
    let gem_snake_out = vendors::build_gemini_chat_body(&gem_snake_mixed);
    assert!(gem_snake_out.get("generationConfig").is_none());
    assert_eq!(gem_snake_out["generation_config"]["temperature"], 0.1);
    assert_eq!(
        gem_snake_out["generation_config"]["max_output_tokens"],
        512
    );
    assert_eq!(gem_snake_out["generation_config"]["top_p"], 0.8);

    // 4. 可灵 V3 / 103Token V4：contents 混顶层参数洁净组装，顶层无残留键
    let kling_mixed = json!({
        "contents": [{ "type": "first_frame", "url": "https://example.com/f.png" }],
        "prompt": "sunshine",
        "resolution": "1080p",
        "duration": 10,
        "aspect_ratio": "9:16",
        "generate_audio": true,
        "watermark": false,
        "images": ["https://example.com/dup.png"]
    });
    let k3_out = vendors::build_kling_v3_body(&kling_mixed, "/image-to-video/kling-v3");
    assert_eq!(k3_out["contents"][0]["type"], "prompt");
    assert_eq!(k3_out["contents"][0]["text"], "sunshine");
    assert_eq!(k3_out["contents"].as_array().unwrap().len(), 2);
    assert_eq!(k3_out["settings"]["resolution"], "1080p");
    assert_eq!(k3_out["settings"]["duration"], 10);
    assert_eq!(k3_out["settings"]["aspect_ratio"], "9:16");
    assert_eq!(k3_out["settings"]["audio"], "native");
    for k in [
        "prompt",
        "resolution",
        "duration",
        "aspect_ratio",
        "generate_audio",
        "watermark",
        "images",
    ] {
        assert!(k3_out.get(k).is_none(), "kling top-level {k} must be stripped");
    }

    let k103_out =
        vendors::build_token103_video_body("kling-v4", &kling_mixed, "/v1/wand/kling/image-to-video");
    assert_eq!(k103_out["model"], "kling-v4");
    assert_eq!(k103_out["settings"]["resolution"], "1080p");
    assert_eq!(k103_out["settings"]["duration"], 10);
    assert!(k103_out["settings"].get("aspect_ratio").is_none());
    assert_eq!(k103_out["options"]["watermark_info"]["enabled"], false);
    assert!(k103_out.get("duration").is_none());
    assert!(k103_out.get("watermark").is_none());

    // 5. MAGI-2 原生：parts[] 混顶层 snake_case 与 prompt，统一转 camelCase 并过滤 watermark
    let magi_mixed = json!({
        "parts": [{ "type": "reference_image", "image": { "url": "https://example.com/r.png" } }],
        "prompt": "ocean breeze",
        "ratio": "9:16",
        "duration": 8,
        "generate_audio": true,
        "enhance_prompt": false,
        "safety_identifier": "uid-1",
        "watermark": false
    });
    let magi_out = vendors::build_magi_video_body("magi-2", &magi_mixed, "/miga/v2/generations");
    assert_eq!(magi_out["parts"][0]["type"], "text");
    assert_eq!(magi_out["parts"][0]["text"], "ocean breeze");
    assert_eq!(magi_out["parts"].as_array().unwrap().len(), 2);
    assert_eq!(magi_out["aspectRatio"], "9:16");
    assert_eq!(magi_out["duration"], 8);
    assert_eq!(magi_out["generateAudio"], true);
    assert_eq!(magi_out["enhancePrompt"], false);
    assert_eq!(magi_out["safetyIdentifier"], "uid-1");
    for k in [
        "prompt",
        "ratio",
        "generate_audio",
        "enhance_prompt",
        "safety_identifier",
        "watermark",
    ] {
        assert!(magi_out.get(k).is_none(), "magi top-level {k} must be stripped");
    }

    // 6. 边界防误写：原生图像工具不注入空 messages；旧版视频 parameters.size 不触发 resolution 冲突；MAGI Ark 优先认 ratio
    let ds_tool = vendors::build_dashscope_image_body(
        "wanx-style-repaint",
        &json!({ "input": { "image_url": "https://example.com/p.png", "style_index": 3 } }),
    );
    assert!(ds_tool["input"].get("messages").is_none());
    assert_eq!(ds_tool["input"]["style_index"], 3);

    let ds_legacy_size = vendors::build_dashscope_video_body(
        "wan2.1-i2v-turbo",
        &json!({
            "input": { "img_url": "https://example.com/i.png" },
            "parameters": { "size": "1280*720" },
            "size": "480P"
        }),
    );
    assert_eq!(ds_legacy_size["parameters"]["size"], "1280*720");
    assert!(ds_legacy_size["parameters"].get("resolution").is_none());

    let magi_ark_ratio = vendors::build_magi_video_body(
        "magi-2",
        &json!({ "prompt": "city", "ratio": "9:16", "aspectRatio": "16:9" }),
        "/miga/compatible/ark/api/v3/contents/generations/tasks",
    );
    assert_eq!(magi_ark_ratio["ratio"], "9:16");
}

#[test]
fn volcengine_3d_transform_and_routing_contracts() {
    // 1. Seed3D 默认（含 callback_url 不误触发反推）：保留根级 file_format / subdivision_level 且不改动 content.text
    let seed3d = json!({
        "model": "custom-alias",
        "content": [
            { "type": "image_url", "image_url": { "url": "https://cdn.example.com/a.png" } }
        ],
        "file_format": "glb",
        "subdivision_level": "medium",
        "callback_url": "https://cb.example.com/3d"
    });
    let seed3d_out = vendors::build_volcengine_3d_body("ep-seed3d", &seed3d);
    assert_eq!(seed3d_out["model"], "ep-seed3d");
    assert_eq!(seed3d_out["content"], seed3d["content"]);
    assert_eq!(seed3d_out["file_format"], "glb");
    assert_eq!(seed3d_out["subdivision_level"], "medium");
    assert_eq!(seed3d_out["callback_url"], "https://cb.example.com/3d");
    for forbidden in ["resolution", "duration", "execution_expires_after"] {
        assert!(seed3d_out.get(forbidden).is_none());
    }

    // 2. 影眸（独有参数 / seed 反推，不依赖模型名）：转入 content.text 且保留紧凑 bbox_condition 与根级 seed/callback_url
    let hyper3d = json!({
        "model": "custom-3d-endpoint",
        "prompt": "A low-poly fox figurine",
        "images": ["https://cdn.example.com/front.png"],
        "seed": 42,
        "callback_url": "https://cb.example.com/hyper",
        "material": "PBR",
        "bbox_condition": [100, 100, 100],
        "TAPose": false,
        "file_format": "usdz",
        "subdivision_level": "low",
        "response_format": "url"
    });
    let hyper_out = vendors::build_volcengine_3d_body("ep-2026xxxx", &hyper3d);
    let h_items = hyper_out["content"].as_array().unwrap();
    assert_eq!(h_items.len(), 2);
    assert_eq!(
        h_items[0]["text"],
        "A low-poly fox figurine --material PBR --bbox_condition [100,100,100] --TAPose false --subdivisionlevel low --fileformat usdz"
    );
    assert_eq!(h_items[1]["image_url"]["url"], "https://cdn.example.com/front.png");
    assert_eq!(hyper_out["seed"], 42);
    assert_eq!(hyper_out["callback_url"], "https://cb.example.com/hyper");
    for stripped in ["file_format", "subdivision_level", "material", "bbox_condition", "prompt", "images", "response_format"] {
        assert!(hyper_out.get(stripped).is_none(), "hyper3d stripped check: {stripped}");
    }

    // 3. 数美（resolution/face 等独有参数反推）：自动创建 text 项并将 glb 映射为枚举 2，不误拼不支持的 subdivision_level
    let hitem3d = json!({
        "image": { "url": "https://cdn.example.com/back.png", "role": "back_view" },
        "resolution": "1536pro",
        "face": 2000000,
        "request_type": 3,
        "multi_images_bit": "1010",
        "file_format": "glb",
        "subdivision_level": "high",
        "duration": 5,
        "response_format": "b64_json"
    });
    let hitem_out = vendors::build_volcengine_3d_body("ep-hitem", &hitem3d);
    let hi_items = hitem_out["content"].as_array().unwrap();
    assert_eq!(hi_items.len(), 2);
    assert_eq!(
        hi_items[0]["text"],
        "--resolution 1536pro --face 2000000 --request_type 3 --multi_images_bit 1010 --fileformat 2"
    );
    assert_eq!(hi_items[1]["image_url"]["url"], "https://cdn.example.com/back.png");
    assert_eq!(hi_items[1]["role"], "back_view");
    for stripped in ["file_format", "subdivision_level", "resolution", "face", "duration", "response_format"] {
        assert!(hitem_out.get(stripped).is_none(), "hitem3d stripped check: {stripped}");
    }

    // 4. 混参幂等防重 + 简写透传：content.text 已有 --ff/--material 时不重复追加；顶层 sl 简写直接转入 content.text
    let dedup = json!({
        "content": [
            { "type": "text", "text": "--ff 1 --material Shaded" },
            { "type": "image_url", "image_url": { "url": "https://cdn.example.com/a.png" } }
        ],
        "material": "PBR",
        "file_format": "glb",
        "sl": "high",
        "hd_texture": true
    });
    let dedup_out = vendors::build_volcengine_3d_body("any-alias", &dedup);
    assert_eq!(
        dedup_out["content"][0]["text"],
        "--ff 1 --material Shaded --hd_texture true --subdivisionlevel high"
    );

    // 5. 官方封装旁路、3D 受理体格式与 Base URL 自动推导
    assert!(!needs_official_client_wrap(
        "/api/v3/contents/generations/tasks",
        "volcengine_3d"
    ));
    let accept: Value = serde_json::from_str(&route_accept_body(
        "/v1/3d/generations",
        "cgt-1",
        "doubao-seed3d-2-0-260328",
    ))
    .unwrap();
    assert_eq!(accept["object"], "3d.generation");
    assert_eq!(accept["status"], "pending");

    let inferred = infer_forward_from_base_url("https://ark.cn-beijing.volces.com", "3D", None);
    assert_eq!(inferred.target_type, "volcengine_3d");
    assert_eq!(inferred.upstream_path, "/api/v3/contents/generations/tasks");
    assert_eq!(inferred.auth_type, "bearer");
}
