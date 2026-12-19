/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { BrowserRouter as Router, Routes, Route, Navigate, useLocation, useParams, Outlet } from 'react-router-dom';
import { Button, Result, Spin } from 'antd';
import { useTranslation } from 'react-i18next';
import axios from 'axios';
import { captureInviteFromSearch } from './utils/inviteTracking';
import { coalesceAsync } from './utils/coalesceAsync';
import { fetchActivePlugins, isPluginAccessibleForUser } from './utils/activePlugins';
import request from './utils/request';
import { hasAdminChildMenuPermission } from './constants/adminMenuPermissions';
import { syncAuthUserProfile } from './utils/consoleBootstrap';
import { fetchPlacementCouponCampaign } from './pages/Credits/storefront/path';
import Login from './pages/Login/Login';
import DashboardLayout from './layouts/DashboardLayout';
import {
  RelayAPI,
  PortalDocsViewer,
  PortalBlogViewer,
  PluginsList,
  PluginConfig,
  ArkUserDashboard,
  MerchantCenter,
  MerchantCollections,
  HostingConsolePage,
  UserAssets,
  FileLibraryPage,
  AdvancedMarketing,
  ReferralModelUsagePage,
  ThemePromoLanding,
  Playground,
  PlaygroundHome,
  Playground2026,
  PlaygroundHome2026,
  WorkflowCreateBootstrap2026,
  ModelMarketplace,
  MarketingGamePopupHost,
  MarketingGameCampaignEdit,
  PlanEdit,
  MarketingMembershipCampaignEdit,
  MyTickets,
} from './plugins-registry';
import useAuthStore from './store/auth';
import useSettingsStore from './store/settings';
import { clearAwaitingFreshSetup, DEFAULT_ADMIN_PATH, fetchAdminInitStatus, isAwaitingFreshSetup } from './utils/freshSetup';
import { isAdminSessionRevokedStorageEvent, setCachedAdminPath } from './utils/adminApiBase';
import { buildLoginRedirectPath } from './utils/safeRedirect';
import { isAdminImpersonatedSession, isCardPoolMode } from './utils/siteMode';

const Register = React.lazy(() => import('./pages/Login/Register'));
const ForgotPassword = React.lazy(() => import('./pages/Login/ForgotPassword'));
const AdminLogin = React.lazy(() => import('./pages/AdminLogin/AdminLogin'));
const ModelMarketHome = React.lazy(() => import('./pages/Plugins/ModelMarketHome/ModelMarketHome'));
const LegalPage = React.lazy(() => import('./pages/Legal/LegalPage'));
const Dashboard = React.lazy(() => import('./pages/Dashboard/Dashboard'));
const ModelDistribution30dPage = React.lazy(() => import('./pages/Dashboard/ModelDistribution30dPage'));
const Channels = React.lazy(() => import('./pages/Channels/Channels'));
const ModelChannelsDisplay = React.lazy(() => import('./pages/Channels/ModelChannelsDisplay'));
const ChannelTest = React.lazy(() => import('./pages/Channels/ChannelTest'));
const ChannelConfigs = React.lazy(() => import('./pages/Channels/ChannelConfigs'));
const Models = React.lazy(() => import('./pages/Models/Models'));
const ForwardRules = React.lazy(() => import('./pages/Models/ForwardRules'));
const BillingRules = React.lazy(() => import('./pages/Models/BillingRules'));
const Tokens = React.lazy(() => import('./pages/Tokens/Tokens'));
const Users = React.lazy(() => import('./pages/Users/Users'));
const UserAnalytics = React.lazy(() => import('./pages/Users/UserAnalytics'));
const UserModelUsage = React.lazy(() => import('./pages/Users/UserModelUsage'));
const ModelTopCustomers = React.lazy(() => import('./pages/Users/ModelTopCustomers'));
const DailyArrearsUsers = React.lazy(() => import('./pages/Users/DailyArrearsUsers'));
const UserInvoices = React.lazy(() => import('./pages/Users/UserInvoices'));
const UserLevelCenter = React.lazy(() => import('./pages/Users/UserLevelCenter'));
const UserLevelEdit = React.lazy(() => import('./pages/Users/UserLevelEdit'));
const AdminGroupEdit = React.lazy(() => import('./pages/Users/AdminGroupEdit'));
const Logs = React.lazy(() => import('./pages/Logs/Logs'));
const TaskLogs = React.lazy(() => import('./pages/Logs/TaskLogs'));
const TeamsPage = React.lazy(() => import('./pages/Teams'));
const TeamManagePage = React.lazy(() => import('./pages/Teams/TeamManage'));
const MyTeamPage = React.lazy(() => import('./pages/Teams/MyTeam'));
const JoinTeam = React.lazy(() => import('./pages/Teams/Join'));
const Redemptions = React.lazy(() => import('./pages/Redemptions/Redemptions'));
const RedemptionGenerate = React.lazy(() => import('./pages/Redemptions/RedemptionGenerate'));
const Profile = React.lazy(() => import('./pages/Profile/Profile'));
const Invoices = React.lazy(() => import('./pages/Invoices/Invoices'));
const Wallet = React.lazy(() => import('./pages/Wallet/Wallet'));
const CreditsTiers = React.lazy(() => import('./pages/Credits/CreditsTiers'));
const CardsOffersPage = React.lazy(() => import('./pages/Credits/storefront/CardsOffersPage'));
const HSiteOffersPage = React.lazy(() => import('./pages/Credits/storefront/HSiteOffersPage'));
const ISiteOffersPage = React.lazy(() => import('./pages/Credits/storefront/ISiteOffersPage'));
const TkeOffersPage = React.lazy(() => import('./pages/Credits/storefront/TkeOffersPage'));
const TkeCouponOffersPage = React.lazy(() => import('./pages/Credits/storefront/TkeCouponOffersPage'));
const CampaignRouteRedirect = React.lazy(() => import('./pages/Credits/storefront/CampaignRouteRedirect'));
const CouponRecords = React.lazy(() => import('./pages/Credits/CouponRecords'));
const MyOrders = React.lazy(() => import('./pages/Credits/MyOrders'));
const OrderDetail = React.lazy(() => import('./pages/Credits/OrderDetail'));
const RechargeRecords = React.lazy(() => import('./pages/Finance/RechargeRecords'));
const GiftRecords = React.lazy(() => import('./pages/Finance/GiftRecords'));
const CommissionRecords = React.lazy(() => import('./pages/Finance/CommissionRecords'));
const FinanceDataAnalysis = React.lazy(() => import('./pages/Finance/FinanceDataAnalysis'));
const OrderDetails = React.lazy(() => import('./pages/Finance/OrderDetails'));
const PurchaseOrders = React.lazy(() => import('./pages/Finance/PurchaseOrders'));
const InvoiceAudit = React.lazy(() => import('./pages/Finance/InvoiceAudit'));
const Settings = React.lazy(() => import('./pages/admin/Settings'));
const PaymentSettings = React.lazy(() => import('./pages/admin/PaymentSettings'));
const MessageNotification = React.lazy(() => import('./pages/admin/MessageNotification'));
const OAuthSettings = React.lazy(() => import('./pages/admin/OAuthSettings'));
const RegistrationGifts = React.lazy(() => import('./pages/admin/Marketing/RegistrationGifts'));
const Announcements = React.lazy(() => import('./pages/admin/Marketing/Announcements'));
const TokenMarketing = React.lazy(() => import('./pages/admin/Marketing/TokenMarketing'));
const SystemAbout = React.lazy(() => import('./pages/admin/SystemAbout'));


