/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: 通用异步任务轮询网关 + 后台定时轮询器
//! 统一处理视频、图片等带有 task_id 的异步模型轮询和计费结算。
//!
//! 路由入口：
//!   - GET /v1/video/generations/{task_id} — 标准视频轮询（对外主入口）
//!   - GET /v1/videos/{task_id} — OpenAI Videos 同级别名
//!   - GET /v1/videos/generations/{task_id} — OpenAI 兼容别名
//!   - GET /v1/tasks/{task_id}            — 兼容 apimart 等图片模型的异步轮询地址
//!   - DELETE 同上路径 — 取消尚未完成的异步任务（本站 ComfyUI 队列；火山方舟走原生 DELETE）
//!
//!   GET 视频/任务轮询均执行本模块的 task_status 函数，逻辑完全一致。
//!
//! 后台定时器按 RelaySettings.poll_tick_secs（缓存）自动检查未完成计费的异步任务，确保计费正确落地。

mod cache;
mod handlers;
mod poller;
#[cfg(feature = "commercial_plugins")]
mod poll_evidence;
#[cfg(feature = "commercial_plugins")]
pub(crate) use poll_evidence::{load_accepted_poll_route, seal_accepted_poll_route};
mod runner;
mod settle;
mod types;
mod vendors;

pub(crate) use cache::*;
pub(crate) use handlers::find_owned_task_log_id;
pub use handlers::*;
pub use poller::*;
pub use runner::*;
pub(crate) use settle::*;
pub(crate) use types::*;
pub use vendors::*;

#[cfg(test)]
mod tests;
