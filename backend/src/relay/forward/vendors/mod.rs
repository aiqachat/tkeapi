/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
mod audio;
mod dashscope;
mod fal;
mod google;
mod jimeng;
mod kling;
mod magi;
mod standard;
mod tencent;
mod threed;
mod vidu;

pub use jimeng::*;
pub use magi::resolve_magi_dynamic_path;
pub use tencent::*;
pub use vidu::*;

pub(crate) use audio::{
    build_volcengine_tts_body, build_volcengine_tts_v3_body, dashscope_audio_gen_body,
    dashscope_tts_body, detect_volc_ark_audio_task, normalize_volc_tts_v3_voice,
    seed_audio_ref_block_reason, volcengine_ark_audio_body, volcengine_audio_gen_body,
};

pub use dashscope::probe_token103_dashscope_ref_video;
#[cfg(test)]
pub(crate) use dashscope::token103_dashscope_ref_video_urls;
pub(crate) use dashscope::{build_dashscope_image_body, build_dashscope_video_body};
pub(crate) use fal::{build_fal_video_body, fal_enrich_queue_poll, inject_fal_poll_usage};
pub(crate) use google::{
    build_gemini_chat_body, build_gemini_image_body, build_gemini_interactions_body,
};
pub(crate) use jimeng::{build_jimeng_image_body, build_jimeng_video_body};
pub(crate) use kling::{
    build_kling_body, build_kling_v3_body, build_looptoken_kling_body, build_token103_video_body,
};
pub(crate) use magi::{build_magi_video_body, build_token103_magi_body, magi_enrich_video_poll};
pub(crate) use standard::*;
pub(crate) use threed::build_volcengine_3d_body;
