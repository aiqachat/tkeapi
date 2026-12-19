/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 系统预设图标统一注册表（`source = "system-preset"`）。
//!
//! 日常页面开发引入的新图标（如群机器人通知平台、令牌营销客户端、MCP 客户端或暗黑模式适配重绘图标）
//! 统一登记在 [`SYSTEM_PRESET_ICONS`] 中：
//! - 随系统启动、在线同步结束及清空重置自动落盘至 `assets/icons/lobe/{name}.svg`；
//! - 若磁盘 SVG 或元数据与当前版本不一致，直接覆盖更新并刷新 `updated_at`（自动触发前端缓存版本更新）；
//! - 历史曾归在 `lobe-icons` 下的同名记录会在启动时原地迁移至 `system-preset` 并去重，防止门户 `LEFT JOIN` 行膨胀；
//! - `do_sync` 在线同步 Lobe Icons 时自动跳过已由系统预设接管的图标名，避免被上游旧图覆盖。

use std::sync::Arc;

use sqlx::FromRow;

use crate::{time_system::DbTs, AppState};

use super::{SOURCE_LOBE_ICONS, SOURCE_SYSTEM_PRESET};

pub(super) struct SystemPresetIcon {
    pub name: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub tags: &'static str,
    pub svg: &'static str,
}

#[derive(FromRow)]
struct PresetDbRow {
    id: i64,
    source: String,
    title: String,
    file_path: String,
    category: String,
    tags: String,
    is_active: i64,
}

