/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;

#[cfg(feature = "commercial_plugins")]
#[test]
fn accepted_cascade_route_overlays_only_s1_transport() {
    use super::poll_evidence::{accepted_upstream_task, AcceptedPollRoute};
    use crate::relay::{cascade::cascade_prepare_poll, forward::ResolvedForward};

    let tag = r#"{"cascade":{"engine":"tencent","s1_task_id":"S1-Original"}}"#;
    let upstream_task = accepted_upstream_task(1, tag, "gateway").unwrap();
    assert_eq!(upstream_task, "S1-Original");
    assert!(accepted_upstream_task(1, r#"{"upstream_task":"fallback"}"#, "gateway").is_none());

    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 1, "name": "test", "provider_type": "test", "base_url": "https://current.test", "api_key": "current",
        "models": "[]", "model_mapping": "{}", "user_groups": "[]", "exclude_user_groups": "[]",
        "sort_order": 0, "priority": 0, "weight": 1, "status": 1, "quota_limit": -1, "quota_used": 0,
        "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "",
        "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let live = ResolvedForward { is_cascade: true, target_type: "tencent_vod_video".into(), s2_fail_retry_max: 7, ..Default::default() };
    let mut original_channel = channel.clone();
    original_channel.base_url = "https://original.test".into();
    original_channel.api_key = "original".into();
    let original = AcceptedPollRoute {
        channel: original_channel,
        resolved: ResolvedForward { is_cascade: true, target_type: "volcengine".into(), ..Default::default() },
        model: "original-model".into(), upstream_task_id: upstream_task, stage: 1,
    };

    let mut s1 = cascade_prepare_poll(true, "{}", &channel, &live, tag, "gateway", "live-model").unwrap();
    original.overlay_s1(&mut s1);
    assert_eq!(s1.stage, 1);
    assert_eq!(s1.poll.channel.base_url, "https://original.test");
    assert_eq!(s1.poll.channel.api_key, "original");
    assert_eq!(s1.poll.resolved.target_type, "volcengine");
    assert_eq!(s1.poll.task_id.as_ref(), "S1-Original");
    assert_eq!(s1.poll.model.as_ref(), "original-model");

    let retired = original.s1_poll_only_rule(None, "{}").unwrap();
    let mut recovered = cascade_prepare_poll(true, "{}", &channel, &retired, tag, "gateway", "live-model").unwrap();
    original.overlay_s1(&mut recovered);
    assert_eq!(recovered.poll.channel.base_url, "https://original.test");
    assert_eq!(recovered.poll.task_id.as_ref(), "S1-Original");
    assert!(original.s1_poll_only_rule(Some(&live), "{}").is_none());
    assert!(original.s1_poll_only_rule(Some(&ResolvedForward::default()), "{}").is_some());
    assert!(original.s1_poll_only_rule(None, r#"{"stage2":{"id":"s2"}}"#).is_none());
    assert!(original.s1_poll_only_rule(None, r#"{"stage2":null}"#).is_none());
    assert!(original.s1_poll_only_rule(None, "{").is_none());

    let mut s2 = cascade_prepare_poll(true, r#"{"stage2":{"id":"s2"}}"#, &channel, &live, tag, "gateway", "live-model").unwrap();
    original.overlay_s1(&mut s2);
    assert_eq!(s2.stage, 2);
    assert_eq!(s2.poll.channel.base_url, "https://current.test");
    assert_eq!(s2.poll.resolved.target_type, "tencent_vod_video");
    assert_eq!(s2.poll.resolved.s2_fail_retry_max, 7);
    assert_eq!(s2.poll.task_id.as_ref(), "s2");
    assert_eq!(s2.poll.model.as_ref(), "live-model");
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn video_usage_refresh_requires_the_same_successful_task_and_safe_usage() {
    let evaluable = |raw: &str, status: &str| {
        let output = UpstreamPollOk {
            url: "https://example.com/tasks/original".into(),
            body: raw.into(),
            resp_json: serde_json::from_str(raw).unwrap(),
            task_status: status.into(),
        };
        super::poll_evidence::video_usage_refresh_sufficient("original", &output)
    };
    let success = r#"{"id":"original","status":"succeeded","content":{"video_url":"https://example.com/output.mp4"},"usage":{"completion_tokens":123,"total_tokens":123}}"#;
    assert!(evaluable(success, "succeeded"));
    assert!(!evaluable(success, "failed"));
    assert!(!evaluable(&success.replace("succeeded", "failed"), "succeeded"));
    assert!(!evaluable(&success.replace("original", "other"), "succeeded"));
    assert!(!evaluable(&success.replace("completion_tokens", "unrecognized").replace("total_tokens", "unrecognized_total"), "succeeded"));
    assert!(!evaluable(&success.replace("123", "2147483648"), "succeeded"));
    assert!(!evaluable(&success.replace("https://example.com/output.mp4", ""), "succeeded"));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_poll_result_encryption_binds_attempt_and_preserves_usage() {
    let attempt = uuid::Uuid::new_v4();
    let body = r#"{"id":"task","status":"succeeded","usage":{"total_tokens":123,"reference_tokens":47},"url":"https://signed.invalid/result"}"#;
    let result = super::UpstreamPollOk { url: "https://upstream.invalid/task".into(), body: body.into(), resp_json: serde_json::from_str(body).unwrap(), task_status: "succeeded".into() };
    let stored = super::poll_evidence::encrypt_result("test-key", attempt, &result).unwrap();
    assert!(!stored.contains("signed.invalid"));
    let recovered = super::poll_evidence::decrypt_result("test-key", attempt, &stored).unwrap();
    assert_eq!(recovered.body, body);
    assert_eq!(recovered.resp_json["usage"]["reference_tokens"], 47);
    assert_eq!(recovered.url, result.url);
    assert_eq!(recovered.task_status, result.task_status);
    assert!(super::poll_evidence::decrypt_result("test-key", uuid::Uuid::new_v4(), &stored).is_err());
    assert!(super::poll_evidence::decrypt_result("wrong-key", attempt, &stored).is_err());
    assert!(super::poll_evidence::encrypt_result("", attempt, &result).is_err());
    assert!(super::poll_evidence::decrypt_result("test-key", attempt, "v1:00:00").is_err());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_poll_ciphertext_cannot_swap_plan_and_result() {
    let attempt = uuid::Uuid::new_v4();
    let output = UpstreamPollOk { url: "registered_poll_plan_v1".into(), body: r#"{"task_id":"task"}"#.into(), resp_json: serde_json::json!({"task_id":"task"}), task_status: "plan".into() };
    let plan = super::poll_evidence::encrypt_envelope("test-key", attempt, &output, None, "plan").unwrap();
    assert!(super::poll_evidence::decrypt_result("test-key", attempt, &plan).is_err());
    assert!(super::poll_evidence::decrypt_envelope("test-key", attempt, &plan, None, "plan").is_ok());
    let result = super::poll_evidence::encrypt_result("test-key", attempt, &output).unwrap();
    assert!(super::poll_evidence::decrypt_envelope("test-key", attempt, &result, None, "plan").is_err());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_legacy_v1_without_kind_is_result_only() {
    use aes_gcm::{KeyInit, aead::{Aead, Payload}};
    use sha2::{Digest, Sha256};
    let attempt = uuid::Uuid::new_v4();
    let mut hash = Sha256::new();
    hash.update(b"tokensbyte-merchant-poll-v1:");
    hash.update(b"test-key");
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(&hash.finalize()).unwrap();
    let nonce = [7_u8; 12];
    let plain = serde_json::to_vec(&serde_json::json!({"version":1,"attempt_id":attempt,"url":"https://upstream.invalid/task","body":r#"{"status":"succeeded"}"#,"task_status":"succeeded"})).unwrap();
    let ciphertext = cipher.encrypt(aes_gcm::Nonce::from_slice(&nonce), Payload { msg: &plain, aad: attempt.as_bytes() }).unwrap();
    let stored = format!("v1:{}:{}", hex::encode(nonce), hex::encode(ciphertext));
    assert_eq!(super::poll_evidence::decrypt_result("test-key", attempt, &stored).unwrap().task_status, "succeeded");
    assert!(super::poll_evidence::decrypt_envelope("test-key", attempt, &stored, None, "plan").is_err());
    assert!(super::poll_evidence::decrypt_envelope("test-key", attempt, &stored, None, "cancel_target").is_err());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_poll_settlement_binding_rejects_replaced_usage() {
    let raw = r#"{"id":"upstream","status":"succeeded","usage":{"total_tokens":123}}"#;
    let output = UpstreamPollOk { url: "https://upstream.invalid/task".into(), body: raw.into(), resp_json: serde_json::from_str(raw).unwrap(), task_status: "succeeded".into() };
    let mut proof = super::poll_evidence::SettlementEvidence::from_result(uuid::Uuid::new_v4(), &output);
    assert!(proof.bind_inputs(r#"{"id":"gateway","status":"succeeded"}"#, &output.resp_json).is_ok());
    assert_eq!(proof.raw_body(), raw);
    let mut replaced = output.resp_json.clone();
    replaced["usage"]["total_tokens"] = serde_json::json!(1);
    assert!(proof.bind_inputs(raw, &replaced).is_err());
    assert!(proof.bind_inputs(raw, &serde_json::Value::Null).is_err());
}

#[test]
fn explicit_poll_progress_requires_vendor_state_and_request_identity() {
    for (vendor, body, expected) in [
        ("openai", r#"{"status":"queued"}"#, "pending"),
        ("volcengine", r#"{"status":"running"}"#, "in_progress"),
        ("kling_video", r#"{"code":0,"data":{"task_id":"task","task_status":"processing"}}"#, "in_progress"),
        ("minimax_video", r#"{"task_id":"task","status":"Preparing"}"#, "in_progress"),
        ("jimeng_video", r#"{"code":10000,"data":{"status":"in_queue"}}"#, "in_progress"),
        ("dashscope", r#"{"output":{"task_id":"task","task_status":"RUNNING"}}"#, "in_progress"),
        ("tencent_vod_video", r#"{"Response":{"TaskId":"task","Status":"PROCESSING"}}"#, "in_progress"),
        ("tencent_mps_video", r#"{"id":"task","status":"in_progress"}"#, "in_progress"),
        ("vidu", r#"{"state":"queueing"}"#, "pending"),
        ("atp_video", r#"{"status":"queued"}"#, "pending"),
        ("atp_video", r#"{"status":"running"}"#, "in_progress"),
        ("volcengine_media_enhance", r#"{"status":"in_progress"}"#, "in_progress"),
        ("fal_video", r#"{"request_id":"task","status":"IN_QUEUE"}"#, "pending"),
    ] { assert_eq!(super::explicit_poll_progress(vendor, "task", body), Some(expected), "{vendor}"); }
    for body in [r#"{}"#, r#"{"status":"unknown"}"#, r#"{"status":"not_found"}"#, r#"{"status":"new_vendor_state"}"#, r#"{"id":"other","status":"running"}"#, r#"{"status":"running","error":{"message":"failed"}}"#] {
        assert_eq!(super::explicit_poll_progress("openai", "task", body), None);
    }
    assert_eq!(super::explicit_poll_progress("kling_video", "task", r#"{"status":"queued"}"#), None);
    for adapter in ["gpt", "gemini", "gemini_image", "tencent_tokenhub_image", "tencent_tokenhub_v35_image", "custom_submit"] {
        assert_eq!(super::explicit_poll_progress(adapter, "task", r#"{"id":"task","status":"running"}"#), Some("in_progress"));
        assert_eq!(super::explicit_poll_progress(adapter, "task", r#"{"status":"queued"}"#), Some("pending"));
        assert_eq!(super::explicit_poll_progress(adapter, "task", r#"{"id":"other","status":"running"}"#), None);
        assert_eq!(super::explicit_poll_progress(adapter, "task", r#"{"status":"unknown"}"#), None);
        assert_eq!(super::explicit_poll_progress(adapter, "task", r#"{"data":{"status":"running"}}"#), None);
    }
    assert_eq!(super::explicit_poll_progress("atp_video", "task", r#"{"status":"expired"}"#), None);
    assert_eq!(super::explicit_poll_progress("atp_video", "task", r#"{"status":"processing"}"#), None);
    assert_eq!(super::explicit_poll_progress("openai", "", r#"{"status":"running"}"#), None);
    for (vendor, body) in [
        ("kling_video", r#"{"data":{"task_id":"other","task_status":"processing"}}"#),
        ("dashscope", r#"{"output":{"task_id":"other","task_status":"RUNNING"}}"#),
        ("fal_video", r#"{"request_id":"other","status":"IN_QUEUE"}"#),
        ("tencent_mps_video", r#"{"Response":{"TaskId":"other","Status":"PROCESSING"}}"#),
    ] { assert_eq!(super::explicit_poll_progress(vendor, "task", body), None); }
}

#[test]
fn merchant_poll_validates_vendor_task_ids_before_accepting_terminal_results() {
    for (vendor, body) in [
        ("kling_video", r#"{"data":[{"id":"135","status":"failed"}]}"#),
        ("tencent_vod_video", r#"{"Response":{"Status":"FINISH","AigcVideoTask":{"TaskId":"135","ErrCode":1}}}"#),
        ("jimeng_video", r#"{"code":50429,"data":{"taskCode":"135","status":"done"}}"#),
        ("volcengine", r#"{"id":135,"status":"failed"}"#),
    ] {
        assert!(super::runner::validate_poll_response_identity(vendor, "135", body).is_ok(), "{vendor}");
        assert!(super::runner::validate_poll_response_identity(vendor, "136", body).is_err(), "{vendor}");
    }
    for body in [
        r#"{"id":135.0,"status":"failed"}"#,
        r#"{"id":null,"status":"failed"}"#,
        r#"{"id":"135","task_id":"136","status":"failed"}"#,
    ] {
        assert!(super::runner::validate_poll_response_identity("volcengine", "135", body).is_err());
    }
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn s2_refund_requires_exact_terminal_failure_without_deliverable_media() {
    let eligible = |raw: &str| {
        super::poll_evidence::s2_terminal_failure_without_media(
            &serde_json::from_str(raw).unwrap(), "s2",
        )
    };
    assert!(eligible(r#"{"id":"s2","status":"failed","usage":{"total_tokens":42}}"#));
    assert!(!eligible(r#"{"id":"other","status":"failed"}"#));
    assert!(!eligible(r#"{"status":"failed"}"#));
    assert!(!eligible(r#"{"id":"s2","status":"expired"}"#));
    assert!(!eligible(r#"{"id":"s2","status":"failed","result":{"video_url":"https://example.invalid/result.mp4"}}"#));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn s2_success_followup_requires_the_original_task_and_a_deliverable_output() {
    let valid = |body: &str| {
        let response = UpstreamPollOk {
            url: "https://example.invalid/query".into(), body: body.into(),
            resp_json: serde_json::from_str(body).unwrap(), task_status: "succeeded".into(),
        };
        super::poll_evidence::s2_output_refresh_sufficient("original-s2", &response)
    };
    assert!(valid(r#"{"id":"original-s2","status":"succeeded","result":{"video_url":"https://example.invalid/s2.mp4"}}"#));
    assert!(!valid(r#"{"id":"another","status":"succeeded","result":{"video_url":"https://example.invalid/s2.mp4"}}"#));
    assert!(!valid(r#"{"id":"original-s2","status":"failed","result":{"video_url":"https://example.invalid/s2.mp4"}}"#));
    assert!(!valid(r#"{"id":"original-s2","status":"succeeded","result":{}}"#));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_refund_proof_requires_zero_usage_and_no_output() {
    for raw in [
        r#"{"status":"error","usage":{"total_tokens":0}}"#,
        r#"{"status":"cancelled","data":{"usage":{"total_tokens":"0"}}}"#,
        r#"{"status":"failed","duration":5,"usageMetadata":{"totalTokenCount":0}}"#,
    ] {
        assert!(super::poll_evidence::explicit_terminal_failure(&serde_json::from_str(raw).unwrap()));
    }
    for raw in [
        r#"{}"#, r#"{"status":"unknown"}"#, r#"{"status":"not_found"}"#, r#"{"status":"succeeded"}"#,
        r#"{"status":"timeout"}"#, r#"{"status":"expired"}"#, r#"{"status":"abort"}"#, r#"{"status":"fail"}"#,
        r#"{"status":"cancelled"}"#,
        r#"{"status":"failed","usage":{}}"#,
        r#"{"status":"failed","error":{"details":{"usage":{"total_tokens":0}}}}"#,
        r#"{"status":"failed","usage":{"total_tokens":0,"completion_tokens":1}}"#,
        r#"{"status":"failed","usage":{"total_tokens":0},"tool_usage":{"web_search":{"num_requests":1}}}"#,
        r#"{"status":"failed","usage":{"total_tokens":1}}"#,
        r#"{"status":"error","data":{"usage":{"input_tokens":"2"}}}"#,
        r#"{"status":"cancelled","usageMetadata":{"candidatesTokenCount":3}}"#,
        r#"{"status":"failed","usage":{"reference_tokens":4}}"#,
        r#"{"status":"failed","usage":{"duration":5}}"#,
        r#"{"status":"failed","usage":{"total_tokens":0},"data":[{"url":"https://example.invalid/image.png"}]}"#,
    ] {
        assert!(!super::poll_evidence::explicit_terminal_failure(&serde_json::from_str(raw).unwrap()));
    }
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn ordinary_merchant_task_failure_refunds_without_requiring_a_usage_report() {
    let eligible = |raw| super::poll_evidence::terminal_failure_without_output(
        &serde_json::from_str(raw).unwrap(),
    );
    assert!(eligible(r#"{"id":"task","status":"failed","error":{"message":"failed"}}"#));
    assert!(eligible(r#"{"id":"task","status":"failed","usage":{"total_tokens":4}}"#));
    assert!(!eligible(r#"{"id":"task","status":"expired"}"#));
    assert!(!eligible(r#"{"id":"task","status":"failed","data":[{"url":"https://example.invalid/image.png"}]}"#));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn fal_nonterminal_evidence_requires_exact_identity_and_status() {
    let body = r#"{"request_id":"task","status":"IN_QUEUE","queue_position":0}"#;
    let pending = super::poll_evidence::fal_nonterminal_evidence("task", body).unwrap();
    assert_eq!(pending.status, "pending");
    assert_eq!(pending.response_bytes, body.len() as i64);
    assert_eq!(pending.response_sha256.len(), 64);
    assert_eq!(super::poll_evidence::fal_nonterminal_evidence("task", r#"{"request_id":"task","status":"IN_PROGRESS"}"#).unwrap().status, "in_progress");
    for body in [
        r#"{}"#, r#"{"request_id":"other","status":"IN_QUEUE"}"#,
        r#"{"request_id":"task","status":""}"#, r#"{"request_id":"task","status":"COMPLETED"}"#,
        r#"{"request_id":"task","status":"IN_QUEUE","error":"failed"}"#,
        r#"{"request_id":"task","status":"IN_PROGRESS","error_type":"cancelled"}"#,
        r#"{"request_id":"task","status":"IN_QUEUE","data":{"status":"done"},"code":10000}"#,
        r#"{"request_id":"task","status":"IN_QUEUE","status":"IN_PROGRESS"}"#,
        r#"{"request_id":"task","request_id":"task","status":"IN_QUEUE"}"#,
    ] { assert!(super::poll_evidence::fal_nonterminal_evidence("task", body).is_none()); }
    assert!(super::poll_evidence::fal_nonterminal_evidence("", body).is_none());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_s1_usage_excerpt_keeps_numbers_only() {
    let excerpt = super::merchant_s1_usage_excerpt(r#"{"usage":{"prompt_tokens":3,"completion_tokens":4},"url":"https://signed.example/a","duration":"2"}"#);
    assert_eq!(excerpt, "usage.prompt_tokens=3;usage.completion_tokens=4");
    assert!(super::merchant_s1_usage_excerpt("not-json").is_empty());
    assert!(super::merchant_s1_usage_excerpt(r#"{"url":"https://signed.example/a","note":"prompt_tokens"}"#).is_empty());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_fal_requires_exact_nonnegative_reference_tokens() {
    use super::settle::merchant_fal_reference_tokens;
    assert_eq!(merchant_fal_reference_tokens(&serde_json::json!({"reference_tokens": 5472})), Some(5472));
    assert_eq!(merchant_fal_reference_tokens(&serde_json::json!({"reference_tokens": 0})), Some(0));
    for value in [serde_json::json!({}), serde_json::json!({"reference_tokens": -1}), serde_json::json!({"reference_tokens": 1.5}), serde_json::json!({"reference_tokens": "5472"}), serde_json::json!({"reference_tokens": 9007199254740992_i64})] {
        assert_eq!(merchant_fal_reference_tokens(&value), None);
    }
    let features: crate::relay::usage_extractor::ExtractedFeatures = serde_json::from_value(serde_json::json!({"fal_reference_tokens": 5472})).unwrap();
    assert_eq!(features.fal_reference_tokens, None);
    let features = crate::relay::usage_extractor::ExtractedFeatures { fal_reference_tokens: Some(5472), ..Default::default() };
    assert_eq!(serde_json::to_value(features).unwrap()["fal_reference_tokens"], 5472);
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_token_task_requires_positive_parsed_usage() {
    let empty = crate::relay::usage_extractor::UsageTokens::default();
    assert!(!super::settle::merchant_task_usage_sufficient("tokens", &empty));
    let measured = crate::relay::usage_extractor::parse_merchant_usage(r#"{"task":{"usage":{"total_tokens":123}}}"#).unwrap();
    assert!(super::settle::merchant_task_usage_sufficient("tokens", &measured));
    assert!(super::settle::merchant_task_usage_sufficient("requests", &empty));
    assert!(super::settle::merchant_task_usage_sufficient("duration", &empty));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_successful_video_without_usage_can_be_delivered_with_money_frozen() {
    let body = r#"{"id":"rvid-test","status":"succeeded","content":{"video_url":"https://example.invalid/video.mp4"},"resolution":"480p","duration":4}"#;
    let response: serde_json::Value = serde_json::from_str(body).unwrap();
    let output = super::UpstreamPollOk { url: "https://example.invalid/tasks/rvid-test".into(), body: body.into(), task_status: "succeeded".into(), resp_json: response.clone() };
    let mut proof = super::poll_evidence::SettlementEvidence::from_result(uuid::Uuid::new_v4(), &output);
    let usage = crate::relay::usage_extractor::parse_merchant_usage(body).unwrap();
    assert!(!super::settle::merchant_task_usage_sufficient("tokens", &usage));
    assert!(!proof.allow_video_delivery_pending_usage(body, &response, 0, "视频"));
    proof.bind_inputs(body, &response).unwrap();
    assert!(proof.allow_video_delivery_pending_usage(body, &response, 0, "视频"));
    assert!(proof.delivery_pending_usage());
    proof.clear_delivery_pending_usage();
    assert!(!proof.delivery_pending_usage());
    for (stage, category) in [(1, "视频"), (2, "视频"), (0, "图片")] {
        assert!(!proof.allow_video_delivery_pending_usage(body, &response, stage, category));
    }
    assert!(!proof.allow_video_delivery_pending_usage("{}", &response, 0, "视频"));
    assert!(!proof.allow_video_delivery_pending_usage(body, &serde_json::json!({}), 0, "视频"));
    proof.bind_inputs(body, &response).unwrap();
    assert!(!proof.delivery_pending_usage());
    for (status, raw) in [
        ("in_progress", body),
        ("failed", body),
        ("succeeded", r#"{"status":"succeeded"}"#),
    ] {
        let value = serde_json::from_str(raw).unwrap();
        let output = super::UpstreamPollOk { url: "mock".into(), body: raw.into(), task_status: status.into(), resp_json: value };
        let mut proof = super::poll_evidence::SettlementEvidence::from_result(uuid::Uuid::new_v4(), &output);
        proof.bind_inputs(raw, &output.resp_json).unwrap();
        assert!(!proof.allow_video_delivery_pending_usage(raw, &output.resp_json, 0, "视频"));
    }
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_video_prompt_uses_frozen_cascade_multiplier() {
    let tag = r#"{"cascade":{"resolution":"1080p","skip_s2":true,"merchant_pricing":{"resolution":"1080p","multiplier":2.0}}}"#;
    let features = r#"{"locked_cascade_pricing":{"resolution":"1080p","multiplier":2.0}}"#;
    let mut multipliers = std::collections::HashMap::new();
    multipliers.insert("1080p".to_string(), 2.0);
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(10, 20, 0, "", "", &multipliers), Some(10));
    for stage in [1, 2] {
        assert_eq!(super::settle::merchant_video_prompt_for_settlement(10, 20, stage, tag, features, &multipliers), Some(20));
    }
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(10, i32::MAX - 19, 1, tag, features, &multipliers), None);
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(i32::MAX, 0, 2, tag, features, &multipliers), None);
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(10, 20, 1, tag, "{}", &multipliers), None);
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(10, 20, 1, &tag.replace("true", "false"), features, &multipliers), None);
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(0, 20, 2, tag, features, &multipliers), Some(0));
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(0, 20, 2, tag, "{}", &multipliers), None);
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(0, 20, 1, &tag.replace("true", "false"), features, &multipliers), None);
    multipliers.clear();
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(10, 20, 2, tag, features, &multipliers), None);
    let tiny_tag = tag.replace("2.0", "0.1");
    let tiny_features = features.replace("2.0", "0.1");
    multipliers.insert("1080p".to_string(), 0.1);
    assert_eq!(super::settle::merchant_video_prompt_for_settlement(1, 20, 2, &tiny_tag, &tiny_features, &multipliers), None);
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_fal_reference_meter_cannot_drop_below_frozen_input() {
    let frozen = crate::relay::usage_extractor::ExtractedFeatures { image_ref_count: Some(6), video_ref_seconds: Some(2.4), ..Default::default() };
    let lower_images = crate::relay::usage_extractor::ExtractedFeatures { image_ref_count: Some(1), video_ref_seconds: Some(2.4), ..Default::default() };
    let lower_seconds = crate::relay::usage_extractor::ExtractedFeatures { image_ref_count: Some(6), video_ref_seconds: Some(2.0), ..Default::default() };
    let matching = crate::relay::usage_extractor::ExtractedFeatures { image_ref_count: Some(6), video_ref_seconds: Some(2.4), ..Default::default() };
    assert!(!super::settle::merchant_fal_reference_consistent(&frozen, &lower_images));
    assert!(!super::settle::merchant_fal_reference_consistent(&frozen, &lower_seconds));
    assert!(!super::settle::merchant_fal_reference_consistent(&frozen, &Default::default()));
    assert!(super::settle::merchant_fal_reference_consistent(&frozen, &matching));
    let frozen_audio = crate::relay::usage_extractor::ExtractedFeatures { audio_ref_seconds: Some(3.0), ..Default::default() };
    let lower_audio = crate::relay::usage_extractor::ExtractedFeatures { audio_ref_seconds: Some(2.0), ..Default::default() };
    let equal_audio = crate::relay::usage_extractor::ExtractedFeatures { audio_ref_seconds: Some(3.0), ..Default::default() };
    assert!(!super::settle::merchant_fal_reference_consistent(&frozen_audio, &lower_audio));
    assert!(!super::settle::merchant_fal_reference_consistent(&frozen_audio, &Default::default()));
    assert!(super::settle::merchant_fal_reference_consistent(&frozen_audio, &equal_audio));
    let stored = Some(serde_json::to_string(&frozen).unwrap());
    let response = serde_json::json!({"usage": {"input_images": 1, "input_seconds": 2.0}});
    let (merged, _) = super::settle::build_poll_settlement_features(stored.as_deref().unwrap(), &response, &response.to_string(), "视频", false);
    assert!(!super::settle::merchant_fal_reference_consistent(&frozen, &merged));
}

#[test]
fn settlement_duration_default_can_be_disabled_for_merchant_rules() {
    let response = serde_json::json!({});
    let (merchant, _) = super::settle::build_poll_settlement_features("", &response, "{}", "视频", false);
    let (platform, _) = super::settle::build_poll_settlement_features("", &response, "{}", "视频", true);
    assert_eq!(merchant.duration_seconds, None);
    assert_eq!(platform.duration_seconds, Some(5.0));
    let submitted = Some(r#"{"duration_seconds":10.0}"#.to_owned());
    let success = serde_json::json!({"id":"task","status":"succeeded","data":[{"url":"https://example.invalid/video.mp4"}]});
    let (merchant, _) = super::settle::build_poll_settlement_features(submitted.as_deref().unwrap(), &success, &success.to_string(), "视频", false);
    let (platform, _) = super::settle::build_poll_settlement_features(submitted.as_deref().unwrap(), &success, &success.to_string(), "视频", true);
    assert_eq!(merchant.duration_seconds, None);
    assert_eq!(platform.duration_seconds, Some(10.0));
    let response = serde_json::json!({"result": {"duration": 8.0}});
    let (merchant, _) = super::settle::build_poll_settlement_features(submitted.as_deref().unwrap(), &response, "{}", "视频", false);
    assert_eq!(merchant.duration_seconds, Some(8.0));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_cascade_scales_charge_and_cost_together() {
    let mut price = crate::relay::usage_extractor::MerchantSettlementPrice { charge: 3.0, base_cost: 2.0, rule_snapshot: None };
    let mut ratios = std::collections::HashMap::new();
    ratios.insert("1080p".to_string(), 1.5);
    assert!(super::settle::scale_merchant_settlement(&mut price, &ratios, "1080p"));
    assert_eq!((price.charge, price.base_cost), (4.5, 3.0));
    ratios.insert("1080p".to_string(), f64::INFINITY);
    assert!(!super::settle::scale_merchant_settlement(&mut price, &ratios, "1080p"));
    assert_eq!((price.charge, price.base_cost), (4.5, 3.0));
    for multiplier in [f64::NAN, 0.0, -1.0, 1e-12] {
        ratios.insert("1080p".to_string(), multiplier);
        assert!(!super::settle::scale_merchant_settlement(&mut price, &ratios, "1080"));
        assert_eq!((price.charge, price.base_cost), (4.5, 3.0));
    }
    ratios.insert("1080p".to_string(), 1.0000000009);
    let mut precise = crate::relay::usage_extractor::MerchantSettlementPrice { charge: 10000.0, base_cost: 8000.0, rule_snapshot: None };
    assert!(super::settle::scale_merchant_settlement(&mut precise, &ratios, "1080p"));
    assert_eq!((precise.charge, precise.base_cost), (10000.000009, 8000.000007));
    ratios.insert("1080p".to_string(), 0.9999999991);
    let mut precise = crate::relay::usage_extractor::MerchantSettlementPrice { charge: 10000.0, base_cost: 8000.0, rule_snapshot: None };
    assert!(super::settle::scale_merchant_settlement(&mut precise, &ratios, "1080p"));
    assert_eq!((precise.charge, precise.base_cost), (9999.999991, 7999.999993));
}

#[test]
fn test_poll_429_json_rate_limit_must_retry() {
    let body = r#"{"error":{"message":"Rate limit reached","type":"rate_limit_error","code":"rate_limit_exceeded"}}"#;
    let res = poll_non_2xx_result("http://api.test/poll".to_string(), 429, body.to_string());
    assert!(res.is_err(), "429 速率限制必须走传输重试（Err），不得误判为业务终态结案");
    let (code, retryable) = res.unwrap_err().classify();
    assert_eq!(code, 429);
    assert!(retryable);
}

#[test]
fn test_poll_5xx_json_transient_error_must_retry() {
    let body = r#"{"error":{"code":500,"message":"internal server error"}}"#;
    let res = poll_non_2xx_result("http://api.test/poll".to_string(), 500, body.to_string());
    assert!(res.is_err(), "500 临时抖动必须走传输重试（Err），不得提前终态结案退款");
    let (code, retryable) = res.unwrap_err().classify();
    assert_eq!(code, 500);
    assert!(retryable);
}

#[test]
fn test_poll_explicit_failed_status_settles_even_on_5xx() {
    let body = r#"{"id":"task-1","status":"failed","error":{"message":"content violation"}}"#;
    let res = poll_non_2xx_result("http://api.test/poll".to_string(), 500, body.to_string());
    assert!(res.is_ok(), "显式带 status: failed 的响应必须直接作为终态成功结案返回");
    let (_url, out_body) = res.unwrap();
    assert!(out_body.contains(r#""status":"failed""#));
}

#[test]
fn test_poll_5xx_with_embedded_4xx_business_code_settles() {
    let body = r#"{"error":{"code":"400","message":"prompt must not be empty"}}"#;
    let res = poll_non_2xx_result("http://api.test/poll".to_string(), 500, body.to_string());
    assert!(res.is_ok(), "老网关以 500 透出的 400 业务错误必须作为终态结案退款，避免死锁");
    let (_url, out_body) = res.unwrap();
    assert!(out_body.contains(r#""status":"failed""#));

    // 验证大驼峰业务错误码（如 InvalidParameter）同样能够在 500 下作为终态结案退款，避免死锁
    let body_camel = r#"{"error":{"code":"InvalidParameter","message":"prompt invalid"}}"#;
    let res_camel = poll_non_2xx_result("http://api.test/poll".to_string(), 500, body_camel.to_string());
    assert!(res_camel.is_ok(), "老网关以 500 透出的大驼峰业务错误码必须作为终态结案退款");
    let (_url, out_camel) = res_camel.unwrap();
    assert!(out_camel.contains(r#""status":"failed""#));
}

#[test]
fn test_poll_401_403_auth_error_must_retry_never_refund() {
    for (http, code, msg) in [
        (401, "invalid_api_key", "Invalid API Key"),
        (403, "forbidden", "API key disabled"),
    ] {
        let body = format!(r#"{{"error":{{"message":"{msg}","code":"{code}"}}}}"#);
        let res = poll_non_2xx_result("http://api.test/poll".to_string(), http, body);
        assert!(
            res.is_err(),
            "轮询 HTTP {http} 鉴权错误必须走重试（Err），绝不可误判为任务终态失败退费"
        );
        let (status, retryable) = res.unwrap_err().classify();
        assert_eq!(status, http);
        assert!(retryable);
    }

    // 老网关用 HTTP 500 包装 401 鉴权错误时同样必须走重试，不可误退费
    let wrapped = r#"{"error":{"code":"401","message":"Invalid API Key"}}"#;
    let res = poll_non_2xx_result("http://api.test/poll".to_string(), 500, wrapped.to_string());
    assert!(res.is_err(), "500 内嵌 401 鉴权码同样必须走重试");
    assert!(res.unwrap_err().classify().1);
}

#[test]
fn test_poll_4xx_business_error_still_settles() {
    let body = r#"{"error":{"message":"task not found","code":"not_found"}}"#;
    let res = poll_non_2xx_result("http://api.test/poll".to_string(), 404, body.to_string());
    assert!(res.is_ok(), "常规 404 业务错误必须作为终态结案退款");
    let (_url, out_body) = res.unwrap();
    assert!(out_body.contains(r#""status":"failed""#));
}

#[test]
fn merchant_poll_requires_explicit_failed_status() {
    let query_error = r#"{"error":{"message":"task not found","code":"not_found"}}"#;
    assert!(super::runner::poll_non_2xx_result_with_policy("http://api.test/poll".into(), 404, query_error.into(), true).is_err());
    let failed = r#"{"status":"failed","error":{"message":"task failed"}}"#;
    assert!(super::runner::poll_non_2xx_result_with_policy("http://api.test/poll".into(), 404, failed.into(), true).is_ok());
}

#[test]
fn missing_rule_never_settles_below_frozen_pre_deduction() {
    // 无规则兜底算出 0.0012，低于预扣 5.0：按预扣结算，不退款
    let (cost, detail) = settle_cost_without_rule(0.0012, "无规则默认计费".to_string(), 5.0);
    assert_eq!(cost, 5.0);
    assert!(detail.starts_with("计费模板失效，按预扣金额"));
    assert!(detail.contains("无规则默认计费"));

    // 兜底算出的费用已不低于预扣：保持原值与原明细
    let (cost, detail) = settle_cost_without_rule(8.0, "明细".to_string(), 5.0);
    assert_eq!(cost, 8.0);
    assert_eq!(detail, "明细");

    // 无预扣记录：无从保底，保持原值
    let (cost, _) = settle_cost_without_rule(0.5, "明细".to_string(), 0.0);
    assert_eq!(cost, 0.5);
}

#[test]
fn test_ensure_client_async_failed_single_pass() {
    // 1. 已有 failed JSON + 数字 HTTP 错误码被真实状态码覆盖 + 上游 id 替换为对外 task_id
    let formatted = r#"{"id":"up-99","status":"failed","error":{"code":"500","message":"rate limit"}}"#;
    let out = ensure_client_async_failed(
        "/v1/tasks/cgt-1",
        "视频",
        "cgt-1",
        formatted,
        formatted,
        Some(429),
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["id"], "cgt-1");
    assert_eq!(v["status"], "failed");
    assert_eq!(v["error"]["code"], "429");

    // 2. 语义错误码（非纯数字 4xx/5xx）保持不变，仅修正 task_id
    let semantic = r#"{"id":"up-88","status":"failed","error":{"code":"PolicyViolation","message":"blocked"}}"#;
    let out2 = ensure_client_async_failed(
        "/v1/tasks/cgt-2",
        "视频",
        "cgt-2",
        semantic,
        semantic,
        Some(400),
    );
    let v2: serde_json::Value = serde_json::from_str(&out2).unwrap();
    assert_eq!(v2["id"], "cgt-2");
    assert_eq!(v2["error"]["code"], "PolicyViolation");

    // 3. 空 formatted（如 cache.rs 非 JSON 失败日志）直接走兜底构造
    let out3 = ensure_client_async_failed(
        "/v1/tasks/cgt-3",
        "视频",
        "cgt-3",
        "",
        "upstream gateway timeout",
        Some(504),
    );
    let v3: serde_json::Value = serde_json::from_str(&out3).unwrap();
    assert_eq!(v3["id"], "cgt-3");
    assert_eq!(v3["status"], "failed");
    assert_eq!(v3["error"]["code"], "504");

    // 4. 上游中文欠费与预扣单价文案：屏蔽上游 402 与内部采购单价，对外统一收口为 502 生成失败
    let arrears_json = r#"{"id":"cgt-up","status":"failed","error":{"code":"402","message":"账户余额不足，视频生成按秒预扣冻结：1元/秒 × 10秒 = 10元"}}"#;
    let out4 = ensure_client_async_failed(
        "/v1/video/generations/cgt-4",
        "视频",
        "cgt-4",
        arrears_json,
        arrears_json,
        Some(402),
    );
    let v4: serde_json::Value = serde_json::from_str(&out4).unwrap();
    assert_eq!(v4["id"], "cgt-4");
    assert_eq!(v4["status"], "failed");
    assert_eq!(v4["error"]["code"], "502");
    assert_eq!(v4["error"]["message"], "生成失败");

    // 5. 原生路由透传 failed JSON 中的裸域名同样脱敏
    let native_err = r#"{"id":"up-5","status":"failed","error":{"code":"403","message":"Not Allowed For relay.example.com"}}"#;
    let out5 = ensure_client_async_failed(
        "/api/v3/contents/generations/tasks/cgt-5",
        "视频",
        "cgt-5",
        native_err,
        native_err,
        Some(403),
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&out5).unwrap()["error"]["message"],
        "Not Allowed For ***"
    );
}
#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_task_refund_uses_locked_amount_and_is_atomic_under_race() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).connect(&url).await.unwrap();
    let schema = format!("merchant_refund_{}", ulid::Ulid::new().to_string().to_lowercase());
    sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_ark_settlements (source_log_id BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_cascade_s1_observations (log_id BIGINT NOT NULL, user_id TEXT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_task_poll_claims (log_id BIGINT PRIMARY KEY, attempt_id UUID NOT NULL UNIQUE)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_billing_receipts (log_id BIGINT PRIMARY KEY, merchant_id BIGINT NOT NULL DEFAULT 1, state BIGINT NOT NULL, accepted_poll_route TEXT)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.logs_archive (id BIGINT PRIMARY KEY)")).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("CREATE TABLE {schema}.mc_ark_submission_intents (id BIGINT PRIMARY KEY, source_log_id BIGINT NOT NULL, state TEXT NOT NULL); CREATE TABLE {schema}.mc_ark_intent_poll_routes (intent_id BIGINT PRIMARY KEY)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.channel_quota_reservation_attempts (log_id BIGINT NOT NULL, attempt_no BIGINT NOT NULL, expected_channel_id BIGINT NOT NULL, expected_config_id BIGINT NOT NULL, expected_amount DOUBLE PRECISION NOT NULL, protocol_version BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_manual_refunds (log_id BIGINT PRIMARY KEY)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.logs (id BIGINT PRIMARY KEY, merchant_id BIGINT NOT NULL, user_id TEXT NOT NULL, model_mid TEXT NOT NULL, cost DOUBLE PRECISION NOT NULL, pre_deduct_gift DOUBLE PRECISION NOT NULL, token_id BIGINT, channel_id BIGINT, channel_config_id BIGINT, pre_deduct_voucher DOUBLE PRECISION NOT NULL DEFAULT 0, coupon_deduct DOUBLE PRECISION NOT NULL DEFAULT 0, merchant_base_cost DOUBLE PRECISION NOT NULL DEFAULT 0, merchant_profit DOUBLE PRECISION NOT NULL DEFAULT 0, status_code BIGINT NOT NULL DEFAULT 200, billing_detail TEXT NOT NULL, billing_features TEXT NOT NULL DEFAULT '{{}}', response_content TEXT NOT NULL DEFAULT '', error_message TEXT, is_completed BIGINT NOT NULL DEFAULT 0, latency_ms BIGINT NOT NULL DEFAULT 0, plugin_tag TEXT, created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP, task_id TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT 'model')")).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("ALTER TABLE {schema}.logs ADD COLUMN team_id BIGINT NOT NULL DEFAULT 0, ADD COLUMN voucher_count_deduct BIGINT NOT NULL DEFAULT 0, ADD COLUMN mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0, ADD COLUMN mc_image_ref_conflict BIGINT NOT NULL DEFAULT 0; CREATE TABLE {schema}.mc_token_quota_reservations (log_id BIGINT PRIMARY KEY)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.users (id TEXT PRIMARY KEY, balance DOUBLE PRECISION NOT NULL, gift_balance DOUBLE PRECISION NOT NULL, merchant_id BIGINT NOT NULL DEFAULT 0, timezone TEXT, mc_quota_timezone_revision BIGINT NOT NULL DEFAULT 0, updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP)")).execute(&pool).await.unwrap();
    #[cfg(feature = "plugin_comfyui")]
    {
        sqlx::raw_sql(&format!("CREATE TABLE {schema}.mc_cascade_media_manifests (log_id BIGINT, merchant_id BIGINT, user_id TEXT, gateway_task_id TEXT, protocol_version BIGINT); CREATE TABLE {schema}.mc_cascade_media_operations (operation_id UUID, log_id BIGINT, phase TEXT); CREATE TABLE {schema}.mc_cascade_media_operation_results (operation_id UUID, outcome TEXT, created_at TIMESTAMPTZ); CREATE TABLE {schema}.mc_cascade_media_operation_tools (operation_id UUID, source_type TEXT); CREATE TABLE {schema}.mc_cascade_media_artifacts (operation_id UUID); CREATE TABLE {schema}.mc_cascade_media_applications (operation_id UUID)")).execute(&pool).await.unwrap();
        sqlx::query(&format!("CREATE TABLE {schema}.comfyui_request_queue (id BIGINT, log_id BIGINT, server_id BIGINT, prompt_id TEXT, status TEXT, error_message TEXT, finished_at TIMESTAMPTZ, created_at TIMESTAMPTZ DEFAULT now(), admitted_at TIMESTAMPTZ, mc_submit_started BIGINT NOT NULL DEFAULT 0, mc_submit_token UUID, mc_submit_route BYTEA, mc_recovered_at TIMESTAMPTZ, mc_submit_guard_version BIGINT NOT NULL DEFAULT 0, mc_delivery_review BIGINT NOT NULL DEFAULT 0, mc_delivery_review_at TIMESTAMPTZ, mc_delivery_review_task_id TEXT, mc_audit_submit_started BIGINT NOT NULL DEFAULT 0, mc_audit_guard_version BIGINT NOT NULL DEFAULT 0, mc_video_audit_snapshot BIGINT, mc_accept_guard_version BIGINT NOT NULL DEFAULT 0, mc_cancel_recovery BIGINT NOT NULL DEFAULT 0)")).execute(&pool).await.unwrap();
        sqlx::query(&format!("CREATE TABLE {schema}.comfyui_jobs (log_id BIGINT PRIMARY KEY, queue_id BIGINT, output_url TEXT, debug_error TEXT NOT NULL DEFAULT '', task_id TEXT NOT NULL DEFAULT '', server_id BIGINT NOT NULL DEFAULT 0, workflow_id BIGINT NOT NULL DEFAULT 1, content_audit_task_id TEXT NOT NULL DEFAULT '')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("CREATE TABLE {schema}.content_security_logs (id BIGSERIAL PRIMARY KEY, source TEXT NOT NULL, media_type TEXT NOT NULL, status TEXT NOT NULL, vendor_task_id TEXT NOT NULL, comfyui_relay_log_id BIGINT UNIQUE, request_payload TEXT, suggestion TEXT NOT NULL DEFAULT '', label TEXT NOT NULL DEFAULT '', sub_label TEXT NOT NULL DEFAULT '', score BIGINT NOT NULL DEFAULT 0)")).execute(&pool).await.unwrap();
        sqlx::query(&format!("CREATE TABLE {schema}.mc_comfyui_review_events (log_id BIGINT NOT NULL, merchant_id BIGINT NOT NULL, user_id TEXT NOT NULL, queue_id BIGINT NOT NULL, server_id BIGINT, prompt_id TEXT NOT NULL, task_id TEXT NOT NULL, kind TEXT NOT NULL, fingerprint TEXT NOT NULL, UNIQUE (log_id, queue_id, kind, fingerprint))")).execute(&pool).await.unwrap();
    }
    sqlx::query(&format!("CREATE TABLE {schema}.settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, mc_quota_site_revision BIGINT NOT NULL DEFAULT 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.settings (key, value) VALUES ('site_settings', '{{}}')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_profit_events (id BIGSERIAL PRIMARY KEY, merchant_id BIGINT NOT NULL, source_log_id BIGINT NOT NULL, state_version BIGINT NOT NULL, source_user_id TEXT, model_mid TEXT NOT NULL, charge DOUBLE PRECISION NOT NULL, base_cost DOUBLE PRECISION NOT NULL, profit DOUBLE PRECISION NOT NULL, event_type TEXT NOT NULL DEFAULT 'sale', UNIQUE (source_log_id, state_version))")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, merchant_base_cost, merchant_profit, billing_detail) VALUES (2, 1, 'user', 'model', 2.0, 0.5, 1.0, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.users (id, balance, gift_balance) VALUES ('user', 8.0, 0.0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 2, 1, 'model', 2.0, 1.0, 0.5)")).execute(&pool).await.unwrap();

    async fn refund(pool: &sqlx::PgPool, schema: &str, rollback: bool) -> Result<bool, sqlx::Error> {
        let mut tx = pool.begin().await?;
        sqlx::query(&format!("SET LOCAL search_path TO {schema}")).execute(&mut *tx).await?;
        let (_, cost, gift, _, _, _, _) = super::settle::lock_merchant_refund(&mut tx, 2).await?.unwrap();
        let terminal_body = r#"{"id":"task","status":"failed"}"#;
        if super::settle::cas_task_refund(&mut tx, 2, 400, "已退回", None, Some(terminal_body)).await?.is_none() { return Ok(false); }
        crate::api::plugins::merchant_center::profits::reverse_log_profit(&mut tx, 2).await
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let (cash, gift) = crate::money::wallet_refund_parts(cost, gift, 0.0);
        sqlx::query("UPDATE users SET balance = balance + $1, gift_balance = gift_balance + $2 WHERE id = 'user'")
            .bind(cash).bind(gift).execute(&mut *tx).await?;
        if rollback { tx.rollback().await?; } else { tx.commit().await?; }
        Ok(true)
    }
    assert!(refund(&pool, &schema, true).await.unwrap());
    let rolled_back_body: String = sqlx::query_scalar(&format!("SELECT response_content FROM {schema}.logs WHERE id = 2"))
        .fetch_one(&pool).await.unwrap();
    assert!(rolled_back_body.is_empty());
    let before: (f64, f64, i64) = sqlx::query_as(&format!("SELECT cost, (SELECT balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events) FROM {schema}.logs WHERE id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(before, (2.0, 8.0, 1));
    let (a, b) = tokio::join!(refund(&pool, &schema, false), refund(&pool, &schema, false));
    assert_ne!(a.unwrap(), b.unwrap());
    let committed_body: String = sqlx::query_scalar(&format!("SELECT response_content FROM {schema}.logs WHERE id = 2"))
        .fetch_one(&pool).await.unwrap();
    assert_eq!(committed_body, r#"{"id":"task","status":"failed"}"#);
    let after: (f64, f64, f64, f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT cost, merchant_base_cost, merchant_profit, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events), (SELECT SUM(profit) FROM {schema}.mc_profit_events) FROM {schema}.logs WHERE id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(after, (0.0, 0.0, 0.0, 9.5, 0.5, 2, 0.0));

    // Exercise the production refund entry point with stale caller amounts and two concurrent callers.
    sqlx::query(&format!("UPDATE {schema}.logs SET cost = 2.0, pre_deduct_gift = 0.5, merchant_base_cost = 1.0, merchant_profit = 0.5, billing_detail = '预扣冻结', status_code = 200, is_completed = 0 WHERE id = 2")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8.0, gift_balance = 0.0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 2, 3, 'model', 2.0, 1.0, 0.5)")).execute(&pool).await.unwrap();
    let search_path = schema.clone();
    let test_pool = sqlx::postgres::PgPoolOptions::new().max_connections(3).after_connect(move |conn, _| {
        let sql = format!("SET search_path TO {search_path}");
        Box::pin(async move { sqlx::query(&sql).execute(conn).await?; Ok(()) })
    }).connect(&url).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: test_pool },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "merchant-test-key".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    sqlx::query(&format!("CREATE TABLE {schema}.mc_task_quota_period_snapshots (log_id BIGINT PRIMARY KEY, token_id BIGINT NOT NULL, channel_id BIGINT NOT NULL, config_id BIGINT NOT NULL, token_day TEXT, token_week TEXT, token_month TEXT, channel_day TEXT, channel_week TEXT, channel_month TEXT, config_day TEXT, config_week TEXT, config_month TEXT, token_timezone TEXT, site_timezone TEXT, config_reset_hour BIGINT, config_reset_minute BIGINT, config_reset_cooldown BIGINT, token_timezone_revision BIGINT, site_timezone_revision BIGINT, config_reset_revision BIGINT, token_total_epoch BIGINT, token_daily_epoch BIGINT, token_weekly_epoch BIGINT, token_monthly_epoch BIGINT, channel_total_epoch BIGINT, channel_daily_epoch BIGINT, channel_weekly_epoch BIGINT, channel_monthly_epoch BIGINT, config_total_epoch BIGINT, config_daily_epoch BIGINT, config_weekly_epoch BIGINT, config_monthly_epoch BIGINT)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_quota_epoch_reviews (log_id BIGINT NOT NULL, merchant_id BIGINT NOT NULL, user_id TEXT NOT NULL, source TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY (log_id, merchant_id, user_id, source))")).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("ALTER TABLE {schema}.mc_task_quota_period_snapshots ADD COLUMN settlement_origin TEXT NOT NULL DEFAULT 'legacy'; CREATE TABLE {schema}.mc_async_final_quota_evidence (LIKE {schema}.mc_task_quota_period_snapshots INCLUDING DEFAULTS, original_amount DOUBLE PRECISION NOT NULL, supplemental_amount DOUBLE PRECISION NOT NULL)")).execute(&pool).await.unwrap();
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let user_tz = crate::api::date_helper::resolve_user_timedisplay_name(&state.db, "user").await;
    sqlx::query(&format!("UPDATE {schema}.users SET timezone = $1 WHERE id = 'user'")).bind(&user_tz).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.settings SET value = $1 WHERE key = 'site_settings'"))
        .bind(serde_json::json!({"default_timezone": site_tz.as_ref()}).to_string()).execute(&pool).await.unwrap();
    let (user_day, user_week, user_month) = crate::models::quota_period_keys(&user_tz);
    let (day, week, month) = crate::models::quota_period_keys(&site_tz);
    let config_day = crate::time_system::quota_day_key_with_cutover(&site_tz, 0, 0, 0);
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month) VALUES (3, 99, 0, 0, $1, $2, $3, NULL, NULL, NULL, NULL, NULL, NULL), (7, 99, 10, 0, $1, $2, $3, $4, $5, $6, NULL, NULL, NULL), (4, 99, 10, 11, $1, $2, $3, $4, $5, $6, $7, $5, $6), (9, 0, 10, 0, NULL, NULL, NULL, $4, $5, $6, NULL, NULL, NULL), (10, 0, 10, 0, NULL, NULL, NULL, $4, $5, $6, NULL, NULL, NULL), (11, 0, 10, 0, NULL, NULL, NULL, $4, $5, $6, NULL, NULL, NULL), (12, 0, 10, 0, NULL, NULL, NULL, $4, $5, $6, NULL, NULL, NULL), (13, 0, 10, 0, NULL, NULL, NULL, $4, $5, $6, NULL, NULL, NULL), (14, 0, 10, 0, NULL, NULL, NULL, $4, $5, $6, NULL, NULL, NULL)"))
        .bind(&user_day).bind(&user_week).bind(&user_month).bind(&day).bind(&week).bind(&month).bind(&config_day).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_task_quota_period_snapshots SET token_timezone = $1, site_timezone = $2, config_reset_hour = 0, config_reset_minute = 0, config_reset_cooldown = 0, token_timezone_revision = 0, site_timezone_revision = 0, config_reset_revision = 0, token_total_epoch = 0, token_daily_epoch = 0, token_weekly_epoch = 0, token_monthly_epoch = 0, channel_total_epoch = 0, channel_daily_epoch = 0, channel_weekly_epoch = 0, channel_monthly_epoch = 0, config_total_epoch = 0, config_daily_epoch = 0, config_weekly_epoch = 0, config_monthly_epoch = 0"))
        .bind(&user_tz).bind(site_tz.as_ref()).execute(&pool).await.unwrap();
    let meta = SettleFailureMeta { team_id: 0, cost: 999.0, pre_deduct_gift: 0.0, user_id: "user", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
    let wrong_owner = SettleFailureMeta { team_id: 0, cost: 999.0, pre_deduct_gift: 0.0, user_id: "other", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features) VALUES (27, 0, 'user', 'model', 2.0, 0.5, '预扣冻结', $1)"))
        .bind(r#"{"locked_merchant":{"merchant_id":1}}"#).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 27, &meta, "已退回", 400, None).await);
    let preserved: (f64, i64, f64) = sqlx::query_as(&format!("SELECT cost, status_code, (SELECT balance FROM {schema}.users WHERE id = 'user') FROM {schema}.logs WHERE id = 27")).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved, (2.0, 200, 8.0));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (29, 0, 'user', 'model', 2.0, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 29, &meta, "已退回", 400, None).await);
    let uncertain: (f64, i64, f64) = sqlx::query_as(&format!("SELECT cost, status_code, (SELECT balance FROM {schema}.users WHERE id = 'user') FROM {schema}.logs WHERE id = 29")).fetch_one(&pool).await.unwrap();
    assert_eq!(uncertain, (2.0, 200, 8.0));
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, response_content, error_message) VALUES (28, 1, 'user', 'model', 2.0, 3.0, '预扣冻结', '原始上游响应', '原始错误')")).execute(&pool).await.unwrap();
    assert!(!super::settle::settle_user_cancelled_log(&state, 28, "task", "取消").await);
    let cancelled_rollback: (i64, f64, String, String) = sqlx::query_as(&format!("SELECT status_code, cost, response_content, error_message FROM {schema}.logs WHERE id = 28")).fetch_one(&pool).await.unwrap();
    assert_eq!(cancelled_rollback, (200, 2.0, "原始上游响应".into(), "原始错误".into()));
    super::settle::execute_refund_tx(&state, 2, &wrong_owner, "已退回", 400, None).await;
    let rejected: (f64, f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT cost, merchant_profit, (SELECT balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events), (SELECT SUM(profit) FROM {schema}.mc_profit_events) FROM {schema}.logs WHERE id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(rejected, (2.0, 0.5, 8.0, 3, 0.5));
    tokio::join!(
        super::settle::execute_refund_tx(&state, 2, &meta, "已退回", 400, None),
        super::settle::execute_refund_tx(&state, 2, &meta, "已退回", 400, None),
    );
    let actual: (f64, f64, f64, f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT cost, merchant_base_cost, merchant_profit, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events), (SELECT SUM(profit) FROM {schema}.mc_profit_events) FROM {schema}.logs WHERE id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(actual, (0.0, 0.0, 0.0, 9.5, 0.5, 4, 0.0));

    // Cancellation uses status 499; a later poll failure must not refund it again.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (8, 1, 'user', 'model', 2.0, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 8, 1, 'model', 2.0, 1.0, 0.5)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8.0, gift_balance = 0.0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(!super::settle::settle_failure(&state, 8, "超期未完成，管理员手动结束", 499, 0, None).await);
    tokio::join!(
        super::settle::execute_refund_tx(&state, 8, &meta, "已退回", 499, None),
        super::settle::execute_refund_tx(&state, 8, &meta, "已退回", 499, None),
    );
    super::settle::execute_refund_tx(&state, 8, &meta, "已退回", 400, None).await;
    let cancelled: (i64, f64, f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 8), (SELECT SUM(profit) FROM {schema}.mc_profit_events WHERE source_log_id = 8) FROM {schema}.logs WHERE id = 8")).fetch_one(&pool).await.unwrap();
    assert_eq!(cancelled, (499, 0.0, 9.5, 0.5, 2, 0.0));

    // The real pending-close entry must roll back a failed profit reversal and refund only once under a race.
    sqlx::query(&format!("UPDATE {schema}.logs SET cost = 2.0, pre_deduct_gift = 0.5, merchant_base_cost = 1.0, merchant_profit = 0.5, billing_detail = '预扣冻结', status_code = 0, is_completed = 0 WHERE id = 2")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8.0, gift_balance = 0.0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 2, 5, 'model', 2.0, 1.0, 2.0)")).execute(&pool).await.unwrap();
    assert!(!crate::relay::proxy::close_pending_and_refund(&state, 2, 500, "失败", "已退回").await);
    let rolled_back: (i64, f64, f64, i64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 2) FROM {schema}.logs WHERE id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(rolled_back, (0, 2.0, 8.0, 5));
    sqlx::query(&format!("UPDATE {schema}.mc_profit_events SET profit = 0.5 WHERE source_log_id = 2 AND state_version = 5")).execute(&pool).await.unwrap();
    let (first, second) = tokio::join!(
        crate::relay::proxy::close_pending_and_refund(&state, 2, 500, "失败", "已退回"),
        crate::relay::proxy::close_pending_and_refund(&state, 2, 500, "失败", "已退回"),
    );
    assert_ne!(first, second);
    let pending: (i64, f64, f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 2), (SELECT SUM(profit) FROM {schema}.mc_profit_events WHERE source_log_id = 2) FROM {schema}.logs WHERE id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(pending, (500, 0.0, 9.5, 0.5, 6, 0.0));

    // A missing wallet owner must roll back both actual refund entry points and their profit reversals.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, merchant_base_cost, merchant_profit, billing_detail, status_code) VALUES (17, 1, 'missing', 'model', 2.0, 0.5, 1.0, 0.5, '预扣冻结', 200), (18, 1, 'missing', 'model', 2.0, 0.5, 1.0, 0.5, '预扣冻结', 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 17, 1, 'model', 2.0, 1.0, 0.5), (1, 18, 1, 'model', 2.0, 1.0, 0.5)")).execute(&pool).await.unwrap();
    let missing = SettleFailureMeta { team_id: 0, cost: 2.0, pre_deduct_gift: 0.5, user_id: "missing", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
    assert!(!super::settle::execute_refund_tx(&state, 17, &missing, "已退回", 400, None).await);
    assert!(!crate::relay::proxy::close_pending_and_refund(&state, 18, 500, "失败", "已退回").await);
    let untouched: (i64, f64, f64, i64) = sqlx::query_as(&format!("SELECT COUNT(*), SUM(cost), SUM(merchant_profit), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id IN (17, 18)) FROM {schema}.logs WHERE id IN (17, 18) AND billing_detail = '预扣冻结' AND status_code IN (0, 200)")).fetch_one(&pool).await.unwrap();
    assert_eq!(untouched, (2, 4.0, 1.0, 2));

    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, status_code) VALUES (19, 1, 'user', 'model', 0.000001, 0, '预扣冻结', 200), (20, 1, 'user', 'model', 0.000001, 0, '预扣冻结', 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 1000000000000, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 19, &meta, "已退回", 400, None).await);
    assert!(!crate::relay::proxy::close_pending_and_refund(&state, 20, 500, "失败", "已退回").await);
    let precision: (i64, f64, f64) = sqlx::query_as(&format!("SELECT COUNT(*), SUM(cost), (SELECT balance FROM {schema}.users WHERE id = 'user') FROM {schema}.logs WHERE id IN (19, 20) AND billing_detail = '预扣冻结' AND status_code IN (0, 200)")).fetch_one(&pool).await.unwrap();
    assert_eq!(precision, (2, 0.000002, 1_000_000_000_000.0));
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 9.5, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();

    // A large frozen amount must not lose the small gift share while splitting a full refund.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, merchant_base_cost, merchant_profit, billing_detail, status_code) VALUES (25, 1, 'user', 'model', 1000000000000, 0.000001, 1, 0.5, '预扣冻结', 200), (26, 1, 'user', 'model', 1000000000000, 0.000001, 1, 0.5, '预扣冻结', 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 25, 1, 'model', 1000000000000, 1, 0.5), (1, 26, 1, 'model', 1000000000000, 1, 0.5)")).execute(&pool).await.unwrap();
    assert!(crate::relay::proxy::validate_merchant_prepayment(1_000_000_000_000.0, 0.000001).is_ok());
    let mut probe = state.db.pool.begin().await.unwrap();
    crate::api::plugins::merchant_center::profits::reverse_log_profit(&mut probe, 25).await.unwrap();
    probe.rollback().await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 25, &meta, "已退回", 400, None).await);
    assert!(!crate::relay::proxy::close_pending_and_refund(&state, 26, 500, "失败", "已退回").await);
    let split: (i64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT COUNT(*), SUM(cost), SUM(pre_deduct_gift), (SELECT balance FROM {schema}.users WHERE id = 'user'), (SELECT gift_balance FROM {schema}.users WHERE id = 'user'), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id IN (25, 26)) FROM {schema}.logs WHERE id IN (25, 26) AND billing_detail = '预扣冻结' AND status_code IN (0, 200)")).fetch_one(&pool).await.unwrap();
    assert_eq!(split, (2, 2_000_000_000_000.0, 0.000002, 9.5, 0.5, 2));

    sqlx::query(&format!("CREATE TABLE {schema}.api_tokens (id BIGINT PRIMARY KEY, quota_used DOUBLE PRECISION NOT NULL, daily_quota_used DOUBLE PRECISION NOT NULL, weekly_quota_used DOUBLE PRECISION NOT NULL, monthly_quota_used DOUBLE PRECISION NOT NULL, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, last_used_at TIMESTAMPTZ, updated_at TIMESTAMPTZ, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.api_tokens VALUES (99, 5.0, 5.0, 5.0, 5.0, '', '', '', NULL, NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, token_id, billing_detail) VALUES (3, 1, 'user', 'model', 2.0, 0.5, 99, '预扣冻结')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_task_quota_period_snapshots SET token_total_epoch = NULL WHERE log_id = 3")).execute(&pool).await.unwrap();
    let before_missing: (f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, l.is_completed FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id JOIN {schema}.api_tokens t ON t.id = l.token_id WHERE l.id = 3")).fetch_one(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 3, &meta, "已退回", 400, None).await);
    let after_missing: (f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, l.is_completed FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id JOIN {schema}.api_tokens t ON t.id = l.token_id WHERE l.id = 3")).fetch_one(&pool).await.unwrap();
    assert_eq!(after_missing, before_missing);
    assert!(!super::settle::execute_refund_tx(&state, 3, &meta, "已退回", 400, None).await);
    let review_count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3 AND merchant_id = 1 AND user_id = 'user' AND source = 'refund'")).fetch_one(&pool).await.unwrap();
    assert_eq!(review_count, 1);
    // A missing timezone must not hide the independently confirmed missing reset epoch.
    sqlx::raw_sql(&format!("DELETE FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3; UPDATE {schema}.mc_task_quota_period_snapshots SET token_timezone = NULL WHERE log_id = 3")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 3, &meta, "已退回", 400, None).await);
    let combined: (f64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, l.is_completed, (SELECT COUNT(*) FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3 AND source = 'refund') FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id JOIN {schema}.api_tokens t ON t.id = l.token_id WHERE l.id = 3")).fetch_one(&pool).await.unwrap();
    assert_eq!(combined, (before_missing.0, before_missing.1, before_missing.2, before_missing.3, before_missing.4, 1));
    sqlx::raw_sql(&format!("DELETE FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3; UPDATE {schema}.mc_task_quota_period_snapshots SET token_total_epoch = 0 WHERE log_id = 3")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 3, &meta, "已退回", 400, None).await);
    let timezone_only_reviews: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3")).fetch_one(&pool).await.unwrap();
    assert_eq!(timezone_only_reviews, 0);
    sqlx::query(&format!("UPDATE {schema}.mc_task_quota_period_snapshots SET token_timezone = $1, token_total_epoch = NULL WHERE log_id = 3")).bind(&user_tz).execute(&pool).await.unwrap();
    let expected: (String, f64, f64, Option<i64>, Option<i64>, Option<i64>, i64) = sqlx::query_as(&format!("SELECT user_id, cost, pre_deduct_gift, token_id, channel_id, channel_config_id, merchant_id FROM {schema}.logs WHERE id = 3")).fetch_one(&pool).await.unwrap();
    let identity: (String, String, String, String, i64) = sqlx::query_as(&format!("SELECT COALESCE(task_id, ''), COALESCE(model, ''), COALESCE(model_mid, ''), COALESCE(billing_features, ''), status_code FROM {schema}.logs WHERE id = 3")).fetch_one(&pool).await.unwrap();
    let old_task: Option<String> = sqlx::query_scalar(&format!("SELECT task_id FROM {schema}.logs WHERE id = 3")).fetch_one(&pool).await.unwrap();
    sqlx::raw_sql(&format!("DELETE FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3; UPDATE {schema}.logs SET task_id = 'changed-task' WHERE id = 3")).execute(&pool).await.unwrap();
    super::settle::record_quota_epoch_review(&state, 3, &expected, &identity, "refund").await.unwrap();
    let stale_count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3")).fetch_one(&pool).await.unwrap();
    assert_eq!(stale_count, 0);
    sqlx::query(&format!("UPDATE {schema}.logs SET task_id = $1 WHERE id = 3")).bind(old_task).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("DELETE FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3; UPDATE {schema}.mc_task_quota_period_snapshots SET log_id = 31 WHERE log_id = 3")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 3, &meta, "已退回", 400, None).await);
    let missing_snapshot_review: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_quota_epoch_reviews WHERE log_id = 3 AND source = 'refund'")).fetch_one(&pool).await.unwrap();
    assert_eq!(missing_snapshot_review, 1);
    let after_missing_snapshot: (f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, l.is_completed FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id JOIN {schema}.api_tokens t ON t.id = l.token_id WHERE l.id = 3")).fetch_one(&pool).await.unwrap();
    assert_eq!(after_missing_snapshot, before_missing);
    sqlx::query(&format!("UPDATE {schema}.mc_task_quota_period_snapshots SET log_id = 3 WHERE log_id = 31")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_task_quota_period_snapshots SET token_total_epoch = 0 WHERE log_id = 3")).execute(&pool).await.unwrap();
    super::settle::execute_refund_tx(&state, 3, &meta, "已退回", 400, None).await;
    let quota: (f64, f64) = sqlx::query_as(&format!("SELECT (SELECT quota_used FROM {schema}.api_tokens WHERE id = 99), cost FROM {schema}.logs WHERE id = 3")).fetch_one(&pool).await.unwrap();
    assert_eq!(quota, (3.0, 0.0));

    // A later channel failure must not release the token's in-memory quota before commit.
    let token: crate::models::ApiToken = serde_json::from_value(serde_json::json!({
        "id": 99, "user_id": "user", "token_key": "test", "name": "test",
        "quota_limit": 5.0, "quota_used": 5.0, "allowed_models": "[]", "allowed_ips": "",
        "rps_limit": 0, "rpm_limit": 0, "expires_at": null, "is_active": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "kid": null, "last_used_at": null, "only_playground": 0, "only_playground_2026": 0,
        "high_availability": 0, "daily_quota_limit": -1.0, "daily_quota_used": 0.0,
        "weekly_quota_limit": -1.0, "weekly_quota_used": 0.0,
        "monthly_quota_limit": -1.0, "monthly_quota_used": 0.0,
        "last_reset_day": null, "last_reset_week": null, "last_reset_month": null
    })).unwrap();
    let native_token = token.clone();
    assert!(state.quota_memory.check_quota(&token, "UTC").is_err());
    sqlx::query(&format!("UPDATE {schema}.api_tokens SET quota_used = 5 WHERE id = 99")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, token_id, channel_id, billing_detail) VALUES (7, 1, 'user', 'model', 2.0, 0.5, 99, 10, '预扣冻结')")).execute(&pool).await.unwrap();
    super::settle::execute_refund_tx(&state, 7, &meta, "已退回", 400, None).await;
    let rollback: (f64, f64) = sqlx::query_as(&format!("SELECT (SELECT quota_used FROM {schema}.api_tokens WHERE id = 99), cost FROM {schema}.logs WHERE id = 7")).fetch_one(&pool).await.unwrap();
    assert_eq!(rollback, (5.0, 2.0));
    assert!(state.quota_memory.check_quota(&token, "UTC").is_err());
    sqlx::query(&format!("UPDATE {schema}.logs SET channel_id = NULL WHERE id = 7")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_task_quota_period_snapshots SET channel_id = 0, channel_day = NULL, channel_week = NULL, channel_month = NULL WHERE log_id = 7")).execute(&pool).await.unwrap();
    super::settle::execute_refund_tx(&state, 7, &meta, "已退回", 400, None).await;
    let mut refunded_token = token.clone();
    refunded_token.quota_used = sqlx::query_scalar(&format!("SELECT quota_used FROM {schema}.api_tokens WHERE id = 99")).fetch_one(&pool).await.unwrap();
    assert!(state.quota_memory.check_quota(&refunded_token, "UTC").is_ok());

    // Refund the IDs recorded on the log, including matching and expired quota periods.
    sqlx::query(&format!("CREATE TABLE {schema}.channels (id BIGINT PRIMARY KEY, quota_used DOUBLE PRECISION NOT NULL, daily_quota_used DOUBLE PRECISION NOT NULL, weekly_quota_used DOUBLE PRECISION NOT NULL, monthly_quota_used DOUBLE PRECISION NOT NULL, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.channel_configs (id BIGINT PRIMARY KEY, quota_used DOUBLE PRECISION NOT NULL, daily_quota_used DOUBLE PRECISION NOT NULL, weekly_quota_used DOUBLE PRECISION NOT NULL, monthly_quota_used DOUBLE PRECISION NOT NULL, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, daily_reset_hour BIGINT NOT NULL, daily_reset_minute BIGINT NOT NULL, daily_reset_cooldown_minutes BIGINT NOT NULL, mc_quota_reset_revision BIGINT NOT NULL DEFAULT 0, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0)")).execute(&pool).await.unwrap();
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let user_tz = crate::api::date_helper::resolve_user_timedisplay_name(&state.db, "user").await;
    let (day, week, month) = crate::models::quota_period_keys(&site_tz);
    let (user_day, user_week, user_month) = crate::models::quota_period_keys(&user_tz);
    let config_day = crate::time_system::quota_day_key_with_cutover(&site_tz, 0, 0, 0);
    sqlx::query(&format!("UPDATE {schema}.api_tokens SET quota_used = 5, daily_quota_used = 5, weekly_quota_used = 5, monthly_quota_used = 5, last_reset_day = $1, last_reset_week = $2, last_reset_month = $3 WHERE id = 99"))
        .bind(&user_day).bind(&user_week).bind(&user_month).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.channels VALUES (10, 5, 5, 5, 5, $1, $2, $3)"))
        .bind(&day).bind("expired").bind(&month).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.channel_configs (id, quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used, last_reset_day, last_reset_week, last_reset_month, daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes) VALUES (11, 5, 5, 5, 5, $1, $2, $3, 0, 0, 0)"))
        .bind(&config_day).bind(&week).bind("expired").execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, token_id, channel_id, channel_config_id, billing_detail) VALUES (4, 1, 'user', 'model', 2.0, 0.5, 99, 10, 11, '预扣冻结')")).execute(&pool).await.unwrap();
    super::settle::execute_refund_tx(&state, 4, &meta, "已退回", 400, None).await;
    let token: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM {schema}.api_tokens WHERE id = 99")).fetch_one(&pool).await.unwrap();
    let channel: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM {schema}.channels WHERE id = 10")).fetch_one(&pool).await.unwrap();
    let config: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM {schema}.channel_configs WHERE id = 11")).fetch_one(&pool).await.unwrap();
    assert_eq!(token, (3.0, 3.0, 3.0, 3.0));
    assert_eq!(channel, (3.0, 3.0, 5.0, 3.0));
    assert_eq!(config, (3.0, 3.0, 3.0, 5.0));

    // A previous-day task must not reduce today's token quota; missing or changed evidence must roll back.
    sqlx::query(&format!("UPDATE {schema}.api_tokens SET quota_used = 5, daily_quota_used = 5, weekly_quota_used = 5, monthly_quota_used = 5, last_reset_day = $1, last_reset_week = $2, last_reset_month = $3 WHERE id = 99"))
        .bind(&user_day).bind(&user_week).bind(&user_month).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, token_id, billing_detail) VALUES (21, 1, 'user', 'model', 2, 0.5, 99, '预扣冻结'), (22, 1, 'user', 'model', 2, 0.5, 99, '预扣冻结'), (23, 1, 'user', 'model', 2, 0.5, 99, '预扣冻结')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, token_timezone, token_timezone_revision) VALUES (21, 99, 0, 0, 'old-day', $1, $2, $3, 0), (23, 99, 0, 0, $4, $1, $2, $3, 1)"))
        .bind(&user_week).bind(&user_month).bind(&user_tz).bind(&user_day).execute(&pool).await.unwrap();
    assert!(super::settle::execute_refund_tx(&state, 21, &meta, "已退回", 400, None).await);
    let cross_day: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM {schema}.api_tokens WHERE id = 99")).fetch_one(&pool).await.unwrap();
    assert_eq!(cross_day, (3.0, 5.0, 3.0, 3.0));
    assert!(!super::settle::execute_refund_tx(&state, 22, &meta, "已退回", 400, None).await);
    assert!(!super::settle::execute_refund_tx(&state, 23, &meta, "已退回", 400, None).await);
    let preserved_periods: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT (SELECT COUNT(*) FROM {schema}.logs WHERE id IN (22, 23) AND status_code = 200 AND cost = 2), balance, gift_balance, (SELECT quota_used FROM {schema}.api_tokens WHERE id = 99) FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved_periods, (2, 9.5, 0.5, 3.0));

    // Exercise the real success transaction with stale credentials, wrong ownership and concurrent retries.
    sqlx::query(&format!("ALTER TABLE {schema}.logs ADD COLUMN prompt_tokens BIGINT NOT NULL DEFAULT 0, ADD COLUMN completion_tokens BIGINT NOT NULL DEFAULT 0, ADD COLUMN cached_tokens BIGINT NOT NULL DEFAULT 0")).execute(&pool).await.unwrap();
    sqlx::query(&format!("ALTER TABLE {schema}.users ADD COLUMN uid TEXT, ADD COLUMN referred_by TEXT, ADD COLUMN user_group TEXT, ADD COLUMN commissioned_recharge_left DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN redemption_commission_exempt DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN used_quota DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN gift_used_quota DOUBLE PRECISION NOT NULL DEFAULT 0")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.user_levels (group_key TEXT, commission_ratio DOUBLE PRECISION, commission_basis TEXT, marketing_enabled BIGINT)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();
    let snapshot = crate::relay::usage_extractor::LockedMerchantPricing { merchant_id: 1, ratio: 1.5, cost_discount: 1.0 };
    let rule_snapshot = serde_json::json!({"model_mid": "model", "rule": {"id": 1}});
    let price = crate::relay::usage_extractor::MerchantSettlementPrice { charge: 3.0, base_cost: 2.0, rule_snapshot: Some(rule_snapshot.clone()) };
    let features = serde_json::json!({"locked_merchant": snapshot, "locked_merchant_rule": rule_snapshot}).to_string();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features) VALUES (5, 1, 'user', 'model', 2.0, 0.5, '预扣冻结', $1)"))
        .bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, settlement_origin) VALUES (5, 0, 0, 0, 'async')")).execute(&pool).await.unwrap();
    let log = TaskRelayLogRow { upstream_url: String::new(), created_at: None, hosting_mode: String::new(), hosting_account_id: None, hosting_provider_uid: String::new(), hosting_locked_discount: None, #[cfg(feature = "commercial_plugins")] poll_evidence: None, team_id: 0,
        id: 5, merchant_id: 1, channel_id: 0, model: "model".into(), response_content: String::new(), request_content: String::new(), category: String::new(), plugin_tag: String::new(), upstream_req_content: String::new(), post_response: String::new(), is_completed: 0, status_code: 200, channel_config_id: None, task_id: String::new(), user_id: "user".into(), billing_features: features.clone(), cost: 2.0, pre_deduct_gift: 0.5, token_id: None, billing_detail: Some("预扣冻结".into()), error_message: None, forward_eid: String::new(), endpoint: String::new(), model_mid: "model".into(),
    };
    let before: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT balance, gift_balance, (SELECT cost FROM {schema}.logs WHERE id = 5), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 5) FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    let outcome = |pre_deduction, pre_deduct_gift| super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0,
        prompt_tokens: 1, completion_tokens: 1, cost: 3.0, pre_deduction, pre_deduct_gift, detail: "结算成功", billing_features: Some(&features), response_content: "{}", merchant_snapshot: Some(&snapshot), merchant_price: Some(&price), require_media_cost: false, s1_digest: None,
    };
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_poll_claims (log_id, attempt_id) VALUES (5, $1)")).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_settlement_tx(&state, &log, outcome(2.0, 0.5)).await);
    let claimed: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT balance, gift_balance, (SELECT cost FROM {schema}.logs WHERE id = 5), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 5) FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(claimed, before);
    sqlx::query(&format!("DELETE FROM {schema}.mc_task_poll_claims WHERE log_id = 5")).execute(&pool).await.unwrap();
    let mut changed_price = price.clone();
    changed_price.rule_snapshot = Some(serde_json::json!({"model_mid": "model", "rule": {"id": 2}}));
    let mut changed_rule_outcome = outcome(2.0, 0.5);
    changed_rule_outcome.merchant_price = Some(&changed_price);
    assert!(!super::settle::execute_settlement_tx(&state, &log, changed_rule_outcome).await);
    let mut imprecise_charge = outcome(2.0, 0.5);
    imprecise_charge.cost = 3.0000001;
    assert!(!super::settle::execute_settlement_tx(&state, &log, imprecise_charge).await);
    let mut invalid_charge = outcome(2.0, 0.5);
    invalid_charge.cost = f64::NAN;
    assert!(!super::settle::execute_settlement_tx(&state, &log, invalid_charge).await);
    sqlx::query(&format!("UPDATE {schema}.logs SET merchant_id = 0 WHERE id = 5")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_settlement_tx(&state, &log, outcome(2.0, 0.5)).await);
    let mut direct_log = log.clone();
    direct_log.merchant_id = 0;
    assert!(!super::settle::execute_settlement_tx(&state, &direct_log, outcome(2.0, 0.5)).await);
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_settlement_tx(&state, &direct_log, outcome(2.0, 0.5)).await);
    sqlx::query(&format!("UPDATE {schema}.logs SET billing_features = '{{}}' WHERE id = 5")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 5, 1, 'model', 3, 2, 0.5)")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_settlement_tx(&state, &direct_log, outcome(2.0, 0.5)).await);
    sqlx::query(&format!("DELETE FROM {schema}.mc_profit_events WHERE source_log_id = 5")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET billing_features = $1 WHERE id = 5")).bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET merchant_id = 2 WHERE id = 5")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_settlement_tx(&state, &log, outcome(2.0, 0.5)).await);
    sqlx::query(&format!("UPDATE {schema}.logs SET merchant_id = 1 WHERE id = 5")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_settlement_tx(&state, &log, outcome(1.0, 0.5)).await);
    super::settle::execute_settlement_tx(&state, &log, outcome(2.0, 0.0)).await;
    let mut wrong_user = log.clone();
    wrong_user.user_id = "other".into();
    super::settle::execute_settlement_tx(&state, &wrong_user, outcome(2.0, 0.5)).await;
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 2 WHERE id = 'user'")).execute(&pool).await.unwrap();
    super::settle::execute_settlement_tx(&state, &log, outcome(2.0, 0.5)).await;
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    let after: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT balance, gift_balance, (SELECT cost FROM {schema}.logs WHERE id = 5), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 5) FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    let status: (i64, String) = sqlx::query_as(&format!("SELECT is_completed, billing_detail FROM {schema}.logs WHERE id = 5")).fetch_one(&pool).await.unwrap();
    assert_eq!(after, before);
    assert_eq!(status, (0, "预扣冻结".into()));
    let (first, second) = tokio::join!(
        super::settle::execute_settlement_tx(&state, &log, outcome(2.0, 0.5)),
        super::settle::execute_settlement_tx(&state, &log, outcome(2.0, 0.5)),
    );
    assert_ne!(first, second);
    let settled: (f64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.merchant_profit, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 5) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 5")).fetch_one(&pool).await.unwrap();
    assert_eq!(settled, (7.5, 0.0, 3.0, 2.0, 0.666667, 1));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features) VALUES (6, 1, 'user', 'model', 2.0, 0.5, '预扣冻结', $1)"))
        .bind(&features).execute(&pool).await.unwrap();
    super::settle::execute_refund_tx(&state, 6, &meta, "异步生成失败，预扣费已退回", 400, None).await;
    let mut refunded_log = log.clone();
    refunded_log.id = 6;
    super::settle::execute_settlement_tx(&state, &refunded_log, outcome(2.0, 0.5)).await;
    let refunded: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 6) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 6")).fetch_one(&pool).await.unwrap();
    assert_eq!(refunded, (9.0, 0.5, 0.0, 0));
    refunded_log.cost = 0.0;
    refunded_log.pre_deduct_gift = 0.0;
    refunded_log.billing_detail = Some("异步生成失败，预扣费已退回".into());
    super::settle::execute_settlement_tx(&state, &refunded_log, outcome(0.0, 0.0)).await;
    let settled_again: (f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.merchant_profit, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 6) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 6")).fetch_one(&pool).await.unwrap();
    assert_eq!(settled_again, (6.5, 0.0, 3.0, 0.833333, 1));
    // Force each contender to reach the log lock first, while the other transaction is concurrent.
    for (race_id, success_first) in [(150_i64, true), (151_i64, false)] {
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features) VALUES ($1, 1, 'user', 'model', 2, 0.5, '预扣冻结', $2)"))
            .bind(race_id).bind(&features).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, settlement_origin) VALUES ($1, 0, 0, 0, 'async')"))
            .bind(race_id).execute(&pool).await.unwrap();
        let mut race_log = log.clone();
        race_log.id = race_id;
        let mut blocker = state.db.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(race_id).fetch_one(&mut *blocker).await.unwrap();
        let blocker_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()").fetch_one(&mut *blocker).await.unwrap();
        let first_state = state.clone();
        let first_log = race_log.clone();
        let first_features = features.clone();
        let first_snapshot = snapshot.clone();
        let first_price = price.clone();
        let first = tokio::spawn(async move {
            if success_first {
                let outcome = super::settle::SettlementOutcome {
                    plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 1, completion_tokens: 1, cost: 3.0, pre_deduction: 2.0, pre_deduct_gift: 0.5, detail: "结算成功", billing_features: Some(&first_features), response_content: "{}", merchant_snapshot: Some(&first_snapshot), merchant_price: Some(&first_price), require_media_cost: false, s1_digest: None };
                super::settle::execute_settlement_tx(&first_state, &first_log, outcome).await
            } else {
                let meta = SettleFailureMeta { team_id: 0, cost: 2.0, pre_deduct_gift: 0.5, user_id: "user", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
                super::settle::execute_refund_tx(&first_state, race_id, &meta, "异步生成失败，预扣费已退回", 400, None).await
            }
        });
        let first_pid: i32 = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: Option<i32> = sqlx::query_scalar("SELECT pid FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE' AND $1 = ANY(pg_blocking_pids(pid)) LIMIT 1").bind(blocker_pid).fetch_optional(&pool).await.unwrap();
                if let Some(pid) = waiting { break pid; }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        let second_state = state.clone();
        let second_log = race_log.clone();
        let second_features = features.clone();
        let second_snapshot = snapshot.clone();
        let second_price = price.clone();
        let second = tokio::spawn(async move {
            if success_first {
                let meta = SettleFailureMeta { team_id: 0, cost: 2.0, pre_deduct_gift: 0.5, user_id: "user", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
                super::settle::execute_refund_tx(&second_state, race_id, &meta, "异步生成失败，预扣费已退回", 400, None).await
            } else {
                let outcome = super::settle::SettlementOutcome {
                    plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 1, completion_tokens: 1, cost: 3.0, pre_deduction: 2.0, pre_deduct_gift: 0.5, detail: "结算成功", billing_features: Some(&second_features), response_content: "{}", merchant_snapshot: Some(&second_snapshot), merchant_price: Some(&second_price), require_media_cost: false, s1_digest: None };
                super::settle::execute_settlement_tx(&second_state, &second_log, outcome).await
            }
        });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE' AND pid <> $2 AND ($1 = ANY(pg_blocking_pids(pid)) OR $2 = ANY(pg_blocking_pids(pid))))").bind(blocker_pid).bind(first_pid).fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        blocker.commit().await.unwrap();
        assert!(first.await.unwrap());
        assert!(!second.await.unwrap());
        let result: (i64, i64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT l.status_code, l.is_completed, l.cost, u.balance, u.gift_balance, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = l.id) FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = $1"))
            .bind(race_id).fetch_one(&pool).await.unwrap();
        if success_first { assert_eq!(result, (200, 1, 3.0, 7.5, 0.0, 1)); }
        else { assert_eq!(result, (400, 1, 0.0, 9.5, 1.0, 0)); }
    }
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 6.5, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    // Exercise the HTTP cancellation handler against a local upstream and the real refund transaction.
    sqlx::query(&format!("ALTER TABLE {schema}.logs ADD COLUMN log_id TEXT, ADD COLUMN upstream_url TEXT, ADD COLUMN endpoint TEXT")).execute(&pool).await.unwrap();
    sqlx::query(&format!("ALTER TABLE {schema}.channels ADD COLUMN name TEXT NOT NULL DEFAULT '', ADD COLUMN provider_type TEXT NOT NULL DEFAULT '', ADD COLUMN base_url TEXT NOT NULL DEFAULT '', ADD COLUMN api_key TEXT NOT NULL DEFAULT '', ADD COLUMN models TEXT NOT NULL DEFAULT '[]', ADD COLUMN model_mapping TEXT NOT NULL DEFAULT '{{}}', ADD COLUMN user_groups TEXT NOT NULL DEFAULT '[]', ADD COLUMN exclude_user_groups TEXT NOT NULL DEFAULT '[]', ADD COLUMN sort_order BIGINT NOT NULL DEFAULT 0, ADD COLUMN priority BIGINT NOT NULL DEFAULT 0, ADD COLUMN weight BIGINT NOT NULL DEFAULT 1, ADD COLUMN status BIGINT NOT NULL DEFAULT 1, ADD COLUMN balance DOUBLE PRECISION, ADD COLUMN max_rps BIGINT, ADD COLUMN quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1, ADD COLUMN config TEXT NOT NULL DEFAULT '{{}}', ADD COLUMN rate DOUBLE PRECISION NOT NULL DEFAULT 1, ADD COLUMN created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP, ADD COLUMN updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP")).execute(&pool).await.unwrap();
    sqlx::query(crate::db::migrations::MERCHANT_SNAPSHOT_EVIDENCE_SQL).execute(&state.db.pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_volc_cancel_receipts (log_id BIGINT PRIMARY KEY, merchant_id BIGINT NOT NULL, user_id TEXT NOT NULL, task_id TEXT NOT NULL, model TEXT NOT NULL, model_mid TEXT NOT NULL, channel_id BIGINT NOT NULL, channel_config_id BIGINT, token_id BIGINT, cost DOUBLE PRECISION NOT NULL, pre_deduct_gift DOUBLE PRECISION NOT NULL, billing_features TEXT NOT NULL, created_at TIMESTAMPTZ DEFAULT now())")).execute(&pool).await.unwrap();
    sqlx::query(&format!("ALTER TABLE {schema}.logs ADD COLUMN IF NOT EXISTS forward_eid TEXT NOT NULL DEFAULT '', ADD COLUMN IF NOT EXISTS post_response TEXT NOT NULL DEFAULT '', ADD COLUMN IF NOT EXISTS upstream_req_content TEXT NOT NULL DEFAULT '', ADD COLUMN IF NOT EXISTS request_content TEXT NOT NULL DEFAULT ''")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_volc_cancel_claims (log_id BIGINT PRIMARY KEY, claim_token UUID NOT NULL UNIQUE, created_at TIMESTAMPTZ DEFAULT now())")).execute(&pool).await.unwrap();
    sqlx::query(&format!("ALTER TABLE {schema}.mc_task_poll_claims ADD COLUMN usage_refresh_after TIMESTAMPTZ")).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("CREATE TABLE {schema}.mc_task_poll_attempts (attempt_id UUID PRIMARY KEY, log_id BIGINT NOT NULL, merchant_id BIGINT NOT NULL, user_id TEXT NOT NULL, gateway_task_id TEXT NOT NULL, upstream_task_id TEXT NOT NULL, model_mid TEXT NOT NULL, channel_id BIGINT NOT NULL, channel_config_id BIGINT, stage BIGINT NOT NULL, source TEXT NOT NULL, snapshot_sha256 TEXT NOT NULL, encrypted_plan TEXT); CREATE TABLE {schema}.mc_task_poll_results (attempt_id UUID PRIMARY KEY, status TEXT NOT NULL, response_sha256 TEXT NOT NULL, response_bytes BIGINT NOT NULL, encrypted_response TEXT NOT NULL); CREATE TABLE {schema}.mc_task_poll_nonterminal_results (attempt_id UUID PRIMARY KEY, status TEXT NOT NULL, response_sha256 TEXT NOT NULL, response_bytes BIGINT NOT NULL); CREATE TABLE {schema}.mc_volc_cancel_attempt_results (claim_token UUID PRIMARY KEY, log_id BIGINT NOT NULL, outcome TEXT NOT NULL, evidence TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now())")).execute(&pool).await.unwrap();

    sqlx::query(&format!("ALTER TABLE {schema}.mc_task_poll_nonterminal_results ADD COLUMN created_at TIMESTAMPTZ NOT NULL DEFAULT now()")).execute(&pool).await.unwrap();
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = upstream.local_addr().unwrap();
    let delete_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let server_count = delete_count.clone();
    let upstream_server = tokio::spawn(async move {
        axum::serve(upstream, axum::Router::new().route("/api/v3/contents/generations/tasks/{id}", axum::routing::delete(move |axum::extract::Path(id): axum::extract::Path<String>| { let count = server_count.clone(); async move { count.fetch_add(1, std::sync::atomic::Ordering::SeqCst); if id == "concurrent" { tokio::time::sleep(std::time::Duration::from_millis(200)).await; } if id == "missing" { axum::http::StatusCode::NOT_FOUND } else { axum::http::StatusCode::NO_CONTENT } } }).get(|axum::extract::Path(id): axum::extract::Path<String>| async move { axum::Json(serde_json::json!({"id":id,"status":"queued"})) }))).await.unwrap();
    });
    sqlx::query(&format!("UPDATE {schema}.channels SET base_url = $1 WHERE id = 10")).bind(format!("http://{upstream_addr}")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, upstream_url) VALUES (9, 'cancel-test', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'task', 10, '/contents/generations')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET billing_features = $1 WHERE id = 9")).bind(&features).execute(&pool).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = axum::Router::new().route("/task_logs/{log_id}/cancel", axum::routing::post(crate::api::task_logs::user_cancel_task_log))
        .layer(axum::Extension(crate::auth::Claims { sub: "user".into(), username: "user".into(), role: "user".into(), exp: usize::MAX, iat: 0, imp_by: None, team_view_team_id: None, team_view_by: None, admin_entry_hash: None })).with_state(state.clone());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
    let url = format!("http://{addr}/task_logs/cancel-test/cancel");
    let response = state.http_client.post(&url).send().await.unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, axum::http::StatusCode::OK, "{body}");
    assert_eq!(state.http_client.post(&url).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
    let cancelled: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users) FROM {schema}.logs WHERE id = 9")).fetch_one(&pool).await.unwrap();
    assert_eq!(cancelled, (499, 0.0, 9.5, 0.5));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, upstream_url) VALUES (9001, 'cancel-missing', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'missing', 10, '/contents/generations')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET billing_features = $1 WHERE id = 9001")).bind(&features).execute(&pool).await.unwrap();
    assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/cancel-missing/cancel")).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
    let unknown: (i64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT is_completed, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 9001) FROM {schema}.logs WHERE id = 9001")).fetch_one(&pool).await.unwrap();
    assert_eq!(unknown, (0, 2.0, 9.5, 0.5, 0));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features, task_id, channel_id, upstream_url) VALUES (9002, 'cancel-retry', 1, 'user', 'model', 2, 0.5, '预扣冻结', $1, 'retry-task', 10, '/contents/generations')")).bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch) SELECT 9002, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch FROM {schema}.mc_task_quota_period_snapshots WHERE log_id = 9")).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("CREATE FUNCTION {schema}.reject_cancel_refund() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected refund failure'; END $$; CREATE TRIGGER reject_cancel_refund BEFORE UPDATE ON {schema}.users FOR EACH ROW EXECUTE FUNCTION {schema}.reject_cancel_refund()")).execute(&pool).await.unwrap();
    let retry_url = format!("http://{addr}/task_logs/cancel-retry/cancel");
    assert_eq!(state.http_client.post(&retry_url).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
    let proof: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_volc_cancel_receipts WHERE log_id = 9002")).fetch_one(&pool).await.unwrap(); assert_eq!(proof, 1);
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 3);
    sqlx::query(&format!("DROP TRIGGER reject_cancel_refund ON {schema}.users")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 2 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert_eq!(state.http_client.post(&retry_url).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 3);
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET cost = 3 WHERE id = 9002")).execute(&pool).await.unwrap();
    assert_eq!(state.http_client.post(&retry_url).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 3);
    sqlx::query(&format!("UPDATE {schema}.logs SET cost = 2 WHERE id = 9002")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET endpoint = '/contents/generations' WHERE id = 9002")).execute(&pool).await.unwrap();
    let (first_retry, second_retry) = tokio::join!(state.http_client.post(&retry_url).send(), crate::relay::native::volcengine_task_cancel(axum::extract::State(state.clone()), axum::Extension(native_token.clone()), axum::extract::Path("retry-task".into())));
    let retry_status = first_retry.unwrap().status();
    assert_ne!(retry_status == axum::http::StatusCode::OK, second_retry.is_ok());
    assert!([axum::http::StatusCode::OK, axum::http::StatusCode::CONFLICT, axum::http::StatusCode::BAD_REQUEST].contains(&retry_status));
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 3);
    let recovered: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT is_completed, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users) FROM {schema}.logs WHERE id = 9002")).fetch_one(&pool).await.unwrap(); assert_eq!(recovered, (1, 0.0, 11.0, 1.0));
    let repeated_native = crate::relay::native::volcengine_task_cancel(axum::extract::State(state.clone()), axum::Extension(native_token.clone()), axum::extract::Path("retry-task".into())).await;
    assert!(matches!(repeated_native, Err(crate::error::AppError::Conflict(_))));
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 3);
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 9.5, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features, task_id, channel_id, upstream_url) VALUES (9003, 'cancel-concurrent', 1, 'user', 'model', 2, 0.5, '预扣冻结', $1, 'concurrent', 10, '/contents/generations')")).bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch) SELECT 9003, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch FROM {schema}.mc_task_quota_period_snapshots WHERE log_id = 9")).execute(&pool).await.unwrap();
    let concurrent_url = format!("http://{addr}/task_logs/cancel-concurrent/cancel");
    let (first, second) = tokio::join!(state.http_client.post(&concurrent_url).send(), state.http_client.post(&concurrent_url).send());
    let statuses = [first.unwrap().status(), second.unwrap().status()];
    assert_eq!(statuses.iter().filter(|status| **status == axum::http::StatusCode::OK).count(), 1);
    assert!(statuses.iter().all(|status| [axum::http::StatusCode::OK, axum::http::StatusCode::CONFLICT, axum::http::StatusCode::BAD_REQUEST].contains(status)));
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 4);
    let concurrent: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT is_completed, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users) FROM {schema}.logs WHERE id = 9003")).fetch_one(&pool).await.unwrap(); assert_eq!(concurrent, (1, 0.0, 11.0, 1.0));
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 9.5, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features, task_id, channel_id, upstream_url) VALUES (9004, 'cancel-held', 1, 'user', 'model', 2, 0.5, '预扣冻结', $1, 'held', 10, '/contents/generations')")).bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_volc_cancel_claims (log_id, claim_token) VALUES (9004, $1)")).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
    assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/cancel-held/cancel")).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 4);
    // Native and task-log entry points contend for the same persistent claim.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features, task_id, channel_id, upstream_url, endpoint) VALUES (9005, 'cancel-cross', 1, 'user', 'model', 2, 0.5, '预扣冻结', $1, 'concurrent', 10, '/contents/generations', '/contents/generations')")).bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch) SELECT 9005, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch FROM {schema}.mc_task_quota_period_snapshots WHERE log_id = 9")).execute(&pool).await.unwrap();
    let cross_url = format!("http://{addr}/task_logs/cancel-cross/cancel");
    let (http_result, native_result) = tokio::join!(state.http_client.post(&cross_url).send(), crate::relay::native::volcengine_task_cancel(axum::extract::State(state.clone()), axum::Extension(native_token.clone()), axum::extract::Path("concurrent".into())));
    let http_status = http_result.unwrap().status();
    assert_ne!(http_status == axum::http::StatusCode::OK, native_result.is_ok());
    assert!([axum::http::StatusCode::OK, axum::http::StatusCode::CONFLICT, axum::http::StatusCode::BAD_REQUEST].contains(&http_status));
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 5);
    let cross: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT is_completed, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users) FROM {schema}.logs WHERE id = 9005")).fetch_one(&pool).await.unwrap(); assert_eq!(cross, (1, 0.0, 11.0, 1.0));
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 9.5, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features, task_id, channel_id, upstream_url, endpoint) VALUES (9006, 'cancel-native-missing', 1, 'user', 'model', 2, 0.5, '预扣冻结', $1, 'missing', 10, '/contents/generations', '/contents/generations')")).bind(&features).execute(&pool).await.unwrap();
    let missing = crate::relay::native::volcengine_task_cancel(axum::extract::State(state.clone()), axum::Extension(native_token.clone()), axum::extract::Path("missing".into())).await;
    assert!(matches!(missing, Err(crate::error::AppError::Conflict(_))));
    assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/cancel-native-missing/cancel")).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 6);
    let missing_state: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT is_completed, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users) FROM {schema}.logs WHERE id = 9006")).fetch_one(&pool).await.unwrap(); assert_eq!(missing_state, (0, 2.0, 9.5, 0.5));
    // A separate process must contend with the HTTP entry point on the database claim.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features, task_id, channel_id, upstream_url) VALUES (9007, 'cancel-process', 1, 'user', 'model', 2, 0.5, '预扣冻结', $1, 'concurrent', 10, '/contents/generations')")).bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch) SELECT 9007, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch FROM {schema}.mc_task_quota_period_snapshots WHERE log_id = 9")).execute(&pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query(&format!("SELECT id FROM {schema}.logs WHERE id = 9007 FOR UPDATE")).fetch_one(&mut *writer).await.unwrap();
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
    let mut child = ChildGuard(std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "relay::task::tests::merchant_volc_cancel_external_worker", "--nocapture"])
        .env("MERCHANT_TEST_DATABASE_URL", std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap()).env("MERCHANT_VOLC_TEST_SCHEMA", &schema)
        .spawn().unwrap());
    let process_url = format!("http://{addr}/task_logs/cancel-process/cancel");
    let client = state.http_client.clone();
    let http = tokio::spawn(async move { client.post(process_url).send().await.unwrap().status() });
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            assert!(child.0.try_wait().unwrap().is_none(), "cancellation subprocess exited before contention");
            let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT%FROM logs%FOR UPDATE%'").fetch_one(&pool).await.unwrap();
            if waiting >= 2 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    writer.commit().await.unwrap();
    let http_status = tokio::time::timeout(std::time::Duration::from_secs(10), http).await.unwrap().unwrap();
    assert!([axum::http::StatusCode::OK, axum::http::StatusCode::CONFLICT, axum::http::StatusCode::BAD_REQUEST].contains(&http_status));
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop { if let Some(status) = child.0.try_wait().unwrap() { assert!(status.success()); break; } tokio::time::sleep(std::time::Duration::from_millis(20)).await; }
    }).await.unwrap();
    assert_eq!(delete_count.load(std::sync::atomic::Ordering::SeqCst), 7);
    let cross_process: (i64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT is_completed, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_volc_cancel_claims WHERE log_id = 9007), (SELECT COUNT(*) FROM {schema}.mc_volc_cancel_receipts WHERE log_id = 9007) FROM {schema}.logs WHERE id = 9007")).fetch_one(&pool).await.unwrap();
    assert_eq!(cross_process, (1, 0.0, 11.0, 1.0, 1, 1));
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 9.5, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, upstream_url) VALUES (10, 'cancel-fail', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'task', 10, '/contents/generations')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET billing_features = $1 WHERE id = 10")).bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 10, 1, 'model', 2, 1, 2)")).execute(&pool).await.unwrap();
    assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/cancel-fail/cancel")).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
    let failed: (i64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 10) FROM {schema}.logs WHERE id = 10")).fetch_one(&pool).await.unwrap();
    assert_eq!(failed, (200, 2.0, 9.5, 0.5, 1));
    // The native API uses token authentication and must also commit refunds only once.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, endpoint) VALUES (11, 1, 'user', 'model', 2, 0.5, '预扣冻结', 'native-task', 10, '/contents/generations')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET billing_features = $1 WHERE id = 11")).bind(&features).execute(&pool).await.unwrap();
    let cancel_native = || crate::relay::native::volcengine_task_cancel(
        axum::extract::State(state.clone()), axum::Extension(native_token.clone()), axum::extract::Path("native-task".into()),
    );
    let (first, second) = tokio::join!(cancel_native(), cancel_native());
    assert!(first.is_ok() || second.is_ok());
    let native_refund: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users) FROM {schema}.logs WHERE id = 11")).fetch_one(&pool).await.unwrap();
    assert_eq!(native_refund, (499, 0.0, 9.5, 0.5));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, endpoint) VALUES (12, 1, 'user', 'model', 2, 0.5, '预扣冻结', 'native-fail', 10, '/contents/generations')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 12, 1, 'model', 2, 1, 2)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET billing_features = $1 WHERE id = 12")).bind(&features).execute(&pool).await.unwrap();
    let native_failure = crate::relay::native::volcengine_task_cancel(
        axum::extract::State(state.clone()), axum::Extension(native_token.clone()), axum::extract::Path("native-fail".into()),
    ).await;
    assert!(matches!(native_failure, Err(crate::error::AppError::Conflict(_))));
    let native_rollback: (i64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 12) FROM {schema}.logs WHERE id = 12")).fetch_one(&pool).await.unwrap();
    assert_eq!(native_rollback, (200, 2.0, 9.5, 0.5, 1));
    #[cfg(feature = "plugin_comfyui")]
    {
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, upstream_url) VALUES (13, 'comfy-cancel', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'comfy-task', 10, '')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, status) VALUES (13, 13, 'queued')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 13, 1, 'model', 2, 1, 2)")).execute(&pool).await.unwrap();
        let comfy_url = format!("http://{addr}/task_logs/comfy-cancel/cancel");
        assert_eq!(state.http_client.post(&comfy_url).send().await.unwrap().status(), axum::http::StatusCode::CONFLICT);
        let failed: (String, Option<i64>, i64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.status_code, l.cost, u.balance, u.gift_balance, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 13) FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 13 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 13")).fetch_one(&pool).await.unwrap();
        assert_eq!(failed, ("cancelled".into(), Some(13), 200, 2.0, 8.0, 0.0, 1));
        sqlx::query(&format!("UPDATE {schema}.mc_profit_events SET profit = 0.5 WHERE source_log_id = 13")).execute(&pool).await.unwrap();
        let (first, second) = tokio::join!(state.http_client.post(&comfy_url).send(), state.http_client.post(&comfy_url).send());
        assert!(first.unwrap().status().is_success() || second.unwrap().status().is_success());
        let refunded: (Option<i64>, i64, f64, f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT q.log_id, l.status_code, l.cost, u.balance, u.gift_balance, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 13), (SELECT SUM(profit) FROM {schema}.mc_profit_events WHERE source_log_id = 13) FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 13 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 13")).fetch_one(&pool).await.unwrap();
        assert_eq!(refunded, (None, 499, 0.0, 9.5, 0.5, 2, 0.0));

        // A dispatched task must be stopped on its node before its prepayment is refunded.
        let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let allow_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let invalid_queue = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let history_mode = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        let legacy_interrupts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let atomic_supported = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let prompt_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let prompt_success = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let recovery_mode = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        let submitted_token = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let node = axum::Router::new()
            .route("/queue", axum::routing::get({ let stopped = stopped.clone(); let invalid_queue = invalid_queue.clone(); let recovery_mode = recovery_mode.clone(); let submitted_token = submitted_token.clone(); move || { let stopped = stopped.clone(); let invalid_queue = invalid_queue.clone(); let recovery_mode = recovery_mode.clone(); let submitted_token = submitted_token.clone(); async move {
                let mode = recovery_mode.load(std::sync::atomic::Ordering::SeqCst);
                let token = submitted_token.lock().unwrap().clone();
                axum::Json(if mode == 1 { serde_json::json!({"queue_running": [[0, token, {}, {"client_id": token}]], "queue_pending": []}) } else if mode == 2 { serde_json::json!({"queue_running": [[0, token, {}, {"client_id": token}], [1, "00000000-0000-4000-8000-000000000001", {}, {"client_id": token}]], "queue_pending": []}) } else if mode == 3 { serde_json::json!({"queue_running": [[0, token, {}, {"client_id": "wrong"}]], "queue_pending": []}) } else if mode == 4 { serde_json::json!({"queue_running": [], "queue_pending": []}) } else if mode == 5 { serde_json::json!({"queue_running": [[0, "00000000-0000-4000-8000-000000000002", {}, {"client_id": token}]], "queue_pending": []}) } else if stopped.load(std::sync::atomic::Ordering::SeqCst) && invalid_queue.load(std::sync::atomic::Ordering::SeqCst) { serde_json::json!({"queue_pending": []}) } else if stopped.load(std::sync::atomic::Ordering::SeqCst) { serde_json::json!({"queue_running": [], "queue_pending": []}) } else { serde_json::json!({"queue_running": [[0, "dispatched-prompt"]], "queue_pending": []}) })
            }}}))
            .route("/api/jobs/{id}/cancel", axum::routing::post({ let stopped = stopped.clone(); let allow_stop = allow_stop.clone(); let atomic_supported = atomic_supported.clone(); move |axum::extract::Path(id): axum::extract::Path<String>| { let stopped = stopped.clone(); let allow_stop = allow_stop.clone(); let atomic_supported = atomic_supported.clone(); async move {
                let cancelled = atomic_supported.load(std::sync::atomic::Ordering::SeqCst) && id == "dispatched-prompt" && allow_stop.load(std::sync::atomic::Ordering::SeqCst);
                if cancelled { stopped.store(true, std::sync::atomic::Ordering::SeqCst); }
                (if atomic_supported.load(std::sync::atomic::Ordering::SeqCst) { axum::http::StatusCode::OK } else { axum::http::StatusCode::NOT_FOUND }, axum::Json(serde_json::json!({"cancelled": cancelled})))
            }}}))
            .route("/interrupt", axum::routing::post({ let stopped = stopped.clone(); let allow_stop = allow_stop.clone(); let legacy_interrupts = legacy_interrupts.clone(); move || { let stopped = stopped.clone(); let allow_stop = allow_stop.clone(); let legacy_interrupts = legacy_interrupts.clone(); async move {
                legacy_interrupts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if allow_stop.load(std::sync::atomic::Ordering::SeqCst) { stopped.store(true, std::sync::atomic::Ordering::SeqCst); }
                axum::http::StatusCode::NO_CONTENT
            }}}))
            .route("/prompt", axum::routing::post({ let prompt_calls = prompt_calls.clone(); let prompt_success = prompt_success.clone(); let submitted_token = submitted_token.clone(); move |axum::Json(body): axum::Json<serde_json::Value>| { let prompt_calls = prompt_calls.clone(); let prompt_success = prompt_success.clone(); let submitted_token = submitted_token.clone(); async move {
                prompt_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let token = body["prompt_id"].as_str().unwrap_or("");
                assert_eq!(body["client_id"].as_str().unwrap_or(""), token);
                *submitted_token.lock().unwrap() = token.to_owned();
                if prompt_success.load(std::sync::atomic::Ordering::SeqCst) { r#"{"prompt_id":"accepted-prompt","node_errors":{"partial":"ignored"}}"# } else { "accepted but response lost" }
            }}}))
            .route("/history/{id}", axum::routing::get({ let stopped = stopped.clone(); let history_mode = history_mode.clone(); let recovery_mode = recovery_mode.clone(); let submitted_token = submitted_token.clone(); move || { let stopped = stopped.clone(); let history_mode = history_mode.clone(); let recovery_mode = recovery_mode.clone(); let submitted_token = submitted_token.clone(); async move {
                let mode = recovery_mode.load(std::sync::atomic::Ordering::SeqCst);
                let token = submitted_token.lock().unwrap().clone();
                axum::Json(if mode == 4 { serde_json::json!({(token.clone()): {"prompt": [0, token, {}, {"client_id": token}]}}) } else if mode == 6 { serde_json::json!({"accepted-prompt": {"status": {"status_str": "error", "completed": true}}}) } else if mode == 7 { serde_json::json!({"accepted-prompt": {"status": {"status_str": "success", "completed": true}, "outputs": {}}}) } else if mode == 8 { serde_json::json!({"accepted-prompt": {"status": {"status_str": "error", "completed": false}}}) } else if mode == 9 { serde_json::json!({"accepted-prompt": {"status": {"status_str": "error", "completed": false}, "outputs": {"1": {"videos": [{"filename": "done.mp4"}]}}}}) } else if mode == 10 { serde_json::json!({"accepted-prompt": {"status": {"status_str": "success", "completed": true}, "outputs": {"1": {"videos": [{"filename": "done.mp4"}]}}}}) } else if mode == 11 { serde_json::json!({"race-proof": {"status": {"status_str": "success", "completed": true, "messages": [["execution_success", {"timestamp": 1700000000}]]}, "outputs": {"1": {"videos": [{"filename": "race.mp4"}]}}}}) } else if mode != 0 || !stopped.load(std::sync::atomic::Ordering::SeqCst) { serde_json::json!({}) } else { match history_mode.load(std::sync::atomic::Ordering::SeqCst) {
                    1 => serde_json::json!({"dispatched-prompt": null}),
                    2 => serde_json::json!({"dispatched-prompt": {}}),
                    3 => serde_json::json!({"dispatched-prompt": {"status": {"status_str": "error", "completed": true}}}),
                    4 => serde_json::json!({}),
                    5 => serde_json::json!({"dispatched-prompt": {"status": {"status_str": "error", "completed": false}, "outputs": {"1": {"videos": [{}, {"filename": "done.mp4"}]}}}}),
                    _ => serde_json::json!({"dispatched-prompt": {"status": {"status_str": "error"}}}),
                } })
            }}}))
            .layer(axum::middleware::from_fn(|request: axum::extract::Request, next: axum::middleware::Next| async move {
                assert!(!request.headers().contains_key(axum::http::header::AUTHORIZATION));
                next.run(request).await
            }));
        let node_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let node_addr = node_listener.local_addr().unwrap();
        let node_server = tokio::spawn(async move { axum::serve(node_listener, node).await.unwrap(); });
        sqlx::query(&format!("CREATE TABLE {schema}.comfyui_servers (id BIGINT PRIMARY KEY, base_url TEXT NOT NULL, auth_header TEXT NOT NULL, timeout_secs BIGINT NOT NULL, is_active BIGINT NOT NULL DEFAULT 1)")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_servers (id, base_url, auth_header, timeout_secs) VALUES (1, $1, '', 5)")).bind(format!("http://{node_addr}")).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, upstream_url) VALUES (141, 'comfy-unbound', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'comfy-unbound-task', 10, ''), (142, 'comfy-admit-race', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'comfy-admit-race-task', 10, '')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status) VALUES (141, 141, 1, NULL, 'running'), (142, 142, NULL, NULL, 'queued')")).execute(&pool).await.unwrap();
        let unbound_url = format!("http://{addr}/task_logs/comfy-unbound/cancel");
        assert_eq!(state.http_client.post(&unbound_url).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
        sqlx::query(&format!("UPDATE {schema}.comfyui_request_queue SET status = 'queued' WHERE id = 141")).execute(&pool).await.unwrap();
        assert_eq!(state.http_client.post(&unbound_url).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
        let unbound_queued: (String, Option<i64>, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 141")).fetch_one(&pool).await.unwrap();
        assert_eq!(unbound_queued, ("queued".into(), Some(141), 2.0, 8.0, 0.0));
        sqlx::query(&format!("UPDATE {schema}.comfyui_request_queue SET status = 'cancelled' WHERE id = 141")).execute(&pool).await.unwrap();
        assert_eq!(state.http_client.post(&unbound_url).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
        let mut admission = pool.begin().await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.comfyui_request_queue SET status = 'running', server_id = 1 WHERE id = 142")).execute(&mut *admission).await.unwrap();
        let race_client = state.http_client.clone();
        let race_url = format!("http://{addr}/task_logs/comfy-admit-race/cancel");
        let race = tokio::spawn(async move { race_client.post(&race_url).send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE comfyui_request_queue q SET status = ''cancelled''%')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        admission.commit().await.unwrap();
        assert_eq!(race.await.unwrap(), axum::http::StatusCode::BAD_REQUEST);
        let preserved: (String, Option<i64>, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 142")).fetch_one(&pool).await.unwrap();
        assert_eq!(preserved, ("running".into(), Some(142), 2.0, 8.0, 0.0));
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, upstream_url) VALUES (14, 'comfy-dispatched', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'comfy-dispatched-task', 10, '')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status) VALUES (14, 14, 1, 'dispatched-prompt', 'running')")).execute(&pool).await.unwrap();
        assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/comfy-dispatched/cancel")).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
        let still_frozen: (String, Option<i64>, i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.status_code, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 14 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 14")).fetch_one(&pool).await.unwrap();
        assert_eq!(still_frozen, ("running".into(), Some(14), 200, 2.0, 8.0, 0.0));
        crate::api::plugins::comfyui_bridge::test_bind_submit_route(&state, 14, &format!("http://{node_addr}")).await;
        let replacement = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let replacement_url = format!("http://{}", replacement.local_addr().unwrap());
        drop(replacement);
        sqlx::query(&format!("UPDATE {schema}.comfyui_servers SET base_url = $1, auth_header = 'rotated' WHERE id = 1")).bind(&replacement_url).execute(&pool).await.unwrap();
        assert_eq!(legacy_interrupts.load(std::sync::atomic::Ordering::SeqCst), 0);
        atomic_supported.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/comfy-dispatched/cancel")).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
        allow_stop.store(true, std::sync::atomic::Ordering::SeqCst);
        invalid_queue.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/comfy-dispatched/cancel")).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
        let unchanged: (String, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.status, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 14")).fetch_one(&pool).await.unwrap();
        assert_eq!(unchanged, ("running".into(), 2.0, 8.0, 0.0));
        invalid_queue.store(false, std::sync::atomic::Ordering::SeqCst);
        for mode in [1, 2, 3, 4, 5] {
            history_mode.store(mode, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/comfy-dispatched/cancel")).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
            let unchanged: (String, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.status, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 14")).fetch_one(&pool).await.unwrap();
            assert_eq!(unchanged, ("running".into(), 2.0, 8.0, 0.0));
        }
        history_mode.store(0, std::sync::atomic::Ordering::SeqCst);
        assert!(state.http_client.post(format!("http://{addr}/task_logs/comfy-dispatched/cancel")).send().await.unwrap().status().is_success());
        assert!(stopped.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(legacy_interrupts.load(std::sync::atomic::Ordering::SeqCst), 0);
        let dispatched: (Option<i64>, i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.log_id, l.status_code, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 14 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 14")).fetch_one(&pool).await.unwrap();
        assert_eq!(dispatched, (None, 499, 0.0, 9.5, 0.5));
        sqlx::query(&format!("UPDATE {schema}.comfyui_servers SET base_url = $1, auth_header = '' WHERE id = 1")).bind(format!("http://{node_addr}")).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, channel_id, upstream_url) VALUES (9000210, 'comfy-conflicting-cancel', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'conflicting-cancel-task', 10, '')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status) VALUES (9000210, 9000210, 1, 'dispatched-prompt', 'running')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id) VALUES (9000210, 9000210, 'conflicting-cancel-task', 1)")).execute(&pool).await.unwrap();
        crate::api::plugins::comfyui_bridge::test_bind_submit_route(&state, 9000210, &format!("http://{node_addr}")).await;
        history_mode.store(5, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(state.http_client.post(format!("http://{addr}/task_logs/comfy-conflicting-cancel/cancel")).send().await.unwrap().status(), axum::http::StatusCode::BAD_REQUEST);
        let evidence: (i64, String, f64, i64) = sqlx::query_as(&format!("SELECT q.mc_delivery_review, j.output_url, l.cost, l.is_completed FROM {schema}.comfyui_request_queue q JOIN {schema}.comfyui_jobs j ON j.queue_id = q.id JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = 9000210")).fetch_one(&pool).await.unwrap();
        assert_eq!((evidence.0, evidence.2, evidence.3), (1, 2.0, 0));
        assert!(evidence.1.contains("done.mp4"));
        let observations: (i64, bool) = sqlx::query_as(&format!("SELECT COUNT(*), bool_and(length(fingerprint) = 64 AND kind = 'output_conflict' AND merchant_id = 1 AND user_id = 'user' AND task_id = 'conflicting-cancel-task') FROM {schema}.mc_comfyui_review_events WHERE log_id = 9000210")).fetch_one(&pool).await.unwrap();
        assert_eq!(observations, (1, true));
        history_mode.store(0, std::sync::atomic::Ordering::SeqCst);
        assert!(!super::settle::settle_failure(&state, 9000210, "upstream failed", 400, 0, None).await);
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id) VALUES (143, 'comfy-timeout', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'comfy-timeout-task')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, admitted_at) VALUES (143, 143, 1, 'dispatched-prompt', 'running', now() - interval '1 hour')")).execute(&pool).await.unwrap();
        crate::api::plugins::comfyui_bridge::test_bind_submit_route(&state, 143, &format!("http://{node_addr}")).await;
        stopped.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(crate::api::plugins::comfyui_bridge::test_queued_timeout_candidate(&state, 143).await.is_err());
        assert!(!stopped.load(std::sync::atomic::Ordering::SeqCst));
        atomic_supported.store(false, std::sync::atomic::Ordering::SeqCst);
        crate::api::plugins::comfyui_bridge::expire_running(&state, 10).await;
        let timeout_waiting: (String, Option<i64>, f64, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.cost, u.balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 143 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 143")).fetch_one(&pool).await.unwrap();
        assert_eq!(timeout_waiting, ("running".into(), Some(143), 2.0, 8.0));
        assert_eq!(legacy_interrupts.load(std::sync::atomic::Ordering::SeqCst), 0);
        atomic_supported.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::api::plugins::comfyui_bridge::expire_running(&state, 10).await;
        let timeout_done: (String, Option<i64>, i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.status_code, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 143 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 143")).fetch_one(&pool).await.unwrap();
        assert_eq!(timeout_done, ("timeout".into(), None, 499, 0.0, 9.5, 0.5));
        assert_eq!(legacy_interrupts.load(std::sync::atomic::Ordering::SeqCst), 0);
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, log_id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id) VALUES (144, 'comfy-queue-timeout', 1, 'user', 'model', 2, 0.5, '预扣冻结', 'comfy-queue-timeout-task')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 144, 1, 'model', 2, 1, 2)")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, status, created_at) VALUES (144, 144, 'queued', now() - interval '1 hour')")).execute(&pool).await.unwrap();
        crate::api::plugins::comfyui_bridge::expire_queued(&state, 10, 0).await;
        let timeout_rollback: (String, Option<i64>, f64, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.cost, u.balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 144 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 144")).fetch_one(&pool).await.unwrap();
        assert_eq!(timeout_rollback, ("cancelled".into(), Some(144), 2.0, 8.0));
        sqlx::query(&format!("UPDATE {schema}.mc_profit_events SET profit = 0.5 WHERE source_log_id = 144")).execute(&pool).await.unwrap();
        crate::api::plugins::comfyui_bridge::expire_queued(&state, 10, 0).await;
        let timeout_retry: (String, Option<i64>, i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, l.status_code, l.cost, u.balance, u.gift_balance FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 144 JOIN {schema}.users u ON u.id = l.user_id WHERE q.id = 144")).fetch_one(&pool).await.unwrap();
        assert_eq!(timeout_retry, ("timeout".into(), None, 499, 0.0, 9.5, 0.5));
        sqlx::query(&format!("INSERT INTO {schema}.users (id, balance, gift_balance) VALUES ('platform-user', 8, 0)")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (145, 0, 'platform-user', 'model', 2, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, status, admitted_at) VALUES (145, 145, 'running', now() - interval '1 hour')")).execute(&pool).await.unwrap();
        crate::api::plugins::comfyui_bridge::expire_running(&state, 10).await;
        let platform_timeout: (String, Option<i64>) = sqlx::query_as(&format!("SELECT status, log_id FROM {schema}.comfyui_request_queue WHERE id = 145")).fetch_one(&pool).await.unwrap();
        assert_eq!(platform_timeout, ("timeout".into(), None));
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (146, 1, 'user', 'model', 2, 0.5, '预扣冻结'), (147, 0, 'platform-user', 'model', 2, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, status) VALUES (146, 146, 1, 'running'), (147, 147, 1, 'running')")).execute(&pool).await.unwrap();
        let (first, second) = tokio::join!(crate::api::plugins::comfyui_bridge::begin_submit(&state, 146, 1, 146), crate::api::plugins::comfyui_bridge::begin_submit(&state, 146, 1, 146));
        assert!(matches!((&first, &second), (Ok(Some(_)), Err(_)) | (Err(_), Ok(Some(_)))));
        crate::api::plugins::comfyui_bridge::finish_failed(&state, 146, "response lost").await;
        let uncertain: (String, Option<i64>, i64, Option<String>, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, q.mc_submit_started, q.prompt_id, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = 146 WHERE q.id = 146")).fetch_one(&pool).await.unwrap();
        assert_eq!(uncertain, ("running".into(), Some(146), 1, None, 2.0));
        sqlx::query(&format!("UPDATE {schema}.logs SET created_at = now() - interval '3 days' WHERE id = 146")).execute(&pool).await.unwrap();
        let aged_filter = super::poller::active_poll_filter(24);
        let before_recovery: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM {schema}.logs logs WHERE id = 146 AND {aged_filter})")).fetch_one(&state.db.pool).await.unwrap();
        assert!(!before_recovery);
        assert!(!super::settle::settle_failure(&state, 146, "stale_freeze_timeout", 408, 0, None).await);
        assert!(!super::settle::settle_failure(&state, 146, "auto_poll_fail:unreachable", 502, 0, None).await);
        let still_frozen: f64 = sqlx::query_scalar(&format!("SELECT cost FROM {schema}.logs WHERE id = 146")).fetch_one(&pool).await.unwrap();
        assert_eq!(still_frozen, 2.0);
        assert!(crate::api::plugins::comfyui_bridge::bind_merchant_prompt(&state, 146, 1, 146, "").await.is_err());
        crate::api::plugins::comfyui_bridge::bind_merchant_prompt(&state, 146, 1, 146, "merchant-prompt").await.unwrap();
        let after_recovery: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM {schema}.logs logs WHERE id = 146 AND {aged_filter})")).fetch_one(&state.db.pool).await.unwrap();
        assert!(after_recovery);
        assert!(!super::settle::settle_failure(&state, 146, "auto_poll_fail:unreachable", 502, 0, None).await);
        assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, 146, 1, 146).await.is_err());
        assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, 147, 1, 147).await.unwrap().is_none());
        crate::api::plugins::comfyui_bridge::finish_failed(&state, 147, "platform failure").await;
        let platform_failed: (String, Option<i64>) = sqlx::query_as(&format!("SELECT status, log_id FROM {schema}.comfyui_request_queue WHERE id = 147")).fetch_one(&pool).await.unwrap();
        assert_eq!(platform_failed, ("failed".into(), None));
        for id in 150_i64..153 {
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES ($1, 1, 'user', 'model', 2, 0.5, '预扣冻结')")).bind(id).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, status) VALUES ($1, $1, 1, 'running')")).bind(id).execute(&pool).await.unwrap();
            let (claim, refund) = tokio::join!(crate::api::plugins::comfyui_bridge::begin_submit(&state, id, 1, id), super::settle::settle_failure(&state, id, "stale_freeze_timeout", 408, 0, None));
            assert!(matches!((claim, refund), (Ok(Some(_)), false) | (Err(_), true)));
            let (started, completed, cost): (i64, i64, f64) = sqlx::query_as(&format!("SELECT q.mc_submit_started, l.is_completed, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = $1")).bind(id).fetch_one(&pool).await.unwrap();
            assert!(matches!((started, completed, cost), (1, 0, 2.0) | (0, 1, 0.0)));
        }
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (153, 1, 'user', 'model', 2, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
        assert!(!super::settle::settle_failure(&state, 153, "stale_freeze_timeout", 408, 0, None).await);
        assert!(super::settle::settle_failure(&state, 153, "confirmed upstream failure", 400, 0, None).await);
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, status) VALUES (153, 153, 1, 'running')")).execute(&pool).await.unwrap();
        assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, 153, 1, 153).await.is_err());
        let refunded_first: (i64, i64, f64) = sqlx::query_as(&format!("SELECT q.mc_submit_started, l.is_completed, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = 153")).fetch_one(&pool).await.unwrap();
        assert_eq!(refunded_first, (0, 1, 0.0));
        Box::pin(async {
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, is_completed, created_at, billing_features) VALUES (160, 1, 'user', 'model', 2, 0, '冻结', 0, now() - interval '5 days', '{{}}'), (161, 1, 'user', 'model', 2, 0, '冻结', 0, now() - interval '5 days', '{{}}'), (162, 1, 'user', 'model', 0, 0, '完成', 1, now() - interval '5 days', '{{}}'), (163, 0, 'platform-user', 'model', 0, 0, '完成', 1, now() - interval '5 days', '{{}}'), (165, 0, 'platform-user', 'model', 2, 0, '冻结', 0, now() - interval '5 days', '{{}}'), (166, 0, 'platform-user', 'model', 2, 0, '冻结', 0, now() - interval '5 days', '{{\"locked_merchant\":{{}}}}'), (167, 1, 'user', 'model', 0, 0, '完成', 1, now() - interval '5 days', '{{}}')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, status, mc_submit_started, created_at) VALUES (160,160,'running',1,now()-interval '5 days'), (161,161,'cancelled',1,now()-interval '5 days'), (162,NULL,'timeout',1,now()-interval '5 days'), (163,163,'succeeded',0,now()-interval '5 days'), (164,NULL,'cancelled',1,now()-interval '5 days'), (165,165,'running',0,now()-interval '5 days'), (166,166,'running',0,now()-interval '5 days'), (167,167,'succeeded',0,now()-interval '5 days')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id) VALUES (160,160),(161,161),(162,162),(163,163),(164,164),(165,165),(166,166),(167,167)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.users (id, balance, gift_balance) VALUES ('race-user', 8, 0)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, created_at) VALUES (168, 0, 'race-user', 'model', 2, 0, '冻结', now() - interval '5 days')")).execute(&pool).await.unwrap();
            sqlx::raw_sql(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, status, created_at) VALUES (168,168,'running',now()-interval '5 days'); INSERT INTO {schema}.comfyui_jobs (log_id, queue_id) VALUES (168,168)")).execute(&pool).await.unwrap();
            let mut locked = pool.begin().await.unwrap();
            sqlx::query(&format!("SELECT id FROM {schema}.logs WHERE id = 167 FOR UPDATE")).execute(&mut *locked).await.unwrap();
            sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 1 WHERE id = 'race-user'")).execute(&mut *locked).await.unwrap();
            crate::api::plugins::manager::logs::cleanup_comfyui_queue(&state, 1).await;
            crate::api::plugins::manager::logs::cleanup_comfyui_jobs(&state, 1).await;
            let queues: Vec<i64> = sqlx::query_scalar(&format!("SELECT id FROM {schema}.comfyui_request_queue WHERE id BETWEEN 160 AND 167 ORDER BY id")).fetch_all(&pool).await.unwrap();
            let jobs: Vec<i64> = sqlx::query_scalar(&format!("SELECT log_id FROM {schema}.comfyui_jobs WHERE log_id BETWEEN 160 AND 167 ORDER BY log_id")).fetch_all(&pool).await.unwrap();
            assert_eq!(queues, vec![160, 161, 164, 165, 166, 167]);
            assert_eq!(jobs, vec![160, 161, 164, 166, 167]);
            assert!(!super::settle::settle_failure(&state, 160, "stale_freeze_timeout", 408, 0, None).await);
            let race_job: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.comfyui_jobs WHERE log_id = 168")).fetch_one(&pool).await.unwrap();
            assert_eq!(race_job, 1);
            locked.commit().await.unwrap();
            crate::api::plugins::manager::logs::cleanup_comfyui_queue(&state, 1).await;
            crate::api::plugins::manager::logs::cleanup_comfyui_jobs(&state, 1).await;
            let retried: (i64, i64) = sqlx::query_as(&format!("SELECT (SELECT COUNT(*) FROM {schema}.comfyui_request_queue WHERE id = 167), (SELECT COUNT(*) FROM {schema}.comfyui_jobs WHERE log_id = 167)")).fetch_one(&pool).await.unwrap();
            assert_eq!(retried, (0, 0));
            let still_merchant: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.comfyui_jobs WHERE log_id = 168")).fetch_one(&pool).await.unwrap();
            assert_eq!(still_merchant, 1);
        }).await;
        Box::pin(async {
            sqlx::raw_sql(&format!("CREATE TABLE {schema}.plugin_configs (plugin_name TEXT, config_key TEXT, config_value TEXT); CREATE TABLE {schema}.comfyui_workflows (id BIGINT PRIMARY KEY, prompt_template TEXT NOT NULL, param_map TEXT NOT NULL, is_active BIGINT NOT NULL, content_audit BIGINT NOT NULL, output_node_id TEXT NOT NULL DEFAULT '')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_workflows (id, prompt_template, param_map, is_active, content_audit) VALUES (1, $1, '{{}}', 1, 0)")).bind(serde_json::json!({"1":{"class_type":"Example","inputs":{}}}).to_string()).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (170,1,'user','model',2,0.5,'预扣冻结'),(171,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, status, admitted_at, mc_submit_guard_version) VALUES (170,170,1,'running',now(),1),(171,171,1,'running',now(),1)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id) VALUES (170,170,'dispatch-lost'),(171,171,'dispatch-success')")).execute(&pool).await.unwrap();
            let body = serde_json::json!({});
            let lost = crate::api::plugins::comfyui_bridge::dispatch_queue_body(&state, 170, &body, 1, "user", "", 170).await;
            assert!(lost.is_err());
            let lost_state: (String, Option<i64>, i64, Option<String>, f64) = sqlx::query_as(&format!("SELECT q.status, q.log_id, q.mc_submit_started, q.prompt_id, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = 170")).fetch_one(&pool).await.unwrap();
            assert_eq!(lost_state, ("running".into(), Some(170), 1, None, 2.0));
            assert!(!crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await.contains(&170));
            assert!(crate::api::plugins::comfyui_bridge::dispatch_queue_body(&state, 170, &body, 1, "user", "", 170).await.is_err());
            assert_eq!(prompt_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
            prompt_success.store(true, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::dispatch_queue_body(&state, 171, &body, 1, "user", "", 171).await.is_ok());
            let accepted: (i64, String) = sqlx::query_as(&format!("SELECT mc_submit_started, prompt_id FROM {schema}.comfyui_request_queue WHERE id = 171")).fetch_one(&pool).await.unwrap();
            assert_eq!(accepted, (1, "accepted-prompt".into()));
            let stored_job_server: i64 = sqlx::query_scalar(&format!("SELECT server_id FROM {schema}.comfyui_jobs WHERE log_id = 171")).fetch_one(&pool).await.unwrap();
            assert_eq!(stored_job_server, 0);
            let resolved_server = crate::api::plugins::comfyui_bridge::test_job_server_url(&state, "dispatch-success").await.unwrap();
            assert_eq!(resolved_server, format!("http://{node_addr}"));
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, server_id, status) VALUES (172, 999, 'running')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id) VALUES (172, 172, 'platform-server', 1)")).execute(&pool).await.unwrap();
            let platform_server = crate::api::plugins::comfyui_bridge::test_job_server_url(&state, "platform-server").await.unwrap();
            assert_eq!(platform_server, format!("http://{node_addr}"));
            assert_eq!(prompt_calls.load(std::sync::atomic::Ordering::SeqCst), 2);
            sqlx::raw_sql(&format!("ALTER TABLE {schema}.comfyui_request_queue ADD COLUMN workflow_id BIGINT NOT NULL DEFAULT 1, ADD COLUMN prompt_preview TEXT NOT NULL DEFAULT '', ADD COLUMN channel_id BIGINT, ADD COLUMN channel_group_aid TEXT, ADD COLUMN dispatch_rule TEXT NOT NULL DEFAULT 'priority_weight', ADD COLUMN eligible_server_ids TEXT NOT NULL DEFAULT '[]'; ALTER TABLE {schema}.comfyui_servers ADD COLUMN name TEXT NOT NULL DEFAULT 'node'; ALTER TABLE {schema}.comfyui_workflows ADD COLUMN name TEXT NOT NULL DEFAULT 'workflow'; ALTER TABLE {schema}.users ADD COLUMN nickname TEXT, ADD COLUMN username TEXT")).execute(&pool).await.unwrap();
            sqlx::raw_sql(&format!("CREATE SEQUENCE {schema}.queue_test_sequence START 1000; ALTER TABLE {schema}.comfyui_request_queue ALTER COLUMN id SET DEFAULT nextval('{schema}.queue_test_sequence')")).execute(&pool).await.unwrap();
            let (enqueued, linked) = crate::api::plugins::comfyui_bridge::enqueue(&state, crate::api::plugins::comfyui_bridge::EnqueueSpec { workflow_id: 1, task_id: "queue-test", video_audit: true, preview: "test", eligible_server_ids: &[1], dispatch_rule: "priority_weight", channel_id: 0, channel_group_aid: None, log_id: None }).await.unwrap();
            assert!(!linked);
            let protocol: (i64, Option<i64>) = sqlx::query_as(&format!("SELECT mc_submit_guard_version, mc_video_audit_snapshot FROM {schema}.comfyui_request_queue WHERE id = $1")).bind(enqueued).fetch_one(&pool).await.unwrap();
            assert_eq!(protocol, (1, Some(1)));
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (194,1,'user','model',2,0.5,'预扣冻结'),(195,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("UPDATE {schema}.logs SET is_completed = 1 WHERE id = 195")).execute(&pool).await.unwrap();
            let enqueue_spec = |task_id| crate::api::plugins::comfyui_bridge::EnqueueSpec { workflow_id: 1, task_id, video_audit: true, preview: "test", eligible_server_ids: &[1], dispatch_rule: "priority_weight", channel_id: 0, channel_group_aid: None, log_id: Some(194) };
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (9000196,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            crate::api::plugins::comfyui_bridge::test_uncertain_commit_for(9000196);
            let uncertain = crate::api::plugins::comfyui_bridge::enqueue(&state, crate::api::plugins::comfyui_bridge::EnqueueSpec { log_id: Some(9000196), task_id: "commit-uncertain", ..enqueue_spec("unused") }).await;
            assert!(matches!(uncertain, Err(crate::api::plugins::comfyui_bridge::EnqueueFail::CommitUncertain(_))));
            let committed: (i64, f64, i64) = sqlx::query_as(&format!("SELECT COUNT(*), MAX(l.cost), MAX(l.is_completed) FROM {schema}.comfyui_request_queue q JOIN {schema}.comfyui_jobs j ON j.queue_id = q.id JOIN {schema}.logs l ON l.id = q.log_id WHERE q.log_id = 9000196 AND j.log_id = 9000196")).fetch_one(&pool).await.unwrap();
            assert_eq!(committed, (1, 2.0, 0));
            let (first, second) = tokio::join!(crate::api::plugins::comfyui_bridge::enqueue(&state, enqueue_spec("atomic-first")), crate::api::plugins::comfyui_bridge::enqueue(&state, enqueue_spec("atomic-second")));
            assert_ne!(first.is_ok(), second.is_ok());
            let (winner, linked) = first.or(second).unwrap();
            assert!(linked);
            let atomic: (i64, String, Option<i64>) = sqlx::query_as(&format!("SELECT q.id, j.task_id, q.mc_video_audit_snapshot FROM {schema}.comfyui_request_queue q JOIN {schema}.comfyui_jobs j ON j.queue_id = q.id WHERE q.log_id = 194 AND j.log_id = 194")).fetch_one(&pool).await.unwrap();
            assert_eq!(atomic.0, winner);
            assert!(atomic.1 == "atomic-first" || atomic.1 == "atomic-second");
            assert_eq!(atomic.2, Some(1));
            let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.comfyui_request_queue WHERE log_id = 194")).fetch_one(&pool).await.unwrap();
            assert_eq!(count, 1);
            sqlx::query(&format!("UPDATE {schema}.logs SET status_code = 0 WHERE id = 194")).execute(&pool).await.unwrap();
            assert!(!crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await.contains(&winner));
            sqlx::query(&format!("UPDATE {schema}.comfyui_request_queue SET status = 'running', server_id = 1 WHERE id = $1")).bind(winner).execute(&pool).await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, winner, 1, 194).await.is_err());
            let not_started: i64 = sqlx::query_scalar(&format!("SELECT mc_submit_started FROM {schema}.comfyui_request_queue WHERE id = $1")).bind(winner).fetch_one(&pool).await.unwrap();
            assert_eq!(not_started, 0);
            sqlx::query(&format!("UPDATE {schema}.logs SET status_code = 200, task_id = $1 WHERE id = 194")).bind(&atomic.1).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, settlement_origin) VALUES (194,0,0,0,'async')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.mc_token_quota_reservations (log_id) VALUES (194)")).execute(&pool).await.unwrap();
            assert!(!crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await.contains(&winner));
            assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, winner, 1, 194).await.is_err());
            sqlx::query(&format!("DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id = 194")).execute(&pool).await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await.contains(&winner));
            assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, winner, 1, 194).await.unwrap().is_some());
            let closed_spec = crate::api::plugins::comfyui_bridge::EnqueueSpec { workflow_id: 1, task_id: "closed", video_audit: true, preview: "test", eligible_server_ids: &[1], dispatch_rule: "priority_weight", channel_id: 0, channel_group_aid: None, log_id: Some(195) };
            assert!(crate::api::plugins::comfyui_bridge::enqueue(&state, closed_spec).await.is_err());
            let closed_count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.comfyui_request_queue WHERE log_id = 195")).fetch_one(&pool).await.unwrap();
            assert_eq!(closed_count, 0);
            let list_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let list_addr = list_listener.local_addr().unwrap();
            let list_app = axum::Router::new().route("/request-queue", axum::routing::get(crate::api::plugins::comfyui_bridge::test_list_items))
                .layer(axum::Extension(crate::auth::Claims { sub: "admin".into(), username: "admin".into(), role: "admin".into(), exp: usize::MAX, iat: 0, imp_by: None, team_view_team_id: None, team_view_by: None, admin_entry_hash: None })).with_state(state.clone());
            let list_server = tokio::spawn(async move { axum::serve(list_listener, list_app).await.unwrap(); });
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, status_code) VALUES (196,1,'user','model',2,0.5,'预扣冻结',0)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, status, mc_accept_guard_version, mc_submit_guard_version, created_at) VALUES (196,196,'queued',1,1,now()-interval '11 minutes')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id) VALUES (196,196,'pending-acceptance')")).execute(&pool).await.unwrap();
            let pending: serde_json::Value = state.http_client.get(format!("http://{list_addr}/request-queue?status=acceptance_pending&page_size=100")).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
            assert!(pending["items"].as_array().unwrap().iter().any(|row| row["id"] == 196 && row["id_text"] == "196" && row["log_id_text"] == "196" && row["acceptance_pending"] == true));
            assert!(crate::api::plugins::comfyui_bridge::test_unaccepted_queue_ids(&state).await.contains(&(196,196)));
            assert!(crate::api::plugins::comfyui_bridge::cancel_video(&state, "pending-acceptance", 196).await.is_err());
            crate::api::plugins::comfyui_bridge::finish_failed(&state, 196, "dispatch failure").await;
            let pending_status: String = sqlx::query_scalar(&format!("SELECT status FROM {schema}.comfyui_request_queue WHERE id = 196")).fetch_one(&pool).await.unwrap();
            assert_eq!(pending_status, "queued");
            let listed: serde_json::Value = state.http_client.get(format!("http://{list_addr}/request-queue?status=submit_unconfirmed&page_size=100")).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
            let items = listed["items"].as_array().unwrap();
            assert!(items.iter().any(|row| row["id"] == 170 && row["submit_unconfirmed"] == true));
            assert!(!items.iter().any(|row| row["id"] == 171));
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (173,1,'user','model',2,0.5,'预扣冻结'),(174,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, status, admitted_at) VALUES (173,173,1,'running',now()),(174,174,1,'running',now())")).execute(&pool).await.unwrap();
            prompt_success.store(false, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::dispatch_queue_body(&state, 173, &body, 1, "user", "", 173).await.is_err());
            let token = submitted_token.lock().unwrap().clone();
            assert!(uuid::Uuid::parse_str(&token).is_ok());
            let stored_token: uuid::Uuid = sqlx::query_scalar(&format!("SELECT mc_submit_token FROM {schema}.comfyui_request_queue WHERE id = 173")).fetch_one(&pool).await.unwrap();
            assert_eq!(stored_token.to_string(), token);
            let route: Vec<u8> = sqlx::query_scalar(&format!("SELECT mc_submit_route FROM {schema}.comfyui_request_queue WHERE id = 173")).fetch_one(&pool).await.unwrap();
            sqlx::query(&format!("UPDATE {schema}.comfyui_servers SET base_url = $1, auth_header = 'rotated', timeout_secs = 120 WHERE id = 1")).bind(&replacement_url).execute(&pool).await.unwrap();
            recovery_mode.store(1, std::sync::atomic::Ordering::SeqCst);
            let copied = format!("UPDATE {schema}.comfyui_request_queue SET mc_submit_route = (SELECT mc_submit_route FROM {schema}.comfyui_request_queue WHERE id = 170) WHERE id = 173");
            sqlx::query(&copied).execute(&pool).await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::recover_submitted(&state, 173).await.is_err());
            sqlx::query(&format!("UPDATE {schema}.comfyui_request_queue SET mc_submit_route = $1 WHERE id = 173")).bind(route).execute(&pool).await.unwrap();
            recovery_mode.store(3, std::sync::atomic::Ordering::SeqCst);
            assert!(!crate::api::plugins::comfyui_bridge::recover_submitted(&state, 173).await.unwrap());
            recovery_mode.store(2, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::recover_submitted(&state, 173).await.is_err());
            recovery_mode.store(1, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::recover_submitted(&state, 173).await.unwrap());
            assert!(!crate::api::plugins::comfyui_bridge::recover_submitted(&state, 173).await.unwrap());
            let recovered: (String, bool, f64) = sqlx::query_as(&format!("SELECT q.prompt_id, q.mc_recovered_at IS NOT NULL, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = 173")).fetch_one(&pool).await.unwrap();
            assert_eq!(recovered, (token.clone(), true, 2.0));
            crate::api::plugins::comfyui_bridge::bind_merchant_prompt(&state, 173, 1, 173, &token).await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::bind_merchant_prompt(&state, 173, 1, 173, "different-task").await.is_err());
            sqlx::query(&format!("UPDATE {schema}.comfyui_servers SET base_url = $1, auth_header = '', timeout_secs = 5 WHERE id = 1")).bind(format!("http://{node_addr}")).execute(&pool).await.unwrap();
            recovery_mode.store(0, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::dispatch_queue_body(&state, 174, &body, 1, "user", "", 174).await.is_err());
            let history_token = submitted_token.lock().unwrap().clone();
            recovery_mode.store(4, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::recover_submitted(&state, 174).await.unwrap());
            let recovered_history: String = sqlx::query_scalar(&format!("SELECT prompt_id FROM {schema}.comfyui_request_queue WHERE id = 174")).fetch_one(&pool).await.unwrap();
            assert_eq!(recovered_history, history_token);
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (175,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, status, admitted_at) VALUES (175,175,1,'running',now())")).execute(&pool).await.unwrap();
            recovery_mode.store(0, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::dispatch_queue_body(&state, 175, &body, 1, "user", "", 175).await.is_err());
            recovery_mode.store(5, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::recover_submitted(&state, 175).await.unwrap());
            let node_assigned: String = sqlx::query_scalar(&format!("SELECT prompt_id FROM {schema}.comfyui_request_queue WHERE id = 175")).fetch_one(&pool).await.unwrap();
            assert_eq!(node_assigned, "00000000-0000-4000-8000-000000000002");
            assert_eq!(prompt_calls.load(std::sync::atomic::Ordering::SeqCst), 5);
            sqlx::raw_sql(&format!("CREATE TABLE {schema}.plugins (name TEXT PRIMARY KEY, is_enabled BIGINT NOT NULL); INSERT INTO {schema}.plugins VALUES ('comfyui_bridge', 1)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (9000197,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            let target = crate::api::plugins::comfyui_bridge::SubmitTarget::for_server(1, 1);
            crate::api::plugins::comfyui_bridge::test_uncertain_commit_for(9000197);
            let error = crate::api::plugins::comfyui_bridge::submit_video(state.clone(), &body, &target, Some(9000197), Some("user")).await.unwrap_err();
            assert!(error.commit_uncertain);
            let (queue, cost, complete): (i64, f64, i64) = sqlx::query_as(&format!("SELECT q.id, l.cost, l.is_completed FROM {schema}.comfyui_request_queue q JOIN {schema}.comfyui_jobs j ON j.queue_id = q.id JOIN {schema}.logs l ON l.id = q.log_id WHERE q.log_id = 9000197 AND j.log_id = 9000197")).fetch_one(&pool).await.unwrap();
            assert_eq!((cost, complete), (2.0, 0));
            assert!(!crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await.contains(&queue));
            let invalid = crate::api::plugins::comfyui_bridge::SubmitTarget::for_server(1, 0);
            let error = crate::api::plugins::comfyui_bridge::submit_video(state.clone(), &body, &invalid, Some(9000197), Some("user")).await.unwrap_err();
            assert!(!error.commit_uncertain);
            for mode in [6, 7, 9] {
                recovery_mode.store(mode, std::sync::atomic::Ordering::SeqCst);
                let error = crate::api::plugins::comfyui_bridge::poll_video(&state, "dispatch-success", None).await.unwrap_err();
                assert_eq!(error.http_status(), 502);
                let preserved: (String, f64) = sqlx::query_as(&format!("SELECT q.status, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = 171")).fetch_one(&pool).await.unwrap();
                assert_eq!(preserved, ("running".into(), 2.0));
            }
            sqlx::query(&format!("UPDATE {schema}.comfyui_servers SET base_url = $1, auth_header = 'rotated' WHERE id = 1")).bind(&replacement_url).execute(&pool).await.unwrap();
            recovery_mode.store(8, std::sync::atomic::Ordering::SeqCst);
            let (poll_url, failed) = crate::api::plugins::comfyui_bridge::poll_video(&state, "dispatch-success", None).await.unwrap();
            assert!(failed.contains("failed"));
            assert!(poll_url.starts_with(&format!("http://{node_addr}/")));
            sqlx::query(&format!("UPDATE {schema}.comfyui_servers SET base_url = $1, auth_header = '' WHERE id = 1")).bind(format!("http://{node_addr}")).execute(&pool).await.unwrap();
            recovery_mode.store(6, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "dispatch-success", None).await.unwrap_err().http_status(), 502);
            recovery_mode.store(8, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::poll_video(&state, "dispatch-success", None).await.unwrap().1.contains("failed"));
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (177,1,'user','model',2,0.5,'预扣冻结'),(178,1,'user','model',2,0.5,'预扣冻结'),(179,1,'user','model',2,0.5,'预扣冻结'),(180,0,'platform-user','model',2,0.5,'预扣冻结'),(181,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, mc_submit_guard_version) VALUES (177,NULL,1,NULL,'failed',0),(178,178,1,NULL,'timeout',0),(179,179,1,NULL,'failed',1),(180,180,1,NULL,'failed',0),(181,NULL,1,'accepted-prompt','failed',0)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id) VALUES (177,177,'legacy-failed',1),(178,178,'legacy-timeout',1),(179,179,'protected-unsent',1),(180,180,'platform-failed',1),(181,181,'legacy-route-missing',1)")).execute(&pool).await.unwrap();
            for task in ["legacy-failed", "legacy-timeout"] {
                assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, task, None).await.unwrap_err().http_status(), 502);
            }
            assert!(crate::api::plugins::comfyui_bridge::poll_video(&state, "protected-unsent", None).await.unwrap().1.contains("failed"));
            assert!(crate::api::plugins::comfyui_bridge::poll_video(&state, "platform-failed", None).await.unwrap().1.contains("failed"));
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "legacy-route-missing", None).await.unwrap_err().http_status(), 502);
            sqlx::query(&format!("UPDATE {schema}.comfyui_jobs SET output_url = 'https://example.test/output.mp4' WHERE log_id = 181")).execute(&pool).await.unwrap();
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "legacy-route-missing", None).await.unwrap_err().http_status(), 502);
            assert!(!super::settle::settle_failure(&state, 177, "auto_poll_fail:unreachable", 502, 0, None).await);
            assert!(!super::settle::settle_failure(&state, 177, "stale_freeze_timeout", 408, 0, None).await);
            sqlx::query(&format!("UPDATE {schema}.logs SET created_at = now() - interval '3 days' WHERE id = 181")).execute(&pool).await.unwrap();
            let linked_filter = super::poller::active_poll_filter(24);
            let linked_pollable: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM {schema}.logs logs WHERE id = 181 AND {linked_filter})")).fetch_one(&state.db.pool).await.unwrap();
            assert!(linked_pollable);
            sqlx::query(&format!("UPDATE {schema}.comfyui_request_queue SET created_at = now() - interval '5 days' WHERE id = 177")).execute(&pool).await.unwrap();
            crate::api::plugins::manager::logs::cleanup_comfyui_queue(&state, 1).await;
            let retained_legacy: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.comfyui_request_queue WHERE id = 177")).fetch_one(&pool).await.unwrap();
            assert_eq!(retained_legacy, 1);
            assert!(super::runner::retryable_poll_error("comfyui", 1, false));
            assert!(!super::runner::retryable_poll_error("comfyui", 0, false));
            assert!(!super::runner::retryable_poll_error("other", 1, false));
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, created_at) VALUES (176,1,'user','model',2,0.5,'预扣冻结',now()-interval '3 days')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status) VALUES (176,176,1,'legacy-prompt','running')")).execute(&pool).await.unwrap();
            assert!(!super::settle::settle_failure(&state, 176, "auto_poll_fail:unreachable", 502, 0, None).await);
            assert!(!super::settle::settle_failure(&state, 176, "stale_freeze_timeout", 408, 0, None).await);
            let legacy_filter = super::poller::active_poll_filter(24);
            let legacy_pollable: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM {schema}.logs logs WHERE id = 176 AND {legacy_filter})")).fetch_one(&state.db.pool).await.unwrap();
            assert!(legacy_pollable);
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (182,1,'user','model',2,0.5,'预扣冻结'),(183,0,'platform-user','model',2,0.5,'预扣冻结'),(184,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, mc_submit_started, mc_submit_guard_version) VALUES (182,182,1,'audit-prompt','running',1,1),(183,183,1,'platform-audit','running',0,1),(184,184,1,'delivery-prompt','running',1,1)")).execute(&pool).await.unwrap();
            let closed_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let closed_addr = closed_listener.local_addr().unwrap();
            drop(closed_listener);
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id, output_url) VALUES (182,182,'audit-merchant',1,'https://example.test/video.mp4'),(183,183,'audit-platform',1,NULL),(184,184,'delivery-unreachable',1,$1)")).bind(format!("http://{closed_addr}/video.mp4")).execute(&pool).await.unwrap();
            sqlx::query(&format!("UPDATE {schema}.comfyui_workflows SET content_audit = 4 WHERE id = 1")).execute(&pool).await.unwrap();
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "delivery-unreachable", None).await.unwrap_err().http_status(), 502);
            let delivery: (String, i64, f64) = sqlx::query_as(&format!("SELECT q.status, q.mc_delivery_review, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = 184")).fetch_one(&pool).await.unwrap();
            assert_eq!(delivery, ("running".into(), 0, 2.0));
            assert!(!super::settle::settle_failure(&state, 184, "upstream failed", 400, 0, None).await);
            sqlx::query(&format!("UPDATE {schema}.comfyui_jobs SET content_audit_task_id = 'audit-proof-182' WHERE log_id = 182")).execute(&pool).await.unwrap();
            assert_eq!(crate::api::plugins::comfyui_bridge::test_output_audit(&state, "audit-merchant", "unavailable").await.unwrap_err().http_status(), 502);
            Box::pin(async {
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (186,1,'user','model',2,0.5,'预扣冻结'),(187,1,'user','model',2,0.5,'预扣冻结'),(188,1,'user','model',2,0.5,'预扣冻结'),(189,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, mc_audit_guard_version) VALUES (186,186,1,'audit-186','running',1),(187,187,1,'audit-187','running',1),(188,188,1,'audit-188','running',0),(189,189,1,'audit-189','running',0)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id, output_url) VALUES (186,186,'audit-unknown',1,'https://example.test/video.mp4'),(187,187,'audit-started',1,'https://example.test/video.mp4'),(188,188,'audit-legacy',1,'https://example.test/video.mp4'),(189,189,'audit-legacy-started',1,'https://example.test/video.mp4')")).execute(&pool).await.unwrap();
            let (a, b) = tokio::join!(crate::api::plugins::comfyui_bridge::test_claim_merchant_audit(&state, "audit-unknown", "audit-186"), crate::api::plugins::comfyui_bridge::test_claim_merchant_audit(&state, "audit-unknown", "audit-186"));
            assert_ne!(a.unwrap(), b.unwrap());
            assert!(crate::api::plugins::comfyui_bridge::cancel_video(&state, "audit-unknown", 186).await.is_err());
            let unknown_status: String = sqlx::query_scalar(&format!("SELECT status FROM {schema}.comfyui_request_queue WHERE id = 186")).fetch_one(&pool).await.unwrap();
            assert_eq!(unknown_status, "running");
            assert_eq!(crate::api::plugins::comfyui_bridge::test_output_audit(&state, "audit-unknown", "unavailable").await.unwrap_err().http_status(), 502);
            let unknown: (i64, String) = sqlx::query_as(&format!("SELECT mc_delivery_review, error_message FROM {schema}.comfyui_request_queue WHERE id = 186")).fetch_one(&pool).await.unwrap();
            assert_eq!(unknown, (1, "审核提交结果待核对".into()));
            let audit_event: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_comfyui_review_events WHERE log_id = 186 AND kind = 'audit_unknown' AND fingerprint = ''")).fetch_one(&pool).await.unwrap();
            assert_eq!(audit_event, 1);
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (9000211,1,'user','model',2,0,'预扣冻结'),(9000212,1,'user','model',2,0,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status) VALUES (9000211,9000211,1,'same-prompt','running'),(9000212,9000212,1,'same-prompt','running')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id, output_url) VALUES (9000211,9000211,'same-task',1,'old'),(9000212,9000212,'same-task',1,'old')")).execute(&pool).await.unwrap();
            crate::api::plugins::comfyui_bridge::test_replace_merchant_output_url(&state, 9000211, "same-task", "old", "delivered").await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::test_replace_merchant_output_url(&state, 9000211, "same-task", "old", "stale").await.is_err());
            let urls: Vec<(i64, String)> = sqlx::query_as(&format!("SELECT log_id, output_url FROM {schema}.comfyui_jobs WHERE log_id IN (9000211,9000212) ORDER BY log_id")).fetch_all(&pool).await.unwrap();
            assert_eq!(urls, vec![(9000211, "delivered".into()), (9000212, "old".into())]);
            crate::api::plugins::comfyui_bridge::test_mark_delivery_review(&state, 9000211, "same-task", "same-prompt").await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::test_replace_merchant_output_url(&state, 9000211, "same-task", "delivered", "blocked").await.is_err());
            let reviews: Vec<(i64, i64)> = sqlx::query_as(&format!("SELECT id, mc_delivery_review FROM {schema}.comfyui_request_queue WHERE id IN (9000211,9000212) ORDER BY id")).fetch_all(&pool).await.unwrap();
            assert_eq!(reviews, vec![(9000211, 1), (9000212, 0)]);
            sqlx::query(&format!("ALTER TABLE {schema}.mc_comfyui_review_events ADD CONSTRAINT reject_review_event CHECK (log_id <> 9000212)")).execute(&pool).await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::test_mark_delivery_review(&state, 9000212, "same-task", "same-prompt").await.is_err());
            let unmarked: i64 = sqlx::query_scalar(&format!("SELECT mc_delivery_review FROM {schema}.comfyui_request_queue WHERE id = 9000212")).fetch_one(&pool).await.unwrap();
            assert_eq!(unmarked, 0);
            sqlx::query(&format!("ALTER TABLE {schema}.mc_comfyui_review_events DROP CONSTRAINT reject_review_event")).execute(&pool).await.unwrap();
            assert!(crate::api::plugins::comfyui_bridge::test_claim_merchant_audit(&state, "audit-started", "audit-187").await.unwrap());
            sqlx::query(&format!("INSERT INTO {schema}.content_security_logs (source, media_type, status, vendor_task_id, comfyui_relay_log_id) VALUES ('comfyui_bridge','video','running','vendor-186',186)")).execute(&pool).await.unwrap();
            let audit_filter = super::poller::active_poll_filter(24);
            let pollable = format!("SELECT EXISTS (SELECT 1 FROM {schema}.logs logs WHERE id = 187 AND {audit_filter})");
            assert!(!sqlx::query_scalar::<_, bool>(&pollable).fetch_one(&state.db.pool).await.unwrap());
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "audit-started", None).await.unwrap_err().http_status(), 502);
            assert!(crate::api::plugins::comfyui_bridge::test_replace_merchant_output_url(&state, 187, "audit-started", "https://example.test/video.mp4", "different").await.is_err());
            let audit_payload = |url: &str| serde_json::json!({"Tasks": [{"Input": {"Url": url}}]}).to_string();
            sqlx::query(&format!("INSERT INTO {schema}.content_security_logs (source, media_type, status, vendor_task_id, comfyui_relay_log_id, request_payload) VALUES ('comfyui_bridge','video','error','vendor-187',187,$1)")).bind(audit_payload("https://example.test/other.mp4")).execute(&pool).await.unwrap();
            assert!(!sqlx::query_scalar::<_, bool>(&pollable).fetch_one(&state.db.pool).await.unwrap());
            sqlx::query(&format!("UPDATE {schema}.content_security_logs SET request_payload = $1 WHERE comfyui_relay_log_id = 187")).bind(audit_payload("https://example.test/video.mp4")).execute(&pool).await.unwrap();
            assert!(sqlx::query_scalar::<_, bool>(&pollable).fetch_one(&state.db.pool).await.unwrap());
            let (_, recovered) = crate::api::plugins::comfyui_bridge::poll_video(&state, "audit-started", None).await.unwrap();
            assert_eq!(serde_json::from_str::<serde_json::Value>(&recovered).unwrap()["status"], "in_progress");
            let recovered_id: String = sqlx::query_scalar(&format!("SELECT content_audit_task_id FROM {schema}.comfyui_jobs WHERE log_id = 187")).fetch_one(&pool).await.unwrap();
            assert_eq!(recovered_id, "vendor-187");
            crate::api::plugins::comfyui_bridge::test_output_audit(&state, "audit-started", "started").await.unwrap();
            let vendor_id: String = sqlx::query_scalar(&format!("SELECT content_audit_task_id FROM {schema}.comfyui_jobs WHERE log_id = 187")).fetch_one(&pool).await.unwrap();
            assert_eq!(vendor_id, "vendor-187");
            let mut ack = crate::api::plugins::comfyui_bridge::ComfySubmitAck { task_id: "audit-started".into(), queue_id: 187, workflow_id: 1, server_id: 0, base_url: String::new(), prompt_json: String::new() };
            crate::api::plugins::comfyui_bridge::link_job(&state, 187, &ack).await.unwrap();
            let preserved: (String, String, i64) = sqlx::query_as(&format!("SELECT output_url, content_audit_task_id, server_id FROM {schema}.comfyui_jobs WHERE log_id = 187")).fetch_one(&pool).await.unwrap();
            assert_eq!(preserved, ("https://example.test/video.mp4".into(), "vendor-187".into(), 1));
            ack.task_id = "different-task".into();
            assert!(crate::api::plugins::comfyui_bridge::link_job(&state, 187, &ack).await.is_err());
            ack.task_id = "audit-started".into();
            ack.queue_id = 186;
            assert!(crate::api::plugins::comfyui_bridge::link_job(&state, 187, &ack).await.is_err());
            sqlx::query(&format!("UPDATE {schema}.comfyui_jobs SET output_url = 'old', content_audit_task_id = 'old-audit' WHERE log_id = 183")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (190,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, status) VALUES (190,190,'running')")).execute(&pool).await.unwrap();
            let first_ack = crate::api::plugins::comfyui_bridge::ComfySubmitAck { task_id: "race-first".into(), queue_id: 190, workflow_id: 1, server_id: 0, base_url: String::new(), prompt_json: String::new() };
            let second_ack = crate::api::plugins::comfyui_bridge::ComfySubmitAck { task_id: "race-second".into(), ..first_ack.clone() };
            let (first, second) = tokio::join!(crate::api::plugins::comfyui_bridge::link_job(&state, 190, &first_ack), crate::api::plugins::comfyui_bridge::link_job(&state, 190, &second_ack));
            assert_ne!(first.is_ok(), second.is_ok());
            let race_task: String = sqlx::query_scalar(&format!("SELECT task_id FROM {schema}.comfyui_jobs WHERE log_id = 190")).fetch_one(&pool).await.unwrap();
            assert!(race_task == "race-first" || race_task == "race-second");
            let platform_ack = crate::api::plugins::comfyui_bridge::ComfySubmitAck { task_id: "audit-platform".into(), queue_id: 183, workflow_id: 1, server_id: 1, base_url: String::new(), prompt_json: String::new() };
            crate::api::plugins::comfyui_bridge::link_job(&state, 183, &platform_ack).await.unwrap();
            let platform_evidence: (Option<String>, String) = sqlx::query_as(&format!("SELECT output_url, content_audit_task_id FROM {schema}.comfyui_jobs WHERE log_id = 183")).fetch_one(&pool).await.unwrap();
            assert_eq!(platform_evidence, (None, String::new()));
            sqlx::query(&format!("UPDATE {schema}.comfyui_workflows SET content_audit = 0 WHERE id = 1")).execute(&pool).await.unwrap();
            sqlx::query(&format!("UPDATE {schema}.comfyui_jobs SET content_audit_task_id = 'legacy-vendor' WHERE log_id = 189")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (191,1,'user','model',2,0.5,'预扣冻结'),(192,0,'platform-user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, mc_video_audit_snapshot, mc_audit_guard_version) VALUES (191,191,1,'snapshot-191','running',1,1),(192,192,1,'snapshot-192','running',1,1)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id, output_url) VALUES (191,191,'snapshot-merchant',1,$1),(192,192,'snapshot-platform',1,$1)")).bind(format!("http://{closed_addr}/video.mp4")).execute(&pool).await.unwrap();
            crate::api::plugins::comfyui_bridge::test_complete_if_output(&state).await;
            let snapshot_status: Vec<(i64, String)> = sqlx::query_as(&format!("SELECT id, status FROM {schema}.comfyui_request_queue WHERE id IN (191,192) ORDER BY id")).fetch_all(&pool).await.unwrap();
            assert_eq!(snapshot_status, vec![(191, "running".into()), (192, "succeeded".into())]);
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "snapshot-merchant", None).await.unwrap_err().http_status(), 502);
            let still_running: String = sqlx::query_scalar(&format!("SELECT status FROM {schema}.comfyui_request_queue WHERE id = 187")).fetch_one(&pool).await.unwrap();
            assert_eq!(still_running, "running");
            let legacy_running: String = sqlx::query_scalar(&format!("SELECT status FROM {schema}.comfyui_request_queue WHERE id = 189")).fetch_one(&pool).await.unwrap();
            assert_eq!(legacy_running, "running");
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "audit-started", None).await.unwrap_err().http_status(), 502);
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "audit-legacy-started", None).await.unwrap_err().http_status(), 502);
            sqlx::query(&format!("UPDATE {schema}.comfyui_workflows SET content_audit = 4 WHERE id = 1")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (193,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, mc_video_audit_snapshot, mc_audit_guard_version) VALUES (193,193,1,'snapshot-193','running',0,1)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id, output_url) VALUES (193,193,'snapshot-enabled-later',1,$1)")).bind(format!("http://{closed_addr}/video.mp4")).execute(&pool).await.unwrap();
            crate::api::plugins::comfyui_bridge::test_complete_if_output(&state).await;
            let enabled_later: String = sqlx::query_scalar(&format!("SELECT status FROM {schema}.comfyui_request_queue WHERE id = 193")).fetch_one(&pool).await.unwrap();
            assert_eq!(enabled_later, "running");
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "snapshot-enabled-later", None).await.unwrap_err().http_status(), 502);
            assert!(!crate::api::plugins::comfyui_bridge::test_claim_merchant_audit(&state, "audit-legacy", "audit-188").await.unwrap());
            let legacy_review: i64 = sqlx::query_scalar(&format!("SELECT mc_delivery_review FROM {schema}.comfyui_request_queue WHERE id = 188")).fetch_one(&pool).await.unwrap();
            assert_eq!(legacy_review, 1);
            }).await;
            assert_eq!(crate::api::plugins::comfyui_bridge::test_output_audit(&state, "audit-merchant", "reject").await.unwrap_err().http_status(), 502);
            let held: (String, i64, f64) = sqlx::query_as(&format!("SELECT q.status, q.mc_delivery_review, l.cost FROM {schema}.comfyui_request_queue q JOIN {schema}.logs l ON l.id = q.log_id WHERE q.id = 182")).fetch_one(&pool).await.unwrap();
            assert_eq!(held, ("running".into(), 1, 2.0));
            let audit_evidence: (bool, Option<String>) = sqlx::query_as(&format!("SELECT mc_delivery_review_at IS NOT NULL, mc_delivery_review_task_id FROM {schema}.comfyui_request_queue WHERE id = 182")).fetch_one(&pool).await.unwrap();
            assert_eq!(audit_evidence, (true, Some("audit-proof-182".into())));
            let review_filter = super::poller::active_poll_filter(24);
            let review_pollable: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM {schema}.logs logs WHERE id = 182 AND {review_filter})")).fetch_one(&state.db.pool).await.unwrap();
            assert!(!review_pollable);
            assert!(!super::settle::settle_failure(&state, 182, "upstream failed", 400, 0, None).await);
            let mut review_log = log.clone();
            review_log.id = 182;
            assert!(!super::settle::execute_settlement_tx(&state, &review_log, outcome(2.0, 0.5)).await);
            assert_eq!(crate::api::plugins::comfyui_bridge::test_output_audit(&state, "audit-merchant", "pass").await.unwrap_err().http_status(), 502);
            assert_eq!(crate::api::plugins::comfyui_bridge::poll_video(&state, "audit-merchant", None).await.unwrap_err().http_status(), 502);
            assert!(crate::api::plugins::comfyui_bridge::cancel_video(&state, "audit-merchant", 182).await.is_err());
            assert!(crate::api::plugins::comfyui_bridge::test_output_audit(&state, "audit-platform", "unavailable").await.unwrap().1.contains("failed"));
            let reviews: serde_json::Value = state.http_client.get(format!("http://{list_addr}/request-queue?status=delivery_review&page_size=100")).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
            assert!(reviews["items"].as_array().unwrap().iter().any(|row| row["id"] == 182 && row["delivery_review"] == true && row["delivery_review_at"].is_string() && row["delivery_review_task_id"] == "audit-proof-182"));
            sqlx::query(&format!("UPDATE {schema}.comfyui_workflows SET content_audit = 0 WHERE id = 1")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (185,1,'user','model',2,0.5,'预扣冻结')")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, mc_submit_started, mc_submit_guard_version) VALUES (185,185,1,'accepted-prompt','running',1,1)")).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id) VALUES (185,185,'output-proof',1)")).execute(&pool).await.unwrap();
            crate::api::plugins::comfyui_bridge::test_bind_submit_route(&state, 185, &format!("http://{node_addr}")).await;
            recovery_mode.store(10, std::sync::atomic::Ordering::SeqCst);
            assert!(crate::api::plugins::comfyui_bridge::poll_video(&state, "output-proof", None).await.is_ok());
            let output: String = sqlx::query_scalar(&format!("SELECT output_url FROM {schema}.comfyui_jobs WHERE log_id = 185")).fetch_one(&pool).await.unwrap();
            assert!(output.contains("done.mp4"));
            assert!(!super::settle::settle_failure(&state, 185, "upstream failed", 400, 0, None).await);
            sqlx::raw_sql(&format!("ALTER TABLE {schema}.comfyui_jobs ADD COLUMN exec_started_at TIMESTAMPTZ, ADD COLUMN exec_finished_at TIMESTAMPTZ; INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (9000200,1,'user','model',2,0.5,'预扣冻结'); INSERT INTO {schema}.comfyui_request_queue (id, log_id, server_id, prompt_id, status, mc_submit_started, mc_submit_guard_version) VALUES (9000200,9000200,1,'race-proof','running',1,1); INSERT INTO {schema}.comfyui_jobs (log_id, queue_id, task_id, server_id) VALUES (9000200,9000200,'race-output',1)")).execute(&pool).await.unwrap();
            crate::api::plugins::comfyui_bridge::test_bind_submit_route(&state, 9000200, &format!("http://{node_addr}")).await;
            let before_race: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.is_completed FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 9000200")).fetch_one(&pool).await.unwrap();
            let mut hold_job = pool.begin().await.unwrap();
            sqlx::query(&format!("SELECT log_id FROM {schema}.comfyui_jobs WHERE log_id = 9000200 FOR UPDATE")).fetch_one(&mut *hold_job).await.unwrap();
            recovery_mode.store(11, std::sync::atomic::Ordering::SeqCst);
            let poll = tokio::spawn({ let state = state.clone(); async move { crate::api::plugins::comfyui_bridge::poll_video(&state, "race-output", None).await } });
            tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE comfyui_jobs SET%exec_started_at%')").fetch_one(&pool).await.unwrap();
                if waiting { break; } tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }}).await.unwrap();
            sqlx::query(&format!("UPDATE {schema}.comfyui_request_queue SET status = 'failed' WHERE id = 9000200")).execute(&pool).await.unwrap();
            hold_job.commit().await.unwrap();
            assert!(poll.await.unwrap().is_err());
            let output: String = sqlx::query_scalar(&format!("SELECT output_url FROM {schema}.comfyui_jobs WHERE log_id = 9000200")).fetch_one(&pool).await.unwrap();
            assert!(output.contains("race.mp4"));
            assert!(!super::settle::settle_failure(&state, 9000200, "upstream failed", 400, 0, None).await);
            let after_race: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.is_completed FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 9000200")).fetch_one(&pool).await.unwrap();
            assert_eq!(after_race, before_race);
            list_server.abort();
        }).await;
        node_server.abort();
    }
    // A merchant cancellation cannot close a log with a missing freeze credential.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (121, 1, 'user', 'model', 2, 0.5, '凭证缺失')")).execute(&pool).await.unwrap();
    assert!(!super::settle::settle_user_cancelled_log(&state, 121, "task-121", "cancelled").await);
    let invalid_cancel: (i64, i64, f64) = sqlx::query_as(&format!("SELECT status_code, is_completed, cost FROM {schema}.logs WHERE id = 121")).fetch_one(&pool).await.unwrap();
    assert_eq!(invalid_cancel, (200, 0, 2.0));
    sqlx::query(&format!("UPDATE {schema}.logs SET status_code = 499, is_completed = 1 WHERE id = 121")).execute(&pool).await.unwrap();
    assert!(!super::settle::settle_user_cancelled_log(&state, 121, "task-121", "cancelled").await);
    // A timeout is not evidence of upstream failure, even for concurrent merchant retries.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (15, 1, 'user', 'model', 2, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET merchant_id = 0 WHERE id = 15")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_poll_claims (log_id, attempt_id) VALUES (15, $1)")).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
    assert!(!super::settle::settle_failure(&state, 15, "confirmed upstream failure", 400, 0, None).await);
    let claim_retained: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT l.status_code, l.cost, u.balance, u.gift_balance FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 15")).fetch_one(&pool).await.unwrap();
    assert_eq!(claim_retained, (200, 2.0, 8.0, 0.0));
    sqlx::query(&format!("DELETE FROM {schema}.mc_task_poll_claims WHERE log_id = 15")).execute(&pool).await.unwrap();
    assert!(super::settle::settle_failure(&state, 15, "confirmed upstream failure", 400, 0, None).await);
    sqlx::query(&format!("UPDATE {schema}.logs SET status_code = 200, is_completed = 0, cost = 2, pre_deduct_gift = 0.5, billing_detail = '预扣冻结' WHERE id = 15")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET merchant_id = 1 WHERE id = 15")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    let (first, second) = tokio::join!(
        super::settle::settle_failure(&state, 15, "stale_freeze_timeout", 408, 0, None),
        super::settle::settle_failure(&state, 15, "stale_freeze_timeout", 408, 0, None),
    );
    assert!(!first && !second);
    let stale_refund: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT l.status_code, l.cost, u.balance, u.gift_balance FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 15")).fetch_one(&pool).await.unwrap();
    assert_eq!(stale_refund, (200, 2.0, 8.0, 0.0));
    assert!(!super::settle::settle_failure(&state, 15, "auto_poll_fail:timeout", 504, 0, None).await);
    assert!(super::settle::settle_failure(&state, 15, "confirmed upstream failure", 400, 0, None).await);
    // The timeout policy closes only receipted orders and lets saved success win.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, task_id, created_at) VALUES (9000250,1,'user','model',2,0.5,'预扣冻结','deadline-task',now()-interval '2 days'), (9000251,1,'user','model',2,0.5,'预扣冻结','saved-task',now()-interval '2 days')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_billing_receipts (log_id,state,accepted_poll_route) VALUES (9000250,1,'receipt'), (9000251,1,'receipt')")).execute(&pool).await.unwrap();
    let saved_attempt = uuid::Uuid::new_v4();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_poll_attempts (attempt_id,log_id,merchant_id,user_id,gateway_task_id,upstream_task_id,model_mid,channel_id,stage,source,snapshot_sha256) VALUES ($1,9000251,1,'user','saved-task','saved-task','model',1,0,'task_sync',$2)"))
        .bind(saved_attempt).bind("a".repeat(64)).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_poll_results (attempt_id,status,response_sha256,response_bytes,encrypted_response) VALUES ($1,'succeeded',$2,1,'receipt')"))
        .bind(saved_attempt).bind("b".repeat(64)).execute(&pool).await.unwrap();
    let mut expired = log.clone();
    expired.id = 9000250;
    expired.task_id = "deadline-task".into();
    expired.cost = 2.0;
    expired.pre_deduct_gift = 0.5;
    let mut saved = expired.clone();
    saved.id = 9000251;
    saved.task_id = "saved-task".into();
    assert!(!super::settle::expire_merchant_task(&state, saved.id, &saved.to_failure_meta(), 24).await);
    let expired_meta = expired.to_failure_meta();
    let (closed, duplicate) = tokio::join!(
        super::settle::expire_merchant_task(&state, expired.id, &expired_meta, 24),
        super::settle::expire_merchant_task(&state, expired.id, &expired_meta, 24),
    );
    assert_ne!(closed, duplicate);
    let expired_accounting: (i64, i64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT l.status_code,l.is_completed,l.cost,u.balance,u.gift_balance,(SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id=l.id) FROM {schema}.logs l JOIN {schema}.users u ON u.id=l.user_id WHERE l.id=9000250")).fetch_one(&pool).await.unwrap();
    assert_eq!(expired_accounting, (408, 1, 0.0, 9.5, 0.5, 0));
    // The terminal-poll handler also operates on a potentially stale in-memory log.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail) VALUES (16, 1, 'user', 'model', 2, 0.5, '预扣冻结')")).execute(&pool).await.unwrap();
    let mut terminal_log = log.clone();
    terminal_log.id = 16;
    terminal_log.cost = 9.0;
    super::settle::refund_poll_terminal(&state, &terminal_log, 0, "upstream failed", 400).await;
    super::settle::refund_poll_terminal(&state, &terminal_log, 0, "upstream failed", 400).await;
    let terminal_refund: (i64, f64, f64, f64) = sqlx::query_as(&format!("SELECT l.status_code, l.cost, u.balance, u.gift_balance FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 16")).fetch_one(&pool).await.unwrap();
    assert_eq!(terminal_refund, (400, 0.0, 9.5, 0.5));
    // Partial refund returns the original wallet mix proportionally and records actual gift use.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, billing_detail, billing_features) VALUES (117, 1, 'user', 'model', 3, 1.5, '预扣冻结', $1)"))
        .bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, settlement_origin) VALUES (117, 0, 0, 0, 'async')")).execute(&pool).await.unwrap();
    let mut partial_log = log.clone();
    partial_log.id = 117;
    partial_log.cost = 3.0;
    partial_log.pre_deduct_gift = 1.5;
    let partial_price = crate::relay::usage_extractor::MerchantSettlementPrice { charge: 1.5, base_cost: 1.0, rule_snapshot: Some(rule_snapshot.clone()) };
    let partial = || super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0,
        prompt_tokens: 1, completion_tokens: 1, cost: 1.5, pre_deduction: 3.0, pre_deduct_gift: 1.5,
        detail: "结算成功", billing_features: Some(&features), response_content: "{}",
        merchant_snapshot: Some(&snapshot), merchant_price: Some(&partial_price), require_media_cost: false, s1_digest: None,
    };
    tokio::join!(super::settle::execute_settlement_tx(&state, &partial_log, partial()), super::settle::execute_settlement_tx(&state, &partial_log, partial()));
    let proportional: (f64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.merchant_profit, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 117) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 117")).fetch_one(&pool).await.unwrap();
    assert_eq!(proportional, (8.75, 0.75, 1.5, 0.75, 0.25, 1));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, pre_deduct_voucher, billing_detail) VALUES (118, 1, 'user', 'model', 2, 0.5, 1, '预扣冻结'), (119, -1, 'user', 'model', 2, 0.5, 0, '预扣冻结')")).execute(&pool).await.unwrap();
    assert!(!super::settle::execute_refund_tx(&state, 118, &meta, "已退回", 400, None).await);
    assert!(!super::settle::execute_refund_tx(&state, 119, &meta, "已退回", 400, None).await);
    let invalid_refunds: (i64, f64, f64) = sqlx::query_as(&format!("SELECT (SELECT COUNT(*) FROM {schema}.logs WHERE id IN (118, 119) AND status_code = 200 AND cost = 2), balance, gift_balance FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(invalid_refunds, (2, 8.75, 0.75));
    // A quota write failure must roll back wallet, event and all quota counters, including memory.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0.5 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.api_tokens SET quota_used = 4.5 WHERE id = 99")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.channels SET quota_used = 4 WHERE id = 10")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.channel_configs SET quota_used = 4 WHERE id = 11")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, merchant_id, user_id, model_mid, cost, pre_deduct_gift, token_id, channel_id, channel_config_id, billing_detail, billing_features) VALUES (120, 1, 'user', 'model', 2, 0.5, 99, 10, 11, '预扣冻结', $1)"))
        .bind(&features).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch) SELECT 120, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, 'async', token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch FROM {schema}.mc_task_quota_period_snapshots WHERE log_id = 4")).execute(&pool).await.unwrap();
    let mut quota_log = log.clone();
    quota_log.id = 120;
    quota_log.token_id = Some(99);
    quota_log.channel_id = 10;
    quota_log.channel_config_id = Some(11);
    state.quota_memory.invalidate_token(99);
    let mut quota_probe = native_token.clone();
    quota_probe.quota_used = 4.5;
    assert!(state.quota_memory.check_quota(&quota_probe, "UTC").is_ok());
    sqlx::query(&format!("CREATE FUNCTION {schema}.reject_quota_update() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'quota failure'; END $$")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TRIGGER reject_quota BEFORE UPDATE ON {schema}.channel_configs FOR EACH ROW EXECUTE FUNCTION {schema}.reject_quota_update()")).execute(&pool).await.unwrap();
    super::settle::execute_settlement_tx(&state, &quota_log, outcome(2.0, 0.5)).await;
    let rolled_back_quota: (f64, f64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT (SELECT quota_used FROM {schema}.api_tokens WHERE id = 99), (SELECT quota_used FROM {schema}.channels WHERE id = 10), (SELECT quota_used FROM {schema}.channel_configs WHERE id = 11), u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 120) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 120")).fetch_one(&pool).await.unwrap();
    assert_eq!(rolled_back_quota, (4.5, 4.0, 4.0, 8.0, 0.5, 2.0, 0));
    assert!(state.quota_memory.check_quota(&quota_probe, "UTC").is_ok());
    sqlx::query(&format!("DROP TRIGGER reject_quota ON {schema}.channel_configs")).execute(&pool).await.unwrap();
    super::settle::execute_settlement_tx(&state, &quota_log, outcome(2.0, 0.5)).await;
    let committed_quota: (f64, f64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT (SELECT quota_used FROM {schema}.api_tokens WHERE id = 99), (SELECT quota_used FROM {schema}.channels WHERE id = 10), (SELECT quota_used FROM {schema}.channel_configs WHERE id = 11), u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 120) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 120")).fetch_one(&pool).await.unwrap();
    assert_eq!(committed_quota, (5.5, 5.0, 5.0, 7.5, 0.0, 3.0, 1));
    assert!(state.quota_memory.check_quota(&quota_probe, "UTC").is_err());
    server.abort();
    upstream_server.abort();
    state.db.pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&pool).await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_reservation_acceptance_then_refund_is_atomic() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let second: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    #[cfg(feature = "plugin_comfyui")]
    {
        let uncertain_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
        let (gift, held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(uncertain_log), false, false, merchant, Some(&model))).await.unwrap();
        assert_eq!((gift, held), (1.0, 3.0));
        let reserved: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1").bind(uncertain_log).fetch_one(&pool).await.unwrap();
        assert_eq!(reserved, 1);
        crate::api::plugins::comfyui_bridge::test_uncertain_commit_for(uncertain_log);
        let result = crate::api::plugins::comfyui_bridge::enqueue(&state, crate::api::plugins::comfyui_bridge::EnqueueSpec { workflow_id: 1, task_id: "uncertain-real-freeze", video_audit: false, preview: "test", eligible_server_ids: &[1], dispatch_rule: "priority_weight", channel_id: 0, channel_group_aid: None, log_id: Some(uncertain_log) }).await;
        assert!(matches!(result, Err(crate::api::plugins::comfyui_bridge::EnqueueFail::CommitUncertain(_))));
        let queue: i64 = sqlx::query_scalar("SELECT id FROM comfyui_request_queue WHERE log_id = $1").bind(uncertain_log).fetch_one(&pool).await.unwrap();
        assert!(!crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await.contains(&queue));
        assert!(!crate::relay::proxy::recover_unaccepted_comfy(&state, uncertain_log).await);
        sqlx::query("UPDATE comfyui_request_queue SET created_at = now() - INTERVAL '11 minutes' WHERE id = $1").bind(queue).execute(&pool).await.unwrap();
        let (a, b) = tokio::join!(crate::relay::proxy::recover_unaccepted_comfy(&state, uncertain_log), crate::relay::proxy::recover_unaccepted_comfy(&state, uncertain_log));
        assert_ne!(a, b);
        let recovered: (f64, f64, f64, i64, String, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, q.status, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id), (SELECT COUNT(*) FROM mc_comfy_manual_recoveries WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN comfyui_request_queue q ON q.log_id = l.id WHERE l.id = $1").bind(uncertain_log).fetch_one(&pool).await.unwrap();
        assert_eq!(recovered, (10.0, 1.0, 0.0, 1, "cancelled".into(), 0, 1));
        let worker_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(worker_log), false, false, merchant, Some(&model))).await.unwrap(), (1.0, 3.0));
        crate::api::plugins::comfyui_bridge::test_uncertain_commit_for(worker_log);
        let result = crate::api::plugins::comfyui_bridge::enqueue(&state, crate::api::plugins::comfyui_bridge::EnqueueSpec { workflow_id: 1, task_id: "uncertain-worker-freeze", video_audit: false, preview: "test", eligible_server_ids: &[1], dispatch_rule: "priority_weight", channel_id: 0, channel_group_aid: None, log_id: Some(worker_log) }).await;
        assert!(matches!(result, Err(crate::api::plugins::comfyui_bridge::EnqueueFail::CommitUncertain(_))));
        sqlx::query("UPDATE comfyui_request_queue SET created_at = now() - INTERVAL '11 minutes' WHERE log_id = $1").bind(worker_log).execute(&pool).await.unwrap();
        let ((), ()) = tokio::join!(crate::api::plugins::comfyui_bridge::test_submit_worker_tick(&state), crate::api::plugins::comfyui_bridge::test_submit_worker_tick(&state));
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let completed: i64 = sqlx::query_scalar("SELECT is_completed FROM logs WHERE id = $1").bind(worker_log).fetch_one(&pool).await.unwrap();
            if completed == 1 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.unwrap();
        crate::api::plugins::comfyui_bridge::test_submit_worker_tick(&state).await;
        let recovered: (f64, f64, f64, i64, String, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, q.status, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id), (SELECT COUNT(*) FROM mc_comfy_manual_recoveries WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN comfyui_request_queue q ON q.log_id = l.id WHERE l.id = $1").bind(worker_log).fetch_one(&pool).await.unwrap();
        assert_eq!(recovered, (10.0, 1.0, 0.0, 1, "cancelled".into(), 0, 1));
        let rollback_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(rollback_log), false, false, merchant, Some(&model))).await.unwrap(), (1.0, 3.0));
        crate::api::plugins::comfyui_bridge::test_uncertain_rollback_for(rollback_log);
        let result = crate::api::plugins::comfyui_bridge::enqueue(&state, crate::api::plugins::comfyui_bridge::EnqueueSpec { workflow_id: 1, task_id: "uncertain-rollback", video_audit: false, preview: "test", eligible_server_ids: &[1], dispatch_rule: "priority_weight", channel_id: 0, channel_group_aid: None, log_id: Some(rollback_log) }).await;
        assert!(matches!(result, Err(crate::api::plugins::comfyui_bridge::EnqueueFail::CommitUncertain(_))));
        assert!(!crate::relay::proxy::recover_unaccepted_comfy(&state, rollback_log).await);
        crate::api::plugins::comfyui_bridge::test_submit_worker_tick(&state).await;
        let retained: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM comfyui_request_queue WHERE log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(rollback_log).fetch_one(&pool).await.unwrap();
        assert_eq!(retained, (8.0, 0.0, 3.0, 0, 0, 1));
        assert!(crate::relay::proxy::close_pending_and_refund(&state, rollback_log, 400, "test confirmed rollback", "test confirmed rollback").await);
    }
    let (gift, held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(first), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((gift, held), (1.0, 3.0));
    let bill = |id, held, gift| crate::relay::proxy::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(id), usage: Default::default(), cost: held, pre_deducted: held, pre_deduct_gift: gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"task-accept"}"#.into()), upstream_req: None,
        detail: Some("任务冻结".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    let (a, b) = tokio::join!(Box::pin(crate::relay::proxy::record_and_bill_inner(bill(first, held, gift))), Box::pin(crate::relay::proxy::record_and_bill_inner(bill(first, held, gift))));
    assert_ne!(a, b);
    let accepted: (i64, i64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1), (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(accepted, (200, 0, 3.0, 3.0, 0, 1));
    let wallet: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(wallet, (8.0, 0.0));
    sqlx::query("UPDATE api_tokens SET quota_limit = -1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let (legacy_gift, legacy_held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(second), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((legacy_gift, legacy_held), (0.0, 3.0));
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 0 WHERE id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION test_reject_snapshot() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected snapshot failure'; END $$; CREATE TRIGGER test_reject_snapshot BEFORE INSERT ON mc_task_quota_period_snapshots FOR EACH ROW EXECUTE FUNCTION test_reject_snapshot()").execute(&pool).await.unwrap();
    assert!(!Box::pin(crate::relay::proxy::record_and_bill_inner(bill(second, legacy_held, legacy_gift))).await);
    let rolled_back: (i64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(rolled_back, (0, 3.0, 3.0, 0));
    sqlx::raw_sql("DROP TRIGGER test_reject_snapshot ON mc_task_quota_period_snapshots; DROP FUNCTION test_reject_snapshot()").execute(&pool).await.unwrap();
    assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(bill(second, legacy_held, legacy_gift))).await);
    let legacy_accepted: (i64, i64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(legacy_accepted, (200, 0, 6.0, 1));
    // Model the first task as having been accepted yesterday, while today's usage belongs to the second task.
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_day = '1900-01-01' WHERE log_id = $1").bind(first).execute(&pool).await.unwrap();
    sqlx::query("UPDATE api_tokens SET daily_quota_used = 3.0 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let meta = SettleFailureMeta { team_id: 0, cost: 3.0, pre_deduct_gift: 1.0, user_id: "reserve-user", token_id: Some(token), channel_id: None, channel_config_id: None, task_identity: None };
    sqlx::raw_sql("CREATE FUNCTION test_reject_refund_quota() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected quota failure'; END $$; CREATE TRIGGER test_reject_refund_quota BEFORE UPDATE OF quota_used ON api_tokens FOR EACH ROW EXECUTE FUNCTION test_reject_refund_quota()").execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_refund_tx(&state, first, &meta, "failed refund", 400, None)).await);
    let intact: (i64, f64, f64, f64, f64) = sqlx::query_as("SELECT l.status_code, l.cost, t.quota_used, u.balance, u.gift_balance FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(intact, (200, 3.0, 6.0, 5.0, 0.0));
    sqlx::raw_sql("DROP TRIGGER test_reject_refund_quota ON api_tokens; DROP FUNCTION test_reject_refund_quota()").execute(&pool).await.unwrap();
    crate::relay::relay_settings::put_cached_user_timedisplay("reserve-user", Some("America/New_York"));
    let (a, b) = tokio::join!(Box::pin(super::settle::execute_refund_tx(&state, first, &meta, "failed refund", 400, None)), Box::pin(super::settle::execute_refund_tx(&state, first, &meta, "failed refund", 400, None)));
    assert_ne!(a, b);
    crate::relay::relay_settings::put_cached_user_timedisplay("reserve-user", Some("UTC"));
    let refunded: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(refunded, (400, 0.0, 3.0, 7.0, 1.0, 0));
    let daily_after_old_refund: f64 = sqlx::query_scalar("SELECT daily_quota_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    assert_eq!(daily_after_old_refund, 3.0);
    assert!(Box::pin(super::settle::execute_refund_tx(&state, second, &meta, "legacy failed refund", 400, None)).await);
    let total: (f64, f64, f64) = sqlx::query_as("SELECT t.quota_used, u.balance, u.gift_balance FROM api_tokens t JOIN users u ON u.id = t.user_id WHERE t.id = $1").bind(token).fetch_one(&pool).await.unwrap();
    assert_eq!(total, (0.0, 10.0, 1.0));
    let daily_after_current_refund: f64 = sqlx::query_scalar("SELECT daily_quota_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    assert_eq!(daily_after_current_refund, 0.0);
}

#[cfg(all(feature = "commercial_plugins", feature = "plugin_comfyui"))]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_unsubmitted_manual_cancel_recovers_after_refund_failure() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(6).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "merchant-test-key".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let (gift, held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(first), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((gift, held), (1.0, 3.0));
    let bill = |id, held, gift| crate::relay::proxy::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(id), usage: Default::default(), cost: held, pre_deducted: held, pre_deduct_gift: gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"task-accept"}"#.into()), upstream_req: None,
        detail: Some("任务冻结".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    let (a, b) = tokio::join!(Box::pin(crate::relay::proxy::record_and_bill_inner(bill(first, held, gift))), Box::pin(crate::relay::proxy::record_and_bill_inner(bill(first, held, gift))));
    assert_ne!(a, b);
    let accepted: (i64, i64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1), (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(accepted, (200, 0, 3.0, 3.0, 0, 1));
    let wallet: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(wallet, (8.0, 0.0));
    sqlx::query("UPDATE logs SET task_id = 'recover-task' WHERE id = $1").bind(first).execute(&pool).await.unwrap();
    let queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (server_id, workflow_id, log_id, status, mc_submit_guard_version, mc_accept_guard_version) VALUES (NULL, 1, $1, 'queued', 1, 1) RETURNING id").bind(first).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO comfyui_jobs (log_id, task_id, workflow_id, server_id, queue_id) VALUES ($1, 'recover-task', 1, 0, $2)").bind(first).bind(queue).execute(&pool).await.unwrap();
    let server: i64 = sqlx::query_scalar("INSERT INTO comfyui_servers (name, base_url) VALUES ('admission-test', 'http://127.0.0.1:1') RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE comfyui_request_queue SET eligible_server_ids = $1 WHERE id = $2").bind(format!("[{server}]")).bind(queue).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION pause_cancel_admission() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.status = 'cancelled' THEN PERFORM pg_advisory_xact_lock(90173157); END IF; RETURN NEW; END $$; CREATE TRIGGER pause_cancel_admission BEFORE UPDATE OF status ON comfyui_request_queue FOR EACH ROW EXECUTE FUNCTION pause_cancel_admission()").execute(&pool).await.unwrap();
    let mut admission_barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(90173157)").execute(&mut *admission_barrier).await.unwrap();
    let cancel_state = state.clone();
    let cancel = tokio::spawn(async move { crate::api::plugins::comfyui_bridge::test_mark_cancelled(&cancel_state, queue).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE comfyui_request_queue q SET status = %')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    let admit_state = state.clone();
    let mut admit = tokio::spawn(async move { crate::api::plugins::comfyui_bridge::test_try_admit(&admit_state, queue, server).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE comfyui_request_queue SET status = %')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            if admit.is_finished() { panic!("admission did not reach the queue update"); }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut admit).await.is_err());
    admission_barrier.commit().await.unwrap();
    cancel.await.unwrap().unwrap();
    assert!(!admit.await.unwrap().unwrap());
    sqlx::raw_sql("DROP TRIGGER pause_cancel_admission ON comfyui_request_queue; DROP FUNCTION pause_cancel_admission()").execute(&pool).await.unwrap();
    let marked: (String, i64, Option<i64>) = sqlx::query_as("SELECT status, mc_cancel_recovery, log_id FROM comfyui_request_queue WHERE id = $1").bind(queue).fetch_one(&pool).await.unwrap();
    assert_eq!(marked, ("cancelled".into(), 1, Some(first)));
    assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, queue, 1, first).await.is_err());
    let admitted = sqlx::query("UPDATE comfyui_request_queue SET status = 'running', server_id = 1 WHERE id = $1 AND status = 'queued'").bind(queue).execute(&pool).await.unwrap();
    assert_eq!(admitted.rows_affected(), 0);
    sqlx::query("UPDATE comfyui_request_queue SET finished_at = NOW() - INTERVAL '2 minutes' WHERE id = $1").bind(queue).execute(&pool).await.unwrap();
    for (mutate, restore) in [
        ("UPDATE comfyui_request_queue SET mc_submit_started = 1 WHERE id = $2 AND $1 > 0", "UPDATE comfyui_request_queue SET mc_submit_started = 0 WHERE id = $2 AND $1 > 0"),
        ("UPDATE comfyui_jobs SET output_url = 'https://example.test/output' WHERE log_id = $1 AND queue_id = $2", "UPDATE comfyui_jobs SET output_url = NULL WHERE log_id = $1 AND queue_id = $2"),
        ("UPDATE comfyui_jobs SET content_audit_task_id = 'audit-task' WHERE log_id = $1 AND queue_id = $2", "UPDATE comfyui_jobs SET content_audit_task_id = '' WHERE log_id = $1 AND queue_id = $2"),
        ("UPDATE comfyui_jobs SET task_id = 'other-task' WHERE log_id = $1 AND queue_id = $2", "UPDATE comfyui_jobs SET task_id = 'recover-task' WHERE log_id = $1 AND queue_id = $2"),
        ("UPDATE users SET merchant_id = 0 WHERE id = (SELECT user_id FROM logs WHERE id = $1) AND $2 > 0", "UPDATE users SET merchant_id = (SELECT merchant_id FROM logs WHERE id = $1) WHERE id = (SELECT user_id FROM logs WHERE id = $1) AND $2 > 0"),
        ("UPDATE comfyui_request_queue SET mc_cancel_recovery = 0 WHERE id = $2 AND $1 > 0", "UPDATE comfyui_request_queue SET mc_cancel_recovery = 1 WHERE id = $2 AND $1 > 0"),
    ] {
        let mut proof_writer = pool.begin().await.unwrap();
        sqlx::query("UPDATE logs SET error_message = error_message WHERE id = $1").bind(first).execute(&mut *proof_writer).await.unwrap();
        let proof_state = state.clone();
        let mut proof_recovery = tokio::spawn(async move { crate::api::plugins::comfyui_bridge::test_recover_manual_cancellations(&proof_state).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut proof_recovery).await.is_err());
        sqlx::query(mutate).bind(first).bind(queue).execute(&mut *proof_writer).await.unwrap();
        proof_writer.commit().await.unwrap();
        proof_recovery.await.unwrap();
        let proof_result: (f64, f64, f64, i64, Option<i64>) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, q.log_id FROM users u JOIN logs l ON l.user_id = u.id JOIN comfyui_request_queue q ON q.id = $2 WHERE l.id = $1").bind(first).bind(queue).fetch_one(&pool).await.unwrap();
        assert_eq!(proof_result, (8.0, 0.0, 3.0, 200, Some(first)), "{mutate}");
        sqlx::query(restore).bind(first).bind(queue).execute(&pool).await.unwrap();
    }
    let legacy_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, task_id, status_code, is_completed, cost, billing_detail) VALUES ('reserve-user', $1, 'legacy-task', 200, 0, 1, '预扣冻结') RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let legacy: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (server_id, workflow_id, log_id, status, finished_at) VALUES (NULL, 1, $1, 'cancelled', NOW() - INTERVAL '2 minutes') RETURNING id").bind(legacy_log).fetch_one(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION test_reject_cancel_refund() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected refund failure'; END $$; CREATE TRIGGER test_reject_cancel_refund BEFORE UPDATE OF balance ON users FOR EACH ROW EXECUTE FUNCTION test_reject_cancel_refund()").execute(&pool).await.unwrap();
    assert!(!super::settle::recover_unsubmitted_cancel(&state, first, queue, "系统已取消该请求").await);
    let unchanged: (f64, f64, f64, Option<i64>) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, q.log_id FROM users u JOIN logs l ON l.user_id = u.id JOIN comfyui_request_queue q ON q.id = $2 WHERE l.id = $1").bind(first).bind(queue).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged, (8.0, 0.0, 3.0, Some(first)));
    sqlx::raw_sql("DROP TRIGGER test_reject_cancel_refund ON users; DROP FUNCTION test_reject_cancel_refund()").execute(&pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("UPDATE logs SET error_message = error_message WHERE id = $1").bind(first).execute(&mut *writer).await.unwrap();
    let (shutdown, receiver) = tokio::sync::watch::channel(false);
    let mut worker = crate::api::plugins::comfyui_bridge::start_submit_worker(state.clone(), receiver);
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
    let mut other = ChildGuard(std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "relay::task::tests::merchant_cancel_recovery_external_worker"])
        .env("MERCHANT_RESERVATION_TEST_URL", &url).env("MERCHANT_CANCEL_QUEUE_ID", queue.to_string())
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE'").fetch_one(&pool).await.unwrap();
            if waiting >= 2 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    shutdown.send(true).unwrap();
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut worker).await.is_err());
    writer.commit().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), &mut worker).await.unwrap().unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            if let Some(status) = other.0.try_wait().unwrap() { assert!(status.success()); break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    let ((), ()) = tokio::join!(crate::api::plugins::comfyui_bridge::test_recover_manual_cancellations(&state), crate::api::plugins::comfyui_bridge::test_recover_manual_cancellations(&state));
    let result: (f64, f64, f64, i64, Option<i64>) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, q.log_id FROM users u JOIN logs l ON l.user_id = u.id JOIN comfyui_request_queue q ON q.id = $2 WHERE l.id = $1").bind(first).bind(queue).fetch_one(&pool).await.unwrap();
    assert_eq!(result, (10.0, 1.0, 0.0, 499, None));
    let old: (i64, f64, Option<i64>) = sqlx::query_as("SELECT q.mc_cancel_recovery, l.cost, q.log_id FROM comfyui_request_queue q JOIN logs l ON l.id = q.log_id WHERE q.id = $1").bind(legacy).fetch_one(&pool).await.unwrap();
    assert_eq!(old, (0, 1.0, Some(legacy_log)));
    sqlx::query("UPDATE api_tokens SET quota_limit = -1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let crash_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let (crash_gift, crash_held) = crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(crash_log), false, false, merchant, Some(&model)).await.unwrap();
    assert!(crate::relay::proxy::record_and_bill_inner(bill(crash_log, crash_held, crash_gift)).await);
    sqlx::query("UPDATE logs SET task_id = 'crash-task' WHERE id = $1").bind(crash_log).execute(&pool).await.unwrap();
    let crash_queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (server_id, workflow_id, log_id, status, mc_submit_guard_version, mc_accept_guard_version) VALUES (NULL, 1, $1, 'queued', 1, 1) RETURNING id").bind(crash_log).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO comfyui_jobs (log_id, task_id, workflow_id, server_id, queue_id) VALUES ($1, 'crash-task', 1, 0, $2)").bind(crash_log).bind(crash_queue).execute(&pool).await.unwrap();
    crate::api::plugins::comfyui_bridge::test_mark_cancelled(&state, crash_queue).await.unwrap();
    sqlx::query("UPDATE comfyui_request_queue SET finished_at = NOW() - INTERVAL '2 minutes' WHERE id = $1").bind(crash_queue).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION pause_cancel_wallet() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_xact_lock(90173155); RETURN NEW; END $$; CREATE TRIGGER pause_cancel_wallet BEFORE UPDATE OF balance ON users FOR EACH ROW EXECUTE FUNCTION pause_cancel_wallet()").execute(&pool).await.unwrap();
    let mut barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(90173155)").execute(&mut *barrier).await.unwrap();
    let mut crash = ChildGuard(std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "relay::task::tests::merchant_cancel_recovery_external_worker"])
        .env("MERCHANT_RESERVATION_TEST_URL", &url).env("MERCHANT_CANCEL_QUEUE_ID", crash_queue.to_string())
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE users SET balance = (balance%')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    crash.0.kill().unwrap();
    crash.0.wait().unwrap();
    let after_crash: (f64, f64, f64, i64, Option<i64>, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, q.log_id, (SELECT quota_used FROM api_tokens WHERE id = l.token_id) FROM users u JOIN logs l ON l.user_id = u.id JOIN comfyui_request_queue q ON q.id = $2 WHERE l.id = $1").bind(crash_log).bind(crash_queue).fetch_one(&pool).await.unwrap();
    assert_eq!(after_crash, (9.5, 0.0, 1.5, 200, Some(crash_log), 1.5));
    barrier.commit().await.unwrap();
    sqlx::raw_sql("DROP TRIGGER pause_cancel_wallet ON users; DROP FUNCTION pause_cancel_wallet()").execute(&pool).await.unwrap();
    assert!(super::settle::recover_unsubmitted_cancel(&state, crash_log, crash_queue, "系统已取消该请求").await);
    let after_retry: (f64, f64, f64, i64, Option<i64>, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, q.log_id, (SELECT quota_used FROM api_tokens WHERE id = l.token_id) FROM users u JOIN logs l ON l.user_id = u.id JOIN comfyui_request_queue q ON q.id = $2 WHERE l.id = $1").bind(crash_log).bind(crash_queue).fetch_one(&pool).await.unwrap();
    assert_eq!(after_retry, (10.0, 1.0, 0.0, 499, None, 0.0));
    let committed_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let (committed_gift, committed_held) = crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(committed_log), false, false, merchant, Some(&model)).await.unwrap();
    assert!(crate::relay::proxy::record_and_bill_inner(bill(committed_log, committed_held, committed_gift)).await);
    sqlx::query("UPDATE logs SET task_id = 'committed-task' WHERE id = $1").bind(committed_log).execute(&pool).await.unwrap();
    let committed_queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (server_id, workflow_id, log_id, status, mc_submit_guard_version, mc_accept_guard_version) VALUES (NULL, 1, $1, 'queued', 1, 1) RETURNING id").bind(committed_log).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO comfyui_jobs (log_id, task_id, workflow_id, server_id, queue_id) VALUES ($1, 'committed-task', 1, 0, $2)").bind(committed_log).bind(committed_queue).execute(&pool).await.unwrap();
    crate::api::plugins::comfyui_bridge::test_mark_cancelled(&state, committed_queue).await.unwrap();
    sqlx::query("UPDATE comfyui_request_queue SET finished_at = NOW() - INTERVAL '2 minutes' WHERE id = $1").bind(committed_queue).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION pause_cancel_detach() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.log_id IS NULL THEN PERFORM pg_advisory_xact_lock(90173156); END IF; RETURN NEW; END $$; CREATE TRIGGER pause_cancel_detach BEFORE UPDATE OF log_id ON comfyui_request_queue FOR EACH ROW EXECUTE FUNCTION pause_cancel_detach()").execute(&pool).await.unwrap();
    let mut detach_barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(90173156)").execute(&mut *detach_barrier).await.unwrap();
    let mut after_commit = ChildGuard(std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "relay::task::tests::merchant_cancel_recovery_external_worker"])
        .env("MERCHANT_RESERVATION_TEST_URL", &url).env("MERCHANT_CANCEL_QUEUE_ID", committed_queue.to_string())
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE comfyui_request_queue SET log_id = NULL%')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    after_commit.0.kill().unwrap();
    after_commit.0.wait().unwrap();
    let committed_before_retry: (f64, f64, f64, i64, Option<i64>, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, q.log_id, (SELECT quota_used FROM api_tokens WHERE id = l.token_id) FROM users u JOIN logs l ON l.user_id = u.id JOIN comfyui_request_queue q ON q.id = $2 WHERE l.id = $1").bind(committed_log).bind(committed_queue).fetch_one(&pool).await.unwrap();
    assert_eq!(committed_before_retry, (10.0, 1.0, 0.0, 499, Some(committed_log), 0.0));
    detach_barrier.commit().await.unwrap();
    sqlx::raw_sql("DROP TRIGGER pause_cancel_detach ON comfyui_request_queue; DROP FUNCTION pause_cancel_detach()").execute(&pool).await.unwrap();
    assert!(super::settle::recover_unsubmitted_cancel(&state, committed_log, committed_queue, "系统已取消该请求").await);
    let committed_after_retry: (f64, f64, f64, i64, Option<i64>, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, q.log_id, (SELECT quota_used FROM api_tokens WHERE id = l.token_id) FROM users u JOIN logs l ON l.user_id = u.id JOIN comfyui_request_queue q ON q.id = $2 WHERE l.id = $1").bind(committed_log).bind(committed_queue).fetch_one(&pool).await.unwrap();
    assert_eq!(committed_after_retry, (10.0, 1.0, 0.0, 499, None, 0.0));
    sqlx::query("UPDATE api_tokens SET quota_limit = -1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let race_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let (race_gift, race_held) = crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(race_log), false, false, merchant, Some(&model)).await.unwrap();
    assert!(crate::relay::proxy::record_and_bill_inner(bill(race_log, race_held, race_gift)).await);
    sqlx::query("UPDATE logs SET task_id = 'admission-race' WHERE id = $1").bind(race_log).execute(&pool).await.unwrap();
    let race_queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (server_id, workflow_id, log_id, status, mc_submit_guard_version, mc_accept_guard_version) VALUES (NULL, 1, $1, 'queued', 1, 1) RETURNING id").bind(race_log).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO comfyui_jobs (log_id, task_id, workflow_id, server_id, queue_id) VALUES ($1, 'admission-race', 1, 0, $2)").bind(race_log).bind(race_queue).execute(&pool).await.unwrap();
    sqlx::query("UPDATE comfyui_request_queue SET eligible_server_ids = $1 WHERE id = $2").bind(format!("[{server}]")).bind(race_queue).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION pause_actual_admission() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.status = 'running' THEN PERFORM pg_advisory_xact_lock(90173158); END IF; RETURN NEW; END $$; CREATE TRIGGER pause_actual_admission BEFORE UPDATE OF status ON comfyui_request_queue FOR EACH ROW EXECUTE FUNCTION pause_actual_admission()").execute(&pool).await.unwrap();
    let mut admission_barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(90173158)").execute(&mut *admission_barrier).await.unwrap();
    let admit_state = state.clone();
    let mut admit = tokio::spawn(async move { crate::api::plugins::comfyui_bridge::test_try_admit(&admit_state, race_queue, server).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE comfyui_request_queue SET status = %')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            if admit.is_finished() { panic!("admission did not acquire the queue row"); }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut admit).await.is_err());
    let race_state = state.clone();
    let mut cancel = tokio::spawn(async move { crate::api::plugins::comfyui_bridge::test_mark_cancelled(&race_state, race_queue).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'UPDATE comfyui_request_queue q SET status = %')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut cancel).await.is_err());
    admission_barrier.commit().await.unwrap();
    assert!(admit.await.unwrap().unwrap());
    assert!(cancel.await.unwrap().is_err());
    sqlx::raw_sql("DROP TRIGGER pause_actual_admission ON comfyui_request_queue; DROP FUNCTION pause_actual_admission()").execute(&pool).await.unwrap();
    let race_status: (String, i64, i64) = sqlx::query_as("SELECT status, mc_cancel_recovery, mc_submit_started FROM comfyui_request_queue WHERE id = $1").bind(race_queue).fetch_one(&pool).await.unwrap();
    assert_eq!(race_status, ("running".into(), 0, 0));
    assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, race_queue, server, race_log).await.unwrap().is_some());
}

#[cfg(all(feature = "commercial_plugins", feature = "plugin_comfyui"))]
#[tokio::test]
#[ignore = "subprocess for disposable merchant cancellation recovery test"]
async fn merchant_cancel_recovery_external_worker() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
    let queue: i64 = std::env::var("MERCHANT_CANCEL_QUEUE_ID").unwrap().parse().unwrap();
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let (shutdown, receiver) = tokio::sync::watch::channel(false);
    let worker = crate::api::plugins::comfyui_bridge::start_submit_worker(state, receiver);
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let detached: bool = sqlx::query_scalar("SELECT log_id IS NULL FROM comfyui_request_queue WHERE id = $1").bind(queue).fetch_one(&pool).await.unwrap();
            if detached { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    shutdown.send(true).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), worker).await.unwrap().unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "subprocess for isolated merchant cancellation test"]
async fn merchant_volc_cancel_external_worker() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
    let schema = std::env::var("MERCHANT_VOLC_TEST_SCHEMA").unwrap();
    assert!(schema.starts_with("merchant_refund_") && schema.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(move |conn, _| {
        let sql = format!("SET search_path TO {schema}");
        Box::pin(async move { sqlx::query(&sql).execute(conn).await?; Ok(()) })
    }).connect(&url).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "merchant-test-key".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let result = crate::api::task_logs::cancel_merchant_volc_task(&state, crate::api::task_logs::MerchantVolcCancel {
        log_id: 9007, user_id: "user", task_id: "concurrent", channel_id: 10, channel_config_id: None, token_id: None, cost: 2.0, gift: 0.5, actor_id: "user", upstream_task_id: "concurrent", upstream_url: "", plugin_tag: "", target: None,
    }).await;
    assert!(result.is_ok() || matches!(result, Err(crate::error::AppError::Conflict(_))), "{result:?}");
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires isolated merchant zero-refund process fixture"]
async fn merchant_zero_refund_external_worker() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let parsed = reqwest::Url::parse(&url).unwrap();
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert!(parsed.path().trim_start_matches('/').starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    let secret = std::env::var("MERCHANT_ZERO_REFUND_SECRET").unwrap();
    let log_id: i64 = std::env::var("MERCHANT_ZERO_REFUND_LOG").unwrap().parse().unwrap();
    let merchant: i64 = std::env::var("MERCHANT_ZERO_REFUND_MERCHANT").unwrap().parse().unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: secret, encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let app = crate::api::build_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}{}/merchant-center/admin/settled-logs/{log_id}/refund", listener.local_addr().unwrap(), state.config.admin_api_prefix);
    let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
    let token = crate::auth::create_token("async-admin", "async_admin", "admin", &state.config.jwt_secret).unwrap();
    let body = serde_json::json!({"request_key":"zero-refund", "reason":"零预扣核对", "expected_user_id":"race-user", "expected_merchant_id":merchant.to_string(), "expected_charge":"3", "expected_gift_paid":"1"});
    let response = reqwest::Client::builder().no_proxy().build().unwrap().post(endpoint).bearer_auth(token).json(&body).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    server.abort();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_reservation_acceptance_then_settlement_is_atomic() {
    let _ = tracing_subscriber::fmt().with_env_filter("warn").try_init();
    Box::pin(run_reservation_acceptance_then_settlement(false, false, None)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_async_media_missing_prompt_preserves_frozen_wallet() {
    Box::pin(exercise_merchant_async_media_missing_prompt(false, false, false)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL; expected to fail until success evidence and refunds are coordinated"]
async fn merchant_async_media_review_blocks_late_failure_refund() {
    Box::pin(exercise_merchant_async_media_missing_prompt(true, false, false)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_image_reference_conflict_blocks_failure_refund() {
    Box::pin(exercise_merchant_async_media_missing_prompt(false, true, false)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_poll_registration_serializes_and_rejects_cancel_claim() {
    Box::pin(exercise_merchant_async_media_missing_prompt(false, false, true)).await;
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_merchant_async_media_missing_prompt(check_late_failure: bool, check_image_ref_conflict: bool, check_poll_claim: bool) {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let parsed = reqwest::Url::parse(&url).unwrap();
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert!(parsed.path().trim_start_matches('/').starts_with("merchant_goal_reserve_"));
    assert!(parsed.query().is_none());
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = current_schema() AND c.relkind IN ('r', 'p', 'v', 'm', 'f')").fetch_one(&pool).await.unwrap();
    assert_eq!(tables, 0, "the isolated merchant test database must be empty");
    let migration_pool = pool.clone();
    tokio::spawn(async move { Box::pin(crate::db::migrations::run_pg(&migration_pool)).await }).await.unwrap().unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('prompt-owner', '906101', 'prompt_owner', 'owner@prompt.test', 'unused'), ('prompt-image', '906102', 'prompt_image', 'image@prompt.test', 'unused'), ('prompt-text', '906103', 'prompt_text', 'text@prompt.test', 'unused'), ('prompt-audio', '906104', 'prompt_audio', 'audio@prompt.test', 'unused'), ('prompt-audio-cache', '906105', 'prompt_audio_cache', 'audio-cache@prompt.test', 'unused'), ('prompt-cache', '906106', 'prompt_cache', 'cache@prompt.test', 'unused'), ('image-media', '906107', 'image_media', 'image-media@prompt.test', 'unused'), ('image-text', '906108', 'image_text', 'image-text@prompt.test', 'unused')").execute(&pool).await.unwrap();
    if check_late_failure {
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('failure-control', '906109', 'failure_control', 'failure@prompt.test', 'unused')").execute(&pool).await.unwrap();
    }
    if check_image_ref_conflict {
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reference-conflict', '906110', 'reference_conflict', 'conflict@prompt.test', 'unused')").execute(&pool).await.unwrap();
    }
    if check_poll_claim {
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('poll-claim', '906111', 'poll_claim', 'claim@prompt.test', 'unused'), ('saved-failure', '906112', 'saved_failure', 'saved-failure@prompt.test', 'unused'), ('saved-success', '906113', 'saved_success', 'saved-success@prompt.test', 'unused'), ('saved-skip-s2', '906114', 'saved_skip_s2', 'saved-skip-s2@prompt.test', 'unused')").execute(&pool).await.unwrap();
    }
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('prompt-owner', 'PROMPTTEST', 'Prompt test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id IN ('prompt-image', 'prompt-text', 'prompt-audio', 'prompt-audio-cache', 'prompt-cache', 'image-media', 'image-text')").bind(merchant).execute(&pool).await.unwrap();
    if check_late_failure {
        sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'failure-control'").bind(merchant).execute(&pool).await.unwrap();
    }
    if check_image_ref_conflict {
        sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reference-conflict'").bind(merchant).execute(&pool).await.unwrap();
    }
    if check_poll_claim {
        sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id IN ('poll-claim', 'saved-failure', 'saved-success', 'saved-skip-s2')").bind(merchant).execute(&pool).await.unwrap();
    }
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('prompt-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('prompt001', 'prompt model', 'prompt-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('prompt001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'prompt001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let channel_id: i64 = sqlx::query_scalar("INSERT INTO channels (name, provider_type, base_url, api_key) VALUES ('prompt-channel', 'test', 'https://example.test', '') RETURNING id").fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = sqlx::query_as("SELECT * FROM channels WHERE id = $1").bind(channel_id).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "merchant-test-key".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    sqlx::query("INSERT INTO settings (key, value) VALUES ('site_settings', '{\"default_timezone\":\"UTC\"}') ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value").execute(&pool).await.unwrap();
    crate::relay::relay_settings::put_cached_site_timezone("UTC");
    for (user, media, category, endpoint) in [("failure-control", "text", "视频", "/v1/videos"), ("reference-conflict", "text", "图片", "/v1/images/generations"), ("poll-claim", "text", "视频", "/v1/videos"), ("prompt-image", "image", "视频", "/v1/videos"), ("prompt-audio", "audio", "视频", "/v1/videos"), ("prompt-audio-cache", "audio-cache", "视频", "/v1/videos"), ("prompt-cache", "cache", "视频", "/v1/videos"), ("prompt-text", "text", "视频", "/v1/videos"), ("image-media", "image", "图片", "/v1/images/generations"), ("image-text", "text", "图片", "/v1/images/generations"), ("saved-success", "text", "视频", "/v1/videos"), ("saved-skip-s2", "text", "视频", "/v1/videos"), ("saved-failure", "text", "视频", "/v1/videos")] {
        if user == "failure-control" && !check_late_failure { continue; }
        if user == "reference-conflict" && !check_image_ref_conflict { continue; }
        let saved_success = matches!(user, "saved-success" | "saved-skip-s2");
        if (saved_success || matches!(user, "poll-claim" | "saved-failure")) && !check_poll_claim { continue; }
        let success_channel;
        let channel = if saved_success {
            success_channel = sqlx::query_as::<_, crate::models::Channel>(
                "INSERT INTO channels (name, provider_type, base_url, api_key) VALUES ($1, 'test', 'https://original.invalid', '') RETURNING *",
            ).bind(user).fetch_one(&pool).await.unwrap();
            &success_channel
        } else { &channel };
        let token_id: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ($1, $2, -1) RETURNING id").bind(user).bind(format!("{user}-token")).fetch_one(&pool).await.unwrap();
        let token: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token_id).fetch_one(&pool).await.unwrap();
        let log_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ($1, $2, $3, 'prompt001', 0, 0) RETURNING id").bind(user).bind(merchant).bind(token_id).fetch_one(&pool).await.unwrap();
        let (gift, held) = Box::pin(crate::relay::proxy::pre_deduct(&state, user, "prompt-model", 2.0, Some(log_id), false, false, merchant, Some(&model))).await.unwrap();
        assert_eq!((gift, held), (1.0, 3.0));
        let mut request = serde_json::json!({"prompt":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"});
        if media == "image" { request["image_url"] = serde_json::json!("https://example.test/input.png"); }
        if media.starts_with("audio") { request["audio_url"] = serde_json::json!("https://example.test/input.wav"); }
        let request = request.to_string();
        let accepted = crate::relay::proxy::BillRecord {
            db_rule: None,
            ctx: crate::relay::ha::HaBillCtx::new(&state, &token, "prompt-model", endpoint).category(category).db(Some(&model)),
            channel, log_id: Some(log_id), usage: Default::default(), cost: held, pre_deducted: held, pre_deduct_gift: gift,
            latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: Some(request.clone()), response: Some(format!("{{\"id\":\"{user}-task\"}}")), upstream_req: Some(request),
            detail: Some("任务冻结".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
        };
        assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(accepted)).await);
        let log: TaskRelayLogRow = sqlx::query_as(&format_task_relay_sql(&state, "id = ?")).bind(log_id).fetch_one(&pool).await.unwrap();
        let before: (f64, f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
        if saved_success {
            Box::pin(exercise_saved_success_without_route(&pool, &state, log, channel, user == "saved-skip-s2")).await;
            continue;
        }
        if user == "saved-failure" {
            Box::pin(exercise_saved_failure_without_route(&pool, &state, &log)).await;
            continue;
        }
        if user == "poll-claim" {
            let first = uuid::Uuid::new_v4();
            let second = uuid::Uuid::new_v4();
            let resolved = crate::relay::forward::ResolvedForward::default();
            let mut empty_log = log.clone();
            empty_log.task_id.clear();
            assert!(super::poll_evidence::register_poll_attempt(&state, &empty_log, uuid::Uuid::new_v4(), channel, &resolved, &empty_log.model, "task_status").await.is_err());
            let (a, b) = tokio::join!(
                super::poll_evidence::register_poll_attempt(&state, &log, first, channel, &resolved, &log.model, "task_status"),
                super::poll_evidence::register_poll_attempt(&state, &log, second, channel, &resolved, &log.model, "task_sync"),
            );
            assert_ne!(a.is_ok(), b.is_ok());
            let counts: (i64, i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM mc_task_poll_attempts WHERE log_id = $1), (SELECT COUNT(*) FROM mc_task_poll_claims WHERE log_id = $1)").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(counts, (1, 1));
            let target: (String, i64) = sqlx::query_as("SELECT upstream_task_id, stage FROM mc_task_poll_attempts WHERE log_id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(target, (log.task_id.clone(), 0));
            assert!(!Box::pin(super::settle::settle_failure(&state, log_id, "upstream failure", 400, 0, Some(log.to_failure_meta()))).await);
            super::persist_open_poll_fields(&state, log_id, "late-body", Some("late-error"), Some("late-post")).await;
            let preserved: (String, String, Option<String>) = sqlx::query_as("SELECT COALESCE(response_content, ''), COALESCE(post_response, ''), error_message FROM logs WHERE id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(preserved, (log.response_content.clone(), log.post_response.clone(), log.error_message.clone()));
            let retained: (f64, f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(retained, before);
            sqlx::query("DELETE FROM mc_task_poll_claims WHERE log_id = $1").bind(log_id).execute(&pool).await.unwrap();
            sqlx::query("UPDATE logs SET request_content = 'changed' WHERE id = $1").bind(log_id).execute(&pool).await.unwrap();
            assert!(super::poll_evidence::register_poll_attempt(&state, &log, uuid::Uuid::new_v4(), channel, &resolved, &log.model, "task_status").await.is_err());
            sqlx::query("UPDATE logs SET request_content = $2 WHERE id = $1").bind(log_id).bind(&log.request_content).execute(&pool).await.unwrap();
            let mut invalid_features: serde_json::Value = serde_json::from_str(&log.billing_features).unwrap();
            invalid_features.as_object_mut().unwrap().remove("locked_merchant_rule");
            sqlx::query("UPDATE logs SET billing_features = $2 WHERE id = $1").bind(log_id).bind(invalid_features.to_string()).execute(&pool).await.unwrap();
            let invalid: TaskRelayLogRow = sqlx::query_as(&format_task_relay_sql(&state, "id = ?")).bind(log_id).fetch_one(&pool).await.unwrap();
            assert!(super::poll_evidence::register_poll_attempt(&state, &invalid, uuid::Uuid::new_v4(), channel, &resolved, &invalid.model, "task_status").await.is_err());
            sqlx::query("UPDATE logs SET billing_features = $2 WHERE id = $1").bind(log_id).bind(&log.billing_features).execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO mc_volc_cancel_claims (log_id, claim_token) VALUES ($1, $2)").bind(log_id).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
            assert!(super::poll_evidence::register_poll_attempt(&state, &log, uuid::Uuid::new_v4(), channel, &resolved, &log.model, "task_status").await.is_err());
            let attempts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_task_poll_attempts WHERE log_id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(attempts, 1);
            exercise_unknown_cancel_terminal_handoff(&pool, &state, &log, &before).await;
            continue;
        }
        if user == "reference-conflict" {
            let mut marker = pool.begin().await.unwrap();
            sqlx::query("UPDATE logs SET mc_image_ref_conflict = 1 WHERE id = $1").bind(log_id).execute(&mut *marker).await.unwrap();
            let failure = tokio::spawn({ let state = state.clone(); let log = log.clone(); async move {
                Box::pin(super::settle::settle_failure(&state, log_id, "upstream failure", 400, 0, Some(log.to_failure_meta()))).await
            }});
            tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE')").fetch_one(&pool).await.unwrap();
                if waiting { break; } tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }}).await.unwrap();
            marker.commit().await.unwrap();
            assert!(!failure.await.unwrap());
            let after: (f64, f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(after, before);
            sqlx::query("UPDATE logs SET mc_image_ref_conflict = 0 WHERE id = $1").bind(log_id).execute(&pool).await.unwrap();
            assert!(Box::pin(super::settle::settle_failure(&state, log_id, "upstream failure", 400, 0, Some(log.to_failure_meta()))).await);
            continue;
        }
        if user == "failure-control" {
            assert!(Box::pin(super::settle::settle_failure(&state, log_id, "upstream failure", 400, 0, Some(log.to_failure_meta()))).await, "the control task must be refundable before any successful observation");
            let restored: (f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.is_completed FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(restored, (10.0, 1.0, 1));
            continue;
        }
        let response = match media {
            "image" => serde_json::json!({"usage":{"completion_tokens":20,"image_tokens":100}}),
            "audio" => serde_json::json!({"usage":{"completion_tokens":20,"audio_tokens":100}}),
            "audio-cache" => serde_json::json!({"usage":{"completion_tokens":20,"audio_tokens":100,"audio_cached_tokens":30}}),
            "cache" => serde_json::json!({"usage":{"completion_tokens":20,"total_tokens":25,"prompt_tokens_details":{"cached_tokens":5}}}),
            _ => serde_json::json!({"usage":{"completion_tokens":20}}),
        };
        if media == "cache" {
            let usage = crate::relay::usage_extractor::parse_merchant_usage(&response.to_string()).unwrap();
            assert_eq!((usage.prompt, usage.completion, usage.cached, usage.total, usage.has_total_tokens), (0, 20, 5, 25, true));
            assert!(!crate::relay::usage_extractor::merchant_total_exceeds_parts(&usage));
        }
        // Simulate the live resolver finding a same-name replacement with a different mid.
        let replacement_model = (user == "prompt-text").then(|| {
            let mut replacement = model.clone();
            replacement.mid = "replacement-mid".into();
            replacement
        });
        let live_model = replacement_model.as_ref().unwrap_or(&model);
        let settled = Box::pin(super::settle::settle_success(&state, &log, &response.to_string(), &response, "mock", channel, 0, Some(live_model), &std::collections::HashMap::new(), None)).await;
        if media != "text" {
            assert!(!settled);
            let after: (f64, f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(after, before);
            if check_late_failure && user == "prompt-image" {
                let refunded = Box::pin(super::settle::settle_failure(&state, log_id, "conflicting upstream failure", 400, 0, Some(log.to_failure_meta()))).await;
                assert!(!refunded, "a successful response awaiting review must prevent a later failure refund");
                let after_failure: (f64, f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
                assert_eq!(after_failure, before);
            }
        } else {
            assert!(settled);
            let result: (i64, i64, i64, i64) = sqlx::query_as("SELECT l.is_completed, l.prompt_tokens, l.completion_tokens, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(result, (1, 10, 20, 1));
            if replacement_model.is_some() {
                let prices: (f64, f64) = sqlx::query_as("SELECT cost, merchant_base_cost FROM logs WHERE id=$1")
                    .bind(log_id).fetch_one(&pool).await.unwrap();
                assert_eq!(prices, (0.000045, 0.000030));
            }
        }
    }
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn direct_cascade_cost_uses_actual_rule_and_stage() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let parsed = reqwest::Url::parse(&url).unwrap();
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert!(parsed.path().trim_start_matches('/').starts_with("merchant_goal_reserve_"));
    assert!(parsed.query().is_none());
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    let migration_pool = pool.clone();
    tokio::spawn(async move { Box::pin(crate::db::migrations::run_pg(&migration_pool)).await }).await.unwrap().unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, gift_balance, timezone) VALUES ('cascade-direct', '905190', 'cascade_direct', 'direct@cascade.test', 'unused', 0, 100, 0, 'UTC')").execute(&pool).await.unwrap();
    let request_rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, fixed_rate) VALUES ('cascade-request', 'requests', '', 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let duration_rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, duration_rate) VALUES ('cascade-duration', 'duration', 'standard', 2) RETURNING id").fetch_one(&pool).await.unwrap();
    let token_rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('cascade-token', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    for (mid, rule) in [("casreq", request_rule), ("casdur", duration_rule), ("castok", token_rule)] {
        sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ($1, $1, $1, $2, 0, 1, 1)").bind(mid).bind(rule).execute(&pool).await.unwrap();
    }
    let channel_id: i64 = sqlx::query_scalar("INSERT INTO channels (name, provider_type, base_url, api_key) VALUES ('cascade-direct-channel', 'test', 'https://example.test', '') RETURNING id").fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = sqlx::query_as("SELECT * FROM channels WHERE id = $1").bind(channel_id).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let mut multipliers = std::collections::HashMap::new();
    multipliers.insert("1080p".to_owned(), 2.0);
    let cases = [
        ("casreq", 0_u8, false, false, 1.0),
        ("casreq", 1, true, false, 2.0),
        ("casreq", 1, true, true, 2.0),
        ("casreq", 2, false, false, 2.0),
        ("casdur", 0, false, false, 10.0),
        ("casdur", 1, true, false, 20.0),
        ("casdur", 2, false, false, 32.0),
        ("castok", 1, true, true, 2.0),
    ];
    let mut expected_balance = 100.0;
    for (index, (mid, stage, skip, has_tokens, expected)) in cases.into_iter().enumerate() {
        let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE mid = $1").bind(mid).fetch_one(&pool).await.unwrap();
        let task = format!("direct-cascade-{index}");
        let tag = serde_json::json!({"cascade":{"resolution":"1080p", "skip_s2":skip, "input_duration":3.0}}).to_string();
        let log_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model, model_mid, action_type, status_code, is_completed, cost, billing_detail, plugin_tag, task_id, channel_id) VALUES ('cascade-direct', 0, $1, $1, '视频', 200, 0, 0, '任务冻结', $2, $3, $4) RETURNING id")
            .bind(mid).bind(&tag).bind(&task).bind(channel_id).fetch_one(&pool).await.unwrap();
        let log: TaskRelayLogRow = sqlx::query_as(&format_task_relay_sql(&state, "id = ?")).bind(log_id).fetch_one(&pool).await.unwrap();
        let response = if has_tokens { serde_json::json!({"result":{"duration":5.0}, "usage":{"prompt_tokens":2000000}}) } else { serde_json::json!({"result":{"duration":5.0}}) };
        let body = if stage == 2 { serde_json::json!({"stage1":response.clone(), "result":{"duration":5.0}}).to_string() } else { response.to_string() };
        assert!(Box::pin(super::settle::settle_success(&state, &log, &body, &response, "mock", &channel, stage, Some(&model), &multipliers, None)).await, "case {index}");
        expected_balance -= expected;
        let settled: (i64, f64, f64) = sqlx::query_as("SELECT l.is_completed, l.cost, u.balance FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (1, expected, expected_balance), "case {index}");
    }
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_archived_async_settlement_refund_is_atomic() {
    Box::pin(run_reservation_acceptance_then_settlement(true, false, None)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_media_costs_commit_atomically_with_settlement() {
    Box::pin(run_reservation_acceptance_then_settlement(false, true, None)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL; reset generation protection is not implemented"]
async fn merchant_old_refund_preserves_usage_after_manual_reset() {
    Box::pin(run_reservation_acceptance_then_settlement(false, false, Some((true, true, false)))).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL; reset generation protection is not implemented"]
async fn merchant_old_refund_preserves_usage_after_channel_reset() {
    Box::pin(run_reservation_acceptance_then_settlement(false, false, Some((true, false, false)))).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL; reset generation protection is not implemented"]
async fn merchant_old_refund_preserves_usage_after_config_reset() {
    Box::pin(run_reservation_acceptance_then_settlement(false, false, Some((false, true, false)))).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL; token reset generation protection is not implemented"]
async fn merchant_old_refund_preserves_usage_after_token_total_reset() {
    Box::pin(run_reservation_acceptance_then_settlement(false, false, Some((false, false, true)))).await;
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_saved_success_without_route(
    pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, mut log: TaskRelayLogRow,
    channel: &crate::models::Channel, skip_s2: bool,
) {
    let attempt = uuid::Uuid::new_v4();
    let upstream_task = if skip_s2 {
        let upstream_task = "original-s1";
        let pricing = serde_json::json!({"resolution":"1080p","multiplier":2.0});
        let tag = serde_json::json!({"cascade":{
            "skip_s2":true, "s1_task_id":upstream_task, "resolution":"1080p", "merchant_pricing":pricing,
        }});
        sqlx::query("UPDATE logs SET plugin_tag=$2, billing_features=(billing_features::jsonb || jsonb_build_object('locked_cascade_pricing',$3::jsonb))::text WHERE id=$1")
            .bind(log.id).bind(tag.to_string()).bind(pricing).execute(pool).await.unwrap();
        log = sqlx::query_as(&format_task_relay_sql(state, "id = ?")).bind(log.id).fetch_one(pool).await.unwrap();
        upstream_task.to_string()
    } else { log.task_id.clone() };
    let resolved = crate::relay::forward::ResolvedForward { is_cascade: skip_s2, ..Default::default() };
    super::poll_evidence::register_poll_attempt(state, &log, attempt, channel, &resolved, &log.model, "task_sync").await.unwrap();
    let response = serde_json::json!({
        "id":upstream_task, "status":"succeeded",
        "data":[{"url":"https://original.invalid/finished.mp4"}],
        "usage":{"prompt_tokens":10,"completion_tokens":20}
    });
    let output = UpstreamPollOk {
        url: "https://original.invalid/task".into(), body: response.to_string(),
        resp_json: response, task_status: "succeeded".into(),
    };
    super::poll_evidence::persist_result(state, &log, attempt, &output).await.unwrap();
    sqlx::query("DELETE FROM channels WHERE id=$1").bind(channel.id).execute(pool).await.unwrap();
    crate::relay::router::invalidate_channel_cache();
    let read = || {
        sqlx::query_as::<_, (i64, f64, f64, i64, i64, i64)>(
            "SELECT l.is_completed,l.cost,t.quota_used,
             (SELECT COUNT(*) FROM mc_task_poll_claims WHERE log_id=l.id),
             (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id=l.id),
             (SELECT COUNT(*) FROM mc_cascade_s1_cost_receipts WHERE log_id=l.id)
             FROM logs l JOIN api_tokens t ON t.id=l.token_id WHERE l.id=$1",
        ).bind(log.id).fetch_one(pool)
    };
    sqlx::query("ALTER TABLE users ADD CONSTRAINT reject_saved_success_settlement CHECK (id NOT IN ('saved-success','saved-skip-s2') OR gift_balance=0) NOT VALID")
        .execute(pool).await.unwrap();
    assert!(Box::pin(super::sync_single_task(state, log.id, false)).await.is_err());
    let handoff = i64::from(skip_s2);
    assert_eq!(read().await.unwrap(), (0, 3.0, 3.0, 1 - handoff, 0, handoff));
    sqlx::query("ALTER TABLE users DROP CONSTRAINT reject_saved_success_settlement").execute(pool).await.unwrap();
    assert!(Box::pin(super::sync_single_task(state, log.id, false)).await.is_ok());
    let cost = if skip_s2 { 0.000090 } else { 0.000045 };
    assert_eq!(read().await.unwrap(), (1, cost, cost, 0, 1, handoff));
    assert_eq!(Box::pin(super::sync_single_task(state, log.id, false)).await.unwrap(), "已完成");
    assert_eq!(read().await.unwrap(), (1, cost, cost, 0, 1, handoff));
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_saved_failure_without_route(
    pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, log: &TaskRelayLogRow,
) {
    let cancel = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO mc_volc_cancel_claims (log_id,claim_token) VALUES ($1,$2)")
        .bind(log.id).bind(cancel).execute(pool).await.unwrap();
    let failure = serde_json::json!({"id":log.task_id,"status":"failed","usage":{"total_tokens":0},"error":{"message":"provider rejected task"}}).to_string();
    super::poll_evidence::reconcile_cancel_terminal(state, log, cancel, &log.task_id, "https://original.invalid/task", failure).await.unwrap();
    assert!(super::poll_evidence::recover_failed_poll(state, log, 0, Some(uuid::Uuid::new_v4())).await.unwrap().is_none());
    assert!(super::poll_evidence::recover_failed_poll(state, log, 1, None).await.unwrap().is_none());
    let read = || {
        sqlx::query_as::<_, (f64, f64, f64, i64, i64)>("SELECT u.balance,u.gift_balance,l.cost,l.is_completed,(SELECT COUNT(*) FROM mc_task_poll_claims WHERE log_id=l.id) FROM logs l JOIN users u ON u.id=l.user_id WHERE l.id=$1")
            .bind(log.id).fetch_one(pool)
    };
    assert_eq!(read().await.unwrap(), (8.0, 0.0, 3.0, 0, 1));
    let competing = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO mc_volc_cancel_claims (log_id,claim_token) VALUES ($1,$2)")
        .bind(log.id).bind(competing).execute(pool).await.unwrap();
    assert!(Box::pin(super::sync_single_task(state, log.id, false)).await.is_err());
    assert_eq!(read().await.unwrap(), (8.0, 0.0, 3.0, 0, 1));
    sqlx::query("DELETE FROM mc_volc_cancel_claims WHERE log_id=$1").bind(log.id).execute(pool).await.unwrap();
    sqlx::query("ALTER TABLE users ADD CONSTRAINT reject_saved_failure_refund CHECK (id<>'saved-failure' OR gift_balance=0) NOT VALID")
        .execute(pool).await.unwrap();
    assert!(Box::pin(super::sync_single_task(state, log.id, false)).await.is_err());
    assert_eq!(read().await.unwrap(), (8.0, 0.0, 3.0, 0, 1));
    sqlx::query("ALTER TABLE users DROP CONSTRAINT reject_saved_failure_refund").execute(pool).await.unwrap();
    sqlx::query("DELETE FROM channels WHERE id=$1").bind(log.channel_id).execute(pool).await.unwrap();
    crate::relay::router::invalidate_channel_cache();
    assert_eq!(Box::pin(super::sync_single_task(state, log.id, false)).await.unwrap(), "失败已退费");
    assert_eq!(Box::pin(super::sync_single_task(state, log.id, false)).await.unwrap(), "已完成");
    assert_eq!(read().await.unwrap(), (10.0, 1.0, 0.0, 1, 0));
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_unknown_cancel_terminal_handoff(
    pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, log: &TaskRelayLogRow,
    before: &(f64, f64, f64, f64, i64, i64, f64, i64),
) {
    let claim: uuid::Uuid = sqlx::query_scalar("SELECT claim_token FROM mc_volc_cancel_claims WHERE log_id=$1")
        .bind(log.id).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO mc_volc_cancel_attempt_results (log_id,claim_token,outcome,evidence) VALUES ($1,$2,'unknown','injected_transport_unknown')")
        .bind(log.id).bind(claim).execute(pool).await.unwrap();
    let body = serde_json::json!({"id":log.task_id,"status":"succeeded","usage":{"prompt_tokens":10,"completion_tokens":2}}).to_string();
    // A transaction failure after result insertion must retain the original
    // cancel claim and roll back all poll evidence, leaving money untouched.
    sqlx::raw_sql("CREATE FUNCTION reject_cancel_handoff() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected handoff failure'; END $$; CREATE TRIGGER reject_cancel_handoff BEFORE DELETE ON mc_volc_cancel_claims FOR EACH ROW EXECUTE FUNCTION reject_cancel_handoff()")
        .execute(pool).await.unwrap();
    assert!(super::poll_evidence::reconcile_cancel_terminal(state, log, claim, &log.task_id, "https://original.invalid/task", body.clone()).await.is_err());
    let rolled: (i64,i64,i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM mc_volc_cancel_claims WHERE log_id=$1), (SELECT COUNT(*) FROM mc_task_poll_claims WHERE log_id=$1), (SELECT COUNT(*) FROM mc_task_poll_results r JOIN mc_task_poll_attempts a USING(attempt_id) WHERE a.log_id=$1)")
        .bind(log.id).fetch_one(pool).await.unwrap();
    assert_eq!(rolled, (1,0,0));
    sqlx::raw_sql("DROP TRIGGER reject_cancel_handoff ON mc_volc_cancel_claims; DROP FUNCTION reject_cancel_handoff()")
        .execute(pool).await.unwrap();
    assert!(super::poll_evidence::reconcile_cancel_terminal(state, log, claim, "other-task", "https://original.invalid/task", body.clone()).await.is_err());
    super::poll_evidence::reconcile_cancel_terminal(state, log, claim, &log.task_id, "https://original.invalid/task", body.clone()).await.unwrap();
    let transferred: (i64,i64,String) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM mc_volc_cancel_claims WHERE log_id=$1), (SELECT COUNT(*) FROM mc_task_poll_claims WHERE log_id=$1), (SELECT outcome FROM mc_volc_cancel_attempt_results WHERE claim_token=$2)")
        .bind(log.id).bind(claim).fetch_one(pool).await.unwrap();
    assert_eq!(transferred, (0,1,"unknown".into()));
    let (_, recovered) = super::poll_evidence::recover_result(state, log).await.unwrap().unwrap();
    assert_eq!(recovered.body, body);
    assert_eq!(recovered.task_status, "succeeded");
    let after: (f64,f64,f64,f64,i64,i64,f64,i64) = sqlx::query_as("SELECT u.balance,u.gift_balance,l.cost,l.pre_deduct_gift,l.status_code,l.is_completed,t.quota_used,(SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id=l.id) FROM logs l JOIN users u ON u.id=l.user_id JOIN api_tokens t ON t.id=l.token_id WHERE l.id=$1")
        .bind(log.id).fetch_one(pool).await.unwrap();
    assert_eq!(&after, before);
    // Saved success must outrank a later explicit failure, even after its poll
    // claim has been consumed or detached. No terminal GET may erase it.
    sqlx::query("DELETE FROM mc_task_poll_claims WHERE log_id=$1").bind(log.id).execute(pool).await.unwrap();
    let later = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO mc_volc_cancel_claims (log_id,claim_token) VALUES ($1,$2)").bind(log.id).bind(later).execute(pool).await.unwrap();
    let failed = serde_json::json!({"id":log.task_id,"status":"failed","usage":{"total_tokens":0},"error":{"message":"late failure"}}).to_string();
    assert!(super::poll_evidence::reconcile_cancel_terminal(state, log, later, &log.task_id, "https://original.invalid/task", failed).await.is_err());
    let retained: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_volc_cancel_claims WHERE log_id=$1 AND claim_token=$2")
        .bind(log.id).bind(later).fetch_one(pool).await.unwrap();
    assert_eq!(retained,1);
}

#[cfg(feature = "commercial_plugins")]
async fn run_reservation_acceptance_then_settlement(archived: bool, media_only: bool, reset_generation: Option<(bool, bool, bool)>) {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    let migration_pool = pool.clone();
    tokio::spawn(async move { Box::pin(crate::db::migrations::run_pg(&migration_pool)).await }).await.unwrap().unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let second: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO settings (key, value) VALUES ('site_settings', '{\"default_timezone\":\"UTC\"}') ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value").execute(&pool).await.unwrap();
    crate::relay::relay_settings::put_cached_site_timezone("UTC");
    let config_id: i64 = sqlx::query_scalar("INSERT INTO channel_configs (name, provider_type, base_url, api_key) VALUES ('quota-config', 'test', 'https://example.test', '') RETURNING id").fetch_one(&pool).await.unwrap();
    let channel_id: i64 = sqlx::query_scalar("INSERT INTO channels (name, provider_type, base_url, api_key, preset_id) VALUES ('quota-channel', 'test', 'https://example.test', '', $1) RETURNING id").bind(config_id).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": channel_id, "preset_id": config_id, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let (gift, held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(first), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((gift, held), (1.0, 3.0));
    let bill = |id, held, gift| crate::relay::proxy::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(id), usage: Default::default(), cost: held, pre_deducted: held, pre_deduct_gift: gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"task-accept"}"#.into()), upstream_req: None,
        detail: Some("任务冻结".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    let (a, b) = tokio::join!(Box::pin(crate::relay::proxy::record_and_bill_inner(bill(first, held, gift))), Box::pin(crate::relay::proxy::record_and_bill_inner(bill(first, held, gift))));
    assert_ne!(a, b);
    let accepted: (i64, i64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1), (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(accepted, (200, 0, 3.0, 3.0, 0, 1));
    let wallet: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(wallet, (8.0, 0.0));
    if let Some((reset_channel, reset_config, reset_token)) = reset_generation {
        if reset_channel { let _ = crate::api::channels::reset_quota(axum::extract::State(state.clone()), axum::extract::Path(channel_id)).await.unwrap(); }
        if reset_config { let _ = crate::api::channel_configs::reset_quota(axum::extract::State(state.clone()), axum::extract::Path(config_id)).await.unwrap(); }
        if reset_token {
            let claims = crate::auth::Claims { sub: "reserve-user".into(), username: "reserve_user".into(), role: "user".into(), exp: 0, iat: 0, imp_by: None, team_view_team_id: None, team_view_by: None, admin_entry_hash: None };
            let _ = crate::api::tokens::reset_token_usage(axum::extract::State(state.clone()), axum::Extension(claims), axum::http::HeaderMap::new(), axum::extract::Path(token), axum::extract::Query(crate::api::tokens::ResetTokenUsageRequest { target: Some("total".into()), totp_code: None }), None).await.unwrap();
        }
        sqlx::query("UPDATE api_tokens SET quota_limit = -1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        let (new_gift, new_held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(second), false, false, merchant, Some(&model))).await.unwrap();
        assert_eq!((new_gift, new_held), (0.0, 3.0));
        let mut new_bill = bill(second, new_held, new_gift);
        new_bill.response = Some(r#"{"id":"task-after-reset"}"#.into());
        assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(new_bill)).await);
        let usage = || sqlx::query_as::<_, (f64, f64, f64, f64, f64, f64, f64, f64)>("SELECT c.quota_used, c.daily_quota_used, c.weekly_quota_used, c.monthly_quota_used, p.quota_used, p.daily_quota_used, p.weekly_quota_used, p.monthly_quota_used FROM channels c JOIN channel_configs p ON p.id = c.preset_id WHERE c.id = $1").bind(channel_id).fetch_one(&pool);
        let new_usage = usage().await.unwrap();
        assert_eq!(new_usage.0, if reset_channel { 3.0 } else { 6.0 });
        assert_eq!(new_usage.4, if reset_config { 3.0 } else { 6.0 });
        let token_usage: f64 = sqlx::query_scalar("SELECT quota_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(token_usage, if reset_token { 3.0 } else { 6.0 });
        let meta = SettleFailureMeta { team_id: 0, cost: held, pre_deduct_gift: gift, user_id: "reserve-user", token_id: Some(token), channel_id: Some(channel_id), channel_config_id: Some(config_id), task_identity: None };
        assert!(Box::pin(super::settle::execute_refund_tx(&state, first, &meta, "失败已退费", 400, None)).await);
        assert!(!Box::pin(super::settle::execute_refund_tx(&state, first, &meta, "失败已退费", 400, None)).await);
        let wallet: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(wallet, (7.0, 1.0));
        let second_state: (i64, i64, f64) = sqlx::query_as("SELECT status_code, is_completed, cost FROM logs WHERE id = $1").bind(second).fetch_one(&pool).await.unwrap();
        assert_eq!(second_state, (200, 0, 3.0));
        let after = usage().await.unwrap();
        assert_eq!(after.0, 3.0);
        assert_eq!(after.4, 3.0);
        if reset_channel { assert_eq!((after.1, after.2, after.3), (new_usage.1, new_usage.2, new_usage.3)); }
        if reset_config { assert_eq!((after.5, after.6, after.7), (new_usage.5, new_usage.6, new_usage.7)); }
        if reset_token {
            let after_token: f64 = sqlx::query_scalar("SELECT quota_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
            assert_eq!(after_token, token_usage);
        }
        return;
    }
    sqlx::query("UPDATE api_tokens SET quota_limit = -1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let (legacy_gift, legacy_held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(second), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((legacy_gift, legacy_held), (0.0, 3.0));
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 0 WHERE id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION test_reject_snapshot() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected snapshot failure'; END $$; CREATE TRIGGER test_reject_snapshot BEFORE INSERT ON mc_task_quota_period_snapshots FOR EACH ROW EXECUTE FUNCTION test_reject_snapshot()").execute(&pool).await.unwrap();
    assert!(!Box::pin(crate::relay::proxy::record_and_bill_inner(bill(second, legacy_held, legacy_gift))).await);
    let rolled_back: (i64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(rolled_back, (0, 3.0, 3.0, 0));
    sqlx::raw_sql("DROP TRIGGER test_reject_snapshot ON mc_task_quota_period_snapshots; DROP FUNCTION test_reject_snapshot()").execute(&pool).await.unwrap();
    assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(bill(second, legacy_held, legacy_gift))).await);
    let legacy_accepted: (i64, i64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(legacy_accepted, (200, 0, 6.0, 1));
    let raw_features: String = sqlx::query_scalar("SELECT billing_features FROM logs WHERE id = $1").bind(first).fetch_one(&pool).await.unwrap();
    let feature_json: serde_json::Value = serde_json::from_str(&raw_features).unwrap();
    let snapshot = crate::relay::proxy::frozen_merchant_snapshot(&feature_json, merchant).unwrap().unwrap();
    let price = crate::relay::usage_extractor::MerchantSettlementPrice { charge: 1.5, base_cost: 1.0, rule_snapshot: feature_json.get("locked_merchant_rule").cloned() };
    let mut log = TaskRelayLogRow { upstream_url: String::new(), created_at: None, hosting_mode: String::new(), hosting_account_id: None, hosting_provider_uid: String::new(), hosting_locked_discount: None, #[cfg(feature = "commercial_plugins")] poll_evidence: None, team_id: 0,
        id: first, merchant_id: merchant, channel_id, model: "reserve-model".into(), response_content: String::new(), request_content: String::new(), category: "视频".into(), plugin_tag: String::new(), upstream_req_content: String::new(), post_response: String::new(), is_completed: 0, status_code: 200, channel_config_id: Some(config_id), task_id: "task-accept".into(), user_id: "reserve-user".into(), billing_features: raw_features.clone(), cost: 3.0, pre_deduct_gift: 1.0, token_id: Some(token), billing_detail: Some("任务冻结".into()), error_message: None, forward_eid: String::new(), endpoint: "/v1/videos".into(), model_mid: "rsv001".into(),
    };
    log.post_response = r#"{"stage2":{"id":"media-task"}}"#.into();
    log.response_content = r#"{"usage":{"prompt_tokens":1}}"#.into();
    let binding = crate::relay::cascade::merchant_s2_binding(&log.post_response, &log.response_content, "media-task").unwrap();
    log.plugin_tag = serde_json::json!({"cascade":{"s2_ready":{"s1":&log.response_content,"s2":r#"{"result":{"video_url":"https://example.invalid/video"}}"#,"binding":binding}}}).to_string();
    sqlx::query("UPDATE logs SET plugin_tag = $2, post_response = $3, response_content = $4, task_id = 'task-accept' WHERE id = $1").bind(first).bind(&log.plugin_tag).bind(&log.post_response).bind(&log.response_content).execute(&pool).await.unwrap();
    // A successful-looking response without stage cost evidence must not settle or refund,
    // including when the same notification is delivered repeatedly.
    let missing_cost_before: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    let missing_cost_meta = SettleFailureMeta { team_id: 0, cost: 3.0, pre_deduct_gift: 1.0, user_id: "reserve-user", token_id: Some(token), channel_id: Some(channel_id), channel_config_id: Some(config_id), task_identity: None };
    for stage in [1, 2, 1, 2] {
        assert!(!super::settle::settle_success(&state, &log, &log.response_content, &serde_json::json!({"usage":{"prompt_tokens":1}}), "", &channel, stage, Some(&model), &std::collections::HashMap::new(), None).await);
        assert!(!super::settle::execute_refund_tx(&state, first, &missing_cost_meta, "失败已退费", 400, None).await);
    }
    let missing_cost_after: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(missing_cost_after, missing_cost_before);
    let missing_consumptions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_media_cost_consumptions WHERE log_id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(missing_consumptions, 0);
    let tool: i64 = sqlx::query_scalar("INSERT INTO plugin_volcengine_enhance_logs (task_id, relay_log_id, source_type, status) VALUES ('media-task', $1, 'crop', 'succeeded') RETURNING id").bind(first).fetch_one(&pool).await.unwrap();
    let outcome = || super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 1, completion_tokens: 1, cost: 1.5, pre_deduction: 3.0, pre_deduct_gift: 1.0, detail: "结算成功", billing_features: Some(&raw_features), response_content: "{}", merchant_snapshot: Some(&snapshot), merchant_price: Some(&price), require_media_cost: true, s1_digest: None };
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &log, outcome())).await);
    sqlx::query("INSERT INTO mc_media_cost_observations (log_id, merchant_id, provider, tool_log_id, task_id, source_type, version, cost_micro, evidence, actor, request_key) VALUES ($1,$2,'volc',$3,'media-task','crop',1,1000001,'test','admin','over-budget')").bind(first).bind(merchant).bind(tool).execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &log, outcome())).await);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_media_cost_consumptions WHERE log_id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 0);
    sqlx::query("INSERT INTO mc_media_cost_observations (log_id, merchant_id, provider, tool_log_id, task_id, source_type, version, cost_micro, evidence, actor, request_key) VALUES ($1,$2,'volc',$3,'media-task','crop',2,500000,'test','admin','valid-cost')").bind(first).bind(merchant).bind(tool).execute(&pool).await.unwrap();
    let gate_before: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    let unobserved_meta = SettleFailureMeta { team_id: 0, cost: 3.0, pre_deduct_gift: 1.0, user_id: "reserve-user", token_id: Some(token), channel_id: Some(channel_id), channel_config_id: Some(config_id), task_identity: None };
    assert!(!super::settle::execute_refund_tx(&state, first, &unobserved_meta, "失败已退费", 400, None).await);
    assert!(!super::settle::settle_success(&state, &log, "{}", &serde_json::json!({}), "", &channel, 1, Some(&model), &std::collections::HashMap::new(), None).await);
    assert!(!super::settle::settle_success(&state, &log, "{}", &serde_json::json!({}), "", &channel, 2, Some(&model), &std::collections::HashMap::new(), None).await);
    let gate_after: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(gate_after, gate_before);
    let gate_consumptions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_media_cost_consumptions WHERE log_id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(gate_consumptions, 0);
    let mut writer = pool.begin().await.unwrap();
    let mut observed_tag: serde_json::Value = serde_json::from_str(&log.plugin_tag).unwrap();
    observed_tag["cascade"]["mc_s1_observed"] = serde_json::json!(true);
    sqlx::query("UPDATE logs SET plugin_tag = $2 WHERE id = $1").bind(first).bind(observed_tag.to_string()).execute(&mut *writer).await.unwrap();
    let mut lifecycle = pool.begin().await.unwrap();
    crate::api::users::lock_user_lifecycle(&mut lifecycle, "reserve-user", false).await.unwrap();
    let race_state = state.clone();
    let mut refund = tokio::spawn(async move {
        let meta = SettleFailureMeta { team_id: 0, cost: 3.0, pre_deduct_gift: 1.0, user_id: "reserve-user", token_id: Some(token), channel_id: Some(channel_id), channel_config_id: Some(config_id), task_identity: None };
        super::settle::execute_refund_tx(&race_state, first, &meta, "失败已退费", 400, None).await
    });
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared%merchant_user_lifecycle%')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
    lifecycle.commit().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
    writer.commit().await.unwrap();
    assert!(!(&mut refund).await.unwrap());
    let blocked_refund: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(blocked_refund, gate_before);
    let cancel_meta = SettleFailureMeta { team_id: 0, cost: 3.0, pre_deduct_gift: 1.0, user_id: "reserve-user", token_id: Some(token), channel_id: Some(channel_id), channel_config_id: Some(config_id), task_identity: None };
    assert!(!super::settle::execute_refund_tx(&state, first, &cancel_meta, "取消退款", 499, None).await);
    sqlx::query("UPDATE logs SET status_code = 0 WHERE id = $1").bind(first).execute(&pool).await.unwrap();
    assert!(!crate::relay::proxy::close_pending_and_refund(&state, first, 500, "failure", "退款").await);
    let pending_preserved: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(pending_preserved, gate_before);
    sqlx::query("UPDATE logs SET status_code = 200 WHERE id = $1").bind(first).execute(&pool).await.unwrap();
    sqlx::query("UPDATE logs SET plugin_tag = $2 WHERE id = $1").bind(first).bind(&log.plugin_tag).execute(&pool).await.unwrap();
    sqlx::query("UPDATE logs SET post_response = 'changed-stage2' WHERE id = $1").bind(first).execute(&pool).await.unwrap();
    let stale_before: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &log, outcome())).await);
    let stale_after: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(stale_after, stale_before);
    let stale_consumptions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_media_cost_consumptions WHERE log_id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(stale_consumptions, 0);
    sqlx::query("UPDATE logs SET post_response = $2 WHERE id = $1").bind(first).bind(&log.post_response).execute(&pool).await.unwrap();
    let mut changed_source = log.clone();
    changed_source.response_content = r#"{"usage":{"prompt_tokens":2}}"#.into();
    sqlx::query("UPDATE logs SET response_content = $2 WHERE id = $1").bind(first).bind(&changed_source.response_content).execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &changed_source, outcome())).await);
    let source_rejected: (i64, f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT COUNT(*) FROM mc_media_cost_consumptions WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(source_rejected, (stale_before.0, stale_before.1, stale_before.2, stale_before.3, stale_before.4, stale_before.5, 0));
    sqlx::query("UPDATE logs SET response_content = $2 WHERE id = $1").bind(first).bind(&log.response_content).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION test_reject_profit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected profit failure'; END $$; CREATE TRIGGER test_reject_profit BEFORE INSERT ON mc_profit_events FOR EACH ROW EXECUTE FUNCTION test_reject_profit()").execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &log, outcome())).await);
    let preserved: (i64, f64, f64, f64, f64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved, (0, 3.0, 6.0, 5.0, 0.0));
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_media_cost_consumptions WHERE log_id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 0);
    sqlx::raw_sql("DROP TRIGGER test_reject_profit ON mc_profit_events; DROP FUNCTION test_reject_profit()").execute(&pool).await.unwrap();
    let site_timezone = crate::api::plugins::merchant_center::pricing::read_pricing_timezone(&mut pool.acquire().await.unwrap()).await.unwrap();
    crate::relay::relay_settings::put_cached_site_timezone(if site_timezone == "America/New_York" { "UTC" } else { "America/New_York" });
    crate::relay::relay_settings::put_cached_user_timedisplay("reserve-user", Some("America/New_York"));
    let (a, b) = tokio::join!(Box::pin(super::settle::execute_settlement_tx(&state, &log, outcome())), Box::pin(super::settle::execute_settlement_tx(&state, &log, outcome())));
    assert_ne!(a, b);
    crate::relay::relay_settings::put_cached_site_timezone(&site_timezone);
    crate::relay::relay_settings::put_cached_user_timedisplay("reserve-user", Some("UTC"));
    let settled: (i64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(settled, (1, 1.5, 4.5, 6.0, 0.5, 1));
    let consumed: (i64, i64) = sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(cost_micro), 0)::bigint FROM mc_media_cost_consumptions WHERE log_id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(consumed, (1, 500000));
    assert!(sqlx::query("DELETE FROM mc_media_cost_consumptions WHERE log_id = $1").bind(first).execute(&pool).await.is_err());
    if media_only { return; }
    log.plugin_tag = "{}".into();
    sqlx::query("UPDATE logs SET plugin_tag = $2 WHERE id = $1").bind(first).bind(&log.plugin_tag).execute(&pool).await.unwrap();
    Box::pin(exercise_async_final_quota(pool.clone(), state.clone(), first, second, token, channel_id, config_id, merchant, log.clone(), archived)).await;
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_async_final_quota(pool: sqlx::PgPool, state: std::sync::Arc<crate::AppState>, first: i64, second: i64, token: i64, channel_id: i64, config_id: i64, merchant: i64, log: TaskRelayLogRow, archived: bool) {
    let reduced_evidence: (f64, f64) = sqlx::query_as("SELECT original_amount, supplemental_amount FROM mc_async_final_quota_evidence WHERE log_id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(reduced_evidence, (1.5, 0.0));
    // Existing current-period usage belongs to other calls; the three targets crossed different boundaries.
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_day = '1900-01-01', channel_day = '1900-01-01', channel_week = '1900-W01', config_day = '1900-01-01', config_week = '1900-W01', config_month = '1900-01' WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE api_tokens SET quota_used = quota_used + 2, daily_quota_used = 2, weekly_quota_used = weekly_quota_used + 2, monthly_quota_used = monthly_quota_used + 2 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    sqlx::query("UPDATE channels SET quota_used = quota_used + 2, daily_quota_used = 2, weekly_quota_used = 2, monthly_quota_used = monthly_quota_used + 2 WHERE id = $1").bind(channel_id).execute(&pool).await.unwrap();
    sqlx::query("UPDATE channel_configs SET quota_used = quota_used + 2, daily_quota_used = 2, weekly_quota_used = 2, monthly_quota_used = 2 WHERE id = $1").bind(config_id).execute(&pool).await.unwrap();
    let second_features: String = sqlx::query_scalar("SELECT billing_features FROM logs WHERE id = $1").bind(second).fetch_one(&pool).await.unwrap();
    let second_json: serde_json::Value = serde_json::from_str(&second_features).unwrap();
    let second_snapshot = crate::relay::proxy::frozen_merchant_snapshot(&second_json, merchant).unwrap().unwrap();
    let second_price = crate::relay::usage_extractor::MerchantSettlementPrice { charge: 4.5, base_cost: 3.0, rule_snapshot: second_json.get("locked_merchant_rule").cloned() };
    let second_log = TaskRelayLogRow { id: second, billing_features: second_features.clone(), pre_deduct_gift: 0.0, ..log.clone() };
    let second_outcome = || super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 1, completion_tokens: 1, cost: 4.5, pre_deduction: 3.0, pre_deduct_gift: 0.0, detail: "结算成功", billing_features: Some(&second_features), response_content: "{}", merchant_snapshot: Some(&second_snapshot), merchant_price: Some(&second_price), require_media_cost: false, s1_digest: None };
    let original: (i64, i64) = sqlx::query_as("SELECT site_timezone_revision, config_reset_hour FROM mc_task_quota_period_snapshots WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET site_timezone_revision = $2 WHERE log_id = $1").bind(second).bind(original.0 + 1).execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &second_log, second_outcome())).await);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET site_timezone_revision = $2, config_reset_hour = $3 WHERE log_id = $1").bind(second).bind(original.0).bind(original.1 + 1).execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &second_log, second_outcome())).await);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET config_reset_hour = $2 WHERE log_id = $1").bind(second).bind(original.1).execute(&pool).await.unwrap();
    let protected: (i64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(protected, (0, 3.0, 6.5, 6.0, 0));
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET settlement_origin = 'sync' WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &second_log, second_outcome())).await);
    let missing_evidence: (i64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT COUNT(*) FROM mc_async_final_quota_evidence WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(missing_evidence, (0, 3.0, 6.5, 6.0, 0, 0));
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET settlement_origin = 'async' WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION test_reject_final_quota_evidence() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected evidence failure'; END $$; CREATE TRIGGER test_reject_final_quota_evidence BEFORE INSERT ON mc_async_final_quota_evidence FOR EACH ROW EXECUTE FUNCTION test_reject_final_quota_evidence()").execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &second_log, second_outcome())).await);
    let evidence_rollback: (i64, f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.is_completed, l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT COUNT(*) FROM mc_async_final_quota_evidence WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(evidence_rollback, (0, 3.0, 6.5, 6.0, 0.5, 0, 0));
    sqlx::raw_sql("DROP TRIGGER test_reject_final_quota_evidence ON mc_async_final_quota_evidence; DROP FUNCTION test_reject_final_quota_evidence()").execute(&pool).await.unwrap();
    assert!(Box::pin(super::settle::execute_settlement_tx(&state, &second_log, second_outcome())).await);
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &second_log, second_outcome())).await);
    let supplemented: (f64, f64, f64, f64, f64, f64, String) = sqlx::query_as("SELECT l.cost, l.pre_deduct_gift, t.quota_used, t.daily_quota_used, u.balance, u.gift_balance, s.settlement_origin FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id JOIN mc_task_quota_period_snapshots s ON s.log_id = l.id WHERE l.id = $1")
        .bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(supplemented, (4.5, 0.5, 8.0, 3.5, 5.0, 0.0, "async".to_string()));
    let supplemental_quotas: (f64, f64, f64, f64) = sqlx::query_as("SELECT c.quota_used, c.daily_quota_used, p.quota_used, p.daily_quota_used FROM channels c JOIN channel_configs p ON p.id = $2 WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
    assert_eq!(supplemental_quotas, (8.0, 3.5, 8.0, 3.5));
    let other_periods: (f64, f64, f64, f64, f64, f64) = sqlx::query_as("SELECT t.weekly_quota_used, t.monthly_quota_used, c.weekly_quota_used, c.monthly_quota_used, p.weekly_quota_used, p.monthly_quota_used FROM api_tokens t JOIN channels c ON c.id = $2 JOIN channel_configs p ON p.id = $3 WHERE t.id = $1").bind(token).bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
    assert_eq!(other_periods, (8.0, 8.0, 3.5, 8.0, 3.5, 3.5));
    let evidence: (f64, f64, bool) = sqlx::query_as("SELECT e.original_amount, e.supplemental_amount, e.token_day = t.last_reset_day FROM mc_async_final_quota_evidence e JOIN api_tokens t ON t.id = e.token_id WHERE e.log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(evidence, (3.0, 1.5, true));
    Box::pin(exercise_async_manual_refund(pool.clone(), state.clone(), first, second, token, channel_id, config_id, merchant, second_log, second_features, second_snapshot, second_price, supplemental_quotas, archived)).await;
    if !archived {
        let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE mid = 'rsv001'").fetch_one(&pool).await.unwrap();
        let channel: crate::models::Channel = sqlx::query_as("SELECT * FROM channels WHERE id = $1").bind(channel_id).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, gift_balance, timezone) VALUES ('race-user', '905003', 'race_user', 'race@reserve.test', 'unused', $1, 10, 1, 'UTC')").bind(merchant).execute(&pool).await.unwrap();
        let race_token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('race-user', 'race-token', -1) RETURNING id").fetch_one(&pool).await.unwrap();
        let race_token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(race_token).fetch_one(&pool).await.unwrap();
        let race_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('race-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(race_token).fetch_one(&pool).await.unwrap();
        let (race_gift, race_held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "race-user", "reserve-model", 2.0, Some(race_id), false, false, merchant, Some(&model))).await.unwrap();
        let accepted = crate::relay::proxy::BillRecord {
            db_rule: None,
            ctx: crate::relay::ha::HaBillCtx::new(&state, &race_token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
            channel: &channel, log_id: Some(race_id), usage: Default::default(), cost: race_held, pre_deducted: race_held, pre_deduct_gift: race_gift,
            latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"race-task"}"#.into()), upstream_req: None,
            detail: Some("任务冻结".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
        };
        assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(accepted)).await);
        let stale: TaskRelayLogRow = sqlx::query_as(&format_task_relay_sql(&state, "id = ?")).bind(race_id).fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET task_id = 'changed-task' WHERE id = $1").bind(race_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_failure(&state, race_id, "mock failure", 400, 0, Some(stale.to_failure_meta()))).await);
        let held: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(race_id).fetch_one(&pool).await.unwrap();
        assert_eq!(held, (8.0, 0.0, 3.0, 0));
        sqlx::query("UPDATE logs SET task_id = $1 WHERE id = $2").bind(&stale.task_id).bind(race_id).execute(&pool).await.unwrap();
        assert!(Box::pin(super::settle::settle_failure(&state, race_id, "mock failure", 400, 0, Some(stale.to_failure_meta()))).await);
        let response = serde_json::json!({"status":"succeeded", "usage":{"prompt_tokens":1000000,"completion_tokens":1000000}});
        let body = response.to_string();
        let multipliers = std::collections::HashMap::new();
        let mut wrong_task = stale.clone(); wrong_task.task_id = "other-task".into();
        assert!(!Box::pin(super::settle::settle_success(&state, &wrong_task, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        sqlx::query("UPDATE logs SET status_code = 499 WHERE id = $1").bind(race_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_success(&state, &stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        sqlx::query("UPDATE logs SET status_code = 400 WHERE id = $1").bind(race_id).execute(&pool).await.unwrap();
        assert!(Box::pin(super::settle::settle_success(&state, &stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        assert!(!Box::pin(super::settle::settle_success(&state, &stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        let after: (f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1")
            .bind(race_id).fetch_one(&pool).await.unwrap();
        assert_eq!(after, (8.0, 0.0, 3.0, 3.0, 1));
        sqlx::query("UPDATE users SET gift_balance = 1 WHERE id = 'race-user'").execute(&pool).await.unwrap();
        let zero_quota_before: (f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used FROM channels c JOIN channel_configs p ON p.id = $2 WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
        let zero_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('race-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(race_token).fetch_one(&pool).await.unwrap();
        let (zero_gift, zero_held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "race-user", "reserve-model", 0.0, Some(zero_id), false, false, merchant, Some(&model))).await.unwrap();
        let accepted = crate::relay::proxy::BillRecord {
            db_rule: None,
            ctx: crate::relay::ha::HaBillCtx::new(&state, &race_token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
            channel: &channel, log_id: Some(zero_id), usage: Default::default(), cost: zero_held, pre_deducted: zero_held, pre_deduct_gift: zero_gift,
            latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"zero-task"}"#.into()), upstream_req: None,
            detail: Some("任务冻结".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
        };
        assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(accepted)).await);
        sqlx::query("UPDATE logs SET channel_config_id = $2 WHERE id = $1").bind(zero_id).bind(config_id).execute(&pool).await.unwrap();
        let zero_stale: TaskRelayLogRow = sqlx::query_as(&format_task_relay_sql(&state, "id = ?")).bind(zero_id).fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET task_id = 'changed-task' WHERE id = $1").bind(zero_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_failure(&state, zero_id, "mock failure", 400, 0, Some(zero_stale.to_failure_meta()))).await);
        let pending: (i64, i64) = sqlx::query_as("SELECT status_code, is_completed FROM logs WHERE id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert_eq!(pending, (200, 0));
        sqlx::query("UPDATE logs SET task_id = $1, model = 'changed-model' WHERE id = $2").bind(&zero_stale.task_id).bind(zero_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_failure(&state, zero_id, "mock failure", 400, 0, Some(zero_stale.to_failure_meta()))).await);
        sqlx::query("UPDATE logs SET model = $1, model_mid = 'changed-mid' WHERE id = $2").bind(&zero_stale.model).bind(zero_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_failure(&state, zero_id, "mock failure", 400, 0, Some(zero_stale.to_failure_meta()))).await);
        sqlx::query("UPDATE logs SET model_mid = $1 WHERE id = $2").bind(&zero_stale.model_mid).bind(zero_id).execute(&pool).await.unwrap();
        assert!(Box::pin(super::settle::settle_failure(&state, zero_id, "mock failure", 400, 0, Some(zero_stale.to_failure_meta()))).await);
        sqlx::query("UPDATE logs SET task_id = 'changed-task' WHERE id = $1").bind(zero_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_success(&state, &zero_stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        sqlx::query("UPDATE logs SET task_id = $1 WHERE id = $2").bind(&zero_stale.task_id).bind(zero_id).execute(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET model = 'changed-model' WHERE id = $1").bind(zero_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_success(&state, &zero_stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        sqlx::query("UPDATE logs SET model = $1, model_mid = 'changed-mid' WHERE id = $2").bind(&zero_stale.model).bind(zero_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_success(&state, &zero_stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        sqlx::query("UPDATE logs SET model_mid = $1 WHERE id = $2").bind(&zero_stale.model_mid).bind(zero_id).execute(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET billing_features = (billing_features::jsonb || '{\"duration_seconds\": 42}'::jsonb)::text WHERE id = $1").bind(zero_id).execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_success(&state, &zero_stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        let unchanged: (f64, f64, i64) = sqlx::query_as("SELECT l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert_eq!(unchanged, (0.0, 3.0, 0));
        sqlx::query("UPDATE logs SET billing_features = $1 WHERE id = $2").bind(&zero_stale.billing_features).bind(zero_id).execute(&pool).await.unwrap();
        sqlx::raw_sql("CREATE FUNCTION reject_zero_snapshot() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected'; END $$; CREATE TRIGGER reject_zero_snapshot BEFORE INSERT ON mc_task_quota_period_snapshots FOR EACH ROW EXECUTE FUNCTION reject_zero_snapshot()").execute(&pool).await.unwrap();
        assert!(!Box::pin(super::settle::settle_success(&state, &zero_stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
        let snapshot_rollback: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert_eq!(snapshot_rollback, (8.0, 1.0, 0.0, 3.0, 0, 0));
        let snapshot_rollback_quota: (f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used FROM channels c JOIN channel_configs p ON p.id = $2 WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
        assert_eq!(snapshot_rollback_quota, zero_quota_before);
        sqlx::raw_sql("DROP TRIGGER reject_zero_snapshot ON mc_task_quota_period_snapshots; DROP FUNCTION reject_zero_snapshot()").execute(&pool).await.unwrap();
        let mut config_change = pool.begin().await.unwrap();
        sqlx::query("UPDATE channel_configs SET daily_reset_hour = (daily_reset_hour + 1) % 24 WHERE id = $1").bind(config_id).execute(&mut *config_change).await.unwrap();
        let mut settlement = Box::pin(super::settle::settle_success(&state, &zero_stale, &body, &response, "mock", &channel, 0, Some(&model), &multipliers, None));
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut settlement).await.is_err());
        let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT id FROM channel_configs WHERE id = $1 FOR UPDATE%')").fetch_one(&pool).await.unwrap();
        assert!(waiting);
        config_change.commit().await.unwrap();
        assert!(settlement.await);
        let same_reset: bool = sqlx::query_scalar("SELECT s.config_reset_hour = c.daily_reset_hour AND s.config_reset_revision = c.mc_quota_reset_revision AND s.config_day = c.last_reset_day FROM mc_task_quota_period_snapshots s JOIN channel_configs c ON c.id = s.config_id WHERE s.log_id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert!(same_reset);
        let zero_after: (f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1")
            .bind(zero_id).fetch_one(&pool).await.unwrap();
        assert_eq!(zero_after, (6.0, 0.0, 3.0, 6.0, 1));
        let zero_quota_charged: (f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used FROM channels c JOIN channel_configs p ON p.id = $2 WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
        assert_eq!(zero_quota_charged, (zero_quota_before.0 + 3.0, zero_quota_before.1 + 3.0));
        sqlx::query("UPDATE logs SET is_completed = 0, error_message = 'previous' WHERE id = $1").bind(zero_id).execute(&pool).await.unwrap();
        let mut terminal = pool.begin().await.unwrap();
        sqlx::query("UPDATE logs SET is_completed = 1, error_message = NULL WHERE id = $1").bind(zero_id).execute(&mut *terminal).await.unwrap();
        let mut late_error = Box::pin(super::poller::record_poll_failure(&state, zero_id, "late poll error"));
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut late_error).await.is_err());
        terminal.commit().await.unwrap();
        assert_eq!(late_error.await.unwrap(), 0);
        let terminal_error: Option<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert!(terminal_error.is_none());
        let evidence: (f64, f64, String) = sqlx::query_as("SELECT e.original_amount, e.supplemental_amount, s.settlement_origin FROM mc_async_final_quota_evidence e JOIN mc_task_quota_period_snapshots s ON s.log_id = e.log_id WHERE e.log_id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert_eq!(evidence, (0.0, 3.0, "async".into()));
        let app = crate::api::build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}{}/merchant-center/admin/settled-logs/{zero_id}/refund", listener.local_addr().unwrap(), state.config.admin_api_prefix);
        let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let admin = crate::auth::create_token("async-admin", "async_admin", "admin", &state.config.jwt_secret).unwrap();
        let body = serde_json::json!({"request_key":"zero-refund", "reason":"零预扣核对", "expected_user_id":"race-user", "expected_merchant_id":merchant.to_string(), "expected_charge":"3", "expected_gift_paid":"1"});
        sqlx::raw_sql("CREATE FUNCTION reject_zero_refund() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected'; END $$; CREATE TRIGGER reject_zero_refund BEFORE INSERT ON mc_manual_refunds FOR EACH ROW EXECUTE FUNCTION reject_zero_refund()").execute(&pool).await.unwrap();
        assert!(!client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status().is_success());
        let rollback: (f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert_eq!(rollback, (6.0, 0.0, 3.0, 6.0, 1));
        let refund_rollback_quota: (f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used FROM channels c JOIN channel_configs p ON p.id = $2 WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
        assert_eq!(refund_rollback_quota, zero_quota_charged);
        sqlx::raw_sql("DROP TRIGGER reject_zero_refund ON mc_manual_refunds; DROP FUNCTION reject_zero_refund()").execute(&pool).await.unwrap();
        struct RefundChild(std::process::Child);
        impl Drop for RefundChild { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
        let mut barrier = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *barrier).await.unwrap();
        let mut child = RefundChild(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "relay::task::tests::merchant_zero_refund_external_worker"])
            .env("MERCHANT_ZERO_REFUND_LOG", zero_id.to_string()).env("MERCHANT_ZERO_REFUND_MERCHANT", merchant.to_string())
            .env("MERCHANT_ZERO_REFUND_SECRET", &state.config.jwt_secret).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
        let parent_client = client.clone(); let parent_url = url.clone(); let parent_admin = admin.clone(); let parent_body = body.clone();
        let parent = tokio::spawn(async move { parent_client.post(parent_url).bearer_auth(parent_admin).json(&parent_body).send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock(46341290210451)%'").fetch_one(&pool).await.unwrap();
                if waiting >= 2 { break; }
                assert!(child.0.try_wait().unwrap().is_none());
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        barrier.commit().await.unwrap();
        assert_eq!(parent.await.unwrap(), reqwest::StatusCode::OK);
        let child_status = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop { if let Some(status) = child.0.try_wait().unwrap() { break status; } tokio::time::sleep(std::time::Duration::from_millis(20)).await; }
        }).await.unwrap();
        assert!(child_status.success());
        let refunded: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(zero_id).fetch_one(&pool).await.unwrap();
        assert_eq!(refunded, (8.0, 0.0, 3.0, 2, 1));
        let zero_quota_refunded: (f64, f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used, u.gift_balance FROM channels c JOIN channel_configs p ON p.id = $2 JOIN users u ON u.id = 'race-user' WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
        assert_eq!(zero_quota_refunded, (zero_quota_before.0, zero_quota_before.1, 1.0));
        server.abort();
        let pending_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed) VALUES ('race-user', $1, 'rsv001', 200, 0) RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET mc_image_ref_conflict = 1 WHERE id = $1").bind(pending_id).execute(&pool).await.unwrap();
        assert_eq!(super::poller::record_poll_failure(&state, pending_id, "poll failed").await.unwrap(), 1);
        let pending_error: String = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(pending_id).fetch_one(&pool).await.unwrap();
        assert_eq!(pending_error, "poll failed");
        sqlx::query("UPDATE logs SET error_message = '[POLL_FAIL:2:502] newer' WHERE id = $1").bind(pending_id).execute(&pool).await.unwrap();
        super::settle::clear_poll_fail(&state, pending_id, "[POLL_FAIL:1:502] older").await;
        let newer: Option<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(pending_id).fetch_one(&pool).await.unwrap();
        assert_eq!(newer.as_deref(), Some("[POLL_FAIL:2:502] newer"));
        super::settle::clear_poll_fail(&state, pending_id, "[POLL_FAIL:2:502] newer").await;
        let cleared: Option<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(pending_id).fetch_one(&pool).await.unwrap();
        assert!(cleared.is_none());
        let conflict: i64 = sqlx::query_scalar("SELECT mc_image_ref_conflict FROM logs WHERE id = $1").bind(pending_id).fetch_one(&pool).await.unwrap();
        assert_eq!(conflict, 1);
        sqlx::query("UPDATE logs SET is_completed = 1, error_message = '[POLL_FAIL:3:502] terminal' WHERE id = $1").bind(pending_id).execute(&pool).await.unwrap();
        super::settle::clear_poll_fail(&state, pending_id, "[POLL_FAIL:3:502] terminal").await;
        let terminal: Option<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(pending_id).fetch_one(&pool).await.unwrap();
        assert_eq!(terminal.as_deref(), Some("[POLL_FAIL:3:502] terminal"));
    }
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_async_manual_refund(pool: sqlx::PgPool, state: std::sync::Arc<crate::AppState>, first: i64, second: i64, token: i64, channel_id: i64, config_id: i64, merchant: i64, second_log: TaskRelayLogRow, second_features: String, second_snapshot: crate::relay::usage_extractor::LockedMerchantPricing, second_price: crate::relay::usage_extractor::MerchantSettlementPrice, supplemental_quotas: (f64, f64, f64, f64), archived: bool) {
    if archived {
        let columns = "id, user_id, channel_id, token_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, latency_ms, status_code, endpoint, error_message, upstream_url, request_content, response_content, upstream_req_content, is_stream, billing_detail, billing_pid, forward_eid, created_at, log_id, task_id, is_completed, pre_deduct_gift, action_type, channel_config_id, post_response, plugin_tag, is_ha, upstream_request_id, billing_features, has_video, commission_posted, coupon_deduct, pre_deduct_voucher, merchant_id, merchant_base_cost, merchant_profit, model_mid, mc_quota_reservation_version";
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(second).execute(&mut *tx).await.unwrap();
        sqlx::query(&format!("INSERT INTO logs_archive ({columns}, archived_at) SELECT {columns}, now() FROM logs WHERE id = $1")).bind(second).execute(&mut *tx).await.unwrap();
        sqlx::query("DELETE FROM logs WHERE id = $1").bind(second).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }
    let table = if archived { "logs_archive" } else { "logs" };
    sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role) VALUES ('async-admin', '905005', 'async_admin', 'async@reserve.test', 'unused', 'admin')").execute(&pool).await.unwrap();
    let app = crate::api::build_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}{}/merchant-center/admin/settled-logs/{second}/refund", listener.local_addr().unwrap(), state.config.admin_api_prefix);
    let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let admin = crate::auth::create_token("async-admin", "async_admin", "admin", &state.config.jwt_secret).unwrap();
    let body = serde_json::json!({"request_key":"async-refund", "reason":"冻结核对", "expected_user_id":"reserve-user", "expected_merchant_id":merchant.to_string(), "expected_charge":"4.5", "expected_gift_paid":"0.5"});
    let status_url = format!("{}-status", url);
    let ordinary_status = crate::auth::create_token("reserve-user", "reserve_user", "user", &state.config.jwt_secret).unwrap();
    assert_eq!(client.post(&status_url).bearer_auth(&ordinary_status).json(&body).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
    let initial_status: serde_json::Value = client.post(&status_url).bearer_auth(&admin).json(&body).send().await.unwrap().json().await.unwrap();
    assert_eq!(initial_status["state"], "not_observed");
    let context: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(context["archived"], archived);
    let review_url = format!("{}/reviews", url.trim_end_matches("/refund"));
    let review_body = serde_json::json!({"request_key":"settled-concurrent-review", "evidence":"记录待核对情况", "expected_user_id":"reserve-user", "expected_merchant_id":merchant.to_string()});
    let (review_a, review_b) = tokio::join!(client.post(&review_url).bearer_auth(&admin).json(&review_body).send(), client.post(&review_url).bearer_auth(&admin).json(&review_body).send());
    assert_eq!(review_a.unwrap().status(), reqwest::StatusCode::NO_CONTENT);
    assert_eq!(review_b.unwrap().status(), reqwest::StatusCode::NO_CONTENT);
    let recorded: serde_json::Value = client.get(&review_url).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(recorded.as_array().unwrap().len(), 1);
    assert_eq!(recorded[0]["source_archived"], if archived { 1 } else { 0 });
    assert_eq!(recorded[0]["was_refunded"], 0);
    assert_eq!(context["original_epochs_missing"], false);
    assert_eq!(context["supplemental_epochs_missing"], false);
    assert_eq!(context["original_context_missing"], false);
    assert_eq!(context["supplemental_context_missing"], false);
    assert_eq!(context["original_target_mismatch"], false);
    assert_eq!(context["supplemental_target_mismatch"], false);
    assert_eq!(context["async_amount_mismatch"], false);
    let before_conflicts: (f64, f64, f64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, c.quota_used, p.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id JOIN channels c ON c.id = l.channel_id JOIN channel_configs p ON p.id = l.channel_config_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    for (key, kind) in [("wrong-original", "original_target_mismatch"), ("wrong-final", "async_final_target_mismatch"), ("wrong-amount", "async_final_amount_invalid")] {
        match key {
            "wrong-original" => { sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_id = $2 WHERE log_id = $1").bind(second).bind(token + 1000000).execute(&pool).await.unwrap(); }
            "wrong-final" => { sqlx::query("UPDATE mc_async_final_quota_evidence SET token_id = $2 WHERE log_id = $1").bind(second).bind(token + 1000000).execute(&pool).await.unwrap(); }
            _ => { sqlx::query("UPDATE mc_async_final_quota_evidence SET supplemental_amount = 1.4 WHERE log_id = $1").bind(second).execute(&pool).await.unwrap(); }
        }
        let mut conflict_body = body.clone();
        conflict_body["request_key"] = serde_json::json!(key);
        assert_eq!(client.post(&url).bearer_auth(&admin).json(&conflict_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
        let event: (String, i64) = sqlx::query_as("SELECT evidence_kind, source_archived FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND actor = 'async-admin' AND request_key = $2").bind(second).bind(key).fetch_one(&pool).await.unwrap();
        assert_eq!(event, (kind.into(), if archived { 1 } else { 0 }));
        let after_conflict: (f64, f64, f64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, c.quota_used, p.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id JOIN channels c ON c.id = l.channel_id JOIN channel_configs p ON p.id = l.channel_config_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
        assert_eq!(after_conflict, before_conflicts);
        sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_id = $2 WHERE log_id = $1").bind(second).bind(token).execute(&pool).await.unwrap();
        sqlx::query("UPDATE mc_async_final_quota_evidence SET token_id = $2, supplemental_amount = 1.5 WHERE log_id = $1").bind(second).bind(token).execute(&pool).await.unwrap();
    }
    sqlx::query("DELETE FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND actor = 'async-admin' AND request_key IN ('wrong-original', 'wrong-final', 'wrong-amount')").bind(second).execute(&pool).await.unwrap();
    // A zero original amount still requires the original target identity to match.
    sqlx::query("UPDATE mc_async_final_quota_evidence SET original_amount = 0, supplemental_amount = 4.5 WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_id = $2 WHERE log_id = $1").bind(second).bind(token + 1000000).execute(&pool).await.unwrap();
    let mut zero_original_body = body.clone();
    zero_original_body["request_key"] = serde_json::json!("zero-original-wrong-target");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&zero_original_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let zero_original_kind: String = sqlx::query_scalar("SELECT evidence_kind FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND actor = 'async-admin' AND request_key = 'zero-original-wrong-target'").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(zero_original_kind, "original_target_mismatch");
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_id = $2 WHERE log_id = $1").bind(second).bind(token).execute(&pool).await.unwrap();
    // Non-micro-unit amounts cannot be silently rounded to valid evidence.
    sqlx::query("UPDATE mc_async_final_quota_evidence SET original_amount = 3, supplemental_amount = 1.5000001 WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let mut invalid_precision_body = body.clone();
    invalid_precision_body["request_key"] = serde_json::json!("invalid-final-precision");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&invalid_precision_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let invalid_precision_kind: String = sqlx::query_scalar("SELECT evidence_kind FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND actor = 'async-admin' AND request_key = 'invalid-final-precision'").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(invalid_precision_kind, "async_final_amount_invalid");
    // With no supplement, its mismatched target and missing epoch are irrelevant. A trigger
    // proves the request reached the final refund insert, then rolls back all funds changes.
    let saved_final_epoch: Option<i64> = sqlx::query_scalar("SELECT token_total_epoch FROM mc_async_final_quota_evidence WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET original_amount = 4.5, supplemental_amount = 0, token_id = $2, token_total_epoch = NULL WHERE log_id = $1").bind(second).bind(token + 1000000).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE SEQUENCE zero_supplement_refund_probe; CREATE FUNCTION reject_zero_supplement_refund() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM nextval('zero_supplement_refund_probe'); RAISE EXCEPTION 'injected zero supplement refund rollback'; END $$; CREATE TRIGGER reject_zero_supplement_refund BEFORE INSERT ON mc_manual_refunds FOR EACH ROW EXECUTE FUNCTION reject_zero_supplement_refund()").execute(&pool).await.unwrap();
    let mut zero_extra_body = body.clone();
    zero_extra_body["request_key"] = serde_json::json!("zero-extra-unused-evidence");
    assert!(!client.post(&url).bearer_auth(&admin).json(&zero_extra_body).send().await.unwrap().status().is_success());
    let reached_insert: bool = sqlx::query_scalar("SELECT is_called FROM zero_supplement_refund_probe").fetch_one(&pool).await.unwrap();
    assert!(reached_insert);
    let zero_extra_events: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND actor = 'async-admin' AND request_key = 'zero-extra-unused-evidence'").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(zero_extra_events, 0);
    sqlx::raw_sql("DROP TRIGGER reject_zero_supplement_refund ON mc_manual_refunds; DROP FUNCTION reject_zero_supplement_refund(); DROP SEQUENCE zero_supplement_refund_probe").execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET original_amount = 3, supplemental_amount = 1.5, token_id = $2, token_total_epoch = $3 WHERE log_id = $1").bind(second).bind(token).bind(saved_final_epoch).execute(&pool).await.unwrap();
    let after_boundaries: (f64, f64, f64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, c.quota_used, p.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id JOIN channels c ON c.id = l.channel_id JOIN channel_configs p ON p.id = l.channel_config_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(after_boundaries, before_conflicts);
    sqlx::query("DELETE FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND actor = 'async-admin' AND request_key IN ('zero-original-wrong-target', 'invalid-final-precision')").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_id = $2 WHERE log_id = $1").bind(second).bind(token + 1000000).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET token_id = $2 WHERE log_id = $1").bind(second).bind(token + 1000000).execute(&pool).await.unwrap();
    let wrong_targets: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(wrong_targets["original_target_mismatch"], true);
    assert_eq!(wrong_targets["supplemental_target_mismatch"], true);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_id = $2 WHERE log_id = $1").bind(second).bind(token).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET token_id = $2 WHERE log_id = $1").bind(second).bind(token).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET log_id = -log_id WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let absent_original: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert!(absent_original["original_target_mismatch"].is_null());
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET log_id = -log_id WHERE log_id = -$1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET log_id = -log_id WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let absent_supplement: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert!(absent_supplement["supplemental_context_missing"].is_null());
    assert!(absent_supplement["supplemental_target_mismatch"].is_null());
    assert!(absent_supplement["async_amount_mismatch"].is_null());
    sqlx::query("UPDATE mc_async_final_quota_evidence SET log_id = -log_id WHERE log_id = -$1").bind(second).execute(&pool).await.unwrap();
    let original_timezone: String = sqlx::query_scalar("SELECT token_timezone FROM mc_task_quota_period_snapshots WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    let supplemental_timezone: String = sqlx::query_scalar("SELECT token_timezone FROM mc_async_final_quota_evidence WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_timezone = NULL WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET token_timezone = NULL WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let missing_context: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(missing_context["original_context_missing"], true);
    assert_eq!(missing_context["supplemental_context_missing"], true);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET settlement_origin = 'sync' WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let sync_context: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(sync_context["supplemental_context_missing"], false);
    assert_eq!(sync_context["supplemental_epochs_missing"], false);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET settlement_origin = 'legacy' WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let unknown_origin: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert!(unknown_origin["supplemental_context_missing"].is_null());
    assert!(unknown_origin["supplemental_epochs_missing"].is_null());
    let before_unknown: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    let mut origin_body = body.clone();
    origin_body["request_key"] = serde_json::json!("unknown-origin");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&origin_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let origin_kind: String = sqlx::query_scalar("SELECT evidence_kind FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND request_key = 'unknown-origin'").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(origin_kind, "settlement_origin_unknown");
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET settlement_origin = 'async' WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET log_id = -log_id WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let mut missing_final_body = body.clone();
    missing_final_body["request_key"] = serde_json::json!("missing-final");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&missing_final_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let final_kind: String = sqlx::query_scalar("SELECT evidence_kind FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND request_key = 'missing-final'").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(final_kind, "async_final_evidence_missing");
    let after_unknown: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(after_unknown, before_unknown);
    sqlx::query("DELETE FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1 AND request_key IN ('unknown-origin', 'missing-final')").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET log_id = -log_id WHERE log_id = -$1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET supplemental_amount = 0 WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let zero_supplement: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(zero_supplement["original_context_missing"], true);
    assert_eq!(zero_supplement["supplemental_context_missing"], false);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_timezone = $2 WHERE log_id = $1").bind(second).bind(original_timezone).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET token_timezone = $2, supplemental_amount = 1.5 WHERE log_id = $1").bind(second).bind(supplemental_timezone).execute(&pool).await.unwrap();
    let original_epoch: i64 = sqlx::query_scalar("SELECT token_total_epoch FROM mc_task_quota_period_snapshots WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_total_epoch = NULL WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let missing_original: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(missing_original["original_epochs_missing"], true);
    let before_missing: (f64, f64, f64, i64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), t.quota_used, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    let missing_refund = client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap();
    assert_eq!(missing_refund.status(), reqwest::StatusCode::CONFLICT);
    assert!(missing_refund.text().await.unwrap().contains("退款额度凭证缺失或无效"));
    let after_missing: (f64, f64, f64, i64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), t.quota_used, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(after_missing, before_missing);
    let event: (i64, String, String, String, String, f64, f64, i64, String) = sqlx::query_as("SELECT merchant_id, user_id, actor, request_key, reason, charge, gift_paid, source_archived, evidence_kind FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1")
        .bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(event, (merchant, "reserve-user".into(), "async-admin".into(), "async-refund".into(), "冻结核对".into(), 4.5, 0.5, if archived { 1 } else { 0 }, "original_epoch_missing".into()));
    let observed_status: serde_json::Value = client.post(&status_url).bearer_auth(&admin).json(&body).send().await.unwrap().json().await.unwrap();
    assert_eq!(observed_status["state"], "missing_evidence_observed");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let mut changed_body = body.clone();
    changed_body["reason"] = serde_json::json!("不同核对说明");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&changed_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    assert_eq!(client.post(&status_url).bearer_auth(&admin).json(&changed_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let event_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(event_count, 1);
    let after_replays: (f64, f64, f64, i64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), t.quota_used, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(after_replays, before_missing);
    let mut second_event_body = body.clone();
    second_event_body["request_key"] = serde_json::json!("async-refund-second");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&second_event_body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let events_url = format!("{}/admin/settled-refund-evidence-events", url.split("/admin/settled-logs/").next().unwrap());
    let ordinary = crate::auth::create_token("reserve-user", "reserve_user", "user", &state.config.jwt_secret).unwrap();
    assert_eq!(client.get(&events_url).bearer_auth(&ordinary).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
    let newest: serde_json::Value = client.get(&events_url).bearer_auth(&admin).query(&[("limit", "1")]).send().await.unwrap().json().await.unwrap();
    assert_eq!(newest.as_array().unwrap().len(), 1);
    assert_eq!(newest[0]["log_id"], second.to_string());
    assert_eq!(newest[0]["evidence_kind"], "original_epoch_missing");
    assert_eq!(newest[0]["source_archived"], if archived { 1 } else { 0 });
    let cursor = newest[0]["id"].as_str().unwrap();
    let older: serde_json::Value = client.get(&events_url).bearer_auth(&admin).query(&[("limit", "1"), ("before_id", cursor)]).send().await.unwrap().json().await.unwrap();
    assert_eq!(older.as_array().unwrap().len(), 1);
    assert_eq!(older[0]["log_id"], second.to_string());
    assert_eq!(older[0]["evidence_kind"], "original_epoch_missing");
    assert_eq!(older[0]["source_archived"], if archived { 1 } else { 0 });
    assert_ne!(newest[0]["id"], older[0]["id"]);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_total_epoch = -1 WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let invalid_original: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(invalid_original["original_epochs_missing"], true);
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET token_total_epoch = $2 WHERE log_id = $1").bind(second).bind(original_epoch).execute(&pool).await.unwrap();
    let extra_epoch: i64 = sqlx::query_scalar("SELECT token_total_epoch FROM mc_async_final_quota_evidence WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET token_total_epoch = NULL WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let missing_extra: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(missing_extra["supplemental_epochs_missing"], true);
    let missing_extra_refund = client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap();
    assert_eq!(missing_extra_refund.status(), reqwest::StatusCode::CONFLICT);
    assert!(missing_extra_refund.text().await.unwrap().contains("退款额度凭证缺失或无效"));
    let after_extra_missing: (f64, f64, f64, i64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), t.quota_used, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM {table} l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(after_extra_missing, before_missing);
    sqlx::query("UPDATE mc_async_final_quota_evidence SET token_total_epoch = $2 WHERE log_id = $1").bind(second).bind(extra_epoch).execute(&pool).await.unwrap();
    sqlx::query("UPDATE mc_async_final_quota_evidence SET supplemental_amount = 1.4 WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    let wrong_amount: serde_json::Value = client.get(url.trim_end_matches("/refund")).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(wrong_amount["async_amount_mismatch"], true);
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    sqlx::query("UPDATE mc_async_final_quota_evidence SET supplemental_amount = 1.5 WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION reject_async_manual_refund() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected refund failure'; END $$; CREATE TRIGGER reject_async_manual_refund BEFORE INSERT ON mc_manual_refunds FOR EACH ROW EXECUTE FUNCTION reject_async_manual_refund()").execute(&pool).await.unwrap();
    assert!(!client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status().is_success());
    let rollback: (f64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT l.cost, t.quota_used, t.daily_quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1) FROM {table} l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(rollback, (4.5, 8.0, 3.5, 5.0, 0.0, 1));
    let quota_rollback: (f64, f64, f64, f64) = sqlx::query_as("SELECT c.quota_used, c.daily_quota_used, p.quota_used, p.daily_quota_used FROM channels c JOIN channel_configs p ON p.id = $2 WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
    assert_eq!(quota_rollback, supplemental_quotas);
    sqlx::raw_sql("DROP TRIGGER reject_async_manual_refund ON mc_manual_refunds; DROP FUNCTION reject_async_manual_refund()").execute(&pool).await.unwrap();
    let site_timezone = crate::api::plugins::merchant_center::pricing::read_pricing_timezone(&mut pool.acquire().await.unwrap()).await.unwrap();
    crate::relay::relay_settings::put_cached_site_timezone(if site_timezone == "America/New_York" { "UTC" } else { "America/New_York" });
    let (a, b) = tokio::join!(client.post(&url).bearer_auth(&admin).json(&body).send(), client.post(&url).bearer_auth(&admin).json(&body).send());
    assert_eq!(a.unwrap().status(), reqwest::StatusCode::OK);
    assert_eq!(b.unwrap().status(), reqwest::StatusCode::OK);
    crate::relay::relay_settings::put_cached_site_timezone(&site_timezone);
    let refunded: (f64, f64, f64, f64, f64, i64, i64, String) = sqlx::query_as(&format!("SELECT l.cost, t.quota_used, t.daily_quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = $1), (SELECT usage_reconciliation FROM mc_manual_refunds WHERE log_id = $1) FROM {table} l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(refunded, (0.0, 3.5, 2.0, 9.0, 0.5, 2, 1, "unverified".into()));
    let refunded_status: serde_json::Value = client.post(&status_url).bearer_auth(&admin).json(&body).send().await.unwrap().json().await.unwrap();
    assert_eq!(refunded_status["state"], "refunded");
    let retained_event_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_settled_refund_missing_evidence_events WHERE log_id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(retained_event_count, 2);
    Box::pin(exercise_refund_review_http(&client, &url, &admin, &state.config.jwt_secret, second, true)).await;
    if !archived {
        Box::pin(exercise_usage_sync_after_refund(&pool, second)).await;
        Box::pin(exercise_refund_review_http(&client, &url, &admin, &state.config.jwt_secret, second, false)).await;
    }
    let late_outcome = super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 1, completion_tokens: 1, cost: 4.5, pre_deduction: 0.0, pre_deduct_gift: 0.0, detail: "结算成功", billing_features: Some(&second_features), response_content: "{}", merchant_snapshot: Some(&second_snapshot), merchant_price: Some(&second_price), require_media_cost: false, s1_digest: None };
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &second_log, late_outcome)).await);
    let late_refund = SettleFailureMeta { team_id: 0, cost: 0.0, pre_deduct_gift: 0.0, user_id: "reserve-user", token_id: Some(token), channel_id: Some(channel_id), channel_config_id: Some(config_id), task_identity: None };
    assert!(!Box::pin(super::settle::execute_refund_tx(&state, second, &late_refund, "late failure", 400, None)).await);
    let late_state: (f64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT l.cost, t.quota_used, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = $1) FROM {table} l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id WHERE l.id = $1")).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(late_state, (0.0, 3.5, 9.0, 0.5, 2, 1));
    let refunded_quotas: (f64, f64, f64, f64) = sqlx::query_as("SELECT c.quota_used, c.daily_quota_used, p.quota_used, p.daily_quota_used FROM channels c JOIN channel_configs p ON p.id = $2 WHERE c.id = $1").bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
    assert_eq!(refunded_quotas, (3.5, 2.0, 3.5, 2.0));
    let retained_periods: (f64, f64, f64, f64, f64, f64) = sqlx::query_as("SELECT t.weekly_quota_used, t.monthly_quota_used, c.weekly_quota_used, c.monthly_quota_used, p.weekly_quota_used, p.monthly_quota_used FROM api_tokens t JOIN channels c ON c.id = $2 JOIN channel_configs p ON p.id = $3 WHERE t.id = $1").bind(token).bind(channel_id).bind(config_id).fetch_one(&pool).await.unwrap();
    assert_eq!(retained_periods, (3.5, 3.5, 2.0, 3.5, 2.0, 2.0));
    sqlx::query("UPDATE channel_configs SET daily_reset_hour = (daily_reset_hour + 1) % 24 WHERE id = $1").bind(config_id).execute(&pool).await.unwrap();
    let first_url = url.replace(&format!("/{second}/refund"), &format!("/{first}/refund"));
    let first_body = serde_json::json!({"request_key":"changed-reset", "reason":"customer refund", "expected_user_id":"reserve-user", "expected_merchant_id":merchant.to_string(), "expected_charge":"1.5", "expected_gift_paid":"0.5"});
    assert!(!client.post(&first_url).bearer_auth(&admin).json(&first_body).send().await.unwrap().status().is_success());
    let after_rejection: (f64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.cost, t.quota_used, u.balance, u.gift_balance, c.quota_used, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id JOIN users u ON u.id = l.user_id JOIN channels c ON c.id = l.channel_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(after_rejection, (1.5, 3.5, 9.0, 0.5, 3.5, 0));
    server.abort();
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_refund_review_http(client: &reqwest::Client, refund_url: &str, admin: &str, secret: &str, log_id: i64, expected: bool) {
    let base = refund_url.split("/merchant-center/").next().unwrap();
    let url = format!("{base}/merchant-center/admin/refund-usage-review");
    assert_eq!(client.get(&url).send().await.unwrap().status(), reqwest::StatusCode::UNAUTHORIZED);
    let user = crate::auth::create_token("reserve-user", "reserve_user", "user", secret).unwrap();
    assert_eq!(client.get(&url).bearer_auth(user).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
    let rows: Vec<serde_json::Value> = client.get(&url).bearer_auth(admin).send().await.unwrap().json().await.unwrap();
    let found = rows.iter().find(|row| row["log_id"] == log_id.to_string());
    assert_eq!(found.is_some(), expected);
    if let Some(row) = found {
        assert_eq!(row["charge"], "4.5");
        let before = row["id"].as_str().unwrap();
        let next: Vec<serde_json::Value> = client.get(&url).bearer_auth(admin).query(&[("before_id", before)]).send().await.unwrap().json().await.unwrap();
        assert!(!next.iter().any(|item| item["id"] == row["id"]));
    }
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_usage_sync_after_refund(pool: &sqlx::PgPool, id: i64) {
    let day: chrono::NaiveDate = sqlx::query_scalar("SELECT (created_at AT TIME ZONE 'UTC')::date FROM logs WHERE id = $1").bind(id).fetch_one(pool).await.unwrap();
    let start = format!("{day}T00:00:00Z");
    let end = format!("{}T00:00:00Z", day.succ_opt().unwrap());
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *tx).await.unwrap();
    sqlx::query_as::<_, (i64, i64, i64, i64)>(crate::relay::usage_stats::stats_with_merchant_contributions_sql())
        .bind(start).bind(end).bind(day).bind("UTC").fetch_one(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    let status: (String, f64, f64) = sqlx::query_as("SELECT r.usage_reconciliation, c.charge, c.gift_paid FROM mc_manual_refunds r JOIN mc_usage_daily_contributions c ON c.log_id = r.log_id WHERE r.log_id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(status, ("applied".into(), 0.0, 0.0));
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn task_terminal_preserves_merchant_reservation_evidence() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).after_connect(|conn, _| Box::pin(async move {
        sqlx::query("SET default_transaction_isolation = 'repeatable read'").execute(conn).await?;
        Ok(())
    })).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance) VALUES ('task-evidence', '905501', 'task_evidence', 'task@evidence.test', 'unused', 0, 10)").execute(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "merchant-test-key".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let ids: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, cost, mc_quota_reservation_version, billing_features) SELECT 'task-evidence', 0, 0, 'model', 'model', 200, 0, '任务冻结', 0, CASE WHEN n IN (1, 4) THEN 1 ELSE 0 END, CASE WHEN n = 9 THEN '{\"locked_merchant\":{\"merchant_id\":7}}' ELSE NULL END FROM generate_series(1, 10) n RETURNING id").fetch_all(&pool).await.unwrap();
    #[cfg(feature = "plugin_comfyui")]
    {
        let test_logs: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed, mc_image_ref_conflict) SELECT 'task-evidence', 0, 'model', 200, 0, CASE WHEN n < 3 THEN 1 ELSE 0 END FROM generate_series(1, 3) n RETURNING id").fetch_all(&pool).await.unwrap();
        let mut queues = Vec::new();
        for (i, log_id) in test_logs.iter().enumerate() {
            let queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (log_id, workflow_id, server_id, status, mc_accept_guard_version) VALUES ($1, 1, 1, 'running', $2) RETURNING id").bind(log_id).bind(if i == 1 { 1_i64 } else { 0_i64 }).fetch_one(&pool).await.unwrap();
            sqlx::query("INSERT INTO comfyui_jobs (log_id, queue_id, workflow_id, server_id, task_id) VALUES ($1, $2, 1, 1, $3)").bind(log_id).bind(queue).bind(format!("conflict-test-{i}")).execute(&pool).await.unwrap();
            queues.push(queue);
        }
        let candidates = crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await;
        assert!(!candidates.contains(&queues[0]) && !candidates.contains(&queues[1]));
        assert!(candidates.contains(&queues[2]));
        for i in 0..2 {
            assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, queues[i], 1, test_logs[i]).await.is_err());
            let started: (i64, Option<uuid::Uuid>) = sqlx::query_as("SELECT mc_submit_started, mc_submit_token FROM comfyui_request_queue WHERE id = $1").bind(queues[i]).fetch_one(&pool).await.unwrap();
            assert_eq!(started, (0, None));
            crate::api::plugins::comfyui_bridge::finish_failed(&state, queues[i], "dispatch rejected").await;
            let preserved: (String, Option<i64>) = sqlx::query_as("SELECT status, log_id FROM comfyui_request_queue WHERE id = $1").bind(queues[i]).fetch_one(&pool).await.unwrap();
            assert_eq!(preserved, ("running".into(), Some(test_logs[i])));
        }
        assert!(crate::api::plugins::comfyui_bridge::begin_submit(&state, queues[2], 1, test_logs[2]).await.unwrap().is_none());
        crate::api::plugins::comfyui_bridge::finish_failed(&state, queues[2], "direct failure").await;
        let direct: (String, Option<i64>) = sqlx::query_as("SELECT status, log_id FROM comfyui_request_queue WHERE id = $1").bind(queues[2]).fetch_one(&pool).await.unwrap();
        assert_eq!(direct, ("failed".into(), None));
        let race_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed) VALUES ('task-evidence', 0, 'model', 200, 0) RETURNING id").fetch_one(&pool).await.unwrap();
        let race_queue: i64 = sqlx::query_scalar("INSERT INTO comfyui_request_queue (log_id, workflow_id, server_id, status, mc_accept_guard_version) VALUES ($1, 1, 1, 'running', 0) RETURNING id").bind(race_log).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO comfyui_jobs (log_id, queue_id, workflow_id, server_id, task_id) VALUES ($1, $2, 1, 1, 'conflict-race')").bind(race_log).bind(race_queue).execute(&pool).await.unwrap();
        assert!(crate::api::plugins::comfyui_bridge::pending_queue_ids(&state).await.contains(&race_queue));
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("UPDATE logs SET mc_image_ref_conflict = 1 WHERE id = $1").bind(race_log).execute(&mut *writer).await.unwrap();
        let race_state = state.clone();
        let mut submit = tokio::spawn(async move { crate::api::plugins::comfyui_bridge::begin_submit(&race_state, race_queue, 1, race_log).await });
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut submit).await.is_err());
        let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT is_completed = 0 AND status_code <> 499 AND mc_image_ref_conflict = 0%FOR UPDATE%'").fetch_one(&pool).await.unwrap();
        assert_eq!(waiting, 1);
        writer.commit().await.unwrap();
        assert!(submit.await.unwrap().is_err());
        let stored: (i64, Option<uuid::Uuid>) = sqlx::query_as("SELECT mc_submit_started, mc_submit_token FROM comfyui_request_queue WHERE id = $1").bind(race_queue).fetch_one(&pool).await.unwrap();
        assert_eq!(stored, (0, None));
        sqlx::query("UPDATE logs SET mc_image_ref_conflict = 0 WHERE id = $1").bind(race_log).execute(&pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("UPDATE logs SET mc_image_ref_conflict = 1 WHERE id = $1").bind(race_log).execute(&mut *writer).await.unwrap();
        let race_state = state.clone();
        let mut failure = tokio::spawn(async move { crate::api::plugins::comfyui_bridge::finish_failed(&race_state, race_queue, "dispatch failed").await });
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut failure).await.is_err());
        let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT id FROM logs WHERE id = $1 FOR UPDATE'").fetch_one(&pool).await.unwrap();
        assert_eq!(waiting, 1);
        writer.commit().await.unwrap();
        failure.await.unwrap();
        let preserved: (String, Option<i64>) = sqlx::query_as("SELECT status, log_id FROM comfyui_request_queue WHERE id = $1").bind(race_queue).fetch_one(&pool).await.unwrap();
        assert_eq!(preserved, ("running".into(), Some(race_log)));
    }
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('task-evidence', 'TASKEVID', 'Task evidence', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let review_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, task_id, status_code, is_completed, response_content, post_response, plugin_tag) VALUES ('task-evidence', $1, 'model', 'review-task', 200, 0, 'old-source', 'old-post', '{\"cascade\":{}}') RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let review_snapshot: TaskRelayLogRow = sqlx::query_as(&super::format_task_relay_sql(&state, "id = ?")).bind(review_log).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE logs SET response_content = 'new-source' WHERE id = $1").bind(review_log).execute(&pool).await.unwrap();
    super::mark_cascade_pricing_review(&state, &review_snapshot).await;
    let review_error: Option<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(review_log).fetch_one(&pool).await.unwrap();
    assert!(review_error.is_none());
    sqlx::query("UPDATE logs SET response_content = 'old-source' WHERE id = $1").bind(review_log).execute(&pool).await.unwrap();
    super::mark_cascade_pricing_review(&state, &review_snapshot).await;
    let review_error: Option<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(review_log).fetch_one(&pool).await.unwrap();
    assert_eq!(review_error.as_deref(), Some(crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON));
    let s1_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, task_id, status_code, is_completed, response_content, post_response, plugin_tag, error_message, cost) VALUES ('task-evidence', $1, 'model', 's1-task', 200, 0, 'old-source', 'old-post', '{\"cascade\":{}}', 'existing-error', 3) RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let s1_snapshot: TaskRelayLogRow = sqlx::query_as(&super::format_task_relay_sql(&state, "id = ?")).bind(s1_log).fetch_one(&pool).await.unwrap();
    let s1_result = r#"{"id":"upstream-id","usage":{"prompt_tokens":2}}"#;
    let race_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, task_id, status_code, is_completed, response_content, post_response, plugin_tag) VALUES ('task-evidence', $1, 'model', 's1-race', 200, 0, 'old-source', 'old-post', '{\"cascade\":{}}') RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let race_snapshot: TaskRelayLogRow = sqlx::query_as(&super::format_task_relay_sql(&state, "id = ?")).bind(race_log).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE logs SET response_content = 'new-source' WHERE id = $1").bind(race_log).execute(&pool).await.unwrap();
    super::preserve_merchant_cascade_s1(&state, &race_snapshot, s1_result).await;
    let race_result: (String, Option<String>) = sqlx::query_as("SELECT response_content, error_message FROM logs WHERE id = $1").bind(race_log).fetch_one(&pool).await.unwrap();
    assert_eq!(race_result, ("new-source".into(), Some(crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON.into())));
    let race_tag: String = sqlx::query_scalar("SELECT plugin_tag FROM logs WHERE id = $1").bind(race_log).fetch_one(&pool).await.unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&race_tag).unwrap().pointer("/cascade/mc_s1_save_conflict"), Some(&serde_json::json!(true)));
    let mut user_tag = Some(race_tag);
    crate::relay::cascade::cascade_scrub_plugin_tag_for_user(&mut user_tag);
    assert!(!user_tag.unwrap().contains("mc_s1_save_conflict"));
    let prior_error_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, task_id, status_code, is_completed, response_content, post_response, plugin_tag, error_message) VALUES ('task-evidence', $1, 'model', 's1-error-race', 200, 0, 'old-source', 'old-post', '{\"cascade\":{}}', 'existing-error') RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let prior_error_snapshot: TaskRelayLogRow = sqlx::query_as(&super::format_task_relay_sql(&state, "id = ?")).bind(prior_error_log).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE logs SET response_content = 'new-source' WHERE id = $1").bind(prior_error_log).execute(&pool).await.unwrap();
    super::preserve_merchant_cascade_s1(&state, &prior_error_snapshot, s1_result).await;
    let retained: (String, String, String) = sqlx::query_as("SELECT response_content, error_message, plugin_tag FROM logs WHERE id = $1").bind(prior_error_log).fetch_one(&pool).await.unwrap();
    assert_eq!((&retained.0, &retained.1), (&"new-source".to_string(), &"existing-error".to_string()));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&retained.2).unwrap().pointer("/cascade/mc_s1_save_conflict"), Some(&serde_json::json!(true)));
    let retry_snapshot: TaskRelayLogRow = sqlx::query_as(&super::format_task_relay_sql(&state, "id = ?")).bind(prior_error_log).fetch_one(&pool).await.unwrap();
    super::preserve_merchant_cascade_s1(&state, &retry_snapshot, s1_result).await;
    let retry_tag: String = sqlx::query_scalar("SELECT plugin_tag FROM logs WHERE id = $1").bind(prior_error_log).fetch_one(&pool).await.unwrap();
    let retry_tag: serde_json::Value = serde_json::from_str(&retry_tag).unwrap();
    assert_eq!(retry_tag.pointer("/cascade/mc_s1_save_conflict"), Some(&serde_json::json!(true)));
    assert_eq!(retry_tag.pointer("/cascade/mc_s1_observed"), Some(&serde_json::json!(true)));
    sqlx::query("UPDATE logs SET post_response = 'changed-post' WHERE id = $1").bind(s1_log).execute(&pool).await.unwrap();
    super::preserve_merchant_cascade_s1(&state, &s1_snapshot, s1_result).await;
    let stale_s1: (String, String, f64) = sqlx::query_as("SELECT response_content, error_message, cost FROM logs WHERE id = $1").bind(s1_log).fetch_one(&pool).await.unwrap();
    assert_eq!(stale_s1, ("old-source".into(), "existing-error".into(), 3.0));
    sqlx::query("UPDATE logs SET post_response = 'old-post' WHERE id = $1").bind(s1_log).execute(&pool).await.unwrap();
    super::preserve_merchant_cascade_s1(&state, &s1_snapshot, s1_result).await;
    let saved_s1: (String, String, f64) = sqlx::query_as("SELECT response_content, error_message, cost FROM logs WHERE id = $1").bind(s1_log).fetch_one(&pool).await.unwrap();
    let saved_json: serde_json::Value = serde_json::from_str(&saved_s1.0).unwrap();
    assert_eq!(saved_json["id"], "s1-task");
    assert_eq!(saved_json["usage"]["prompt_tokens"], 2);
    assert_eq!((saved_s1.1.as_str(), saved_s1.2), ("existing-error", 3.0));
    let observed_tag: String = sqlx::query_scalar("SELECT plugin_tag FROM logs WHERE id = $1").bind(s1_log).fetch_one(&pool).await.unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&observed_tag).unwrap().pointer("/cascade/mc_s1_observed").and_then(|v| v.as_bool()), Some(true));
    super::persist_open_poll_response(&state, s1_log, r#"{"status":"running"}"#, None).await;
    super::persist_open_poll_response(&state, s1_log, "late-error-response", Some("late-error")).await;
    let retained_s1: (String, String, f64) = sqlx::query_as("SELECT response_content, error_message, cost FROM logs WHERE id = $1").bind(s1_log).fetch_one(&pool).await.unwrap();
    assert_eq!(retained_s1, (saved_s1.0, "late-error".into(), 3.0));
    let cascade_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed, response_content, plugin_tag) VALUES ('task-evidence', $1, 'model', 200, 0, 's1-original', '{\"cascade\":{}}') RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let mut claim = pool.begin().await.unwrap();
    sqlx::query("UPDATE logs SET plugin_tag = '{\"cascade\":{\"s2_postprocessing\":\"claim\"}}' WHERE id = $1").bind(cascade_log).execute(&mut *claim).await.unwrap();
    let race_state = state.clone();
    let mut progress = tokio::spawn(async move {
        let body = crate::relay::cascade::cascade_combine_stages("{}", r#"{"status":"running"}"#);
        super::persist_open_poll_response(&race_state, cascade_log, &body, None).await;
    });
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut progress).await.is_err());
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT user_id, merchant_id, plugin_tag FROM logs WHERE id = $1 AND is_completed = 0 FOR UPDATE'").fetch_one(&pool).await.unwrap();
    assert_eq!(waiting, 1);
    claim.commit().await.unwrap();
    progress.await.unwrap();
    let preserved: String = sqlx::query_scalar("SELECT response_content FROM logs WHERE id = $1").bind(cascade_log).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved, "s1-original");
    super::persist_open_poll_response(&state, cascade_log, "error-response", Some("explicit-error")).await;
    let explicit: (String, Option<String>) = sqlx::query_as("SELECT response_content, error_message FROM logs WHERE id = $1").bind(cascade_log).fetch_one(&pool).await.unwrap();
    assert_eq!(explicit, ("error-response".into(), Some("explicit-error".into())));

    let progress_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id,merchant_id,channel_id,model_mid,task_id,status_code,is_completed,billing_detail,response_content) VALUES ('task-evidence',$1,1,'model','progress-task',200,0,'任务冻结','accepted') RETURNING id")
        .bind(merchant).fetch_one(&pool).await.unwrap();
    let snapshot: TaskRelayLogRow = sqlx::query_as(&super::format_task_relay_sql(&state, "id = ?")).bind(progress_log).fetch_one(&pool).await.unwrap();
    let attempt = uuid::Uuid::new_v4();
    let raw_progress = r#"{"id":"progress-task","status":"running"}"#;
    let output = |body: &str| super::UpstreamPollOk {
        url: "https://example.invalid/v1/tasks/progress-task".into(), body: body.into(),
        resp_json: serde_json::from_str(body).unwrap(), task_status: "in_progress".into(),
    };
    let progress_output = output(raw_progress);
    let proof = |output| super::poll_evidence::NonterminalPollProof::from_result(attempt, 0, "progress-task", "openai", output).unwrap();
    sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id,log_id,merchant_id,user_id,gateway_task_id,upstream_task_id,model_mid,channel_id,stage,source,snapshot_sha256) VALUES ($1,$2,$3,'task-evidence','progress-task','progress-task','model',1,0,'task_sync',$4)")
        .bind(attempt).bind(progress_log).bind(merchant).bind("a".repeat(64)).execute(&pool).await.unwrap();
    let digest = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(raw_progress.as_bytes()));
    let ciphertext = super::poll_evidence::encrypt_result("progress-fixture", attempt, &progress_output).unwrap();
    sqlx::query("INSERT INTO mc_task_poll_results (attempt_id,status,response_sha256,response_bytes,encrypted_response) VALUES ($1,'in_progress',$2,$3,$4)")
        .bind(attempt).bind(&digest).bind(raw_progress.len() as i64).bind(ciphertext).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_task_poll_claims (log_id,attempt_id) VALUES ($1,$2)").bind(progress_log).bind(attempt).execute(&pool).await.unwrap();
    let different_output = output(r#"{"id":"progress-task","status":"processing"}"#);
    assert!(super::persist_open_poll_progress(&state, &snapshot, 0, "", "incorrect", Some(proof(&different_output))).await.is_err());
    let pending: (String, bool) = sqlx::query_as("SELECT response_content, EXISTS (SELECT 1 FROM mc_task_poll_claims c WHERE c.log_id=logs.id) FROM logs WHERE id=$1")
        .bind(progress_log).fetch_one(&pool).await.unwrap();
    assert_eq!(pending, ("accepted".into(), true));
    super::persist_open_poll_progress(&state, &snapshot, 0, "", "formatted progress", Some(proof(&progress_output))).await.unwrap();
    assert!(super::persist_open_poll_progress(&state, &snapshot, 0, "", "delayed progress", Some(proof(&progress_output))).await.is_err());
    let committed: (String, bool, String) = sqlx::query_as("SELECT response_content, EXISTS (SELECT 1 FROM mc_task_poll_claims c WHERE c.log_id=logs.id), (SELECT response_sha256 FROM mc_task_poll_nonterminal_results WHERE attempt_id=$2) FROM logs WHERE id=$1")
        .bind(progress_log).bind(attempt).fetch_one(&pool).await.unwrap();
    assert_eq!(committed, ("formatted progress".into(), false, digest));
    sqlx::query("INSERT INTO mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit, event_type, source_user_id) VALUES ($1, $2, 1, 'model', 1, 0, 0, 'sale', 'task-evidence')").bind(merchant).bind(ids[9]).execute(&pool).await.unwrap();
    for (task, id) in [("refund", ids[6]), ("settle", ids[7])] {
        let review: i64 = sqlx::query_scalar("INSERT INTO mc_ark_task_review (binding_id, account_id, endpoint_id, task_id, model, task_status, split_amount, is_estimated, task_created_time, total_tokens, merchant_id, user_id, reason) VALUES (1, 1, 'ep', $1, 'model', 'success', 0, false, '', 0, 7, 'task-evidence', 'ownership_unverified') RETURNING id").bind(task).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_ark_settlements (review_id, source_log_id) VALUES ($1, $2)").bind(review).bind(id).execute(&pool).await.unwrap();
    }
    for id in [ids[1], ids[4]] {
        sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'task-evidence', 7, 0, 'd', 'w', 'm', 'UTC', 0)").bind(id).execute(&pool).await.unwrap();
    }
    let conflict: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, cost, mc_image_ref_conflict, response_content) VALUES ('task-evidence', 0, 0, 'model', 'model', 200, 0, '任务冻结', 0, 1, 'original') RETURNING id").fetch_one(&pool).await.unwrap();
    assert!(Box::pin(super::sync_single_task(&state, conflict, false)).await.is_err());
    super::persist_open_poll_fields(&state, conflict, "new", None, None).await;
    assert_eq!(sqlx::query_scalar::<_, Option<String>>("SELECT response_content FROM logs WHERE id = $1").bind(conflict).fetch_one(&pool).await.unwrap().as_deref(), Some("original"));
    for id in [ids[0], ids[1], ids[6], ids[7], ids[8], ids[9]] { assert!(Box::pin(super::sync_single_task(&state, id, false)).await.is_err()); }
    assert_eq!(Box::pin(super::sync_single_task(&state, ids[2], false)).await.unwrap(), "处理中");
    sqlx::query("UPDATE logs SET task_id = CASE WHEN id = $1 THEN 'ambiguous-task' ELSE 'direct-task' END WHERE id IN ($1, $2)").bind(ids[0]).bind(ids[2]).execute(&pool).await.unwrap();
    let token: crate::models::ApiToken = serde_json::from_value(serde_json::json!({
        "id": 1, "user_id": "task-evidence", "token_key": "", "name": "test", "quota_limit": -1, "quota_used": 0,
        "allowed_models": "[]", "allowed_ips": "[]", "rps_limit": 0, "rpm_limit": 0, "is_active": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z", "only_playground": 0, "only_playground_2026": 0,
        "high_availability": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0
    })).unwrap();
    let result = Box::pin(super::task_status(axum::extract::State(state.clone()), axum::extract::Extension(token.clone()), axum::extract::OriginalUri("/v1/tasks/ambiguous-task".parse().unwrap()), axum::extract::Path("ambiguous-task".into()), axum::extract::Query(std::collections::HashMap::new()))).await;
    assert!(matches!(result, Err(crate::error::AppError::Conflict(_))));
    super::persist_open_poll_fields(&state, ids[2], "direct-response", Some("direct-error"), Some("direct-post")).await;
    let direct_fields: (Option<String>, Option<String>, Option<String>) = sqlx::query_as("SELECT response_content, error_message, post_response FROM logs WHERE id = $1").bind(ids[2]).fetch_one(&pool).await.unwrap();
    assert_eq!(direct_fields, (Some("direct-response".into()), Some("direct-error".into()), Some("direct-post".into())));
    let race: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, response_content, error_message, post_response) VALUES ('task-evidence', 0, 0, 'model', 'model', 200, 0, 'original', 'original-error', 'original-post') RETURNING id").fetch_one(&pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 1 WHERE id = $1").bind(race).execute(&mut *writer).await.unwrap();
    let race_state = state.clone();
    let mut poll_write = tokio::spawn(async move { super::persist_open_poll_fields(&race_state, race, "new-response", Some("new-error"), Some("new-post")).await });
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut poll_write).await.is_err());
    writer.commit().await.unwrap();
    poll_write.await.unwrap();
    let preserved: (Option<String>, Option<String>, Option<String>) = sqlx::query_as("SELECT response_content, error_message, post_response FROM logs WHERE id = $1").bind(race).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved, (Some("original".into()), Some("original-error".into()), Some("original-post".into())));
    let race_hold: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, response_content) VALUES ('task-evidence', 0, 0, 'model', 'model', 200, 0, 'hold-original') RETURNING id").fetch_one(&pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(race_hold).execute(&mut *writer).await.unwrap();
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'task-evidence', 7, 0, 'd', 'w', 'm', 'UTC', 0)").bind(race_hold).execute(&mut *writer).await.unwrap();
    let race_state = state.clone();
    let mut poll_write = tokio::spawn(async move { super::persist_open_poll_response(&race_state, race_hold, "new-response", Some("new-error")).await });
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut poll_write).await.is_err());
    writer.commit().await.unwrap();
    poll_write.await.unwrap();
    let preserved: Option<String> = sqlx::query_scalar("SELECT response_content FROM logs WHERE id = $1").bind(race_hold).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved.as_deref(), Some("hold-original"));
    let meta = SettleFailureMeta { team_id: 0, cost: 0.0, pre_deduct_gift: 0.0, user_id: "task-evidence", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
    assert!(!Box::pin(super::settle::execute_refund_tx(&state, conflict, &meta, "已退回", 400, None)).await);
    assert!(!Box::pin(super::settle::settle_user_cancelled_log(&state, conflict, "task", "cancel")).await);
    for id in &ids[..2] { assert!(!Box::pin(super::settle::execute_refund_tx(&state, *id, &meta, "已退回", 400, None)).await); }
    assert!(!Box::pin(super::settle::execute_refund_tx(&state, ids[6], &meta, "已退回", 400, None)).await);
    assert!(Box::pin(super::settle::execute_refund_tx(&state, ids[2], &meta, "已退回", 400, None)).await);
    let log = |id| TaskRelayLogRow { upstream_url: String::new(), created_at: None, hosting_mode: String::new(), hosting_account_id: None, hosting_provider_uid: String::new(), hosting_locked_discount: None, #[cfg(feature = "commercial_plugins")] poll_evidence: None, team_id: 0, id, merchant_id: 0, channel_id: 0, model: "model".into(), response_content: String::new(), request_content: String::new(), category: String::new(), plugin_tag: String::new(), upstream_req_content: String::new(), post_response: String::new(), is_completed: 0, status_code: 200, channel_config_id: None, task_id: String::new(), user_id: "task-evidence".into(), billing_features: String::new(), cost: 0.0, pre_deduct_gift: 0.0, token_id: None, billing_detail: Some("任务冻结".into()), error_message: None, forward_eid: String::new(), endpoint: String::new(), model_mid: "model".into() };
    let mut refunded = log(0);
    refunded.merchant_id = merchant;
    refunded.category = "视频".into();
    refunded.task_id = "cascade-task".into();
    refunded.is_completed = 1;
    refunded.status_code = 502;
    refunded.response_content = r#"{"id":"cascade-task","status":"failed"}"#.into();
    refunded.post_response = r#"{"s2_terminal_unaccepted":"00000000-0000-4000-8000-000000000001"}"#.into();
    let message = "底座视频生成成功但未能获取到视频直链地址";
    refunded.error_message = Some(message.into());
    for accepted in [false, true] {
        if accepted {
            refunded.post_response = "{}".into();
            refunded.billing_detail = Some(super::settle::S2_REFUND_DETAIL.into());
        }
        for path in ["/v1/videos/cascade-task", "/api/v3/contents/generations/tasks/cascade-task"] {
            let live = crate::relay::response_formatter::format_async_task_failed(path, "视频", &refunded.task_id, message, Some(502));
            let cached = super::cache::refunded_cascade_response(path, &refunded.task_id, &refunded).unwrap();
            let cached = axum::body::to_bytes(cached.into_body(), 4096).await.unwrap();
            assert_eq!(cached.as_ref(), live.as_bytes());
        }
    }
    // The public query must replay this refund even though no channel can be hydrated.
    sqlx::query("INSERT INTO logs (user_id, merchant_id, channel_id, category, task_id, status_code, is_completed, billing_detail, error_message) VALUES ($1, $2, 0, '视频', $3, 502, 1, $4, $5)")
        .bind(&refunded.user_id).bind(merchant).bind(&refunded.task_id).bind(super::settle::S2_REFUND_DETAIL)
        .bind(message).execute(&pool).await.unwrap();
    let path = "/v1/tasks/cascade-task";
    let replay = Box::pin(super::task_status(
        axum::extract::State(state.clone()), axum::extract::Extension(token),
        axum::extract::OriginalUri(path.parse().unwrap()), axum::extract::Path(refunded.task_id.clone()),
        axum::extract::Query(std::collections::HashMap::new()),
    )).await.unwrap();
    let replay = axum::body::to_bytes(replay.into_body(), 4096).await.unwrap();
    let expected = crate::relay::response_formatter::format_async_task_failed(path, "视频", &refunded.task_id, message, Some(502));
    assert_eq!(replay.as_ref(), expected.as_bytes());
    let outcome = || super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 0, completion_tokens: 0, cost: 0.0, pre_deduction: 0.0, pre_deduct_gift: 0.0, detail: "结算成功", billing_features: None, response_content: "{}", merchant_snapshot: None, merchant_price: None, require_media_cost: false, s1_digest: None };
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &log(conflict), outcome())).await);
    assert_eq!(sqlx::query_as::<_, (i64, i64)>("SELECT status_code, is_completed FROM logs WHERE id = $1").bind(conflict).fetch_one(&pool).await.unwrap(), (200, 0));
    Box::pin(exercise_settlement_race(&pool, &state, log(0))).await;
    Box::pin(exercise_refund_cancel_races(&pool, &state)).await;
    Box::pin(exercise_damaged_snapshot(&pool, &state, log(0))).await;
    for id in &ids[3..5] { assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &log(*id), outcome())).await); }
    assert!(!Box::pin(super::settle::execute_settlement_tx(&state, &log(ids[7]), outcome())).await);
    assert!(Box::pin(super::settle::execute_settlement_tx(&state, &log(ids[5]), outcome())).await);
    let rows: Vec<(i64, i64)> = sqlx::query_as("SELECT status_code, is_completed FROM logs WHERE id = ANY($1) ORDER BY id").bind(&ids).fetch_all(&pool).await.unwrap();
    assert_eq!(rows, vec![(200, 0), (200, 0), (400, 1), (200, 0), (200, 0), (200, 1), (200, 0), (200, 0), (200, 0), (200, 0)]);
    let balance: f64 = sqlx::query_scalar("SELECT balance FROM users WHERE id = 'task-evidence'").fetch_one(&pool).await.unwrap();
    assert_eq!(balance, 10.0);
    Box::pin(exercise_cancel_evidence(&pool, &state, merchant)).await;
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_damaged_snapshot(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, mut log: TaskRelayLogRow) {
    let ids: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, cost, billing_features) SELECT 'task-evidence', 0, 0, 'model', 'model', 200, 0, '任务冻结', 0, $1 FROM generate_series(1, 2) RETURNING id").bind(r#"{"locked_merchant":{"merchant_id":7"#).fetch_all(pool).await.unwrap();
    log.id = ids[0];
    let outcome = super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 0, completion_tokens: 0, cost: 0.0, pre_deduction: 0.0, pre_deduct_gift: 0.0, detail: "结算成功", billing_features: None, response_content: "{}", merchant_snapshot: None, merchant_price: None, require_media_cost: false, s1_digest: None };
    assert!(!Box::pin(super::settle::execute_settlement_tx(state, &log, outcome)).await);
    let meta = SettleFailureMeta { team_id: 0, cost: 0.0, pre_deduct_gift: 0.0, user_id: "task-evidence", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
    assert!(!Box::pin(super::settle::execute_refund_tx(state, ids[1], &meta, "已退回", 400, None)).await);
    let rows: Vec<(i64, i64, Option<String>)> = sqlx::query_as("SELECT status_code, is_completed, billing_features FROM logs WHERE id = ANY($1) ORDER BY id").bind(&ids).fetch_all(pool).await.unwrap();
    assert_eq!(rows, vec![(200, 0, Some(r#"{"locked_merchant":{"merchant_id":7"#.into())); 2]);
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_refund_cancel_races(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>) {
    for mode in ["refund", "frozen_cancel", "unfrozen_cancel"] {
        let detail = if mode == "unfrozen_cancel" { "未预扣" } else { "任务冻结" };
        let id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, cost, response_content) VALUES ('task-evidence', 0, 0, 'model', 'model', 200, 0, $1, 0, 'original') RETURNING id").bind(detail).fetch_one(pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *writer).await.unwrap();
        sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'task-evidence', 7, 0, 'd', 'w', 'm', 'UTC', 0)").bind(id).execute(&mut *writer).await.unwrap();
        let meta = SettleFailureMeta { team_id: 0, cost: 0.0, pre_deduct_gift: 0.0, user_id: "task-evidence", token_id: None, channel_id: None, channel_config_id: None, task_identity: None };
        let mut work = Box::pin(async {
            if mode == "refund" {
                super::settle::execute_refund_tx(state, id, &meta, "已退回", 400, None).await
            } else {
                super::settle::settle_user_cancelled_log(state, id, "race-task", "cancel").await
            }
        });
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut work).await.is_err());
        let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND (query LIKE 'UPDATE logs SET status_code = $1, cost = 0.0%' OR query LIKE 'SELECT user_id, merchant_id, status_code, is_completed, cost, pre_deduct_gift, billing_detail FROM logs%FOR UPDATE%' OR query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE')").fetch_one(pool).await.unwrap();
        assert_eq!(waiting, 1, "{mode}");
        writer.commit().await.unwrap();
        assert!(!work.await, "{mode}");
        let row: (i64, i64, Option<String>, f64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.response_content, u.balance, (SELECT count(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(pool).await.unwrap();
        assert_eq!(row, (200, 0, Some("original".into()), 10.0, 1), "{mode}");
    }
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_settlement_race(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, mut race_log: TaskRelayLogRow) {
    let race_settle: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, cost) VALUES ('task-evidence', 0, 0, 'model', 'model', 200, 0, '任务冻结', 0) RETURNING id").fetch_one(pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(race_settle).execute(&mut *writer).await.unwrap();
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'task-evidence', 7, 0, 'd', 'w', 'm', 'UTC', 0)").bind(race_settle).execute(&mut *writer).await.unwrap();
    race_log.id = race_settle;
    let outcome = super::settle::SettlementOutcome {
        plugin_tag: None, original_cost: 0.0, token_quota_mode: 0, channel_quota_mode: 0, config_quota_mode: 0, official_base_cost: 0.0, prompt_tokens: 0, completion_tokens: 0, cost: 0.0, pre_deduction: 0.0, pre_deduct_gift: 0.0, detail: "结算成功", billing_features: None, response_content: "{}", merchant_snapshot: None, merchant_price: None, require_media_cost: false, s1_digest: None };
    let mut lifecycle = pool.begin().await.unwrap();
    crate::api::users::lock_user_lifecycle(&mut lifecycle, "task-evidence", false).await.unwrap();
    let mut settlement = Box::pin(super::settle::execute_settlement_tx(state, &race_log, outcome));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut settlement).await.is_err());
    let lifecycle_waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared%merchant_user_lifecycle%'").fetch_one(pool).await.unwrap();
    assert_eq!(lifecycle_waiting, 1);
    lifecycle.commit().await.unwrap();
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut settlement).await.is_err());
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT user_id FROM logs WHERE id = $1 FOR UPDATE'").fetch_one(pool).await.unwrap();
    assert_eq!(waiting, 1);
    writer.commit().await.unwrap();
    assert!(!settlement.await);
    let status: (i64, i64) = sqlx::query_as("SELECT status_code, is_completed FROM logs WHERE id = $1").bind(race_settle).fetch_one(pool).await.unwrap();
    assert_eq!(status, (200, 0));
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_cancel_evidence(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, merchant: i64) {
    let cancels: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, cost, mc_quota_reservation_version, billing_features, response_content) SELECT 'task-evidence', 0, 0, 'model', 'model', CASE WHEN n > 6 THEN 499 ELSE 200 END, CASE WHEN n > 6 THEN 1 ELSE 0 END, '未预扣', 0, CASE WHEN n IN (1, 7) THEN 1 ELSE 0 END, CASE WHEN n IN (3, 9) THEN '{\"locked_merchant\":{\"merchant_id\":7}}' ELSE NULL END, 'original' FROM generate_series(1, 12) n RETURNING id").fetch_all(pool).await.unwrap();
    for id in [cancels[1], cancels[7]] {
        sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'task-evidence', 7, 0, 'd', 'w', 'm', 'UTC', 0)").bind(id).execute(pool).await.unwrap();
    }
    for id in [cancels[3], cancels[9]] {
        sqlx::query("INSERT INTO mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit, event_type, source_user_id) VALUES ($1, $2, 1, 'model', 1, 0, 0, 'sale', 'task-evidence')").bind(merchant).bind(id).execute(pool).await.unwrap();
    }
    for (task, id) in [("cancel-new", cancels[4]), ("cancel-retry", cancels[10])] {
        let review: i64 = sqlx::query_scalar("INSERT INTO mc_ark_task_review (binding_id, account_id, endpoint_id, task_id, model, task_status, split_amount, is_estimated, task_created_time, total_tokens, merchant_id, user_id, reason) VALUES (1, 1, 'ep', $1, 'model', 'success', 0, false, '', 0, 7, 'task-evidence', 'ownership_unverified') RETURNING id").bind(task).fetch_one(pool).await.unwrap();
        sqlx::query("INSERT INTO mc_ark_settlements (review_id, source_log_id) VALUES ($1, $2)").bind(review).bind(id).execute(pool).await.unwrap();
    }
    for id in [&cancels[..5], &cancels[6..11]].concat() { assert!(!Box::pin(super::settle::settle_user_cancelled_log(state, id, "task", "cancel")).await); }
    assert!(Box::pin(super::settle::settle_user_cancelled_log(state, cancels[5], "task", "cancel")).await);
    assert!(Box::pin(super::settle::settle_user_cancelled_log(state, cancels[11], "task", "cancel")).await);
    let merchant_retries: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, cost) SELECT 'task-evidence', $1, 0, 'model', 'model', 499, 1, '已退款', CASE WHEN n = 2 THEN 1 ELSE 0 END FROM generate_series(1, 3) n RETURNING id").bind(merchant).fetch_all(pool).await.unwrap();
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'task-evidence', $2, 0, 'd', 'w', 'm', 'UTC', 0)").bind(merchant_retries[2]).bind(merchant).execute(pool).await.unwrap();
    assert!(Box::pin(super::settle::settle_user_cancelled_log(state, merchant_retries[0], "task", "cancel")).await);
    assert!(!Box::pin(super::settle::settle_user_cancelled_log(state, merchant_retries[1], "task", "cancel")).await);
    assert!(!Box::pin(super::settle::settle_user_cancelled_log(state, merchant_retries[2], "task", "cancel")).await);
    let statuses: Vec<i64> = sqlx::query_scalar("SELECT status_code FROM logs WHERE id = ANY($1) ORDER BY id").bind(&cancels).fetch_all(pool).await.unwrap();
    assert_eq!(statuses, vec![200, 200, 200, 200, 200, 499, 499, 499, 499, 499, 499, 499]);
    let unaltered: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE id = ANY($1) AND response_content = 'original'").bind(&[&cancels[..5], &cancels[6..11]].concat()).fetch_one(pool).await.unwrap();
    assert_eq!(unaltered, 10);
    let cancel_race: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, response_content) VALUES ('task-evidence', 0, 0, 'model', 'model', 200, 0, '未预扣', 'race-original') RETURNING id").fetch_one(pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 1 WHERE id = $1").bind(cancel_race).execute(&mut *writer).await.unwrap();
    let race_state = std::sync::Arc::clone(state);
    let mut cancellation = tokio::spawn(async move { Box::pin(super::settle::settle_user_cancelled_log(&race_state, cancel_race, "task", "cancel")).await });
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut cancellation).await.is_err());
    writer.commit().await.unwrap();
    assert!(!cancellation.await.unwrap());
    let race_status: (i64, Option<String>) = sqlx::query_as("SELECT status_code, response_content FROM logs WHERE id = $1").bind(cancel_race).fetch_one(pool).await.unwrap();
    assert_eq!(race_status, (200, Some("race-original".into())));
    let frozen: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, channel_id, model, model_mid, status_code, is_completed, billing_detail, response_content, cost) SELECT 'task-evidence', 0, 0, 'model', 'model', 200, 0, '任务冻结', 'frozen-original', 0 FROM generate_series(1, 2) RETURNING id").fetch_all(pool).await.unwrap();
    sqlx::raw_sql(&format!("CREATE FUNCTION pause_cancel_test() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_xact_lock(905533); RETURN NEW; END $$; CREATE TRIGGER pause_cancel_test BEFORE UPDATE ON logs FOR EACH ROW WHEN (NEW.status_code = 499 AND OLD.id = {}) EXECUTE FUNCTION pause_cancel_test()", frozen[0])).execute(pool).await.unwrap();
    let mut barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(905533)").execute(&mut *barrier).await.unwrap();
    let task_state = std::sync::Arc::clone(state);
    let frozen_id = frozen[0];
    let mut cancellation = tokio::spawn(async move { Box::pin(super::settle::settle_user_cancelled_log(&task_state, frozen_id, "task-ok", "cancel")).await });
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut cancellation).await.is_err());
    let before_commit: Option<String> = sqlx::query_scalar("SELECT response_content FROM logs WHERE id = $1").bind(frozen[0]).fetch_one(pool).await.unwrap();
    assert_eq!(before_commit.as_deref(), Some("frozen-original"));
    barrier.commit().await.unwrap();
    assert!(cancellation.await.unwrap());
    sqlx::raw_sql("DROP TRIGGER pause_cancel_test ON logs; DROP FUNCTION pause_cancel_test()").execute(pool).await.unwrap();
    let committed: (i64, Option<String>) = sqlx::query_as("SELECT status_code, response_content FROM logs WHERE id = $1").bind(frozen[0]).fetch_one(pool).await.unwrap();
    assert_eq!(committed.0, 499);
    assert!(committed.1.as_deref().is_some_and(|body| body.contains("task-ok")));
    sqlx::raw_sql(&format!("CREATE FUNCTION fail_cancel_test() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected cancellation failure'; END $$; CREATE TRIGGER fail_cancel_test BEFORE UPDATE ON logs FOR EACH ROW WHEN (NEW.status_code = 499 AND OLD.id = {}) EXECUTE FUNCTION fail_cancel_test()", frozen[1])).execute(pool).await.unwrap();
    assert!(!Box::pin(super::settle::settle_user_cancelled_log(state, frozen[1], "task-fail", "cancel")).await);
    let failed: (i64, Option<String>) = sqlx::query_as("SELECT status_code, response_content FROM logs WHERE id = $1").bind(frozen[1]).fetch_one(pool).await.unwrap();
    assert_eq!(failed.0, 200);
    assert!(failed.1.as_deref().is_some_and(|body| body.contains("task-fail")));
    sqlx::raw_sql("DROP TRIGGER fail_cancel_test ON logs; DROP FUNCTION fail_cancel_test()").execute(pool).await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_fal_actual_reference_tokens_settle_once() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let db_name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(db_name.starts_with("merchant_goal_reserve_") || db_name == "merchant_goal_e2e_mock");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(6).connect(&url).await.unwrap();
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = current_schema() AND c.relkind IN ('r', 'p', 'v', 'm', 'f')").fetch_one(&pool).await.unwrap();
    assert_eq!(tables, 0, "the isolated merchant test database must be empty");
    let migration_pool = pool.clone();
    tokio::spawn(async move { Box::pin(crate::db::migrations::run_pg(&migration_pool)).await }).await.unwrap().unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('fal-owner', '906001', 'fal_owner', 'owner@fal.test', 'unused'), ('fal-user', '906002', 'fal_user', 'user@fal.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('fal-owner', 'FALTEST', 'Fal test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'fal-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, duration_rate, extended_config) VALUES ('fal-rule', 'duration', 'fal_ref_video', 0.08, '{}') RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('fal001', 'fal model', 'fal-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('fal001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'fal001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('fal-user', 'fal-token', -1) RETURNING id").fetch_one(&pool).await.unwrap();
    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    let id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('fal-user', $1, $2, 'fal001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "merchant-fal-e2e-receipts".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    sqlx::query("INSERT INTO settings (key, value) VALUES ('site_settings', '{\"default_timezone\":\"UTC\"}') ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value").execute(&pool).await.unwrap();
    crate::relay::relay_settings::put_cached_site_timezone("UTC");
    let result_mode = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let submit_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mock_submit_calls = submit_calls.clone();
    let mock_mode = result_mode.clone();
    let race_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mock_race_calls = race_calls.clone();
    let race_barrier = std::sync::Arc::new(tokio::sync::Barrier::new(2));
    let upstream = axum::Router::new()
        .route("/fal/submit", axum::routing::post(move |axum::Json(body): axum::Json<serde_json::Value>| { let calls = mock_submit_calls.clone(); async move {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(body["reference_image_urls"].as_array().map(Vec::len), Some(3));
            axum::Json(serde_json::json!({"request_id":"fal-submit-task", "status":"IN_QUEUE"}))
        }}))
        .route("/v1/tasks/{task_id}/status", axum::routing::get(|axum::extract::Path(task_id): axum::extract::Path<String>| async move { axum::Json(serde_json::json!({"status":"COMPLETED", "request_id":task_id})) }))
        .route("/v1/tasks/{task_id}", axum::routing::get(move || { let mode = mock_mode.clone(); let calls = mock_race_calls.clone(); let barrier = race_barrier.clone(); async move {
            use axum::response::IntoResponse;
            match mode.load(std::sync::atomic::Ordering::SeqCst) {
                4 => return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "result unavailable").into_response(),
                5 => return (axum::http::StatusCode::ACCEPTED, "{}").into_response(),
                6 => return (axum::http::StatusCode::OK, "{").into_response(),
                _ => {}
            }
            let mut result = serde_json::json!({"video":{"url":"https://example.test/result.mp4"}});
            match mode.load(std::sync::atomic::Ordering::SeqCst) { 1 => result["reference_tokens"] = serde_json::json!(-1), 2 => result["reference_tokens"] = serde_json::json!(5472), 3 => {
                result["reference_tokens"] = serde_json::json!(100000);
                if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 { tokio::time::timeout(std::time::Duration::from_secs(5), barrier.wait()).await.unwrap(); }
            }, _ => {} }
            axum::Json(result).into_response()
        }}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_url = format!("http://{}", listener.local_addr().unwrap());
    let upstream_server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap(); });
    let forward: i64 = sqlx::query_scalar("INSERT INTO forward_rules (name, rule_type, category, eid, config_json) VALUES ('fal-forward', 'custom', '视频', 'fal-forward', $1) RETURNING id")
        .bind(serde_json::json!({"target_type":"fal_video", "path_rewrite":{"old":"/v1/video/generations", "new":"/fal/submit"}, "poll_path":"/v1/tasks/${task_id}/status"}).to_string()).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE models SET forward_rule_ids = $1 WHERE id = $2").bind(serde_json::json!([forward]).to_string()).bind(model_id).execute(&pool).await.unwrap();
    let config: i64 = sqlx::query_scalar("INSERT INTO channel_configs (name, provider_type, base_url, api_key) VALUES ('fal-config', 'test', $1, '') RETURNING id").bind(&upstream_url).fetch_one(&pool).await.unwrap();
    let channel_id: i64 = sqlx::query_scalar("INSERT INTO channels (name, provider_type, base_url, api_key, preset_id, models, status) VALUES ('fal-channel', 'test', $1, '', $2, '[\"fal-model\"]', 1) RETURNING id").bind(&upstream_url).bind(config).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = sqlx::query_as("SELECT * FROM channels WHERE id = $1").bind(channel_id).fetch_one(&pool).await.unwrap();
    let (gift, held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "fal-user", "fal-model", 1.0, Some(id), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((gift, held), (1.0, 1.5));
    let features = crate::relay::usage_extractor::ExtractedFeatures { duration_seconds: Some(5.0), image_ref_count: Some(3), resolution: Some("768p".into()), ..Default::default() };
    let accepted = crate::relay::proxy::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token_row, "fal-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(id), usage: Default::default(), cost: held, pre_deducted: held, pre_deduct_gift: gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"fal-task"}"#.into()), upstream_req: None,
        detail: Some("任务冻结".into()), features: Some(features), time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(accepted)).await);
    sqlx::query("UPDATE logs SET forward_eid = 'fal-forward' WHERE id = $1").bind(id).execute(&pool).await.unwrap();
    let log: TaskRelayLogRow = sqlx::query_as(&format_task_relay_sql(&state, "id = ?")).bind(id).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE billing_rules SET duration_rate = 8 WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    let multipliers = std::collections::HashMap::new();
    let missing = serde_json::json!({"status":"succeeded"});
    assert!(!Box::pin(super::settle::settle_success(&state, &log, &missing.to_string(), &missing, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
    let before: (f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(&pool).await.unwrap();
    assert_eq!(before, (9.5, 0.0, 0, 0));
    let app = axum::Router::new().route("/v1/tasks/{task_id}", axum::routing::get(super::task_status))
        .route("/v1/video/generations", axum::routing::post(crate::relay::video::video_generations))
        .layer(axum::middleware::from_fn_with_state(state.clone(), crate::middleware::api_key_middleware)).with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let task_url = format!("http://{}/v1/tasks/fal-task", listener.local_addr().unwrap());
    let task_server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let frozen_before: (f64, f64, f64, f64, f64, f64, f64) = sqlx::query_as("SELECT l.cost, l.pre_deduct_gift, t.quota_used, t.daily_quota_used, c.quota_used, p.quota_used, u.balance FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id JOIN channels c ON c.id = l.channel_id JOIN channel_configs p ON p.id = l.channel_config_id WHERE l.id = $1").bind(id).fetch_one(&pool).await.unwrap();
    for mode in 4..=6 {
        result_mode.store(mode, std::sync::atomic::Ordering::SeqCst);
        let response = client.get(&task_url).bearer_auth("fal-token").send().await.unwrap();
        assert!(!response.status().is_success());
        let retained: (f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(retained, before);
        let frozen_after: (f64, f64, f64, f64, f64, f64, f64) = sqlx::query_as("SELECT l.cost, l.pre_deduct_gift, t.quota_used, t.daily_quota_used, c.quota_used, p.quota_used, u.balance FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id JOIN channels c ON c.id = l.channel_id JOIN channel_configs p ON p.id = l.channel_config_id WHERE l.id = $1").bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(frozen_after, frozen_before);
    }
    for mode in 0..=1 {
        result_mode.store(mode, std::sync::atomic::Ordering::SeqCst);
        let response = client.get(&task_url).bearer_auth("fal-token").send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
        let retained: (f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(retained, before);
    }
    let result = serde_json::json!({"status":"succeeded", "reference_tokens":5472});
    sqlx::raw_sql("CREATE FUNCTION test_fal_reject_event() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected fal event failure'; END $$; CREATE TRIGGER test_fal_reject_event BEFORE INSERT ON mc_profit_events FOR EACH ROW EXECUTE FUNCTION test_fal_reject_event()").execute(&pool).await.unwrap();
    assert!(!Box::pin(super::settle::settle_success(&state, &log, &result.to_string(), &result, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
    let rolled_back: (f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(&pool).await.unwrap();
    assert_eq!(rolled_back, before);
    sqlx::raw_sql("DROP TRIGGER test_fal_reject_event ON mc_profit_events; DROP FUNCTION test_fal_reject_event()").execute(&pool).await.unwrap();
    result_mode.store(2, std::sync::atomic::Ordering::SeqCst);
    let response = client.get(&task_url).bearer_auth("fal-token").send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap();
    assert_eq!(status, reqwest::StatusCode::OK, "{body}");
    let repeated = client.get(&task_url).bearer_auth("fal-token").send().await.unwrap();
    assert_eq!(repeated.status(), reqwest::StatusCode::OK);
    assert!(!Box::pin(super::settle::settle_success(&state, &log, &result.to_string(), &result, "mock", &channel, 0, Some(&model), &multipliers, None)).await);
    let after: (f64, f64, f64, f64, i64, i64, String) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), l.billing_features FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(id).fetch_one(&pool).await.unwrap();
    assert_eq!((after.0, after.1, after.2, after.3, after.4, after.5), (9.78624, 0.57248, 0.64128, 0.64128, 1, 1));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&after.6).unwrap()["fal_reference_tokens"], 5472);
    let event: (f64, f64, f64) = sqlx::query_as("SELECT charge, base_cost, profit FROM mc_profit_events WHERE source_log_id = $1").bind(id).fetch_one(&pool).await.unwrap();
    assert_eq!(event, (0.64128, 0.42752, crate::api::plugins::merchant_center::pricing::cash_profit_exact(0.64128, 0.42752, 0.42752).unwrap()));
    sqlx::query("UPDATE billing_rules SET duration_rate = 0.08 WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, gift_balance, timezone) VALUES ('fal-extra', '906003', 'fal_extra', 'extra@fal.test', 'unused', $1, 10, 1, 'UTC')").bind(merchant).execute(&pool).await.unwrap();
    let extra_token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('fal-extra', 'fal-extra-token', -1) RETURNING id").fetch_one(&pool).await.unwrap();
    let extra_token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(extra_token).fetch_one(&pool).await.unwrap();
    let extra_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('fal-extra', $1, $2, 'fal001', 0, 0) RETURNING id").bind(merchant).bind(extra_token).fetch_one(&pool).await.unwrap();
    let (extra_gift, extra_held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "fal-extra", "fal-model", 1.0, Some(extra_id), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((extra_gift, extra_held), (1.0, 1.5));
    let extra_features = crate::relay::usage_extractor::ExtractedFeatures { duration_seconds: Some(5.0), image_ref_count: Some(3), resolution: Some("768p".into()), ..Default::default() };
    let extra_accepted = crate::relay::proxy::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &extra_token_row, "fal-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(extra_id), usage: Default::default(), cost: extra_held, pre_deducted: extra_held, pre_deduct_gift: extra_gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"fal-extra-task"}"#.into()), upstream_req: None,
        detail: Some("任务冻结".into()), features: Some(extra_features), time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(extra_accepted)).await);
    sqlx::query("UPDATE logs SET forward_eid = 'fal-forward' WHERE id = $1").bind(extra_id).execute(&pool).await.unwrap();
    result_mode.store(3, std::sync::atomic::Ordering::SeqCst);
    let extra_url = task_url.replace("fal-task", "fal-extra-task");
    let first = client.get(&extra_url).bearer_auth("fal-extra-token").send();
    let second = client.get(&extra_url).bearer_auth("fal-extra-token").send();
    let (first, second) = tokio::join!(first, second);
    let first = first.unwrap(); let second = second.unwrap();
    assert_eq!(race_calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert!(first.status() == reqwest::StatusCode::OK || second.status() == reqwest::StatusCode::OK);
    assert!([reqwest::StatusCode::OK, reqwest::StatusCode::CONFLICT].contains(&first.status()));
    assert!([reqwest::StatusCode::OK, reqwest::StatusCode::CONFLICT].contains(&second.status()));
    assert_eq!(client.get(&extra_url).bearer_auth("fal-extra-token").send().await.unwrap().status(), reqwest::StatusCode::OK);
    let extra: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(extra_id).fetch_one(&pool).await.unwrap();
    assert_eq!(extra, (7.52288, 0.0, 3.47712, 3.47712, 1, 1));
    let extra_event: (f64, f64, f64) = sqlx::query_as("SELECT charge, base_cost, profit FROM mc_profit_events WHERE source_log_id = $1").bind(extra_id).fetch_one(&pool).await.unwrap();
    assert_eq!(extra_event, (3.47712, 2.31808, crate::api::plugins::merchant_center::pricing::cash_profit_exact(3.47712, 2.31808, 1.0).unwrap()));
    sqlx::query("UPDATE billing_rules SET extended_config = $1 WHERE id = $2").bind(r#"{"merchant_output_rates":{"480p":0.05,"768p":0.08,"1080p":0.16}}"#).bind(rule).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, gift_balance, timezone) VALUES ('fal-1080', '906005', 'fal_1080', '1080@fal.test', 'unused', $1, 10, 1, 'UTC')").bind(merchant).execute(&pool).await.unwrap();
    let hd_token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('fal-1080', 'fal-1080-token', -1) RETURNING id").fetch_one(&pool).await.unwrap();
    let hd_token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(hd_token).fetch_one(&pool).await.unwrap();
    let hd_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('fal-1080', $1, $2, 'fal001', 0, 0) RETURNING id").bind(merchant).bind(hd_token).fetch_one(&pool).await.unwrap();
    let (hd_gift, hd_held) = Box::pin(crate::relay::proxy::pre_deduct(&state, "fal-1080", "fal-model", 1.0, Some(hd_id), false, false, merchant, Some(&model))).await.unwrap();
    let hd_features = crate::relay::usage_extractor::ExtractedFeatures { duration_seconds: Some(5.0), image_ref_count: Some(3), resolution: Some("1080p".into()), ..Default::default() };
    let hd_accepted = crate::relay::proxy::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &hd_token_row, "fal-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(hd_id), usage: Default::default(), cost: hd_held, pre_deducted: hd_held, pre_deduct_gift: hd_gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"fal-1080-task"}"#.into()), upstream_req: None,
        detail: Some("任务冻结".into()), features: Some(hd_features), time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    assert!(Box::pin(crate::relay::proxy::record_and_bill_inner(hd_accepted)).await);
    sqlx::query("UPDATE logs SET forward_eid = 'fal-forward' WHERE id = $1").bind(hd_id).execute(&pool).await.unwrap();
    sqlx::query("UPDATE billing_rules SET extended_config = $1 WHERE id = $2").bind(r#"{"merchant_output_rates":{"480p":0.05,"768p":0.08,"1080p":0.5}}"#).bind(rule).execute(&pool).await.unwrap();
    result_mode.store(2, std::sync::atomic::Ordering::SeqCst);
    let hd_url = task_url.replace("fal-task", "fal-1080-task");
    let response = client.get(&hd_url).bearer_auth("fal-1080-token").send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
    let hd: (f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(hd_id).fetch_one(&pool).await.unwrap();
    assert_eq!(hd, (9.58624, 0.17248, 1.24128, 1.24128, 1));
    sqlx::query("UPDATE billing_rules SET extended_config = '{}' WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, gift_balance, timezone) VALUES ('fal-retry', '906007', 'fal_retry', 'retry@fal.test', 'unused', $1, 10, 1, 'UTC')").bind(merchant).execute(&pool).await.unwrap();
    let retry_token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('fal-retry', 'fal-retry-token', -1) RETURNING id").fetch_one(&pool).await.unwrap();
    let retry_token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(retry_token).fetch_one(&pool).await.unwrap();
    let retry_id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('fal-retry', $1, $2, 'fal001', 0, 0) RETURNING id").bind(merchant).bind(retry_token).fetch_one(&pool).await.unwrap();
    let retry = |body: &'static str| crate::relay::proxy::pre_deduct_or_intercept(&state, &retry_token_row, &channel, "fal-model", 1.0, "/v1/videos", std::time::Instant::now(), 0, "{}", body, None, Some(retry_id), Some(&model), Some("视频"), merchant);
    assert_eq!(Box::pin(retry(r#"{"resolution":"768p"}"#)).await.unwrap(), (1.0, 1.5));
    sqlx::query("UPDATE billing_rules SET extended_config = $1 WHERE id = $2").bind(r#"{"merchant_output_rates":{"480p":0.05,"768p":0.08,"1080p":0.16}}"#).bind(rule).execute(&pool).await.unwrap();
    assert!(matches!(Box::pin(retry(r#"{"resolution":"1080p"}"#)).await, Err(crate::error::AppError::BadRequest(_))));
    let retry_state: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(retry_id).fetch_one(&pool).await.unwrap();
    assert_eq!(retry_state, (9.5, 0.0, 1.5, 0, 1));
    sqlx::query("UPDATE billing_rules SET extended_config = '{}' WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    if std::env::var("MERCHANT_FAL_SUBMIT_TEST").as_deref() == Ok("fal-video") {
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, gift_balance, timezone) VALUES ('fal-submit', '906004', 'fal_submit', 'submit@fal.test', 'unused', $1, 20, 1, 'UTC')").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, quota_limit, last_used_at) VALUES ('fal-submit', 'fal-submit-token', -1, now())").execute(&pool).await.unwrap();
        result_mode.store(2, std::sync::atomic::Ordering::SeqCst);
        let submit_url = task_url.replace("/tasks/fal-task", "/video/generations");
        let request = serde_json::json!({"model":"fal-model", "duration":5, "resolution":"1080p", "prompt":"test", "image_urls":["https://example.test/a.png", "https://example.test/b.png", "https://example.test/c.png"]});
        let denied = client.post(&submit_url).bearer_auth("fal-submit-token").json(&request).send().await.unwrap();
        let status = denied.status(); let body = denied.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(submit_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        let denied_state: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, l.is_completed, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = 'fal-submit' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(denied_state, (20.0, 1.0, 0.0, 400, 1, 0));
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("UPDATE billing_rules SET extended_config = $1 WHERE id = $2").bind(r#"{"merchant_output_rates":{"480p":0.05,"768p":0.08,"1080p":0.16}}"#).bind(rule).execute(&mut *writer).await.unwrap();
        let submitting = { let client = client.clone(); let submit_url = submit_url.clone(); let request = request.clone(); tokio::spawn(async move { client.post(&submit_url).bearer_auth("fal-submit-token").json(&request).send().await.unwrap() }) };
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM billing_rules WHERE id = % FOR SHARE%')").fetch_one(&pool).await.unwrap();
            if waiting { break; } tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.unwrap();
        assert_eq!(submit_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        writer.commit().await.unwrap();
        let response = submitting.await.unwrap();
        let status = response.status(); let body = response.text().await.unwrap(); assert!(status.is_success(), "{status}: {body}");
        assert_eq!(submit_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let submitted: (i64, String, f64, i64, String) = sqlx::query_as("SELECT id, task_id, cost, is_completed, billing_features FROM logs WHERE user_id = 'fal-submit' ORDER BY id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!((submitted.1.as_str(), submitted.2, submitted.3), ("fal-submit-task", 7.5, 0));
        let snapshot: serde_json::Value = serde_json::from_str(&submitted.4).unwrap();
        assert_eq!(snapshot["image_ref_count"], 3); assert_eq!(snapshot["duration_seconds"], 5.0);
        assert_eq!(snapshot["locked_merchant_rule"]["rule"]["extended_config"].as_str().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).unwrap()["merchant_output_rates"]["1080p"], 0.16);
        sqlx::query("UPDATE billing_rules SET extended_config = '{}' WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
        let poll_url = task_url.replace("fal-task", &submitted.1);
        let response = client.get(&poll_url).bearer_auth("fal-submit-token").send().await.unwrap();
        let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        let settled: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(submitted.0).fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (18.924224, 0.834496, 1.24128, 1, 1));
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, gift_balance, timezone) VALUES ('fal-revoke', '906006', 'fal_revoke', 'revoke@fal.test', 'unused', $1, 20, 1, 'UTC')").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, quota_limit, last_used_at) VALUES ('fal-revoke', 'fal-revoke-token', -1, now())").execute(&pool).await.unwrap();
        sqlx::query("UPDATE billing_rules SET extended_config = $1 WHERE id = $2").bind(r#"{"merchant_output_rates":{"480p":0.05,"768p":0.08,"1080p":0.16}}"#).bind(rule).execute(&pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("UPDATE billing_rules SET extended_config = '{}' WHERE id = $1").bind(rule).execute(&mut *writer).await.unwrap();
        let submitting = { let client = client.clone(); let submit_url = submit_url.clone(); let request = request.clone(); tokio::spawn(async move { client.post(&submit_url).bearer_auth("fal-revoke-token").json(&request).send().await.unwrap() }) };
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM billing_rules WHERE id = % FOR SHARE%')").fetch_one(&pool).await.unwrap();
            if waiting { break; } tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.unwrap();
        assert_eq!(submit_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        writer.commit().await.unwrap();
        let response = submitting.await.unwrap(); let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{body}");
        let denied: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.status_code, l.is_completed, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = 'fal-revoke' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(denied, (20.0, 1.0, 0.0, 400, 1, 0));
        assert_eq!(submit_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
    task_server.abort(); upstream_server.abort();
}

#[test]
fn test_ensure_client_async_failed_running_snapshot_never_leaks() {
    // 处理中快照（合法 JSON 但无任何错误字段，如管理员强制结束退款后的旧轮询体）：
    // 绝不允许整段 JSON 泄漏进 error.message，必须收口为默认英文短文案 + failed 终态体
    let running = r#"{"created_at":1795768097,"draft":false,"id":"cgt-20261127082809-2hw14","model":"artssdance-2-0-pro-260801","output_format":"mp4","priority":0,"service_tier":"default","status":"running","updated_at":1795768149}"#;
    let out = ensure_client_async_failed(
        "/v1/video/generations/cgt-9",
        "视频",
        "cgt-9",
        "",
        running,
        Some(499),
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["id"], "cgt-9");
    assert_eq!(v["status"], "failed");
    assert_eq!(v["error"]["code"], "499");
    assert_eq!(v["error"]["message"], "Generation failed");

    // 对照：真实失败体的结构化错误字段必须原样保留（不受收口影响）
    let failed = r#"{"id":"up-7","status":"failed","error":{"code":"429","message":"rate limit exceeded"}}"#;
    let out2 = ensure_client_async_failed(
        "/v1/video/generations/cgt-9",
        "视频",
        "cgt-9",
        "",
        failed,
        Some(429),
    );
    let v2: serde_json::Value = serde_json::from_str(&out2).unwrap();
    assert_eq!(v2["id"], "cgt-9");
    assert_eq!(v2["status"], "failed");
    assert_eq!(v2["error"]["code"], "429");
    assert_eq!(v2["error"]["message"], "rate limit exceeded");
}

#[test]
fn test_classify_poll_body_status_api_error_retries_while_task_error_settles() {
    // 1. 腾讯云 HTTP 200 接口/系统级错误（Response.Error = InternalError，无任务 Status）：必须返回 Err 走轮询重试，绝不立即失败退费
    let tc_internal_err: serde_json::Value = serde_json::from_str(
        r#"{
            "Response": {
                "Error": {
                    "Code": "InternalError",
                    "Message": "begin complex task failed"
                },
                "RequestId": "51c38843-0c8b-4f52-8a7f-9d52b5ca0c8"
            }
        }"#,
    )
    .unwrap();
    let res = classify_poll_body_status(&tc_internal_err);
    assert_eq!(
        res,
        Err((500, "begin complex task failed".to_string())),
        "腾讯云 Response.Error (InternalError) 属于接口/系统级错误，必须走轮询重试而非立即退款"
    );

    // 2. 腾讯云其他无任务状态的接口级报错（如 FailedOperation）：同样兜底收敛为 502 可重试，绝不误退费
    let tc_other_api_err: serde_json::Value = serde_json::from_str(
        r#"{"Response":{"Error":{"Code":"FailedOperation","Message":"service temporarily busy"},"RequestId":"req-2"}}"#,
    )
    .unwrap();
    let (code_other, _) = classify_poll_body_status(&tc_other_api_err).unwrap_err();
    assert_eq!(code_other, 502);

    // 3. 腾讯云任务本身的失败（Status="FINISH" 且 AigcVideoTask.ErrCode != 0）：属于任务的 Error，正常返回 Ok("failed") 立即结案退费
    let tc_task_failed: serde_json::Value = serde_json::from_str(
        r#"{
            "Response": {
                "TaskType": "AigcVideoTask",
                "Status": "FINISH",
                "AigcVideoTask": {
                    "TaskId": "1250000000-AigcVideoTask-00000000000000000000000000000001t",
                    "Status": "FINISH",
                    "ErrCode": 40001,
                    "Message": "invalid input frame"
                },
                "RequestId": "req-3"
            }
        }"#,
    )
    .unwrap();
    assert_eq!(
        classify_poll_body_status(&tc_task_failed).as_deref(),
        Ok("failed")
    );
}

#[test]
fn tkeapi_poll_path_from_submit_maps_native_and_keeps_default() {
    assert_eq!(
        tkeapi_poll_path_from_submit("/api/v3/contents/generations/tasks"),
        Some("/api/v3/contents/generations/tasks/${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/compatible/ark/api/v3/contents/generations/tasks"),
        Some("/compatible/ark/api/v3/contents/generations/tasks/${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/v2/generations"),
        Some("/v2/generations/${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/text-to-video/kling-v3"),
        Some("/tasks?task_ids=${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/draft-to-video/kling-4.5"),
        Some("/tasks?task_ids=${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/v2/video_generation"),
        Some("/v2/query/video_generation/${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/ent/v2/img2video"),
        Some("/ent/v2/tasks/${task_id}/creations")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/api/v1/services/aigc/video-generation/video-synthesis"),
        Some("/api/v1/tasks/${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/api/v1/tools/enhance-video"),
        Some("/api/v1/tasks/${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/api/v1/tools/video-depth?foo=1"),
        Some("/api/v1/tasks/${task_id}")
    );
    assert_eq!(
        tkeapi_poll_path_from_submit("/v1/generate"),
        Some("/v1/task/${task_id}")
    );
    // OpenAI 兼容入口返回 None，沿用默认 /v1/tasks/${task_id}
    assert_eq!(tkeapi_poll_path_from_submit("/v1/video/generations"), None);
}

#[test]
fn magi_poll_path_from_submit_restores_exact_protocol() {
    let magi_poll_path_from_submit = |endpoint: &str, task_id: &str| {
        magi_submit_path(endpoint).map(|path| format!("{path}/{task_id}"))
    };

    assert_eq!(
        magi_poll_path_from_submit("/v1/video/generations|/miga/v2/generations", "t-1").as_deref(),
        Some("/miga/v2/generations/t-1")
    );
    assert_eq!(
        magi_poll_path_from_submit(
            "/v1/video/generations|/miga/compatible/ark/api/v3/contents/generations/tasks",
            "t-2"
        )
        .as_deref(),
        Some("/miga/compatible/ark/api/v3/contents/generations/tasks/t-2")
    );
    assert_eq!(
        magi_poll_path_from_submit("/v2/generations|/v2/generations/", "t-3").as_deref(),
        Some("/v2/generations/t-3")
    );
    assert_eq!(magi_poll_path_from_submit("/v2/generations", "t-4"), None);
}

#[test]
fn upstream_path_from_url_restores_exact_submit_route() {
    for (url, expected) in [
        (
            "https://platform.example.invalid/api/v3/contents/generations/tasks",
            Some("/api/v3/contents/generations/tasks"),
        ),
        (
            "https://platform.example.invalid/magi/v2/generations",
            Some("/magi/v2/generations"),
        ),
        (
            "https://api.dmc.test/miga/compatible/ark/api/v3/contents/generations/tasks/?foo=1",
            Some("/miga/compatible/ark/api/v3/contents/generations/tasks"),
        ),
        ("/v2/generations/", Some("/v2/generations")),
        ("https://platform.example.invalid", None),
        ("https://vod.tencentcloudapi.com/", None),
        ("", None),
    ] {
        assert_eq!(upstream_path_from_url(url), expected, "url={url}");
    }
}

#[test]
fn media_protocol_category_dispatches_by_endpoint() {
    assert_eq!(media_protocol_category("媒体工具", "/v1/images/generations"), "图片");
    assert_eq!(media_protocol_category("媒体工具", "/api/v1/tools-sync/enhance-image"), "图片");
    assert_eq!(media_protocol_category("媒体工具", "/v1/video/generations"), "视频");
    assert_eq!(media_protocol_category("媒体工具", "/api/v1/tools/enhance-video"), "视频");
    assert_eq!(media_protocol_category("媒体工具", "/v1/audio/generations"), "音频");
    assert_eq!(media_protocol_category("封装", "/api/v1/tools-sync/remove-image-background"), "图片");
    assert_eq!(media_protocol_category("图片", "/v1/video/generations"), "图片");
    assert_eq!(
        category_to_entry_path("媒体工具", "/v1/images/generations"),
        "/v1/images/generations"
    );
    assert_eq!(
        category_to_entry_path("媒体工具", "/api/v1/tools/video-depth"),
        "/v1/video/generations"
    );
}

#[test]
fn async_settlement_quota_deltas_respect_per_target_billing_mode() {
    use super::settle::compute_async_quota_deltas;

    // 1. 冻结 5.0，折后实付 4.0，模型原价 8.0：
    //    令牌(折后0) 退 1.0 (净 4.0)；渠道分组(原价1) 补 3.0 (净 8.0)；上游配置(原价1) 补 3.0 (净 8.0)
    let (tok_d, ch_d, cfg_d) = compute_async_quota_deltas(false, 4.0, 8.0, 5.0, 0, 1, 1);
    assert!((tok_d - (-1.0)).abs() < 1e-6);
    assert!((ch_d - 3.0).abs() < 1e-6);
    assert!((cfg_d - 3.0).abs() < 1e-6);
    assert!(((5.0 + tok_d) - 4.0).abs() < 1e-6);
    assert!(((5.0 + ch_d) - 8.0).abs() < 1e-6);
    assert!(((5.0 + cfg_d) - 8.0).abs() < 1e-6);

    // 2. 折后实付恰好等于冻结额 (apply_balance == 0.0)，但模型原价为 10.0：
    //    原价模式目标仍必须精准补记 +5.0，不可因 apply_balance == 0 被短路漏记
    let (tok_d, ch_d, cfg_d) = compute_async_quota_deltas(false, 5.0, 10.0, 5.0, 1, 0, 1);
    assert!((tok_d - 5.0).abs() < 1e-6);
    assert!((ch_d - 0.0).abs() < 1e-6);
    assert!((cfg_d - 5.0).abs() < 1e-6);

    // 3. 默认全折后价模式：与历史行为 100% 一致
    let (tok_d, ch_d, cfg_d) = compute_async_quota_deltas(false, 3.25, 10.0, 5.0, 0, 0, 0);
    assert!((tok_d - (-1.75)).abs() < 1e-6);
    assert!((ch_d - (-1.75)).abs() < 1e-6);
    assert!((cfg_d - (-1.75)).abs() < 1e-6);

    // 4. 按次卡券异步任务（冻结记 0.0）：仅豁免令牌金额配额(0.0)，渠道分组与上游配置按各自口径补记折后价(4.0)或模型原价(8.0)
    let (tok_d, ch_d, cfg_d) = compute_async_quota_deltas(true, 4.0, 8.0, 0.0, 1, 0, 1);
    assert!((tok_d - 0.0).abs() < 1e-6);
    assert!((ch_d - 4.0).abs() < 1e-6);
    assert!((cfg_d - 8.0).abs() < 1e-6);
}

#[test]
fn temp_req_context_tag_and_retry_exclude_accumulation() {
    use super::runner::{push_retry_exclude, retry_tag_state};
    use crate::relay::proxy::{attach_plugin_tag_fields, tag_has_temp_req_context, upstream_model_from_plugin_tag};

    // 1. 临时上下文标记注入兼容空串、已有对象与非 JSON 字符串
    assert_eq!(attach_plugin_tag_fields(Some(r#"{"la":1}"#), false, None), None);
    let t_empty = attach_plugin_tag_fields(None, true, None).unwrap();
    assert!(tag_has_temp_req_context(Some(&t_empty)));

    let t_merge =
        attach_plugin_tag_fields(Some(r#"{"la":1,"upstream_task":"t1"}"#), true, Some("ep-mapped")).unwrap();
    assert!(tag_has_temp_req_context(Some(&t_merge)));
    let v: serde_json::Value = serde_json::from_str(&t_merge).unwrap();
    assert_eq!(v["la"], 1);
    assert_eq!(v["upstream_task"], "t1");
    assert_eq!(v["rc_tmp"], 1);
    assert_eq!(upstream_model_from_plugin_tag(&t_merge).as_deref(), Some("ep-mapped"));
    assert_eq!(upstream_model_from_plugin_tag(r#"{"la": 1, "upstream_model": "ep-pg"}"#).as_deref(), Some("ep-pg"));
    assert_eq!(upstream_model_from_plugin_tag(&t_empty), None);

    // 2. 异步重试计数器（兼容旧 adr）与累积排除子渠列表去重
    let (_, prev_legacy, excl_legacy) = retry_tag_state(r#"{"adr":1}"#);
    assert_eq!(prev_legacy, 1);
    assert!(excl_legacy.is_empty());

    let (_, prev, mut excl) = retry_tag_state(
        r#"{"afr":2,"afr_excl":["ha_group_1_config_10","ha_group_1_config_11"],"rc_tmp":1}"#,
    );
    assert_eq!(prev, 2);
    push_retry_exclude(&mut excl, Some("ha_group_1_config_11"));
    push_retry_exclude(&mut excl, Some("ha_group_1_config_12"));
    assert_eq!(
        excl,
        vec![
            "ha_group_1_config_10",
            "ha_group_1_config_11",
            "ha_group_1_config_12"
        ]
    );

    // 样片二阶段 JSON 精准识别（统一 SSOT extract_draft_task_id：空字符串 / null 不误判为样片）
    use crate::relay::forward::extract_draft_task_id;
    assert!(extract_draft_task_id(&serde_json::json!({"draft_task_id": ""})).is_none());
    assert!(extract_draft_task_id(&serde_json::json!({"draft_task_id": null})).is_none());
    assert!(extract_draft_task_id(&serde_json::json!({"draft_id": "  "})).is_none());
    assert_eq!(extract_draft_task_id(&serde_json::json!({"draft_task_id": "cgt-1"})), Some("cgt-1"));
    assert_eq!(extract_draft_task_id(&serde_json::json!({"draft_id": "189000000000000001"})), Some("189000000000000001"));
    assert_eq!(
        extract_draft_task_id(&serde_json::json!({"content": [{"type": "draft_task", "draft_task": {"id": "cgt-2"}}]})),
        Some("cgt-2")
    );

    // 3. 后台切渠重提系统回调地址还原：优先复用首发反代 Host，无 cb_base 时保持原有兜底
    let mut cb_tag = serde_json::json!({});
    let mut hdrs = axum::http::HeaderMap::new();
    hdrs.insert("host", "api.demo-relay.com:8443".parse().unwrap());
    crate::relay::vendor_callback::stash_cb_in_plugin_tag(&mut cb_tag, "https://client.app/cb", &hdrs);
    let retry_cb = crate::relay::vendor_callback::system_callback_url(
        42,
        None,
        cb_tag["cb_base"].as_str(),
        "secret",
    );
    assert!(retry_cb.contains("api.demo-relay.com:8443/api/v1/relay/vendor-callback/42?sig="));
}

#[test]
fn test_poll_transport_error_never_classifies_as_400() {
    for (msg, expected) in [
        ("请求渠道失败: error sending request for url (http://***/api/v1/tasks/123)", 502),
        ("请求渠道失败: error sending request for url (http://***): tcp connect error: connection refused", 504),
        ("请求渠道失败: error sending request for url (http://***): operation timed out", 504),
        ("请求渠道失败: error sending request for url (http://***): dns error: failed to lookup address", 502),
    ] {
        assert_eq!(PollReqErr::transport(msg.into()).classify(), (expected, true));
    }
}

#[test]
fn test_merge_kling_draft_id_tag() {
    use super::settle::merge_kling_draft_id_tag;

    // 1. 可灵官方 480p 产物 id 不同于 task_id 且保留既有 plugin_tag 键
    let resp_480 = serde_json::json!({
        "code": 0,
        "data": [{
            "id": "893605946402811985",
            "status": "succeeded",
            "outputs": [{ "type": "video", "id": "959936926239691806", "expires_at": 1796781696000i64 }]
        }]
    });
    let merged = merge_kling_draft_id_tag(
        r#"{"upstream_task":"893605946402811985","la":1}"#,
        "189000000000000001",
        &resp_480,
        Some("480p"),
    )
    .expect("should record draft_id");
    let v: serde_json::Value = serde_json::from_str(&merged).unwrap();
    assert_eq!(v["draft_id"], "959936926239691806");
    assert_eq!(v["upstream_task"], "893605946402811985");
    assert_eq!(v["la"], 1);
    assert!(merge_kling_draft_id_tag("{}", "189000000000000001", &resp_480, None).is_some());

    // 2. outputs[0].id 与 log_task_id 一致（如 LoopToken）已可按 task_id 命中，不冗余写库
    let resp_same = serde_json::json!({
        "data": [{ "outputs": [{ "id": "vt_123" }] }]
    });
    assert!(merge_kling_draft_id_tag("{}", "vt_123", &resp_same, Some("480p")).is_none());

    // 3. 1080p 正片无 expires_at 时跳过，避免无用写入
    let resp_1080 = serde_json::json!({
        "data": [{ "outputs": [{ "type": "video", "id": "959936926239691806" }] }]
    });
    assert!(
        merge_kling_draft_id_tag("{}", "893605946402811985", &resp_1080, Some("1080p")).is_none()
    );
}

#[test]
fn adaptive_duration_probe_triggers_only_when_needed() {
    use super::settle::build_poll_settlement_features;

    let no_dur = serde_json::json!({ "id": "r1", "status": "succeeded", "data": [{ "video_url": "https://cdn.example.com/v.mp4" }] });
    let ark_5 = serde_json::json!({ "id": "c5", "status": "succeeded", "duration": 5 });
    let ark_12 = serde_json::json!({ "id": "c12", "status": "succeeded", "duration": 12 });
    let magi_15 = serde_json::json!({ "id": "g15", "status": "succeeded", "output": { "videoUrl": "https://cdn.example.com/v.mp4", "duration": 15 } });
    let adaptive = r#"{"duration_seconds":-1.0}"#;

    for (bf, resp, cat, exp_dur, exp_probe) in [
        (r#"{"duration_seconds":6.0}"#, &no_dur, "视频", Some(6.0), false),
        (adaptive, &ark_5, "视频", Some(5.0), false),
        (adaptive, &ark_12, "视频", Some(12.0), false),
        (adaptive, &magi_15, "视频", Some(15.0), false),
        ("", &no_dur, "视频", Some(5.0), false),
        (adaptive, &no_dur, "视频", Some(5.0), true),
        (adaptive, &no_dur, "图片", Some(-1.0), false),
    ] {
        let (feat, need_probe) = build_poll_settlement_features(bf, resp, "", cat, true);
        assert_eq!((feat.duration_seconds, need_probe), (exp_dur, exp_probe));
    }
}

#[test]
fn category_to_entry_path_routes_3d() {
    use super::types::category_to_entry_path;

    assert_eq!(category_to_entry_path("3D", ""), "/v1/3d/generations");
    assert_eq!(
        category_to_entry_path("3d", "/api/v3/contents/generations/tasks"),
        "/v1/3d/generations"
    );
}

#[test]
fn json_poll_response_sets_no_store_cache_control() {
    let resp = super::types::json_poll_response(r#"{"id":"g1"}"#.to_string());
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    assert_eq!(
        resp.headers().get(axum::http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("application/json")
    );
    assert_eq!(
        resp.headers().get(axum::http::header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
}
