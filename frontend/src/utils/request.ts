/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import axios, { type AxiosInstance } from 'axios';
import { message } from 'antd';
import i18n from '../i18n';
import { resolveTimedisplay } from './timedisplay';
import { isAwaitingFreshSetup } from './freshSetup';
import useAuthStore from '../store/auth';
import { buildLoginRedirectPath } from './safeRedirect';
import { ensureAdminApiBase, getAdminApiBase, getCachedAdminPath } from './adminApiBase';

// 全局限制同时最多显示 3 条消息
message.config({ maxCount: 3 });

const bilingualNotice = (zh: string, en: string) => `${zh}\n${en}`;

const REDEMPTION_ERR_KEY_MAP: Record<string, string> = {
  '请输入兑换码': 'redemptions.err_enter_code',
  '兑换码无效，请检查后重试': 'redemptions.err_invalid_code',
  'Invalid or already used redemption code': 'redemptions.err_invalid_or_used',
  '兑换功能未开启': 'redemptions.err_feature_disabled',
  '兑换码尚未生效': 'redemptions.err_not_started',
  '兑换码已过期': 'redemptions.err_expired',
  '该兑换码兑换次数已用完': 'redemptions.err_exhausted',
  '该兑换码已被使用': 'redemptions.err_already_used',
  '该兑换码已退还兑换余额': 'redemptions.err_balance_returned',
  '该兑换码已退换兑换余额': 'redemptions.err_balance_returned',
  '该兑换码已作废': 'redemptions.err_voided',
  '该兑换码已被禁用': 'redemptions.err_disabled',
  '请求过于频繁，请稍后再试': 'redemptions.err_too_frequent',
  '您已达到该兑换码的兑换次数上限': 'redemptions.err_per_user_limit',
  '您已达到该活动的参与次数上限': 'redemptions.err_activity_limit',
  '该兑换码兑换次数已用完，或已被他人抢先兑换': 'redemptions.err_exhausted_or_taken',
  '兑换码类型无效': 'redemptions.err_invalid_code_type',
  '兑换码面值无效': 'redemptions.err_invalid_quota',
  '兑换用户不存在': 'redemptions.err_user_not_found',
  '活动名称已存在，不能用相同名称再生成兑换码': 'redemptions.err_duplicate_activity_name',
  '活动ID已用尽，请稍后再试': 'redemptions.err_activity_id_exhausted',
  '生成兑换码失败，请重试': 'redemptions.err_generate_failed',
};

const REDEMPTION_GATE_LABEL_MAP: Record<string, string> = {
  '账户余额': 'redemptions.cond_min_balance',
  '当月消费': 'redemptions.cond_month_spend',
  '总消费': 'redemptions.cond_total_spend',
  '当月充值': 'redemptions.cond_month_recharge',
  '总充值': 'redemptions.cond_total_recharge',
};

function translateRedemptionError(msg: string | undefined): string | undefined {
  if (!msg) return msg;
  const trimmed = msg.trim();
  const staticKey = REDEMPTION_ERR_KEY_MAP[trimmed];
  if (staticKey) {
    return i18n.t(staticKey);
  }
  const condMatch = trimmed.match(/^未满足兑换条件，下列(至少要达到一项|需要全部达到)：(.+)$/);
  if (condMatch) {
    const matchAny = condMatch[1] === '至少要达到一项';
    const lead = i18n.t(matchAny ? 'redemptions.err_cond_any_lead' : 'redemptions.err_cond_all_lead');
    const items = condMatch[2].split('；').map((part) => {
      const m = part.trim().match(/^(.+?)需达到\s*([^\s，]+)，当前\s*(.+)$/);
      if (!m) return part;
      const labelKey = REDEMPTION_GATE_LABEL_MAP[m[1]];
      const label = labelKey ? i18n.t(labelKey) : m[1];
      return i18n.t('redemptions.err_cond_item', { label, req: m[2], cur: m[3] });
    });
    const sep = i18n.language?.startsWith('zh') || i18n.language === 'ja' ? '；' : '; ';
    return `${lead}${items.join(sep)}`;
  }
  return msg;
}

/** 按当前路径决定 401 后的登录跳转目标；已在登录相关页则返回 null（不跳转） */
function resolveAuthRedirectPath(knownAdminPath: string, isAdminContext: boolean): { path: string; replace: boolean } | null {
  const pathname = window.location.pathname;
  const adminBase = knownAdminPath ? `/${knownAdminPath}` : '';
  const isAdminLogin = Boolean(adminBase && (pathname === adminBase || pathname === `${adminBase}/`));
  const isUserAuthPage =
    pathname === '/login' ||
    pathname.startsWith('/login/') ||
    pathname === '/register' ||
    pathname === '/forgot-password';

  if (isAdminLogin || isUserAuthPage) return null;

  const isAdminArea = Boolean(adminBase && (pathname === adminBase || pathname.startsWith(`${adminBase}/`)));
  if (isAdminArea) {
    // 整页跳转回当前入口段：若安全地址未变则平滑回到管理登录页；若安全地址已变则由后端验活后自动回落首页（旧入口不再渲染）
    return { path: adminBase, replace: true };
  }
  if (isAdminContext) {
    return { path: '/', replace: true };
  }
  return {
    path: buildLoginRedirectPath(pathname, window.location.search, window.location.hash),
    replace: false,
  };
}

