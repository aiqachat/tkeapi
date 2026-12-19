/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { create } from 'zustand';
import type { AllSettings } from '../types';
import i18n from '../i18n';
import request from '../utils/request';
import {
  clearAdminApiBase,
  getAdminApiBase,
  registerAdminApiBaseResolver,
  setAdminApiBase,
  setCachedAdminPath,
} from '../utils/adminApiBase';
import { getUserLanguagePreference } from '../utils/language';
import useAuthStore from './auth';
import { useThemeStore } from './theme';

interface SettingsState {
  settings: AllSettings | null;
  /** 公开设置是否处于首屏或登录态切换刷新中（用于阻止动态管理路由挂载前误跳首页） */
  settingsLoading: boolean;
  /** 拉取公开设置（去重保护：已有数据时跳过请求，force=true 强制刷新） */
  fetchSettings: (force?: boolean) => Promise<void>;
  updateStoreSettings: (settings: AllSettings) => void;
}

const updateFavicon = (url?: string, merchant = false) => {
  const link = document.querySelector("link[rel*='icon']") as HTMLLinkElement
    || document.createElement('link');
  link.rel = 'icon';
  link.href = url || (merchant ? 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg"/>' : '/favicon.svg');
  if (!link.parentNode) {
    document.head.appendChild(link);
  }
};

const updateMeta = (name: string, content?: string) => {
  let meta = document.querySelector(`meta[name="${name}"]`) as HTMLMetaElement | null;
  if (!content && !meta) return;
  if (!meta) {
    meta = document.createElement('meta');
    meta.name = name;
    document.head.appendChild(meta);
  }
  meta.content = content || '';
};

const applyThemeSettings = (site?: AllSettings['site']) => {
  if (!site) return;
  const themeStore = useThemeStore.getState();
  // 如果主题切换被禁用，强制使用默认主题
  if (site.enable_theme_toggle === false) {
    const defaultTheme = site.default_theme || 'dark';
    themeStore.setTheme(defaultTheme);
    return;
  }
  // 如果用户从未手动切换过主题（无 localStorage 记录），则使用站点默认主题
  const stored = localStorage.getItem('tokensbyte-theme-storage');
  if (!stored && site.default_theme) {
    themeStore.setTheme(site.default_theme);
  }
};

/** 多语言开启时：用户手动偏好优先，否则用站点默认语言；关闭时强制站点默认语言 */
const applyLanguageSettings = (site?: AllSettings['site']) => {
  const defaultLang = site?.default_language;
  const multilingualEnabled = site?.enable_multilingual !== false;

  if (!multilingualEnabled) {
    if (defaultLang && i18n.language !== defaultLang) {
      void i18n.changeLanguage(defaultLang);
    }
    return;
  }

  const userLang = getUserLanguagePreference();
  if (userLang) {
    if (i18n.language !== userLang) {
      void i18n.changeLanguage(userLang);
    }
    return;
  }
  if (defaultLang && i18n.language !== defaultLang) {
    void i18n.changeLanguage(defaultLang);
  }
};

let _appliedAnalyticsJs = '';

const applyAnalyticsJs = (raw?: string) => {
  const code = (raw || '').trim();
  if (code === _appliedAnalyticsJs) return;
  _appliedAnalyticsJs = code;
  document.querySelectorAll('[data-tokensbyte-analytics="true"]').forEach((el) => el.remove());
  if (!code) return;

  if (/<script[\s>]/i.test(code)) {
    const SAFE_SCRIPT_ATTRS = new Set([
      'src', 'async', 'defer', 'type', 'id', 'charset',
      'crossorigin', 'integrity', 'referrerpolicy', 'nomodule',
    ]);
    const parsedDoc = new DOMParser().parseFromString(code, 'text/html');
    Array.from(parsedDoc.querySelectorAll('script')).forEach((oldScript) => {
      const script = document.createElement('script');
      Array.from(oldScript.attributes).forEach((attr) => {
        const lower = attr.name.toLowerCase();
        if (SAFE_SCRIPT_ATTRS.has(lower) || lower.startsWith('data-')) {
          if (lower === 'src' && !/^(https?:\/\/|\/(?!\/))/i.test(attr.value.trim())) {
            return;
          }
          script.setAttribute(attr.name, attr.value);
        }
      });
      script.setAttribute('data-tokensbyte-analytics', 'true');
      if (oldScript.textContent) {
        script.textContent = oldScript.textContent;
      }
      document.head.appendChild(script);
    });
  } else {
    const script = document.createElement('script');
    script.setAttribute('data-tokensbyte-analytics', 'true');
    script.textContent = code;
    document.head.appendChild(script);
  }
};

const applySiteSettings = (site?: AllSettings['site'], merchant = false, persistAdminPath = false) => {
  if (!site) return;
  // 卡池模式匿名降噪响应：不下发品牌信息，清理残留标题/图标并置标准 404 标题，绝不注入统计脚本
  if (site.site_mode === 'card_pool' && !site.title) {
    document.title = '404 Not Found';
    localStorage.removeItem('tokensbyte_site_title');
    setCachedAdminPath('', false);
    updateFavicon(undefined, true);
    updateMeta('keywords', '');
    updateMeta('description', '');
    applyAnalyticsJs('');
    return;
  }
  if (site.title) {
    document.title = site.title;
    localStorage.setItem('tokensbyte_site_title', site.title);
  }
  // 仅已验活管理员持久化保存后台安全路径到 localStorage；未登录命中入口仅保存在内存，未命中则强制清理旧缓存
  setCachedAdminPath(site.admin_path || '', persistAdminPath);
  updateFavicon(site.favicon, merchant);
  updateMeta('keywords', site.keywords);
  updateMeta('description', site.description);
  applyThemeSettings(site);
  applyLanguageSettings(site);
  applyAnalyticsJs(site.analytics_js);
};

// 页面加载时立即使用缓存的站点标题，避免闪烁
const cachedTitle = localStorage.getItem('tokensbyte_site_title');
if (cachedTitle) document.title = cachedTitle;

// 防止并发请求的锁
let _fetchingPromise: Promise<void> | null = null;
let _lastFetchedToken: string | null = null;

const currentToken = () => sessionStorage.getItem('token') || localStorage.getItem('token');

// 老站点保存的菜单可能缺少新入口，后台和用户侧使用同一默认值。
export const merchantPayMenu = {
  key: '/merchant-pay', label_zh: '商户收款', label_en: 'Merchant Collections',
  icon: 'AccountBookOutlined', enabled: true, sort_order: 13, allowed_levels: 'all',
};

// 已知公开及用户端路由首段：访问这些路由时不上报 `?entry=`，避免普通用户触发后台入口探测频控
const KNOWN_NON_ADMIN_ENTRIES = new Set([
  'login', 'register', 'forgot-password', 'dashboard', 'tokens', 'apikeys',
  'logs', 'task-logs', 'wallet', 'profile', 'invoices', 'playground',
  'playground-2026', 'assets', 'assets-intl', 'models', 'model-marketplace',
  'docs', 'docs-api', 'blog', 'articles', 'about', 'contact', 'home',
  'home-pro', 'offers', 'orders', 'credits', 'tickets', 'support', 'teams',
  'my-team', 'team-marketing', 'advanced-marketing', 'affiliate', 'merchant-center', 'merchant-application', 'merchant-pay',
  'redemptions', 'file-library', 'files', 'api-hosting', 'hosting',
  'ark-video-monitor', 'mcp', 'oauth', 'legal', 'privacy', 'terms',
  'promo', 'devdocs', 'index.html',
  'en', 'zh', 'zh-tw', 'ja', 'ko', 'vi',
]);

/** 系统保留路由集合（与后端 RESERVED_ADMIN_PATHS 及 KNOWN_NON_ADMIN_ENTRIES 对齐，防止误设后自锁后台） */
export const RESERVED_ADMIN_PATHS = new Set([
  ...KNOWN_NON_ADMIN_ENTRIES,
  'api', 'v1', 'v1beta', 'v2', 'v3', 'kling', 'anthropic',
  'compatible', 'compatible-mode', 'compatible-api',
  'text-to-video', 'image-to-video', 'omni-video', 'draft-to-video',
  'tasks', 'ent', 'portal', 'portal-pro', 'portal-root', 'portal-about',
  'portal-contact', 'portal-lang', 'portal-devdocs', 'portal-blog',
  'portal-md', 'portal-published', 'static', '__tb_fe_runtime',
  'users', 'admins', 'channels', 'user-levels', 'admin-groups', 'finance',
  'settings', 'payment-settings', 'message-notification', 'oauth-settings',
  'marketing', 'plugins',
]);

const useSettingsStore = create<SettingsState>((set, get) => ({
  settings: null,
  settingsLoading: true,
  fetchSettings: async (force = false) => {
    if (get().settings && currentToken() !== _lastFetchedToken) {
      set({ settings: null, settingsLoading: true });
      document.title = '';
      localStorage.removeItem('tokensbyte_site_title');
      updateFavicon(undefined, true);
      updateMeta('keywords');
      updateMeta('description');
    }
    // 去重：已有数据且非强制刷新时跳过
    if (!force && get().settings) {
      if (get().settingsLoading) set({ settingsLoading: false });
      return;
    }
    // 防并发：如果正在请求中，复用同一个 Promise
    if (_fetchingPromise) {
      await _fetchingPromise;
      if (currentToken() !== _lastFetchedToken) return get().fetchSettings(true);
      return;
    }
    const tokenAtRequest = currentToken();
    set({ settingsLoading: true });
    _fetchingPromise = (async () => {
      try {
        // 携带当前 URL 首段路径用于后台入口精确匹配，避免公开接口直接暴露自定义 admin_path
        const entry = window.location.pathname.replace(/^\/+/, '').split('/')[0];
        const shouldCheckEntry = Boolean(entry && !KNOWN_NON_ADMIN_ENTRIES.has(entry.toLowerCase()));
        const response = await (request.get('/settings', shouldCheckEntry ? { params: { entry } } : undefined) as any);
        if (tokenAtRequest !== currentToken()) return;

        // 服务端明确判定当前携带的 Bearer 会话已失效（过期、改密、禁用或后台安全地址已变更）：
        // 立即执行本地退出并清理旧后台缓存，禁止旧会话继续复用或闪现管理界面
        if (tokenAtRequest && response?.auth_invalid) {
          const wasImpersonating = Boolean(sessionStorage.getItem('token'));
          useAuthStore.getState().logout();
          if (wasImpersonating && currentToken()) {
            // 代理登录态失效但 localStorage 仍有管理员旧令牌：留待下一轮验活继续核查管理员会话
            _lastFetchedToken = null;
            return;
          }
          if (typeof response?.admin_api_prefix === 'string' && response.admin_api_prefix.trim()) {
            // 仅在地址栏本身已输入正确新安全地址时写入内存（不落 localStorage），方便直接呈现新登录页
            setAdminApiBase(response.admin_api_prefix, false);
          } else {
            clearAdminApiBase();
          }
          applySiteSettings(response.site, !!response.merchant, false);
          set({ settings: response, settingsLoading: false });
          _lastFetchedToken = currentToken();
          return;
        }

        const isVerifiedAdmin = Boolean(
          tokenAtRequest &&
            useAuthStore.getState().user?.role === 'admin' &&
            !response?.merchant_domain &&
            response?.site?.admin_path,
        );
        if (typeof response?.admin_api_prefix === 'string' && response.admin_api_prefix.trim()) {
          setAdminApiBase(response.admin_api_prefix, isVerifiedAdmin);
        } else {
          clearAdminApiBase();
        }
        applySiteSettings(response.site, !!response.merchant, isVerifiedAdmin);
        set({ settings: response, settingsLoading: false });
        _lastFetchedToken = tokenAtRequest;
      } catch (error) {
        console.error('Failed to fetch settings:', error);
        if (tokenAtRequest === currentToken()) {
          set({ settingsLoading: false });
        }
      } finally {
        _fetchingPromise = null;
      }
    })();
    return _fetchingPromise;
  },
  updateStoreSettings: (settings) => {
    const isAdminAuthed = Boolean(currentToken() && useAuthStore.getState().user?.role === 'admin');
    if (typeof settings.admin_api_prefix === 'string' && settings.admin_api_prefix.trim()) {
      setAdminApiBase(settings.admin_api_prefix, isAdminAuthed);
    }
    const merged: AllSettings = {
      ...settings,
      merchant_domain: settings.merchant_domain ?? get().settings?.merchant_domain,
      is_open_source: settings.is_open_source ?? get().settings?.is_open_source,
    };
    applySiteSettings(merged.site, !!merged.merchant, isAdminAuthed);
    set({ settings: merged, settingsLoading: false });
  },
}));

registerAdminApiBaseResolver(async (force = false) => {
  await useSettingsStore.getState().fetchSettings(force || !getAdminApiBase());
  return getAdminApiBase();
});

export default useSettingsStore;