pub(super) const SYSTEM_PRESET_ICONS: &[SystemPresetIcon] = &[
    // ── AI 客户端 / MCP 品牌预设图标 ──
    SystemPresetIcon {
        name: "cursor",
        title: "Cursor",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none"><title>Cursor</title><defs><linearGradient id="tb_cursor_bg" x1="2" y1="2" x2="22" y2="22" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#2C2C34"/><stop offset="100%" stop-color="#121216"/></linearGradient></defs><rect x="0.5" y="0.5" width="23" height="23" rx="5.2" fill="url(#tb_cursor_bg)" stroke="#52525B" stroke-width="0.9"/><g transform="translate(3.84 3.84) scale(0.68)"><path fill="#FFFFFF" fill-rule="evenodd" d="M22.106 5.68L12.5.135a.998.998 0 00-.998 0L1.893 5.68a.84.84 0 00-.419.726v11.186c0 .3.16.577.42.727l9.607 5.547a.999.999 0 00.998 0l9.608-5.547a.84.84 0 00.42-.727V6.407a.84.84 0 00-.42-.726zm-.603 1.176L12.228 22.92c-.063.108-.228.064-.228-.061V12.34a.59.59 0 00-.295-.51l-9.11-5.26c-.107-.062-.063-.228.062-.228h18.55c.264 0 .428.286.296.514z"/></g></svg>"##,
    },
    SystemPresetIcon {
        name: "openai",
        title: "OpenAI",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none"><title>OpenAI</title><rect x="0.5" y="0.5" width="23" height="23" rx="5.2" fill="#FFFFFF" stroke="#D4D4D8" stroke-width="0.85"/><g transform="translate(3.84 3.84) scale(0.68)"><path fill="#0D0D0D" fill-rule="evenodd" d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"/></g></svg>"##,
    },
    SystemPresetIcon {
        name: "grok",
        title: "Grok Build",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none"><title>Grok Build</title><defs><linearGradient id="tb_grok_official_fg" x1="2" y1="2" x2="22" y2="22" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#D2D8E4"/><stop offset="100%" stop-color="#858E9E"/></linearGradient></defs><path d="M9.26905 15.284L17.2479 9.36086C17.639 9.07047 18.1981 9.18374 18.3845 9.63478C19.3655 12.0135 18.9272 14.8721 16.9755 16.8349C15.0238 18.7976 12.3082 19.228 9.8261 18.2477L7.1146 19.5102C11.0037 22.1834 15.7263 21.5223 18.6774 18.5525C21.0182 16.1985 21.7432 12.9897 21.0653 10.0961L21.0714 10.1023C20.0884 5.85143 21.3131 4.15233 23.8218 0.677913C23.8812 0.595532 23.9406 0.513151 24 0.428711L20.6987 3.74866V3.73836L9.267 15.2861" fill="url(#tb_grok_official_fg)"/><path d="M7.62249 16.7237C4.83113 14.0422 5.3124 9.89222 7.69417 7.49905C9.45541 5.72786 12.341 5.00497 14.86 6.06768L17.5653 4.81138C17.0779 4.45714 16.4533 4.07613 15.7365 3.80839C12.4966 2.46764 8.6178 3.13492 5.98413 5.78141C3.45081 8.32904 2.65415 12.2463 4.02219 15.5889C5.04412 18.0871 3.36889 19.8541 1.68137 21.6377C1.08337 22.2699 0.483318 22.9022 0 23.5716L7.62045 16.7257" fill="url(#tb_grok_official_fg)"/></svg>"##,
    },
    SystemPresetIcon {
        name: "workbuddy",
        title: "WorkBuddy",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg height="1em" style="flex:none;line-height:1" viewBox="0 0 24 24" width="1em" xmlns="http://www.w3.org/2000/svg"><title>WorkBuddy</title><g clip-path="url(#lobe-icons-work-buddy-0-_R_0_)"><mask height="24" id="lobe-icons-work-buddy-1-_R_0_" maskUnits="userSpaceOnUse" style="mask-type:luminance" width="24" x="0" y="0"><path d="M18.821 0H5.179A5.18 5.18 0 0 0 0 5.179v13.642A5.18 5.18 0 0 0 5.179 24h13.642A5.18 5.18 0 0 0 24 18.821V5.179A5.18 5.18 0 0 0 18.821 0" fill="#fff"></path></mask><g mask="url(#lobe-icons-work-buddy-1-_R_0_)"><path d="M18.821 0H5.179A5.18 5.18 0 0 0 0 5.179v13.642A5.18 5.18 0 0 0 5.179 24h13.642A5.18 5.18 0 0 0 24 18.821V5.179A5.18 5.18 0 0 0 18.821 0" fill="url(#lobe-icons-work-buddy-2-_R_0_)"></path><g filter="url(#lobe-icons-work-buddy-3-_R_0_)"><path d="M18.804 33.894a7.722 7.722 0 1 0 0-15.445 7.722 7.722 0 0 0 0 15.445" fill="#ffe355" fill-opacity=".49"></path></g><path d="M18.456 2.031c.235-.21.25-.219.422-.23.28-.02.535.115.971.512 1.019.925 2.437 2.827 3.318 4.452l.34.63.482.24c.464.235 1.226.715 1.544.973.144.12.165.122.315.064.675-.263 1.642.086 2.495.904.768.736 1.504 1.994 1.786 3.044.041.17.096.533.116.803.064.95-.24 1.708-.827 2.052-.12.069-.128.088-.125.386.027 1.423-.356 2.842-1.126 4.227-.87 1.555-2.418 3.163-4.513 4.679-1.126.819-3.788 2.37-4.991 2.915-2.884 1.298-5.196 1.795-7.204 1.55-1.197-.146-2.553-.613-3.355-1.156-.211-.146-.245-.155-.406-.109-.859.247-1.983-.26-2.938-1.32-.381-.424-.996-1.465-1.196-2.022-.461-1.303-.37-2.48.245-3.182.159-.181.164-.189.129-.493a12 12 0 0 1-.057-1.71l.02-.445-.666-1.18c-1.033-1.838-1.69-3.381-1.943-4.56-.133-.647-.125-.934.039-1.146.1-.128.428-.261.823-.335.994-.174 3.162-.016 5.575.41l.25.044.551-.488c.914-.81 1.522-1.263 2.642-1.962 1.166-.73 2.483-1.33 3.967-1.806l.475-.152.262-.687c.937-2.473 1.896-4.295 2.58-4.902m-7.845 12.67c-1.059.61-1.588.916-1.977 1.259a5.21 5.21 0 0 0-1.494 5.57c.165.491.47 1.02 1.082 2.08.61 1.058.917 1.587 1.26 1.976a5.21 5.21 0 0 0 5.571 1.493c.491-.165 1.02-.471 2.079-1.082l6.09-3.516c1.058-.611 1.587-.916 1.976-1.259a5.21 5.21 0 0 0 1.492-5.572c-.165-.491-.47-1.02-1.082-2.079-.611-1.058-.916-1.588-1.259-1.976a5.21 5.21 0 0 0-5.571-1.493c-.491.165-1.02.47-2.08 1.082z" fill="url(#lobe-icons-work-buddy-4-_R_0_)"></path><path d="M13.882 18.795a1.203 1.203 0 0 0-2.083 1.203l1.295 2.243a1.203 1.203 0 1 0 2.083-1.203zm6.49-3.747a1.203 1.203 0 1 0-2.083 1.203l1.295 2.243a1.203 1.203 0 0 0 2.083-1.203z" fill="#fff"></path></g></g><defs><linearGradient gradientUnits="userSpaceOnUse" id="lobe-icons-work-buddy-2-_R_0_" x1="12" x2="12" y1="0" y2="24"><stop stop-color="#0ec8a9"></stop><stop offset="1" stop-color="#01c886"></stop></linearGradient><linearGradient gradientUnits="userSpaceOnUse" id="lobe-icons-work-buddy-4-_R_0_" x1="10.098" x2="21.325" y1="6.802" y2="26.248"><stop stop-color="#fff" stop-opacity=".8"></stop><stop offset=".438" stop-color="#fff"></stop></linearGradient><clipPath id="lobe-icons-work-buddy-0-_R_0_"><path d="M0 0h24v24H0z" fill="#fff"></path></clipPath><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="37.445" id="lobe-icons-work-buddy-3-_R_0_" width="37.446" x=".082" y="7.449"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_726_24" stdDeviation="5.5"></feGaussianBlur></filter></defs></svg>"##,
    },
    SystemPresetIcon {
        name: "doubao",
        title: "Doubao",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg height="1em" style="flex:none;line-height:1" viewBox="0 0 24 24" width="1em" xmlns="http://www.w3.org/2000/svg"><title>Doubao</title><path d="M5.31 15.756c.172-3.75 1.883-5.999 2.549-6.739-3.26 2.058-5.425 5.658-6.358 8.308v1.12C1.501 21.513 4.226 24 7.59 24a6.59 6.59 0 002.2-.375c.353-.12.7-.248 1.039-.378.913-.899 1.65-1.91 2.243-2.992-4.877 2.431-7.974.072-7.763-4.5l.002.001z" fill="#1E37FC"></path><path d="M22.57 10.283c-1.212-.901-4.109-2.404-7.397-2.8.295 3.792.093 8.766-2.1 12.773a12.782 12.782 0 01-2.244 2.992c3.764-1.448 6.746-3.457 8.596-5.219 2.82-2.683 3.353-5.178 3.361-6.66a2.737 2.737 0 00-.216-1.084v-.002z" fill="#37E1BE"></path><path d="M14.303 1.867C12.955.7 11.248 0 9.39 0 7.532 0 5.883.677 4.545 1.807 2.791 3.29 1.627 5.557 1.5 8.125v9.201c.932-2.65 3.097-6.25 6.357-8.307.5-.318 1.025-.595 1.569-.829 1.883-.801 3.878-.932 5.746-.706-.222-2.83-.718-5.002-.87-5.617h.001z" fill="#A569FF"></path><path d="M17.305 4.961a199.47 199.47 0 01-1.08-1.094c-.202-.213-.398-.419-.586-.622l-1.333-1.378c.151.615.648 2.786.869 5.617 3.288.395 6.185 1.898 7.396 2.8-1.306-1.275-3.475-3.487-5.266-5.323z" fill="#1E37FC"></path></svg>"##,
    },
    SystemPresetIcon {
        name: "deepseek",
        title: "DeepSeek",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg height="1em" style="flex:none;line-height:1" viewBox="0 0 24 24" width="1em" xmlns="http://www.w3.org/2000/svg"><title>DeepSeek</title><path d="M23.748 4.482c-.254-.124-.364.113-.512.234-.051.039-.094.09-.137.136-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.156-.708-.311-.955-.65-.172-.241-.219-.51-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.093.172.187.129.323-.082.28-.18.552-.266.833-.055.179-.137.217-.329.14a5.526 5.526 0 01-1.736-1.18c-.857-.828-1.631-1.742-2.597-2.458a11.365 11.365 0 00-.689-.471c-.985-.957.13-1.743.388-1.836.27-.098.093-.432-.779-.428-.872.004-1.67.295-2.687.684a3.055 3.055 0 01-.465.137 9.597 9.597 0 00-2.883-.102c-1.885.21-3.39 1.102-4.497 2.623C.082 8.606-.231 10.684.152 12.85c.403 2.284 1.569 4.175 3.36 5.653 1.858 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.133-.284 4.994-1.86.47.234.962.327 1.78.397.63.059 1.236-.03 1.705-.128.735-.156.684-.837.419-.961-2.155-1.004-1.682-.595-2.113-.926 1.096-1.296 2.746-2.642 3.392-7.003.05-.347.007-.565 0-.845-.004-.17.035-.237.23-.256a4.173 4.173 0 001.545-.475c1.396-.763 1.96-2.015 2.093-3.517.02-.23-.004-.467-.247-.588zM11.581 18c-2.089-1.642-3.102-2.183-3.52-2.16-.392.024-.321.471-.235.763.09.288.207.486.371.739.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.167-1.361-.802-2.5-1.86-3.301-3.307-.774-1.393-1.224-2.887-1.298-4.482-.02-.386.093-.522.477-.592a4.696 4.696 0 011.529-.039c2.132.312 3.946 1.265 5.468 2.774.868.86 1.525 1.887 2.202 2.891.72 1.066 1.494 2.082 2.48 2.914.348.292.625.514.891.677-.802.09-2.14.11-3.054-.614zm1-6.44a.306.306 0 01.415-.287.302.302 0 01.2.288.306.306 0 01-.31.307.303.303 0 01-.304-.308zm3.11 1.596c-.2.081-.399.151-.59.16a1.245 1.245 0 01-.798-.254c-.274-.23-.47-.358-.552-.758a1.73 1.73 0 01.016-.588c.07-.327-.008-.537-.239-.727-.187-.156-.426-.199-.688-.199a.559.559 0 01-.254-.078c-.11-.054-.2-.19-.114-.358.028-.054.16-.186.192-.21.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.391.451.462.576.685.914.176.265.336.537.445.848.067.195-.019.354-.25.452z" fill="#4D6BFE"></path></svg>"##,
    },
    SystemPresetIcon {
        name: "antigravity",
        title: "Antigravity",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg height="1em" style="flex:none;line-height:1" viewBox="0 0 24 24" width="1em" xmlns="http://www.w3.org/2000/svg"><title>Antigravity</title><mask height="23" id="lobe-icons-antigravity-0-_R_0_" maskUnits="userSpaceOnUse" width="24" x="0" y="1"><path d="M21.751 22.607c1.34 1.005 3.35.335 1.508-1.508C17.73 15.74 18.904 1 12.037 1 5.17 1 6.342 15.74.815 21.1c-2.01 2.009.167 2.511 1.507 1.506 5.192-3.517 4.857-9.714 9.715-9.714 4.857 0 4.522 6.197 9.714 9.715z" fill="#fff"></path></mask><g mask="url(#lobe-icons-antigravity-0-_R_0_)"><g filter="url(#lobe-icons-antigravity-1-_R_0_)"><path d="M-1.018-3.992c-.408 3.591 2.686 6.89 6.91 7.37 4.225.48 7.98-2.043 8.387-5.633.408-3.59-2.686-6.89-6.91-7.37-4.225-.479-7.98 2.043-8.387 5.633z" fill="#FFE432"></path></g><g filter="url(#lobe-icons-antigravity-2-_R_0_)"><path d="M15.269 7.747c1.058 4.557 5.691 7.374 10.348 6.293 4.657-1.082 7.575-5.653 6.516-10.21-1.058-4.556-5.691-7.374-10.348-6.292-4.657 1.082-7.575 5.653-6.516 10.21z" fill="#FC413D"></path></g><g filter="url(#lobe-icons-antigravity-3-_R_0_)"><path d="M-12.443 10.804c1.338 4.703 7.36 7.11 13.453 5.378 6.092-1.733 9.947-6.95 8.61-11.652C8.282-.173 2.26-2.58-3.833-.848-9.925.884-13.78 6.1-12.443 10.804z" fill="#00B95C"></path></g><g filter="url(#lobe-icons-antigravity-4-_R_0_)"><path d="M-12.443 10.804c1.338 4.703 7.36 7.11 13.453 5.378 6.092-1.733 9.947-6.95 8.61-11.652C8.282-.173 2.26-2.58-3.833-.848-9.925.884-13.78 6.1-12.443 10.804z" fill="#00B95C"></path></g><g filter="url(#lobe-icons-antigravity-5-_R_0_)"><path d="M-7.608 14.703c3.352 3.424 9.126 3.208 12.896-.483 3.77-3.69 4.108-9.459.756-12.883C2.69-2.087-3.083-1.871-6.853 1.82c-3.77 3.69-4.108 9.458-.755 12.883z" fill="#00B95C"></path></g><g filter="url(#lobe-icons-antigravity-6-_R_0_)"><path d="M9.932 27.617c1.04 4.482 5.384 7.303 9.7 6.3 4.316-1.002 6.971-5.448 5.93-9.93-1.04-4.483-5.384-7.304-9.7-6.301-4.316 1.002-6.971 5.448-5.93 9.93z" fill="#3186FF"></path></g><g filter="url(#lobe-icons-antigravity-7-_R_0_)"><path d="M2.572-8.185C.392-3.329 2.778 2.472 7.9 4.771c5.122 2.3 11.042.227 13.222-4.63 2.18-4.855-.205-10.656-5.327-12.955-5.122-2.3-11.042-.227-13.222 4.63z" fill="#FBBC04"></path></g><g filter="url(#lobe-icons-antigravity-8-_R_0_)"><path d="M-3.267 38.686c-5.277-2.072 3.742-19.117 5.984-24.83 2.243-5.712 8.34-8.664 13.616-6.592 5.278 2.071 11.533 13.482 9.29 19.195-2.242 5.713-23.613 14.298-28.89 12.227z" fill="#3186FF"></path></g><g filter="url(#lobe-icons-antigravity-9-_R_0_)"><path d="M28.71 17.471c-1.413 1.649-5.1.808-8.236-1.878-3.135-2.687-4.531-6.201-3.118-7.85 1.412-1.649 5.1-.808 8.235 1.878s4.532 6.2 3.119 7.85z" fill="#749BFF"></path></g><g filter="url(#lobe-icons-antigravity-10-_R_0_)"><path d="M18.163 9.077c5.81 3.93 12.502 4.19 14.946.577 2.443-3.612-.287-9.727-6.098-13.658-5.81-3.931-12.502-4.19-14.946-.577-2.443 3.612.287 9.727 6.098 13.658z" fill="#FC413D"></path></g><g filter="url(#lobe-icons-antigravity-11-_R_0_)"><path d="M-.915 2.684c-1.44 3.473-.97 6.967 1.05 7.804 2.02.837 4.824-1.3 6.264-4.772 1.44-3.473.97-6.967-1.05-7.804-2.02-.837-4.824 1.3-6.264 4.772z" fill="#FFEE48"></path></g></g><defs><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="17.587" id="lobe-icons-antigravity-1-_R_0_" width="19.838" x="-3.288" y="-11.917"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="1.117"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="38.565" id="lobe-icons-antigravity-2-_R_0_" width="38.9" x="4.251" y="-13.493"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="5.4"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="36.517" id="lobe-icons-antigravity-3-_R_0_" width="40.955" x="-21.889" y="-10.592"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="4.591"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="36.517" id="lobe-icons-antigravity-4-_R_0_" width="40.955" x="-21.889" y="-10.592"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="4.591"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="36.595" id="lobe-icons-antigravity-5-_R_0_" width="36.632" x="-19.099" y="-10.278"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="4.591"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="34.087" id="lobe-icons-antigravity-6-_R_0_" width="33.533" x=".981" y="8.758"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="4.363"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="35.276" id="lobe-icons-antigravity-7-_R_0_" width="35.978" x="-6.143" y="-21.659"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="3.954"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="46.523" id="lobe-icons-antigravity-8-_R_0_" width="45.114" x="-11.96" y="-.46"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="3.531"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="24.054" id="lobe-icons-antigravity-9-_R_0_" width="25.094" x="10.485" y=".58"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="3.159"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="30.007" id="lobe-icons-antigravity-10-_R_0_" width="33.508" x="5.833" y="-12.467"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="2.669"></feGaussianBlur></filter><filter color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" height="26.151" id="lobe-icons-antigravity-11-_R_0_" width="22.194" x="-8.355" y="-8.876"><feFlood flood-opacity="0" result="BackgroundImageFix"></feFlood><feBlend in="SourceGraphic" in2="BackgroundImageFix" result="shape"></feBlend><feGaussianBlur result="effect1_foregroundBlur_977_115" stdDeviation="3.303"></feGaussianBlur></filter></defs></svg>"##,
    },
    SystemPresetIcon {
        name: "cherrystudio",
        title: "CherryStudio",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg height="1em" style="flex:none;line-height:1" viewBox="0 0 24 24" width="1em" xmlns="http://www.w3.org/2000/svg"><title>CherryStudio</title><path d="M6.513 18.419c-1.6 0-3.107-.64-4.247-1.802A6.146 6.146 0 01.5 12.287c0-1.63.626-3.168 1.766-4.33 1.14-1.162 2.647-1.802 4.247-1.802s3.132.655 4.25 1.795c.835.849.835 2.23 0 3.078a2.11 2.11 0 01-3.02 0 1.737 1.737 0 00-1.234-.521c-.945 0-1.744.813-1.744 1.776 0 .964.799 1.777 1.744 1.777.46 0 .907-.19 1.234-.522a2.11 2.11 0 013.02 0c.835.85.835 2.23 0 3.079a5.997 5.997 0 01-4.25 1.794v.008z" fill="#EA5E5D"></path><path d="M12.026 24c-1.6 0-3.107-.64-4.247-1.802a6.146 6.146 0 01-1.766-4.33c0-1.63.644-3.193 1.762-4.337a2.11 2.11 0 013.021 0c.834.849.834 2.23 0 3.078-.324.331-.51.788-.51 1.255 0 .964.798 1.777 1.744 1.777.945 0 1.744-.813 1.744-1.777 0-.341-.083-.83-.475-1.233a6.255 6.255 0 01-1.77-4.348c0-1.615.627-3.168 1.767-4.33s2.646-1.802 4.247-1.802c1.6 0 3.107.64 4.247 1.802a6.146 6.146 0 011.766 4.33c0 1.63-.644 3.194-1.762 4.337a2.11 2.11 0 01-3.021 0 2.206 2.206 0 010-3.078c.323-.331.51-.788.51-1.255 0-.964-.798-1.777-1.744-1.777s-1.744.813-1.744 1.777c0 .47.19.935.521 1.27 1.115 1.136 1.727 2.667 1.727 4.311a6.122 6.122 0 01-1.766 4.33C15.137 23.36 13.63 24 12.03 24h-.004z" fill="#EA5E5D"></path><path d="M12.026 6.867L8.53 3.587a1.336 1.336 0 111.827-1.949l1.4 1.313L13.744.495a1.336 1.336 0 012.075 1.68l-3.798 4.692h.004z" fill="#23AF69"></path></svg>"##,
    },
    SystemPresetIcon {
        name: "claudecode",
        title: "Claude Code",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 125 125" width="24" height="24" fill="none"><title>Claude Code</title><path d="M54.375 118.75L56.125 111L58.125 101L59.75 93L61.25 83.125L62.125 79.875L62 79.625L61.375 79.75L53.875 90L42.5 105.375L33.5 114.875L31.375 115.75L27.625 113.875L28 110.375L30.125 107.375L42.5 91.5L50 81.625L54.875 76L54.75 75.25H54.5L21.5 96.75L15.625 97.5L13 95.125L13.375 91.25L14.625 90L24.5 83.125L49.125 69.375L49.5 68.125L49.125 67.5H47.875L43.75 67.25L29.75 66.875L17.625 66.375L5.75 65.75L2.75 65.125L0 61.375L0.25 59.5L2.75 57.875L6.375 58.125L14.25 58.75L26.125 59.5L34.75 60L47.5 61.375H49.5L49.75 60.5L49.125 60L48.625 59.5L36.25 51.25L23 42.5L16 37.375L12.25 34.75L10.375 32.375L9.625 27.125L13 23.375L17.625 23.75L18.75 24L23.375 27.625L33.25 35.25L46.25 44.875L48.125 46.375L49 45.875V45.5L48.125 44.125L41.125 31.375L33.625 18.375L30.25 13L29.375 9.75C29.0417 8.625 28.875 7.375 28.875 6L32.75 0.750006L34.875 0L40.125 0.750006L42.25 2.625L45.5 10L50.625 21.625L58.75 37.375L61.125 42.125L62.375 46.375L62.875 47.75H63.75V47L64.375 38L65.625 27.125L66.875 13.125L67.25 9.125L69.25 4.375L73.125 1.87501L76.125 3.25L78.625 6.875L78.25 9.125L76.875 18.75L73.875 33.875L72 44.125H73.125L74.375 42.75L79.5 36L88.125 25.25L91.875 21L96.375 16.25L99.25 14H104.625L108.5 19.875L106.75 26L101.25 33L96.625 38.875L90 47.75L86 54.875L86.375 55.375H87.25L102.125 52.125L110.25 50.75L119.75 49.125L124.125 51.125L124.625 53.125L122.875 57.375L112.625 59.875L100.625 62.25L82.75 66.5L82.5 66.625L82.75 67L90.75 67.75L94.25 68H102.75L118.5 69.125L122.625 71.875L125 75.125L124.625 77.75L118.25 80.875L109.75 78.875L89.75 74.125L83 72.5H82V73L87.75 78.625L98.125 88L111.25 100.125L111.875 103.125L110.25 105.625L108.5 105.375L97 96.625L92.5 92.75L82.5 84.375H81.875V85.25L84.125 88.625L96.375 107L97 112.625L96.125 114.375L92.875 115.5L89.5 114.875L82.25 104.875L74.875 93.5L68.875 83.375L68.25 83.875L64.625 121.625L63 123.5L59.25 125L56.125 122.625L54.375 118.75Z" fill="#D97757"/></svg>"##,
    },
    SystemPresetIcon {
        name: "trae",
        title: "TRAE",
        category: "AI品牌",
        tags: r#"["client","mcp"]"#,
        svg: r##"<svg height="1em" style="flex:none;line-height:1" viewBox="0 0 24 24" width="1em" xmlns="http://www.w3.org/2000/svg"><title>TRAE</title><path d="M24 20.541H3.428v-3.426H0V3.4h24V20.54zM3.428 17.115h17.144V6.827H3.428v10.288zm8.573-5.196l-2.425 2.424-2.424-2.424 2.424-2.424 2.425 2.424zm6.857-.001l-2.424 2.423-2.425-2.423 2.425-2.425 2.424 2.425z" fill="#32F08C"></path></svg>"##,
    },
    SystemPresetIcon {
        name: "sandai",
        title: "Sand.ai",
        category: "AI品牌",
        tags: r#"["ai","video","magi"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none"><title>Sand.ai</title><rect x="0.5" y="0.5" width="23" height="23" rx="5.2" fill="#FFFFFF" stroke="#D4D4D8" stroke-width="0.85"/><g transform="translate(6.25 4) scale(0.8)"><path fill-rule="evenodd" clip-rule="evenodd" d="M0.184348 0.92544C0 1.288 0 1.76262 0 2.71186V4.02323C0 5.47164 0 6.19584 0.330934 6.80327C0.661868 7.4107 1.26978 7.80232 2.48559 8.58556L12.4562 15.0086C12.8098 15.2365 13.0235 15.6288 13.0235 16.0501C13.0235 16.7338 12.4704 17.2881 11.7881 17.2881H2.58856C1.90623 17.2881 1.3531 16.7338 1.3531 16.0501C1.3531 15.6288 1.56686 15.2365 1.92047 15.0086L4.42632 13.3944C4.82496 13.1376 5.0243 13.0091 5.0243 12.8241C5.0243 12.639 4.82497 12.5106 4.42632 12.2538L3.536 11.6802C3.17838 11.4499 2.99957 11.3347 2.79877 11.3358C2.59796 11.337 2.42335 11.4523 2.07415 11.683C1.22296 12.2452 0.591832 12.7176 0.330934 13.1965C0 13.8039 0 14.5281 0 15.9765V17.2881C0 18.2374 0 18.712 0.184348 19.0746C0.346505 19.3935 0.605252 19.6528 0.923504 19.8153C1.28531 20 1.75893 20 2.70619 20H11.6704C12.6177 20 13.0913 20 13.4531 19.8153C13.7714 19.6528 14.0301 19.3935 14.1923 19.0746C14.3766 18.712 14.3766 18.2374 14.3766 17.2881V15.9765C14.3766 14.5281 14.3766 13.8039 14.0457 13.1965C13.7148 12.5891 13.1069 12.1974 11.891 11.4142L1.9204 4.99106C1.56683 4.76329 1.3531 4.37098 1.3531 3.94976C1.3531 3.26609 1.90616 2.71186 2.5884 2.71186H11.7882C12.4705 2.71186 13.0235 3.26609 13.0235 3.94976C13.0235 4.37098 12.8098 4.76329 12.4562 4.99106L9.95017 6.60548C9.55152 6.86229 9.35219 6.9907 9.35219 7.17577C9.35219 7.36084 9.55152 7.48924 9.95017 7.74606L10.8405 8.3196C11.1981 8.54998 11.3769 8.66517 11.5777 8.66402C11.7785 8.66287 11.9531 8.54753 12.3023 8.31686C13.1536 7.75457 13.7848 7.28215 14.0457 6.80327C14.3766 6.19584 14.3766 5.47164 14.3766 4.02323V2.71186C14.3766 1.76262 14.3766 1.288 14.1923 0.92544C14.0301 0.606521 13.7714 0.347232 13.4531 0.184735C13.1139 0.0115459 12.6765 0.00072162 11.8426 4.51013e-05C11.787 0 11.7296 0 11.6704 0H2.70619C1.75893 0 1.28531 0 0.923504 0.184735C0.605252 0.347232 0.346505 0.606521 0.184348 0.92544Z" fill="#202020"/></g></svg>"##,
    },
    // ── 群机器人通知平台预设图标 ──
    SystemPresetIcon {
        name: "feishu",
        title: "Feishu / 飞书",
        category: "AI品牌",
        tags: r#"["bot","webhook"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="fs_top" x1="11.6" y1="7" x2="33.6" y2="24" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#00E3C2"/><stop offset="100%" stop-color="#00B8A9"/></linearGradient><linearGradient id="fs_body" x1="4" y1="16" x2="35" y2="39" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#3370FF"/><stop offset="100%" stop-color="#1E52E8"/></linearGradient><linearGradient id="fs_tail" x1="16" y1="39" x2="44" y2="17" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#1448C8"/><stop offset="55%" stop-color="#2965F7"/><stop offset="100%" stop-color="#00C4D4"/></linearGradient></defs><path d="M11.6 7H27.6C30.86 9.94 32.84 14.7 33.6 17L27 24C23 16 15.22 10.68 11.6 7Z" fill="url(#fs_top)"/><path d="M4 17C8.2 22.8 14.5 28.8 19.5 31.8C24.5 34.8 29.8 36 34.5 34.2L33 36C28.38 39.93 23.49 41.01 19 41C12.52 40.98 6.86 37.76 4 35.41V17Z" fill="url(#fs_body)"/><path d="M17 29C21 29 25 26.93 28 23.41C36 14 41.42 16.82 44 18C38.5 21 40.5 29.62 33 36C28.38 39.93 23.49 41.01 19 41C14.8 40.98 11.2 39.2 9 37.5C12.5 35.8 15.2 32.5 17 29Z" fill="url(#fs_tail)"/></svg>"##,
    },
    SystemPresetIcon {
        name: "wecom",
        title: "WeCom / 企业微信",
        category: "AI品牌",
        tags: r#"["bot","webhook"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="24 24 976 976" fill="none"><defs><linearGradient id="wc_bubble" x1="200" y1="148" x2="600" y2="820" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#2CA0FF"/><stop offset="100%" stop-color="#0073FA"/></linearGradient><linearGradient id="wc_green" x1="712" y1="534" x2="862" y2="633" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#62E200"/><stop offset="100%" stop-color="#35BC00"/></linearGradient><linearGradient id="wc_yellow" x1="568" y1="680" x2="716" y2="580" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#FFE521"/><stop offset="100%" stop-color="#F6C300"/></linearGradient><linearGradient id="wc_orange" x1="664" y1="726" x2="799" y2="861" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#FF8200"/><stop offset="100%" stop-color="#F44E00"/></linearGradient><linearGradient id="wc_sky" x1="811" y1="779" x2="960" y2="679" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#0D92FA"/><stop offset="100%" stop-color="#42CAFF"/></linearGradient></defs><rect x="24" y="24" width="976" height="976" rx="220" fill="#FFFFFF"/><g transform="translate(24, 24) scale(0.953125)"><path fill="url(#wc_bubble)" d="M734.53 431.12c-15.19-127.33-146.98-227.1-306.44-227.1-169.87 0-308.09 113.1-308.09 252.2A235.81 235.81 0 00230.06 647.6a311.28 311.28 0 0033.6 21.59L250 723.76c4.93 2.31 9.7 4.78 14.75 6.9l69-34.5c10.07 2.61 20.68 4.3 31.2 6.08 6.73 1.2 13.45 2.43 20.35 3.25a354.83 354.83 0 00128.81-7.4 248.88 248.88 0 0010.15 55.06 425.64 425.64 0 01-96.17 11.24 417.98 417.98 0 01-86.4-9.52L216.52 817.4a27.62 27.62 0 01-29.98-3.14 28.02 28.02 0 01-9.67-28.61l22.4-90.24A292.26 292.26 0 0164 456.21C64 285.98 227 148 428.09 148c190.93 0 347.29 124.53 362.52 282.82a244.97 244.97 0 00-26.47-2.62c-9.9.38-19.79 1.31-29.6 2.88z"/><path fill="url(#wc_green)" d="M817.57 608.83a168.83 168.83 0 00-54.81-23.68 50.41 50.41 0 01-50.4-50.42 50.41 50.41 0 11100.8 0 137.5 137.5 0 0018.82 47.2 114.8 114.8 0 0130.76 51.66 76.08 76.08 0 01-45.02-24.76h-.19z"/><path fill="url(#wc_yellow)" d="M618.23 629.93a135.76 135.76 0 0047.05-19.04 114.24 114.24 0 0151.45-31 76.47 76.47 0 01-24.5 45.34 169.48 169.48 0 00-23.4 55.05 50.41 50.41 0 01-100.8.23 50.41 50.41 0 0150.2-50.58z"/><path fill="url(#wc_orange)" d="M709.03 751.25a168.6 168.6 0 0054.66 23.9 50.44 50.44 0 0135.64 86.08 50.38 50.38 0 01-86.04-35.66 136.74 136.74 0 00-18.67-47.28 114.71 114.71 0 01-30.54-51.8 76 76 0 0144.95 25.06z"/><path fill="url(#wc_sky)" d="M909.78 729.59a135.87 135.87 0 00-47.04 19.04 114.24 114.24 0 01-51.4 31.08 76.29 76.29 0 0124.45-45.42 169.3 169.3 0 0023.4-55.02 50.41 50.41 0 1150.6 50.32z"/></g></svg>"##,
    },
    SystemPresetIcon {
        name: "dingtalk",
        title: "DingTalk / 钉钉",
        category: "AI品牌",
        tags: r#"["bot","webhook"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="64 64 896 896" fill="none"><defs><linearGradient id="dt_bg" x1="160" y1="100" x2="864" y2="924" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#189CFF"/><stop offset="100%" stop-color="#0066F5"/></linearGradient></defs><circle cx="512" cy="512" r="390" fill="#FFFFFF"/><path fill="url(#dt_bg)" d="M512 64C264.6 64 64 264.6 64 512s200.6 448 448 448 448-200.6 448-448S759.4 64 512 64zm227 385.3c-1 4.2-3.5 10.4-7 17.8h.1l-.4.7c-20.3 43.1-73.1 127.7-73.1 127.7s-.1-.2-.3-.5l-15.5 26.8h74.5L575.1 810l32.3-128h-58.6l20.4-84.7c-16.5 3.9-35.9 9.4-59 16.8 0 0-31.2 18.2-89.9-35 0 0-39.6-34.7-16.6-43.4 9.8-3.7 47.4-8.4 77-12.3 40-5.4 64.6-8.2 64.6-8.2S422 517 392.7 512.5c-29.3-4.6-66.4-53.1-74.3-95.8 0 0-12.2-23.4 26.3-12.3 38.5 11.1 197.9 43.2 197.9 43.2s-207.4-63.3-221.2-78.7c-13.8-15.4-40.6-84.2-37.1-126.5 0 0 1.5-10.5 12.4-7.7 0 0 153.3 69.7 258.1 107.9 104.8 37.9 195.9 57.3 184.2 106.7z"/></svg>"##,
    },
    SystemPresetIcon {
        name: "slack",
        title: "Slack",
        category: "AI品牌",
        tags: r#"["bot","webhook"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="none"><path fill="#E01E5A" d="M53.841 161.32c0 14.832-11.987 26.82-26.819 26.82S.203 176.152.203 161.32c0-14.831 11.987-26.818 26.82-26.818H53.84zm13.41 0c0-14.831 11.987-26.818 26.819-26.818s26.819 11.987 26.819 26.819v67.047c0 14.832-11.987 26.82-26.82 26.82-14.83 0-26.818-11.988-26.818-26.82z"/><path fill="#36C5F0" d="M94.07 53.638c-14.832 0-26.82-11.987-26.82-26.819S79.239 0 94.07 0s26.819 11.987 26.819 26.819v26.82zm0 13.613c14.832 0 26.819 11.987 26.819 26.819s-11.987 26.819-26.82 26.819H26.82C11.987 120.889 0 108.902 0 94.069c0-14.83 11.987-26.818 26.819-26.818z"/><path fill="#2EB67D" d="M201.55 94.07c0-14.832 11.987-26.82 26.818-26.82s26.82 11.988 26.82 26.82-11.988 26.819-26.82 26.819H201.55zm-13.41 0c0 14.832-11.988 26.819-26.82 26.819-14.831 0-26.818-11.987-26.818-26.82V26.82C134.502 11.987 146.489 0 161.32 0s26.819 11.987 26.819 26.819z"/><path fill="#ECB22E" d="M161.32 201.55c14.832 0 26.82 11.987 26.82 26.818s-11.988 26.82-26.82 26.82c-14.831 0-26.818-11.988-26.818-26.82V201.55zm0-13.41c-14.831 0-26.818-11.988-26.818-26.82 0-14.831 11.987-26.818 26.819-26.818h67.25c14.832 0 26.82 11.987 26.82 26.819s-11.988 26.819-26.82 26.819z"/></svg>"##,
    },
    SystemPresetIcon {
        name: "discord",
        title: "Discord",
        category: "AI品牌",
        tags: r#"["bot","webhook"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="none"><rect width="256" height="256" rx="56" fill="#5865F2"/><g transform="translate(28, 49) scale(0.78125)"><path fill="#FFFFFF" d="M216.856 16.597A208.5 208.5 0 0 0 164.042 0c-2.275 4.113-4.933 9.645-6.766 14.046q-29.538-4.442-58.533 0c-1.832-4.4-4.55-9.933-6.846-14.046a207.8 207.8 0 0 0-52.855 16.638C5.618 67.147-3.443 116.4 1.087 164.956c22.169 16.555 43.653 26.612 64.775 33.193A161 161 0 0 0 79.735 175.3a136.4 136.4 0 0 1-21.846-10.632 109 109 0 0 0 5.356-4.237c42.122 19.702 87.89 19.702 129.51 0a132 132 0 0 0 5.355 4.237 136 136 0 0 1-21.886 10.653c4.006 8.02 8.638 15.67 13.873 22.848 21.142-6.58 42.646-16.637 64.815-33.213 5.316-56.288-9.08-105.09-38.056-148.36M85.474 135.095c-12.645 0-23.015-11.805-23.015-26.18s10.149-26.2 23.015-26.2 23.236 11.804 23.015 26.2c.02 14.375-10.148 26.18-23.015 26.18m85.051 0c-12.645 0-23.014-11.805-23.014-26.18s10.148-26.2 23.014-26.2c12.867 0 23.236 11.804 23.015 26.2 0 14.375-10.148 26.18-23.015 26.18"/></g></svg>"##,
    },
    SystemPresetIcon {
        name: "telegram",
        title: "Telegram",
        category: "AI品牌",
        tags: r#"["bot","webhook"]"#,
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="none"><defs><linearGradient id="tg_bg" x1="128" y1="0" x2="128" y2="256" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#2AABEE"/><stop offset="100%" stop-color="#229ED9"/></linearGradient></defs><circle cx="128" cy="128" r="128" fill="url(#tg_bg)"/><path fill="#FFFFFF" d="M57.94 126.648q55.98-24.384 74.64-32.152c35.56-14.786 42.94-17.354 47.76-17.441 1.06-.017 3.42.245 4.96 1.49 1.28 1.05 1.64 2.47 1.82 3.467.16.996.38 3.266.2 5.038-1.92 20.24-10.26 69.356-14.5 92.026-1.78 9.592-5.32 12.808-8.74 13.122-7.44.684-13.08-4.912-20.28-9.63-11.26-7.386-17.62-11.982-28.56-19.188-12.64-8.328-4.44-12.906 2.76-20.386 1.88-1.958 34.64-31.748 35.26-34.45.08-.338.16-1.598-.6-2.262-.74-.666-1.84-.438-2.64-.258-1.14.256-19.12 12.152-54 35.686-5.1 3.508-9.72 5.218-13.88 5.128-4.56-.098-13.36-2.584-19.9-4.708-8-2.606-14.38-3.984-13.82-8.41.28-2.304 3.46-4.662 9.52-7.072"/></svg>"##,
    },
];

