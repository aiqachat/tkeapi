/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

const ADMIN_API_BASE_STORAGE_KEY = 'tokensbyte_admin_api_base';
const ADMIN_PATH_STORAGE_KEY = 'tokensbyte_admin_path';
const ADMIN_SESSION_REVOKED_KEY = 'tokensbyte_admin_session_revoked';
const ADMIN_PATH_CHANGED_NOTICE_KEY = 'tokensbyte_admin_path_changed_notice';
const ADMIN_API_BASE_REGEX = /^\/api\/_[a-z0-9_-]{5,31}\/v1$/;

let _cachedAdminApiBase = '';
let _cachedAdminPath = '';
let _resolver: ((force?: boolean) => Promise<string>) | null = null;

function normalizeAdminApiBase(raw?: string | null): string {
  const trimmed = (raw || '').trim().replace(/\/+$/, '');
  return trimmed && ADMIN_API_BASE_REGEX.test(trimmed) ? trimmed : '';
}

function normalizeAdminPath(raw?: string | null): string {
  return (raw || '').trim().replace(/^\/+|\/+$/g, '');
}

export function getAdminApiBase(): string {
  const envOverride = normalizeAdminApiBase(import.meta.env.VITE_ADMIN_API_BASE);
  if (envOverride) return envOverride;
  if (_cachedAdminApiBase) return _cachedAdminApiBase;
  try {
    const fromStorage = normalizeAdminApiBase(localStorage.getItem(ADMIN_API_BASE_STORAGE_KEY));
    if (fromStorage) {
      _cachedAdminApiBase = fromStorage;
      return fromStorage;
    }
  } catch { /* ignore storage unavailable */ }
  return '';
}

export function setAdminApiBase(raw?: string | null, persist = true): string {
  const normalized = normalizeAdminApiBase(raw);
  if (!normalized) return '';
  _cachedAdminApiBase = normalized;
  try {
    if (persist) {
      localStorage.setItem(ADMIN_API_BASE_STORAGE_KEY, normalized);
    } else {
      localStorage.removeItem(ADMIN_API_BASE_STORAGE_KEY);
    }
  } catch { /* ignore storage quota / privacy mode */ }
  return normalized;
}

export function clearAdminApiBase(): void {
  _cachedAdminApiBase = '';
  try {
    localStorage.removeItem(ADMIN_API_BASE_STORAGE_KEY);
  } catch { /* ignore storage unavailable */ }
}

export function getCachedAdminPath(): string {
  if (_cachedAdminPath) return _cachedAdminPath;
  try {
    const fromStorage = normalizeAdminPath(localStorage.getItem(ADMIN_PATH_STORAGE_KEY));
    if (fromStorage) {
      _cachedAdminPath = fromStorage;
      return fromStorage;
    }
  } catch { /* ignore storage unavailable */ }
  return '';
}

export function setCachedAdminPath(raw?: string | null, persist = true): string {
  const normalized = normalizeAdminPath(raw);
  _cachedAdminPath = normalized;
  try {
    if (normalized && persist) {
      localStorage.setItem(ADMIN_PATH_STORAGE_KEY, normalized);
    } else {
      localStorage.removeItem(ADMIN_PATH_STORAGE_KEY);
    }
  } catch { /* ignore storage quota / privacy mode */ }
  return normalized;
}

/** 彻底清理内存与本地存储中的管理后台安全路径及随机 API 前缀缓存 */
export function clearAdminPathCache(): void {
  _cachedAdminPath = '';
  clearAdminApiBase();
  try {
    localStorage.removeItem(ADMIN_PATH_STORAGE_KEY);
  } catch { /* ignore storage unavailable */ }
}

/** 广播跨标签页管理员会话吊销信号（如后台修改安全地址后立即踢出同浏览器其他后台标签页） */
export function broadcastAdminSessionRevoked(): void {
  try {
    localStorage.setItem(ADMIN_SESSION_REVOKED_KEY, String(Date.now()));
    localStorage.removeItem(ADMIN_SESSION_REVOKED_KEY);
  } catch { /* ignore storage unavailable */ }
}

export function isAdminSessionRevokedStorageEvent(e: StorageEvent): boolean {
  return e.key === ADMIN_SESSION_REVOKED_KEY && Boolean(e.newValue);
}

/** 修改安全地址后在当前标签页写入一次性提示，供新入口登录页展示可复制的新地址 */
export function markAdminPathChangedNotice(newAdminPath: string): void {
  const normalized = normalizeAdminPath(newAdminPath);
  if (!normalized) return;
  try {
    sessionStorage.setItem(ADMIN_PATH_CHANGED_NOTICE_KEY, normalized);
  } catch { /* ignore storage unavailable */ }
}

export function consumeAdminPathChangedNotice(): string {
  try {
    const raw = sessionStorage.getItem(ADMIN_PATH_CHANGED_NOTICE_KEY);
    if (!raw) return '';
    sessionStorage.removeItem(ADMIN_PATH_CHANGED_NOTICE_KEY);
    return normalizeAdminPath(raw);
  } catch {
    return '';
  }
}

export function registerAdminApiBaseResolver(fn: (force?: boolean) => Promise<string>): void {
  _resolver = fn;
}

export async function ensureAdminApiBase(force = false): Promise<string> {
  if (!force) {
    const current = getAdminApiBase();
    if (current) return current;
  }
  if (!_resolver) return force ? '' : getAdminApiBase();
  try {
    const resolved = normalizeAdminApiBase(await _resolver(force));
    return resolved || (force ? '' : getAdminApiBase());
  } catch {
    return force ? '' : getAdminApiBase();
  }
}
