/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useLayoutEffect, useRef, useCallback, useMemo } from 'react';
import { getAnnouncementLabel, getAnnouncementDisplayTime } from '../utils/announcement';
import {
  parseNotificationPreferences,
  shouldShowWebNotifications,
  maybeShowBrowserPush,
} from '../utils/notificationPrefs';
import { ArrowUp, CheckCheck, Maximize2, Sidebar as SidebarIcon, Terminal } from 'lucide-react';
import { fetchConsoleBootstrap } from '../utils/consoleBootstrap';
import { isPluginAccessibleForUser, peekActivePlugins } from '../utils/activePlugins';
import {
  fetchAdminPlugins,
  peekAdminPlugins,
  subscribeAdminPluginsChange,
  selectAdminSidebarPlugins,
  adminSidebarPluginLabel,
  adminSidebarPluginHref,
} from '../utils/adminPlugins';
import { persistUserLanguagePreference, LANG_NAME_MAP } from '../utils/language';
import { implementedLanguages } from '../i18n';
import useSettingsStore, { merchantPayMenu } from '../store/settings';
import { isAdminImpersonatedSession, isCardPoolMode, isSiteMaintenanceMode } from '../utils/siteMode';
import { hasAdminChildMenuPermission } from '../constants/adminMenuPermissions';
import ErrorBoundary from '../components/ErrorBoundary';
import { Layout, Menu, Button, Typography, ConfigProvider, theme, Grid } from 'antd';
import {
  DashboardOutlined,
  ControlOutlined,
  KeyOutlined,
  BarsOutlined,
  GiftOutlined,
  TeamOutlined,
  MenuUnfoldOutlined,
  MenuFoldOutlined,
  GlobalOutlined,
  LogoutOutlined,
  AppstoreOutlined,
  SettingOutlined,
  WalletOutlined,
  UserOutlined,
  NotificationOutlined,
  HistoryOutlined,
  ScheduleOutlined,
  RocketOutlined,
  PictureOutlined,
  FolderOpenOutlined,
  ExperimentOutlined,
  InfoCircleOutlined,
  ShopOutlined,
  SunOutlined,
  MoonOutlined,

  VideoCameraOutlined,
  SafetyCertificateOutlined,
  RightOutlined,
  SoundOutlined,
  FileTextOutlined,
  ShoppingOutlined,
  AccountBookOutlined,
} from '@ant-design/icons';

import { Link, useLocation, useNavigate, Outlet } from 'react-router-dom';
import request from '../utils/request';
import {
  TEAM_CONTEXT_UPDATED_EVENT,
  exitTeamMemberView,
  fetchTeamContext,
  notifyTeamContextUpdated,
} from '../utils/teamContext';
import { Eye, LogOut } from 'lucide-react';
import {
  couponCampaignPath,
  fetchPlacementCouponCampaign,
  offerReturnState,
  peekPlacementCouponCampaign,
  prefetchNavCouponCampaigns,
} from '../pages/Credits/storefront/path';
import { useTranslation } from 'react-i18next';
import { Dropdown, Modal, message, Popover, Avatar, Divider, Drawer, Badge, Tooltip, Checkbox, Spin, Alert } from 'antd';
import type { MenuProps } from 'antd';
import type { Announcement, Plugin, User } from '../types';
import useAuthStore from '../store/auth';
import { normalizeTitleHref } from './AuthLayout';
import { useThemeStore } from '../store/theme';
import UserAvatarMenu from '../components/UserAvatarMenu';
import UserSettingsModal from '../components/UserSettingsModal';
import AdminSecurityModal from '../components/AdminSecurityModal';
import useUserSettingsModalStore from '../store/userSettingsModal';
import BindPromptModal from '../components/BindPromptModal';
import AnnouncementPopupModal from '../components/AnnouncementPopupModal';
import ConsoleNotificationFeed, { type ConsoleTeamInvite } from '../components/ConsoleNotificationFeed';
import TotpNoticeBanner from '../components/TotpNoticeBanner';
import { useWorkspaceZoneEntering } from '../store/workspaceTransition';
import { getAntdThemeTokens, getSiderMenuTokens } from '../theme/tokens';

const { Header, Sider, Content } = Layout;
const { Title } = Typography;
const { useBreakpoint } = Grid;

// 折叠侧栏二级菜单弹窗定位：在上下翻转（adjustY）基础上启用 shiftY/shiftX 视口钳位，
// 避免图标位于中部或短视口时弹窗顶出/底出屏幕导致首尾菜单项不可点
const SIDER_SUBMENU_PLACEMENTS = {
  rightTop: {
    points: ['tl', 'tr'],
    overflow: { adjustX: 1, adjustY: 1, shiftX: true, shiftY: true },
  },
  rightBottom: {
    points: ['bl', 'br'],
    overflow: { adjustX: 1, adjustY: 1, shiftX: true, shiftY: true },
  },
  leftTop: {
    points: ['tr', 'tl'],
    overflow: { adjustX: 1, adjustY: 1, shiftX: true, shiftY: true },
  },
  leftBottom: {
    points: ['br', 'bl'],
    overflow: { adjustX: 1, adjustY: 1, shiftX: true, shiftY: true },
  },
};

interface DashboardLayoutProps {
  isUserEnd?: boolean;
}

/** 只比较会改变侧栏可见性的字段，避免 bootstrap 回包后整表重绘 */
function userPluginMenuSignature(list: any[]): string {
  return list
    .map((p) => `${p?.name}\0${p?.allowed_levels}\0${p?.mp_allow_guest ? 1 : 0}\0${p?.mp_allowed_admin_levels ?? ''}\0${p?.user_asset_menu_enabled ? 1 : 0}`)
    .sort()
    .join('\n');
}

function adminPluginMenuSignature(list: Plugin[]): string {
  return list
    .map((p) => `${p.name}\0${p.is_enabled}\0${p.show_in_admin_menu ?? ''}\0${p.admin_menu_sort ?? ''}\0${p.admin_menu_title ?? ''}\0${p.admin_menu_default_tab ?? ''}`)
    .sort()
    .join('\n');
}

/** 用户端「账户中心」定制菜单图标（账户卡片 + 账号信息线） */
const AccountCenterMenuIcon: React.FC<{ style?: React.CSSProperties }> = ({ style }) => (
  <span
    role="img"
    aria-label="account-center"
    className="anticon anticon-account-center"
    style={{ fontSize: '18px', display: 'inline-flex', alignItems: 'center', justifyContent: 'center', ...style }}
  >
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <rect x="2.5" y="4.5" width="19" height="15" rx="3" />
      <circle cx="8.5" cy="10.2" r="2.1" fill="currentColor" fillOpacity="0.16" />
      <path d="M5.4 15.8c.45-1.75 1.65-2.6 3.1-2.6s2.65.85 3.1 2.6" />
      <path d="M14.3 10.2h4.2" />
      <path d="M14.3 14.2h3.1" />
    </svg>
  </span>
);

/** 用户端账户中心「我的钱包」定制菜单图标 */
const WalletMenuIcon: React.FC<{ style?: React.CSSProperties }> = ({ style }) => (
  <span
    role="img"
    aria-label="wallet"
    className="anticon anticon-wallet"
    style={{ fontSize: '18px', display: 'inline-flex', alignItems: 'center', justifyContent: 'center', ...style }}
  >
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M5 7.5V5.2A1.7 1.7 0 0 1 6.7 3.5h10.6A1.7 1.7 0 0 1 19 5.2v2.3" strokeWidth="1.6" />
      <rect x="2.5" y="7.5" width="19" height="13" rx="2.5" />
      <path d="M15 11.2h4.5a2 2 0 0 1 2 2v1.6a2 2 0 0 1-2 2H15a1.2 1.2 0 0 1-1.2-1.2v-3.2a1.2 1.2 0 0 1 1.2-1.2z" fill="currentColor" fillOpacity="0.16" />
      <circle cx="17.6" cy="14" r="1.15" fill="currentColor" />
    </svg>
  </span>
);

/** 用户端账户中心「卡券订阅」定制菜单图标 */
const CouponSubscriptionMenuIcon: React.FC<{ style?: React.CSSProperties }> = ({ style }) => (
  <span
    role="img"
    aria-label="coupon-subscription"
    className="anticon anticon-coupon-subscription"
    style={{ fontSize: '18px', display: 'inline-flex', alignItems: 'center', justifyContent: 'center', ...style }}
  >
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M2.5 8A2.5 2.5 0 0 1 5 5.5h2.5a1.5 1.5 0 0 0 3 0h8.5A2.5 2.5 0 0 1 21.5 8v8A2.5 2.5 0 0 1 19 18.5h-8.5a1.5 1.5 0 0 0-3 0H5A2.5 2.5 0 0 1 2.5 16Z" />
      <path d="M9 7.5v9" strokeDasharray="1.8 1.8" strokeWidth="1.5" />
      <path d="M6.8 10l-1.8 4M4.8 10.2h.01M6.8 13.8h.01" strokeWidth="1.5" />
      <path d="M15.5 8.5c0 1.9-1.3 3.5-3.5 3.5 2.2 0 3.5 1.6 3.5 3.5 0-1.9 1.3-3.5 3.5-3.5-2.2 0-3.5-1.6-3.5-3.5z" fill="currentColor" fillOpacity="0.2" strokeWidth="1.2" />
    </svg>
  </span>
);

/** 用户端「团队空间」定制菜单图标（多空间层叠卡片 + 团队成员协作） */
const TeamSpaceMenuIcon: React.FC<{ style?: React.CSSProperties }> = ({ style }) => (
  <span
    role="img"
    aria-label="team-space"
    className="anticon anticon-team-space"
    style={{ fontSize: '18px', display: 'inline-flex', alignItems: 'center', justifyContent: 'center', ...style }}
  >
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M6.2 6V4.6A1.6 1.6 0 0 1 7.8 3h8.4a1.6 1.6 0 0 1 1.6 1.6V6" strokeWidth="1.6" />
      <rect x="2.5" y="6" width="19" height="14.5" rx="3" />
      <circle cx="9.3" cy="11.5" r="2.15" fill="currentColor" fillOpacity="0.18" />
      <path d="M5.5 20.4c.45-2.25 1.9-3.5 3.8-3.5s3.35 1.25 3.8 3.5" />
      <circle cx="15.9" cy="12" r="1.75" />
      <path d="M15.3 17.2c1.55.15 2.75 1.15 3.1 3.2" />
    </svg>
  </span>
);

/** 用户端「高级营销」定制菜单图标（推广扩音器 + 声波辐射） */
const AdvancedMarketingMenuIcon: React.FC<{ style?: React.CSSProperties }> = ({ style }) => (
  <span
    role="img"
    aria-label="advanced-marketing"
    className="anticon anticon-advanced-marketing"
    style={{ fontSize: '18px', display: 'inline-flex', alignItems: 'center', justifyContent: 'center', ...style }}
  >
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3 10.3A1.8 1.8 0 0 1 4.8 8.5H7.8v6H4.8A1.8 1.8 0 0 1 3 12.7v-2.4Z" fill="currentColor" fillOpacity="0.18" />
      <path d="M7.8 8.5 16.8 4.7c.75-.32 1.55.23 1.55 1.05v11.5c0 .82-.8 1.37-1.55 1.05L7.8 14.5V8.5Z" />
      <path d="M5.2 14.5l1.1 4.2a1.1 1.1 0 0 0 1.06.82h.75a1 1 0 0 0 .97-1.25L8.3 14.7" />
      <path d="M20.8 9.2a3.6 3.6 0 0 1 0 4.6" />
    </svg>
  </span>
);

