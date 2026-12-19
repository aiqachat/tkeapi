/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { create } from 'zustand';
import type { User } from '../types';
import { consumeSessionAuthHandoff } from '../utils/authTabHandoff';
import { invalidateAdminPluginsCache } from '../utils/adminPlugins';
import { clearAdminPathCache } from '../utils/adminApiBase';

// 新标签打开工作流前会写入短时 handoff；须在读取 token 之前消费
consumeSessionAuthHandoff();

interface AuthState {
  user: User | null;
  token: string | null;
  isLoggedIn: boolean;
  setUser: (user: User | null, useSession?: boolean) => void;
  setToken: (token: string | null, useSession?: boolean) => void;
  logout: () => void;
}

const useAuthStore = create<AuthState>((set) => ({
  user: JSON.parse(sessionStorage.getItem('user') || localStorage.getItem('user') || 'null'),
  token: sessionStorage.getItem('token') || localStorage.getItem('token'),
  isLoggedIn: !!(sessionStorage.getItem('token') || localStorage.getItem('token')),
  setUser: (user, useSession = false) => {
    if (user) {
      if (useSession) {
        sessionStorage.setItem('user', JSON.stringify(user));
      } else {
        localStorage.setItem('user', JSON.stringify(user));
        sessionStorage.removeItem('user');
      }
    } else {
      localStorage.removeItem('user');
      sessionStorage.removeItem('user');
    }
    set({ user });
  },
  setToken: (token, useSession = false) => {
    if (token) {
      if (useSession) {
        sessionStorage.setItem('token', token);
      } else {
        localStorage.setItem('token', token);
        sessionStorage.removeItem('token');
      }
    } else {
      localStorage.removeItem('token');
      sessionStorage.removeItem('token');
      clearAdminPathCache();
    }
    set({ token, isLoggedIn: !!token });
    invalidateAdminPluginsCache();
  },
  logout: () => {
    invalidateAdminPluginsCache();
    if (sessionStorage.getItem('token')) {
      // 代理登录状态下，退出只清除 session，保留 admin 的 local 状态
      sessionStorage.removeItem('token');
      sessionStorage.removeItem('user');
      const fallbackToken = localStorage.getItem('token');
      const fallbackUser = JSON.parse(localStorage.getItem('user') || 'null');
      set({ user: fallbackUser, token: fallbackToken, isLoggedIn: !!fallbackToken });
    } else {
      // 正常退出登录：一并清理缓存的后台安全路径与管理端随机 API 前缀，杜绝旧安全地址残留
      localStorage.removeItem('token');
      localStorage.removeItem('user');
      sessionStorage.removeItem('token');
      sessionStorage.removeItem('user');
      clearAdminPathCache();
      set({ user: null, token: null, isLoggedIn: false });
    }
  },
}));

export function currentTabAuthToken(): string | null {
  const token = sessionStorage.getItem('token') || localStorage.getItem('token');
  return token && token === useAuthStore.getState().token ? token : null;
}

export default useAuthStore;
