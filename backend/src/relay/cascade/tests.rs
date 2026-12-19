/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 级联模块全部单元测试（统一归集于 `cascade/tests.rs`）。

use super::backoff::{
    cascade_check_s2_should_resubmit, cascade_check_s2_stale, cascade_s2_backoff_secs,
    classify_s2_err, s2_melt_key, S2_HOLD_WINDOW_SECS,
};
use super::format::cascade_scrub_plugin_tag_for_user;
use super::s1::{cascade_crop_rect, resolve_cascade_transcode_480p};
use super::stage2::{cascade_upstream_req_combined, preserve_s2_retry_trace};
use super::usage::{apply_s1_res_mul_with_plan, decide_pixel_plan, seedance_area, PixelPlan};
use super::*;
use crate::relay::forward;
use std::collections::HashMap;

#[cfg(feature = "plugin_volcengine_enhance")]
use crate::models::Channel;

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_cascade_submission_pricing_keeps_exact_multiplier() {
    let mut resolved = super::forward::ResolvedForward::default();
    resolved.res_mul.insert("720p".into(), 1.0000000009);
    assert_eq!(super::merchant_cascade_pricing_at_submission(&resolved, "720", "480p", true).unwrap(), serde_json::json!({"resolution":"720p", "multiplier":1.0000000009}));
    assert_eq!(super::merchant_cascade_pricing_at_submission(&resolved, "1080p", "720p", true).unwrap(), serde_json::json!({"resolution":"1080p", "multiplier":1.0}));
    resolved.res_mul.insert("720p".into(), f64::NAN);
    assert!(super::merchant_cascade_pricing_at_submission(&resolved, "720p", "480p", true).is_err());
    resolved.res_mul.clear();
    resolved.invalid_res_mul_keys = Some(vec!["720p".into()]);
    assert!(super::merchant_cascade_pricing_at_submission(&resolved, "720", "480p", true).is_err());
    resolved.invalid_res_mul_keys = None;
    assert!(super::merchant_cascade_pricing_at_submission(&resolved, "720p", "480p", true).is_err());
    let tag = r#"{"cascade":{"resolution":"720","merchant_pricing":{"resolution":"720p","multiplier":1.5}}}"#;
    let features = r#"{"locked_cascade_pricing":{"resolution":"720p","multiplier":1.5}}"#;
    resolved.is_cascade = true;
    resolved.res_mul.insert("720p".into(), 2.0);
    super::restore_merchant_cascade_pricing(7, features, tag, &mut resolved).unwrap();
    assert_eq!(super::forward::lookup_res_mul(&resolved.res_mul, "720p"), 1.5);
    assert!(super::restore_merchant_cascade_pricing(7, "{}", tag, &mut resolved).is_err());
    assert!(super::restore_merchant_cascade_pricing(7, features, r#"{"cascade":{"resolution":"720p","merchant_pricing":{"resolution":"720p","multiplier":2.0}}}"#, &mut resolved).is_err());
    resolved.is_cascade = false;
    assert!(super::restore_merchant_cascade_pricing(7, features, tag, &mut resolved).is_err());
    resolved.is_cascade = true;
    assert!(super::restore_merchant_cascade_pricing(7, "{}", "{}", &mut resolved).is_err());
    assert!(super::restore_merchant_cascade_pricing(0, "{}", "{}", &mut resolved).is_ok());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_cascade_restores_submitted_crop_before_and_after_s2() {
    let mut accepted = forward::ResolvedForward {
        is_cascade: true,
        crop_480p: true,
        cascade_token_mode: "pixel".into(),
        ..Default::default()
    };
    accepted.crop_coords_720p.insert("16:9".into(), (4, 0, 1284, 720));
    let s1 = serde_json::json!({"ratio":"16:9"});
    for (timing, enabled, expected) in [
        ("pre", true, Some((2, 6, 862, 490))),
        ("post", true, Some((4, 0, 1284, 720))),
        ("post", false, None),
    ] {
        accepted.crop_480p = enabled;
        accepted.crop_timing = timing.into();
        let pricing = merchant_cascade_pricing_at_submission(&accepted, "720p", "480p", true).unwrap();
        let mut tag = serde_json::json!({"cascade":{"resolution":"720p","token_mode":"pixel","merchant_pricing":pricing}});
        let features = serde_json::json!({"locked_cascade_pricing":pricing}).to_string();
        let mut live = forward::ResolvedForward {
            is_cascade: true,
            crop_480p: !enabled,
            crop_timing: if timing == "pre" { "post" } else { "pre" }.into(),
            cascade_engine: "tencent".into(),
            ..Default::default()
        };
        live.res_base.insert("720p".into(), "720p".into());
        restore_merchant_cascade_pricing(7, &features, &tag.to_string(), &mut live).unwrap();
        assert_eq!(cascade_crop_rect(&s1, "720p", &[], &live), expected);
        if enabled {
            assert_eq!(live.crop_timing, timing);
            tag["cascade"]["merchant_pricing"]["crop"] = serde_json::json!({"mode":"disabled"});
            assert!(restore_merchant_cascade_pricing(7, &features, &tag.to_string(), &mut live).is_err());
        }
        tag["cascade"]["merchant_pricing"]["crop"] = serde_json::json!({"mode":"unknown"});
        assert!(merchant_cascade_pricing_from_tag(&tag.to_string()).is_err());
    }
    assert!(merchant_cascade_pricing_at_submission(&accepted, "720p", "480p", false).unwrap().get("crop").is_none());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_cascade_token_scaling_rejects_loss_and_overflow() {
    let mut resolved = super::forward::ResolvedForward::default();
    let features = r#"{"locked_merchant":{"merchant_id":1}}"#;
    let body = r#"{"usage":{"prompt_tokens":1,"completion_tokens":2,"total_tokens":3}}"#;
    resolved.res_mul.insert("720p".to_string(), 1.5);
    assert!(super::merchant_cascade_usage_scale_valid(features, body, "{}", "{}", &resolved));
    let raw = r#"{"data":{"usage":{"total_input_tokens":20,"prompt_tokens_details":{"cached_tokens":4},"output_tokens_by_modality":[{"modality":"image","tokens":2}]}}}"#;
    let mut scaled = raw.to_string();
    assert_eq!(apply_s1_res_mul_with_plan(&mut scaled, None, "{}", &resolved, None, features), Some(1.5));
    let scaled: serde_json::Value = serde_json::from_str(&scaled).unwrap();
    assert_eq!(scaled.pointer("/data/usage/total_input_tokens").and_then(|v| v.as_i64()), Some(30));
    assert_eq!(scaled.pointer("/data/usage/prompt_tokens_details/cached_tokens").and_then(|v| v.as_i64()), Some(6));
    assert_eq!(scaled.pointer("/data/usage/output_tokens_by_modality/0/tokens").and_then(|v| v.as_i64()), Some(3));
    let mut platform = raw.to_string();
    assert_eq!(apply_s1_res_mul_with_plan(&mut platform, None, "{}", &resolved, None, "{}"), Some(1.5));
    let platform: serde_json::Value = serde_json::from_str(&platform).unwrap();
    assert_eq!(platform.pointer("/data/usage/total_input_tokens").and_then(|v| v.as_i64()), Some(20));
    let mut wrapped = r#"[{"message":{"usage":{"input_tokens":4}}},{"response":{"usage":{"output_tokens":6,"completion_tokens_details":{"reasoning_tokens":2}}}},{"tokenhub_usage":{"prompt_tokens":8}},{"interaction":{"usage":{"total_tokens":10}}}]"#.to_string();
    assert!(super::merchant_cascade_usage_scale_valid(features, &wrapped, "{}", "{}", &resolved));
    assert_eq!(apply_s1_res_mul_with_plan(&mut wrapped, None, "{}", &resolved, None, features), Some(1.5));
    let wrapped: serde_json::Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(wrapped.pointer("/0/message/usage/input_tokens").and_then(|v| v.as_i64()), Some(6));
    assert_eq!(wrapped.pointer("/1/response/usage/output_tokens").and_then(|v| v.as_i64()), Some(9));
    assert_eq!(wrapped.pointer("/1/response/usage/completion_tokens_details/reasoning_tokens").and_then(|v| v.as_i64()), Some(3));
    assert_eq!(wrapped.pointer("/2/tokenhub_usage/prompt_tokens").and_then(|v| v.as_i64()), Some(12));
    assert_eq!(wrapped.pointer("/3/interaction/usage/total_tokens").and_then(|v| v.as_i64()), Some(15));
    let mut vendor = r#"[{"usageMetadata":{"promptTokenCount":4,"candidatesTokenCount":6,"thoughtsTokenCount":2,"promptTokensDetails":[{"modality":"IMAGE","tokenCount":2}]}},{"Response":{"TaskType":"AigcVideoTask","AigcVideoTask":{"Output":{"Usage":{"InputTokens":8,"ThoughtTokens":2,"InputSeconds":3}}}}}]"#.to_string();
    assert!(super::merchant_cascade_usage_scale_valid(features, &vendor, "{}", "{}", &resolved));
    assert_eq!(apply_s1_res_mul_with_plan(&mut vendor, None, "{}", &resolved, None, features), Some(1.5));
    let vendor: serde_json::Value = serde_json::from_str(&vendor).unwrap();
    assert_eq!(vendor.pointer("/0/usageMetadata/promptTokenCount").and_then(|v| v.as_i64()), Some(6));
    assert_eq!(vendor.pointer("/0/usageMetadata/promptTokensDetails/0/tokenCount").and_then(|v| v.as_i64()), Some(3));
    assert_eq!(vendor.pointer("/1/Response/AigcVideoTask/Output/Usage/InputTokens").and_then(|v| v.as_i64()), Some(12));
    assert_eq!(vendor.pointer("/1/Response/AigcVideoTask/Output/Usage/InputSeconds").and_then(|v| v.as_i64()), Some(3));
    assert!(super::merchant_cascade_usage_scale_valid(features, r#"{"usage":{"total_input_tokens":7}}"#, "{}", "{}", &resolved));
    assert!(super::merchant_cascade_usage_scale_valid(features, r#"{"usage":{"prompt_tokens_details":{"cached_tokens":7}}}"#, "{}", "{}", &resolved));
    assert!(super::merchant_cascade_usage_scale_valid(features, r#"{"usage":{"prompt_tokens":3,"prompt_tokens_details":{"cached_tokens":0}}}"#, "{}", "{}", &resolved));
    assert!(super::merchant_cascade_usage_scale_valid(features, r#"{"usageMetadata":{"promptTokenCount":7}}"#, "{}", "{}", &resolved));
    assert!(!super::merchant_cascade_usage_scale_valid(features, r#"{"usage":{"total_tokens":"200"}}"#, "{}", "{}", &resolved));
    assert!(!super::merchant_cascade_usage_scale_valid(features, r#"{"usage":{"total_tokens":2.5}}"#, "{}", "{}", &resolved));
    resolved.res_mul.insert("720p".to_string(), 1.0000000009);
    let raw = r#"{"usage":{"prompt_tokens":2000000000}}"#;
    let mut near_one = raw.to_string();
    assert!(super::merchant_cascade_usage_scale_valid(features, raw, "{}", "{}", &resolved));
    assert_eq!(apply_s1_res_mul_with_plan(&mut near_one, None, "{}", &resolved, None, features), Some(1.0000000009));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&near_one).unwrap()["usage"]["prompt_tokens"], 2000000002_i64);
    let mut platform = raw.to_string();
    apply_s1_res_mul_with_plan(&mut platform, None, "{}", &resolved, None, "{}");
    assert_eq!(platform, raw);
    assert!(!super::merchant_cascade_usage_scale_valid(features, "not-json", "{}", "{}", &resolved));
    resolved.res_mul.insert("720p".to_string(), 0.9999999991);
    let mut below_one = raw.to_string();
    apply_s1_res_mul_with_plan(&mut below_one, None, "{}", &resolved, None, features);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&below_one).unwrap()["usage"]["prompt_tokens"], 1999999998_i64);
    resolved.res_mul.insert("720p".to_string(), 0.1);
    assert!(!super::merchant_cascade_usage_scale_valid(features, body, "{}", "{}", &resolved));
    assert!(super::merchant_cascade_usage_scale_valid("{}", body, "{}", "{}", &resolved));
    resolved.res_mul.insert("720p".to_string(), 2.0);
    assert!(!super::merchant_cascade_usage_scale_valid(features, r#"{"data":{"usage":{"total_tokens":2147483647}}}"#, "{}", "{}", &resolved));
    assert!(!super::merchant_cascade_usage_scale_valid(features, r#"{"usage":{"total_output_tokens":800000000,"total_thought_tokens":400000000}}"#, "{}", "{}", &resolved));
    assert!(!super::merchant_cascade_usage_scale_valid(features, r#"[{"usage":{"prompt_tokens":700000000}},{"usage":{"completion_tokens":700000000}}]"#, "{}", "{}", &resolved));
    resolved.res_mul.insert("720p".to_string(), f64::NAN);
    assert!(!super::merchant_cascade_usage_scale_valid(features, body, "{}", "{}", &resolved));
    resolved.res_mul.clear();
    resolved.invalid_res_mul_keys = Some(vec!["720p".into()]);
    assert!(!super::merchant_cascade_usage_scale_valid(features, body, "{}", "{}", &resolved));
    resolved.invalid_res_mul_keys = None;
    assert!(!super::merchant_cascade_usage_scale_valid(features, body, "{}", "{}", &resolved));
}

#[cfg(all(feature = "commercial_plugins", feature = "plugin_volcengine_enhance"))]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_last_frame_failure_keeps_claim_across_instances() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let control = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    let schema = format!("merchant_frame_{}", ulid::Ulid::new().to_string().to_lowercase());
    sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&control).await.unwrap();
    let path = schema.clone();
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).after_connect(move |conn, _| {
        let sql = format!("SET search_path TO {path}");
        Box::pin(async move { sqlx::query(&sql).execute(conn).await?; Ok(()) })
    }).connect(&url).await.unwrap();
    sqlx::query("CREATE TABLE logs (id BIGINT PRIMARY KEY, merchant_id BIGINT NOT NULL, user_id TEXT NOT NULL, task_id TEXT NOT NULL, status_code BIGINT NOT NULL, is_completed BIGINT NOT NULL, plugin_tag TEXT NOT NULL, billing_features TEXT NOT NULL, cost DOUBLE PRECISION NOT NULL, post_response TEXT NOT NULL DEFAULT '', response_content TEXT NOT NULL DEFAULT '', model_mid TEXT NOT NULL DEFAULT 'mid')").execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE TABLE mc_task_poll_attempts (attempt_id UUID PRIMARY KEY, log_id BIGINT, merchant_id BIGINT, user_id TEXT, gateway_task_id TEXT, model_mid TEXT, stage BIGINT);
        CREATE TABLE mc_task_poll_results (attempt_id UUID PRIMARY KEY, status TEXT NOT NULL);
        CREATE TABLE plugin_volcengine_enhance_logs (id BIGINT PRIMARY KEY, relay_log_id BIGINT, task_id TEXT, source_type TEXT, status TEXT);
        CREATE TABLE plugin_tencent_enhance_logs (id BIGINT PRIMARY KEY, relay_log_id BIGINT, task_id TEXT, source_type TEXT, status TEXT)")
        .execute(&pool).await.unwrap();
    sqlx::raw_sql(crate::db::migrations::CASCADE_COST_SCHEMA_SQL).execute(&pool).await.unwrap();
    async fn seed_cascade_receipts(pool: &sqlx::PgPool, id: i64, features: &str, post: &str) {
        use sha2::{Digest, Sha256};
        let attempt = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO mc_task_poll_attempts VALUES ($1,$2,1,'user','source-task','mid',1)").bind(attempt).bind(id).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO mc_task_poll_results VALUES ($1,'succeeded')").bind(attempt).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO mc_cascade_s1_cost_receipts (log_id,attempt_id,cost_micro,billing_sha256,features_json) VALUES ($1,$2,100,$3,'{}')")
            .bind(id).bind(attempt).bind(hex::encode(Sha256::digest(features.as_bytes()))).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO mc_cascade_media_manifests (log_id,merchant_id,user_id,gateway_task_id,protocol_version) VALUES ($1,1,'user','source-task',1)").bind(id).execute(pool).await.unwrap();
        let operation = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO mc_cascade_media_operations (operation_id,log_id,phase,attempt_version,source_post_sha256) VALUES ($1,$2,'submit',1,$3)")
            .bind(operation).bind(id).bind(hex::encode(Sha256::digest(post.as_bytes()))).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO mc_cascade_media_operation_results (operation_id,outcome,evidence) VALUES ($1,'accepted','test_authenticated_submission')").bind(operation).execute(pool).await.unwrap();
        let table = if id == 1 { "plugin_volcengine_enhance_logs" } else { "plugin_tencent_enhance_logs" };
        let post: serde_json::Value = serde_json::from_str(post).unwrap();
        let task = crate::relay::response_formatter::find_id(&post["stage2"]);
        sqlx::query(&format!("INSERT INTO {table} (id,relay_log_id,task_id,source_type,status) VALUES ($1,$1,$2,'cascade','succeeded')"))
            .bind(id).bind(&task).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO mc_cascade_media_operation_tools (operation_id,provider,tool_log_id,task_id,source_type) VALUES ($1,$2,$3,$4,'cascade')")
            .bind(operation).bind(if id == 1 { "volc" } else { "tencent" }).bind(id).bind(task).execute(pool).await.unwrap();
    }
    let tag = r#"{"cascade":{"engine":"volc"}}"#;
    let features = r#"{"locked_merchant":{"merchant_id":1,"ratio":1.5,"cost_discount":1.0}}"#;
    let post = r#"{"stage2":{"id":"s2-task"}}"#;
    let frame_source = r#"{"last_frame_url":"https://example.invalid/frame"}"#;
    let usage_source = r#"{"usage":{"prompt_tokens":10}}"#;
    sqlx::query("INSERT INTO logs (id, merchant_id, user_id, task_id, status_code, is_completed, plugin_tag, billing_features, cost) VALUES (1, 1, 'user', 'source-task', 200, 0, $1, $2, 3)").bind(tag).bind(features).execute(&pool).await.unwrap();
    seed_cascade_receipts(&pool, 1, features, post).await;
    sqlx::query("UPDATE logs SET post_response = $1, response_content = $2 WHERE id = 1").bind(post).bind(frame_source).execute(&pool).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let server_count = count.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, axum::Router::new().route("/api/v1/tools/extract-frames", axum::routing::post(move || {
            let count = server_count.clone(); async move { count.fetch_add(1, std::sync::atomic::Ordering::SeqCst); axum::http::StatusCode::BAD_GATEWAY }
        }))).await.unwrap();
    });
    let make_state = || std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "cascade-test-key".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let first = make_state();
    let second = make_state();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 1, "name": "test", "provider_type": "test", "base_url": format!("http://{address}"), "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let mut resolved = super::forward::ResolvedForward::default();
    resolved.res_mul.insert("720p".into(), 1.5);
    let poll = super::CascadePollTarget { channel: std::borrow::Cow::Borrowed(&channel), resolved: std::borrow::Cow::Borrowed(&resolved), task_id: std::borrow::Cow::Borrowed("s2-task"), model: std::borrow::Cow::Borrowed("model") };
    let mut s1a = r#"{"last_frame_url":"https://example.invalid/frame"}"#.to_string();
    let mut s2a = r#"{"result":{"video_url":"https://example.invalid/video"}}"#.to_string();
    let mut s1b = s1a.clone(); let mut s2b = s2a.clone();
    let (a, b) = tokio::join!(super::cascade_on_s2_succeeded(&first, 1, &poll, &mut s1a, &mut s2a, tag, "{}", features, 1, "user", "source-task", post, frame_source), super::cascade_on_s2_succeeded(&second, 1, &poll, &mut s1b, &mut s2b, tag, "{}", features, 1, "user", "source-task", post, frame_source));
    assert!(a.is_none() && b.is_none());
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop { if count.load(std::sync::atomic::Ordering::SeqCst) == 1 && first.cascade_s2_inflight.is_empty() && second.cascade_s2_inflight.is_empty() { break; } tokio::time::sleep(std::time::Duration::from_millis(10)).await; }
    }).await.unwrap();
    let (saved, status, complete, cost): (String, i64, i64, f64) = sqlx::query_as("SELECT plugin_tag, status_code, is_completed, cost FROM logs WHERE id = 1").fetch_one(&pool).await.unwrap();
    let saved_json: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert!(saved_json.pointer("/cascade/s2_postprocessing").and_then(|v| v.as_str()).is_some());
    assert!(saved_json.pointer("/cascade/s2_ready").is_none());
    assert_eq!((status, complete, cost), (200, 0, 3.0));
    let unresolved: Vec<uuid::Uuid> = sqlx::query_scalar("SELECT operation_id FROM mc_cascade_media_operations o WHERE o.log_id = 1 AND o.phase = 'postprocess' AND NOT EXISTS (SELECT 1 FROM mc_cascade_media_operation_results r WHERE r.operation_id = o.operation_id)")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(unresolved.len(), 1);
    assert_eq!(saved_json["cascade"]["s2_postprocessing"], serde_json::json!(unresolved[0].to_string()));
    let mut frame_retry = frame_source.to_string();
    assert!(super::cascade_on_s2_succeeded(&second, 1, &poll, &mut frame_retry, &mut s2b, &saved, "{}", features, 1, "user", "source-task", post, frame_source).await.is_none());
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
    sqlx::query("INSERT INTO logs (id, merchant_id, user_id, task_id, status_code, is_completed, plugin_tag, billing_features, cost) VALUES (2, 1, 'user', 'source-task', 200, 0, $1, $2, 3)").bind(tag).bind(features).execute(&pool).await.unwrap();
    seed_cascade_receipts(&pool, 2, features, post).await;
    sqlx::query("UPDATE logs SET post_response = 'newer-stage2', response_content = $1 WHERE id = 2").bind(usage_source).execute(&pool).await.unwrap();
    let mut stale_s1 = r#"{"usage":{"prompt_tokens":10}}"#.to_string();
    let mut stale_s2 = r#"{"result":{"video_url":"https://example.invalid/video"}}"#.to_string();
    assert!(super::cascade_on_s2_succeeded(&first, 2, &poll, &mut stale_s1, &mut stale_s2, tag, "{}", features, 1, "user", "source-task", post, usage_source).await.is_none());
    let stale_tag: String = sqlx::query_scalar("SELECT plugin_tag FROM logs WHERE id = 2").fetch_one(&pool).await.unwrap();
    assert_eq!(stale_tag, tag);
    sqlx::query("UPDATE logs SET post_response = $1 WHERE id = 2").bind(post).execute(&pool).await.unwrap();
    let mut s1a = r#"{"usage":{"prompt_tokens":10}}"#.to_string();
    let mut s2a = r#"{"result":{"video_url":"https://example.invalid/video"}}"#.to_string();
    let mut s1b = s1a.clone(); let mut s2b = s2a.clone();
    let (a, b) = tokio::join!(super::cascade_on_s2_succeeded(&first, 2, &poll, &mut s1a, &mut s2a, tag, "{}", features, 1, "user", "source-task", post, usage_source), super::cascade_on_s2_succeeded(&second, 2, &poll, &mut s1b, &mut s2b, tag, "{}", features, 1, "user", "source-task", post, usage_source));
    assert!(a.is_none() && b.is_none());
    let ready: String = sqlx::query_scalar("SELECT plugin_tag FROM logs WHERE id = 2").fetch_one(&pool).await.unwrap();
    let ready_json: serde_json::Value = serde_json::from_str(&ready).unwrap();
    assert!(ready_json.pointer("/cascade/s2_ready/usage_mac").and_then(|value| value.as_str()).is_some());
    assert_eq!(super::merchant_sealed_s2_ready_task(&ready, post, usage_source).as_deref(), Some("s2-task"));
    assert!(super::merchant_sealed_s2_ready_task(&ready, r#"{"stage2":{"id":"other-task"}}"#, usage_source).is_none());
    let mut unfinished = ready_json.clone();
    unfinished["cascade"]["s2_postprocessing"] = serde_json::json!("in-progress");
    assert!(super::merchant_sealed_s2_ready_task(&unfinished.to_string(), post, usage_source).is_none());
    let mut unsigned = ready_json.clone();
    unsigned["cascade"]["s2_ready"].as_object_mut().unwrap().remove("usage_mac");
    assert!(super::merchant_sealed_s2_ready_task(&unsigned.to_string(), post, usage_source).is_none());
    let ready_s1: serde_json::Value = serde_json::from_str(ready_json.pointer("/cascade/s2_ready/s1").and_then(|v| v.as_str()).unwrap()).unwrap();
    let ready_s2: serde_json::Value = serde_json::from_str(ready_json.pointer("/cascade/s2_ready/s2").and_then(|v| v.as_str()).unwrap()).unwrap();
    assert_eq!(ready_s1.pointer("/usage/prompt_tokens").and_then(|v| v.as_i64()), Some(15));
    assert!(ready_s2.pointer("/result/video_url").is_some());
    let mut stale_retry = usage_source.to_string();
    assert!(super::cascade_on_s2_succeeded(&first, 2, &poll, &mut stale_retry, &mut s2a, tag, "{}", features, 1, "user", "source-task", post, usage_source).await.is_none());
    let mut retry_s1 = r#"{"usage":{"prompt_tokens":10}}"#.to_string();
    let mut retry_s2 = "{}".to_string();
    let retry = super::cascade_on_s2_succeeded(&first, 2, &poll, &mut retry_s1, &mut retry_s2, &ready, "{}", features, 1, "user", "source-task", post, usage_source).await;
    assert!(retry.is_some());
    drop(retry);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&retry_s1).unwrap().pointer("/usage/prompt_tokens").and_then(|v| v.as_i64()), Some(15));
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);

    let legacy_marker = uuid::Uuid::new_v4();
    let legacy_tag = serde_json::json!({"cascade":{"engine":"tencent", "s2_postprocessing":legacy_marker.to_string()}}).to_string();
    let legacy_post = r#"{"stage2":{"id":"s2-legacy"}}"#;
    sqlx::query("INSERT INTO logs (id, merchant_id, user_id, task_id, status_code, is_completed, plugin_tag, billing_features, cost, post_response, response_content) VALUES (3, 1, 'user', 'source-task', 200, 0, $1, $2, 3, $3, $4)")
        .bind(&legacy_tag).bind(features).bind(legacy_post).bind(frame_source).execute(&pool).await.unwrap();
    seed_cascade_receipts(&pool, 3, features, legacy_post).await;
    let identity = billing::CascadeCostIdentity { log_id: 3, merchant_id: 1, user_id: "user", gateway_task_id: "source-task" };
    sqlx::query("INSERT INTO plugin_tencent_enhance_logs VALUES (4, 3, 'unbound', 'cascade', 'processing')").execute(&pool).await.unwrap();
    assert!(billing::begin_s2_postprocessing(&first, &identity, "s2-legacy", &legacy_tag, legacy_post, frame_source, features).await.is_err());
    let held: (String, i64) = sqlx::query_as("SELECT plugin_tag, (SELECT COUNT(*) FROM mc_cascade_media_operations WHERE log_id=3 AND phase='postprocess') FROM logs WHERE id=3")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(held, (legacy_tag.clone(), 0));
    sqlx::query("DELETE FROM plugin_tencent_enhance_logs WHERE id=4").execute(&pool).await.unwrap();
    let (operation, claim) = billing::begin_s2_postprocessing(&first, &identity, "s2-legacy", &legacy_tag, legacy_post, frame_source, features).await.unwrap();
    let claimed: serde_json::Value = serde_json::from_str(&claim).unwrap();
    assert_ne!(operation.id, legacy_marker);
    assert_eq!(claimed["cascade"]["s2_postprocessing"], serde_json::json!(operation.id.to_string()));
    assert!(billing::begin_s2_postprocessing(&second, &identity, "s2-legacy", &claim, legacy_post, frame_source, features).await.is_err());
    server.abort(); pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&control).await.unwrap();
}


#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_ready_binding_rejects_changed_sources_and_legacy() {
    use hmac::Mac;
    let post = r#"{"stage2":{"id":"s2-task"}}"#;
    let source = r#"{"usage":{"prompt_tokens":10}}"#;
    let binding = super::merchant_s2_binding(post, source, "s2-task").unwrap();
    let tag = serde_json::json!({"cascade":{"s2_ready":{"binding":binding}}});
    assert!(super::merchant_s2_binding_matches(&tag, post, source));
    assert!(!super::merchant_s2_binding_matches(&tag, post, r#"{"usage":{"prompt_tokens":11}}"#));
    assert!(!super::merchant_s2_binding_matches(&tag, r#"{"stage2":{"id":"other"}}"#, source));
    assert!(super::merchant_s2_binding(post, source, "other").is_none());
    assert!(!super::merchant_s2_binding_matches(&serde_json::json!({"cascade":{"s2_ready":{}}}), post, source));
    let mut ready = serde_json::json!({"cascade":{"s2_ready":{"s1":source,"s2":"{}","binding":tag["cascade"]["s2_ready"]["binding"]}}});
    assert!(super::merchant_s2_ready_requires_review(1, &ready.to_string(), post, source));
    ready["cascade"]["s2_ready"]["s2"] = serde_json::json!(r#"{"result":{"video_url":"https://example.invalid/out.mp4"}}"#);
    let ready = ready.to_string();
    assert!(!super::merchant_s2_ready_requires_review(1, &ready, post, source));
    assert!(super::merchant_s2_ready_requires_review(1, &ready, post, "changed"));
    assert!(super::merchant_s2_ready_requires_review(1, r#"{"cascade":{"s2_ready":{}}}"#, post, source));
    assert!(!super::merchant_s2_ready_requires_review(0, &ready, post, "changed"));
    assert!(!super::merchant_s2_ready_requires_review(1, r#"{"cascade":{}}"#, post, source));
    assert!(super::merchant_s1_observed(r#"{"cascade":{"mc_s1_observed":true}}"#));
    assert!(super::merchant_s1_observed(r#"{"cascade":{"mc_s1_observed":true"#));
    assert!(!super::merchant_s1_observed(r#"{"cascade":{}}"#));
    assert!(super::merchant_cascade_refund_requires_review(r#"{"cascade":{}}"#, 200));
    assert!(!super::merchant_cascade_refund_requires_review(r#"{"cascade":{}}"#, 0));
    assert!(super::merchant_cascade_refund_requires_review(r#"{"cascade":{"mc_s1_observed":true}}"#, 0));
    assert!(!super::merchant_cascade_refund_requires_review("{}", 200));
    assert!(super::merchant_cascade_refund_requires_review(r#"{"cascade":broken"#, 200));

    let identity = billing::CascadeCostIdentity { log_id: 1, merchant_id: 7, user_id: "user", gateway_task_id: "gateway" };
    let mut ready = serde_json::json!({"s1":source,"s2":"{}","binding":tag["cascade"]["s2_ready"]["binding"]});
    merchant_ready_usage_seal("test-key", &identity, "frozen", &mut ready).unwrap();
    let signature = hex::decode(ready["usage_mac"].as_str().unwrap()).unwrap();
    assert!(merchant_ready_usage_mac("test-key", &identity, "frozen", &ready).unwrap().verify_slice(&signature).is_ok());
    assert!(merchant_ready_usage_mac("test-key", &identity, "changed", &ready).unwrap().verify_slice(&signature).is_err());
    let other = billing::CascadeCostIdentity { log_id: 2, ..identity };
    assert!(merchant_ready_usage_mac("test-key", &other, "frozen", &ready).unwrap().verify_slice(&signature).is_err());
    ready["s1"] = serde_json::json!(r#"{"usage":{"prompt_tokens":1}}"#);
    assert!(merchant_ready_usage_mac("test-key", &identity, "frozen", &ready).unwrap().verify_slice(&signature).is_err());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn frozen_s2_pixel_tariff_waits_for_delivered_dimensions() {
    let cascade = serde_json::json!({"resolution":"720p","token_mode":"pixel","merchant_pricing":{"crop":{"mode":"disabled"}}});
    let features = r#"{"locked_merchant":{"merchant_id":7},"locked_merchant_rule":{"rule":{"billing_type":"tokens"}}}"#;
    let resolved = forward::ResolvedForward::default();
    let original = r#"{"duration":5,"usage":{"prompt_tokens":10}}"#;
    let mut s1 = original.to_owned();
    assert!(apply_s1_res_mul_with_plan(&mut s1, Some(&cascade), "{}", &resolved, None, features).is_none());
    assert_eq!(s1, original);
    assert_eq!(apply_s1_res_mul_with_plan(&mut s1, Some(&cascade), "{}", &resolved, Some(&PixelPlan::FrozenArea(1280.0 * 720.0)), features), Some(1.0));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&s1).unwrap()["usage"]["completion_tokens"], 108_000);
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_s2_requires_a_deliverable_video_url() {
    for url in ["", " ", "not-a-url", "file:///tmp/out.mp4", "data:video/mp4;base64,AA=="] {
        let output = serde_json::json!({"id":"s2","status":"succeeded","result":{"video_url":url}});
        assert!(merchant_s2_video_url(&output).is_none(), "{url:?}");
    }
    assert!(merchant_s2_body_deliverable(r#"{"result":{"video_url":"https://example.invalid/out.mp4?signature=fixture"}}"#));
}

#[test]
fn test_cascade_resolve_base() {
    let mut res_base = HashMap::new();
    // 480p 未配置时默认回退 480p
    assert_eq!(cascade_resolve_base("480p", &res_base).unwrap(), "480p");

    // 480p 显式配置 720p 底座时生效
    res_base.insert("480p".to_string(), "720p".to_string());
    assert_eq!(cascade_resolve_base("480p", &res_base).unwrap(), "720p");

    // 480p 配置非法底座（如 1080p）时安全回退默认 480p
    res_base.insert("480p".to_string(), "1080p".to_string());
    assert_eq!(cascade_resolve_base("480p", &res_base).unwrap(), "480p");
}

#[test]
fn test_cascade_crop_rect() {
    let mut resolved = forward::ResolvedForward {
        is_cascade: true,
        ..Default::default()
    };
    let s1_480_16_9 = serde_json::json!({"resolution": "480p", "ratio": "16:9"});
    let s1_720_9_16 = serde_json::json!({"resolution": "720p", "ratio": "9:16"});

    // 1. 720p←480p 默认仅裁 16:9 与 9:16
    assert_eq!(
        cascade_crop_rect(&s1_480_16_9, "720p", &[], &resolved),
        Some((2, 6, 862, 490))
    );
    let s1_480_4_3 = serde_json::json!({"resolution": "480p", "ratio": "4:3"});
    assert_eq!(cascade_crop_rect(&s1_480_4_3, "720p", &[], &resolved), None);

    // 2. 480p←720p 不再走前置裁剪，改由阶段二直接按目标宽高转码
    assert_eq!(cascade_crop_rect(&s1_720_9_16, "480p", &[], &resolved), None);
    assert_eq!(cascade_crop_rect(&s1_480_16_9, "480p", &[], &resolved), None);

    // 历史封装后裁剪与新的目标宽高转码并存。
    resolved.crop_timing = "post".into();
    assert_eq!(cascade_crop_rect(&s1_480_16_9, "720p", &[], &resolved), Some((1, 0, 1281, 720)));
    resolved.crop_coords_720p.insert("16:9".into(), (2, 0, 1282, 720));
    assert_eq!(cascade_crop_rect(&s1_480_16_9, "720p", &[], &resolved), Some((2, 0, 1282, 720)));
    assert_eq!(cascade_crop_rect(&s1_720_9_16, "480p", &[], &resolved), None);

    // 3. 关闭 crop_480p 后不裁剪
    resolved.crop_480p = false;
    assert_eq!(cascade_crop_rect(&s1_480_16_9, "720p", &[], &resolved), None);
}

#[test]
fn test_resolve_cascade_transcode_480p() {
    let mut resolved = forward::ResolvedForward {
        is_cascade: true,
        ..Default::default()
    };
    let s1_720 = serde_json::json!({"resolution": "720p", "ratio": "9:16"});
    let s1_480 = serde_json::json!({"resolution": "480p", "ratio": "9:16"});

    // 1. 480p←720p 命中 transcode_480p 目标宽高
    assert_eq!(
        resolve_cascade_transcode_480p(&s1_720, "480p", Some("9:16"), &resolved),
        Some((496, 864))
    );
    assert_eq!(
        resolve_cascade_transcode_480p(&s1_720, "480p", Some("16:9"), &resolved),
        Some((864, 496))
    );
    assert_eq!(
        resolve_cascade_transcode_480p(&s1_720, "480p", Some("4:3"), &resolved),
        Some((752, 560))
    );
    assert_eq!(
        resolve_cascade_transcode_480p(&s1_720, "480p", Some("21:9"), &resolved),
        Some((992, 432))
    );

    // 2. 480p←480p（底座非 720p）不走目标宽高转码
    assert_eq!(
        resolve_cascade_transcode_480p(&s1_480, "480p", Some("9:16"), &resolved),
        None
    );

    // 3. 未配置在 transcode_480p 中的比例返回 None（自动回退原本的封装增强）
    resolved.transcode_480p.remove("9:16");
    assert_eq!(
        resolve_cascade_transcode_480p(&s1_720, "480p", Some("9:16"), &resolved),
        None
    );
    assert_eq!(
        resolve_cascade_transcode_480p(&s1_720, "480p", Some("2:3"), &resolved),
        None
    );
}

#[test]
fn test_resolve_cascade_res_limit() {
    let mut map = HashMap::new();
    map.insert("720p".to_string(), 720);
    map.insert("720p@1:1".to_string(), 960);
    map.insert("720p@3:4".to_string(), 834);
    map.insert("1080p@21:9".to_string(), 946);
    map.insert("invalid@1:1".to_string(), 50);

    // 优先命中比例
    assert_eq!(resolve_cascade_res_limit(&map, "720p", Some("1:1")), Some(960));
    assert_eq!(resolve_cascade_res_limit(&map, "720p", Some("3:4")), Some(834));
    assert_eq!(resolve_cascade_res_limit(&map, "1080p", Some("21:9")), Some(946));

    // 比例未配置时回退到全局
    assert_eq!(resolve_cascade_res_limit(&map, "720p", Some("16:9")), Some(720));
    assert_eq!(resolve_cascade_res_limit(&map, "720p", None), Some(720));

    // 未配置或非法范围返回 None
    assert_eq!(resolve_cascade_res_limit(&map, "4k", Some("1:1")), None);
    assert_eq!(resolve_cascade_res_limit(&map, "invalid", Some("1:1")), None);
}

#[test]
fn test_cascade_check_s2_stale_and_flat_upstream() {
    let now = 1_730_000_000_i64;
    // 缺少 s2_submitted_at → false
    let legacy = serde_json::json!({"stage1": {"id": "s1"}, "stage2": {"id": "s2"}});
    assert!(!cascade_check_s2_stale(&legacy, 20, now));

    // 未满 20 分钟 → false
    let running = serde_json::json!({
        "stage1": {"id": "s1"},
        "stage2": {"id": "s2"},
        "s2_submitted_at": now - 1199,
        "s2_retry": 0
    });
    assert!(!cascade_check_s2_stale(&running, 20, now));

    // 满 20 分钟 (1200 秒) 且重试次数 < 3 → true
    let stale = serde_json::json!({
        "stage1": {"id": "s1"},
        "stage2": {"id": "s2"},
        "s2_submitted_at": now - 1200,
        "s2_retry": 2
    });
    assert!(cascade_check_s2_stale(&stale, 20, now));

    // 已达最大重试上限 (3 次) → false
    let maxed = serde_json::json!({
        "stage1": {"id": "s1"},
        "stage2": {"id": "s2"},
        "s2_submitted_at": now - 3600,
        "s2_retry": 3
    });
    assert!(!cascade_check_s2_stale(&maxed, 20, now));

    // 验证重提时 upstream_req_content 保持扁平不嵌套 stage1
    let first = cascade_upstream_req_combined(
        r#"{"model":"seedance","ratio":"16:9"}"#,
        &serde_json::json!({"video_url": "https://a/1.mp4"}),
    )
    .unwrap();
    let second = cascade_upstream_req_combined(
        &first,
        &serde_json::json!({"video_url": "https://a/1.mp4", "retry": 1}),
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&second).unwrap();
    assert_eq!(v["stage1"]["model"], "seedance");
    assert!(v["stage1"].get("stage1").is_none());
    assert_eq!(v["stage2"]["retry"], 1);
}

#[cfg(feature = "plugin_volcengine_enhance")]
#[test]
fn test_cascade_s2_poll_preserves_s2_channel_credentials_until_terminal_scrub() {
    let s1_channel = Channel {
        id: 12,
        name: "S1 Ark Channel".to_string(),
        provider_type: "volcengine".to_string(),
        base_url: "https://ark.cn-beijing.volces.com".to_string(),
        api_key: "00000000-stage1-fixture-key-0000".to_string(),
        models: "[]".to_string(),
        model_mapping: "{}".to_string(),
        user_groups: "[]".to_string(),
        exclude_user_groups: "[]".to_string(),
        group_aid: None,
        preset_id: None,
        category_id: None,
        yid: None,
        sort_order: 0,
        priority: 0,
        weight: 1,
        status: 1,
        balance: None,
        max_rps: None,
        quota_limit: -1.0,
        quota_used: 0.0,
        daily_quota_limit: -1.0,
        daily_quota_used: 0.0,
        weekly_quota_limit: -1.0,
        weekly_quota_used: 0.0,
        monthly_quota_limit: -1.0,
        monthly_quota_used: 0.0,
        last_reset_day: String::new(),
        last_reset_week: String::new(),
        last_reset_month: String::new(),
        quota_billing_mode: 0,
        config: "{}".to_string(),
        rate: 1.0,
        created_at: crate::time_system::DbTs::default(),
        updated_at: crate::time_system::DbTs::default(),
        last_used_at: None,
        ha_probe_generation: None,
        ha_probe_owner: false,
        hosting_mode: String::new(),
        hosting_account_id: None,
        hosting_owner_uid: None,
        hosting_locked_discount: None,
        hosting_self_fee_rate: 0.0,
        hosting_max_retries: 0,
        backup_base_urls: Vec::new(),
    };
    let resolved = forward::ResolvedForward {
        is_cascade: true,
        ..Default::default()
    };
    let plugin_tag = serde_json::json!({
        "cascade": {
            "engine": "volc",
            "ch_id": 43,
            "ch_name": "超分渠道",
            "group_aid": "8848",
            "cfg_id": 9,
            "base_url": "https://mediakit.volces.com",
            "api_key": "AKLT-stage2-mediakit-credential",
            "mid": "vve-fa",
            "resolution": "720p",
            "version": "fast"
        }
    })
    .to_string();
    let post_resp = serde_json::json!({
        "stage1": {"id": "cgt-20261101-s1"},
        "stage2": {"task_id": "amk-tool-enhance-video-fast-20261101"},
        "s2_submitted_at": 1_730_000_000_i64,
        "s2_retry": 0
    })
    .to_string();

    // S2 轮询期间必须使用 plugin_tag.cascade 锁定的 S2 专属渠道与密钥，严禁回退至 S1 底座渠道密钥
    let plan = cascade_prepare_poll(
        true,
        &post_resp,
        &s1_channel,
        &resolved,
        &plugin_tag,
        "cgt-20261101-s1",
        "doubao-seedance-1-0-pro-fast-251015",
    )
    .expect("S2 poll plan should succeed");
    assert_eq!(plan.stage, 2);
    assert_eq!(plan.poll.task_id, "amk-tool-enhance-video-fast-20261101");
    assert_eq!(plan.poll.channel.id, 43);
    assert_eq!(plan.poll.channel.name, "超分渠道");
    assert_eq!(plan.poll.channel.base_url, "https://mediakit.volces.com");
    assert_eq!(plan.poll.channel.api_key, "AKLT-stage2-mediakit-credential");
    assert_ne!(plan.poll.channel.api_key, s1_channel.api_key);

    // 仅在终态结算/对外脱敏时擦除敏感凭证，保留 resolution/version/engine
    let mut tag_opt = Some(plugin_tag);
    assert!(cascade_scrub_plugin_tag_for_user(&mut tag_opt));
    let scrubbed_str = tag_opt.as_deref().unwrap();
    let scrubbed: serde_json::Value = serde_json::from_str(scrubbed_str).unwrap();
    assert!(scrubbed["cascade"].get("api_key").is_none());
    assert!(scrubbed["cascade"].get("base_url").is_none());
    assert!(scrubbed["cascade"].get("ch_id").is_none());
    assert!(scrubbed["cascade"].get("group_aid").is_none());
    assert!(scrubbed["cascade"].get("cfg_id").is_none());
    assert_eq!(scrubbed["cascade"]["resolution"], "720p");
    assert_eq!(scrubbed["cascade"]["version"], "fast");

    // 若 S2 上下文丢失 api_key，volc_s2_from_tag 必须返回 None，且 cascade_prepare_poll 严禁回退至 S1 密钥
    assert!(crate::api::plugins::volc_s2_from_tag(&s1_channel, &scrubbed["cascade"]).is_none());
    let missing_cred_plan = cascade_prepare_poll(
        true,
        &post_resp,
        &s1_channel,
        &resolved,
        scrubbed_str,
        "cgt-20261101-s1",
        "doubao-seedance-1-0-pro-fast-251015",
    )
    .expect("S2 poll plan with missing tag cred should not fallback to S1");
    assert!(missing_cred_plan.poll.channel.api_key.is_empty());
    assert_ne!(missing_cred_plan.poll.channel.api_key, s1_channel.api_key);
}

#[test]
fn test_classify_s2_err_and_melt_key() {
    assert_eq!(classify_s2_err(401), S2ErrKind::Account);
    assert_eq!(classify_s2_err(402), S2ErrKind::Account);
    assert_eq!(classify_s2_err(403), S2ErrKind::Account);
    assert_eq!(classify_s2_err(429), S2ErrKind::Transient);
    assert_eq!(classify_s2_err(502), S2ErrKind::Transient);
    assert_eq!(classify_s2_err(503), S2ErrKind::Transient);
    assert_eq!(classify_s2_err(400), S2ErrKind::Request);
    assert_eq!(classify_s2_err(422), S2ErrKind::Request);

    // 火山空 group_aid 严禁返回 Some("") 污染 failed_channels
    let volc_empty = r#"{"cascade":{"engine":"volc","group_aid":"  "}}"#;
    assert_eq!(s2_melt_key(volc_empty), None);
    let volc_valid = r#"{"cascade":{"engine":"volc","group_aid":"ha_group_7_config_3"}}"#;
    assert_eq!(
        s2_melt_key(volc_valid),
        Some("ha_group_7_config_3".to_string())
    );
    let tencent_tag = r#"{"cascade":{"engine":"tencent"}}"#;
    assert_eq!(
        s2_melt_key(tencent_tag),
        Some("plugin_tencent_enhance".to_string())
    );
}

#[test]
fn test_cascade_s2_backoff_schedule_and_resubmit_triggers() {
    assert_eq!(cascade_s2_backoff_secs(1), 15);
    assert_eq!(cascade_s2_backoff_secs(2), 30);
    assert_eq!(cascade_s2_backoff_secs(3), 60);
    assert_eq!(cascade_s2_backoff_secs(6), 600);
    assert_eq!(cascade_s2_backoff_secs(9), 3600);
    assert_eq!(cascade_s2_backoff_secs(12), 3600);
    assert_eq!(cascade_s2_backoff_secs(20), 3600);

    let now = 1_730_000_000_i64;
    let backoff_post = serde_json::json!({
        "stage1": {"id": "s1-ok"},
        "stage2": "AccountInArrears",
        "s2_submitted_at": now - 20,
        "s2_retry": 0,
        "s2_fail": 2,
        "s2_next_at": now + 100
    });

    // 1. 退避未到期且无唤醒、非强制 -> false
    assert!(!cascade_check_s2_should_resubmit(
        &backoff_post,
        20,
        now,
        None,
        false
    ));
    // 2. 退避未到期，唤醒时间戳早于上次提交 -> false
    assert!(!cascade_check_s2_should_resubmit(
        &backoff_post,
        20,
        now,
        Some(now - 25),
        false
    ));
    // 3. 退避未到期，但收到新的后台唤醒信号 (wake_ts > submitted_at) -> true
    assert!(cascade_check_s2_should_resubmit(
        &backoff_post,
        20,
        now,
        Some(now - 10),
        false
    ));
    // 4. 管理员强制重提 (force=true)：退避未到期也立即重提（30s 冷却由 sync_single_task 前置校验）
    assert!(cascade_check_s2_should_resubmit(
        &backoff_post,
        20,
        now,
        None,
        true
    ));
    // 5. 运行态（已有任务 ID）force 不生效，仍只按运行超时判定
    let running_post = serde_json::json!({
        "stage1": {"id": "s1-ok"},
        "stage2": {"id": "s2-task"},
        "s2_submitted_at": now - 60,
        "s2_retry": 0
    });
    assert!(!cascade_check_s2_should_resubmit(
        &running_post,
        20,
        now,
        None,
        true
    ));
    // 6. 自然到期 (now_ts >= s2_next_at) -> true
    assert!(cascade_check_s2_should_resubmit(
        &backoff_post,
        20,
        now + 100,
        None,
        false
    ));

    // 7. 退避目标纯函数：未到期提前探测再失败保持原计数与到期时间（不消耗自动配额）
    assert_eq!(
        cascade_s2_backoff_target(&backoff_post, S2ErrKind::Account, 12, now),
        Some((2, now + 100))
    );
    // 8. 自然到期再失败：计数 +1，按第 3 档（60 秒）退避
    assert_eq!(
        cascade_s2_backoff_target(&backoff_post, S2ErrKind::Account, 12, now + 100),
        Some((3, now + 100 + 60))
    );
    // 9. 首次失败（无 s2_next_at）：计数 = 1，第 1 档 15 秒
    let first = serde_json::json!({"stage1": {"id": "s1-ok"}, "stage2": "err"});
    assert_eq!(
        cascade_s2_backoff_target(&first, S2ErrKind::Transient, 12, now),
        Some((1, now + 15))
    );
    // 10. Request 类、关闭重提 (max=0) -> None；第 12 次自动补齐 20 小时保本窗口，12 次耗尽 -> None
    assert_eq!(cascade_s2_backoff_target(&first, S2ErrKind::Request, 12, now), None);
    assert_eq!(cascade_s2_backoff_target(&first, S2ErrKind::Account, 0, now), None);
    let before_last = serde_json::json!({"stage2": "err", "s2_fail": 11, "s2_next_at": now - 1});
    assert_eq!(
        cascade_s2_backoff_target(&before_last, S2ErrKind::Transient, 12, now),
        Some((12, now + S2_HOLD_WINDOW_SECS - 15525))
    );
    let exhausted = serde_json::json!({"stage2": "err", "s2_fail": 12, "s2_next_at": now - 1});
    assert_eq!(
        cascade_s2_backoff_target(&exhausted, S2ErrKind::Transient, 12, now),
        None
    );
}

#[test]
fn test_cascade_s2_fast_path_scale() {
    let mut resolved = forward::ResolvedForward::default();
    resolved.res_mul.insert("1080p".to_string(), 2.25);

    let mut s1_raw =
        r#"{"id":"cgt-1","status":"succeeded","usage":{"completion_tokens":10000,"total_tokens":10000}}"#
            .to_string();
    let c = serde_json::json!({"resolution": "1080p"});

    let mul = apply_s1_res_mul_with_plan(&mut s1_raw, Some(&c), "{}", &resolved, None, "{}").unwrap();
    assert!((mul - 2.25).abs() < 1e-9);
    let scaled: serde_json::Value = serde_json::from_str(&s1_raw).unwrap();
    assert_eq!(scaled["usage"]["completion_tokens"], 22500);
    assert_eq!(scaled["usage"]["total_tokens"], 22500);
}

#[test]
fn test_cascade_pixel_tokens_from_s1_time_and_s2_pixels() {
    let resolved = forward::ResolvedForward::default();
    let c_720 = serde_json::json!({"token_mode":"pixel","resolution":"720p"});
    let c_720_ref = serde_json::json!({"token_mode":"pixel","resolution":"720p","input_duration":3.5});
    let c_1080 = serde_json::json!({"token_mode":"pixel","resolution":"1080p"});

    let mut body = r#"{"duration":5,"framespersecond":24,"ratio":"16:9","usage":{"prompt_tokens":100,"completion_tokens":48000,"total_tokens":48100,"input_tokens":100}}"#.to_string();
    let mul = apply_s1_res_mul_with_plan(&mut body, Some(&c_720_ref), "{}", &resolved, Some(&PixelPlan::FrozenArea(1280.0 * 720.0)), "{}").unwrap();
    assert!((mul - 1.0).abs() < 1e-9);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    // (3.5+5) * 1280 * 720 * 24 / 1024 = 183600
    assert_eq!(v["usage"]["completion_tokens"], 183_600);
    assert_eq!(v["usage"]["total_tokens"], 183_600);
    assert!(v["usage"].get("prompt_tokens").is_none());

    let mut wide = r#"{"duration":5,"framespersecond":24,"ratio":"16:9","usage":{"completion_tokens":1,"total_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut wide, Some(&c_1080), "{}", &resolved, Some(&PixelPlan::FrozenArea(1920.0 * 1080.0)), "{}").unwrap();
    let w: serde_json::Value = serde_json::from_str(&wide).unwrap();
    // 5 * 1920 * 1080 * 24 / 1024 = 243000
    assert_eq!(w["usage"]["completion_tokens"], 243_000);

    // 日志 4474433：阶段一 duration=4、fps=24，成片 1120×834
    let mut real = r#"{"duration":4,"framespersecond":24,"usage":{"completion_tokens":85766,"total_tokens":85766}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut real, Some(&c_720), "{}", &resolved, Some(&PixelPlan::FrozenArea(1120.0 * 834.0)), "{}").unwrap();
    let real_v: serde_json::Value = serde_json::from_str(&real).unwrap();
    // 4 * 1120 * 834 * 24 / 1024 = 87570
    assert_eq!(real_v["usage"]["completion_tokens"], 87_570);

    // 没有 framespersecond：按 24
    let mut no_fps = r#"{"duration":5,"usage":{"completion_tokens":1,"total_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut no_fps, Some(&c_720), "{}", &resolved, Some(&PixelPlan::FrozenArea(1280.0 * 720.0)), "{}").unwrap();
    let nf: serde_json::Value = serde_json::from_str(&no_fps).unwrap();
    // 5 * 1280 * 720 * 24 / 1024 = 108000
    assert_eq!(nf["usage"]["completion_tokens"], 108_000);

    // 没拿到成片宽高：不推算，仍按倍率
    let mut mul_resolved = forward::ResolvedForward::default();
    mul_resolved.res_mul.insert("720p".to_string(), 2.0);
    let mut fallback = r#"{"duration":5,"framespersecond":24,"usage":{"completion_tokens":10000,"total_tokens":10000}}"#.to_string();
    let m = apply_s1_res_mul_with_plan(&mut fallback, Some(&c_720), "{}", &mul_resolved, None, "{}").unwrap();
    assert!((m - 2.0).abs() < 1e-9);
    let f: serde_json::Value = serde_json::from_str(&fallback).unwrap();
    assert_eq!(f["usage"]["completion_tokens"], 20000);

    // pixel 模式叠加 res_mul（支持 >1 覆盖二阶段成本，也支持 0<mul<1 按比例缩放）
    let mut pixel_mul = forward::ResolvedForward::default();
    pixel_mul.res_mul.insert("480p".to_string(), 1.5);
    pixel_mul.res_mul.insert("720p".to_string(), 0.5);
    let c_480_s1 = serde_json::json!({"token_mode":"pixel","resolution":"480p","pixel_src":"s1"});
    let mut p480 =
        r#"{"duration":5,"framespersecond":24,"usage":{"completion_tokens":1,"total_tokens":1}}"#
            .to_string();
    let m480 = apply_s1_res_mul_with_plan(&mut p480, Some(&c_480_s1), "{}", &pixel_mul, Some(&PixelPlan::FrozenArea(864.0 * 496.0)), "{}").unwrap();
    assert!((m480 - 1.5).abs() < 1e-9);
    let v480: serde_json::Value = serde_json::from_str(&p480).unwrap();
    // 5 * 864 * 496 * 24 / 1024 * 1.5 = 75330
    assert_eq!(v480["usage"]["completion_tokens"], 75_330);
    assert_eq!(v480["usage"]["total_tokens"], 75_330);

    // pixel 模式支持 0 < mul < 1（不限制 >= 1）
    let mut discount_body =
        r#"{"duration":5,"framespersecond":24,"usage":{"completion_tokens":1,"total_tokens":1}}"#
            .to_string();
    let m_disc = apply_s1_res_mul_with_plan(&mut discount_body, Some(&c_720), "{}", &pixel_mul, Some(&PixelPlan::FrozenArea(1280.0 * 720.0)), "{}").unwrap();
    assert!((m_disc - 0.5).abs() < 1e-9);
    let vd: serde_json::Value = serde_json::from_str(&discount_body).unwrap();
    // 5 * 1280 * 720 * 24 / 1024 * 0.5 = 54000
    assert_eq!(vd["usage"]["completion_tokens"], 54_000);
}

#[test]
fn test_cascade_pixel_area_and_plan_routing() {
    // 完整 16 组官方面积表（含 480p 2.0 vs 2.5 差异）与表外档位返回 None
    assert_eq!(seedance_area("480p", "16:9", false), Some(428_544.0));
    assert_eq!(seedance_area("480p", "9:16", true), Some(409_920.0));
    assert_eq!(seedance_area("480p", "4:3", true), Some(421_120.0));
    assert_eq!(seedance_area("480p", "1:1", false), Some(409_600.0));
    assert_eq!(seedance_area("720p", "16:9", false), Some(921_600.0));
    assert_eq!(seedance_area("720p", "9:16", true), Some(921_600.0));
    assert_eq!(seedance_area("720p", "4:3", false), Some(927_408.0));
    assert_eq!(seedance_area("1080p", "21:9", true), Some(2_086_876.0));
    assert_eq!(seedance_area("4k", "1:1", true), Some(8_294_400.0));
    assert_eq!(seedance_area("2k", "16:9", true), None);
    assert_eq!(seedance_area("540p", "16:9", false), None);
    assert_eq!(seedance_area("720p", "adaptive", true), None);

    let s2 = r#"{"result":{"video_url":"https://s2.example/final.mp4"}}"#;

    // ① 同档直取：480p←480p 哪怕有 S2 URL 也不走探测，直接复用 S1 官方 token
    let c_480 = serde_json::json!({"token_mode":"pixel","resolution":"480p"});
    let s1_480 = serde_json::json!({
        "resolution": "480p", "ratio": "16:9", "model": "doubao-seedance-2-5-260628",
        "usage": {"completion_tokens": 48038}
    });
    assert_eq!(
        decide_pixel_plan(&c_480, &s1_480, "{}", Some(s2)),
        Some(PixelPlan::ReuseS1(48_038))
    );

    // ② 480p←720p：0 网络查表，按 S1 model 区分 2.0(864×496) 与 2.5(854×480)
    let s1_720_20 = serde_json::json!({
        "resolution": "720p", "ratio": "16:9", "model": "doubao-seedance-2-0-260128",
        "usage": {"completion_tokens": 108000}
    });
    let s1_720_25 = serde_json::json!({
        "resolution": "720p", "ratio": "16:9", "model": "doubao-seedance-2-5-260628",
        "usage": {"completion_tokens": 108000}
    });
    assert_eq!(
        decide_pixel_plan(&c_480, &s1_720_20, "{}", Some(s2)),
        Some(PixelPlan::Area(428_544.0))
    );
    assert_eq!(
        decide_pixel_plan(&c_480, &s1_720_25, "{}", Some(s2)),
        Some(PixelPlan::Area(409_920.0))
    );

    // ② 720p←480p 且 S1 缺 ratio → 回退请求体 ratio 命中官方面积表
    let c_720 = serde_json::json!({"token_mode":"pixel","resolution":"720p"});
    let s1_no_ratio = serde_json::json!({"resolution":"480p","usage":{"completion_tokens":50220}});
    assert_eq!(
        decide_pixel_plan(&c_720, &s1_no_ratio, r#"{"ratio":"4:3"}"#, Some(s2)),
        Some(PixelPlan::Area(927_408.0))
    );

    // ③ 表外档位（2k / 540p）走探测：有 S2 探 S2，skip_s2 无 S2 探 S1
    let c_2k = serde_json::json!({"token_mode":"pixel","resolution":"2k"});
    let s1_with_url = serde_json::json!({
        "resolution": "1080p", "ratio": "16:9",
        "content": {"video_url": "https://s1.example/base.mp4"}
    });
    assert_eq!(
        decide_pixel_plan(&c_2k, &s1_with_url, "{}", Some(s2)),
        Some(PixelPlan::ProbeUrl("https://s2.example/final.mp4".to_string()))
    );
    assert_eq!(
        decide_pixel_plan(&c_2k, &s1_with_url, "{}", None),
        Some(PixelPlan::ProbeUrl("https://s1.example/base.mp4".to_string()))
    );
    // 非 pixel 模式返回 None
    assert_eq!(
        decide_pixel_plan(&serde_json::json!({"resolution":"720p"}), &s1_480, "{}", Some(s2)),
        None
    );
}

#[test]
fn test_cascade_pixel_official_cases() {
    let resolved = forward::ResolvedForward::default();

    // TC-01：同档直取（480p←480p）并保留 res_mul 叠加能力（1.0 / 1.5 / 0.5）
    let c_480 = serde_json::json!({"token_mode":"pixel","resolution":"480p"});
    let mut tc01 = r#"{"resolution":"480p","duration":5,"framespersecond":24,"usage":{"prompt_tokens":100,"completion_tokens":50220,"total_tokens":50320}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc01, Some(&c_480), "{}", &resolved, Some(&PixelPlan::ReuseS1(50_220)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc01).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 50_220);
    assert_eq!(v["usage"]["total_tokens"], 50_220);
    assert!(v["usage"].get("prompt_tokens").is_none());

    let mut pixel_mul = forward::ResolvedForward::default();
    pixel_mul.res_mul.insert("480p".to_string(), 1.5);
    pixel_mul.res_mul.insert("720p".to_string(), 0.5);
    let mut tc01_mul = r#"{"resolution":"480p","duration":5,"usage":{"completion_tokens":50220}}"#.to_string();
    let m480 = apply_s1_res_mul_with_plan(
        &mut tc01_mul,
        Some(&c_480),
        "{}",
        &pixel_mul,
        Some(&PixelPlan::ReuseS1(50_220)), "{}"
    ).unwrap();
    assert!((m480 - 1.5).abs() < 1e-9);
    let v: serde_json::Value = serde_json::from_str(&tc01_mul).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 75_330);

    // TC-02：Seedance 2.5 480p←720p 16:9 5s(121帧) 无输入 = 48,437.8125 -> 48,438
    let mut tc02 = r#"{"resolution":"720p","duration":5,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc02, Some(&c_480), "{}", &resolved, Some(&PixelPlan::Area(409_920.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc02).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 48_438);

    // TC-03：Seedance 2.5 480p←720p 16:9 2s 输入 + 4s 输出触发保底 3+4=7s(169帧) -> 67,652.8125 -> 67,653
    let c_480_in2 = serde_json::json!({"token_mode":"pixel","resolution":"480p","input_duration":2.0});
    let mut tc03 = r#"{"resolution":"720p","duration":4,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc03, Some(&c_480_in2), "{}", &resolved, Some(&PixelPlan::Area(409_920.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc03).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 67_653);

    // TC-04：720p/16:9 2s 输入 + 5s 输出触发保底 max(2,4)+5=9s(217帧) -> 195,300
    let c_720_in2 = serde_json::json!({"token_mode":"pixel","resolution":"720p","input_duration":2.0});
    let mut tc04 = r#"{"resolution":"480p","duration":5,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc04, Some(&c_720_in2), "{}", &resolved, Some(&PixelPlan::Area(921_600.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc04).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 195_300);

    // TC-05：720p/4:3 30s 输入 + 5s 输出超保底按 35s(841帧) -> 761,670
    let c_720_in30 = serde_json::json!({"token_mode":"pixel","resolution":"720p","input_duration":30.0});
    let mut tc05 = r#"{"resolution":"480p","duration":5,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc05, Some(&c_720_in30), "{}", &resolved, Some(&PixelPlan::Area(927_408.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc05).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 761_670);

    // TC-06：1080p/21:9 3s 输入 + 5s 输出触发保底 9s(217帧) -> 442,238
    let c_1080_in3 = serde_json::json!({"token_mode":"pixel","resolution":"1080p","input_duration":3.0});
    let mut tc06 = r#"{"resolution":"480p","duration":5,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc06, Some(&c_1080_in3), "{}", &resolved, Some(&PixelPlan::Area(2_086_876.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc06).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 442_238);

    // TC-07：4k/16:9 5s(121帧) 无输入（缺 framespersecond 按 24）-> 980,100
    let c_4k = serde_json::json!({"token_mode":"pixel","resolution":"4k"});
    let mut tc07 = r#"{"resolution":"1080p","duration":5,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc07, Some(&c_4k), "{}", &resolved, Some(&PixelPlan::Area(8_294_400.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc07).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 980_100);

    // TC-08：官方实测对齐 — 1080p/16:9 30s(721帧) = 1,460,025；480p/4:3 4s(97帧) = 39,891；小数输入 3.24s 向上取整为 4s
    let c_1080 = serde_json::json!({"token_mode":"pixel","resolution":"1080p"});
    let mut tc08_a = r#"{"resolution":"720p","duration":30,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc08_a, Some(&c_1080), "{}", &resolved, Some(&PixelPlan::Area(2_073_600.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc08_a).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 1_460_025);

    let mut tc08_b = r#"{"resolution":"720p","duration":4,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc08_b, Some(&c_480), "{}", &resolved, Some(&PixelPlan::Area(421_120.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc08_b).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 39_891);

    let c_480_frac = serde_json::json!({"token_mode":"pixel","resolution":"480p","input_duration":3.24});
    let mut tc08_c = r#"{"resolution":"720p","duration":4,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    apply_s1_res_mul_with_plan(&mut tc08_c, Some(&c_480_frac), "{}", &resolved, Some(&PixelPlan::Area(409_920.0)), "{}").unwrap();
    let v: serde_json::Value = serde_json::from_str(&tc08_c).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 77_260);

    // pixel 模式支持 0 < mul < 1 按比例缩放
    let c_720 = serde_json::json!({"token_mode":"pixel","resolution":"720p"});
    let mut disc = r#"{"duration":5,"usage":{"completion_tokens":1}}"#.to_string();
    let m_disc = apply_s1_res_mul_with_plan(&mut disc, Some(&c_720), "{}", &pixel_mul, Some(&PixelPlan::Area(921_600.0)), "{}").unwrap();
    assert!((m_disc - 0.5).abs() < 1e-9);
    let v: serde_json::Value = serde_json::from_str(&disc).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 54_450);

    // 探测失败（plan = None）→ 回退按 res_mul 放大 S1 usage
    let mut fb_resolved = forward::ResolvedForward::default();
    fb_resolved.res_mul.insert("720p".to_string(), 2.0);
    let mut fb = r#"{"resolution":"480p","duration":5,"usage":{"completion_tokens":10000,"total_tokens":10000}}"#.to_string();
    let m = apply_s1_res_mul_with_plan(&mut fb, Some(&c_720), "{}", &fb_resolved, None, "{}").unwrap();
    assert!((m - 2.0).abs() < 1e-9);
    let v: serde_json::Value = serde_json::from_str(&fb).unwrap();
    assert_eq!(v["usage"]["completion_tokens"], 20_000);
}

#[test]
fn test_s2_retry_task_ids_trace_only_on_retry_and_sanitized_for_user() {
    let s1_post = serde_json::json!({"id": "cgt-s1"});
    let submit = |prev: &serde_json::Value, id: &str, retry: i64, ts: i64| {
        let mut obj = serde_json::json!({
            "stage1": s1_post,
            "stage2": {"task_id": id, "success": true},
            "s2_submitted_at": ts,
            "s2_retry": retry,
        });
        preserve_s2_retry_trace(&mut obj, prev, Some(id));
        obj
    };
    let now = 1_730_000_000_i64;

    // 1. 首次提交（无重试）：严禁写入 s2_retry_task_ids；无重试终态失败零冗余字段
    let raw0 = submit(&s1_post, "amk-s2-001", 0, now);
    assert_eq!(raw0["s2_retry"], 0);
    assert!(raw0.get("s2_retry_task_ids").is_none());
    let mut fail_no_retry = serde_json::json!({"stage1": s1_post, "stage2": "bad input"});
    preserve_s2_retry_trace(&mut fail_no_retry, &raw0, None);
    assert!(fail_no_retry.get("s2_retry").is_none());
    assert!(fail_no_retry.get("s2_retry_task_ids").is_none());

    // 2. 连续 3 次超时重提：按序记录 [001..004]，且序列化紧跟在 s2_retry 后
    let raw1 = submit(&raw0, "amk-s2-002", 1, now + 1200);
    let raw2 = submit(&raw1, "amk-s2-003", 2, now + 2400);
    let raw3 = submit(&raw2, "amk-s2-004", 3, now + 3600);
    let raw3_str = raw3.to_string();
    assert_eq!(raw3["s2_retry"], 3);
    assert_eq!(
        raw3["s2_retry_task_ids"],
        serde_json::json!(["amk-s2-001", "amk-s2-002", "amk-s2-003", "amk-s2-004"])
    );
    let retry_pos = raw3_str.find("\"s2_retry\":3").unwrap();
    let ids_pos = raw3_str.find("\"s2_retry_task_ids\":").unwrap();
    let sub_pos = raw3_str.find("\"s2_submitted_at\":").unwrap();
    assert!(retry_pos < ids_pos && ids_pos < sub_pos);

    // 重提耗尽后终态失败：仍完整保留 s2_retry 与全部历次阶段二任务 ID
    let mut fail_after_retry = serde_json::json!({"stage1": s1_post, "stage2": "timeout"});
    preserve_s2_retry_trace(&mut fail_after_retry, &raw3, None);
    assert_eq!(fail_after_retry["s2_retry"], 3);
    assert_eq!(
        fail_after_retry["s2_retry_task_ids"],
        raw3["s2_retry_task_ids"]
    );

    // 3. 首次拿到 001 后任务失败转入退避，随后重提拿到 002：001 不因 stage2 变更为报错而丢失
    let mut backoff_val =
        serde_json::json!({"stage1": s1_post, "stage2": "InternalError", "s2_fail": 1});
    preserve_s2_retry_trace(&mut backoff_val, &raw0, None);
    assert_eq!(
        backoff_val["s2_retry_task_ids"],
        serde_json::json!(["amk-s2-001"])
    );
    let after_backoff = submit(&backoff_val, "amk-s2-002", 0, now + 15);
    assert_eq!(after_backoff["s2_fail"], 1);
    assert_eq!(
        after_backoff["s2_retry_task_ids"],
        serde_json::json!(["amk-s2-001", "amk-s2-002"])
    );

    // 4. 用户侧日志查询脱敏：严禁向普通用户泄露 s2_retry 与 s2_retry_task_ids
    let mut user_resp = Some(
        r#"{"stage1":{"id":"cgt-s1","status":"succeeded","content":{"video_url":"https://a/1.mp4"}},"stage2":{"result":{"video_url":"https://a/2.mp4"}}}"#
            .to_string(),
    );
    let mut user_post = Some(raw3_str);
    cascade_sanitize_for_user(
        &mut user_resp,
        &mut user_post,
        Some(r#"{"cascade":{"resolution":"720p"}}"#),
        true,
        "tsk_user_001",
        "doubao-seedance",
        200,
    );
    let sanitized_post = user_post.unwrap();
    assert!(!sanitized_post.contains("s2_retry"));
    assert!(!sanitized_post.contains("amk-s2-"));
}

#[test]
fn test_cascade_engine_and_tag_helpers() {
    let v = parse_tag_json(r#"{"cascade":{"engine":"Tencent","resolution":" 1080P ","s1_task_id":" cgt-123 "}}"#).unwrap();
    assert!(tag_is_tencent(&v));
    assert_eq!(cascade_json_ptr_in(&v, "/cascade/resolution", true).as_deref(), Some("1080p"));
    assert_eq!(cascade_json_ptr_in(&v, "/cascade/s1_task_id", false).as_deref(), Some("cgt-123"));
}

#[tokio::test]
async fn test_cascade_tencent_volc_resolution_and_mul_billing_closure() {
    use crate::models::BillingRule;

    let res_rule: BillingRule = serde_json::from_value(serde_json::json!({
        "id": 9001, "name": "级联分辨率计费测试", "billing_type": "tokens",
        "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
        "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "seedance2.0",
        "pricing_tiers": "[]",
        "extended_config": r#"{"resolution_rates":{"720p":{"without_video":23},"1080p":{"without_video":40}}}"#,
        "is_active": 1, "is_system": 1, "pid": "9001", "pricing_type": "tokens",
        "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "applied_multiplier": 1.0,
    }))
    .unwrap();
    assert!(cascade_check_resolution(Some(&res_rule), "", "720p").is_ok());
    assert!(cascade_check_resolution(Some(&res_rule), "standard", "1080p").is_ok());
    assert!(cascade_check_resolution(Some(&res_rule), "", "4k").is_err());

    #[cfg(feature = "plugin_volcengine_enhance")]
    {
        let volc_rule: BillingRule = serde_json::from_value(serde_json::json!({
            "id": 9002, "name": "火山增强价目表", "billing_type": "duration",
            "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
            "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
            "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "volc_enhance_cascade",
            "pricing_tiers": "[]",
            "extended_config": r#"{"price_table":{"standard|720p|no":0.1,"standard|1080p|yes":0.2,"pro|2k|no":0.3},"price_table_disabled":["standard|1080p|yes"]}"#,
            "is_active": 1, "is_system": 1, "pid": "9002", "pricing_type": "duration",
            "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
            "applied_multiplier": 1.0,
        }))
        .unwrap();
        // 火山按当前增强版本过滤且剔除禁用项；腾讯云传空版本串匹配已启用档位
        assert!(cascade_check_resolution(Some(&volc_rule), "standard", "720p").is_ok());
        assert!(cascade_check_resolution(Some(&volc_rule), "standard", "1080p").is_err());
        assert!(cascade_check_resolution(Some(&volc_rule), "standard", "2k").is_err());
        assert!(cascade_check_resolution(Some(&volc_rule), "", "2k").is_ok());
        assert!(cascade_check_resolution(Some(&volc_rule), "", "4k").is_err());
    }

    // `decide_pixel_plan` 惰性解析 req_content 验证
    let c_480 = serde_json::json!({"token_mode":"pixel","resolution":"480p"});
    let s1_missing = serde_json::json!({"resolution":"720p"});
    assert_eq!(
        decide_pixel_plan(&c_480, &s1_missing, r#"{"ratio":"16:9","model":"doubao-seedance-2-5"}"#, None),
        Some(PixelPlan::Area(409_920.0))
    );
    let s1_complete = serde_json::json!({"resolution":"720p","ratio":"16:9","model":"doubao-seedance-2-5"});
    assert_eq!(
        decide_pixel_plan(&c_480, &s1_complete, "not_json", None),
        Some(PixelPlan::Area(409_920.0))
    );

    // 腾讯云 mul 模式 + 火山 pixel 叠加 res_mul 端到端闭环
    let mut resolved = forward::ResolvedForward::default();
    resolved.res_mul.insert("1080p".into(), 2.25);
    resolved.res_mul.insert("720p".into(), 2.0);

    let mut tencent_body = r#"{"id":"cgt-tc","status":"succeeded","usage":{"completion_tokens":10000,"total_tokens":10000}}"#.to_string();
    let tencent_tag = r#"{"cascade":{"engine":"tencent","resolution":"1080p"}}"#;
    let m_tc = cascade_apply_s1_res_mul(&mut tencent_body, tencent_tag, "{}", &resolved, None, "{}").await.unwrap();
    assert!((m_tc - 2.25).abs() < 1e-9);
    let v_tc: serde_json::Value = serde_json::from_str(&tencent_body).unwrap();
    assert_eq!(v_tc["usage"]["completion_tokens"], 22_500);
    assert_eq!(v_tc["usage"]["total_tokens"], 22_500);

    let mut volc_body = r#"{"id":"cgt-volc","status":"succeeded","resolution":"480p","ratio":"16:9","duration":5,"framespersecond":24,"usage":{"completion_tokens":1}}"#.to_string();
    let volc_tag = r#"{"cascade":{"engine":"volc","resolution":"720p","token_mode":"pixel"}}"#;
    let m_volc = cascade_apply_s1_res_mul(&mut volc_body, volc_tag, "{}", &resolved, None, "{}").await.unwrap();
    assert!((m_volc - 2.0).abs() < 1e-9);
    let v_volc: serde_json::Value = serde_json::from_str(&volc_body).unwrap();
    assert_eq!(v_volc["usage"]["completion_tokens"], 217_800);
    assert_eq!(v_volc["usage"]["total_tokens"], 217_800);
}