const PrivateRoute = ({ children, adminOnly = false, userOnly = false }: { children: React.ReactNode, adminOnly?: boolean, userOnly?: boolean }) => {
  const { token, user } = useAuthStore();
  const { settings, settingsLoading } = useSettingsStore();
  const location = useLocation();
  const adminPath = settings && !settings.merchant_domain ? (settings.site?.admin_path || '').trim() : '';
  // 管理端未登录应回当前有效管理登录页（若无有效入口则回落首页，绝不回退默认 admin1688）
  if (!token) {
    return (
      <Navigate
        to={adminOnly ? (adminPath ? `/${adminPath}` : '/') : buildLoginRedirectPath(location.pathname, location.search, location.hash)}
        replace
      />
    );
  }
  if (adminOnly && user?.role !== 'admin') return <Navigate to="/dashboard" replace />;
  if (userOnly && user?.role === 'admin') {
    if (settingsLoading && !adminPath) {
      return (
        <div style={{ display: 'flex', height: '100vh', alignItems: 'center', justifyContent: 'center' }}>
          <Spin size="large" />
        </div>
      );
    }
    return <Navigate to={adminPath ? `/${adminPath}/dashboard` : '/'} replace />;
  }
  return <>{children}</>;
};

const UserListRoute = () => {
  const { user } = useAuthStore();
  const { settings } = useSettingsStore();
  const adminPath = (settings?.site?.admin_path || '').trim();
  if (!hasAdminChildMenuPermission(user?.permissions, 'users', 'users.list', user?.role === 'admin' && !user.admin_group_id)) {
    return <Navigate to={adminPath ? `/${adminPath}/dashboard` : '/'} replace />;
  }
  return <Outlet />;
};

/** 兼容旧画布路径 /playground-2026/:projectId → 工作流列表（项目画布已下线） */
const Playground2026LegacyRedirect = () => {
  return <Navigate to="/playground-2026/workflows" replace />;
};

/** 历史文档路径 /home/docs* 收敛跳转至唯一主收录入口 /docs* */
const LegacyHomeDocsRedirect = () => {
  const loc = useLocation();
  const nextPath = loc.pathname.replace(/^\/home\/docs(?=\/|$)/, '/docs') || '/docs';
  return <Navigate to={`${nextPath}${loc.search}${loc.hash}`} replace />;
};

/** 历史门户模型路径 /home/models*、/home-pro/models*、/home-pro/model/* 收敛跳转至唯一顶级主入口 /models* */
const LegacyPortalModelsRedirect = () => {
  const loc = useLocation();
  const nextPath =
    loc.pathname.replace(/^\/(?:home\/models|home-pro\/models|home-pro\/model)(?=\/|$)/, '/models') ||
    '/models';
  return <Navigate to={`${nextPath}${loc.search}${loc.hash}`} replace />;
};

/** 兼容旧地址 /channels/test/:id → /channels/:id/analysis */
const ChannelAnalysisLegacyRedirect = () => {
  const { id } = useParams<{ id: string }>();
  const location = useLocation();
  const { settings } = useSettingsStore();
  const adminPath = (settings?.site?.admin_path || '').trim();
  return <Navigate to={adminPath ? `/${adminPath}/channels/${id}/analysis${location.search}` : '/'} replace state={location.state} />;
};

const Playground2026WorksAlbumRedirect = () => {
  const { albumId } = useParams<{ albumId: string }>();
  if (!albumId) {
    return <Navigate to="/playground-2026/assets/works" replace />;
  }
  return <Navigate to={`/playground-2026/assets/albums/${albumId}`} replace />;
};

/** 后端编译重启 / 代理网关暂时不可达等瞬时网络错误（与 request 拦截器 502/503/504 对齐） */
function isTransientNetworkError(error: any): boolean {
  if (!error || axios.isCancel(error)) return false;
  const status = error?.response?.status;
  if (!error?.response) return true;
  return status === 502 || status === 503 || status === 504;
}

const sleep = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

/**
 * 全新安装（尚无管理员）时，任意入口都直接进入管理员初始化页。
 * 清空数据库后会带 awaiting_setup 标记：确认无管理员后进入初始化页。
 */