const DashboardLayout: React.FC<DashboardLayoutProps> = ({ isUserEnd = false }) => {
  const { t, i18n } = useTranslation();
  const location = useLocation();
  const navigate = useNavigate();
  const screens = useBreakpoint();
  const [collapsed, setCollapsed] = useState(() => {
    try {
      if (typeof window !== 'undefined' && window.innerWidth <= 576) {
        return true;
      }
      const saved = localStorage.getItem('sidebar_collapsed');
      return saved !== null ? JSON.parse(saved) : false;
    } catch (e) {
      return false;
    }
  });

  useEffect(() => {
    if (screens.xs) {
      setCollapsed(true);
    }
  }, [screens.xs]);

  const handleCollapsedChange = (val: boolean) => {
    setCollapsed(val);
    localStorage.setItem('sidebar_collapsed', JSON.stringify(val));
  };

  const [openKeys, setOpenKeys] = useState<string[]>([]);
  const [showTeamMenu, setShowTeamMenu] = useState(false);
  const [teamInvites, setTeamInvites] = useState<ConsoleTeamInvite[]>([]);
  const [teams, setTeams] = useState<Array<{ id: number; name: string; role?: string }>>([]);
  const [workspaceSwitchOpen, setWorkspaceSwitchOpen] = useState(false);
  const [acceptingInviteId, setAcceptingInviteId] = useState<number | null>(null);


  const { user, logout, setUser, isLoggedIn } = useAuthStore();
  const token = useAuthStore((state) => state.token);
  const [merchantEligibility, setMerchantEligibility] = useState<{ token: typeof token; userId: string | undefined; can_apply: boolean; has_application: boolean } | null>(null);
  useEffect(() => {
    if (!isUserEnd || !token || !user) return;
    let current = true;
    let sequence = 0;
    const userId = user.id;
    const load = () => {
      const requestId = ++sequence;
      setMerchantEligibility(null);
      void request.get('/merchant-center/eligibility', { skipErrorHandler: true } as Parameters<typeof request.get>[1]).then((value) => {
        const eligibility = value as unknown as { can_apply: boolean; has_application: boolean };
        if (current && requestId === sequence && useAuthStore.getState().token === token && useAuthStore.getState().user?.id === userId) setMerchantEligibility({ token, userId, ...eligibility });
      }).catch(() => undefined);
    };
    load();
    window.addEventListener('merchant-application-changed', load);
    return () => { current = false; window.removeEventListener('merchant-application-changed', load); };
  }, [isUserEnd, token, user?.id, location.pathname]);
  const currentTeamId = Number(user?.current_team_id || 0);
  const inTeam = isUserEnd && currentTeamId > 0;
  const isTeamMemberView = isUserEnd && Boolean(user?.team_view_readonly);
  const currentTeam = inTeam
    ? teams.find((item) => Number(item.id) === currentTeamId)
    : undefined;
  const currentTeamName = currentTeam?.name?.trim() || '';
  const currentTeamRole = currentTeam?.role || '';
  const canSwitchWorkspace = isUserEnd && !isTeamMemberView && (teams.length > 0 || inTeam);
  const openWorkspaceSwitch = useCallback(() => {
    if (canSwitchWorkspace) setWorkspaceSwitchOpen(true);
  }, [canSwitchWorkspace]);
  const { themeMode, toggleTheme } = useThemeStore();
  // 复用 App.tsx 中已拉取的 settings store，不再独立调 /settings 接口
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || localStorage.getItem('tokensbyte_admin_path') || 'admin1688';
  const site = settings?.site;
  const siteName = site?.name || 'Tkeapi';
  const siteLogo = site?.logo || '';
  const logoTitleHref = normalizeTitleHref(site?.logo_title_url);
  const goLogoTitle = () => {
    if (!logoTitleHref) return;
    if (logoTitleHref.startsWith('/') || logoTitleHref.startsWith('#') || logoTitleHref.startsWith('?')) {
      navigate(logoTitleHref);
    } else {
      window.location.href = logoTitleHref;
    }
  };
  const siteTitle = site?.title || '';
  const enableMultilingual = site?.enable_multilingual !== false;
  const enableThemeToggle = site?.enable_theme_toggle !== false;
  const supportedLanguages = site?.supported_languages?.length ? site.supported_languages : ['zh', 'en'];
  const agreement = settings?.agreement || null;

  const [announcementsDrawerVisible, setAnnouncementsDrawerVisible] = useState(false);
  const [popoverScrolledDown, setPopoverScrolledDown] = useState(false);
  const [popoverScrollLatestTrigger, setPopoverScrollLatestTrigger] = useState(0);
  const { open: userSettingsOpen, openUserSettingsModal } = useUserSettingsModalStore();
  const [announcements, setAnnouncements] = useState<Announcement[]>([]);
  const [popupAnnouncements, setPopupAnnouncements] = useState<Announcement[]>([]);
  const [popupDismissIds, setPopupDismissIds] = useState<number[]>([]);
  const [popupBrowseMode, setPopupBrowseMode] = useState(false);
  const [popupFocusId, setPopupFocusId] = useState<number | null>(null);
  const [popupFocusTrigger, setPopupFocusTrigger] = useState(0);
  const [popupModalOpen, setPopupModalOpen] = useState(false);
  const readNoticeStorageKey = `console_read_notices_${user?.id || 'guest'}`;
  const [readSetsByKey, setReadSetsByKey] = useState<Record<string, Set<number>>>({});
  const readStoredNoticeSet = useCallback((storageKey: string): Set<number> => {
    try {
      const raw = localStorage.getItem(storageKey);
      if (!raw) return new Set();
      const parsed = JSON.parse(raw);
      return Array.isArray(parsed)
        ? new Set(parsed.filter((v): v is number => typeof v === 'number'))
        : new Set();
    } catch {
      return new Set();
    }
  }, []);
  const readNoticeIds = useMemo(
    () => readSetsByKey[readNoticeStorageKey] ?? readStoredNoticeSet(readNoticeStorageKey),
    [readNoticeStorageKey, readSetsByKey, readStoredNoticeSet],
  );
  const persistReadSet = useCallback((storageKey: string, nextSet: Set<number>) => {
    try {
      const compact = Array.from(nextSet).slice(-200);
      localStorage.setItem(storageKey, JSON.stringify(compact));
    } catch {
      // ignore storage quota errors
    }
  }, []);
  const markNoticeRead = useCallback(
    (id: number) => {
      setReadSetsByKey((prev) => {
        const base = prev[readNoticeStorageKey] ?? readStoredNoticeSet(readNoticeStorageKey);
        if (base.has(id)) return prev;
        const next = new Set(base);
        next.add(id);
        persistReadSet(readNoticeStorageKey, next);
        return { ...prev, [readNoticeStorageKey]: next };
      });
    },
    [persistReadSet, readNoticeStorageKey, readStoredNoticeSet],
  );
  const markAllNoticesRead = useCallback(() => {
    if (!announcements.length) return;
    setReadSetsByKey((prev) => {
      const base = prev[readNoticeStorageKey] ?? readStoredNoticeSet(readNoticeStorageKey);
      let changed = false;
      const next = new Set(base);
      for (const item of announcements) {
        if (!next.has(item.id)) {
          next.add(item.id);
          changed = true;
        }
      }
      if (!changed) return prev;
      persistReadSet(readNoticeStorageKey, next);
      return { ...prev, [readNoticeStorageKey]: next };
    });
  }, [announcements, persistReadSet, readNoticeStorageKey, readStoredNoticeSet]);
  const openNotificationModal = useCallback((focusId?: number) => {
    setAnnouncementsDrawerVisible(false);
    setPopupBrowseMode(true);
    setPopupFocusId(typeof focusId === 'number' ? focusId : null);
    setPopupFocusTrigger((n) => n + 1);
    setPopupModalOpen(true);
  }, []);
  const [bindPromptStatus, setBindPromptStatus] = useState<{ open: boolean; ready: boolean }>(() => ({
    open: false,
    ready: !isUserEnd,
  }));
  const [consolePageReady, setConsolePageReady] = useState(false);
  const dashboardPopupShownRef = useRef(false);
  const bindPromptShownOnDashboardRef = useRef(false);
  const handleBindPromptStatusChange = useCallback((next: { open: boolean; ready: boolean }) => {
    setBindPromptStatus((prev) =>
      prev.open === next.open && prev.ready === next.ready ? prev : next,
    );
    if (next.open) {
      setPopupModalOpen(false);
    }
  }, []);
  const notifyConsolePageReady = useCallback(() => {
    setTimeout(() => {
      setConsolePageReady(true);
    }, 2000);
  }, []);
  const [activePlugins, setActivePlugins] = useState<any[]>(() => peekActivePlugins() ?? []);
  const [collections, setCollections] = useState<{
    token: string; accounts: { app_id: string; name: string; currencies: string[] }[] | null;
  }>();
  const showCollections = isUserEnd && !inTeam && !isTeamMemberView && !!token
    && activePlugins.some(p => p.name === 'merchant_pay');
  const onCollectionsPage = location.pathname === merchantPayMenu.key;
  const merchantAccounts = showCollections && collections?.token === token ? collections.accounts : undefined;
  useEffect(() => {
    if (!showCollections || !token) return;
    let controller: AbortController;
    const load = () => {
      controller?.abort();
      controller = new AbortController();
      const { signal } = controller;
      void request.get<never, NonNullable<typeof merchantAccounts>>('/merchant-pay/accounts', {
        signal, skipErrorHandler: true,
      } as Parameters<typeof request.get>[1]).then(accounts => {
        if (!signal.aborted) setCollections({ token, accounts });
      }).catch(() => {
        if (!signal.aborted) setCollections({ token, accounts: null });
      });
    };
    load();
    window.addEventListener('focus', load);
    return () => { controller.abort(); window.removeEventListener('focus', load); };
  }, [showCollections, token, onCollectionsPage]);
  const outletContextValue = useMemo(() => ({
    merchantAccounts,
    announcements,
    inTeam,
    currentTeamName,
    currentTeamRole,
    canSwitchWorkspace,
    openWorkspaceSwitch,
    notifyConsolePageReady,
    openNotificationModal,
  }), [merchantAccounts, announcements, inTeam, currentTeamName, currentTeamRole, canSwitchWorkspace, openWorkspaceSwitch, notifyConsolePageReady, openNotificationModal]);
  const [ticketUnread, setTicketUnread] = useState(0);
  const [userPluginsReady, setUserPluginsReady] = useState(
    () => !isUserEnd || peekActivePlugins() !== null,
  );
  const [adminPlugins, setAdminPlugins] = useState<Plugin[]>(() => peekAdminPlugins() ?? []);
  const [adminPluginsReady, setAdminPluginsReady] = useState(
    () => isUserEnd || import.meta.env.VITE_ENABLE_PLUGINS !== 'true' || peekAdminPlugins() !== null,
  );
  const [bootstrapDone, setBootstrapDone] = useState(false);
  const contentRef = useRef<HTMLDivElement>(null);
  const wsZoneEntering = useWorkspaceZoneEntering();

  useEffect(() => {
    contentRef.current?.scrollTo(0, 0);
  }, [location.pathname, location.search]);

  useEffect(() => {
    if (wsZoneEntering) {
      contentRef.current?.scrollTo(0, 0);
    }
  }, [wsZoneEntering]);

  useEffect(() => {
    if (!isLoggedIn) return;
    let cancelled = false;
    fetchConsoleBootstrap(!isUserEnd)
      .then((data) => {
        if (cancelled) return;
        if (data.user?.id && useAuthStore.getState().user !== data.user) {
          setUser(data.user, !!sessionStorage.getItem('token'));
        }
        if (Array.isArray(data.announcements)) {
          setAnnouncements(data.announcements);
        }
        if (Array.isArray(data.active_plugins)) {
          const next = data.active_plugins;
          setActivePlugins((prev) =>
            userPluginMenuSignature(prev) === userPluginMenuSignature(next) ? prev : next,
          );
        }
        setUserPluginsReady(true);
        setBootstrapDone(true);
      })
      .catch((error) => {
        console.error('Failed to fetch console bootstrap', error);
        if (!cancelled) {
          setUserPluginsReady(true);
          setBootstrapDone(true);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [isLoggedIn, isUserEnd]);

  const refreshTeamInvites = useCallback((force = false) => {
    if (!isUserEnd || !isLoggedIn) return;
    fetchTeamContext(force).then((res: any) => {
      setShowTeamMenu(!!res?.team_enabled || (res?.owned_count || 0) > 0);
      const rawInvites = Array.isArray(res?.pending_invites) ? res.pending_invites : [];
      const rawJoinReqs = Array.isArray(res?.incoming_join_requests) ? res.incoming_join_requests : [];
      const mergedFeed: ConsoleTeamInvite[] = [
        ...rawInvites.map((item: any) => ({
          id: Number(item.id),
          team_id: Number(item.team_id),
          team_name: String(item.team_name || ''),
          code: String(item.code || ''),
          inviter_name: String(item.inviter_name || t('teams.role_creator', '团队创建者')),
          created_at: String(item.created_at || ''),
          kind: 'invite' as const,
        })),
        ...rawJoinReqs.map((item: any) => ({
          id: Number(item.id),
          team_id: Number(item.team_id),
          team_name: String(item.team_name || ''),
          code: '',
          inviter_name: String(item.user_name || t('header.site_user', '站内用户')),
          applicant_uid: item.uid ? String(item.uid) : undefined,
          created_at: String(item.created_at || ''),
          kind: 'join_request' as const,
        })),
      ];
      setTeamInvites(mergedFeed);
      const nextId = Number(res?.current_team_id || 0);
      const allowedTeams = Boolean(res?.team_enabled) || Number(res?.owned_count || 0) > 0 || nextId > 0;
      setTeams(allowedTeams && Array.isArray(res?.teams) ? res.teams : []);
      const cur = useAuthStore.getState().user;
      if (cur && Number(cur.current_team_id || 0) !== nextId) {
        setUser(
          { ...cur, current_team_id: nextId, team_enabled: res?.team_enabled ? 1 : 0 },
          Boolean(sessionStorage.getItem('token')),
        );
      }
    }).catch(() => {});
  }, [isUserEnd, isLoggedIn, setUser]);

  useEffect(() => {
    refreshTeamInvites();
  }, [refreshTeamInvites, location.pathname]);

  useEffect(() => {
    const onSync = () => refreshTeamInvites(false);
    window.addEventListener(TEAM_CONTEXT_UPDATED_EVENT, onSync);
    return () => window.removeEventListener(TEAM_CONTEXT_UPDATED_EVENT, onSync);
  }, [refreshTeamInvites]);

  const handleAcceptTeamInvite = async (inv: ConsoleTeamInvite) => {
    if (acceptingInviteId !== null) return;
    setAcceptingInviteId(inv.id);
    try {
      if (inv.kind === 'join_request') {
        await request.post(`/user-teams/${inv.team_id}/requests/${inv.id}/approve`);
        setTeamInvites((prev) => prev.filter((item) => item.id !== inv.id));
        message.success(
          t('header.team_join_approved', '已同意 {{name}} 加入「{{team}}」', {
            name: inv.inviter_name,
            team: inv.team_name,
          }),
        );
        notifyTeamContextUpdated();
      } else {
        const res: any = await request.post('/user-teams/join', { code: inv.code });
        setTeamInvites((prev) => prev.filter((item) => item.id !== inv.id));
        setAnnouncementsDrawerVisible(false);
        message.success(
          t('header.team_invite_joined', {
            name: res?.name || inv.team_name,
            defaultValue: `已加入团队「${res?.name || inv.team_name}」`,
          }),
        );
        notifyTeamContextUpdated();
        navigate('/teams');
      }
    } catch {
      // handled by global interceptor
    } finally {
      setAcceptingInviteId(null);
    }
  };

  const handleDeclineTeamInvite = async (inviteId: number) => {
    const inv = teamInvites.find((item) => item.id === inviteId);
    try {
      if (inv?.kind === 'join_request') {
        await request.post(`/user-teams/${inv.team_id}/requests/${inviteId}/reject`);
        setTeamInvites((prev) => prev.filter((item) => item.id !== inviteId));
        message.success(t('header.team_join_rejected', '已拒绝该入团申请'));
      } else {
        await request.post(`/user-teams/invites/${inviteId}/decline`);
        setTeamInvites((prev) => prev.filter((item) => item.id !== inviteId));
        message.success(t('header.team_invite_declined', '已拒绝该团队邀请'));
      }
      notifyTeamContextUpdated();
    } catch {
      // handled by global interceptor
    }
  };

  useEffect(() => {
    if (!inTeam) return;
    const path = location.pathname;
    const allowed = path === '/dashboard'
      || path.startsWith('/dashboard/')
      || path.startsWith('/playground-2026')
      || path.startsWith('/apikeys')
      || path.startsWith('/files')
      || path.startsWith('/logs')
      || path.startsWith('/task-logs')
      || path === '/my-team'
      || path.startsWith('/teams/join');
    if (!allowed) navigate('/dashboard', { replace: true });
  }, [inTeam, location.pathname, navigate]);

  const userPermissionsSig = Array.isArray(user?.permissions) ? user.permissions.join(',') : '';

  useEffect(() => {
    if (isUserEnd || !isLoggedIn) return;
    if (import.meta.env.VITE_ENABLE_PLUGINS !== 'true') return;
    let cancelled = false;
    const load = () => {
      fetchAdminPlugins()
        .then((data) => {
          if (cancelled) return;
          const next = Array.isArray(data?.plugins) ? data.plugins : [];
          setAdminPlugins((prev) =>
            adminPluginMenuSignature(prev) === adminPluginMenuSignature(next) ? prev : next,
          );
        })
        .catch((error) => {
          console.error('Failed to fetch admin plugins', error);
        })
        .finally(() => {
          if (!cancelled) setAdminPluginsReady(true);
        });
    };
    load();
    const unsub = subscribeAdminPluginsChange(load);
    return () => {
      cancelled = true;
      unsub();
    };
  }, [isLoggedIn, isUserEnd, user?.id, user?.admin_group_id, userPermissionsSig]);


  const showSystemAbout = () => {
    navigate(`/${adminPath}/about`);
  };

  const userDbLanguage = user?.language?.trim();
  useEffect(() => {
    if (!enableMultilingual || !userDbLanguage) return;
    if (!implementedLanguages.includes(userDbLanguage)) return;
    if (i18n.language !== userDbLanguage) {
      void i18n.changeLanguage(userDbLanguage);
    }
    if (!sessionStorage.getItem('token')) {
      persistUserLanguagePreference(userDbLanguage);
    }
  }, [enableMultilingual, userDbLanguage, i18n]);

  const changeLanguage = (lng: string) => {
    void i18n.changeLanguage(lng);
    const useSession = Boolean(sessionStorage.getItem('token'));
    if (!useSession) {
      persistUserLanguagePreference(lng);
    }
    if (isLoggedIn && user && lng !== user.language) {
      setUser({ ...user, language: lng }, useSession);
      if (isTeamMemberView) return;
      request
        .put('/user/profile', { language: lng }, { skipErrorHandler: true } as Record<string, unknown>)
        .then((res) => {
          const updated = res as unknown as User | null;
          if (updated?.id) {
            setUser(updated, useSession);
          }
        })
        .catch(() => {});
    }
  };

  const implementedLangs = implementedLanguages;

  const langItems: MenuProps['items'] = supportedLanguages
    .filter(lng => implementedLangs.includes(lng))
    .map(lng => ({
      key: lng,
      label: LANG_NAME_MAP[lng] || lng,
      onClick: () => changeLanguage(lng),
    }));

  const isDashboardPath = (pathname: string) => {
    const p = pathname.endsWith('/') && pathname.length > 1 ? pathname.slice(0, -1) : pathname;
    return p === '/' || p === '/dashboard' || p.endsWith('/dashboard');
  };

  const checkAndShowPopup = (dataList: Announcement[]) => {
    const now = new Date();
    const todayStr = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
    const targetPopups = dataList.filter((item: Announcement) => {
      if (item.is_popup !== 1) return false;
      return localStorage.getItem(`popup_notice_dismissed_${item.id}`) !== todayStr;
    });
    if (targetPopups.length === 0) return false;
    setPopupAnnouncements(targetPopups);
    setPopupDismissIds(targetPopups.map((item) => item.id));
    setPopupBrowseMode(false);
    setPopupFocusId(null);
    setPopupModalOpen(true);
    return true;
  };

  const unreadNoticeIds = useMemo(() => {
    if (!announcements.length) return new Set<number>();
    const prefs = parseNotificationPreferences(
      user?.notification_preferences,
      settings?.notification?.low_balance_threshold ?? 100.0,
    );
    const showWeb = shouldShowWebNotifications(prefs, settings?.notification);
    if (!showWeb) return new Set<number>();
    return new Set(
      announcements.filter((item) => !readNoticeIds.has(item.id)).map((item) => item.id),
    );
  }, [
    announcements,
    readNoticeIds,
    user?.notification_preferences,
    settings?.notification,
  ]);
  const unreadCount = unreadNoticeIds.size;

  // 当公告数据、用户偏好或阈值设置更新时，选择时间最新的一条触发浏览器推送，不再发起多余网络请求
  useEffect(() => {
    if (!announcements.length) return;
    const prefs = parseNotificationPreferences(
      user?.notification_preferences,
      settings?.notification?.low_balance_threshold ?? 100.0,
    );
    const showWeb = shouldShowWebNotifications(prefs, settings?.notification);
    if (showWeb && announcements.length > 0) {
      const sortedByNewest = announcements
        .slice()
        .sort(
          (a, b) =>
            new Date(getAnnouncementDisplayTime(b)).getTime() -
            new Date(getAnnouncementDisplayTime(a)).getTime(),
        );
      const latest = sortedByNewest[0];
      if (!latest) return;
      const seenKey = `notif_push_seen_${latest.id}`;
      if (!sessionStorage.getItem(seenKey)) {
        sessionStorage.setItem(seenKey, '1');
        const title = getAnnouncementLabel(latest.title || '') || t('header.notifications', '通知');
        const body = getAnnouncementLabel(latest.content || '').replace(/<[^>]+>/g, '').slice(0, 120);
        maybeShowBrowserPush(title, body, prefs, settings?.notification);
      }
    }
  }, [announcements, user?.notification_preferences, settings?.notification, i18n.language, t]);

  // 离开控制台时关掉弹窗，下次进入再等加载完成后弹
  useEffect(() => {
    if (!isDashboardPath(location.pathname)) {
      dashboardPopupShownRef.current = false;
      bindPromptShownOnDashboardRef.current = false;
      setConsolePageReady(false);
      setPopupModalOpen(false);
    }
  }, [location.pathname]);

  // 控制台首屏加载完成后再弹一次，避免加载过程中反复挂载闪屏；若有绑定提示弹窗则不展示通知弹窗；团队空间不弹系统公告弹窗
  useEffect(() => {
    if (isUserEnd && bindPromptStatus.open && isDashboardPath(location.pathname)) {
      bindPromptShownOnDashboardRef.current = true;
    }
    if (!isDashboardPath(location.pathname) || !consolePageReady) return;
    if (isUserEnd) {
      if (inTeam || userSettingsOpen) return;
      if (!bindPromptStatus.ready) return;
      if (bindPromptStatus.open || bindPromptShownOnDashboardRef.current) {
        bindPromptShownOnDashboardRef.current = true;
        return;
      }
    }
    if (dashboardPopupShownRef.current || announcements.length === 0) return;
    if (checkAndShowPopup(announcements)) {
      dashboardPopupShownRef.current = true;
    }
  }, [
    location.pathname,
    announcements,
    consolePageReady,
    isUserEnd,
    inTeam,
    userSettingsOpen,
    bindPromptStatus.ready,
    bindPromptStatus.open,
  ]);

  const handleClosePopupModal = (dontShowToday: boolean, noticeIds: number[]) => {
    if (dontShowToday) {
      const now = new Date();
      const todayStr = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
      noticeIds.forEach((id) => {
        localStorage.setItem(`popup_notice_dismissed_${id}`, todayStr);
      });
    }
    setPopupModalOpen(false);
  };

  // 插件菜单：检查用户等级是否在插件允许范围内
  const isPluginVisibleForUser = (pluginName: string) => {
    const plugin = activePlugins.find((p: any) => p.name === pluginName);
    return isPluginAccessibleForUser(plugin, user, { isAdminConsole: !isUserEnd, settings });
  };

  const headerPluginsReady = !isLoggedIn || bootstrapDone || peekActivePlugins() !== null;
  const [couponCampaign, setCouponCampaign] = useState<{ id: number; route_key?: string; template_key?: string } | null>(
    () => (isLoggedIn ? (peekPlacementCouponCampaign('console_nav_coupon') ?? null) : null),
  );
  const [couponCampaignResolved, setCouponCampaignResolved] = useState<boolean>(
    () => !isLoggedIn || peekPlacementCouponCampaign('console_nav_coupon') !== undefined,
  );
  useEffect(() => {
    if (!isLoggedIn || (headerPluginsReady && !isPluginVisibleForUser('marketing_membership'))) {
      setCouponCampaign(null);
      setCouponCampaignResolved(true);
      return;
    }
    let dead = false;
    fetchPlacementCouponCampaign('console_nav_coupon')
      .then((res) => {
        if (!dead) {
          setCouponCampaign(res);
          setCouponCampaignResolved(true);
          prefetchNavCouponCampaigns();
        }
      })
      .catch(() => {
        if (!dead) {
          setCouponCampaign(null);
          setCouponCampaignResolved(true);
        }
      });
    return () => {
      dead = true;
    };
  }, [isUserEnd, isLoggedIn, headerPluginsReady, activePlugins, user?.user_group, user?.level_id]);
  const showMarketingMembership = isLoggedIn && isPluginVisibleForUser('marketing_membership');
  const headerNavReady = headerPluginsReady && (!showMarketingMembership || couponCampaignResolved);
  const showTicketButton = isUserEnd && isLoggedIn && !isTeamMemberView && isPluginVisibleForUser('support_tickets');
  useEffect(() => {
    if (!showTicketButton) {
      setTicketUnread(0);
      return undefined;
    }
    let dead = false;
    const load = () => {
      request
        .get('/plugins/support_tickets/unread', { skipErrorHandler: true } as any)
        .then((res: any) => {
          if (!dead) setTicketUnread(Number(res?.count) || 0);
        })
        .catch(() => {});
    };
    load();
    const timer = window.setInterval(load, 30000);
    const onFocus = () => load();
    const onRead = () => load();
    window.addEventListener('focus', onFocus);
    window.addEventListener('support-tickets-read', onRead);
    return () => {
      dead = true;
      window.clearInterval(timer);
      window.removeEventListener('focus', onFocus);
      window.removeEventListener('support-tickets-read', onRead);
    };
  }, [showTicketButton, location.pathname]);

  const menuItems: MenuProps['items'] = [];
  const isSuperAdmin = !isUserEnd && user?.role === 'admin' && !user.admin_group_id;

  const getMenuLabel = (item: any) => {
    if (!item) return '';
    const lang = (i18n.language || 'zh').toLowerCase();
    const isSimplifiedZh = lang === 'zh' || lang === 'zh-cn' || lang === 'zh-hans' || lang === 'zh-sg';
    if (isSimplifiedZh) {
      if (item.label_zh && item.label_zh.trim()) {
        return item.label_zh;
      }
      if (item.label_en && item.label_en.trim()) {
        return item.label_en;
      }
    } else if (lang.startsWith('en')) {
      if (item.label_en && item.label_en.trim()) {
        return item.label_en;
      }
      if (item.label_zh && item.label_zh.trim()) {
        return item.label_zh;
      }
    } else {
      // 其它语种（如 zh-TW, ja, ko, vi 等）优先尝试国际化翻译字典，未匹配再降级到中文/英文
      if (item.key === '/playground' && i18n.exists('playground:title')) {
        return t('playground:title');
      }
      if (item.key === '/playground-2026' && i18n.exists('playground_2026:title')) {
        return t('playground_2026:title');
      }
      if (item.key === '/advanced-marketing' && i18n.exists('team_marketing:title')) {
        return t('team_marketing:title');
      }
      const i18nKey = `menu.${item.key.substring(1).replace(/-/g, '_')}`;
      if (i18n.exists(i18nKey)) {
        return t(i18nKey);
      }
      if (lang.startsWith('zh')) {
        return item.label_zh || item.label_en || item.key;
      }
      return item.label_en || item.label_zh || item.key;
    }

    if (item.key === '/playground' && i18n.exists('playground:title')) {
      return t('playground:title');
    }
    if (item.key === '/playground-2026' && i18n.exists('playground_2026:title')) {
      return t('playground_2026:title');
    }
    if (item.key === '/advanced-marketing' && i18n.exists('team_marketing:title')) {
      return t('team_marketing:title');
    }
    const i18nKey = `menu.${item.key.substring(1).replace(/-/g, '_')}`;
    if (i18n.exists(i18nKey)) {
      return t(i18nKey);
    }
    return item.label_zh || item.label_en || item.key;
  };

  const getMenuIcon = (iconName: string) => {
    const iconStyle = { fontSize: '18px' };
    switch (iconName) {
      case 'DashboardOutlined': return <DashboardOutlined style={iconStyle} />;
      case 'ExperimentOutlined': return <ExperimentOutlined style={iconStyle} />;
      case 'RocketOutlined': return <RocketOutlined style={iconStyle} />;
      case 'KeyOutlined': return <KeyOutlined style={iconStyle} />;
      case 'HistoryOutlined': return <HistoryOutlined style={iconStyle} />;
      case 'ScheduleOutlined': return <ScheduleOutlined style={iconStyle} />;
      case 'PictureOutlined': return <PictureOutlined style={iconStyle} />;
      case 'FolderOpenOutlined': return <FolderOpenOutlined style={iconStyle} />;
      case 'TeamOutlined': return <TeamOutlined style={iconStyle} />;

      case 'ShopOutlined': return <ShopOutlined style={iconStyle} />;
      case 'AccountBookOutlined': return <AccountBookOutlined style={iconStyle} />;
      case 'WalletOutlined': return <WalletOutlined style={iconStyle} />;
      case 'VideoCameraOutlined': return <VideoCameraOutlined style={iconStyle} />;
      case 'SafetyCertificateOutlined': return <SafetyCertificateOutlined style={iconStyle} />;
      case 'UserOutlined': return <UserOutlined style={iconStyle} />;
      case 'SettingOutlined': return <SettingOutlined style={iconStyle} />;
      default: return <BarsOutlined style={iconStyle} />;
    }
  };

  const isMenuAllowedForUser = (item: any) => {
    if (!item.enabled) return false;
    if (item.allowed_levels === 'all') return true;
    
    const allowed = item.allowed_levels.split(',');
    const userGroup = user?.user_group || '';
    const levelId = user?.level_id != null ? String(user.level_id) : '';
    return allowed.includes(userGroup) || (levelId !== '' && allowed.includes(levelId));
  };

  if (isUserEnd) {
    if (settings) {
      const defaultItems = [
        { key: '/dashboard', label_zh: '系统概览', label_en: 'Dashboard', icon: 'DashboardOutlined', enabled: true, sort_order: 1, allowed_levels: 'all' },
        { key: '/playground', label_zh: '创作中心', label_en: 'Playground', icon: 'ExperimentOutlined', enabled: true, sort_order: 2, allowed_levels: 'all' },
        { key: '/playground-2026', label_zh: '创作中心2026', label_en: 'Playground 2026', icon: 'ExperimentOutlined', enabled: true, sort_order: 2.5, allowed_levels: 'all' },
        { key: '/apikeys', label_zh: '令牌管理', label_en: 'API Keys', icon: 'KeyOutlined', enabled: true, sort_order: 4, allowed_levels: 'all' },
        { key: '/hosting', label_zh: '智能路由', label_en: 'Smart Routing', icon: 'ApiOutlined', enabled: true, sort_order: 4.5, allowed_levels: 'all' },
        { key: '/files', label_zh: '素材库', label_en: 'File Library', icon: 'FolderOpenOutlined', enabled: true, sort_order: 4.8, allowed_levels: 'all' },
        { key: '/logs', label_zh: '日志记录', label_en: 'Logs', icon: 'HistoryOutlined', enabled: true, sort_order: 5, allowed_levels: 'all' },
        { key: '/task-logs', label_zh: '任务列表', label_en: 'Task Logs', icon: 'ScheduleOutlined', enabled: true, sort_order: 6, allowed_levels: 'all' },
        { key: '/advanced-marketing', label_zh: '高级推广', label_en: 'Advanced Marketing', icon: 'TeamOutlined', enabled: true, sort_order: 10, allowed_levels: 'all' },

        { key: '/merchant-application', label_zh: '商户中心', label_en: 'Merchant Center', icon: 'ShopOutlined', enabled: true, sort_order: 10.5, allowed_levels: 'all' },
        { key: '/wallet', label_zh: '我的钱包', label_en: 'Wallet', icon: 'WalletOutlined', enabled: true, sort_order: 11, allowed_levels: 'all' },
        { key: '/ark-video-monitor', label_zh: '视频监控', label_en: 'Ark Video Monitor', icon: 'VideoCameraOutlined', enabled: true, sort_order: 11.5, allowed_levels: 'all' },
        { key: '/profile', label_zh: '个人中心', label_en: 'Profile', icon: 'UserOutlined', enabled: true, sort_order: 12, allowed_levels: 'all' },
        merchantPayMenu,
      ];

      const mergedItems = settings?.menu_config?.items?.length ? [...settings.menu_config.items] : [...defaultItems];

      defaultItems.forEach((defItem) => {
        if (!mergedItems.some((item: any) => item.key === defItem.key)) {
          mergedItems.push({
            ...defItem,
            sort_order: mergedItems.length + 1
          });
        }
      });

      const sortedConfigs = mergedItems.sort((a: any, b: any) => (a.sort_order || 0) - (b.sort_order || 0));

      const userSettingsChildren: any[] = [];
      let settingsSortOrder = 11;

      sortedConfigs.forEach((item: any) => {
        if (!isMenuAllowedForUser(item)) return;
        if (item.key === '/relay-api' || item.key === '/docs') return; // Completely hide API tutorial from left menu

        if (item.key === '/moderation-query' || item.key === '/assets' || item.key === '/assets-intl') return;
        if (item.key === '/playground' && !isPluginVisibleForUser('playground')) return;
        if (item.key === '/playground-2026' && !isPluginVisibleForUser('playground_2026')) return;
        if (item.key === '/advanced-marketing' && !isPluginVisibleForUser('team_marketing')) return;

        if (item.key === '/ark-video-monitor' && !isPluginVisibleForUser('volcengine_ark_monitor')) return;
        if (item.key === '/merchant-application' && (!activePlugins.some((plugin) => plugin.name === 'merchant_center') || !(merchantEligibility?.token === token && merchantEligibility?.userId === user?.id && (merchantEligibility.can_apply || merchantEligibility.has_application)))) return;
        if (item.key === merchantPayMenu.key && (!merchantAccounts?.length || !item.allowed_levels)) return;
        if (item.key === '/hosting' && !isPluginVisibleForUser('api_hosting')) return;
        if (item.key === '/files' && !isPluginVisibleForUser('file_library')) return;

        const labelNode = <Link to={item.key}>{item.key === '/merchant-application' && !merchantEligibility?.has_application ? t('menu.apply_merchant', '申请成为商户') : getMenuLabel(item)}</Link>;

        if (item.key === '/wallet' || item.key === '/profile' || item.key === merchantPayMenu.key) {
          userSettingsChildren.push({
            key: item.key,
            icon: item.key === '/wallet' ? <WalletMenuIcon /> : getMenuIcon(item.icon),
            label: labelNode,
          });
          if (item.key === '/wallet') {
            settingsSortOrder = item.sort_order || 11;
          }
          return;
        }

        menuItems.push({
          key: item.key,
          icon: item.key === '/advanced-marketing' ? <AdvancedMarketingMenuIcon /> : getMenuIcon(item.icon),
          label: labelNode,
          sort_order: item.sort_order,
        } as any);
      });

        // 按后台位置插入个人中心和钱包之间或之前，排在两者之后时沿用原位置（订单管理下方）。
        const payIndex = userSettingsChildren.findIndex(item => item.key === merchantPayMenu.key);
        const payRank = payIndex === userSettingsChildren.length - 1 ? 5 : payIndex - 0.5;
        userSettingsChildren.push({
          key: '/orders',
          icon: <ShoppingOutlined style={{ fontSize: '18px' }} />,
          label: <Link to="/orders">{t('menu.my_orders', '订单管理')}</Link>,
        });
        const membershipEnabled = activePlugins.some((p: any) => p.name === 'marketing_membership');
        const redemptionEnabled = !!settings?.marketing?.enable_redemption;
        if (membershipEnabled || redemptionEnabled) {
          userSettingsChildren.push({
            key: '/credits/records',
            icon: <CouponSubscriptionMenuIcon />,
            label: <Link to="/credits/records">{t('menu.coupon_records', '卡券订阅')}</Link>,
          });
        }

        const isInvoiceEnabled = user?.invoice_enabled === 1 || user?.role === 'admin';
        if (isInvoiceEnabled) {
          userSettingsChildren.push({
            key: '/invoices',
            icon: <FileTextOutlined style={{ fontSize: '18px' }} />,
            label: <Link to="/invoices">{t('menu.invoices', '财务发票')}</Link>,
          });
        }

        userSettingsChildren.sort((a, b) => {
          const rank = (key: string) => {
            if (key === '/profile') return 0;
            if (key === '/wallet') return 1;
            if (key === '/credits/records') return 3;
            if (key === '/orders') return 4;
            if (key === merchantPayMenu.key) return payRank;
            if (key === '/invoices') return 6;
            return 6;
          };
          return rank(a.key) - rank(b.key);
        });
        menuItems.push({
          key: 'user-settings-group',
          icon: <AccountCenterMenuIcon />,
          label: t('menu.user_settings'),
          children: userSettingsChildren,
          sort_order: settingsSortOrder,
        } as any);
        menuItems.sort((a: any, b: any) => (a.sort_order || 0) - (b.sort_order || 0));
        if (inTeam) {
          const allow = new Set(['/dashboard', '/playground-2026', '/apikeys', '/files', '/logs', '/task-logs']);
          const kept = menuItems.filter((item: any) => allow.has(item.key));
          const myTeamItem = {
            key: '/my-team',
            icon: <TeamSpaceMenuIcon />,
            label: <Link to="/my-team">{t('menu.my_team', '我的团队')}</Link>,
            sort_order: 6.5,
          } as any;
          const taskLogsIdx = kept.findIndex((item: any) => item.key === '/task-logs');
          if (taskLogsIdx >= 0) {
            kept.splice(taskLogsIdx + 1, 0, myTeamItem);
          } else {
            kept.push(myTeamItem);
          }
          menuItems.splice(0, menuItems.length, ...kept);
        } else if (showTeamMenu) {
          menuItems.push({
            key: '/teams',
            icon: <TeamSpaceMenuIcon />,
            label: <Link to="/teams">{t('menu.teams', '团队空间')}</Link>,
            sort_order: 6.5,
          } as any);
          menuItems.sort((a: any, b: any) => (a.sort_order || 0) - (b.sort_order || 0));
        }
    }
  } else {
    // Admin side menu construction
    const isSubAdmin = user?.role === 'admin' && !isSuperAdmin;
    const permissionsLoaded = !!user?.permissions;

    // Only render restricted core menus once permissions are loaded (or if super admin) to prevent flashing
    if (!isSubAdmin || permissionsLoaded) {
      if (!isSubAdmin || user?.permissions?.includes('dashboard')) {
        menuItems.push({
          key: '/admin0755/dashboard',
          icon: <DashboardOutlined style={{ fontSize: '18px' }} />,
          label: <Link to="/admin0755/dashboard">{t('menu.dashboard')}</Link>,
        });
      }

      // Hide API tutorial from left menu in Admin section as well (since it's moved to header)
      /* 
      if (!isSubAdmin || user?.permissions?.includes('relay_api')) {
        menuItems.push({
          key: '/admin0755/docs',
          icon: <RocketOutlined style={{ fontSize: '18px' }} />,
          label: <Link to="/admin0755/docs">{t('menu.relay_api')}</Link>,
        });
      }
      */

      if (!isSubAdmin || user?.permissions?.includes('tokens')) {
        menuItems.push({
          key: '/admin0755/apikeys',
          icon: <KeyOutlined style={{ fontSize: '18px' }} />,
          label: <Link to="/admin0755/apikeys">{t('menu.apikeys')}</Link>,
        });
      }

      if (
        !isSubAdmin ||
        hasAdminChildMenuPermission(user?.permissions, 'logs', 'logs.usage', false)
      ) {
        menuItems.push({
          key: '/admin0755/logs',
          icon: <HistoryOutlined style={{ fontSize: '18px' }} />,
          label: <Link to="/admin0755/logs">{t('menu.usage_logs')}</Link>,
        });
      }

      if (
        !isSubAdmin ||
        hasAdminChildMenuPermission(user?.permissions, 'logs', 'logs.tasks', false)
      ) {
        menuItems.push({
          key: '/admin0755/task-logs',
          icon: <ScheduleOutlined style={{ fontSize: '18px' }} />,
          label: <Link to="/admin0755/task-logs">{t('menu.task_logs')}</Link>,
        });
      }
    }
  }

  if (!isUserEnd && user?.role === 'admin') {
    const hasPermission = (key: string) => {
      if (isSuperAdmin) return true; // 超级管理员直接放行所有菜单
      if (!user.permissions) return false;
      return user.permissions.includes(key);
    };
    const hasChildMenu = (parentKey: string, childKey: string) =>
      hasAdminChildMenuPermission(user?.permissions, parentKey, childKey, isSuperAdmin);

    if (hasPermission('dashboard')) {
      // dashboard is already at index 0, but we might want to consolidate menu items here
    }

    if (hasPermission('channels')) {
      const channelChildren = [];
      if (hasChildMenu('channels', 'channels.groups')) {
        channelChildren.push({
          key: '/admin0755/channels',
          label: <Link to="/admin0755/channels">{t('menu.channel_groups')}</Link>,
        });
      }
      if (hasChildMenu('channels', 'channels.configs')) {
        channelChildren.push({
          key: '/admin0755/channel-configs',
          label: <Link to="/admin0755/channel-configs">{t('menu.channel_configs')}</Link>,
        });
      }
      if (channelChildren.length > 0) {
        menuItems.push({
          key: 'channels-management-group',
          icon: <ControlOutlined style={{ fontSize: '18px' }} />,
          label: t('menu.channels'),
          children: channelChildren
        });
      }
    }

    if (hasPermission('models') || isSuperAdmin) {
      const modelChildren = [];

      if (hasChildMenu('models', 'models.list')) {
        modelChildren.push({
          key: '/admin0755/models',
          label: <Link to="/admin0755/models">{t('menu.model_list')}</Link>,
        });
      }
      if (hasChildMenu('models', 'models.billing_rules')) {
        modelChildren.push({
          key: '/admin0755/billing-rules',
          label: <Link to="/admin0755/billing-rules">{t('menu.billing_rules')}</Link>,
        });
      }
      if (hasChildMenu('models', 'models.forward_rules')) {
        modelChildren.push({
          key: '/admin0755/forward-rules',
          label: <Link to="/admin0755/forward-rules">{t('menu.forward_rules')}</Link>,
        });
      }

      if (modelChildren.length > 0) {
        menuItems.push({
          key: 'models-management-group',
          icon: <AppstoreOutlined style={{ fontSize: '18px' }} />,
          label: t('menu.admin_routing'),
          children: modelChildren
        });
      }
    }

    if (hasPermission('marketing')) {
      const marketingChildren = [];
      if (hasChildMenu('marketing', 'marketing.redemptions')) {
        marketingChildren.push({
          key: '/admin0755/redemptions',
          label: <Link to="/admin0755/redemptions">{t('menu.redemptions')}</Link>,
        });
      }
      if (hasChildMenu('marketing', 'marketing.registration_gifts')) {
        marketingChildren.push({
          key: '/admin0755/marketing/registration-gifts',
          label: <Link to="/admin0755/marketing/registration-gifts">{t('menu.registration_gifts')}</Link>,
        });
      }
      if (hasChildMenu('marketing', 'marketing.announcements')) {
        marketingChildren.push({
          key: '/admin0755/marketing/announcements',
          label: <Link to="/admin0755/marketing/announcements">{t('menu.announcements')}</Link>,
        });
      }
      if (hasChildMenu('marketing', 'marketing.token_marketing')) {
        marketingChildren.push({
          key: '/admin0755/marketing/token-marketing',
          label: <Link to="/admin0755/marketing/token-marketing">{t('menu.token_marketing', '令牌营销')}</Link>,
        });
      }
      if (marketingChildren.length > 0) {
        menuItems.push({
          key: 'marketing-management-group',
          icon: <NotificationOutlined style={{ fontSize: '18px' }} />,
          label: t('menu.marketing'),
          children: marketingChildren
        });
      }
    }


    if (hasPermission('users')) {
      const userItems = [];
      if (hasChildMenu('users', 'users.list')) {
        userItems.push({
          key: '/admin0755/users',
          label: <Link to="/admin0755/users">{t('menu.user_list')}</Link>,
        });
      }
      if (hasChildMenu('users', 'users.admins')) {
        userItems.push({
          key: '/admin0755/admins',
          label: <Link to="/admin0755/admins">{t('menu.admin_list')}</Link>,
        });
      }
      const canUserLevels = hasChildMenu('users', 'users.levels');
      const canAdminGroups = hasChildMenu('users', 'admin_groups');
      if (canUserLevels || canAdminGroups) {
        userItems.push({
          key: '/admin0755/user-levels',
          label: (
            <Link to={canUserLevels ? '/admin0755/user-levels' : '/admin0755/user-levels?tab=admins'}>
              {t('menu.user_levels')}
            </Link>
          ),
        });
      }
      if (hasChildMenu('users', 'users.analytics')) {
        userItems.push({
          key: '/admin0755/users/analytics',
          label: <Link to="/admin0755/users/analytics">{t('menu.user_analytics')}</Link>,
        });
      }

      if (userItems.length > 0) {
        menuItems.push({
          key: 'user-management-group',
          icon: <TeamOutlined style={{ fontSize: '18px' }} />,
          label: t('menu.users'),
          children: userItems
        });
      }
    }

    if (hasPermission('finance')) {
      const financeChildren = [];
      if (hasChildMenu('finance', 'finance.recharges')) {
        financeChildren.push({
          key: '/admin0755/finance/recharges',
          label: <Link to="/admin0755/finance/recharges">{t('menu.finance_recharges')}</Link>,
        });
      }
      if (hasChildMenu('finance', 'finance.orders')) {
        financeChildren.push({
          key: '/admin0755/finance/orders',
          label: <Link to="/admin0755/finance/orders">{t('menu.finance_orders')}</Link>,
        });
      }
      if (hasChildMenu('finance', 'finance.purchase_orders')) {
        financeChildren.push({
          key: '/admin0755/finance/purchase-orders',
          label: <Link to="/admin0755/finance/purchase-orders">{t('menu.finance_purchase_orders', '订单明细')}</Link>,
        });
      }
      if (hasChildMenu('finance', 'finance.gifts')) {
        financeChildren.push({
          key: '/admin0755/finance/gifts',
          label: <Link to="/admin0755/finance/gifts">{t('menu.finance_gifts')}</Link>,
        });
      }
      if (hasChildMenu('finance', 'finance.commissions')) {
        financeChildren.push({
          key: '/admin0755/finance/commissions',
          label: <Link to="/admin0755/finance/commissions">{t('menu.finance_commissions', '佣金明细')}</Link>,
        });
      }
      const isChinaInvoiceEnabled =
        settings?.invoices?.invoice_enabled !== false &&
        settings?.invoices?.invoice_mode === 'china';
      if (isChinaInvoiceEnabled && hasChildMenu('finance', 'finance.invoices')) {
        financeChildren.push({
          key: '/admin0755/finance/invoices',
          label: <Link to="/admin0755/finance/invoices">{t('menu.finance_invoices', '发票申请审核')}</Link>,
        });
      }
      if (hasChildMenu('finance', 'finance.analysis')) {
        financeChildren.push({
          key: '/admin0755/finance/analysis',
          label: <Link to="/admin0755/finance/analysis">{t('menu.finance_analysis')}</Link>,
        });
      }
      if (financeChildren.length > 0) {
        menuItems.push({
          key: 'finance-management-group',
          icon: <WalletOutlined style={{ fontSize: '18px' }} />,
          label: t('menu.finance'),
          children: financeChildren
        });
      }
    }

    if (hasPermission('settings')) {
      const settingsChildren = [];
      if (hasChildMenu('settings', 'settings.basic')) {
        settingsChildren.push({
          key: '/admin0755/settings?tab=basic',
          label: <Link to="/admin0755/settings?tab=basic">{t('menu.basic_settings')}</Link>,
        });
      }
      if (hasChildMenu('settings', 'settings.payment')) {
        settingsChildren.push({
          key: '/admin0755/payment-settings',
          label: <Link to="/admin0755/payment-settings">{t('menu.payment_settings')}</Link>,
        });
      }
      if (hasChildMenu('settings', 'settings.message_notification')) {
        settingsChildren.push({
          key: '/admin0755/message-notification',
          label: <Link to="/admin0755/message-notification">{t('menu.message_notification')}</Link>,
        });
      }
      if (hasChildMenu('settings', 'settings.oauth')) {
        settingsChildren.push({
          key: '/admin0755/oauth-settings',
          label: <Link to="/admin0755/oauth-settings">{t('menu.oauth_settings')}</Link>,
        });
      }
      if (hasChildMenu('settings', 'settings.database')) {
        settingsChildren.push({
          key: '/admin0755/settings?tab=database',
          label: <Link to="/admin0755/settings?tab=database">{t('menu.database_settings')}</Link>,
        });
      }
      if (settingsChildren.length > 0) {
        menuItems.push({
          key: 'settings-group',
          icon: <SettingOutlined style={{ fontSize: '18px' }} />,
          label: t('menu.settings'),
          children: settingsChildren
        });
      }
    }

    const hasAnyPluginPermission = isSuperAdmin || hasPermission('plugins') || user?.permissions?.some((p: string) => p.startsWith('plugin:'));
    if (hasAnyPluginPermission && import.meta.env.VITE_ENABLE_PLUGINS === 'true') {
      const hasGlobalPluginPerm = isSuperAdmin || hasPermission('plugins');
      const canSeePlugin = (pluginName: string) =>
        hasGlobalPluginPerm || !!user?.permissions?.includes(`plugin:${pluginName}`);
      const sidebarPlugins = selectAdminSidebarPlugins(adminPlugins, canSeePlugin);
      if (sidebarPlugins.length === 0) {
        menuItems.push({
          key: '/admin0755/plugins',
          icon: <AppstoreOutlined style={{ fontSize: '18px' }} />,
          label: <Link to="/admin0755/plugins">{t('menu.plugins')}</Link>,
        });
      } else {
        const pluginChildren = [
          {
            key: '/admin0755/plugins',
            label: <Link to="/admin0755/plugins">{t('menu.plugins_all')}</Link>,
          },
          ...sidebarPlugins.map((plugin) => ({
            key: `/admin0755/plugins/${plugin.name}/config`,
            label: (
              <Link to={adminSidebarPluginHref(plugin)}>
                {(() => {
                  const lang = (i18n.language || 'zh').toLowerCase();
                  const isSimplifiedZh = lang === 'zh' || lang === 'zh-cn' || lang === 'zh-hans' || lang === 'zh-sg';
                  if (!isSimplifiedZh && i18n.exists(`plugin_titles.${plugin.name}`)) {
                    return t(`plugin_titles.${plugin.name}`, plugin.title);
                  }
                  return adminSidebarPluginLabel(plugin, (name, title) => t(`plugin_titles.${name}`, title));
                })()}
              </Link>
            ),
          })),
        ];
        menuItems.push({
          key: 'plugins-group',
          icon: <AppstoreOutlined style={{ fontSize: '18px' }} />,
          label: t('menu.plugins'),
          children: pluginChildren,
        });
      }
    }
  }

  // 递归替换 /admin0755 为当前的 adminPath
  const processMenuItems = (items: any[]): any[] => {
    return items.map(item => {
      if (!item) return item;
      
      let newKey = item.key;
      if (typeof newKey === 'string' && newKey.startsWith('/admin0755')) {
        newKey = newKey.replace('/admin0755', `/${adminPath}`);
      }

      let newLabel = item.label;
      if (React.isValidElement(newLabel)) {
        const props = (newLabel as React.ReactElement<any>).props;
        if (props && typeof props.to === 'string' && props.to.startsWith('/admin0755')) {
          newLabel = React.cloneElement(newLabel as React.ReactElement<any>, {
            to: props.to.replace('/admin0755', `/${adminPath}`)
          });
        }
      }

      const newItem = {
        ...item,
        key: newKey,
        label: newLabel,
      };

      if (item.children) {
        newItem.children = processMenuItems(item.children);
      }

      return newItem;
    });
  };

  const processedMenuItems = processMenuItems(menuItems);

  const findSelectedKey = (items: any[]): string => {
    const fullPath = location.pathname + location.search;
    const path = location.pathname;

    // 1. Exact match with fullPath (search)
    for (const item of items) {
      if (item?.children) {
        for (const child of item.children) {
          if (child?.key === fullPath) return child.key;
        }
      } else if (item?.key === fullPath) {
        return item.key;
      }
    }

    // 2. Exact match with path
    for (const item of items) {
      if (item?.children) {
        for (const child of item.children) {
          if (child?.key === path) return child.key;
        }
      } else if (item?.key === path) {
        return item.key;
      }
    }

    // 3. Prefix match with path
    for (const item of items) {
      if (item?.children) {
        for (const child of item.children) {
          const baseKey = typeof child?.key === 'string' ? child.key.split('?')[0] : '';
          if (baseKey && baseKey !== '/' && path.startsWith(baseKey + '/')) {
            return child.key;
          }
        }
      } else {
        const baseKey = typeof item?.key === 'string' ? item.key.split('?')[0] : '';
        if (baseKey && baseKey !== '/' && path.startsWith(baseKey + '/')) {
          return item.key;
        }
      }
    }

    if (/^\/[^/]+\/admin-groups(\/|$)/.test(path)) {
      for (const item of items) {
        const children = item?.children || [];
        for (const child of children) {
          const baseKey = typeof child?.key === 'string' ? child.key.split('?')[0] : '';
          if (baseKey.endsWith('/user-levels')) return child.key;
        }
      }
    }

    return fullPath;
  };

  let pageName = '';
  const findName = (items: any[], checkPrefix = false): string | undefined => {
    const fullPath = location.pathname + location.search;
    const path = location.pathname;
    for (const item of items) {
      if (!item) continue;
      const isMatch = checkPrefix
        ? (typeof item.key === 'string' && item.key.split('?')[0] !== '/' && (path === item.key.split('?')[0] || path.startsWith(item.key.split('?')[0] + '/')))
        : (item.key === path || item.key === fullPath);

      if (isMatch) {
        if (typeof item.label === 'string') return item.label;
        if (item.label?.props?.children) {
          if (typeof item.label.props.children === 'string') return item.label.props.children;
          if (Array.isArray(item.label.props.children)) return item.label.props.children.join('');
        }
      }
      if (item.children) {
        const found = findName(item.children, checkPrefix);
        if (found) return found;
      }
    }
    return undefined;
  };

  const getActiveOpenKeys = () => {
    const fullPath = location.pathname + location.search;
    const path = location.pathname;
    const keys = processedMenuItems
      .filter((item: any) => item?.children?.some((child: any) => {
        if (child?.key === path || child?.key === fullPath) return true;
        const baseKey = typeof child?.key === 'string' ? child.key.split('?')[0] : '';
        return baseKey && baseKey !== '/' && path.startsWith(baseKey + '/');
      }))
      .map((item: any) => item.key as string);
    
    if (/^\/[^/]+\/admin-groups(\/|$)/.test(path) && !keys.includes('user-management-group')) {
      keys.push('user-management-group');
    }
    if (!keys.includes('user-settings-group')) {
      keys.push('user-settings-group');
    }
    return keys;
  };

  const adminPermsKnown =
    isUserEnd ||
    !user?.admin_group_id ||
    bootstrapDone;
  const menuReady = isUserEnd
    ? !!settings && userPluginsReady
    : adminPluginsReady && adminPermsKnown;

  useLayoutEffect(() => {
    if (!collapsed && menuReady) {
      const activeKeys = getActiveOpenKeys();
      // 站点控制台：切到其他菜单时保留已展开分组，只补当前页所在分组。收起仍由再次点击该分组完成。
      if (!isUserEnd) {
        setOpenKeys((prev) => {
          const merged = prev.slice();
          for (const key of activeKeys) {
            if (!merged.includes(key)) merged.push(key);
          }
          if (merged.length === prev.length) return prev;
          return merged;
        });
        return;
      }
      setOpenKeys(activeKeys);
    }
  }, [collapsed, location.pathname, location.search, activePlugins.length, adminPlugins, menuReady, settings, isUserEnd]);

  pageName = findName(processedMenuItems) || findName(processedMenuItems, true) || '';
  if (/\/users\/analytics\/usage\/?$/.test(location.pathname)) {
    pageName = t('user_analytics.model_usage', '用户模型消费') as string;
  }
  if (!pageName) {
    if (location.pathname === '/profile') pageName = t('menu.profile', '个人中心') as string;
    else if (location.pathname === '/wallet' || location.pathname === '/affiliate') pageName = t('menu.wallet', '我的钱包') as string;
    else if (location.pathname === '/my-team') pageName = t('menu.my_team', '我的团队') as string;
    else if (location.pathname === '/teams' || location.pathname.startsWith('/teams/')) pageName = t('menu.teams', '团队空间') as string;
    else if (location.pathname === '/orders' || location.pathname.startsWith('/orders/')) pageName = t('menu.my_orders', '订单管理') as string;
    else if (location.pathname === '/credits/records') pageName = t('menu.coupon_records', '卡券订阅') as string;
    else if (location.pathname === '/invoices') pageName = t('menu.invoices', '财务发票') as string;
    else if (onCollectionsPage) pageName = getMenuLabel(settings?.menu_config?.items?.find(item => item.key === merchantPayMenu.key) ?? merchantPayMenu);
    else if (location.pathname === '/assets') pageName = t('menu.assets', '资产素材') as string;
    else if (location.pathname === '/assets-intl') pageName = t('menu.assets_intl', '资产管理') as string;
    else if (location.pathname === '/advanced-marketing/model-usage') pageName = t('menu.referral_model_usage', '推广用户模型消费') as string;
    else if (location.pathname === '/advanced-marketing') pageName = t('menu.advanced_marketing', '团队营销管理') as string;
    else if (/^\/[^/]+\/admin-groups(\/|$)/.test(location.pathname)) pageName = t('menu.user_levels') as string;

    else if (location.pathname === '/playground' || location.pathname.startsWith('/playground/')) {
      const pgItem = settings?.menu_config?.items?.find((i: any) => i.key === '/playground');
      pageName = pgItem ? getMenuLabel(pgItem) : (i18n.exists('playground:title') ? t('playground:title') : t('menu.playground', '创作中心')) as string;
    }
    else if (location.pathname === '/playground-2026' || location.pathname.startsWith('/playground-2026/')) {
      const pg2026Item = settings?.menu_config?.items?.find((i: any) => i.key === '/playground-2026');
      pageName = pg2026Item ? getMenuLabel(pg2026Item) : (i18n.exists('playground_2026:title') ? t('playground_2026:title') : t('menu.playground_2026', '创作中心2026')) as string;
    }
  }

  useEffect(() => {
    if (pageName && siteTitle) {
      document.title = `${pageName}-${siteTitle}`;
    } else if (siteTitle) {
      document.title = siteTitle;
    }
  }, [pageName, siteTitle]);

  const isLight = themeMode === 'light';
  const borderBottom = isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.08)';
  const titleColor = isLight ? '#1f2937' : '#fff';
  const timeColor = isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.4)';

  const siteIntro = site?.intro?.trim();
  const renderAdminBadge = () => {
    const badge = (
      <span
        className="inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-medium leading-none shrink-0 border select-none transition-colors"
        style={{
          backgroundColor: isLight ? 'rgba(0, 0, 0, 0.04)' : 'rgba(255, 255, 255, 0.08)',
          borderColor: isLight ? 'rgba(0, 0, 0, 0.08)' : 'rgba(255, 255, 255, 0.12)',
          color: isLight ? '#71717a' : '#a1a1aa',
        }}
      >
        {t('common.admin_suffix', '管理后台').trim()}
      </span>
    );

    if (!siteIntro) {
      return badge;
    }

    return (
      <Tooltip
        title={
          <div style={{ maxWidth: 280, fontSize: 12, lineHeight: 1.6, padding: '2px 0', wordBreak: 'break-word', whiteSpace: 'pre-wrap' }}>
            {siteIntro}
          </div>
        }
        placement="bottom"
      >
        {badge}
      </Tooltip>
    );
  };

  const handleNavigateTeamInvite = useCallback(
    (inv: ConsoleTeamInvite) => {
      setAnnouncementsDrawerVisible(false);
      if (inv.kind === 'join_request') {
        navigate('/teams');
        return;
      }
      navigate(
        `/teams/join?code=${encodeURIComponent(inv.code)}&team=${encodeURIComponent(inv.team_name)}&inviter=${encodeURIComponent(inv.inviter_name)}`,
      );
    },
    [navigate],
  );

  const announcementContent = (
    <div style={{ width: 'min(416px, calc(100vw - 24px))', display: 'flex', flexDirection: 'column' }}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 10,
          padding: '14px 16px 12px',
          borderBottom,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
          <span style={{ color: titleColor, fontSize: 15.5, fontWeight: 600 }}>
            {t('header.notifications', '通知')}
          </span>
          {(unreadCount + teamInvites.length) > 0 && (
            <span
              style={{
                padding: '1px 7px',
                borderRadius: 999,
                fontSize: 11,
                fontWeight: 600,
                background: isLight ? 'rgba(24, 24, 27, 0.06)' : 'rgba(255, 255, 255, 0.1)',
                color: isLight ? '#52525b' : 'rgba(255, 255, 255, 0.72)',
                fontVariantNumeric: 'tabular-nums',
              }}
            >
              {unreadCount + teamInvites.length}
            </span>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
          {popoverScrolledDown && (
            <button
              type="button"
              onClick={() => setPopoverScrollLatestTrigger((n) => n + 1)}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                height: 26,
                padding: '0 9px',
                borderRadius: 999,
                border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.12)',
                background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                color: isLight ? '#4b5563' : 'rgba(255,255,255,0.75)',
                fontSize: 11.5,
                fontWeight: 500,
                cursor: 'pointer',
                transition: 'all 0.18s ease',
              }}
            >
              <ArrowUp size={12} />
              <span>{t('header.back_to_latest', '回到最新')}</span>
            </button>
          )}
          {unreadCount > 0 && (
            <button
              type="button"
              onClick={markAllNoticesRead}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                height: 26,
                padding: '0 9px',
                borderRadius: 999,
                border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.12)',
                background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                color: isLight ? '#4b5563' : 'rgba(255,255,255,0.75)',
                fontSize: 11.5,
                fontWeight: 500,
                cursor: 'pointer',
                transition: 'all 0.18s ease',
              }}
            >
              <CheckCheck size={12} />
              <span>{t('header.mark_all_read', '全部已读')}</span>
            </button>
          )}
          {(announcements.length > 0 || teamInvites.length > 0) && (
            <Tooltip
              title={t('header.open_in_modal', '窗口查看')}
              placement="bottom"
              color={isLight ? '#fff' : '#2b2b2b'}
              styles={{ container: { color: isLight ? '#1f2937' : '#fff' } }}
            >
              <button
                type="button"
                onClick={() => openNotificationModal()}
                aria-label={t('header.open_in_modal', '窗口查看')}
                style={{
                  width: 26,
                  height: 26,
                  borderRadius: 999,
                  border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.12)',
                  background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                  color: isLight ? '#4b5563' : 'rgba(255,255,255,0.75)',
                  display: 'inline-flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  cursor: 'pointer',
                  transition: 'all 0.18s ease',
                }}
              >
                <Maximize2 size={12.5} />
              </button>
            </Tooltip>
          )}
        </div>
      </div>

      <ConsoleNotificationFeed
        announcements={announcements}
        teamInvites={teamInvites}
        acceptingInviteId={acceptingInviteId}
        onAcceptTeamInvite={(inv) => {
          void handleAcceptTeamInvite(inv);
        }}
        onDeclineTeamInvite={(invId) => {
          void handleDeclineTeamInvite(invId);
        }}
        onNavigateTeamInvite={handleNavigateTeamInvite}
        unreadIds={unreadNoticeIds}
        scrollToLatestTrigger={popoverScrollLatestTrigger}
        onScrolledDownChange={setPopoverScrolledDown}
        onMarkRead={markNoticeRead}
        themeMode={isLight ? 'light' : 'dark'}
        siteName={siteName}
        variant="popover"
        maxHeight="min(480px, 64vh)"
      />
    </div>
  );

  return (
    <ConfigProvider
      theme={{
        token: getAntdThemeTokens(themeMode === 'light' ? 'light' : 'dark', Boolean(screens.xs)),
        components: {
          Layout: {
            /* siderBg handled by global */
          },
          Menu: {
            ...getSiderMenuTokens(themeMode === 'light' ? 'light' : 'dark', Boolean(screens.xs)),
            itemHeight: screens.xs ? 48 : 50,
            iconSize: 20,
            itemMarginInline: 12,
          }
        }
      }}
    >
      <div style={{ height: '100vh', display: 'flex', flexDirection: 'column', overflow: 'hidden', background: 'var(--dashboard)' }}>
        {isTeamMemberView && (
          <div
            style={{
              height: 36,
              flexShrink: 0,
              padding: screens.xs ? '0 10px' : '0 20px',
              background: isLight ? '#f4f4f5' : '#262626',
              borderBottom: isLight ? '1px solid #e4e4e7' : '1px solid #333333',
              color: isLight ? '#18181b' : '#f4f4f5',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              gap: 12,
              position: 'relative',
              zIndex: 1100,
            }}
          >
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 7,
                fontSize: 12.5,
                fontWeight: 500,
                minWidth: 0,
                overflow: 'hidden',
              }}
            >
              <Eye size={14} style={{ flexShrink: 0 }} />
              <span
                style={{
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {t('teams.viewing_member_banner', '正在查看成员空间：{{name}}{{uid}}（只读视角）', {
                  name: user?.nickname || user?.username || '',
                  uid: user?.uid ? ` · UID ${user.uid}` : '',
                })}
              </span>
            </div>
            <button
              type="button"
              onClick={() => exitTeamMemberView(currentTeamId)}
              style={{
                height: 24,
                padding: '0 10px',
                borderRadius: 6,
                border: `1px solid ${isLight ? 'rgba(24, 24, 27, 0.16)' : 'rgba(255, 255, 255, 0.18)'}`,
                background: isLight ? '#18181b' : '#f4f4f5',
                color: isLight ? '#fafafa' : '#09090b',
                fontSize: 12,
                fontWeight: 500,
                cursor: 'pointer',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                whiteSpace: 'nowrap',
                flexShrink: 0,
              }}
            >
              <LogOut size={12} />
              {t('teams.exit_member_view', '退出查看')}
            </button>
          </div>
        )}
        <Layout style={{ flex: 1, minHeight: 0, overflow: 'hidden', background: 'var(--dashboard)' }}>
        <Sider
          trigger={null}
          collapsible
          collapsed={collapsed}
          theme={themeMode}
          width={screens.xs ? 268 : 240}
          collapsedWidth={screens.xs ? 0 : 68}
          style={{
            boxShadow: 'none',
            borderRightWidth: screens.xs && collapsed ? 0 : 1,
            borderRightStyle: 'solid',
            borderRightColor: themeMode === 'light' ? '#e4e4e7' : '#1f1f23',
            background: themeMode === 'light' ? '#fafafa' : '#141414',
            zIndex: screens.xs ? 1050 : 10,
            position: screens.xs ? 'fixed' : 'relative',
            height: screens.xs && isTeamMemberView ? 'calc(100% - 36px)' : '100%',
            left: 0,
            top: screens.xs && isTeamMemberView ? 36 : 0,
            bottom: 0,
            overflow: 'hidden',
          }}
          className="custom-sider"
        >
          <div style={{ display: 'flex', flexDirection: 'column', height: '100%', minWidth: screens.xs ? 268 : undefined }}>
            {/* Logo Area：展开态固定宽度裁切 + 与图标轨交叉淡入，避免文字挤压 */}
            <div
              style={{
                height: screens.xs ? 52 : 56,
                position: 'relative',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                padding: '0 8px',
                borderBottom: themeMode === 'light' ? '1px solid #e4e4e7' : '1px solid #1f1f23',
                overflow: 'hidden',
                flexShrink: 0,
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  justifyContent: 'center',
                  width: screens.xs ? 252 : 224,
                  minWidth: screens.xs ? 252 : 224,
                  maxWidth: screens.xs ? 252 : 224,
                  opacity: collapsed ? 0 : 1,
                  transition: collapsed
                    ? 'opacity 0.1s ease'
                    : 'opacity 0.18s ease 0.12s',
                  pointerEvents: collapsed ? 'none' : 'auto',
                  ...(logoTitleHref ? { cursor: 'pointer', textDecoration: 'none', color: 'inherit' } : {}),
                }}
                {...(logoTitleHref
                  ? {
                      role: 'link',
                      tabIndex: 0,
                      onClick: goLogoTitle,
                      onKeyDown: (e: React.KeyboardEvent) => {
                        if (e.key === 'Enter' || e.key === ' ') {
                          e.preventDefault();
                          goLogoTitle();
                        }
                      },
                    }
                  : {})}
              >
                {siteLogo ? (
                  <img src={siteLogo} alt="logo" style={{ width: 20, height: 20, objectFit: 'contain', flexShrink: 0 }} />
                ) : (
                  <div className="flex items-center justify-center w-5 h-5 rounded bg-primary text-primary-foreground flex-shrink-0">
                    <Terminal className="w-3 h-3" />
                  </div>
                )}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 6,
                    minWidth: 0,
                    flexShrink: 1,
                    overflow: 'hidden',
                  }}
                >
                  <div
                    style={{
                      color: themeMode === 'light' ? '#1f2937' : '#fff',
                      margin: 0,
                      fontSize: siteName.length > 14 ? 12 : siteName.length > 10 ? 13 : siteName.length > 6 ? 14 : 16,
                      fontWeight: 700,
                      lineHeight: 1.2,
                      wordBreak: 'break-word',
                      minWidth: 0,
                    }}
                    title={siteName}
                  >
                    {siteName}
                  </div>
                  {!isUserEnd && renderAdminBadge()}
                </div>
              </div>
              {!screens.xs && (
                <div
                  style={{
                    position: 'absolute',
                    inset: 0,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    opacity: collapsed ? 1 : 0,
                    transition: collapsed
                      ? 'opacity 0.18s ease 0.12s'
                      : 'opacity 0.1s ease',
                    pointerEvents: collapsed ? 'auto' : 'none',
                    ...(logoTitleHref ? { cursor: 'pointer' } : {}),
                  }}
                  {...(logoTitleHref
                    ? {
                        role: 'link',
                        tabIndex: 0,
                        onClick: goLogoTitle,
                        onKeyDown: (e: React.KeyboardEvent) => {
                          if (e.key === 'Enter' || e.key === ' ') {
                            e.preventDefault();
                            goLogoTitle();
                          }
                        },
                      }
                    : {})}
                >
                  {siteLogo ? (
                    <img src={siteLogo} alt="logo" style={{ width: 24, height: 24, objectFit: 'contain' }} />
                  ) : (
                    <div className="flex items-center justify-center w-6 h-6 rounded-md bg-primary text-primary-foreground">
                      <Terminal className="w-3.5 h-3.5" />
                    </div>
                  )}
                </div>
              )}
            </div>
            <div
              className={wsZoneEntering ? 'ws-zone-sider-enter' : undefined}
              style={{ flex: 1, overflowY: 'auto', overflowX: 'hidden' }}
            >
              <ConfigProvider
                theme={{
                  components: {
                    Menu: getSiderMenuTokens(themeMode === 'light' ? 'light' : 'dark', Boolean(screens.xs)),
                  }
                }}
              >
                {menuReady && (
                <Menu
                  theme={themeMode}
                  mode="inline"
                  selectedKeys={[findSelectedKey(processedMenuItems)]}
                  openKeys={collapsed ? undefined : openKeys}
                  onOpenChange={(keys) => {
                    if (!collapsed) {
                      setOpenKeys(keys);
                    }
                  }}
                  items={processedMenuItems}
                  builtinPlacements={SIDER_SUBMENU_PLACEMENTS}
                  subMenuCloseDelay={0.18}
                  expandIcon={({ isOpen }) => (
                    <RightOutlined
                      className="ant-menu-submenu-expand-icon"
                      rotate={isOpen ? 90 : 0}
                      style={{ fontSize: 10 }}
                    />
                  )}
                  style={{ border: 'none', background: 'transparent', marginTop: 8 }}
                  onClick={() => {
                    if (screens.xs) setCollapsed(true);
                  }}
                />
                )}
              </ConfigProvider>
            </div>
            {isUserEnd ? (
              <div
                style={{
                  padding: `${collapsed ? 6 : 4}px 0 ${screens.xs ? 'calc(10px + env(safe-area-inset-bottom, 0px))' : '10px'}`,
                  flexShrink: 0,
                }}
              >
                <ConfigProvider
                  theme={{
                    components: {
                      Menu: getSiderMenuTokens(themeMode === 'light' ? 'light' : 'dark', Boolean(screens.xs)),
                    },
                  }}
                >
                  <Menu
                    theme={themeMode}
                    mode="inline"
                    selectable={false}
                    selectedKeys={[]}
                    items={[
                      {
                        key: 'user-settings',
                        icon: <SettingOutlined style={{ fontSize: '18px' }} />,
                        label: t('user_settings_modal.title', '设置'),
                      },
                    ]}
                    style={{ border: 'none', background: 'transparent' }}
                    onClick={() => {
                      if (screens.xs) setCollapsed(true);
                      openUserSettingsModal();
                    }}
                  />
                </ConfigProvider>
              </div>
            ) : (
              <div
                style={{
                  padding: `${collapsed ? 10 : 14}px ${collapsed ? 8 : 10}px ${screens.xs ? 'calc(14px + env(safe-area-inset-bottom, 0px))' : `${collapsed ? 10 : 14}px`}`,
                  borderTop: themeMode === 'light' ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)',
                  display: 'flex',
                  justifyContent: 'center',
                  flexShrink: 0,
                }}
              >
                <Button
                  type="text"
                  icon={<InfoCircleOutlined style={{ fontSize: screens.xs ? '20px' : '18px' }} />}
                  style={{ color: themeMode === 'light' ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', width: '100%', height: screens.xs ? 44 : undefined, fontSize: screens.xs ? 15 : undefined, display: 'flex', alignItems: 'center', justifyContent: 'center' }}
                  styles={{
                    icon: { display: 'inline-flex', alignItems: 'center', justifyContent: 'center', lineHeight: 1 },
                    content: { display: 'inline-flex', alignItems: 'center', lineHeight: 1 },
                  }}
                  onClick={showSystemAbout}
                  title={`${t('menu.system_about')}${settings?.is_open_source === true ? t('menu.edition_oss') : settings?.is_open_source === false ? t('menu.edition_commercial') : ''}`}
                >
                  {(!collapsed) && <span>{t('menu.system_about')}{settings?.is_open_source === true ? t('menu.edition_oss') : settings?.is_open_source === false ? t('menu.edition_commercial') : ''}</span>}
                </Button>
              </div>
            )}
          </div>
        </Sider>
        <Layout style={{
          marginLeft: (screens.xs || collapsed) ? 0 : 0,
          background: 'var(--dashboard)',
          position: 'relative',
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column',
        }}>
          <Header
            className="dashboard-top-nav-glass"
            style={{
              position: 'absolute',
              top: 0,
              left: 0,
              right: 0,
              zIndex: 100,
              padding: screens.xs ? '0 10px' : '0 24px 0 12px',
              background: isLight ? 'rgba(255, 255, 255, 0.92)' : 'rgba(0, 0, 0, 0.48)',
              backdropFilter: isLight ? 'blur(16px)' : 'blur(18px) saturate(180%)',
              WebkitBackdropFilter: isLight ? 'blur(16px)' : 'blur(18px) saturate(180%)',
              height: screens.xs ? 52 : 56,
              lineHeight: (screens.xs ? 52 : 56) + 'px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              borderBottom: isLight
                ? '1px solid rgba(0, 0, 0, 0.08)'
                : '1px solid rgba(255, 255, 255, 0.08)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', minWidth: 0, flexShrink: 1, overflow: 'hidden' }}>
              <Button
                type="text"
                icon={<SidebarIcon size={screens.xs ? 18 : 16} />}
                onClick={() => handleCollapsedChange(!collapsed)}
                style={{
                  width: screens.xs ? 36 : 32,
                  height: screens.xs ? 36 : 32,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: themeMode === 'light' ? '#71717a' : '#a1a1aa',
                  borderRadius: 6,
                  flexShrink: 0,
                }}
              />
              {screens.xs && (
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 6,
                    marginLeft: 6,
                    minWidth: 0,
                    overflow: 'hidden',
                    cursor: 'pointer'
                  }}
                  onClick={() => {
                    if (logoTitleHref) {
                      goLogoTitle();
                    } else {
                      navigate('/dashboard');
                    }
                  }}
                >
                  {siteLogo ? (
                    <img src={siteLogo} alt="logo" style={{ width: 20, height: 20, objectFit: 'contain', flexShrink: 0 }} />
                  ) : (
                    <div className="flex items-center justify-center w-5 h-5 rounded bg-primary text-primary-foreground flex-shrink-0">
                      <Terminal className="w-3 h-3" />
                    </div>
                  )}
                  <span
                    style={{
                      color: themeMode === 'light' ? '#1f2937' : '#fff',
                      margin: 0,
                      fontSize: siteName.length > 14 ? 13 : siteName.length > 10 ? 14 : 15,
                      fontWeight: 600,
                      whiteSpace: 'nowrap',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      lineHeight: 1.2,
                    }}
                    title={siteName}
                  >
                    {siteName}
                  </span>
                  {!isUserEnd && renderAdminBadge()}
                </div>
              )}
            </div>

            <div
              className="header-nav-actions"
              style={{ position: 'relative', display: 'flex', alignItems: 'center', gap: screens.xs ? 2 : 6, flexShrink: 0, lineHeight: 1 }}
              ref={(container) => {
                if (!container) return;
                requestAnimationFrame(() => {
                  if (!container.isConnected) return;
                  const pill = container.querySelector('.header-nav-hover-pill') as HTMLElement | null;
                  if (!pill) return;
                  const pt = (window as any).__tkeHeaderPointer as { x: number; y: number } | undefined;
                  const hovered = (
                    (pt ? document.elementFromPoint(pt.x, pt.y)?.closest('.ant-btn') : null) ||
                    container.querySelector('.ant-btn:hover')
                  ) as HTMLElement | null;
                  if (hovered && container.contains(hovered) && !hovered.closest('.header-avatar-wrap')) {
                    const cRect = container.getBoundingClientRect();
                    const bRect = hovered.getBoundingClientRect();
                    if (bRect.width > 0 && bRect.height > 0) {
                      const x = bRect.left - cRect.left;
                      const y = bRect.top - cRect.top;
                      const isCircle = hovered.classList.contains('ant-btn-circle');
                      const radius = isCircle ? `${bRect.height / 2}px` : '10px';
                      const baseTransform = `translate3d(${x}px, ${y}px, 0)`;
                      pill.dataset.lastTransform = baseTransform;
                      if (pill.dataset.visible !== '1') {
                        pill.style.transition = 'none';
                      }
                      pill.style.width = `${bRect.width}px`;
                      pill.style.height = `${bRect.height}px`;
                      pill.style.borderRadius = radius;
                      pill.style.transform = `${baseTransform} scale(1)`;
                      pill.style.opacity = '1';
                      pill.dataset.visible = '1';
                    }
                  }
                });
              }}
              onMouseDown={(e) => {
                (window as any).__tkeHeaderPointer = { x: e.clientX, y: e.clientY };
              }}
              onMouseMove={(e) => {
                (window as any).__tkeHeaderPointer = { x: e.clientX, y: e.clientY };
              }}
              onMouseOver={(e) => {
                (window as any).__tkeHeaderPointer = { x: e.clientX, y: e.clientY };
                const container = e.currentTarget;
                const pill = container.querySelector('.header-nav-hover-pill') as HTMLElement | null;
                if (!pill) return;
                const btn = (e.target as HTMLElement).closest('.ant-btn') as HTMLElement | null;
                if (!btn || !container.contains(btn) || btn.closest('.header-avatar-wrap')) {
                  if ((e.target as HTMLElement).closest('.header-avatar-wrap')) {
                    pill.dataset.visible = '0';
                    pill.style.opacity = '0';
                    if (pill.dataset.lastTransform) {
                      pill.style.transform = `${pill.dataset.lastTransform} scale(0.92)`;
                    }
                  }
                  return;
                }
                const cRect = container.getBoundingClientRect();
                const bRect = btn.getBoundingClientRect();
                const x = bRect.left - cRect.left;
                const y = bRect.top - cRect.top;
                const isCircle = btn.classList.contains('ant-btn-circle');
                const radius = isCircle ? `${bRect.height / 2}px` : '10px';
                const baseTransform = `translate3d(${x}px, ${y}px, 0)`;
                pill.dataset.lastTransform = baseTransform;
                if (pill.dataset.visible !== '1') {
                  pill.style.transition = 'none';
                  pill.style.width = `${bRect.width}px`;
                  pill.style.height = `${bRect.height}px`;
                  pill.style.borderRadius = radius;
                  pill.style.transform = `${baseTransform} scale(0.92)`;
                  void pill.offsetWidth;
                  pill.style.transition = 'transform 0.32s cubic-bezier(0.22, 1, 0.36, 1), width 0.32s cubic-bezier(0.22, 1, 0.36, 1), height 0.32s cubic-bezier(0.22, 1, 0.36, 1), border-radius 0.32s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease';
                  pill.style.transform = `${baseTransform} scale(1)`;
                  pill.style.opacity = '1';
                  pill.dataset.visible = '1';
                } else {
                  pill.style.transition = 'transform 0.32s cubic-bezier(0.22, 1, 0.36, 1), width 0.32s cubic-bezier(0.22, 1, 0.36, 1), height 0.32s cubic-bezier(0.22, 1, 0.36, 1), border-radius 0.32s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease';
                  pill.style.width = `${bRect.width}px`;
                  pill.style.height = `${bRect.height}px`;
                  pill.style.borderRadius = radius;
                  pill.style.transform = `${baseTransform} scale(1)`;
                  pill.style.opacity = '1';
                }
              }}
              onMouseLeave={(e) => {
                (window as any).__tkeHeaderPointer = { x: e.clientX, y: e.clientY };
                const pill = e.currentTarget.querySelector('.header-nav-hover-pill') as HTMLElement | null;
                if (!pill) return;
                pill.dataset.visible = '0';
                pill.style.opacity = '0';
                if (pill.dataset.lastTransform) {
                  pill.style.transform = `${pill.dataset.lastTransform} scale(0.92)`;
                }
              }}
            >
              <style>{`
                .header-badge.ant-badge {
                  display: inline-flex !important;
                  align-items: center;
                  justify-content: center;
                  height: ${screens.xs ? 34 : 40}px;
                }
                .header-badge.ant-badge .ant-badge-count {
                  z-index: 2;
                  top: ${screens.xs ? 6 : 8}px !important;
                  inset-inline-end: ${screens.xs ? 6 : 8}px !important;
                  margin-top: 0 !important;
                  min-width: 16px;
                  height: 16px;
                  padding: 0 4px;
                  font-size: 10px;
                  font-weight: 600;
                  line-height: 16px;
                  border-radius: 999px;
                  display: inline-flex;
                  align-items: center;
                  justify-content: center;
                  pointer-events: none;
                }
                .header-badge.ant-badge .ant-scroll-number-only,
                .header-badge.ant-badge .ant-scroll-number-only > p.ant-scroll-number-only-unit {
                  height: 16px;
                  line-height: 16px;
                }
                .header-nav-hover-pill {
                  position: absolute;
                  top: 0;
                  left: 0;
                  opacity: 0;
                  pointer-events: none;
                  z-index: 0;
                  will-change: transform, width, height, border-radius, opacity;
                  background: ${
                    themeMode === 'light'
                      ? 'rgba(0, 0, 0, 0.075)'
                      : 'rgba(255, 255, 255, 0.085)'
                  };
                  backdrop-filter: blur(10px) saturate(150%);
                  -webkit-backdrop-filter: blur(10px) saturate(150%);
                }
                .header-nav-actions .ant-btn:not(.ant-btn-primary) {
                  position: relative;
                  z-index: 1;
                  display: inline-flex !important;
                  align-items: center !important;
                  justify-content: center !important;
                  line-height: 1 !important;
                  background: transparent !important;
                  transition: color 0.22s ease, transform 0.22s ease !important;
                }
                .header-nav-actions .ant-btn:not(.ant-btn-primary):hover,
                .header-nav-actions .ant-btn:not(.ant-btn-primary):focus,
                .header-nav-actions .ant-btn:not(.ant-btn-primary):active {
                  background: transparent !important;
                }
                .header-nav-actions .ant-btn .ant-btn-icon {
                  display: inline-flex !important;
                  align-items: center !important;
                  justify-content: center !important;
                  line-height: 1 !important;
                  margin-inline-end: 0 !important;
                }
                .header-nav-actions .ant-btn > span:not(.ant-btn-icon) {
                  display: inline-flex !important;
                  align-items: center !important;
                  line-height: 1 !important;
                  margin-inline-start: 0 !important;
                }
                .header-nav-actions .ant-btn svg {
                  display: block;
                  transition: transform 0.28s cubic-bezier(0.34, 1.56, 0.64, 1);
                }
                .header-nav-actions .ant-btn:hover svg {
                  transform: scale(1.06);
                }
                .header-nav-actions .ant-btn:active svg {
                  transform: scale(0.95);
                }
              `}</style>
              <div className="header-nav-hover-pill" />
              <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                {headerNavReady && showMarketingMembership && couponCampaign && (
                  <Button
                    type="text"
                    icon={
                      <svg
                        width="20"
                        height="20"
                        viewBox="0 0 24 24"
                        fill="none"
                        xmlns="http://www.w3.org/2000/svg"
                      >
                        <path d="M3 7.5C3 6.11929 4.11929 5 5.5 5H18.5C19.8807 5 21 6.11929 21 7.5V8.6H3V7.5Z" fill={themeMode === 'light' ? '#9e9e9e' : '#7a7a7a'} />
                        <path d="M3 8.6H21V11.1H3V8.6Z" fill={themeMode === 'light' ? '#e0e0e0' : '#2e2e2e'} />
                        <path d="M3 11.1H21V16.5C21 17.8807 19.8807 19 18.5 19H5.5C4.11929 19 3 17.8807 3 16.5V11.1Z" fill={themeMode === 'light' ? '#757575' : '#9e9e9e'} />
                        <rect x="5.5" y="13.3" width="4.2" height="3" rx="0.8" fill={themeMode === 'light' ? '#e0e0e0' : '#2e2e2e'} />
                        <path d="M12.2 14.8H18" stroke={themeMode === 'light' ? '#b0b0b0' : '#555555'} strokeWidth="1.6" strokeLinecap="round" />
                      </svg>
                    }
                    style={{
                      color: themeMode === 'light' ? '#1f2937' : '#fff',
                      gap: 4,
                      fontSize: 14,
                      fontWeight: 500,
                      height: screens.xs ? 34 : 40,
                      width: screens.xs ? 34 : undefined,
                      padding: screens.xs ? 0 : '0 10px 0 7px',
                    }}
                    onClick={() => navigate(couponCampaignPath(couponCampaign.template_key, couponCampaign.route_key || couponCampaign.id), {
                      state: offerReturnState(`${location.pathname}${location.search}${location.hash}`),
                    })}
                  >
                    {!screens.xs && (
                      <span>{t('menu.coupon_records', '卡券订阅')}</span>
                    )}
                  </Button>
                )}
                {headerNavReady && isPluginVisibleForUser('model_marketplace') && (
                  <Button
                    type="text"
                    href="/models"
                    icon={
                      <svg
                        width="20"
                        height="20"
                        viewBox="0 0 24 24"
                        fill="none"
                        xmlns="http://www.w3.org/2000/svg"
                      >
                        <path d="M12 2.5L19.5 6.5L12 10.5L4.5 6.5Z" fill={themeMode === 'light' ? '#e0e0e0' : '#424242'} />
                        <path d="M3.5 8L11 12V20.5L3.5 16.5Z" fill={themeMode === 'light' ? '#b0b0b0' : '#555555'} />
                        <path d="M13 12L20.5 8V16.5L13 20.5Z" fill={themeMode === 'light' ? '#757575' : '#9e9e9e'} />
                      </svg>
                    }
                    style={{
                      color: themeMode === 'light' ? '#1f2937' : '#fff',
                      gap: 4,
                      fontSize: 14,
                      fontWeight: 500,
                      height: screens.xs ? 34 : 40,
                      width: screens.xs ? 34 : undefined,
                      padding: screens.xs ? 0 : '0 10px 0 7px',
                    }}
                    onClick={(e) => {
                      if (!e.metaKey && !e.ctrlKey) {
                        e.preventDefault();
                        navigate('/models');
                      }
                    }}
                  >
                    {!screens.xs && (
                      <span>{t('menu.model_marketplace', 'Models')}</span>
                    )}
                  </Button>
                )}

                {headerNavReady && isPluginVisibleForUser('docs_api') && (
                  <Button
                    type="text"
                    href="/docs"
                    icon={
                      <svg
                        width="20"
                        height="20"
                        viewBox="0 0 24 24"
                        fill="none"
                        xmlns="http://www.w3.org/2000/svg"
                      >
                        <rect x="8" y="2.5" width="2.6" height="5.8" rx="1.2" fill={themeMode === 'light' ? '#757575' : '#9e9e9e'} />
                        <rect x="13.4" y="2.5" width="2.6" height="5.8" rx="1.2" fill={themeMode === 'light' ? '#757575' : '#9e9e9e'} />
                        <path d="M4.5 7.5H19.5V10H4.5V7.5Z" fill={themeMode === 'light' ? '#e0e0e0' : '#2e2e2e'} />
                        <path d="M5 10H12V21C7.8 21 5 18.6 5 15.2V10Z" fill={themeMode === 'light' ? '#b0b0b0' : '#555555'} />
                        <path d="M12 10H19V15.2C19 18.6 16.2 21 12 21V10Z" fill={themeMode === 'light' ? '#757575' : '#9e9e9e'} />
                        <path d="M8.5 12.2V16.8" stroke={themeMode === 'light' ? '#757575' : '#2e2e2e'} strokeWidth="1.4" strokeLinecap="round" />
                        <path d="M15.5 12.2V16.8" stroke={themeMode === 'light' ? '#b0b0b0' : '#555555'} strokeWidth="1.4" strokeLinecap="round" />
                      </svg>
                    }
                    style={{
                      color: themeMode === 'light' ? '#1f2937' : '#fff',
                      gap: 4,
                      fontSize: 14,
                      fontWeight: 500,
                      height: screens.xs ? 34 : 40,
                      width: screens.xs ? 34 : undefined,
                      padding: screens.xs ? 0 : '0 10px 0 7px',
                    }}
                    onClick={(e) => {
                      if (!e.metaKey && !e.ctrlKey) {
                        e.preventDefault();
                        navigate('/docs');
                      }
                    }}
                  >
                    {!screens.xs && (
                      <span>{t('menu.relay_api', 'API教程')}</span>
                    )}
                  </Button>
                )}
              </div>

              {(enableThemeToggle || !isUserEnd) && (
                <Tooltip title={themeMode === 'light' ? t('header.switch_dark_mode', '切换暗色模式') : t('header.switch_light_mode', '切换亮色模式')} placement="bottom" color={themeMode === 'light' ? '#fff' : '#2b2b2b'} styles={{ container: { color: themeMode === 'light' ? '#1f2937' : '#fff' } }}>
                  <Button
                    type="text"
                    shape="circle"
                    onClick={toggleTheme}
                    icon={
                      themeMode === 'light'
                        ? (
                          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
                            <path d="M21 12.79A9 9 0 1111.21 3 7 7 0 0021 12.79Z" fill="#757575" />
                          </svg>
                        )
                        : (
                          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
                            <circle cx="12" cy="12" r="6" fill="#555555" />
                            <path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41" stroke="#9e9e9e" strokeWidth="2.2" strokeLinecap="round" />
                          </svg>
                        )
                    }
                    style={{ color: themeMode === 'light' ? '#1f2937' : '#fff', width: screens.xs ? 34 : 40, height: screens.xs ? 34 : 40, padding: 0 }}
                  />
                </Tooltip>
              )}

              {enableMultilingual && (
                <Dropdown menu={{ items: langItems, style: { maxHeight: 176, overflowY: 'auto' } }} placement="bottomRight">
                  <Button
                    type="text"
                    shape="circle"
                    icon={
                      <svg width="20" height="20" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
                        <circle cx="12" cy="12" r="8.5" stroke={themeMode === 'light' ? '#757575' : '#9e9e9e'} strokeWidth="2" />
                        <path d="M3.5 12h17" stroke={themeMode === 'light' ? '#b0b0b0' : '#555555'} strokeWidth="2" strokeLinecap="round" />
                        <ellipse cx="12" cy="12" rx="3.5" ry="8.5" stroke={themeMode === 'light' ? '#b0b0b0' : '#555555'} strokeWidth="2" />
                      </svg>
                    }
                    style={{ color: themeMode === 'light' ? '#1f2937' : '#fff', width: screens.xs ? 34 : 40, height: screens.xs ? 34 : 40, padding: 0 }}
                  />
                </Dropdown>
              )}

              {showTicketButton && (
                <Tooltip title={t('header.tickets', '工单')} placement="bottom" color={themeMode === 'light' ? '#fff' : '#2b2b2b'} styles={{ container: { color: themeMode === 'light' ? '#1f2937' : '#fff' } }}>
                  <Badge count={ticketUnread} overflowCount={99} offset={[-4, 4]} className="header-badge">
                    <Button
                      type="text"
                      shape="circle"
                      aria-label={t('header.tickets', '工单')}
                      icon={
                        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
                          <path d="M4 7.5A2.5 2.5 0 016.5 5h11A2.5 2.5 0 0120 7.5v2a1.6 1.6 0 000 3.2v3.8A2.5 2.5 0 0117.5 19h-11A2.5 2.5 0 014 16.5v-3.8a1.6 1.6 0 000-3.2v-2z" fill={themeMode === 'light' ? '#757575' : '#9e9e9e'} />
                          <path d="M9 9.2h6M9 12h6M9 14.8h3.5" stroke={themeMode === 'light' ? '#fff' : '#2e2e2e'} strokeWidth="1.4" strokeLinecap="round" />
                        </svg>
                      }
                      style={{ color: themeMode === 'light' ? '#1f2937' : '#fff', width: screens.xs ? 34 : 40, height: screens.xs ? 34 : 40, padding: 0 }}
                      onClick={() => navigate('/tickets')}
                    />
                  </Badge>
                </Tooltip>
              )}

              {!isUserEnd && isCardPoolMode(settings) && (
                <Tooltip title={t('settings.site_mode_card_pool_tip', '当前为卡池模式（用户端已关闭），点击前往站点设置')}>
                  <button
                    type="button"
                    onClick={() => navigate(`/${adminPath}/settings?tab=basic&subtab=site`)}
                    className="inline-flex items-center gap-1.5 rounded-full border border-zinc-300 dark:border-zinc-700 bg-zinc-100/90 dark:bg-zinc-800/90 hover:bg-zinc-200/80 dark:hover:bg-zinc-700/90 px-2.5 py-0.5 text-[11px] font-medium text-zinc-800 dark:text-zinc-200 transition-colors cursor-pointer mr-1 select-none"
                  >
                    <span className="h-1.5 w-1.5 rounded-full bg-zinc-900 dark:bg-zinc-100" />
                    {t('settings.site_mode_card_pool', '卡池模式')}
                  </button>
                </Tooltip>
              )}
              {!isUserEnd && isSiteMaintenanceMode(settings) && (
                <Tooltip title={t('settings.site_status_maintenance_tip', '当前处于关站维护模式，点击前往站点设置')}>
                  <button
                    type="button"
                    onClick={() => navigate(`/${adminPath}/settings?tab=basic&subtab=site`)}
                    className="inline-flex items-center gap-1.5 rounded-full border border-amber-500/30 bg-amber-500/10 hover:bg-amber-500/15 px-2.5 py-0.5 text-[11px] font-medium text-amber-700 dark:text-amber-300 transition-colors cursor-pointer mr-1 select-none"
                  >
                    <span className="h-1.5 w-1.5 rounded-full bg-amber-500" />
                    {t('settings.site_status_maintenance_short', '关站维护中')}
                  </button>
                </Tooltip>
              )}

              {!inTeam && (
              <Popover
                content={announcementContent}
                trigger="click"
                placement="bottomRight"
                overlayClassName="custom-premium-popover"
                open={announcementsDrawerVisible}
                onOpenChange={(next) => {
                  if (!next && announcementsDrawerVisible) {
                    markAllNoticesRead();
                    setPopoverScrolledDown(false);
                  }
                  setAnnouncementsDrawerVisible(next);
                  if (next) refreshTeamInvites(true);
                }}
                styles={{ container: { padding: 0, background: 'transparent', boxShadow: 'none' } }}
                motion={{ motionName: '' }}
                arrow={false}
              >
                <Tooltip title={t('header.notifications', '通知')} placement="bottom" color={themeMode === 'light' ? '#fff' : '#2b2b2b'} styles={{ container: { color: themeMode === 'light' ? '#1f2937' : '#fff' } }}>
                  <Badge count={unreadCount + teamInvites.length} overflowCount={99} offset={[-4, 4]} className="header-badge">
                    <Button
                      type="text"
                      shape="circle"
                      icon={
                        <svg
                          width="20"
                          height="20"
                          viewBox="0 0 24 24"
                          fill="none"
                          xmlns="http://www.w3.org/2000/svg"
                        >
                          <path d="M19 16v-6a7 7 0 00-14 0v6l-2 2h18l-2-2z" fill={themeMode === 'light' ? '#757575' : '#9e9e9e'} stroke={themeMode === 'light' ? '#757575' : '#9e9e9e'} strokeWidth="1.5" strokeLinejoin="round" />
                          <path d="M10 19a2 2 0 004 0" stroke={themeMode === 'light' ? '#b0b0b0' : '#555555'} strokeWidth="2.5" strokeLinecap="round" />
                        </svg>
                      }
                      style={{ color: themeMode === 'light' ? '#1f2937' : '#fff', width: screens.xs ? 34 : 40, height: screens.xs ? 34 : 40, padding: 0 }}
                    />
                  </Badge>
                </Tooltip>
              </Popover>
              )}

              <div className="header-avatar-wrap" style={{ display: 'flex', alignItems: 'center' }}>
                <UserAvatarMenu
                  isUserEnd={isUserEnd}
                  agreement={agreement}
                  workspaceSwitchOpen={workspaceSwitchOpen}
                  onWorkspaceSwitchOpenChange={setWorkspaceSwitchOpen}
                />
              </div>
            </div>

          </Header>
          <Content
            ref={contentRef}
            className="dashboard-console-content"
            style={{
            position: 'relative',
            zIndex: 1,
            margin: screens.xs ? '0 0 8px' : '0 12px 12px',
            // 顶栏浮层 + 10px 间距，滚动时内容穿过毛玻璃；移动端左右边距统一固定为 10px
            padding: screens.xs ? '62px 10px 10px' : '66px 16px 16px',
            minHeight: 280,
            background: 'transparent',
            borderRadius: screens.xs ? 0 : 8,
            overflow: 'auto',
            flex: 1,
            height: '100%',
            display: 'flex',
            flexDirection: 'column',
          }}>
            <style>{`
              @media (max-width: 767px) {
                .dashboard-console-content {
                  margin-left: 0 !important;
                  margin-right: 0 !important;
                  padding-left: 10px !important;
                  padding-right: 10px !important;
                }
              }
              @keyframes wsZoneStageArrive {
                0% {
                  opacity: 0;
                  transform: translate3d(0, 18px, 0) scale(0.976);
                }
                100% {
                  opacity: 1;
                  transform: none;
                }
              }
              @keyframes wsZoneSiderArrive {
                0% {
                  opacity: 0;
                  transform: translate3d(-10px, 0, 0);
                }
                100% {
                  opacity: 1;
                  transform: none;
                }
              }
              .ws-zone-stage-enter {
                animation: wsZoneStageArrive 0.56s cubic-bezier(0.16, 1, 0.3, 1);
              }
              .ws-zone-sider-enter {
                animation: wsZoneSiderArrive 0.46s cubic-bezier(0.16, 1, 0.3, 1);
              }
            `}</style>
            <div
              className={wsZoneEntering ? 'ws-zone-stage-enter' : undefined}
              style={{ flex: '1 0 auto', width: '100%', minWidth: 0 }}
            >
              {isUserEnd && isSiteMaintenanceMode(settings) && (
                <Alert
                  type="warning"
                  showIcon
                  style={{ marginBottom: 12 }}
                  title={t(
                    'settings.site_maintenance_banner',
                    '站点当前处于关站维护模式：可正常查看数据、启停或删除已有令牌，已分发 API 密钥调用不受影响；暂停新用户注册、找回密码、修改密码、充值与新建/编辑令牌。',
                  )}
                />
              )}
              {isUserEnd && isCardPoolMode(settings) && isAdminImpersonatedSession(user) && (
                <Alert
                  type="info"
                  showIcon
                  style={{ marginBottom: 12 }}
                  title={t(
                    'settings.card_pool_impersonate_banner',
                    '卡池模式 · 管理员代入视图：当前正在管理用户「{{username}}」，支持创建与查看令牌（敏感操作将验证当前操作管理员安全守卫）。',
                    { username: user?.username || '' },
                  )}
                />
              )}
              {!isTeamMemberView && <TotpNoticeBanner />}
              <ErrorBoundary key={isUserEnd ? `ws-${user?.current_team_id || 0}` : 'admin'}>
                <React.Suspense fallback={<div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', minHeight: 320 }}><Spin size="large" /></div>}>
                  <Outlet context={outletContextValue} />
                </React.Suspense>
              </ErrorBoundary>
            </div>
            {(site?.copyright || settings?.merchant?.contact) && (
              <div
                style={{
                  flexShrink: 0,
                  paddingTop: screens.xs ? 16 : 24,
                  paddingBottom: screens.xs ? 4 : 8,
                  textAlign: 'center',
                  fontSize: 12,
                  lineHeight: 1.5,
                  color: isLight ? 'rgba(0, 0, 0, 0.45)' : 'rgba(255, 255, 255, 0.35)',
                  userSelect: 'none',
                }}
              >
                {settings?.merchant?.contact && <div>{t('menu.merchant_contact', '客服联系方式')}：{settings.merchant.contact}</div>}
                {site?.copyright}
              </div>
            )}
          </Content>
          {screens.xs && !collapsed && (
            <div
              style={{
                position: 'fixed',
                top: isTeamMemberView ? 36 : 0,
                left: 0,
                right: 0,
                bottom: 0,
                background: 'rgba(0,0,0,0.5)',
                zIndex: 1040,
              }}
              onClick={() => setCollapsed(true)}
            />
          )}
        </Layout>
        </Layout>
      </div>

      {/* 登录控制台弹窗通知 / 大窗聊天通知流 */}
      <AnnouncementPopupModal
        announcements={announcements.length > 0 ? announcements : popupAnnouncements}
        dismissNoticeIds={popupDismissIds}
        teamInvites={teamInvites}
        acceptingInviteId={acceptingInviteId}
        onAcceptTeamInvite={(inv) => {
          void handleAcceptTeamInvite(inv);
        }}
        onDeclineTeamInvite={(invId) => {
          void handleDeclineTeamInvite(invId);
        }}
        onNavigateTeamInvite={handleNavigateTeamInvite}
        unreadIds={unreadNoticeIds}
        onMarkRead={markNoticeRead}
        onMarkAllRead={markAllNoticesRead}
        browseMode={popupBrowseMode}
        focusAnnouncementId={popupFocusId}
        focusTrigger={popupFocusTrigger}
        siteName={siteName}
        open={popupModalOpen && !bindPromptStatus.open && !userSettingsOpen}
        onClose={(dontShowToday, noticeIds) => {
          if (!popupBrowseMode) {
            markAllNoticesRead();
          }
          handleClosePopupModal(dontShowToday, noticeIds);
        }}
        themeMode={themeMode === 'light' ? 'light' : 'dark'}
      />

      {isUserEnd && <BindPromptModal onStatusChange={handleBindPromptStatusChange} />}

      {isUserEnd ? <UserSettingsModal /> : <AdminSecurityModal />}
    </ConfigProvider>
  );
};

export default DashboardLayout;
