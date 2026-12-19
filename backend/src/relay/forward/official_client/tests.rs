/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::relay::forward::{enrich_client_poll, ClientPollCtx};
use serde_json::{json, Value};

#[test]
fn awaiting_only_when_new_accept_has_no_result() {
    assert!(awaiting_video_submit("", r#"{"la":1}"#));
    assert!(!awaiting_video_submit("", r#"{}"#));
    assert!(!awaiting_video_submit(r#"{"id":"x"}"#, r#"{"la":1}"#));
    assert!(!awaiting_video_submit(
        "",
        r#"{"la":1,"upstream_task":"up-1"}"#
    ));
}

#[test]
fn route_bodies_use_system_task_id() {
    let id = "tsk_abc";
    let openai = route_accept_body("/v1/video/generations", id, "m");
    assert!(openai.contains(id) && openai.contains("pending"));
    let volc = route_accept_body("/api/v3/contents/generations/tasks", id, "m");
    assert!(volc.contains(id));
    let ali: Value = serde_json::from_str(&route_accept_body(
        "/api/v1/services/aigc/video-generation/video-synthesis", id, "m",
    ))
    .unwrap();
    let ali_req = ali["request_id"].as_str().unwrap();
    assert_eq!(ali["output"]["task_id"], id);
    assert_eq!(ali["output"]["task_status"], "PENDING");
    assert!(uuid::Uuid::parse_str(ali_req).is_ok() && ali_req != id);
    let kling: Value =
        serde_json::from_str(&route_accept_body("/omni-video/kling-v3", id, "kling-v3")).unwrap();
    assert_eq!(kling["data"]["id"], id);
    assert!(uuid::Uuid::parse_str(kling["request_id"].as_str().unwrap()).is_ok());

    let poll = route_accept_body("/v1/video/generations/tsk_abc", id, "m");
    assert!(poll.contains(id) && poll.contains("pending"));
}

#[test]
fn wrap_minimax_v2_create_normalizes_edgeone_task_id_and_preserves_official() {
    let edgeone_post = r#"{"TaskId":"fl2va0000-s5-00000000-0000-4000-8000-000000000001"}"#;
    let wrapped = wrap_official_client("/v2/video_generation", edgeone_post, "MiniMax-H3", "", "");
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(
        v,
        json!({ "task_id": "fl2va0000-s5-00000000-0000-4000-8000-000000000001" })
    );

    let official_post = r#"{"task_id":"424010985738629"}"#;
    assert_eq!(
        wrap_official_client("/v2/video_generation", official_post, "MiniMax-H3", "", ""),
        official_post
    );
}

#[test]
fn wrap_kling_create_transforms_tencent_post_error() {
    let tencent_err = r#"{"Response":{"Error":{"Code":"MissingParameter","Message":"The request is missing a required parameter `ModelVersion`."},"RequestId":"61b9fc3a-1234"}}"#;
    let wrapped = wrap_official_client("/omni-video/kling-v3-omni", tencent_err, "kling-v3-omni", "", "");
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(v["code"], 400);
    assert_eq!(
        v["message"],
        "The request is missing a required parameter `ModelVersion`."
    );
    assert_eq!(v["request_id"], "61b9fc3a-1234");

    let tencent_ok = r#"{"Response":{"TaskId":"1250000000-kling-ok","RequestId":"tc-req-1"}}"#;
    let vo: Value = serde_json::from_str(&wrap_official_client(
        "/omni-video/kling-4.0",
        tencent_ok,
        "kling-4.0",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(vo["code"], 0);
    assert_eq!(vo["request_id"], "tc-req-1");
    assert_eq!(vo["data"]["id"], "1250000000-kling-ok");
}

#[test]
fn test_wrap_kling_query_transforms_tencent_usage_duration() {
    let bf = r#"{"duration_seconds":5.0,"video_ref_seconds":8.5}"#;
    // 1. 腾讯云原生 DescribeTaskDetail AigcVideoTask 轮询响应经计费特征注入官方字符串格式输出/输入时长
    let tencent_poll = r#"{
        "Response": {
            "Status": "FINISH",
            "TaskType": "AigcVideoTask",
            "AigcVideoTask": {
                "TaskId": "1250000000-kling-abc",
                "ErrCode": 0,
                "Message": "",
                "Output": {
                    "Usage": {
                        "InputSeconds": 8.5,
                        "OutputSeconds": 5.0,
                        "TotalSeconds": 13.5
                    },
                    "VideoUrl": "https://cos.myqcloud.com/output.mp4"
                }
            },
            "RequestId": "req-kling-1"
        }
    }"#;
    let wrapped = wrap_official_client("/tasks", tencent_poll, "", "", bf);
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(v["code"], 0);
    assert_eq!(v["message"], "SUCCEED");
    assert_eq!(v["request_id"], "req-kling-1");
    assert_eq!(v["data"][0]["id"], "1250000000-kling-abc");
    assert_eq!(v["data"][0]["status"], "succeeded");
    assert_eq!(v["data"][0]["message"], "");
    assert_eq!(v["data"][0]["outputs"][0]["duration"], "5");
    assert_eq!(v["data"][0]["outputs"][0]["url"], "https://cos.myqcloud.com/output.mp4");
    assert_eq!(v["data"][0]["usage"]["output_duration"], "5");
    assert_eq!(v["data"][0]["usage"]["input_duration"], "8.50");
    assert!(v["data"][0].get("billing").is_none());

    // 2. 经系统 tencent_usage_to_openai 组装的标准响应转可灵查询（非失败态不污染 data[0].message）
    let openai_poll = r#"{
        "id": "1250000000-kling-abc",
        "status": "succeeded",
        "message": "SUCCEED",
        "usage": {
            "prompt_tokens": 0,
            "completion_tokens": 0,
            "total_tokens": 0,
            "input_seconds": 8.5,
            "output_seconds": 5.0
        },
        "data": [
            { "url": "https://cos.myqcloud.com/output.mp4" }
        ]
    }"#;
    let wrapped_openai = wrap_official_client("/tasks", openai_poll, "", "", bf);
    let vo: Value = serde_json::from_str(&wrapped_openai).unwrap();
    assert_eq!(vo["code"], 0);
    assert_eq!(vo["data"][0]["message"], "");
    assert_eq!(vo["data"][0]["outputs"][0]["duration"], "5");
    assert_eq!(vo["data"][0]["usage"]["output_duration"], "5");
    assert_eq!(vo["data"][0]["usage"]["input_duration"], "8.50");
    assert!(vo["data"][0].get("billing").is_none());

    // 3. 验证 tencent_usage_to_openai 原样保持完美组装
    let u_json = serde_json::json!({
        "InputSeconds": 8.5,
        "OutputSeconds": 5.0,
        "TotalSeconds": 13.5
    });
    let parsed_usage = crate::relay::usage_extractor::tencent_usage_to_openai(&u_json);
    assert_eq!(parsed_usage["input_seconds"], 8.5);
    assert_eq!(parsed_usage["output_seconds"], 5.0);
    assert_eq!(parsed_usage["total_seconds"], 13.5);
}

#[test]
fn test_kling_official_poll_duration_across_vendors() {
    let ctx = ClientPollCtx {
        path: "/tasks",
        model: "kling-v3-omni",
        request_content: "",
        billing_features: r#"{"duration_seconds":8.0}"#,
        task_id: "tsk_kling_8s",
    };

    // 1. 腾讯云预包装即携带结算计费特征(3s + 8.5s参考视频)：落库体一次成型，轮询出口幂等不变
    let settled_log = wrap_official_client(
        "/tasks",
        r#"{"id":"tsk_tc_3s","status":"completed","data":[{"url":"https://cos.myqcloud.com/3s.mp4"}]}"#,
        "kling-v4",
        "",
        r#"{"duration_seconds":3.0,"video_ref_seconds":8.5}"#,
    );
    let vs: Value = serde_json::from_str(&settled_log).unwrap();
    assert_eq!(vs["data"][0]["outputs"][0]["duration"], "3");
    assert_eq!(vs["data"][0]["usage"]["output_duration"], "3");
    assert_eq!(vs["data"][0]["usage"]["input_duration"], "8.50");

    let tc_out = enrich_client_poll(
        "tencent_vod_video",
        &settled_log,
        ClientPollCtx {
            billing_features: r#"{"duration_seconds":3.0,"video_ref_seconds":8.5}"#,
            ..ctx
        },
    );
    assert_eq!(tc_out, settled_log);

    // 2. OpenAI 聚合商 / token103_video / fal_video 经 enrich_client_poll 直接采用 billing_features 时长
    let token103_poll = r#"{"id":"tsk_kling_8s","status":"succeeded","data":[{"id":"vid_0","url":"https://cdn.example.com/v.mp4"}]}"#;
    for target in ["openai", "token103_video"] {
        let out = enrich_client_poll(target, token103_poll, ctx);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["code"], 0);
        assert_eq!(v["data"][0]["status"], "succeeded");
        assert_eq!(v["data"][0]["outputs"][0]["duration"], "8");
        assert_eq!(v["data"][0]["usage"]["output_duration"], "8");
    }
    let fal_raw = r#"{"status":"COMPLETED","video":{"url":"https://fal.media/out.mp4"}}"#;
    let vf: Value = serde_json::from_str(&enrich_client_poll("fal_video", fal_raw, ctx)).unwrap();
    assert_eq!(vf["data"][0]["outputs"][0]["duration"], "8");
    assert_eq!(vf["data"][0]["usage"]["output_duration"], "8");

    // 3. 可灵信封缺失 outputs[].duration 时仅回填 video 项（保留 watermark_url，不污染 image 项）并补齐 usage
    let partial_kling = r#"{"code":0,"message":"SUCCEED","request_id":"req-1","data":[{"id":"tsk_kling_8s","status":"succeeded","outputs":[{"type":"video","id":"v_1","url":"https://kling.mp4","watermark_url":"https://kling_wm.mp4"},{"type":"image","id":"i_1","url":"https://kling.png"}]}]}"#;
    let vp: Value =
        serde_json::from_str(&enrich_client_poll("kling_video", partial_kling, ctx)).unwrap();
    assert_eq!(vp["data"][0]["outputs"][0]["duration"], "8");
    assert_eq!(vp["data"][0]["usage"]["output_duration"], "8");
    assert_eq!(
        vp["data"][0]["outputs"][0]["watermark_url"],
        "https://kling_wm.mp4"
    );
    assert!(vp["data"][0]["outputs"][1].get("duration").is_none());

    // 4. 原生可灵含真实物理时长与上游 billing：不覆写 outputs[].duration，剥离 billing 防泄露上游底价
    let native_with_billing = r#"{"code":0,"message":"SUCCEED","request_id":"req-2","data":[{"id":"tsk_kling_8s","status":"succeeded","outputs":[{"type":"video","id":"v_2","url":"https://kling2.mp4","duration":"8.04"}],"usage":{"output_duration":"8","input_duration":"4.50"},"billing":[{"charge_type":"cash","cash_type":"balance","amount":"1.20","currency":"CNY","list_price":"2.00"}]}]}"#;
    let vn: Value = serde_json::from_str(&enrich_client_poll(
        "kling_video",
        native_with_billing,
        ctx,
    ))
    .unwrap();
    assert_eq!(vn["data"][0]["outputs"][0]["duration"], "8.04");
    assert_eq!(vn["data"][0]["usage"]["output_duration"], "8");
    assert_eq!(vn["data"][0]["usage"]["input_duration"], "4.50");
    assert!(vn["data"][0].get("billing").is_none());

    // 5. 原生可灵已完整（含字符串 usage 且无 billing）时零拷贝原样透传
    let intact_kling = r#"{"code":0,"message":"SUCCEED","request_id":"req-3","data":[{"id":"tsk_kling_8s","status":"succeeded","outputs":[{"type":"video","id":"v_3","url":"https://kling3.mp4","duration":"8"}],"usage":{"output_duration":"8"}}]}"#;
    assert_eq!(
        enrich_client_poll("kling_video", intact_kling, ctx),
        intact_kling
    );

    // 6. 历史缓存数字型 input_duration 自动规整为两位小数字符串并补齐 output_duration
    let legacy_cached = r#"{"code":0,"message":"SUCCEED","request_id":"req-4","data":[{"id":"tsk_kling_8s","status":"succeeded","outputs":[{"type":"video","id":"v_4","url":"https://kling4.mp4","duration":"8"}],"usage":{"input_duration":8.5}}]}"#;
    let vl: Value =
        serde_json::from_str(&enrich_client_poll("tencent_vod_video", legacy_cached, ctx)).unwrap();
    assert_eq!(vl["data"][0]["usage"]["input_duration"], "8.50");
    assert_eq!(vl["data"][0]["usage"]["output_duration"], "8");
}

#[test]
fn test_wrap_vidu_create_success() {
    let tencent_create = r#"{"Response":{"TaskId":"1250000000-vidu999","RequestId":"req-v1"}}"#;
    let req_body = r#"{"prompt":"让小狗跑起来","duration":3,"resolution":"540p"}"#;
    let wrapped = wrap_official_client("/ent/v2/img2video", tencent_create, "viduq4", req_body, "");
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(v["task_id"], "1250000000-vidu999");
    assert_eq!(v["type"], "img2video");
    assert_eq!(v["state"], "created");
    assert_eq!(v["model"], "viduq4");
    assert_eq!(v["prompt"], "让小狗跑起来");
    assert_eq!(v["duration"], 3);
    assert_eq!(v["resolution"], "540p");
    assert!(v["created_at"].as_str().is_some());

    // 验证其他 3 种路由的 type 区分
    let wrap_text = wrap_official_client("/ent/v2/text2video", tencent_create, "viduq4", "", "");
    assert_eq!(serde_json::from_str::<Value>(&wrap_text).unwrap()["type"], "text2video");

    let wrap_se = wrap_official_client("/ent/v2/start-end2video", tencent_create, "viduq4", "", "");
    assert_eq!(serde_json::from_str::<Value>(&wrap_se).unwrap()["type"], "start-end2video");

    let wrap_ref = wrap_official_client("/ent/v2/reference2video", tencent_create, "viduq4", "", "");
    assert_eq!(serde_json::from_str::<Value>(&wrap_ref).unwrap()["type"], "reference2video");
}

#[test]
fn test_wrap_vidu_create_error() {
    let tencent_err = r#"{"Response":{"Error":{"Code":"FailedOperation","Message":"Balance insufficient."},"RequestId":"req-err"}}"#;
    let wrapped = wrap_official_client("/ent/v2/text2video", tencent_err, "viduq4", "", "");
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(v["code"], 400);
    assert_eq!(v["message"], "Balance insufficient.");
}

#[test]
fn test_wrap_vidu_query_success() {
    let openai_poll_succ = r#"{
        "id": "1250000000-vidu999",
        "object": "video.generation",
        "status": "completed",
        "created": 1791541496,
        "data": [
            {
                "url": "https://example.com/output.mp4",
                "last_frame_url": "https://example.com/cover.jpg"
            }
        ]
    }"#;
    let req_body = r#"{"type":"img2video","prompt":"dog running"}"#;
    let wrapped = wrap_official_client("/ent/v2/tasks/1250000000-vidu999/creations", openai_poll_succ, "viduq4", req_body, "");
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    // 关键断言：任务 id 参数名为 id 而不是 task_id
    assert_eq!(v["id"], "1250000000-vidu999");
    assert!(v.get("task_id").is_none());
    assert_eq!(v["type"], "img2video");
    assert_eq!(v["state"], "success");
    assert_eq!(v["err_code"], "");
    assert_eq!(v["err_msg"], "");
    let creations = v["creations"].as_array().unwrap();
    assert_eq!(creations.len(), 1);
    assert_eq!(creations[0]["id"], "1250000000-vidu999_0");
    assert_eq!(creations[0]["url"], "https://example.com/output.mp4");
    assert_eq!(creations[0]["cover_url"], "https://example.com/cover.jpg");
    assert!(v.get("created_at").is_none());
}

#[test]
fn test_wrap_vidu_query_processing() {
    let openai_poll_proc = r#"{
        "id": "1250000000-vidu999",
        "object": "video.generation",
        "status": "in_progress",
        "created": 1791541496
    }"#;
    let wrapped = wrap_official_client("/ent/v2/tasks/1250000000-vidu999/creations", openai_poll_proc, "viduq4", "", "");
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(v["id"], "1250000000-vidu999");
    assert!(v.get("task_id").is_none());
    assert_eq!(v["type"], "img2video");
    assert_eq!(v["state"], "processing");
    assert_eq!(v["err_code"], "");
    assert_eq!(v["err_msg"], "");
}

#[test]
fn test_wrap_vidu_query_failed() {
    let openai_poll_fail = r#"{
        "id": "1250000000-vidu999",
        "object": "video.generation",
        "status": "failed",
        "error": {
            "code": "AuditFailed",
            "message": "Sensitive content detected"
        }
    }"#;
    let wrapped = wrap_official_client("/ent/v2/tasks/1250000000-vidu999/creations", openai_poll_fail, "viduq4", "", "");
    let v: Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(v["id"], "1250000000-vidu999");
    assert!(v.get("task_id").is_none());
    assert_eq!(v["type"], "img2video");
    assert_eq!(v["state"], "failed");
    assert_eq!(v["err_code"], "AuditFailed");
    assert_eq!(v["err_msg"], "Sensitive content detected");
}

#[test]
fn test_wrap_vidu_query_passthrough() {
    // 已具备纯净官方查询结构，直接原样透传
    let raw_clean = r#"{"id":"task-123","state":"success","type":"img2video","err_code":"","creations":[]}"#;
    let wrapped = wrap_official_client("/ent/v2/tasks/task-123/creations", raw_clean, "viduq4", "", "");
    assert_eq!(wrapped, raw_clean);
}

#[test]
fn test_to_official_query_path_vidu() {
    let path = to_official_query_path("/ent/v2/img2video", "task_abc");
    assert_eq!(path, "/ent/v2/tasks/task_abc/creations");

    let path_text = to_official_query_path("/ent/v2/text2video", "task_xyz");
    assert_eq!(path_text, "/ent/v2/tasks/task_xyz/creations");
}

#[test]
fn test_wrap_volcengine_query_preserves_cancelled_status_with_model_mapping() {
    let raw = r#"{"id":"cgt-20261201-8cv10","model":"doubao-seedance-2-0-260128-G-0","status":"cancelled","created_at":1796090922,"updated_at":1796090999,"service_tier":"default"}"#;
    let wrapped = wrap_official_client(
        "/api/v3/contents/generations/tasks/cgt-20261201-8cv10",
        raw,
        "doubao-seedance-2-0-260128",
        "",
        "",
    );
    let v: serde_json::Value = serde_json::from_str(&wrapped).unwrap();
    assert_eq!(v["status"], "cancelled");
    assert_eq!(v["model"], "doubao-seedance-2-0-260128");
    assert_eq!(v["id"], "cgt-20261201-8cv10");
}

#[test]
fn wrap_volcengine_create_strips_non_official_fields_and_aligns_task_id() {
    let ep = "/api/v3/contents/generations/tasks";

    // 1. 第三方中转同时返回 id + task_id：剥离非官方 task_id 并对齐 logs.task_id 口径（find_id 优先 task_id）
    let dual_id = r#"{"id":"cgt-20261204184341-gv9eh","task_id":"task_ASG7vrBI9FQt4mwWwLFo14QDP84m8Sba"}"#;
    assert_eq!(
        wrap_official_client(ep, dual_id, "doubao-seedance-2-0-mini-260615", "", ""),
        r#"{"id":"task_ASG7vrBI9FQt4mwWwLFo14QDP84m8Sba"}"#
    );

    // 2. 纯净官方直连响应保持 {"id": "..."}
    let official = r#"{"id":"cgt-20261204184341-gv9eh"}"#;
    assert_eq!(
        wrap_official_client(ep, official, "doubao-seedance-2-0-mini-260615", "", ""),
        official
    );

    // 3. 剥离多余非官方根字段，严格只留 {"id": "..."}
    let extra = r#"{"id":"cgt-1","model":"doubao-seedance","extra":"foo"}"#;
    assert_eq!(
        wrap_official_client(ep, extra, "doubao-seedance", "", ""),
        r#"{"id":"cgt-1"}"#
    );

    // 4. 错误响应原样透传
    let err = r#"{"error":{"code":"InvalidParameter","message":"bad"}}"#;
    assert_eq!(
        wrap_official_client(ep, err, "doubao-seedance", "", ""),
        err
    );
}

#[test]
fn wrap_dashscope_official_create_and_query_envelopes() {
    let create_ep = "/api/v1/services/aigc/video-generation/video-synthesis";
    let query_ep = "/api/v1/tasks/a7cf2767-1627-43d5-9b45-4b1a74b98f84";
    assert_eq!(
        to_official_query_path(create_ep, "hw-1"),
        "/api/v1/tasks/hw-1"
    );

    // 1. 第三方 POST 创建成功 & 报错 → 百炼官方信封；原生直通不破坏
    let third_create = r#"{"id":"hw-1","status":"pending"}"#;
    let wrapped_create: Value = serde_json::from_str(&wrap_official_client(
        create_ep,
        third_create,
        "happywan",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(wrapped_create["output"]["task_id"], "hw-1");
    assert_eq!(wrapped_create["output"]["task_status"], "PENDING");
    assert!(uuid::Uuid::parse_str(wrapped_create["request_id"].as_str().unwrap()).is_ok());

    let third_err = r#"{"error":{"code":"BadInput","message":"invalid prompt"}}"#;
    let wrapped_err: Value = serde_json::from_str(&wrap_official_client(
        create_ep, third_err, "happywan", "", "",
    ))
    .unwrap();
    assert_eq!(wrapped_err["code"], "BadInput");
    assert_eq!(wrapped_err["message"], "invalid prompt");
    assert!(wrapped_err.get("output").is_none());

    let native_ok = r#"{"request_id":"req-1","output":{"task_id":"hw-1","task_status":"PENDING"}}"#;
    assert_eq!(
        wrap_official_client(create_ep, native_ok, "happywan", "", ""),
        native_ok
    );
    let native_err = r#"{"code":"InvalidApiKey","message":"bad key","request_id":"req-2"}"#;
    let wrapped_native_err: Value = serde_json::from_str(&wrap_official_client(
        create_ep, native_err, "happywan", "", "",
    ))
    .unwrap();
    assert_eq!(wrapped_native_err["code"], "InvalidApiKey");
    assert_eq!(wrapped_native_err["message"], "bad key");
    assert_eq!(wrapped_native_err["request_id"], "req-2");

    // 2. 截图同款第三方 running 扁平响应 → 标准 RUNNING（无 end_time、无根级 model）
    let third_running = r#"{"created":1796717179,"id":"a7cf2767-1627-43d5-9b45-4b1a74b98f84","task_id":"a7cf2767-1627-43d5-9b45-4b1a74b98f84","taskId":"a7cf2767-1627-43d5-9b45-4b1a74b98f84","model":"happywan","status":"running","finished_at":1796717179,"data":[],"progress":75}"#;
    let req_json = r#"{"model":"happywan","input":{"prompt":"一只小猫在屋顶奔跑"},"parameters":{"resolution":"720P","duration":5}}"#;
    let wrapped_run: Value = serde_json::from_str(&wrap_official_client(
        query_ep,
        third_running,
        "happywan",
        req_json,
        "",
    ))
    .unwrap();
    assert_eq!(
        wrapped_run["output"]["task_id"],
        "a7cf2767-1627-43d5-9b45-4b1a74b98f84"
    );
    assert_eq!(wrapped_run["output"]["task_status"], "RUNNING");
    assert!(wrapped_run["output"].get("orig_prompt").is_none());
    assert!(wrapped_run["output"].get("submit_time").is_some());
    assert!(wrapped_run["output"].get("end_time").is_none());
    assert!(wrapped_run.get("model").is_none());

    // 异构第三方渠道经 enrich_client_poll 自动转百炼官方；同源 dashscope 原生直通；OpenAI /v1/tasks/ 不误转
    let enriched_run: Value = serde_json::from_str(&enrich_client_poll(
        "token103_video",
        third_running,
        ClientPollCtx {
            path: query_ep,
            model: "happywan",
            request_content: req_json,
            ..Default::default()
        },
    ))
    .unwrap();
    assert_eq!(enriched_run["output"]["task_status"], "RUNNING");
    let native_query =
        r#"{"request_id":"req-1","output":{"task_id":"t1","task_status":"RUNNING"}}"#;
    assert_eq!(
        enrich_client_poll(
            "dashscope",
            native_query,
            ClientPollCtx {
                path: "/api/v1/tasks/t1",
                model: "happywan",
                ..Default::default()
            }
        ),
        native_query
    );
    let openai_passthrough: Value = serde_json::from_str(&enrich_client_poll(
        "openai",
        third_running,
        ClientPollCtx {
            path: "/v1/tasks/a7cf2767-1627-43d5-9b45-4b1a74b98f84",
            model: "happywan",
            request_content: req_json,
            ..Default::default()
        },
    ))
    .unwrap();
    assert_eq!(openai_passthrough["status"], "running");
    assert!(openai_passthrough.get("output").is_none());

    // 3. 第三方成功（含尾帧与 billing_features）→ 标准 SUCCEEDED + 纯净官方 usage（过滤第三方脏字段）
    let third_succ = r#"{"id":"hw-2","status":"completed","created":1796717179,"finished_at":1796717200,"data":[{"url":"https://cdn.example.com/hw.mp4","last_frame_url":"https://cdn.example.com/last.jpg"}],"usage":{"prompt_tokens":0,"completion_tokens":288825,"total_tokens":288825}}"#;
    let bf = r#"{"duration_seconds":6.0,"video_ref_seconds":3.0,"resolution":"1080p"}"#;
    let wrapped_succ: Value = serde_json::from_str(&enrich_client_poll(
        "openai",
        third_succ,
        ClientPollCtx {
            path: "/api/v1/tasks/hw-2",
            model: "happywan-prime",
            request_content: req_json,
            billing_features: bf,
            task_id: "hw-2",
        },
    ))
    .unwrap();
    assert_eq!(wrapped_succ["output"]["task_status"], "SUCCEEDED");
    assert_eq!(wrapped_succ["output"]["orig_prompt"], "一只小猫在屋顶奔跑");
    assert_eq!(
        wrapped_succ["output"]["video_url"],
        "https://cdn.example.com/hw.mp4"
    );
    assert_eq!(
        wrapped_succ["output"]["last_frame_url"],
        "https://cdn.example.com/last.jpg"
    );
    assert!(wrapped_succ["output"].get("end_time").is_some());
    assert_eq!(wrapped_succ["output"]["output_format"], "mp4");
    assert_eq!(wrapped_succ["usage"]["video_count"], 1);
    assert_eq!(wrapped_succ["usage"]["output_video_duration"], 6.0);
    assert_eq!(wrapped_succ["usage"]["input_video_duration"], 3.0);
    assert_eq!(wrapped_succ["usage"]["duration"], 9.0);
    assert_eq!(wrapped_succ["usage"]["SR"], 1080);
    assert_eq!(wrapped_succ["usage"]["fps"], 24);
    assert_eq!(wrapped_succ["usage"]["ratio"], "16:9");
    assert!(wrapped_succ["usage"].get("output_format").is_none());
    assert!(wrapped_succ["usage"].get("prompt_tokens").is_none());
    assert!(wrapped_succ["usage"].get("completion_tokens").is_none());
    assert!(wrapped_succ["usage"].get("total_tokens").is_none());

    // 最小化成功体（上游无 usage、无 billing_features）按官方默认值与请求参数补齐全部 7 字段
    let min_succ: Value = serde_json::from_str(&wrap_official_client(
        "/api/v1/tasks/hw-min",
        r#"{"id":"hw-min","status":"completed","data":[{"url":"https://cdn.example.com/min.mp4"}]}"#,
        "happywan",
        req_json,
        "",
    ))
    .unwrap();
    assert_eq!(min_succ["output"]["output_format"], "mp4");
    assert_eq!(min_succ["usage"]["video_count"], 1);
    assert_eq!(min_succ["usage"]["input_video_duration"], 0.0);
    assert_eq!(min_succ["usage"]["output_video_duration"], 5.0);
    assert_eq!(min_succ["usage"]["duration"], 5.0);
    assert_eq!(min_succ["usage"]["fps"], 24);
    assert_eq!(min_succ["usage"]["SR"], 720);
    assert_eq!(min_succ["usage"]["ratio"], "16:9");
    assert!(min_succ["usage"].get("output_format").is_none());

    // 4. 取消态与失败终态（含 format_async_task_failed）
    let canceled: Value = serde_json::from_str(&wrap_official_client(
        query_ep,
        r#"{"id":"hw-3","status":"cancelled"}"#,
        "happywan",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(canceled["output"]["task_status"], "CANCELED");

    let failed: Value =
        serde_json::from_str(&crate::relay::response_formatter::format_async_task_failed(
            "/api/v1/tasks/t1",
            "视频",
            "t1",
            "bad input",
            Some(400),
        ))
        .unwrap();
    assert_eq!(failed["output"]["task_id"], "t1");
    assert_eq!(failed["output"]["task_status"], "FAILED");
    assert_eq!(failed["output"]["code"], "400");
    assert_eq!(failed["output"]["message"], "bad input");
}

#[test]
fn test_official_client_wrap_magi_and_needs_wrap_matrix() {
    let wrap = |p: &str, raw: &str, m: &str| -> Value {
        serde_json::from_str(&wrap_official_client(p, raw, m, "", "")).unwrap()
    };
    // 5. 客户端经 /compatible/ark/... 查询但上游实际走原生 /miga/v2/generations 时，
    //    official_client 自动将原生 output.videoUrl / canceled 包装为 Ark content.video_url / cancelled
    let native_done = r#"{"id":"task_1","status":"succeeded","output":{"videoUrl":"https://cdn.example.com/out.mp4"}}"#;
    let wrapped_done = wrap(
        "/compatible/ark/api/v3/contents/generations/tasks/task_1",
        native_done,
        "magi-2",
    );
    assert_eq!(wrapped_done["status"], "succeeded");
    assert_eq!(
        wrapped_done["content"]["video_url"],
        "https://cdn.example.com/out.mp4"
    );

    let native_canceled = r#"{"id":"task_2","status":"canceled"}"#;
    let wrapped_cancel = wrap(
        "/compatible/ark/api/v3/contents/generations/tasks/task_2",
        native_canceled,
        "magi-2",
    );
    assert_eq!(wrapped_cancel["status"], "cancelled");

    // 6. 同源直通、异构自动转：5 套官方路由各自同源 target_type 与 tkeapi/fal_video 直通，
    //    现有及未来任意异构上游自动转译
    for (route, same_origin) in [
        ("/api/v3/contents/generations/tasks/cgt-1", "volcengine"),
        ("/compatible/ark/api/v3/contents/generations/tasks/t1", "volcengine"),
        ("/tasks", "kling_video"),
        ("/omni-video/kling-v3", "kling_video"),
        ("/v2/query/video_generation/m1", "minimax_video"),
        ("/ent/v2/img2video", "vidu"),
        ("/v2/generations/task_1", "magi_video"),
        ("/api/v1/tasks/task-1", "dashscope"),
        ("/api/v1/services/aigc/video-generation/video-synthesis", "dashscope"),
    ] {
        assert!(!needs_official_client_wrap(route, same_origin));
        assert!(!needs_official_client_wrap(route, "tkeapi"));
        assert!(!needs_official_client_wrap(route, "fal_video"));
        assert!(needs_official_client_wrap(route, "tencent_vod_video"));
        assert!(needs_official_client_wrap(route, "future_vendor_video"));
    }
    assert!(needs_official_client_wrap(
        "/compatible/ark/api/v3/contents/generations/tasks/task_1",
        "magi_video"
    ));
    assert!(needs_official_client_wrap(
        "/v2/generations/task_1",
        "token103_magi"
    ));

    let t103_poll = r#"{"id":"vid-magi-1","status":"succeeded","data":[{"video_url":"https://cdn.example.com/t103_magi.mp4"}]}"#;
    let magi_wrapped = wrap("/v2/generations/vid-magi-1", t103_poll, "magi-2");
    assert_eq!(magi_wrapped["id"], "vid-magi-1");
    assert_eq!(magi_wrapped["status"], "succeeded");
    assert_eq!(
        magi_wrapped["output"]["videoUrl"],
        "https://cdn.example.com/t103_magi.mp4"
    );
    assert!(magi_wrapped["createdAt"].is_string());
    assert!(magi_wrapped["safetyIdentifier"].is_null());
    let magi_with_sid: Value = serde_json::from_str(&wrap_official_client("/v2/generations/vid-magi-1", t103_poll, "magi-2", r#"{"safety_identifier":"sid_native_1"}"#, "")).unwrap();
    assert_eq!(magi_with_sid["safetyIdentifier"], "sid_native_1");
    let magi_cancel = wrap(
        "/v2/generations/vid-magi-2",
        r#"{"id":"vid-magi-2","status":"cancelled"}"#,
        "magi-2",
    );
    assert_eq!(magi_cancel["status"], "canceled");

    // POST 创建严格只回 {"id"}；异构 running 归一为官方 processing
    assert_eq!(
        wrap_official_client("/v2/generations", r#"{"id":"rvid-1","status":"queued"}"#, "magi-2", "", ""),
        r#"{"id":"rvid-1"}"#
    );
    assert_eq!(route_accept_body("/v2/generations", "cgt-1", "magi-2"), r#"{"id":"cgt-1"}"#);
    let running = wrap(
        "/v2/generations/t1",
        r#"{"id":"t1","status":"running","service_tier":"default"}"#,
        "magi-2",
    );
    assert_eq!(running["status"], "processing");

    // 7. 火山官方体带别名映射时原位替换 model，保留原生扩展字段不丢弃
    let volc_with_ext = r#"{"id":"cgt-ext","model":"upstream-alias","status":"succeeded","service_tier":"default","framespersecond":24,"content":{"video_url":"https://cdn.example.com/v.mp4"}}"#;
    let volc_wrapped = wrap(
        "/api/v3/contents/generations/tasks/cgt-ext",
        volc_with_ext,
        "client-model",
    );
    assert_eq!(volc_wrapped["model"], "client-model");
    assert_eq!(volc_wrapped["framespersecond"], 24);
}

#[test]
fn test_official_route_alignment_across_magi_ark_and_third_party_vendors() {
    use super::super::poll_enrich::normalize_volcengine_poll_body;

    // 1. 用户实测 103Token /v1/videos/{id} 进行中 & 成功体对齐 Sand.ai 原生(/v2/generations)与 Ark(/compatible/ark/...)
    let t103_running = r#"{
        "created": 1796893279,
        "id": "rvid-00000000000000000000000000000002",
        "task_id": "rvid-00000000000000000000000000000002",
        "taskId": "rvid-00000000000000000000000000000002",
        "model": "magi-2",
        "status": "running",
        "finished_at": 1796893279,
        "data": []
    }"#;
    let t103_succ = r#"{
        "created": 1796893279,
        "id": "rvid-00000000000000000000000000000002",
        "task_id": "rvid-00000000000000000000000000000002",
        "taskId": "rvid-00000000000000000000000000000002",
        "model": "magi-2",
        "status": "succeeded",
        "finished_at": 1796893419,
        "data": [{"video_url": "https://cdn.example.com/gateway/video/20261210/rvid-00000000000000000000000000000001.mp4"}],
        "result_url": "https://cdn.example.com/gateway/video/20261210/rvid-00000000000000000000000000000001.mp4",
        "video_url": "https://cdn.example.com/gateway/video/20261210/rvid-00000000000000000000000000000001.mp4",
        "url": "https://cdn.example.com/gateway/video/20261210/rvid-00000000000000000000000000000001.mp4"
    }"#;
    let ark_req = r#"{"model":"magi-2","content":[{"type":"text","text":"hi"}],"duration":4,"ratio":"4:3","resolution":"1080P","seed":-1}"#;
    let magi_ark_ep = "/compatible/ark/api/v3/contents/generations/tasks/rvid-00000000000000000000000000000002";

    assert_eq!(
        to_official_query_path("/compatible/ark/api/v3/contents/generations/tasks", "rvid-1"),
        "/compatible/ark/api/v3/contents/generations/tasks/rvid-1"
    );

    let ark_run: Value = serde_json::from_str(&wrap_official_client(
        magi_ark_ep,
        t103_running,
        "magi-2",
        ark_req,
        "",
    ))
    .unwrap();
    assert_eq!(ark_run["status"], "running");
    assert_eq!(ark_run["created_at"], 1796893279);
    assert_eq!(ark_run["updated_at"], 1796893279);
    for forbidden in [
        "execution_expires_after",
        "priority",
        "output_format",
        "generate_audio",
        "seed",
        "resolution",
        "ratio",
        "duration",
        "task_id",
        "progress",
    ] {
        assert!(ark_run.get(forbidden).is_none(), "running should omit {forbidden}");
    }

    let ark_succ: Value = serde_json::from_str(&wrap_official_client(
        magi_ark_ep,
        t103_succ,
        "magi-2",
        ark_req,
        r#"{"duration_seconds":4.0,"resolution":"1080p"}"#,
    ))
    .unwrap();
    assert_eq!(ark_succ["id"], "rvid-00000000000000000000000000000002");
    assert_eq!(ark_succ["status"], "succeeded");
    assert_eq!(ark_succ["created_at"], 1796893279);
    assert_eq!(ark_succ["updated_at"], 1796893419);
    assert_eq!(ark_succ["service_tier"], "default");
    assert_eq!(ark_succ["draft"], false);
    assert!(ark_succ.get("generate_audio").is_none());
    assert!(ark_succ.get("safety_identifier").is_none());
    assert_eq!(ark_succ["resolution"], "1080p");
    assert_eq!(ark_succ["ratio"], "4:3");
    assert_eq!(ark_succ["duration"], 4);

    // 1a. is_magi_ark 仅采信上游真实返回的 generate_audio，不从 req 虚假回填 generate_audio/draft/service_tier，且原样回显 safety_identifier
    let wrap_ark = |raw, req| -> Value {
        serde_json::from_str(&wrap_official_client(magi_ark_ep, raw, "magi-2", req, "")).unwrap()
    };
    let ark_muted = wrap_ark(r#"{"id":"rvid-muted","status":"succeeded","generate_audio":false,"data":[{"video_url":"https://cdn.example.com/m.mp4"}]}"#, ark_req);
    assert_eq!(ark_muted["generate_audio"], false);
    let ark_no_fake = wrap_ark(t103_succ, r#"{"model":"magi-2","content":[{"type":"text","text":"hi"}],"generate_audio":false,"draft":true,"service_tier":"flex","safety_identifier":"u_hash_1"}"#);
    assert!(ark_no_fake.get("generate_audio").is_none());
    assert_eq!((&ark_no_fake["draft"], &ark_no_fake["service_tier"], &ark_no_fake["safety_identifier"]), (&json!(false), &json!("default"), &json!("u_hash_1")));
    for forbidden in [
        "execution_expires_after",
        "priority",
        "output_format",
        "seed",
        "task_id",
        "usage",
    ] {
        assert!(ark_succ.get(forbidden).is_none(), "succeeded should omit {forbidden}");
    }

    // 1b. Sand.ai 原生 /v2/generations/{id} 成功态完整输出官方 9 键（确知值归一化补齐，无值置 null）
    let native_raw = wrap_official_client(
        "/v2/generations/rvid-00000000000000000000000000000002",
        t103_succ,
        "magi-2",
        ark_req,
        r#"{"duration_seconds":4.0}"#,
    );
    let native_succ: Value = serde_json::from_str(&native_raw).unwrap();
    assert_eq!(native_succ["status"], "succeeded");
    let native_out = native_succ["output"].as_object().unwrap();
    assert_eq!(native_out.len(), 9);
    assert_eq!(native_out["duration"], 4);
    assert_eq!(native_out["mediaDuration"], 4);
    assert_eq!(native_out["aspectRatio"], "4:3");
    assert_eq!(native_out["resolution"], "1080p");
    assert!(native_out["urlExpiresAt"].is_null());
    assert!(native_out["seed"].is_null());
    assert!(native_out["width"].is_null());
    assert!(native_out["height"].is_null());
    assert!(native_succ["safetyIdentifier"].is_null());
    assert!(native_succ.get("model").is_none());

    // 1b-order. 顶层与 output 内部严格保持官方声明序，不被 BTreeMap 字母序重排
    let top_positions: Vec<usize> = [
        "\"id\":",
        "\"status\":",
        "\"output\":",
        "\"error\":",
        "\"createdAt\":",
        "\"safetyIdentifier\":",
    ]
    .iter()
    .map(|k| native_raw.find(k).unwrap())
    .collect();
    assert!(top_positions.windows(2).all(|w| w[0] < w[1]));
    let out_positions: Vec<usize> = [
        "\"videoUrl\":",
        "\"urlExpiresAt\":",
        "\"duration\":",
        "\"aspectRatio\":",
        "\"resolution\":",
        "\"seed\":",
        "\"width\":",
        "\"height\":",
        "\"mediaDuration\":",
    ]
    .iter()
    .map(|k| native_raw.find(k).unwrap())
    .collect();
    assert!(out_positions.windows(2).all(|w| w[0] < w[1]));

    // 1c. 103Token 返回 {"id":"rvid-...","task_id":null,...} 不被误取为 "null"，自动剥离且补齐默认 1080p
    let null_tid_resp = r#"{"id":"rvid-b9b95981e316","task_id":null,"model":"magi-2","status":"succeeded","created_at":1796887552,"updated_at":1796887691,"content":{"video_url":"https://cdn.example.com/v.mp4"}}"#;
    let null_tid_wrapped: Value = serde_json::from_str(&enrich_client_poll(
        "token103_magi",
        null_tid_resp,
        ClientPollCtx {
            path: "/compatible/ark/api/v3/contents/generations/tasks/rvid-b9b95981e316",
            model: "magi-2",
            task_id: "rvid-b9b95981e316",
            ..Default::default()
        },
    ))
    .unwrap();
    assert_eq!(null_tid_wrapped["id"], "rvid-b9b95981e316");
    assert_eq!(null_tid_wrapped["resolution"], "1080p");
    assert!(null_tid_wrapped.get("task_id").is_none());
    assert!(null_tid_wrapped.get("execution_expires_after").is_none());

    // 1d. expired 终态保留；无 id 的上游错误体原样透传（绝不伪造成 running）
    let expired_val: Value = serde_json::from_str(&wrap_official_client(
        magi_ark_ep,
        r#"{"id":"rvid-exp","status":"expired","created_at":1796887552,"finished_at":1796887999}"#,
        "magi-2",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(expired_val["status"], "expired");

    let empty_id_err = r#"{"error":{"code":"NotFound","message":"task not found"}}"#;
    assert_eq!(
        wrap_official_client(
            "/compatible/ark/api/v3/contents/generations/tasks/x",
            empty_id_err,
            "magi-2",
            "",
            "",
        ),
        empty_id_err
    );

    // 1e. 计费保底 billing_features 不反污响应字段；finished_at: 0 不遮蔽合法 updated_at
    let no_dur_req = r#"{"model":"magi-2","content":[{"type":"text","text":"hi"}]}"#;
    let bf_fallback = r#"{"duration_seconds":5.0,"resolution":"720p:image"}"#;
    let ark_no_leak: Value = serde_json::from_str(&wrap_official_client(
        magi_ark_ep,
        t103_succ,
        "magi-2",
        no_dur_req,
        bf_fallback,
    ))
    .unwrap();
    assert!(ark_no_leak.get("duration").is_none());
    assert_eq!(ark_no_leak["resolution"], "1080p");

    let native_no_leak: Value = serde_json::from_str(&wrap_official_client(
        "/v2/generations/rvid-00000000000000000000000000000002",
        t103_succ,
        "magi-2",
        no_dur_req,
        bf_fallback,
    ))
    .unwrap();
    assert!(native_no_leak["output"]["duration"].is_null());
    assert!(native_no_leak["output"]["mediaDuration"].is_null());
    assert!(native_no_leak["output"]["resolution"].is_null());

    let zero_fin: Value = serde_json::from_str(&wrap_official_client(
        magi_ark_ep,
        r#"{"id":"rvid-zero-fin","status":"running","created_at":1796893279,"finished_at":0,"updated_at":1796893310}"#,
        "magi-2",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(zero_fin["updated_at"], 1796893310);

    // 2. 火山同源 / volcengine_no_expires 向后与向前兼容：缺 service_tier 或带新字段的原生响应原样直通，绝不注入 execution_expires_after；
    //    LoopToken / 可当 AI 经 normalize_volcengine_poll_body 统一拆包并保留外层 created_at / updated_at
    for target in ["volcengine", "volcengine_no_expires"] {
        let native_no_tier = r#"{"id":"cgt-native-1","status":"succeeded","future_field":42,"content":{"video_url":"https://cdn.example.com/native.mp4"}}"#;
        let pass: Value = serde_json::from_str(&enrich_client_poll(
            target,
            native_no_tier,
            ClientPollCtx {
                path: "/api/v3/contents/generations/tasks/cgt-native-1",
                model: "doubao-seedance-2-5-260628",
                task_id: "cgt-native-1",
                ..Default::default()
            },
        ))
        .unwrap();
        assert_eq!(pass["future_field"], 42);
        assert!(pass.get("service_tier").is_none());
        assert!(pass.get("execution_expires_after").is_none());
    }

    let kedang_norm: Value = serde_json::from_str(&normalize_volcengine_poll_body(
        r#"{"code":"success","data":{"task_id":"task_kd_1","created_at":1790580475,"updated_at":1790580642,"status":"SUCCESS","data":{"status":"succeeded","content":{"video_url":"https://cdn.example.com/kd.mp4"}}}}"#.to_string(),
    ))
    .unwrap();
    assert_eq!(kedang_norm["id"], "task_kd_1");
    assert_eq!(kedang_norm["created_at"], 1790580475);
    assert_eq!(kedang_norm["updated_at"], 1790580642);
    assert_eq!(kedang_norm["status"], "succeeded");

    // 3. 火山 MediaKit /api/v1/tasks/{id} 不再被百炼误劫持
    let mk_raw = r#"{"id":"mk-1","status":"succeeded","result":{"video_url":"https://cdn.example.com/mk.mp4"}}"#;
    assert!(!needs_official_client_wrap(
        "/api/v1/tasks/mk-1",
        "volcengine_media_enhance"
    ));
    assert_eq!(
        enrich_client_poll(
            "volcengine_media_enhance",
            mk_raw,
            ClientPollCtx {
                path: "/api/v1/tasks/mk-1",
                model: "volc-enhance-standard",
                task_id: "mk-1",
                ..Default::default()
            }
        ),
        mk_raw
    );

    // 4. MiniMax V2：null task_id 不误放行、大写 SUCCEEDED 判态、保留原样分辨率/时长且不受 billing_features 污染
    assert_eq!(
        wrap_official_client(
            "/v2/video_generation",
            r#"{"task_id":null,"id":"mm-1"}"#,
            "MiniMax-H3",
            "",
            ""
        ),
        r#"{"task_id":"mm-1"}"#
    );
    let mm_succ: Value = serde_json::from_str(&wrap_official_client(
        "/v2/query/video_generation/mm-1",
        r#"{"id":"mm-1","status":"SUCCEEDED","data":[{"url":"https://cdn.example.com/mm.mp4"}]}"#,
        "MiniMax-H3",
        r#"{"resolution":"768P","duration":6}"#,
        r#"{"duration_seconds":5.0,"resolution":"768p"}"#,
    ))
    .unwrap();
    assert_eq!(mm_succ["task"]["status"], "succeeded");
    assert_eq!(mm_succ["task"]["resolution"], "768P");
    assert_eq!(mm_succ["task"]["duration"], 6);
    assert_eq!(mm_succ["task"]["usage"]["output_seconds"], 6);

    // 5. fal_video 走非 MiniMax/可灵官方路由（如火山方舟与百炼）自动封装
    let fal_raw = r#"{"status":"COMPLETED","video":{"url":"https://fal.media/f.mp4"}}"#;
    let fal_volc: Value = serde_json::from_str(&enrich_client_poll(
        "fal_video",
        fal_raw,
        ClientPollCtx {
            path: "/api/v3/contents/generations/tasks/fal-1",
            model: "m",
            billing_features: r#"{"duration_seconds":5.0}"#,
            task_id: "fal-1",
            ..Default::default()
        },
    ))
    .unwrap();
    assert_eq!(fal_volc["id"], "fal-1");
    assert_eq!(fal_volc["status"], "succeeded");
    assert_eq!(fal_volc["content"]["video_url"], "https://fal.media/f.mp4");

    // 6. 可灵查询兼容 created_at / finished_at；Vidu 轮询优先取上游 type，缺省回退路径推导
    let kling_ts: Value = serde_json::from_str(&wrap_official_client(
        "/tasks",
        r#"{"id":"k-2","status":"succeeded","created_at":1796893279,"finished_at":1796893419,"data":[{"url":"https://cdn.example.com/k.mp4"}]}"#,
        "kling-v4",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(kling_ts["data"][0]["create_time"], 1796893279000_i64);
    assert_eq!(kling_ts["data"][0]["update_time"], 1796893419000_i64);

    let vidu_upstream_type: Value = serde_json::from_str(&wrap_official_client(
        "/ent/v2/tasks/v-1/creations",
        r#"{"id":"v-1","type":"text2video","status":"succeeded","data":[{"url":"https://cdn.example.com/v.mp4"}]}"#,
        "viduq4",
        "",
        "",
    ))
    .unwrap();
    assert_eq!(vidu_upstream_type["type"], "text2video");
}