pub(super) fn is_system_preset_name(name: &str) -> bool {
    let trimmed = name.trim();
    SYSTEM_PRESET_ICONS
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(trimmed))
}

/// 随系统启动、在线同步或重置后自动将全部系统预设图标同步落盘并更新数据库。
///
/// - 磁盘 SVG 缺失或内容与当前内置版本不同：直接覆盖写入并刷新 `updated_at`，确保浏览器即时加载最新图标；
/// - 历史归属于 `lobe-icons` 的同名记录：原地迁移至 `system-preset` 并清除多余重复行，保证全站 `LEFT JOIN` 不膨胀；
/// - 磁盘与数据库均已与当前版本一致：零写入，保持浏览器缓存命中。
pub(super) async fn sync_system_preset_icons(state: &Arc<AppState>) {
    let assets_dir = &state.config.assets_dir;
    let lobe_dir = format!("{}/icons/lobe", assets_dir);
    if let Err(e) = tokio::fs::create_dir_all(&lobe_dir).await {
        tracing::warn!("[SiteIcons] 创建系统预设图标目录失败: {}", e);
        return;
    }

    let now = DbTs::now();
    let mut changed_any = false;

    for preset in SYSTEM_PRESET_ICONS {
        let rel = format!("icons/lobe/{}.svg", preset.name);
        let full = format!("{}/{}", assets_dir, rel);

        let file_changed = match tokio::fs::read_to_string(&full).await {
            Ok(existing) if existing.trim() == preset.svg.trim() => false,
            _ => match tokio::fs::write(&full, preset.svg).await {
                Ok(()) => true,
                Err(e) => {
                    tracing::warn!("[SiteIcons] 写入系统预设图标 {} 失败: {}", preset.name, e);
                    false
                }
            },
        };

        let rows: Vec<PresetDbRow> = match sqlx::query_as(
            "SELECT id, source, title, file_path, category, tags, is_active \
             FROM site_icons \
             WHERE name = $1 AND source IN ($2, $3) \
             ORDER BY CASE WHEN source = $2 THEN 0 ELSE 1 END, id ASC",
        )
        .bind(preset.name)
        .bind(SOURCE_SYSTEM_PRESET)
        .bind(SOURCE_LOBE_ICONS)
        .fetch_all(&state.db.pool)
        .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[SiteIcons] 查询系统预设图标 {} 失败: {}", preset.name, e);
                continue;
            }
        };

        if let Some(primary) = rows.first() {
            for dup in rows.iter().skip(1) {
                if let Err(e) = sqlx::query("DELETE FROM site_icons WHERE id = $1")
                    .bind(dup.id)
                    .execute(&state.db.pool)
                    .await
                {
                    tracing::warn!(
                        "[SiteIcons] 清理系统预设重复图标记录 {} (id={}) 失败: {}",
                        preset.name,
                        dup.id,
                        e
                    );
                } else {
                    changed_any = true;
                }
            }

            let meta_changed = primary.source != SOURCE_SYSTEM_PRESET
                || primary.title != preset.title
                || primary.file_path != rel
                || primary.category != preset.category
                || primary.tags != preset.tags
                || primary.is_active != 1;

            if file_changed || meta_changed {
                if let Err(e) = sqlx::query(
                    "UPDATE site_icons \
                     SET source = $1, title = $2, file_path = $3, category = $4, tags = $5, is_active = 1, updated_at = $6 \
                     WHERE id = $7",
                )
                .bind(SOURCE_SYSTEM_PRESET)
                .bind(preset.title)
                .bind(&rel)
                .bind(preset.category)
                .bind(preset.tags)
                .bind(&now)
                .bind(primary.id)
                .execute(&state.db.pool)
                .await
                {
                    tracing::warn!("[SiteIcons] 更新系统预设图标记录 {} 失败: {}", preset.name, e);
                } else {
                    changed_any = true;
                }
            }
        } else if let Err(e) = sqlx::query(
            "INSERT INTO site_icons (name, title, file_path, source, category, tags, is_active, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, 1, $7, $8) \
             ON CONFLICT (name, source) DO UPDATE \
             SET title = EXCLUDED.title, file_path = EXCLUDED.file_path, category = EXCLUDED.category, tags = EXCLUDED.tags, is_active = 1, updated_at = EXCLUDED.updated_at",
        )
        .bind(preset.name)
        .bind(preset.title)
        .bind(&rel)
        .bind(SOURCE_SYSTEM_PRESET)
        .bind(preset.category)
        .bind(preset.tags)
        .bind(&now)
        .bind(&now)
        .execute(&state.db.pool)
        .await
        {
            tracing::warn!("[SiteIcons] 插入系统预设图标记录 {} 失败: {}", preset.name, e);
        } else {
            changed_any = true;
        }
    }

    if changed_any {
        crate::api::plugins::get_marketplace_cache()
            .write()
            .await
            .invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{sanitize_icon_name, validate_svg_content};
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_system_preset_icons_have_unique_valid_meta_and_safe_svg() {
        let mut seen = HashSet::new();
        for preset in SYSTEM_PRESET_ICONS {
            let sanitized = sanitize_icon_name(preset.name)
                .unwrap_or_else(|e| panic!("invalid preset name {}: {:?}", preset.name, e));
            assert_eq!(
                sanitized, preset.name,
                "preset name must already be normalized lowercase"
            );
            assert!(
                seen.insert(preset.name),
                "duplicate system preset icon name: {}",
                preset.name
            );
            assert!(!preset.title.trim().is_empty());
            assert!(!preset.category.trim().is_empty());
            let parsed_tags: Vec<String> = serde_json::from_str(preset.tags)
                .unwrap_or_else(|e| panic!("invalid tags JSON for {}: {}", preset.name, e));
            assert!(!parsed_tags.is_empty());

            validate_svg_content(preset.svg)
                .unwrap_or_else(|e| panic!("preset {} failed SVG validation: {:?}", preset.name, e));
            assert!(
                preset.svg.to_ascii_lowercase().contains("<svg"),
                "preset {} must contain <svg root",
                preset.name
            );
        }
    }

    #[test]
    fn dark_mode_adapted_presets_do_not_rely_on_current_color() {
        for name in ["cursor", "openai", "grok", "claudecode", "sandai"] {
            let preset = SYSTEM_PRESET_ICONS
                .iter()
                .find(|p| p.name == name)
                .unwrap_or_else(|| panic!("missing system preset {}", name));
            let lower = preset.svg.to_ascii_lowercase();
            assert!(
                !lower.contains("currentcolor"),
                "{} must not depend on currentColor",
                name
            );
            if name == "grok" || name == "claudecode" {
                assert!(
                    !lower.contains("<rect") && !lower.contains("stroke="),
                    "{} icon should be clean borderless transparent vector",
                    name
                );
            } else {
                assert!(
                    lower.contains("<rect"),
                    "{} must include a self-contained badge plate",
                    name
                );
            }
        }
    }

    #[test]
    fn preset_lookup_matches_registered_icons_case_insensitively() {
        for name in [
            "cursor",
            "OpenAI",
            "grok",
            "ClaudeCode",
            "SandAI",
            "feishu",
            "WeCom",
            "dingtalk",
            "slack",
            "discord",
            "telegram",
        ] {
            assert!(
                is_system_preset_name(name),
                "{} should be recognized as system preset",
                name
            );
        }
        assert!(!is_system_preset_name("claude"));
        assert!(!is_system_preset_name("gemini"));
    }
}
