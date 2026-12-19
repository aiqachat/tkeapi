/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型广场单模型可见性：
//! - 广场展示开启：
//!   - `level_ids` 为空 = 默认所有等级可查看
//!   - `level_mode == "exclude"`（默认）：`level_ids` 为指定不可查看的用户等级，其余等级可查看
//!   - `level_mode == "include"`：`level_ids` 为指定可查看的用户等级，仅所选等级可查看
//! - 广场展示关闭：`level_ids` 为可查看的用户等级，空 = 全部不可查看
//! - `MP_GUEST_LEVEL_ID`（-1）表示未登录游客。基本配置允许免登录时，仍可按该虚拟等级单独控制游客可见性。

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// 开启广场展示时的等级权限模式
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MpLevelMode {
    /// 指定等级不查看（不可查看等级，默认）
    #[default]
    Exclude,
    /// 指定等级查看（可查看等级）
    Include,
}

impl MpLevelMode {
    pub fn from_str_lossy(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("include" | "allow" | "viewable" | "whitelist") => Self::Include,
            _ => Self::Exclude,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exclude => "exclude",
            Self::Include => "include",
        }
    }
}

/// 「不受限制的等级模型查看权限」与「单模型单独设置」的优先级模式
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MpPriorityMode {
    /// 不受限制等级优先级高于单模型单独设置（默认）
    #[default]
    OpenAllFirst,
    /// 单模型单独设置高于不受限制等级设置
    ModelFirst,
}

impl MpPriorityMode {
    pub fn from_str_lossy(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("model_first" | "single_first" | "override") => Self::ModelFirst,
            _ => Self::OpenAllFirst,
        }
    }

    pub fn from_opt_str(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim) {
            Some("open_all_first" | "unrestricted_first") => Some(Self::OpenAllFirst),
            Some("model_first" | "single_first" | "override") => Some(Self::ModelFirst),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OpenAllFirst => "open_all_first",
            Self::ModelFirst => "model_first",
        }
    }
}

/// 未登录游客的虚拟等级。真实 `user_levels.id` 为 BIGSERIAL，从 1 起，不会与 -1 冲突。
pub const MP_GUEST_LEVEL_ID: i64 = -1;
/// 超级管理员（`role == "admin" && admin_group_id.is_none()`）的虚拟等级 ID。
pub const MP_SUPER_ADMIN_LEVEL_ID: i64 = -2;
/// 管理员等级（`admin_groups.id`，从 1 起）在 `level_ids` 中的编码基数：
/// `encoded = MP_ADMIN_GROUP_LEVEL_BASE - admin_group_id`（例如 id=1 -> -1001）。
pub const MP_ADMIN_GROUP_LEVEL_BASE: i64 = -1000;

pub const fn encode_mp_admin_group_level_id(admin_group_id: i64) -> i64 {
    MP_ADMIN_GROUP_LEVEL_BASE - admin_group_id
}

pub const fn is_mp_admin_level_id(level_id: i64) -> bool {
    level_id == MP_SUPER_ADMIN_LEVEL_ID || level_id < MP_ADMIN_GROUP_LEVEL_BASE
}

#[allow(dead_code)]
pub fn mp_admin_open_all(configs: &std::collections::HashMap<String, String>) -> bool {
    if configs.contains_key("mp_open_all_level_ids") {
        return true;
    }
    configs
        .get("mp_admin_open_all")
        .map(|s| s != "false")
        .unwrap_or(true)
}

/// 读取全局「全开放」等级 ID 列表（`mp_open_all_level_ids`）：
/// - 返回 `None` 表示尚未单独配置（兼容默认：所有管理员等级均全开放）；
/// - 返回 `Some(ids)` 表示仅列表内的等级（可包含指定管理员等级与指定普通用户等级）不受单模型等级限制。
#[allow(dead_code)]
pub fn mp_open_all_level_ids(
    configs: &std::collections::HashMap<String, String>,
) -> Option<Vec<i64>> {
    let raw = configs.get("mp_open_all_level_ids")?;
    let val = serde_json::from_str::<Value>(raw).ok()?;
    if !val.is_array() {
        return None;
    }
    Some(parse_level_id_list(Some(&val)))
}

#[allow(dead_code)]
pub fn is_mp_level_open_all(
    level_id: i64,
    admin_open_all: bool,
    open_all_level_ids: Option<&[i64]>,
) -> bool {
    if !admin_open_all {
        return false;
    }
    match open_all_level_ids {
        Some(ids) => ids.contains(&level_id),
        None => is_mp_admin_level_id(level_id),
    }
}

#[allow(dead_code)]
pub fn is_mp_viewer_open_all(
    viewer: MarketplaceViewer,
    admin_open_all: bool,
    open_all_level_ids: Option<&[i64]>,
) -> bool {
    if !admin_open_all {
        return false;
    }
    match open_all_level_ids {
        Some(ids) => viewer.level_id.is_some_and(|id| ids.contains(&id)),
        None => viewer.is_admin || viewer.level_id.is_some_and(is_mp_admin_level_id),
    }
}

