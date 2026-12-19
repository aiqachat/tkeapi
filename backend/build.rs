/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn extract_commit_ymd(raw_date: &str) -> Option<(i32, u32, u32)> {
    let date_part = raw_date.split_whitespace().next()?;
    let mut segs = date_part.split('-');
    let year: i32 = segs.next()?.parse().ok()?;
    let month: u32 = segs.next()?.parse().ok()?;
    let day: u32 = segs.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

/// 版本号规则：2026 基准年为 10，每跨一年递增 10（2027->20, 2028->30...），直接拼接两位月日；
/// 同一天多次提交时，从第 2 次起追加 `.序号`（如 v1.0.101110、v1.0.101110.2）。
fn format_commit_version(raw_date: &str, same_day_seq: usize) -> String {
    if let Some((year, month, day)) = extract_commit_ymd(raw_date) {
        let year_prefix = ((year - 2026).max(0) + 1) * 10;
        let base = format!("v1.0.{year_prefix}{month:02}{day:02}");
        if same_day_seq > 1 {
            format!("{base}.{same_day_seq}")
        } else {
            base
        }
    } else {
        "v1.0.10".to_string()
    }
}

fn format_commit_date(raw_date: &str) -> String {
    let trimmed = raw_date.trim();
    if trimmed.is_empty() {
        return "-".to_string();
    }
    if trimmed.contains("(UTC") || trimmed.ends_with("UTC") {
        return trimmed.to_string();
    }
    if let Some((dt, tz)) = trimmed.rsplit_once(' ') {
        if (tz.starts_with('+') || tz.starts_with('-')) && (tz.len() == 5 || tz.len() == 6) {
            let sign = &tz[0..1];
            let rest = &tz[1..];
            let parts: Vec<&str> = if rest.contains(':') {
                rest.split(':').collect()
            } else if rest.len() == 4 {
                vec![&rest[0..2], &rest[2..4]]
            } else {
                vec![]
            };
            if parts.len() == 2 {
                let hours: u32 = parts[0].parse().unwrap_or(0);
                let minutes: u32 = parts[1].parse().unwrap_or(0);
                let tz_suffix = if hours == 0 && minutes == 0 {
                    "(UTC)".to_string()
                } else if minutes == 0 {
                    format!("(UTC{}{})", sign, hours)
                } else {
                    format!("(UTC{}{}:{:02})", sign, hours, minutes)
                };
                return format!("{} {}", dt, tz_suffix);
            }
        }
    }
    trimmed.to_string()
}

fn main() {
    let out_dir = env::var_os("OUT_DIR").unwrap();
    let dest_path = Path::new(&out_dir).join("git_commits.json");

    // 仅当当前项目根目录（../.git 或 .git）存在独立 Git 仓库时才运行 git log，避免子目录向上穿透读取父级商业版仓库
    let mut raw_log = None;
    let mut from_live_git = false;
    if Path::new("../.git").exists() || Path::new(".git").exists() {
        if let Ok(out) = Command::new("git")
            .args([
                "log",
                "-200",
                "--format=%H\x1F%h\x1F%an\x1F%cd\x1F%s",
                "--date=format:%Y-%m-%d %H:%M:%S %z",
            ])
            .output()
        {
            if out.status.success() {
                let content = String::from_utf8_lossy(&out.stdout).to_string();
                if !content.trim().is_empty() {
                    raw_log = Some(content);
                    from_live_git = true;
                }
            }
        }
    }

    // 若 git 命令不可用或未获取到内容，则尝试读取缓存的 git_log.txt 静态文件
    if raw_log.is_none() && Path::new("git_log.txt").exists() {
        if let Ok(content) = fs::read_to_string("git_log.txt") {
            raw_log = Some(content);
        }
    }

    let json_str = match raw_log {
        Some(raw) => {
            let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
            let mut day_totals: HashMap<(i32, u32, u32), usize> = HashMap::new();
            for line in &lines {
                let raw_date = line.split('\x1F').nth(3).unwrap_or("");
                if let Some(ymd) = extract_commit_ymd(raw_date) {
                    *day_totals.entry(ymd).or_insert(0) += 1;
                }
            }

            let mut day_seen_newer: HashMap<(i32, u32, u32), usize> = HashMap::new();
            let mut commits = vec![];
            let mut cache_lines = Vec::with_capacity(10);

            for (i, line) in lines.iter().enumerate() {
                let parts: Vec<&str> = line.split('\x1F').collect();
                let raw_date = *parts.get(3).unwrap_or(&"");
                let same_day_seq = if let Some(ymd) = extract_commit_ymd(raw_date) {
                    let seen = day_seen_newer.entry(ymd).or_insert(0);
                    let total = day_totals.get(&ymd).copied().unwrap_or(1);
                    let seq = total.saturating_sub(*seen).max(1);
                    *seen += 1;
                    seq
                } else {
                    1
                };

                if i >= 10 {
                    continue;
                }

                let precomputed_ver = parts.get(5).map(|s| s.trim()).filter(|s| !s.is_empty());
                let version = match precomputed_ver {
                    Some(v) => v.to_string(),
                    None => format_commit_version(raw_date, same_day_seq),
                };

                let hash = parts.first().unwrap_or(&"").to_string();
                let short_hash = parts.get(1).unwrap_or(&"").to_string();
                let raw_author = parts.get(2).unwrap_or(&"").to_string();
                let raw_msg = parts.get(4).unwrap_or(&"");
                let author = if raw_author.contains("***") {
                    raw_author
                } else if raw_author.chars().count() > 2 {
                    let chars: Vec<char> = raw_author.chars().collect();
                    format!(
                        "{}***{}",
                        chars.first().unwrap_or(&'a'),
                        chars.last().unwrap_or(&'z')
                    )
                } else if raw_author.chars().count() == 2 {
                    let chars: Vec<char> = raw_author.chars().collect();
                    format!("{}*", chars.first().unwrap_or(&'a'))
                } else if !raw_author.is_empty() {
                    "*".to_string()
                } else {
                    raw_author
                };
                if from_live_git {
                    cache_lines.push(format!(
                        "{hash}\x1F{short_hash}\x1F{author}\x1F{raw_date}\x1F{raw_msg}\x1F{version}"
                    ));
                }
                let date = format_commit_date(raw_date);
                let message = raw_msg.replace('\n', " ");

                commits.push(serde_json::json!({
                    "index": i,
                    "is_current": i == 0,
                    "version": version,
                    "hash": hash,
                    "short_hash": short_hash,
                    "author": author,
                    "date": date,
                    "message": message
                }));
            }

            // 自动更新本地的缓存文件（保留最新 10 条及预计算版本号），以便 Docker 编译时直接拷贝使用
            if from_live_git && !cache_lines.is_empty() {
                if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
                    let git_log_path = Path::new(&manifest_dir).join("git_log.txt");
                    let _ = fs::write(git_log_path, format!("{}\n", cache_lines.join("\n")));
                }
            }

            if commits.is_empty() {
                serde_json::to_string(&vec![serde_json::json!({
                    "index": 0, "is_current": true, "version": "v1.0.10", "hash": "-", "short_hash": "Release", "author": "TokensByte System", "date": "2026", "message": "生产环境已构建 (无可用的提交记录)"
                })]).unwrap()
            } else {
                serde_json::to_string(&commits).unwrap()
            }
        }
        None => {
            // 后备数据（Fallback）：如果在构建环境没有任何 git 以及 .git 实体文件时的安全托底方案
            serde_json::to_string(&vec![serde_json::json!({
                "index": 0, "is_current": true, "version": "v1.0.10", "hash": "-", "short_hash": "Release", "author": "TokensByte System", "date": "2026", "message": "生产环境已构建 (Git 未集成)"
            })]).unwrap()
        }
    };

    fs::write(&dest_path, json_str).unwrap();

    // 监测对应更改以触发更新，保障热重载
    // 仅当路径存在时注册 rerun-if-changed（Cargo 对不存在的路径会判定为永远脏并每次强制重编整个 crate）
    if Path::new("git_log.txt").exists() {
        println!("cargo:rerun-if-changed=git_log.txt");
    }
    if Path::new("../.git/HEAD").exists() {
        println!("cargo:rerun-if-changed=../.git/HEAD");
    } else if Path::new(".git/HEAD").exists() {
        println!("cargo:rerun-if-changed=.git/HEAD");
    }

    // 自动检测插件文件/目录的存在性，实现代码级别的解耦和优雅降级
    // Paths may be a single `.rs` file or a plugin directory (`mod.rs` inside).
    let optional_plugins = vec![
        ("src/api/plugins/redemptions", "plugin_redemptions"),
        ("src/models/redemption.rs", "plugin_redemptions_model"),
        ("src/api/plugins/finance", "plugin_finance"),
        ("src/api/plugins/team_marketing", "plugin_team_marketing"),
        ("src/api/plugins/marketing_games", "plugin_marketing_games"),
        ("src/api/plugins/pay/payment", "plugin_payment"),
        ("src/api/plugins/pay", "plugin_pay"),
    ];

    println!("cargo:rerun-if-changed=src/api/plugins");
    println!("cargo:rerun-if-changed=src/models");
    for (path_str, cfg_name) in optional_plugins {
        let path = Path::new(path_str);
        // 注册自定义的条件编译配置名，消除新版 rustc 编译时的未识别警告
        println!("cargo:rustc-check-cfg=cfg({})", cfg_name);
        if path.exists() {
            println!("cargo:rustc-cfg={}", cfg_name);
            println!("cargo:rerun-if-changed={}", path_str);
        }
    }

    // 注册商业宏 feature 值，保障开源版剥离 Cargo.toml feature 后仍可通过 rustc 1.80+ 审计
    println!("cargo:rustc-check-cfg=cfg(feature, values(\"commercial_plugins\", \"plugin_comfyui\", \"plugin_volcengine_enhance\", \"plugin_tencent_enhance\", \"plugin_data_sync\", \"plugin_content_security\", \"plugin_third_party_forward_rules\", \"plugin_third_party_storage\"))");

    // 编译期全量解析所有门户增强版 Tera 模板，杜绝语法错误拖到运行时才报 400
    verify_portal_pro_templates();
}