function staleSharedAuth(config: any): boolean {
  if (!config || !Object.prototype.hasOwnProperty.call(config, '__sharedAuthToken')) return false;
  const token = sessionStorage.getItem('token') || localStorage.getItem('token');
  return config.__sharedAuthToken !== token || token !== useAuthStore.getState().token;
}

function createApiClient(baseURL: string, isAdminClient = false): AxiosInstance {
  const client = axios.create({
    baseURL,
    timeout: 300000, // 5 minutes timeout for long-running requests like image generation
  });
  client.interceptors.request.use(
    async (config) => {
      if (isAdminClient) {
        const base = getAdminApiBase() || (await ensureAdminApiBase());
        if (!base) {
          return Promise.reject(new Error('Admin API base unavailable'));
        }
        config.baseURL = base;
      }
      const token = sessionStorage.getItem('token') || localStorage.getItem('token');
      // 若请求已显式携带 Authorization（如游乐场 API Key），则不覆盖
      if (!config.headers.Authorization && !config.headers.authorization && token !== useAuthStore.getState().token) {
        message.warning({ content: i18n.language.startsWith('zh') ? '账号已在其他标签页发生变化，请刷新当前页面' : 'Your account changed in another tab. Please refresh this page.', key: 'auth-tab-changed' });
        return Promise.reject(new axios.CanceledError('Account changed in another tab'));
      }
      if (!config.headers.Authorization && !config.headers.authorization) {
        (config as any).__sharedAuthToken = token;
        if (token) config.headers.Authorization = `Bearer ${token}`;
      }
      try {
        // timedisplay：管理后台展示时区，用户端个人时区
        config.headers['x-timezone'] = resolveTimedisplay();
      } catch (e) {}
      return config;
    },
    (error) => {
      return Promise.reject(error);
    }
  );

  client.interceptors.response.use(
    (response) => {
      if (staleSharedAuth(response.config)) return Promise.reject(new axios.CanceledError('Account changed while request was in flight'));
      // Blob 响应（如 CSV 导出）直接返回原始数据，不解包
      if (response.config.responseType === 'blob') {
        return response.data;
      }
      return response.data;
    },
    async (error) => {
      const { response, config } = error;
      if (staleSharedAuth(config)) return Promise.reject(new axios.CanceledError('Account changed while request was in flight'));
      // 仅针对管理端 Axum 空响应体 404（路由未匹配，区分于业务 JSON AppError::NotFound）刷新前缀并单次重放
      if (
        isAdminClient &&
        response?.status === 404 &&
        !response.data &&
        config &&
        !(config as any)._adminPrefixRetried
      ) {
        (config as any)._adminPrefixRetried = true;
        const hadAdminSession =
          !sessionStorage.getItem('token') &&
          Boolean(localStorage.getItem('token')) &&
          useAuthStore.getState().user?.role === 'admin';
        const refreshed = await ensureAdminApiBase(true);
        if (refreshed && refreshed !== config.baseURL) {
          if (staleSharedAuth(config)) return Promise.reject(new axios.CanceledError('Account changed while request was in flight'));
          config.baseURL = refreshed;
          return client.request(config);
        }
        // 前缀刷新后无可用管理端前缀且原管理员会话已被 settings 验活清理（如后台安全地址已变更）：
        // 立即整页回落首页，阻断旧后台停留并避免弹出误导性的 404 Request failed
        if (hadAdminSession && !useAuthStore.getState().token) {
          message.warning({
            content: i18n.t(
              'auth.admin_session_invalidated',
              '管理后台安全地址或登录状态已变更，请使用最新安全地址重新登录',
            ),
            key: 'admin-session-invalidated',
            duration: 4,
          });
          window.location.replace('/');
          return Promise.reject(new axios.CanceledError('Admin session invalidated'));
        }
      }
      // 主动取消的请求不弹全局错误（页面卸载 / 新查询替换旧查询）
      if (
        axios.isCancel(error) ||
        error?.code === 'ERR_CANCELED' ||
        error?.name === 'CanceledError' ||
        error?.message === 'canceled' ||
        error?.message === 'Request aborted'
      ) {
        return Promise.reject(error);
      }
      if (response?.data) {
        const d = response.data;
        const rawMsg =
          d?.error?.message ||
          d?.message ||
          (typeof d?.error === 'string' ? d.error : undefined) ||
          (typeof d === 'string' && !d.trimStart().startsWith('<') ? d : undefined);
        const translatedMsg = translateRedemptionError(rawMsg);
        if (translatedMsg && translatedMsg !== rawMsg) {
          if (d?.error && typeof d.error === 'object') {
            d.error.message = translatedMsg;
          } else if (d && typeof d === 'object' && 'message' in d) {
            d.message = translatedMsg;
          } else if (d && typeof d === 'object' && typeof d.error === 'string') {
            d.error = translatedMsg;
          }
        }
      }
      // 如果请求配置了 skipErrorHandler，或者特定 URL，则不弹出全局错误提示
      if ((config as any)?.skipErrorHandler || config?.url === '/plugins') {
        return Promise.reject(error);
      }
      if (response) {
        const { status, data } = response;

        let serverMsg =
          data?.error?.message ||
          data?.message ||
          (typeof data?.error === 'string' ? data.error : undefined) ||
          (typeof data === 'string' && !data.trimStart().startsWith('<') ? data : undefined);

        // 安全守卫协议错误交由业务守卫弹窗/内联状态接管，绝不在全局弹出带前缀的红叉 Toast
        if (
          typeof serverMsg === 'string' &&
          (serverMsg.includes('ACTION_REQUIRE_TOTP') ||
            serverMsg.includes('ACTION_REQUIRE_ADMIN_PASSWORD'))
        ) {
          return Promise.reject(error);
        }

        // 开发环境：代理无正文的 502/503/504 才当编译重启；有业务错误原文则照常展示
        if (
          import.meta.env.DEV &&
          !serverMsg &&
          (status === 502 || status === 503 || status === 504)
        ) {
          message.destroy('dev-backend-down');
          message.warning({
            content: bilingualNotice('后端服务正在编译或重启中...', 'Backend is compiling or restarting...'),
            key: 'dev-backend-down',
            duration: 3,
          });
          return Promise.reject(error);
        }

        // Translate specific backend error messages
        if (serverMsg === 'Account disabled') {
          serverMsg = i18n.t('login.account_disabled');
        } else if (serverMsg === '无编辑权限') {
          serverMsg = i18n.t('admin_perm.no_edit');
        } else if (serverMsg === '仅超级管理员可执行此操作') {
          serverMsg = i18n.t('admin_perm.super_only');
        } else {
          serverMsg = translateRedemptionError(serverMsg);
        }

        // 🎯 拦截 429 频控：替换为亲和黄色提示，避免红叉报错与刷屏
        if (status === 429) {
          message.destroy('global-rate-limit-warning');
          message.warning({
            content: serverMsg || '操作过于频繁，请稍后再试',
            key: 'global-rate-limit-warning',
            duration: 3,
          });
          return Promise.reject(error);
        }

        if (status === 401) {
          // 清空数据库后正在等待全新安装：不要被残留 401 抢跳，打断重启等待
          if (isAwaitingFreshSetup()) {
            return Promise.reject(error);
          }
          // 区分"业务认证失败"与"登录态过期/缺失"：
          // - 管理端受保护页 → 清理全部管理端路径/前缀缓存后整页重验入口（安全地址未变回登录页，已变自动回落首页）
          // - 用户端 → /login；已在登录页展示业务错误
          const isImpersonating = !!sessionStorage.getItem('token');
          const hadToken = isImpersonating || !!localStorage.getItem('token');
          const wasAdmin = !isImpersonating && useAuthStore.getState().user?.role === 'admin';
          const knownAdminPath = getCachedAdminPath();
          if (hadToken) {
            // 复用 store.logout() 同步清理 Zustand 内存态、Storage 及管理端安全路径/API 前缀缓存（代理态仅清 session）
            useAuthStore.getState().logout();
          }

          const redirect = resolveAuthRedirectPath(knownAdminPath, isAdminClient || wasAdmin);
          if (redirect) {
            if (hadToken) {
              message.error(
                isAdminClient || wasAdmin
                  ? i18n.t(
                      'auth.admin_session_invalidated',
                      '管理后台安全地址或登录状态已变更，请使用最新安全地址重新登录',
                    )
                  : i18n.t('auth.session_expired', '登录状态已过期，请重新登录'),
              );
            }
            if (redirect.replace) {
              window.location.replace(redirect.path);
            } else {
              window.location.href = redirect.path;
            }
          } else if (serverMsg && serverMsg !== 'Authentication required') {
            message.error(serverMsg);
          } else if (!serverMsg) {
            message.error('认证失败');
          }
        } else {
          message.error(serverMsg || 'Request failed');
        }
      } else {
        if (error?.message === 'Admin API base unavailable') {
          return Promise.reject(error);
        }
        if (import.meta.env.DEV) {
          message.destroy('dev-backend-down');
          message.warning({
            content: bilingualNotice('后端服务离线或正在编译重启...', 'Backend is offline or compiling/restarting...'),
            key: 'dev-backend-down',
            duration: 3,
          });
        } else {
          message.error('Network error');
        }
      }
      return Promise.reject(error);
    }
  );
  return client;
}

const request = createApiClient(import.meta.env.VITE_API_BASE || '/api/v1', false);
export const adminRequest = createApiClient('', true);

export default request;