/// 读取模型广场全局禁用等级 ID 列表（`mp_disabled_level_ids`）：
/// - 包含「普通用户配置」中设为禁止开放的未登录游客（`-1`）、普通用户等级（`> 0`），
///   以及「管理员配置」中设为禁止开放的超级管理员（`-2`）、管理员等级（`< -1000`）；
/// - 若尚未保存过 `mp_disabled_level_ids`，则自动兼容 `mp_allow_guest`（默认未登录游客 `-1` 为禁止开放，其余等级默认全部开放）。
pub fn mp_disabled_level_ids(
    configs: &std::collections::HashMap<String, String>,
) -> Vec<i64> {
    if let Some(raw) = configs.get("mp_disabled_level_ids") {
        if let Ok(val) = serde_json::from_str::<Value>(raw) {
            if val.is_array() {
                return parse_level_id_list(Some(&val));
            }
        }
    }
    let allow_guest = configs
        .get("mp_allow_guest")
        .map(|s| s == "true")
        .unwrap_or(false);
    if allow_guest {
        Vec::new()
    } else {
        vec![MP_GUEST_LEVEL_ID]
    }
}

#[allow(dead_code)]
pub fn is_mp_level_globally_disabled(level_id: i64, disabled_level_ids: &[i64]) -> bool {
    disabled_level_ids.contains(&level_id)
}

/// 读取模型广场「广场用户视角（切换不同用户等级浏览）」总开关（默认开启，兼容存量站点）。
pub fn mp_level_switch_enabled(configs: &std::collections::HashMap<String, String>) -> bool {
    configs
        .get("mp_level_switch_enabled")
        .map(|s| s.trim() != "false")
        .unwrap_or(true)
}

/// 判定管理员观察者是否命中指定的管理员等级规则（支持 `"all"` / `"none"` / 逗号分隔的 `-2` 与 `admin_groups.id` 或编码值）。
pub fn mp_admin_level_matches(viewer: MarketplaceViewer, allowed_admin_levels: &str) -> bool {
    if !viewer.is_admin {
        return false;
    }
    let raw = allowed_admin_levels.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("all") {
        return true;
    }
    if raw.eq_ignore_ascii_case("none") {
        return false;
    }
    let eff_id = viewer.level_id.unwrap_or(MP_SUPER_ADMIN_LEVEL_ID);
    let raw_group_id = if eff_id < MP_ADMIN_GROUP_LEVEL_BASE {
        Some(MP_ADMIN_GROUP_LEVEL_BASE - eff_id)
    } else {
        None
    };
    raw.split(',').map(str::trim).any(|tok| {
        if tok.is_empty() {
            return false;
        }
        let Ok(parsed) = tok.parse::<i64>() else {
            return false;
        };
        parsed == eff_id || raw_group_id == Some(parsed)
    })
}

/// 判定普通登录用户观察者是否命中指定的普通用户等级规则：
/// - 管理员与未登录游客一律返回 `false`；
/// - `empty_means_all` 决定空串语义（模块访问权限默认全开放为 `true`，广场用户视角默认关闭为 `false`）；
/// - 支持 `"all"` / `"none"` / 逗号分隔的 `user_levels.id` 或 `user_levels.group_key`。
pub fn mp_user_level_matches(
    viewer: MarketplaceViewer,
    viewer_group_key: Option<&str>,
    user_levels_rule: &str,
    empty_means_all: bool,
) -> bool {
    if viewer.is_admin || viewer.level_id == Some(MP_GUEST_LEVEL_ID) {
        return false;
    }
    let raw = user_levels_rule.trim();
    if raw.is_empty() {
        return empty_means_all;
    }
    if raw.eq_ignore_ascii_case("all") {
        return true;
    }
    if raw.eq_ignore_ascii_case("none") {
        return false;
    }
    let lid_str = viewer.level_id.map(|id| id.to_string());
    let gkey = viewer_group_key.map(str::trim).filter(|s| !s.is_empty());
    raw.split(',').map(str::trim).any(|tok| {
        !tok.is_empty() && (lid_str.as_deref() == Some(tok) || gkey == Some(tok))
    })
}

/// 模型广场「广场用户视角」配置策略（总开关 + 管理员等级规则 + 普通用户等级规则）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MpLevelSwitchPolicy<'a> {
    pub enabled: bool,
    pub admin_levels: &'a str,
    pub user_levels: &'a str,
}

impl<'a> MpLevelSwitchPolicy<'a> {
    pub fn from_configs(configs: &'a std::collections::HashMap<String, String>) -> Self {
        Self {
            enabled: mp_level_switch_enabled(configs),
            admin_levels: configs
                .get("mp_admin_level_switch_levels")
                .map(String::as_str)
                .unwrap_or("all"),
            user_levels: configs
                .get("mp_user_level_switch_levels")
                .map(String::as_str)
                .unwrap_or("none"),
        }
    }

    pub fn allows(&self, viewer: MarketplaceViewer, viewer_group_key: Option<&str>) -> bool {
        mp_level_switch_allowed(
            viewer,
            viewer_group_key,
            self.enabled,
            self.admin_levels,
            self.user_levels,
        )
    }
}

/// 判定当前观察者是否允许在模型广场左侧菜单切换浏览不同普通用户等级视角：
/// - `switch_enabled == false` 时一律禁止；
/// - 未登录游客一律禁止；
/// - 管理员按 `switch_admin_levels`（默认 `"all"`）判定；
/// - 普通登录用户按 `switch_user_levels`（默认 `"none"`）判定。
pub fn mp_level_switch_allowed(
    viewer: MarketplaceViewer,
    viewer_group_key: Option<&str>,
    switch_enabled: bool,
    switch_admin_levels: &str,
    switch_user_levels: &str,
) -> bool {
    if !switch_enabled {
        return false;
    }
    if viewer.is_admin {
        return mp_admin_level_matches(viewer, switch_admin_levels);
    }
    mp_user_level_matches(viewer, viewer_group_key, switch_user_levels, false)
}

