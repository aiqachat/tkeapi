/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type { Announcement, User } from '../types';
import useAuthStore from '../store/auth';
import { primeActivePluginsCache } from './activePlugins';
import { coalesceAsync } from './coalesceAsync';
import { isAwaitingFreshSetup } from './freshSetup';
import request, { adminRequest } from './request';

type ConsoleBootstrap = {
  user: User;
  announcements: Announcement[];
  active_plugins: any[];
};

const CACHE_KEY = 'console:bootstrap';
const PROFILE_CACHE_KEY = 'auth:user-profile';
const RECENT_MS = 8_000;

function currentAuthToken(): string {
  return sessionStorage.getItem('token') || localStorage.getItem('token') || '';
}

function bootstrapCacheKey(isAdmin: boolean): string {
  return `${CACHE_KEY}:${isAdmin ? 'admin' : 'user'}:${currentAuthToken()}`;
}

function profileCacheKey(token: string): string {
  return `${PROFILE_CACHE_KEY}:${token}`;
}

function applySyncedUser(latest: User | null | undefined, expectedToken: string): User | null {
  if (!latest?.id) return null;
  // 防止请求在途期间已退出或切换登录态（如代理登录），避免把旧身份写回
  if (currentAuthToken() !== expectedToken) return null;
  const store = useAuthStore.getState();
  if (store.user !== latest) {
    store.setUser(latest, Boolean(sessionStorage.getItem('token')));
  }
  return latest;
}

export function fetchConsoleBootstrap(isAdmin = false): Promise<ConsoleBootstrap> {
  const client = isAdmin ? adminRequest : request;
  const token = currentAuthToken();
  const promise = coalesceAsync(
    bootstrapCacheKey(isAdmin),
    async () => {
      const data = (await client.get('/console/bootstrap')) as ConsoleBootstrap;
      if (Array.isArray(data?.active_plugins)) {
        primeActivePluginsCache({ active_plugins: data.active_plugins });
      }
      return data;
    },
    { recentMs: RECENT_MS },
  );
  // 控制台已发起 bootstrap 时，同步复用其返回的 user 占位 profile 缓存，避免 App 根部重复请求 /user/profile
  if (token) {
    void coalesceAsync(
      profileCacheKey(token),
      () => promise.then((data) => applySyncedUser(data?.user, token)),
      { recentMs: RECENT_MS },
    ).catch(() => null);
  }
  return promise;
}

/**
 * 同步当前登录用户最新资料（含后台变更后的用户等级及等级权益字段）并刷新本地登录态。
 * 与 /console/bootstrap 共用短时合并缓存，单次页面刷新全站最多触发一次网络请求。
 */
export function syncAuthUserProfile(): Promise<User | null> {
  const token = currentAuthToken();
  if (!token) return Promise.resolve(null);
  return coalesceAsync(
    profileCacheKey(token),
    async () => {
      try {
        const latest = (await request.get('/user/profile', {
          skipErrorHandler: true,
        } as Record<string, unknown>)) as unknown as User | null;
        return applySyncedUser(latest, token);
      } catch (err: any) {
        // /user/profile 为纯只读鉴权接口，返回 401 即代表当前 JWT 已失效（如改密、禁用或后台安全地址已变更）
        if (err?.response?.status === 401 && currentAuthToken() === token && !isAwaitingFreshSetup()) {
          const wasAdmin = !sessionStorage.getItem('token') && useAuthStore.getState().user?.role === 'admin';
          useAuthStore.getState().logout();
          if (wasAdmin) {
            window.location.replace('/');
          }
          return null;
        }
        throw err;
      }
    },
    { recentMs: RECENT_MS },
  );
}