const AdminSetupGate = ({ children }: { children: React.ReactNode }) => {
  const { t } = useTranslation();
  const [bootState, setBootState] = useState<'loading' | 'ready' | 'need_setup'>('loading');
  const [waitHint, setWaitHint] = useState(false);
  const [setupAdminPath, setSetupAdminPath] = useState<string>('');
  const { settings } = useSettingsStore();
  const awaitingSetup = isAwaitingFreshSetup();
  const adminPath =
    setupAdminPath ||
    settings?.site?.admin_path ||
    localStorage.getItem('tokensbyte_admin_path') ||
    DEFAULT_ADMIN_PATH;

  useEffect(() => {
    let cancelled = false;
    const enterNeedSetup = (initialAdminPath?: string) => {
      const { token, setToken, setUser } = useAuthStore.getState();
      if (token) {
        setToken(null);
        setUser(null);
      }
      const nextPath =
        (initialAdminPath || '').trim().replace(/^\/+|\/+$/g, '') ||
        DEFAULT_ADMIN_PATH;
      setCachedAdminPath(nextPath, false);
      setSetupAdminPath(nextPath);
      clearAwaitingFreshSetup();
      setBootState('need_setup');
    };

    const check = async () => {
      const awaiting = isAwaitingFreshSetup();
      while (!cancelled) {
        try {
          const [initStatus] = await Promise.all([
            awaiting
              ? fetchAdminInitStatus()
              : coalesceAsync(
                  'auth:admin-init-status',
                  fetchAdminInitStatus,
                  { recentMs: 10_000 },
                ),
            useSettingsStore.getState().fetchSettings().catch(() => {}),
          ]);
          if (cancelled) return;
          if (!initStatus.initialized && !useSettingsStore.getState().settings?.merchant_domain) {
            enterNeedSetup(initStatus.adminPath);
            return;
          }
          clearAwaitingFreshSetup();
          setBootState('ready');
          return;
        } catch {
          if (cancelled) return;
          if (awaiting) {
            await sleep(1000);
            continue;
          }
          // 后端短暂不可用时不锁死在初始化页（清空后等待除外）
          setBootState('ready');
          return;
        }
      }
    };
    void check();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!awaitingSetup) return;
    const timer = window.setTimeout(() => setWaitHint(true), 8000);
    return () => window.clearTimeout(timer);
  }, [awaitingSetup]);

  const { token: sessionToken, user: sessionUser } = useAuthStore();
  // 旧版商户域名可能留有管理员会话，清除后才能正常进入用户登录页。
  useEffect(() => {
    if (settings?.merchant_domain && sessionUser?.role === 'admin') {
      useAuthStore.getState().logout();
    }
  }, [settings?.merchant_domain, sessionUser]);
  // 同浏览器其他标签页修改了后台安全地址并吊销会话时，当前所有后台标签页立即退出并脱离旧地址
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (!isAdminSessionRevokedStorageEvent(e)) return;
      if (sessionStorage.getItem('token')) return;
      const authState = useAuthStore.getState();
      const verifiedPath = (useSettingsStore.getState().settings?.site?.admin_path || '').trim();
      const inAdminRoute = Boolean(
        verifiedPath &&
          (window.location.pathname === `/${verifiedPath}` ||
            window.location.pathname.startsWith(`/${verifiedPath}/`)),
      );
      if (authState.user?.role === 'admin' || inAdminRoute) {
        authState.logout();
        window.location.replace('/');
      }
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, []);
  const hasSsrShell =
    typeof document !== 'undefined' &&
    (!!document.getElementById('__TB_DOCS_DATA__') || !!document.getElementById('mp-ssr-shell'));
  // 普通用户已有会话或命中 /docs、/models 服务端预渲染壳时不挡全屏菊花；
  // 管理员会话必须先等首屏 settings 验活完成，避免修改安全地址后旧缓存先闪现管理界面或误导回旧路径
  const skipBootSpinner =
    !awaitingSetup &&
    ((!!(sessionToken && sessionUser) && sessionUser.role !== 'admin') || hasSsrShell);

  useEffect(() => {
    if (bootState === 'need_setup' || (typeof window !== 'undefined' && !window.location.pathname.startsWith('/docs'))) {
      document.getElementById('docs-ssr-shell')?.remove();
      document.getElementById('docs-ssr-style')?.remove();
      document.getElementById('docs-ssr-js')?.remove();
      document.documentElement.classList.remove('docs-js');
    }
    if (bootState === 'need_setup' || (typeof window !== 'undefined' && !window.location.pathname.startsWith('/models'))) {
      document.getElementById('mp-ssr-shell')?.remove();
      document.getElementById('mp-ssr-style')?.remove();
      document.getElementById('mp-ssr-js')?.remove();
      document.documentElement.classList.remove('mp-js');
    }
  }, [bootState]);

  if (bootState === 'loading' && !skipBootSpinner) {
    return (
      <div style={{ display: 'flex', height: '100vh', alignItems: 'center', justifyContent: 'center', color: '#666' }}>
        {awaitingSetup ? (
          <div style={{ textAlign: 'center', lineHeight: 1.7 }}>
            <Spin size="large" style={{ marginBottom: 16 }} />
            <div>{t('app.preparing_fresh_setup', '服务准备中，即将进入全新安装…')}</div>
            <div style={{ opacity: 0.75 }}>Preparing service, entering fresh setup…</div>
            {waitHint && (
              <div style={{ marginTop: 16, fontSize: 13, opacity: 0.8 }}>
                <div>{t('app.fresh_setup_wait_hint', '若长时间停留，请确认后端已启动后刷新本页')}</div>
                <div style={{ opacity: 0.75 }}>If this stays, start the backend and refresh</div>
              </div>
            )}
          </div>
        ) : (
          <Spin size="large" />
        )}
      </div>
    );
  }

  if (bootState === 'need_setup' && !settings?.merchant_domain) {
    return (
      <Routes>
        <Route path={`/${adminPath}`} element={<AdminLogin />} />
        <Route path="*" element={<Navigate to={`/${adminPath}`} replace />} />
      </Routes>
    );
  }

  return <>{children}</>;
};

