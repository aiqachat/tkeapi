/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/**
 * 模型广场 - 用户端独立全屏页面
 * 参考 NeuralGrid 设计风格：深色主题 + 左侧筛选 + 模型卡片网格
 */
import React, { useState, useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import { getAnnouncementLabel, getAnnouncementDisplayTime } from '../../../utils/announcement';
import { modelMatchesKeyword } from '../../../utils/modelKeywordMatch';
import {
  parseNotificationPreferences,
  shouldShowWebNotifications,
  maybeShowBrowserPush,
} from '../../../utils/notificationPrefs';
import { Sidebar as SidebarIcon, Terminal } from 'lucide-react';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { ConfigProvider, theme, Input, Checkbox, Avatar, Dropdown, Empty, Tooltip, Popover, Button, Layout, Grid, Result, Descriptions, Tag, Breadcrumb, Badge, List, message, Switch, Skeleton, Spin } from 'antd';
import {
  RocketOutlined, CompassOutlined, SearchOutlined, ArrowLeftOutlined, AppstoreOutlined,
  MessageOutlined, PictureOutlined, VideoCameraOutlined,
  AudioOutlined, CodeOutlined, ApiOutlined, ShopOutlined,
  FilterOutlined, SortAscendingOutlined, MenuOutlined, CloseOutlined,
  DashboardOutlined, WalletOutlined, LogoutOutlined, MenuUnfoldOutlined, MenuFoldOutlined,
  LockOutlined, InfoCircleOutlined, UnorderedListOutlined, GlobalOutlined, BellOutlined, ScheduleOutlined,
  CopyOutlined, DollarOutlined, SettingOutlined, UserSwitchOutlined, DownOutlined, CheckOutlined
} from '@ant-design/icons';

const { Header, Sider, Content } = Layout;
const { useBreakpoint } = Grid;
import request from '../../../utils/request';
import { setLobeIconVersions, withLobeIconVersion } from '../../../components/SmartSvgIcon';
import { fetchActivePlugins, isPluginAccessibleForUser, peekActivePlugins } from '../../../utils/activePlugins';
import {
  couponCampaignPath,
  fetchPlacementCouponCampaign,
  offerReturnState,
  peekPlacementCouponCampaign,
  prefetchNavCouponCampaigns,
} from '../../Credits/storefront/path';
import { persistUserLanguagePreference, LANG_NAME_MAP } from '../../../utils/language';
import { implementedLanguages } from '../../../i18n';
import { useThemeStore } from '../../../store/theme';
import useSettingsStore from '../../../store/settings';
import useAuthStore from '../../../store/auth';
import UserAvatarMenu from '../../../components/UserAvatarMenu';
import { SunOutlined, MoonOutlined, FireOutlined, LineChartOutlined } from '@ant-design/icons';
import { formatApiDateTime, parseApiTimeAsUtc } from '../../../utils/timedisplay';
import { resolveFreeImageCount } from '../../../utils/billingFreeImages';
import { isClaudeRule } from '../../Models/RateDisplay';
import { sortResolutionKeys } from '../../Models/discountSchedule';
import {
  expandMerchantLegacySchedule,
  formatRate,
  formatWeekdayRange,
  invertRemainderFromExt,
  isFreeTimeMultiplier,
  normalizeWeekdays,
  resolveTimeMultiplierAt,
  type TimeMultiplierRule,
} from '../../../utils/timeMultipliers';
import {
  buildStandardTokenItems, formatMarketplaceAmount, getEffectiveMarketplaceDiscount, getFallbackBilling, getMarketplaceCardPrices,
  getTokenServiceMultipliers, getVariantResolutionDiscounts, isImageBillingRule, isPriceTableKeyEnabled,
  marketplaceMediaTierPrices, marketplaceReferenceTokenPrice, marketplaceTokenTierPrices, safeParseJson, type ResolutionDiscountItem,
} from './marketplaceCardPrices';
import {
  buildMarketplaceModelPath, getMarketplacePrimaryCallModelId, getMarketplacePrimaryMid, type MarketplaceModel,
} from './marketplaceModelRoutes';
import TrendingPage from './TrendingPage';
import LiveQuotesPage from './LiveQuotesPage';
import { normalizePriceHistoryConfig, type PriceHistoryConfig } from './priceHistoryConfig';
import {
  formatAvailabilityLatency,
  mergeBestVariantBars,
  normalizeAvailabilityConfig,
  pickBestVariantAvailability,
  type AvailabilityStatus,
  type MarketplaceAvailabilityConfig,
  type PublicAvailabilityDetailVariant,
  type PublicAvailabilitySummary,
} from './availabilityConfig';
import {
  CardAvailabilityGraph,
  DetailVariantAvailabilityCell,
  getAvailabilityDotColor,
} from './ModelAvailabilityPanel';
import { copyToClipboard } from '../../../utils/clipboard';
import ErrorBoundary from '../../../components/ErrorBoundary';
import {
  CartesianGrid,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip as RechartsTooltip,
  XAxis,
  YAxis,
} from 'recharts';

interface Announcement {
  id: number;
  title: string;
  content: string;
  is_pinned: number;
  sort_order?: number;
  created_at: string;
  updated_at?: string;
  display_time_mode?: string;
}

interface FilterItem {
  id: number | string;
  name: string;
  name_en?: string;
  logo?: string;
  provider_type?: string;
}

interface AdminPreviewLevel {
  id: number;
  name: string;
  group_key: string;
  discount: number;
  is_default: boolean;
  module_access_allowed?: boolean;
}

interface AdminLevelSwitchState {
  enabled: boolean;
  active_level_id: number | null;
  is_admin_viewer: boolean;
  self_level_id: number | null;
  levels: AdminPreviewLevel[];
}

const ADMIN_PREVIEW_LEVEL_STORAGE_KEY = 'model_marketplace_admin_preview_level_id';

function readStoredPreviewLevelId(isLoggedIn: boolean): number | null {
  if (!isLoggedIn) return null;
  try {
    const raw = sessionStorage.getItem(ADMIN_PREVIEW_LEVEL_STORAGE_KEY);
    if (!raw) return null;
    const parsed = Number(raw);
    return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
  } catch {
    return null;
  }
}

function writeStoredPreviewLevelId(levelId: number | null): void {
  try {
    if (levelId && levelId > 0) {
      sessionStorage.setItem(ADMIN_PREVIEW_LEVEL_STORAGE_KEY, String(levelId));
    } else {
      sessionStorage.removeItem(ADMIN_PREVIEW_LEVEL_STORAGE_KEY);
    }
  } catch {
    /* ignore storage quota */
  }
}

const MP_GRID_COL_MIN = 340;
const MP_GRID_GAP = 12;
const MP_GRID_MAX_COLS = 5;
const MP_GRID_MAX_WIDTH = MP_GRID_MAX_COLS * 420 + (MP_GRID_MAX_COLS - 1) * MP_GRID_GAP;
const MP_GRID_TEMPLATE_COLUMNS = `repeat(auto-fill, minmax(max(${MP_GRID_COL_MIN}px, calc((100% - ${(MP_GRID_MAX_COLS - 1) * MP_GRID_GAP}px) / ${MP_GRID_MAX_COLS})), 1fr))`;
const MARKETPLACE_BATCH = 30;

type MarketplaceQueryPatch = {
  tab?: 'trending' | 'quotes' | 'models';
  type?: number | string | null;
  provider?: number | string | null;
  q?: string | null;
  closeModel?: boolean;
};

function marketplaceVariants(model: MarketplaceModel): MarketplaceModel[] {
  return model.variants && model.variants.length > 0 ? model.variants : [model];
}

function getMarketplaceModelUniqueKey(model?: MarketplaceModel | null): string {
  if (!model) return '';
  if (model.mid) return `mid:${String(model.mid).toLowerCase()}`;
  if (model.id !== undefined && model.id !== null && String(model.id) !== '') {
    return `id:${String(model.id).toLowerCase()}`;
  }
  return `key:${String(model.original_id || model.model_id || model.name || '').toLowerCase()}`;
}

function decodeMarketplaceRouteSegments(rawPath: string): string[] {
  return rawPath
    .replace(/^\/+|\/+$/g, '')
    .split('/')
    .map((s) => s.trim())
    .filter(Boolean)
    .map((s) => {
      try {
        return decodeURIComponent(s);
      } catch {
        return s;
      }
    });
}

function resolveMarketplaceModelByRoute(
  rawSplat: string,
  legacyQueryRef: string,
  groupedModels: MarketplaceModel[],
  models: MarketplaceModel[],
): MarketplaceModel | undefined {
  const segs = decodeMarketplaceRouteSegments(rawSplat || legacyQueryRef);
  if (segs.length === 0) return undefined;

  const firstLower = segs[0].trim().toLowerCase();
  const tailLower = segs.length > 1 ? segs.slice(1).join('/').trim().toLowerCase() : '';
  const fullLower = segs.join('/').trim().toLowerCase();

  const matchesItemMid = (item: MarketplaceModel, target: string): boolean =>
    Boolean(item.mid && String(item.mid).toLowerCase() === target);
  const matchesItemId = (item: MarketplaceModel, target: string): boolean =>
    item.id !== undefined && item.id !== null && String(item.id).toLowerCase() === target;
  const matchesItemModelKey = (item: MarketplaceModel, target: string): boolean =>
    Boolean(
      (item.model_id && item.model_id.trim().toLowerCase() === target) ||
        (item.original_id && item.original_id.trim().toLowerCase() === target) ||
        (item.name && item.name.trim().toLowerCase() === target),
    );

  const matchesGroupMid = (g: MarketplaceModel, target: string): boolean =>
    matchesItemMid(g, target) || Boolean(g.variants?.some((v) => matchesItemMid(v, target)));
  const matchesGroupId = (g: MarketplaceModel, target: string): boolean =>
    matchesItemId(g, target) || Boolean(g.variants?.some((v) => matchesItemId(v, target)));
  const matchesGroupModelKey = (g: MarketplaceModel, target: string): boolean =>
    matchesItemModelKey(g, target) || Boolean(g.variants?.some((v) => matchesItemModelKey(v, target)));

  // 严格通过唯一主键 id 或非空 mid 反查所属分组，绝不用空 original_id 误绑无关分组
  const findOwningGroup = (flat: MarketplaceModel): MarketplaceModel => {
    const flatId = flat.id !== undefined && flat.id !== null ? String(flat.id).toLowerCase() : '';
    const flatMid = flat.mid ? String(flat.mid).toLowerCase() : '';
    return (
      groupedModels.find(
        (g) =>
          (flatId && matchesGroupId(g, flatId)) || (flatMid && matchesGroupMid(g, flatMid)),
      ) || flat
    );
  };

  // Tier 1: mid + model_id 双键组合精确命中（零歧义锁定具体模型/分组）
  if (firstLower && tailLower) {
    const byComboGroup = groupedModels.find(
      (g) => matchesGroupMid(g, firstLower) && matchesGroupModelKey(g, tailLower),
    );
    if (byComboGroup) return byComboGroup;

    const byComboFlat = models.find(
      (m) => matchesItemMid(m, firstLower) && matchesItemModelKey(m, tailLower),
    );
    if (byComboFlat) return findOwningGroup(byComboFlat);
  }

  // Tier 2: 首段唯一模型编码 mid 精确匹配（兼容 /models/:mid 短链与改名后自动收敛）
  if (firstLower) {
    const byGroupMid = groupedModels.find((g) => matchesGroupMid(g, firstLower));
    if (byGroupMid) return byGroupMid;

    const byFlatMid = models.find((m) => matchesItemMid(m, firstLower));
    if (byFlatMid) return findOwningGroup(byFlatMid);
  }

  // Tier 3: 首段数据库主键 id 精确匹配
  if (firstLower && /^\d+$/.test(firstLower)) {
    const byGroupId = groupedModels.find((g) => matchesGroupId(g, firstLower));
    if (byGroupId) return byGroupId;

    const byFlatId = models.find((m) => matchesItemId(m, firstLower));
    if (byFlatId) return findOwningGroup(byFlatId);
  }

  // Tier 4: 尾段 model_id 自愈（重建模型 mid 变更）或历史 ?model= 外链降级匹配
  for (const candidate of [tailLower, fullLower]) {
    if (!candidate) continue;
    const byLegacyGroup = groupedModels.find((g) => matchesGroupModelKey(g, candidate));
    if (byLegacyGroup) return byLegacyGroup;

    const byLegacyFlat = models.find((m) => matchesItemModelKey(m, candidate));
    if (byLegacyFlat) return findOwningGroup(byLegacyFlat);
  }

  return undefined;
}

function marketplaceModelMatchesFilters(
  model: MarketplaceModel,
  typeId: number | string | null,
  providerId: number | string | null,
): boolean {
  return marketplaceVariants(model).some(
    (v) =>
      (typeId === null || String(v.type_id) === String(typeId)) &&
      (providerId === null || String(v.provider_id) === String(providerId)),
  );
}

function firstQueryToken(raw: string | null): string {
  if (!raw) return '';
  return raw.split(',')[0].trim();
}

type MarketplaceLang = 'zh' | 'zh-TW' | 'en' | 'ja' | 'ko' | 'vi' | 'th' | 'ms' | 'fr' | 'de' | 'es' | 'pt' | 'ru' | 'ar';

function marketplaceLang(language?: string): MarketplaceLang {
  const lang = (language || 'zh').toLowerCase();
  if (lang.startsWith('zh-tw') || lang.startsWith('zh-hk') || lang.startsWith('zh-mo') || lang.includes('hant')) return 'zh-TW';
  if (lang.startsWith('zh')) return 'zh';
  if (lang.startsWith('ja')) return 'ja';
  if (lang.startsWith('ko')) return 'ko';
  if (lang.startsWith('vi')) return 'vi';
  if (lang.startsWith('th')) return 'th';
  if (lang.startsWith('ms')) return 'ms';
  if (lang.startsWith('fr')) return 'fr';
  if (lang.startsWith('de')) return 'de';
  if (lang.startsWith('es')) return 'es';
  if (lang.startsWith('pt')) return 'pt';
  if (lang.startsWith('ru')) return 'ru';
  if (lang.startsWith('ar')) return 'ar';
  return 'en';
}

const WEEKDAY_LABELS: Record<MarketplaceLang, string[]> = {
  zh: ['周一', '周二', '周三', '周四', '周五', '周六', '周日'],
  'zh-TW': ['週一', '週二', '週三', '週四', '週五', '週六', '週日'],
  en: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'],
  ja: ['月', '火', '水', '木', '金', '土', '日'],
  ko: ['월', '화', '수', '목', '금', '토', '일'],
  vi: ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'],
  th: ['จ.', 'อ.', 'พ.', 'พฤ.', 'ศ.', 'ส.', 'อา.'],
  ms: ['Isn', 'Sel', 'Rab', 'Kha', 'Jum', 'Sab', 'Ahd'],
  fr: ['Lun', 'Mar', 'Mer', 'Jeu', 'Ven', 'Sam', 'Dim'],
  de: ['Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa', 'So'],
  es: ['Lun', 'Mar', 'Mié', 'Jue', 'Vie', 'Sáb', 'Dom'],
  pt: ['Seg', 'Ter', 'Qua', 'Qui', 'Sex', 'Sáb', 'Dom'],
  ru: ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс'],
  ar: ['إثنين', 'ثلاثاء', 'أربعاء', 'خميس', 'جمعة', 'سبت', 'أحد'],
};

const ALL_DAY_LABEL: Record<MarketplaceLang, string> = {
  zh: '每天',
  'zh-TW': '每天',
  en: 'Every day',
  ja: '毎日',
  ko: '매일',
  vi: 'Mỗi ngày',
  th: 'ทุกวัน',
  ms: 'Setiap hari',
  fr: 'Tous les jours',
  de: 'Jeden Tag',
  es: 'Todos los días',
  pt: 'Todos os dias',
  ru: 'Каждый день',
  ar: 'كل يوم',
};

function marketplaceWeekdayLabels(lang: string): string[] {
  return WEEKDAY_LABELS[marketplaceLang(lang)];
}

function marketplaceTimeRate(rate: number, merchant: boolean): string {
  const formatted = formatRate(rate);
  return merchant && Number.isFinite(rate) && Number(formatted) !== rate ? String(rate) : formatted;
}

function marketplaceTimeFree(rate: number, merchant: boolean): boolean {
  return merchant ? rate === 0 : isFreeTimeMultiplier(rate);
}

function marketplaceMultiplierMeta(tm: any, invert: boolean, lang: string, remainder: unknown, merchant: boolean) {
  const labels = marketplaceWeekdayLabels(lang);
  const allLabel = ALL_DAY_LABEL[marketplaceLang(lang)];
  const daysText = formatWeekdayRange(tm.days, labels, allLabel);
  const ratio = Number(tm.multiplier);
  const allDay = !!tm.all_day;
  const rem = merchant && (remainder == null || remainder === '') ? undefined : Number(remainder);
  const remOk = rem != null && Number.isFinite(rem) && rem >= 0;
  const selected = (!allDay && invert && !remOk) ? 1 : ratio;
  const rest = !allDay && invert
    ? (remOk ? rem : (ratio > 0 ? 1 / ratio : 1))
    : 1;
  return { daysText, selected, rest, invert: !allDay && invert, allDay, rawMultiplier: ratio };
}

function parseClockMin(v: unknown): number | null {
  if (v == null || v === '') return null;
  const m = /^(\d{1,2}):(\d{2})/.exec(String(v).trim());
  if (!m) return null;
  return Number(m[1]) * 60 + Number(m[2]);
}

function findActiveTimeRuleIndex(items: TimeMultiplierRule[], weekday: number, minutes: number): number {
  const prevDay = weekday === 1 ? 7 : weekday - 1;
  for (let i = 0; i < items.length; i++) {
    const item = items[i];
    if (!item || item.all_day) continue;
    const start = parseClockMin(item.start);
    const end = parseClockMin(item.end);
    if (start == null || end == null || start === end) continue;
    const days = normalizeWeekdays(item.days);
    if (start > end) {
      if (minutes >= start && days.includes(weekday)) return i;
      if (minutes < end && days.includes(prevDay)) return i;
    } else if (minutes >= start && minutes < end && days.includes(weekday)) {
      return i;
    }
  }
  for (let i = 0; i < items.length; i++) {
    const item = items[i];
    if (!item || !item.all_day) continue;
    if (normalizeWeekdays(item.days).includes(weekday)) return i;
  }
  return -1;
}

function getSiteClockParts(tz: string): { weekday: number; minutes: number } {
  const mapWeekday = (shortDay: string): number => {
    const k = shortDay.slice(0, 3).toLowerCase();
    if (k === 'mon') return 1;
    if (k === 'tue') return 2;
    if (k === 'wed') return 3;
    if (k === 'thu') return 4;
    if (k === 'fri') return 5;
    if (k === 'sat') return 6;
    if (k === 'sun') return 7;
    return 1;
  };
  try {
    const parts = new Intl.DateTimeFormat('en-US', {
      timeZone: tz,
      weekday: 'short',
      hour: '2-digit',
      minute: '2-digit',
      hour12: false,
    }).formatToParts(new Date());
    const wdStr = parts.find((p) => p.type === 'weekday')?.value || 'Mon';
    const hr = Number(parts.find((p) => p.type === 'hour')?.value || 0) % 24;
    const mn = Number(parts.find((p) => p.type === 'minute')?.value || 0);
    return {
      weekday: mapWeekday(wdStr),
      minutes: (Number.isFinite(hr) ? hr : 0) * 60 + (Number.isFinite(mn) ? mn : 0),
    };
  } catch {
    const now = new Date();
    const d = now.getDay();
    return {
      weekday: d === 0 ? 7 : d,
      minutes: now.getHours() * 60 + now.getMinutes(),
    };
  }
}

type ParsedMarketplaceDiscountSlot = {
  all_day: boolean;
  start: string;
  end: string;
  days: number[];
  daysText: string;
  global_discount: number;
};

function parseVariantDiscountSchedule(variant: any, lang: string): {
  enabled: boolean;
  slots: ParsedMarketplaceDiscountSlot[];
  baseGlobalDiscount: number;
  hasUnplannedPeriod: boolean;
} {
  const globalEnabled = Number(variant?.global_discount_enabled) === 1 || variant?.global_discount_enabled === true;
  const rawBase = variant?.base_global_discount != null
    ? Number(variant.base_global_discount)
    : (variant?.global_discount != null ? Number(variant.global_discount) : 1);
  const baseGlobalDiscount = Number.isFinite(rawBase) && rawBase >= 0 ? rawBase : 1;
  if (!globalEnabled || !variant?.discount_schedule) {
    return { enabled: false, slots: [], baseGlobalDiscount, hasUnplannedPeriod: false };
  }
  const parsed = safeParseJson(variant.discount_schedule, null);
  if (!parsed || !parsed.enabled || !Array.isArray(parsed.slots)) {
    return { enabled: false, slots: [], baseGlobalDiscount, hasUnplannedPeriod: false };
  }
  const labels = marketplaceWeekdayLabels(lang);
  const allLabel = ALL_DAY_LABEL[marketplaceLang(lang)];
  const slots: ParsedMarketplaceDiscountSlot[] = parsed.slots
    .map((s: any) => {
      const days = normalizeWeekdays(s?.days);
      return {
        all_day: !!s?.all_day,
        start: String(s?.start || '').trim(),
        end: String(s?.end || '').trim(),
        days,
        daysText: formatWeekdayRange(days, labels, allLabel),
        global_discount: Number.isFinite(Number(s?.global_discount)) && Number(s?.global_discount) >= 0
          ? Number(s.global_discount)
          : baseGlobalDiscount,
      };
    })
    .filter((s: ParsedMarketplaceDiscountSlot) => s.all_day || (s.start && s.end));
  if (slots.length === 0) {
    return { enabled: false, slots: [], baseGlobalDiscount, hasUnplannedPeriod: false };
  }
  const coveredAllDayDays = new Set<number>();
  slots.forEach((s) => {
    if (s.all_day) s.days.forEach((d) => coveredAllDayDays.add(d));
  });
  return {
    enabled: true,
    slots,
    baseGlobalDiscount,
    hasUnplannedPeriod: coveredAllDayDays.size < 7,
  };
}

function resolveFilterId(
  raw: string | null,
  items: FilterItem[],
  extraMatch?: (item: FilterItem, token: string) => boolean,
): number | string | null {
  const token = firstQueryToken(raw);
  if (!token) return null;
  const lower = token.toLowerCase();
  const found = items.find(
    (item) =>
      String(item.id) === token ||
      item.name.toLowerCase() === lower ||
      extraMatch?.(item, lower) === true,
  );
  if (found) return found.id;
  if (/^\d+$/.test(token)) {
    return Number.isSafeInteger(Number(token)) ? Number(token) : token;
  }
  return null;
}

import { Image as ImageIcon, Video, AudioLines, MessageSquare, Cuboid, ListOrdered, Code, LayoutGrid, Wrench, Clock, Info, Store } from 'lucide-react';

// 类型图标映射
const getTypeIcon = (typeName: string) => {
  const style = { width: '1em', height: '1em' };
  const normalized = typeName.toLowerCase();
  if (typeName.includes('媒体工具') || normalized.includes('media tool')) return <Wrench style={style} />;
  if (typeName.includes('聊天') || typeName.includes('对话') || normalized.includes('chat') || normalized.includes('llm')) return <MessageSquare style={style} />;
  if (typeName.includes('图片') || typeName.includes('图像') || normalized.includes('image')) return <ImageIcon style={style} />;
  if (typeName.includes('视频') || normalized.includes('video')) return <Video style={style} />;
  if (typeName.includes('音频') || typeName.includes('语音') || normalized.includes('audio') || normalized.includes('speech')) return <AudioLines style={style} />;
  if (typeName.includes('代码') || normalized.includes('code')) return <Code style={style} />;
  if (typeName.includes('嵌入') || typeName.includes('向量') || normalized.includes('embedding') || normalized.includes('vector')) return <Cuboid style={style} />;
  if (typeName.includes('排序') || typeName.includes('重排') || normalized.includes('rerank')) return <ListOrdered style={style} />;
  if (typeName.includes('服务商') || typeName.includes('服務商') || normalized === 'provider' || normalized.includes('service provider')) return <Store style={style} />;
  return <LayoutGrid style={style} />;
};

const CJK_PATTERN = /[\u3400-\u9fff]/;

const CLASSIFICATION_NAMES: Record<Exclude<MarketplaceLang, 'zh'>, Record<string, string>> = {
  en: {
    '视频 [NSFW]': 'Video [NSFW]',
    '视频［NSFW］': 'Video [NSFW]',
    '图片 [NSFW]': 'Image [NSFW]',
    '图片［NSFW］': 'Image [NSFW]',
    媒体工具: 'Media Tools',
    视频: 'Video',
    图片: 'Image',
    图像: 'Image',
    聊天: 'Chat',
    对话: 'Chat',
    音频: 'Audio',
    语音: 'Speech',
    代码: 'Code',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    快手: 'Kuaishou',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Omni-Ref Video',
    '参考生视频': 'Ref to Video',
    '视频参考': 'Video Reference',
    '文生视频': 'Text to Video',
    '图生视频': 'Image to Video',
    '图生视频（首帧）': 'Image to Video (First Frame)',
    '图生视频(首帧)': 'Image to Video (First Frame)',
    '首帧生视频': 'First Frame to Video',
    '首尾帧生视频': 'First & Last Frame',
    '视频生视频': 'Video to Video',
    '编辑视频': 'Video Editing',
    '视频编辑': 'Video Editing',
    '延长视频': 'Video Extension',
    '视频延长': 'Video Extension',
    '文生图': 'Text to Image',
    '图文生图': 'Image to Image',
    '多图文生图': 'Multi-Image to Image',
    '图层拆解': 'Layer Decomposition',
    '垫图': 'Image Prompt',
    '蒙版': 'Inpainting Mask',
    '坐标框': 'Bounding Box',
    '创建图片': 'Image Generation',
    '编辑图片': 'Image Editing',
    '放大图片': 'Image Upscaling',
    '理解图片': 'Image Understanding',
    '理解音频': 'Audio Understanding',
    '理解视频': 'Video Understanding',
    '理解文件': 'File Understanding',
    '输入-文字输入': 'Text Input',
    '输入-语音输入': 'Audio Input',
    '输入-视频输入': 'Video Input',
    '输出-文字输出': 'Text Output',
    '文本转语音': 'Text to Speech',
    '语音合成': 'Speech Synthesis',
    '音频生成': 'Audio Generation',
  },
  'zh-TW': {
    '视频 [NSFW]': '影片 [NSFW]',
    '视频［NSFW］': '影片 [NSFW]',
    '图片 [NSFW]': '圖片 [NSFW]',
    '图片［NSFW］': '圖片 [NSFW]',
    媒体工具: '媒體工具',
    视频: '影片',
    图片: '圖片',
    图像: '圖像',
    聊天: '對話',
    对话: '對話',
    音频: '音訊',
    语音: '語音',
    代码: '程式碼',
    向量: '向量',
    嵌入: '嵌入',
    排序: '重排',
    重排: '重排',
    火山引擎: '火山引擎',
    字节跳动: '字節跳動',
    字节: '字節跳動',
    谷歌: 'Google',
    阿里云: '阿里雲',
    阿里: '阿里雲',
    通义千问: '通義千問',
    通义: '通義',
    腾讯云: '騰訊雲',
    腾讯: '騰訊',
    '可灵 AI': '可靈 AI',
    可灵: '可靈 AI',
    快手: '快手',
    智谱: '智譜 AI',
    智谱AI: '智譜 AI',
    '智谱 AI': '智譜 AI',
    百川: '百川智能',
    百川智能: '百川智能',
    百度: '百度',
    文心一言: '文心一言',
    月之暗面: '月之暗面',
    阶跃星辰: '階躍星辰',
    零一万物: '零一萬物',
    商汤: '商湯',
    深度求索: '深度求索',
    海螺: '海螺 AI',
    海螺AI: '海螺 AI',
    '海螺 AI': '海螺 AI',
    即梦: '即夢 AI',
    即梦AI: '即夢 AI',
    '即梦 AI': '即夢 AI',
    '全能参考生视频': '全能參考生影片',
    '参考生视频': '參考生影片',
    '视频参考': '影片參考',
    '文生视频': '文生影片',
    '图生视频': '圖生影片',
    '图生视频（首帧）': '圖生影片（首幀）',
    '图生视频(首帧)': '圖生影片（首幀）',
    '首帧生视频': '首幀生影片',
    '首尾帧生视频': '首尾幀生影片',
    '视频生视频': '影片生影片',
    '编辑视频': '編輯影片',
    '视频编辑': '影片編輯',
    '延长视频': '延長影片',
    '视频延长': '影片延長',
    '文生图': '文生圖',
    '图文生图': '圖文生圖',
    '多图文生图': '多圖文生圖',
    '图层拆解': '圖層拆解',
    '垫图': '墊圖',
    '蒙版': '蒙版',
    '坐标框': '座標框',
    '创建图片': '建立圖片',
    '编辑图片': '編輯圖片',
    '放大图片': '放大圖片',
    '理解图片': '理解圖片',
    '理解音频': '理解音訊',
    '理解视频': '理解影片',
    '理解文件': '理解檔案',
    '输入-文字输入': '輸入-文字輸入',
    '输入-语音输入': '輸入-語音輸入',
    '输入-视频输入': '輸入-影片輸入',
    '输出-文字输出': '輸出-文字輸出',
    '文本转语音': '文本轉語音',
    '语音合成': '語音合成',
    '音频生成': '音訊生成',
  },
  ja: {
    '视频 [NSFW]': '動画 [NSFW]',
    '视频［NSFW］': '動画 [NSFW]',
    '图片 [NSFW]': '画像 [NSFW]',
    '图片［NSFW］': '画像 [NSFW]',
    媒体工具: 'メディアツール',
    视频: '動画',
    图片: '画像',
    图像: '画像',
    聊天: 'チャット',
    对话: 'チャット',
    音频: '音声',
    语音: '音声',
    代码: 'コード',
    向量: '埋め込み',
    嵌入: '埋め込み',
    排序: 'リランク',
    重排: 'リランク',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'マルチ参照動画生成',
    '参考生视频': '参照動画生成',
    '视频参考': '動画参照',
    '文生视频': 'テキスト→動画',
    '图生视频': '画像→動画',
    '图生视频（首帧）': '画像→動画（開始フレーム）',
    '图生视频(首帧)': '画像→動画（開始フレーム）',
    '首帧生视频': '開始フレーム動画生成',
    '首尾帧生视频': '開始・終了フレーム動画',
    '视频生视频': '動画→動画',
    '编辑视频': '動画編集',
    '视频编辑': '動画編集',
    '延长视频': '動画延長',
    '视频延长': '動画延長',
    '文生图': 'テキスト→画像',
    '图文生图': '画像→画像',
    '多图文生图': '複数画像→画像',
    '图层拆解': 'レイヤー分解',
    '垫图': '参照画像',
    '蒙版': 'マスク',
    '坐标框': 'バウンディングボックス',
    '创建图片': '画像生成',
    '编辑图片': '画像編集',
    '放大图片': '高解像度化',
    '理解图片': '画像理解',
    '理解音频': '音声理解',
    '理解视频': '動画理解',
    '理解文件': 'ファイル理解',
    '输入-文字输入': 'テキスト入力',
    '输入-语音输入': '音声入力',
    '输入-视频输入': '動画入力',
    '输出-文字输出': 'テキスト出力',
    '文本转语音': '音声合成 (TTS)',
    '语音合成': '音声合成',
    '音频生成': '音声生成',
  },
  ko: {
    '视频 [NSFW]': '영상 [NSFW]',
    '视频［NSFW］': '영상 [NSFW]',
    '图片 [NSFW]': '이미지 [NSFW]',
    '图片［NSFW］': '이미지 [NSFW]',
    媒体工具: '미디어 도구',
    视频: '영상',
    图片: '이미지',
    图像: '이미지',
    聊天: '채팅',
    对话: '채팅',
    音频: '오디오',
    语音: '음성',
    代码: '코드',
    向量: '임베딩',
    嵌入: '임베딩',
    排序: '리랭크',
    重排: '리랭크',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': '통합 참조 영상 생성',
    '参考生视频': '참조 영상 생성',
    '视频参考': '영상 참조',
    '文生视频': '텍스트→영상',
    '图生视频': '이미지→영상',
    '图生视频（首帧）': '이미지→영상 (첫 프레임)',
    '图生视频(首帧)': '이미지→영상 (첫 프레임)',
    '首帧生视频': '첫 프레임 영상 생성',
    '首尾帧生视频': '시작/끝 프레임 영상',
    '视频生视频': '영상→영상',
    '编辑视频': '영상 편집',
    '视频编辑': '영상 편집',
    '延长视频': '영상 연장',
    '视频延长': '영상 연장',
    '文生图': '텍스트→이미지',
    '图文生图': '이미지→이미지',
    '多图文生图': '다중 이미지 생성',
    '图层拆解': '레이어 분리',
    '垫图': '참조 이미지',
    '蒙版': '마스크',
    '坐标框': '바운딩 박스',
    '创建图片': '이미지 생성',
    '编辑图片': '이미지 편집',
    '放大图片': '이미지 업스케일',
    '理解图片': '이미지 이해',
    '理解音频': '오디오 이해',
    '理解视频': '영상 이해',
    '理解文件': '파일 이해',
    '输入-文字输入': '텍스트 입력',
    '输入-语音输入': '음성 입력',
    '输入-视频输入': '영상 입력',
    '输出-文字输出': '텍스트 출력',
    '文本转语音': '음성 합성 (TTS)',
    '语音合成': '음성 합성',
    '音频生成': '오디오 생성',
  },
  vi: {
    '视频 [NSFW]': 'Video [NSFW]',
    '视频［NSFW］': 'Video [NSFW]',
    '图片 [NSFW]': 'Hình ảnh [NSFW]',
    '图片［NSFW］': 'Hình ảnh [NSFW]',
    媒体工具: 'Công cụ truyền thông',
    视频: 'Video',
    图片: 'Hình ảnh',
    图像: 'Hình ảnh',
    聊天: 'Trò chuyện',
    对话: 'Trò chuyện',
    音频: 'Âm thanh',
    语音: 'Giọng nói',
    代码: 'Mã nguồn',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Video tham chiếu đa năng',
    '参考生视频': 'Video tham chiếu',
    '视频参考': 'Tham chiếu video',
    '文生视频': 'Văn bản sang video',
    '图生视频': 'Ảnh sang video',
    '图生视频（首帧）': 'Ảnh sang video (khung đầu)',
    '图生视频(首帧)': 'Ảnh sang video (khung đầu)',
    '首帧生视频': 'Khung đầu sang video',
    '首尾帧生视频': 'Khung đầu & cuối video',
    '视频生视频': 'Video sang video',
    '编辑视频': 'Chỉnh sửa video',
    '视频编辑': 'Chỉnh sửa video',
    '延长视频': 'Kéo dài video',
    '视频延长': 'Kéo dài video',
    '文生图': 'Văn bản sang ảnh',
    '图文生图': 'Ảnh sang ảnh',
    '多图文生图': 'Nhiều ảnh sang ảnh',
    '图层拆解': 'Tách lớp ảnh',
    '垫图': 'Ảnh gợi ý',
    '蒙版': 'Mặt nạ (Mask)',
    '坐标框': 'Khung tọa độ',
    '创建图片': 'Tạo ảnh',
    '编辑图片': 'Sửa ảnh',
    '放大图片': 'Phóng đại ảnh',
    '理解图片': 'Hiểu hình ảnh',
    '理解音频': 'Hiểu âm thanh',
    '理解视频': 'Hiểu video',
    '理解文件': 'Hiểu tài liệu',
    '输入-文字输入': 'Đầu vào văn bản',
    '输入-语音输入': 'Đầu vào giọng nói',
    '输入-视频输入': 'Đầu vào video',
    '输出-文字输出': 'Đầu ra văn bản',
    '文本转语音': 'Văn bản sang giọng nói',
    '语音合成': 'Tổng hợp giọng nói',
    '音频生成': 'Tạo âm thanh',
  },
  th: {
    '视频 [NSFW]': 'วิดีโอ [NSFW]',
    '视频［NSFW］': 'วิดีโอ [NSFW]',
    '图片 [NSFW]': 'รูปภาพ [NSFW]',
    '图片［NSFW］': 'รูปภาพ [NSFW]',
    媒体工具: 'เครื่องมือสื่อ',
    视频: 'วิดีโอ',
    图片: 'รูปภาพ',
    图像: 'รูปภาพ',
    聊天: 'แชท',
    对话: 'แชท',
    音频: 'เสียง',
    语音: 'เสียงพูด',
    代码: 'โค้ด',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'สร้างวิดีโอจากข้อมูลอ้างอิงรอบด้าน',
    '参考生视频': 'สร้างวิดีโอจากข้อมูลอ้างอิง',
    '视频参考': 'วิดีโออ้างอิง',
    '文生视频': 'ข้อความเป็นวิดีโอ',
    '图生视频': 'รูปภาพเป็นวิดีโอ',
    '图生视频（首帧）': 'รูปภาพเป็นวิดีโอ (เฟรมแรก)',
    '图生视频(首帧)': 'รูปภาพเป็นวิดีโอ (เฟรมแรก)',
    '首帧生视频': 'เฟรมแรกเป็นวิดีโอ',
    '首尾帧生视频': 'เฟรมแรกและเฟรมสุดท้ายเป็นวิดีโอ',
    '视频生视频': 'วิดีโอเป็นวิดีโอ',
    '编辑视频': 'แก้ไขวิดีโอ',
    '视频编辑': 'แก้ไขวิดีโอ',
    '延长视频': 'ขยายความยาววิดีโอ',
    '视频延长': 'ขยายความยาววิดีโอ',
    '文生图': 'ข้อความเป็นรูปภาพ',
    '图文生图': 'รูปภาพเป็นรูปภาพ',
    '多图文生图': 'หลายรูปภาพเป็นรูปภาพ',
    '图层拆解': 'แยกเลเยอร์ภาพ',
    '垫图': 'ภาพอ้างอิง',
    '蒙版': 'มาสก์ (Mask)',
    '坐标框': 'กรอบพิกัด',
    '创建图片': 'สร้างรูปภาพ',
    '编辑图片': 'แก้ไขรูปภาพ',
    '放大图片': 'ขยายความละเอียดภาพ',
    '理解图片': 'เข้าใจรูปภาพ',
    '理解音频': 'เข้าใจเสียง',
    '理解视频': 'เข้าใจวิดีโอ',
    '理解文件': 'เข้าใจเอกสาร',
    '输入-文字输入': 'อินพุตข้อความ',
    '输入-语音输入': 'อินพุตเสียงพูด',
    '输入-视频输入': 'อินพุตวิดีโอ',
    '输出-文字输出': 'เอาต์พุตข้อความ',
    '文本转语音': 'ข้อความเป็นเสียงพูด',
    '语音合成': 'สังเคราะห์เสียงพูด',
    '音频生成': 'สร้างเสียง',
  },
  ms: {
    '视频 [NSFW]': 'Video [NSFW]',
    '视频［NSFW］': 'Video [NSFW]',
    '图片 [NSFW]': 'Imej [NSFW]',
    '图片［NSFW］': 'Imej [NSFW]',
    媒体工具: 'Alat Media',
    视频: 'Video',
    图片: 'Imej',
    图像: 'Imej',
    聊天: 'Sembang',
    对话: 'Sembang',
    音频: 'Audio',
    语音: 'Suara',
    代码: 'Kod',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Video Rujukan Omni',
    '参考生视频': 'Rujukan ke Video',
    '视频参考': 'Rujukan Video',
    '文生视频': 'Teks ke Video',
    '图生视频': 'Imej ke Video',
    '图生视频（首帧）': 'Imej ke Video (Bingkai Pertama)',
    '图生视频(首帧)': 'Imej ke Video (Bingkai Pertama)',
    '首帧生视频': 'Bingkai Pertama ke Video',
    '首尾帧生视频': 'Bingkai Awal & Akhir ke Video',
    '视频生视频': 'Video ke Video',
    '编辑视频': 'Suntingan Video',
    '视频编辑': 'Suntingan Video',
    '延长视频': 'Lanjutan Video',
    '视频延长': 'Lanjutan Video',
    '文生图': 'Teks ke Imej',
    '图文生图': 'Imej ke Imej',
    '多图文生图': 'Berbilang Imej ke Imej',
    '图层拆解': 'Pemisahan Lapisan',
    '垫图': 'Imej Rujukan',
    '蒙版': 'Topeng (Mask)',
    '坐标框': 'Kotak Sempadan',
    '创建图片': 'Cipta Imej',
    '编辑图片': 'Sunting Imej',
    '放大图片': 'Besarkan Imej',
    '理解图片': 'Pemahaman Imej',
    '理解音频': 'Pemahaman Audio',
    '理解视频': 'Pemahaman Video',
    '理解文件': 'Pemahaman Fail',
    '输入-文字输入': 'Input Teks',
    '输入-语音输入': 'Input Suara',
    '输入-视频输入': 'Input Video',
    '输出-文字输出': 'Output Teks',
    '文本转语音': 'Teks ke Suara',
    '语音合成': 'Sintesis Suara',
    '音频生成': 'Penjanaan Audio',
  },
  fr: {
    '视频 [NSFW]': 'Vidéo [NSFW]',
    '视频［NSFW］': 'Vidéo [NSFW]',
    '图片 [NSFW]': 'Image [NSFW]',
    '图片［NSFW］': 'Image [NSFW]',
    媒体工具: 'Outils multimédias',
    视频: 'Vidéo',
    图片: 'Image',
    图像: 'Image',
    聊天: 'Chat',
    对话: 'Chat',
    音频: 'Audio',
    语音: 'Voix',
    代码: 'Code',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Vidéo réf. omni',
    '参考生视频': 'Réf. vers vidéo',
    '视频参考': 'Référence vidéo',
    '文生视频': 'Texte → Vidéo',
    '图生视频': 'Image → Vidéo',
    '图生视频（首帧）': 'Image → Vidéo (1re trame)',
    '图生视频(首帧)': 'Image → Vidéo (1re trame)',
    '首帧生视频': '1re trame → Vidéo',
    '首尾帧生视频': ' Première & dernière trame',
    '视频生视频': 'Vidéo → Vidéo',
    '编辑视频': 'Édition vidéo',
    '视频编辑': 'Édition vidéo',
    '延长视频': 'Extension vidéo',
    '视频延长': 'Extension vidéo',
    '文生图': 'Texte → Image',
    '图文生图': 'Image → Image',
    '多图文生图': 'Multi-images → Image',
    '图层拆解': 'Décomposition de calques',
    '垫图': 'Image de réf.',
    '蒙版': 'Masque',
    '坐标框': 'Cadre de sélection',
    '创建图片': 'Création d’image',
    '编辑图片': 'Édition d’image',
    '放大图片': 'Agrandi d’image',
    '理解图片': 'Analyse d’image',
    '理解音频': 'Analyse audio',
    '理解视频': 'Analyse vidéo',
    '理解文件': 'Analyse de fichier',
    '输入-文字输入': 'Entrée texte',
    '输入-语音输入': 'Entrée vocale',
    '输入-视频输入': 'Entrée vidéo',
    '输出-文字输出': 'Sortie texte',
    '文本转语音': 'Synthèse vocale',
    '语音合成': 'Synthèse vocale',
    '音频生成': 'Génération audio',
  },
  de: {
    '视频 [NSFW]': 'Video [NSFW]',
    '视频［NSFW］': 'Video [NSFW]',
    '图片 [NSFW]': 'Bild [NSFW]',
    '图片［NSFW］': 'Bild [NSFW]',
    媒体工具: 'Medien-Tools',
    视频: 'Video',
    图片: 'Bild',
    图像: 'Bild',
    聊天: 'Chat',
    对话: 'Chat',
    音频: 'Audio',
    语音: 'Sprache',
    代码: 'Code',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Omni-Ref-Video',
    '参考生视频': 'Referenz-Video',
    '视频参考': 'Videoreferenz',
    '文生视频': 'Text → Video',
    '图生视频': 'Bild → Video',
    '图生视频（首帧）': 'Bild → Video (Startframe)',
    '图生视频(首帧)': 'Bild → Video (Startframe)',
    '首帧生视频': 'Startframe → Video',
    '首尾帧生视频': 'Start- & Endframe-Video',
    '视频生视频': 'Video → Video',
    '编辑视频': 'Videobearbeitung',
    '视频编辑': 'Videobearbeitung',
    '延长视频': 'Videoverlängerung',
    '视频延长': 'Videoverlängerung',
    '文生图': 'Text → Bild',
    '图文生图': 'Bild → Bild',
    '多图文生图': 'Multi-Bild → Bild',
    '图层拆解': 'Ebenenzerlegung',
    '垫图': 'Bild-Prompt',
    '蒙版': 'Maske',
    '坐标框': 'Begrenzungsrahmen',
    '创建图片': 'Bilderstellung',
    '编辑图片': 'Bildbearbeitung',
    '放大图片': 'Bild-Upscaling',
    '理解图片': 'Bildverständnis',
    '理解音频': 'Audioverständnis',
    '理解视频': 'Videoverständnis',
    '理解文件': 'Dateiverständnis',
    '输入-文字输入': 'Texteingabe',
    '输入-语音输入': 'Spracheingabe',
    '输入-视频输入': 'Videoeingabe',
    '输出-文字输出': 'Textausgabe',
    '文本转语音': 'Text-zu-Sprache',
    '语音合成': 'Sprachsynthese',
    '音频生成': 'Audiogenerierung',
  },
  es: {
    '视频 [NSFW]': 'Video [NSFW]',
    '视频［NSFW］': 'Video [NSFW]',
    '图片 [NSFW]': 'Imagen [NSFW]',
    '图片［NSFW］': 'Imagen [NSFW]',
    媒体工具: 'Herramientas multimedia',
    视频: 'Video',
    图片: 'Imagen',
    图像: 'Imagen',
    聊天: 'Chat',
    对话: 'Chat',
    音频: 'Audio',
    语音: 'Voz',
    代码: 'Código',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Video ref. omni',
    '参考生视频': 'Ref. a video',
    '视频参考': 'Referencia de video',
    '文生视频': 'Texto a video',
    '图生视频': 'Imagen a video',
    '图生视频（首帧）': 'Imagen a video (1er fotograma)',
    '图生视频(首帧)': 'Imagen a video (1er fotograma)',
    '首帧生视频': '1er fotograma a video',
    '首尾帧生视频': 'Fotograma inicial y final',
    '视频生视频': 'Video a video',
    '编辑视频': 'Edición de video',
    '视频编辑': 'Edición de video',
    '延长视频': 'Extensión de video',
    '视频延长': 'Extensión de video',
    '文生图': 'Texto a imagen',
    '图文生图': 'Imagen a imagen',
    '多图文生图': 'Multi-imagen a imagen',
    '图层拆解': 'Desglose de capas',
    '垫图': 'Imagen guía',
    '蒙版': 'Máscara',
    '坐标框': 'Cuadro delimitador',
    '创建图片': 'Crear imagen',
    '编辑图片': 'Editar imagen',
    '放大图片': 'Escalar imagen',
    '理解图片': 'Comprensión de imagen',
    '理解音频': 'Comprensión de audio',
    '理解视频': 'Comprensión de video',
    '理解文件': 'Comprensión de archivos',
    '输入-文字输入': 'Entrada de texto',
    '输入-语音输入': 'Entrada de voz',
    '输入-视频输入': 'Entrada de video',
    '输出-文字输出': 'Salida de texto',
    '文本转语音': 'Texto a voz',
    '语音合成': 'Síntesis de voz',
    '音频生成': 'Generación de audio',
  },
  pt: {
    '视频 [NSFW]': 'Vídeo [NSFW]',
    '视频［NSFW］': 'Vídeo [NSFW]',
    '图片 [NSFW]': 'Imagem [NSFW]',
    '图片［NSFW］': 'Imagem [NSFW]',
    媒体工具: 'Ferramentas de mídia',
    视频: 'Vídeo',
    图片: 'Imagem',
    图像: 'Imagem',
    聊天: 'Chat',
    对话: 'Chat',
    音频: 'Áudio',
    语音: 'Voz',
    代码: 'Código',
    向量: 'Embedding',
    嵌入: 'Embedding',
    排序: 'Rerank',
    重排: 'Rerank',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Vídeo ref. omni',
    '参考生视频': 'Ref. para vídeo',
    '视频参考': 'Referência de vídeo',
    '文生视频': 'Texto para vídeo',
    '图生视频': 'Imagem para vídeo',
    '图生视频（首帧）': 'Imagem para vídeo (1º quadro)',
    '图生视频(首帧)': 'Imagem para vídeo (1º quadro)',
    '首帧生视频': '1º quadro para vídeo',
    '首尾帧生视频': 'Quadro inicial e final',
    '视频生视频': 'Vídeo para vídeo',
    '编辑视频': 'Edição de vídeo',
    '视频编辑': 'Edição de vídeo',
    '延长视频': 'Extensão de vídeo',
    '视频延长': 'Extensão de vídeo',
    '文生图': 'Texto para imagem',
    '图文生图': 'Imagem para imagem',
    '多图文生图': 'Multi-imagem para imagem',
    '图层拆解': 'Separação de camadas',
    '垫图': 'Imagem base',
    '蒙版': 'Máscara',
    '坐标框': 'Caixa delimitadora',
    '创建图片': 'Criar imagem',
    '编辑图片': 'Editar imagem',
    '放大图片': 'Ampliar imagem',
    '理解图片': 'Compreensão de imagem',
    '理解音频': 'Compreensão de áudio',
    '理解视频': 'Compreensão de vídeo',
    '理解文件': 'Compreensão de arquivo',
    '输入-文字输入': 'Entrada de texto',
    '输入-语音输入': 'Entrada de voz',
    '输入-视频输入': 'Entrada de vídeo',
    '输出-文字输出': 'Saída de texto',
    '文本转语音': 'Texto para voz',
    '语音合成': 'Síntese de voz',
    '音频生成': 'Geração de áudio',
  },
  ru: {
    '视频 [NSFW]': 'Видео [NSFW]',
    '视频［NSFW］': 'Видео [NSFW]',
    '图片 [NSFW]': 'Изображения [NSFW]',
    '图片［NSFW］': 'Изображения [NSFW]',
    媒体工具: 'Медиаинструменты',
    视频: 'Видео',
    图片: 'Изображения',
    图像: 'Изображения',
    聊天: 'Чат',
    对话: 'Чат',
    音频: 'Аудио',
    语音: 'Речь',
    代码: 'Код',
    向量: 'Эмбеддинги',
    嵌入: 'Эмбеддинги',
    排序: 'Реранк',
    重排: 'Реранк',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'Мульти-референс видео',
    '参考生视频': 'Видео по референсу',
    '视频参考': 'Видео-референс',
    '文生视频': 'Текст → Видео',
    '图生视频': 'Фото → Видео',
    '图生视频（首帧）': 'Фото → Видео (1-й кадр)',
    '图生视频(首帧)': 'Фото → Видео (1-й кадр)',
    '首帧生视频': 'Видео по 1-му кадру',
    '首尾帧生视频': 'Первый и последний кадр',
    '视频生视频': 'Видео → Видео',
    '编辑视频': 'Редактирование видео',
    '视频编辑': 'Редактирование видео',
    '延长视频': 'Продление видео',
    '视频延长': 'Продление видео',
    '文生图': 'Текст → Фото',
    '图文生图': 'Фото → Фото',
    '多图文生图': 'Мульти-фото → Фото',
    '图层拆解': 'Разделение слоёв',
    '垫图': 'Референс-фото',
    '蒙版': 'Маска',
    '坐标框': 'Рамка координат',
    '创建图片': 'Генерация фото',
    '编辑图片': 'Редактирование фото',
    '放大图片': 'Апскейл фото',
    '理解图片': 'Анализ изображений',
    '理解音频': 'Анализ аудио',
    '理解视频': 'Анализ видео',
    '理解文件': 'Анализ файлов',
    '输入-文字输入': 'Текстовый вход',
    '输入-语音输入': 'Голосовой вход',
    '输入-视频输入': 'Видеовход',
    '输出-文字输出': 'Текстовый выход',
    '文本转语音': 'Синтез речи',
    '语音合成': 'Синтез речи',
    '音频生成': 'Генерация аудио',
  },
  ar: {
    '视频 [NSFW]': 'فيديو [NSFW]',
    '视频［NSFW］': 'فيديو [NSFW]',
    '图片 [NSFW]': 'صور [NSFW]',
    '图片［NSFW］': 'صور [NSFW]',
    媒体工具: 'أدوات الوسائط',
    视频: 'فيديو',
    图片: 'صور',
    图像: 'صور',
    聊天: 'محادثة',
    对话: 'محادثة',
    音频: 'صوتيات',
    语音: 'صوت',
    代码: 'برمجة',
    向量: 'تضمين',
    嵌入: 'تضمين',
    排序: 'إعادة ترتيب',
    重排: 'إعادة ترتيب',
    火山引擎: 'Volcengine',
    字节跳动: 'ByteDance',
    字节: 'ByteDance',
    谷歌: 'Google',
    阿里云: 'Alibaba Cloud',
    阿里: 'Alibaba',
    通义千问: 'Qwen',
    通义: 'Qwen',
    腾讯云: 'Tencent Cloud',
    腾讯: 'Tencent',
    '可灵 AI': 'Kling AI',
    可灵: 'Kling AI',
    智谱: 'Zhipu AI',
    智谱AI: 'Zhipu AI',
    '智谱 AI': 'Zhipu AI',
    百川: 'Baichuan',
    百川智能: 'Baichuan',
    百度: 'Baidu',
    文心一言: 'ERNIE',
    月之暗面: 'Moonshot AI',
    阶跃星辰: 'StepFun',
    零一万物: '01.AI',
    商汤: 'SenseTime',
    深度求索: 'DeepSeek',
    海螺: 'Hailuo AI',
    海螺AI: 'Hailuo AI',
    '海螺 AI': 'Hailuo AI',
    即梦: 'Jimeng AI',
    即梦AI: 'Jimeng AI',
    '即梦 AI': 'Jimeng AI',
    '全能参考生视频': 'فيديو بمرجع شامل',
    '参考生视频': 'فيديو بمرجع',
    '视频参考': 'مرجع فيديو',
    '文生视频': 'نص إلى فيديو',
    '图生视频': 'صورة إلى فيديو',
    '图生视频（首帧）': 'صورة إلى فيديو (الإطار الأول)',
    '图生视频(首帧)': 'صورة إلى فيديو (الإطار الأول)',
    '首帧生视频': 'الإطار الأول إلى فيديو',
    '首尾帧生视频': 'إطار البداية والنهاية',
    '视频生视频': 'فيديو إلى فيديو',
    '编辑视频': 'تعديل الفيديو',
    '视频编辑': 'تعديل الفيديو',
    '延长视频': 'تمديد الفيديو',
    '视频延长': 'تمديد الفيديو',
    '文生图': 'نص إلى صورة',
    '图文生图': 'صورة إلى صورة',
    '多图文生图': 'صور متعددة إلى صورة',
    '图层拆解': 'تفكيك الطبقات',
    '垫图': 'صورة مرجعية',
    '蒙版': 'قناع',
    '坐标框': 'مربع إحداثيات',
    '创建图片': 'إنشاء صورة',
    '编辑图片': 'تعديل صورة',
    '放大图片': 'تكبير صورة',
    '理解图片': 'فهم الصور',
    '理解音频': 'فهم الصوت',
    '理解视频': 'فهم الفيديو',
    '理解文件': 'فهم الملفات',
    '输入-文字输入': 'إدخال نصي',
    '输入-语音输入': 'إدخال صوتي',
    '输入-视频输入': 'إدخال فيديو',
    '输出-文字输出': 'إخراج نصي',
    '文本转语音': 'نص إلى صوت',
    '语音合成': 'توليد الصوت',
    '音频生成': 'توليد الصوت',
  },
};

function localizedClassificationName(name: string | undefined, nameEn: string | undefined, language: string | undefined, fallback: string) {
  const lang = marketplaceLang(language);
  const source = (name || '').trim();
  const english = (nameEn || '').trim();
  if (lang === 'zh') return source || english || fallback;
  const mapped = CLASSIFICATION_NAMES[lang]?.[source] || (english ? CLASSIFICATION_NAMES[lang]?.[english] : undefined);
  if (mapped) return mapped;
  if (lang !== 'zh-TW') {
    if (english) return english;
    const enMapped = CLASSIFICATION_NAMES.en?.[source];
    if (enMapped) return enMapped;
    if (fallback && fallback !== 'Other' && fallback !== '其它' && fallback !== '其他' && !CJK_PATTERN.test(fallback)) return fallback;
    return source && !CJK_PATTERN.test(source) ? source : fallback;
  }
  return source || english || fallback;
}

type DiscountFilterKey = 'user' | 'limited' | 'resolution' | 'discount';

/** 聊天模型缓存读取计费项独立折扣投影（仅聊天模型生效，默认 1.0 不打折） */
const getCacheReadPriceVariant = (variant?: MarketplaceModel | null): MarketplaceModel | undefined => {
  if (!variant) return undefined;
  if (!variant.type_name || !variant.type_name.includes('聊天')) return variant;
  const cr = variant.cache_read_global_discount != null && Number.isFinite(Number(variant.cache_read_global_discount))
    ? Number(variant.cache_read_global_discount)
    : (variant.global_discount != null && Number.isFinite(Number(variant.global_discount)) ? Number(variant.global_discount) : 1);
  return { ...variant, global_discount: cr };
};

const formatLimitedEndAtShort = (raw?: string | null): string => {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return '';
  return trimmed.endsWith(':00') && trimmed.length === 19 ? trimmed.slice(0, 16) : trimmed;
};

const hasTimedLimitedDiscount = (m?: MarketplaceModel | null): boolean => Boolean(
  m?.limited_discount_active && formatLimitedEndAtShort(m?.limited_discount_end_at),
);

const getUserModelDiscount = (m?: MarketplaceModel | null): number | null => {
  if (!m || m.user_model_discount === undefined || m.user_model_discount === null) return null;
  const d = Number(m.user_model_discount);
  return Number.isFinite(d) && d > 0 ? d : null;
};

const getUserModelCacheReadDiscount = (m?: MarketplaceModel | null): number | null => {
  if (!m || m.user_model_cache_read_discount === undefined || m.user_model_cache_read_discount === null) return null;
  const d = Number(m.user_model_cache_read_discount);
  return Number.isFinite(d) && d > 0 ? d : null;
};

const getUserModelResolutionDiscounts = (
  m?: MarketplaceModel | null,
): { entries: [string, number][]; hasDifferentRates: boolean } | null => {
  const raw = m?.user_model_resolution_discounts;
  if (!raw || typeof raw !== 'object') return null;
  const entries = sortResolutionKeys(Object.keys(raw))
    .map((k) => [k, Number(raw[k])] as [string, number])
    .filter(([, v]) => Number.isFinite(v) && v > 0);
  if (entries.length === 0) return null;
  const billing = m?.billing || (m ? getFallbackBilling(m) : null);
  const ext = safeParseJson(billing?.extended_config);
  const totalRateCount = ext?.resolution_rates && typeof ext.resolution_rates === 'object'
    ? Object.keys(ext.resolution_rates).length
    : 0;
  const isPartial = totalRateCount > 0 && entries.length < totalRateCount;
  const hasDifferentRates = isPartial || (
    entries.length > 1 && entries.some(([, d]) => Math.abs(d - entries[0][1]) > 1e-6)
  );
  return { entries, hasDifferentRates };
};

const getSiteFloorDiscount = (m?: MarketplaceModel | null): number | null => {
  if (!m || m.site_floor_discount === undefined || m.site_floor_discount === null) return null;
  const d = Number(m.site_floor_discount);
  return Number.isFinite(d) && d >= 0 ? d : null;
};

const getSiteFloorCacheReadDiscount = (m?: MarketplaceModel | null): number | null => {
  if (!m || m.site_floor_cache_read_discount === undefined || m.site_floor_cache_read_discount === null) return null;
  const d = Number(m.site_floor_cache_read_discount);
  return Number.isFinite(d) && d >= 0 ? d : null;
};

const getSiteFloorResolutionDiscounts = (
  m?: MarketplaceModel | null,
): { entries: [string, number][]; hasDifferentRates: boolean } | null => {
  const raw = m?.site_floor_resolution_discounts;
  if (!raw || typeof raw !== 'object') return null;
  const entries = sortResolutionKeys(Object.keys(raw))
    .map((k) => [k, Number(raw[k])] as [string, number])
    .filter(([, v]) => Number.isFinite(v) && v >= 0);
  if (entries.length === 0) return null;
  const billing = m?.billing || (m ? getFallbackBilling(m) : null);
  const ext = safeParseJson(billing?.extended_config);
  const totalRateCount = ext?.resolution_rates && typeof ext.resolution_rates === 'object'
    ? Object.keys(ext.resolution_rates).length
    : 0;
  const isPartial = totalRateCount > 0 && entries.length < totalRateCount;
  const hasDifferentRates = isPartial || (
    entries.length > 1 && entries.some(([, d]) => Math.abs(d - entries[0][1]) > 1e-6)
  );
  return { entries, hasDifferentRates };
};

const getExclusiveModelDiscount = (m?: MarketplaceModel | null): number | null => {
  const u = getUserModelDiscount(m);
  if (u !== null) return u;
  const floorRes = getSiteFloorResolutionDiscounts(m);
  if (floorRes) {
    return Math.min(...floorRes.entries.map(([, v]) => v));
  }
  const sf = getSiteFloorDiscount(m);
  if (sf === null) return null;
  // 1x 且仅读缓有限价时返回 null，交由读缓专属分支展示「专属读缓存X折」
  return Math.abs(sf - 1) > 1e-6 ? sf : null;
};

const getExclusiveCacheReadDiscount = (m?: MarketplaceModel | null): number | null => (
  getUserModelCacheReadDiscount(m) ?? getSiteFloorCacheReadDiscount(m)
);

const getExclusiveResolutionDiscounts = (
  m?: MarketplaceModel | null,
): { entries: [string, number][]; hasDifferentRates: boolean } | null => (
  getUserModelResolutionDiscounts(m) ?? getSiteFloorResolutionDiscounts(m)
);

const isSiteFloorExclusive = (m?: MarketplaceModel | null): boolean => (
  getUserModelDiscount(m) === null
  && getUserModelCacheReadDiscount(m) === null
  && !getUserModelResolutionDiscounts(m)
  && (
    getSiteFloorDiscount(m) !== null
    || getSiteFloorCacheReadDiscount(m) !== null
    || Boolean(getSiteFloorResolutionDiscounts(m))
  )
);

const getModelDiscountFlags = (model: MarketplaceModel): Record<DiscountFilterKey, boolean> => {
  const variants = model.variants?.length ? model.variants : [model];
  let hasDiscount = false;
  let hasResolution = false;
  let hasLimited = false;
  let hasUser = false;
  let hasUserResolution = false;
  for (const v of variants) {
    const rInfo = getVariantResolutionDiscounts(v);
    const effDisc = rInfo ? rInfo.minDiscount : getEffectiveMarketplaceDiscount(v);
    if (effDisc !== null) hasDiscount = true;
    if (rInfo?.hasDifferentRates) hasResolution = true;
    if (hasTimedLimitedDiscount(v)) hasLimited = true;
    if (getExclusiveModelDiscount(v) !== null || getExclusiveCacheReadDiscount(v) !== null) {
      hasUser = true;
    }
    if (getExclusiveResolutionDiscounts(v)) {
      hasUser = true;
      hasUserResolution = true;
    }
  }
  if (!hasLimited && hasTimedLimitedDiscount(model)) {
    hasLimited = true;
  }
  return {
    user: hasUser,
    limited: hasDiscount && hasLimited,
    resolution: (hasDiscount && hasResolution) || hasUserResolution,
    discount: hasDiscount,
  };
};

// 计费类型中文
const getBillingLabel = (billing: any, tp: any) => {
  if (!billing) return null;
  switch (billing.billing_type) {
    case 'tokens': return tp('billing_tokens');
    case 'requests': return tp('billing_requests');
    case 'duration':
      return (billing.billing_rule === 'video_seconds_io' || billing.billing_rule === 'video_seconds_ref' || billing.billing_rule === 'kling4_video')
        ? tp('billing_duration_io', '按输入/输出时长')
        : tp('billing_duration');
    case 'tiered': return tp('billing_tiered');
    default: return billing.billing_type;
  }
};

const LOBE_DEFAULT_ICON =
  "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%239ca3af' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z'/%3E%3Cpath d='M12 12l8-4.5M12 12v9M12 12L4 7.5'/%3E%3C/svg%3E";

const KNOWN_BRAND_LOGO_MAP: Record<string, string> = {
  // 中文厂商与品牌
  火山引擎: 'volcengine',
  字节跳动: 'bytedance',
  字节: 'bytedance',
  谷歌: 'google',
  阿里云: 'alibaba',
  阿里: 'alibaba',
  通义千问: 'qwen',
  通义: 'qwen',
  腾讯云: 'tencent',
  腾讯: 'tencent',
  '可灵 ai': 'kling',
  可灵: 'kling',
  快手: 'kling',
  智谱: 'zhipu',
  智谱ai: 'zhipu',
  百川: 'baichuan',
  百川智能: 'baichuan',
  百度: 'baidu',
  文心一言: 'baidu',
  文心: 'baidu',
  月之暗面: 'kimi',
  阶跃星辰: 'stepfun',
  零一万物: 'yi',
  商汤: 'sensenova',
  日日新: 'sensenova',
  深度求索: 'deepseek',
  海螺: 'minimax',
  海螺ai: 'minimax',
  // 常见英文与别名（含空格与连字符变体）
  volcengine: 'volcengine',
  bytedance: 'bytedance',
  byteplus: 'byteplus',
  alibaba: 'alibaba',
  alibabacloud: 'alibabacloud',
  'alibaba cloud': 'alibaba',
  tencent: 'tencent',
  'tencent cloud': 'tencent',
  google: 'google',
  'google cloud': 'google',
  kling: 'kling',
  'kling ai': 'kling',
  zhipu: 'zhipu',
  'zhipu ai': 'zhipu',
  chatglm: 'chatglm',
  glm: 'glm',
  baichuan: 'baichuan',
  baidu: 'baidu',
  stepfun: 'stepfun',
  sensenova: 'sensenova',
  deepseek: 'deepseek',
  minimax: 'minimax',
  openai: 'openai',
  anthropic: 'anthropic',
  claude: 'claude',
  meta: 'meta',
  mistral: 'mistral',
  cohere: 'cohere',
  stability: 'stability',
  midjourney: 'midjourney',
  runway: 'runway',
  suno: 'suno',
  udio: 'udio',
};

let iconVersions: Record<string, string> = {};

const withIconVersion = (src: string) => {
  if (!src.startsWith('/assets/icons/')) return src;
  const file = src.split('/').pop() || '';
  const name = file.replace(/\.svg(?:\?.*)?$/i, '');
  const version = iconVersions[name];
  if (version && !src.includes('v=')) {
    return `${src}${src.includes('?') ? '&' : '?'}v=${encodeURIComponent(version)}`;
  }
  return withLobeIconVersion(src);
};

const resolveDirectLobeIcon = (candidate?: string | null): string | null => {
  const raw = (candidate || '').trim();
  if (!raw) return null;
  if (
    raw.startsWith('http://') ||
    raw.startsWith('https://') ||
    raw.startsWith('/') ||
    raw.startsWith('data:')
  ) {
    return withIconVersion(raw);
  }
  const cleaned = raw.replace(/\.svg$/i, '').trim();
  if (/^[a-z0-9_-]+$/i.test(cleaned)) {
    const slug = iconVersions[cleaned] ? cleaned : cleaned.toLowerCase();
    return withIconVersion(`/assets/icons/lobe/${slug}.svg`);
  }
  return null;
};

const lobeIconSrc = (
  logo?: string | null,
  providerLogo?: string | null,
  _isLight: boolean = true,
  fallbackName?: string | null
) => {
  const direct = resolveDirectLobeIcon(logo) || resolveDirectLobeIcon(providerLogo);
  if (direct) return direct;

  const rawCandidate = (logo || providerLogo || fallbackName || '').trim();
  if (!rawCandidate) return LOBE_DEFAULT_ICON;

  // 完整 URL、Data URI 或站内绝对路径直接返回。图标文件与站点图标库预览同一份，不另换资源。
  if (
    rawCandidate.startsWith('http://') ||
    rawCandidate.startsWith('https://') ||
    rawCandidate.startsWith('/') ||
    rawCandidate.startsWith('data:')
  ) {
    return withIconVersion(rawCandidate);
  }

  // 常见品牌中英文别名智能映射
  const cleaned = rawCandidate.replace(/\.svg$/i, '').trim().toLowerCase();
  const matchedLogo = KNOWN_BRAND_LOGO_MAP[cleaned]
    || KNOWN_BRAND_LOGO_MAP[rawCandidate.trim()]
    || Object.keys(KNOWN_BRAND_LOGO_MAP).find(k => {
      if (k.length < 2) return false;
      if (/^[a-z0-9_-]+$/i.test(k)) {
        const idx = cleaned.indexOf(k);
        if (idx === -1) return false;
        const before = idx === 0 ? '' : cleaned[idx - 1];
        if (before && /[a-z]/i.test(before)) return false;
        return true;
      }
      return cleaned.includes(k);
    });
  const name = matchedLogo ? (KNOWN_BRAND_LOGO_MAP[matchedLogo] || matchedLogo) : cleaned.replace(/\s+/g, '');
  return withIconVersion(`/assets/icons/lobe/${name}.svg`);
};

/** 图标加载失败时降级到默认图；保持默认图标显示 */
const handleLobeIconError = (e: React.SyntheticEvent<HTMLImageElement>) => {
  const img = e.currentTarget;
  img.onerror = null;
  img.style.filter = 'none';
  if (img.src !== LOBE_DEFAULT_ICON) {
    img.src = LOBE_DEFAULT_ICON;
  }
};

/** 所有变体均无绑定可用渠道时视为暂不可用 */
const isModelUnavailable = (model: any) =>
  (model?.variants || [model]).every(
    (v: any) => !Array.isArray(v?.ha_subchannels) || v.ha_subchannels.length === 0
  );

/** 高可用组可对应多个上游；倍率相同则计价相同，按倍率升序排列且相同倍率只保留一条展示（合并时只要任一为 HA 即保留 is_ha） */
function uniqueSubchannelsByRate(subs: any[]) {
  const sorted = [...subs].sort((a, b) => (Number(a?.rate) || 1) - (Number(b?.rate) || 1));
  const byKey = new Map<string, any>();
  for (const sub of sorted) {
    const key = (Number(sub?.rate) || 1).toFixed(6);
    const existing = byKey.get(key);
    if (existing) {
      if (sub?.is_ha && !existing.is_ha) {
        byKey.set(key, { ...existing, is_ha: true });
      }
    } else {
      byKey.set(key, sub);
    }
  }
  return Array.from(byKey.values());
}

const NEW_MODEL_WINDOW_MS = 7 * 24 * 60 * 60 * 1000;
const isNewModel = (model: { created_at?: string; variants?: { created_at?: string }[] }) => {
  const cutoff = Date.now() - NEW_MODEL_WINDOW_MS;
  const stamps = [model.created_at, ...(model.variants || []).map(v => v.created_at)];
  return stamps.some(createdAt => {
    const t = parseApiTimeAsUtc(createdAt);
    return !!t && t.getTime() >= cutoff;
  });
};

/** 与站点图标库预览一致，不按主题反色。 */
const getLogoFilter = (_logoName?: string, _isLight = true, _resolvedSrc?: string) => 'none';

interface CopyModelIdButtonProps {
  modelId: string;
  isLight: boolean;
  c: any;
}

const CopyModelIdButton: React.FC<CopyModelIdButtonProps> = ({ modelId, isLight, c }) => {
  const { t: tp } = useTranslation('model_marketplace');
  const [copied, setCopied] = useState(false);

  const handleCopy = async (e: React.MouseEvent) => {
    e.stopPropagation();
    const ok = await copyToClipboard(modelId);
    if (ok) {
      setCopied(true);
      setTimeout(() => {
        setCopied(false);
      }, 1500);
    }
  };

  return (
    <Tooltip title={copied ? tp('copied') : tp('copy_model_id')}>
      <Button
        type="text"
        size="small"
        icon={<CopyOutlined style={{ fontSize: 11 }} />}
        onClick={handleCopy}
        style={{
          color: c.text3,
          padding: 0,
          width: 18,
          height: 18,
          minWidth: 18,
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          borderRadius: 4
        }}
      />
    </Tooltip>
  );
};

const MpSkel = ({ width, height, radius = 8, style }: { width: number | string; height: number; radius?: number; style?: React.CSSProperties }) => (
  <div className="mp-skel" style={{ width, height, borderRadius: radius, flexShrink: 0, ...style }} />
);

const cardRevealDelayMs = (index: number, id: number | string) => {
  const numId = typeof id === 'number' ? id : parseInt(String(id), 10) || 0;
  const n = Math.imul(numId | 0, 2654435761) >>> 0;
  return index * 26 + (n % 16);
};

const MarketplaceModelsSkeleton = ({ isGrid, isXs }: { isGrid: boolean; isXs: boolean }) => {
  const count = isXs ? 4 : 9;
  return (
    <div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
        <MpSkel width={18} height={18} radius={6} />
        <MpSkel width={72} height={16} radius={6} />
        <MpSkel width={40} height={20} radius={10} />
      </div>
      <div
        className="mp-grid"
        style={isGrid
          ? { display: 'grid', gridTemplateColumns: isXs ? '1fr' : MP_GRID_TEMPLATE_COLUMNS, gap: MP_GRID_GAP }
          : { display: 'flex', flexDirection: 'column', gap: 12 }
        }
      >
        {Array.from({ length: count }, (_, i) => (
          <div
            key={i}
            className="mp-card mp-skel-card"
            style={{
              display: 'flex',
              flexDirection: 'column',
              padding: isGrid ? 15 : '16px 20px',
              minHeight: isGrid ? undefined : 88,
              borderRadius: 5,
              cursor: 'default',
              pointerEvents: 'none',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'flex-start', gap: isGrid ? 8 : 12 }}>
              <MpSkel width={isGrid ? 48 : 20} height={isGrid ? 48 : 20} radius={5} />
              <div style={{ flex: 1, minWidth: 0, paddingTop: 2 }}>
                <MpSkel width="72%" height={isGrid ? 18 : 16} radius={6} />
                <MpSkel width="38%" height={12} radius={6} style={{ marginTop: isGrid ? 4 : 6 }} />
              </div>
            </div>
            {isGrid && <div style={{ flex: 1, minHeight: 10 }} />}
            <div style={{
              display: 'grid',
              gridTemplateColumns: isGrid ? '1fr 1fr' : '1fr',
              gap: 16,
              marginTop: isGrid ? 0 : 12,
              paddingTop: isGrid ? 10 : 0,
            }}>
              <div>
                <MpSkel width={40} height={12} radius={4} />
                <MpSkel width={88} height={16} radius={6} style={{ marginTop: 8 }} />
              </div>
              {isGrid && (
                <div>
                  <MpSkel width={40} height={12} radius={4} />
                  <MpSkel width={96} height={16} radius={6} style={{ marginTop: 8 }} />
                </div>
              )}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
};

const ModelMarketplace: React.FC = () => {
  const { t: _t, i18n } = useTranslation();
  const { t: tp } = useTranslation('model_marketplace');
  const uiLang = marketplaceLang(i18n.language);
  const displayClassName = (
    name?: string,
    nameEn?: string,
    fallback = tp('other_category', 'Other')
  ) => localizedClassificationName(name, nameEn, i18n.language, fallback);
  const localizedModelDescription = (model: MarketplaceModel | any) => {
    if (uiLang !== 'zh' && uiLang !== 'zh-TW') {
      if (model.description_en) return model.description_en;
      const sourceDescription = model.description || model.model_description || '';
      return CJK_PATTERN.test(sourceDescription) ? '' : sourceDescription;
    }
    return model.description || model.model_description || '';
  };
  const { themeMode, toggleTheme } = useThemeStore();
  const { settings } = useSettingsStore();
  const enableThemeToggle = settings?.site?.enable_theme_toggle !== false;
  const enableMultilingual = settings?.site?.enable_multilingual !== false;
  const navigate = useNavigate();
  const { user, logout } = useAuthStore();
  const [selectedCurrencyCode, setSelectedCurrencyCode] = useState<string>('');
  const [agreement, setAgreement] = useState<any>(settings?.agreement || null);

  const [announcementsDrawerVisible, setAnnouncementsDrawerVisible] = useState(false);
  const [announcements, setAnnouncements] = useState<Announcement[]>([]);
  const [unreadCount, setUnreadCount] = useState(0);
  const [activePlugins, setActivePlugins] = useState<any[]>(() => peekActivePlugins() ?? []);
  const [pluginsReady, setPluginsReady] = useState<boolean>(() => peekActivePlugins() !== null);
  const [couponCampaign, setCouponCampaign] = useState<{ id: number; route_key?: string; template_key?: string } | null>(
    () => (user ? (peekPlacementCouponCampaign('model_marketplace_nav') ?? null) : null),
  );
  const [couponCampaignResolved, setCouponCampaignResolved] = useState<boolean>(
    () => !user || peekPlacementCouponCampaign('model_marketplace_nav') !== undefined,
  );

  const isPluginVisibleForUser = (pluginName: string) => {
    const plugin = activePlugins.find((p: any) => p.name === pluginName);
    return isPluginAccessibleForUser(plugin, user, { settings });
  };

  useEffect(() => {
    fetchActivePlugins()
      .then((res) => {
        if (Array.isArray(res?.active_plugins)) {
          setActivePlugins(res.active_plugins);
        }
        setPluginsReady(true);
      })
      .catch(() => {
        setPluginsReady(true);
      });
  }, []);

  useEffect(() => {
    if (!user || (pluginsReady && !isPluginVisibleForUser('marketing_membership'))) {
      setCouponCampaign(null);
      setCouponCampaignResolved(true);
      return;
    }
    let dead = false;
    fetchPlacementCouponCampaign('model_marketplace_nav')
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
  }, [user, pluginsReady, activePlugins, user?.role, user?.user_group, user?.level_id]);
  const showMarketingMembership = !!user && isPluginVisibleForUser('marketing_membership');
  const headerNavReady = pluginsReady && (!showMarketingMembership || couponCampaignResolved);

  const [accessState, setAccessState] = useState<'loading' | 'ready' | 'forbidden' | 'disabled' | 'redirecting'>('loading');
  const loading = accessState === 'loading' || accessState === 'redirecting';
  const forbidden = accessState === 'forbidden';
  const pluginDisabled = accessState === 'disabled';
  const [models, setModels] = useState<MarketplaceModel[]>([]);
  const [groupedModels, setGroupedModels] = useState<MarketplaceModel[]>([]);
  const [providers, setProviders] = useState<FilterItem[]>([]);
  const [types, setTypes] = useState<FilterItem[]>([]);
  const [trendingConfig, setTrendingConfig] = useState<any>(null);
  const [priceHistoryConfig, setPriceHistoryConfig] = useState<PriceHistoryConfig>(() =>
    normalizePriceHistoryConfig(),
  );
  const [availabilityConfig, setAvailabilityConfig] = useState<MarketplaceAvailabilityConfig>(() =>
    normalizeAvailabilityConfig(),
  );
  const [availabilityMap, setAvailabilityMap] = useState<Record<string, PublicAvailabilitySummary>>({});
  const [availabilityBucketHours, setAvailabilityBucketHours] = useState<string[]>([]);
  const [availabilityFilter, setAvailabilityFilter] = useState<'all' | AvailabilityStatus>('all');
  const [availabilityDetailVariants, setAvailabilityDetailVariants] = useState<PublicAvailabilityDetailVariant[]>([]);
  const [adminLevelSwitch, setAdminLevelSwitch] = useState<AdminLevelSwitchState | null>(null);
  const [previewLevelId, setPreviewLevelId] = useState<number | null>(() =>
    readStoredPreviewLevelId(Boolean(user)),
  );
  const [switchingPreviewLevel, setSwitchingPreviewLevel] = useState<boolean>(false);
  const [previewRenderKey, setPreviewRenderKey] = useState<number>(0);
  const [levelSwitchOpen, setLevelSwitchOpen] = useState<boolean>(false);
  const [levelSwitchSearch, setLevelSwitchSearch] = useState<string>('');
  const fetchSeqRef = useRef<number>(0);
  const [pricingDetailTab, setPricingDetailTab] = useState<'pricing' | 'history'>('pricing');
  const [priceHistoryItems, setPriceHistoryItems] = useState<any[]>([]);
  const [loadingPriceHistory, setLoadingPriceHistory] = useState<boolean>(false);
  const pricingTabContainerRef = useRef<HTMLDivElement>(null);
  const pricingTabBtnRef = useRef<HTMLButtonElement>(null);
  const historyTabBtnRef = useRef<HTMLButtonElement>(null);
  const pricingTabMeasuredRef = useRef(false);
  const [pricingTabIndicator, setPricingTabIndicator] = useState<{ x: number; width: number; animate: boolean }>({
    x: 3,
    width: 0,
    animate: false,
  });
  const [sortBy, setSortBy] = useState<'popular' | 'name' | 'newest'>('popular');
  const location = useLocation();
  const routeParams = useParams();
  const routeSplat = (routeParams['*'] || '').replace(/^\/+|\/+$/g, '');
  const [searchParams, setSearchParams] = useSearchParams();
  const [selectedModel, _setSelectedModel] = useState<MarketplaceModel | null>(null);
  const [visibleCount, setVisibleCount] = useState(MARKETPLACE_BATCH);
  const modelsScrollRef = useRef<HTMLElement>(null);
  const loadMoreRef = useRef<HTMLDivElement>(null);
  const marketplaceBasePath = '/models';

  useLayoutEffect(() => {
    document.getElementById('mp-ssr-shell')?.remove();
    document.getElementById('mp-ssr-style')?.remove();
    document.getElementById('mp-ssr-js')?.remove();
    document.documentElement.classList.remove('mp-js');
  }, []);

  const typeParam = searchParams.get('type') || searchParams.get('category') || searchParams.get('type_id');
  const providerParam = searchParams.get('provider') || searchParams.get('providers') || searchParams.get('provider_id');
  const qParam = searchParams.get('q') || searchParams.get('keyword');
  const tabParam = searchParams.get('tab') || searchParams.get('view');
  const selectedType = resolveFilterId(typeParam, types);
  const selectedTypeObj = selectedType !== null
    ? types.find((t) => String(t.id) === String(selectedType))
    : undefined;
  const selectedProvider = resolveFilterId(providerParam, providers, (item, token) =>
    item.provider_type?.toLowerCase() === token,
  );
  const searchKeyword = qParam ?? '';
  const showTrending = Boolean(trendingConfig?.enabled);
  const showLiveQuotes = Boolean(priceHistoryConfig?.live_quotes_enabled);
  const activeView: 'trending' | 'quotes' | 'models' =
    (tabParam === 'quotes' || tabParam === 'live_quotes') && showLiveQuotes
      ? 'quotes'
      : tabParam === 'trending' && showTrending
        ? 'trending'
        : tabParam === 'models' || typeParam || providerParam || qParam
          ? 'models'
          : showTrending
            ? 'trending'
            : 'models';

  const patchMarketplaceParams = (patch: MarketplaceQueryPatch) => {
    const next = new URLSearchParams(searchParams);
    if (patch.tab) {
      next.set('tab', patch.tab);
      next.delete('view');
    }
    if (patch.type !== undefined) {
      next.delete('category');
      next.delete('type_id');
      if (patch.type === null) next.delete('type');
      else next.set('type', String(patch.type));
    }
    if (patch.provider !== undefined) {
      next.delete('providers');
      next.delete('provider_id');
      if (patch.provider === null) next.delete('provider');
      else next.set('provider', String(patch.provider));
    }
    if (patch.q !== undefined) {
      next.delete('keyword');
      if (patch.q) next.set('q', patch.q);
      else next.delete('q');
    }
    if (patch.closeModel) {
      next.delete('model');
      next.delete('mid');
      _setSelectedModel(null);
      if (location.pathname !== marketplaceBasePath) {
        const qs = next.toString();
        navigate({ pathname: marketplaceBasePath, search: qs ? `?${qs}` : '' });
        return;
      }
    }
    setSearchParams(next);
  };

  const setSelectedModel = (model: MarketplaceModel | null) => {
    _setSelectedModel(model);
    const newParams = new URLSearchParams(searchParams);
    newParams.delete('model');
    newParams.delete('mid');
    const qs = newParams.toString();
    if (model) {
      const detailPath = buildMarketplaceModelPath(marketplaceBasePath, model);
      navigate({
        pathname: detailPath,
        search: qs ? `?${qs}` : '',
      });
      return;
    }
    if (location.pathname !== marketplaceBasePath) {
      navigate({ pathname: marketplaceBasePath, search: qs ? `?${qs}` : '' });
    } else {
      setSearchParams(newParams);
    }
  };

  const handleNavHome = () => {
    _setSelectedModel(null);
    const newParams = new URLSearchParams();
    if (showTrending) {
      newParams.set('tab', 'trending');
    } else {
      newParams.set('tab', 'models');
    }
    const qs = newParams.toString();
    if (location.pathname !== marketplaceBasePath) {
      navigate({ pathname: marketplaceBasePath, search: qs ? `?${qs}` : '' });
    } else {
      setSearchParams(newParams);
    }
  };

  const handleNavTrending = () => {
    patchMarketplaceParams({
      tab: 'trending',
      type: null,
      provider: null,
      q: null,
      closeModel: true,
    });
  };

  const handleNavLiveQuotes = () => {
    patchMarketplaceParams({
      tab: 'quotes',
      type: null,
      provider: null,
      q: null,
      closeModel: true,
    });
  };

  const handleNavAllModels = () => {
    patchMarketplaceParams({
      tab: 'models',
      type: null,
      closeModel: true,
    });
  };

  const handleNavType = (t: FilterItem) => {
    patchMarketplaceParams({
      tab: 'models',
      type: selectedType !== null && String(selectedType) === String(t.id) ? null : t.id,
      closeModel: true,
    });
  };

  useLayoutEffect(() => {
    const legacyQueryModel = (searchParams.get('mid') || searchParams.get('model') || '').trim();
    const hasRouteTarget = Boolean(routeSplat || legacyQueryModel);

    if (hasRouteTarget && (groupedModels.length > 0 || models.length > 0)) {
      const found = resolveMarketplaceModelByRoute(routeSplat, legacyQueryModel, groupedModels, models);
      if (found) {
        if (selectedModel !== found) {
          _setSelectedModel(found);
        }
        // 统一收敛规范地址为 /models/{mid}/{model_id}（兼容短链 /models/:mid、旧 slug 与历史 ?model= 外链）
        const canonicalPath = buildMarketplaceModelPath(marketplaceBasePath, found);
        if (
          location.pathname !== canonicalPath ||
          searchParams.has('model') ||
          searchParams.has('mid')
        ) {
          const cleanParams = new URLSearchParams(searchParams);
          cleanParams.delete('model');
          cleanParams.delete('mid');
          const qs = cleanParams.toString();
          navigate(
            {
              pathname: canonicalPath,
              search: qs ? `?${qs}` : '',
            },
            { replace: true },
          );
        }
      } else if (!loading) {
        if (selectedModel) {
          _setSelectedModel(null);
        }
        if (routeSplat) {
          const cleanParams = new URLSearchParams(searchParams);
          cleanParams.delete('model');
          cleanParams.delete('mid');
          const qs = cleanParams.toString();
          navigate(
            { pathname: marketplaceBasePath, search: qs ? `?${qs}` : '' },
            { replace: true },
          );
        }
      }
    } else if (!hasRouteTarget && selectedModel) {
      _setSelectedModel(null);
    }
  }, [routeSplat, location.pathname, searchParams, groupedModels, models, loading, marketplaceBasePath, navigate]);
  const [viewMode, setViewMode] = useState<'list' | 'grid'>('grid');
  const [showDiscount, setShowDiscount] = useState(() => {
    try {
      return localStorage.getItem('model_marketplace_discount_display') !== '0';
    } catch {
      return true;
    }
  });
  const setDiscountDisplay = (on: boolean) => {
    setShowDiscount(on);
    if (!on) setSelectedDiscountTag(null);
    try {
      localStorage.setItem('model_marketplace_discount_display', on ? '1' : '0');
    } catch {
      /* 隐私模式写不进本地存储时，本次会话仍然生效 */
    }
  };
  const [selectedDiscountTag, setSelectedDiscountTag] = useState<DiscountFilterKey | null>(null);
  const activeDiscountTag = showDiscount ? selectedDiscountTag : null;
  const screens = useBreakpoint();
  const [collapsed, setCollapsed] = useState(() => {
    try {
      if (typeof window !== 'undefined' && window.innerWidth <= 576) {
        return true;
      }
      const saved = localStorage.getItem('model_marketplace_sidebar_collapsed');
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
    localStorage.setItem('model_marketplace_sidebar_collapsed', JSON.stringify(val));
  };

  // 从 settings store 派生站点信息，不再独立调 /settings 接口
  const siteName = settings?.site?.name || 'Tkeapi';
  const siteLogo = settings?.site?.logo || '';
  const currencySymbol = settings?.currency?.currency_symbol || '¥';
  const auxiliaryCurrencies = useMemo(() => {
    const list = settings?.currency?.auxiliary_currencies;
    return Array.isArray(list) ? list.filter(c => c.enabled) : [];
  }, [settings?.currency?.auxiliary_currencies]);

  useEffect(() => {
    if (settings?.agreement) setAgreement(settings.agreement);
  }, [settings?.agreement]);

  useEffect(() => {
    fetchData(previewLevelId, { silent: false });
  }, []);

  // 客户端路由切换模型/视图/语言时，同步刷新 <head> 内 canonical / description / alternate(.md) / OG / Schema.org JSON-LD（SEO & GEO）
  useEffect(() => {
    if (typeof document === 'undefined' || typeof window === 'undefined') return;
    const mpLang = marketplaceLang(i18n.language);
    document.documentElement.lang = mpLang === 'zh' ? 'zh-CN' : mpLang;

    const origin = window.location.origin;
    const currencyCode = (settings?.currency?.default_currency || 'CNY').toUpperCase();
    const mpTitleLabel = tp('page_title', '模型广场');

    let fullTitle = `${siteName} - ${mpTitleLabel}`;
    let metaDesc = '';
    let canonicalRel = marketplaceBasePath;
    let ogType = 'website';
    let jsonLdPayload: Record<string, any>;

    if (selectedModel) {
      const displayTitle = selectedModel.original_id || selectedModel.name || selectedModel.model_id;
      const callId = getMarketplacePrimaryCallModelId(selectedModel);
      const mid = getMarketplacePrimaryMid(selectedModel);
      const providerText = selectedModel.provider_name || '';
      const typeText = selectedModel.type_name || '';
      const rawDesc =
        (selectedModel.description || selectedModel.model_description || '').replace(/\s+/g, ' ').trim();

      canonicalRel = buildMarketplaceModelPath(marketplaceBasePath, selectedModel);
      ogType = 'product';
      fullTitle =
        displayTitle.toLowerCase() === callId.toLowerCase()
          ? `${displayTitle}${providerText ? ` (${providerText})` : ''} - ${mpTitleLabel} - ${siteName}`
          : `${displayTitle} (${callId}) - ${mpTitleLabel} - ${siteName}`;

      const specPrefix = mpLang.startsWith('zh')
        ? `${displayTitle}（API 模型 ID: ${callId}${mid ? `, MID: ${mid}` : ''}）${providerText ? ` · ${providerText}` : ''}${typeText ? ` · ${typeText}` : ''}。`
        : `${displayTitle} (API model: ${callId}${mid ? `, MID: ${mid}` : ''})${providerText ? ` by ${providerText}` : ''}${typeText ? ` (${typeText})` : ''}.`;
      metaDesc = (rawDesc ? `${specPrefix} ${rawDesc}` : specPrefix).slice(0, 160);

      const absCanonical = `${origin}${canonicalRel}`;
      const variants = marketplaceVariants(selectedModel);
      const startingRates: number[] = [];
      for (const v of variants) {
        if (v.billing_invalid || !v.billing) continue;
        const disc =
          Number(v.global_discount_enabled) === 1 &&
          v.global_discount !== undefined &&
          Number.isFinite(Number(v.global_discount))
            ? Math.max(0, Number(v.global_discount))
            : 1;
        for (const rk of ['prompt_rate', 'fixed_rate', 'duration_rate', 'completion_rate']) {
          const rVal = Number(v.billing[rk]);
          if (Number.isFinite(rVal) && rVal > 0) {
            startingRates.push(Number((rVal * disc).toFixed(4)));
            break;
          }
        }
      }

      const appNode: Record<string, any> = {
        '@type': 'SoftwareApplication',
        name: displayTitle,
        identifier: callId,
        sku: mid || undefined,
        description: metaDesc,
        url: absCanonical,
        inLanguage: document.documentElement.lang,
        applicationCategory: typeText || 'AIApplication',
        operatingSystem: 'Web, REST API',
        provider: {
          '@type': 'Organization',
          name: siteName,
        },
      };
      if (providerText) {
        appNode.brand = { '@type': 'Organization', name: providerText };
      }
      if (startingRates.length > 0) {
        appNode.offers = {
          '@type': 'Offer',
          price: String(Math.min(...startingRates)),
          priceCurrency: currencyCode,
          availability: 'https://schema.org/InStock',
          url: absCanonical,
        };
      }

      jsonLdPayload = {
        '@context': 'https://schema.org',
        '@graph': [
          appNode,
          {
            '@type': 'BreadcrumbList',
            itemListElement: [
              {
                '@type': 'ListItem',
                position: 1,
                name: mpTitleLabel,
                item: `${origin}${marketplaceBasePath}`,
              },
              ...(typeText
                ? [
                    {
                      '@type': 'ListItem',
                      position: 2,
                      name: typeText,
                      item: `${origin}${marketplaceBasePath}?tab=models&type=${encodeURIComponent(String(selectedModel.type_id || ''))}`,
                    },
                  ]
                : []),
              {
                '@type': 'ListItem',
                position: typeText ? 3 : 2,
                name: `${displayTitle} (${callId})`,
                item: absCanonical,
              },
            ],
          },
        ],
      };
    } else {
      if (activeView === 'quotes') {
        fullTitle = `${tp('live_quotes', '实时报价')} - ${mpTitleLabel} - ${siteName}`;
      } else {
        fullTitle = `${mpTitleLabel} - ${siteName}`;
      }
      const listSource = groupedModels.length > 0 ? groupedModels : models;
      metaDesc = mpLang.startsWith('zh')
        ? `${siteName} ${mpTitleLabel}提供 ${listSource.length} 款主流 AI 大模型统一 API 接入、实时折扣报价与透明计费说明。`
        : `Explore ${listSource.length} AI models on ${siteName} ${mpTitleLabel} with unified OpenAI/Anthropic/Gemini compatible API model IDs and live pricing.`;

      const absCanonical = `${origin}${canonicalRel}`;
      jsonLdPayload = {
        '@context': 'https://schema.org',
        '@graph': [
          {
            '@type': 'CollectionPage',
            name: fullTitle,
            description: metaDesc,
            url: absCanonical,
            inLanguage: document.documentElement.lang,
            mainEntity: {
              '@type': 'ItemList',
              numberOfItems: listSource.length,
              itemListElement: listSource.slice(0, 60).map((m, idx) => ({
                '@type': 'ListItem',
                position: idx + 1,
                name: m.original_id || m.name || m.model_id,
                url: `${origin}${buildMarketplaceModelPath(marketplaceBasePath, m)}`,
              })),
            },
          },
        ],
      };
    }

    document.title = fullTitle;
    const absCanonical = `${origin}${canonicalRel}`;
    const absMarkdown = `${origin}${canonicalRel}.md`;

    const upsertMeta = (attr: 'name' | 'property', key: string, content: string) => {
      let el = document.head.querySelector(`meta[${attr}="${key}"]`) as HTMLMetaElement | null;
      if (!el) {
        el = document.createElement('meta');
        el.setAttribute(attr, key);
        document.head.appendChild(el);
      }
      el.setAttribute('content', content);
    };
    const upsertLink = (selector: string, attrs: Record<string, string>) => {
      let el = document.head.querySelector(selector) as HTMLLinkElement | null;
      if (!el) {
        el = document.createElement('link');
        document.head.appendChild(el);
      }
      for (const [k, v] of Object.entries(attrs)) {
        el.setAttribute(k, v);
      }
    };

    upsertLink('link[rel="canonical"]', { rel: 'canonical', href: absCanonical });
    upsertLink('link[rel="alternate"][type="text/markdown"]', {
      rel: 'alternate',
      type: 'text/markdown',
      href: absMarkdown,
      title: 'Markdown',
    });
    upsertMeta('name', 'description', metaDesc);
    upsertMeta('property', 'og:type', ogType);
    upsertMeta('property', 'og:site_name', siteName);
    upsertMeta('property', 'og:title', fullTitle);
    upsertMeta('property', 'og:description', metaDesc);
    upsertMeta('property', 'og:url', absCanonical);
    upsertMeta('name', 'twitter:card', 'summary');
    upsertMeta('name', 'twitter:title', fullTitle);
    upsertMeta('name', 'twitter:description', metaDesc);

    let ldScript = document.getElementById('mp-json-ld') as HTMLScriptElement | null;
    if (!ldScript) {
      ldScript = document.createElement('script');
      ldScript.id = 'mp-json-ld';
      ldScript.type = 'application/ld+json';
      document.head.appendChild(ldScript);
    }
    ldScript.textContent = JSON.stringify(jsonLdPayload);
  }, [
    selectedModel,
    activeView,
    siteName,
    tp,
    i18n.language,
    groupedModels,
    models,
    marketplaceBasePath,
    settings?.currency?.default_currency,
  ]);

  const showPriceHistoryTab = priceHistoryConfig?.enabled !== false;
  const showAvailabilityInDetail = Boolean(availabilityConfig.enabled && availabilityConfig.show_in_detail);
  const showAvailabilityInList = Boolean(availabilityConfig.enabled && availabilityConfig.show_in_list);
  const showAvailabilityFilterBar = Boolean(
    showAvailabilityInList && availabilityConfig.show_status_filter,
  );
  const activeAvailabilityFilter: 'all' | AvailabilityStatus = showAvailabilityFilterBar
    ? availabilityFilter
    : 'all';

  const availabilityDetailByMid = useMemo(() => {
    const map: Record<string, PublicAvailabilityDetailVariant> = {};
    availabilityDetailVariants.forEach((v) => {
      if (v.mid) map[v.mid] = v;
    });
    return map;
  }, [availabilityDetailVariants]);

  useEffect(() => {
    pricingTabMeasuredRef.current = false;
    setPricingDetailTab('pricing');
    setPriceHistoryItems([]);
    setAvailabilityDetailVariants([]);
  }, [getMarketplaceModelUniqueKey(selectedModel)]);

  useLayoutEffect(() => {
    if (!selectedModel || !showPriceHistoryTab) return undefined;
    const update = () => {
      const activeEl = pricingDetailTab === 'history' ? historyTabBtnRef.current : pricingTabBtnRef.current;
      if (!activeEl) return;
      const animate = pricingTabMeasuredRef.current;
      pricingTabMeasuredRef.current = true;
      setPricingTabIndicator((prev) => {
        if (prev.x === activeEl.offsetLeft && prev.width === activeEl.offsetWidth && prev.animate === animate) {
          return prev;
        }
        return {
          x: activeEl.offsetLeft,
          width: activeEl.offsetWidth,
          animate,
        };
      });
    };
    update();
    const parent = pricingTabContainerRef.current;
    if (!parent || typeof ResizeObserver === 'undefined') return undefined;
    const ro = new ResizeObserver(update);
    ro.observe(parent);
    if (pricingTabBtnRef.current) ro.observe(pricingTabBtnRef.current);
    if (historyTabBtnRef.current) ro.observe(historyTabBtnRef.current);
    return () => ro.disconnect();
  }, [pricingDetailTab, priceHistoryItems.length, selectedModel, showPriceHistoryTab]);

  useEffect(() => {
    const needSummary = Boolean(
      availabilityConfig.enabled &&
        (availabilityConfig.show_in_list || availabilityConfig.show_in_detail),
    );
    if (accessState !== 'ready' || !needSummary) {
      setAvailabilityMap({});
      setAvailabilityBucketHours([]);
      return undefined;
    }
    let cancelled = false;
    let lastFetchedAt = 0;
    const fetchSummary = () => {
      lastFetchedAt = Date.now();
      (
        request.get('/marketplace/public/availability', {
          params: previewLevelId ? { preview_level_id: previewLevelId } : undefined,
          skipErrorHandler: true,
        } as any) as Promise<any>
      )
        .then((res) => {
          if (cancelled || !res) return;
          if (res.enabled === false) {
            setAvailabilityMap({});
            setAvailabilityBucketHours([]);
            return;
          }
          if (res.items && typeof res.items === 'object') {
            setAvailabilityMap(res.items);
          }
          setAvailabilityBucketHours(Array.isArray(res.bucket_hours) ? res.bucket_hours : []);
        })
        .catch(() => {});
    };
    fetchSummary();
    if (!availabilityConfig.show_in_list) {
      return () => {
        cancelled = true;
      };
    }
    // 仅列表展示开启时按 60s 静默刷新；页面切到后台标签页自动暂停，切回前台且超时再补刷，削减挂机无效请求
    const timer = window.setInterval(() => {
      if (document.visibilityState === 'hidden') return;
      fetchSummary();
    }, 60000);
    const onVisibilityChange = () => {
      if (document.visibilityState === 'visible' && Date.now() - lastFetchedAt >= 60000) {
        fetchSummary();
      }
    };
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [
    accessState,
    availabilityConfig.enabled,
    availabilityConfig.show_in_list,
    availabilityConfig.show_in_detail,
    previewLevelId,
  ]);

  useEffect(() => {
    if (!selectedModel || !showAvailabilityInDetail) {
      return undefined;
    }
    let cancelled = false;
    const variants =
      selectedModel.variants && selectedModel.variants.length > 0
        ? selectedModel.variants
        : [selectedModel];
    const mids = Array.from(
      new Set(variants.map((v) => (v.mid ? String(v.mid).trim() : '')).filter(Boolean)),
    ).join(',');
    if (!mids) {
      setAvailabilityDetailVariants([]);
      return undefined;
    }
    (
      request.get('/marketplace/public/availability/detail', {
        params: {
          mids,
          preview_level_id: previewLevelId ?? undefined,
        },
        skipErrorHandler: true,
      } as any) as Promise<any>
    )
      .then((res) => {
        if (cancelled) return;
        if (res && res.enabled !== false && Array.isArray(res.variants)) {
          setAvailabilityDetailVariants(res.variants);
        } else {
          setAvailabilityDetailVariants([]);
        }
      })
      .catch(() => {
        if (!cancelled) setAvailabilityDetailVariants([]);
      });
    return () => {
      cancelled = true;
    };
  }, [getMarketplaceModelUniqueKey(selectedModel), showAvailabilityInDetail, previewLevelId]);

  useEffect(() => {
    if (!selectedModel || priceHistoryConfig?.enabled === false) {
      return;
    }
    let cancelled = false;
    const variants =
      selectedModel.variants && selectedModel.variants.length > 0
        ? selectedModel.variants
        : [selectedModel];
    const ids = variants
      .map((v) => v.id)
      .filter((id) => id !== undefined && id !== null && Number.isFinite(Number(id)) && Number(id) > 0)
      .join(',');
    const targetMid = selectedModel.mid || variants.find((v) => v.mid)?.mid || '';
    const modelKey = selectedModel.original_id || selectedModel.model_id || '';
    setLoadingPriceHistory(true);
    (
      request.get('/marketplace/public/price-history', {
        params: {
          ids: ids || undefined,
          mid: ids ? undefined : (targetMid || undefined),
          model_id: ids || targetMid ? undefined : (modelKey || undefined),
          limit: 60,
          preview_level_id: previewLevelId ?? undefined,
        },
        skipErrorHandler: true,
      } as any) as Promise<any>
    )
      .then((res) => {
        if (!cancelled && res && Array.isArray(res.items)) {
          const allowedIds = new Set(
            variants
              .map((v) => Number(v.id))
              .filter((id) => Number.isFinite(id) && id > 0),
          );
          const allowedMids = new Set(
            variants
              .map((v) => (v.mid ? String(v.mid).toLowerCase() : ''))
              .filter(Boolean),
          );
          const filtered =
            allowedIds.size > 0
              ? res.items.filter((it: any) => allowedIds.has(Number(it?.model_id)))
              : allowedMids.size > 0
                ? res.items.filter((it: any) => it?.mid && allowedMids.has(String(it.mid).toLowerCase()))
                : res.items;
          setPriceHistoryItems(filtered);
        }
      })
      .catch((e) => {
        console.error('加载模型价格变动历史失败', e);
      })
      .finally(() => {
        if (!cancelled) {
          setLoadingPriceHistory(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [getMarketplaceModelUniqueKey(selectedModel), priceHistoryConfig?.enabled, previewLevelId]);

  useEffect(() => {
    if (accessState !== 'ready') return;
    const fetchAnnouncements = async () => {
      const prefs = parseNotificationPreferences(
        user?.notification_preferences,
        settings?.notification?.low_balance_threshold ?? 100.0,
      );
      if (!shouldShowWebNotifications(prefs, settings?.notification)) {
        setAnnouncements([]);
        setUnreadCount(0);
        return;
      }
      try {
        const response = await (request.get('/announcements/public') as any);
        if (response.data) {
          setAnnouncements(response.data);
          setUnreadCount(response.data.length);
          if (response.data.length > 0) {
            const first = response.data[0];
            const seenKey = `notif_push_seen_${first.id}`;
            if (!sessionStorage.getItem(seenKey)) {
              sessionStorage.setItem(seenKey, '1');
              const title = getAnnouncementLabel(first.title || '') || tp('new_notification', '新通知');
              const body = getAnnouncementLabel(first.content || '').replace(/<[^>]+>/g, '').slice(0, 120);
              maybeShowBrowserPush(title, body, prefs, settings?.notification);
            }
          }
        }
      } catch (error) {
        console.error('Failed to fetch announcements:', error);
      }
    };
    fetchAnnouncements();
  }, [accessState, user?.notification_preferences, settings?.notification?.low_balance_threshold, i18n.language]);

  const fetchData = async (
    targetPreviewLevelId: number | null = previewLevelId,
    options?: { silent?: boolean },
  ) => {
    const seq = ++fetchSeqRef.current;
    const isSilent = Boolean(options?.silent);
    try {
      if (isSilent) {
        setSwitchingPreviewLevel(true);
      } else {
        setAccessState('loading');
      }

      const res = await (request.get('/marketplace/public', {
        params: targetPreviewLevelId ? { preview_level_id: targetPreviewLevelId } : undefined,
        skipErrorHandler: true,
      } as any) as Promise<any>);
      if (seq !== fetchSeqRef.current) return;
      if (!res || res.enabled === false) {
        setAccessState('disabled');
        return;
      }
      const nextModels: MarketplaceModel[] = res.models || [];
      const nextGroupedModels: MarketplaceModel[] = res.grouped_models || nextModels;
      const nextTypes: FilterItem[] = res.types || [];
      const nextProviders: FilterItem[] = res.providers || [];
      setModels(nextModels);
      setGroupedModels(nextGroupedModels);
      setProviders(nextProviders);
      setTypes(nextTypes);
      setTrendingConfig(res.trending_config || { enabled: false });
      if (res.price_history_config) {
        setPriceHistoryConfig(normalizePriceHistoryConfig(res.price_history_config));
      }
      if (res.availability_config) {
        setAvailabilityConfig(normalizeAvailabilityConfig(res.availability_config));
      } else {
        setAvailabilityConfig(normalizeAvailabilityConfig({ enabled: false }));
      }
      if (res.admin_level_switch?.enabled) {
        const rawActive = res.admin_level_switch.active_level_id;
        const resolvedActive =
          rawActive !== null && rawActive !== undefined && Number.isSafeInteger(Number(rawActive)) && Number(rawActive) > 0
            ? Number(rawActive)
            : null;
        const rawSelf = res.admin_level_switch.self_level_id;
        const resolvedSelf =
          rawSelf !== null && rawSelf !== undefined && Number.isSafeInteger(Number(rawSelf)) && Number(rawSelf) > 0
            ? Number(rawSelf)
            : null;
        const nextLevels: AdminPreviewLevel[] = Array.isArray(res.admin_level_switch.levels)
          ? res.admin_level_switch.levels
          : [];
        setAdminLevelSwitch({
          enabled: true,
          active_level_id: resolvedActive,
          is_admin_viewer:
            typeof res.admin_level_switch.is_admin_viewer === 'boolean'
              ? res.admin_level_switch.is_admin_viewer
              : user?.role === 'admin',
          self_level_id: resolvedSelf,
          levels: nextLevels,
        });
        setPreviewLevelId(resolvedActive);
        writeStoredPreviewLevelId(resolvedActive);
      } else {
        setAdminLevelSwitch(null);
        setPreviewLevelId(null);
        writeStoredPreviewLevelId(null);
      }
      if (isSilent) {
        // 切换用户等级视角后，自动刷新对应等级的页面状态：重置分页与折扣筛选、清理失效分类/品牌、回顶并触发页面刷新动效
        setVisibleCount(MARKETPLACE_BATCH);
        setSelectedDiscountTag(null);
        const nextParams = new URLSearchParams(searchParams);
        let paramsChanged = false;
        if (selectedType !== null && !nextTypes.some((t) => String(t.id) === String(selectedType))) {
          nextParams.delete('type');
          nextParams.delete('category');
          nextParams.delete('type_id');
          paramsChanged = true;
        }
        if (selectedProvider !== null && !nextProviders.some((p) => String(p.id) === String(selectedProvider))) {
          nextParams.delete('provider');
          nextParams.delete('providers');
          nextParams.delete('provider_id');
          paramsChanged = true;
        }
        if (paramsChanged) {
          setSearchParams(nextParams, { replace: true });
        }
        setPreviewRenderKey((k) => k + 1);
        modelsScrollRef.current?.scrollTo({ top: 0, behavior: 'smooth' });
      }
      iconVersions = res.icon_versions && typeof res.icon_versions === 'object' ? res.icon_versions : {};
      setLobeIconVersions(iconVersions);
      setAccessState('ready');
    } catch (e: any) {
      if (seq !== fetchSeqRef.current) return;
      const status = e?.response?.status ?? e?.status;
      if (status === 401) {
        setAccessState('redirecting');
        const isImpersonating = !!sessionStorage.getItem('token');
        const hadToken = isImpersonating || !!localStorage.getItem('token');
        if (hadToken) {
          if (isImpersonating) {
            sessionStorage.removeItem('token');
            sessionStorage.removeItem('user');
          } else {
            localStorage.removeItem('token');
            localStorage.removeItem('user');
          }
          message.error('登录状态已过期，请重新登录');
        }
        window.location.replace('/login');
        return;
      }
      if (status === 403) {
        setAccessState('forbidden');
        return;
      }
      console.error('加载模型广场失败', e);
      if (!isSilent) {
        setTrendingConfig({ enabled: false });
        setAccessState('ready');
      }
    } finally {
      if (seq === fetchSeqRef.current) {
        setSwitchingPreviewLevel(false);
      }
    }
  };

  const activePreviewLevel = useMemo(
    () =>
      previewLevelId !== null && adminLevelSwitch?.levels
        ? adminLevelSwitch.levels.find((lv) => Number(lv.id) === Number(previewLevelId)) || null
        : null,
    [previewLevelId, adminLevelSwitch],
  );
  const isAdminSwitchViewer = adminLevelSwitch?.is_admin_viewer ?? (user?.role === 'admin');
  const defaultSwitchViewLabel = isAdminSwitchViewer
    ? tp('admin_level_switch_default', '管理员视角（默认）')
    : tp('user_level_switch_default', '当前视角（默认）');

  const filteredPreviewLevels = useMemo(() => {
    const list = adminLevelSwitch?.levels || [];
    const kw = levelSwitchSearch.trim().toLowerCase();
    if (!kw) return list;
    return list.filter(
      (lv) =>
        lv.name.toLowerCase().includes(kw) ||
        lv.group_key.toLowerCase().includes(kw),
    );
  }, [adminLevelSwitch, levelSwitchSearch]);

  const handleSelectPreviewLevel = (nextLevelId: number | null) => {
    setLevelSwitchOpen(false);
    setLevelSwitchSearch('');
    if (screens.xs) {
      setCollapsed(true);
    }
    if (nextLevelId === previewLevelId) return;
    setPreviewLevelId(nextLevelId);
    writeStoredPreviewLevelId(nextLevelId);
    fetchData(nextLevelId, { silent: true });
  };

  const modelDiscountFlagsMap = useMemo(() => {
    const map = new Map<MarketplaceModel, Record<DiscountFilterKey, boolean>>();
    groupedModels.forEach((m) => {
      map.set(m, getModelDiscountFlags(m));
    });
    return map;
  }, [groupedModels]);

  const baseFilteredModels = useMemo(() => {
    let result = groupedModels.filter((m) =>
      marketplaceModelMatchesFilters(m, selectedType, selectedProvider),
    );

    if (searchKeyword.trim()) {
      const kw = searchKeyword.trim().toLowerCase();
      result = result.filter(m =>
        modelMatchesKeyword(m, searchKeyword) ||
        (m.original_id && m.original_id.toLowerCase().includes(kw)) ||
        (m.provider_name || '').toLowerCase().includes(kw) ||
        (m.provider_name_en || '').toLowerCase().includes(kw) ||
        (m.type_name_en || '').toLowerCase().includes(kw) ||
        m.description?.toLowerCase()?.includes(kw) ||
        m.description_en?.toLowerCase()?.includes(kw) ||
        m.variants?.some(v =>
          modelMatchesKeyword(v, searchKeyword) ||
          (v.original_id && v.original_id.toLowerCase().includes(kw)) ||
          (v.provider_name || '').toLowerCase().includes(kw) ||
          (v.provider_name_en || '').toLowerCase().includes(kw)
        ) || false
      );
    }

    return result;
  }, [groupedModels, selectedType, selectedProvider, searchKeyword]);

  const discountTagCounts = useMemo(() => {
    const counts: Record<DiscountFilterKey, number> = { user: 0, limited: 0, resolution: 0, discount: 0 };
    baseFilteredModels.forEach((m) => {
      const flags = modelDiscountFlagsMap.get(m);
      if (!flags) return;
      if (flags.user) counts.user += 1;
      if (flags.limited) counts.limited += 1;
      if (flags.resolution) counts.resolution += 1;
      if (flags.discount) counts.discount += 1;
    });
    return counts;
  }, [baseFilteredModels, modelDiscountFlagsMap]);

  const getModelAvailability = (m: MarketplaceModel): PublicAvailabilitySummary => {
    const vars = m.variants && m.variants.length > 0 ? m.variants : [m];
    return pickBestVariantAvailability(vars, availabilityMap);
  };

  const availabilityStatusCounts = useMemo(() => {
    const counts: Record<AvailabilityStatus, number> = {
      normal: 0,
      busy: 0,
      degraded: 0,
      error: 0,
      unavailable: 0,
    };
    if (!showAvailabilityFilterBar) return counts;
    const scope = activeDiscountTag
      ? baseFilteredModels.filter((m) => modelDiscountFlagsMap.get(m)?.[activeDiscountTag])
      : baseFilteredModels;
    scope.forEach((m) => {
      const vars = m.variants && m.variants.length > 0 ? m.variants : [m];
      const st = pickBestVariantAvailability(vars, availabilityMap).status;
      counts[st] += 1;
    });
    return counts;
  }, [baseFilteredModels, modelDiscountFlagsMap, activeDiscountTag, showAvailabilityFilterBar, availabilityMap]);

  const filteredModels = useMemo(() => {
    let result = activeDiscountTag
      ? baseFilteredModels.filter((m) => modelDiscountFlagsMap.get(m)?.[activeDiscountTag])
      : [...baseFilteredModels];
    if (activeAvailabilityFilter !== 'all') {
      result = result.filter((m) => {
        const vars = m.variants && m.variants.length > 0 ? m.variants : [m];
        return pickBestVariantAvailability(vars, availabilityMap).status === activeAvailabilityFilter;
      });
    }

    if (sortBy === 'popular') {
      const brandRank = new Map(providers.map((p, index) => [String(p.id), index]));
      const rankOf = (m: MarketplaceModel) => {
        const rank = brandRank.get(String(m.provider_id));
        return rank == null ? brandRank.size + 1 : rank;
      };
      result.sort((a, b) =>
        rankOf(a) - rankOf(b)
        || ((Number(b.sort_order) || 0) - (Number(a.sort_order) || 0))
        || ((Number(b.id) || 0) - (Number(a.id) || 0))
      );
    } else if (sortBy === 'name') {
      result.sort((a, b) => (a.original_id || a.name).localeCompare(b.original_id || b.name));
    } else if (sortBy === 'newest') {
      result.sort((a, b) => (parseApiTimeAsUtc(b.created_at)?.getTime() ?? 0) - (parseApiTimeAsUtc(a.created_at)?.getTime() ?? 0));
    }

    return result;
  }, [baseFilteredModels, modelDiscountFlagsMap, activeDiscountTag, activeAvailabilityFilter, availabilityMap, providers, sortBy]);

  // 全部模型和各个类型菜单都按品牌分组，品牌顺序与顶部品牌标签一致；全部模型下各品牌内部再按模型类型分类
  const groupedModelsByType = useMemo(() => {
    const modelsToGroup = filteredModels;
    if (modelsToGroup.length === 0) return [];

    const buildTypeGroups = (list: MarketplaceModel[]) => {
      const typeMap = new Map<string, MarketplaceModel[]>();
      const uncategorized: MarketplaceModel[] = [];

      list.forEach(m => {
        const typeId = m.type_id ? String(m.type_id) : (m.variants && m.variants.find(v => v.type_id)?.type_id ? String(m.variants.find(v => v.type_id)!.type_id) : null);
        if (typeId) {
          if (!typeMap.has(typeId)) typeMap.set(typeId, []);
          typeMap.get(typeId)!.push(m);
        } else if (m.type_name) {
          const found = types.find(t => t.name.toLowerCase() === m.type_name.toLowerCase());
          const key = found ? String(found.id) : m.type_name;
          if (!typeMap.has(key)) typeMap.set(key, []);
          typeMap.get(key)!.push(m);
        } else {
          uncategorized.push(m);
        }
      });

      const groups: { typeId: number | string; typeName: string; typeNameEn?: string; models: MarketplaceModel[] }[] = [];

      // 严格按照管理后台 types 的实际排序对各类型依次列出
      types.forEach(t => {
        const tid = String(t.id);
        if (typeMap.has(tid)) {
          groups.push({
            typeId: t.id,
            typeName: t.name,
            typeNameEn: t.name_en,
            models: typeMap.get(tid)!
          });
          typeMap.delete(tid);
        }
      });

      typeMap.forEach((modelList, key) => {
        const typeObj = types.find(t => String(t.id) === String(key) || t.name === key);
        groups.push({
          typeId: key,
          typeName: typeObj ? typeObj.name : String(key),
          typeNameEn: typeObj?.name_en,
          models: modelList
        });
      });

      if (uncategorized.length > 0) {
        groups.push({
          typeId: 'uncategorized',
          typeName: tp('other_category', '其他分类'),
          models: uncategorized
        });
      }

      return groups;
    };

    if (sortBy === 'popular') {
      const byBrand = new Map<string, MarketplaceModel[]>();
      modelsToGroup.forEach((m) => {
        const key = selectedProvider !== null
          ? String(selectedProvider)
          : (m.provider_id ? String(m.provider_id) : 'none');
        const list = byBrand.get(key);
        if (list) list.push(m);
        else byBrand.set(key, [m]);
      });
      const sections: {
        typeId: number | string;
        typeName: string;
        typeNameEn?: string;
        brand?: boolean;
        logo?: string | null;
        models: MarketplaceModel[];
        typeGroups?: { typeId: number | string; typeName: string; typeNameEn?: string; models: MarketplaceModel[] }[];
      }[] = [];
      const pushBrandSection = (
        typeId: string,
        typeName: string,
        typeNameEn: string | undefined,
        logo: string | null | undefined,
        brandModels: MarketplaceModel[],
      ) => {
        if (selectedType === null) {
          const typeGroups = buildTypeGroups(brandModels);
          sections.push({
            typeId,
            typeName,
            typeNameEn,
            brand: true,
            logo,
            models: typeGroups.flatMap((g) => g.models),
            typeGroups,
          });
        } else {
          sections.push({
            typeId,
            typeName,
            typeNameEn,
            brand: true,
            logo,
            models: brandModels,
          });
        }
      };
      providers.forEach((p) => {
        const brandModels = byBrand.get(String(p.id));
        if (!brandModels?.length) return;
        pushBrandSection(`brand-${p.id}`, p.name, p.name_en, p.logo, brandModels);
        byBrand.delete(String(p.id));
      });
      byBrand.forEach((brandModels, key) => {
        const named = (brandModels[0]?.provider_name || '').trim();
        pushBrandSection(
          `brand-${key}`,
          named || tp('unknown_provider', '服务商'),
          brandModels[0]?.provider_name_en,
          named ? brandModels[0]?.provider_logo : null,
          brandModels,
        );
      });
      return sections;
    }

    return buildTypeGroups(modelsToGroup) as {
      typeId: number | string;
      typeName: string;
      typeNameEn?: string;
      brand?: boolean;
      logo?: string | null;
      models: MarketplaceModel[];
      typeGroups?: { typeId: number | string; typeName: string; typeNameEn?: string; models: MarketplaceModel[] }[];
    }[];
  }, [filteredModels, types, providers, tp, selectedType, selectedProvider, sortBy]);

  const visibleSections = useMemo(() => {
    let left = visibleCount;
    const sections: {
      sec: (typeof groupedModelsByType)[number];
      shown: MarketplaceModel[];
      total: number;
      visibleTypeGroups?: {
        typeId: number | string;
        typeName: string;
        typeNameEn?: string;
        shown: MarketplaceModel[];
        total: number;
      }[];
    }[] = [];
    for (const sec of groupedModelsByType) {
      if (left <= 0) break;
      const shown = sec.models.slice(0, left);
      left -= shown.length;
      let visibleTypeGroups: {
        typeId: number | string;
        typeName: string;
        typeNameEn?: string;
        shown: MarketplaceModel[];
        total: number;
      }[] | undefined;
      if (sec.typeGroups && sec.typeGroups.length > 0) {
        let subLeft = shown.length;
        visibleTypeGroups = [];
        for (const tg of sec.typeGroups) {
          if (subLeft <= 0) break;
          const tgShown = tg.models.slice(0, subLeft);
          subLeft -= tgShown.length;
          visibleTypeGroups.push({
            typeId: tg.typeId,
            typeName: tg.typeName,
            typeNameEn: tg.typeNameEn,
            shown: tgShown,
            total: tg.models.length,
          });
        }
      }
      sections.push({ sec, shown, total: sec.models.length, visibleTypeGroups });
    }
    return sections;
  }, [groupedModelsByType, visibleCount]);

  useEffect(() => {
    setVisibleCount(MARKETPLACE_BATCH);
    if (modelsScrollRef.current) modelsScrollRef.current.scrollTop = 0;
  }, [selectedType, selectedProvider, searchKeyword, sortBy, activeDiscountTag, activeAvailabilityFilter]);

  useEffect(() => {
    const root = modelsScrollRef.current;
    const target = loadMoreRef.current;
    if (!root || !target || visibleCount >= filteredModels.length) return;
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      setVisibleCount((count) => Math.min(count + MARKETPLACE_BATCH, filteredModels.length));
    }, { root, rootMargin: '320px' });
    observer.observe(target);
    return () => observer.disconnect();
  }, [visibleCount, filteredModels.length, selectedModel, loading]);

  const matchesActiveDiscountTag = (m: MarketplaceModel) => (
    !activeDiscountTag || Boolean(modelDiscountFlagsMap.get(m)?.[activeDiscountTag])
  );

  const modelsMatchingProviders = useMemo(
    () => groupedModels.filter((m) => marketplaceModelMatchesFilters(m, null, selectedProvider) && matchesActiveDiscountTag(m)),
    [groupedModels, selectedProvider, activeDiscountTag, modelDiscountFlagsMap],
  );

  const typeCounts = useMemo(() => {
    const counts: Record<string | number, number> = {};
    types.forEach((t) => {
      counts[t.id] = groupedModels.filter((m) =>
        marketplaceModelMatchesFilters(m, t.id, selectedProvider) && matchesActiveDiscountTag(m),
      ).length;
    });
    return counts;
  }, [groupedModels, types, selectedProvider, activeDiscountTag, modelDiscountFlagsMap]);

  const providerCounts = useMemo(() => {
    const counts: Record<string | number, number> = {};
    providers.forEach((p) => {
      counts[p.id] = groupedModels.filter((m) =>
        marketplaceModelMatchesFilters(m, selectedType, p.id) && matchesActiveDiscountTag(m),
      ).length;
    });
    return counts;
  }, [groupedModels, providers, selectedType, activeDiscountTag, modelDiscountFlagsMap]);

  const handleProviderToggle = (id: number | string) => {
    const nextProvider = selectedProvider !== null && String(selectedProvider) === String(id) ? null : id;
    const kw = searchKeyword.trim().toLowerCase();
    const qIsProviderName = kw.length > 0 && providers.some(
      (p) => p.name.toLowerCase() === kw || (p.name_en || '').toLowerCase() === kw || p.provider_type?.toLowerCase() === kw,
    );
    patchMarketplaceParams({
      tab: 'models',
      provider: nextProvider,
      q: qIsProviderName ? null : undefined,
      closeModel: true,
    });
  };

  const hasActiveFilters = selectedType !== null || selectedProvider !== null || !!searchKeyword.trim() || activeDiscountTag !== null || activeAvailabilityFilter !== 'all';

  const clearFilters = () => {
    setSelectedDiscountTag(null);
    setAvailabilityFilter('all');
    patchMarketplaceParams({
      tab: 'models',
      type: null,
      provider: null,
      q: null,
      closeModel: true,
    });
  };

  const isLight = themeMode === 'light';
  const c = {
    bg: isLight ? 'var(--dashboard)' : '#000000',
    siderBg: isLight ? '#fafafa' : '#141414',
    cardBg: isLight ? '#ffffff' : '#141414',
    cardBorder: isLight ? '#e4e4e7' : '#1f1f23',
    cardHoverBg: isLight ? '#fafafa' : '#1a1a1a',
    panelBg: isLight ? '#f4f5f7' : '#141414',
    text1: isLight ? '#1f2937' : 'rgba(255,255,255,0.95)',
    text2: isLight ? '#4b5563' : 'rgba(255,255,255,0.75)',
    text3: isLight ? '#6b7280' : 'rgba(255,255,255,0.5)',
    textMuted: isLight ? '#9ca3af' : 'rgba(255,255,255,0.25)',
    searchBg: isLight ? '#f8f9fa' : '#141414',
    searchBorder: isLight ? '#e4e4e7' : '#1f1f23',
    focusBorder: isLight ? '#434343' : '#4f4f56',
    hoverBg: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
    sidebarText: isLight ? '#374151' : 'rgba(255,255,255,0.75)',
    scrollThumb: isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)',
    sortBorder: isLight ? '#e4e4e7' : '#1f1f23',
    link: isLight ? '#1f2937' : 'rgba(255,255,255,0.95)',
    active: isLight ? '#000000' : '#ffffff',
    activeBg: isLight ? '#f4f5f7' : 'rgba(255,255,255,0.08)',
    activeBorder: isLight ? '#1f2937' : 'rgba(255,255,255,0.3)',
    codeBg: isLight ? '#f4f5f7' : '#1a1a1a',
    codeText: isLight ? '#374151' : 'rgba(255,255,255,0.75)',
    detailBg: isLight ? '#ffffff' : '#141414',
    shadow: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(0,0,0,0.4)',
  };

  const changeLanguage = (lng: string) => {
    i18n.changeLanguage(lng);
    persistUserLanguagePreference(lng);
  };

  const formatMarketplaceDiscountBadgeText = (discount: number, merchant = false): string => {
    if (merchant) return `${Number(discount.toFixed(3))}${tp('unit_multiplier')}`;
    if (discount <= 0) return tp('free');
    if (discount > 1) return `${Number(discount.toFixed(3))}${tp('unit_multiplier')}`;
    return tp('discount_percent_off', {
      percent: Number(((1 - discount) * 100).toFixed(1)),
      discount: Number((discount * 10).toFixed(2)),
    });
  };

  const formatResolutionDiscountLabel = (discount: number): string => (
    Math.abs(discount - 1) <= 1e-6
      ? tp('original_price', '原价')
      : formatMarketplaceDiscountBadgeText(discount)
  );

  const formatDiscountFromBadgeText = (discount: number): string => tp('discount_from', '{{label}}起', {
    label: formatMarketplaceDiscountBadgeText(discount),
  });

  const renderResolutionDiscountTooltip = (items: ResolutionDiscountItem[]) => (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 2, fontSize: 12 }}>
      <div style={{ fontWeight: 600, marginBottom: 2 }}>{tp('resolution_discount_title', '按分辨率折扣')}</div>
      {items.map((item) => (
        <div key={item.resolution} style={{ display: 'flex', justifyContent: 'space-between', gap: 14 }}>
          <span>{item.resolution}</span>
          <span style={{ fontWeight: item.isDiscounted ? 600 : 400 }}>{formatResolutionDiscountLabel(item.discount)}</span>
        </div>
      ))}
    </div>
  );

  const renderLimitedDiscountTooltip = (variant: MarketplaceModel) => {
    const endShort = formatLimitedEndAtShort(variant.limited_discount_end_at);
    const baseDisc = variant.base_global_discount != null && Number.isFinite(Number(variant.base_global_discount))
      ? Number(variant.base_global_discount)
      : null;
    const curDisc = variant.global_discount != null && Number.isFinite(Number(variant.global_discount))
      ? Number(variant.global_discount)
      : null;
    const showRegularFallback = baseDisc !== null && (curDisc === null || Math.abs(baseDisc - curDisc) > 1e-6);
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 3, fontSize: 12 }}>
        <div style={{ fontWeight: 600 }}>{tp('limited_discount_title', '限时折扣')}</div>
        {showRegularFallback && (
          <div style={{ fontSize: 11.5, opacity: 0.85 }}>
            {tp('limited_discount_regular_after', '常规折扣：{{label}}', { label: formatResolutionDiscountLabel(baseDisc) })}
          </div>
        )}
        <div style={{ fontSize: 11.5, opacity: 0.85 }}>
          {tp('limited_discount_until', '截止 {{end}}', { end: endShort })}
        </div>
      </div>
    );
  };

  /** 与站点左侧菜单选中圆角（8px）保持一致；非折扣类标签统一走站点黑白灰 */
  const MP_TAG_RADIUS = 8;
  const monochromeBadgeStyle: React.CSSProperties = {
    background: isLight ? 'rgba(24, 24, 27, 0.06)' : 'rgba(255, 255, 255, 0.08)',
    color: isLight ? '#3f3f46' : 'rgba(255, 255, 255, 0.82)',
    border: `1px solid ${isLight ? 'rgba(24, 24, 27, 0.12)' : 'rgba(255, 255, 255, 0.14)'}`,
  };

  const renderLimitedDiscountTag = (variant: MarketplaceModel, compact = false, showTimeAfter = false, withTooltip = true) => {
    const endShort = formatLimitedEndAtShort(variant.limited_discount_end_at);
    if (!variant.limited_discount_active || !endShort) return null;
    const pillNode = (
      <span style={{
        ...getMarketplaceBadgeStyle(compact),
        ...monochromeBadgeStyle,
        whiteSpace: 'nowrap',
        cursor: withTooltip ? 'default' : undefined,
      }}>
        {tp('limited_discount_title', '限时折扣')}
      </span>
    );
    const tagNode = withTooltip ? (
      <Tooltip title={renderLimitedDiscountTooltip(variant)}>
        {pillNode}
      </Tooltip>
    ) : pillNode;
    if (!showTimeAfter) return tagNode;
    return (
      <>
        {tagNode}
        <span style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 3,
          fontSize: 11,
          lineHeight: '18px',
          color: c.text3,
          whiteSpace: 'nowrap',
        }}>
          <Clock style={{ width: 11, height: 11, flexShrink: 0 }} />
          <span>{tp('limited_discount_until', '截止 {{end}}', { end: endShort })}</span>
        </span>
      </>
    );
  };

  const renderResolutionDiscountTag = (items: ResolutionDiscountItem[], compact = false, withTooltip = true) => {
    const pillNode = (
      <span style={{
        ...getMarketplaceBadgeStyle(compact),
        ...monochromeBadgeStyle,
        whiteSpace: 'nowrap',
        cursor: withTooltip ? 'default' : undefined,
      }}>
        {tp('resolution_discount_tag', '分辨率折扣')}
      </span>
    );
    return withTooltip ? (
      <Tooltip title={renderResolutionDiscountTooltip(items)}>
        {pillNode}
      </Tooltip>
    ) : pillNode;
  };

  const getMarketplaceBadgeStyle = (compact = false): React.CSSProperties => ({
    fontFamily: 'inherit',
    fontSize: compact ? 10 : 11,
    fontWeight: 600,
    lineHeight: compact ? '16px' : '18px',
    letterSpacing: 0,
    padding: compact ? '1px 6px' : '1px 8px',
    borderRadius: MP_TAG_RADIUS,
    flexShrink: 0,
    display: 'inline-flex',
    alignItems: 'center',
  });

  const renderUserModelDiscountBadge = (
    discount: number | null,
    compact = false,
    withTooltip = true,
    variant?: MarketplaceModel | null,
    showTimeAfter = false,
  ) => {
    const userRes = getExclusiveResolutionDiscounts(variant);
    const cacheReadDisc = getExclusiveCacheReadDiscount(variant);
    if (discount === null && cacheReadDisc === null) return null;
    const isSiteFloor = isSiteFloorExclusive(variant);
    const endShort = formatLimitedEndAtShort(variant?.user_model_discount_end_at);
    const label = discount !== null
      ? (userRes?.hasDifferentRates
        ? formatDiscountFromBadgeText(discount)
        : formatMarketplaceDiscountBadgeText(discount))
      : `${tp('cache_read', '读缓存')}${formatMarketplaceDiscountBadgeText(cacheReadDisc!)}`;
    const pillNode = (
      <span style={{
        ...getMarketplaceBadgeStyle(compact),
        background: isLight ? 'rgba(255, 77, 79, 0.1)' : 'rgba(255, 77, 79, 0.16)',
        color: isLight ? '#cf1322' : '#ff7875',
        border: `1px solid ${isLight ? 'rgba(255, 77, 79, 0.28)' : 'rgba(255, 77, 79, 0.34)'}`,
        whiteSpace: 'nowrap',
        cursor: withTooltip ? 'default' : undefined,
      }}>
        {tp('user_model_discount_badge', '专属{{label}}', { label })}
      </span>
    );
    const tooltipContent = (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 3, fontSize: 12 }}>
        <div style={{ fontWeight: 600 }}>
          {isSiteFloor
            ? tp('site_floor_discount_tooltip', '当前用户等级专属价格（按模型站点折扣限价计费）')
            : tp('user_model_discount_tooltip', '为您单独配置的该模型专属折扣')}
        </div>
        {userRes && userRes.entries.map(([resKey, rate]) => (
          <div key={resKey} style={{ display: 'flex', justifyContent: 'space-between', gap: 14 }}>
            <span>{resKey}</span>
            <span style={{ fontWeight: 600 }}>{formatResolutionDiscountLabel(rate)}</span>
          </div>
        ))}
        {cacheReadDisc !== null && (isSiteFloor || cacheReadDisc > 0) && (
          <div style={{ display: 'flex', justifyContent: 'space-between', gap: 14 }}>
            <span>{tp('cache_read', '读缓存')}</span>
            <span style={{ fontWeight: 600 }}>{formatResolutionDiscountLabel(cacheReadDisc)}</span>
          </div>
        )}
        {endShort && (
          <div style={{ fontSize: 11.5, opacity: 0.85 }}>
            {tp('limited_discount_until', '截止 {{end}}', { end: endShort })}
          </div>
        )}
      </div>
    );
    const badgeNode = withTooltip ? (
      <Tooltip title={tooltipContent}>
        {pillNode}
      </Tooltip>
    ) : pillNode;
    if (!showTimeAfter || !endShort) return badgeNode;
    return (
      <>
        {badgeNode}
        <span style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 3,
          fontSize: 11,
          lineHeight: '18px',
          color: c.text3,
          whiteSpace: 'nowrap',
        }}>
          <Clock style={{ width: 11, height: 11, flexShrink: 0 }} />
          <span>{tp('limited_discount_until', '截止 {{end}}', { end: endShort })}</span>
        </span>
      </>
    );
  };

  const formatMarketplacePrice = (price: number | string | undefined | null, discountModel?: MarketplaceModel, digits = 6) => {
    if (price === undefined || price === null || price === '') return '-';
    const num = Number(price);

    const getRaw = (n: number, merchantPrice = false) => {
      if (isNaN(n)) return String(price);

      const curr = selectedCurrencyCode ? auxiliaryCurrencies.find(c => c.code === selectedCurrencyCode) : undefined;
      return formatMarketplaceAmount(curr ? n * curr.exchange_rate : n, curr?.symbol ?? currencySymbol, merchantPrice, digits);
    };

    const raw = getRaw(num, discountModel?.price_factor === 1);

    const effectiveDiscount = getEffectiveMarketplaceDiscount(discountModel);
    if (effectiveDiscount !== null) {
      if (isNaN(num)) return raw;
      const discountedNum = num * effectiveDiscount;
      const discountedRaw = getRaw(discountedNum, discountModel?.price_factor !== undefined);
      return (
        <span style={{ display: 'inline-flex', alignItems: 'baseline', gap: 6, whiteSpace: 'nowrap' }}>
          <span style={{
            textDecorationLine: 'line-through',
            textDecorationColor: isLight ? 'rgba(100, 116, 139, 0.55)' : 'rgba(255, 255, 255, 0.45)',
            textDecorationThickness: '1px',
            color: isLight ? '#4b5563' : 'rgba(255, 255, 255, 0.72)',
            fontSize: '0.95em',
            fontWeight: 500,
          }}>{raw}</span>
          <span style={{ color: '#ff4d4f', fontWeight: 700 }}>{discountedRaw}</span>
        </span>
      );
    }
    return raw;
  };

  const renderPriceGridTable = (title: string, items: { label: string, price: number | undefined | null, unit: string, itemDiscount?: number, itemDiscountTag?: string, userDiscountTag?: string, isCacheRead?: boolean }[], variant: any, discount?: number, discountLabel: string = tp('offpeak_discount_prefix'), subRate: number = 1, singleColumn: boolean = false) => {
    const validItems = items.filter(item => item.price !== undefined && item.price !== null && Number(item.price) > 0);
    if (!validItems || validItems.length === 0) return null;
    // 上游渠道倍率档位与模型全站折扣在后端为择优取低、不连乘叠加，展示渠道倍率价时禁止再叠乘全站折扣
    const isSubchannelRate = Math.abs(subRate - 1) > 1e-6;
    const hasItemDiscountTags = !isSubchannelRate && validItems.some(item => Boolean(item.itemDiscountTag || item.userDiscountTag));
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 2, width: hasItemDiscountTags && !screens.xs ? 'fit-content' : '100%', maxWidth: hasItemDiscountTags ? '100%' : 560 }}>
        {title && <div style={{ fontSize: 12, fontWeight: 600, color: c.text2, marginBottom: 1 }}>{title}</div>}
        <div style={{
          display: 'grid',
          gridTemplateColumns: singleColumn
            ? '1fr'
            : (hasItemDiscountTags
              ? (screens.xs ? '1fr' : 'repeat(2, max-content)')
              : 'repeat(2, minmax(0, 1fr))'),
          columnGap: hasItemDiscountTags ? 32 : 12,
          rowGap: hasItemDiscountTags ? 4 : 2,
        }}>
          {validItems.map((item, idx) => (
            <div key={idx} style={{ display: 'flex', alignItems: 'center', fontSize: 12, padding: '1px 0', gap: 4 }}>
              <span style={{ color: c.text3, whiteSpace: 'nowrap' }} title={item.label}>{item.label}:</span>
              <span style={{ color: c.text1, fontWeight: 600, flexShrink: 0 }}>
                {item.unit === tp('unit_multiplier')
                  ? `${Number(Number(item.price).toFixed(3))}`
                  : formatMarketplacePrice(
                      Number(item.price) * subRate,
                      isSubchannelRate
                        ? undefined
                        : (item.itemDiscount !== undefined
                          ? { ...variant, global_discount: item.itemDiscount }
                          : (item.isCacheRead ? getCacheReadPriceVariant(variant) : variant)),
                    )}<span style={{ fontSize: 11, fontWeight: 400, marginLeft: 2, color: c.text3 }}>{item.unit}</span>
              </span>
              {!isSubchannelRate && (item.itemDiscountTag || item.userDiscountTag) && (
                <span style={{
                  marginLeft: 'auto',
                  paddingLeft: 10,
                  flexShrink: 0,
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 4,
                }}>
                  {item.itemDiscountTag && (
                    <span style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      minWidth: 42,
                      fontSize: 10.5,
                      fontWeight: 500,
                      lineHeight: '16px',
                      padding: '0 6px',
                      borderRadius: MP_TAG_RADIUS,
                      fontVariantNumeric: 'tabular-nums',
                      background: isLight ? 'rgba(0, 0, 0, 0.045)' : 'rgba(255, 255, 255, 0.07)',
                      color: c.text2,
                      border: `1px solid ${isLight ? 'rgba(0, 0, 0, 0.08)' : 'rgba(255, 255, 255, 0.12)'}`,
                      whiteSpace: 'nowrap',
                    }}>
                      {item.itemDiscountTag}
                    </span>
                  )}
                  {item.userDiscountTag && (
                    <span style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      minWidth: 56,
                      fontSize: 10.5,
                      fontWeight: 600,
                      lineHeight: '16px',
                      padding: '0 6px',
                      borderRadius: MP_TAG_RADIUS,
                      fontVariantNumeric: 'tabular-nums',
                      background: isLight ? 'rgba(255, 77, 79, 0.08)' : 'rgba(255, 77, 79, 0.13)',
                      color: isLight ? '#cf1322' : '#ff7875',
                      border: `1px solid ${isLight ? 'rgba(255, 77, 79, 0.24)' : 'rgba(255, 77, 79, 0.3)'}`,
                      whiteSpace: 'nowrap',
                    }}>
                      {item.userDiscountTag}
                    </span>
                  )}
                </span>
              )}
            </div>
          ))}
        </div>
        {discount !== undefined && discount !== 1 && (
          <div style={{ fontSize: 11, color: c.text3, marginTop: 1 }}>{discountLabel}{discount}</div>
        )}
      </div>
    );
  };

  const renderCardPrice = (model: MarketplaceModel, featured = false, inlineList = false) => {
    const { status, items } = getMarketplaceCardPrices(model, tp);
    if (status === 'invalid') return renderBillingInvalid();
    const formatPrice = (price: number | string | undefined | null, discountModel?: MarketplaceModel) => {
      if (discountModel?.price_factor !== undefined) return formatMarketplacePrice(price, discountModel, 4);
      const effectiveDiscount = getEffectiveMarketplaceDiscount(discountModel);
      if (!showDiscount) {
        const n = Number(price);
        if (effectiveDiscount !== null && !isNaN(n)) return formatMarketplacePrice(n * effectiveDiscount, undefined, 4);
        return formatMarketplacePrice(price, undefined, 4);
      }
      return formatMarketplacePrice(price, discountModel, 4);
    };
    const priceStyle: React.CSSProperties = {
      fontSize: 12,
      fontWeight: 400,
      color: isLight ? '#1f2937' : 'rgba(255,255,255,0.92)',
      display: 'flex',
      alignItems: 'baseline',
      flexWrap: 'wrap',
      justifyContent: 'flex-start',
      columnGap: 6,
      rowGap: 2,
      lineHeight: 1.5,
      maxWidth: '100%',
      minWidth: 0,
    };
    const priceLine = (label: string, amount: React.ReactNode, unit: string) => (
      <span style={{ display: 'inline-flex', alignItems: 'baseline', gap: 6, maxWidth: '100%', whiteSpace: 'nowrap', fontSize: 12, color: priceStyle.color }}>
        <span style={{ color: isLight ? '#6b7280' : 'rgba(255,255,255,0.5)' }}>{label}</span>
        <span style={{ fontWeight: 400 }}>{amount}</span>
        <span style={{ color: isLight ? '#6b7280' : 'rgba(255,255,255,0.45)', fontSize: 11 }}>{unit}</span>
      </span>
    );

    const freeBadge = (
      <span style={{
        fontSize: 11,
        fontWeight: 500,
        padding: '2px 8px',
        borderRadius: MP_TAG_RADIUS,
        background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.06)',
        color: isLight ? '#1f2937' : 'rgba(255,255,255,0.88)',
        border: `1px solid ${isLight ? 'rgba(0,0,0,0.08)' : 'rgba(255,255,255,0.15)'}`
      }}>
        {tp('free')}
      </span>
    );

    if (status === 'details') {
      return <span style={{ fontSize: 12, color: priceStyle.color }}>{tp('price_details_col', '价格明细')}</span>;
    }
    if (status === 'free') return freeBadge;
    const priceItems = items.map(item => {
      const amount = item.text ?? formatPrice(item.rate, item.discount === undefined ? model : { ...model, global_discount: item.discount });
      if (item.label) return priceLine(item.label, amount, item.unit || '');
      if (item.text) return <span>{item.text}</span>;
      return <>{item.startsAt && !featured && <>{tp('starts_at')}: </>}<span style={{ fontWeight: 400 }}>{amount}</span>{item.unit}</>;
    });
    if (priceItems.length > 0) {
      const visibleItems = priceItems.slice(0, featured ? 2 : 3);
      const hasMore = priceItems.length > visibleItems.length;

      if (inlineList) {
        return (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', flexWrap: 'wrap', columnGap: 14, rowGap: 4, fontSize: 12.5, color: priceStyle.color }}>
            {visibleItems.map((item, idx) => (
              <div key={idx} style={{ whiteSpace: 'nowrap', lineHeight: 1.5 }}>{item}</div>
            ))}
            {hasMore && (
              <span style={{ fontSize: 11, color: isLight ? '#6b7280' : '#9ca3af' }}>
                +{priceItems.length - visibleItems.length} {tp('more', '更多')}...
              </span>
            )}
          </div>
        );
      }

      return (
        <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'stretch', gap: 4, maxWidth: '100%', minWidth: 0, fontSize: 12, color: priceStyle.color }}>
          {visibleItems.map((item, idx) => (
             <div key={idx} style={{ maxWidth: '100%', lineHeight: 1.5 }}>{item}</div>
          ))}
          {hasMore && (
             <div style={{ fontSize: 11, color: isLight ? '#6b7280' : '#9ca3af', marginTop: 2 }}>
               +{priceItems.length - visibleItems.length} {tp('more', '更多')}...
             </div>
          )}
        </div>
      );
    }
    return null;
  };

  const renderOffpeakBadge = (model: MarketplaceModel) => {
    const variants = marketplaceVariants(model);
    let billingExt: any = null;
    for (const v of [model, ...variants]) {
      const b = v.billing || getFallbackBilling(v);
      const parsedExt = safeParseJson(b?.extended_config);
      if (parsedExt?.enable_time_multipliers && Array.isArray(parsedExt.time_multipliers) && parsedExt.time_multipliers.length > 0) {
        billingExt = parsedExt;
        break;
      }
    }
    let discountSched = parseVariantDiscountSchedule(model, i18n.language);
    if (!discountSched.enabled) {
      for (const v of variants) {
        const ds = parseVariantDiscountSchedule(v, i18n.language);
        if (ds.enabled) {
          discountSched = ds;
          break;
        }
      }
    }

    const hasMultipliers = !!billingExt;
    const hasDiscountSchedule = discountSched.enabled;
    if (!hasMultipliers && !hasDiscountSchedule) return null;

    const isDual = hasMultipliers && hasDiscountSchedule;
    const multipliers: any[] = billingExt?.time_multipliers || [];
    const billingRemOk = billingExt?.invert_remainder_multiplier != null
      && billingExt.invert_remainder_multiplier !== ''
      && Number.isFinite(Number(billingExt.invert_remainder_multiplier))
      && Number(billingExt.invert_remainder_multiplier) >= 0;
    const billingCoveredDays = new Set<number>();
    multipliers.forEach((tm: any) => {
      if (tm?.all_day) normalizeWeekdays(tm?.days).forEach((d) => billingCoveredDays.add(d));
    });
    const merchant = model.price_factor !== undefined;
    const legacySchedule = merchant && !!billingExt?.invert_time_multipliers && !billingRemOk;
    const displayMultipliers = legacySchedule ? expandMerchantLegacySchedule(multipliers) : multipliers;
    const showBillingRem = !legacySchedule && hasMultipliers && (billingRemOk || !!billingExt?.invert_time_multipliers || billingCoveredDays.size < 7);
    const billingRemRate = billingRemOk ? Number(billingExt.invert_remainder_multiplier) : invertRemainderFromExt(billingExt);

    const formatTooltipRate = (rate: number) => {
      if (marketplaceTimeFree(rate, merchant)) return tp('free');
      return `${marketplaceTimeRate(rate, merchant)}${tp('unit_multiplier')}${!merchant && rate < 1 ? ` (${tp('discount_percent_off', { percent: Number(((1 - rate) * 100).toFixed(1)), discount: Number((rate * 10).toFixed(2)) })})` : ''}`;
    };

    return (
      <Tooltip title={
        <div style={{ padding: '6px 4px', minWidth: 230 }}>
          <div style={{ fontWeight: 600, fontSize: 12, marginBottom: 4, display: 'flex', alignItems: 'center', gap: 4 }}>
            <Clock style={{ width: 12, height: 12 }} />
            <span>
              {isDual
                ? tp('dual_schedule_enabled', '双重分时段优惠已启用')
                : hasMultipliers
                  ? tp('time_multiplier_enabled')
                  : tp('discount_schedule_enabled', '模型时段折扣已启用')}
            </span>
          </div>
          {isDual && (
            <div style={{ fontSize: 11, marginBottom: 6, opacity: 0.85, lineHeight: 1.4 }}>
              {tp('dual_schedule_formula', '实际结算价 = 默认原价 × 计费时段倍率 × 模型时段折扣')}
            </div>
          )}
          {hasMultipliers && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              {isDual && (
                <div style={{ fontSize: 11, fontWeight: 600, opacity: 0.9, marginTop: 2 }}>
                  {tp('billing_time_multiplier_sub', '计费规则 · 时段倍率')}
                </div>
              )}
              {!isDual && billingExt.invert_time_multipliers && (!merchant || billingRemOk) ? (
                <div style={{ fontSize: 11, marginBottom: 4, opacity: 0.85, lineHeight: 1.4 }}>{tp('time_multiplier_invert_note')}</div>
              ) : null}
              {displayMultipliers.map((tm: any, idx: number) => {
                const meta = marketplaceMultiplierMeta(tm, !legacySchedule && !!billingExt.invert_time_multipliers, i18n.language, billingExt.invert_remainder_multiplier, merchant);
                return (
                  <div key={idx} style={{ fontSize: 11, display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                    <span>{meta.allDay ? tp('all_day') : `${tm.start} ~ ${tm.end}`} {meta.daysText ? `(${meta.daysText})` : ''}</span>
                    <span style={{ color: meta.selected < 1 ? '#52c41a' : '#faad14', fontWeight: 600 }}>
                      {formatTooltipRate(meta.selected)}
                    </span>
                  </div>
                );
              })}
              {showBillingRem && (
                <div style={{ fontSize: 11, display: 'flex', justifyContent: 'space-between', gap: 12, paddingTop: 3, borderTop: '1px dashed rgba(255,255,255,0.15)' }}>
                  <span>{tp('unplanned_period', '标准时间段')}</span>
                  <span style={{ color: billingRemRate < 1 ? '#52c41a' : '#faad14', fontWeight: 600 }}>
                    {formatTooltipRate(billingRemRate)}
                  </span>
                </div>
              )}
            </div>
          )}
          {hasDiscountSchedule && (
            <div style={{
              display: 'flex',
              flexDirection: 'column',
              gap: 3,
              marginTop: isDual ? 6 : 0,
              paddingTop: isDual ? 6 : 0,
              borderTop: isDual ? '1px solid rgba(255,255,255,0.18)' : 'none',
            }}>
              {isDual && (
                <div style={{ fontSize: 11, fontWeight: 600, opacity: 0.9 }}>
                  {tp('model_discount_schedule_sub', '模型配置 · 时段折扣')}
                </div>
              )}
              {discountSched.slots.map((slot, idx) => (
                <div key={idx} style={{ fontSize: 11, display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                  <span>{slot.all_day ? tp('all_day') : `${slot.start} ~ ${slot.end}`} {slot.daysText ? `(${slot.daysText})` : ''}</span>
                  <span style={{ color: slot.global_discount < 1 ? '#52c41a' : '#faad14', fontWeight: 600 }}>
                    {formatTooltipRate(slot.global_discount)}
                  </span>
                </div>
              ))}
              {discountSched.hasUnplannedPeriod && (
                <div style={{ fontSize: 11, display: 'flex', justifyContent: 'space-between', gap: 12, paddingTop: 3, borderTop: '1px dashed rgba(255,255,255,0.15)' }}>
                  <span>{tp('unplanned_period', '标准时间段')}</span>
                  <span style={{ color: discountSched.baseGlobalDiscount < 1 ? '#52c41a' : '#faad14', fontWeight: 600 }}>
                    {formatTooltipRate(discountSched.baseGlobalDiscount)}
                  </span>
                </div>
              )}
            </div>
          )}
        </div>
      }>
        <Tag
          onClick={(e) => e.stopPropagation()}
          style={{
            ...monochromeBadgeStyle,
            margin: 0,
            padding: '0 7px',
            fontSize: 11,
            lineHeight: '18px',
            height: 20,
            borderRadius: MP_TAG_RADIUS,
            flexShrink: 0,
          }}
        >
          {tp('offpeak_discount')}
        </Tag>
      </Tooltip>
    );
  };


  const renderBillingInvalid = () => (
    <Tooltip title={tp('billing_invalid_tip', '该模型未配置有效计费，暂不可调用')}>
      <span style={{
        fontSize: 11,
        fontWeight: 500,
        padding: '2px 8px',
        borderRadius: MP_TAG_RADIUS,
        ...monochromeBadgeStyle,
        color: c.text3,
        whiteSpace: 'nowrap',
      }}>
        {tp('billing_invalid', '计费失效')}
      </span>
    </Tooltip>
  );

  const renderUniversalPriceDetailsInner = (variant: any, subRate: number = 1) => {
    if (variant.billing_invalid) return renderBillingInvalid();
    const billing = variant.billing || getFallbackBilling(variant);
    if (!billing) return <span style={{ color: c.text3, fontSize: 13 }}>{tp('unconfigured', 'Unconfigured')}</span>;

    const isTokens = billing.billing_type === 'tokens';
    const isRequests = billing.billing_type === 'requests';
    const isDuration = billing.billing_type === 'duration';
    const br = billing.billing_rule;

    const ext = safeParseJson(billing.extended_config);
    const tiers = safeParseJson(billing.pricing_tiers, []);

    const imgRefPart = ext.image_ref_multiplier && ext.image_ref_multiplier !== 1 ? `${tp('img2img', '图生图')}×${ext.image_ref_multiplier}` : '';
    const promptExtPart = ext.prompt_extend_multiplier && ext.prompt_extend_multiplier !== 1 ? `${tp('prompt_extend', '扩写')}×${ext.prompt_extend_multiplier}` : '';
    const multiplierParts = [imgRefPart, promptExtPart].filter(Boolean);
    const renderMultiplierNote = (allSpecs = false) => multiplierParts.length > 0 ? (
      <div style={{
        fontSize: 11,
        color: c.text3,
        maxWidth: 560,
        ...(allSpecs ? { marginTop: 6, paddingTop: 6, borderTop: `1px dashed ${c.cardBorder}` } : { marginTop: 2 }),
      }}>
        <span style={{ fontWeight: 600, color: c.text2 }}>
          {allSpecs ? tp('extra_multipliers_all_specs', '通用倍率（适用全部规格）') : tp('extra_multipliers', '附加倍率')}:
        </span>{' '}
        {multiplierParts.join(' · ')}
      </div>
    ) : null;

    const tokenExtraItems: any[] = [];
    if (isTokens) {
      getTokenServiceMultipliers(br, ext, tp).forEach(m => tokenExtraItems.push({ label: m.label, price: m.mult, unit: tp('unit_multiplier') }));
      if (br !== 'glm_5_3' && Number(ext.web_search_rate) > 0) {
        tokenExtraItems.push({ label: tp('web_search', '联网搜索'), price: Number(ext.web_search_rate), unit: tp('unit_per_1k_queries', '/千次') });
      }
    }
    const withWebSearch = (node: React.ReactNode, isTiered = false) => {
      if (tokenExtraItems.length === 0) return node;
      const title = isTiered ? tp('extra_fees_all_tiers', '附加费用（适用全部阶梯）') : tp('extra_fees', '附加费用');
      const extraTable = renderPriceGridTable(title, tokenExtraItems, variant, undefined, undefined, subRate);
      if (!extraTable || !node) return extraTable || node;
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          {node}
          <div style={{ marginTop: 6, paddingTop: 6, borderTop: `1px dashed ${c.cardBorder}`, maxWidth: 560 }}>
            {extraTable}
          </div>
        </div>
      );
    };

    // 1. 如果有阶梯定价
    if (tiers.length > 0) {
      // 如果是 tokens 相关的已知阶梯
      if (isTokens && (br === 'tiered' || br === 'doubao_chat' || br === 'gpt_chat' || br === 'claude' || br === 'gemini')) {
        const geminiImgOut = br === 'gemini' ? (Number(ext.image_completion_rate) || 0) : 0;
        return withWebSearch(
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {tiers.map((tier: any, idx: number) => {
              const { title, items } = marketplaceTokenTierPrices(tier, idx, br, tp, geminiImgOut);
              return <div key={idx}>{renderPriceGridTable(title, items, variant, undefined, undefined, subRate)}</div>;
            })}
          </div>,
          true,
        );
      }

      // 其它阶梯情况，如 image_resolution, image_size_pixel, video_resolution, video_quality 等
      const durUnit = (br === 'standard' || br === 'video_quality') && ext.duration_unit === 'minute'
        ? tp('unit_per_minute', '/分钟')
        : tp('unit_per_second');
      const unit = isDuration ? durUnit : (isRequests ? tp('unit_per_image') : tp('unit_per_request'));
      const isVideoIo = br === 'video_seconds_io' || br === 'video_seconds_ref';
      const isVideoRefSplit = br === 'video_seconds_ref' && ext.enable_video_ref !== false;
      let freeImageLine: React.ReactNode = null;
      if ((br === 'volc_seedream_pro' || br === 'minimax_h3' || isVideoIo) && Number(billing.prompt_rate) > 0) {
        const freeCount = resolveFreeImageCount(ext.free_image_count, br);
        freeImageLine = (
          <>
            {freeCount > 0 ? tp('free_images_then_extra', { n: freeCount }) : `${tp('input_image')} `}
            {formatMarketplacePrice(
              Number(billing.prompt_rate) * subRate,
              Math.abs(subRate - 1) > 1e-6 ? undefined : variant,
            )}
            {tp('unit_per_image')}
          </>
        );
      }
      const enabledTiers = tiers.filter((tier: any) => tier.enabled !== false);
      const items = marketplaceMediaTierPrices(enabledTiers, br, ext, unit, tp);
      if (freeImageLine || items.length > 0) {
        const singleColumnDuration = isDuration && !isVideoIo && enabledTiers.every((tier: any) => !tier.quality_pricing);
        const durationGridTitle = !isDuration ? ''
          : isVideoRefSplit ? tp('duration_ref_io_separate', '无参考按输出时长；有参考按输入、输出视频时长分别计算')
          : isVideoIo ? tp('duration_io_separate', '输入与输出视频时长分别计算')
          : tp('duration_by_resolution');
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            {freeImageLine && (
              <div style={{
                fontSize: 11,
                color: c.text1,
                whiteSpace: 'normal',
                lineHeight: 1.5,
                paddingBottom: items.length > 0 && !isDuration ? 4 : 0,
                borderBottom: items.length > 0 && !isDuration ? `1px dashed ${c.cardBorder}` : undefined,
                maxWidth: 560,
              }}>{freeImageLine}</div>
            )}
            {renderPriceGridTable(durationGridTitle, items, variant, undefined, undefined, subRate, singleColumnDuration)}
            {renderMultiplierNote(true)}
          </div>
        );
      }
    }

    if (isDuration && (br === 'kling4_video' || br === 'video_res_ref')) {
      const resRates = ext.resolution_rates || {};
      const items: any[] = [];
      Object.entries(resRates).forEach(([res, rates]: [string, any]) => {
        if (rates?.no_input !== undefined) {
          items.push({ label: `${res.toUpperCase()} (${tp('without_video_input', '无视频输入')})`, price: rates.no_input, unit: tp('unit_per_second') });
        }
        if (rates?.with_input !== undefined) {
          items.push({ label: `${res.toUpperCase()} (${tp('with_video_input', '含视频输入')})`, price: rates.with_input, unit: tp('unit_per_second') });
        }
        if (br === 'kling4_video' && Number(rates?.hdr_rate) > 0) {
          items.push({ label: `${res.toUpperCase()} (${tp('hdr_extra', 'HDR 附加')})`, price: rates.hdr_rate, unit: tp('unit_per_second') });
        }
      });
      if (br === 'kling4_video' && items.length === 0) {
        items.push(
          { label: `720P (${tp('without_video_input', '无视频输入')})`, price: 1.0, unit: tp('unit_per_second') },
          { label: `720P (${tp('with_video_input', '含视频输入')})`, price: 0.6, unit: tp('unit_per_second') },
        );
      }
      const tiersTitle = br === 'kling4_video'
        ? tp('kling4_video_tiers', '无视频按输出时长；含视频入≤出按输出×2，否则按入+出；HDR 另按输出时长加收')
        : tp('video_res_ref_tiers', '视频分辨率计费阶梯');
      return renderPriceGridTable(tiersTitle, items, variant, undefined, undefined, subRate);
    }

    // 2. 如果有自定义价格表 (price_table 或 resolution_rates)
    const pt = ext.price_table || ext.resolution_rates;
    if (pt && typeof pt === 'object') {
      const disabledKeys: string[] = Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : [];
      const items: any[] = [];
      const isPerMinTable = br === 'volc_audio_gen' || ext.duration_unit === 'minute';
      const isPer1kTable = br === 'volc_image_enhance' || ext.request_unit === 'per_1k';
      const unit = isDuration
        ? (isPerMinTable ? tp('unit_per_minute', '/分钟') : tp('unit_per_second'))
        : isPer1kTable
          ? tp('unit_per_1k_requests', '/千次')
          : (variant.type_name?.includes('图') || isRequests ? tp('unit_per_image') : tp('unit_per_request'));

      // 扁平化遍历 price_table 或 resolution_rates
      const resInfo = br === 'seedance2.0' ? getVariantResolutionDiscounts(variant) : null;
      const userResInfo = br === 'seedance2.0' ? getExclusiveResolutionDiscounts(variant) : null;
      const userResDiscountMap: Record<string, number> = {};
      if (userResInfo) {
        userResInfo.entries.forEach(([k, v]) => {
          userResDiscountMap[k.trim().toLowerCase()] = v;
        });
      }
      const traverseTable = (obj: any, prefix = '') => {
        const rawKeys = Object.keys(obj);
        const orderedKeys = !prefix && br === 'seedance2.0'
          ? sortResolutionKeys(rawKeys)
          : !prefix && br === 'volc_audio_gen'
            ? sortKeysByOrder(rawKeys, VOLC_AUDIO_GEN_KEY_ORDER)
            : !prefix && br === 'volc_image_enhance'
              ? sortKeysByOrder(rawKeys, VOLC_IMAGE_ENHANCE_KEY_ORDER)
              : rawKeys;
        orderedKeys.forEach((key) => {
          const val = obj[key];
          if (!isPriceTableKeyEnabled(key, br, ext, disabledKeys)) return;
          const label = prefix ? `${prefix} | ${key}` : key;
          const friendlyLabel = translateBillingKey(label, tp, uiLang !== 'zh' && uiLang !== 'zh-TW', br);
          if (typeof val === 'number') {
            items.push({ label: friendlyLabel, price: val, unit });
          } else if (val && typeof val === 'object') {
            const valAny = val as any;
            // 针对 resolution_rates 中 with_video / without_video 的特殊处理
            if (valAny.with_video !== undefined || valAny.without_video !== undefined) {
              const normKey = key.trim().toLowerCase();
              const resDisc = resInfo
                ? (resInfo.discountMap[normKey] !== undefined ? resInfo.discountMap[normKey] : resInfo.baseDiscount)
                : undefined;
              const resDiscTag = resInfo?.hasDifferentRates && resDisc !== undefined && Math.abs(resDisc - 1) > 1e-6
                ? formatMarketplaceDiscountBadgeText(resDisc)
                : undefined;
              const userResRate = userResDiscountMap[normKey];
              const userResDiscTag = userResRate !== undefined
                ? tp('user_model_discount_badge', '专属{{label}}', { label: formatResolutionDiscountLabel(userResRate) })
                : undefined;
              if (valAny.with_video !== undefined) items.push({ label: `${friendlyLabel} (${tp('with_video_short')})`, price: valAny.with_video, unit: '/ 1M', itemDiscount: resDisc, itemDiscountTag: resDiscTag, userDiscountTag: userResDiscTag });
              if (valAny.without_video !== undefined) items.push({ label: `${friendlyLabel} (${tp('without_video_short')})`, price: valAny.without_video, unit: '/ 1M', itemDiscount: resDisc, itemDiscountTag: resDiscTag, userDiscountTag: userResDiscTag });
            } else {
              traverseTable(val, label);
            }
          }
        });
      };

      traverseTable(pt);
      const discount = br === 'vidu_video' ? ext.offpeak_discount : undefined;
      if (items.length > 0) {
        const singleColumnDuration = isDuration && Object.values(pt).every((v) => typeof v === 'number');
        return withWebSearch(renderPriceGridTable('', items, variant, discount, undefined, subRate, singleColumnDuration));
      }
    }

    // 针对特定规则且无大表的特探 (seedance1.5pro, seedance1.0, volcengine)
    if (isTokens) {
      if (br === 'kimi_chat' || br === 'gpt_chat' || br === 'gemini' || isClaudeRule(billing)) {
        return withWebSearch(renderPriceGridTable('', buildStandardTokenItems(billing, ext, tp), variant, undefined, undefined, subRate));
      }
      if (br === 'gpt_billing') {
        const gptConfig = (ext && typeof ext.gpt_config === 'object' && ext.gpt_config !== null) ? ext.gpt_config : {};
        const items = [
          { key: 'input_text', label: tp('input_text') },
          { key: 'cached_input_text', label: tp('input_text_cache') },
          { key: 'input_image', label: tp('input_image') },
          { key: 'cached_input_image', label: tp('input_image_cache') },
          { key: 'output_image', label: tp('output_image') },
        ].filter(item => gptConfig[item.key]?.enabled).map(item => ({ label: item.label, price: gptConfig[item.key].rate, unit: '/ 1M' }));
        return withWebSearch(renderPriceGridTable('', items, variant, undefined, undefined, subRate));
      }
      if (br === 'multimodal') {
        const items = [
          { label: tp('text_input'), price: billing.prompt_rate, unit: '/ 1M' },
          { label: tp('image_input'), price: ext.image_prompt_rate, unit: '/ 1M' },
          { label: tp('text_output'), price: billing.completion_rate, unit: '/ 1M' },
          { label: tp('image_output', '图片输出'), price: ext.image_completion_rate, unit: '/ 1M' },
        ];
        return withWebSearch(renderPriceGridTable('', items, variant, undefined, undefined, subRate));
      }
      if (br === 'seedance1.5pro') {
        const items = [
          { label: tp('with_audio'), price: ext.audio_rate, unit: '/ 1M' },
          { label: tp('without_audio'), price: ext.base_rate, unit: '/ 1M' }
        ];
        return withWebSearch(renderPriceGridTable('', items, variant, ext.offline_discount, tp('offline_discount_prefix'), subRate));
      }
      if (br === 'seedance1.0') {
        const items = [
          { label: tp('online'), price: ext.online_rate, unit: '/ 1M' },
          { label: tp('offline'), price: ext.offline_rate, unit: '/ 1M' }
        ];
        return withWebSearch(renderPriceGridTable('', items, variant, undefined, undefined, subRate));
      }
      if (br === 'volcengine') {
        const items = [];
        if (ext.volc_video_enabled) items.push({ label: tp('with_video'), price: ext.volc_video_rate, unit: '/ 1M' });
        if (ext.volc_audio_enabled) items.push({ label: tp('with_audio'), price: ext.volc_audio_rate, unit: '/ 1M' });
        if (ext.volc_base_enabled) items.push({ label: tp('text_only'), price: ext.volc_base_rate, unit: '/ 1M' });
        return withWebSearch(renderPriceGridTable('', items, variant, undefined, undefined, subRate));
      }
    }

    if (isDuration && br === 'fal_ref_video') {
      const items = [
        { label: tp('video_output_gen', '成片生成'), price: billing.duration_rate, unit: tp('unit_per_second') },
        marketplaceReferenceTokenPrice(ext, tp),
      ];
      return renderPriceGridTable('', items, variant, undefined, undefined, subRate);
    }

    if (isDuration && br === 'kling_video') {
      const mm = ext.mode_multipliers || {};
      const sm = ext.sound_multipliers || {};
      const vm = ext.video_ref_multipliers || {};
      const items = [
        { label: tp('base_unit_price'), price: billing.duration_rate, unit: tp('unit_per_second') },
        { label: tp('standard_mode_multiplier'), price: mm.std ?? 1.0, unit: tp('unit_multiplier') },
        { label: tp('pro_mode_multiplier'), price: mm.pro ?? 1.33, unit: tp('unit_multiplier') },
        { label: tp('resolution_2k_multiplier'), price: mm['2k'] ?? 1.5, unit: tp('unit_multiplier') },
        { label: tp('resolution_4k_multiplier'), price: mm['4k'] ?? 2.0, unit: tp('unit_multiplier') },
        { label: tp('sound_on_multiplier'), price: sm.on ?? 1.5, unit: tp('unit_multiplier') },
        { label: tp('sound_off_multiplier'), price: sm.off ?? 1.0, unit: tp('unit_multiplier') },
        { label: tp('with_reference_video_multiplier'), price: vm.yes ?? 1.5, unit: tp('unit_multiplier') },
        { label: tp('without_reference_video_multiplier'), price: vm.no ?? 1.0, unit: tp('unit_multiplier') }
      ];
      return renderPriceGridTable(tp('kling_video_multiplier_details'), items, variant, undefined, undefined, subRate);
    }

    if (isDuration && br === 'kling4_video') {
      const resRates = ext.resolution_rates || {};
      const items: any[] = [];
      Object.entries(resRates).forEach(([res, rates]: [string, any]) => {
        if (variant.price_factor !== undefined || rates?.with_input !== undefined) {
          items.push({ label: `${res.toUpperCase()} (含视频输入)`, price: variant.price_factor !== undefined && typeof rates?.with_input !== 'number' ? 0.6 : rates?.with_input, unit: tp('unit_per_second') });
        }
        if (variant.price_factor !== undefined || rates?.no_input !== undefined) {
          items.push({ label: `${res.toUpperCase()} (无视频输入)`, price: variant.price_factor !== undefined && typeof rates?.no_input !== 'number' ? 1 : rates?.no_input, unit: tp('unit_per_second') });
        }
      });
      if (variant.price_factor !== undefined && Object.keys(resRates).length === 0) {
        items.push({ label: '720P (含视频输入)', price: 0.6, unit: tp('unit_per_second') }, { label: '720P (无视频输入)', price: 1, unit: tp('unit_per_second') });
      }
      return renderPriceGridTable('可灵 4.0 视频计费阶梯', items, variant, undefined, undefined, subRate);
    }

    if (isDuration && br === 'fal_ref_video' && variant.price_factor !== undefined) {
      const rates = ext.merchant_output_rates;
      const items = rates ? (['480p', '768p', '1080p'] as const).map((resolution) => ({ label: resolution.toUpperCase(), price: rates[resolution], unit: tp('unit_per_second') }))
        : [{ label: '768P', price: billing.duration_rate, unit: tp('unit_per_second') }];
      return renderPriceGridTable('', items, variant, undefined, undefined, subRate);
    }

    // 3. 兜底，展示所有的非零基础单价
    const tokenItems = buildStandardTokenItems(billing, ext, tp);
    const fRate = billing.fixed_rate ? Number(billing.fixed_rate) : 0;
    const dRate = billing.duration_rate ? Number(billing.duration_rate) : 0;
    const isPer1kReq = br === 'volc_image_enhance' || ((br === 'standard' || br === 'fixed' || !br) && ext.request_unit === 'per_1k');
    const isPerMinDur = br === 'volc_audio_gen' || ((br === 'standard' || br === 'video_quality' || !br) && ext.duration_unit === 'minute');
    const isAudioVariant = variant.type_name === '音频' || variant.type_name?.toLowerCase() === 'audio';
    const items: any[] = tokenItems.length > 0
      ? tokenItems
      : fRate > 0
        ? [{ label: tp('fixed_rate'), price: fRate, unit: isPer1kReq ? tp('unit_per_1k_requests', '/千次') : (isImageBillingRule(br, variant.type_name) ? tp('unit_per_image') : (br === 'characters' ? tp('unit_per_10k_chars') : tp('unit_per_request'))) }]
        : dRate > 0
          ? [{ label: isAudioVariant ? tp('audio_duration_rate', '音频时长') : tp('duration_rate'), price: dRate, unit: isPerMinDur ? tp('unit_per_minute', '/分钟') : tp('unit_per_second') }]
          : [];

    if (items.length > 0) {
      return withWebSearch(
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          {renderPriceGridTable('', items, variant, undefined, undefined, subRate)}
          {renderMultiplierNote(false)}
        </div>
      );
    }
    const extraOnlyNode = withWebSearch(null);
    if (extraOnlyNode) return extraOnlyNode;

    // 啥费率都没有
    return (
      <div style={{ display: 'flex', alignItems: 'baseline', gap: 6 }}>
        <span style={{ fontSize: 16, fontWeight: 600 }}>{tp('free')}</span>
      </div>
    );
  };

  const getClockTimeInTz = (tz: string): string => {
    try {
      return new Date().toLocaleTimeString('zh-CN', {
        timeZone: tz,
        hour12: false,
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      });
    } catch (e) {
      return new Date().toLocaleTimeString('zh-CN', { hour12: false });
    }
  };

  const LiveTimeMultiplierFooter: React.FC<{
    siteTimezone: string;
    siteTimezoneOffset: string;
    isLight: boolean;
    c: any;
  }> = ({ siteTimezone, siteTimezoneOffset, isLight, c }) => {
    const [liveClock, setLiveClock] = useState(() => getClockTimeInTz(siteTimezone));

    useEffect(() => {
      const timer = setInterval(() => {
        setLiveClock(getClockTimeInTz(siteTimezone));
      }, 1000);
      return () => clearInterval(timer);
    }, [siteTimezone]);

    return (
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 6,
        padding: '5px 12px',
        background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.015)',
        borderTop: `1px solid ${c.cardBorder}`,
        fontSize: 11,
        color: c.text3,
        lineHeight: 1.4,
      }}>
        <Info style={{ width: 11, height: 11, flexShrink: 0, color: c.text3 }} />
        <span>
          {tp('live_timezone_note_prefix', '计费时间段按站点运营时区')} ({tp('live_timezone_current_time', '当前时间')} <span style={{ color: c.text2 }} title={siteTimezone}>{liveClock} {siteTimezoneOffset}</span>)
        </span>
      </div>
    );
  };

  const renderTimeScheduleCard = (variant: any, ext: any) => {
    const merchant = variant.price_factor !== undefined;
    const multipliers = ext?.enable_time_multipliers && Array.isArray(ext?.time_multipliers) ? ext.time_multipliers : [];
    const showMultipliers = multipliers.length > 0;
    const lang = i18n.language;
    const discountSchedule = parseVariantDiscountSchedule(variant, lang);
    const showDiscountSchedule = discountSchedule.enabled;
    if (!showMultipliers && !showDiscountSchedule) return null;

    const isDual = showMultipliers && showDiscountSchedule;
    const isInvert = !!ext?.invert_time_multipliers;
    const remOk = ext?.invert_remainder_multiplier != null && ext.invert_remainder_multiplier !== '' && Number.isFinite(Number(ext.invert_remainder_multiplier)) && Number(ext.invert_remainder_multiplier) >= 0;
    const legacySchedule = merchant && isInvert && !remOk;
    const displayMultipliers = legacySchedule ? expandMerchantLegacySchedule(multipliers) : multipliers;
    const billingCoveredDays = new Set<number>();
    multipliers.forEach((tm: any) => {
      if (tm?.all_day) normalizeWeekdays(tm?.days).forEach((d) => billingCoveredDays.add(d));
    });
    const hasRemainderRow = !legacySchedule && showMultipliers && (remOk || isInvert || billingCoveredDays.size < 7);
    const effectiveRemainderRate = remOk ? Number(ext.invert_remainder_multiplier) : invertRemainderFromExt(ext);

    const siteTimezone = settings?.site?.default_timezone?.trim() || 'Asia/Shanghai';
    const siteTimezoneOffset = (() => {
      if (!siteTimezone) return 'UTC+8';
      if (siteTimezone === 'UTC') return 'UTC+0';
      if (siteTimezone.startsWith('UTC') || siteTimezone.startsWith('GMT')) {
        return siteTimezone.replace('GMT', 'UTC');
      }
      if (siteTimezone.match(/^[+-]\d/)) {
        return `UTC${siteTimezone}`;
      }
      try {
        const date = new Date();
        const str = date.toLocaleString('en-US', { timeZone: siteTimezone, timeZoneName: 'shortOffset' });
        const match = str.match(/(GMT|UTC)([+-]\d{1,2}(:\d{2})?)/);
        if (match && match[2]) return `UTC${match[2]}`;
        if (str.includes('GMT') || str.includes('UTC')) return 'UTC+0';
      } catch (e) {}
      return 'UTC+8';
    })();

    const { weekday: curWeekday, minutes: curMinutes } = getSiteClockParts(siteTimezone);
    const activeMultiplierIdx = showMultipliers ? findActiveTimeRuleIndex(displayMultipliers, curWeekday, curMinutes) : -2;
    const currentBillingRate = showMultipliers
      ? resolveTimeMultiplierAt(multipliers, isInvert, curWeekday, curMinutes, remOk ? Number(ext.invert_remainder_multiplier) : null)
      : 1;

    const discountRules: TimeMultiplierRule[] = discountSchedule.slots.map((s) => ({
      all_day: s.all_day,
      start: s.start,
      end: s.end,
      days: s.days,
      multiplier: s.global_discount,
    }));
    const activeDiscountIdx = showDiscountSchedule ? findActiveTimeRuleIndex(discountRules, curWeekday, curMinutes) : -2;
    const currentDiscountRate = showDiscountSchedule
      ? resolveTimeMultiplierAt(discountRules, false, curWeekday, curMinutes, discountSchedule.baseGlobalDiscount)
      : 1;
    const combinedRate = currentBillingRate * currentDiscountRate;
    const renderActiveSlotPill = () => (
      <span style={{
        fontSize: 10,
        fontWeight: 600,
        lineHeight: '15px',
        padding: '0 5px',
        borderRadius: 3,
        background: isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.12)',
        color: c.text1,
        border: `1px solid ${isLight ? 'rgba(0, 0, 0, 0.15)' : 'rgba(255, 255, 255, 0.2)'}`,
        whiteSpace: 'nowrap',
      }}>
        {tp('current_active_slot', '当前生效')}
      </span>
    );

    const renderRateBadge = (rate: number, _isRemainder = false) => {
      if (marketplaceTimeFree(rate, merchant)) {
        return (
          <span style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 5,
            fontSize: 11,
            padding: '1px 7px',
            borderRadius: 4,
            background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.05)',
            color: c.text1,
            border: `1px solid ${c.cardBorder}`,
            lineHeight: '16px',
            whiteSpace: 'nowrap',
            fontWeight: 600,
          }}>
            {tp('free')}
          </span>
        );
      }
      const isDiscount = rate < 1;
      const isBaseline = merchant ? rate === 1 : Math.abs(rate - 1) < 0.001;

      if (isDiscount) {
        return (
          <span style={{
            display: 'inline-flex',
            alignItems: 'center',
            fontSize: 11,
            padding: '1px 7px',
            borderRadius: 4,
            background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.05)',
            color: c.text1,
            border: `1px solid ${c.cardBorder}`,
            lineHeight: '16px',
            whiteSpace: 'nowrap',
          }}>
            <span style={{ fontWeight: 600 }}>
              {marketplaceTimeRate(rate, merchant)}x
            </span>
          </span>
        );
      }

      if (isBaseline) {
        return (
          <span style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 5,
            fontSize: 11,
            padding: '1px 7px',
            borderRadius: 4,
            background: 'transparent',
            color: c.text3,
            border: `1px solid ${c.cardBorder}`,
            lineHeight: '16px',
            whiteSpace: 'nowrap',
          }}>
            <span>
              1.00x
            </span>
          </span>
        );
      }

      return (
        <span style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 5,
          fontSize: 11,
          padding: '1px 7px',
          borderRadius: 4,
          background: isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.08)',
          color: c.text1,
          border: `1px solid ${c.cardBorder}`,
          lineHeight: '16px',
          whiteSpace: 'nowrap',
        }}>
          <span style={{ fontWeight: 600 }}>
            {marketplaceTimeRate(rate, merchant)}x
          </span>
          <span style={{ color: c.text3, fontSize: 10.5 }}>
            {tp('peak_rate', '高峰')}
          </span>
        </span>
      );
    };

    return (
      <div style={{
        marginTop: 8,
        borderRadius: 6,
        border: `1px solid ${c.cardBorder}`,
        background: isLight ? '#fafafa' : c.cardBg,
        overflow: 'hidden',
        whiteSpace: 'normal',
        minWidth: 280,
      }}>
        {/* 双重分时段同时生效时的顶部综合说明栏 */}
        {isDual && (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 8,
            padding: '7px 10px',
            background: isLight ? 'rgba(0, 0, 0, 0.02)' : 'rgba(255, 255, 255, 0.03)',
            borderBottom: `1px solid ${c.cardBorder}`,
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', minWidth: 0 }}>
              <Clock style={{ width: 12, height: 12, color: c.text2 }} />
              <span style={{ fontSize: 12, fontWeight: 600, color: c.text1 }}>
                {tp('dual_schedule_title', '双重分时段规则同时生效')}
              </span>
              <span style={{ fontSize: 11, color: c.text3 }}>
                · {tp('dual_schedule_formula', '实际结算价 = 默认原价 × 计费时段倍率 × 模型时段折扣')}
              </span>
            </div>

            <span style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 5,
              fontSize: 11,
              padding: '2px 8px',
              borderRadius: 4,
              background: isLight ? '#ffffff' : 'rgba(255,255,255,0.06)',
              color: c.text1,
              border: `1px solid ${c.cardBorder}`,
              lineHeight: '16px',
              whiteSpace: 'nowrap',
              marginLeft: 'auto',
            }}>
              <span style={{ color: c.text3 }}>{tp('current_combined_rate', '当前综合')}:</span>
              <span style={{ fontWeight: 600 }}>
                {marketplaceTimeFree(combinedRate, merchant)
                  ? tp('free')
                  : `${marketplaceTimeRate(currentBillingRate, merchant)}x × ${marketplaceTimeRate(currentDiscountRate, merchant)}x = ${marketplaceTimeRate(combinedRate, merchant)}x`}
              </span>
            </span>
          </div>
        )}

        {/* 1. 计费规则 · 时段倍率 */}
        {showMultipliers && (
          <div>
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 6,
              padding: '6px 10px',
              background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)',
              borderBottom: `1px solid ${c.cardBorder}`,
            }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                {!isDual && <Clock style={{ width: 12, height: 12, color: c.text3 }} />}
                <span style={{ fontSize: 12, fontWeight: 600, color: c.text1 }}>
                  {isDual
                    ? tp('billing_time_multiplier_sub', '计费规则 · 时段倍率')
                    : tp('time_multiplier_schedule', '时段倍率规划')}
                </span>
                {!isDual && (
                  <span style={{ fontSize: 11, color: c.text3 }}>
                    · {tp('time_multiplier_formula', '实际价 = 默认价 × 当时倍率')}
                  </span>
                )}
              </div>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column' }}>
              {displayMultipliers.map((tm: any, idx: number) => {
                const meta = marketplaceMultiplierMeta(tm, !legacySchedule && isInvert, lang, ext.invert_remainder_multiplier, merchant);
                const isLast = idx === displayMultipliers.length - 1 && !hasRemainderRow;
                const isActive = idx === activeMultiplierIdx;

                return (
                  <div
                    key={idx}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 10,
                      padding: '6px 10px',
                      borderBottom: isLast ? 'none' : `1px solid ${isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.03)'}`,
                      transition: 'background 0.15s ease',
                    }}
                    onMouseEnter={(e) => {
                      e.currentTarget.style.background = isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)';
                    }}
                    onMouseLeave={(e) => {
                      e.currentTarget.style.background = 'transparent';
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, flexWrap: 'wrap' }}>
                      <span style={{
                        fontSize: 12,
                        fontWeight: 500,
                        color: c.text1,
                        whiteSpace: 'nowrap',
                      }}>
                        {meta.allDay ? tp('all_day', '全天') : `${tm.start} ~ ${tm.end}`}
                      </span>
                      <span style={{ color: c.textMuted, fontSize: 11 }}>·</span>
                      <span style={{ fontSize: 11.5, color: c.text3, whiteSpace: 'nowrap' }}>
                        {meta.daysText || tp('everyday', '每天')}
                      </span>
                      {isActive && renderActiveSlotPill()}
                    </div>

                    <div style={{ flexShrink: 0, marginLeft: 'auto' }}>
                      {renderRateBadge(meta.selected)}
                    </div>
                  </div>
                );
              })}

              {hasRemainderRow && (
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 10,
                    padding: '6px 10px',
                    borderTop: `1px dashed ${c.cardBorder}`,
                    transition: 'background 0.15s ease',
                  }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.background = isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.background = 'transparent';
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                    <span style={{ fontSize: 12, color: c.text3, whiteSpace: 'nowrap' }}>
                      {tp('unplanned_period', '标准时间段')}
                    </span>
                    {activeMultiplierIdx === -1 && renderActiveSlotPill()}
                  </div>
                  <div style={{ flexShrink: 0, marginLeft: 'auto' }}>
                    {renderRateBadge(effectiveRemainderRate, true)}
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {/* 2. 模型配置 · 时段折扣 */}
        {showDiscountSchedule && (
          <div style={{ borderTop: isDual ? `1px solid ${c.cardBorder}` : 'none' }}>
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 6,
              padding: '6px 10px',
              background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)',
              borderBottom: `1px solid ${c.cardBorder}`,
            }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                {!isDual && <Clock style={{ width: 12, height: 12, color: c.text3 }} />}
                <span style={{ fontSize: 12, fontWeight: 600, color: c.text1 }}>
                  {isDual
                    ? tp('model_discount_schedule_sub', '模型配置 · 时段折扣')
                    : tp('discount_schedule_title', '时段规划')}
                </span>
                {!isDual && (
                  <span style={{ fontSize: 11, color: c.text3 }}>
                    · {tp('discount_schedule_formula', '实际价 = 默认价 × 当时折扣（上方价格已实时折算）')}
                  </span>
                )}
              </div>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column' }}>
              {discountSchedule.slots.map((slot, idx) => {
                const isLast = idx === discountSchedule.slots.length - 1 && !discountSchedule.hasUnplannedPeriod;
                const isActive = idx === activeDiscountIdx;

                return (
                  <div
                    key={idx}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 10,
                      padding: '6px 10px',
                      borderBottom: isLast ? 'none' : `1px solid ${isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.03)'}`,
                      transition: 'background 0.15s ease',
                    }}
                    onMouseEnter={(e) => {
                      e.currentTarget.style.background = isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)';
                    }}
                    onMouseLeave={(e) => {
                      e.currentTarget.style.background = 'transparent';
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, flexWrap: 'wrap' }}>
                      <span style={{
                        fontSize: 12,
                        fontWeight: 500,
                        color: c.text1,
                        whiteSpace: 'nowrap',
                      }}>
                        {slot.all_day ? tp('all_day', '全天') : `${slot.start} ~ ${slot.end}`}
                      </span>
                      <span style={{ color: c.textMuted, fontSize: 11 }}>·</span>
                      <span style={{ fontSize: 11.5, color: c.text3, whiteSpace: 'nowrap' }}>
                        {slot.daysText || tp('everyday', '每天')}
                      </span>
                      {isActive && renderActiveSlotPill()}
                    </div>

                    <div style={{ flexShrink: 0, marginLeft: 'auto' }}>
                      {renderRateBadge(slot.global_discount)}
                    </div>
                  </div>
                );
              })}

              {discountSchedule.hasUnplannedPeriod && (
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 10,
                    padding: '6px 10px',
                    borderTop: `1px dashed ${c.cardBorder}`,
                    transition: 'background 0.15s ease',
                  }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.background = isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.background = 'transparent';
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                    <span style={{ fontSize: 12, color: c.text3, whiteSpace: 'nowrap' }}>
                      {tp('unplanned_period', '标准时间段')}
                    </span>
                    {activeDiscountIdx === -1 && renderActiveSlotPill()}
                  </div>
                  <div style={{ flexShrink: 0, marginLeft: 'auto' }}>
                    {renderRateBadge(discountSchedule.baseGlobalDiscount, true)}
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {/* 底部实时时区时钟说明 */}
        <LiveTimeMultiplierFooter
          siteTimezone={siteTimezone}
          siteTimezoneOffset={siteTimezoneOffset}
          isLight={isLight}
          c={c}
        />
      </div>
    );
  };

  const renderUniversalPriceDetails = (variant: any) => {
    if (variant.billing_invalid) return renderBillingInvalid();
    const node = renderUniversalPriceDetailsInner(variant);
    const resDiscountInfo = getVariantResolutionDiscounts(variant);
    const effectiveDiscount = resDiscountInfo
      ? resDiscountInfo.minDiscount
      : getEffectiveMarketplaceDiscount(variant);
    const hasDiscount = effectiveDiscount !== null;
    const billing = variant.billing || getFallbackBilling(variant);
    const ext = safeParseJson(billing?.extended_config);
    const showMultipliers = Boolean(ext?.enable_time_multipliers && Array.isArray(ext.time_multipliers) && ext.time_multipliers.length > 0);
    const discountSchedule = parseVariantDiscountSchedule(variant, i18n.language);
    const showDiscountSchedule = discountSchedule.enabled;
    const showScheduleCard = showMultipliers || showDiscountSchedule;
    const allUpstreamChannels = variant.price_factor !== undefined ? [] : uniqueSubchannelsByRate(
      (Array.isArray(variant.ha_subchannels) ? variant.ha_subchannels : []).filter((sub: any) => sub.is_ha || Number(sub.rate) !== 1)
    );
    const isOneRate = (rate: any) => Math.abs((Number(rate) || 1) - 1) < 1e-6;
    const hasDefaultHa = Boolean(
      variant.has_ha && (
        allUpstreamChannels.length === 0 ||
        allUpstreamChannels.some((sub: any) => sub.is_ha && isOneRate(sub.rate))
      )
    );
    const upstreamChannels = allUpstreamChannels.filter((sub: any) => !isOneRate(sub.rate));

    const showDefaultPricingHeader = hasDefaultHa || upstreamChannels.length > 0;
    const showUpstreamChannels = upstreamChannels.length > 0;

    const isLimitedDiscount = hasTimedLimitedDiscount(variant);
    const discountText = effectiveDiscount !== null
      ? (variant.price_factor !== undefined
        ? formatMarketplaceDiscountBadgeText(effectiveDiscount, true)
        : resDiscountInfo?.hasDifferentRates
        ? formatDiscountFromBadgeText(effectiveDiscount)
        : formatMarketplaceDiscountBadgeText(effectiveDiscount))
      : '';

    const discountPill = hasDiscount ? (
      <span title={variant.price_factor !== undefined ? String(variant.price_factor) : undefined} style={{
        ...getMarketplaceBadgeStyle(true),
        background: 'linear-gradient(135deg, #ff4d4f 0%, #ff7875 100%)',
        color: '#fff',
        border: 'none',
        boxShadow: '0 1px 3px rgba(255,77,79,0.2)',
      }}>
        {showDiscountSchedule
          ? tp('current_slot_discount', '当前时段 {{label}}', { label: discountText })
          : discountText}
      </span>
    ) : null;

    const discountBadgeNode = discountPill && resDiscountInfo?.hasDifferentRates ? (
      <Tooltip title={renderResolutionDiscountTooltip(resDiscountInfo.items)}>
        {discountPill}
      </Tooltip>
    ) : discountPill;

    const resolutionDiscountNode = hasDiscount && resDiscountInfo?.hasDifferentRates
      ? renderResolutionDiscountTag(resDiscountInfo.items, true)
      : null;

    const limitedDiscountNode = hasDiscount && isLimitedDiscount
      ? renderLimitedDiscountTag(variant, true, true)
      : null;

    const userModelDiscount = getExclusiveModelDiscount(variant);
    const userCacheReadDiscount = getExclusiveCacheReadDiscount(variant);
    const hasUserExclusive = userModelDiscount !== null || userCacheReadDiscount !== null;
    const userDiscountBadgeNode = hasUserExclusive
      ? renderUserModelDiscountBadge(userModelDiscount, true, true, variant, true)
      : null;

    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
        {(showDefaultPricingHeader || hasDiscount || hasUserExclusive) && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', marginBottom: 2 }}>
            {showDefaultPricingHeader && (
              <span style={{
                fontSize: 11, fontWeight: 600, padding: '2px 8px', borderRadius: MP_TAG_RADIUS,
                background: isLight ? '#09090b' : '#fafafa',
                color: isLight ? '#fafafa' : '#09090b',
                display: 'inline-block', lineHeight: '16px'
              }}>
                {tp('default_pricing', 'Default pricing')}
              </span>
            )}
            {hasDefaultHa && (
              <span style={{
                fontSize: 11,
                padding: '1px 6px',
                borderRadius: MP_TAG_RADIUS,
                background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.05)',
                color: isLight ? '#52525b' : c.text2,
                border: `1px solid ${c.cardBorder}`,
                lineHeight: '16px',
                display: 'inline-block',
              }}>
                HA
              </span>
            )}
            {discountBadgeNode}
            {resolutionDiscountNode}
            {limitedDiscountNode}
            {userDiscountBadgeNode}
          </div>
        )}
        {node}
        {showScheduleCard && renderTimeScheduleCard(variant, ext)}
        {showUpstreamChannels && (
          <div style={{
            marginTop: showScheduleCard ? 8 : 10,
            display: 'flex',
            flexDirection: 'column'
          }}>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              {upstreamChannels.map((sub: any, idx: number) => {
                const subRate = Number(sub.rate) || 1;
                return (
                  <div key={idx} style={{ 
                    fontSize: 13, 
                    display: 'flex', 
                    flexDirection: 'column',
                    gap: 4,
                    paddingBottom: idx === upstreamChannels.length - 1 ? 0 : 8,
                    paddingTop: idx === 0 ? 0 : 8,
                    borderBottom: idx === upstreamChannels.length - 1 ? 'none' : `1px dashed ${c.cardBorder}`
                  }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                        {Boolean(sub.is_ha) && (
                          <span style={{ 
                            fontSize: 11, 
                            padding: '1px 6px', 
                            borderRadius: MP_TAG_RADIUS,
                            background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.05)',
                            color: isLight ? '#52525b' : c.text2,
                            border: `1px solid ${c.cardBorder}`,
                            lineHeight: '16px',
                            display: 'inline-block',
                          }}>
                            HA
                          </span>
                        )}
                        <span style={{ 
                          fontSize: 11, 
                          padding: '1px 6px', 
                          borderRadius: MP_TAG_RADIUS,
                          background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.05)',
                          color: isLight ? '#52525b' : c.text2,
                          border: `1px solid ${c.cardBorder}`,
                          lineHeight: '16px',
                          display: 'inline-block',
                        }}>
                          {formatRate(subRate)}x
                        </span>
                    </div>
                    <div style={{ background: isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', padding: '6px 10px', borderRadius: 6 }}>
                      {renderUniversalPriceDetailsInner(variant, subRate)}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>
    );
  };

  const supportedLanguages = settings?.site?.supported_languages?.length ? settings.site.supported_languages : ['zh', 'en'];
  const implementedLangs = implementedLanguages;

  const langItems = supportedLanguages
    .filter(lng => implementedLangs.includes(lng))
    .map(lng => ({
      key: lng,
      label: LANG_NAME_MAP[lng] || lng,
      onClick: () => changeLanguage(lng),
    }));



  const announcementContent = (
    <div style={{ width: 360, display: 'flex', flexDirection: 'column' }}>
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'space-between',
        padding: '16px 20px', borderBottom: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.08)'
      }}>
        <span style={{ color: c.text1, fontSize: 16, fontWeight: 500 }}>{_t('header.notifications', '通知')}</span>
      </div>

      <div style={{
        maxHeight: 480, overflowY: 'auto', padding: announcements.length > 0 ? '16px' : '60px 20px',
        display: 'flex', flexDirection: 'column',
      }}>
        {announcements.length > 0 ? (
          <List
            itemLayout="vertical"
            dataSource={announcements}
            split={false}
            renderItem={(item) => (
              <div
                key={item.id}
                style={{
                  background: isLight ? '#f9fafb' : 'rgba(255, 255, 255, 0.04)',
                  borderRadius: 12,
                  padding: '16px',
                  marginBottom: 12,
                  transition: 'all 0.3s cubic-bezier(0.4, 0, 0.2, 1)',
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.background = isLight ? '#f3f4f6' : 'rgba(255, 255, 255, 0.08)';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.background = isLight ? '#f9fafb' : 'rgba(255, 255, 255, 0.04)';
                }}
              >
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8, marginBottom: 12 }}>
                  <div style={{ display: 'flex', alignItems: 'flex-start', gap: 10 }}>
                    {item.is_pinned === 1 && (
                      <div style={{
                        background: isLight ? 'rgba(24, 24, 27, 0.06)' : 'rgba(250, 250, 250, 0.1)',
                        color: isLight ? '#18181b' : '#fafafa',
                        border: isLight ? '1px solid rgba(24, 24, 27, 0.12)' : '1px solid rgba(250, 250, 250, 0.18)',
                        fontSize: 12,
                        padding: '2px 6px', borderRadius: 4, marginTop: 2, whiteSpace: 'nowrap',
                        flexShrink: 0
                      }}>
                        {_t('common.pinned', '置顶')}
                      </div>
                    )}
                    <div style={{ color: c.text1, fontSize: 15, fontWeight: 500, lineHeight: 1.5 }}>
                      {getAnnouncementLabel(item.title)}
                    </div>
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, color: c.text3, fontSize: 12 }}>
                    <ScheduleOutlined />
                    {formatApiDateTime(getAnnouncementDisplayTime(item), 'YYYY-MM-DD HH:mm')}
                  </div>
                </div>

                <div
                  className="quill-content"
                  dangerouslySetInnerHTML={{ __html: getAnnouncementLabel(item.content) }}
                  style={{
                    color: c.text2, fontSize: 13, lineHeight: 1.6,
                    background: 'transparent', padding: '0', overflowWrap: 'break-word', wordBreak: 'break-all'
                  }}
                />
              </div>
            )}
          />
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', textAlign: 'center' }}>
            <BellOutlined style={{ fontSize: 64, color: isLight ? '#e5e7eb' : 'rgba(255,255,255,0.1)', marginBottom: 24 }} />
            <div style={{ color: isLight ? '#6b7280' : '#e5e5e5', fontSize: 15, fontWeight: 500, marginBottom: 8 }}>{_t('header.no_notifications', '你的通知将出现在这里')}</div>
            <div style={{ color: isLight ? '#9ca3af' : 'rgba(255,255,255,0.45)', fontSize: 13, lineHeight: 1.6, maxWidth: 260 }}>
              {_t('header.no_notifications_desc', '平台重要公告及更新内容将在这里展示，即可第一时间收到通知。')}
            </div>
          </div>
        )}
      </div>
    </div>
  );

  const legacyQueryTarget = (searchParams.get('mid') || searchParams.get('model') || '').trim();
  const hasDetailTarget = Boolean(routeSplat || legacyQueryTarget);
  const isExplicitModelsListRoute =
    !hasDetailTarget &&
    tabParam !== 'quotes' &&
    tabParam !== 'live_quotes' &&
    tabParam !== 'trending' &&
    Boolean(tabParam === 'models' || typeParam || providerParam || qParam);
  const preconfirmedMarketplaceAccess =
    pluginsReady && isPluginVisibleForUser('model_marketplace');

  // 未确认权限、401 重定向中、或目标视图非明确模型列表时，直接渲染同底色居中加载态，彻底杜绝闪现列表骨架、侧边栏顶跳或假热门推荐页
  if (
    accessState === 'redirecting' ||
    (accessState === 'loading' && (!preconfirmedMarketplaceAccess || !isExplicitModelsListRoute))
  ) {
    return (
      <div
        style={{
          minHeight: '100vh',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          background: c.bg,
        }}
      >
        <Spin size="large" />
      </div>
    );
  }

  // 无权访问（403）或后台已关闭插件：独立全屏结果页，不暴露左侧模型菜单及顶栏导航按钮
  if (forbidden || pluginDisabled) {
    return (
      <div
        style={{
          minHeight: '100vh',
          display: 'flex',
          justifyContent: 'center',
          alignItems: 'center',
          background: c.bg,
          padding: 24,
        }}
      >
        <Result
          icon={<LockOutlined style={{ color: c.text3 }} />}
          title={
            <span style={{ color: c.text1 }}>
              {pluginDisabled
                ? tp('plugin_disabled', '模型广场暂未开放')
                : tp('no_access')}
            </span>
          }
          subTitle={
            <span style={{ color: c.text3 }}>
              {pluginDisabled
                ? tp('plugin_disabled_desc', '当前站点暂未启用模型广场功能')
                : tp('no_access_desc')}
            </span>
          }
          extra={
            <Button type="primary" onClick={() => navigate(user ? '/dashboard' : '/')}>
              {user ? tp('back_dashboard') : tp('back_home', '返回首页')}
            </Button>
          }
        />
      </div>
    );
  }

  const showModelsSkeleton = loading && groupedModels.length === 0;

  return (
    <>
      <style>{`
        .mp-top-nav-glass.ant-layout-header {
          line-height: inherit;
          -webkit-backdrop-filter: ${isLight ? 'blur(16px)' : 'blur(18px) saturate(180%)'} !important;
          backdrop-filter: ${isLight ? 'blur(16px)' : 'blur(18px) saturate(180%)'} !important;
        }
        .mp-search .ant-input-affix-wrapper { background: ${c.searchBg} !important; border: 1px solid ${c.searchBorder} !important; border-radius: 8px !important; height: 40px; font-size: 14px; }
        .mp-search .ant-input-affix-wrapper:hover, .mp-search .ant-input-affix-wrapper:focus-within { border-color: ${c.focusBorder} !important; }
        .mp-search .ant-input { background: transparent !important; color: ${c.text2} !important; }
        .mp-models-page { width: 100%; max-width: ${MP_GRID_MAX_WIDTH}px; margin-left: auto; margin-right: auto; }
        .mp-card { border: 1px solid ${c.cardBorder}; border-radius: 5px; padding: 15px; cursor: pointer; transition: all 0.3s cubic-bezier(0.4, 0, 0.2, 1); background: ${c.cardBg}; position: relative; font-size: 14px; font-weight: 400; }
        .mp-card h3 { font-size: 14px; font-weight: 400; }
        .mp-card:hover { border-color: ${isLight ? '#999999' : '#444448'} !important; background: ${c.cardHoverBg}; transform: translateY(-4px); box-shadow: 0 12px 30px ${c.shadow}; }
        .mp-avail-seg-normal { background: ${isLight ? '#10b981' : '#34d399'}; }
        .mp-card:hover .mp-avail-seg-normal { opacity: 0.92 !important; }
        .mp-avail-detail-bar:hover { opacity: 1 !important; transform: scaleY(1.22); }
        .mp-card-icon { width: 36px; height: 36px; border-radius: 5px; display: flex; align-items: center; justify-content: center; font-size: 16px; flex-shrink: 0; }
        .mp-card-logo {
          width: 48px;
          height: 48px;
          border-radius: 5px;
          background: ${isLight ? '#ffffff' : 'rgba(255, 255, 255, 0.05)'};
          border: 1px solid ${isLight ? 'rgba(0, 0, 0, 0.08)' : 'rgba(255, 255, 255, 0.08)'};
          box-shadow: ${isLight ? '0 1px 3px rgba(0, 0, 0, 0.04)' : '0 2px 6px rgba(0, 0, 0, 0.2)'};
          display: flex;
          align-items: center;
          justify-content: center;
          flex-shrink: 0;
          overflow: hidden;
          transition: all 0.2s ease;
        }
        .mp-new-badge { font-family: inherit; font-size: 11px; font-weight: 600; line-height: 18px; letter-spacing: 0; padding: 1px 8px; border-radius: ${MP_TAG_RADIUS}px; background: ${isLight ? '#18181b' : '#fafafa'}; color: ${isLight ? '#fafafa' : '#18181b'}; flex-shrink: 0; display: inline-flex; align-items: center; }
        @keyframes mp-skel-shimmer {
          0% { background-position: 100% 0; }
          100% { background-position: -100% 0; }
        }
        .mp-skel {
          background-image: linear-gradient(90deg, ${isLight ? '#ececef 25%, #f7f7f8 50%, #ececef 75%' : 'rgba(255,255,255,0.05) 25%, rgba(255,255,255,0.10) 50%, rgba(255,255,255,0.05) 75%'});
          background-size: 200% 100%;
          animation: mp-skel-shimmer 1.15s ease-in-out infinite;
        }
        .mp-card.mp-skel-card:hover {
          transform: none !important;
          box-shadow: none !important;
          border-color: ${c.cardBorder} !important;
          background: ${c.cardBg} !important;
        }
        @keyframes mp-card-reveal {
          from { opacity: 0; transform: translateY(8px); }
          to { opacity: 1; transform: none; }
        }
        .mp-grid-reveal .mp-card {
          animation: mp-card-reveal 0.28s ease-out both;
        }
        .mp-sidebar-content { padding: 8px 0; overflow-y: auto; height: 100%; }
        .mp-sidebar-content::-webkit-scrollbar { width: 4px; }
        .mp-sidebar-content::-webkit-scrollbar-thumb { background: ${c.scrollThumb}; border-radius: 4px; }
        .mp-sidebar-title { font-size: 11px; font-weight: 600; color: ${c.text3}; text-transform: uppercase; letter-spacing: 0.5px; margin-bottom: 12px; padding: 0 20px; }
        /* 左侧菜单选中高亮与控制台 .custom-sider .ant-menu-item-selected 完全一致 */
        .mp-sidebar-item { display: flex; align-items: center; gap: 8px; height: 34px; padding: 0 12px; margin: 4px 8px; border: 1px solid transparent; box-sizing: border-box; border-radius: 8px; cursor: pointer; transition: background-color 0.12s, color 0.12s, border-color 0.12s, box-shadow 0.12s; font-size: 13.5px; color: ${isLight ? '#52525b' : 'rgba(255, 255, 255, 0.65)'}; }
        .mp-sidebar-item:not(.active):hover { background-color: ${isLight ? 'rgba(0, 0, 0, 0.04)' : 'rgba(255, 255, 255, 0.04)'}; color: ${isLight ? '#18181b' : '#ffffff'}; }
        .mp-sidebar-item:not(.active):active { background-color: ${isLight ? 'rgba(0, 0, 0, 0.07)' : 'rgba(255, 255, 255, 0.09)'}; }
        .mp-sidebar-item.active {
          background-color: ${isLight ? 'rgba(0, 0, 0, 0.045)' : 'rgba(255, 255, 255, 0.06)'} !important;
          border-color: ${isLight ? 'rgba(0, 0, 0, 0.07) rgba(0, 0, 0, 0.09) rgba(0, 0, 0, 0.11)' : 'rgba(255, 255, 255, 0.16) rgba(255, 255, 255, 0.1) rgba(255, 255, 255, 0.1)'} !important;
          box-shadow: ${isLight ? 'inset 0 1px 0 rgba(255, 255, 255, 0.7), 0 1px 2px rgba(0, 0, 0, 0.04)' : 'inset 0 1px 0 rgba(255, 255, 255, 0.04), 0 1px 2px rgba(0, 0, 0, 0.24)'} !important;
          color: ${isLight ? '#18181b' : '#ffffff'} !important;
          font-weight: 500;
        }
        .mp-sidebar-item.active:hover,
        .mp-sidebar-item.active:active {
          background-color: ${isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.08)'} !important;
          border-color: ${isLight ? 'rgba(0, 0, 0, 0.09) rgba(0, 0, 0, 0.11) rgba(0, 0, 0, 0.13)' : 'rgba(255, 255, 255, 0.2) rgba(255, 255, 255, 0.12) rgba(255, 255, 255, 0.12)'} !important;
          color: ${isLight ? '#18181b' : '#ffffff'} !important;
        }
        .mp-sidebar-item.active .mp-sidebar-count { color: ${isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.85)'}; }
        .mp-sidebar-count { margin-left: auto; font-size: 12px; color: ${c.textMuted}; font-weight: 500; }
        .mp-sidebar-divider { height: 1px; background: ${c.cardBorder}; margin: 20px 8px; }
        .mp-level-switch-btn { width: 100%; display: flex; align-items: center; gap: 8px; height: 34px; padding: 0 10px; border-radius: 8px; cursor: pointer; border: 1px solid ${isLight ? 'rgba(0, 0, 0, 0.1)' : 'rgba(255, 255, 255, 0.1)'}; background: ${isLight ? 'rgba(0, 0, 0, 0.025)' : 'rgba(255, 255, 255, 0.035)'}; color: ${isLight ? '#3f3f46' : 'rgba(255, 255, 255, 0.78)'}; font-size: 13px; transition: background-color 0.15s ease, border-color 0.15s ease, color 0.15s ease, box-shadow 0.15s ease; box-sizing: border-box; text-align: left; }
        .mp-level-switch-btn:hover { background: ${isLight ? 'rgba(0, 0, 0, 0.05)' : 'rgba(255, 255, 255, 0.07)'}; border-color: ${isLight ? 'rgba(0, 0, 0, 0.18)' : 'rgba(255, 255, 255, 0.2)'}; color: ${isLight ? '#18181b' : '#ffffff'}; }
        .mp-level-switch-btn.previewing { border-color: ${isLight ? 'rgba(0, 0, 0, 0.22)' : 'rgba(255, 255, 255, 0.24)'}; background: ${isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.085)'}; color: ${isLight ? '#18181b' : '#ffffff'}; box-shadow: ${isLight ? 'inset 0 1px 0 rgba(255, 255, 255, 0.75), 0 1px 2px rgba(0, 0, 0, 0.05)' : 'inset 0 1px 0 rgba(255, 255, 255, 0.07), 0 1px 3px rgba(0, 0, 0, 0.28)'}; }
        .mp-level-switch-btn.previewing:hover { background: ${isLight ? 'rgba(0, 0, 0, 0.085)' : 'rgba(255, 255, 255, 0.115)'}; border-color: ${isLight ? 'rgba(0, 0, 0, 0.3)' : 'rgba(255, 255, 255, 0.34)'}; }
        .mp-level-switch-reset { border: none; background: transparent; padding: 1px 4px; border-radius: 4px; font-size: 11px; color: ${isLight ? '#71717a' : 'rgba(255, 255, 255, 0.55)'}; cursor: pointer; line-height: 1.2; transition: color 0.15s ease, background-color 0.15s ease; }
        .mp-level-switch-reset:hover { color: ${isLight ? '#18181b' : '#ffffff'}; background: ${isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.08)'}; }
        .mp-level-switch-opt { display: flex; align-items: center; gap: 8px; padding: 7px 10px; border-radius: 6px; border: 1px solid transparent; cursor: pointer; font-size: 13px; color: ${isLight ? '#3f3f46' : 'rgba(255, 255, 255, 0.78)'}; transition: background-color 0.12s ease, color 0.12s ease, border-color 0.12s ease; }
        .mp-level-switch-opt:hover { background: ${isLight ? 'rgba(0, 0, 0, 0.045)' : 'rgba(255, 255, 255, 0.06)'}; color: ${isLight ? '#18181b' : '#ffffff'}; }
        .mp-level-switch-opt.active { background: ${isLight ? 'rgba(0, 0, 0, 0.065)' : 'rgba(255, 255, 255, 0.095)'}; border-color: ${isLight ? 'rgba(0, 0, 0, 0.12)' : 'rgba(255, 255, 255, 0.18)'}; color: ${isLight ? '#18181b' : '#ffffff'}; font-weight: 500; }
        @keyframes mp-switch-progress {
          0% { transform: translateX(-100%); }
          100% { transform: translateX(280%); }
        }
        @keyframes mp-view-switch-in {
          from { opacity: 0; transform: translateY(6px); }
          to { opacity: 1; transform: none; }
        }
        .mp-view-switch-enter { animation: mp-view-switch-in 0.26s cubic-bezier(0.22, 1, 0.36, 1) both; }
        
        @media (max-width: 767px) {
          .responsive-table-wrapper { border: none !important; background: transparent !important; box-shadow: none !important; overflow: visible !important; }
          .responsive-table-wrapper > div { overflow-x: visible !important; }
          .responsive-table { min-width: 100% !important; display: block; }
          .responsive-table thead { display: none; }
          .responsive-table tbody { display: block; }
          .responsive-table tr { display: block; background: ${c.cardBg} !important; border: 1px solid ${c.cardBorder} !important; border-radius: 8px; margin-bottom: 16px; padding: 0; box-shadow: 0 4px 12px rgba(0,0,0,0.05); }
          .responsive-table tr:hover { transform: none !important; }
          .responsive-table td { display: block; padding: 16px !important; border-bottom: 1px solid ${isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)'} !important; width: 100%; box-sizing: border-box; }
          .responsive-table td:last-child { border-bottom: none !important; }
          .responsive-table td::before { 
            content: attr(data-label); 
            display: block; 
            font-size: 11px; 
            font-weight: 600; 
            color: ${c.text3}; 
            margin-bottom: 8px; 
            text-transform: uppercase; 
          }
        }
      `}</style>

      <Layout style={{ height: '100vh', overflow: 'hidden', background: c.bg }}>
        <Sider
          trigger={null}
          collapsible
          collapsed={collapsed}
          theme={themeMode}
          width={240}
          collapsedWidth={screens.xs ? 0 : 68}
          style={{
            boxShadow: 'none',
            borderRight: screens.xs && collapsed ? 'none' : (isLight ? '1px solid #e4e4e7' : '1px solid #1f1f23'),
            zIndex: screens.xs ? 1050 : 10,
            position: screens.xs ? 'fixed' : 'relative',
            height: '100%',
            left: 0,
            top: 0,
            bottom: 0,
            overflow: 'hidden',
            background: c.siderBg,
          }}
          className="custom-sider"
        >
          <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
            {/* Logo Area：展开态固定宽度裁切 + 与图标轨交叉淡入，避免文字挤压 */}
            <div
              style={{
                height: screens.xs ? 48 : 56,
                position: 'relative',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                padding: '0 8px',
                borderBottom: isLight ? '1px solid #e4e4e7' : '1px solid #1f1f23',
                cursor: 'pointer',
                overflow: 'hidden',
                flexShrink: 0,
              }}
              onClick={() => (user ? navigate('/dashboard') : handleNavHome())}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  justifyContent: 'center',
                  width: 224,
                  minWidth: 224,
                  maxWidth: 224,
                  opacity: collapsed ? 0 : 1,
                  transition: collapsed
                    ? 'opacity 0.1s ease'
                    : 'opacity 0.18s ease 0.12s',
                  pointerEvents: collapsed ? 'none' : 'auto',
                }}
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
                    color: isLight ? '#1f2937' : '#fff',
                    margin: 0,
                    fontSize: siteName.length > 14 ? 12 : siteName.length > 10 ? 13 : siteName.length > 6 ? 14 : 16,
                    fontWeight: 700,
                    lineHeight: 1.2,
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    minWidth: 0,
                  }}
                  title={siteName}
                >
                  {siteName}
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
                  }}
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

            {/* 广场用户视角：左侧菜单切换不同普通用户等级视角浏览 */}
            {adminLevelSwitch?.enabled && (
              <div
                style={{
                  padding: collapsed && !screens.xs ? '8px 0 4px' : '10px 8px 8px',
                  borderBottom: isLight ? '1px solid #e4e4e7' : '1px solid #1f1f23',
                  flexShrink: 0,
                }}
              >
                {!(collapsed && !screens.xs) && (
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      padding: '0 4px',
                      marginBottom: 6,
                    }}
                  >
                    <span
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 5,
                        fontSize: 11,
                        fontWeight: 600,
                        color: activePreviewLevel
                          ? (isLight ? '#27272a' : 'rgba(255, 255, 255, 0.85)')
                          : c.text3,
                        letterSpacing: 0.3,
                      }}
                    >
                      {activePreviewLevel && (
                        <span
                          style={{
                            width: 6,
                            height: 6,
                            borderRadius: '50%',
                            background: isLight ? '#18181b' : '#fafafa',
                            flexShrink: 0,
                          }}
                        />
                      )}
                      {activePreviewLevel
                        ? tp('admin_level_switch_previewing', '用户等级预览中')
                        : tp('admin_level_switch_label', '浏览视角')}
                    </span>
                    {activePreviewLevel && (
                      <button
                        type="button"
                        className="mp-level-switch-reset"
                        onClick={() => handleSelectPreviewLevel(null)}
                      >
                        {tp('admin_level_switch_reset', '恢复默认')}
                      </button>
                    )}
                  </div>
                )}
                <Popover
                  trigger="click"
                  open={levelSwitchOpen}
                  onOpenChange={(open) => {
                    setLevelSwitchOpen(open);
                    if (!open) setLevelSwitchSearch('');
                  }}
                  placement={collapsed && !screens.xs ? 'rightTop' : 'bottomLeft'}
                  styles={{ container: { padding: 8, width: 252 } }}
                  content={
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                      <div style={{ padding: '2px 4px' }}>
                        <div style={{ fontSize: 12.5, fontWeight: 600, color: c.text1 }}>
                          {tp('admin_level_switch_title', '切换普通用户等级视角')}
                        </div>
                        <div style={{ fontSize: 11.5, color: c.text3, marginTop: 2 }}>
                          {tp('admin_level_switch_desc', '预览不同普通用户组在广场可见的模型与定价')}
                        </div>
                      </div>
                      <div
                        className={`mp-level-switch-opt ${previewLevelId === null ? 'active' : ''}`}
                        onClick={() => handleSelectPreviewLevel(null)}
                      >
                        <UserSwitchOutlined style={{ fontSize: 14, flexShrink: 0 }} />
                        <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {defaultSwitchViewLabel}
                        </span>
                        {previewLevelId === null && <CheckOutlined style={{ fontSize: 12, flexShrink: 0 }} />}
                      </div>
                      <div style={{ height: 1, background: c.cardBorder, margin: '2px 0' }} />
                      <div style={{ fontSize: 11, fontWeight: 600, color: c.text3, padding: '0 4px' }}>
                        {tp('admin_level_switch_normal_groups', '普通用户等级')}
                      </div>
                      {(adminLevelSwitch.levels?.length || 0) > 6 && (
                        <Input
                          size="small"
                          allowClear
                          prefix={<SearchOutlined style={{ color: c.text3 }} />}
                          placeholder={tp('admin_level_switch_search', '搜索用户等级...')}
                          value={levelSwitchSearch}
                          onChange={(e) => setLevelSwitchSearch(e.target.value)}
                        />
                      )}
                      <div style={{ maxHeight: 240, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 2 }}>
                        {filteredPreviewLevels.length === 0 ? (
                          <div style={{ fontSize: 12, color: c.text3, textAlign: 'center', padding: '12px 0' }}>
                            {tp('admin_level_switch_empty', '暂无匹配的普通用户等级')}
                          </div>
                        ) : (
                          filteredPreviewLevels.map((lv) => {
                            const isSelected = previewLevelId !== null && Number(previewLevelId) === Number(lv.id);
                            return (
                              <div
                                key={lv.id}
                                className={`mp-level-switch-opt ${isSelected ? 'active' : ''}`}
                                onClick={() => handleSelectPreviewLevel(Number(lv.id))}
                              >
                                <div style={{ flex: 1, minWidth: 0, display: 'flex', alignItems: 'center', gap: 6 }}>
                                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={lv.name}>
                                    {lv.name}
                                  </span>
                                  {!isAdminSwitchViewer &&
                                    adminLevelSwitch.self_level_id !== null &&
                                    Number(lv.id) === Number(adminLevelSwitch.self_level_id) && (
                                      <span style={{
                                        fontSize: 10,
                                        lineHeight: '16px',
                                        padding: '0 5px',
                                        borderRadius: 4,
                                        background: isLight ? 'rgba(22,119,255,0.1)' : 'rgba(22,119,255,0.22)',
                                        color: isLight ? '#1677ff' : '#69b1ff',
                                        flexShrink: 0,
                                      }}>
                                        {tp('admin_level_switch_tag_current', '当前')}
                                      </span>
                                    )}
                                  {lv.is_default && (
                                    <span style={{
                                      fontSize: 10,
                                      lineHeight: '16px',
                                      padding: '0 5px',
                                      borderRadius: 4,
                                      background: isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.1)',
                                      color: isLight ? '#52525b' : 'rgba(255,255,255,0.72)',
                                      flexShrink: 0,
                                    }}>
                                      {tp('admin_level_switch_tag_default', '默认')}
                                    </span>
                                  )}
                                  {isAdminSwitchViewer && lv.module_access_allowed === false && (
                                    <Tooltip title={tp('admin_level_switch_no_entry_tip', '该等级当前未开放模型广场模块访问权限，但仍可预览其模型范围')}>
                                      <span style={{
                                        fontSize: 10,
                                        lineHeight: '16px',
                                        padding: '0 5px',
                                        borderRadius: 4,
                                        border: isLight ? '1px solid rgba(0,0,0,0.14)' : '1px solid rgba(255,255,255,0.16)',
                                        color: c.text3,
                                        flexShrink: 0,
                                      }}>
                                        {tp('admin_level_switch_no_entry', '无入口')}
                                      </span>
                                    </Tooltip>
                                  )}
                                </div>
                                {isSelected && <CheckOutlined style={{ fontSize: 12, flexShrink: 0 }} />}
                              </div>
                            );
                          })
                        )}
                      </div>
                    </div>
                  }
                >
                  {collapsed && !screens.xs ? (
                    <Tooltip
                      title={
                        activePreviewLevel
                          ? `${tp('admin_level_switch_previewing', '用户等级预览中')}: ${activePreviewLevel.name}`
                          : tp('admin_level_switch_title', '切换普通用户等级视角')
                      }
                      placement="right"
                    >
                      <div
                        className={`mp-sidebar-item ${activePreviewLevel ? 'active' : ''}`}
                        style={{
                          justifyContent: 'center',
                          position: 'relative',
                        }}
                      >
                        {switchingPreviewLevel ? <Spin size="small" /> : <UserSwitchOutlined style={{ fontSize: 18 }} />}
                        {activePreviewLevel && (
                          <span
                            style={{
                              position: 'absolute',
                              top: 6,
                              right: 10,
                              width: 6,
                              height: 6,
                              borderRadius: '50%',
                              background: isLight ? '#18181b' : '#fafafa',
                            }}
                          />
                        )}
                      </div>
                    </Tooltip>
                  ) : (
                    <button
                      type="button"
                      className={`mp-level-switch-btn ${activePreviewLevel ? 'previewing' : ''}`}
                    >
                      <UserSwitchOutlined style={{ fontSize: 15, flexShrink: 0 }} />
                      <span
                        style={{
                          flex: 1,
                          minWidth: 0,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                          fontWeight: activePreviewLevel ? 600 : 500,
                        }}
                      >
                        {activePreviewLevel
                          ? activePreviewLevel.name
                          : defaultSwitchViewLabel}
                      </span>
                      {switchingPreviewLevel ? (
                        <Spin size="small" />
                      ) : (
                        <DownOutlined style={{ fontSize: 10, opacity: 0.65, flexShrink: 0 }} />
                      )}
                    </button>
                  )}
                </Popover>
              </div>
            )}

            {/* Sidebar Content (Filters) */}
            <div className="mp-sidebar-content" style={{ flex: 1, overflowY: 'auto', overflowX: 'hidden', padding: '8px 0' }}>
              {(Boolean(trendingConfig?.enabled) || showLiveQuotes) && (
                <>
                  {trendingConfig?.enabled && (
                    <Tooltip title={collapsed && !screens.xs ? tp('trending_recommendations') : ""} placement="right">
                      <div
                        className={`mp-sidebar-item ${activeView === 'trending' ? 'active' : ''}`}
                        onClick={handleNavTrending}
                      >
                        <FireOutlined style={{ fontSize: 18 }} />
                        {!(collapsed && !screens.xs) && (
                          <>
                            {tp('trending_recommendations')}
                          </>
                        )}
                      </div>
                    </Tooltip>
                  )}
                  {showLiveQuotes && (
                    <Tooltip title={collapsed && !screens.xs ? tp('live_quotes', '实时报价') : ""} placement="right">
                      <div
                        className={`mp-sidebar-item ${activeView === 'quotes' ? 'active' : ''}`}
                        onClick={handleNavLiveQuotes}
                      >
                        <LineChartOutlined style={{ fontSize: 18 }} />
                        {!(collapsed && !screens.xs) && (
                          <>
                            {tp('live_quotes', '实时报价')}
                          </>
                        )}
                      </div>
                    </Tooltip>
                  )}
                  <div className="mp-sidebar-divider" />
                </>
              )}

              <Tooltip title={collapsed && !screens.xs ? tp('all_models') : ""} placement="right">
                <div
                  className={`mp-sidebar-item ${activeView === 'models' && selectedType === null ? 'active' : ''}`}
                  onClick={handleNavAllModels}
                >
                  <AppstoreOutlined style={{ fontSize: 18 }} />
                  {!(collapsed && !screens.xs) && (
                    <>
                      {tp('all_models')}
                      <span className="mp-sidebar-count">{showModelsSkeleton ? '' : modelsMatchingProviders.length}</span>
                    </>
                  )}
                </div>
              </Tooltip>
              {showModelsSkeleton
                ? [0, 1, 2, 3].map(i => (
                  <div key={`skel-nav-${i}`} className="mp-sidebar-item" style={{ pointerEvents: 'none' }}>
                    <MpSkel width={16} height={16} radius={6} />
                    {!(collapsed && !screens.xs) && <MpSkel width={`${52 + (i % 3) * 10}%`} height={12} radius={6} />}
                  </div>
                ))
                : types.map(t => {
                const typeLabel = displayClassName(t.name, t.name_en, t.name);
                return (
                <Tooltip key={t.id} title={collapsed && !screens.xs ? typeLabel : ""} placement="right">
                  <div
                    className={`mp-sidebar-item ${activeView === 'models' && selectedType !== null && String(selectedType) === String(t.id) ? 'active' : ''}`}
                    onClick={() => handleNavType(t)}
                  >
                    <span style={{ fontSize: 18, display: 'flex', alignItems: 'center' }}>{getTypeIcon(t.name)}</span>
                    {!(collapsed && !screens.xs) && (
                      <>
                        {typeLabel}
                        <span className="mp-sidebar-count">{typeCounts[t.id] || 0}</span>
                      </>
                    )}
                  </div>
                </Tooltip>
                );
              })}
            </div>
          </div>
        </Sider>

        <Layout style={{
          marginLeft: (screens.xs || collapsed) ? 0 : 0,
          background: c.bg,
          position: 'relative',
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column',
        }}>
          <Header
            className="mp-top-nav-glass"
            style={{
              position: 'absolute',
              top: 0,
              left: 0,
              right: 0,
              zIndex: 100,
              padding: '0 12px',
              background: isLight ? 'rgba(255, 255, 255, 0.92)' : 'rgba(0, 0, 0, 0.48)',
              backdropFilter: isLight ? 'blur(16px)' : 'blur(18px) saturate(180%)',
              WebkitBackdropFilter: isLight ? 'blur(16px)' : 'blur(18px) saturate(180%)',
              height: screens.xs ? 48 : 56,
              lineHeight: (screens.xs ? 48 : 56) + 'px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              paddingRight: screens.xs ? 8 : 24,
              borderBottom: isLight
                ? '1px solid rgba(0, 0, 0, 0.08)'
                : '1px solid rgba(255, 255, 255, 0.08)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', minWidth: 0, flexShrink: 1, overflow: 'hidden' }}>
              <Button
                type="text"
                icon={<SidebarIcon size={16} />}
                onClick={() => handleCollapsedChange(!collapsed)}
                style={{
                  width: 32,
                  height: 32,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: themeMode === 'light' ? '#71717a' : '#a1a1aa',
                  borderRadius: 6,
                  flexShrink: 0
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
                  onClick={() => (user ? navigate('/dashboard') : handleNavHome())}
                >
                  {siteLogo ? (
                    <img src={siteLogo} alt="logo" style={{ width: 18, height: 18, objectFit: 'contain', flexShrink: 0 }} />
                  ) : (
                    <div className="flex items-center justify-center w-4.5 h-4.5 rounded bg-primary text-primary-foreground flex-shrink-0">
                      <Terminal className="w-3 h-3" />
                    </div>
                  )}
                  <span
                    style={{
                      color: c.text1,
                      fontSize: siteName.length > 14 ? 11 : siteName.length > 10 ? 12 : 13,
                      fontWeight: 600,
                      whiteSpace: 'nowrap',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      lineHeight: 1.2
                    }}
                    title={siteName}
                  >
                    {siteName}
                  </span>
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
                  height: 40px;
                }
                .header-badge.ant-badge .ant-badge-count {
                  z-index: 2;
                  top: 8px !important;
                  inset-inline-end: 8px !important;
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
                      state: offerReturnState(`${window.location.pathname}${window.location.search}${window.location.hash}`),
                    })}
                  >
                    {!screens.xs && (
                      <span>{_t('menu.coupon_records', '卡券订阅')}</span>
                    )}
                  </Button>
                )}
                {headerNavReady && (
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
                        handleNavHome();
                      }
                    }}
                  >
                    {!screens.xs && (
                      <span>{_t('menu.model_marketplace', '模型广场')}</span>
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
                      <span>{_t('menu.relay_api', 'API教程')}</span>
                    )}
                  </Button>
                )}
              </div>

              {enableThemeToggle && (
                <Tooltip
                  title={themeMode === 'light' ? _t('header.switch_dark_mode', '切换暗色模式') : _t('header.switch_light_mode', '切换亮色模式')}
                  placement="bottom"
                  color={themeMode === 'light' ? '#fff' : '#2b2b2b'}
                  styles={{ container: { color: themeMode === 'light' ? '#1f2937' : '#fff' } }}
                >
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

              <Popover
                content={announcementContent}
                trigger="click"
                placement="bottomRight"
                overlayClassName="custom-premium-popover"
                open={announcementsDrawerVisible}
                onOpenChange={setAnnouncementsDrawerVisible}
                styles={{ container: { padding: 0, background: 'transparent', boxShadow: 'none' } }}
                motion={{ motionName: '' }}
                arrow={false}
              >
                <Tooltip
                  title={_t('header.notifications', '通知')}
                  placement="bottom"
                  color={themeMode === 'light' ? '#fff' : '#2b2b2b'}
                  styles={{ container: { color: themeMode === 'light' ? '#1f2937' : '#fff' } }}
                >
                  <Badge count={unreadCount} overflowCount={99} offset={[-4, 4]} className="header-badge">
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
                      onClick={() => {
                        setUnreadCount(0);
                      }}
                    />
                  </Badge>
                </Tooltip>
              </Popover>

              <div className="header-avatar-wrap" style={{ display: 'flex', alignItems: 'center' }}>
                <UserAvatarMenu isUserEnd={true} agreement={agreement} />
              </div>
            </div>
          </Header>

          {switchingPreviewLevel && (
            <div
              style={{
                position: 'absolute',
                top: screens.xs ? 48 : 56,
                left: 0,
                right: 0,
                height: 2,
                zIndex: 101,
                overflow: 'hidden',
                background: isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.08)',
                pointerEvents: 'none',
              }}
            >
              <div
                style={{
                  width: '36%',
                  height: '100%',
                  background: isLight ? '#18181b' : '#fafafa',
                  animation: 'mp-switch-progress 0.9s ease-in-out infinite',
                }}
              />
            </div>
          )}

          <Content ref={modelsScrollRef} style={{
            margin: 0,
            padding: !showModelsSkeleton && activeView === 'trending' && !selectedModel ? 0 : (screens.xs ? '12px 16px' : '20px 32px'),
            paddingTop: !showModelsSkeleton && activeView === 'trending' && !selectedModel
              ? (screens.xs ? 48 : 56)
              : (screens.xs ? 48 + 12 : 56 + 20),
            minHeight: 280,
            background: c.bg,
            borderRadius: 0,
            overflowY: 'auto',
            position: 'relative',
            zIndex: 1,
            flex: 1,
            height: '100%',
          }}>
            <div
              key={previewRenderKey}
              className={previewRenderKey > 0 ? 'mp-view-switch-enter' : undefined}
              style={{
                opacity: switchingPreviewLevel ? 0.42 : 1,
                pointerEvents: switchingPreviewLevel ? 'none' : 'auto',
                transition: 'opacity 0.18s ease',
              }}
            >
            {showModelsSkeleton ? (
              <div className="mp-models-page" style={{ flex: 1, minWidth: 0 }}>
                <div className="mp-toolbar" style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 20, flexWrap: 'wrap' }}>
                  <MpSkel width={screens.xs ? '100%' : 420} height={40} radius={8} />
                  <MpSkel width={36} height={36} radius={8} />
                  <MpSkel width={36} height={36} radius={8} />
                </div>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 24 }}>
                  {[88, 72, 96, 64, 80, 70].map((w, i) => (
                    <MpSkel key={i} width={w} height={30} radius={5} />
                  ))}
                </div>
                <MarketplaceModelsSkeleton isGrid={viewMode === 'grid'} isXs={!!screens.xs} />
              </div>
            ) : selectedModel ? (
              <div style={{ animation: 'fadeIn 0.3s ease-in-out' }}>
                <style>{`
                  @keyframes fadeIn { from { opacity: 0; transform: translateY(10px); } to { opacity: 1; transform: translateY(0); } }
                  .mp-detail-desc-table.ant-descriptions {
                    border: none !important;
                  }
                  .mp-detail-desc-table table {
                    table-layout: fixed !important;
                    width: 100% !important;
                    border-collapse: separate !important;
                    border-spacing: 0 !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-view {
                    border: 1px solid ${c.cardBorder} !important;
                    border-radius: 6px !important;
                    overflow: hidden !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-row {
                    border-bottom: 1px solid ${c.cardBorder} !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-item-label,
                  .mp-detail-desc-table .ant-descriptions-item-content {
                    border-right: 1px solid ${c.cardBorder} !important;
                    border-bottom: 1px solid ${c.cardBorder} !important;
                    border-top: none !important;
                    border-left: none !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-row:last-child > .ant-descriptions-item-label,
                  .mp-detail-desc-table .ant-descriptions-row:last-child > .ant-descriptions-item-content {
                    border-bottom: none !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-row > td:last-child,
                  .mp-detail-desc-table .ant-descriptions-row > th:last-child {
                    border-right: none !important;
                  }
                  /* 确保4个角部单元格的弧度与外边框内径完美贴合，彻底消除月牙缝隙 */
                  .mp-detail-desc-table .ant-descriptions-row:first-child > .ant-descriptions-item-label:first-child {
                    border-top-left-radius: 5px !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-row:first-child > .ant-descriptions-item-content:last-child {
                    border-top-right-radius: 5px !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-row:last-child > .ant-descriptions-item-label:first-child {
                    border-bottom-left-radius: 5px !important;
                  }
                  .mp-detail-desc-table .ant-descriptions-row:last-child > .ant-descriptions-item-content:last-child {
                    border-bottom-right-radius: 5px !important;
                  }
                  .mp-back-btn.ant-btn {
                    color: ${c.text2};
                    background: transparent;
                    border: 1px solid ${c.cardBorder};
                    border-radius: 6px;
                    transition: background-color 0.18s ease, border-color 0.18s ease, color 0.18s ease, transform 0.12s ease;
                  }
                  .mp-back-btn.ant-btn .anticon {
                    transition: transform 0.18s ease;
                  }
                  .mp-back-btn.ant-btn:hover {
                    color: ${c.text1} !important;
                    background: ${isLight ? 'rgba(0, 0, 0, 0.045)' : 'rgba(255, 255, 255, 0.08)'} !important;
                    border-color: ${isLight ? '#a1a1aa' : 'rgba(255, 255, 255, 0.24)'} !important;
                  }
                  .mp-back-btn.ant-btn:hover .anticon {
                    transform: translateX(-2px);
                  }
                  .mp-back-btn.ant-btn:active {
                    background: ${isLight ? 'rgba(0, 0, 0, 0.08)' : 'rgba(255, 255, 255, 0.14)'} !important;
                    transform: scale(0.97);
                  }
                `}</style>
                <div style={{ marginBottom: 14, display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
                  <Button
                    type="text"
                    className="mp-back-btn"
                    icon={<ArrowLeftOutlined />}
                    onClick={() => setSelectedModel(null)}
                    style={{ fontSize: 13, display: 'inline-flex', alignItems: 'center', padding: '4px 12px', height: 32 }}
                  >
                    {tp('back_list')}
                  </Button>
                  <Breadcrumb
                    items={[
                      {
                        title: (
                          <a
                            href={marketplaceBasePath}
                            onClick={(e) => {
                              if (!e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey && e.button === 0) {
                                e.preventDefault();
                                setSelectedModel(null);
                              }
                            }}
                            style={{ color: c.text3, textDecoration: 'none' }}
                          >
                            {tp('page_title')}
                          </a>
                        ),
                      },
                      ...(selectedModel.type_name
                        ? [
                            {
                              title: (
                                <a
                                  href={`${marketplaceBasePath}?tab=models&type=${encodeURIComponent(String(selectedModel.type_id || ''))}`}
                                  onClick={(e) => {
                                    if (!e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey && e.button === 0) {
                                      e.preventDefault();
                                      patchMarketplaceParams({
                                        tab: 'models',
                                        type: selectedModel.type_id ?? null,
                                        closeModel: true,
                                      });
                                    }
                                  }}
                                  style={{ color: c.text3, textDecoration: 'none' }}
                                >
                                  {displayClassName(selectedModel.type_name, selectedModel.type_name_en, selectedModel.type_name)}
                                </a>
                              ),
                            },
                          ]
                        : []),
                      { title: <span style={{ color: c.text1 }}>{selectedModel.original_id || selectedModel.name}</span> },
                    ]}
                  />
                </div>

                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 16, alignItems: 'flex-start' }}>
                  {/* 左侧详情 */}
                  <div style={{ flex: '1 1 500px', background: c.cardBg, border: `1px solid ${c.cardBorder}`, borderRadius: 8, padding: screens.xs ? '14px' : '20px', boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.02)' : '0 4px 24px rgba(0,0,0,0.3)' }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 14, marginBottom: 16 }}>
                      <div style={{
                        width: 46,
                        height: 46,
                        borderRadius: 10,
                        background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.04)',
                        border: `1px solid ${c.cardBorder}`,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        flexShrink: 0,
                      }}>
                        {(() => {
                          const resolvedModelLogo = selectedModel.logo || selectedModel.variants?.find(v => v.logo)?.logo;
                          const iconSrc = lobeIconSrc(
                            resolvedModelLogo,
                            selectedModel.provider_logo,
                            isLight,
                            selectedModel.original_id || selectedModel.name
                          );
                          return (
                            <img
                              src={iconSrc}
                              alt=""
                              style={{
                                width: 28,
                                height: 28,
                                objectFit: 'contain',
                                filter: getLogoFilter(
                                  resolvedModelLogo || selectedModel.provider_logo || selectedModel.name,
                                  isLight,
                                  iconSrc
                                ),
                              }}
                              onError={handleLobeIconError}
                            />
                          );
                        })()}
                      </div>
                      <div style={{ flex: 1, minWidth: 0 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                          <h1 style={{ margin: 0, fontSize: screens.xs ? 18 : 22, fontWeight: 700, color: c.text1, letterSpacing: '-0.3px', lineHeight: 1.3 }}>{selectedModel.original_id || selectedModel.name}</h1>
                          {isModelUnavailable(selectedModel) && (
                              <span style={{
                                fontSize: 12, fontWeight: 500, lineHeight: '20px',
                                padding: '1px 8px', borderRadius: MP_TAG_RADIUS,
                                ...monochromeBadgeStyle,
                                color: c.text3,
                              }}>
                                {tp('unavailable', 'Unavailable')}
                              </span>
                          )}
                          {(selectedModel.variant_count || 0) > 1 && (
                            <span style={{
                              fontSize: 12, fontWeight: 500, lineHeight: '20px',
                              padding: '1px 8px', borderRadius: MP_TAG_RADIUS,
                              background: isLight ? 'rgba(0,0,0,0.05)' : 'rgba(255,255,255,0.08)',
                              color: isLight ? '#1f2937' : 'rgba(255,255,255,0.85)',
                              border: `1px solid ${c.cardBorder}`
                            }}>
                              {tp('pricing_count', { count: selectedModel.variant_count })}
                            </span>
                          )}
                        </div>
                        {/* 服务商微徽章 */}
                        <div style={{ marginTop: 6, display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                          {(() => {
                            const variants = selectedModel.variants || [selectedModel];
                            const uniqueProviders = Array.from(new Set(variants.map(v => v.provider_name).filter(Boolean)));
                            return uniqueProviders.map((pn) => {
                              const v = variants.find(vv => vv.provider_name === pn);
                              return (
                                <span key={pn} style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  padding: '2px 8px',
                                  borderRadius: MP_TAG_RADIUS,
                                  background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.04)',
                                  border: `1px solid ${c.cardBorder}`,
                                  fontSize: 12,
                                  color: c.text2,
                                }}>
                                  {displayClassName(pn, v?.provider_name_en, pn)}
                                </span>
                              );
                            });
                          })()}
                        </div>
                      </div>
                    </div>

                    <div style={{ marginTop: 14, marginBottom: 14 }}>
                      <div style={{ fontSize: 13, fontWeight: 600, color: c.text1, marginBottom: 6, display: 'flex', alignItems: 'center', gap: 6 }}>
                        <InfoCircleOutlined style={{ color: c.text3 }} /> {tp('model_desc', '模型简介')}
                      </div>
                      <div style={{ fontSize: 13, color: c.text2, lineHeight: 1.6, whiteSpace: 'pre-wrap' }}>
                        {(() => {
                          const modelDesc = localizedModelDescription(selectedModel)
                            || (selectedModel.variants || []).map(localizedModelDescription).find(Boolean);
                          return modelDesc || tp('no_desc');
                        })()}
                      </div>
                      <div style={{
                        marginTop: 10,
                        padding: '8px 12px',
                        borderRadius: 6,
                        background: isLight ? 'rgba(0,0,0,0.015)' : 'rgba(255,255,255,0.02)',
                        border: `1px dashed ${c.cardBorder}`,
                        display: 'flex',
                        alignItems: 'center',
                        gap: 8,
                      }}>
                        <GlobalOutlined style={{ color: c.text3, fontSize: 13, flexShrink: 0 }} />
                        <div style={{ fontSize: 12.5, color: c.text3, lineHeight: 1.5, flex: 1 }}>
                          {tp('model_online_desc1', '该模型目前已在全平台上线。您可以直接在 API 调用或')}{_t('menu.dashboard')}{tp('model_online_desc2', '中使用。如果您有大规模调用需求，请联系客服获取专属优惠。')}
                        </div>
                      </div>
                    </div>

                    <Descriptions
                      className="mp-detail-desc-table"
                      column={{ xs: 1, sm: 1, md: 1, xl: 2 }}
                      bordered
                      size="small"
                      styles={{
                        label: {
                          background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)',
                          color: c.text3,
                          width: screens.xs ? 85 : 92,
                          minWidth: screens.xs ? 85 : 92,
                          maxWidth: screens.xs ? 85 : 92,
                          fontSize: 12,
                          padding: '7px 12px',
                          fontWeight: 500,
                        },
                        content: {
                          background: 'transparent',
                          color: c.text1,
                          fontSize: 12.5,
                          padding: '7px 12px',
                        }
                      }}
                      style={{ marginBottom: 4 }}
                    >
                      <Descriptions.Item label={tp('model_type', '模型类型')}>
                        {(() => {
                          const baseVariants = selectedModel.variants && selectedModel.variants.length > 0 ? selectedModel.variants : [selectedModel];
                          const groupKey = (selectedModel.original_id || selectedModel.model_id || '').trim().toLowerCase();
                          const sameGroupModels = groupKey
                            ? models.filter((m) => (m.original_id || m.model_id || '').trim().toLowerCase() === groupKey)
                            : [];
                          const variants = sameGroupModels.length > baseVariants.length ? [...baseVariants, ...sameGroupModels] : baseVariants;
                          const modelTypes: string[] = [];
                          const seenTypes = new Set<string>();
                          variants.forEach((v) => {
                            const typeName = displayClassName(v.type_name, v.type_name_en, v.type_name)?.trim();
                            if (typeName && !seenTypes.has(typeName)) {
                              seenTypes.add(typeName);
                              modelTypes.push(typeName);
                            }
                          });
                          if (modelTypes.length === 0) return '-';
                          return (
                            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
                              {modelTypes.map((typeName) => (
                                <Tag
                                  key={typeName}
                                  bordered={false}
                                  style={{ margin: 0, borderRadius: MP_TAG_RADIUS, padding: '2px 8px', background: isLight ? 'rgba(0,0,0,0.05)' : 'rgba(255,255,255,0.08)', color: c.text1, fontWeight: 600, border: `1px solid ${c.cardBorder}` }}
                                >
                                  {typeName}
                                </Tag>
                              ))}
                            </div>
                          );
                        })()}
                      </Descriptions.Item>
                      <Descriptions.Item label={tp('capability_attributes', '模型功能')}>
                        {(() => {
                          const baseVariants = selectedModel.variants && selectedModel.variants.length > 0 ? selectedModel.variants : [selectedModel];
                          const groupKey = (selectedModel.original_id || selectedModel.model_id || '').trim().toLowerCase();
                          const sameGroupModels = groupKey
                            ? models.filter((m) => (m.original_id || m.model_id || '').trim().toLowerCase() === groupKey)
                            : [];
                          const variants = sameGroupModels.length > baseVariants.length ? [...baseVariants, ...sameGroupModels] : baseVariants;
                          const featureAttributes: string[] = [];
                          const seenAttrs = new Set<string>();
                          variants.forEach((v) => {
                            const raw = v.feature_attributes;
                            if (!raw) return;
                            let arr: any[] = [];
                            if (Array.isArray(raw)) {
                              arr = raw;
                            } else if (typeof raw === 'string' && raw.trim()) {
                              try {
                                const parsed = JSON.parse(raw);
                                if (Array.isArray(parsed)) arr = parsed;
                              } catch {
                                arr = raw.split(',').map((s) => s.trim()).filter(Boolean);
                              }
                            }
                            arr.forEach((item) => {
                              if (typeof item === 'string') {
                                const trimmed = item.trim();
                                if (trimmed && !seenAttrs.has(trimmed)) {
                                  seenAttrs.add(trimmed);
                                  featureAttributes.push(trimmed);
                                }
                              }
                            });
                          });

                          if (featureAttributes.length === 0) {
                            return '-';
                          }

                          return (
                            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
                              {featureAttributes.map((attr) => (
                                <Tag
                                  key={attr}
                                  bordered={false}
                                  style={{
                                    margin: 0,
                                    borderRadius: MP_TAG_RADIUS,
                                    padding: '2px 8px',
                                    background: isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.03)',
                                    color: c.text2,
                                    border: `1px solid ${c.cardBorder}`,
                                    fontSize: 12,
                                  }}
                                >
                                  {displayClassName(attr, undefined, attr)}
                                </Tag>
                              ))}
                            </div>
                          );
                        })()}
                      </Descriptions.Item>
                      <Descriptions.Item label={tp('pricing_plan', '定价方案')}>
                        <Tag bordered={false} style={{ margin: 0, borderRadius: MP_TAG_RADIUS, padding: '2px 8px', background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)', color: c.text2, border: `1px solid ${c.cardBorder}` }}>
                          {tp('pricing_count', { count: selectedModel.variant_count || 1 })}
                        </Tag>
                      </Descriptions.Item>
                      <Descriptions.Item label={tp('updated_at', '更新时间')}>
                        <span style={{ whiteSpace: 'nowrap' }}>
                          {selectedModel.created_at ? formatApiDateTime(selectedModel.created_at, 'YYYY-MM-DD') : '-'}
                        </span>
                      </Descriptions.Item>
                    </Descriptions>
                  </div>
                </div>

                {/* 各定价方案 (高级专业圆角表格风格) */}
                <div style={{ marginTop: 16 }}>
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 10, flexWrap: 'wrap', gap: 8 }}>
                    {showPriceHistoryTab ? (
                      <div
                        ref={pricingTabContainerRef}
                        style={{
                          position: 'relative',
                          display: 'inline-flex',
                          alignItems: 'center',
                          padding: 3,
                          borderRadius: 8,
                          background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)',
                          border: `1px solid ${c.cardBorder}`,
                          gap: 2,
                          userSelect: 'none',
                        }}
                      >
                        <span
                          aria-hidden="true"
                          style={{
                            position: 'absolute',
                            top: 3,
                            bottom: 3,
                            left: 0,
                            width: pricingTabIndicator.width,
                            borderRadius: 6,
                            background: isLight ? '#ffffff' : '#27272a',
                            boxShadow: isLight ? '0 1px 3px rgba(0,0,0,0.08)' : '0 1px 3px rgba(0,0,0,0.4)',
                            transform: `translateX(${pricingTabIndicator.x}px)`,
                            transition: pricingTabIndicator.animate
                              ? 'transform 0.28s cubic-bezier(0.22, 1, 0.36, 1), width 0.28s cubic-bezier(0.22, 1, 0.36, 1)'
                              : 'none',
                            pointerEvents: 'none',
                            zIndex: 0,
                          }}
                        />
                        <button
                          ref={pricingTabBtnRef}
                          type="button"
                          onClick={() => setPricingDetailTab('pricing')}
                          style={{
                            position: 'relative',
                            zIndex: 1,
                            display: 'inline-flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            border: 'none',
                            outline: 'none',
                            padding: '5px 14px',
                            borderRadius: 6,
                            fontSize: 13.5,
                            fontWeight: pricingDetailTab === 'pricing' ? 600 : 500,
                            color: pricingDetailTab === 'pricing' ? c.text1 : c.text3,
                            background: 'transparent',
                            whiteSpace: 'nowrap',
                            cursor: 'pointer',
                            transition: 'color 0.2s ease',
                          }}
                        >
                          {tp('pricing', '定价信息')}
                        </button>
                        <button
                          ref={historyTabBtnRef}
                          type="button"
                          onClick={() => setPricingDetailTab('history')}
                          style={{
                            position: 'relative',
                            zIndex: 1,
                            display: 'inline-flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            gap: 6,
                            border: 'none',
                            outline: 'none',
                            padding: '5px 14px',
                            borderRadius: 6,
                            fontSize: 13.5,
                            fontWeight: pricingDetailTab === 'history' ? 600 : 500,
                            color: pricingDetailTab === 'history' ? c.text1 : c.text3,
                            background: 'transparent',
                            whiteSpace: 'nowrap',
                            cursor: 'pointer',
                            transition: 'color 0.2s ease',
                          }}
                        >
                          <span>{tp('price_history', '价格历史')}</span>
                          {(() => {
                            const latestChange = priceHistoryItems[0];
                            if (!latestChange) return null;
                            const label =
                              latestChange.change_type === 'down'
                                ? `↓ ${tp('price_change_down', '价格下调')}`
                                : latestChange.change_type === 'up'
                                  ? `↑ ${tp('price_change_up', '价格上调')}`
                                  : `⇄ ${tp('price_change_adjusted', '计费调整')}`;
                            return (
                              <span
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  padding: '1px 6px',
                                  borderRadius: 999,
                                  fontSize: 11,
                                  fontWeight: 500,
                                  lineHeight: '15px',
                                  color: c.text2,
                                  background: isLight ? 'rgba(0,0,0,0.05)' : 'rgba(255,255,255,0.08)',
                                  border: `1px solid ${c.cardBorder}`,
                                }}
                              >
                                {label}
                              </span>
                            );
                          })()}
                        </button>
                      </div>
                    ) : (
                      <h3 style={{ fontSize: 16, fontWeight: 600, color: c.text1, margin: 0, display: 'flex', alignItems: 'center', gap: 8, letterSpacing: '-0.3px' }}>
                        {tp('pricing', 'Pricing')}
                      </h3>
                    )}
                    {auxiliaryCurrencies.length > 0 && (
                      <Dropdown menu={{
                        items: [
                          { key: '', label: `${tp('default_currency', '默认货币')} (${currencySymbol})` },
                          ...auxiliaryCurrencies.map(curr => ({ key: curr.code, label: `${curr.code} (${curr.symbol})` }))
                        ],
                        style: { maxHeight: 176, overflowY: 'auto' },
                        onClick: ({ key }) => setSelectedCurrencyCode(key)
                      }}>
                        <Button size="small">
                          {(() => {
                            if (!selectedCurrencyCode) return `${tp('default_currency', '默认货币')} (${currencySymbol})`;
                            const curr = auxiliaryCurrencies.find(c => c.code === selectedCurrencyCode);
                            return curr ? `${curr.code} (${curr.symbol})` : tp('switch_currency', '切换货币显示');
                          })()}
                        </Button>
                      </Dropdown>
                    )}
                  </div>
                  {pricingDetailTab === 'history' && showPriceHistoryTab ? (
                    loadingPriceHistory ? (
                      <div style={{
                        border: `1px solid ${c.cardBorder}`,
                        borderRadius: 8,
                        padding: screens.xs ? 14 : 20,
                        background: c.cardBg,
                        boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.02)' : '0 4px 24px rgba(0,0,0,0.3)',
                      }}>
                        <div style={{ padding: '24px 0' }}>
                          <Skeleton active paragraph={{ rows: 3 }} />
                        </div>
                      </div>
                    ) : priceHistoryItems.length === 0 ? (
                      <div style={{
                        border: `1px solid ${c.cardBorder}`,
                        borderRadius: 8,
                        padding: screens.xs ? 14 : 20,
                        background: c.cardBg,
                        boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.02)' : '0 4px 24px rgba(0,0,0,0.3)',
                      }}>
                        <div style={{ padding: '24px 0', textAlign: 'center' }}>
                          <Empty
                            image={Empty.PRESENTED_IMAGE_SIMPLE}
                            description={
                              <span style={{ color: c.text3, fontSize: 13 }}>
                                {tp('price_history_no_changes', '暂无价格变动记录')}
                              </span>
                            }
                          />
                        </div>
                      </div>
                    ) : (() => {
                      const extractItemDiscount = (item: any, field: 'previous' | 'current'): number => {
                        const directVal = field === 'previous' ? item?.previous_discount : item?.current_discount;
                        if (directVal !== undefined && directVal !== null && Number.isFinite(Number(directVal))) {
                          return Math.max(0, Number(directVal));
                        }
                        const snap = field === 'previous' ? item?.previous_snapshot : item?.current_snapshot;
                        if (!snap || typeof snap !== 'object') return 1;
                        if (snap.discount !== undefined && snap.discount !== null && Number.isFinite(Number(snap.discount))) {
                          return Math.max(0, Number(snap.discount));
                        }
                        if (Number(snap.global_discount_enabled) === 1 && snap.global_discount !== undefined && snap.global_discount !== null) {
                          const g = Number(snap.global_discount);
                          if (Number.isFinite(g) && g >= 0) return g;
                        }
                        return 1;
                      };

                      const formatDiscountValueText = (mult: number): string => {
                        if (mult <= 0) return tp('free', '免费');
                        if (Math.abs(mult - 1) <= 1e-6) return tp('discount_full_price', '原价 (10折)');
                        return formatMarketplaceDiscountBadgeText(mult);
                      };

                      const formatDiscountAxisTick = (mult: number): string => {
                        if (mult <= 0) return tp('free', '免费');
                        if (Math.abs(mult - 1) <= 1e-6) return tp('discount_axis_full', '10折');
                        return formatMarketplaceDiscountBadgeText(mult);
                      };

                      const variantsList =
                        selectedModel.variants && selectedModel.variants.length > 0
                          ? selectedModel.variants
                          : [selectedModel];

                      const getGroupKey = (item: any): string => {
                        if (item?.model_id !== undefined && item?.model_id !== null && Number(item.model_id) > 0) {
                          return `id:${Number(item.model_id)}`;
                        }
                        if (item?.mid) return `mid:${item.mid}`;
                        return `key:${item?.model_key || 'default'}`;
                      };

                      const groupedMap = new Map<string, any[]>();
                      for (const item of priceHistoryItems) {
                        const gk = getGroupKey(item);
                        const arr = groupedMap.get(gk);
                        if (arr) {
                          arr.push(item);
                        } else {
                          groupedMap.set(gk, [item]);
                        }
                      }

                      const orderedGroups: Array<{
                        groupKey: string;
                        variant?: MarketplaceModel;
                        items: any[];
                      }> = [];
                      const visitedKeys = new Set<string>();

                      for (const v of variantsList) {
                        const candidateKeys = [
                          v.id !== undefined && v.id !== null ? `id:${Number(v.id)}` : '',
                          v.mid ? `mid:${v.mid}` : '',
                        ].filter(Boolean);
                        for (const ck of candidateKeys) {
                          if (!visitedKeys.has(ck) && groupedMap.has(ck)) {
                            visitedKeys.add(ck);
                            orderedGroups.push({
                              groupKey: ck,
                              variant: v,
                              items: groupedMap.get(ck)!,
                            });
                            break;
                          }
                        }
                      }

                      if (orderedGroups.length === 0) {
                        return (
                          <div style={{
                            border: `1px solid ${c.cardBorder}`,
                            borderRadius: 8,
                            padding: screens.xs ? 14 : 20,
                            background: c.cardBg,
                            boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.02)' : '0 4px 24px rgba(0,0,0,0.3)',
                          }}>
                            <div style={{ padding: '24px 0', textAlign: 'center' }}>
                              <Empty
                                image={Empty.PRESENTED_IMAGE_SIMPLE}
                                description={
                                  <span style={{ color: c.text3, fontSize: 13 }}>
                                    {tp('price_history_no_changes', '暂无价格变动记录')}
                                  </span>
                                }
                              />
                            </div>
                          </div>
                        );
                      }

                      return (
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
                          {orderedGroups.map(({ groupKey, variant, items: groupItems }) => {
                            const chronological = [...groupItems].reverse();
                            const firstItem = chronological[0];
                            const initialMult = extractItemDiscount(firstItem, 'previous');
                            const latestItem = chronological[chronological.length - 1];
                            const latestMult = extractItemDiscount(latestItem, 'current');
                            const latestPrevMult = extractItemDiscount(latestItem, 'previous');
                            const modelKeyStr =
                              variant?.model_id ||
                              latestItem?.model_key ||
                              selectedModel.original_id ||
                              selectedModel.model_id ||
                              '';
                            const billingObj = variant
                              ? (variant.billing_invalid ? null : (variant.billing || getFallbackBilling(variant)))
                              : null;

                            const historyPoints = [
                              {
                                timeLabel: tp('price_before', '变更前'),
                                fullTime: `${tp('price_before', '变更前')} · ${tp('price_baseline', '收录基准定价')}`,
                                multiplier: initialMult,
                                zhe: Number((initialMult * 10).toFixed(2)),
                                prevMultiplier: null as number | null,
                                changeType: 'initial',
                                modelKey: modelKeyStr,
                              },
                              ...chronological.map((it) => {
                                const currM = extractItemDiscount(it, 'current');
                                const prevM = extractItemDiscount(it, 'previous');
                                const ct =
                                  currM < prevM - 1e-6
                                    ? 'down'
                                    : currM > prevM + 1e-6
                                      ? 'up'
                                      : it.change_type || 'changed';
                                const rawShort = it.created_at
                                  ? formatApiDateTime(it.created_at, 'MM-DD HH:mm').replace(/\s*\([^)]*\)\s*$/, '')
                                  : '-';
                                return {
                                  timeLabel: rawShort,
                                  fullTime: it.created_at ? formatApiDateTime(it.created_at, 'YYYY-MM-DD HH:mm') : '-',
                                  multiplier: currM,
                                  zhe: Number((currM * 10).toFixed(2)),
                                  prevMultiplier: prevM as number | null,
                                  changeType: ct,
                                  modelKey: modelKeyStr,
                                };
                              }),
                            ];

                            const historyCount = historyPoints.length;
                            const latestAnchorX = 67;
                            const chartPoints = [
                              ...historyPoints.map((pt, idx) => {
                                const xPos =
                                  historyCount <= 1
                                    ? latestAnchorX
                                    : Number(((idx / (historyCount - 1)) * latestAnchorX).toFixed(2));
                                const isLatest = idx === historyCount - 1;
                                return {
                                  ...pt,
                                  x: xPos,
                                  historyZhe: pt.zhe,
                                  futureZhe: isLatest ? pt.zhe : (null as number | null),
                                  isFuture: false,
                                };
                              }),
                              {
                                x: 100,
                                timeLabel: '',
                                fullTime: tp('discount_future_tooltip', '延续当前生效折扣'),
                                multiplier: latestMult,
                                zhe: Number((latestMult * 10).toFixed(2)),
                                historyZhe: null as number | null,
                                futureZhe: Number((latestMult * 10).toFixed(2)),
                                prevMultiplier: null as number | null,
                                changeType: 'future',
                                modelKey: modelKeyStr,
                                isFuture: true,
                              },
                            ];

                            const xLabelMap = new Map<number, string>();
                            for (const pt of chartPoints) {
                              xLabelMap.set(pt.x, pt.timeLabel);
                            }
                            const xTicks = (() => {
                              if (historyCount <= 4) {
                                return chartPoints.filter((pt) => !pt.isFuture).map((pt) => pt.x);
                              }
                              const midIdx = Math.floor((historyCount - 1) / 2);
                              return Array.from(
                                new Set([
                                  chartPoints[0].x,
                                  chartPoints[midIdx].x,
                                  latestAnchorX,
                                ]),
                              );
                            })();

                            const latestZhe = Number((latestMult * 10).toFixed(2));
                            const zheVals = historyPoints.map((p) => p.zhe);
                            const minZhe = Math.min(...zheVals);
                            const maxZhe = Math.max(...zheVals);
                            const maxDeviation = Math.max(
                              Math.abs(latestZhe - minZhe),
                              Math.abs(maxZhe - latestZhe),
                              1,
                            );
                            const halfSpan = Math.max(2, Math.ceil(maxDeviation + 1));
                            const yMin = latestZhe - halfSpan;
                            const yMax = latestZhe + halfSpan;
                            const maxAllowedTick = maxZhe <= 10 ? 10 : yMax;
                            const candidateTicks = [
                              Math.max(0, Math.round(latestZhe - halfSpan)),
                              Math.max(0, Math.round(latestZhe - halfSpan / 2)),
                              latestZhe,
                              Math.min(maxAllowedTick, Math.round(latestZhe + halfSpan / 2)),
                              Math.min(maxAllowedTick, Math.round(latestZhe + halfSpan)),
                            ];
                            const yTicks = Array.from(
                              new Set(
                                candidateTicks
                                  .filter((t) => t >= 0 && t <= maxAllowedTick)
                                  .map((t) => Number(t.toFixed(2))),
                              ),
                            ).sort((a, b) => a - b);

                            const stepLineColor = isLight ? '#18181b' : '#e4e4e7';

                            return (
                              <div
                                key={groupKey}
                                style={{
                                  border: `1px solid ${c.cardBorder}`,
                                  borderRadius: 8,
                                  padding: screens.xs ? 14 : 20,
                                  background: c.cardBg,
                                  boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.02)' : '0 4px 24px rgba(0,0,0,0.3)',
                                  display: 'flex',
                                  flexDirection: 'column',
                                  gap: 14,
                                }}
                              >
                                {/* Shadcn UI Card Header */}
                                <div style={{
                                  display: 'flex',
                                  alignItems: 'center',
                                  justifyContent: 'space-between',
                                  flexWrap: 'wrap',
                                  gap: 10,
                                  paddingBottom: 12,
                                  borderBottom: `1px solid ${c.cardBorder}`,
                                }}>
                                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                                    <span style={{ fontSize: 14, fontWeight: 600, color: c.text1, letterSpacing: '-0.2px' }}>
                                      {tp('discount_step_chart_title', '折扣变化趋势')}
                                    </span>
                                    {modelKeyStr && (
                                      <span style={{
                                        fontSize: 12.5,
                                        color: c.text1,
                                        fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                                        background: isLight ? 'rgba(0,0,0,0.035)' : 'rgba(255,255,255,0.06)',
                                        padding: '2px 8px',
                                        borderRadius: 6,
                                        border: `1px solid ${c.cardBorder}`,
                                        display: 'inline-flex',
                                        alignItems: 'center',
                                        gap: 6,
                                      }}>
                                        <span style={{ color: c.text3, fontSize: 11.5 }}>{tp('model_id')}:</span>
                                        <span>{modelKeyStr}</span>
                                        <CopyModelIdButton modelId={modelKeyStr} isLight={isLight} c={c} />
                                      </span>
                                    )}
                                    {billingObj && (
                                      <Tag bordered={false} style={{ margin: 0, borderRadius: 5, padding: '1px 8px', background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)', color: c.text2, border: `1px solid ${c.cardBorder}`, fontWeight: 500, fontSize: 11.5 }}>
                                        {getBillingLabel(billingObj, tp)}
                                      </Tag>
                                    )}
                                    <span style={{
                                      fontSize: 11,
                                      fontWeight: 600,
                                      lineHeight: '18px',
                                      padding: '0 8px',
                                      borderRadius: 6,
                                      background: isLight ? '#18181b' : '#f4f4f5',
                                      color: isLight ? '#ffffff' : '#18181b',
                                    }}>
                                      {formatDiscountValueText(latestMult)}
                                    </span>
                                  </div>
                                </div>

                                {/* Shadcn UI Line Chart - Step */}
                                <div
                                  className="w-full [&_.recharts-responsive-container]:outline-none [&_.recharts-surface]:outline-none [&_.recharts-wrapper]:outline-none [&_.recharts-wrapper:focus]:outline-none [&_.recharts-wrapper:focus-visible]:outline-none"
                                  style={{ height: 220, width: '100%' }}
                                >
                                  <ErrorBoundary>
                                    <ResponsiveContainer width="100%" height="100%">
                                      <LineChart
                                        accessibilityLayer
                                        data={chartPoints}
                                        margin={{ top: 12, right: 16, left: 4, bottom: 4 }}
                                      >
                                        <CartesianGrid
                                          vertical={false}
                                          stroke={isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.07)'}
                                        />
                                        <XAxis
                                          type="number"
                                          dataKey="x"
                                          domain={[0, 100]}
                                          ticks={xTicks}
                                          tickLine={false}
                                          axisLine={false}
                                          tickMargin={10}
                                          padding={{ left: 16, right: 16 }}
                                          tick={{ fontSize: 11.5, fill: c.text3 }}
                                          tickFormatter={(val: number) => xLabelMap.get(Number(val)) ?? ''}
                                        />
                                        <YAxis
                                          domain={[yMin, yMax]}
                                          ticks={yTicks}
                                          allowDataOverflow
                                          tickLine={false}
                                          axisLine={false}
                                          tickMargin={8}
                                          width={52}
                                          tick={{ fontSize: 11.5, fill: c.text3 }}
                                          tickFormatter={(val: number) => formatDiscountAxisTick(Number(val) / 10)}
                                        />
                                        <RechartsTooltip
                                          cursor={false}
                                          content={({ active, payload }) => {
                                            if (!active || !payload?.length) return null;
                                            const pt = payload[0]?.payload;
                                            if (!pt) return null;
                                            const hasStepDiff =
                                              pt.prevMultiplier !== null &&
                                              Math.abs(pt.multiplier - pt.prevMultiplier) > 1e-6;
                                            return (
                                              <div style={{
                                                minWidth: 168,
                                                padding: '8px 12px',
                                                borderRadius: 8,
                                                background: isLight ? '#ffffff' : '#18181b',
                                                border: `1px solid ${c.cardBorder}`,
                                                boxShadow: isLight
                                                  ? '0 8px 24px rgba(0,0,0,0.08)'
                                                  : '0 8px 24px rgba(0,0,0,0.45)',
                                                fontSize: 12,
                                                color: c.text1,
                                                display: 'flex',
                                                flexDirection: 'column',
                                                gap: 6,
                                              }}>
                                                <div style={{ fontSize: 11.5, color: c.text3, fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace' }}>
                                                  {pt.fullTime}
                                                </div>
                                                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                                                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, color: c.text2 }}>
                                                    <span style={{
                                                      width: 8,
                                                      height: 8,
                                                      borderRadius: 2,
                                                      background: stepLineColor,
                                                      flexShrink: 0,
                                                    }} />
                                                    {tp('discount_label', '平台折扣')}
                                                  </span>
                                                  <span style={{ fontWeight: 600, fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace', color: c.text1 }}>
                                                    {formatDiscountValueText(pt.multiplier)} ({Number(pt.multiplier.toFixed(3))}x)
                                                  </span>
                                                </div>
                                                {hasStepDiff && (
                                                  <div style={{
                                                    paddingTop: 5,
                                                    borderTop: `1px dashed ${c.cardBorder}`,
                                                    display: 'flex',
                                                    alignItems: 'center',
                                                    justifyContent: 'space-between',
                                                    gap: 8,
                                                    fontSize: 11.5,
                                                  }}>
                                                    <span style={{ color: c.text3 }}>
                                                      {formatDiscountValueText(pt.prevMultiplier)} → {formatDiscountValueText(pt.multiplier)}
                                                    </span>
                                                    <span style={{
                                                      fontWeight: 600,
                                                      color: c.text1,
                                                    }}>
                                                      {pt.changeType === 'down'
                                                        ? `↓ ${tp('price_change_down', '价格下调')}`
                                                        : `↑ ${tp('price_change_up', '价格上调')}`}
                                                    </span>
                                                  </div>
                                                )}
                                              </div>
                                            );
                                          }}
                                        />
                                        <Line
                                          dataKey="historyZhe"
                                          type="step"
                                          stroke={stepLineColor}
                                          strokeWidth={2}
                                          isAnimationActive={false}
                                          connectNulls={false}
                                          dot={false}
                                          activeDot={{
                                            r: 4,
                                            fill: stepLineColor,
                                            stroke: isLight ? '#ffffff' : '#141414',
                                            strokeWidth: 2,
                                          }}
                                        />
                                        <Line
                                          dataKey="futureZhe"
                                          type="step"
                                          stroke={stepLineColor}
                                          strokeWidth={2}
                                          strokeDasharray="6 4"
                                          strokeOpacity={0.55}
                                          isAnimationActive={false}
                                          connectNulls={false}
                                          dot={false}
                                          activeDot={{
                                            r: 4,
                                            fill: stepLineColor,
                                            stroke: isLight ? '#ffffff' : '#141414',
                                            strokeWidth: 2,
                                          }}
                                        />
                                      </LineChart>
                                    </ResponsiveContainer>
                                  </ErrorBoundary>
                                </div>

                                {/* Shadcn UI Card Footer */}
                                {latestItem && (
                                  <div style={{
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'center',
                                    flexWrap: 'wrap',
                                    gap: 16,
                                    paddingTop: 10,
                                    borderTop: `1px dashed ${c.cardBorder}`,
                                    fontSize: 12,
                                    fontWeight: 400,
                                    color: c.text3,
                                  }}>
                                    <span>
                                      {formatDiscountValueText(latestPrevMult)} → {formatDiscountValueText(latestMult)}
                                    </span>
                                    <span>
                                      {tp('discount_latest_change', '最新调整')}: {latestItem.created_at ? formatApiDateTime(latestItem.created_at, 'YYYY-MM-DD HH:mm') : '-'}
                                    </span>
                                    <span>
                                      {tp('price_history_records_count', '共 {{count}} 条记录', {
                                        count: groupItems.length,
                                      })}
                                    </span>
                                  </div>
                                )}
                              </div>
                            );
                          })}
                        </div>
                      );
                    })()
                  ) : (
                  <div className="responsive-table-wrapper" style={{
                    border: `1px solid ${c.cardBorder}`,
                    borderRadius: 8,
                    overflow: 'hidden',
                    background: c.cardBg,
                    boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.02)' : '0 4px 24px rgba(0,0,0,0.3)'
                  }}>
                    <div style={{ overflowX: 'auto' }}>
                      <table className="responsive-table" style={{ width: '100%', borderCollapse: 'collapse', textAlign: 'left', fontSize: 14, minWidth: 600 }}>
                        <thead>
                          <tr style={{ background: isLight ? '#fafafa' : 'rgba(255,255,255,0.025)', borderBottom: `1px solid ${c.cardBorder}` }}>
                            <th style={{ padding: '10px 16px', fontWeight: 600, color: c.text3, whiteSpace: 'nowrap', fontSize: 12, textTransform: 'uppercase', letterSpacing: '0.5px' }}>{tp('provider_col', 'Provider')}</th>
                            {showAvailabilityInDetail && (
                              <th style={{ padding: '10px 16px', fontWeight: 600, color: c.text3, whiteSpace: 'nowrap', fontSize: 12, textTransform: 'uppercase', letterSpacing: '0.5px' }}>
                                {tp('availability_tab', '可用度')}
                                {availabilityConfig.show_history_bar ? ` · ${availabilityConfig.history_hours}h` : ''}
                              </th>
                            )}
                            <th style={{ padding: '10px 16px', fontWeight: 600, color: c.text3, whiteSpace: 'nowrap', fontSize: 12, textTransform: 'uppercase', letterSpacing: '0.5px' }}>{tp('billing_type_col', 'Billing Type')}</th>
                            <th style={{ padding: '10px 16px', fontWeight: 600, color: c.text3, whiteSpace: 'nowrap', fontSize: 12, textTransform: 'uppercase', letterSpacing: '0.5px' }}>{tp('price_details_col', '价格明细')}</th>
                          </tr>
                        </thead>
                        <tbody>
                          {(selectedModel.variants || [selectedModel]).map((variant, vIdx) => {
                            const billing = variant.billing_invalid ? null : (variant.billing || getFallbackBilling(variant));

                            return (
                              <tr key={variant.id || vIdx} style={{
                                borderBottom: vIdx === (selectedModel.variants || [selectedModel]).length - 1 ? 'none' : `1px solid ${c.cardBorder}`,
                              }}>
                                <td data-label={tp('provider_col', 'Provider')} style={{ padding: '8px 16px', verticalAlign: 'middle', minWidth: 240, maxWidth: 400 }}>
                                  <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                                    <div style={{
                                      fontSize: 13,
                                      color: c.text1,
                                      display: 'inline-flex',
                                      alignItems: 'center',
                                      width: 'fit-content',
                                      gap: 6,
                                      whiteSpace: 'nowrap'
                                    }}>
                                      <span style={{ color: c.text3, fontSize: 12, marginRight: 2 }}>{tp('model_id')}:</span>
                                      {variant.model_id}
                                      <CopyModelIdButton modelId={variant.model_id} isLight={isLight} c={c} />
                                    </div>
                                    {(() => {
                                      const desc = localizedModelDescription(variant);
                                      if (!desc) return null;
                                      return (
                                        <div style={{ fontSize: 13, color: c.text2, lineHeight: 1.5, whiteSpace: 'pre-wrap', wordBreak: 'break-all', marginLeft: 62 }}>
                                          {desc}
                                        </div>
                                      );
                                    })()}
                                  </div>
                                </td>
                                {showAvailabilityInDetail && (
                                  <td data-label={tp('availability_tab', '可用度')} style={{ padding: '8px 16px', verticalAlign: 'middle' }}>
                                    <DetailVariantAvailabilityCell
                                      summary={pickBestVariantAvailability([variant], availabilityMap)}
                                      detailVariant={variant.mid ? availabilityDetailByMid[variant.mid] : undefined}
                                      bucketHours={availabilityBucketHours}
                                      showAvgLatency={availabilityConfig.show_avg_latency}
                                      showHistoryBar={availabilityConfig.show_history_bar}
                                      isLight={isLight}
                                      textColor={c.text3}
                                      tp={tp}
                                    />
                                  </td>
                                )}
                                <td data-label={tp('billing_type_col', 'Billing Type')} style={{ padding: '8px 16px', verticalAlign: 'middle', whiteSpace: 'nowrap' }}>
                                  {billing ? (
                                    <Tag bordered={false} style={{ margin: 0, borderRadius: 5, padding: '4px 10px', background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)', color: c.text2, border: `1px solid ${c.cardBorder}`, fontWeight: 500, fontSize: 12 }}>
                                      {getBillingLabel(billing, tp)}
                                    </Tag>
                                  ) : <span style={{ color: c.text3, fontSize: 13 }}>{tp('unconfigured', 'Unconfigured')}</span>}
                                </td>
                                <td data-label={tp('price_details_col', '价格明细')} style={{ padding: '8px 16px', verticalAlign: 'middle', color: c.text1, whiteSpace: 'nowrap' }}>
                                  {renderUniversalPriceDetails(variant)}
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>
                  </div>
                  )}
                </div>
              </div>
            ) : activeView === 'trending' ? (
              <div style={{ flex: 1, minWidth: 0, height: '100%' }}>
                <TrendingPage
                  config={trendingConfig}
                  models={groupedModels.length > 0 ? groupedModels : models}
                  providers={providers}
                  onSelectModel={setSelectedModel}
                  onSelectProvider={(lab) => {
                    const labId = lab.id;
                    const matched = providers.find(p =>
                      (labId !== undefined && String(p.id) === String(labId)) ||
                      p.name?.toLowerCase() === (lab.name || lab.key || '').toLowerCase() ||
                      p.provider_type?.toLowerCase() === (lab.key || lab.name || '').toLowerCase()
                    );
                    const q = lab.name || lab.key || '';
                    patchMarketplaceParams({
                      tab: 'models',
                      type: null,
                      provider: matched ? matched.id : null,
                      q: matched ? null : (q || null),
                      closeModel: true,
                    });
                  }}
                  isLight={isLight}
                  c={c}
                  lobeIconSrc={(l, p, fallback) => lobeIconSrc(l, p, isLight, fallback)}
                  handleLobeIconError={handleLobeIconError}
                  getLogoFilter={(logo, light, src) => getLogoFilter(logo, light !== undefined ? light : isLight, src)}
                  formatPrice={formatMarketplacePrice}
                  displayClassName={displayClassName}
                  localizedModelDescription={localizedModelDescription}
                  onViewAllModels={(query) => {
                    const matched = query
                      ? providers.find(p =>
                          p.name?.toLowerCase() === query.toLowerCase() ||
                          p.provider_type?.toLowerCase() === query.toLowerCase()
                        )
                      : undefined;
                    patchMarketplaceParams({
                      tab: 'models',
                      type: null,
                      provider: matched ? matched.id : null,
                      q: matched ? null : (query || null),
                      closeModel: true,
                    });
                  }}
                />
              </div>
            ) : activeView === 'quotes' ? (
              <LiveQuotesPage
                config={priceHistoryConfig}
                models={models}
                groupedModels={groupedModels.length > 0 ? groupedModels : models}
                isLight={isLight}
                isXs={!!screens.xs}
                c={c}
                gridMaxWidth={MP_GRID_MAX_WIDTH}
                gridTemplateColumns={MP_GRID_TEMPLATE_COLUMNS}
                gridGap={MP_GRID_GAP}
                scrollRootRef={modelsScrollRef}
                lobeIconSrc={(l, p, fallback) => lobeIconSrc(l, p, isLight, fallback)}
                handleLobeIconError={handleLobeIconError}
                getLogoFilter={(logo, light, src) => getLogoFilter(logo, light !== undefined ? light : isLight, src)}
                displayClassName={displayClassName}
                formatDiscountBadgeText={formatMarketplaceDiscountBadgeText}
                renderCopyButton={(id) => <CopyModelIdButton modelId={id} isLight={isLight} c={c} />}
                onSelectModel={setSelectedModel}
                onViewAllModels={handleNavAllModels}
                previewLevelId={previewLevelId}
              />
            ) : (
              <div className="mp-models-page" style={{ flex: 1, minWidth: 0 }}>
                <div className="mp-toolbar" style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 16, flexWrap: 'wrap' }}>
                  <div className="mp-search" style={{ flex: 1, minWidth: 200, maxWidth: screens.xs ? '100%' : 420 }}>
                    <Input
                      placeholder={tp('search_placeholder')}
                      prefix={<SearchOutlined style={{ color: c.text3, marginRight: 8 }} />}
                      value={searchKeyword}
                      onChange={e => {
                        const val = e.target.value;
                        patchMarketplaceParams({
                          tab: 'models',
                          q: val.length > 0 ? val : null,
                        });
                      }}
                      allowClear
                    />
                  </div>
                  {showDiscount && (() => {
                    const discountFilterDefs: {
                      key: DiscountFilterKey;
                      label: string;
                      count: number;
                    }[] = [
                      {
                        key: 'user',
                        label: tp('user_discount_tag', '专属折扣'),
                        count: discountTagCounts.user,
                      },
                      {
                        key: 'limited',
                        label: tp('limited_discount_title', '限时折扣'),
                        count: discountTagCounts.limited,
                      },
                      {
                        key: 'resolution',
                        label: tp('resolution_discount_tag', '分辨率折扣'),
                        count: discountTagCounts.resolution,
                      },
                      {
                        key: 'discount',
                        label: tp('discount_tag_all', '特惠折扣'),
                        count: discountTagCounts.discount,
                      },
                    ];
                    const visibleTags = discountFilterDefs.filter((item) => item.count > 0 || activeDiscountTag === item.key);
                    if (visibleTags.length === 0) return null;
                    return (
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                        {visibleTags.map((item) => {
                          const isActive = activeDiscountTag === item.key;
                          return (
                            <button
                              key={item.key}
                              type="button"
                              onClick={() => setSelectedDiscountTag((prev) => (prev === item.key ? null : item.key))}
                              style={{
                                display: 'inline-flex',
                                alignItems: 'center',
                                gap: 5,
                                padding: '5px 11px',
                                borderRadius: MP_TAG_RADIUS,
                                fontSize: 12.5,
                                lineHeight: '18px',
                                fontWeight: isActive ? 500 : 400,
                                border: `1px solid ${isActive ? c.activeBorder : c.sortBorder}`,
                                background: isActive ? c.activeBg : 'transparent',
                                color: isActive ? c.active : c.text2,
                                cursor: 'pointer',
                                transition: 'all 0.2s',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              <span>{item.label}</span>
                              <span style={{ fontSize: 11, opacity: 0.7, fontVariantNumeric: 'tabular-nums' }}>{item.count}</span>
                            </button>
                          );
                        })}
                      </div>
                    );
                  })()}
                  {showAvailabilityFilterBar && (() => {
                    const statusDefs: { key: AvailabilityStatus; label: string; count: number }[] = [
                      { key: 'normal', label: tp('availability_status_normal', '可用'), count: availabilityStatusCounts.normal },
                      { key: 'busy', label: tp('availability_status_busy', '繁忙'), count: availabilityStatusCounts.busy },
                      { key: 'degraded', label: tp('availability_status_degraded', '波动'), count: availabilityStatusCounts.degraded },
                      { key: 'error', label: tp('availability_status_error', '异常'), count: availabilityStatusCounts.error },
                    ];
                    const visibleStatuses = statusDefs.filter(
                      (item) => item.count > 0 || activeAvailabilityFilter === item.key,
                    );
                    if (visibleStatuses.length <= 1 && activeAvailabilityFilter === 'all') return null;
                    return (
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                        {visibleStatuses.map((item) => {
                          const isActive = activeAvailabilityFilter === item.key;
                          return (
                            <button
                              key={item.key}
                              type="button"
                              onClick={() =>
                                setAvailabilityFilter((prev) => (prev === item.key ? 'all' : item.key))
                              }
                              style={{
                                display: 'inline-flex',
                                alignItems: 'center',
                                gap: 5,
                                padding: '5px 11px',
                                borderRadius: MP_TAG_RADIUS,
                                fontSize: 12.5,
                                lineHeight: '18px',
                                fontWeight: isActive ? 500 : 400,
                                border: `1px solid ${isActive ? c.activeBorder : c.sortBorder}`,
                                background: isActive ? c.activeBg : 'transparent',
                                color: isActive ? c.active : c.text2,
                                cursor: 'pointer',
                                transition: 'all 0.2s',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              <span
                                aria-hidden="true"
                                style={{
                                  width: 6,
                                  height: 6,
                                  borderRadius: '50%',
                                  background: getAvailabilityDotColor(item.key),
                                }}
                              />
                              <span>{item.label}</span>
                              <span style={{ fontSize: 11, opacity: 0.7, fontVariantNumeric: 'tabular-nums' }}>{item.count}</span>
                            </button>
                          );
                        })}
                      </div>
                    );
                  })()}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, marginLeft: screens.xs ? 0 : 'auto' }}>
                    <Tooltip title={tp('list_layout')} placement="top">
                      <button
                        onClick={() => setViewMode('list')}
                        style={{
                          display: 'flex', alignItems: 'center', justifyContent: 'center',
                          width: 36, height: 36, borderRadius: 5,
                          border: `1px solid ${viewMode === 'list' ? c.activeBorder : c.sortBorder}`,
                          background: viewMode === 'list' ? c.activeBg : 'transparent',
                          color: viewMode === 'list' ? c.active : c.text3,
                          cursor: 'pointer', fontSize: 16, transition: 'all 0.2s',
                        }}
                      >
                        <UnorderedListOutlined />
                      </button>
                    </Tooltip>
                    <Tooltip title={tp('grid_layout')} placement="top">
                      <button
                        onClick={() => setViewMode('grid')}
                        style={{
                          display: 'flex', alignItems: 'center', justifyContent: 'center',
                          width: 36, height: 36, borderRadius: 5,
                          border: `1px solid ${viewMode === 'grid' ? c.activeBorder : c.sortBorder}`,
                          background: viewMode === 'grid' ? c.activeBg : 'transparent',
                          color: viewMode === 'grid' ? c.active : c.text3,
                          cursor: 'pointer', fontSize: 16, transition: 'all 0.2s',
                        }}
                      >
                        <AppstoreOutlined />
                      </button>
                    </Tooltip>
                  </div>
                  {auxiliaryCurrencies.length > 0 && (
                    <Dropdown
                      menu={{
                        items: [
                          { key: '', label: `${tp('default_currency', '默认货币')} (${currencySymbol})` },
                          ...auxiliaryCurrencies.map(curr => ({ key: curr.code, label: `${curr.code} (${curr.symbol})` }))
                        ],
                        style: { maxHeight: 176, overflowY: 'auto' },
                        onClick: ({ key }) => setSelectedCurrencyCode(key)
                      }}
                      placement="bottomRight"
                    >
                      <button style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '8px 14px', borderRadius: 5, border: `1px solid ${c.sortBorder}`, background: 'transparent', color: c.text3, fontSize: 13, cursor: 'pointer' }}>
                        {(() => {
                          if (!selectedCurrencyCode) return `${tp('default_currency', '默认货币')} (${currencySymbol})`;
                          const curr = auxiliaryCurrencies.find(c => c.code === selectedCurrencyCode);
                          return curr ? `${curr.code} (${curr.symbol})` : tp('switch_currency', '切换货币显示');
                        })()}
                      </button>
                    </Dropdown>
                  )}
                  <Dropdown
                    menu={{
                      items: [
                        { key: 'popular', label: tp('sort_popular') },
                        { key: 'newest', label: tp('sort_newest') },
                        { key: 'name', label: tp('sort_name_az') },
                      ],
                      onClick: ({ key }) => setSortBy(key as any)
                    }}
                    placement="bottomRight"
                  >
                    <button style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '8px 14px', borderRadius: 5, border: `1px solid ${c.sortBorder}`, background: 'transparent', color: c.text3, fontSize: 13, cursor: 'pointer' }}>
                      <SortAscendingOutlined />
                      {sortBy === 'popular' ? tp('sort_popular') : sortBy === 'newest' ? tp('sort_newest') : tp('sort_name')}
                    </button>
                  </Dropdown>
                  <Popover
                    trigger="click"
                    placement="bottomRight"
                    content={
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 16, minWidth: 168 }}>
                        <span style={{ fontSize: 13, color: c.text1 }}>{tp('discount_display', '折扣展示')}</span>
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                          <span style={{ fontSize: 12, color: c.text3 }}>{showDiscount ? tp('discount_display_on', '开启') : tp('discount_display_off', '关闭')}</span>
                          <Switch size="small" checked={showDiscount} onChange={setDiscountDisplay} />
                        </span>
                      </div>
                    }
                  >
                    <Tooltip title={tp('discount_display', '折扣展示')} placement="top">
                      <button
                        type="button"
                        aria-label={tp('discount_display', '折扣展示')}
                        style={{
                          display: 'flex', alignItems: 'center', justifyContent: 'center',
                          width: 36, height: 36, borderRadius: 5,
                          border: `1px solid ${showDiscount ? c.sortBorder : c.activeBorder}`,
                          background: showDiscount ? 'transparent' : c.activeBg,
                          color: showDiscount ? c.text3 : c.active,
                          cursor: 'pointer', fontSize: 16,
                        }}
                      >
                        <SettingOutlined />
                      </button>
                    </Tooltip>
                  </Popover>
                </div>

                {/* 官方服务商横向筛选标签 */}
                {providers.length > 0 && (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 20, flexWrap: 'wrap' }}>
                    <span style={{ fontSize: 13, color: c.text3, fontWeight: 500, marginRight: 4, whiteSpace: 'nowrap' }}>{tp('provider')}</span>
                    {providers.map(p => {
                      const isActive = selectedProvider !== null && String(selectedProvider) === String(p.id);
                      return (
                        <button
                          key={p.id}
                          onClick={() => handleProviderToggle(p.id)}
                          style={{
                            display: 'inline-flex', alignItems: 'center', gap: 6,
                            padding: '4px 12px', borderRadius: MP_TAG_RADIUS, fontSize: 13,
                            border: `1px solid ${isActive ? c.activeBorder : c.sortBorder}`,
                            background: isActive ? c.activeBg : 'transparent',
                            color: isActive ? c.active : c.text2,
                            cursor: 'pointer', transition: 'all 0.2s', fontWeight: isActive ? 500 : 400,
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {(() => {
                            const pLogo = p.logo || (p.name?.toLowerCase().includes('kimi') ? 'kimi' : undefined);
                            const pSrc = pLogo ? lobeIconSrc(pLogo, undefined, isLight, p.name) : null;
                            if (!pSrc) return null;
                            return (
                              <img 
                                src={pSrc} 
                                alt="" 
                                style={{
                                  width: 14,
                                  height: 14,
                                  objectFit: 'contain',
                                  filter: getLogoFilter(pLogo || p.name, isLight, pSrc),
                                }} 
                                onError={handleLobeIconError} 
                              />
                            );
                          })()}
                          {displayClassName(p.name, p.name_en, p.name)}
                          <span style={{ fontSize: 11, opacity: 0.7 }}>{providerCounts[p.id] || 0}</span>
                        </button>
                      );
                    })}
                    {selectedProvider !== null && (
                      <button
                        onClick={() => patchMarketplaceParams({
                          tab: 'models',
                          provider: null,
                          closeModel: true,
                        })}
                        style={{ display: 'inline-flex', alignItems: 'center', gap: 4, padding: '4px 10px', borderRadius: MP_TAG_RADIUS, fontSize: 12, border: 'none', background: 'transparent', color: c.link, cursor: 'pointer' }}
                      >
                        <CloseOutlined style={{ fontSize: 10 }} /> {tp('clear')}
                      </button>
                    )}
                  </div>
                )}

                {filteredModels.length > 0 ? (
                  <div className="mp-grid-reveal">
                    {visibleSections.map(({ sec, shown, total, visibleTypeGroups }, secIdx) => {
                      const secBaseRevealIndex = visibleSections.slice(0, secIdx).reduce((n, s) => n + s.shown.length, 0);
                      const renderModelItems = (modelList: MarketplaceModel[], baseIndex: number) => (
                        <div className="mp-grid" style={{
                          display: viewMode === 'grid' ? 'grid' : 'flex',
                          ...(viewMode === 'grid'
                            ? { gridTemplateColumns: screens.xs ? '1fr' : MP_GRID_TEMPLATE_COLUMNS, gap: MP_GRID_GAP }
                            : { flexDirection: 'column' as const, gap: 7 }
                          ),
                        }}>
                          {modelList.map((model, modelIdx) => {
                        const revealIndex = baseIndex + modelIdx;
                        const billing = model.billing_invalid ? null : (model.billing || getFallbackBilling(model));
                        const modelTitle = model.original_id || model.name;
                        const copyId = model.original_id && model.variants?.length ? model.variants[0].model_id : model.model_id;
                        const detailHref = buildMarketplaceModelPath(marketplaceBasePath, model);
                        const cardVariants = model.variants || [model];
                        const cardResDiscountInfo = getVariantResolutionDiscounts(model)
                          || cardVariants.map((v) => getVariantResolutionDiscounts(v)).find(Boolean)
                          || null;
                        const validDiscounts = cardVariants
                          .map((v) => {
                            const rInfo = getVariantResolutionDiscounts(v);
                            return rInfo ? rInfo.minDiscount : getEffectiveMarketplaceDiscount(v);
                          })
                          .filter((d): d is number => d !== null);
                        const minDiscount = validDiscounts.length > 0 ? Math.min(...validDiscounts) : null;
                        const validUserDiscounts = cardVariants
                          .map(v => getExclusiveModelDiscount(v))
                          .filter((d): d is number => d !== null);
                        const minUserDiscount = validUserDiscounts.length > 0 ? Math.min(...validUserDiscounts) : null;
                        const hasCardUserCacheRead = minUserDiscount === null && cardVariants.some((v) => getExclusiveCacheReadDiscount(v) !== null);
                        const billingLabel = getBillingLabel(billing, tp);
                        const metricValueStyle: React.CSSProperties = {
                          fontSize: 12,
                          fontWeight: 400,
                          color: c.text1,
                          lineHeight: 1.5,
                          minHeight: 18,
                        };
                        const hasDifferentResDiscounts = Boolean(cardResDiscountInfo?.hasDifferentRates);
                        const cardLimitedVariant = cardVariants.find((v) => hasTimedLimitedDiscount(v))
                          || (hasTimedLimitedDiscount(model) ? model : null);
                        const cardDiscountBaseLabel = minDiscount !== null
                          ? (model.price_factor !== undefined
                            ? formatMarketplaceDiscountBadgeText(minDiscount, true)
                            : hasDifferentResDiscounts
                            ? formatDiscountFromBadgeText(minDiscount)
                            : formatMarketplaceDiscountBadgeText(minDiscount))
                          : '';
                        const discountBadge = showDiscount && minDiscount !== null ? (
                          <span title={model.price_factor !== undefined ? String(minDiscount) : undefined} style={{
                            ...getMarketplaceBadgeStyle(false),
                            background: 'linear-gradient(135deg, #ff4d4f 0%, #ff7875 100%)',
                            color: '#fff',
                            border: 'none',
                            boxShadow: '0 2px 4px rgba(255,77,79,0.2)'
                          }}>
                            {cardDiscountBaseLabel}
                          </span>
                        ) : null;
                        const resolutionDiscountBadge = showDiscount && minDiscount !== null && hasDifferentResDiscounts && cardResDiscountInfo
                          ? renderResolutionDiscountTag(cardResDiscountInfo.items, false, false)
                          : null;
                        const limitedDiscountBadge = showDiscount && minDiscount !== null && cardLimitedVariant
                          ? renderLimitedDiscountTag(cardLimitedVariant, false, false, false)
                          : null;
                        const cardUserVariant = cardVariants.find((v) => getExclusiveResolutionDiscounts(v))
                          || cardVariants.find((v) => getExclusiveModelDiscount(v) !== null)
                          || cardVariants.find((v) => getExclusiveCacheReadDiscount(v) !== null)
                          || model;
                        const userDiscountBadge = showDiscount && (minUserDiscount !== null || hasCardUserCacheRead)
                          ? renderUserModelDiscountBadge(minUserDiscount, false, false, cardUserVariant, false)
                          : null;
                        const unavailableBadge = isModelUnavailable(model) ? (
                          <span style={{
                            ...getMarketplaceBadgeStyle(false),
                            ...monochromeBadgeStyle,
                            color: c.text3,
                          }}>
                            {tp('unavailable', 'Unavailable')}
                          </span>
                        ) : null;
                        const modelAvailSummary =
                          !unavailableBadge && showAvailabilityInList ? getModelAvailability(model) : null;
                        const modelAvailBars =
                          modelAvailSummary && availabilityConfig.show_history_bar
                            ? mergeBestVariantBars(
                                cardVariants,
                                availabilityMap,
                                availabilityBucketHours.length || availabilityConfig.history_hours,
                              )
                            : [];
                        const hasCardAvailRail = Boolean(
                          modelAvailSummary && (modelAvailBars.length > 0 || modelAvailSummary.status === 'unavailable'),
                        );
                        const cardAvailLatency =
                          modelAvailSummary &&
                          availabilityConfig.show_avg_latency &&
                          modelAvailSummary.status !== 'unavailable'
                            ? formatAvailabilityLatency(modelAvailSummary.avg_latency_ms)
                            : '';

                        const isNew = isNewModel(model);
                        const hasCardBadges = isNew || Boolean(unavailableBadge || discountBadge || resolutionDiscountBadge || limitedDiscountBadge || userDiscountBadge);

                        if (viewMode === 'grid') {
                          return (
                            <div
                              key={model.mid || model.id}
                              className="mp-card"
                              onClick={() => setSelectedModel(model)}
                              style={{
                                display: 'flex',
                                flexDirection: 'column',
                                position: 'relative',
                                padding: 15,
                                background: c.cardBg,
                                borderColor: c.cardBorder,
                                borderRadius: 5,
                                animationDelay: `${cardRevealDelayMs(revealIndex, model.id)}ms`,
                              }}
                            >
                              <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                                <div className="mp-card-logo" style={{ marginLeft: -7 }}>
                                  {(() => {
                                    const resolvedLogo = model.logo || model.variants?.find(v => v.logo)?.logo;
                                    const cardIconSrc = lobeIconSrc(resolvedLogo, model.provider_logo, isLight, modelTitle);
                                    return (
                                      <img
                                        src={cardIconSrc}
                                        alt=""
                                        style={{
                                          width: 32,
                                          height: 32,
                                          objectFit: 'contain',
                                          filter: getLogoFilter(resolvedLogo || model.provider_logo || modelTitle, isLight, cardIconSrc),
                                        }}
                                        onError={handleLobeIconError}
                                      />
                                    );
                                  })()}
                                </div>
                                <div style={{ display: 'flex', flexDirection: 'column', flex: 1, minWidth: 0, paddingTop: 1 }}>
                                  <h3 style={{
                                    margin: 0,
                                    fontSize: 14,
                                    fontWeight: 400,
                                    color: c.text1,
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                    whiteSpace: 'nowrap',
                                    width: '100%',
                                    lineHeight: 1.5,
                                  }}>
                                    <a
                                      href={detailHref}
                                      onClick={(e) => {
                                        if (!e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey && e.button === 0) {
                                          e.preventDefault();
                                        } else {
                                          e.stopPropagation();
                                        }
                                      }}
                                      style={{ color: 'inherit', textDecoration: 'none' }}
                                    >
                                      {modelTitle}
                                    </a>
                                  </h3>
                                  <div style={{
                                    marginTop: 2,
                                    display: 'flex',
                                    alignItems: 'center',
                                    gap: 4,
                                    maxWidth: '100%',
                                  }}>
                                    {(model.variant_count || 0) > 1 ? (
                                      <span style={{ color: c.text3, fontSize: 12, fontWeight: 400 }}>
                                        {tp('model_id_count', { count: model.variant_count })}
                                      </span>
                                    ) : (
                                      <>
                                        <span style={{
                                          overflow: 'hidden',
                                          textOverflow: 'ellipsis',
                                          whiteSpace: 'nowrap',
                                          color: c.text3,
                                          fontSize: 12,
                                          fontWeight: 400,
                                          maxWidth: 'calc(100% - 22px)',
                                        }}>
                                          {copyId}
                                        </span>
                                        <CopyModelIdButton modelId={copyId} isLight={isLight} c={c} />
                                      </>
                                    )}
                                  </div>
                                </div>
                              </div>

                              <div style={{ height: 10 }} />

                              <div style={{
                                flex: 1,
                                display: 'flex',
                                flexDirection: 'column',
                                gap: 8,
                                paddingTop: 10,
                                borderTop: `1px solid ${isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.08)'}`,
                                minWidth: 0,
                              }}>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                                  <span style={{ display: 'inline-flex', color: c.text2, flexShrink: 0, fontSize: 12 }}>{getTypeIcon(model.type_name)}</span>
                                  <span style={{ ...metricValueStyle, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', minWidth: 0 }}>
                                    {displayClassName(model.type_name, model.type_name_en, model.type_name)}{billingLabel ? ` · ${billingLabel}` : ''}{cardAvailLatency ? ` · ${cardAvailLatency}` : ''}
                                  </span>
                                  {renderOffpeakBadge(model)}
                                  {hasCardAvailRail && modelAvailSummary && (
                                    <CardAvailabilityGraph
                                      statuses={modelAvailBars}
                                      summary={modelAvailSummary}
                                      isLight={isLight}
                                      tp={tp}
                                    />
                                  )}
                                </div>
                                <div style={{
                                  flex: 1,
                                  display: 'flex',
                                  alignItems: 'flex-start',
                                  justifyContent: 'space-between',
                                  flexWrap: 'wrap',
                                  columnGap: 8,
                                  rowGap: 6,
                                  minWidth: 0,
                                }}>
                                  <div style={{ ...metricValueStyle, alignSelf: 'flex-start', minWidth: 0, maxWidth: '100%' }}>
                                    {renderCardPrice(model, true) || '—'}
                                  </div>
                                  {hasCardBadges && (
                                    <div style={{
                                      display: 'inline-flex',
                                      alignItems: 'center',
                                      justifyContent: 'flex-end',
                                      flexWrap: 'wrap',
                                      gap: 4,
                                      flexShrink: 0,
                                      marginLeft: 'auto',
                                      alignSelf: 'flex-end',
                                      maxWidth: '100%',
                                    }}>
                                      {isNew && (
                                        <span className="mp-new-badge">{tp('new_badge', 'New')}</span>
                                      )}
                                      {unavailableBadge}
                                      {discountBadge}
                                      {resolutionDiscountBadge}
                                      {limitedDiscountBadge}
                                      {userDiscountBadge}
                                    </div>
                                  )}
                                </div>
                              </div>
                            </div>
                          );
                        }

                        return (
                          <div
                            key={model.mid || model.id}
                            className="mp-card"
                            onClick={() => setSelectedModel(model)}
                            style={{
                              display: 'flex',
                              flexDirection: screens.xs ? 'column' : 'row',
                              alignItems: screens.xs ? 'stretch' : 'center',
                              justifyContent: 'space-between',
                              gap: screens.xs ? 8 : 18,
                              position: 'relative',
                              padding: screens.xs ? '10px 14px' : '10px 16px',
                              background: c.cardBg,
                              borderColor: c.cardBorder,
                              borderRadius: 7,
                              animationDelay: `${cardRevealDelayMs(revealIndex, model.id)}ms`,
                            }}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 12, flex: '1 1 0%', minWidth: 0 }}>
                              {(() => {
                                const resolvedLogo = model.logo || model.variants?.find(v => v.logo)?.logo;
                                const listIconSrc = lobeIconSrc(resolvedLogo, model.provider_logo, isLight, modelTitle);
                                return (
                                  <div
                                    className="mp-card-logo"
                                    style={{
                                      width: 38,
                                      height: 38,
                                      borderRadius: 7,
                                    }}
                                  >
                                    <img
                                      src={listIconSrc}
                                      alt=""
                                      style={{
                                        width: 24,
                                        height: 24,
                                        objectFit: 'contain',
                                        filter: getLogoFilter(resolvedLogo || model.provider_logo || modelTitle, isLight, listIconSrc),
                                      }}
                                      onError={handleLobeIconError}
                                    />
                                  </div>
                                );
                              })()}

                              <div style={{ display: 'flex', flexDirection: 'column', gap: 2, flex: 1, minWidth: 0 }}>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 8, width: '100%', flexWrap: 'wrap', minWidth: 0 }}>
                                  <h3 style={{
                                    margin: 0,
                                    fontSize: 14.5,
                                    fontWeight: 500,
                                    color: c.text1,
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                    whiteSpace: 'nowrap',
                                    maxWidth: '100%',
                                    lineHeight: 1.4,
                                  }}>
                                    <a
                                      href={detailHref}
                                      onClick={(e) => {
                                        if (!e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey && e.button === 0) {
                                          e.preventDefault();
                                        } else {
                                          e.stopPropagation();
                                        }
                                      }}
                                      style={{ color: 'inherit', textDecoration: 'none' }}
                                    >
                                      {modelTitle}
                                    </a>
                                  </h3>
                                  {isNew && (
                                    <span className="mp-new-badge">{tp('new_badge', 'New')}</span>
                                  )}
                                  {unavailableBadge}
                                  {renderOffpeakBadge(model)}
                                </div>

                                <div style={{
                                  display: 'flex',
                                  alignItems: 'center',
                                  flexWrap: 'wrap',
                                  gap: 8,
                                  fontSize: 12,
                                  fontWeight: 400,
                                  color: c.text3,
                                  lineHeight: 1.4,
                                  minWidth: 0,
                                }}>
                                  {(model.variant_count || 0) > 1 ? (
                                    <span style={{ color: c.text2 }}>
                                      {tp('model_id_count', { count: model.variant_count })}
                                    </span>
                                  ) : (
                                    <span style={{
                                      display: 'inline-flex',
                                      alignItems: 'center',
                                      gap: 4,
                                      color: c.text2,
                                      fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                                      maxWidth: '100%',
                                    }}>
                                      <span style={{
                                        overflow: 'hidden',
                                        textOverflow: 'ellipsis',
                                        whiteSpace: 'nowrap',
                                        maxWidth: 260,
                                      }}>
                                        {copyId}
                                      </span>
                                      <CopyModelIdButton
                                        modelId={copyId}
                                        isLight={isLight}
                                        c={c}
                                      />
                                    </span>
                                  )}
                                  <span style={{ color: c.textMuted }}>·</span>
                                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                                    {getTypeIcon(model.type_name)}
                                    {displayClassName(model.type_name, model.type_name_en, model.type_name)}
                                  </span>
                                  {billingLabel && (
                                    <>
                                      <span style={{ color: c.textMuted }}>·</span>
                                      <span>{billingLabel}</span>
                                    </>
                                  )}
                                  <span style={{ color: c.textMuted }}>·</span>
                                  <span>{tp('updated_at', 'Updated')} {formatApiDateTime(model.created_at, 'YYYY-MM-DD')}</span>
                                </div>
                              </div>
                            </div>

                            <div style={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: screens.xs ? 'space-between' : 'flex-end',
                              gap: 12,
                              flexShrink: 0,
                              paddingTop: screens.xs ? 8 : 0,
                              borderTop: screens.xs ? `1px solid ${isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.08)'}` : 'none',
                            }}>
                              {hasCardAvailRail && modelAvailSummary && (
                                <CardAvailabilityGraph
                                  statuses={modelAvailBars}
                                  summary={modelAvailSummary}
                                  isLight={isLight}
                                  inline
                                  tp={tp}
                                />
                              )}
                              {billing && (
                                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end' }}>
                                  {renderCardPrice(model, false, true)}
                                </div>
                              )}
                              {(discountBadge || resolutionDiscountBadge || limitedDiscountBadge || userDiscountBadge) && (
                                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                                  {discountBadge}
                                  {resolutionDiscountBadge}
                                  {limitedDiscountBadge}
                                  {userDiscountBadge}
                                </div>
                              )}
                            </div>
                          </div>
                        );
                      })}
                        </div>
                      );

                      return (
                        <div key={sec.typeId || secIdx} style={{ marginBottom: secIdx === visibleSections.length - 1 ? 0 : 20 }}>
                          <div
                            data-mp-brand-sticky="1"
                            style={{
                              position: 'sticky',
                              top: screens.xs ? -12 : -20,
                              zIndex: 20,
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              margin: 0,
                              padding: '10px 0',
                              background: c.bg,
                            }}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                              <span style={{ fontSize: 16, color: c.active, display: 'inline-flex', alignItems: 'center' }}>
                                {sec.brand && sec.logo ? (
                                  <img
                                    src={lobeIconSrc(sec.logo, null, isLight, sec.typeName)}
                                    alt=""
                                    style={{ width: 18, height: 18, objectFit: 'contain' }}
                                    onError={handleLobeIconError}
                                  />
                                ) : sec.brand ? (
                                  <Store style={{ width: '1em', height: '1em' }} />
                                ) : getTypeIcon(sec.typeName)}
                              </span>
                              <h3 style={{ margin: 0, fontSize: 16, fontWeight: 700, color: c.text1 }}>
                                {displayClassName(sec.typeName, sec.typeNameEn, sec.typeName)}
                              </h3>
                              <span style={{
                                display: 'inline-flex',
                                alignItems: 'center',
                                height: 28,
                                fontSize: 12,
                                padding: '0 9px',
                                borderRadius: MP_TAG_RADIUS,
                                border: `1px solid ${c.cardBorder}`,
                                background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                                color: c.text2,
                                fontWeight: 600,
                              }}>
                                {total} {tp('kinds', '种')}
                              </span>
                              {sec.brand && sec.typeGroups && sec.typeGroups.length > 0 ? (
                                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, marginLeft: 4 }}>
                                  {sec.typeGroups.map((tg) => {
                                    const targetDomId = `mp-sec-${sec.typeId}-type-${tg.typeId}`;
                                    return (
                                      <button
                                        key={`${sec.typeId}-jump-${tg.typeId}`}
                                        type="button"
                                        onClick={(e) => {
                                          e.stopPropagation();
                                          const requiredModels = groupedModelsByType
                                            .slice(0, secIdx + 1)
                                            .reduce((sum, s) => sum + s.models.length, 0);
                                          const scrollToTarget = () => {
                                            const container = modelsScrollRef.current;
                                            const targetEl = document.getElementById(targetDomId);
                                            if (!container || !targetEl) return;
                                            const stickyEl = targetEl.parentElement?.querySelector('[data-mp-brand-sticky="1"]') as HTMLElement | null;
                                            const stickyHeight = stickyEl ? stickyEl.getBoundingClientRect().height : 44;
                                            const topBarHeight = screens.xs ? 48 : 56;
                                            const nextTop =
                                              container.scrollTop +
                                              (targetEl.getBoundingClientRect().top - container.getBoundingClientRect().top) -
                                              topBarHeight -
                                              stickyHeight -
                                              4;
                                            container.scrollTo({
                                              top: Math.max(0, nextTop),
                                              behavior: 'smooth',
                                            });
                                          };
                                          if (visibleCount < requiredModels) {
                                            setVisibleCount(Math.max(visibleCount, requiredModels));
                                            requestAnimationFrame(() => {
                                              requestAnimationFrame(scrollToTarget);
                                            });
                                          } else {
                                            scrollToTarget();
                                          }
                                        }}
                                        style={{
                                          display: 'inline-flex',
                                          alignItems: 'center',
                                          justifyContent: 'center',
                                          width: 28,
                                          height: 28,
                                          padding: 0,
                                          borderRadius: MP_TAG_RADIUS,
                                          border: `1px solid ${c.cardBorder}`,
                                          background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                                          color: c.text2,
                                          fontSize: 16,
                                          outline: 'none',
                                          cursor: 'pointer',
                                          transition: 'all 0.18s ease',
                                        }}
                                        onMouseEnter={(e) => {
                                          e.currentTarget.style.color = c.text1;
                                          e.currentTarget.style.background = isLight ? 'rgba(0,0,0,0.08)' : 'rgba(255,255,255,0.12)';
                                        }}
                                        onMouseLeave={(e) => {
                                          e.currentTarget.style.color = c.text2;
                                          e.currentTarget.style.background = isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)';
                                        }}
                                      >
                                        {getTypeIcon(tg.typeName)}
                                      </button>
                                    );
                                  })}
                                </div>
                              ) : sec.brand && selectedType !== null ? (() => {
                                const activeTypeName = selectedTypeObj?.name || sec.models[0]?.type_name;
                                if (!activeTypeName) return null;
                                const activeTypeLabel = selectedTypeObj
                                  ? displayClassName(selectedTypeObj.name, selectedTypeObj.name_en, selectedTypeObj.name)
                                  : displayClassName(activeTypeName, sec.models[0]?.type_name_en, activeTypeName);
                                return (
                                  <Tooltip title={activeTypeLabel}>
                                    <span
                                      style={{
                                        display: 'inline-flex',
                                        alignItems: 'center',
                                        justifyContent: 'center',
                                        width: 28,
                                        height: 28,
                                        marginLeft: 4,
                                        borderRadius: MP_TAG_RADIUS,
                                        border: `1px solid ${c.cardBorder}`,
                                        background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                                        color: c.text2,
                                        fontSize: 16,
                                      }}
                                    >
                                      {getTypeIcon(activeTypeName)}
                                    </span>
                                  </Tooltip>
                                );
                              })() : null}
                            </div>
                          </div>

                          {visibleTypeGroups && visibleTypeGroups.length > 0 ? (
                            visibleTypeGroups.map((tg, tgIdx) => {
                              const tgBaseIndex = secBaseRevealIndex + visibleTypeGroups.slice(0, tgIdx).reduce((n, g) => n + g.shown.length, 0);
                              return (
                                <div
                                  id={`mp-sec-${sec.typeId}-type-${tg.typeId}`}
                                  key={`${sec.typeId}-type-${tg.typeId || tgIdx}`}
                                  style={{ marginBottom: tgIdx === visibleTypeGroups.length - 1 ? 0 : 14 }}
                                >
                                  <div style={{
                                    display: 'flex',
                                    alignItems: 'center',
                                    gap: 6,
                                    padding: '4px 0 8px 0',
                                  }}>
                                    <span style={{ fontSize: 14, color: c.text2, display: 'inline-flex', alignItems: 'center' }}>
                                      {getTypeIcon(tg.typeName)}
                                    </span>
                                    <span style={{ fontSize: 13.5, fontWeight: 600, color: c.text2 }}>
                                      {displayClassName(tg.typeName, tg.typeNameEn, tg.typeName)}
                                    </span>
                                    <span style={{
                                      fontSize: 11,
                                      padding: '1px 7px',
                                      borderRadius: MP_TAG_RADIUS,
                                      border: `1px solid ${c.cardBorder}`,
                                      background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                                      color: c.text3,
                                      fontWeight: 500,
                                    }}>
                                      {tg.total} {tp('kinds', '种')}
                                    </span>
                                  </div>
                                  {renderModelItems(tg.shown, tgBaseIndex)}
                                </div>
                              );
                            })
                          ) : (
                            renderModelItems(shown, secBaseRevealIndex)
                          )}
                        </div>
                      );
                    })}
                    {visibleCount < filteredModels.length && (
                      <div ref={loadMoreRef} style={{ height: 48 }} />
                    )}
                  </div>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', padding: '80px 20px', color: c.textMuted }}>
                    <ShopOutlined style={{ fontSize: 48, marginBottom: 16, opacity: 0.5 }} />
                    <div style={{ fontSize: 16, fontWeight: 500, marginBottom: 8, color: c.text3 }}>
                      {hasActiveFilters ? tp('no_matching_models') : tp('no_models')}
                    </div>
                    <div style={{ fontSize: 14 }}>
                      {hasActiveFilters ? tp('adjust_filters_hint') : tp('no_models_hint')}
                    </div>
                    {hasActiveFilters && (
                      <button onClick={clearFilters} style={{ marginTop: 16, fontSize: 14, display: 'inline-flex', alignItems: 'center', gap: 6, padding: '4px 10px', borderRadius: 6, color: c.link, cursor: 'pointer', background: 'transparent', border: 'none' }}>
                        <FilterOutlined /> {tp('clear_all_filters')}
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}
            </div>
          </Content>
          {screens.xs && !collapsed && (
            <div
              style={{
                position: 'fixed',
                top: 0,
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
    </>
  );
};

const VOLC_AUDIO_GEN_KEY_ORDER = ['text', 'ref_no_video', 'ref_video', 'dubbing', 'separate'];
const VOLC_IMAGE_ENHANCE_KEY_ORDER = ['standard', 'professional', 'max'];

const sortKeysByOrder = (keys: string[], order: string[]): string[] =>
  [...keys].sort((a, b) => {
    const ia = order.indexOf(a);
    const ib = order.indexOf(b);
    return (ia === -1 ? order.length : ia) - (ib === -1 ? order.length : ib);
  });

const translateBillingKey = (key: string, tp: any, isEnglish = false, billingRule?: string): string => {
  const translationKeys: Record<string, string> = {
    std: 'billing_key_std',
    pro: 'billing_key_pro',
    fast: 'billing_key_fast',
    standard: 'billing_key_standard',
    professional: 'billing_key_professional',
    max: 'billing_key_max',
    ai: 'billing_key_ai',
    text: billingRule === 'volc_audio_gen' ? 'billing_key_audio_text' : 'billing_key_text',
    image: 'billing_key_image',
    ref: 'billing_key_ref',
    on: 'billing_key_on',
    off: 'billing_key_off',
    yes: 'billing_key_yes',
    no: 'billing_key_no',
    img2img: 'billing_key_img2img',
    ref_1_3: 'billing_key_ref_1_3',
    ref_4_7: 'billing_key_ref_4_7',
    ref_no_video: 'billing_key_ref_no_video',
    ref_video: 'billing_key_ref_video',
    dubbing: 'billing_key_dubbing',
    separate: 'billing_key_separate',
  };
  const delimiter = key.includes(' | ') ? ' | ' : '|';
  return key.split(delimiter)
    .map(part => {
      const rawPart = part.trim();
      const trimmed = rawPart.toLowerCase();
      if (translationKeys[trimmed]) return tp(translationKeys[trimmed]);
      if (isEnglish && CJK_PATTERN.test(rawPart)) return tp('specification', 'Specification');
      return rawPart;
    })
    .join(delimiter);
};

export default ModelMarketplace;
