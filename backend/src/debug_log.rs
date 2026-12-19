/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 运行时调试日志开关：关不输出（参数不求值）；开以 `info` 打到控制台（无需改 RUST_LOG）。
//! 规范（relay 模块及其调用链统一遵循，详见 `AGENTS.md` 第二节第 4 条与 `backend/src/relay/DEVELOPMENT_RULES.md`）：
//! - 正常流程、进度、常规轮询、周期任务心跳 → `relay_debug!`（受后台调试开关控制，关闭时零开销）；禁止用 `tracing::info!`；
//! - 已落库（`logs` / `ha_usage_logs`）的请求或任务终态失败 → 禁止在控制台重复打印；
//! - 未落 `logs` 表的盲区异常（异步轮询瞬时异常继续重试、HA 内存熔断/降级、TOS转存/外链下载/回调/MOV后处理静默失败、涉钱/事务异常）→ `tracing::warn!` 常驻输出；
//! - 禁止 `tracing::error!`：本环境 `error` 不落控制台/文件，常驻的一律 `warn`。

use std::sync::atomic::{AtomicBool, Ordering};

pub struct Flag(AtomicBool);

impl Flag {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    #[inline]
    pub fn set(&self, on: bool) {
        self.0.store(on, Ordering::Relaxed);
    }

    #[inline]
    pub fn on(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub static RELAY: Flag = Flag::new();

#[cfg(feature = "commercial_plugins")]
pub static VOLC_ARK: Flag = Flag::new();

#[macro_export]
macro_rules! debug_info {
    ($flag:expr, $($arg:tt)*) => {
        if $flag.on() {
            tracing::info!($($arg)*);
        }
    };
}

#[macro_export]
macro_rules! debug_warn {
    ($flag:expr, $($arg:tt)*) => {
        if $flag.on() {
            tracing::warn!($($arg)*);
        }
    };
}

#[macro_export]
macro_rules! relay_debug {
    ($($arg:tt)*) => {
        $crate::debug_info!($crate::debug_log::RELAY, $($arg)*)
    };
}