const PluginRoute = ({
  children,
  pluginName,
  allowGuest = false,
}: {
  children: React.ReactNode;
  pluginName: string;
  allowGuest?: boolean;
}) => {
  const { t } = useTranslation();
  const isPublicPlugin =
    allowGuest &&
    ['site_portal_pro', 'site_portal', 'docs_api', 'model_marketplace'].includes(pluginName);
  // loading | waiting_network | ready | denied
  const [phase, setPhase] = React.useState<
    'loading' | 'waiting_network' | 'ready' | 'denied'
  >(isPublicPlugin ? 'ready' : 'loading');
  const [isActive, setIsActive] = React.useState(isPublicPlugin);
  const { user, token } = useAuthStore();
  const settings = useSettingsStore((state) => state.settings);

  React.useEffect(() => {
    if (isPublicPlugin) return undefined;

    let cancelled = false;
    let timer: ReturnType<typeof setInterval> | null = null;

    const resolveAccess = (matched: any, currentUser: any): boolean => {
      if (!matched) return false;
      if (
        allowGuest &&
        (matched.mp_allow_guest ||
          ['site_portal_pro', 'site_portal', 'docs_api', 'model_marketplace'].includes(pluginName))
      ) {
        return true;
      }
      // 内置支付插件的 allowed_levels 是管理员组，用户查账资格由商户绑定决定。
      if ((pluginName === 'merchant_center' || pluginName === 'merchant_pay') && currentUser) return true;
      return isPluginAccessibleForUser(matched, currentUser, { allowGuest, settings });
    };

    const checkPlugin = async () => {
      try {
        // 对齐 Dashboard /metrics/live：瞬时失败静默重试，不打断页面
        // 与 Layout / 各页共用 coalesce，避免刷新重复打 /plugins/active；同时同步最新用户资料以即时生效等级变更
        const placementKey =
          user && pluginName === 'model_marketplace'
            ? 'model_marketplace_nav'
            : user && pluginName === 'docs_api'
              ? 'docs_api_nav'
              : user && pluginName === 'playground_2026'
                ? 'playground_2026_hot'
                : '';
        const [response, syncedUser] = await Promise.all([
          pluginName === 'merchant_center' ? request.get('/plugins/active', { skipErrorHandler: true } as Parameters<typeof request.get>[1]) : fetchActivePlugins() as Promise<any>,
          token ? syncAuthUserProfile().catch(() => null) : Promise.resolve(null),
          placementKey ? fetchPlacementCouponCampaign(placementKey).catch(() => null) : Promise.resolve(null),
        ]);
        if (cancelled) return;
        const plugins: any[] = response?.active_plugins || [];
        const matched = plugins.find((p: any) => p.name === pluginName);
        let ok = resolveAccess(matched, syncedUser ?? user);
        if (ok && (pluginName === 'asset_manager' || pluginName === 'asset_manager_intl')) {
          ok = false;
        }
        setIsActive(ok);
        setPhase(ok ? 'ready' : 'denied');
        if (timer) {
          clearInterval(timer);
          timer = null;
        }
      } catch (e) {
        if (cancelled) return;
        if (isTransientNetworkError(e)) {
          // 网络/编译重启：留在当前路由等待，周期性重试（同 metrics/live 5s）
          setPhase((prev) => (prev === 'ready' ? prev : 'waiting_network'));
          if (!timer) {
            timer = setInterval(() => {
              void checkPlugin();
            }, 5000);
          }
          return;
        }
        // 非瞬时错误仍视为不可用
        setIsActive(false);
        setPhase('denied');
        if (timer) {
          clearInterval(timer);
          timer = null;
        }
      }
    };

    void checkPlugin();
    return () => {
      cancelled = true;
      if (timer) clearInterval(timer);
    };
  }, [pluginName, user, token, allowGuest, isPublicPlugin, settings]);

  if (phase === 'loading' || phase === 'waiting_network') {
    return (
      <div
        style={{
          minHeight: '100vh',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          gap: 12,
          padding: 24,
        }}
      >
        <Spin size="large" />
        <div style={{ fontSize: 13, opacity: 0.65, textAlign: 'center' }}>
          {phase === 'waiting_network'
            ? t('app.connecting_backend', '后端服务连接中，请稍候…')
            : t('common.loading', '加载中...')}
        </div>
      </div>
    );
  }

  if (phase === 'denied' || !isActive) {
    if (!user) {
      return <Navigate to="/login" replace />;
    }
    return <Navigate to="/dashboard" replace />;
  }

  return <>{children}</>;
};

/**
 * UserEndRoute – 用户端根路由守卫
 * 开启站点门户增强版（site_portal_pro）时，精确的 '/' 跳到 /home-pro（若线上已通过静态页直出则不会进入此路由）。
 * 只开了站点门户（非增强版 site_portal）时，精确的 '/' 跳到 /home。
 * 其他子路径（如 /apikeys, /docs 等）仍需登录后才能访问。
 */
const UserEndRoute = () => {
  const { token, user } = useAuthStore();
  const { settings, settingsLoading, fetchSettings } = useSettingsStore();
  const location = useLocation();
  const isRootPath = location.pathname === '/' || location.pathname === '/index.html';
  const [portalHomePath, setPortalHomePath] = useState<string | null>();
  const [checkingSettings, setCheckingSettings] = useState(!settings);

  useEffect(() => {
    if (!isRootPath || settings) { setCheckingSettings(false); return; }
    let active = true;
    void fetchSettings().finally(() => { if (active) setCheckingSettings(false); });
    return () => { active = false; };
  }, [fetchSettings, isRootPath, settings]);

  useEffect(() => {
    if (!isRootPath) { setPortalHomePath(undefined); return; }
    let cancelled = false;
    fetchActivePlugins()
      .then((res: any) => {
        if (cancelled) return;
        const active: any[] = res?.active_plugins || [];
        if (active.some((p: any) => p.name === 'model_market_home')) {
          setPortalHomePath('model_market_home');
        } else if (active.some((p: any) => p.name === 'site_portal_pro')) {
          const guardKey = '__tb_portal_root_reload__';
          const last = Number(sessionStorage.getItem(guardKey) || '0');
          if (!last || Date.now() - last > 3000) {
            sessionStorage.setItem(guardKey, String(Date.now()));
            setPortalHomePath(location.pathname);
          } else {
            setPortalHomePath('/home-pro');
          }
        } else if (active.some((p: any) => p.name === 'site_portal')) {
          setPortalHomePath('/home');
        } else {
          setPortalHomePath(null);
        }
      })
      .catch(() => { if (!cancelled) setPortalHomePath(null); });
    return () => { cancelled = true; };
  }, [isRootPath, location.pathname]);

  // 平台根路径渲染行情首页，两个旧门户仍使用各自的后端页面。
  if (isRootPath && settings && !settings.merchant_domain && portalHomePath) {
    if (portalHomePath === 'model_market_home') return <ModelMarketHome key={token || 'guest'} />;
    window.location.replace(`${portalHomePath}${location.search}${location.hash}`);
    return null;
  }
  // 精确 '/' 路径，仍在检测中 → 展示加载态避免空白闪烁
  if (isRootPath && ((!settings && checkingSettings) || (!settings?.merchant_domain && portalHomePath === undefined))) {
    return (
      <div style={{ display: 'flex', height: '100vh', alignItems: 'center', justifyContent: 'center' }}>
        <Spin size="large" />
      </div>
    );
  }
  const adminPath = settings && !settings.merchant_domain ? (settings.site?.admin_path || '').trim() : '';
  // 非根路径或门户未启用 → 走常规鉴权逻辑（保留原始目标路径如 /teams/join?code=... 供登录后自动回跳）
  if (!token) return <Navigate to={buildLoginRedirectPath(location.pathname, location.search, location.hash)} replace />;
  if (user?.role === 'admin') {
    if (settingsLoading && !adminPath) {
      return (
        <div style={{ display: 'flex', height: '100vh', alignItems: 'center', justifyContent: 'center' }}>
          <Spin size="large" />
        </div>
      );
    }
    if (adminPath) return <Navigate to={`/${adminPath}/dashboard`} replace />;
    return <Navigate to="/login" replace />;
  }
  return <DashboardLayout isUserEnd={true} />;
};

