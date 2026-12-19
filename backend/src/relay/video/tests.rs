/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 视频入口纯函数单元测试（统一归集于 `video/tests.rs`）。

use super::helpers::{
    build_plugin_tag, build_video_create_response, extract_draft_task_id, extract_kling_path_model,
    normalize_entry_path, rewrite_draft_task_id,
};

#[test]
fn test_normalize_entry_path() {
    assert_eq!(
        normalize_entry_path("/v1/videos"),
        ("/v1/video/generations".to_string(), true)
    );
    assert_eq!(
        normalize_entry_path("/v1/videos/generations"),
        ("/v1/video/generations".to_string(), true)
    );
    assert_eq!(
        normalize_entry_path("/v1/video/generations"),
        ("/v1/video/generations".to_string(), true)
    );
    assert_eq!(
        normalize_entry_path("/api/v3/contents/generations/tasks"),
        ("/api/v3/contents/generations/tasks".to_string(), false)
    );
}

#[test]
fn test_extract_kling_path_model() {
    assert_eq!(
        extract_kling_path_model("/text-to-video/kling-v2/"),
        Some("kling-v2")
    );
    assert_eq!(
        extract_kling_path_model("/image-to-video/kling-v1-6"),
        Some("kling-v1-6")
    );
    assert_eq!(
        extract_kling_path_model("/omni-video/kling-omni-one"),
        Some("kling-omni-one")
    );
    assert_eq!(
        extract_kling_path_model("/draft-to-video/kling-4.5"),
        Some("kling-4.5")
    );
    assert_eq!(extract_kling_path_model("/text-to-video/a/b"), None);
    assert_eq!(extract_kling_path_model("/tools/enhance-video"), None);
    assert_eq!(extract_kling_path_model("/v2/video_generation"), None);
}

#[test]
fn test_draft_task_id_extract_and_rewrite() {
    let mut top = serde_json::json!({ "draft_task_id": " cgt-draft-1 " });
    assert_eq!(extract_draft_task_id(&top), Some("cgt-draft-1"));
    rewrite_draft_task_id(&mut top, Some("upstream-1"));
    assert_eq!(top["draft_task_id"], "upstream-1");

    let mut content = serde_json::json!({
        "content": [
            { "type": "text", "text": "hi" },
            { "type": "draft_task", "draft_task": { "id": " cgt-draft-2 " } }
        ]
    });
    assert_eq!(extract_draft_task_id(&content), Some("cgt-draft-2"));
    rewrite_draft_task_id(&mut content, Some("upstream-2"));
    assert_eq!(content["content"][1]["draft_task"]["id"], "upstream-2");

    let mut official = serde_json::json!({ "draft_id": " 189000000000000001 " });
    assert_eq!(extract_draft_task_id(&official), Some("189000000000000001"));
    rewrite_draft_task_id(&mut official, Some("upstream-draft"));
    assert_eq!(official["draft_id"], "upstream-draft");

    let empty = serde_json::json!({ "draft_task_id": "   " });
    assert_eq!(extract_draft_task_id(&empty), None);
}

#[test]
fn test_build_plugin_tag() {
    let hdrs = axum::http::HeaderMap::new();
    assert_eq!(build_plugin_tag("", None, None, &hdrs), None);

    let tag = build_plugin_tag(
        "cgt-123",
        Some(serde_json::json!({"resolution": "720p"})),
        Some("https://example.com/cb"),
        &hdrs,
    )
    .expect("plugin_tag should be built");
    let v: serde_json::Value = serde_json::from_str(&tag).unwrap();
    assert_eq!(v["la"], 1);
    assert_eq!(v["cascade"]["resolution"], "720p");
    assert_eq!(v["cb"], "https://example.com/cb");
}

#[test]
fn test_build_video_create_response_sets_202_and_location_only_for_magi_native() {
    let mut up_hdrs = axum::http::HeaderMap::new();
    up_hdrs.insert(
        axum::http::header::LOCATION,
        axum::http::HeaderValue::from_static("/miga/v2/generations/up_9"),
    );

    // 1. 快返分支（None 上游头 + 传 task_id）→ 202 + Location + x-request-id
    let fast_resp = build_video_create_response(
        "/v2/generations",
        "tsk_1",
        None,
        "gen_fast",
        r#"{"id":"gen_fast"}"#.to_string(),
    );
    assert_eq!(fast_resp.status(), axum::http::StatusCode::ACCEPTED);
    assert_eq!(
        fast_resp.headers().get(axum::http::header::LOCATION).and_then(|v| v.to_str().ok()),
        Some("/v2/generations/gen_fast")
    );
    assert_eq!(
        fast_resp.headers().get("x-request-id").and_then(|v| v.to_str().ok()),
        Some("tsk_1")
    );

    // 2. 正常分支（传空 task_id，零 AST 从 body 提取字符串/数字 ID 并覆写上游旧 Location）
    for (path, body, expected_loc) in [
        ("/v2/generations/", r#"{"id":"gen_str"}"#, Some("/v2/generations/gen_str")),
        ("/v2/generations", r#"{"status":"queued","id":987654}"#, Some("/v2/generations/987654")),
    ] {
        let resp = build_video_create_response(
            path,
            "tsk_2",
            Some(&up_hdrs),
            "",
            body.to_string(),
        );
        assert_eq!(resp.status(), axum::http::StatusCode::ACCEPTED);
        assert_eq!(
            resp.headers().get(axum::http::header::LOCATION).and_then(|v| v.to_str().ok()),
            expected_loc
        );
    }

    // 3. id 为 null 时不覆写生成无效 Location
    let null_id_resp = build_video_create_response(
        "/v2/generations",
        "tsk_3",
        None,
        "",
        r#"{"id":null}"#.to_string(),
    );
    assert_eq!(null_id_resp.status(), axum::http::StatusCode::ACCEPTED);
    assert!(null_id_resp.headers().get(axum::http::header::LOCATION).is_none());

    // 4. 非原生入口保持 200 且不附加 Location
    for path in [
        "/v1/video/generations",
        "/compatible/ark/api/v3/contents/generations/tasks",
    ] {
        let resp = build_video_create_response(
            path,
            "tsk_4",
            None,
            "cgt-1",
            r#"{"id":"cgt-1"}"#.to_string(),
        );
        assert_eq!(resp.status(), axum::http::StatusCode::OK);
        assert!(resp.headers().get(axum::http::header::LOCATION).is_none());
    }
}

use super::probe_fal_reference_features;

#[tokio::test]
async fn fal_reference_probe_uses_the_supplied_body() {
    let client = reqwest::Client::new();
    let no_refs = serde_json::json!({"duration": 5});
    let features = probe_fal_reference_features(&client, &no_refs, true).await.unwrap();
    assert_eq!(features.duration_seconds, Some(5.0));
    let converted = serde_json::json!({"duration": 5, "reference_audio_urls": ["data:audio/wav;base64,AA=="]});
    assert!(probe_fal_reference_features(&client, &converted, true).await.is_err());
    assert!(probe_fal_reference_features(&client, &converted, false).await.is_ok());
    let message_audio = serde_json::json!({"duration": 5, "messages": [{"content": [{"type": "reference_audio", "url": "data:audio/wav;base64,AA=="}]}]});
    assert!(probe_fal_reference_features(&client, &message_audio, true).await.is_err());
    assert!(probe_fal_reference_features(&client, &message_audio, false).await.is_ok());
}
