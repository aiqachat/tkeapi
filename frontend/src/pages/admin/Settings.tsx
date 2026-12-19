/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useRef, useState } from 'react';
import { Card, Form, Input, Button, InputNumber, message, Typography, Space, Switch, Radio, Checkbox, Tabs, Select, Tag, Alert, Table, Spin, Upload, Modal, DatePicker, TimePicker, Divider, Descriptions, Row, Col, Popconfirm, theme } from 'antd';
import { CloudServerOutlined, ApiOutlined, DatabaseOutlined, UploadOutlined, PlusOutlined, DeleteOutlined, EyeOutlined, SettingOutlined, SafetyCertificateOutlined, UserOutlined, ClockCircleOutlined } from '@ant-design/icons';
import { Globe, KeyRound, ShieldAlert, Lock } from 'lucide-react';
import * as Icons from '@ant-design/icons';
import { SecurityIpModal, validateSiteIpLists } from './SecurityIpModal';
import { SecurityEmailModal } from './SecurityEmailModal';
import { RegionFlagSvg } from './CurrencySettingsTab';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { implementedLanguages } from '../../i18n';
import { useSearchParams, useNavigate } from 'react-router-dom';
import ReactQuill from 'react-quill-new';
import 'react-quill-new/dist/quill.snow.css';
import { adminRequest as request } from '../../utils/request';
import { broadcastAdminSessionRevoked, markAdminPathChangedNotice } from '../../utils/adminApiBase';
import { usePlainTokenAction } from '../../components/usePlainTokenAction';
import { buildSensitiveGuardHeaders } from '../../utils/tokenSecret';
import useSettingsStore, { merchantPayMenu, RESERVED_ADMIN_PATHS } from '../../store/settings';
import useAuthStore from '../../store/auth';
import useAdminSecurityModalStore from '../../store/adminSecurityModal';
import { canViewAdminPlugin } from '../../constants/adminMenuPermissions';
import { enterFreshSetup } from '../../utils/freshSetup';
import { toCalendarDateParam } from '../../utils/dateRangeParams';
import { DEFAULT_TOS_ZH, DEFAULT_TOS_EN, DEFAULT_PRIVACY_ZH, DEFAULT_PRIVACY_EN, DEFAULT_AGREEMENT_SETTINGS } from '../../constants/agreements';
import {
  SiteStorageListPanel,
  normalizeSiteStorageSettings,
  type SiteStorageSettingsData,
} from '../../components/Storage';
import {
  DndContext,
  PointerSensor,
  closestCenter,
  useSensor,
  useSensors,
  type DragEndEvent,
} from '@dnd-kit/core';
import {
  SortableContext,
  arrayMove,
  rectSortingStrategy,
  useSortable,
} from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import dayjs from 'dayjs';

const { Text } = Typography;

function liveUtcMs(anchor: { utcMs: number; localMs: number } | null, nowMs: number) {
  if (!anchor) return nowMs;
  return anchor.utcMs + (nowMs - anchor.localMs);
}

function clockParts(ms: number, timeZone: string) {
  const fmt = new Intl.DateTimeFormat('en-US', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
    timeZone,
    timeZoneName: 'shortOffset',
  });
  return Object.fromEntries(fmt.formatToParts(new Date(ms)).map((p) => [p.type, p.value]));
}

function formatClockBody(p: Record<string, string>) {
  const hour = p.hour === '24' ? '00' : p.hour;
  return `${p.year}-${p.month}-${p.day} ${hour}:${p.minute}:${p.second}`;
}

function formatUtcClock(anchor: { utcMs: number; localMs: number } | null, nowMs: number) {
  return formatClockBody(clockParts(liveUtcMs(anchor, nowMs), 'UTC'));
}

function formatTzClock(anchor: { utcMs: number; localMs: number } | null, nowMs: number, tz?: string) {
  const name = tz?.trim();
  if (!name) return '—';
  try {
    const p = clockParts(liveUtcMs(anchor, nowMs), name);
    let offset = p.timeZoneName || 'UTC';
    if (offset.startsWith('GMT')) offset = offset.replace('GMT', 'UTC');
    if (offset === 'UTC') offset = 'UTC+0';
    return `${formatClockBody(p)} (${offset})`;
  } catch {
    return '—';
  }
}

const LiveServerClock: React.FC<{
  anchor: { utcMs: number; localMs: number } | null;
  tz?: string;
  render?: (formatted: string) => React.ReactNode;
}> = ({ anchor, tz, render }) => {
  const [nowMs, setNowMs] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => {
      if (!document.hidden) setNowMs(Date.now());
    }, 1000);
    return () => window.clearInterval(id);
  }, []);
  const formatted = tz === undefined ? formatUtcClock(anchor, nowMs) : formatTzClock(anchor, nowMs, tz);
  return <>{render ? render(formatted) : formatted}</>;
};

const GoLink: React.FC<{ to: string; text: string }> = ({ to, text }) => {
  const navigate = useNavigate();
  return (
    <Button type="link" size="small" onClick={() => navigate(to)} style={{ padding: 0, height: 'auto' }}>
      {text}
    </Button>
  );
};

const ScheduledTimePicker: React.FC<{
  form: ReturnType<typeof Form.useForm>[0];
  hourField: string;
  minuteField: string;
}> = ({ form, hourField, minuteField }) => {
  const hour = Form.useWatch(['log_cleanup', hourField], form) ?? 0;
  const minute = Form.useWatch(['log_cleanup', minuteField], form) ?? 0;
  const timeVal = dayjs().hour(hour).minute(minute).second(0);

  return (
    <>
      <TimePicker
        format="HH:mm"
        allowClear={false}
        style={{ width: 140 }}
        value={timeVal}
        onChange={(t) => {
          if (t) {
            form.setFieldValue(['log_cleanup', hourField], t.hour());
            form.setFieldValue(['log_cleanup', minuteField], t.minute());
          }
        }}
      />
      <Form.Item name={['log_cleanup', hourField]} hidden noStyle />
      <Form.Item name={['log_cleanup', minuteField]} hidden noStyle />
    </>
  );
};

/** 低余额在途默认档（与后端对齐） */
const DEFAULT_INFLIGHT_TIERS = [
  { max_available: 20, max_inflight: 1 },
  { max_available: 50, max_inflight: 3 },
];

const getInflightCats = (t: TFunction): { key: 'video' | 'threed' | 'image' | 'chat' | 'other'; label: string; hint?: string }[] => [
  { key: 'video', label: t('settings.inflight_cat_video', '视频'), hint: t('settings.inflight_cat_video_hint', '含媒体工具') },
  { key: 'threed', label: t('settings.inflight_cat_threed', '3D') },
  { key: 'image', label: t('settings.inflight_cat_image', '图片') },
  { key: 'chat', label: t('settings.inflight_cat_chat', '聊天') },
  { key: 'other', label: t('settings.inflight_cat_other', '其它'), hint: t('settings.inflight_cat_other_hint', '音频 / 向量 / 排序等') },
];

const INFLIGHT_CAT_KEYS = ['video', 'threed', 'image', 'chat', 'other'] as const;

function normalizeInflightCat(raw: any) {
  const tiers =
    Array.isArray(raw?.tiers) && raw.tiers.length > 0
      ? raw.tiers.map((t: any) => ({
          max_available: t?.max_available ?? null,
          max_inflight: typeof t?.max_inflight === 'number' ? t.max_inflight : 1,
        }))
      : DEFAULT_INFLIGHT_TIERS.map((t) => ({ ...t }));
  return { enabled: raw?.enabled === true, tiers };
}

/** 后台已 prepared（含旧配置迁移），前端直接读 inflight_limits */
function loadInflightLimits(relay: any) {
  const lim = relay?.inflight_limits || {};
  return {
    video: normalizeInflightCat(lim.video),
    threed: normalizeInflightCat(lim.threed),
    image: normalizeInflightCat(lim.image),
    chat: normalizeInflightCat(lim.chat),
    other: normalizeInflightCat(lim.other),
  };
}

function dumpInflightLimits(values: any) {
  const out: Record<string, { enabled: boolean; tiers: { max_available: number | null; max_inflight: number }[] }> = {};
  for (const key of INFLIGHT_CAT_KEYS) {
    const cat = values?.inflight_limits?.[key] || {};
    out[key] = {
      enabled: cat.enabled === true,
      tiers: (cat.tiers || []).map((t: any) => ({
        max_available:
          t?.max_available === undefined || t?.max_available === null || t?.max_available === ''
            ? null
            : Number(t.max_available),
        max_inflight: Math.max(0, Number(t?.max_inflight) || 0),
      })),
    };
  }
  return out;
}

/** 后台轮询周期：与后端 RelaySettings 对齐（5–300，默认 30） */
const clampPollTickSecs = (v: unknown) => Math.min(300, Math.max(5, Number(v) || 30));

/** 后台异步任务最大轮询兜底退费时长（小时）：与后端 RelaySettings 对齐（4–72，默认 24） */
const clampPollTimeoutHours = (v: unknown) => Math.min(72, Math.max(4, Math.floor(Number(v)) || 24));

/** SSE 流式空闲超时：与后端 StreamIdleTimeouts 对齐（0=关闭，开启时 60–3600，默认 900） */
const clampStreamIdleSecs = (v: unknown) => {
  if (v === undefined || v === null || v === '') return 900;
  const n = Math.floor(Number(v));
  if (!Number.isFinite(n) || n < 0) return 900;
  if (n === 0) return 0;
  return Math.min(3600, Math.max(60, n));
};

const DB_RESET_CONFIRM_TEXT = '确认清空当前数据';
const DB_RESET_COUNTDOWN_SECS = 10;

type LanguageOption = { code: string; name: string; nativeName: string };

const getAllLanguages = (t: TFunction): LanguageOption[] => [
  { code: 'zh', name: '简体中文', nativeName: 'Simplified Chinese' },
  { code: 'zh-TW', name: '繁體中文', nativeName: 'Traditional Chinese' },
  { code: 'en', name: 'English', nativeName: t('settings.lang_en_native', '英语') },
  { code: 'ja', name: '日本語', nativeName: t('settings.lang_ja_native', '日语') },
  { code: 'ko', name: '한국어', nativeName: t('settings.lang_ko_native', '韩语') },
  { code: 'vi', name: 'Tiếng Việt', nativeName: t('settings.lang_vi_native', '越南语') },
  { code: 'th', name: 'ไทย', nativeName: t('settings.lang_th_native', '泰语') },
  { code: 'ms', name: 'Bahasa Melayu', nativeName: t('settings.lang_ms_native', '马来语') },
  { code: 'fr', name: 'Français', nativeName: t('settings.lang_fr_native', '法语') },
  { code: 'de', name: 'Deutsch', nativeName: t('settings.lang_de_native', '德语') },
  { code: 'es', name: 'Español', nativeName: t('settings.lang_es_native', '西班牙语') },
  { code: 'pt', name: 'Português', nativeName: t('settings.lang_pt_native', '葡萄牙语') },
  { code: 'ru', name: 'Русский', nativeName: t('settings.lang_ru_native', '俄语') },
  { code: 'ar', name: 'العربية', nativeName: t('settings.lang_ar_native', '阿拉伯语') },
];

const SortableLanguageTag: React.FC<{
  lang: LanguageOption;
  index: number;
  isDefault: boolean;
  onUncheck: () => void;
}> = ({ lang, index, isDefault, onUncheck }) => {
  const { t } = useTranslation();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: lang.code,
  });
  return (
    <span
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      title={t('settings.lang_drag_sort_title', '按住拖动调整排序，点击取消启用')}
      style={{
        display: 'inline-flex',
        transform: CSS.Transform.toString(transform),
        transition,
        opacity: isDragging ? 0.5 : 1,
        zIndex: isDragging ? 10 : undefined,
        touchAction: 'none',
      }}
    >
      <Tag.CheckableTag
        checked={true}
        onChange={() => onUncheck()}
        style={{
          margin: 0,
          padding: '2px 8px',
          fontSize: 12,
          cursor: isDragging ? 'grabbing' : 'grab',
          userSelect: 'none',
          border: '1px solid transparent',
          display: 'inline-flex',
          alignItems: 'center',
          gap: 4,
        }}
      >
        <Icons.HolderOutlined style={{ fontSize: 11, opacity: 0.75 }} />
        <span style={{ opacity: 0.75, fontSize: 11 }}>{index + 1}.</span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
          <RegionFlagSvg code={lang.code} />
          <span>{lang.name} {isDefault && `(${t('settings.default_tag', '默认')})`}</span>
        </span>
      </Tag.CheckableTag>
    </span>
  );
};

// 登录页风格选择器组件 (简洁单选切换)
const LoginStyleSelector: React.FC<{
  value?: 'split' | 'classic';
  onChange?: (val: 'split' | 'classic') => void;
}> = ({ value, onChange }) => {
  const { t } = useTranslation();
  return (
    <Radio.Group value={value || 'split'} onChange={(e) => onChange?.(e.target.value)} buttonStyle="solid">
      <Radio.Button value="split">{t('settings.login_style_split', '左右分栏风格')}</Radio.Button>
      <Radio.Button value="classic">{t('settings.login_style_classic', '经典居中风格')}</Radio.Button>
    </Radio.Group>
  );
};

const timezoneOptions = (() => {
  const timezones = Intl.supportedValuesOf ? Intl.supportedValuesOf('timeZone') : [
    'Asia/Shanghai', 'Asia/Tokyo', 'America/New_York', 'Europe/London'
  ];

  const grouped: Record<string, { value: string, label: string }[]> = {};

  timezones.forEach(tz => {
    const parts = tz.split('/');
    if (parts.length >= 2) {
      const group = parts[0];
      const city = parts.slice(1).join('/').replace(/_/g, ' ');

      const date = new Date();
      const str = date.toLocaleString('en-US', { timeZone: tz, timeZoneName: 'shortOffset' });
      const match = str.match(/(GMT|UTC)([+-]\d{1,2}(:\d{2})?)/);
      let offset = '';
      if (match) {
        offset = ` (UTC${match[2]})`;
      } else if (str.includes('GMT') || str.includes('UTC')) {
        offset = ' (UTC+0)';
      }

      if (!grouped[group]) grouped[group] = [];
      grouped[group].push({ value: tz, label: `${tz.replace(/_/g, ' ')}${offset}` });
    }
  });

  return Object.entries(grouped)
    .map(([group, options]) => ({
      label: group,
      options: options.sort((a, b) => a.label.localeCompare(b.label))
    }))
    .sort((a, b) => a.label.localeCompare(b.label));
})();