/** 平台门户和管理后台都需要等域名识别完成，避免浏览器缓存的后台路径绕过检查。 */
const MerchantPortalGuard: React.FC<React.PropsWithChildren> = ({ children }) => {
  const { t } = useTranslation();
  const { settings, fetchSettings } = useSettingsStore();
  const isAdmin = useAuthStore((state) => state.user?.role === 'admin');
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (settings) return;
    let active = true;
    void fetchSettings().finally(() => {
      if (active && !useSettingsStore.getState().settings) setFailed(true);
    });
    return () => { active = false; };
  }, [settings, fetchSettings]);
  // 切换登录态会暂时清空设置。管理员在 /login 会跳回后台，加载失败时提供重试以免循环跳转。
  if (!settings && !failed) return <Spin size="large" />;
  if (!settings && isAdmin) {
    return <Result status="error" title={t('error_boundary.title')} extra={<Button onClick={() => window.location.reload()}>{t('error_boundary.reload')}</Button>} />;
  }
  if (!settings || settings.merchant_domain) return <Navigate to="/login" replace />;
  return <>{children}</>;
};

/** SPA 路由变化时再次捕获 aff/team（覆盖 /promo、/register、站内跳转） */
const InviteParamCapture: React.FC = () => {
  const location = useLocation();
  useEffect(() => {
    captureInviteFromSearch(location.search);
  }, [location.search]);
  return null;
};

/** 旧门户文档地址 /home-pro/docs、/home-pro/guide 转到 /home-pro/devdocs，避免和站点 API 文档 /docs 挤在同一段路径上。 */
const PortalGuideLegacyRedirect: React.FC = () => {
  const { pathname, search, hash } = useLocation();
  const next = pathname.replace(/^\/home-pro\/(?:docs|guide)(?=\/|$)/, '/home-pro/devdocs');
  return <Navigate to={`${next}${search}${hash}`} replace />;
};

/** 卡池模式隐蔽 404 页：标准静态 404 外观，无任何品牌名、Logo、链接或管理入口线索 */
const StealthNotFoundPage: React.FC = () => {
  useEffect(() => {
    document.title = '404 Not Found';
  }, []);
  return (
    <div
      style={{
        minHeight: '100vh',
        background: '#ffffff',
        color: '#000000',
        fontFamily: 'serif',
        padding: '16px 8px',
        boxSizing: 'border-box',
      }}
    >
      <div style={{ textAlign: 'center' }}>
        <h1 style={{ fontSize: 32, fontWeight: 700, margin: '20px 0 18px' }}>404 Not Found</h1>
      </div>
      <hr style={{ border: 0, borderTop: '1px solid #808080', margin: '0 auto' }} />
    </div>
  );
};

/**
 * 卡池模式全站路由守卫（位于 AdminSetupGate 内层，不影响全新安装初始化）：
 * - 放行已验证的管理后台路由 `/${verifiedAdminPath}*`；
 * - 放行管理后台刚触发的一次性代入交接 `/login?impersonate=1&handoff=imp_handoff_*`；
 * - 放行当前标签页已持有经服务端验活的管理员代入会话访问用户端控制台；
 * - 其余所有访客与路径（含 `/`、`/login`、`/register`、`/docs`、`/models`、`/home*` 等）统一渲染标准隐蔽 404 页。
 */
const SiteModeGate: React.FC<{ verifiedAdminPath: string; children: React.ReactNode }> = ({
  verifiedAdminPath,
  children,
}) => {
  const { settings } = useSettingsStore();
  const { user } = useAuthStore();
  const location = useLocation();

  if (!isCardPoolMode(settings)) {
    return <>{children}</>;
  }

  const pathname = location.pathname;
  const inAdminRoute = Boolean(
    verifiedAdminPath &&
      (pathname === `/${verifiedAdminPath}` || pathname.startsWith(`/${verifiedAdminPath}/`)),
  );
  if (inAdminRoute) {
    return <>{children}</>;
  }

  const params = new URLSearchParams(location.search);
  const rawHandoff = params.get('handoff');
  const isImpersonateHandoff =
    pathname === '/login' &&
    params.get('impersonate') === '1' &&
    Boolean(rawHandoff && rawHandoff.startsWith('imp_handoff_'));
  if (isImpersonateHandoff) {
    return <>{children}</>;
  }

  if (isAdminImpersonatedSession(user)) {
    if (pathname === '/' || pathname === '/index.html' || pathname === '/login' || pathname === '/register' || pathname === '/forgot-password') {
      return <Navigate to="/apikeys" replace />;
    }
    return <>{children}</>;
  }

  return <StealthNotFoundPage />;
};

