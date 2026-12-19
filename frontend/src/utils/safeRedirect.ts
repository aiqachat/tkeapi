/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/**
 * 仅允许站内相对路径跳转，防止 open redirect。
 * 拒绝：绝对 URL、协议相对 `//evil`、反斜杠、含 control 字符等。
 */
export function sanitizeRedirectPath(
  raw: string | null | undefined,
  fallback = '/dashboard',
): string {
  if (!raw) return fallback;
  const path = raw.trim();
  if (!path.startsWith('/')) return fallback;
  if (path.startsWith('//')) return fallback;
  if (path.includes('\\')) return fallback;
  if (path.includes('://')) return fallback;
  if (/[\u0000-\u001F\u007F]/.test(path)) return fallback;
  // 拒绝把浏览器导向 javascript: 等（经编码的变体）
  const decoded = (() => {
    try {
      return decodeURIComponent(path);
    } catch {
      return path;
    }
  })();
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(decoded)) return fallback;
  if (decoded.startsWith('//') || decoded.includes('\\')) return fallback;
  return path;
}

const PENDING_AUTH_REDIRECT_KEY = 'tokensbyte_pending_auth_redirect';
const PENDING_AUTH_REDIRECT_TTL_MS = 15 * 60 * 1000;

function isTrivialOrAuthPath(path: string): boolean {
  const clean = path.trim();
  if (!clean || clean === '/' || clean === '/dashboard') return true;
  const pathname = clean.split(/[?#]/)[0] || '';
  return (
    pathname === '/login' ||
    pathname.startsWith('/login/') ||
    pathname === '/register' ||
    pathname === '/forgot-password'
  );
}

/** 规范化并过滤掉默认入口与认证页自身，返回值得在登录/注册后回跳的站内路径 */
function normalizePreservableRedirect(raw: string | null | undefined): string | null {
  const safe = sanitizeRedirectPath(raw, '');
  if (!safe || isTrivialOrAuthPath(safe)) return null;
  return safe;
}

/** 构造未登录/401 跳转登录页路径；非默认首页时保留 ?redirect=... 以便认证后自动回到原页 */
export function buildLoginRedirectPath(pathname: string, search = '', hash = ''): string {
  const target = normalizePreservableRedirect(`${pathname}${search}${hash}`);
  return target ? `/login?redirect=${encodeURIComponent(target)}` : '/login';
}

/** 在认证页内部跳转（登录 ↔ 注册 ↔ 忘记密码）时无损透传 redirect 参数 */
export function appendRedirectParam(path: string, redirect: string | null | undefined): string {
  const target = normalizePreservableRedirect(redirect);
  if (!target) return path;
  const [withoutHash, hash = ''] = path.split('#');
  const [pathname, existingQuery = ''] = withoutHash.split('?');
  const params = new URLSearchParams(existingQuery);
  params.set('redirect', target);
  const qs = params.toString();
  return `${pathname}${qs ? `?${qs}` : ''}${hash ? `#${hash}` : ''}`;
}

/** 在发起外部 OAuth（Google 等整页跳出）前短时暂存回跳路径，同标签页返回后自动恢复 */
export function savePendingAuthRedirect(raw: string | null | undefined): void {
  const target = normalizePreservableRedirect(raw);
  if (!target) return;
  try {
    sessionStorage.setItem(
      PENDING_AUTH_REDIRECT_KEY,
      JSON.stringify({ path: target, expiresAt: Date.now() + PENDING_AUTH_REDIRECT_TTL_MS }),
    );
  } catch {
    // ignore storage restriction
  }
}

function peekPendingAuthRedirect(): string | null {
  try {
    const raw = sessionStorage.getItem(PENDING_AUTH_REDIRECT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as { path?: string; expiresAt?: number };
    if (!parsed?.path || !parsed?.expiresAt || Date.now() > parsed.expiresAt) {
      sessionStorage.removeItem(PENDING_AUTH_REDIRECT_KEY);
      return null;
    }
    const safe = normalizePreservableRedirect(parsed.path);
    if (!safe) {
      sessionStorage.removeItem(PENDING_AUTH_REDIRECT_KEY);
      return null;
    }
    return safe;
  } catch {
    try {
      sessionStorage.removeItem(PENDING_AUTH_REDIRECT_KEY);
    } catch {
      // ignore
    }
    return null;
  }
}

export function clearPendingAuthRedirect(): void {
  try {
    sessionStorage.removeItem(PENDING_AUTH_REDIRECT_KEY);
  } catch {
    // ignore
  }
}

/** 解析认证完成后应回跳的路径：URL ?redirect= 优先，其次同标签页 OAuth 暂存 */
export function resolvePostAuthRedirect(searchParams: URLSearchParams): string | null {
  const fromUrl = normalizePreservableRedirect(searchParams.get('redirect'));
  if (fromUrl) return fromUrl;
  return peekPendingAuthRedirect();
}

/** 若 redirect 指向团队邀请页 /teams/join?code=...，提取其中的邀请码 */
export function extractTeamJoinCodeFromRedirect(redirect: string | null | undefined): string {
  const safe = normalizePreservableRedirect(redirect);
  if (!safe) return '';
  try {
    const url = new URL(safe, 'https://tokensbyte.local');
    if (url.pathname !== '/teams/join') return '';
    return (url.searchParams.get('code') || '').trim();
  } catch {
    return '';
  }
}

/** 从当前 URL 去掉敏感或一次性查询参数，避免 JWT/兑换码/错误提示留在历史记录 */
export function stripAuthParamsFromUrl(keys: string[] = ['token', 'code', 'handoff', 'impersonate', 'type', 'wechat_ticket', 'oauth_error']): void {
  const url = new URL(window.location.href);
  let changed = false;
  for (const key of keys) {
    if (url.searchParams.has(key)) {
      url.searchParams.delete(key);
      changed = true;
    }
  }
  if (changed) {
    const next = `${url.pathname}${url.search}${url.hash}`;
    window.history.replaceState({}, '', next);
  }
}
