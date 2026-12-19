/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import dayjs from 'dayjs';
import useAuthStore from '../../store/auth';
import request, { adminRequest } from '../../utils/request';
import { resolveSiteTimedisplay, resolveTimedisplay } from '../../utils/timedisplay';
import type { ModelTrend30dResponse } from '../../types';

const TREND_TTL_MS = 180_000;
const SHARED_MODEL_LIMIT = 64;

interface TrendCacheEntry {
  data: ModelTrend30dResponse;
  timestamp: number;
}

const trendCache = new Map<string, TrendCacheEntry>();
const inflightRequests = new Map<string, Promise<ModelTrend30dResponse>>();

function buildScopePrefix(userScope: boolean): string {
  const user = useAuthStore.getState().user;
  const userId = user?.id ?? 'anon';
  const role = user?.role ?? '';
  const teamId = Number(user?.current_team_id || 0);
  const isAdminGlobal = role === 'admin' && !userScope;
  const tz = isAdminGlobal ? resolveSiteTimedisplay() : resolveTimedisplay();
  const today = dayjs().tz(tz).format('YYYY-MM-DD');
  return `${userId}:${role}:${isAdminGlobal ? 'admin' : `user:${teamId}`}:${tz}:${today}`;
}

function getFreshEntry(key: string): ModelTrend30dResponse | null {
  const entry = trendCache.get(key);
  if (!entry) return null;
  if (Date.now() - entry.timestamp >= TREND_TTL_MS) return null;
  return entry.data;
}

/**
 * 同步读取客户端未过期的模型趋势缓存，使「系统概览」与「30 天模型分布」互相切换时 0 请求秒开。
 * 7 天窗口可安全复用已缓存的 30 天或 90 天超集 daily_data。
 */
export function peekModelTrend(
  days: 7 | 30 | 90,
  userScope = false,
): ModelTrend30dResponse | null {
  const prefix = buildScopePrefix(userScope);
  const exact = getFreshEntry(`${prefix}:${days}`);
  if (exact) return exact;
  if (days === 7) {
    return getFreshEntry(`${prefix}:30`) ?? getFreshEntry(`${prefix}:90`);
  }
  return null;
}

/**
 * 共享拉取模型趋势数据（含并发请求去重与 180s 内存缓存），消除概览页与分布页重复请求。
 */
export function fetchModelTrend(
  days: 7 | 30 | 90,
  userScope = false,
  force = false,
): Promise<ModelTrend30dResponse> {
  const prefix = buildScopePrefix(userScope);
  const exactKey = `${prefix}:${days}`;

  if (force) {
    trendCache.delete(`${prefix}:7`);
    trendCache.delete(`${prefix}:30`);
    trendCache.delete(`${prefix}:90`);
  } else {
    const cached = peekModelTrend(days, userScope);
    if (cached) return Promise.resolve(cached);

    if (days === 7) {
      const pendingSuperset =
        inflightRequests.get(`${prefix}:30`) ?? inflightRequests.get(`${prefix}:90`);
      if (pendingSuperset) return pendingSuperset;
    }

    const pending = inflightRequests.get(exactKey);
    if (pending) return pending;
  }

  const isAdminGlobal = useAuthStore.getState().user?.role === 'admin' && !userScope;
  const client = isAdminGlobal ? adminRequest : request;
  const req = (
    client.get<ModelTrend30dResponse>('/dashboard/models_30d', {
      params: {
        days,
        limit: SHARED_MODEL_LIMIT,
        include_other: true,
        ...(force ? { refresh: true } : {}),
        ...(userScope ? { scope: 'user' } : {}),
      },
    }) as unknown as Promise<ModelTrend30dResponse>
  )
    .then((res) => {
      trendCache.set(exactKey, { data: res, timestamp: Date.now() });
      return res;
    })
    .finally(() => {
      inflightRequests.delete(exactKey);
    });

  inflightRequests.set(exactKey, req);
  return req;
}
