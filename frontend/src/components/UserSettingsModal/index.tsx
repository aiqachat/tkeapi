/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Avatar,
  Button,
  ConfigProvider,
  Grid,
  Input,
  InputNumber,
  Modal,
  Select,
  Space,
  TimePicker,
  Tooltip,
  message,
} from 'antd';
import dayjs from 'dayjs';
import {
  CloseOutlined,
  DingdingOutlined,
  DiscordFilled,
  EditOutlined,
  EyeInvisibleOutlined,
  EyeOutlined,
  LinkOutlined,
  QqOutlined,
  SkypeFilled,
  WechatFilled,
  WechatWorkFilled,
  WhatsAppOutlined,
} from '@ant-design/icons';
import { BellRing, Check, ChevronDown, Monitor, Moon, Pencil, Sun, Terminal, Users, X } from 'lucide-react';
import { useLocation, useNavigate, useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import i18n, { implementedLanguages } from '../../i18n';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import useUserSettingsModalStore, { type SettingsTabKey } from '../../store/userSettingsModal';
import { LANG_NAME_MAP, persistUserLanguagePreference, resolveContentLang } from '../../utils/language';
import { browserTimezone } from '../../utils/timedisplay';
import {
  ALL_BOT_PLATFORMS,
  DEFAULT_BOT_PUSH_TIME,
  createDefaultBotChannelConfig,
  detectBotPlatform,
  normalizeBotPlatforms,
  normalizePushTime,
  parseNotificationPreferences,
  type BotChannelConfig,
  type BotPlatformType,
  type NotificationPreferences,
} from '../../utils/notificationPrefs';
import request from '../../utils/request';
import {
  fetchActivePlugins,
  isPluginAccessibleForUser,
  peekActivePlugins,
} from '../../utils/activePlugins';
import { apiErrMsg, SKIP_ERR } from '../../utils/apiErr';
import { solidAccent } from '../../theme/tokens';
import AppSwitch from '../AppSwitch';
import SmartSvgIcon from '../SmartSvgIcon';
import AccountSecuritySection from './AccountSecuritySection';
import AdvancedApiSection from './AdvancedApiSection';
import { ActionPillButton, InlineCollapsePanel } from './inlineSection';
import {
  USM_CONTROL_RADIUS,
  buildSharedInlineInteractionCss,
  getSharedSettingsTheme,
  useInlineAccordion,
} from './inlineSectionUtils';
import type { Plugin, User } from '../../types';

const SAVE_DEBOUNCE_MS = 450;

const BOT_PLATFORM_META: Record<
  BotPlatformType,
  { label: string; shortLabel: string; placeholder: string; hint: string }
> = {
  feishu: {
    get label() { return i18n.t('notifications.bot_feishu_label', '飞书 / Lark (Feishu)'); },
    get shortLabel() { return i18n.t('notifications.bot_feishu_short', '飞书 / Lark'); },
    placeholder: 'https://open.feishu.cn/open-apis/bot/v2/hook/...',
    get hint() { return i18n.t('notifications.bot_feishu_hint', '支持飞书 (open.feishu.cn) 与海外版 Lark (open.larksuite.com) 群自定义机器人 Webhook'); },
  },
  wecom: {
    get label() { return i18n.t('notifications.bot_wecom_label', '企业微信 (WeCom)'); },
    get shortLabel() { return i18n.t('header.im_wecom', '企业微信'); },
    placeholder: 'https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=...',
    get hint() { return i18n.t('notifications.bot_wecom_hint', '在企业微信群「添加群机器人」后复制 Webhook 地址'); },
  },
  dingtalk: {
    get label() { return i18n.t('notifications.bot_dingtalk_label', '钉钉 (DingTalk)'); },
    get shortLabel() { return i18n.t('header.im_dingtalk', '钉钉'); },
    placeholder: 'https://oapi.dingtalk.com/robot/send?access_token=...',
    get hint() { return i18n.t('notifications.bot_dingtalk_hint', '在钉钉群「智能群助手 → 添加自定义机器人」后复制 Webhook 地址'); },
  },
  slack: {
    label: 'Slack',
    shortLabel: 'Slack',
    placeholder: 'https://hooks.slack.com/services/T000.../B000.../XXXX...',
    get hint() { return i18n.t('notifications.bot_slack_hint', 'Slack 频道开启 Incoming Webhooks 后复制 Webhook URL'); },
  },
  discord: {
    label: 'Discord',
    shortLabel: 'Discord',
    placeholder: 'https://discord.com/api/webhooks/123456.../abcdef...',
    get hint() { return i18n.t('notifications.bot_discord_hint', 'Discord 频道设置 → 整合 (Integrations) → Webhooks 复制 Webhook URL'); },
  },
  telegram: {
    label: 'Telegram (TG)',
    shortLabel: 'Telegram',
    placeholder: '123456789:AAH_your_bot_token...',
    get hint() { return i18n.t('notifications.bot_telegram_hint', '填写 @BotFather 创建的 Bot Token（或 https://api.telegram.org/bot.../sendMessage）及接收消息的 Chat ID'); },
  },
};

function maskWebhookUrl(raw: string): string {
  const s = (raw || '').trim();
  if (!s) return '';
  if (!s.startsWith('http://') && !s.startsWith('https://')) {
    if (s.length <= 10) return '****';
    return `${s.slice(0, 6)}****${s.slice(-4)}`;
  }
  if (s.toLowerCase().startsWith('https://api.telegram.org/bot')) {
    return `https://api.telegram.org/bot****${s.slice(-8)}`;
  }
  if (s.length <= 24) return `${s.slice(0, 6)}****${s.slice(-4)}`;
  return `${s.slice(0, 28)}...${s.slice(-6)}`;
}

let cachedTimezoneOptions: Array<{
  label: string;
  value?: string;
  options: Array<{ value: string; label: string }>;
}> | null = null;

function getTimezoneOptions() {
  if (cachedTimezoneOptions) return cachedTimezoneOptions;
  const timezones =
    typeof Intl !== 'undefined' && typeof Intl.supportedValuesOf === 'function'
      ? Intl.supportedValuesOf('timeZone')
      : ['Asia/Shanghai', 'Asia/Tokyo', 'America/New_York', 'Europe/London', 'UTC'];

  const grouped: Record<string, Array<{ value: string; label: string }>> = {};
  const now = new Date();

  for (const tz of timezones) {
    const parts = tz.split('/');
    if (parts.length < 2) continue;
    const group = parts[0];
    let offset = '';
    try {
      const str = now.toLocaleString('en-US', { timeZone: tz, timeZoneName: 'shortOffset' });
      const match = str.match(/(GMT|UTC)([+-]\d{1,2}(:\d{2})?)/);
      if (match) {
        offset = ` (UTC${match[2]})`;
      } else if (str.includes('GMT') || str.includes('UTC')) {
        offset = ' (UTC+0)';
      }
    } catch {
      // ignore unsupported zone
    }
    if (!grouped[group]) grouped[group] = [];
    grouped[group].push({ value: tz, label: `${tz.replace(/_/g, ' ')}${offset}` });
  }

  cachedTimezoneOptions = Object.entries(grouped)
    .map(([group, options]) => ({
      label: group,
      options: options.sort((a, b) => a.label.localeCompare(b.label)),
    }))
    .sort((a, b) => a.label.localeCompare(b.label));

  return cachedTimezoneOptions;
}

const UserSettingsModal: React.FC = () => {
  const { t, i18n } = useTranslation();
  const location = useLocation();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const screens = Grid.useBreakpoint();
  const isMobile =
    Object.keys(screens).length > 0
      ? !screens.md
      : typeof window !== 'undefined' && window.innerWidth < 768;

  const { user, isLoggedIn, setUser } = useAuthStore();
  const { settings } = useSettingsStore();
  const { themeMode, themePreference, setThemePreference } = useThemeStore();
  const {
    open,
    requestedTab,
    openUserSettingsModal,
    closeUserSettingsModal,
    clearRequestedTab,
    triggerPageSecurityAction,
  } = useUserSettingsModalStore();

  const isLight = themeMode === 'light';
  const site = settings?.site;
  const siteName = site?.name || 'Tkeapi';
  const siteLogo = site?.logo || '';
  const systemVersion = (settings?.system_version || '').trim();
  const enableMultilingual = site?.enable_multilingual !== false;
  const enableThemeToggle = site?.enable_theme_toggle !== false;
  const inTeam = Number(user?.current_team_id || 0) > 0;
  const siteNotificationEnabled = Boolean(settings?.notification?.site_notification_enabled);
  const defaultThreshold = settings?.notification?.low_balance_threshold ?? 100.0;

  const [savingGeneral, setSavingGeneral] = useState(false);
  const [draftLang, setDraftLang] = useState<string | null>(null);
  const [draftTimezone, setDraftTimezone] = useState<string | null>(null);
  const [draftNotifPrefs, setDraftNotifPrefs] = useState<NotificationPreferences | null>(null);
  const [editingThreshold, setEditingThreshold] = useState(false);
  const [thresholdDraft, setThresholdDraft] = useState<number | null>(null);
  const botAccordion = useInlineAccordion<'bot'>();
  const [draftPlatform, setDraftPlatform] = useState<BotPlatformType>('feishu');
  const [draftBots, setDraftBots] = useState<Record<BotPlatformType, BotChannelConfig>>(() =>
    Object.fromEntries(
      ALL_BOT_PLATFORMS.map((p) => [p, createDefaultBotChannelConfig(p)]),
    ) as Record<BotPlatformType, BotChannelConfig>,
  );
  const [secretVisible, setSecretVisible] = useState(false);
  const [botTesting, setBotTesting] = useState(false);
  const [botSaving, setBotSaving] = useState(false);
  const [activePlugins, setActivePlugins] = useState<Plugin[]>(() => peekActivePlugins() ?? []);

  useEffect(() => {
    if (!open || !isLoggedIn) return;
    let cancelled = false;
    fetchActivePlugins()
      .then((res) => {
        if (!cancelled && Array.isArray(res?.active_plugins)) {
          setActivePlugins(res.active_plugins);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [open, isLoggedIn]);

  const hasAdvancedApiAccess = useMemo(() => {
    const plugin = activePlugins.find(
      (p) => p?.name === 'site_advanced_api' && Number(p?.is_enabled ?? 1) === 1,
    );
    if (!plugin || !user) return false;
    return isPluginAccessibleForUser(plugin, user, {
      isAdminConsole: user.role === 'admin',
    });
  }, [activePlugins, user]);

  const baseNotifPrefs = useMemo(
    () => parseNotificationPreferences(user?.notification_preferences, defaultThreshold),
    [user?.notification_preferences, defaultThreshold],
  );
  const notifPrefs = draftNotifPrefs ?? baseNotifPrefs;

  const pendingPrefsJsonRef = useRef<string | null>(null);
  const debounceTimerRef = useRef<number | null>(null);

  const flushNotifSave = useCallback(async () => {
    const prefsString = pendingPrefsJsonRef.current;
    if (!prefsString || !isLoggedIn) return;
    pendingPrefsJsonRef.current = null;
    const useSession = Boolean(sessionStorage.getItem('token'));
    try {
      const updated = (await request.put(
        '/user/profile',
        { notification_preferences: prefsString },
        SKIP_ERR as Record<string, unknown>,
      )) as unknown as User | null;
      if (updated?.id) {
        setUser(updated, useSession);
      } else {
        const latestUser = useAuthStore.getState().user;
        if (latestUser) {
          setUser({ ...latestUser, notification_preferences: prefsString }, useSession);
        }
      }
      setDraftNotifPrefs(null);
    } catch (error) {
      message.error(apiErrMsg(error, t('profile.edit_failed', '修改失败')));
      setDraftNotifPrefs(null);
    }
  }, [isLoggedIn, setUser, t]);

  const scheduleNotifSave = useCallback(
    (nextPrefs: NotificationPreferences) => {
      pendingPrefsJsonRef.current = JSON.stringify(nextPrefs);
      if (debounceTimerRef.current != null) {
        window.clearTimeout(debounceTimerRef.current);
      }
      debounceTimerRef.current = window.setTimeout(() => {
        debounceTimerRef.current = null;
        void flushNotifSave();
      }, SAVE_DEBOUNCE_MS);
    },
    [flushNotifSave],
  );

  useEffect(() => {
    return () => {
      if (debounceTimerRef.current != null) {
        window.clearTimeout(debounceTimerRef.current);
        debounceTimerRef.current = null;
      }
      if (pendingPrefsJsonRef.current) {
        void flushNotifSave();
      }
    };
  }, [flushNotifSave]);

  const handleClose = useCallback(() => {
    if (debounceTimerRef.current != null) {
      window.clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
    if (pendingPrefsJsonRef.current) {
      void flushNotifSave();
    } else {
      setDraftNotifPrefs(null);
    }
    setDraftLang(null);
    setDraftTimezone(null);
    setEditingThreshold(false);
    setThresholdDraft(null);
    botAccordion.activate(null);
    closeUserSettingsModal();
  }, [botAccordion, flushNotifSave, closeUserSettingsModal]);

  const navigateAndClose = useCallback(
    (to: string) => {
      handleClose();
      navigate(to);
    },
    [handleClose, navigate],
  );

  // 承接 OAuth 回调与快捷安全设置 URL 参数（?bind=mobile|email / ?action=setup_totp / ?wechat_action=* / ?google_action=*）
  useEffect(() => {
    if (!isLoggedIn) return;
    const bindTarget = searchParams.get('bind');
    const actionTarget = searchParams.get('action');
    const wechatAction = searchParams.get('wechat_action');
    const googleAction = searchParams.get('google_action');
    if (!bindTarget && !actionTarget && !wechatAction && !googleAction) return;

    const nextParams = new URLSearchParams(searchParams);
    nextParams.delete('bind');
    nextParams.delete('action');
    nextParams.delete('wechat_action');
    nextParams.delete('google_action');
    setSearchParams(nextParams, { replace: true });

    const refreshSessionUser = () => {
      request
        .get('/user/profile')
        .then((res) => {
          const latest = res as unknown as User | null;
          if (latest?.id) setUser(latest, Boolean(sessionStorage.getItem('token')));
        })
        .catch(() => {});
    };

    const onProfilePageInline = location.pathname === '/profile' && !open;

    if (bindTarget === 'mobile') {
      if (onProfilePageInline) {
        triggerPageSecurityAction('bind_mobile');
      } else {
        openUserSettingsModal({ tab: 'account', securityAction: 'bind_mobile' });
      }
      return;
    }
    if (bindTarget === 'email') {
      if (onProfilePageInline) {
        triggerPageSecurityAction('bind_email');
      } else {
        openUserSettingsModal({ tab: 'account', securityAction: 'bind_email' });
      }
      return;
    }
    if (actionTarget === 'setup_totp') {
      if (onProfilePageInline) {
        triggerPageSecurityAction('setup_totp');
      } else {
        openUserSettingsModal({ tab: 'account', securityAction: 'setup_totp' });
      }
      return;
    }

    let oauthSource: string | null = null;
    try {
      oauthSource = sessionStorage.getItem('tke_oauth_bind_source');
      sessionStorage.removeItem('tke_oauth_bind_source');
    } catch {
      // ignore storage errors
    }
    const stayOnProfilePage = oauthSource === 'page' && onProfilePageInline;

    if (wechatAction) {
      if (wechatAction === 'verified') {
        message.success(t('profile.wechat_verify_success', '身份验证通过，请用新微信扫码绑定'));
        if (stayOnProfilePage) {
          triggerPageSecurityAction('wechat_verified');
        } else {
          openUserSettingsModal({ tab: 'account', securityAction: 'wechat_verified' });
        }
      } else if (wechatAction === 'verify_failed') {
        message.error(t('profile.wechat_verify_failed', '验证失败：扫码微信与当前绑定的微信不一致'));
        if (!stayOnProfilePage) openUserSettingsModal({ tab: 'account' });
      } else if (wechatAction === 'bindok') {
        message.success(t('profile.wechat_bind_success', '微信绑定成功'));
        refreshSessionUser();
        if (!stayOnProfilePage) openUserSettingsModal({ tab: 'account' });
      } else if (wechatAction === 'bindconflict') {
        message.error(t('profile.wechat_bind_conflict', '该微信绑定账号数已达上限'));
        if (!stayOnProfilePage) openUserSettingsModal({ tab: 'account' });
      }
      return;
    }
    if (googleAction) {
      if (googleAction === 'verified') {
        if (stayOnProfilePage) {
          triggerPageSecurityAction('google_verified');
        } else {
          openUserSettingsModal({ tab: 'account', securityAction: 'google_verified' });
        }
      } else if (googleAction === 'verify_failed') {
        message.error(t('auth.google_verify_failed'));
        if (!stayOnProfilePage) openUserSettingsModal({ tab: 'account' });
      } else if (googleAction === 'bindok') {
        message.success(t('auth.google_bind_success'));
        refreshSessionUser();
        if (!stayOnProfilePage) openUserSettingsModal({ tab: 'account' });
      } else if (googleAction === 'bindconflict') {
        message.error(t('auth.google_bind_conflict'));
        if (!stayOnProfilePage) openUserSettingsModal({ tab: 'account' });
      }
    }
  }, [
    isLoggedIn,
    location.pathname,
    open,
    searchParams,
    setSearchParams,
    openUserSettingsModal,
    triggerPageSecurityAction,
    setUser,
    t,
  ]);

  const availableTabs = useMemo(() => {
    const list: Array<{ key: SettingsTabKey; label: string }> = [
      { key: 'general', label: t('user_settings_modal.tab_general', '常规配置') },
    ];
    if (isLoggedIn && siteNotificationEnabled) {
      list.push({ key: 'notifications', label: t('user_settings_modal.tab_notifications', '通知消息') });
    }
    if (isLoggedIn && !inTeam && hasAdvancedApiAccess) {
      list.push({ key: 'advanced_api', label: t('user_settings_modal.tab_advanced_api', '高级接口') });
    }
    if (isLoggedIn && !inTeam) {
      list.push({ key: 'account', label: t('user_settings_modal.tab_account', '用户安全') });
    }
    list.push({ key: 'about', label: t('menu.about_us', '关于我们') });
    return list;
  }, [isLoggedIn, siteNotificationEnabled, inTeam, hasAdvancedApiAccess, t]);

  const [selectedTab, setSelectedTab] = useState<SettingsTabKey>('general');
  const candidateTab = requestedTab ?? selectedTab;
  const activeTab: SettingsTabKey = availableTabs.some((item) => item.key === candidateTab)
    ? candidateTab
    : 'general';

  const handleSelectTab = (tab: SettingsTabKey) => {
    if (requestedTab) clearRequestedTab();
    setSelectedTab(tab);
  };

  const languageOptions = useMemo(() => {
    const supported = site?.supported_languages?.length ? site.supported_languages : ['zh', 'en'];
    return supported
      .filter((lng) => implementedLanguages.includes(lng))
      .map((lng) => ({
        value: lng,
        label: LANG_NAME_MAP[lng] || lng,
      }));
  }, [site]);

  const currentLangValue = useMemo(() => {
    const resolved = resolveContentLang(i18n.language);
    if (languageOptions.some((opt) => opt.value === i18n.language)) return i18n.language;
    if (languageOptions.some((opt) => opt.value === resolved)) return resolved;
    return languageOptions[0]?.value || 'zh';
  }, [i18n.language, languageOptions]);

  const currentTimezone = user?.timezone?.trim() || browserTimezone() || 'Asia/Shanghai';
  const selectedLang = draftLang ?? currentLangValue;
  const selectedTimezone = draftTimezone ?? currentTimezone;

  const handleSaveGeneral = async () => {
    if (savingGeneral) return;
    const useSession = Boolean(sessionStorage.getItem('token'));
    const langEnabled = enableMultilingual && languageOptions.length > 0;
    const langChanged =
      langEnabled &&
      (selectedLang !== currentLangValue ||
        (Boolean(isLoggedIn && user) && selectedLang !== user?.language));
    const tzChanged = Boolean(isLoggedIn && user && selectedTimezone !== user.timezone);

    setSavingGeneral(true);
    try {
      if (isLoggedIn && user && (langChanged || tzChanged)) {
        const payload: { language?: string; timezone?: string } = {};
        if (langChanged) payload.language = selectedLang;
        if (tzChanged) payload.timezone = selectedTimezone;
        const updated = (await request.put('/user/profile', payload)) as unknown as User | null;
        if (updated?.id) {
          setUser(updated, useSession);
        } else {
          setUser({ ...user, ...payload }, useSession);
        }
      }
      if (langEnabled) {
        if (selectedLang !== currentLangValue) {
          await i18n.changeLanguage(selectedLang);
        }
        if (!useSession) {
          persistUserLanguagePreference(selectedLang);
        }
      }
      setDraftLang(null);
      setDraftTimezone(null);
      message.success(t('settings.save_success', '设置保存成功'));
    } catch {
      // handled by global request interceptor
    } finally {
      setSavingGeneral(false);
    }
  };

  const updateNotifPref = useCallback(
    <K extends keyof NotificationPreferences>(key: K, value: NotificationPreferences[K]) => {
      const next = { ...notifPrefs, [key]: value };
      if (key !== 'do_not_disturb' && key !== 'low_balance_threshold' && value === true && notifPrefs.do_not_disturb) {
        next.do_not_disturb = false;
      }
      setDraftNotifPrefs(next);
      scheduleNotifSave(next);
    },
    [notifPrefs, scheduleNotifSave],
  );

  const commitThresholdEdit = useCallback(() => {
    const val = notifPrefs.low_balance_threshold ?? 0;
    const next =
      typeof thresholdDraft === 'number' && !Number.isNaN(thresholdDraft)
        ? Math.max(0, Math.round(thresholdDraft * 100) / 100)
        : 0;
    setEditingThreshold(false);
    setThresholdDraft(null);
    if (next !== val) {
      updateNotifPref('low_balance_threshold', next);
    }
  }, [notifPrefs.low_balance_threshold, thresholdDraft, updateNotifPref]);

  const handlePushToggle = async (nextChecked: boolean) => {
    if (!nextChecked) {
      updateNotifPref('push_notification', false);
      return;
    }
    if (typeof window === 'undefined' || !('Notification' in window)) {
      message.error(t('notifications.push_not_supported', '当前浏览器不支持桌面推送通知'));
      return;
    }
    try {
      const permission = await Notification.requestPermission();
      if (permission === 'granted') {
        message.success(t('notifications.subscribe_device_success', '桌面推送已开启'));
        updateNotifPref('push_notification', true);
      } else {
        message.warning(t('notifications.push_permission_denied', '请在浏览器设置中允许通知权限'));
        updateNotifPref('push_notification', false);
      }
    } catch {
      message.error(t('notifications.subscribe_failed', '开启推送失败'));
    }
  };

  const hasRealEmail = Boolean(user?.email && !user.email.endsWith('@tokensbyte.local'));
  const hasRealMobile = Boolean(user?.mobile);

  const enabledBotPlatforms = useMemo(
    () =>
      normalizeBotPlatforms(settings?.notification?.bot_platforms)
        .filter((x) => x.enabled)
        .map((x) => x.platform),
    [settings?.notification?.bot_platforms],
  );

  const visibleBoundBots = useMemo(() => {
    const byPlat = new Map(notifPrefs.bots.map((b) => [b.platform, b]));
    return enabledBotPlatforms
      .map((p) => byPlat.get(p))
      .filter((b): b is BotChannelConfig => Boolean(b && b.webhook_url.trim()));
  }, [enabledBotPlatforms, notifPrefs.bots]);

  const hasBoundBot = visibleBoundBots.length > 0;

  const dndAvailable = settings?.notification?.do_not_disturb_enabled !== false;
  const webAvailable = settings?.notification?.web_notification_enabled !== false;
  const pushAvailable = settings?.notification?.push_notification_enabled !== false;
  const emailAvailable = Boolean(settings?.notification?.email_balance_notification);
  const smsAvailable = Boolean(settings?.notification?.sms_balance_notification);
  const botBalanceAvailable = Boolean(settings?.notification?.bot_balance_notification);
  const botDigestAvailable = Boolean(settings?.notification?.bot_billing_digest_enabled);
  const botAnyAvailable = Boolean((botBalanceAvailable || botDigestAvailable) && enabledBotPlatforms.length > 0);
  const channelDisabled = dndAvailable && notifPrefs.do_not_disturb;
  const showThresholdRow = Boolean(smsAvailable || emailAvailable || botBalanceAvailable);

  const buildDraftMapFromPrefs = useCallback((): Record<BotPlatformType, BotChannelConfig> => {
    const map = {} as Record<BotPlatformType, BotChannelConfig>;
    for (const p of ALL_BOT_PLATFORMS) {
      const saved = notifPrefs.bots.find((b) => b.platform === p);
      map[p] = saved ? { ...saved, push_time: normalizePushTime(saved.push_time) } : createDefaultBotChannelConfig(p);
    }
    return map;
  }, [notifPrefs.bots]);

  const updateActiveDraftBot = useCallback(
    (patch: Partial<BotChannelConfig>) => {
      setDraftBots((prev) => ({
        ...prev,
        [draftPlatform]: { ...prev[draftPlatform], ...patch },
      }));
    },
    [draftPlatform],
  );

  const openBotPanel = (preferredPlatform?: BotPlatformType) => {
    if (botSaving) return;
    if (botAccordion.activeKey === 'bot') {
      if (preferredPlatform && enabledBotPlatforms.includes(preferredPlatform)) {
        setDraftPlatform(preferredPlatform);
        setSecretVisible(false);
      } else {
        botAccordion.activate(null);
      }
      return;
    }
    const initialPlatform =
      preferredPlatform && enabledBotPlatforms.includes(preferredPlatform)
        ? preferredPlatform
        : visibleBoundBots[0]?.platform || enabledBotPlatforms[0] || 'feishu';
    setDraftBots(buildDraftMapFromPrefs());
    setDraftPlatform(initialPlatform);
    setSecretVisible(false);
    botAccordion.activate('bot');
  };

  const handleWebhookInputChange = (val: string) => {
    const trimmed = val.trim();
    const detected = trimmed ? detectBotPlatform(trimmed, draftPlatform) : draftPlatform;
    if (detected !== draftPlatform && enabledBotPlatforms.includes(detected)) {
      const savedOnCurrent = notifPrefs.bots.find((b) => b.platform === draftPlatform);
      setDraftBots((prev) => ({
        ...prev,
        [draftPlatform]: savedOnCurrent
          ? { ...savedOnCurrent }
          : { ...prev[draftPlatform], webhook_url: '' },
        [detected]: {
          ...prev[detected],
          webhook_url: val,
        },
      }));
      setDraftPlatform(detected);
      setSecretVisible(false);
      return;
    }
    updateActiveDraftBot({ webhook_url: val });
  };

  const persistBotPrefsNow = async (next: NotificationPreferences): Promise<boolean> => {
    if (debounceTimerRef.current != null) {
      window.clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
    pendingPrefsJsonRef.current = null;
    setBotSaving(true);
    try {
      const prefsString = JSON.stringify(next);
      const useSession = Boolean(sessionStorage.getItem('token'));
      const updated = (await request.put(
        '/user/profile',
        { notification_preferences: prefsString },
        SKIP_ERR as Record<string, unknown>,
      )) as unknown as User | null;
      if (updated?.id) {
        setUser(updated, useSession);
      } else {
        const latestUser = useAuthStore.getState().user;
        if (latestUser) {
          setUser({ ...latestUser, notification_preferences: prefsString }, useSession);
        }
      }
      setDraftNotifPrefs(null);
      return true;
    } catch (e) {
      message.error(apiErrMsg(e, t('notifications.bot_save_failed', '保存机器人配置失败，请检查 Webhook 地址格式')));
      return false;
    } finally {
      setBotSaving(false);
    }
  };

  const handleSaveBotConfig = async () => {
    if (botSaving) return;
    const orderedPlatforms: BotPlatformType[] = [
      ...enabledBotPlatforms,
      ...ALL_BOT_PLATFORMS.filter((p) => !enabledBotPlatforms.includes(p)),
    ];

    const nextBots: BotChannelConfig[] = [];
    for (const p of orderedPlatforms) {
      const item = draftBots[p];
      const trimmedUrl = (item?.webhook_url || '').trim();
      const trimmedChatId = (item?.chat_id || '').trim();
      const trimmedSecret = (item?.secret || '').trim();
      if (!trimmedUrl) {
        if (enabledBotPlatforms.includes(p) && ((p === 'telegram' && trimmedChatId) || trimmedSecret)) {
          setDraftPlatform(p);
          message.warning(
            p === 'telegram'
              ? t('notifications.bot_tg_token_required', '请填写 Telegram Bot Token 或 Webhook URL')
              : t('notifications.bot_webhook_required', '请填写机器人 Webhook URL'),
          );
          return;
        }
        continue;
      }
      const detected = detectBotPlatform(trimmedUrl, p);
      const isUntouchedLegacyHidden =
        !enabledBotPlatforms.includes(detected) &&
        notifPrefs.bots.some((b) => b.platform === detected && b.webhook_url.trim() === trimmedUrl);
      if (!enabledBotPlatforms.includes(detected) && !isUntouchedLegacyHidden) {
        setDraftPlatform(p);
        message.warning(t('notifications.bot_platform_disabled_err', '该机器人平台当前未开放'));
        return;
      }
      const finalPlat = detected;
      if (finalPlat === 'telegram' && !trimmedChatId) {
        setDraftPlatform(p);
        message.warning(t('notifications.bot_tg_chat_id_required', '使用 Telegram 机器人时，请填写 Chat ID'));
        return;
      }
      const normalized: BotChannelConfig = {
        platform: finalPlat,
        enabled: item.enabled !== false,
        webhook_url: trimmedUrl,
        secret: trimmedSecret,
        chat_id: trimmedChatId,
        balance_notify: Boolean(item.balance_notify),
        digest_daily: Boolean(item.digest_daily),
        digest_weekly: Boolean(item.digest_weekly),
        digest_monthly: Boolean(item.digest_monthly),
        push_time: normalizePushTime(item.push_time),
      };
      const existIdx = nextBots.findIndex((b) => b.platform === finalPlat);
      if (existIdx >= 0) {
        nextBots[existIdx] = normalized;
      } else {
        nextBots.push(normalized);
      }
    }

    const activeCurEmpty = !(draftBots[draftPlatform]?.webhook_url || '').trim();
    const activeWasPreviouslySaved = notifPrefs.bots.some((b) => b.platform === draftPlatform);
    const nothingChangedInBots = JSON.stringify(nextBots) === JSON.stringify(notifPrefs.bots);

    if (
      (nextBots.length === 0 && notifPrefs.bots.length === 0) ||
      (activeCurEmpty && !activeWasPreviouslySaved && nothingChangedInBots)
    ) {
      message.warning(
        draftPlatform === 'telegram'
          ? t('notifications.bot_tg_token_required', '请填写 Telegram Bot Token 或 Webhook URL')
          : t('notifications.bot_webhook_required', '请填写机器人 Webhook URL'),
      );
      return;
    }

    const anyEnabled = nextBots.some((b) => b.enabled);
    const next: NotificationPreferences = {
      ...notifPrefs,
      bots: nextBots,
      bot_enabled: nextBots.length > 0 && anyEnabled,
      do_not_disturb: anyEnabled ? false : notifPrefs.do_not_disturb,
    };

    const ok = await persistBotPrefsNow(next);
    if (ok) {
      botAccordion.activate(null);
      message.success(t('notifications.bot_save_success', '机器人配置已保存'));
    }
  };

  const handleUnbindCurrentPlatform = async () => {
    if (botSaving) return;
    const targetPlat = draftPlatform;
    const wasSaved = notifPrefs.bots.some((b) => b.platform === targetPlat);
    setDraftBots((prev) => ({
      ...prev,
      [targetPlat]: createDefaultBotChannelConfig(targetPlat),
    }));
    setSecretVisible(false);

    if (!wasSaved) return;

    const remaining = notifPrefs.bots.filter((b) => b.platform !== targetPlat);
    const next: NotificationPreferences = {
      ...notifPrefs,
      bots: remaining,
      bot_enabled: remaining.length > 0 ? notifPrefs.bot_enabled && remaining.some((b) => b.enabled) : false,
    };
    const ok = await persistBotPrefsNow(next);
    if (ok) {
      const platLabel = BOT_PLATFORM_META[targetPlat]?.shortLabel || targetPlat;
      message.success(
        t('notifications.bot_platform_unbound_success', '已解绑 {{platform}} 机器人', {
          platform: platLabel,
        }),
      );
      if (remaining.length === 0) {
        botAccordion.activate(null);
      } else {
        const nextFocus = remaining.find((b) => enabledBotPlatforms.includes(b.platform))?.platform;
        if (nextFocus) setDraftPlatform(nextFocus);
      }
    }
  };

  const handleTestBotInline = async () => {
    if (botTesting) return;
    const cur = draftBots[draftPlatform] || createDefaultBotChannelConfig(draftPlatform);
    const trimmedUrl = cur.webhook_url.trim();
    const trimmedChatId = cur.chat_id.trim();
    if (!trimmedUrl) {
      message.warning(
        draftPlatform === 'telegram'
          ? t('notifications.bot_test_tg_token_required', '请先填写 Telegram Bot Token')
          : t('notifications.bot_test_webhook_required', '请先填写机器人 Webhook URL'),
      );
      return;
    }
    const detectedPlat = detectBotPlatform(trimmedUrl, draftPlatform);
    if (!enabledBotPlatforms.includes(detectedPlat)) {
      message.warning(t('notifications.bot_platform_disabled_err', '该机器人平台当前未开放'));
      return;
    }
    if (detectedPlat === 'telegram' && !trimmedChatId) {
      message.warning(t('notifications.bot_test_tg_chat_id_required', '请先填写 Telegram Chat ID'));
      return;
    }
    setBotTesting(true);
    try {
      const res = (await request.post(
        '/user/notification/bot/test',
        {
          bot_platform: detectedPlat,
          bot_webhook_url: trimmedUrl,
          bot_secret: cur.secret.trim(),
          bot_chat_id: trimmedChatId,
        },
        SKIP_ERR as Record<string, unknown>,
      )) as unknown as { success?: boolean; message?: string } | null;
      if (res?.success) {
        message.success(res.message || t('notifications.bot_test_sent', '测试通知已发送'));
      } else {
        message.error(res?.message || t('notifications.bot_test_send_failed', '发送失败'));
      }
    } catch (e) {
      message.error(apiErrMsg(e, t('notifications.bot_test_error', '测试机器人通知发送失败')));
    } finally {
      setBotTesting(false);
    }
  };

  const handleBotToggle = (nextEnabled: boolean) => {
    if (!hasBoundBot) {
      if (!inTeam) {
        openBotPanel();
      } else {
        message.warning(t('notifications.bind_bot_first', '请先前往个人空间配置并绑定群机器人 Webhook'));
      }
      return;
    }
    if (!nextEnabled) {
      const next: NotificationPreferences = {
        ...notifPrefs,
        bot_enabled: false,
      };
      setDraftNotifPrefs(next);
      scheduleNotifSave(next);
      return;
    }
    const allBotsPaused = notifPrefs.bots.every((b) => !b.enabled);
    const nextBots = allBotsPaused
      ? notifPrefs.bots.map((b) => ({ ...b, enabled: true }))
      : notifPrefs.bots;
    const next: NotificationPreferences = {
      ...notifPrefs,
      bots: nextBots,
      bot_enabled: true,
      do_not_disturb: false,
    };
    setDraftNotifPrefs(next);
    scheduleNotifSave(next);
  };

  const palette = isLight
    ? {
        shellBorder: '#e4e4e7',
        shellShadow: '0 24px 60px rgba(0, 0, 0, 0.14), 0 4px 16px rgba(0, 0, 0, 0.06)',
        railBg: '#fafafa',
        railBorder: '#e4e4e7',
        contentBg: '#ffffff',
        textPrimary: '#18181b',
        textSecondary: '#71717a',
        textMuted: '#a1a1aa',
        navActiveBg: 'rgba(0, 0, 0, 0.045)',
        navHoverBg: 'rgba(0, 0, 0, 0.04)',
        cardBg: '#ffffff',
        cardBorder: '#e4e4e7',
        rowDivider: '#f1f1f4',
        pillBg: '#f4f4f5',
        pillBorder: '#e4e4e7',
        pillHoverBorder: '#d4d4d8',
        pillActiveBg: '#ffffff',
        pillActiveText: '#18181b',
        pillInactiveText: '#71717a',
        pillActiveShadow: '0 1px 2px rgba(0, 0, 0, 0.08)',
      }
    : {
        shellBorder: 'rgba(255, 255, 255, 0.1)',
        shellShadow: '0 28px 70px rgba(0, 0, 0, 0.72), 0 4px 20px rgba(0, 0, 0, 0.45)',
        railBg: '#141414',
        railBorder: '#1f1f23',
        contentBg: '#0b0b0d',
        textPrimary: '#f4f4f5',
        textSecondary: 'rgba(255, 255, 255, 0.55)',
        textMuted: 'rgba(255, 255, 255, 0.42)',
        navActiveBg: 'rgba(255, 255, 255, 0.06)',
        navHoverBg: 'rgba(255, 255, 255, 0.04)',
        cardBg: 'rgba(255, 255, 255, 0.015)',
        cardBorder: 'rgba(255, 255, 255, 0.09)',
        rowDivider: 'rgba(255, 255, 255, 0.06)',
        pillBg: 'rgba(255, 255, 255, 0.04)',
        pillBorder: 'rgba(255, 255, 255, 0.1)',
        pillHoverBorder: 'rgba(255, 255, 255, 0.2)',
        pillActiveBg: 'rgba(255, 255, 255, 0.14)',
        pillActiveText: '#ffffff',
        pillInactiveText: 'rgba(255, 255, 255, 0.55)',
        pillActiveShadow: 'inset 0 1px 0 rgba(255, 255, 255, 0.08)',
      };

  const avatarAccent = solidAccent(isLight ? 'light' : 'dark');
  const userInitial =
    user?.nickname?.charAt(0)?.toUpperCase() || user?.username?.charAt(0)?.toUpperCase() || '?';
  const displayName = user?.nickname || user?.username || 'User';
  const userSubLine = hasRealEmail
    ? user!.email
    : user?.mobile || (user?.uid ? `UID: ${user.uid}` : '');

  const buildGroupCard = (title: string, rows: React.ReactNode[]) => {
    const validRows = rows.filter(Boolean);
    if (validRows.length === 0) return null;
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
        <div style={{ fontSize: 13, fontWeight: 500, color: palette.textPrimary }}>{title}</div>
        <div
          style={{
            borderRadius: USM_CONTROL_RADIUS,
            border: `1px solid ${palette.cardBorder}`,
            background: palette.cardBg,
            overflow: 'hidden',
          }}
        >
          {validRows.map((row, idx) => (
            <div
              key={idx}
              style={{
                borderTop: idx > 0 ? `1px solid ${palette.rowDivider}` : undefined,
              }}
            >
              {row}
            </div>
          ))}
        </div>
      </div>
    );
  };

  const buildRow = (
    label: React.ReactNode,
    control: React.ReactNode,
    description?: React.ReactNode,
  ) => (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: isMobile ? 12 : 16,
        padding: isMobile ? '13px 14px' : '13px 18px',
        minHeight: 54,
      }}
    >
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ fontSize: 13.5, fontWeight: 400, color: palette.textPrimary, lineHeight: 1.4 }}>
          {label}
        </div>
        {description && (
          <div
            style={{
              fontSize: 12,
              color: palette.textSecondary,
              marginTop: 2,
              lineHeight: 1.4,
              wordBreak: 'break-word',
            }}
          >
            {description}
          </div>
        )}
      </div>
      <div
        style={{
          flexShrink: 0,
          maxWidth: isMobile ? '62%' : undefined,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'flex-end',
          gap: 8,
        }}
      >
        {control}
      </div>
    </div>
  );

  const buildPaneHeader = (title: string, desc: string, extra?: React.ReactNode) =>
    isMobile ? (
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
        }}
      >
        <div
          style={{
            fontSize: 12.5,
            color: palette.textSecondary,
            lineHeight: 1.5,
            minWidth: 0,
            flex: 1,
          }}
        >
          {desc}
        </div>
        {extra && <div style={{ flexShrink: 0 }}>{extra}</div>}
      </div>
    ) : (
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 16,
        }}
      >
        <div style={{ minWidth: 0, flex: 1 }}>
          <h3
            style={{
              margin: 0,
              fontSize: 20,
              fontWeight: 600,
              color: palette.textPrimary,
              letterSpacing: '-0.01em',
            }}
          >
            {title}
          </h3>
          <div style={{ fontSize: 13, color: palette.textSecondary, marginTop: 5, lineHeight: 1.5 }}>
            {desc}
          </div>
        </div>
        {extra && <div style={{ flexShrink: 0 }}>{extra}</div>}
      </div>
    );

  const generalPane =
    activeTab === 'general' ? (
      <>
        {buildPaneHeader(
          t('user_settings_modal.tab_general', '常规配置'),
          t('user_settings_modal.general_desc', '配置界面显示语言、时区与视觉主题偏好。'),
          <Button
            type="primary"
            loading={savingGeneral}
            onClick={() => void handleSaveGeneral()}
          >
            {t('common.save', '保存')}
          </Button>,
        )}

        <div style={{ display: 'flex', flexDirection: 'column', gap: isMobile ? 18 : 22, marginTop: isMobile ? 14 : 24 }}>
          {buildGroupCard(t('user_settings_modal.group_region', '语言与地区'), [
            enableMultilingual && languageOptions.length > 0
              ? buildRow(
                  t('user_settings_modal.language', '界面语言'),
                  <Select
                    className="usm-compact-select"
                    value={selectedLang}
                    options={languageOptions}
                    disabled={savingGeneral}
                    onChange={(val) => setDraftLang(val)}
                    popupMatchSelectWidth={false}
                    style={{ minWidth: isMobile ? 96 : 100, maxWidth: '100%' }}
                  />,
                )
              : null,
            isLoggedIn
              ? buildRow(
                  t('profile.timezone', '时区'),
                  <Select
                    className="usm-compact-select"
                    showSearch
                    value={selectedTimezone}
                    options={getTimezoneOptions()}
                    disabled={savingGeneral}
                    onChange={(val) => setDraftTimezone(val)}
                    popupMatchSelectWidth={false}
                    listHeight={isMobile ? 200 : 256}
                    style={{ minWidth: isMobile ? 140 : 160, maxWidth: isMobile ? 200 : 250 }}
                    filterOption={(input, option) => {
                      const opt = option as { label?: string; value?: string } | undefined;
                      return (
                        String(opt?.label ?? '').toLowerCase().includes(input.toLowerCase()) ||
                        String(opt?.value ?? '').toLowerCase().includes(input.toLowerCase())
                      );
                    }}
                  />,
                )
              : null,
          ])}

          {buildGroupCard(t('user_settings_modal.tab_appearance', '外观'), [
            enableThemeToggle
              ? buildRow(
                  t('user_settings_modal.theme_label', '主题'),
                  <div className="usm-segmented-pill" role="radiogroup" aria-label={t('user_settings_modal.theme_label', '主题')}>
                    {(
                      [
                        {
                          key: 'system' as const,
                          title: t('user_settings_modal.theme_system', '跟随系统'),
                          icon: <Monitor size={14} strokeWidth={1.9} />,
                        },
                        {
                          key: 'light' as const,
                          title: t('user_settings_modal.theme_light', '浅色模式'),
                          icon: <Sun size={14} strokeWidth={1.9} />,
                        },
                        {
                          key: 'dark' as const,
                          title: t('user_settings_modal.theme_dark', '深色模式'),
                          icon: <Moon size={14} strokeWidth={1.9} />,
                        },
                      ]
                    ).map((opt) => {
                      const active = themePreference === opt.key;
                      return (
                        <Tooltip key={opt.key} title={isMobile ? undefined : opt.title} placement="top">
                          <button
                            type="button"
                            role="radio"
                            aria-checked={active}
                            aria-label={opt.title}
                            className={`usm-segmented-btn icon-only${active ? ' is-active' : ''}`}
                            onClick={() => setThemePreference(opt.key)}
                          >
                            {opt.icon}
                          </button>
                        </Tooltip>
                      );
                    })}
                  </div>,
                )
              : null,
          ])}
        </div>
      </>
    ) : null;

  const notificationsPane =
    activeTab === 'notifications' ? (
      <>
        {buildPaneHeader(
          t('user_settings_modal.tab_notifications', '通知消息'),
          t('notifications.page_desc', '管理您接收平台公告、系统提醒与账户余额预警的方式。'),
        )}

        <div style={{ display: 'flex', flexDirection: 'column', gap: isMobile ? 18 : 22, marginTop: isMobile ? 14 : 24 }}>
          {buildGroupCard(t('user_settings_modal.group_channels', '通知渠道'), [
            dndAvailable
              ? buildRow(
                  t('notifications.dnd_title', '勿扰模式'),
                  <AppSwitch
                    checked={notifPrefs.do_not_disturb}
                    onChange={(val) => updateNotifPref('do_not_disturb', val)}
                  />,
                  t('notifications.dnd_desc', '开启后将暂停所有渠道通知提醒'),
                )
              : null,
            webAvailable
              ? buildRow(
                  t('user_settings_modal.notif_web', '站内通知'),
                  <AppSwitch
                    checked={notifPrefs.web_notification && !channelDisabled}
                    onChange={(val) => updateNotifPref('web_notification', val)}
                  />,
                  t('notifications.web_desc', '在控制台顶部铃铛展示公告与消息提醒'),
                )
              : null,
            pushAvailable
              ? buildRow(
                  t('user_settings_modal.notif_push', '浏览器推送'),
                  <AppSwitch
                    checked={notifPrefs.push_notification && !channelDisabled}
                    onChange={(val) => void handlePushToggle(val)}
                  />,
                  t('notifications.push_desc', '通过浏览器系统通知推送最新动态'),
                )
              : null,
            emailAvailable
              ? buildRow(
                  t('user_settings_modal.notif_email', '邮件提醒'),
                  <AppSwitch
                    checked={notifPrefs.email_notification && hasRealEmail && !channelDisabled}
                    onChange={(val) => {
                      if (val && !hasRealEmail) {
                        message.warning(t('notifications.bind_email_first', '请先绑定邮箱账号'));
                        if (!inTeam) {
                          openUserSettingsModal({ tab: 'account', securityAction: 'bind_email' });
                        }
                        return;
                      }
                      updateNotifPref('email_notification', val);
                    }}
                  />,
                  hasRealEmail ? user?.email : t('notifications.email_unbound', '尚未绑定邮箱'),
                )
              : null,
            smsAvailable
              ? buildRow(
                  t('user_settings_modal.notif_sms', '短信提醒'),
                  <AppSwitch
                    checked={notifPrefs.sms_notification && hasRealMobile && !channelDisabled}
                    onChange={(val) => {
                      if (val && !hasRealMobile) {
                        message.warning(t('notifications.bind_phone_first', '请先绑定手机号码'));
                        if (!inTeam) {
                          openUserSettingsModal({ tab: 'account', securityAction: 'bind_mobile' });
                        }
                        return;
                      }
                      updateNotifPref('sms_notification', val);
                    }}
                  />,
                  hasRealMobile ? user?.mobile : t('notifications.sms_unbound', '尚未绑定手机号'),
                )
              : null,
            botAnyAvailable
              ? (() => {
                  const botPanelOpen = botAccordion.activeKey === 'bot';
                  const activeDraft = draftBots[draftPlatform] || createDefaultBotChannelConfig(draftPlatform);
                  const activeHasUrl = Boolean(activeDraft.webhook_url.trim());
                  const activeWasSaved = notifPrefs.bots.some((b) => b.platform === draftPlatform);
                  const activeHasDigest =
                    botDigestAvailable &&
                    Boolean(activeDraft.digest_daily || activeDraft.digest_weekly || activeDraft.digest_monthly);
                  const pushTimeStr = normalizePushTime(activeDraft.push_time || DEFAULT_BOT_PUSH_TIME);
                  const [pushHour, pushMinute] = pushTimeStr.split(':').map(Number);
                  const pushTimeDayjs = dayjs().hour(pushHour).minute(pushMinute).second(0);

                  const botDescNode = hasBoundBot ? (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 5, marginTop: 2 }}>
                      {visibleBoundBots.map((bot) => {
                        const subItems: string[] = [];
                        if (botBalanceAvailable && bot.balance_notify) {
                          subItems.push(t('notifications.bot_sub_balance', '账户余额通知'));
                        }
                        const hasBotDigest =
                          botDigestAvailable &&
                          Boolean(bot.digest_daily || bot.digest_weekly || bot.digest_monthly);
                        if (botDigestAvailable) {
                          if (bot.digest_daily) subItems.push(t('notifications.digest_daily', '每日汇总'));
                          if (bot.digest_weekly) subItems.push(t('notifications.digest_weekly', '每周汇总'));
                          if (bot.digest_monthly) subItems.push(t('notifications.digest_monthly', '每月汇总'));
                        }
                        const isPaused = !notifPrefs.bot_enabled || !bot.enabled;
                        const timeSuffix = hasBotDigest
                          ? t('notifications.bot_push_time_suffix', ' · 每天 {{time}}', {
                              time: normalizePushTime(bot.push_time),
                            })
                          : '';
                        const statusSuffix = isPaused
                          ? t('notifications.bot_paused_suffix', ' · 已暂停')
                          : subItems.length > 0
                            ? `${t('notifications.bot_subscribed_suffix', ' · 已订阅：{{items}}', {
                                items: subItems.join(' / '),
                              })}${timeSuffix}`
                            : t('notifications.bot_none_subscribed_suffix', ' · 未勾选订阅内容');

                        return (
                          <div
                            key={bot.platform}
                            style={{
                              display: 'inline-flex',
                              alignItems: 'center',
                              gap: 6,
                              flexWrap: 'wrap',
                              opacity: isPaused ? 0.65 : 1,
                            }}
                          >
                            <button
                              type="button"
                              disabled={inTeam}
                              onClick={() => {
                                if (!inTeam) openBotPanel(bot.platform);
                              }}
                              style={{
                                display: 'inline-flex',
                                alignItems: 'center',
                                gap: 4,
                                padding: '1px 6px',
                                borderRadius: 6,
                                fontSize: 11,
                                fontWeight: 500,
                                color: palette.textPrimary,
                                background: palette.pillBg,
                                border: `1px solid ${palette.pillBorder}`,
                                cursor: inTeam ? 'default' : 'pointer',
                              }}
                            >
                              <SmartSvgIcon
                                src={`/assets/icons/lobe/${bot.platform}.svg?v=3`}
                                alt={bot.platform}
                                style={{ width: 11, height: 11, objectFit: 'contain', flexShrink: 0 }}
                                onError={(e) => {
                                  (e.target as HTMLImageElement).style.display = 'none';
                                }}
                              />
                              <span>{BOT_PLATFORM_META[bot.platform]?.shortLabel || bot.platform}</span>
                            </button>
                            <span>{`${maskWebhookUrl(bot.webhook_url)}${statusSuffix}`}</span>
                          </div>
                        );
                      })}
                    </div>
                  ) : (
                    t(
                      'notifications.bot_unbound',
                      '未绑定机器人，点击右侧设置绑定（支持飞书 / Lark、企业微信、钉钉、Slack、Discord、Telegram）',
                    )
                  );

                  return (
                    <div>
                      {buildRow(
                        t('notifications.bot_title', 'Bot / Webhook（机器人通知）'),
                        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                          {!inTeam && (
                            <ActionPillButton
                              active={botPanelOpen}
                              disabled={botSaving}
                              icon={
                                botPanelOpen ? (
                                  <CloseOutlined style={{ fontSize: 12 }} />
                                ) : hasBoundBot ? (
                                  <EditOutlined style={{ fontSize: 12.5 }} />
                                ) : (
                                  <LinkOutlined style={{ fontSize: 12.5 }} />
                                )
                              }
                              label={
                                botPanelOpen
                                  ? t('common.cancel', '取消')
                                  : hasBoundBot
                                    ? t('common.edit', '编辑')
                                    : t('profile.bind', '绑定')
                              }
                              onClick={() => openBotPanel()}
                            />
                          )}
                          {hasBoundBot ? (
                            <AppSwitch
                              checked={
                                notifPrefs.bot_enabled &&
                                visibleBoundBots.some((b) => b.enabled) &&
                                !channelDisabled
                              }
                              onChange={(val) => handleBotToggle(val)}
                            />
                          ) : inTeam ? (
                            <span style={{ fontSize: 12, color: palette.textMuted }}>
                              {t('profile.not_bound', '未绑定')}
                            </span>
                          ) : null}
                        </div>,
                        botDescNode,
                      )}

                      {!inTeam && (
                        <InlineCollapsePanel
                          open={botPanelOpen}
                          mounted={Boolean(botAccordion.mounted.bot)}
                          isLight={isLight}
                          isMobile={isMobile}
                          isPageMode={false}
                          dividerColor={palette.rowDivider}
                          contentKey={`bot-${botAccordion.seq.bot ?? 0}`}
                          maxWidth={undefined}
                        >
                          <div className="usm-inline-form" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
                            <div>
                              <div style={{ fontSize: 12.5, fontWeight: 500, color: palette.textPrimary, marginBottom: 8 }}>
                                {t(
                                  'notifications.bot_platform_multi_label',
                                  '机器人平台（可同时绑定多个平台，点击切换独立配置 / 粘贴 URL 自动识别）',
                                )}
                              </div>
                              <div
                                style={{
                                  display: 'grid',
                                  gridTemplateColumns: isMobile
                                    ? 'repeat(3, minmax(0, 1fr))'
                                    : `repeat(${Math.max(1, Math.min(enabledBotPlatforms.length, 6))}, minmax(0, 1fr))`,
                                  gap: 8,
                                }}
                              >
                                {enabledBotPlatforms.map((k) => {
                                  const selected = draftPlatform === k;
                                  const meta = BOT_PLATFORM_META[k];
                                  const itemDraft = draftBots[k];
                                  const boundInDraft = Boolean(itemDraft?.webhook_url.trim());
                                  const enabledInDraft = itemDraft?.enabled !== false;
                                  return (
                                    <button
                                      key={k}
                                      type="button"
                                      onClick={() => {
                                        setDraftPlatform(k);
                                        setSecretVisible(false);
                                      }}
                                      style={{
                                        position: 'relative',
                                        display: 'flex',
                                        flexDirection: 'column',
                                        alignItems: 'center',
                                        justifyContent: 'center',
                                        gap: 6,
                                        padding: '10px 6px',
                                        borderRadius: USM_CONTROL_RADIUS,
                                        border: `1px solid ${selected ? (isLight ? '#18181b' : '#fafafa') : palette.pillBorder}`,
                                        background: selected ? palette.navActiveBg : palette.pillBg,
                                        color: selected ? palette.textPrimary : palette.textSecondary,
                                        fontWeight: selected ? 600 : 500,
                                        cursor: 'pointer',
                                        transition: 'all 0.15s ease',
                                      }}
                                    >
                                      {boundInDraft && (
                                        <span
                                          title={
                                            enabledInDraft
                                              ? t('notifications.bot_platform_bound_badge', '已绑定')
                                              : t('notifications.bot_platform_paused_badge', '已暂停')
                                          }
                                          style={{
                                            position: 'absolute',
                                            top: 6,
                                            right: 6,
                                            width: 6,
                                            height: 6,
                                            borderRadius: 999,
                                            background: enabledInDraft ? '#10b981' : palette.textMuted,
                                          }}
                                        />
                                      )}
                                      <SmartSvgIcon
                                        src={`/assets/icons/lobe/${k}.svg?v=3`}
                                        alt={meta.shortLabel}
                                        style={{ width: 22, height: 22, objectFit: 'contain', flexShrink: 0 }}
                                        onError={(e) => {
                                          (e.target as HTMLImageElement).style.display = 'none';
                                        }}
                                      />
                                      <span style={{ fontSize: 11.5, lineHeight: 1.2, whiteSpace: 'nowrap' }}>
                                        {meta.shortLabel}
                                      </span>
                                    </button>
                                  );
                                })}
                              </div>
                              <div style={{ fontSize: 12, color: palette.textMuted, marginTop: 6, lineHeight: 1.45 }}>
                                {BOT_PLATFORM_META[draftPlatform].hint}
                              </div>
                            </div>

                            <div>
                              <div
                                style={{
                                  display: 'flex',
                                  alignItems: 'center',
                                  justifyContent: 'space-between',
                                  gap: 8,
                                  marginBottom: 4,
                                }}
                              >
                                <span style={{ fontSize: 12.5, fontWeight: 500, color: palette.textSecondary }}>
                                  {draftPlatform === 'telegram'
                                    ? t('notifications.bot_tg_token_label', 'Telegram Bot Token 或 Webhook URL')
                                    : t('notifications.bot_webhook_label', 'Webhook URL')}
                                </span>
                                {(activeHasUrl || activeWasSaved) && (
                                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 12, color: palette.textSecondary }}>
                                    <span>{t('notifications.bot_enable_current_platform', '启用该平台')}</span>
                                    <AppSwitch
                                      size="small"
                                      checked={activeDraft.enabled !== false}
                                      onChange={(val) => updateActiveDraftBot({ enabled: val })}
                                    />
                                  </span>
                                )}
                              </div>
                              <Input
                                autoComplete="off"
                                autoCorrect="off"
                                autoCapitalize="off"
                                spellCheck={false}
                                aria-autocomplete="none"
                                data-lpignore="true"
                                data-1p-ignore="true"
                                data-bwignore="true"
                                data-form-type="other"
                                placeholder={BOT_PLATFORM_META[draftPlatform].placeholder}
                                value={activeDraft.webhook_url}
                                onChange={(e) => handleWebhookInputChange(e.target.value)}
                              />
                            </div>

                            {(draftPlatform === 'feishu' || draftPlatform === 'dingtalk') && (
                              <div>
                                <div style={{ fontSize: 12.5, fontWeight: 500, color: palette.textSecondary, marginBottom: 4 }}>
                                  {t('notifications.bot_secret_label', '签名校验密钥 Secret（可选）')}
                                </div>
                                <Input
                                  autoComplete="off"
                                  autoCorrect="off"
                                  autoCapitalize="off"
                                  spellCheck={false}
                                  aria-autocomplete="none"
                                  data-lpignore="true"
                                  data-1p-ignore="true"
                                  data-bwignore="true"
                                  data-form-type="other"
                                  placeholder={t(
                                    'notifications.bot_secret_placeholder',
                                    '若机器人在群设置中开启了加签安全设置，请在此填入密钥',
                                  )}
                                  value={activeDraft.secret}
                                  onChange={(e) => updateActiveDraftBot({ secret: e.target.value })}
                                  styles={{
                                    input:
                                      activeDraft.secret && !secretVisible
                                        ? ({ WebkitTextSecurity: 'disc' } as React.CSSProperties)
                                        : undefined,
                                  }}
                                  suffix={
                                    <span
                                      role="button"
                                      tabIndex={0}
                                      className="ant-input-password-icon"
                                      style={{ cursor: 'pointer', color: palette.textSecondary }}
                                      onMouseDown={(e) => e.preventDefault()}
                                      onMouseUp={(e) => e.preventDefault()}
                                      onClick={() => setSecretVisible((v) => !v)}
                                      onKeyDown={(e) => {
                                        if (e.key === 'Enter' || e.key === ' ') {
                                          e.preventDefault();
                                          setSecretVisible((v) => !v);
                                        }
                                      }}
                                    >
                                      {secretVisible ? <EyeOutlined /> : <EyeInvisibleOutlined />}
                                    </span>
                                  }
                                />
                              </div>
                            )}

                            {draftPlatform === 'telegram' && (
                              <div>
                                <div style={{ fontSize: 12.5, fontWeight: 500, color: palette.textSecondary, marginBottom: 4 }}>
                                  {t('notifications.bot_chat_id_label', 'Telegram Chat ID（必填）')}
                                </div>
                                <Input
                                  autoComplete="off"
                                  autoCorrect="off"
                                  autoCapitalize="off"
                                  spellCheck={false}
                                  aria-autocomplete="none"
                                  data-lpignore="true"
                                  data-1p-ignore="true"
                                  data-bwignore="true"
                                  data-form-type="other"
                                  placeholder={t(
                                    'notifications.bot_chat_id_placeholder',
                                    '个人或群组 Chat ID，例如 -100123456789',
                                  )}
                                  value={activeDraft.chat_id}
                                  onChange={(e) => updateActiveDraftBot({ chat_id: e.target.value })}
                                />
                              </div>
                            )}

                            {(botBalanceAvailable || botDigestAvailable) && (
                              <div>
                                <div style={{ fontSize: 12.5, fontWeight: 500, color: palette.textSecondary, marginBottom: 8 }}>
                                  {t('notifications.bot_subscribe_items_label', '订阅通知内容（可多选，默认全部订阅）')}
                                </div>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                                  {[
                                    botBalanceAvailable
                                      ? {
                                          key: 'balance',
                                          label: t('notifications.bot_sub_balance', '账户余额通知'),
                                          checked: activeDraft.balance_notify,
                                          toggle: () =>
                                            updateActiveDraftBot({ balance_notify: !activeDraft.balance_notify }),
                                        }
                                      : null,
                                    botDigestAvailable
                                      ? {
                                          key: 'daily',
                                          label: t('notifications.digest_daily', '每日汇总'),
                                          checked: activeDraft.digest_daily,
                                          toggle: () =>
                                            updateActiveDraftBot({ digest_daily: !activeDraft.digest_daily }),
                                        }
                                      : null,
                                    botDigestAvailable
                                      ? {
                                          key: 'weekly',
                                          label: t('notifications.digest_weekly', '每周汇总'),
                                          checked: activeDraft.digest_weekly,
                                          toggle: () =>
                                            updateActiveDraftBot({ digest_weekly: !activeDraft.digest_weekly }),
                                        }
                                      : null,
                                    botDigestAvailable
                                      ? {
                                          key: 'monthly',
                                          label: t('notifications.digest_monthly', '每月汇总'),
                                          checked: activeDraft.digest_monthly,
                                          toggle: () =>
                                            updateActiveDraftBot({ digest_monthly: !activeDraft.digest_monthly }),
                                        }
                                      : null,
                                  ]
                                    .filter((x): x is NonNullable<typeof x> => Boolean(x))
                                    .map((opt) => (
                                      <button
                                        key={opt.key}
                                        type="button"
                                        onClick={opt.toggle}
                                        style={{
                                          height: 28,
                                          padding: '0 12px',
                                          borderRadius: USM_CONTROL_RADIUS,
                                          fontSize: 12,
                                          fontWeight: opt.checked ? 600 : 500,
                                          cursor: 'pointer',
                                          border: `1px solid ${
                                            opt.checked
                                              ? isLight
                                                ? '#18181b'
                                                : '#fafafa'
                                              : palette.pillBorder
                                          }`,
                                          background: opt.checked
                                            ? isLight
                                              ? '#18181b'
                                              : '#fafafa'
                                            : 'transparent',
                                          color: opt.checked
                                            ? isLight
                                              ? '#fafafa'
                                              : '#18181b'
                                            : palette.textSecondary,
                                          transition: 'all 0.15s ease',
                                        }}
                                      >
                                        {opt.label}
                                      </button>
                                    ))}
                                </div>
                                <div style={{ fontSize: 12, color: palette.textMuted, marginTop: 6, lineHeight: 1.45 }}>
                                  {t(
                                    'notifications.bot_subscribe_items_hint',
                                    '勾选后将在余额低于阈值或每个统计周期（每日/每周/每月）结束时自动推送至群机器人',
                                  )}
                                </div>
                              </div>
                            )}

                            {botDigestAvailable && (
                              <div>
                                <div style={{ fontSize: 12.5, fontWeight: 500, color: palette.textSecondary, marginBottom: 6 }}>
                                  {t('notifications.bot_push_time_label', '定时发送时间（汇总账单推送时刻）')}
                                </div>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                                  <TimePicker
                                    format="HH:mm"
                                    allowClear={false}
                                    needConfirm={false}
                                    disabled={!activeHasDigest}
                                    value={pushTimeDayjs}
                                    onChange={(val) => {
                                      if (val) {
                                        updateActiveDraftBot({ push_time: val.format('HH:mm') });
                                      }
                                    }}
                                    style={{ width: 124 }}
                                  />
                                  <span style={{ fontSize: 12, color: palette.textMuted, lineHeight: 1.45 }}>
                                    {activeHasDigest
                                      ? t(
                                          'notifications.bot_push_time_hint',
                                          '默认每天早上 09:00；支持按每个机器人平台单独设置汇总推送时间（账户余额通知为实时触发）',
                                        )
                                      : t(
                                          'notifications.bot_push_time_disabled_hint',
                                          '勾选上方任一汇总周期（每日 / 每周 / 每月）后可自定义推送时间',
                                        )}
                                  </span>
                                </div>
                              </div>
                            )}

                            <div
                              style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                flexWrap: 'wrap',
                                gap: 8,
                                marginTop: 2,
                              }}
                            >
                              <Space size={8}>
                                <Button loading={botTesting} onClick={() => void handleTestBotInline()}>
                                  {t('notifications.bot_test_send', '发送测试消息')}
                                </Button>
                                {(activeHasUrl || activeWasSaved) && (
                                  <Button
                                    danger
                                    onClick={() => void handleUnbindCurrentPlatform()}
                                    disabled={botSaving}
                                  >
                                    {t('notifications.bot_unbind_current', '解绑该平台')}
                                  </Button>
                                )}
                              </Space>
                              <Space size={8}>
                                <Button onClick={() => !botSaving && botAccordion.activate(null)} disabled={botSaving}>
                                  {t('common.cancel', '取消')}
                                </Button>
                                <Button type="primary" loading={botSaving} onClick={() => void handleSaveBotConfig()}>
                                  {t('common.save', '保存')}
                                </Button>
                              </Space>
                            </div>
                          </div>
                        </InlineCollapsePanel>
                      )}
                    </div>
                  );
                })()
              : null,
          ])}

          {showThresholdRow &&
            buildGroupCard(t('user_settings_modal.group_balance_alert', '余额预警'), [
              buildRow(
                t('notifications.low_balance_threshold_title', '低余额预警阈值'),
                (() => {
                  const val = notifPrefs.low_balance_threshold ?? 0;
                  const active = val > 0;
                  const formatted = String(Math.round(Math.max(0, val) * 100) / 100);
                  if (editingThreshold) {
                    return (
                      <div
                        className={`usm-threshold-plaque is-editing${active ? ' is-active' : ''}`}
                      >
                        <span className="usm-threshold-chip" aria-hidden>
                          <BellRing size={13} strokeWidth={2.1} />
                        </span>
                        <span className="usm-threshold-op" aria-hidden>
                          &lt;
                        </span>
                        <InputNumber
                          variant="borderless"
                          controls={false}
                          autoFocus
                          min={0}
                          step={1}
                          precision={2}
                          value={thresholdDraft ?? val}
                          onChange={(v) => setThresholdDraft(typeof v === 'number' ? v : 0)}
                          onFocus={(e) => e.target.select()}
                          onBlur={commitThresholdEdit}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              commitThresholdEdit();
                            } else if (e.key === 'Escape') {
                              e.preventDefault();
                              setEditingThreshold(false);
                              setThresholdDraft(null);
                            }
                          }}
                          className="usm-threshold-input"
                        />
                      </div>
                    );
                  }
                  return (
                    <Tooltip
                      title={isMobile ? undefined : t('common.edit', '编辑')}
                      placement="top"
                    >
                      <button
                        type="button"
                        className={`usm-threshold-plaque${active ? ' is-active' : ''}`}
                        onClick={() => {
                          setThresholdDraft(val);
                          setEditingThreshold(true);
                        }}
                      >
                        <span className="usm-threshold-chip" aria-hidden>
                          <BellRing size={13} strokeWidth={2.1} />
                        </span>
                        <span className="usm-threshold-readout">
                          <span className="usm-threshold-op" aria-hidden>
                            &lt;
                          </span>
                          <span className="usm-threshold-num">{formatted}</span>
                        </span>
                        <span className="usm-threshold-divider" aria-hidden />
                        <span className="usm-threshold-edit" aria-hidden>
                          <Pencil size={11.5} strokeWidth={2} />
                        </span>
                      </button>
                    </Tooltip>
                  );
                })(),
                t('notifications.low_balance_threshold_desc', {
                  threshold: defaultThreshold,
                  defaultValue: `账户余额低于该数值时触发预警（默认 ${defaultThreshold}）`,
                }),
              ),
            ])}
        </div>
      </>
    ) : null;

  const advancedApiPane =
    activeTab === 'advanced_api' ? (
      <>
        {buildPaneHeader(
          t('user_settings_modal.tab_advanced_api', '高级接口'),
          t('user_settings_modal.advanced_api_desc', '创建与管理账户权限级开放接口密钥，支持脱敏查询、额度有效期配置与密钥生命周期管理。'),
        )}
        <AdvancedApiSection palette={palette} isMobile={isMobile} />
      </>
    ) : null;

  const accountPane =
    activeTab === 'account' ? (
      <>
        {buildPaneHeader(
          t('user_settings_modal.tab_account', '用户安全'),
          t('user_settings_modal.account_desc', '管理登录密码、两步验证（2FA）及第三方账号绑定。'),
        )}

        <div style={{ display: 'flex', flexDirection: 'column', gap: isMobile ? 18 : 22, marginTop: isMobile ? 14 : 24 }}>
          <AccountSecuritySection palette={palette} isMobile={isMobile} onCloseSettings={handleClose} />
        </div>
      </>
    ) : null;

  const aboutPane =
    activeTab === 'about'
      ? (() => {
          const imIconMap: Record<string, React.ReactNode> = {
            wechat: <WechatFilled />,
            wecom: <WechatWorkFilled />,
            qq: <QqOutlined />,
            dingtalk: <DingdingOutlined />,
            feishu: (
              <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor">
                <path d="M3.6 5.2c-.35-.24-.85.02-.85.45v9.9c0 1.35.8 2.58 2.04 3.1l6.1 2.55c.48.2 1.04.08 1.4-.3l8.36-8.75c.38-.4.3-1.05-.18-1.33L13.7 7.1 3.6 5.2zm6.75 6.35 6.95 1.85-4.95 5.15-5.35-2.24V9.35l3.35 2.2z" />
              </svg>
            ),
            telegram: (
              <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor">
                <path d="M20.66 3.72 2.94 10.55c-1.21.48-1.2 1.16-.22 1.46l4.55 1.42 10.53-6.64c.5-.3.96-.14.58.19l-8.53 7.7-.31 4.63c.46 0 .66-.21.92-.46l2.21-2.15 4.59 3.39c.85.47 1.46.23 1.67-.78l3.01-14.2c.31-1.24-.47-1.8-1.28-1.39z" />
              </svg>
            ),
            whatsapp: <WhatsAppOutlined />,
            discord: <DiscordFilled />,
            line: (
              <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor">
                <path d="M12 3c-5.52 0-10 3.58-10 8 0 3.95 3.56 7.25 8.37 7.89.33.07.77.22.88.51.1.26.07.67.03.93l-.14.85c-.04.25-.2.99.87.54 1.07-.45 5.77-3.4 7.87-5.82C21.33 14.32 22 12.27 22 11c0-4.42-4.48-8-10-8zm-4.1 10.5H5.7a.55.55 0 0 1-.55-.55V8.8a.55.55 0 0 1 1.1 0v3.6h1.65a.55.55 0 0 1 0 1.1zm1.95-.55a.55.55 0 0 1-1.1 0V8.8a.55.55 0 0 1 1.1 0v4.15zm4.6 0a.55.55 0 0 1-.99.33l-2.16-2.93v2.6a.55.55 0 0 1-1.1 0V8.8a.55.55 0 0 1 .99-.33l2.16 2.93V8.8a.55.55 0 0 1 1.1 0v4.15zm3.75-2.6a.55.55 0 0 1 0 1.1h-1.65v1h1.65a.55.55 0 0 1 0 1.1h-2.2a.55.55 0 0 1-.55-.55V8.8c0-.3.25-.55.55-.55h2.2a.55.55 0 0 1 0 1.1h-1.65v1h1.65z" />
              </svg>
            ),
            skype: <SkypeFilled />,
          };

          const imList = [
            { key: 'wechat', label: t('header.im_wechat', '微信'), bg: '#07C160', shadow: 'rgba(7, 193, 96, 0.45)', value: (site?.contact_wechat || '').trim() },
            { key: 'wecom', label: t('header.im_wecom', '企业微信'), bg: '#2B7BD6', shadow: 'rgba(43, 123, 214, 0.45)', value: (site?.contact_wecom || '').trim() },
            { key: 'qq', label: 'QQ', bg: '#12B7F5', shadow: 'rgba(18, 183, 245, 0.45)', value: (site?.contact_qq || '').trim() },
            { key: 'dingtalk', label: t('header.im_dingtalk', '钉钉'), bg: '#0089FF', shadow: 'rgba(0, 137, 255, 0.45)', value: (site?.contact_dingtalk || '').trim() },
            { key: 'feishu', label: t('header.im_feishu', '飞书'), bg: 'linear-gradient(135deg, #00D6B9 0%, #3370FF 100%)', shadow: 'rgba(51, 112, 255, 0.45)', value: (site?.contact_feishu || '').trim() },
            { key: 'telegram', label: 'Telegram', bg: '#26A5E4', shadow: 'rgba(38, 165, 228, 0.45)', value: (site?.contact_telegram || '').trim() },
            { key: 'whatsapp', label: 'WhatsApp', bg: '#25D366', shadow: 'rgba(37, 211, 102, 0.45)', value: (site?.contact_whatsapp || '').trim() },
            { key: 'discord', label: 'Discord', bg: '#5865F2', shadow: 'rgba(88, 101, 242, 0.45)', value: (site?.contact_discord || '').trim() },
            { key: 'line', label: 'Line', bg: '#06C755', shadow: 'rgba(6, 199, 85, 0.45)', value: (site?.contact_line || '').trim() },
            { key: 'skype', label: 'Skype', bg: '#00AFF0', shadow: 'rgba(0, 175, 240, 0.45)', value: (site?.contact_skype || '').trim() },
          ].filter((item) => item.value.length > 0);

          return (
            <div
              style={{
                minHeight: '100%',
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                textAlign: 'center',
              }}
            >
              {!isMobile && (
                <h3
                  style={{
                    margin: 0,
                    fontSize: 20,
                    fontWeight: 600,
                    color: palette.textPrimary,
                    letterSpacing: '-0.01em',
                  }}
                >
                  {t('menu.about_us', '关于我们')}
                </h3>
              )}

              <div
                style={{
                  width: '100%',
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  gap: isMobile ? 18 : 20,
                  marginTop: isMobile ? 0 : 22,
                }}
              >
                <div
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'center',
                    gap: 10,
                  }}
                >
                  <div style={{ display: 'inline-flex', alignItems: 'center', justifyContent: 'center', gap: 10 }}>
                    {siteLogo ? (
                      <img
                        src={siteLogo}
                        alt="logo"
                        style={{ width: 26, height: 26, objectFit: 'contain', borderRadius: 6, flexShrink: 0 }}
                      />
                    ) : (
                      <div className="flex items-center justify-center w-6.5 h-6.5 rounded-md bg-primary text-primary-foreground shrink-0">
                        <Terminal className="w-3.5 h-3.5" />
                      </div>
                    )}
                    <span style={{ fontSize: 15, fontWeight: 600, color: palette.textPrimary }}>{siteName}</span>
                  </div>

                  {systemVersion && (
                    <div
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        gap: 6,
                        fontSize: 13,
                        color: palette.textSecondary,
                      }}
                    >
                      <span>{t('common.system_version', '系统版本')}</span>
                      <span style={{ color: palette.textPrimary, fontWeight: 500 }}>{systemVersion}</span>
                    </div>
                  )}
                </div>

                {imList.length > 0 && (
                  <div style={{ width: '100%', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 14 }}>
                    <div style={{ fontSize: 12.5, fontWeight: 500, color: palette.textSecondary }}>
                      {t('user_settings_modal.about_contact', '联系我们')}
                    </div>
                    <div
                      style={{
                        display: 'flex',
                        flexWrap: 'wrap',
                        justifyContent: 'center',
                        gap: '20px 14px',
                        width: '100%',
                      }}
                    >
                      {imList.map((item) => {
                        const isLink = /^https?:\/\//i.test(item.value);
                        return (
                          <div
                            key={item.key}
                            className="usm-about-im-item"
                            style={{
                              '--im-brand-bg': item.bg,
                              '--im-brand-shadow': item.shadow,
                            } as React.CSSProperties}
                          >
                            <span className="usm-about-im-circle">{imIconMap[item.key]}</span>
                            <div style={{ fontSize: 12, color: palette.textSecondary, lineHeight: 1.3, marginTop: 8 }}>
                              {item.label}
                            </div>
                            {isLink ? (
                              <a
                                href={item.value}
                                target="_blank"
                                rel="noopener noreferrer"
                                title={item.value}
                                style={{
                                  fontSize: 12,
                                  fontWeight: 500,
                                  display: 'block',
                                  maxWidth: '100%',
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                  whiteSpace: 'nowrap',
                                  marginTop: 2,
                                }}
                              >
                                {item.value}
                              </a>
                            ) : (
                              <div
                                title={item.value}
                                style={{
                                  fontSize: 12,
                                  fontWeight: 500,
                                  color: palette.textPrimary,
                                  maxWidth: '100%',
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                  whiteSpace: 'nowrap',
                                  marginTop: 2,
                                  userSelect: 'text',
                                }}
                              >
                                {item.value}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {site?.copyright && (
                  <div
                    style={{
                      textAlign: 'center',
                      fontSize: 12,
                      color: palette.textMuted,
                      paddingTop: 4,
                    }}
                  >
                    {site.copyright}
                  </div>
                )}
              </div>
            </div>
          );
        })()
      : null;

  const teamSpaceBadge = inTeam ? (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 4,
        height: 20,
        padding: '0 7px',
        borderRadius: 6,
        background: palette.pillBg,
        border: `1px solid ${palette.pillBorder}`,
        color: palette.textSecondary,
        fontSize: 11,
        fontWeight: 500,
        lineHeight: 1,
        whiteSpace: 'nowrap',
        flexShrink: 0,
        userSelect: 'none',
      }}
    >
      <Users size={11} strokeWidth={2} aria-hidden="true" />
      <span>{t('menu.teams', '团队空间')}</span>
    </span>
  ) : null;

  return (
    <ConfigProvider
      button={{ autoInsertSpace: false }}
      select={{
        classNames: { popup: { root: 'usm-select-dropdown' } },
        menuItemSelectedIcon: <Check size={14} strokeWidth={2.1} />,
        suffixIcon: <ChevronDown size={14} style={{ color: palette.textSecondary }} />,
      }}
      theme={getSharedSettingsTheme(palette, isLight, isMobile, { zIndexPopupBase: 1200 })}
    >
    <Modal
      open={open}
      onCancel={handleClose}
      footer={null}
      closable={false}
      focusable={{ trap: false }}
      centered={!isMobile}
      mousePosition={isMobile ? null : undefined}
      width={isMobile ? '100vw' : 'min(960px, calc(100vw - 40px))'}
      zIndex={1100}
      destroyOnHidden
      rootClassName={isMobile ? 'usm-modal-root usm-modal-root-mobile' : 'usm-modal-root'}
      styles={{
        container: {
          padding: 0,
          background: 'transparent',
          boxShadow: 'none',
        },
        body: {
          padding: 0,
          background: 'transparent',
        },
      }}
    >
      <style>{`
        .usm-modal-root-mobile .ant-modal-wrap {
          display: flex !important;
          align-items: flex-end !important;
          justify-content: center !important;
          overflow: hidden !important;
        }
        .usm-modal-root-mobile .ant-modal {
          width: 100vw !important;
          max-width: 100vw !important;
          margin: 0 !important;
          padding: 0 !important;
          top: 0 !important;
        }
        .usm-shell {
          height: min(680px, 86vh);
          height: min(680px, 86dvh);
          min-height: min(540px, 86vh);
          border-radius: 16px;
        }
        .usm-shell.is-mobile {
          height: min(740px, 90vh);
          height: min(740px, 90dvh);
          max-height: calc(100vh - 12px);
          max-height: calc(100dvh - 12px);
          min-height: 0;
          border-radius: 20px 20px 0 0;
          border-left: none !important;
          border-right: none !important;
          border-bottom: none !important;
        }
        .usm-nav-item {
          width: 100%;
          height: 34px;
          padding: 0 12px;
          border-radius: 8px;
          border: 1px solid transparent;
          box-sizing: border-box;
          background: transparent;
          color: ${isLight ? '#52525b' : 'rgba(255, 255, 255, 0.65)'};
          font-size: 13.5px;
          font-weight: 400;
          text-align: left;
          display: flex;
          align-items: center;
          cursor: pointer;
          transition: background 0.15s ease, color 0.15s ease, border-color 0.15s ease;
          white-space: nowrap;
          overflow: hidden;
          text-overflow: ellipsis;
          -webkit-tap-highlight-color: transparent;
        }
        .usm-nav-item:not(.is-active):hover {
          background: ${palette.navHoverBg};
          color: ${isLight ? '#18181b' : '#ffffff'};
        }
        .usm-nav-item.is-active {
          background: ${palette.navActiveBg};
          border-color: ${isLight
            ? 'rgba(0, 0, 0, 0.07) rgba(0, 0, 0, 0.09) rgba(0, 0, 0, 0.11)'
            : 'rgba(255, 255, 255, 0.16) rgba(255, 255, 255, 0.1) rgba(255, 255, 255, 0.1)'};
          box-shadow: ${isLight
            ? 'inset 0 1px 0 rgba(255, 255, 255, 0.7), 0 1px 2px rgba(0, 0, 0, 0.04)'
            : 'inset 0 1px 0 rgba(255, 255, 255, 0.04), 0 1px 2px rgba(0, 0, 0, 0.24)'};
          color: ${isLight ? '#18181b' : '#ffffff'};
          font-weight: 500;
        }
        .usm-nav-item.is-active:hover {
          background: ${isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.08)'};
          border-color: ${isLight
            ? 'rgba(0, 0, 0, 0.09) rgba(0, 0, 0, 0.11) rgba(0, 0, 0, 0.13)'
            : 'rgba(255, 255, 255, 0.2) rgba(255, 255, 255, 0.12) rgba(255, 255, 255, 0.12)'};
          color: ${isLight ? '#18181b' : '#ffffff'};
        }
        .usm-mobile-tab-bar {
          display: flex;
          align-items: center;
          gap: 3px;
          padding: 3px;
          border-radius: 10px;
          background: ${palette.pillBg};
          border: 1px solid ${palette.pillBorder};
          overflow-x: auto;
          scrollbar-width: none;
        }
        .usm-mobile-tab-bar::-webkit-scrollbar {
          display: none;
        }
        .usm-mobile-tab-btn {
          flex: 1 0 auto;
          min-width: 0;
          height: 31px;
          padding: 0 8px;
          border-radius: 7px;
          border: none;
          background: transparent;
          color: ${palette.pillInactiveText};
          font-size: 13px;
          font-weight: 500;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          cursor: pointer;
          white-space: nowrap;
          overflow: hidden;
          text-overflow: ellipsis;
          transition: background 0.16s ease, color 0.16s ease, box-shadow 0.16s ease;
          -webkit-tap-highlight-color: transparent;
        }
        .usm-mobile-tab-btn.is-active {
          background: ${palette.pillActiveBg};
          color: ${palette.pillActiveText};
          font-weight: 600;
          box-shadow: ${palette.pillActiveShadow};
        }
        .usm-close-btn {
          width: 30px;
          height: 30px;
          border-radius: 8px;
          border: none;
          background: transparent;
          color: ${palette.textSecondary};
          display: inline-flex;
          align-items: center;
          justify-content: center;
          cursor: pointer;
          transition: background 0.15s ease, color 0.15s ease;
          -webkit-tap-highlight-color: transparent;
        }
        .usm-close-btn:hover {
          background: ${palette.navHoverBg};
          color: ${palette.textPrimary};
        }
        .usm-segmented-pill {
          display: inline-flex;
          align-items: center;
          height: 30px;
          box-sizing: border-box;
          padding: 2px;
          gap: 2px;
          border-radius: ${USM_CONTROL_RADIUS}px;
          background: ${palette.pillBg};
          border: 1px solid ${palette.pillBorder};
        }
        .usm-segmented-btn {
          height: 24px;
          padding: 0 12px;
          border-radius: ${USM_CONTROL_RADIUS - 2}px;
          border: none;
          background: transparent;
          color: ${palette.pillInactiveText};
          font-size: 12.5px;
          font-weight: 500;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          cursor: pointer;
          transition: all 0.16s ease;
          -webkit-tap-highlight-color: transparent;
        }
        .usm-segmented-btn.icon-only {
          width: 34px;
          padding: 0;
        }
        .usm-segmented-btn:hover:not(.is-active) {
          color: ${palette.textPrimary};
        }
        .usm-segmented-btn.is-active {
          background: ${palette.pillActiveBg};
          color: ${palette.pillActiveText};
          box-shadow: ${palette.pillActiveShadow};
        }
        .usm-compact-select.ant-select {
          height: 30px !important;
          border-radius: ${USM_CONTROL_RADIUS}px !important;
          padding-inline: 11px !important;
          transition: border-color 0.16s ease, background 0.16s ease;
        }
        .usm-compact-select.ant-select:hover:not(.ant-select-disabled) {
          background: ${palette.navHoverBg} !important;
        }
        .usm-compact-select.ant-select.ant-select-open {
          border-color: ${palette.pillHoverBorder} !important;
          background: ${palette.navActiveBg} !important;
        }
        .usm-compact-select.ant-select .ant-select-content {
          font-size: 12.5px !important;
          font-weight: 500;
          margin-inline-end: 6px !important;
        }
        .usm-threshold-plaque {
          position: relative;
          display: inline-flex;
          align-items: center;
          gap: 7px;
          height: 34px;
          padding: 0 10px 0 6px;
          border-radius: ${USM_CONTROL_RADIUS}px;
          border: 1px solid ${palette.pillBorder};
          background: ${palette.pillBg};
          color: ${palette.textSecondary};
          cursor: pointer;
          user-select: none;
          transition:
            border-color 0.18s ease,
            background 0.18s ease,
            box-shadow 0.2s ease,
            transform 0.14s ease;
          -webkit-tap-highlight-color: transparent;
        }
        .usm-threshold-plaque.is-active {
          border-color: ${isLight ? 'rgba(24, 24, 27, 0.2)' : 'rgba(255, 255, 255, 0.22)'};
          background: ${isLight
            ? 'linear-gradient(180deg, #ffffff 0%, #f4f4f5 100%)'
            : 'linear-gradient(180deg, rgba(255, 255, 255, 0.1) 0%, rgba(255, 255, 255, 0.04) 100%)'};
          box-shadow: ${isLight
            ? 'inset 0 1px 0 rgba(255, 255, 255, 0.95), 0 2px 6px rgba(0, 0, 0, 0.07)'
            : 'inset 0 1px 0 rgba(255, 255, 255, 0.14), 0 3px 10px rgba(0, 0, 0, 0.35)'};
        }
        .usm-threshold-plaque:hover:not(.is-editing) {
          border-color: ${isLight ? 'rgba(24, 24, 27, 0.35)' : 'rgba(255, 255, 255, 0.36)'};
          transform: translateY(-0.5px);
        }
        .usm-threshold-plaque:active:not(.is-editing) {
          transform: scale(0.97);
        }
        .usm-threshold-plaque.is-editing {
          cursor: text;
          padding-right: 8px;
          border-color: ${isLight ? '#18181b' : 'rgba(255, 255, 255, 0.48)'};
          box-shadow: ${isLight
            ? '0 0 0 2px rgba(24, 24, 27, 0.1)'
            : '0 0 0 2px rgba(255, 255, 255, 0.12)'};
        }
        .usm-threshold-chip {
          width: 22px;
          height: 22px;
          border-radius: ${USM_CONTROL_RADIUS - 2}px;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          flex-shrink: 0;
          background: ${isLight ? 'rgba(0, 0, 0, 0.05)' : 'rgba(255, 255, 255, 0.06)'};
          color: ${palette.textSecondary};
        }
        .usm-threshold-plaque.is-active .usm-threshold-chip {
          background: ${isLight ? '#18181b' : '#fafafa'};
          color: ${isLight ? '#fafafa' : '#09090b'};
        }
        .usm-threshold-readout {
          display: inline-flex;
          align-items: baseline;
          gap: 3px;
        }
        .usm-threshold-op {
          font-size: 12px;
          font-weight: 600;
          color: ${palette.textMuted};
        }
        .usm-threshold-plaque.is-active .usm-threshold-op {
          color: ${isLight ? 'rgba(24, 24, 27, 0.5)' : 'rgba(255, 255, 255, 0.55)'};
        }
        .usm-threshold-num {
          font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
          font-variant-numeric: tabular-nums;
          font-size: 15px;
          font-weight: 700;
          letter-spacing: -0.02em;
          line-height: 1;
          color: ${palette.textSecondary};
        }
        .usm-threshold-plaque.is-active .usm-threshold-num {
          color: ${isLight ? '#09090b' : '#ffffff'};
        }
        .usm-threshold-divider {
          width: 1px;
          height: 14px;
          background: ${palette.rowDivider};
          margin-left: 1px;
        }
        .usm-threshold-plaque.is-active .usm-threshold-divider {
          background: ${isLight ? 'rgba(24, 24, 27, 0.14)' : 'rgba(255, 255, 255, 0.16)'};
        }
        .usm-threshold-edit {
          display: inline-flex;
          align-items: center;
          color: ${palette.textMuted};
          opacity: 0.72;
          transition: opacity 0.15s ease, color 0.15s ease;
        }
        .usm-threshold-plaque.is-active .usm-threshold-edit {
          color: ${isLight ? '#18181b' : 'rgba(255, 255, 255, 0.75)'};
        }
        .usm-threshold-plaque:hover .usm-threshold-edit {
          opacity: 1;
        }
        .usm-threshold-input.ant-input-number {
          width: 78px !important;
          background: transparent !important;
          box-shadow: none !important;
        }
        .usm-threshold-input.ant-input-number .ant-input-number-input {
          padding: 0 2px !important;
          height: 28px !important;
          font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
          font-variant-numeric: tabular-nums;
          font-size: 15px !important;
          font-weight: 700;
          color: ${isLight ? '#09090b' : '#ffffff'} !important;
        }
        .usm-threshold-plaque:not(.is-active) .usm-threshold-input.ant-input-number .ant-input-number-input {
          color: ${palette.textPrimary} !important;
        }
        ${buildSharedInlineInteractionCss('.usm-shell', palette, isLight, '.usm-modal-root-mobile .usm-shell')}
        .usm-user-card {
          display: flex;
          align-items: center;
          gap: 10px;
          padding: 6px 8px;
          border-radius: 10px;
          border: none;
          background: transparent;
          width: 100%;
          text-align: left;
          transition: background 0.15s ease;
          -webkit-tap-highlight-color: transparent;
        }
        .usm-user-card.is-clickable {
          cursor: pointer;
        }
        .usm-user-card.is-clickable:hover {
          background: ${palette.navHoverBg};
        }
        .usm-scroll-body {
          overscroll-behavior: contain;
          -webkit-overflow-scrolling: touch;
        }
        .usm-modal-root-mobile .usm-close-btn {
          width: 34px;
          height: 34px;
        }
        .usm-modal-root-mobile .usm-segmented-pill {
          height: 32px;
        }
        .usm-modal-root-mobile .usm-segmented-btn.icon-only {
          width: 38px;
          height: 26px;
        }
        .usm-modal-root-mobile .usm-compact-select.ant-select {
          height: 32px !important;
        }
        .usm-modal-root-mobile .usm-compact-select.ant-select .ant-select-content {
          font-size: 13px !important;
        }
        .usm-modal-root-mobile .ant-select-input,
        .usm-modal-root-mobile .ant-select-selection-search-input,
        .usm-modal-root-mobile .ant-input-number-input {
          font-size: 16px !important;
        }
        .usm-about-im-item {
          display: flex;
          flex-direction: column;
          align-items: center;
          text-align: center;
          width: 104px;
          cursor: default;
        }
        .usm-about-im-circle {
          width: 44px;
          height: 44px;
          border-radius: 50%;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          font-size: 22px;
          background: ${isLight ? 'rgba(0, 0, 0, 0.05)' : 'rgba(255, 255, 255, 0.08)'};
          color: ${isLight ? 'rgba(0, 0, 0, 0.45)' : 'rgba(255, 255, 255, 0.55)'};
          transition: all 0.25s cubic-bezier(0.22, 1, 0.36, 1);
        }
        .usm-about-im-item:hover .usm-about-im-circle {
          background: var(--im-brand-bg);
          color: #ffffff;
          transform: translateY(-2px);
          box-shadow: 0 6px 16px -4px var(--im-brand-shadow);
        }
      `}</style>

      <div
        className={isMobile ? 'usm-shell is-mobile' : 'usm-shell'}
        style={{
          display: 'flex',
          flexDirection: isMobile ? 'column' : 'row',
          overflow: 'hidden',
          border: `1px solid ${palette.shellBorder}`,
          boxShadow: palette.shellShadow,
          background: palette.contentBg,
        }}
      >
        {isMobile ? (
          <div
            style={{
              background: palette.railBg,
              borderBottom: `1px solid ${palette.railBorder}`,
              padding: '8px 16px 12px',
              flexShrink: 0,
            }}
          >
            <div
              aria-hidden
              style={{
                width: 36,
                height: 4,
                borderRadius: 999,
                background: isLight ? 'rgba(0, 0, 0, 0.14)' : 'rgba(255, 255, 255, 0.18)',
                margin: '0 auto 8px',
              }}
            />
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                marginBottom: 10,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                <span style={{ fontSize: 16, fontWeight: 600, color: palette.textPrimary, whiteSpace: 'nowrap' }}>
                  {t('user_settings_modal.title', '设置')}
                </span>
                {teamSpaceBadge}
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                {isLoggedIn && user && (
                  <button
                    type="button"
                    className={`usm-user-card${!inTeam ? ' is-clickable' : ''}`}
                    style={{
                      width: 'auto',
                      maxWidth: 168,
                      padding: '4px 8px 4px 5px',
                      gap: 6,
                      borderRadius: 999,
                      background: palette.pillBg,
                      border: `1px solid ${palette.pillBorder}`,
                    }}
                    onClick={() => {
                      if (!inTeam) navigateAndClose('/profile');
                    }}
                  >
                    <Avatar
                      size={22}
                      src={user.avatar || undefined}
                      style={{
                        backgroundColor: avatarAccent.background,
                        color: avatarAccent.color,
                        fontSize: 11,
                        fontWeight: 600,
                        flexShrink: 0,
                      }}
                    >
                      {userInitial}
                    </Avatar>
                    <span
                      style={{
                        fontSize: 12,
                        fontWeight: 500,
                        color: palette.textPrimary,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {displayName}
                    </span>
                  </button>
                )}
                <button
                  type="button"
                  className="usm-close-btn"
                  onClick={handleClose}
                  aria-label={t('common.close', '关闭')}
                >
                  <X size={18} />
                </button>
              </div>
            </div>
            <div className="usm-mobile-tab-bar" role="tablist">
              {availableTabs.map((tab) => (
                <button
                  key={tab.key}
                  type="button"
                  role="tab"
                  aria-selected={activeTab === tab.key}
                  title={tab.label}
                  className={`usm-mobile-tab-btn${activeTab === tab.key ? ' is-active' : ''}`}
                  onClick={() => handleSelectTab(tab.key)}
                >
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{tab.label}</span>
                </button>
              ))}
            </div>
          </div>
        ) : (
          <div
            style={{
              width: 228,
              flexShrink: 0,
              background: palette.railBg,
              borderRight: `1px solid ${palette.railBorder}`,
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
            }}
          >
            <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0, flex: 1 }}>
              <div
                style={{
                  padding: '18px 20px 10px',
                  fontSize: 12,
                  fontWeight: 500,
                  color: palette.textMuted,
                  userSelect: 'none',
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                }}
              >
                <span>{t('user_settings_modal.title', '设置')}</span>
                {teamSpaceBadge}
              </div>
              <div
                style={{
                  padding: '0 10px',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 2,
                  overflowY: 'auto',
                }}
              >
                {availableTabs.map((tab) => (
                  <button
                    key={tab.key}
                    type="button"
                    title={tab.label}
                    className={`usm-nav-item${activeTab === tab.key ? ' is-active' : ''}`}
                    onClick={() => handleSelectTab(tab.key)}
                  >
                    <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{tab.label}</span>
                  </button>
                ))}
              </div>
            </div>

            {isLoggedIn && user && (
              <div style={{ padding: '8px 10px 12px' }}>
                <button
                  type="button"
                  className={`usm-user-card${!inTeam ? ' is-clickable' : ''}`}
                  onClick={() => {
                    if (!inTeam) navigateAndClose('/profile');
                  }}
                >
                  <Avatar
                    size={30}
                    src={user.avatar || undefined}
                    style={{
                      backgroundColor: avatarAccent.background,
                      color: avatarAccent.color,
                      fontSize: 13,
                      fontWeight: 600,
                      flexShrink: 0,
                    }}
                  >
                    {userInitial}
                  </Avatar>
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <div
                      style={{
                        fontSize: 12.5,
                        fontWeight: 500,
                        color: palette.textPrimary,
                        lineHeight: 1.35,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {displayName}
                    </div>
                    {userSubLine && (
                      <div
                        style={{
                          fontSize: 11.5,
                          color: palette.textMuted,
                          lineHeight: 1.35,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {userSubLine}
                      </div>
                    )}
                  </div>
                </button>
              </div>
            )}
          </div>
        )}

        <div
          style={{
            flex: 1,
            minWidth: 0,
            minHeight: 0,
            position: 'relative',
            display: 'flex',
            flexDirection: 'column',
            background: palette.contentBg,
          }}
        >
          {!isMobile && (
            <button
              type="button"
              className="usm-close-btn"
              style={{
                position: 'absolute',
                top: 6,
                right: 6,
                width: 28,
                height: 28,
                borderRadius: 10,
                zIndex: 5,
              }}
              onClick={handleClose}
              aria-label={t('common.close', '关闭')}
            >
              <X size={16} />
            </button>
          )}

          <div
            className="usm-scroll-body"
            style={{
              flex: 1,
              overflowY: 'auto',
              padding: isMobile
                ? '16px 16px calc(24px + env(safe-area-inset-bottom, 0px))'
                : '28px 38px 32px 36px',
            }}
          >
            {generalPane}
            {notificationsPane}
            {advancedApiPane}
            {accountPane}
            {aboutPane}
          </div>
        </div>
      </div>
    </Modal>
    </ConfigProvider>
  );
};

export default UserSettingsModal;