/// 判定当前管理员观察者是否允许切换浏览不同普通用户等级视角（兼容既有调用与单测）。
#[cfg(test)]
pub fn mp_admin_level_switch_allowed(
    viewer: MarketplaceViewer,
    switch_admin_levels: &str,
) -> bool {
    mp_admin_level_matches(viewer, switch_admin_levels)
}

/// 判定当前观察者是否拥有「模型广场插件模块」的访问权限（基本配置）：
/// - 未登录游客（`!viewer.is_admin && viewer.level_id == Some(MP_GUEST_LEVEL_ID)`）：由 `allow_guest`（`mp_allow_guest`）控制；
/// - 管理员用户（`viewer.is_admin`）：由 `allowed_admin_levels`（`mp_allowed_admin_levels`，默认 `"all"`）控制，
///   支持 `"all"`、`"none"`，或逗号分隔的超级管理员 `"-2"` 与管理员分组 ID（支持原始正整数 `admin_groups.id` 或编码值 `encode_mp_admin_group_level_id(id)`）；
/// - 普通登录用户（`!viewer.is_admin`）：由 `allowed_user_levels`（`plugins.allowed_levels`，默认 `"all"`）控制，
///   支持 `"all"`、`"none"`，或逗号分隔的 `user_levels.id` / `user_levels.group_key`。
pub fn mp_module_access_allowed(
    viewer: MarketplaceViewer,
    viewer_group_key: Option<&str>,
    allow_guest: bool,
    allowed_user_levels: &str,
    allowed_admin_levels: &str,
) -> bool {
    if !viewer.is_admin && viewer.level_id == Some(MP_GUEST_LEVEL_ID) {
        return allow_guest;
    }
    if viewer.is_admin {
        return mp_admin_level_matches(viewer, allowed_admin_levels);
    }
    mp_user_level_matches(viewer, viewer_group_key, allowed_user_levels, true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarketplaceViewer {
    pub is_admin: bool,
    pub level_id: Option<i64>,
}

impl MarketplaceViewer {
    /// 未登录（或 token 无效）。已登录但没有匹配等级的用户不是游客，其 `level_id` 保持 `None`。
    pub fn guest() -> Self {
        Self {
            is_admin: false,
            level_id: Some(MP_GUEST_LEVEL_ID),
        }
    }
}

pub fn json_to_i64(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_u64().map(|n| n as i64))
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

pub fn parse_level_id_list(v: Option<&Value>) -> Vec<i64> {
    v.and_then(|x| x.as_array())
        .map(|arr| arr.iter().filter_map(json_to_i64).collect())
        .unwrap_or_default()
}

pub fn parse_mp_level_ids(conf: &Value) -> Vec<i64> {
    parse_level_id_list(conf.get("level_ids"))
}

pub fn mp_priority_mode(_configs: &std::collections::HashMap<String, String>) -> MpPriorityMode {
    MpPriorityMode::OpenAllFirst
}

pub fn parse_mp_model_priority_mode(_conf: &Value) -> Option<MpPriorityMode> {
    None
}

pub fn parse_mp_level_mode(conf: &Value) -> MpLevelMode {
    MpLevelMode::from_str_lossy(
        conf.get("level_mode")
            .or_else(|| conf.get("_mp_level_mode"))
            .and_then(|v| v.as_str()),
    )
}

pub fn mp_enabled(conf: &Value, default_enabled: bool) -> bool {
    conf.get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(default_enabled)
}

#[allow(dead_code)]
pub fn mp_is_candidate(enabled: bool, level_ids: &[i64]) -> bool {
    enabled || !level_ids.is_empty()
}

#[allow(dead_code)]
pub fn mp_conf_is_candidate(conf: &Value, default_enabled: bool) -> bool {
    let enabled = mp_enabled(conf, default_enabled);
    let level_ids = parse_mp_level_ids(conf);
    mp_is_candidate(enabled, &level_ids)
}

/// 当前观察者是否可见该模型（默认 Exclude 模式）。
#[allow(dead_code)]
pub fn mp_visible_to(
    enabled: bool,
    level_ids: &[i64],
    viewer: MarketplaceViewer,
    admin_open_all: bool,
) -> bool {
    mp_visible_to_with_mode(enabled, level_ids, MpLevelMode::Exclude, viewer, admin_open_all)
}

/// 当前观察者是否可见该模型（支持开启展示下的 Exclude / Include 等级模式）。
#[allow(dead_code)]
pub fn mp_visible_to_with_mode(
    enabled: bool,
    level_ids: &[i64],
    level_mode: MpLevelMode,
    viewer: MarketplaceViewer,
    admin_open_all: bool,
) -> bool {
    mp_visible_to_with_open_all(enabled, level_ids, level_mode, viewer, admin_open_all, None)
}

/// 当前观察者是否可见该模型（支持开启展示下的 Exclude / Include 等级模式，以及自定义不受限制等级列表，默认不受限制优先级高于单独设置）。
#[allow(dead_code)]
pub fn mp_visible_to_with_open_all(
    enabled: bool,
    level_ids: &[i64],
    level_mode: MpLevelMode,
    viewer: MarketplaceViewer,
    admin_open_all: bool,
    open_all_level_ids: Option<&[i64]>,
) -> bool {
    mp_visible_to_with_priority(
        enabled,
        level_ids,
        level_mode,
        viewer,
        admin_open_all,
        open_all_level_ids,
        MpPriorityMode::OpenAllFirst,
    )
}

/// 当前观察者是否可见该模型（支持「不受限制的等级模型查看权限」与「单模型单独设置」双向优先级切换）：
/// - 完全关闭且无任何单独开放等级（`!enabled && level_ids.is_empty()`）：全部等级均不展示（`false`）；
/// - `MpPriorityMode::OpenAllFirst`（不受限制优先级高于单独设置）：
///   - 若当前观察者命中「不受限制的等级模型查看权限」（`is_mp_viewer_open_all`），则只要该模型开启展示或有单独开放等级即可查看（`true`），无视单模型的 `Exclude` / `Include` 限制；
///   - 若未命中不受限制等级，则严格按单模型单独设置判定；
/// - `MpPriorityMode::ModelFirst`（单独设置高于不受限制设置）：
///   - 若该模型存在单独等级设置（`!level_ids.is_empty()` 或 `!enabled`），则单模型单独设置优先于「不受限制的等级模型查看权限」：
///     - `Exclude`（指定等级不展示）：被勾选排除的等级（哪怕在不受限制列表中）均不展示；
///     - `Include`（指定等级展示）或 `!enabled`：仅被勾选的等级展示，未勾选的等级（哪怕在不受限制列表中）均不展示；
///   - 若该模型无任何单独等级限制（`enabled && level_ids.is_empty()`），则正常展示（`true`）。
pub fn mp_visible_to_with_priority(
    enabled: bool,
    level_ids: &[i64],
    level_mode: MpLevelMode,
    viewer: MarketplaceViewer,
    admin_open_all: bool,
    open_all_level_ids: Option<&[i64]>,
    priority_mode: MpPriorityMode,
) -> bool {
    let eff_viewer = MarketplaceViewer {
        is_admin: viewer.is_admin,
        level_id: viewer.level_id.or(if viewer.is_admin {
            Some(MP_SUPER_ADMIN_LEVEL_ID)
        } else {
            None
        }),
    };
    let is_unrestricted = is_mp_viewer_open_all(eff_viewer, admin_open_all, open_all_level_ids);

    // 不受限制查看等级在模型广场中拥有最高优先级：无论模型广场是否开启展示均可查看（模型禁用已在 SQL 层 is_active = 1 拦截）
    if matches!(priority_mode, MpPriorityMode::OpenAllFirst) && is_unrestricted {
        return true;
    }

    if !enabled && level_ids.is_empty() {
        return false;
    }
    if !enabled {
        return eff_viewer.level_id.is_some_and(|id| level_ids.contains(&id));
    }
    match level_mode {
        MpLevelMode::Exclude => eff_viewer.level_id.is_none_or(|id| !level_ids.contains(&id)),
        MpLevelMode::Include => {
            level_ids.is_empty()
                || eff_viewer.level_id.is_some_and(|id| level_ids.contains(&id))
        }
    }
}

/// 当前观察者是否可见该模型（结合全局「普通用户配置 / 管理员配置」禁用等级列表与单模型独立等级设置）：
/// - 单模型关闭展示（`!enabled`）：仅当单模型 `level_ids`（关闭 · 可查看等级）显式包含当前等级时可见，空 = 全部不可查看；
/// - 单模型开启展示（`enabled == true`）：
///   - `MpLevelMode::Include`（开启 · 可查看等级）：
///     - 若单模型显式勾选了 `level_ids`（`!level_ids.is_empty()`）：按单模型白名单精准判定（支持单模型单独向某个等级开放，即便该等级在全局配置中为禁止）；
///     - 若单模型未勾选任何等级（`level_ids.is_empty()`）：遵循全局配置，仅未在 `disabled_level_ids` 中禁止的等级可见；
///   - `MpLevelMode::Exclude`（开启 · 不可查看等级）：
///     - 需同时满足全局配置未禁止该等级且单模型未排除该等级。
#[allow(dead_code)]
pub fn mp_visible_to_with_disabled(
    enabled: bool,
    level_ids: &[i64],
    level_mode: MpLevelMode,
    viewer: MarketplaceViewer,
    disabled_level_ids: &[i64],
) -> bool {
    let eff_level_id = viewer.level_id.or(if viewer.is_admin {
        Some(MP_SUPER_ADMIN_LEVEL_ID)
    } else {
        None
    });
    if !enabled {
        return eff_level_id.is_some_and(|id| level_ids.contains(&id));
    }
    let globally_open = eff_level_id.is_none_or(|id| !disabled_level_ids.contains(&id));
    match level_mode {
        MpLevelMode::Exclude => {
            globally_open && eff_level_id.is_none_or(|id| !level_ids.contains(&id))
        }
        MpLevelMode::Include => {
            if level_ids.is_empty() {
                globally_open
            } else {
                eff_level_id.is_some_and(|id| level_ids.contains(&id))
            }
        }
    }
}

pub fn deserialize_i64_flexible<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(deserializer)?;
    json_to_i64(&v).ok_or_else(|| serde::de::Error::custom("invalid i64 integer"))
}

pub fn deserialize_opt_i64_flexible<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Value>::deserialize(deserializer)?;
    match opt {
        Some(v) => Ok(json_to_i64(&v)),
        None => Ok(None),
    }
}