const App: React.FC = () => {
  const { settings, settingsLoading, fetchSettings } = useSettingsStore();
  const token = useAuthStore((s) => s.token);
  // 仅以服务端本次返回的非空 admin_path 作为唯一权威路由，绝不回退 stale localStorage 或默认 admin1688
  const verifiedAdminPath =
    settings && !settings.merchant_domain ? (settings.site?.admin_path || '').trim() : '';
  const { i18n } = useTranslation();

  useEffect(() => {
    // Attempt to map zh to zh-CN for better semantics, otherwise use the exact i18n language
    document.documentElement.lang = i18n.language === 'zh' ? 'zh-CN' : (i18n.language || 'en');
  }, [i18n.language]);

  // 首屏同步捕获 URL 邀请参数，保证 Register/Login 首渲可读到存储
  React.useMemo(() => {
    captureInviteFromSearch();
  }, []);

  useEffect(() => {
    void fetchSettings(true);
  }, [fetchSettings, token]);

  // 登录状态下刷新任意页面（含创作中心、模型广场、文档等独立路由）均同步最新用户资料与等级
  useEffect(() => {
    if (!token || isAwaitingFreshSetup()) return;
    void syncAuthUserProfile().catch(() => {});
  }, [token]);

  return (
    <Router future={{ v7_startTransition: true, v7_relativeSplatPath: true }}>
      <InviteParamCapture />
      {!isCardPoolMode(settings) && (
        <React.Suspense fallback={null}>
          <MarketingGamePopupHost />
        </React.Suspense>
      )}
      <React.Suspense fallback={<div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', height: '100vh' }}><Spin size="large" /></div>}>
        <AdminSetupGate>
        <SiteModeGate verifiedAdminPath={verifiedAdminPath}>
        <Routes>
        {/* Public Routes */}
        <Route path="/login" element={<Login />} />
        <Route path="/register" element={<Register />} />
        <Route path="/merchant-center/login" element={<Navigate to="/login?redirect=%2Fmerchant-center" replace />} />
        <Route path="/merchant-center/register" element={<Navigate to="/register?redirect=%2Fmerchant-center" replace />} />
        <Route path="/merchant-center/*" element={<Navigate to="/merchant-application" replace />} />
        <Route path="/forgot-password" element={<ForgotPassword />} />
        <Route path="/legal/:type" element={<LegalPage />} />
        <Route
          path="/offers/cards/:campaignId"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="marketing_membership">
                <CardsOffersPage />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/offers/hsite/:campaignId"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="marketing_membership">
                <HSiteOffersPage />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/offers/isite/:campaignId"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="marketing_membership">
                <ISiteOffersPage />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/offers/tke/:campaignId"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="marketing_membership">
                <TkeOffersPage />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/offers/tkecoupon/:campaignId"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="marketing_membership">
                <TkeCouponOffersPage />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/offers/:campaignId"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="marketing_membership">
                <CampaignRouteRedirect />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/credits"
          element={
            <PrivateRoute userOnly>
              <PluginRoute pluginName="marketing_membership">
                <CreditsTiers />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/orders/checkout/:planId"
          element={
            <PrivateRoute userOnly>
              <PluginRoute pluginName="marketing_membership">
                <OrderDetail />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/orders/:orderNo"
          element={
            <PrivateRoute userOnly>
              <OrderDetail />
            </PrivateRoute>
          }
        />
        <Route path="/promo/:slug" element={<ThemePromoLanding />} />

        <Route
          path="/playground"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="playground">
                <PlaygroundHome />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        <Route
          path="/playground/:projectId"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="playground">
                <Playground />
              </PluginRoute>
            </PrivateRoute>
          }
        />
        {/* 创作中心 2026 统一路由架构：
            1. 顶部使用唯一的 PrivateRoute + PluginRoute 保护，子路径切换无需重复鉴权重载
            2. 首页常驻外壳（PlaygroundHome2026）作为所有子 Tab 的共享实例，包含粒子背景、左侧侧栏与顶栏
            3. 切换图片/视频/聊天/工作流等子 Tab 时，仅平滑切换内部工作区，外壳绝不卸载、不闪屏、不丢失菜单与状态
        */}
        <Route
          path="/playground-2026"
          element={
            <PrivateRoute>
              <PluginRoute pluginName="playground_2026">
                <Outlet />
              </PluginRoute>
            </PrivateRoute>
          }
        >
          <Route index element={<Navigate to="/playground-2026/home" replace />} />

          {/* 快捷与历史路径兼容跳转 */}
          <Route path="images/generate" element={<Navigate to="/playground-2026/images" replace />} />
          <Route path="generate-image" element={<Navigate to="/playground-2026/images" replace />} />
          <Route path="videos/generate" element={<Navigate to="/playground-2026/videos" replace />} />
          <Route path="generate-video" element={<Navigate to="/playground-2026/videos" replace />} />
          <Route path="audio" element={<Navigate to="/playground-2026/audios" replace />} />
          <Route path="audios/generate" element={<Navigate to="/playground-2026/audios" replace />} />
          <Route path="resources/works" element={<Navigate to="/playground-2026/assets/works" replace />} />
          <Route path="resources/uploads" element={<Navigate to="/playground-2026/assets/uploads" replace />} />
          <Route path="resources/favorites" element={<Navigate to="/playground-2026/assets/favorites" replace />} />
          <Route path="resources/albums/:albumId" element={<Playground2026WorksAlbumRedirect />} />
          <Route path="works" element={<Navigate to="/playground-2026/assets/works" replace />} />
          <Route path="works/favorites" element={<Navigate to="/playground-2026/assets/favorites" replace />} />
          <Route path="works/albums/:albumId" element={<Playground2026WorksAlbumRedirect />} />
          <Route path="projects" element={<Navigate to="/playground-2026/workflows" replace />} />
          <Route path="projects/:projectId" element={<Navigate to="/playground-2026/workflows" replace />} />

          {/* 独立全屏画布编辑页（无需常驻首页外壳） */}
          <Route path="workflows/create" element={<WorkflowCreateBootstrap2026 />} />
          <Route path="workflows/:workflowId" element={<Playground2026 />} />

          {/* 创作中心首页常驻外壳：所有子 Tab 共享同一实例，切换时不卸载、不闪屏、不丢失菜单。
              子路径只匹配地址，页面由外壳按地址切换。element 显式为 null，避免叶子路由没有组件的警告。 */}
          <Route element={<PlaygroundHome2026 />}>
            <Route path="home" element={null} />
            <Route path="images" element={null} />
            <Route path="videos" element={null} />
            <Route path="video-enhance" element={null} />
            <Route path="audios" element={null} />
            <Route path="chats" element={null} />
            <Route path="chats/:conversationId" element={null} />
            <Route path="skills" element={null} />
            <Route path="skills/:skillId" element={null} />
            <Route path="workflows" element={null} />
            <Route path="mcp" element={null} />
            <Route path="assets/all" element={null} />
            <Route path="assets/works" element={null} />
            <Route path="assets/uploads" element={null} />
            <Route path="assets/favorites" element={null} />
            <Route path="assets/albums/:albumId" element={null} />
          </Route>

          {/* 兼容旧路径 /playground-2026/:projectId */}
          <Route path=":projectId" element={<Playground2026LegacyRedirect />} />
        </Route>

        {/* Model Marketplace Routes (Full Screen, Independent) — 共享同一实例，支持 /models/:mid/:modelId... 规范组合路由 */}
        <Route
          path="/models/*"
          element={
            <PluginRoute pluginName="model_marketplace" allowGuest={true}>
              <ModelMarketplace />
            </PluginRoute>
          }
        />
        {/* 历史门户模型路径统一收敛重定向至顶级 /models*，消除重复模块与多入口收录 */}
        <Route path="/home/models" element={<LegacyPortalModelsRedirect />} />
        <Route path="/home/models/*" element={<LegacyPortalModelsRedirect />} />
        <Route path="/home-pro/models" element={<LegacyPortalModelsRedirect />} />
        <Route path="/home-pro/models/*" element={<LegacyPortalModelsRedirect />} />
        <Route path="/home-pro/model/*" element={<LegacyPortalModelsRedirect />} />

        {/* API 教程：仅绑定 docs_api，与 site_portal_pro 数据源解耦 */}
        <Route path="/home/docs" element={<LegacyHomeDocsRedirect />} />
        <Route path="/home/docs/*" element={<LegacyHomeDocsRedirect />} />
        <Route
          path="/docs"
          element={
            <PluginRoute pluginName="docs_api" allowGuest={true}>
              <RelayAPI apiPrefix="/plugins/docs-api" />
            </PluginRoute>
          }
        />
        <Route
          path="/docs/:id"
          element={
            <PluginRoute pluginName="docs_api" allowGuest={true}>
              <RelayAPI apiPrefix="/plugins/docs-api" />
            </PluginRoute>
          }
        />
        <Route
          path="/docs/:category/:id"
          element={
            <PluginRoute pluginName="docs_api" allowGuest={true}>
              <RelayAPI apiPrefix="/plugins/docs-api" />
            </PluginRoute>
          }
        />
        <Route
          path="/docs/:lang/:category/:id"
          element={
            <PluginRoute pluginName="docs_api" allowGuest={true}>
              <RelayAPI apiPrefix="/plugins/docs-api" />
            </PluginRoute>
          }
        />

        {/* 高级门户文档：/home-pro/devdocs，与站点 API 文档 /docs 分开 */}
        <Route
          path="/home-pro/devdocs"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalDocsViewer /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/home-pro/devdocs/:id"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalDocsViewer /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/home-pro/devdocs/:category/:id"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalDocsViewer /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/devdocs"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalDocsViewer baseRoute="/devdocs" /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/devdocs/:id"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalDocsViewer baseRoute="/devdocs" /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/devdocs/:category/:id"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalDocsViewer baseRoute="/devdocs" /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route path="/home-pro/docs" element={<PortalGuideLegacyRedirect />} />
        <Route path="/home-pro/docs/*" element={<PortalGuideLegacyRedirect />} />
        <Route path="/home-pro/guide" element={<PortalGuideLegacyRedirect />} />
        <Route path="/home-pro/guide/*" element={<PortalGuideLegacyRedirect />} />

        {/* 站点门户增强版：博客资讯 (Blog) */}
        <Route
          path="/home-pro/blog"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalBlogViewer /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/home-pro/blog/:id"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalBlogViewer /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/blog"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalBlogViewer baseRoute="/blog" /></MerchantPortalGuard>
            </PluginRoute>
          }
        />
        <Route
          path="/blog/:id"
          element={
            <PluginRoute pluginName="site_portal_pro" allowGuest={true}>
              <MerchantPortalGuard><PortalBlogViewer baseRoute="/blog" /></MerchantPortalGuard>
            </PluginRoute>
          }
        />

        {/* User End Routes (Default) */}
        <Route path="/index.html" element={<UserEndRoute />} />
        <Route
          path="/"
          element={<UserEndRoute />}
        >
          {/* index 由 UserEndRoute 处理：门户启用 → /home，否则 → /login */}
          <Route index element={<Dashboard />} />
          <Route path="dashboard" element={<Dashboard />} />
          <Route path="merchant-application" element={<PluginRoute pluginName="merchant_center"><MerchantCenter key={token} /></PluginRoute>} />
          <Route path="dashboard/model-distribution" element={<ModelDistribution30dPage />} />
          <Route path="apikeys" element={<Tokens />} />
          <Route path="tokens" element={<Navigate to="/apikeys" replace />} />
          <Route path="logs" element={<Logs />} />
          <Route path="logs/:logType" element={<Logs />} />
          <Route path="task-logs" element={<TaskLogs />} />
          <Route path="task-logs/:logType" element={<TaskLogs />} />
          <Route path="teams" element={<TeamsPage />} />
          <Route path="teams/:id/manage" element={<TeamManagePage />} />
          <Route path="my-team" element={<MyTeamPage />} />
          <Route path="teams/join" element={<JoinTeam />} />

          <Route path="wallet" element={<Wallet />} />
          <Route path="credits/records" element={<CouponRecords />} />
          <Route path="orders" element={<MyOrders />} />
          <Route path="merchant-pay" element={<PluginRoute pluginName="merchant_pay"><MerchantCollections key={token} /></PluginRoute>} />
          <Route path="tickets" element={<PluginRoute pluginName="support_tickets"><MyTickets /></PluginRoute>} />
          <Route path="affiliate" element={<Navigate to="/wallet?tab=referrals" replace />} />
          <Route path="assets" element={<PluginRoute pluginName="asset_manager"><UserAssets key="asset_manager" pluginNs="asset_manager" /></PluginRoute>} />
          <Route path="assets-intl" element={<PluginRoute pluginName="asset_manager_intl"><UserAssets key="asset_manager_intl" pluginNs="asset_manager_intl" /></PluginRoute>} />
          <Route path="files" element={<PluginRoute pluginName="file_library"><FileLibraryPage /></PluginRoute>} />
          <Route path="advanced-marketing" element={<PluginRoute pluginName="team_marketing"><AdvancedMarketing /></PluginRoute>} />
          <Route path="advanced-marketing/model-usage" element={<PluginRoute pluginName="team_marketing"><ReferralModelUsagePage /></PluginRoute>} />

          <Route path="ark-video-monitor" element={<PluginRoute pluginName="volcengine_ark_monitor"><ArkUserDashboard /></PluginRoute>} />
          <Route path="hosting" element={<PluginRoute pluginName="api_hosting"><HostingConsolePage /></PluginRoute>} />
          <Route path="hosting/:section" element={<PluginRoute pluginName="api_hosting"><HostingConsolePage /></PluginRoute>} />
          <Route path="profile" element={<Profile />} />
          <Route path="invoices" element={<Invoices />} />
          <Route path="profile/invoices" element={<Navigate to="/invoices" replace />} />
        </Route>

        {/* System End Routes：仅在服务端确认安全地址有效时挂载，彻底阻断旧地址与默认 admin1688 缓存残留 */}
        {verifiedAdminPath && (
        <Route path={`/${verifiedAdminPath}`} element={<MerchantPortalGuard><Outlet /></MerchantPortalGuard>}>
          <Route index element={<AdminLogin />} />
          <Route
            element={
              <PrivateRoute adminOnly={true}>
                <DashboardLayout isUserEnd={false} />
              </PrivateRoute>
            }
          >
            <Route path="dashboard" element={<Dashboard />} />
            <Route path="dashboard/model-distribution" element={<ModelDistribution30dPage />} />
            <Route path="docs" element={<RelayAPI apiPrefix="/plugins/docs-api" />} />
            <Route path="docs/:id" element={<RelayAPI apiPrefix="/plugins/docs-api" />} />
            <Route path="docs/:category/:id" element={<RelayAPI apiPrefix="/plugins/docs-api" />} />
            <Route path="channel-configs" element={<ChannelConfigs />} />
            <Route path="channel-configs/system/:systemKey" element={<ChannelConfigs />} />
            <Route path="channels" element={<Channels />} />
            <Route path="channels/new" element={<Channels />} />
            <Route path="channels/edit/:id" element={<Channels />} />
            <Route path="channels/model-display" element={<ModelChannelsDisplay />} />
            <Route path="channels/:id/analysis" element={<ChannelTest />} />
            <Route path="channels/test/:id" element={<ChannelAnalysisLegacyRedirect />} />
            <Route path="models" element={<Models />} />
            <Route path="models/new" element={<Models />} />
            <Route path="models/edit/:id" element={<Models />} />
            <Route path="models/library/edit/:id" element={<Models />} />
            <Route path="forward-rules" element={<ForwardRules />} />
            <Route path="forward-rules/new" element={<ForwardRules />} />
            <Route path="forward-rules/edit/:id" element={<ForwardRules />} />
            <Route path="billing-rules" element={<BillingRules />} />
            <Route path="billing-rules/new" element={<BillingRules />} />
            <Route path="billing-rules/edit/:id" element={<BillingRules />} />
            <Route path="apikeys" element={<Tokens />} />
            <Route path="tokens" element={<Navigate to="../apikeys" replace />} />

            <Route path="logs" element={<Logs />} />
            <Route path="logs/:logType" element={<Logs />} />
            <Route path="task-logs" element={<TaskLogs />} />
            <Route path="task-logs/:logType" element={<TaskLogs />} />
            <Route path="plugins" element={<PluginsList />} />
            <Route path="plugins/:name/config" element={<PluginConfig />} />
            <Route path="plugins/marketing_membership/plans/:planId" element={<PlanEdit />} />
            <Route path="plugins/marketing_membership/campaigns/:campaignId" element={<MarketingMembershipCampaignEdit />} />
            <Route path="plugins/marketing_games/campaigns/:campaignId" element={<MarketingGameCampaignEdit />} />

            <Route path="redemptions" element={<Redemptions />} />
            <Route path="redemptions/new" element={<RedemptionGenerate />} />
            <Route path="users/analytics" element={<UserAnalytics />} />
            <Route path="users/analytics/usage" element={<UserModelUsage />} />
            <Route path="users/analytics/model-customers" element={<ModelTopCustomers />} />
            <Route path="users/analytics/arrears" element={<DailyArrearsUsers />} />
            <Route path="users/:userId/invoices" element={<UserInvoices />} />
            <Route element={<UserListRoute />}>
              <Route path="users" element={<Users />} />
              <Route path="users/:actionId" element={<Users />} />
              <Route path="users/:actionId/:tab" element={<Users />} />
              <Route path="users/edit/:actionId" element={<Users />} />
              <Route path="users/edit/:actionId/:tab" element={<Users />} />
            </Route>
            <Route path="admins" element={<Users />} />
            <Route path="admins/:actionId" element={<Users />} />
            <Route path="admins/:actionId/:tab" element={<Users />} />
            <Route path="admins/edit/:actionId" element={<Users />} />
            <Route path="admins/edit/:actionId/:tab" element={<Users />} />
            <Route path="user-levels" element={<UserLevelCenter />} />
            <Route path="user-levels/:actionId" element={<UserLevelEdit />} />
            <Route path="admin-groups" element={<UserLevelCenter />} />
            <Route path="admin-groups/:actionId" element={<AdminGroupEdit />} />
            <Route path="finance/recharges" element={<RechargeRecords />} />
            <Route path="finance/gifts" element={<GiftRecords />} />
            <Route path="finance/commissions" element={<CommissionRecords />} />
            <Route path="finance/orders" element={<OrderDetails />} />
            <Route path="finance/purchase-orders" element={<PurchaseOrders />} />
            <Route path="finance/invoices" element={<InvoiceAudit />} />
            <Route path="finance/analysis" element={<FinanceDataAnalysis />} />
            <Route path="settings" element={<Settings />} />
            <Route path="payment-settings" element={<PaymentSettings />} />
            <Route path="message-notification" element={<MessageNotification />} />
            <Route path="oauth-settings" element={<OAuthSettings />} />
            <Route path="marketing/registration-gifts" element={<RegistrationGifts />} />
            <Route path="marketing/announcements" element={<Announcements />} />
            <Route path="marketing/token-marketing" element={<TokenMarketing />} />
            <Route path="about" element={<SystemAbout />} />
          </Route>
        </Route>
        )}

        {/* Fallback：settings 刷新过渡期间先等待，避免刚登录/切入口时误跳首页 */}
        <Route
          path="*"
          element={
            settingsLoading ? (
              <div style={{ display: 'flex', height: '100vh', alignItems: 'center', justifyContent: 'center' }}>
                <Spin size="large" />
              </div>
            ) : (
              <Navigate to="/" replace />
            )
          }
        />
        </Routes>
        </SiteModeGate>
        </AdminSetupGate>
      </React.Suspense>
    </Router>
  );
};

export default App;

