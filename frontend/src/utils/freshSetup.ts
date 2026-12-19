/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import axios from 'axios';
import useAuthStore from '../store/auth';
import { clearAdminPathCache, setAdminApiBase } from './adminApiBase';

const AWAITING_SETUP_KEY = 'tokensbyte_awaiting_setup';
export const DEFAULT_ADMIN_PATH = 'admin1688';

export interface AdminInitStatus {
  initialized: boolean;
  adminPath?: string;
}

export function isAwaitingFreshSetup(): boolean {
  return sessionStorage.getItem(AWAITING_SETUP_KEY) === '1';
}

export function clearAwaitingFreshSetup(): void {
  sessionStorage.removeItem(AWAITING_SETUP_KEY);
}

/** 带超时，避免后端退出后 Vite 代理把探测请求挂死 */
export async function fetchAdminInitStatus(timeoutMs = 4000): Promise<AdminInitStatus> {
  const response = await axios.get<{
    initialized?: boolean;
    admin_api_prefix?: string;
    admin_path?: string;
  }>('/api/v1/auth/init-status', {
    timeout: timeoutMs,
  });
  const value = response.data?.initialized;
  if (typeof value !== 'boolean') {
    throw new Error('invalid init-status');
  }
  if (!value) {
    if (typeof response.data?.admin_api_prefix === 'string' && response.data.admin_api_prefix.trim()) {
      // 初始化阶段仅写入内存，避免尚未初始化前留下长期 localStorage 前缀缓存
      setAdminApiBase(response.data.admin_api_prefix, false);
    }
    const adminPath =
      typeof response.data?.admin_path === 'string'
        ? response.data.admin_path.trim().replace(/^\/+|\/+$/g, '')
        : '';
    if (adminPath) {
      return { initialized: false, adminPath };
    }
  }
  return { initialized: value };
}

/** 清空登录态并整页进入管理员初始化（重启后由 AdminSetupGate 自动拉取 6 位随机后台地址并跳转） */
export function enterFreshSetup(): void {
  const { setToken, setUser } = useAuthStore.getState();
  setToken(null);
  setUser(null);
  clearAdminPathCache();
  sessionStorage.setItem(AWAITING_SETUP_KEY, '1');
  window.location.replace('/');
}
