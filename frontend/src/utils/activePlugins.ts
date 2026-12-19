/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/**
 * 活跃插件列表：全站共用一次请求合并，避免刷新时 PluginRoute / Layout / 页面多处重复打 /plugins/active
 */
import request from './request';
import type { AllSettings } from '../types';
import { coalesceAsync, invalidateCoalesce, peekCoalesce, primeCoalesce } from './coalesceAsync';

export type ActivePluginsResponse = {
  active_plugins?: any[];
  [key: string]: unknown;
};

const CACHE_KEY = 'plugins:active';
/** 同页多次挂载 / user 变更触发的重复拉取共用缓存 */
const RECENT_MS = 8_000;

export function fetchActivePlugins(): Promise<ActivePluginsResponse> {
  return coalesceAsync(
    CACHE_KEY,
    () =>
      request.get('/plugins/active', {
        skipErrorHandler: true,
      } as any) as Promise<ActivePluginsResponse>,
    { recentMs: RECENT_MS },
  );
}

/** 后台启用/停用插件后调用，使下次拉取走网络 */
export function invalidateActivePluginsCache(): void {
  invalidateCoalesce(CACHE_KEY);
}

/** 控制台 bootstrap 已带回插件列表时预热，避免 PluginRoute 再打一次 */
export function primeActivePluginsCache(response: ActivePluginsResponse): void {
  primeCoalesce(CACHE_KEY, response);
}

/** 登录落地已经拉过活跃插件时，侧栏首屏直接用这份列表，避免先画一版再换 */
export function peekActivePlugins(): any[] | null {
  const cached = peekCoalesce<ActivePluginsResponse>(CACHE_KEY);
  if (!cached || !Array.isArray(cached.active_plugins)) return null;
  return cached.active_plugins;
}

/**
 * 判定某个活跃插件模块对当前用户（或未登录游客）是否开放访问（插件模块访问权限）：
 * - `model_marketplace` 独立支持三类身份的模块访问控制：
 *   1. 未登录游客：读取 `plugin.mp_allow_guest`
 *   2. 管理员用户（`user.role === 'admin'`）：读取 `plugin.mp_allowed_admin_levels`（默认 `'all'`；`'none'` 为全禁；或逗号分隔的 `'-2'` 超级管理员与 `admin_groups.id`）
 *   3. 普通用户：读取 `plugin.allowed_levels`（默认 `'all'`；`'none'` 为全禁；或逗号分隔的 `user_levels.id` / `group_key`）
 * - 其余插件保持原有规则。
 */
export function isPluginAccessibleForUser(
  plugin: any,
  user: any,
  options?: { allowGuest?: boolean; isAdminConsole?: boolean; settings?: AllSettings | null },
): boolean {
  if (!plugin) return false;
  if ((plugin.name === 'playground' || plugin.name === 'playground_2026') && !options?.settings) return false;
  // 商户开关只控制用户端入口；开启后仍继续检查原有插件和等级权限。
  if (!options?.isAdminConsole && (options?.settings?.merchant || options?.settings?.merchant_domain)) {
    if (plugin.name === 'playground' && options.settings.merchant?.playground_enabled !== true) return false;
    if (plugin.name === 'playground_2026' && options.settings.merchant?.playground_2026_enabled !== true) return false;
  }
  if (plugin.name === 'model_marketplace') {
    if (!user) return !!plugin.mp_allow_guest;
    if (user.role === 'admin') {
      const raw = String(plugin.mp_allowed_admin_levels ?? 'all').trim();
      if (!raw || raw.toLowerCase() === 'all') return true;
      if (raw.toLowerCase() === 'none') return false;
      const tokens = raw.split(',').map((s) => s.trim()).filter(Boolean);
      const adminGroupId = Number(user.admin_group_id);
      if (Number.isFinite(adminGroupId) && adminGroupId > 0) {
        return tokens.includes(String(adminGroupId)) || tokens.includes(String(-1000 - adminGroupId));
      }
      return tokens.includes('-2');
    }
    const raw = String(plugin.allowed_levels ?? 'all').trim();
    if (!raw || raw.toLowerCase() === 'all') return true;
    if (raw.toLowerCase() === 'none') return false;
    const tokens = raw.split(',').map((s) => s.trim()).filter(Boolean);
    const userGroup = user.user_group ? String(user.user_group) : '';
    const levelId = user.level_id != null ? String(user.level_id) : '';
    return (userGroup !== '' && tokens.includes(userGroup)) || (levelId !== '' && tokens.includes(levelId));
  }

  if (!user) {
    if (options?.allowGuest) {
      return (
        !!plugin.mp_allow_guest ||
        ['site_portal_pro', 'site_portal', 'docs_api'].includes(plugin.name)
      );
    }
    return !!plugin.mp_allow_guest;
  }

  if (plugin.name === 'marketing_membership' && user.role === 'admin') return true;
  if (options?.isAdminConsole) return true;
  const raw = String(plugin.allowed_levels ?? 'all').trim();
  if (!raw || raw.toLowerCase() === 'all') return true;
  if (user.role === 'admin') return true;
  if (raw.toLowerCase() === 'none') return false;
  const allowed = raw.split(',').map((s) => s.trim()).filter(Boolean);
  const userGroup = user.user_group ? String(user.user_group) : '';
  const levelId = user.level_id != null ? String(user.level_id) : '';
  return (userGroup !== '' && allowed.includes(userGroup)) || (levelId !== '' && allowed.includes(levelId));
}