fn collect_html_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_html_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("html") {
            println!("cargo:rerun-if-changed={}", path.display());
            out.push(path);
        }
    }
}

fn verify_portal_pro_templates() {
    let tpl_root = Path::new("src/templates/portal_pro");
    if !tpl_root.exists() {
        return;
    }
    println!("cargo:rerun-if-changed={}", tpl_root.display());

    let mut files = Vec::new();
    collect_html_files(tpl_root, &mut files);
    files.sort();

    let mut raw_templates: Vec<(String, String)> = Vec::with_capacity(files.len());
    for file in files {
        let rel = file
            .strip_prefix(tpl_root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let content = fs::read_to_string(&file)
            .unwrap_or_else(|e| panic!("无法读取门户模板 {}: {e}", file.display()));
        // 与 render/mod.rs 的 tera_child_source 保持完全一致：子模板需剥离 `{% extends` 之前的许可注释头
        let normalized = if !rel.contains('/') {
            match content.find("{% extends") {
                Some(idx) => content[idx..].to_string(),
                None => content,
            }
        } else {
            content
        };
        raw_templates.push((rel, normalized));
    }

    let mut tera = tera::Tera::default();
    if let Err(err) = tera.add_raw_templates(
        raw_templates
            .iter()
            .map(|(name, body)| (name.as_str(), body.as_str())),
    ) {
        let mut msg = format!("{err}");
        let mut src = err.source();
        while let Some(cause) = src {
            msg.push_str("\n  caused by: ");
            msg.push_str(&cause.to_string());
            src = cause.source();
        }
        panic!("门户 Tera 模板编译期校验失败，请修复后再编译:\n{msg}");
    }
}