pub fn deserialize_vec_i64_flexible<'de, D>(deserializer: D) -> Result<Vec<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<Value>::deserialize(deserializer)?;
    Ok(parse_level_id_list(v.as_ref()))
}

pub fn deserialize_opt_vec_i64_flexible<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<i64>>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<Value>::deserialize(deserializer)?;
    Ok(v.filter(|val| !val.is_null())
        .map(|val| parse_level_id_list(Some(&val))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_json_to_i64() {
        assert_eq!(json_to_i64(&json!(123456789012345_i64)), Some(123456789012345_i64));
        assert_eq!(json_to_i64(&json!("9876543210")), Some(9876543210_i64));
        assert_eq!(json_to_i64(&json!("invalid")), None);
        assert_eq!(json_to_i64(&json!(null)), None);
    }

    #[test]
    fn test_parse_mp_level_ids() {
        let conf = json!({
            "level_ids": [1, "2", 3000000000_i64]
        });
        assert_eq!(parse_mp_level_ids(&conf), vec![1, 2, 3000000000_i64]);
    }

    #[test]
    fn test_mp_visible_to() {
        let admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        let admin_g1 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };
        let guest = MarketplaceViewer::guest();
        let user_lv1 = MarketplaceViewer { is_admin: false, level_id: Some(1) };
        let user_lv2 = MarketplaceViewer { is_admin: false, level_id: Some(2) };

        // 开启展示，level_ids 为排除名单
        let level_ids = vec![2, encode_mp_admin_group_level_id(1)];
        assert!(mp_visible_to(true, &level_ids, admin, true));
        assert!(mp_visible_to(true, &level_ids, admin_g1, true));
        assert!(mp_visible_to(true, &level_ids, admin, false));
        assert!(!mp_visible_to(true, &level_ids, admin_g1, false));
        assert!(mp_visible_to(true, &level_ids, guest, true));
        assert!(mp_visible_to(true, &level_ids, user_lv1, true));
        assert!(!mp_visible_to(true, &level_ids, user_lv2, true));

        // 关闭展示，level_ids 为白名单
        assert!(mp_visible_to(false, &level_ids, admin, true));
        assert!(mp_visible_to(false, &level_ids, admin_g1, true));
        assert!(!mp_visible_to(false, &level_ids, admin, false));
        assert!(mp_visible_to(false, &level_ids, admin_g1, false));
        assert!(!mp_visible_to(false, &level_ids, guest, true));
        assert!(!mp_visible_to(false, &level_ids, user_lv1, true));
        assert!(mp_visible_to(false, &level_ids, user_lv2, true));

        // 开启展示 + Include（指定等级查看）：未选等级时默认所有等级可查看
        assert!(mp_visible_to_with_mode(true, &[], MpLevelMode::Include, guest, true));
        assert!(mp_visible_to_with_mode(true, &[], MpLevelMode::Include, user_lv1, true));
        assert!(mp_visible_to_with_mode(true, &[], MpLevelMode::Include, user_lv2, true));

        // 开启展示 + Include（指定等级查看）：勾选等级后仅所选等级可查看
        assert!(mp_visible_to_with_mode(true, &level_ids, MpLevelMode::Include, admin, true));
        assert!(!mp_visible_to_with_mode(true, &level_ids, MpLevelMode::Include, admin, false));
        assert!(mp_visible_to_with_mode(true, &level_ids, MpLevelMode::Include, admin_g1, false));
        assert!(!mp_visible_to_with_mode(true, &level_ids, MpLevelMode::Include, guest, true));
        assert!(!mp_visible_to_with_mode(true, &level_ids, MpLevelMode::Include, user_lv1, true));
        assert!(mp_visible_to_with_mode(true, &level_ids, MpLevelMode::Include, user_lv2, true));

        // 自定义全开放等级：仅超级管理员(-2)与普通用户等级1全开放，管理员组1(-1001)不在全开放列表中
        let open_all_levels = vec![MP_SUPER_ADMIN_LEVEL_ID, 1];
        // 开启展示 + Exclude（排除等级1、等级2、管理员组1）
        let restricted_ids = vec![1, 2, encode_mp_admin_group_level_id(1)];
        assert!(mp_visible_to_with_open_all(
            true,
            &restricted_ids,
            MpLevelMode::Exclude,
            admin,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            true,
            &restricted_ids,
            MpLevelMode::Exclude,
            admin_g1,
            true,
            Some(&open_all_levels)
        ));
        assert!(mp_visible_to_with_open_all(
            true,
            &restricted_ids,
            MpLevelMode::Exclude,
            user_lv1,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            true,
            &restricted_ids,
            MpLevelMode::Exclude,
            user_lv2,
            true,
            Some(&open_all_levels)
        ));
        // 关闭展示，仅等级2在白名单中：全开放的超级管理员与普通用户等级1仍可见，未全开放的管理员组1不可见
        let allow_only_lv2 = vec![2];
        assert!(mp_visible_to_with_open_all(
            false,
            &allow_only_lv2,
            MpLevelMode::Exclude,
            admin,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            false,
            &allow_only_lv2,
            MpLevelMode::Exclude,
            admin_g1,
            true,
            Some(&open_all_levels)
        ));
        assert!(mp_visible_to_with_open_all(
            false,
            &allow_only_lv2,
            MpLevelMode::Exclude,
            user_lv1,
            true,
            Some(&open_all_levels)
        ));
        assert!(mp_visible_to_with_open_all(
            false,
            &allow_only_lv2,
            MpLevelMode::Exclude,
            user_lv2,
            true,
            Some(&open_all_levels)
        ));

        // 开启展示 + Include（仅勾选已处于全开放列表中的等级1）：仅全开放等级（admin、user_lv1）可见，其余等级绝不可被误判为全员可见
        let include_only_open_all_lv1 = vec![1];
        assert!(mp_visible_to_with_open_all(
            true,
            &include_only_open_all_lv1,
            MpLevelMode::Include,
            admin,
            true,
            Some(&open_all_levels)
        ));
        assert!(mp_visible_to_with_open_all(
            true,
            &include_only_open_all_lv1,
            MpLevelMode::Include,
            user_lv1,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            true,
            &include_only_open_all_lv1,
            MpLevelMode::Include,
            user_lv2,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            true,
            &include_only_open_all_lv1,
            MpLevelMode::Include,
            guest,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            true,
            &include_only_open_all_lv1,
            MpLevelMode::Include,
            admin_g1,
            true,
            Some(&open_all_levels)
        ));

        // 关闭展示，仅勾选超级管理员(-2)：不受限制查看等级（admin、user_lv1）最高优先级始终可见，即使完全关闭（空列表）对不受限制查看等级依然可见，其余非不受限制等级不可见
        let allow_only_super_admin = vec![MP_SUPER_ADMIN_LEVEL_ID];
        assert!(mp_visible_to_with_open_all(
            false,
            &allow_only_super_admin,
            MpLevelMode::Exclude,
            admin,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            false,
            &allow_only_super_admin,
            MpLevelMode::Exclude,
            user_lv2,
            true,
            Some(&open_all_levels)
        ));
        assert!(mp_visible_to_with_open_all(
            false,
            &[],
            MpLevelMode::Exclude,
            admin,
            true,
            Some(&open_all_levels)
        ));
        assert!(!mp_visible_to_with_open_all(
            false,
            &[],
            MpLevelMode::Exclude,
            user_lv2,
            true,
            Some(&open_all_levels)
        ));
    }

    #[test]
    fn test_guest_level_is_selectable() {
        let guest = MarketplaceViewer::guest();
        let user_lv1 = MarketplaceViewer { is_admin: false, level_id: Some(1) };
        let logged_in_without_level = MarketplaceViewer { is_admin: false, level_id: None };
        assert_eq!(guest.level_id, Some(MP_GUEST_LEVEL_ID));

        let blocked = vec![MP_GUEST_LEVEL_ID];
        // 开启展示：游客在排除名单中不可见；已登录用户不受该虚拟等级影响
        assert!(!mp_visible_to(true, &blocked, guest, true));
        assert!(mp_visible_to(true, &blocked, user_lv1, true));
        assert!(mp_visible_to(true, &blocked, logged_in_without_level, true));
        // 关闭展示：游客在白名单中可见
        assert!(mp_visible_to(false, &blocked, guest, true));
        assert!(!mp_visible_to(false, &blocked, user_lv1, true));
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct DummyConfig {
        #[serde(deserialize_with = "deserialize_i64_flexible")]
        id: i64,
        #[serde(default, deserialize_with = "deserialize_opt_i64_flexible")]
        sort_order: Option<i64>,
        #[serde(default, deserialize_with = "deserialize_vec_i64_flexible")]
        level_ids: Vec<i64>,
        #[serde(default, deserialize_with = "deserialize_opt_vec_i64_flexible")]
        opt_level_ids: Option<Vec<i64>>,
    }

    #[test]
    fn test_flexible_deserializers() {
        let json_data = json!({
            "id": "123456789012345",
            "sort_order": "99",
            "level_ids": ["1", 2, "3000000000"],
            "opt_level_ids": ["-1", 5]
        });
        let parsed: DummyConfig = serde_json::from_value(json_data).unwrap();
        assert_eq!(
            parsed,
            DummyConfig {
                id: 123456789012345_i64,
                sort_order: Some(99),
                level_ids: vec![1, 2, 3000000000_i64],
                opt_level_ids: Some(vec![-1, 5]),
            }
        );

        let json_numeric = json!({
            "id": 8888,
        });
        let parsed_numeric: DummyConfig = serde_json::from_value(json_numeric).unwrap();
        assert_eq!(
            parsed_numeric,
            DummyConfig {
                id: 8888,
                sort_order: None,
                level_ids: vec![],
                opt_level_ids: None,
            }
        );
    }

    #[test]
    fn test_mp_disabled_level_ids_and_visible_to_with_disabled() {
        let mut cfgs = std::collections::HashMap::new();
        // 默认未配置时：游客(-1)为禁止开放，其余等级全部开放
        assert_eq!(mp_disabled_level_ids(&cfgs), vec![MP_GUEST_LEVEL_ID]);
        cfgs.insert("mp_allow_guest".to_string(), "true".to_string());
        assert!(mp_disabled_level_ids(&cfgs).is_empty());

        cfgs.insert(
            "mp_disabled_level_ids".to_string(),
            "[-1, 2, -1001]".to_string(),
        );
        let disabled = mp_disabled_level_ids(&cfgs);
        assert_eq!(disabled, vec![-1, 2, -1001]);

        let guest = MarketplaceViewer::guest();
        let user_lv1 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(1),
        };
        let user_lv2 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(2),
        };
        let super_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        let admin_g1 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };

        // 1. 开启展示 + 默认无单模型限制：全局开放的等级可见，全局禁止的等级(guest, user_lv2, admin_g1)不可见
        assert!(!mp_visible_to_with_disabled(
            true,
            &[],
            MpLevelMode::Exclude,
            guest,
            &disabled
        ));
        assert!(mp_visible_to_with_disabled(
            true,
            &[],
            MpLevelMode::Exclude,
            user_lv1,
            &disabled
        ));
        assert!(!mp_visible_to_with_disabled(
            true,
            &[],
            MpLevelMode::Exclude,
            user_lv2,
            &disabled
        ));
        assert!(mp_visible_to_with_disabled(
            true,
            &[],
            MpLevelMode::Exclude,
            super_admin,
            &disabled
        ));
        assert!(!mp_visible_to_with_disabled(
            true,
            &[],
            MpLevelMode::Exclude,
            admin_g1,
            &disabled
        ));

        // 2. 开启展示 + 单模型 Exclude 排除 user_lv1 与 super_admin：两者均被单模型排除
        let single_excluded = vec![1, MP_SUPER_ADMIN_LEVEL_ID];
        assert!(!mp_visible_to_with_disabled(
            true,
            &single_excluded,
            MpLevelMode::Exclude,
            user_lv1,
            &disabled
        ));
        assert!(!mp_visible_to_with_disabled(
            true,
            &single_excluded,
            MpLevelMode::Exclude,
            super_admin,
            &disabled
        ));

        // 3. 开启展示 + 单模型 Include 指定 [2]（即使等级2在全局配置中为禁止，单模型仍可单独对其开放）
        let single_included = vec![2];
        assert!(mp_visible_to_with_disabled(
            true,
            &single_included,
            MpLevelMode::Include,
            user_lv2,
            &disabled
        ));
        assert!(!mp_visible_to_with_disabled(
            true,
            &single_included,
            MpLevelMode::Include,
            user_lv1,
            &disabled
        ));
        assert!(!mp_visible_to_with_disabled(
            true,
            &single_included,
            MpLevelMode::Include,
            super_admin,
            &disabled
        ));
    }

    #[test]
    fn test_mp_module_access_allowed_separates_guest_user_and_admin_levels() {
        let guest = MarketplaceViewer::guest();
        let user_lv1 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(1),
        };
        let user_lv2 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(2),
        };
        let super_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        let admin_g1 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };
        let admin_g2 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(2)),
        };

        // 1. 游客模块访问权限仅由 allow_guest 决定，不受普通用户等级与管理员等级影响
        assert!(!mp_module_access_allowed(guest, None, false, "all", "all"));
        assert!(mp_module_access_allowed(guest, None, true, "none", "none"));

        // 2. 普通用户模块访问权限由 allowed_user_levels 控制（支持 all / none / 等级ID / group_key）
        assert!(mp_module_access_allowed(
            user_lv1,
            Some("default"),
            false,
            "all",
            "none"
        ));
        assert!(!mp_module_access_allowed(
            user_lv1,
            Some("default"),
            true,
            "none",
            "all"
        ));
        assert!(mp_module_access_allowed(
            user_lv1,
            Some("default"),
            false,
            "1",
            "all"
        ));
        assert!(mp_module_access_allowed(
            user_lv1,
            Some("default"),
            false,
            "default,vip",
            "all"
        ));
        assert!(!mp_module_access_allowed(
            user_lv2,
            Some("vip"),
            false,
            "1",
            "all"
        ));

        // 3. 管理员模块访问权限由 allowed_admin_levels 控制（支持 all / none / -2 超级管理员 / 管理员分组 ID 或编码值）
        assert!(mp_module_access_allowed(
            super_admin,
            None,
            false,
            "none",
            "all"
        ));
        assert!(mp_module_access_allowed(
            admin_g1,
            None,
            false,
            "none",
            "all"
        ));
        assert!(!mp_module_access_allowed(
            super_admin,
            None,
            true,
            "all",
            "none"
        ));
        assert!(!mp_module_access_allowed(
            admin_g1,
            None,
            true,
            "all",
            "none"
        ));
        assert!(mp_module_access_allowed(
            super_admin,
            None,
            false,
            "none",
            "-2,1"
        ));
        assert!(mp_module_access_allowed(
            admin_g1,
            None,
            false,
            "none",
            "-2,1"
        ));
        assert!(mp_module_access_allowed(
            admin_g1,
            None,
            false,
            "none",
            "-1001"
        ));
        assert!(!mp_module_access_allowed(
            admin_g2,
            None,
            false,
            "all",
            "-2,1"
        ));
    }

    #[test]
    fn test_mp_visible_to_with_priority_both_modes() {
        let user_lv1 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(1),
        };
        let user_lv2 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(2),
        };
        let super_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        let admin_g1 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };

        // 不受限制等级列表：超级管理员(-2) 与 普通用户等级1(1)
        let open_all_levels = vec![MP_SUPER_ADMIN_LEVEL_ID, 1];

        // 1. 单模型单独设置 Exclude（不可查看等级）：排除普通用户等级1(1)与超级管理员(-2)
        let excluded = vec![1, MP_SUPER_ADMIN_LEVEL_ID];
        // (a) 优先级 = 不受限制高于单独设置 (OpenAllFirst)：等级1与超管仍在不受限制列表中，因此可见
        assert!(mp_visible_to_with_priority(
            true,
            &excluded,
            MpLevelMode::Exclude,
            user_lv1,
            true,
            Some(&open_all_levels),
            MpPriorityMode::OpenAllFirst
        ));
        assert!(mp_visible_to_with_priority(
            true,
            &excluded,
            MpLevelMode::Exclude,
            super_admin,
            true,
            Some(&open_all_levels),
            MpPriorityMode::OpenAllFirst
        ));
        // (b) 优先级 = 单独设置高于不受限制 (ModelFirst)：单模型明确排除了等级1与超管，单独设置优先生效，因此不可见！未被排除的等级2与管理员组1可见
        assert!(!mp_visible_to_with_priority(
            true,
            &excluded,
            MpLevelMode::Exclude,
            user_lv1,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));
        assert!(!mp_visible_to_with_priority(
            true,
            &excluded,
            MpLevelMode::Exclude,
            super_admin,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));
        assert!(mp_visible_to_with_priority(
            true,
            &excluded,
            MpLevelMode::Exclude,
            user_lv2,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));
        assert!(mp_visible_to_with_priority(
            true,
            &excluded,
            MpLevelMode::Exclude,
            admin_g1,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));

        // 2. 单模型单独设置 Include（可查看等级）：仅指定普通用户等级2(2)与管理员组1(-1001)可查看
        let included = vec![2, encode_mp_admin_group_level_id(1)];
        // (a) 优先级 = 不受限制高于单独设置 (OpenAllFirst)：等级1与超管因不受限制可见，等级2与管理员组1因白名单可见
        for v in [user_lv1, user_lv2, super_admin, admin_g1] {
            assert!(mp_visible_to_with_priority(
                true,
                &included,
                MpLevelMode::Include,
                v,
                true,
                Some(&open_all_levels),
                MpPriorityMode::OpenAllFirst
            ));
        }
        // (b) 优先级 = 单独设置高于不受限制 (ModelFirst)：仅单模型勾选的等级2与管理员组1可见；不受限制的等级1与超管未被该模型勾选，故不可见！
        assert!(!mp_visible_to_with_priority(
            true,
            &included,
            MpLevelMode::Include,
            user_lv1,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));
        assert!(!mp_visible_to_with_priority(
            true,
            &included,
            MpLevelMode::Include,
            super_admin,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));
        assert!(mp_visible_to_with_priority(
            true,
            &included,
            MpLevelMode::Include,
            user_lv2,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));
        assert!(mp_visible_to_with_priority(
            true,
            &included,
            MpLevelMode::Include,
            admin_g1,
            true,
            Some(&open_all_levels),
            MpPriorityMode::ModelFirst
        ));
    }

    #[test]
    fn test_mp_admin_level_switch_allowed() {
        let guest = MarketplaceViewer::guest();
        let user_lv1 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(1),
        };
        let super_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        let admin_g1 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };
        let admin_g2 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(2)),
        };

        // 默认 "all" / 空串：仅管理员（含所有管理员组）开放，普通用户和游客均不可用
        for rule in ["all", "", " ALL "] {
            assert!(!mp_admin_level_switch_allowed(guest, rule));
            assert!(!mp_admin_level_switch_allowed(user_lv1, rule));
            assert!(mp_admin_level_switch_allowed(super_admin, rule));
            assert!(mp_admin_level_switch_allowed(admin_g1, rule));
            assert!(mp_admin_level_switch_allowed(admin_g2, rule));
        }

        // "none"：所有身份均关闭
        for v in [guest, user_lv1, super_admin, admin_g1, admin_g2] {
            assert!(!mp_admin_level_switch_allowed(v, "none"));
        }

        // 指定管理员组：支持 -2、原始正整数 ID 与编码值
        assert!(mp_admin_level_switch_allowed(super_admin, "-2,1"));
        assert!(mp_admin_level_switch_allowed(admin_g1, "-2,1"));
        assert!(!mp_admin_level_switch_allowed(admin_g2, "-2,1"));
        assert!(mp_admin_level_switch_allowed(admin_g2, "-1002"));
        assert!(!mp_admin_level_switch_allowed(user_lv1, "1"));
    }

    #[test]
    fn test_mp_level_switch_allowed_for_admin_and_user_levels() {
        let guest = MarketplaceViewer::guest();
        let user_lv1 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(1),
        };
        let user_lv2 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(2),
        };
        let super_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        let admin_g1 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };

        // 1. 默认配置：总开关开启、管理员全开、普通用户关闭
        let cfgs = std::collections::HashMap::new();
        let default_policy = MpLevelSwitchPolicy::from_configs(&cfgs);
        assert!(default_policy.enabled);
        assert!(default_policy.allows(super_admin, None));
        assert!(default_policy.allows(admin_g1, None));
        assert!(!default_policy.allows(user_lv1, Some("default")));
        assert!(!default_policy.allows(guest, None));

        // 2. 总开关关闭：管理员与普通用户一律禁止
        assert!(!mp_level_switch_allowed(
            super_admin,
            None,
            false,
            "all",
            "all"
        ));
        assert!(!mp_level_switch_allowed(
            user_lv1,
            Some("default"),
            false,
            "all",
            "all"
        ));

        // 3. 指定普通用户等级（支持 ID 与 group_key），未授权普通用户与游客仍禁止
        assert!(mp_level_switch_allowed(
            user_lv2,
            Some("vip"),
            true,
            "all",
            "2"
        ));
        assert!(mp_level_switch_allowed(
            user_lv2,
            Some("vip"),
            true,
            "none",
            "vip,partner"
        ));
        assert!(!mp_level_switch_allowed(
            user_lv1,
            Some("default"),
            true,
            "all",
            "2"
        ));
        assert!(!mp_level_switch_allowed(guest, None, true, "all", "all"));
        assert!(!mp_level_switch_allowed(
            super_admin,
            None,
            true,
            "none",
            "all"
        ));

        // 4. 普通用户全开放（"all"）时：登录普通用户可用，游客仍禁止；空串等同关闭
        assert!(mp_level_switch_allowed(
            user_lv1,
            Some("default"),
            true,
            "none",
            "all"
        ));
        assert!(!mp_level_switch_allowed(
            user_lv1,
            Some("default"),
            true,
            "all",
            ""
        ));
    }
}