const Settings: React.FC = () => {
  const { t } = useTranslation();
  const { settings, updateStoreSettings } = useSettingsStore();
  const user = useAuthStore((s) => s.user);
  const currencyUnit = settings?.currency?.currency_unit || '元';
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const [searchParams] = useSearchParams();
  const navigate = useNavigate();
  const rawTab = searchParams.get('tab') || 'basic';
  const rawSubTab = searchParams.get('subtab') || searchParams.get('sub_tab');
  
  // 兼容直接使用 ?tab=storage 或 ?tab=database 路由
  const tab = rawTab === 'storage' || rawTab === 'cleanup' ? 'database' : rawTab;
  const initialDbSubTab = rawTab === 'storage' ? 'storage' : rawTab === 'cleanup' ? 'cleanup' : (rawSubTab || 'db');
  const initialBasicSubTab = rawSubTab || 'site';

  const [form] = Form.useForm();
  const { token: antdToken } = theme.useToken();
  const langDndSensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
  );
  const enableMultilingual = Form.useWatch('enable_multilingual', form);
  const siteMode: 'normal' | 'card_pool' = Form.useWatch('site_mode', form) === 'card_pool' ? 'card_pool' : 'normal';
  const siteMaintenance: boolean = Form.useWatch('site_maintenance', form) === true;
  const supportedLanguages: string[] = Form.useWatch('supported_languages', form) || ['zh', 'en'];
  const defaultLanguage: string = Form.useWatch('default_language', form) || 'zh';
  const logoUrl = Form.useWatch('logo', form);
  const faviconUrl = Form.useWatch('favicon', form);
  const operationTimezone = Form.useWatch('default_timezone', form);
  const adminDisplayTimezone = Form.useWatch('admin_display_timezone', form);
  const [uploadingImageSlot, setUploadingImageSlot] = useState<'logo' | 'favicon' | null>(null);

  const [loading, setLoading] = useState(false);
  const { runWithTotpRetry, totpModal } = usePlainTokenAction();
  const [utcAnchor, setUtcAnchor] = useState<{ utcMs: number; localMs: number } | null>(null);
  const [basicSubTab, setBasicSubTab] = useState(initialBasicSubTab);
  const [dbSubTab, setDbSubTab] = useState(initialDbSubTab);
  const [storageSettings, setStorageSettings] = useState<SiteStorageSettingsData>(() =>
    normalizeSiteStorageSettings(undefined),
  );
  const [previewingKey, setPreviewingKey] = useState<string | null>(null);

  // 当 URL searchParams 变化时同步子标签
  useEffect(() => {
    if (rawTab === 'storage') {
      setDbSubTab('storage');
    } else if (rawTab === 'cleanup') {
      setDbSubTab('cleanup');
    } else if (rawSubTab) {
      if (tab === 'database') setDbSubTab(rawSubTab);
      if (tab === 'basic') setBasicSubTab(rawSubTab);
    }
  }, [rawTab, rawSubTab, tab]);
  const [syncDates, setSyncDates] = useState<[dayjs.Dayjs | null, dayjs.Dayjs | null]>([null, null]);
  const [syncingStats, setSyncingStats] = useState(false);
  const [maintaining, setMaintaining] = useState(false);
  const [dbVerifying, setDbVerifying] = useState(false);
  const [resetOpen, setResetOpen] = useState(false);
  const [resetPhrase, setResetPhrase] = useState('');
  const [resetCountdown, setResetCountdown] = useState<number | null>(null);
  const [resetting, setResetting] = useState(false);
  const resetStartedRef = useRef(false);
  const [dbInfo, setDbInfo] = useState<any>(null);
  const [dbInfoLoading, setDbInfoLoading] = useState(false);
  const [dbInfoError, setDbInfoError] = useState<string | null>(null);

  const [securityIpModalConfig, setSecurityIpModalConfig] = useState<{
    open: boolean;
    type: 'blacklist' | 'whitelist';
    mode: 'view' | 'edit';
  }>({
    open: false,
    type: 'blacklist',
    mode: 'view',
  });

  const getIpListFromForm = (fieldName: 'ip_blacklist_text' | 'ip_whitelist_text'): string[] => {
    const raw = form.getFieldValue(fieldName) || '';
    return raw
      .split('\n')
      .map((s: string) => s.trim())
      .filter(Boolean);
  };

  const openSecurityIpModal = (type: 'blacklist' | 'whitelist', mode: 'view' | 'edit') => {
    setSecurityIpModalConfig({
      open: true,
      type,
      mode,
    });
  };

  const [securityEmailModalConfig, setSecurityEmailModalConfig] = useState<{
    open: boolean;
    mode: 'view' | 'edit';
  }>({
    open: false,
    mode: 'view',
  });

  const getEmailWhitelistFromForm = (): string[] => {
    const raw = form.getFieldValue(['registration', 'email_whitelist']);
    if (!Array.isArray(raw)) return [];
    return raw.map((s: unknown) => String(s ?? '').trim()).filter(Boolean);
  };

  const openSecurityEmailModal = (mode: 'view' | 'edit') => {
    setSecurityEmailModalConfig({
      open: true,
      mode,
    });
  };

  const handleManualSync = async () => {
    const [start, end] = syncDates;
    if (!start || !end) {
      message.warning(t('settings.sync_select_date_range', '请选择要同步的日期范围'));
      return;
    }
    
    setSyncingStats(true);
    try {
      const startStr = encodeURIComponent(toCalendarDateParam(start));
      const endStr = encodeURIComponent(toCalendarDateParam(end));
      const r = await (request.post(`/settings/usage-stats/sync?start_date=${startStr}&end_date=${endStr}`) as any);
      if (r.success) {
        message.success(r.message || t('settings.sync_started_success', '手动同步任务已在后台异步启动，请在后台查看日志'));
        setSyncDates([null, null]);
      } else {
        message.error(r.message || t('settings.sync_start_failed', '启动同步任务失败'));
      }
    } catch (e) {
      console.error(e);
    } finally {
      setSyncingStats(false);
    }
  };

  const handleTriggerMaintenance = async () => {
    try {
      setMaintaining(true);
      const res = await (request.post('/settings/cron/trigger-maintenance') as any);
      message.success(res?.message || t('settings.maintenance_triggered_success', '系统日常维护任务已在后台触发执行'));
    } catch (err: any) {
      message.error(err?.message || t('settings.maintenance_trigger_failed', '触发系统日常维护任务失败'));
    } finally {
      setMaintaining(false);
    }
  };

  const closeResetModal = () => {
    if (resetting) return;
    resetStartedRef.current = false;
    setResetOpen(false);
    setResetPhrase('');
    setResetCountdown(null);
  };

  const handleVerifyDatabase = async () => {
    setDbVerifying(true);
    try {
      const r = await (request.post('/settings/database/verify', {}) as any);
      r.success ? message.success(r.message) : message.error(r.message);
    } catch { /* 全局拦截器已统一处理 */ }
    finally { setDbVerifying(false); }
  };

  const fetchDbInfo = async () => {
    setDbInfoLoading(true);
    setDbInfoError(null);
    try {
      const r = await (request.get('/settings/database/info') as any);
      setDbInfo(r);
    } catch (e: any) {
      setDbInfo(null);
      setDbInfoError(e?.response?.data?.error?.message || t('settings.db_info_read_failed', '无法读取数据库状态'));
    } finally {
      setDbInfoLoading(false);
    }
  };

  const executeDatabaseReset = async () => {
    setResetting(true);
    try {
      const r = await (request.post(
        '/settings/database/initialize',
        { confirm: DB_RESET_CONFIRM_TEXT },
        { skipErrorHandler: true } as any,
      ) as any);
      if (r.success) {
        enterFreshSetup();
        return;
      }
      message.error(r.message || t('settings.db_reset_failed', '清空失败'));
      resetStartedRef.current = false;
      setResetCountdown(null);
    } catch (e: any) {
      const status = e?.response?.status;
      // 已发出清空：无响应或 5xx 时库可能已空，转入与全新安装相同的等待/初始化
      if (!status || status >= 500) {
        enterFreshSetup();
        return;
      }
      message.error(e?.response?.data?.error?.message || t('settings.db_reset_failed', '清空失败'));
      resetStartedRef.current = false;
      setResetCountdown(null);
    } finally {
      setResetting(false);
    }
  };

  const [userLevels, setUserLevels] = useState<any[]>([]);
  const [menuItems, setMenuItems] = useState<any[]>([]);
  const [loadingMenu, setLoadingMenu] = useState(true);

  const getTitle = () => {
    switch (tab) {
      case 'database': return t('menu.database_settings', '存储设置');
      default: return t('menu.basic_settings');
    }
  };

  useEffect(() => { fetchSettings(); }, [tab]);

  useEffect(() => {
    if (resetCountdown === null) return;
    if (resetCountdown === 0) {
      if (resetStartedRef.current) return;
      resetStartedRef.current = true;
      void executeDatabaseReset();
      return;
    }
    const timer = window.setTimeout(() => {
      setResetCountdown((n) => (n === null ? n : n - 1));
    }, 1000);
    return () => window.clearTimeout(timer);
  }, [resetCountdown]);

  useEffect(() => {
    if (tab === 'database' && dbSubTab === 'db') {
      void fetchDbInfo();
    }
  }, [tab, dbSubTab]);

  const fetchSettings = async () => {
    try {
      setLoadingMenu(true);
      const [response, levelsResponse, pluginsResponse] = await Promise.all([
        request.get('/settings/full') as any,
        request.get('/user_levels') as any,
        request.get('/plugins') as any
      ]);
      const { site, currency, login, registration, smtp, database: backendDatabase, agreement, storage, log_cleanup, menu_config, relay, server_time } = response;
      setStorageSettings(normalizeSiteStorageSettings(storage));
      updateStoreSettings(response);
      if (server_time) {
        const parsed = Date.parse(`${String(server_time).trim().replace(' ', 'T')}Z`);
        if (!Number.isNaN(parsed)) {
          setUtcAnchor({ utcMs: parsed, localMs: Date.now() });
        }
      }
      const defaultDatabase = { db_type: 'postgres', host: 'postgres', port: 5432, database: 'tokensapi', username: 'tokensapi', password: 'tokensapi', ssl_mode: false };
      const loadedDatabase = { ...defaultDatabase, ...backendDatabase };
      const defaultAgreement = { ...DEFAULT_AGREEMENT_SETTINGS };
      const loadedAgreement = {
        tos_mode: (agreement?.tos_mode === 'link' && !String(agreement?.tos_link || '').trim()) ? 'text' : (agreement?.tos_mode || defaultAgreement.tos_mode),
        tos_mode_en: (agreement?.tos_mode_en === 'link' && !String(agreement?.tos_link_en || agreement?.tos_link || '').trim()) ? 'text' : (agreement?.tos_mode_en || defaultAgreement.tos_mode_en),
        tos_content: (agreement?.tos_content !== undefined && agreement?.tos_content !== '') ? agreement.tos_content : defaultAgreement.tos_content,
        tos_content_en: (agreement?.tos_content_en !== undefined && agreement?.tos_content_en !== '') ? agreement.tos_content_en : defaultAgreement.tos_content_en,
        tos_link: agreement?.tos_link || '',
        tos_link_en: agreement?.tos_link_en || '',
        privacy_mode: (agreement?.privacy_mode === 'link' && !String(agreement?.privacy_link || '').trim()) ? 'text' : (agreement?.privacy_mode || defaultAgreement.privacy_mode),
        privacy_mode_en: (agreement?.privacy_mode_en === 'link' && !String(agreement?.privacy_link_en || agreement?.privacy_link || '').trim()) ? 'text' : (agreement?.privacy_mode_en || defaultAgreement.privacy_mode_en),
        privacy_content: (agreement?.privacy_content !== undefined && agreement?.privacy_content !== '') ? agreement.privacy_content : defaultAgreement.privacy_content,
        privacy_content_en: (agreement?.privacy_content_en !== undefined && agreement?.privacy_content_en !== '') ? agreement.privacy_content_en : defaultAgreement.privacy_content_en,
        tos_enabled: typeof agreement?.tos_enabled === 'boolean' ? agreement.tos_enabled : defaultAgreement.tos_enabled,
        privacy_enabled: typeof agreement?.privacy_enabled === 'boolean' ? agreement.privacy_enabled : defaultAgreement.privacy_enabled,
      };
      
      const allLevels = Array.isArray(levelsResponse) ? levelsResponse : (levelsResponse.data || levelsResponse.levels || []);
      setUserLevels(allLevels);

      const activePluginsList = pluginsResponse?.plugins || [];
      const isPluginActive = (pluginName: string) => {
        const p = activePluginsList.find((item: any) => item.name === pluginName);
        return p ? p.is_enabled === 1 : false;
      };

      const defaultMenuItems = [
        { key: '/dashboard', label_zh: '系统概览', label_en: 'Dashboard', icon: 'DashboardOutlined', enabled: true, sort_order: 1, allowed_levels: 'all' },
        { key: '/playground', label_zh: '创作中心', label_en: 'Playground', icon: 'ExperimentOutlined', enabled: true, sort_order: 2, allowed_levels: 'all' },
        { key: '/playground-2026', label_zh: '创作中心2026', label_en: 'Playground 2026', icon: 'ExperimentOutlined', enabled: true, sort_order: 2.5, allowed_levels: 'all' },
        { key: '/docs', label_zh: 'API教程', label_en: 'Relay API', icon: 'RocketOutlined', enabled: true, sort_order: 3, allowed_levels: 'all' },
        { key: '/apikeys', label_zh: '令牌管理', label_en: 'API Keys', icon: 'KeyOutlined', enabled: true, sort_order: 4, allowed_levels: 'all' },
        { key: '/logs', label_zh: '日志记录', label_en: 'Logs', icon: 'HistoryOutlined', enabled: true, sort_order: 5, allowed_levels: 'all' },
        { key: '/task-logs', label_zh: '任务列表', label_en: 'Task Logs', icon: 'ScheduleOutlined', enabled: true, sort_order: 6, allowed_levels: 'all' },
        { key: '/advanced-marketing', label_zh: '高级推广', label_en: 'Advanced Marketing', icon: 'TeamOutlined', enabled: true, sort_order: 10, allowed_levels: 'all' },
        { key: '/merchant-application', label_zh: '商户中心', label_en: 'Merchant Center', icon: 'ShopOutlined', enabled: true, sort_order: 10.5, allowed_levels: 'all' },
        { key: '/wallet', label_zh: '我的钱包', label_en: 'Wallet', icon: 'WalletOutlined', enabled: true, sort_order: 11, allowed_levels: 'all' },
        { key: '/ark-video-monitor', label_zh: '视频监控', label_en: 'Ark Video Monitor', icon: 'VideoCameraOutlined', enabled: true, sort_order: 11.5, allowed_levels: 'all' },
        { key: '/profile', label_zh: '个人中心', label_en: 'Profile', icon: 'UserOutlined', enabled: true, sort_order: 12, allowed_levels: 'all' },
        merchantPayMenu,
      ];

      let loadedItems = [];
      if (menu_config && menu_config.items && menu_config.items.length > 0) {
        loadedItems = menu_config.items.map((item: any) => {
          if (item.key === '/relay-api') {
            return { ...item, key: '/docs' };
          }
          return item;
        });
      } else {
        loadedItems = [...defaultMenuItems];
      }

      defaultMenuItems.forEach((defItem) => {
        if (!loadedItems.some((item: any) => item.key === defItem.key)) {
          loadedItems.push({
            ...defItem,
            sort_order: loadedItems.length + 1
          });
        }
      });

      const filteredItems = loadedItems.filter((item: any) => {
        if (item.key === '/moderation-query' || item.key === '/assets' || item.key === '/assets-intl') return false;
        if (item.key === '/playground') return isPluginActive('playground');
        if (item.key === '/playground-2026') return isPluginActive('playground_2026');
        if (item.key === '/advanced-marketing') return isPluginActive('team_marketing');
        if (item.key === '/ark-video-monitor') return isPluginActive('volcengine_ark_monitor');
        if (item.key === '/merchant-application') return isPluginActive('merchant_center');
        if (item.key === merchantPayMenu.key) return isPluginActive('merchant_pay');

        return true;
      });

      setMenuItems(filteredItems.sort((a: any, b: any) => (a.sort_order || 0) - (b.sort_order || 0)));

      form.setFieldsValue({
        ...site,
        site_mode: site?.site_mode === 'card_pool' ? 'card_pool' : 'normal',
        site_maintenance: site?.site_maintenance === true,
        copyright: (site?.copyright !== undefined && site?.copyright !== null && site?.copyright !== '') ? site.copyright : '© 2026 TkeAPI. All rights reserved.',
        default_timezone: site?.default_timezone || 'Asia/Shanghai',
        admin_display_timezone: site?.admin_display_timezone || site?.default_timezone || 'Asia/Shanghai',
        admin_path: site?.admin_path || '',
        ip_blacklist_enabled: site?.ip_blacklist_enabled === true,
        ip_blacklist_text: (site?.ip_blacklist || []).join('\n'),
        ip_whitelist_enabled: site?.ip_whitelist_enabled === true,
        ip_whitelist_text: (site?.ip_whitelist && site.ip_whitelist.length > 0)
          ? site.ip_whitelist.join('\n')
          : (site?.ip_whitelist_enabled ? '10.0.0.0/24\n192.168.1.0/24\n172.16.0.0/24\n127.0.0.0/24' : ''),
        login_style: site?.login_style || 'split',
        login_quote: site?.login_quote || '',
        show_timezone: site?.show_timezone !== false,
        login: {
          ...(login || {}),
          enable_mobile_password_recovery: login?.enable_mobile_password_recovery === true,
          enable_email_password_recovery: login?.enable_email_password_recovery === true,
          enable_totp_password_recovery: login?.enable_totp_password_recovery === true,
          enable_totp: login?.enable_totp === true,
          enable_totp_banner: login?.enable_totp_banner === true,
          totp_policy: login?.totp_policy || (login?.enable_totp_banner ? 'recommend' : 'silent'),
          totp_enforced_actions: Array.isArray(login?.totp_enforced_actions) && login.totp_enforced_actions.length > 0
            ? login.totp_enforced_actions
            : ['login', 'change_password', 'manage_tokens', 'manage_totp'],
          enforce_admin_totp: login?.enforce_admin_totp === true,
          totp_sudo_minutes: login?.totp_sudo_minutes ?? 15,
        },
        registration: {
          ...(registration || {}),
          ip_rate_limit_enabled: registration?.ip_rate_limit_enabled !== false,
          ip_daily_limit: registration?.ip_daily_limit ?? 3,
          ip_window_days: registration?.ip_window_days ?? 30,
          ip_window_limit: registration?.ip_window_limit ?? 10,
          email_whitelist: Array.isArray(registration?.email_whitelist)
            ? registration.email_whitelist.map((s: string) => String(s).trim()).filter(Boolean)
            : [],
          require_bind_mobile: registration?.require_bind_mobile === true,
          require_bind_email: registration?.require_bind_email === true,
          bind_enforcement: registration?.bind_enforcement === 'prompt_only'
            ? 'prompt_all'
            : (registration?.bind_enforcement || 'all'),
          enable_user_kyc: registration?.enable_user_kyc === true,
          allow_international_mobile: registration?.allow_international_mobile === true,
          max_accounts_per_email: registration?.max_accounts_per_email || 5,
          max_accounts_per_mobile: registration?.max_accounts_per_mobile || 5,
          max_accounts_per_wechat: registration?.max_accounts_per_wechat || 5,
        },
        smtp,
        database: loadedDatabase,
        log_cleanup: {
          log_retention_days: log_cleanup?.log_retention_days ?? 30,
          log_row_retention_days: log_cleanup?.log_row_retention_days ?? 60,
          error_log_retention_days: log_cleanup?.error_log_retention_days ?? 0,
          daily_stats_hour: log_cleanup?.daily_stats_hour ?? 1,
          daily_stats_minute: log_cleanup?.daily_stats_minute ?? 0,
          clean_hour: log_cleanup?.clean_hour ?? 2,
          clean_minute: log_cleanup?.clean_minute ?? 30,
          archive_hour: log_cleanup?.archive_hour ?? 3,
          archive_minute: log_cleanup?.archive_minute ?? 30,
          error_clean_hour: log_cleanup?.error_clean_hour ?? 4,
          error_clean_minute: log_cleanup?.error_clean_minute ?? 0,
          storage_clean_hour: log_cleanup?.storage_clean_hour ?? 4,
          storage_clean_minute: log_cleanup?.storage_clean_minute ?? 30,
          maintenance_hour: log_cleanup?.maintenance_hour ?? 3,
          maintenance_minute: log_cleanup?.maintenance_minute ?? 0,
        },
        agreement: loadedAgreement,
        relay: {
          manual_poll_upstream: relay?.manual_poll_upstream !== false,
          poll_tick_secs: clampPollTickSecs(relay?.poll_tick_secs),
          poll_timeout_hours: clampPollTimeoutHours(relay?.poll_timeout_hours),
          enable_debug_log: relay?.enable_debug_log === true,
          stream_idle: {
            chat_secs: clampStreamIdleSecs(relay?.stream_idle?.chat_secs),
            image_secs: clampStreamIdleSecs(relay?.stream_idle?.image_secs),
          },
          inflight_limits: loadInflightLimits(relay),
        },
      });
    } catch (error) {
      console.error('Failed to fetch settings:', error);
      // 全局拦截器已统一弹出错误提示
    } finally {
      setLoadingMenu(false);
    }
  };


  const handleSave = async (): Promise<boolean> => {
    try {
      const values = form.getFieldsValue(true);
      let payload: any = {};

      if (tab === 'basic') {
        const nonemptyLines = (text: string) => text.split('\n').map((s) => s.trim()).filter(Boolean);
        if (values.ip_whitelist_enabled === true && nonemptyLines(values.ip_whitelist_text || '').length === 0) {
          values.ip_whitelist_text = '10.0.0.0/24\n192.168.1.0/24\n172.16.0.0/24\n127.0.0.0/24';
          form.setFieldsValue({ ip_whitelist_text: values.ip_whitelist_text });
        }
        const ipListConflictErr = validateSiteIpLists(
          nonemptyLines(values.ip_blacklist_text || ''),
          nonemptyLines(values.ip_whitelist_text || '')
        );
        if (ipListConflictErr) {
          message.error(ipListConflictErr);
          return false;
        }
        const emailDomains = values.registration?.email_whitelist;
        const normalizedEmailDomains = Array.isArray(emailDomains)
          ? emailDomains.map((d: string) => String(d).trim()).filter(Boolean)
          : [];
        if (values.registration?.email_whitelist_enabled === true && normalizedEmailDomains.length === 0) {
          message.error(t('settings.email_whitelist_empty_error', '已开启邮箱白名单，请至少填写一个允许的邮箱域名'));
          return false;
        }
        const normalizedIpDailyLimit = Math.min(10000, Math.max(1, Math.floor(Number(values.registration?.ip_daily_limit) || 3)));
        const normalizedIpWindowDays = Math.min(3650, Math.max(1, Math.floor(Number(values.registration?.ip_window_days) || 30)));
        const normalizedIpWindowLimit = Math.min(100000, Math.max(1, Math.floor(Number(values.registration?.ip_window_limit) || 10)));
        if (
          values.registration?.ip_rate_limit_enabled === true &&
          normalizedIpWindowLimit < normalizedIpDailyLimit
        ) {
          message.error(
            t('settings.ip_rate_limit_conflict_error', 'IP 注册限制参数冲突：{{days}} 天内最多注册个数（{{windowLimit}}）不能小于每日最多注册个数（{{dailyLimit}}）', {
              days: normalizedIpWindowDays,
              windowLimit: normalizedIpWindowLimit,
              dailyLimit: normalizedIpDailyLimit,
            })
          );
          return false;
        }
        payload.site = {
          ...settings?.site,
          site_mode: values.site_mode === 'card_pool' ? 'card_pool' : 'normal',
          site_maintenance: values.site_maintenance === true,
          name: values.name || '', logo: values.logo || '', title: values.title || '',
          intro: values.intro || '',
          keywords: values.keywords || '', description: values.description || '',
          favicon: values.favicon || '',
          logo_title_url: (values.logo_title_url || '').trim(),
          login_title: values.login_title || '',
          login_title_url: (values.login_title_url || '').trim(),
          login_subtitle: values.login_subtitle || '',
          login_style: values.login_style || 'split',
          login_quote: values.login_quote || '',
          enable_multilingual: values.enable_multilingual !== false,
          supported_languages: values.enable_multilingual === false
            ? [values.default_language || 'zh']
            : (values.supported_languages || ['zh', 'en']),
          default_language: values.default_language || 'zh',
          enable_theme_toggle: values.enable_theme_toggle !== false,
          default_theme: values.default_theme || 'dark',
          default_timezone: values.default_timezone || settings?.site?.default_timezone || 'Asia/Shanghai',
          admin_display_timezone: values.admin_display_timezone || values.default_timezone || settings?.site?.default_timezone || 'Asia/Shanghai',
          show_timezone: values.show_timezone !== false,
          icp_number: (values.icp_number || '').trim(),
          company_name: (values.company_name || '').trim(),
          contact_email: (values.contact_email || '').trim(),
          contact_phone: (values.contact_phone || '').trim(),
          contact_wechat: (values.contact_wechat || '').trim(),
          contact_wecom: (values.contact_wecom || '').trim(),
          contact_qq: (values.contact_qq || '').trim(),
          contact_dingtalk: (values.contact_dingtalk || '').trim(),
          contact_feishu: (values.contact_feishu || '').trim(),
          contact_telegram: (values.contact_telegram || '').trim(),
          contact_whatsapp: (values.contact_whatsapp || '').trim(),
          contact_discord: (values.contact_discord || '').trim(),
          contact_line: (values.contact_line || '').trim(),
          contact_skype: (values.contact_skype || '').trim(),
          analytics_js: values.analytics_js || '',
          copyright: values.copyright || '',
          admin_path: values.admin_path,
          ip_blacklist_enabled: values.ip_blacklist_enabled === true,
          ip_blacklist: (values.ip_blacklist_text || '')
            .split('\n')
            .map((s: string) => s.trim())
            .filter(Boolean),
          ip_whitelist_enabled: values.ip_whitelist_enabled === true,
          ip_whitelist: (values.ip_whitelist_text || '')
            .split('\n')
            .map((s: string) => s.trim())
            .filter(Boolean),
        };
        const enableTotp = values.login?.enable_totp === true;
        const enableMobileRecovery = values.login?.enable_mobile_password_recovery === true;
        const enableEmailRecovery = values.login?.enable_email_password_recovery === true;
        const enableTotpRecovery = values.login?.enable_totp_password_recovery === true;
        payload.login = {
          ...settings?.login,
          ...values.login,
          enable_mobile_password_recovery: enableMobileRecovery,
          enable_email_password_recovery: enableEmailRecovery,
          enable_totp_password_recovery: enableTotpRecovery,
          enable_totp: enableTotp,
          enable_totp_banner: enableTotp && values.login?.totp_policy === 'recommend',
          totp_policy: values.login?.totp_policy || 'silent',
          totp_enforced_actions: Array.isArray(values.login?.totp_enforced_actions)
            ? values.login.totp_enforced_actions
            : ['login', 'change_password', 'manage_tokens', 'manage_totp'],
          enforce_admin_totp: values.login?.enforce_admin_totp === true,
          totp_sudo_minutes: Math.min(
            1440,
            Math.max(0, Math.round(Number(values.login?.totp_sudo_minutes ?? 15))),
          ),
        };
        payload.registration = {
          ...settings?.registration,
          ...values.registration,
          enable_password_recovery:
            enableMobileRecovery || enableEmailRecovery || (enableTotp && enableTotpRecovery),
          ip_daily_limit: normalizedIpDailyLimit,
          ip_window_days: normalizedIpWindowDays,
          ip_window_limit: normalizedIpWindowLimit,
          email_whitelist: normalizedEmailDomains,
          require_bind_mobile: values.registration?.require_bind_mobile === true,
          require_bind_email: values.registration?.require_bind_email === true,
          bind_enforcement: (['all', 'any', 'prompt_all', 'prompt_any'].includes(values.registration?.bind_enforcement)
            ? values.registration.bind_enforcement
            : values.registration?.bind_enforcement === 'prompt_only'
              ? 'prompt_all'
              : 'all'),
          enable_user_kyc: values.registration?.enable_user_kyc === true,
          allow_international_mobile: values.registration?.allow_international_mobile === true,
          max_accounts_per_email: Math.min(99, Math.max(1, Number(values.registration?.max_accounts_per_email) || 5)),
          max_accounts_per_mobile: Math.min(99, Math.max(1, Number(values.registration?.max_accounts_per_mobile) || 5)),
          max_accounts_per_wechat: Math.min(99, Math.max(1, Number(values.registration?.max_accounts_per_wechat) || 5)),
        };
        payload.agreement = {
          ...DEFAULT_AGREEMENT_SETTINGS,
          ...settings?.agreement,
          ...values.agreement,
        };
        payload.menu_config = {
          ...settings?.menu_config,
          items: [
            ...menuItems.map((item, idx) => ({
              ...item,
              sort_order: idx + 1
            })),
            ...(settings?.menu_config?.items || []).filter(item =>
              (item.key === '/merchant-application' || item.key === merchantPayMenu.key)
              && !menuItems.some(visible => visible.key === item.key)),
          ]
        };
        payload.relay = {
          manual_poll_upstream: values.relay?.manual_poll_upstream !== false,
          poll_tick_secs: clampPollTickSecs(values.relay?.poll_tick_secs),
          poll_timeout_hours: clampPollTimeoutHours(values.relay?.poll_timeout_hours),
          enable_debug_log: values.relay?.enable_debug_log === true,
          stream_idle: {
            chat_secs: clampStreamIdleSecs(values.relay?.stream_idle?.chat_secs),
            image_secs: clampStreamIdleSecs(values.relay?.stream_idle?.image_secs),
          },
          inflight_limits: dumpInflightLimits(values.relay),
        };
      } else if (tab === 'database') {
        if (dbSubTab === 'db' || dbSubTab === 'storage') {
          return false;
        }
        if (dbSubTab === 'cleanup') {
          const { log_row_retention_days: _r, archive_hour: _ah, archive_minute: _am, ...restCleanup } = {
            ...settings?.log_cleanup,
            ...values.log_cleanup,
          };
          payload.log_cleanup = restCleanup;
        }
      }

      const oldAdminPath = (settings?.site?.admin_path || '').trim().replace(/^\/+|\/+$/g, '');
      const switchingToCardPool =
        tab === 'basic' &&
        settings?.site?.site_mode !== 'card_pool' &&
        payload.site?.site_mode === 'card_pool';
      if (switchingToCardPool) {
        const confirmed = await new Promise<boolean>((resolve) => {
          Modal.confirm({
            title: t('settings.card_pool_confirm_title', '确认切换为「卡池模式」？'),
            content: t(
              'settings.card_pool_confirm_desc',
              '开启卡池模式后，用户端全部页面与登录入口将立即关闭并返回标准 404，当前所有普通用户的登录会话将立刻失效；仅保留管理后台（含后台代入用户创建/查看令牌）与存量 API 令牌中继调用。',
            ),
            okText: t('settings.card_pool_confirm_ok', '确认切换'),
            okButtonProps: { danger: true },
            cancelText: t('common.cancel', '取消'),
            centered: true,
            onOk: () => resolve(true),
            onCancel: () => resolve(false),
          });
        });
        if (!confirmed) {
          return false;
        }
      }
      setLoading(true);
      return await runWithTotpRetry(async (_totpCode, cred) => {
        const updatedSettings = await (request.post(
          '/settings',
          payload,
          {
            headers: buildSensitiveGuardHeaders(cred),
            skipErrorHandler: true,
          } as Record<string, unknown>,
        ) as any);
        const newAdminPath = (updatedSettings.site?.admin_path || '').trim().replace(/^\/+|\/+$/g, '');
        if (tab === 'basic' && newAdminPath && oldAdminPath !== newAdminPath) {
          // 后台安全地址已变更：后端已同步吊销全部历史管理员会话与旧随机前缀；
          // 立即广播踢出同浏览器其他后台标签页、清空本地所有登录态与安全路径缓存，并整页替换至新入口登录页
          broadcastAdminSessionRevoked();
          useAuthStore.getState().logout();
          markAdminPathChangedNotice(newAdminPath);
          window.location.replace(`/${newAdminPath}`);
          return;
        }
        message.success(t('settings.save_success'));
        updateStoreSettings(updatedSettings);
        if (payload.site?.title) document.title = payload.site.title;
      });
    } catch (error) {
      console.error('Failed to update settings:', error);
      return false;
    } finally {
      setLoading(false);
    }
  };

  const handleUploadSiteImage = async (slot: 'logo' | 'favicon', file: File) => {
    const isIco = slot === 'favicon' && file.name.toLowerCase().endsWith('.ico');
    if (!file.type.startsWith('image/') && !isIco) {
      message.error(t('settings.upload_image_only', '只支持上传图片格式的文件！'));
      return Upload.LIST_IGNORE;
    }
    if (file.size > 5 * 1024 * 1024) {
      message.error(t('settings.upload_image_max_5mb', '图片大小不能超过 5MB！'));
      return Upload.LIST_IGNORE;
    }
    try {
      setUploadingImageSlot(slot);
      const formData = new FormData();
      formData.append('file', file);
      formData.append('slot', slot);

      const res = await (request.post('/settings/upload', formData, {
        headers: {
          'Content-Type': 'multipart/form-data',
        },
      }) as Promise<any>);

      if (res?.file_url) {
        form.setFieldsValue({ [slot]: res.file_url });
        message.success(
          slot === 'logo'
            ? t('settings.logo_upload_success', 'Logo 上传成功！')
            : t('settings.favicon_upload_success', '站点图标上传成功！'),
        );
      } else {
        message.error(t('settings.upload_no_url', '上传成功，但未返回有效的图片链接'));
      }
    } catch (err: any) {
      console.error(err);
      const errMsg = err.response?.data?.error?.message || err.message || t('settings.image_upload_failed', '图片上传失败');
      message.error(errMsg);
    } finally {
      setUploadingImageSlot(null);
    }
    return Upload.LIST_IGNORE;
  };

  const siteSettingsContent = (
    <div style={{ maxWidth: 680 }}>
      <Form.Item name="site_mode" noStyle />
      <Form.Item name="site_maintenance" noStyle />
      <div className="mb-4 rounded-lg border border-[#e4e4e7] dark:border-[#26262a] bg-[#fafafa] dark:bg-[#1c1c1f] px-3.5 py-2.5">
        {/* 第一行：站点运行模式（独立分开按钮，选中态白色高亮） */}
        <div className="flex flex-wrap items-center gap-3">
          <span className="w-24 shrink-0 text-[13px] font-medium text-[#18181b] dark:text-[#fafafa]">
            {t('settings.site_mode_section_title', '站点运行模式')}
          </span>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => form.setFieldValue('site_mode', 'normal')}
              className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1 text-xs font-medium transition-all cursor-pointer ${
                siteMode === 'normal'
                  ? 'border-[#18181b] bg-[#18181b] text-[#fafafa] dark:border-[#fafafa] dark:bg-[#fafafa] dark:text-[#09090b] shadow-xs'
                  : 'border-[#e4e4e7] bg-white text-[#52525b] hover:bg-black/[0.04] hover:text-[#18181b] dark:border-[#2c2c30] dark:bg-[#141414] dark:text-white/65 dark:hover:bg-white/[0.06] dark:hover:text-white'
              }`}
            >
              <Globe className="h-3.5 w-3.5" />
              {t('settings.site_mode_normal', '常规运营模式')}
            </button>
            <button
              type="button"
              onClick={() => form.setFieldValue('site_mode', 'card_pool')}
              className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1 text-xs font-medium transition-all cursor-pointer ${
                siteMode === 'card_pool'
                  ? 'border-[#18181b] bg-[#18181b] text-[#fafafa] dark:border-[#fafafa] dark:bg-[#fafafa] dark:text-[#09090b] shadow-xs'
                  : 'border-[#e4e4e7] bg-white text-[#52525b] hover:bg-black/[0.04] hover:text-[#18181b] dark:border-[#2c2c30] dark:bg-[#141414] dark:text-white/65 dark:hover:bg-white/[0.06] dark:hover:text-white'
              }`}
            >
              <KeyRound className="h-3.5 w-3.5" />
              {t('settings.site_mode_card_pool', '卡池模式')}
            </button>
          </div>
        </div>

        {/* 第二行：联动状态 / 精简提示 */}
        {siteMode === 'normal' ? (
          <div className="mt-2.5 pt-2.5 border-t border-[#e4e4e7] dark:border-[#26262a]">
            <div className="flex flex-wrap items-center gap-3">
              <span className="w-24 shrink-0 text-xs text-[#71717a] dark:text-white/65">
                {t('settings.site_status_label', '站点运行状态')}
              </span>
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => form.setFieldValue('site_maintenance', false)}
                  className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1 text-xs font-medium transition-all cursor-pointer ${
                    !siteMaintenance
                      ? 'border-[#18181b] bg-[#18181b] text-[#fafafa] dark:border-[#fafafa] dark:bg-[#fafafa] dark:text-[#09090b] shadow-xs'
                      : 'border-[#e4e4e7] bg-white text-[#52525b] hover:bg-black/[0.04] hover:text-[#18181b] dark:border-[#2c2c30] dark:bg-[#141414] dark:text-white/65 dark:hover:bg-white/[0.06] dark:hover:text-white'
                  }`}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      !siteMaintenance ? 'bg-emerald-500' : 'bg-[#a1a1aa]/70 dark:bg-white/30'
                    }`}
                  />
                  {t('settings.site_status_running', '站点正常运行')}
                </button>
                <button
                  type="button"
                  onClick={() => form.setFieldValue('site_maintenance', true)}
                  className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1 text-xs font-medium transition-all cursor-pointer ${
                    siteMaintenance
                      ? 'border-[#18181b] bg-[#18181b] text-[#fafafa] dark:border-[#fafafa] dark:bg-[#fafafa] dark:text-[#09090b] shadow-xs'
                      : 'border-[#e4e4e7] bg-white text-[#52525b] hover:bg-black/[0.04] hover:text-[#18181b] dark:border-[#2c2c30] dark:bg-[#141414] dark:text-white/65 dark:hover:bg-white/[0.06] dark:hover:text-white'
                  }`}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      siteMaintenance ? 'bg-amber-500' : 'bg-[#a1a1aa]/70 dark:bg-white/30'
                    }`}
                  />
                  {t('settings.site_status_maintenance', '站点关站维护')}
                </button>
              </div>
            </div>
            {siteMaintenance && (
              <div className="mt-2.5 flex items-start gap-2 rounded-md border border-amber-500/30 bg-amber-500/[0.06] px-2.5 py-1.5 text-[11.5px] leading-relaxed text-amber-800 dark:text-amber-200/90">
                <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-500" />
                <span>
                  {t(
                    'settings.site_status_maintenance_hint',
                    '关站维护期间：老用户仍可登录查看数据、启停或删除已有令牌，已分发 API 令牌调用不受影响；但暂停新用户注册、找回密码、修改密码、充值与新建/编辑令牌。',
                  )}
                </span>
              </div>
            )}
          </div>
        ) : (
          <div className="mt-2.5 pt-2.5 border-t border-[#e4e4e7] dark:border-[#26262a]">
            <div className="flex items-start gap-2 rounded-md border border-[#e4e4e7] dark:border-[#2c2c30] bg-white dark:bg-[#141414] px-2.5 py-1.5 text-[11.5px] leading-relaxed text-[#52525b] dark:text-white/70">
              <Lock className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#71717a] dark:text-white/50" />
              <span>
                {t(
                  'settings.site_mode_card_pool_alert',
                  '卡池模式：用户端页面展示与登录入口完全关闭（对外统一返回标准 404），普通用户会话立即失效；仅支持在管理后台「普通用户列表」操作跳转到用户页面创建与查看令牌（需验证当前操作管理员安全守卫），API 中继调用正常运行。',
                )}
              </span>
            </div>
          </div>
        )}
      </div>

      <Form.Item label={t('settings.site_name')} name="name" rules={[{ required: true }]}><Input placeholder="Tkeapi" /></Form.Item>
      <Form.Item
        label={t('settings.site_intro', '站点简介')}
        name="intro"
      >
        <Input.TextArea
          rows={3}
          placeholder={t('settings.site_intro_placeholder', '请输入站点简介，例如：企业级多模型聚合调度与中转分发平台...')}
          maxLength={300}
          showCount
        />
      </Form.Item>
      <Form.Item label={t('settings.site_logo', '站点 Logo')} extra={<Text type="secondary">{t('settings.site_logo_extra', '支持图片链接，建议尺寸 32x32 或 40x40，留空则显示站点名称')}</Text>}>
        <Space.Compact style={{ width: '100%' }}>
          <Form.Item name="logo" noStyle>
            <Input placeholder="https://example.com/logo.png" />
          </Form.Item>
          <Upload
            accept="image/*"
            showUploadList={false}
            beforeUpload={(file) => handleUploadSiteImage('logo', file)}
          >
            <Button icon={<UploadOutlined />} loading={uploadingImageSlot === 'logo'}>{t('settings.upload_image_btn', '上传图片')}</Button>
          </Upload>
        </Space.Compact>
        {logoUrl && (
          <div style={{ marginTop: 6, display: 'flex', alignItems: 'center', gap: 8 }}>
            <Text type="secondary" style={{ fontSize: 12 }}>{t('settings.preview_colon', '预览:')}</Text>
            <img src={logoUrl} alt="Logo Preview" style={{ height: 26, maxWidth: 100, objectFit: 'contain', borderRadius: 4, border: '1px solid var(--ant-color-border)', padding: '2px', background: '#fff' }} />
          </div>
        )}
      </Form.Item>
      <Form.Item
        label={t('settings.logo_title_url', '控制台 Logo 标题链接')}
        name="logo_title_url"
        extra={<Text type="secondary">{t('settings.logo_title_url_extra', '配置后，控制台侧栏/顶栏 Logo 与站点名可点击跳转；支持 https://… 或站内 /docs，留空则不可点击')}</Text>}
      >
        <Input placeholder={t('settings.logo_title_url_placeholder', '例如：https://example.com 或 /')} />
      </Form.Item>
      <Form.Item label={t('settings.site_title')} name="title" rules={[{ required: true }]}><Input placeholder="Tkeapi - LLM API Gateway" /></Form.Item>
      <Form.Item label={t('settings.site_favicon', '站点图标 (Favicon)')} extra={<Text type="secondary">{t('settings.site_favicon_extra', '支持 .ico / .png / .svg 链接或上传自定义图标')}</Text>}>
        <Space.Compact style={{ width: '100%' }}>
          <Form.Item name="favicon" noStyle>
            <Input placeholder="https://example.com/favicon.ico" />
          </Form.Item>
          <Upload
            accept=".ico,image/x-icon,image/vnd.microsoft.icon,image/*"
            showUploadList={false}
            beforeUpload={(file) => handleUploadSiteImage('favicon', file)}
          >
            <Button icon={<UploadOutlined />} loading={uploadingImageSlot === 'favicon'}>{t('settings.upload_image_btn', '上传图片')}</Button>
          </Upload>
        </Space.Compact>
        {faviconUrl && (
          <div style={{ marginTop: 6, display: 'flex', alignItems: 'center', gap: 8 }}>
            <Text type="secondary" style={{ fontSize: 12 }}>{t('settings.preview_colon', '预览:')}</Text>
            <img src={faviconUrl} alt="Favicon Preview" style={{ width: 26, height: 26, objectFit: 'contain', borderRadius: 4, border: '1px solid var(--ant-color-border)', padding: '2px', background: '#fff' }} />
          </div>
        )}
      </Form.Item>
      <Form.Item label={t('settings.site_keywords')} name="keywords"><Input.TextArea rows={2} placeholder="LLM, API, Gateway" /></Form.Item>
      <Form.Item label={t('settings.site_description')} name="description"><Input.TextArea rows={3} placeholder="Description..." /></Form.Item>
      <Form.Item label={t('settings.site_multilingual', '站点多语言')} extra={<Text type="secondary">{t('settings.site_multilingual_extra', '开启后右上角显示语言切换；关闭则全站固定使用默认语言')}</Text>}>
        <Form.Item name="enable_multilingual" valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item name="supported_languages" noStyle />
      {(() => {
        const allLanguages = getAllLanguages(t);
        const implementedLangs = implementedLanguages;
        const enabledLangCodes = supportedLanguages.filter(
          code => implementedLangs.includes(code) && allLanguages.some(l => l.code === code),
        );
        const enabledLangObjects = enabledLangCodes
          .map(code => allLanguages.find(l => l.code === code)!)
          .filter(Boolean);
        const disabledLangObjects = allLanguages.filter(l => !enabledLangCodes.includes(l.code));
        const orderedAllLanguages = [...enabledLangObjects, ...disabledLangObjects];
        const defaultLangOptions = (enableMultilingual ? enabledLangObjects : orderedAllLanguages.filter(l => implementedLangs.includes(l.code)))
          .map(l => ({
            label: (
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                <RegionFlagSvg code={l.code} />
                <span>{l.name} ({l.nativeName})</span>
              </span>
            ),
            value: l.code,
          }));

        const handleLangDragEnd = (event: DragEndEvent) => {
          const { active, over } = event;
          if (!over || active.id === over.id) return;
          const oldIndex = enabledLangCodes.indexOf(String(active.id));
          const newIndex = enabledLangCodes.indexOf(String(over.id));
          if (oldIndex < 0 || newIndex < 0) return;
          form.setFieldsValue({ supported_languages: arrayMove(enabledLangCodes, oldIndex, newIndex) });
        };

        return (
          <div style={{ border: '1px solid var(--border-custom, var(--ant-color-border-secondary, rgba(128,128,128,0.2)))', borderRadius: 6, padding: '12px 14px', marginBottom: 14, marginTop: -4 }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
              <Text strong style={{ fontSize: 13 }}>{t('settings.lang_config_title', '🌐 语言配置')}</Text>
              {enableMultilingual && (
                <Space size={12}>
                  <Button size="small" type="link" style={{ padding: 0, height: 'auto' }} onClick={() => {
                    const defaultOrdered = allLanguages
                      .map(l => l.code)
                      .filter(code => enabledLangCodes.includes(code));
                    form.setFieldsValue({ supported_languages: defaultOrdered });
                  }}>{t('settings.lang_restore_default_order', '恢复默认排序')}</Button>
                  <Button size="small" type="link" style={{ padding: 0, height: 'auto' }} onClick={() => {
                    const remaining = allLanguages
                      .map(l => l.code)
                      .filter(code => implementedLangs.includes(code) && !enabledLangCodes.includes(code));
                    form.setFieldsValue({ supported_languages: [...enabledLangCodes, ...remaining] });
                  }}>{t('settings.lang_enable_all_translated', '全部启用已翻译语言')}</Button>
                </Space>
              )}
            </div>
            {enableMultilingual && (
              <div style={{ marginBottom: 10 }}>
                <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 6 }}>
                  {t('settings.lang_enabled_drag_hint', '已启用的语言（按住拖动已启用标签可调整控制台顶部导航与创作中心2026语言菜单排序）：')}
                </Text>
                <DndContext sensors={langDndSensors} collisionDetection={closestCenter} onDragEnd={handleLangDragEnd}>
                  <SortableContext items={enabledLangCodes} strategy={rectSortingStrategy}>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
                      {enabledLangObjects.map((lang, idx) => (
                        <SortableLanguageTag
                          key={lang.code}
                          lang={lang}
                          index={idx}
                          isDefault={defaultLanguage === lang.code}
                          onUncheck={() => {
                            let newLangs = enabledLangCodes.filter((l: string) => l !== lang.code);
                            if (newLangs.length === 0) newLangs = ['zh'];
                            if (defaultLanguage === lang.code) {
                              form.setFieldsValue({ default_language: newLangs[0] });
                            }
                            form.setFieldsValue({ supported_languages: newLangs });
                          }}
                        />
                      ))}
                      {disabledLangObjects.map(lang => {
                        const isImplemented = implementedLangs.includes(lang.code);
                        return (
                          <Tag.CheckableTag
                            key={lang.code}
                            checked={false}
                            disabled={!isImplemented}
                            onChange={(checked) => {
                              if (!isImplemented || !checked) return;
                              form.setFieldsValue({ supported_languages: [...enabledLangCodes, lang.code] });
                            }}
                            style={{
                              margin: 0,
                              padding: '2px 8px',
                              fontSize: 12,
                              cursor: isImplemented ? 'pointer' : 'not-allowed',
                              opacity: isImplemented ? 1 : 0.6,
                              border: '1px dashed var(--border-custom, rgba(128,128,128,0.3))',
                              display: 'inline-flex',
                              alignItems: 'center',
                              gap: 5,
                            }}
                          >
                            <RegionFlagSvg code={lang.code} />
                            <span>{lang.name}</span>
                          </Tag.CheckableTag>
                        );
                      })}
                    </div>
                  </SortableContext>
                </DndContext>
              </div>
            )}
            <Form.Item label={t('settings.default_language', '默认语言')} name="default_language" style={{ marginBottom: 0 }}>
              <Select
                style={{ width: 220 }}
                options={defaultLangOptions}
                onChange={(code: string) => {
                  if (!enableMultilingual) {
                    form.setFieldsValue({ supported_languages: [code] });
                  }
                }}
              />
            </Form.Item>
          </div>
        );
      })()}
      <Text type="secondary" style={{ display: 'block', marginBottom: 16, fontSize: 12, lineHeight: 1.6 }}>
        <LiveServerClock
          anchor={utcAnchor}
          render={(utc) =>
            t('settings.tz_three_layers_hint', '系统有三层时区：底层时钟固定 UTC（当前：{{utc}} UTC）；站点运营时区决定业务自然日；管理后台展示时区只影响后台列表与筛选，类似用户个人时区。', { utc })
          }
        />
      </Text>
      <Form.Item
        label={
          <span>
            {t('settings.operation_timezone', '站点运营时区')}
            <Text type="secondary" style={{ fontWeight: 400, marginLeft: 8, fontFamily: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace" }}>
              <LiveServerClock anchor={utcAnchor} tz={operationTimezone ?? ''} />
            </Text>
          </span>
        }
        name="default_timezone"
        extra={
          <Text type="secondary">
            {t('settings.operation_timezone_extra', '计费时段、额度刷新、仪表盘/财务日统计、佣金按日、注册日限额。不改变底层 UTC，也不改变后台列表墙钟。')}
          </Text>
        }
      >
        <Select
          style={{ width: 320 }}
          showSearch
          placeholder={t('settings.operation_timezone_placeholder', '请选择站点运营时区（IANA）')}
          options={timezoneOptions}
          filterOption={(input, option: any) =>
            (option?.label as string ?? '').toLowerCase().includes(input.toLowerCase()) ||
            (option?.value as string ?? '').toLowerCase().includes(input.toLowerCase())
          }
        />
      </Form.Item>
      <Form.Item
        label={
          <span>
            {t('settings.admin_display_timezone', '管理后台展示时区')}
            <Text type="secondary" style={{ fontWeight: 400, marginLeft: 8, fontFamily: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace" }}>
              <LiveServerClock anchor={utcAnchor} tz={adminDisplayTimezone ?? ''} />
            </Text>
          </span>
        }
        name="admin_display_timezone"
        extra={
          <Text type="secondary">
            {t('settings.admin_display_timezone_extra', '管理后台日志、订单、用户等列表的时间展示与日期筛选。不影响业务统计自然日。')}
          </Text>
        }
      >
        <Select
          style={{ width: 320 }}
          showSearch
          placeholder={t('settings.admin_display_timezone_placeholder', '请选择管理后台展示时区（IANA）')}
          options={timezoneOptions}
          filterOption={(input, option: any) =>
            (option?.label as string ?? '').toLowerCase().includes(input.toLowerCase()) ||
            (option?.value as string ?? '').toLowerCase().includes(input.toLowerCase())
          }
        />
      </Form.Item>
      <Form.Item
        label={t('settings.show_timezone', '显示时区后缀')}
        extra={<Text type="secondary">{t('settings.show_timezone_extra', '开启后在展示绝对时间时追加 (UTC+8) 等偏移标记')}</Text>}
      >
        <Form.Item name="show_timezone" valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.enable_theme_toggle', '允许主题切换')} extra={<Text type="secondary">{t('settings.enable_theme_toggle_extra', '开启后用户可切换亮暗模式；关闭则固定使用默认主题')}</Text>}>
        <Form.Item name="enable_theme_toggle" valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.default_theme', '站点默认主题')} name="default_theme">
        <Radio.Group buttonStyle="solid">
          <Radio.Button value="dark">{t('settings.theme_dark', '🌙 暗色模式')}</Radio.Button>
          <Radio.Button value="light">{t('settings.theme_light', '☀️ 亮色模式')}</Radio.Button>
        </Radio.Group>
      </Form.Item>
      <Row gutter={12}>
        <Col xs={24} sm={12}>
          <Form.Item label={t('settings.icp_number', '网站备案号')} name="icp_number" extra={<Text type="secondary">{t('settings.icp_number_extra', '如 ICP 备案号，留空则不显示')}</Text>}>
            <Input placeholder={t('settings.icp_number_placeholder', '例如：京ICP备xxxxxxxx号-1')} />
          </Form.Item>
        </Col>
        <Col xs={24} sm={12}>
          <Form.Item label={t('settings.company_name', '公司名称')} name="company_name" extra={<Text type="secondary">{t('settings.company_name_extra', '站点所属公司或运营主体名称')}</Text>}>
            <Input placeholder={t('settings.company_name_placeholder', '请输入公司或运营主体名称')} />
          </Form.Item>
        </Col>
      </Row>
      <Row gutter={12}>
        <Col xs={24} sm={12}>
          <Form.Item label={t('settings.contact_email', '联系邮箱')} name="contact_email">
            <Input placeholder={t('settings.contact_email_placeholder', '例如：support@example.com')} />
          </Form.Item>
        </Col>
        <Col xs={24} sm={12}>
          <Form.Item label={t('settings.contact_phone', '联系电话')} name="contact_phone">
            <Input placeholder={t('settings.contact_phone_placeholder', '例如：400-xxx-xxxx 或 +86 138xxxx8888')} />
          </Form.Item>
        </Col>
      </Row>
      <div style={{ border: '1px solid var(--border-custom, var(--ant-color-border-secondary, rgba(128,128,128,0.2)))', borderRadius: 6, padding: '12px 14px', marginBottom: 14 }}>
        <div style={{ marginBottom: 10 }}>
          <Text strong style={{ fontSize: 13 }}>{t('settings.im_contact_section_title', '💬 即时通讯联系方式（国内外常用）')}</Text>
          <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 2 }}>
            {t('settings.im_contact_section_desc', '可填写账号、群号、邀请链接或客服联系地址，未使用的平台留空即可')}
          </Text>
        </div>
        <Text type="secondary" style={{ fontSize: 12, fontWeight: 500, display: 'block', marginBottom: 6 }}>{t('settings.im_domestic_title', '国内常用即时通讯')}</Text>
        <Row gutter={12}>
          <Col xs={24} sm={12}>
            <Form.Item label={t('settings.contact_wechat', '微信 (WeChat)')} name="contact_wechat">
              <Input placeholder={t('settings.contact_wechat_placeholder', '微信号或微信客服链接')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label={t('settings.contact_wecom', '企业微信 (WeCom)')} name="contact_wecom">
              <Input placeholder={t('settings.contact_wecom_placeholder', '企业微信客服号或获客链接')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="QQ" name="contact_qq">
              <Input placeholder={t('settings.contact_qq_placeholder', 'QQ 号或官方 QQ 群号')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label={t('settings.contact_dingtalk', '钉钉 (DingTalk)')} name="contact_dingtalk">
              <Input placeholder={t('settings.contact_dingtalk_placeholder', '钉钉号或钉钉群号')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label={t('settings.contact_feishu', '飞书 (Feishu / Lark)')} name="contact_feishu">
              <Input placeholder={t('settings.contact_feishu_placeholder', '飞书账号或飞书群链接')} />
            </Form.Item>
          </Col>
        </Row>
        <Text type="secondary" style={{ fontSize: 12, fontWeight: 500, display: 'block', marginTop: 4, marginBottom: 6 }}>{t('settings.im_intl_title', '国际常用即时通讯')}</Text>
        <Row gutter={12}>
          <Col xs={24} sm={12}>
            <Form.Item label="Telegram" name="contact_telegram">
              <Input placeholder={t('settings.contact_telegram_placeholder', '例如：@username 或 https://t.me/xxx')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="WhatsApp" name="contact_whatsapp">
              <Input placeholder={t('settings.contact_whatsapp_placeholder', '例如：+1234567890 或 https://wa.me/xxx')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="Discord" name="contact_discord">
              <Input placeholder={t('settings.contact_discord_placeholder', '例如：https://discord.gg/xxx 或用户名')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="Line" name="contact_line">
              <Input placeholder={t('settings.contact_line_placeholder', '例如：Line ID 或 https://line.me/ti/p/xxx')} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="Skype" name="contact_skype" style={{ marginBottom: 0 }}>
              <Input placeholder={t('settings.contact_skype_placeholder', '例如：live:username 或 Skype 邀请链接')} />
            </Form.Item>
          </Col>
        </Row>
      </div>
      <Form.Item
        label={t('settings.analytics_js', '站点统计 JS 代码')}
        name="analytics_js"
        extra={<Text type="secondary">{t('settings.analytics_js_extra', '支持粘贴百度统计、Google Analytics (gtag)、Clarity、Umami 等统计代码（含 <script> 标签或纯 JS 代码），留空则不加载')}</Text>}
      >
        <Input.TextArea
          rows={4}
          placeholder={`<!-- ${t('settings.analytics_js_comment', '例如：百度统计 / Google Analytics 统计代码')} -->\n<script async src="https://www.googletagmanager.com/gtag/js?id=G-XXXXXXXXXX"></script>\n<script>\n  window.dataLayer = window.dataLayer || [];\n  function gtag(){dataLayer.push(arguments);}\n  gtag('js', new Date());\n  gtag('config', 'G-XXXXXXXXXX');\n</script>`}
          style={{ fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace', fontSize: 12 }}
        />
      </Form.Item>
      <Form.Item label={t('settings.copyright', '版权信息')} name="copyright" extra={<Text type="secondary">{t('settings.copyright_extra', '展示在登录页及底部，留空则不显示')}</Text>}>
        <Input placeholder="© 2026 TkeAPI. All rights reserved." />
      </Form.Item>
    </div>
  );

  const securitySettingsContent = (
    <div style={{ maxWidth: 740 }}>
      <Form.Item
        label={t('settings.admin_path', '管理后台访问路径')}
        name="admin_path"
        rules={[
          { required: true, message: t('settings.admin_path_required', '请输入管理后台访问路径') },
          { pattern: /^[a-zA-Z0-9_\-]+$/, message: t('settings.admin_path_pattern', '路径仅支持字母、数字、下划线和中划线') },
          {
            validator: (_, value) => {
              if (value && RESERVED_ADMIN_PATHS.has(String(value).trim().toLowerCase())) {
                return Promise.reject(new Error(t('settings.admin_path_reserved', '该路径为系统保留路由，请更换其他路径名称')));
              }
              return Promise.resolve();
            },
          }
        ]}
        extra={<Text type="secondary">{t('settings.admin_path_extra', '首次初始化自动随机生成；修改后原入口立即失效、全部已登录管理员会话强制退出，需通过新路径重新登录（管理端 API 随机前缀也会同步更新），请妥善保存')}</Text>}
      >
        <Input placeholder="adm_8k2m9p4x" />
      </Form.Item>

      <Divider style={{ margin: '16px 0 12px' }}>{t('settings.kyc_section_title', '用户实名认证 (KYC)')}</Divider>
      <Form.Item
        label={t('settings.enable_user_kyc', '开启用户实名')}
        extra={<Text type="secondary">{t('settings.enable_user_kyc_extra', '开启后用户可在个人中心提交实名认证')}</Text>}
      >
        <Form.Item name={['registration', 'enable_user_kyc']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>

      <Divider style={{ margin: '16px 0 12px' }}>{t('settings.bind_policy_section_title', '账号绑定策略')}</Divider>
      <Text type="secondary" style={{ display: 'block', marginBottom: 12, fontSize: 12 }}>
        {t('settings.bind_policy_section_desc', '开启后，未满足条件的用户登录会弹窗提醒。执行方式决定是否在创建 API 令牌时硬拦截。')}
      </Text>
      <Form.Item
        label={t('settings.require_bind_mobile', '绑定手机')}
        extra={<Text type="secondary">{t('settings.require_bind_mobile_extra', '需短信通道可用。')}<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} /></Text>}
      >
        <Form.Item name={['registration', 'require_bind_mobile']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item
        label={t('settings.require_bind_email', '绑定邮箱')}
        extra={<Text type="secondary">{t('settings.require_bind_email_extra', '需邮件通道可用。')}<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} /></Text>}
      >
        <Form.Item name={['registration', 'require_bind_email']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item noStyle dependencies={[['registration', 'require_bind_mobile'], ['registration', 'require_bind_email']]}>
        {({ getFieldValue }) => {
          const needMobile = getFieldValue(['registration', 'require_bind_mobile']);
          const needEmail = getFieldValue(['registration', 'require_bind_email']);
          if (!needMobile && !needEmail) return null;
          return (
            <Form.Item
              label={t('settings.bind_enforcement', '执行方式')}
              name={['registration', 'bind_enforcement']}
              initialValue="all"
            >
              <Radio.Group buttonStyle="solid" style={{ display: 'flex', flexWrap: 'wrap', rowGap: 8 }}>
                <Radio.Button value="all">{t('settings.bind_enforce_all', '弹窗必须绑定全部')}</Radio.Button>
                <Radio.Button value="any">{t('settings.bind_enforce_any', '弹窗必须绑定其一')}</Radio.Button>
                <Radio.Button value="prompt_all">{t('settings.bind_prompt_all', '仅弹窗提示绑定全部')}</Radio.Button>
                <Radio.Button value="prompt_any">{t('settings.bind_prompt_any', '仅弹窗提示绑定其一')}</Radio.Button>
              </Radio.Group>
            </Form.Item>
          );
        }}
      </Form.Item>

      <Divider style={{ margin: '18px 0 14px' }}>{t('settings.totp_section_title', '两步验证 (2FA / TOTP)')}</Divider>

      <Space vertical size={14} style={{ width: '100%', marginBottom: 18 }}>
        {/* 上方区域：普通用户 2FA 配置 */}
        <Card
          size="small"
          style={{
            borderRadius: 10,
            borderColor: antdToken.colorBorderSecondary,
          }}
          styles={{
            header: {
              padding: '10px 16px',
              minHeight: 'auto',
              background: antdToken.colorFillAlter,
              borderBottomColor: antdToken.colorBorderSecondary,
            },
            body: { padding: '14px 16px' },
          }}
          title={
            <Space size={8} wrap>
              <UserOutlined style={{ color: antdToken.colorPrimary }} />
              <span style={{ fontWeight: 600, fontSize: 13 }}>
                {t('settings.totp_user_section_title', '普通用户 2FA 配置')}
              </span>
              <Form.Item
                noStyle
                shouldUpdate={(prev, curr) =>
                  prev?.login?.enable_totp !== curr?.login?.enable_totp ||
                  prev?.login?.totp_policy !== curr?.login?.totp_policy
                }
              >
                {({ getFieldValue }) => {
                  const enabled = getFieldValue(['login', 'enable_totp']) === true;
                  const policy = getFieldValue(['login', 'totp_policy']) || 'silent';
                  if (!enabled) {
                    return (
                      <Tag style={{ marginInlineEnd: 0 }}>
                        {t('settings.totp_status_disabled', '未启用')}
                      </Tag>
                    );
                  }
                  const policyMeta =
                    policy === 'enforce'
                      ? { color: 'warning', label: t('settings.totp_policy_enforce_tag', '强制管控') }
                      : policy === 'recommend'
                        ? { color: 'processing', label: t('settings.totp_policy_recommend_tag', '安全建议') }
                        : { color: 'default', label: t('settings.totp_policy_silent_tag', '自主开启') };
                  return (
                    <Space size={4}>
                      <Tag color="success" style={{ marginInlineEnd: 0 }}>
                        {t('settings.totp_status_enabled', '已启用')}
                      </Tag>
                      <Tag color={policyMeta.color} style={{ marginInlineEnd: 0 }}>
                        {policyMeta.label}
                      </Tag>
                    </Space>
                  );
                }}
              </Form.Item>
            </Space>
          }
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 16 }}>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontSize: 13, fontWeight: 500, marginBottom: 2 }}>
                {t('settings.enable_totp_users', '启用用户端两步验证 (2FA / TOTP)')}
              </div>
              <Text type="secondary" style={{ fontSize: 12, lineHeight: 1.5, display: 'block' }}>
                {t(
                  'settings.enable_totp_hint',
                  '开启后，普通用户可在个人中心绑定身份验证器（Google Authenticator、Ente Auth、1Password 等）；关闭仅停用普通用户端，管理员 2FA 始终可用',
                )}
              </Text>
            </div>
            <Form.Item name={['login', 'enable_totp']} valuePropName="checked" noStyle>
              <Switch />
            </Form.Item>
          </div>

          <Form.Item
            noStyle
            shouldUpdate={(prev, curr) =>
              prev?.login?.enable_totp !== curr?.login?.enable_totp ||
              prev?.login?.totp_policy !== curr?.login?.totp_policy ||
              prev?.login?.totp_enforced_actions !== curr?.login?.totp_enforced_actions
            }
          >
            {({ getFieldValue }) => {
              const enableTotp = getFieldValue(['login', 'enable_totp']);
              if (!enableTotp) return null;
              const policy = getFieldValue(['login', 'totp_policy']) || 'silent';
              const selectedActions: string[] = Array.isArray(getFieldValue(['login', 'totp_enforced_actions']))
                ? getFieldValue(['login', 'totp_enforced_actions'])
                : [];
              const actionItems = [
                {
                  value: 'login',
                  title: t('settings.totp_action_login', '账号登录二次验证'),
                  desc: t('settings.totp_action_login_desc', '全站登录成功后执行动态码核验'),
                },
                {
                  value: 'change_password',
                  title: t('settings.totp_action_change_password', '修改登录密码'),
                  desc: t('settings.totp_action_change_password_desc', '个人中心修改账号密码时二次确认'),
                },
                {
                  value: 'manage_tokens',
                  title: t('settings.totp_action_manage_tokens', 'API 令牌敏感变更'),
                  desc: t('settings.totp_action_manage_tokens_desc', '手动新建、修改、启用或删除 API 密钥时校验；仅禁用令牌不校验（系统内置与专属密钥自动豁免）'),
                },
                {
                  value: 'manage_totp',
                  title: t('settings.totp_action_manage_totp', '2FA 自身解绑与变更'),
                  desc: t('settings.totp_action_manage_totp_desc', '解绑停用两步验证或重置恢复码时核验'),
                },
              ];
              return (
                <div
                  style={{
                    marginTop: 14,
                    paddingTop: 14,
                    borderTop: `1px solid ${antdToken.colorBorderSecondary}`,
                  }}
                >
                  <Form.Item
                    label={t('settings.totp_policy', '执行模式与提醒策略')}
                    name={['login', 'totp_policy']}
                    initialValue="silent"
                    style={{ marginBottom: 14 }}
                  >
                    <Radio.Group buttonStyle="solid" style={{ display: 'flex', flexWrap: 'wrap', rowGap: 8 }}>
                      <Radio.Button value="silent">{t('settings.totp_policy_silent_btn', '自主开启 (默认)')}</Radio.Button>
                      <Radio.Button value="recommend">{t('settings.totp_policy_recommend_btn', '安全建议 (横幅引导)')}</Radio.Button>
                      <Radio.Button value="enforce">{t('settings.totp_policy_enforce_btn', '强制管控 (触发必绑)')}</Radio.Button>
                    </Radio.Group>
                  </Form.Item>
                  <div
                    style={{
                      marginTop: -6,
                      marginBottom: 14,
                      padding: '8px 12px',
                      borderRadius: 6,
                      fontSize: 12,
                      lineHeight: 1.5,
                      background: policy === 'enforce' ? antdToken.colorWarningBg : antdToken.colorFillAlter,
                      border: `1px solid ${policy === 'enforce' ? antdToken.colorWarningBorder : antdToken.colorBorderSecondary}`,
                      color: policy === 'enforce' ? antdToken.colorWarningText : antdToken.colorTextSecondary,
                    }}
                  >
                    {policy === 'silent'
                      ? t('settings.totp_policy_silent_desc', '自主开启 (默认)：系统不向未绑定用户主动弹窗或展示横幅，用户可在个人中心按需自行启用并绑定。')
                      : policy === 'recommend'
                        ? t('settings.totp_policy_recommend_desc', '安全建议 (横幅引导)：在用户端顶部常驻展示醒目的安全加固横幅，引导用户前去绑定（用户支持 7 天免打扰暂时关闭）。')
                        : t('settings.totp_policy_enforce_desc', '强制管控 (触发必绑)：不展示顶部横幅。未绑定用户在触发下方勾选的受控功能节点时，系统将强行拦截并引导必须完成绑定。')}
                  </div>

                  <Form.Item
                    label={t('settings.totp_enforced_actions', '受控功能节点')}
                    name={['login', 'totp_enforced_actions']}
                    initialValue={['login', 'change_password', 'manage_tokens', 'manage_totp']}
                    style={{ marginBottom: 0 }}
                    extra={
                      <Text type="secondary">
                        {t('settings.totp_enforced_actions_extra', '默认全部勾选启用。勾选的功能将在触发时进行 2FA 二次校验（且单次成功核验后在免验时长内享 Sudo 免验提权，无需重复掏手机验证）；取消勾选的功能将彻底豁免 2FA 检查。')}
                      </Text>
                    }
                  >
                    <Checkbox.Group style={{ width: '100%' }}>
                      <Row gutter={[10, 10]}>
                        {actionItems.map((item) => {
                          const checked = selectedActions.includes(item.value);
                          return (
                            <Col xs={24} sm={12} key={item.value}>
                              <div
                                style={{
                                  height: '100%',
                                  padding: '10px 12px',
                                  borderRadius: 8,
                                  border: `1px solid ${checked ? antdToken.colorPrimaryBorder : antdToken.colorBorderSecondary}`,
                                  background: checked ? antdToken.colorPrimaryBg : antdToken.colorBgContainer,
                                  transition: 'border-color 0.2s, background-color 0.2s',
                                }}
                              >
                                <Checkbox value={item.value} style={{ width: '100%', alignItems: 'flex-start' }}>
                                  <Space vertical size={2}>
                                    <span style={{ fontWeight: 500, fontSize: 13 }}>{item.title}</span>
                                    <Text type="secondary" style={{ fontSize: 12, lineHeight: 1.4 }}>
                                      {item.desc}
                                    </Text>
                                  </Space>
                                </Checkbox>
                              </div>
                            </Col>
                          );
                        })}
                      </Row>
                    </Checkbox.Group>
                  </Form.Item>
                </div>
              );
            }}
          </Form.Item>
        </Card>

        {/* 下方区域：管理员 2FA 与高危安全策略 */}
        <Card
          size="small"
          style={{
            borderRadius: 10,
            borderColor: antdToken.colorBorderSecondary,
          }}
          styles={{
            header: {
              padding: '10px 16px',
              minHeight: 'auto',
              background: antdToken.colorFillAlter,
              borderBottomColor: antdToken.colorBorderSecondary,
            },
            body: { padding: '14px 16px' },
          }}
          title={
            <Space size={8} wrap>
              <SafetyCertificateOutlined style={{ color: antdToken.colorWarning }} />
              <span style={{ fontWeight: 600, fontSize: 13 }}>
                {t('settings.totp_admin_section_title', '管理员 2FA 与安全策略')}
              </span>
              <Form.Item
                noStyle
                shouldUpdate={(prev, curr) => prev?.login?.enforce_admin_totp !== curr?.login?.enforce_admin_totp}
              >
                {({ getFieldValue }) => {
                  const enforced = getFieldValue(['login', 'enforce_admin_totp']) === true;
                  return enforced ? (
                    <Tag color="warning" style={{ marginInlineEnd: 0 }}>
                      {t('settings.totp_admin_enforced_tag', '强制全员绑定')}
                    </Tag>
                  ) : (
                    <Tag color="blue" style={{ marginInlineEnd: 0 }}>
                      {t('settings.totp_admin_independent_tag', '始终可用')}
                    </Tag>
                  );
                }}
              </Form.Item>
            </Space>
          }
          extra={
            <Button
              size="small"
              icon={<SafetyCertificateOutlined />}
              onClick={() => useAdminSecurityModalStore.getState().openAdminSecurityModal({ action: 'setup_totp' })}
            >
              {t('settings.manage_my_2fa', '管理我的 2FA 验证器')}
            </Button>
          }
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 16 }}>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontSize: 13, fontWeight: 500, marginBottom: 2 }}>
                {t('settings.enforce_admin_totp_switch', '强制所有管理员绑定 2FA')}
              </div>
              <Text type="secondary" style={{ fontSize: 12, lineHeight: 1.5, display: 'block' }}>
                {t(
                  'settings.enforce_admin_totp_extra',
                  '开启强制后，所有未绑定 2FA 的管理员查看密钥或调账将被引导绑定；未开启时已绑 2FA 的管理员登录与敏感操作均强验 2FA，未绑管理员自动降级校验登录密码。',
                )}
              </Text>
            </div>
            <Form.Item name={['login', 'enforce_admin_totp']} valuePropName="checked" noStyle>
              <Switch />
            </Form.Item>
          </div>

          <div
            style={{
              marginTop: 14,
              paddingTop: 14,
              borderTop: `1px solid ${antdToken.colorBorderSecondary}`,
            }}
          >
            <Form.Item
              style={{ marginBottom: 0 }}
              label={
                <Space size={6}>
                  <ClockCircleOutlined style={{ color: antdToken.colorTextSecondary }} />
                  <span>{t('settings.totp_sudo_minutes_label', '管理员高危操作与查看密钥免验时长')}</span>
                </Space>
              }
              extra={
                <Text type="secondary">
                  {t(
                    'settings.totp_sudo_minutes_extra',
                    '登录过 2FA 或通过 2FA / 登录密码确认后，在此分钟数内直接查看/复制密钥与执行敏感操作免重复校验（默认 15 分钟，0 表示每次必验，调高需二次核验）。',
                  )}
                </Text>
              }
            >
              <Space wrap size={8}>
                <Form.Item name={['login', 'totp_sudo_minutes']} initialValue={15} noStyle>
                  <InputNumber min={0} max={1440} precision={0} style={{ width: 96 }} />
                </Form.Item>
                <Text type="secondary" style={{ fontSize: 13 }}>{t('common.minutes', '分钟')}</Text>
                <Form.Item
                  noStyle
                  shouldUpdate={(prev, curr) => prev?.login?.totp_sudo_minutes !== curr?.login?.totp_sudo_minutes}
                >
                  {({ getFieldValue }) => {
                    const cur = Number(getFieldValue(['login', 'totp_sudo_minutes']) ?? 15);
                    return (
                      <Space size={6} wrap>
                        {[0, 5, 15, 30, 60, 180].map((m) => (
                          <Button
                            key={m}
                            size="small"
                            type={cur === m ? 'primary' : 'default'}
                            onClick={() => form.setFieldValue(['login', 'totp_sudo_minutes'], m)}
                          >
                            {m === 0 ? t('settings.sudo_every_time', '0 (每次必验)') : m === 15 ? '15m (默认)' : `${m}m`}
                          </Button>
                        ))}
                      </Space>
                    );
                  }}
                </Form.Item>
              </Space>
            </Form.Item>
          </div>
        </Card>
      </Space>

      <Divider style={{ margin: '16px 0 12px' }}>{t('settings.security_policy_divider', '安全策略')}</Divider>

      <Form.Item
        label={t('settings.ip_blacklist_enabled', '开启注册 IP 黑名单')}
        extra={<Text type="secondary">{t('settings.ip_blacklist_enabled_extra', '开启后，黑名单内的 IP 不能登录、注册、找回密码和绑定账号，也不能发送这些操作的验证码。管理后台登录不受此限')}</Text>}
      >
        <Form.Item name="ip_blacklist_enabled" valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item name="ip_blacklist_text" hidden>
        <Input />
      </Form.Item>
      <Form.Item
        noStyle
        shouldUpdate={(prevValues, currentValues) =>
          prevValues.ip_blacklist_enabled !== currentValues.ip_blacklist_enabled ||
          prevValues.ip_blacklist_text !== currentValues.ip_blacklist_text
        }
      >
        {({ getFieldValue }) => {
          const enabled = getFieldValue('ip_blacklist_enabled');
          const rawText = getFieldValue('ip_blacklist_text') || '';
          const list = rawText.split('\n').map((s: string) => s.trim()).filter(Boolean);
          if (!enabled) return null;
          return (
            <div
              style={{
                marginBottom: 18,
                padding: '12px 16px',
                border: '1px solid rgba(128,128,128,0.2)',
                borderRadius: 8,
                background: 'var(--ant-color-fill-alter, rgba(0,0,0,0.02))',
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
                <div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 4 }}>
                    <Text strong>{t('settings.ip_blacklist_card_title', '黑名单 IP / CIDR 网段规则')}</Text>
                    {list.length > 0 ? (
                      <Tag color="error">{t('settings.configured_rules_count', '已配置 {{count}} 条规则', { count: list.length })}</Tag>
                    ) : (
                      <Tag color="warning">{t('settings.ip_blacklist_empty_tag', '未配置规则 (生效拦截需至少配置 1 条)')}</Tag>
                    )}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    {list.length > 0 ? (
                      <>
                        {list.slice(0, 3).map((ip: string) => (
                          <Text key={ip} code style={{ fontSize: 12 }}>
                            {ip}
                          </Text>
                        ))}
                        {list.length > 3 && (
                          <Text type="secondary" style={{ fontSize: 12 }}>
                            {t('settings.more_count_plus', '+{{count}} 更多', { count: list.length - 3 })}
                          </Text>
                        )}
                      </>
                    ) : (
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        {t('settings.ip_blacklist_empty_desc', '暂未配置任何拦截规则，点击右侧按钮进行配置')}
                      </Text>
                    )}
                  </div>
                </div>
                <Space>
                  <Button
                    size="small"
                    icon={<EyeOutlined />}
                    onClick={() => openSecurityIpModal('blacklist', 'view')}
                  >
                    {t('settings.view_details_btn', '查看明细')}
                  </Button>
                  <Button
                    size="small"
                    type="primary"
                    icon={<SettingOutlined />}
                    onClick={() => openSecurityIpModal('blacklist', 'edit')}
                  >
                    {t('settings.configure_rules_btn', '配置规则')}
                  </Button>
                </Space>
              </div>
            </div>
          );
        }}
      </Form.Item>

      <Form.Item
        label={t('settings.ip_whitelist_enabled', '开启注册 IP 白名单')}
        extra={<Text type="secondary">{t('settings.ip_whitelist_enabled_extra', '默认开启。10.0.0.0/24、192.168.1.0/24、172.16.0.0/24、127.0.0.0/24 不受当日及周期注册次数限制。黑白名单同级网段互斥，跨级子网包含时按最长前缀精确匹配（LPM）决定放行或拦截')}</Text>}
      >
        <Form.Item name="ip_whitelist_enabled" valuePropName="checked" noStyle>
          <Switch
            onChange={(checked) => {
              if (checked && getIpListFromForm('ip_whitelist_text').length === 0) {
                form.setFieldsValue({
                  ip_whitelist_text: '10.0.0.0/24\n192.168.1.0/24\n172.16.0.0/24\n127.0.0.0/24',
                });
              }
            }}
          />
        </Form.Item>
      </Form.Item>
      <Form.Item name="ip_whitelist_text" hidden>
        <Input />
      </Form.Item>
      <Form.Item
        noStyle
        shouldUpdate={(prevValues, currentValues) =>
          prevValues.ip_whitelist_enabled !== currentValues.ip_whitelist_enabled ||
          prevValues.ip_whitelist_text !== currentValues.ip_whitelist_text
        }
      >
        {({ getFieldValue }) => {
          const enabled = getFieldValue('ip_whitelist_enabled');
          const rawText = getFieldValue('ip_whitelist_text') || '';
          const list = rawText.split('\n').map((s: string) => s.trim()).filter(Boolean);
          if (!enabled) return null;
          return (
            <div
              style={{
                marginBottom: 18,
                padding: '12px 16px',
                border: '1px solid rgba(128,128,128,0.2)',
                borderRadius: 8,
                background: 'var(--ant-color-fill-alter, rgba(0,0,0,0.02))',
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
                <div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 4 }}>
                    <Text strong>{t('settings.ip_whitelist_card_title', '白名单 IP / CIDR 网段规则')}</Text>
                    {list.length > 0 ? (
                      <Tag color="success">{t('settings.configured_allow_rules_count', '已配置 {{count}} 条放行规则', { count: list.length })}</Tag>
                    ) : (
                      <Tag color="warning">{t('settings.ip_whitelist_empty_tag', '未配置规则 (建议至少保留内网段)')}</Tag>
                    )}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    {list.length > 0 ? (
                      <>
                        {list.slice(0, 4).map((ip: string) => (
                          <Text key={ip} code style={{ fontSize: 12 }}>
                            {ip}
                          </Text>
                        ))}
                        {list.length > 4 && (
                          <Text type="secondary" style={{ fontSize: 12 }}>
                            {t('settings.more_count_plus', '+{{count}} 更多', { count: list.length - 4 })}
                          </Text>
                        )}
                      </>
                    ) : (
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        {t('settings.ip_whitelist_empty_desc', '暂未配置任何放行规则，点击右侧按钮进行配置')}
                      </Text>
                    )}
                  </div>
                </div>
                <Space>
                  <Button
                    size="small"
                    icon={<EyeOutlined />}
                    onClick={() => openSecurityIpModal('whitelist', 'view')}
                  >
                    {t('settings.view_details_btn', '查看明细')}
                  </Button>
                  <Button
                    size="small"
                    type="primary"
                    icon={<SettingOutlined />}
                    onClick={() => openSecurityIpModal('whitelist', 'edit')}
                  >
                    {t('settings.configure_rules_btn', '配置规则')}
                  </Button>
                </Space>
              </div>
            </div>
          );
        }}
      </Form.Item>

      <Form.Item
        label={t('settings.ip_rate_limit_enabled')}
        extra={<Text type="secondary">{t('settings.ip_rate_limit_enabled_extra', '限制同一 IP 每天及指定天数周期内的新增普通用户注册总次数（覆盖用户名、邮箱、手机号、微信与 Google 新注册）；命中上方 IP 白名单的地址豁免限制')}</Text>}
      >
        <Form.Item name={['registration', 'ip_rate_limit_enabled']} valuePropName="checked" noStyle initialValue={true}>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item noStyle dependencies={[['registration', 'ip_rate_limit_enabled']]}>
        {({ getFieldValue }) => getFieldValue(['registration', 'ip_rate_limit_enabled']) ? (
          <Form.Item label={t('settings.ip_daily_limit')}>
            <Space wrap size={12} align="center">
              <Form.Item name={['registration', 'ip_daily_limit']} noStyle initialValue={3}>
                <InputNumber min={1} max={10000} precision={0} addonAfter={t('settings.ip_daily_limit_unit')} style={{ width: 150 }} />
              </Form.Item>
              <Space size={6} align="center">
                <Form.Item name={['registration', 'ip_window_days']} noStyle initialValue={30}>
                  <InputNumber min={1} max={3650} precision={0} addonAfter={t('settings.ip_window_days_unit', '天内最多注册')} style={{ width: 190 }} />
                </Form.Item>
                <Form.Item name={['registration', 'ip_window_limit']} noStyle initialValue={10}>
                  <InputNumber min={1} max={100000} precision={0} addonAfter={t('settings.ip_window_count_unit', '个')} style={{ width: 130 }} />
                </Form.Item>
              </Space>
            </Space>
          </Form.Item>
        ) : null}
      </Form.Item>

      <Form.Item
        label={t('settings.email_validation_strict')}
        extra={<Text type="secondary">{t('settings.email_validation_strict_extra', '开启后邮箱 @ 前仅允许数字、字母和下划线，长度≤25')}</Text>}
      >
        <Form.Item name={['registration', 'email_validation_strict']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>

      <Form.Item
        label={t('settings.email_whitelist_enabled')}
        extra={<Text type="secondary">{t('settings.email_whitelist_enabled_extra', '开启后仅允许白名单内的邮箱域名（如 qq.com、*.edu.cn）或指定邮箱地址注册')}</Text>}
      >
        <Form.Item name={['registration', 'email_whitelist_enabled']} valuePropName="checked" noStyle>
          <Switch
            onChange={(checked) => {
              if (checked && getEmailWhitelistFromForm().length === 0) {
                form.setFieldValue(
                  ['registration', 'email_whitelist'],
                  ['qq.com', '163.com', 'outlook.com', 'aliyun.com', 'foxmail.com'],
                );
              }
            }}
          />
        </Form.Item>
      </Form.Item>
      <Form.Item name={['registration', 'email_whitelist']} hidden>
        <Select mode="tags" />
      </Form.Item>
      <Form.Item
        noStyle
        shouldUpdate={(prevValues, currentValues) =>
          prevValues.registration?.email_whitelist_enabled !== currentValues.registration?.email_whitelist_enabled ||
          prevValues.registration?.email_whitelist !== currentValues.registration?.email_whitelist
        }
      >
        {({ getFieldValue }) => {
          const enabled = getFieldValue(['registration', 'email_whitelist_enabled']);
          const rawList = getFieldValue(['registration', 'email_whitelist']);
          const list: string[] = Array.isArray(rawList)
            ? rawList.map((s: unknown) => String(s ?? '').trim()).filter(Boolean)
            : [];
          if (!enabled) return null;
          return (
            <div
              style={{
                marginBottom: 18,
                padding: '12px 16px',
                border: '1px solid rgba(128,128,128,0.2)',
                borderRadius: 8,
                background: 'var(--ant-color-fill-alter, rgba(0,0,0,0.02))',
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
                <div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 4 }}>
                    <Text strong>{t('settings.email_whitelist_card_title', '允许的邮箱域名 / 邮箱白名单')}</Text>
                    {list.length > 0 ? (
                      <Tag color="success">{t('settings.configured_allow_rules_count', '已配置 {{count}} 条放行规则', { count: list.length })}</Tag>
                    ) : (
                      <Tag color="warning">{t('settings.email_whitelist_empty_tag', '未配置规则 (生效需至少配置 1 条)')}</Tag>
                    )}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    {list.length > 0 ? (
                      <>
                        {list.slice(0, 5).map((item: string) => (
                          <Text key={item} code style={{ fontSize: 12 }}>
                            {item}
                          </Text>
                        ))}
                        {list.length > 5 && (
                          <Text type="secondary" style={{ fontSize: 12 }}>
                            {t('settings.more_count_plus', '+{{count}} 更多', { count: list.length - 5 })}
                          </Text>
                        )}
                      </>
                    ) : (
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        {t('settings.email_whitelist_empty_desc', '暂未配置任何允许的邮箱域名或邮箱，点击右侧按钮进行批量配置')}
                      </Text>
                    )}
                  </div>
                </div>
                <Space>
                  <Button
                    size="small"
                    icon={<EyeOutlined />}
                    onClick={() => openSecurityEmailModal('view')}
                  >
                    {t('settings.view_details_btn', '查看明细')}
                  </Button>
                  <Button
                    size="small"
                    type="primary"
                    icon={<SettingOutlined />}
                    onClick={() => openSecurityEmailModal('edit')}
                  >
                    {t('settings.configure_rules_btn', '配置规则')}
                  </Button>
                </Space>
              </div>
            </div>
          );
        }}
      </Form.Item>

      <Form.Item
        label={t('settings.allow_international_mobile', '允许国际手机号 (E.164)')}
        extra={
          <Text type="secondary">
            {t(
              'settings.allow_international_mobile_extra',
              '开启后，手机注册、找回密码、绑定手机与短信发码接受带 + 国家码的国际手机号（如 +14155552671）；关闭时仅接受中国大陆 11 位手机号（需短信通道支持国际短信）',
            )}
          </Text>
        }
      >
        <Form.Item name={['registration', 'allow_international_mobile']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
    </div>
  );

  const relaySettingsContent = (
    <div style={{ maxWidth: 720 }}>
      <Alert
        type="info"
        showIcon
        style={{ marginBottom: 14 }}
        message={t('settings.relay_alert_msg', '手动轮询仅影响客户端 GET；后台自动轮询与计费不变。低余额在途限制与「余额不足」区分；可按视频/图片/聊天/其它分别开关；保存后即时生效。')}
      />
      <Form.Item
        label={t('settings.manual_poll_upstream', '手动轮询请求上游')}
        extra={<Text type="secondary">{t('settings.manual_poll_upstream_extra', '开：未完成任务打上游。关：优先返回 logs 缓存；无缓存再兜底上游')}</Text>}
      >
        <Form.Item name={['relay', 'manual_poll_upstream']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Row gutter={16}>
        <Col xs={24} sm={12}>
          <Form.Item
            label={t('settings.poll_tick_secs', '后台自动轮询周期')}
            name={['relay', 'poll_tick_secs']}
            extra={<Text type="secondary">{t('settings.poll_tick_secs_extra', 'TaskPoller 间隔（秒），建议 15–60，范围 5–300，默认 30')}</Text>}
            rules={[{ required: true, message: t('settings.required_field', '必填') }]}
          >
            <InputNumber min={5} max={300} step={5} addonAfter={t('settings.unit_seconds', '秒')} style={{ width: '100%' }} />
          </Form.Item>
        </Col>
        <Col xs={24} sm={12}>
          <Form.Item
            label={t('settings.poll_timeout_hours', '轮询兜底退费时长')}
            name={['relay', 'poll_timeout_hours']}
            extra={<Text type="secondary">{t('settings.poll_timeout_hours_extra', '未完成或接口异常任务持续轮询时长，超期自动退费，范围 4–72，默认 24')}</Text>}
            rules={[{ required: true, message: t('settings.required_field', '必填') }]}
          >
            <InputNumber min={4} max={72} step={1} addonAfter={t('settings.unit_hours', '小时')} style={{ width: '100%' }} />
          </Form.Item>
        </Col>
      </Row>
      <Form.Item
        label={t('settings.enable_debug_log', '调试日志')}
        extra={<Text type="secondary">{t('settings.enable_debug_log_extra', '开：输出调用与轮询过程到控制台；关：仅输出未落库异常告警。保存后即时生效')}</Text>}
      >
        <Form.Item name={['relay', 'enable_debug_log']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>

      <Divider style={{ margin: '16px 0 12px' }}>{t('settings.sse_idle_divider', 'SSE 流式空闲超时防护')}</Divider>
      <Text type="secondary" style={{ display: 'block', marginBottom: 12, fontSize: 12 }}>
        {t('settings.sse_idle_desc', '上游连续无数据达到该时长后自动释放挂死连接（已产出内容按实收结算，零产出自动退回预扣费）。填 0 表示关闭，开启时范围 60–3600 秒，默认 900 秒（15 分钟）。')}
      </Text>
      <Row gutter={16}>
        <Col xs={24} sm={12}>
          <Form.Item
            label={t('settings.chat_stream_idle_secs', '聊天流空闲超时')}
            name={['relay', 'stream_idle', 'chat_secs']}
            extra={<Text type="secondary">{t('settings.chat_stream_idle_extra', 'Chat / Responses / 深度思考模型，默认 900（0=关闭）')}</Text>}
            rules={[{ required: true, message: t('settings.required_field', '必填') }]}
          >
            <InputNumber min={0} max={3600} step={60} addonAfter={t('settings.unit_seconds', '秒')} style={{ width: '100%' }} />
          </Form.Item>
        </Col>
        <Col xs={24} sm={12}>
          <Form.Item
            label={t('settings.image_stream_idle_secs', '图片流空闲超时')}
            name={['relay', 'stream_idle', 'image_secs']}
            extra={<Text type="secondary">{t('settings.image_stream_idle_extra', '流式生图模型（如 Gemini 4K/多图），默认 900（0=关闭）')}</Text>}
            rules={[{ required: true, message: t('settings.required_field', '必填') }]}
          >
            <InputNumber min={0} max={3600} step={60} addonAfter={t('settings.unit_seconds', '秒')} style={{ width: '100%' }} />
          </Form.Item>
        </Col>
      </Row>

      <Divider style={{ margin: '16px 0 12px' }}>{t('settings.inflight_limits_divider', '低余额限制未完成任务')}</Divider>
      <Text type="secondary" style={{ display: 'block', marginBottom: 12, fontSize: 12 }}>
        {t('settings.inflight_limits_desc', '按类别分别限制在途路数；可用额低于填金额时生效，路数 0=不限制。各类互不影响。')}
      </Text>
      {getInflightCats(t).map(({ key, label, hint }) => (
        <div
          key={key}
          style={{
            marginBottom: 14,
            padding: '10px 12px',
            border: '1px solid rgba(128,128,128,0.18)',
            borderRadius: 8,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 8 }}>
            <Text strong style={{ minWidth: 36 }}>{label}</Text>
            {hint ? <Text type="secondary" style={{ fontSize: 12 }}>{hint}</Text> : null}
            <Form.Item name={['relay', 'inflight_limits', key, 'enabled']} valuePropName="checked" noStyle>
              <Switch checkedChildren={t('settings.switch_on', '开')} unCheckedChildren={t('settings.switch_off', '关')} />
            </Form.Item>
          </div>
          <Form.List name={['relay', 'inflight_limits', key, 'tiers']}>
            {(fields, { add, remove }) => (
              <>
                <div style={{ display: 'flex', gap: 8, marginBottom: 4, paddingRight: 32 }}>
                  <Text type="secondary" style={{ fontSize: 12, width: 160 }}>{t('settings.inflight_avail_below', '可用额低于（{{unit}}）', { unit: currencyUnit })}</Text>
                  <Text type="secondary" style={{ fontSize: 12, width: 180 }}>{t('settings.inflight_max_count', '最大未完成路数')}</Text>
                </div>
                {fields.map((field) => (
                  <div key={field.key} style={{ display: 'flex', gap: 8, alignItems: 'flex-start', marginBottom: 6 }}>
                    <Form.Item {...field} name={[field.name, 'max_available']} style={{ marginBottom: 0, width: 160 }}>
                      <InputNumber min={0} step={1} style={{ width: '100%' }} placeholder={t('settings.inflight_else_blank', '其余则留空')} />
                    </Form.Item>
                    <Form.Item
                      {...field}
                      name={[field.name, 'max_inflight']}
                      style={{ marginBottom: 0, width: 180 }}
                      rules={[{ required: true, message: t('settings.required_field', '必填') }]}
                    >
                      <InputNumber min={0} step={1} style={{ width: '100%' }} placeholder={t('settings.inflight_unlimited_placeholder', '0=不限制')} />
                    </Form.Item>
                    <Button
                      type="text"
                      danger
                      icon={<DeleteOutlined />}
                      disabled={fields.length <= 1}
                      onClick={() => remove(field.name)}
                      style={{ marginTop: 2 }}
                    />
                  </div>
                ))}
                <Button
                  type="dashed"
                  size="small"
                  icon={<PlusOutlined />}
                  onClick={() => add({ max_available: 20, max_inflight: 1 })}
                  style={{ marginTop: 2 }}
                >
                  {t('settings.inflight_add_tier_btn', '新增档')}
                </Button>
              </>
            )}
          </Form.List>
        </div>
      ))}
    </div>
  );

  const loginSettingsContent = (
    <div style={{ maxWidth: 680 }}>
      <Form.Item label={t('settings.login_page_title', '登录页标题')} name="login_title" extra={<Text type="secondary">{t('settings.login_title_extra', '留空则使用站点名称')}</Text>}>
        <Input placeholder={t('settings.login_title_placeholder', '例如：Tkeapi')} />
      </Form.Item>
      <Form.Item
        label={t('settings.login_title_url', '登录页标题链接')}
        name="login_title_url"
        extra={<Text type="secondary">{t('settings.login_title_url_extra', '配置后标题和 Logo 可点击跳转；留空则使用「控制台 Logo 标题链接」')}</Text>}
      >
        <Input placeholder={t('settings.login_title_url_placeholder', '留空则使用控制台 Logo 标题链接')} />
      </Form.Item>
      <Form.Item label={t('settings.login_subtitle', '登录页副标题')} name="login_subtitle" extra={<Text type="secondary">{t('settings.login_subtitle_extra', '留空则使用默认文字')}</Text>}>
        <Input placeholder={t('settings.login_subtitle_placeholder', '例如：Next-gen LLM API Gateway')} />
      </Form.Item>
      <Form.Item label={t('settings.login_style', '登录页风格')} name="login_style" extra={<Text type="secondary">{t('settings.login_style_extra', '经典居中将表单直接居中；左右风格为双栏布局')}</Text>}>
        <LoginStyleSelector />
      </Form.Item>

      <Form.Item noStyle shouldUpdate={(prevValues, currentValues) => prevValues.login_style !== currentValues.login_style}>
        {({ getFieldValue }) => {
          const style = getFieldValue('login_style') || 'split';
          if (style !== 'split') return null;
          return (
            <Form.Item 
              label={t('settings.login_quote', '左下角广告语')} 
              name="login_quote" 
              extra={<Text type="secondary">{t('settings.login_quote_extra', '左右风格左侧宣传语，留空使用系统默认')}</Text>}
            >
              <Input.TextArea rows={2} placeholder={t('settings.login_quote_placeholder', '配置登录页左侧大背景底部所展示的宣传语')} />
            </Form.Item>
          );
        }}
      </Form.Item>

      <Divider style={{ margin: '16px 0 12px' }}>{t('settings.login_methods_divider', '第三方与登录方式')}</Divider>

      <Form.Item label={t('settings.enable_username_login')}>
        <Space wrap size={10}>
          <Form.Item name={['login', 'enable_username_login']} valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
          <Form.Item
            noStyle
            shouldUpdate={(prev, curr) =>
              prev?.login?.enable_username_login !== curr?.login?.enable_username_login ||
              prev?.registration?.enable_username_registration !== curr?.registration?.enable_username_registration
            }
          >
            {({ getFieldValue }) => {
              const loginOn = getFieldValue(['login', 'enable_username_login']) === true;
              const regOn = getFieldValue(['registration', 'enable_username_registration']) === true;
              if (loginOn || !regOn) return null;
              return (
                <Space size={6} wrap>
                  <Tag color="blue" style={{ marginInlineEnd: 0 }}>
                    {t('settings.username_login_kept_by_reg', '已开启用户名注册，为防新用户无法登录将自动保持可用')}
                  </Tag>
                  <Button
                    type="link"
                    size="small"
                    style={{ padding: 0, height: 'auto' }}
                    onClick={() => {
                      setBasicSubTab('registration');
                      navigate(`/${adminPath}/settings?tab=basic&subtab=registration`, { replace: true });
                    }}
                  >
                    {t('settings.goto_registration_settings', '前往注册设置')}
                  </Button>
                </Space>
              );
            }}
          </Form.Item>
        </Space>
      </Form.Item>
      <Form.Item label={t('settings.enable_mobile_login')}
        extra={<Text type="secondary">{t('settings.login_hint_sms')}，<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} /></Text>}>
        <Form.Item name={['login', 'enable_mobile_login']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.enable_email_login')}
        extra={<Text type="secondary">{t('settings.login_hint_email')}，<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} /></Text>}>
        <Form.Item name={['login', 'enable_email_login']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.enable_wechat_login')}
        extra={<Text type="secondary">{t('settings.login_hint_oauth')}，<GoLink to={`/${adminPath}/oauth-settings`} text={t('settings.goto_settings')} /></Text>}>
        <Form.Item name={['login', 'enable_wechat_login']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.enable_google_login')}
        extra={<Text type="secondary">{t('settings.login_hint_oauth')}，<GoLink to={`/${adminPath}/oauth-settings`} text={t('settings.goto_settings')} /></Text>}>
        <Form.Item name={['login', 'enable_google_login']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>

      <Divider style={{ margin: '18px 0 12px' }}>{t('settings.password_recovery_divider', '找回密码')}</Divider>
      <Text type="secondary" style={{ display: 'block', marginBottom: 12, fontSize: 12 }}>
        {t(
          'settings.password_recovery_section_desc',
          '开启至少一种方式后，用户端登录窗口将展示「找回密码」入口；全部关闭时自动隐藏入口并关闭对应接口服务。',
        )}
      </Text>
      <Form.Item
        label={t('settings.enable_mobile_password_recovery', '手机号找回密码')}
        extra={
          <Text type="secondary">
            {t('settings.login_hint_sms')}，<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} />
          </Text>
        }
      >
        <Form.Item name={['login', 'enable_mobile_password_recovery']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item
        label={t('settings.enable_email_password_recovery', '邮箱找回密码')}
        extra={
          <Text type="secondary">
            {t('settings.login_hint_email')}，<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} />
          </Text>
        }
      >
        <Form.Item name={['login', 'enable_email_password_recovery']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item
        label={t('settings.enable_totp_password_recovery', '绑定的 2FA 找回密码')}
        extra={
          <Text type="secondary">
            {t(
              'settings.password_recovery_totp_hint',
              '开启后，已绑定并启用两步验证的普通用户可通过账号与 6 位动态口令或备用恢复代码自助重置密码；需先在「站点安全」启用用户端两步验证',
            )}
            ，
            <Button
              type="link"
              size="small"
              style={{ padding: 0, height: 'auto' }}
              onClick={() => {
                setBasicSubTab('security');
                navigate(`/${adminPath}/settings?tab=basic&subtab=security`, { replace: true });
              }}
            >
              {t('settings.goto_settings')}
            </Button>
          </Text>
        }
      >
        <Space wrap size={10}>
          <Form.Item name={['login', 'enable_totp_password_recovery']} valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
          <Form.Item
            noStyle
            shouldUpdate={(prev, curr) =>
              prev?.login?.enable_totp !== curr?.login?.enable_totp ||
              prev?.login?.enable_totp_password_recovery !== curr?.login?.enable_totp_password_recovery
            }
          >
            {({ getFieldValue }) => {
              const totpEnabled = getFieldValue(['login', 'enable_totp']) === true;
              const totpRecovery = getFieldValue(['login', 'enable_totp_password_recovery']) === true;
              if (!totpRecovery || totpEnabled) return null;
              return (
                <Tag color="warning" style={{ marginInlineEnd: 0 }}>
                  {t('settings.password_recovery_totp_need_enable', '当前用户端 2FA 未启用，开启后生效')}
                </Tag>
              );
            }}
          </Form.Item>
        </Space>
      </Form.Item>
    </div>
  );

  const registrationSettingsContent = (
    <div style={{ maxWidth: 680 }}>
      <Form.Item label={t('settings.enable_username_reg')}>
        <Form.Item name={['registration', 'enable_username_registration']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.enable_email_reg')}
        extra={<Text type="secondary">{t('settings.login_hint_email')}，<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} /></Text>}>
        <Form.Item name={['registration', 'enable_email_registration']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.enable_mobile_registration')}
        extra={<Text type="secondary">{t('settings.login_hint_sms')}，<GoLink to={`/${adminPath}/message-notification`} text={t('settings.goto_settings')} /></Text>}>
        <Form.Item name={['registration', 'enable_mobile_registration']} valuePropName="checked" noStyle>
          <Switch />
        </Form.Item>
      </Form.Item>
      <Form.Item label={t('settings.enable_wechat_registration')}
        extra={<Text type="secondary">{t('settings.login_hint_oauth')}，<GoLink to={`/${adminPath}/oauth-settings`} text={t('settings.goto_settings')} /></Text>}>
        <Space wrap size={10}>
          <Form.Item name={['registration', 'enable_wechat_registration']} valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
          <Form.Item
            noStyle
            shouldUpdate={(prev, curr) =>
              prev?.login?.enable_wechat_login !== curr?.login?.enable_wechat_login ||
              prev?.registration?.enable_wechat_registration !== curr?.registration?.enable_wechat_registration
            }
          >
            {({ getFieldValue }) => {
              const regOn = getFieldValue(['registration', 'enable_wechat_registration']) === true;
              const loginOn = getFieldValue(['login', 'enable_wechat_login']) === true;
              if (!regOn || loginOn) return null;
              return (
                <Space size={6} wrap>
                  <Tag color="warning" style={{ marginInlineEnd: 0 }}>
                    {t('settings.wechat_reg_need_login', '需先在「登录设置」开启微信授权登录')}
                  </Tag>
                  <Button
                    type="link"
                    size="small"
                    style={{ padding: 0, height: 'auto' }}
                    onClick={() => {
                      setBasicSubTab('login');
                      navigate(`/${adminPath}/settings?tab=basic&subtab=login`, { replace: true });
                    }}
                  >
                    {t('settings.goto_login_settings', '前往登录设置')}
                  </Button>
                </Space>
              );
            }}
          </Form.Item>
        </Space>
      </Form.Item>
      <Form.Item label={t('settings.enable_google_registration')}
        extra={<Text type="secondary">{t('settings.login_hint_oauth')}，<GoLink to={`/${adminPath}/oauth-settings`} text={t('settings.goto_settings')} /></Text>}>
        <Space wrap size={10}>
          <Form.Item name={['registration', 'enable_google_registration']} valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
          <Form.Item
            noStyle
            shouldUpdate={(prev, curr) =>
              prev?.login?.enable_google_login !== curr?.login?.enable_google_login ||
              prev?.registration?.enable_google_registration !== curr?.registration?.enable_google_registration
            }
          >
            {({ getFieldValue }) => {
              const regOn = getFieldValue(['registration', 'enable_google_registration']) === true;
              const loginOn = getFieldValue(['login', 'enable_google_login']) === true;
              if (!regOn || loginOn) return null;
              return (
                <Space size={6} wrap>
                  <Tag color="warning" style={{ marginInlineEnd: 0 }}>
                    {t('settings.google_reg_need_login', '需先在「登录设置」开启谷歌授权登录')}
                  </Tag>
                  <Button
                    type="link"
                    size="small"
                    style={{ padding: 0, height: 'auto' }}
                    onClick={() => {
                      setBasicSubTab('login');
                      navigate(`/${adminPath}/settings?tab=basic&subtab=login`, { replace: true });
                    }}
                  >
                    {t('settings.goto_login_settings', '前往登录设置')}
                  </Button>
                </Space>
              );
            }}
          </Form.Item>
        </Space>
      </Form.Item>
      <Form.Item
        label={t('settings.max_accounts_per_email')}
        name={['registration', 'max_accounts_per_email']}
        extra={<Text type="secondary">{t('settings.max_accounts_per_contact_hint')}</Text>}
      >
        <InputNumber min={1} max={99} precision={0} style={{ width: 160 }} />
      </Form.Item>
      <Form.Item
        label={t('settings.max_accounts_per_mobile')}
        name={['registration', 'max_accounts_per_mobile']}
        extra={<Text type="secondary">{t('settings.max_accounts_per_contact_hint')}</Text>}
      >
        <InputNumber min={1} max={99} precision={0} style={{ width: 160 }} />
      </Form.Item>
      <Form.Item
        label={t('settings.max_accounts_per_wechat')}
        name={['registration', 'max_accounts_per_wechat']}
        extra={<Text type="secondary">{t('settings.max_accounts_per_contact_hint')}</Text>}
      >
        <InputNumber min={1} max={99} precision={0} style={{ width: 160 }} />
      </Form.Item>
    </div>
  );

  const handleFillDefaultAgreements = (target: 'all' | 'zh' | 'en' | 'tos_zh' | 'tos_en' | 'privacy_zh' | 'privacy_en') => {
    const current = form.getFieldValue('agreement') || {};
    let updated = { ...current };
    if (target === 'all') {
      updated = {
        ...updated,
        tos_mode: 'text',
        tos_content: DEFAULT_TOS_ZH,
        privacy_mode: 'text',
        privacy_content: DEFAULT_PRIVACY_ZH,
        tos_mode_en: 'text',
        tos_content_en: DEFAULT_TOS_EN,
        privacy_mode_en: 'text',
        privacy_content_en: DEFAULT_PRIVACY_EN,
        tos_enabled: true,
        privacy_enabled: true,
      };
    } else if (target === 'zh') {
      updated.tos_mode = 'text';
      updated.tos_content = DEFAULT_TOS_ZH;
      updated.privacy_mode = 'text';
      updated.privacy_content = DEFAULT_PRIVACY_ZH;
    } else if (target === 'en') {
      updated.tos_mode_en = 'text';
      updated.tos_content_en = DEFAULT_TOS_EN;
      updated.privacy_mode_en = 'text';
      updated.privacy_content_en = DEFAULT_PRIVACY_EN;
    } else if (target === 'tos_zh') {
      updated.tos_mode = 'text';
      updated.tos_content = DEFAULT_TOS_ZH;
    } else if (target === 'tos_en') {
      updated.tos_mode_en = 'text';
      updated.tos_content_en = DEFAULT_TOS_EN;
    } else if (target === 'privacy_zh') {
      updated.privacy_mode = 'text';
      updated.privacy_content = DEFAULT_PRIVACY_ZH;
    } else if (target === 'privacy_en') {
      updated.privacy_mode_en = 'text';
      updated.privacy_content_en = DEFAULT_PRIVACY_EN;
    }
    form.setFieldsValue({ agreement: updated });
    message.success(t('settings.agreement_preset_filled', '已填入标准预设协议内容'));
  };

  const handlePreviewAgreement = async (type: 'tos' | 'privacy', lang: 'zh' | 'en') => {
    if (loading || previewingKey) return;

    const agreementValues = form.getFieldValue('agreement') || {};
    const modeKey = type === 'tos'
      ? (lang === 'en' ? 'tos_mode_en' : 'tos_mode')
      : (lang === 'en' ? 'privacy_mode_en' : 'privacy_mode');
    const linkKey = type === 'tos'
      ? (lang === 'en' ? 'tos_link_en' : 'tos_link')
      : (lang === 'en' ? 'privacy_link_en' : 'privacy_link');
    const fallbackLinkKey = type === 'tos' ? 'tos_link' : 'privacy_link';

    const mode = agreementValues[modeKey] || 'text';

    let targetUrl = '';

    if (mode === 'link') {
      let link = String(agreementValues[linkKey] || '').trim();
      if (!link && lang === 'en') {
        link = String(agreementValues[fallbackLinkKey] || '').trim();
      }
      if (!link) {
        message.warning(lang === 'en' ? 'Please enter a link URL first' : t('settings.agreement_enter_link_first', '请先填写链接地址'));
        return;
      }
      targetUrl = link;
      if (!/^https?:\/\//i.test(targetUrl) && !targetUrl.startsWith('/')) {
        targetUrl = `https://${targetUrl}`;
      }
    } else {
      if (lang === 'en') {
        targetUrl = type === 'tos' ? '/legal/terms_en.html' : '/legal/privacy_en.html';
      } else {
        targetUrl = type === 'tos' ? '/legal/terms.html' : '/legal/privacy.html';
      }
    }

    const key = `${type}_${lang}`;
    setPreviewingKey(key);

    try {
      const ok = await handleSave();
      if (ok) {
        // 如果是本地静态页面预览，添加随机时间戳参数，强制击穿浏览器及所有网关代理缓存
        const previewUrl = targetUrl.startsWith('/legal')
          ? `${targetUrl}?_t=${Date.now()}`
          : targetUrl;
        window.open(previewUrl, '_blank');
      }
    } finally {
      setPreviewingKey(null);
    }
  };

  const agreementSettingsContent = (
    <div style={{ maxWidth: 780 }}>
      <Alert
        message={t('settings.agreement_preset_alert_title', '预设协议说明')}
        description={t('settings.agreement_preset_alert_desc', '系统内置契合 AI 模型中继分发、API 令牌调度、创作中心与计费审计的标准中英文《服务条款》和《隐私协议》。无需修改即可直接使用；您也可以点击下方按钮一键填入或重置为预设模板。')}
        type="info"
        showIcon
        style={{ marginBottom: 16 }}
        action={
          <Button size="small" type="primary" ghost onClick={() => handleFillDefaultAgreements('all')}>
            {t('settings.agreement_fill_all_btn', '一键填入全套预设模板')}
          </Button>
        }
      />

      <div style={{ display: 'flex', gap: 32, marginBottom: 16 }}>
        <Form.Item label={t('settings.agreement_enable_tos', '启用服务条款')} style={{ marginBottom: 0 }}>
          <Form.Item name={['agreement', 'tos_enabled']} valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
        </Form.Item>
        <Form.Item label={t('settings.agreement_enable_privacy', '启用隐私协议')} style={{ marginBottom: 0 }}>
          <Form.Item name={['agreement', 'privacy_enabled']} valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
        </Form.Item>
      </div>

      <Tabs 
        defaultActiveKey="zh"
        tabBarExtraContent={
          <Space>
            <Button size="small" onClick={() => handleFillDefaultAgreements('zh')}>{t('settings.agreement_fill_zh_btn', '填入中文预设模板')}</Button>
            <Button size="small" onClick={() => handleFillDefaultAgreements('en')}>Fill English Presets</Button>
          </Space>
        }
      >
        <Tabs.TabPane tab={t('settings.agreement_tab_zh', '简体中文 (默认)')} key="zh">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
            <Text strong style={{ fontSize: 13 }}>{t('settings.agreement_tos_heading', '服务条款 (Terms of Service)')}</Text>
            <Button size="small" type="link" style={{ padding: 0 }} onClick={() => handleFillDefaultAgreements('tos_zh')}>
              {t('settings.agreement_fill_preset_tos', '填入预设服务条款')}
            </Button>
          </div>
          <Form.Item label={t('settings.agreement_display_mode', '显示方式')}>
            <Space size="middle" wrap>
              <Form.Item name={['agreement', 'tos_mode']} noStyle>
                <Radio.Group buttonStyle="solid">
                  <Radio.Button value="text">{t('settings.agreement_mode_richtext', '站内富文本 (默认)')}</Radio.Button>
                  <Radio.Button value="link">{t('settings.agreement_mode_link', '网页链接')}</Radio.Button>
                </Radio.Group>
              </Form.Item>
              <Button
                icon={<EyeOutlined />}
                loading={previewingKey === 'tos_zh'}
                disabled={loading && previewingKey !== 'tos_zh'}
                onClick={() => handlePreviewAgreement('tos', 'zh')}
              >
                {t('settings.preview', '预览')}
              </Button>
            </Space>
          </Form.Item>
          <Form.Item noStyle dependencies={[['agreement', 'tos_mode']]}>
            {({ getFieldValue }) => getFieldValue(['agreement', 'tos_mode']) === 'link' ? (
              <Form.Item label={t('settings.agreement_link_url', '链接地址')} name={['agreement', 'tos_link']}>
                <Input placeholder="https://example.com/terms" />
              </Form.Item>
            ) : (
              <Form.Item label={t('settings.agreement_tos_content', '条款内容')} name={['agreement', 'tos_content']}>
                <ReactQuill theme="snow" style={{ height: 260, marginBottom: 48, backgroundColor: 'var(--ant-color-bg-container)', color: 'var(--ant-color-text)' }} />
              </Form.Item>
            )}
          </Form.Item>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 24, marginBottom: 8 }}>
            <Text strong style={{ fontSize: 13 }}>{t('settings.agreement_privacy_heading', '隐私协议 (Privacy Policy)')}</Text>
            <Button size="small" type="link" style={{ padding: 0 }} onClick={() => handleFillDefaultAgreements('privacy_zh')}>
              {t('settings.agreement_fill_preset_privacy', '填入预设隐私协议')}
            </Button>
          </div>
          <Form.Item label={t('settings.agreement_display_mode', '显示方式')}>
            <Space size="middle" wrap>
              <Form.Item name={['agreement', 'privacy_mode']} noStyle>
                <Radio.Group buttonStyle="solid">
                  <Radio.Button value="text">{t('settings.agreement_mode_richtext', '站内富文本 (默认)')}</Radio.Button>
                  <Radio.Button value="link">{t('settings.agreement_mode_link', '网页链接')}</Radio.Button>
                </Radio.Group>
              </Form.Item>
              <Button
                icon={<EyeOutlined />}
                loading={previewingKey === 'privacy_zh'}
                disabled={loading && previewingKey !== 'privacy_zh'}
                onClick={() => handlePreviewAgreement('privacy', 'zh')}
              >
                {t('settings.preview', '预览')}
              </Button>
            </Space>
          </Form.Item>
          <Form.Item noStyle dependencies={[['agreement', 'privacy_mode']]}>
            {({ getFieldValue }) => getFieldValue(['agreement', 'privacy_mode']) === 'link' ? (
              <Form.Item label={t('settings.agreement_link_url', '链接地址')} name={['agreement', 'privacy_link']}>
                <Input placeholder="https://example.com/privacy" />
              </Form.Item>
            ) : (
              <Form.Item label={t('settings.agreement_privacy_content', '协议内容')} name={['agreement', 'privacy_content']}>
                <ReactQuill theme="snow" style={{ height: 260, marginBottom: 48, backgroundColor: 'var(--ant-color-bg-container)', color: 'var(--ant-color-text)' }} />
              </Form.Item>
            )}
          </Form.Item>
        </Tabs.TabPane>

        <Tabs.TabPane tab="English" key="en">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
            <Text strong style={{ fontSize: 13 }}>Terms of Service</Text>
            <Button size="small" type="link" style={{ padding: 0 }} onClick={() => handleFillDefaultAgreements('tos_en')}>
              Fill Preset Terms
            </Button>
          </div>
          <Form.Item label="Display Mode">
            <Space size="middle" wrap>
              <Form.Item name={['agreement', 'tos_mode_en']} noStyle>
                <Radio.Group buttonStyle="solid">
                  <Radio.Button value="text">Rich Text (Default)</Radio.Button>
                  <Radio.Button value="link">Link URL</Radio.Button>
                </Radio.Group>
              </Form.Item>
              <Button
                icon={<EyeOutlined />}
                loading={previewingKey === 'tos_en'}
                disabled={loading && previewingKey !== 'tos_en'}
                onClick={() => handlePreviewAgreement('tos', 'en')}
              >
                Preview
              </Button>
            </Space>
          </Form.Item>
          <Form.Item noStyle dependencies={[['agreement', 'tos_mode_en']]}>
            {({ getFieldValue }) => getFieldValue(['agreement', 'tos_mode_en']) === 'link' ? (
              <Form.Item label="Link URL (English)" name={['agreement', 'tos_link_en']}>
                <Input placeholder="https://example.com/en/terms" />
              </Form.Item>
            ) : (
              <Form.Item label="Content (English)" name={['agreement', 'tos_content_en']}>
                <ReactQuill theme="snow" style={{ height: 260, marginBottom: 48, backgroundColor: 'var(--ant-color-bg-container)', color: 'var(--ant-color-text)' }} />
              </Form.Item>
            )}
          </Form.Item>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 24, marginBottom: 8 }}>
            <Text strong style={{ fontSize: 13 }}>Privacy Policy</Text>
            <Button size="small" type="link" style={{ padding: 0 }} onClick={() => handleFillDefaultAgreements('privacy_en')}>
              Fill Preset Privacy Policy
            </Button>
          </div>
          <Form.Item label="Display Mode">
            <Space size="middle" wrap>
              <Form.Item name={['agreement', 'privacy_mode_en']} noStyle>
                <Radio.Group buttonStyle="solid">
                  <Radio.Button value="text">Rich Text (Default)</Radio.Button>
                  <Radio.Button value="link">Link URL</Radio.Button>
                </Radio.Group>
              </Form.Item>
              <Button
                icon={<EyeOutlined />}
                loading={previewingKey === 'privacy_en'}
                disabled={loading && previewingKey !== 'privacy_en'}
                onClick={() => handlePreviewAgreement('privacy', 'en')}
              >
                Preview
              </Button>
            </Space>
          </Form.Item>
          <Form.Item noStyle dependencies={[['agreement', 'privacy_mode_en']]}>
            {({ getFieldValue }) => getFieldValue(['agreement', 'privacy_mode_en']) === 'link' ? (
              <Form.Item label="Link URL (English)" name={['agreement', 'privacy_link_en']}>
                <Input placeholder="https://example.com/en/privacy" />
              </Form.Item>
            ) : (
              <Form.Item label="Content (English)" name={['agreement', 'privacy_content_en']}>
                <ReactQuill theme="snow" style={{ height: 260, marginBottom: 48, backgroundColor: 'var(--ant-color-bg-container)', color: 'var(--ant-color-text)' }} />
              </Form.Item>
            )}
          </Form.Item>
        </Tabs.TabPane>
      </Tabs>
    </div>
  );

  const moveItem = (index: number, direction: 'up' | 'down') => {
    const newItems = [...menuItems];
    const targetIndex = direction === 'up' ? index - 1 : index + 1;
    if (targetIndex < 0 || targetIndex >= newItems.length) return;
    
    // Swap
    const temp = newItems[index];
    newItems[index] = newItems[targetIndex];
    newItems[targetIndex] = temp;
    
    setMenuItems(newItems);
  };

  const updateItem = (index: number, field: string, value: any) => {
    const newItems = [...menuItems];
    newItems[index] = {
      ...newItems[index],
      [field]: value
    };
    setMenuItems(newItems);
  };

  const menuSettingsContent = loadingMenu ? (
    <div style={{ textAlign: 'center', padding: '60px 0' }}>
      <Spin size="large" tip={t('settings.menu_loading', '正在加载菜单配置...')} />
    </div>
  ) : (
    <div style={{ width: '100%', overflowX: 'auto' }}>
      <div style={{ marginBottom: 16 }}>
        <Alert
          message={t('settings.menu_alert_title', '菜单配置说明')}
          description={t('settings.menu_alert_desc', '在此配置用户使用端（左侧菜单栏）中各个菜单的显示顺序、启用状态以及针对不同会员等级/用户组的访问可见权限。')}
          type="info"
          showIcon
        />
      </div>
      <Table
        dataSource={menuItems}
        rowKey="key"
        pagination={false}
        size="middle"
        columns={[
          {
            title: t('settings.menu_col_order', '顺序'),
            key: 'sort',
            width: 100,
            align: 'center',
            render: (_, __, index) => (
              <Space size="small">
                <Button
                  size="small"
                  icon={<Icons.ArrowUpOutlined />}
                  disabled={index === 0}
                  onClick={() => moveItem(index, 'up')}
                />
                <Button
                  size="small"
                  icon={<Icons.ArrowDownOutlined />}
                  disabled={index === menuItems.length - 1}
                  onClick={() => moveItem(index, 'down')}
                />
              </Space>
            ),
          },
          {
            title: t('settings.menu_col_icon_path', '菜单图标 & 路径'),
            key: 'icon_path',
            width: 200,
            render: (_, record) => {
              const IconComp = (Icons as any)[record.icon];
              return (
                <Space direction="vertical" size={2}>
                  <Space>
                    {IconComp ? <IconComp style={{ fontSize: '18px', color: '#1677ff' }} /> : <Icons.MenuOutlined style={{ fontSize: '18px' }} />}
                    <Text strong>{record.key}</Text>
                  </Space>
                  <Text type="secondary" style={{ fontSize: '12px' }}>
                    {t('settings.menu_icon_class_prefix', '图标类名:')} {record.icon}
                  </Text>
                </Space>
              );
            },
          },
          {
            title: t('settings.menu_col_label_zh', '中文名称 (Zh)'),
            dataIndex: 'label_zh',
            key: 'label_zh',
            width: 180,
            render: (text, _, index) => (
              <Input
                value={text}
                onChange={(e) => updateItem(index, 'label_zh', e.target.value)}
                placeholder={t('settings.menu_label_zh_placeholder', '中文名称')}
              />
            ),
          },
          {
            title: t('settings.menu_col_label_en', '英文名称 (En)'),
            dataIndex: 'label_en',
            key: 'label_en',
            width: 180,
            render: (text, _, index) => (
              <Input
                value={text}
                onChange={(e) => updateItem(index, 'label_en', e.target.value)}
                placeholder={t('settings.menu_label_en_placeholder', '英文名称')}
              />
            ),
          },
          {
            title: t('settings.menu_col_enabled', '启用状态'),
            dataIndex: 'enabled',
            key: 'enabled',
            width: 100,
            align: 'center',
            render: (checked, _, index) => (
              <Switch
                checked={checked}
                onChange={(val) => updateItem(index, 'enabled', val)}
              />
            ),
          },
          {
            title: t('settings.menu_col_allowed_levels', '可见等级权限'),
            dataIndex: 'allowed_levels',
            key: 'allowed_levels',
            render: (value, _, index) => {
              const selectedKeys = value === 'all' ? ['all'] : (value ? value.split(',') : []);
              return (
                <Select
                  mode="multiple"
                  style={{ width: '100%', minWidth: 200 }}
                  placeholder={t('settings.menu_allowed_levels_placeholder', '选择可见等级，为空则不可见')}
                  value={selectedKeys}
                  onChange={(vals: string[]) => {
                    if (vals.includes('all')) {
                      if (vals[vals.length - 1] === 'all') {
                        updateItem(index, 'allowed_levels', 'all');
                      } else {
                        const filtered = vals.filter((v: string) => v !== 'all');
                        updateItem(index, 'allowed_levels', filtered.join(','));
                      }
                    } else {
                      updateItem(index, 'allowed_levels', vals.join(','));
                    }
                  }}
                  options={[
                    { label: t('settings.menu_all_levels', '全部会员等级'), value: 'all' },
                    ...userLevels.map((lv) => ({
                      label: `${lv.name} (ULID: ${lv.id})`,
                      value: lv.id.toString(),
                    })),
                  ]}
                />
              );
            },
          },
        ]}
      />
    </div>
  );

  const dataCleanupContent = (
    <div style={{ maxWidth: 760 }}>
      <Alert
        type="info"
        showIcon
        style={{ marginBottom: 14 }}
        message={
          <span>
            {t('settings.cleanup_alert_prefix', '均按系统时区自然日零点整天对齐执行：详情清理只清空热表与归档表的请求/响应报文（保留日志行与计费明细）；错误清理从热表与归档表中彻底删除超期已结案的非 200 错误行。历史日志冷归档保留天数与定时任务请前往')}{' '}
            {canViewAdminPlugin(user, 'logs_archive') ? (
              <GoLink to={`/${settings?.site?.admin_path || 'admin1688'}/plugins/logs_archive/config#archive_overview`} text={t('settings.cleanup_archive_plugin_link', '归档日志插件（归档概览与策略）')} />
            ) : (
              <Text strong>{t('settings.cleanup_archive_plugin_link', '归档日志插件（归档概览与策略）')}</Text>
            )}{' '}
            {t('settings.cleanup_alert_suffix', '配置。')}
          </span>
        }
      />

      <div style={{ marginBottom: 12 }}>
        <Text strong style={{ fontSize: 13, display: 'block', marginBottom: 4 }}>{t('settings.cleanup_policy_title', '数据与日志清理策略')}</Text>
        <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 8 }}>
          {t('settings.cleanup_policy_desc', '控制日志报文详情以及错误记录的保留天数（按自然日整天计算），0 代表永不清理。')}
        </Text>
      </div>

      <Row gutter={16}>
        <Col xs={24} sm={12}>
          <Form.Item
            label={t('settings.log_retention_days', '日志详情保留天数')}
            name={['log_cleanup', 'log_retention_days']}
            extra={<Text type="secondary">{t('settings.log_retention_days_extra', '0 永不清理，默认 30（仅清空报文，保留日志行）')}</Text>}
          >
            <InputNumber min={0} max={3650} style={{ width: '100%' }} addonAfter={t('settings.unit_days', '天')} placeholder="30" />
          </Form.Item>
        </Col>
        <Col xs={24} sm={12}>
          <Form.Item
            label={t('settings.error_log_retention_days', '错误日志保留天数')}
            name={['log_cleanup', 'error_log_retention_days']}
            extra={<Text type="secondary">{t('settings.error_log_retention_days_extra', '0 永不清理（彻底删除已结案非 200 错误行）')}</Text>}
          >
            <InputNumber min={0} max={3650} style={{ width: '100%' }} addonAfter={t('settings.unit_days', '天')} placeholder="0" />
          </Form.Item>
        </Col>
      </Row>

      <Divider style={{ margin: '14px 0 16px' }} />

      <div style={{ marginBottom: 16 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', flexWrap: 'wrap', gap: 8, marginBottom: 12 }}>
          <div>
            <Text strong style={{ fontSize: 13, display: 'block', marginBottom: 2 }}>{t('settings.cron_schedule_title', '定时任务错峰调度与运维')}</Text>
            <Text type="secondary" style={{ fontSize: 12 }}>
              {t('settings.cron_schedule_desc', '支持按业务高峰期自定义任务触发时间与周期，保存后即刻热生效，无需重启服务。')}
            </Text>
          </div>
          <Popconfirm
            title={t('settings.maintenance_confirm_title', '立即执行系统维护？')}
            description={t('settings.maintenance_confirm_desc', '将立即在后台异步执行一次全量定时任务维护（用量统计、日志清理、错误清理、冷行归档及临时存储清理）。')}
            onConfirm={handleTriggerMaintenance}
            okText={t('settings.maintenance_confirm_ok', '确定执行')}
            cancelText={t('common.cancel', '取消')}
          >
            <Button size="small" loading={maintaining}>
              {t('settings.maintenance_trigger_btn', '立即执行一次系统维护')}
            </Button>
          </Popconfirm>
        </div>

        <Row gutter={[16, 16]}>
          <Col xs={24} sm={12}>
            <Form.Item
              label={t('settings.daily_stats_time', '每日用量增量统计时间')}
              extra={<Text type="secondary">{t('settings.daily_stats_time_extra', '基于系统时区执行，默认 01:00（自动增量同步汇总前3天数据）')}</Text>}
            >
              <ScheduledTimePicker form={form} hourField="daily_stats_hour" minuteField="daily_stats_minute" />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item
              label={t('settings.clean_time', '日志详情大字段清理时间')}
              extra={<Text type="secondary">{t('settings.clean_time_extra', '基于系统时区执行，默认 02:30（清空超期日志请求/响应大字段）')}</Text>}
            >
              <ScheduledTimePicker form={form} hourField="clean_hour" minuteField="clean_minute" />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item
              label={t('settings.error_clean_time', '超期错误日志清理时间')}
              extra={<Text type="secondary">{t('settings.error_clean_time_extra', '基于系统时区执行，默认 04:00（彻底删除已结案超期非200错误）')}</Text>}
            >
              <ScheduledTimePicker form={form} hourField="error_clean_hour" minuteField="error_clean_minute" />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item
              label={t('settings.storage_clean_time', '临时存储与插件日志清理时间')}
              extra={<Text type="secondary">{t('settings.storage_clean_time_extra', '基于系统时区执行，默认 04:30（清理过期对象存储临时文件与插件日志）')}</Text>}
            >
              <ScheduledTimePicker form={form} hourField="storage_clean_hour" minuteField="storage_clean_minute" />
            </Form.Item>
          </Col>
        </Row>
      </div>

      <Divider style={{ margin: '14px 0 16px' }} />

      <div style={{ marginBottom: 16 }}>
        <Text strong style={{ fontSize: 13, display: 'block', marginBottom: 4 }}>{t('settings.manual_sync_title', '历史使用数据每日统计校准与补录')}</Text>
        <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 8 }}>
          {t('settings.manual_sync_desc', '每天站点运营时区 00:00 自动增量同步历史日志到汇总表。若发现特定日期统计有偏差或需补录，可手动触发后台异步校准。')}
        </Text>
        <Space wrap>
          <DatePicker.RangePicker
            style={{ width: 260 }}
            value={syncDates}
            onChange={(val) => setSyncDates(val ? [val[0], val[1]] : [null, null])}
            disabledDate={(current) => current && current > dayjs().endOf('day')}
            placeholder={[t('settings.sync_start_date', '开始日期'), t('settings.sync_end_date', '结束日期')]}
          />
          <Button 
            type="primary" 
            onClick={handleManualSync} 
            loading={syncingStats}
            disabled={!syncDates[0] || !syncDates[1]}
          >
            {t('settings.sync_start_btn', '开始同步与校准')}
          </Button>
        </Space>
      </div>
    </div>
  );

  const handleSaveStorage = async (nextStorage: SiteStorageSettingsData) => {
    const updatedSettings = await (request.post('/settings', {
      storage: nextStorage,
    }) as any);
    message.success(t('settings.save_success'));
    updateStoreSettings(updatedSettings);
    setStorageSettings(normalizeSiteStorageSettings(updatedSettings?.storage ?? nextStorage));
  };

  const storageSettingsContent = (
    <SiteStorageListPanel storage={storageSettings} onSave={handleSaveStorage} />
  );

  const dbSettingsContent = (
    <div style={{ maxWidth: 760 }}>
      <Alert
        type="info"
        showIcon
        style={{ marginBottom: 14 }}
        message={t('settings.db_status_alert_title', '当前数据库连接与运行状态（只读）')}
        description={t('settings.db_status_alert_desc', '此处展示系统当前生效的 PostgreSQL 连接与运行状态。采集只读目录与共享内存统计，打开本页或点刷新时查一次，不轮询、不扫业务大表。更改连接请修改 DATABASE_URL 或数据目录 .database_url 后重启。「初始化并清空数据库」会清空全部业务数据，随后与全新安装一样设置超级管理员。')}
      />

      {dbInfoError && (
        <Alert type="warning" showIcon message={dbInfoError} style={{ marginBottom: 12 }} />
      )}

      <Spin spinning={dbInfoLoading && !dbInfo}>
        <Descriptions
          bordered
          size="small"
          column={{ xs: 1, sm: 2, md: 2 }}
          style={{ marginBottom: 16 }}
          labelStyle={{ width: '150px', fontWeight: 500 }}
        >
          <Descriptions.Item label={t('settings.db_type_label', '数据库类型')}>
            <Tag color="blue">PostgreSQL</Tag>
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_host_port_label', '连接地址 (Host:Port)')}>
            <Text code>{form.getFieldValue(['database', 'host']) || 'postgres'}:{form.getFieldValue(['database', 'port']) || 5432}</Text>
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_name_label', '数据库名称')}>
            <Text code>{form.getFieldValue(['database', 'database']) || 'tokensapi'}</Text>
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_username_label', '用户名')}>
            <Text code>{form.getFieldValue(['database', 'username']) || 'tokensapi'}</Text>
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_ssl_label', 'SSL 连接')}>
            {form.getFieldValue(['database', 'ssl_mode']) ? <Tag color="success">{t('settings.enabled', '已开启')}</Tag> : <Tag>{t('settings.not_enabled_open', '未开启')}</Tag>}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_version_label', '数据库版本')}>
            {dbInfo?.server_version || '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_uptime_label', '运行状态 / 运行时长')}>
            {dbInfo?.uptime ? <Tag color="processing">{dbInfo.uptime}</Tag> : '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_started_at_label', '启动时间 (UTC)')}>
            {dbInfo?.started_at_utc || '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_size_label', '数据存储大小')}>
            <Text strong>{dbInfo?.size_pretty || '—'}</Text>
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_table_count_label', '数据表数量')}>
            {dbInfo?.table_count !== undefined ? t('settings.db_tables_unit', '{{count}} 张表', { count: dbInfo.table_count }) : '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_encoding_label', '字符编码')}>
            {dbInfo?.encoding || 'UTF8'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_connections_label', '当前连接 / 上限')}>
            {dbInfo?.backends !== undefined ? `${dbInfo.backends} / ${dbInfo.max_connections}` : '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_cache_hit_label', '缓存命中率')}>
            {typeof dbInfo?.cache_hit_pct === 'number' ? `${dbInfo.cache_hit_pct}%` : '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_xact_label', '事务提交 / 回滚')}>
            {dbInfo?.xact_commit !== undefined
              ? `${Number(dbInfo.xact_commit).toLocaleString()} / ${Number(dbInfo.xact_rollback).toLocaleString()}`
              : '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_deadlocks_label', '死锁次数')}>
            {dbInfo?.deadlocks !== undefined ? Number(dbInfo.deadlocks).toLocaleString() : '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_temp_label', '临时文件占用')}>
            {dbInfo?.temp_pretty || '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_stats_reset_label', '计数起始 (UTC)')}>
            {dbInfo?.stats_reset_utc || '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_process_uptime_label', '站点进程已运行')}>
            {dbInfo?.process_uptime ? <Tag color="processing">{dbInfo.process_uptime}</Tag> : '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_process_started_label', '站点进程启动 (UTC)')}>
            {dbInfo?.process_started_at_utc || '—'}
          </Descriptions.Item>
          <Descriptions.Item label={t('settings.db_pool_label', '应用连接池')} span={2}>
            {dbInfo?.pool_size !== undefined
              ? t('settings.db_pool_summary', '使用中 {{active}}，空闲 {{idle}}，合计 {{total}}', {
                  active: Number(dbInfo.pool_size) - Number(dbInfo.pool_idle || 0),
                  idle: dbInfo.pool_idle,
                  total: dbInfo.pool_size,
                })
              : '—'}
          </Descriptions.Item>
        </Descriptions>
      </Spin>

      <Space wrap style={{ marginBottom: 8 }}>
        <Button onClick={handleVerifyDatabase} loading={dbVerifying}>{t('settings.db_test_conn_btn', '测试数据库连接')}</Button>
        <Button onClick={() => void fetchDbInfo()} loading={dbInfoLoading}>{t('settings.db_refresh_status_btn', '刷新状态')}</Button>
        <Button
          danger
          disabled={resetting}
          onClick={() => {
            resetStartedRef.current = false;
            setResetPhrase('');
            setResetCountdown(null);
            setResetOpen(true);
          }}
        >
          {t('settings.db_reset_btn', '初始化并清空数据库')}
        </Button>
      </Space>
    </div>
  );

  return (
    <Card bordered={false} title={getTitle()} style={{ borderRadius: 12 }}>
      <style>{`
        .settings-compact-form .ant-form-item {
          margin-bottom: 12px;
        }
        .settings-compact-form .ant-form-item-label {
          padding-bottom: 2px;
        }
        .settings-compact-form .ant-form-item-label > label {
          font-size: 13px;
          font-weight: 500;
        }
        .settings-compact-form .ant-form-item-extra {
          font-size: 12px;
          margin-top: 2px;
          line-height: 1.4;
        }
        .settings-compact-form .ant-card-body {
          padding: 16px 20px;
        }
        .settings-compact-form .ant-tabs-nav {
          margin-bottom: 14px;
        }
      `}</style>
      <Form className="settings-compact-form" form={form} layout="vertical" autoComplete="off"
        initialValues={{ database: { db_type: 'postgres', host: 'postgres', port: 5432, database: 'tokensapi', username: 'tokensapi', password: 'tokensapi', ssl_mode: false }, agreement: DEFAULT_AGREEMENT_SETTINGS }}>

        {tab === 'basic' && (
          <Tabs activeKey={basicSubTab} onChange={(k) => {
            setBasicSubTab(k);
            navigate(`/${adminPath}/settings?tab=basic&subtab=${k}`, { replace: true });
          }} items={[
            { key: 'site', label: t('settings.tab_site_info', '站点信息'), children: siteSettingsContent },
            { key: 'login', label: t('settings.tab_login_settings', '登录设置'), children: loginSettingsContent },
            { key: 'registration', label: t('settings.tab_registration_settings', '注册设置'), children: registrationSettingsContent },
            { key: 'agreement', label: t('settings.tab_agreement_settings', '站点协议'), children: agreementSettingsContent },
            { key: 'menu', label: t('settings.tab_menu_settings', '菜单配置'), children: menuSettingsContent },
            { key: 'security', label: t('settings.tab_security_settings', '站点安全'), children: securitySettingsContent },
            { key: 'relay', label: t('settings.tab_relay_settings', '模型调用安全'), children: relaySettingsContent },
          ]} />
        )}


        {tab === 'database' && (
          <Tabs activeKey={dbSubTab} onChange={(k) => {
            setDbSubTab(k);
            navigate(`/${adminPath}/settings?tab=database&subtab=${k}`, { replace: true });
          }} items={[
            { key: 'db', label: t('settings.tab_db_settings', '数据库设置'), children: dbSettingsContent },
            { key: 'storage', label: t('settings.tab_storage_settings', '对象存储设置'), children: storageSettingsContent },
            { key: 'cleanup', label: t('settings.tab_cleanup_settings', '数据清理与定时任务'), children: dataCleanupContent },
          ]} />
        )}

        {!(tab === 'database' && (dbSubTab === 'db' || dbSubTab === 'storage')) && (
          <Form.Item style={{ marginTop: 16 }}>
            <Button type="primary" onClick={handleSave} loading={loading}>{t('common.save')}</Button>
          </Form.Item>
        )}
      </Form>
      <Modal
        title={resetCountdown === null ? t('settings.db_reset_modal_title_confirm', '初始化并清空当前数据库') : t('settings.db_reset_modal_title_countdown', '即将清空当前数据')}
        open={resetOpen}
        onCancel={closeResetModal}
        maskClosable={false}
        closable={!resetting}
        confirmLoading={resetting}
        okText={resetCountdown === null ? t('settings.db_reset_start_countdown_btn', '开始倒计时') : undefined}
        okButtonProps={{
          danger: true,
          disabled: resetPhrase.trim() !== DB_RESET_CONFIRM_TEXT || resetting,
          style: resetCountdown !== null ? { display: 'none' } : undefined,
        }}
        cancelText={t('common.cancel', '取消')}
        cancelButtonProps={{ disabled: resetting }}
        onOk={() => {
          if (resetPhrase.trim() !== DB_RESET_CONFIRM_TEXT) return;
          resetStartedRef.current = false;
          setResetCountdown(DB_RESET_COUNTDOWN_SECS);
        }}
      >
        {resetCountdown === null ? (
          <div>
            <Alert
              type="error"
              showIcon
              style={{ marginBottom: 16 }}
              message={t('settings.db_reset_warning_msg', '此操作会清空当前数据库的全部业务数据（用户、令牌、日志、渠道等），并重建空表结构。')}
              description={t('settings.db_reset_warning_desc', '连接配置不会改变。完成后将进入与全新安装相同的超级管理员设置页。此操作不可撤销。')}
            />
            <div style={{ marginBottom: 8 }}>{t('settings.db_reset_input_prompt', '请输入「{{text}}」以继续：', { text: DB_RESET_CONFIRM_TEXT })}</div>
            <Input
              value={resetPhrase}
              placeholder={DB_RESET_CONFIRM_TEXT}
              onChange={(e) => setResetPhrase(e.target.value)}
              disabled={resetting}
              autoComplete="off"
            />
          </div>
        ) : (
          <div>
            <Alert
              type="warning"
              showIcon
              message={resetting ? t('settings.db_resetting_msg', '正在清空当前数据库…') : t('settings.db_reset_countdown_msg', '将在 {{seconds}} 秒后开始清空当前数据', { seconds: resetCountdown })}
              description={resetting
                ? t('settings.db_resetting_desc', '清空完成后将自动进入全新安装，请设置首个超级管理员。请勿关闭页面。')
                : t('settings.db_reset_countdown_desc', '倒计时期间可点击取消中止。倒计时结束后将真正执行，不可再撤销。')}
            />
          </div>
        )}
      </Modal>
      <SecurityIpModal
        open={securityIpModalConfig.open}
        type={securityIpModalConfig.type}
        mode={securityIpModalConfig.mode}
        initialList={getIpListFromForm(
          securityIpModalConfig.type === 'blacklist' ? 'ip_blacklist_text' : 'ip_whitelist_text'
        )}
        oppositeList={getIpListFromForm(
          securityIpModalConfig.type === 'blacklist' ? 'ip_whitelist_text' : 'ip_blacklist_text'
        )}
        onClose={() => setSecurityIpModalConfig((prev) => ({ ...prev, open: false }))}
        onSave={(newList) => {
          const fieldName =
            securityIpModalConfig.type === 'blacklist' ? 'ip_blacklist_text' : 'ip_whitelist_text';
          form.setFieldsValue({ [fieldName]: newList.join('\n') });
        }}
        onSaveAndApply={async (newList) => {
          const fieldName =
            securityIpModalConfig.type === 'blacklist' ? 'ip_blacklist_text' : 'ip_whitelist_text';
          form.setFieldsValue({ [fieldName]: newList.join('\n') });
          return await handleSave();
        }}
        onSwitchToEdit={() => {
          setSecurityIpModalConfig((prev) => ({ ...prev, mode: 'edit' }));
        }}
      />
      <SecurityEmailModal
        open={securityEmailModalConfig.open}
        mode={securityEmailModalConfig.mode}
        initialList={getEmailWhitelistFromForm()}
        onClose={() => setSecurityEmailModalConfig((prev) => ({ ...prev, open: false }))}
        onSave={(newList) => {
          form.setFieldValue(['registration', 'email_whitelist'], newList);
        }}
        onSaveAndApply={async (newList) => {
          form.setFieldValue(['registration', 'email_whitelist'], newList);
          return await handleSave();
        }}
        onSwitchToEdit={() => {
          setSecurityEmailModalConfig((prev) => ({ ...prev, mode: 'edit' }));
        }}
      />
      {totpModal}
    </Card>
  );
};

export default Settings;
