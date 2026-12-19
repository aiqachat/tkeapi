/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import {
  Button,
  Form,
  Input,
  InputNumber,
  Modal,
  Popover,
  Radio,
  Select,
  Space,
  Switch,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd';
import { DeleteOutlined, QuestionCircleOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { adminRequest as request } from '../../utils/request';
import { fetchActivePlugins } from '../../utils/activePlugins';
import useSettingsStore from '../../store/settings';

const { TextArea } = Input;
const { Text } = Typography;

export const FORWARD_SOURCE = {
  CUSTOM: 0,
  SYSTEM: 1,
  PLUGIN: 2,
} as const;

export const PLUGIN_FORWARD_META: Record<string, { label: string; tabKey: string }> = {
  third_party_forward_rules: { label: '第三方转发规则', tabKey: 'rules' },
  upstream_asset_relay: { label: '火山视频转素材ID', tabKey: 'uar_forward_rules' },
};

export interface ForwardRule {
  id: number;
  name: string;
  rule_type: string;
  category: string;
  config_json: string;
  description?: string;
  eid?: string;
  is_active: number;
  is_system?: number;
  plugin_name?: string;
  has_default?: boolean;
  sort_order: number;
  created_at: string;
}

export const FORWARD_FILTER_ROW_LABEL_STYLE: React.CSSProperties = {
  width: 64,
  flexShrink: 0,
  fontSize: 12,
  fontWeight: 500,
  lineHeight: '22px',
  whiteSpace: 'nowrap',
};

export const getForwardFilterChipStyle = (
  selected: boolean,
  isLight: boolean,
  isMobile = false,
): React.CSSProperties => ({
  padding: isMobile ? '2px 8px' : '1px 7px',
  borderRadius: 8,
  fontSize: isMobile ? 13 : 12,
  lineHeight: '18px',
  fontWeight: selected ? 500 : 400,
  backgroundColor: selected ? (isLight ? '#18181b' : '#f4f4f5') : (isLight ? '#ffffff' : '#141414'),
  color: selected ? (isLight ? '#ffffff' : '#09090b') : (isLight ? '#52525b' : 'rgba(255, 255, 255, 0.72)'),
  border: selected
    ? (isLight ? '1px solid #18181b' : '1px solid #f4f4f5')
    : (isLight ? '1px solid rgba(0, 0, 0, 0.09)' : '1px solid rgba(255, 255, 255, 0.11)'),
  cursor: 'pointer',
  display: 'inline-flex',
  alignItems: 'center',
  gap: 4,
  whiteSpace: 'nowrap',
  transition: 'all 0.15s ease',
  userSelect: 'none',
});

export const buildCopiedForwardRulePayload = (
  record: ForwardRule,
  existing: ForwardRule[],
  copySuffix: string,
) => {
  const existingNames = new Set(existing.map((i) => i.name));
  const stripped = record.name.replace(/\s*\((?:副本|Copy)(?:\s*\d+)?\)$/i, '');
  let name = `${stripped} (${copySuffix})`;
  let c = 2;
  while (existingNames.has(name)) {
    name = `${stripped} (${copySuffix} ${c++})`;
  }
  return {
    name,
    rule_type: record.rule_type,
    category: record.category,
    description: record.description,
    config_json: record.config_json,
    is_active: record.is_active,
    sort_order: record.sort_order,
  };
};

export const sortForwardRulesWithPinned = (
  list: ForwardRule[],
  pinnedIds: number[],
): ForwardRule[] => {
  if (!pinnedIds.length) return list;
  const orderMap = new Map(pinnedIds.map((id, idx) => [id, idx]));
  const pinned: ForwardRule[] = [];
  const rest: ForwardRule[] = [];
  for (const item of list) {
    if (orderMap.has(item.id)) pinned.push(item);
    else rest.push(item);
  }
  if (!pinned.length) return list;
  pinned.sort((a, b) => (orderMap.get(a.id) ?? 0) - (orderMap.get(b.id) ?? 0));
  return [...pinned, ...rest];
};

const RES_MUL_KEYS = ['480p', '540p', '720p', '1080p', '2k', '4k'] as const;
type ResKey = (typeof RES_MUL_KEYS)[number];
const DEFAULT_CASCADE_RES: string[] = ['480p', '720p', '1080p', '2k', '4k'];

export const PRESET_CATEGORIES = ['视频', '图片', '聊天', '音频', '媒体工具', '排序', '向量'] as const;

export const CATEGORY_COLOR_MAP: Record<string, string> = {
  '聊天': 'blue',
  '图片': 'magenta',
  '视频': 'volcano',
  '语音': 'green',
  '音频': 'green',
  '媒体工具': 'orange',
  '向量': 'geekblue',
  '排序': 'gold',
};

const PRESET_IMAGE_RESOLUTIONS = ['1k', '2k', '4k', '1024x1024'] as const;
const PRESET_IMAGE_QUALITIES = ['low', 'medium', 'high', 'auto'] as const;

const filterActiveKeys = <T,>(map?: Record<string, T>, active?: string[]): Record<string, T> | undefined => {
  if (!map || !active) return map;
  const out: Record<string, T> = {};
  for (const k of active) {
    const key = k.trim().toLowerCase();
    if (map[key] !== undefined) out[key] = map[key];
  }
  return Object.keys(out).length ? out : undefined;
};

const ENHANCE_OPTIONS = [
  { value: 'standard', labelKey: 'forward_rules.enhance_standard', fallback: '标准' },
  { value: 'fast', labelKey: 'forward_rules.enhance_fast', fallback: '极速' },
  { value: 'pro', labelKey: 'forward_rules.enhance_pro', fallback: '专业' },
  { value: 'ai', labelKey: 'forward_rules.enhance_ai', fallback: '大模型' },
] as const;

const AI_ENHANCE_RES = new Set<ResKey>(['720p', '1080p', '2k', '4k']);

const SCENE_OPTIONS = [
  { value: 'common', labelKey: 'forward_rules.scene_common', fallback: '通用' },
  { value: 'ugc', labelKey: 'forward_rules.scene_ugc', fallback: 'UGC 短视频' },
  { value: 'short_series', labelKey: 'forward_rules.scene_short_series', fallback: '短剧' },
  { value: 'aigc', labelKey: 'forward_rules.scene_aigc', fallback: 'AIGC' },
  { value: 'old_film', labelKey: 'forward_rules.scene_old_film', fallback: '老片修复' },
] as const;

const BASE_OPTIONS: Record<ResKey, string[]> = {
  '480p': ['480p', '720p'],
  '540p': ['540p', '480p'],
  '720p': ['480p', '720p'],
  '1080p': ['720p', '480p', '1080p'],
  '2k': ['1080p', '720p', '480p'],
  '4k': ['1080p', '720p', '480p'],
};

const getBaseOptions = (k: string): string[] => {
  const key = k.trim().toLowerCase();
  return (BASE_OPTIONS as Record<string, string[]>)[key] || [key, '720p', '480p'];
};

const resHeight = (r?: string): number => {
  const s = (r || '').trim().toLowerCase();
  return s === '4k' ? 2160 : s === '2k' ? 1440 : /^\d+p$/.test(s) ? parseInt(s, 10) : 0;
};
const isDownscaleRes = (target: string, base?: string) => resHeight(target) > 0 && resHeight(base) > resHeight(target);

const ENHANCE_VALUES = new Set<string>(ENHANCE_OPTIONS.map((o) => o.value));
const SCENE_VALUES = new Set<string>(SCENE_OPTIONS.map((o) => o.value));
const PIXEL_SRC_VALUES = new Set<string>(['s1', 's2']);
type SelectOpt = { value: string; label: string };

const isEnhanceValid = (k: string, v: string) =>
  ENHANCE_VALUES.has(v) && (v !== 'ai' || AI_ENHANCE_RES.has(k as ResKey));

const mapResKeys = <T,>(fn: (k: ResKey) => T): Record<string, T> =>
  Object.fromEntries(RES_MUL_KEYS.map((k) => [k, fn(k)]));

const defaultResMul = (): Record<string, number> => mapResKeys(() => 1);
const defaultResPixelSrc = (): Record<string, string> => mapResKeys(() => 's2');
const defaultResEnhance = (): Record<string, string> => mapResKeys(() => 'standard');
const defaultResScene = (): Record<string, string> => mapResKeys(() => 'common');
const defaultResBase = (): Record<string, string> => mapResKeys((k) => BASE_OPTIONS[k][0]);
const defaultResEnhanceEnabled = (): Record<string, boolean> => ({ '480p': true, '540p': true });

const parseResEnhanceEnabled = (raw: unknown): Record<string, boolean> => {
  const out = defaultResEnhanceEnabled();
  if (!raw || typeof raw !== 'object') return out;
  const src = raw as Record<string, unknown>;
  for (const k of ['480p', '540p'] as const) {
    if (src[k] !== undefined) {
      out[k] = Boolean(src[k]);
    }
  }
  return out;
};

const compactResEnhanceEnabled = (raw: Record<string, boolean>): Record<string, boolean> | undefined => {
  const out: Record<string, boolean> = {};
  for (const k of ['480p', '540p'] as const) {
    if (raw[k] === false) {
      out[k] = false;
    }
  }
  return Object.keys(out).length ? out : undefined;
};

const parseStrMap = (
  raw: unknown,
  defaults: () => Record<string, string>,
  valid: Set<string> | ((k: string, v: string) => boolean),
): Record<string, string> => {
  const out = defaults();
  if (!raw || typeof raw !== 'object') return out;
  const src = raw as Record<string, unknown>;
  for (const [rawK, rawV] of Object.entries(src)) {
    const k = rawK.trim().toLowerCase();
    const v = String(rawV ?? '').trim().toLowerCase();
    const ok = typeof valid === 'function' ? valid(k, v) : valid.has(v);
    if (ok) out[k] = v;
  }
  return out;
};

const compactStrMap = (
  raw: Record<string, string>,
  keep: (k: string, v: string) => boolean,
): Record<string, string> | undefined => {
  const out: Record<string, string> = {};
  for (const [rawK, rawV] of Object.entries(raw)) {
    const k = rawK.trim().toLowerCase();
    const v = (rawV || '').trim().toLowerCase();
    if (v && keep(k, v)) out[k] = v;
  }
  return Object.keys(out).length ? out : undefined;
};

const parseResMul = (raw: unknown): Record<string, number> => {
  const out = defaultResMul();
  if (!raw || typeof raw !== 'object') return out;
  const src = raw as Record<string, unknown>;
  for (const [rawK, rawV] of Object.entries(src)) {
    const k = rawK.trim().toLowerCase();
    const v = Number(rawV);
    if (v > 0) out[k] = v;
  }
  return out;
};

const parseResEnhance = (raw: unknown) => parseStrMap(raw, defaultResEnhance, isEnhanceValid);
const parseResPixelSrc = (raw: unknown) => parseStrMap(raw, defaultResPixelSrc, PIXEL_SRC_VALUES);
const parseResScene = (raw: unknown) => parseStrMap(raw, defaultResScene, SCENE_VALUES);
const parseResBase = (raw: unknown) =>
  parseStrMap(raw, defaultResBase, (k, v) => getBaseOptions(k).includes(v));

const compactResPixelSrc = (raw: Record<string, string>) =>
  compactStrMap(raw, (_k, v) => v === 's1');
const compactResEnhance = (raw: Record<string, string>) =>
  compactStrMap(raw, (_k, v) => v !== 'standard');

const compactResScene = (enhance: Record<string, string>, scene: Record<string, string>) =>
  compactStrMap(scene, (k, v) => (enhance[k] || 'standard') === 'standard' && v !== 'common');

const compactResBase = (raw: Record<string, string>) =>
  compactStrMap(raw, (k, v) => (k in BASE_OPTIONS ? v !== getBaseOptions(k)[0] : Boolean(v && v.trim())));

type CascadePresetKey = '2.0' | '2.5';

const LIMITS_3_4: Record<string, number> = { '480p': 560, '540p': 624, '720p': 834, '1080p': 1248, '2k': 1774, '4k': 2494 };
const COMMON_NON_16_9_LIMITS: Record<string, Record<string, number>> = {
  '1:1': { '480p': 640, '540p': 720, '720p': 960, '1080p': 1440, '2k': 2048, '4k': 2880 },
  '3:4': LIMITS_3_4,
  '4:3': LIMITS_3_4,
  '21:9': { '480p': 432, '540p': 472, '720p': 630, '1080p': 946, '2k': 1342, '4k': 1886 },
};
const COMMON_NON_16_9_480_WH: Record<string, string> = {
  '4:3': '752x560',
  '3:4': '560x752',
  '1:1': '640x640',
  '21:9': '992x432',
};

interface CascadeModelPreset {
  crop: { volc: Record<'16:9' | '9:16', string>; tencent?: Record<'16:9' | '9:16', string> };
  transcode480: Record<string, string>;
  resLimit: Record<string, Record<string, number>>;
}

const SEEDANCE_PRESETS: Record<CascadePresetKey, CascadeModelPreset> = {
  '2.0': {
    crop: {
      volc: { '16:9': '2, 6, 862, 490', '9:16': '6, 2, 490, 862' },
      tencent: { '16:9': '0, 5, 864, 491', '9:16': '5, 0, 491, 864' },
    },
    transcode480: { '16:9': '864x496', '9:16': '496x864', ...COMMON_NON_16_9_480_WH },
    resLimit: { '16:9': { '480p': 496 }, '9:16': { '480p': 496 }, ...COMMON_NON_16_9_LIMITS },
  },
  '2.5': {
    crop: { volc: { '16:9': '10, 6, 842, 474', '9:16': '6, 10, 474, 842' } },
    transcode480: { '16:9': '854x480', '9:16': '480x854', ...COMMON_NON_16_9_480_WH },
    resLimit: COMMON_NON_16_9_LIMITS,
  },
};
const PRESET_KEYS = Object.keys(SEEDANCE_PRESETS) as CascadePresetKey[];
const DEFAULT_CASCADE_RATIOS = ['16:9', '9:16', '1:1', '3:4', '4:3', '21:9'];

const isCropManagedRatioRes = (ratio: string, res: string) =>
  (ratio === '16:9' || ratio === '9:16') && res === '720p';

const getPresetLimit = (ratio: string, res: string, preset: CascadePresetKey = '2.0'): number | undefined =>
  SEEDANCE_PRESETS[preset].resLimit[ratio]?.[res];

const buildPresetResLimit = (
  preset: CascadePresetKey,
  resKeys: string[] = DEFAULT_CASCADE_RES,
  ratios: string[] = DEFAULT_CASCADE_RATIOS,
): Record<string, number> => {
  const limits: Record<string, number> = {};
  for (const ratio of ratios) {
    for (const res of resKeys) {
      const lim = getPresetLimit(ratio, res, preset);
      if (lim) limits[`${res}@${ratio}`] = lim;
    }
  }
  return limits;
};

const parseResLimit = (raw: unknown): Record<string, number> =>
  raw && typeof raw === 'object'
    ? Object.fromEntries(
        Object.entries(raw as Record<string, unknown>)
          .map(([k, v]) => [k.trim().toLowerCase(), Number(v)] as const)
          .filter(([, v]) => typeof v === 'number' && Number.isInteger(v) && v > 0),
      )
    : {};

const extractRatiosFromResLimit = (raw: Record<string, unknown>): string[] =>
  Array.from(new Set(Object.keys(raw).map((k) => k.split('@')[1]?.trim().toLowerCase()).filter(Boolean)));

const compactResLimit = (
  raw: unknown,
  activeRes: string[],
  activeRatios: string[],
  opts?: { cropActive?: boolean; skipRes?: Set<string>; transcode480Ratios?: Set<string> },
): Record<string, number> | undefined => {
  if (!raw || typeof raw !== 'object') return undefined;
  const out: Record<string, number> = {};
  const validRes = new Set(activeRes.map((r) => r.trim().toLowerCase()));
  const validRatios = new Set(activeRatios.map((r) => r.trim().toLowerCase()));
  const cropActive = opts?.cropActive ?? true;
  const skipRes = opts?.skipRes;
  const transcode480 = opts?.transcode480Ratios;
  for (const [rawK, rawV] of Object.entries(raw as Record<string, unknown>)) {
    const v = Number(rawV);
    if (!Number.isInteger(v) || v <= 0) continue;
    const k = rawK.trim().toLowerCase();
    if (k.includes('@')) {
      const [res, ratio] = k.split('@');
      if (
        !(cropActive && isCropManagedRatioRes(ratio, res)) &&
        !(res === '480p' && transcode480?.has(ratio)) &&
        !skipRes?.has(res) &&
        validRes.has(res) &&
        validRatios.has(ratio)
      ) {
        out[k] = v;
      }
    } else if (validRes.has(k) && !skipRes?.has(k)) {
      out[k] = v;
    }
  }
  return Object.keys(out).length ? out : undefined;
};

const cropDefault = (
  engine: unknown,
  ratio: '16:9' | '9:16',
  preset: CascadePresetKey = '2.0',
  timing = 'pre',
): string => {
  if (timing === 'post') return ratio === '16:9' ? '1, 0, 1281, 720' : '0, 1, 720, 1281';
  const pair = SEEDANCE_PRESETS[preset].crop;
  return (engine === 'tencent' && pair.tencent ? pair.tencent : pair.volc)[ratio];
};

const DEFAULT_TRANSCODE_480_RATIOS = Object.keys(SEEDANCE_PRESETS['2.0'].transcode480);

const transcode480Default = (ratio: string, preset: CascadePresetKey = '2.0'): string =>
  SEEDANCE_PRESETS[preset].transcode480[ratio] || '';

const defaultTranscode480 = (
  preset: CascadePresetKey = '2.0',
  ratios: string[] = DEFAULT_TRANSCODE_480_RATIOS,
): Record<string, string> =>
  Object.fromEntries(ratios.map((r) => [r, transcode480Default(r, preset)]));

const parseWhInput = (val: unknown): [number, number] | null => {
  if (Array.isArray(val) && val.length === 2) {
    const [w, h] = val.map(Number);
    if (!isNaN(w) && !isNaN(h) && w >= 128 && w <= 4096 && h >= 128 && h <= 4096) {
      return [Math.round(w), Math.round(h)];
    }
  }
  if (typeof val === 'string') {
    const parts = val
      .split(/[xX×*, ;]+/)
      .map((s) => s.trim())
      .filter(Boolean)
      .map(Number);
    if (parts.length === 2 && !parts.some(isNaN) && parts[0] >= 128 && parts[0] <= 4096 && parts[1] >= 128 && parts[1] <= 4096) {
      return [Math.round(parts[0]), Math.round(parts[1])];
    }
  }
  return null;
};

const formatWh = (val: unknown, fallback: string): string => {
  const p = parseWhInput(val);
  return p ? `${p[0]}x${p[1]}` : fallback;
};

const whCanvasKey = (val: unknown): string | null => {
  const p = parseWhInput(val);
  return p ? `${p[0] & ~1}x${p[1] & ~1}` : null;
};

const formatCropCoords = (val: unknown, fallback: string): string => {
  if (Array.isArray(val) && val.length === 4) {
    return val.join(', ');
  }
  if (typeof val === 'string' && val.trim()) {
    return val.trim();
  }
  return fallback;
};

const parseCropCoordsInput = (str: unknown): [number, number, number, number] | null => {
  if (Array.isArray(str) && str.length === 4) {
    const nums = str.map(Number);
    if (!nums.some(isNaN) && nums[2] > nums[0] && nums[3] > nums[1]) {
      return nums as [number, number, number, number];
    }
  }
  if (typeof str === 'string') {
    const parts = str
      .split(/[, ]+/)
      .map((s) => s.trim())
      .filter(Boolean)
      .map(Number);
    if (parts.length === 4 && !parts.some(isNaN) && parts[2] > parts[0] && parts[3] > parts[1]) {
      return parts as [number, number, number, number];
    }
  }
  return null;
};

const cropCanvasKey = (str: unknown): string | null => {
  const c = parseCropCoordsInput(str);
  return c ? `${(c[2] - c[0]) & ~1}x${(c[3] - c[1]) & ~1}` : null;
};

const cascadeEngineOf = (configJson: string): 'volc' | 'tencent' | null => {
  try {
    const config = JSON.parse(configJson || '{}');
    const flag = config?.is_cascade;
    const on = flag === true || flag === 1 || flag === '1' || flag === 'true';
    if (!on) return null;
    return String(config?.cascade_engine || '').toLowerCase() === 'tencent' ? 'tencent' : 'volc';
  } catch {
    return null;
  }
};

export const enhancePluginOf = (item: { name?: string; config_json?: string }): 'volc' | 'tencent' | null => {
  const engine = cascadeEngineOf(item.config_json || '');
  if (engine) return engine;
  if ((item.name || '').includes('MediaKit')) return 'volc';
  try {
    const config = JSON.parse(item.config_json || '{}');
    if (config?.target_type === 'volcengine_media_enhance') return 'volc';
  } catch { /* ignore */ }
  return null;
};

const isVolcNoExpiresConfig = (configJson?: string): boolean => {
  try {
    return JSON.parse(configJson || '{}')?.target_type === 'volcengine_no_expires';
  } catch {
    return false;
  }
};

export const useTranslateForwardCategory = () => {
  const { t } = useTranslation();
  return (cat: string): string => {
    switch (cat) {
      case '视频': return t('forward_rules.cat_video', '视频');
      case '图片': return t('forward_rules.cat_image', '图片');
      case '聊天': return t('forward_rules.cat_chat', '聊天');
      case '音频': return t('forward_rules.cat_audio', '音频');
      case '语音': return t('forward_rules.cat_speech', '语音');
      case '媒体工具': return t('forward_rules.cat_media_tool', '媒体工具');
      case '排序': return t('forward_rules.cat_rerank', '排序');
      case '向量': return t('forward_rules.cat_embedding', '向量');
      default: return cat;
    }
  };
};

export const useForwardRuleEnvironment = () => {
  const [modelTypes, setModelTypes] = useState<{ id: number; name: string }[]>([]);
  const [hasTencentEnhance, setHasTencentEnhance] = useState(false);
  const [hasVolcEnhance, setHasVolcEnhance] = useState(false);
  const [enhancePluginsReady, setEnhancePluginsReady] = useState(false);
  const [tencentCropTemplates, setTencentCropTemplates] = useState<Record<string, number>>({});

  const fetchTencentCropTemplates = async () => {
    try {
      const res: any = await request.get('/plugins/tencent_enhance/tencent-enhance-config');
      if (res?.crop_templates && typeof res.crop_templates === 'object') {
        setTencentCropTemplates(res.crop_templates);
      }
    } catch { /* ignore */ }
  };

  useEffect(() => {
    (request.get('/model-types') as any).then((types: any[]) => {
      setModelTypes((types || []).filter((t: any) => t.is_active === 1));
    }).catch(() => {});
    fetchActivePlugins().then((res) => {
      const active = res?.active_plugins || [];
      const hasTencent = active.some((p: any) => p.name === 'tencent_enhance');
      setHasTencentEnhance(hasTencent);
      if (hasTencent) fetchTencentCropTemplates();
      setHasVolcEnhance(active.some((p: any) => p.name === 'volcengine_enhance'));
    }).catch(() => {}).finally(() => setEnhancePluginsReady(true));
  }, []);

  useEffect(() => {
    if (!hasTencentEnhance) return;
    const onFocus = () => {
      fetchTencentCropTemplates();
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [hasTencentEnhance]);

  const isEnhanceRuleVisible = (item: ForwardRule) => {
    const plugin = enhancePluginOf(item);
    if (!plugin) return true;
    if (!enhancePluginsReady) return false;
    return plugin === 'tencent' ? hasTencentEnhance : hasVolcEnhance;
  };

  const buildUniqueCategories = (rules: ForwardRule[]) =>
    Array.from(new Set([
      ...PRESET_CATEGORIES,
      ...modelTypes.map((mt) => mt.name),
      ...rules.map((r) => r.category),
    ]))
      .filter(Boolean)
      .sort((a, b) => {
        const ia = PRESET_CATEGORIES.indexOf(a as any);
        const ib = PRESET_CATEGORIES.indexOf(b as any);
        return (ia === -1 ? 99 : ia) - (ib === -1 ? 99 : ib) || a.localeCompare(b);
      });

  return {
    hasTencentEnhance,
    hasVolcEnhance,
    enhancePluginsReady,
    tencentCropTemplates,
    isEnhanceRuleVisible,
    buildUniqueCategories,
  };
};

interface TagBatchFieldProps {
  label: React.ReactNode;
  tooltip?: string;
  placeholder: string;
  inputPlaceholder: string;
  tagColor?: string;
  values: string[];
  presets: readonly string[];
  onAdd: (val: string) => void;
  onRemove: (val: string) => void;
}

const TagBatchField: React.FC<TagBatchFieldProps> = ({
  label,
  tooltip,
  placeholder,
  inputPlaceholder,
  tagColor = 'blue',
  values,
  presets,
  onAdd,
  onRemove,
}) => {
  const { t } = useTranslation();
  const availableToAdd = presets.filter(
    (k) => !values.some((x) => x.toLowerCase() === k.toLowerCase())
  );

  return (
    <Form.Item label={label} tooltip={tooltip}>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div>
          {values.length === 0 ? (
            <Text type="secondary" style={{ fontSize: 13 }}>{placeholder}</Text>
          ) : (
            <Space wrap size={[6, 6]}>
              {values.map((v) => (
                <Tag
                  key={v}
                  closable
                  onClose={(e) => {
                    e.preventDefault();
                    onRemove(v);
                  }}
                  color={tagColor}
                  style={{ fontSize: 13, padding: '2px 8px', margin: 0, borderRadius: 4 }}
                >
                  {v}
                </Tag>
              ))}
            </Space>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          {availableToAdd.length > 0 && (
            <>
              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.quick_add', '快捷添加:')}</span>
              {availableToAdd.map((k) => (
                <Tag
                  key={k}
                  style={{ cursor: 'pointer', margin: 0, fontSize: 12 }}
                  onClick={() => onAdd(k)}
                >
                  +{k}
                </Tag>
              ))}
            </>
          )}
          <Input
            size="small"
            placeholder={inputPlaceholder}
            style={{ width: 140, height: 24, fontSize: 12 }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                e.stopPropagation();
              }
            }}
            onPressEnter={(e) => {
              e.preventDefault();
              e.stopPropagation();
              const inputEl = e.currentTarget as HTMLInputElement;
              const val = (inputEl.value || '').trim();
              if (val) {
                onAdd(val);
                inputEl.value = '';
              }
            }}
          />
        </div>
      </div>
    </Form.Item>
  );
};

interface ForwardRuleJsonModalProps {
  open: boolean;
  configJson: string;
  onClose: () => void;
}

export const ForwardRuleJsonModal: React.FC<ForwardRuleJsonModalProps> = ({ open, configJson, onClose }) => {
  const { t } = useTranslation();
  let formatted = configJson;
  try {
    formatted = JSON.stringify(JSON.parse(configJson), null, 2);
  } catch { /* keep raw */ }

  return (
    <Modal
      title={t('forward_rules.json_preview_title', 'JSON 重写拦截协议预览')}
      open={open}
      footer={null}
      onCancel={onClose}
      width={650}
    >
      <pre style={{
        background: '#121212',
        color: '#4af626',
        padding: 16,
        borderRadius: 8,
        border: '1px solid #333',
        overflow: 'auto',
        maxHeight: '60vh',
        fontSize: 13,
      }}>
        {formatted}
      </pre>
    </Modal>
  );
};

interface ForwardRuleEditorModalProps {
  open: boolean;
  editingItem: ForwardRule | null;
  apiBase?: string;
  categories: string[];
  hasVolcEnhance: boolean;
  hasTencentEnhance: boolean;
  enhancePluginsReady: boolean;
  tencentCropTemplates: Record<string, number>;
  isLight: boolean;
  onClose: () => void;
  onSaved: (saved?: ForwardRule, stayOpen?: boolean) => void;
}

export const ForwardRuleEditorModal: React.FC<ForwardRuleEditorModalProps> = ({
  open,
  editingItem,
  apiBase = '/forward-rules',
  categories,
  hasVolcEnhance,
  hasTencentEnhance,
  enhancePluginsReady,
  tencentCropTemplates,
  isLight,
  onClose,
  onSaved,
}) => {
  const { t } = useTranslation();
  const translateCategory = useTranslateForwardCategory();
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const [form] = Form.useForm();
  const category = Form.useWatch('category', form);
  const isVideoCategory = (Array.isArray(category) ? category[0] : category)?.includes('视频');
  const isImageCategory = (Array.isArray(category) ? category[0] : category)?.includes('图片');
  const [activeResKeys, setActiveResKeys] = useState<string[]>([...DEFAULT_CASCADE_RES]);
  const [activeRatios, setActiveRatios] = useState<string[]>([...DEFAULT_CASCADE_RATIOS]);
  const [activeTranscode480Ratios, setActiveTranscode480Ratios] = useState<string[]>([...DEFAULT_TRANSCODE_480_RATIOS]);
  const [activePreset, setActivePreset] = useState<CascadePresetKey>('2.0');
  const [saving, setSaving] = useState(false);

  const SCENE_SELECT: SelectOpt[] = SCENE_OPTIONS.map((o) => ({
    value: o.value,
    label: t(o.labelKey, o.fallback),
  }));
  const enhanceSelectOpts = (k: string): SelectOpt[] =>
    ENHANCE_OPTIONS
      .filter((o) => o.value !== 'ai' || AI_ENHANCE_RES.has(k as ResKey))
      .map((o) => ({ value: o.value, label: t(o.labelKey, o.fallback) }));

  const sectionDividerStyle: React.CSSProperties = {
    paddingBottom: 16,
    marginBottom: 16,
    borderBottom: isLight ? '1px dashed rgba(0,0,0,0.08)' : '1px dashed rgba(255,255,255,0.08)',
  };

  const syncCrop = (nextEngine?: string, force = false) => {
    const engine = nextEngine || form.getFieldValue('cascade_engine') || 'volc';
    const timing = form.getFieldValue('crop_timing') || 'pre';
    const cur169 = form.getFieldValue('crop_16_9');
    const cur916 = form.getFieldValue('crop_9_16');
    const matchPreset = (val: unknown, ratio: '16:9' | '9:16'): CascadePresetKey | null =>
      PRESET_KEYS.find((p) => val === cropDefault('volc', ratio, p) || val === cropDefault('tencent', ratio, p)) || null;
    const p169 = force || !cur169 ? activePreset : matchPreset(cur169, '16:9');
    const p916 = force || !cur916 ? activePreset : matchPreset(cur916, '9:16');
    if (p169) form.setFieldValue('crop_16_9', cropDefault(engine, '16:9', p169, timing));
    if (p916) form.setFieldValue('crop_9_16', cropDefault(engine, '9:16', p916, timing));
  };

  const replaceResLimits = (nextLimits: Record<string, number>, ratios: string[] = activeRatios) => {
    const merged: Record<string, number | undefined> = {};
    const prev = form.getFieldValue('res_limit');
    if (prev && typeof prev === 'object') {
      for (const k of Object.keys(prev)) merged[k] = undefined;
    }
    for (const ratio of ratios) {
      for (const res of activeResKeys) merged[`${res}@${ratio}`] = undefined;
    }
    Object.assign(merged, nextLimits);
    form.setFieldValue('res_limit', merged);
  };

  const applySeedancePreset = (preset: CascadePresetKey) => {
    const engine = form.getFieldValue('cascade_engine') || 'volc';
    const nextRatios = Array.from(new Set([...DEFAULT_CASCADE_RATIOS, ...activeRatios]));
    setActivePreset(preset);
    setActiveTranscode480Ratios([...DEFAULT_TRANSCODE_480_RATIOS]);
    setActiveRatios(nextRatios);
    form.setFieldsValue({
      crop_480p: true,
      crop_16_9: cropDefault(engine, '16:9', preset, form.getFieldValue('crop_timing')),
      crop_9_16: cropDefault(engine, '9:16', preset, form.getFieldValue('crop_timing')),
      transcode_480p: defaultTranscode480(preset),
    });
    replaceResLimits(buildPresetResLimit(preset, activeResKeys, nextRatios), nextRatios);
    message.success(t('forward_rules.preset_applied', { name: `Seedance ${preset}`, defaultValue: `已套用 Seedance ${preset} 官方预设` }));
  };

  const handleAddTranscode480Ratio = (rawRatio: string) => {
    const ratio = rawRatio.trim().toLowerCase();
    if (!ratio || activeTranscode480Ratios.includes(ratio)) return;
    setActiveTranscode480Ratios((prev) => [...prev, ratio]);
    const def = transcode480Default(ratio, activePreset);
    if (def && !form.getFieldValue(['transcode_480p', ratio])) {
      form.setFieldValue(['transcode_480p', ratio], def);
    }
  };

  const handleRemoveTranscode480Ratio = (ratio: string) => {
    setActiveTranscode480Ratios((prev) => prev.filter((r) => r !== ratio));
  };

  const handleAddResKey = (raw: string) => {
    const res = raw.trim().toLowerCase();
    if (!res || activeResKeys.includes(res)) return;
    setActiveResKeys((prev) => [...prev, res]);
    if (!form.getFieldValue(['res_mul', res])) form.setFieldValue(['res_mul', res], 1.0);
    if (!form.getFieldValue(['res_base', res])) form.setFieldValue(['res_base', res], getBaseOptions(res)[0]);
    if (!form.getFieldValue(['res_enhance', res])) form.setFieldValue(['res_enhance', res], 'standard');
    for (const ratio of activeRatios) {
      const key = `${res}@${ratio}`;
      const lim = getPresetLimit(ratio, res, activePreset);
      if (lim && !form.getFieldValue(['res_limit', key])) {
        form.setFieldValue(['res_limit', key], lim);
      }
    }
  };

  const handleRemoveResKey = (k: string) => {
    setActiveResKeys((prev) => prev.filter((item) => item !== k));
  };

  const handleAddRatio = (rawRatio: string) => {
    const ratio = rawRatio.trim().toLowerCase();
    if (!ratio || activeRatios.includes(ratio)) return;
    setActiveRatios((prev) => [...prev, ratio]);
    for (const res of activeResKeys) {
      const key = `${res}@${ratio}`;
      const lim = getPresetLimit(ratio, res, activePreset);
      if (lim && !form.getFieldValue(['res_limit', key])) {
        form.setFieldValue(['res_limit', key], lim);
      }
    }
  };

  const handleRemoveRatio = (ratio: string) => {
    setActiveRatios((prev) => prev.filter((r) => r !== ratio));
  };

  const handleUpdateTag = (field: 'allowed_resolutions' | 'allowed_qualities', action: 'add' | 'remove', val: string) => {
    const norm = val.trim();
    if (!norm) return;
    const cur = (form.getFieldValue(field) as string[] | undefined) || [];
    if (action === 'add') {
      if (!cur.some((x) => x.toLowerCase() === norm.toLowerCase())) {
        form.setFieldValue(field, [...cur, norm]);
      }
    } else {
      form.setFieldValue(field, cur.filter((x) => x.toLowerCase() !== norm.toLowerCase()));
    }
  };

  const initNewForm = () => {
    const initialEngine = hasVolcEnhance || !hasTencentEnhance ? 'volc' : 'tencent';
    setActivePreset('2.0');
    setActiveResKeys([...DEFAULT_CASCADE_RES]);
    setActiveRatios([...DEFAULT_CASCADE_RATIOS]);
    setActiveTranscode480Ratios([...DEFAULT_TRANSCODE_480_RATIOS]);
    form.resetFields();
    form.setFieldsValue({
      category: '视频',
      is_active: true,
      config_json: '{\n  \n}',
      sort_order: 0,
      fast_response: false,
      skip_content_safety: false,
      is_cascade: false,
      image_options: false,
      allowed_resolutions: [],
      allowed_qualities: [],
      max_ref_images: undefined,
      min_pixels: undefined,
      max_pixels: undefined,
      step: 16,
      max_aspect_ratio: 3,
      crop_480p: true,
      crop_timing: 'pre',
      crop_16_9: cropDefault(initialEngine, '16:9', '2.0'),
      crop_9_16: cropDefault(initialEngine, '9:16', '2.0'),
      transcode_480p: defaultTranscode480('2.0'),
      res_mul: defaultResMul(),
      res_pixel_src: defaultResPixelSrc(),
      res_enhance: defaultResEnhance(),
      res_enhance_enabled: defaultResEnhanceEnabled(),
      res_scene: defaultResScene(),
      res_base: defaultResBase(),
      res_limit: buildPresetResLimit('2.0', DEFAULT_CASCADE_RES, DEFAULT_CASCADE_RATIOS),
      res_limit_fallback: 'pro',
      s2_timeout_mins: 20,
      s2_fail_retry_max: 12,
      cascade_engine: initialEngine,
      cascade_token_mode: 'mul',
    });
  };

  const hydrateForm = (item: ForwardRule) => {
    let pollPath = '';
    let isCascade = false;
    let fastResponse = false;
    let skipContentSafety = false;
    let crop480p = true;
    let cropTiming = 'pre';
    let cascadeEngine = 'volc';
    let crop169 = '';
    let crop916 = '';
    let transcode480: Record<string, string> = defaultTranscode480();
    let resolvedTranscode480Ratios: string[] = [...DEFAULT_TRANSCODE_480_RATIOS];
    let resMul = defaultResMul();
    let resPixelSrc = defaultResPixelSrc();
    let resEnhance = defaultResEnhance();
    let resEnhanceEnabled = defaultResEnhanceEnabled();
    let resScene = defaultResScene();
    let resBase = defaultResBase();
    let resLimit: Record<string, number | undefined> = {};
    let resLimitFallback = 'pro';
    let s2TimeoutMins = 20;
    let s2FailRetryMax = 12;
    let cascadeTokenMode = 'mul';
    let configuredRes: string[] = [];
    let imageOptions = false;
    let allowedResolutions: string[] = [];
    let allowedQualities: string[] = [];
    let maxRefImages: number | undefined = undefined;
    let minPixels: number | undefined = undefined;
    let maxPixels: number | undefined = undefined;
    let autoDowngrade = false;
    let step: number | undefined = undefined;
    let maxAspectRatio: number | undefined = undefined;
    try {
      const config = JSON.parse(item.config_json);
      imageOptions = Boolean(config.image_options || config.gpt_options_enabled);
      autoDowngrade = Boolean(config.auto_downgrade);
      if (Array.isArray(config.allowed_resolutions)) {
        allowedResolutions = config.allowed_resolutions.filter(Boolean);
      }
      if (Array.isArray(config.allowed_qualities)) {
        allowedQualities = config.allowed_qualities.filter(Boolean);
      }
      const numCfg = (k: string) => (typeof config[k] === 'number' ? config[k] : undefined);
      maxRefImages = numCfg('max_ref_images');
      minPixels = numCfg('min_pixels');
      maxPixels = numCfg('max_pixels');
      step = numCfg('step');
      maxAspectRatio = numCfg('max_aspect_ratio');
      pollPath = config.poll_path || '';
      isCascade = !!config.is_cascade;
      fastResponse = !!config.fast_response;
      skipContentSafety = !!config.skip_content_safety;
      crop480p = config.crop_480p !== false;
      cascadeEngine = config.cascade_engine === 'tencent' ? 'tencent' : 'volc';
      cropTiming = config.crop_timing === 'post' ? 'post' : 'pre';
      const coords480Map = cropTiming === 'post' ? config.crop_coords_720p : config.crop_coords_480p;
      crop169 = formatCropCoords(coords480Map?.['16:9'], '');
      crop916 = formatCropCoords(coords480Map?.['9:16'], '');
      if (config.transcode_480p && typeof config.transcode_480p === 'object') {
        const customMap: Record<string, string> = {};
        const customRatios: string[] = [];
        for (const [k, v] of Object.entries(config.transcode_480p)) {
          const ratio = k.trim().toLowerCase();
          const formatted = formatWh(v, '');
          if (ratio && formatted) {
            customMap[ratio] = formatted;
            customRatios.push(ratio);
          }
        }
        resolvedTranscode480Ratios = customRatios;
        transcode480 = customMap;
      }
      resMul = parseResMul(config.res_mul);
      resPixelSrc = parseResPixelSrc(config.res_pixel_src);
      if (config.cascade_token_mode === 'pixel') cascadeTokenMode = 'pixel';
      resEnhance = parseResEnhance(config.res_enhance);
      resEnhanceEnabled = parseResEnhanceEnabled(config.res_enhance_enabled);
      resScene = parseResScene(config.res_scene);
      resBase = parseResBase(config.res_base);
      resLimit = parseResLimit(config.res_limit);
      if (['pro', 'standard', 'fast'].includes(config.res_limit_fallback)) {
        resLimitFallback = config.res_limit_fallback;
      }
      if (typeof config.s2_timeout_mins === 'number' && config.s2_timeout_mins > 0) {
        s2TimeoutMins = Math.round(config.s2_timeout_mins);
      }
      if (typeof config.s2_fail_retry_max === 'number' && config.s2_fail_retry_max >= 0) {
        s2FailRetryMax = Math.min(30, Math.max(0, Math.round(config.s2_fail_retry_max)));
      }
      if (config.res_mul && typeof config.res_mul === 'object') {
        configuredRes = Object.keys(config.res_mul)
          .map((k) => k.trim().toLowerCase())
          .filter(Boolean);
      }
    } catch { /* ignore */ }

    const extractedRatios = extractRatiosFromResLimit(resLimit);
    const resolvedRatios = Array.from(new Set([...DEFAULT_CASCADE_RATIOS, ...extractedRatios]));
    const inferredPreset: CascadePresetKey =
      transcode480['16:9'] === SEEDANCE_PRESETS['2.5'].transcode480['16:9'] ||
      crop169 === SEEDANCE_PRESETS['2.5'].crop.volc['16:9']
        ? '2.5'
        : '2.0';
    crop169 = crop169 || cropDefault(cascadeEngine, '16:9', inferredPreset, cropTiming);
    crop916 = crop916 || cropDefault(cascadeEngine, '9:16', inferredPreset, cropTiming);
    const initialResKeys = configuredRes.length > 0 ? configuredRes : [...DEFAULT_CASCADE_RES];

    let formattedConfigJson = item.config_json;
    try {
      formattedConfigJson = JSON.stringify(JSON.parse(item.config_json || '{}'), null, 2);
    } catch { /* keep raw */ }

    setActivePreset(inferredPreset);
    setActiveResKeys(initialResKeys);
    setActiveRatios(resolvedRatios);
    setActiveTranscode480Ratios(resolvedTranscode480Ratios);
    form.resetFields();
    form.setFieldsValue({
      ...item,
      config_json: formattedConfigJson,
      category: item.category || '视频',
      poll_path: pollPath,
      fast_response: !!fastResponse,
      skip_content_safety: skipContentSafety,
      is_cascade: !!isCascade,
      crop_480p: crop480p,
      crop_timing: cropTiming,
      crop_16_9: crop169,
      crop_9_16: crop916,
      transcode_480p: transcode480,
      res_mul: resMul,
      res_pixel_src: resPixelSrc,
      cascade_token_mode: cascadeTokenMode,
      res_enhance: resEnhance,
      res_enhance_enabled: resEnhanceEnabled,
      res_scene: resScene,
      res_base: resBase,
      res_limit: resLimit || {},
      res_limit_fallback: resLimitFallback,
      s2_timeout_mins: s2TimeoutMins,
      s2_fail_retry_max: s2FailRetryMax,
      cascade_engine: cascadeEngine,
      is_active: item.is_active === 1,
      sort_order: item.sort_order || 0,
      image_options: imageOptions,
      allowed_resolutions: allowedResolutions,
      allowed_qualities: allowedQualities,
      max_ref_images: maxRefImages,
      min_pixels: minPixels,
      max_pixels: maxPixels,
      auto_downgrade: autoDowngrade,
      step: step ?? 16,
      max_aspect_ratio: maxAspectRatio ?? 3,
    });
  };

  useEffect(() => {
    if (!open) return;
    if (editingItem) {
      hydrateForm(editingItem);
    } else {
      initNewForm();
    }
  }, [open, editingItem]);

  useEffect(() => {
    if (!enhancePluginsReady || !open) return;
    if (!hasVolcEnhance && !hasTencentEnhance) return;
    const engine = form.getFieldValue('cascade_engine');
    const valid = engine === 'tencent' ? hasTencentEnhance : hasVolcEnhance;
    if (valid) return;
    const next = hasVolcEnhance ? 'volc' : 'tencent';
    form.setFieldValue('cascade_engine', next);
    syncCrop(next);
  }, [enhancePluginsReady, hasVolcEnhance, hasTencentEnhance, open]);

  const handleSave = async (values: any) => {
    setSaving(true);
    try {
      let configObj: any = {};
      try {
        configObj = JSON.parse(values.config_json || '{}');
      } catch {
        message.error(t('forward_rules.invalid_json', '配置内容不是合法的 JSON 格式'));
        return;
      }

      if (values.poll_path) {
        configObj.poll_path = values.poll_path;
      } else {
        delete configObj.poll_path;
      }

      const putOpt = (key: string, val?: Record<string, any>) => {
        if (val) configObj[key] = val;
        else delete configObj[key];
      };
      const cascadeOpen = enhancePluginsReady && values.is_cascade && (hasVolcEnhance || hasTencentEnhance);
      const useTencent = hasTencentEnhance && (values.cascade_engine === 'tencent' || !hasVolcEnhance);
      if (!enhancePluginsReady) {
        // 插件列表未返回前不改写级联字段
      } else if (cascadeOpen) {
        configObj.is_cascade = true;
        configObj.fast_response = true;
        const s2Timeout = Math.round(Number(values.s2_timeout_mins));
        if (Number.isFinite(s2Timeout) && s2Timeout > 0 && s2Timeout !== 20) {
          configObj.s2_timeout_mins = s2Timeout;
        } else {
          delete configObj.s2_timeout_mins;
        }
        const s2FailRetryMax = Math.round(Number(values.s2_fail_retry_max));
        if (Number.isFinite(s2FailRetryMax) && s2FailRetryMax >= 0 && s2FailRetryMax <= 30 && s2FailRetryMax !== 12) {
          configObj.s2_fail_retry_max = s2FailRetryMax;
        } else {
          delete configObj.s2_fail_retry_max;
        }
        configObj.res_mul = filterActiveKeys(parseResMul(values.res_mul), activeResKeys) || {};
        if (values.cascade_token_mode === 'pixel') {
          configObj.cascade_token_mode = 'pixel';
          putOpt('res_pixel_src', filterActiveKeys(compactResPixelSrc(parseResPixelSrc(values.res_pixel_src)), activeResKeys));
        } else {
          delete configObj.cascade_token_mode;
          delete configObj.res_pixel_src;
        }
        const parsedBase = parseResBase(values.res_base);
        const parsedEnhanceEnabled = parseResEnhanceEnabled(values.res_enhance_enabled);
        for (const k of ['480p', '540p'] as const) {
          if (isDownscaleRes(k, parsedBase[k] || getBaseOptions(k)[0])) parsedEnhanceEnabled[k] = true;
        }
        putOpt('res_base', filterActiveKeys(compactResBase(parsedBase), activeResKeys));
        putOpt('res_enhance_enabled', filterActiveKeys(compactResEnhanceEnabled(parsedEnhanceEnabled), activeResKeys));
        const directOutRes = new Set<string>();
        for (const k of ['480p', '540p']) {
          if (parsedEnhanceEnabled[k] === false) directOutRes.add(k);
        }
        const cropActive =
          values.crop_480p !== false &&
          activeResKeys.includes('720p') &&
          (parsedBase['720p'] || '480p') === '480p';
        const transcode480Ratios =
          activeResKeys.includes('480p') &&
          parsedBase['480p'] === '720p'
            ? new Set(activeTranscode480Ratios.map((r) => r.trim().toLowerCase()))
            : undefined;
        putOpt('res_limit', compactResLimit(values.res_limit, activeResKeys, activeRatios, {
          cropActive,
          skipRes: directOutRes,
          transcode480Ratios,
        }));
        if (useTencent) {
          configObj.cascade_engine = 'tencent';
        } else {
          delete configObj.cascade_engine;
          const enhanceMap = parseResEnhance(values.res_enhance);
          const normalKeys = activeResKeys.filter((k) => !isDownscaleRes(k, parsedBase[k] || getBaseOptions(k)[0]));
          const fallbackEnhance = normalKeys.map((k) => enhanceMap[k]).find((v) => v && v !== 'ai') || 'standard';
          for (const k of activeResKeys) {
            if (!normalKeys.includes(k)) enhanceMap[k] = fallbackEnhance;
          }
          putOpt('res_enhance', filterActiveKeys(compactResEnhance(enhanceMap), activeResKeys));
          putOpt('res_scene', filterActiveKeys(compactResScene(enhanceMap, parseResScene(values.res_scene)), normalKeys));
          if (values.res_limit_fallback && values.res_limit_fallback !== 'pro') {
            configObj.res_limit_fallback = values.res_limit_fallback;
          } else {
            delete configObj.res_limit_fallback;
          }
        }
        const timing = values.crop_timing === 'post' ? 'post' : 'pre';
        if (timing === 'post') configObj.crop_timing = 'post';
        else delete configObj.crop_timing;
        const engineName = useTencent ? 'tencent' : 'volc';

        if (values.crop_480p === false) {
          configObj.crop_480p = false;
          delete configObj.crop_coords_480p;
        } else {
          delete configObj.crop_480p;
          const coords169 = parseCropCoordsInput(values.crop_16_9) || parseCropCoordsInput(cropDefault(engineName, '16:9', activePreset, timing));
          const coords916 = parseCropCoordsInput(values.crop_9_16) || parseCropCoordsInput(cropDefault(engineName, '9:16', activePreset, timing));
          const map480: Record<string, number[]> = {};
          if (coords169) map480['16:9'] = coords169;
          if (coords916) map480['9:16'] = coords916;
          if (timing === 'post') configObj.crop_coords_720p = map480;
          else configObj.crop_coords_480p = map480;
        }

        delete configObj.crop_720p;
        if (values.crop_480p === false || timing !== 'post') delete configObj.crop_coords_720p;
        if (timing === 'post') delete configObj.crop_coords_480p;
        const rawTranscode480 = values.transcode_480p || {};
        const mapTranscode480: Record<string, string> = {};
        for (const ratio of activeTranscode480Ratios) {
          const parsed =
            parseWhInput(rawTranscode480[ratio]) ||
            parseWhInput(transcode480Default(ratio, activePreset));
          if (parsed) {
            mapTranscode480[ratio] = `${parsed[0]}x${parsed[1]}`;
          }
        }
        configObj.transcode_480p = mapTranscode480;
      } else {
        delete configObj.is_cascade;
        delete configObj.crop_480p;
        delete configObj.crop_720p;
        delete configObj.crop_timing;
        delete configObj.crop_coords_480p;
        delete configObj.crop_coords_720p;
        delete configObj.transcode_480p;
        delete configObj.res_mul;
        delete configObj.res_pixel_src;
        delete configObj.res_enhance_enabled;
        delete configObj.res_enhance;
        delete configObj.res_scene;
        delete configObj.res_base;
        delete configObj.res_limit;
        delete configObj.res_limit_fallback;
        delete configObj.s2_timeout_mins;
        delete configObj.s2_fail_retry_max;
        delete configObj.cascade_engine;
        delete configObj.cascade_token_mode;
      }

      if (values.fast_response || cascadeOpen) {
        configObj.fast_response = true;
      } else {
        delete configObj.fast_response;
      }

      if (configObj.target_type === 'volcengine_no_expires' && values.skip_content_safety) {
        configObj.skip_content_safety = true;
      } else {
        delete configObj.skip_content_safety;
      }

      if (values.image_options) {
        configObj.image_options = true;
        delete configObj.gpt_options_enabled;
        if (values.auto_downgrade) {
          configObj.auto_downgrade = true;
        } else {
          delete configObj.auto_downgrade;
        }
        const resList = values.allowed_resolutions ?? form.getFieldValue('allowed_resolutions') ?? [];
        if (Array.isArray(resList) && resList.length > 0) {
          configObj.allowed_resolutions = resList;
        } else {
          delete configObj.allowed_resolutions;
        }
        const qualList = values.allowed_qualities ?? form.getFieldValue('allowed_qualities') ?? [];
        if (Array.isArray(qualList) && qualList.length > 0) {
          configObj.allowed_qualities = qualList;
        } else {
          delete configObj.allowed_qualities;
        }
        const numKeys = ['max_ref_images', 'min_pixels', 'max_pixels', 'step', 'max_aspect_ratio'] as const;
        for (const k of numKeys) {
          const val = Number(values[k]);
          if (val > 0) configObj[k] = val;
          else delete configObj[k];
        }
      } else {
        const imageKeys = ['image_options', 'gpt_options_enabled', 'auto_downgrade', 'allowed_resolutions', 'allowed_qualities', 'max_ref_images', 'min_pixels', 'max_pixels', 'step', 'max_aspect_ratio'];
        for (const k of imageKeys) delete configObj[k];
      }

      const payload: Record<string, unknown> = {
        ...values,
        config_json: JSON.stringify(configObj, null, 2),
        category: (Array.isArray(values.category) && values.category.length > 0) ? values.category[0] : (values.category || '视频'),
        is_active: values.is_active ? 1 : 0,
      };
      const formHelperKeys = [
        'poll_path', 'fast_response', 'skip_content_safety', 'is_cascade', 'crop_480p', 'transcode_480p',
        'crop_16_9', 'crop_9_16', 'res_mul', 'res_pixel_src', 'crop_timing', 'res_enhance_enabled', 'res_enhance',
        'res_scene', 'res_base', 'res_limit', 'res_limit_fallback', 's2_timeout_mins',
        's2_fail_retry_max', 'cascade_engine', 'cascade_token_mode',
        'image_options', 'gpt_options_enabled', 'auto_downgrade', 'allowed_resolutions', 'allowed_qualities',
        'max_ref_images', 'min_pixels', 'max_pixels', 'step', 'max_aspect_ratio',
      ];
      for (const k of formHelperKeys) delete payload[k];

      let saved: ForwardRule;
      if (editingItem) {
        saved = (await request.put(`${apiBase}/${editingItem.id}`, payload)) as unknown as ForwardRule;
      } else {
        saved = (await request.post(apiBase, payload)) as unknown as ForwardRule;
      }
      message.success(t('common.success'));
      onSaved(saved, false);
    } catch (e) {
      console.error(e);
    } finally {
      setSaving(false);
    }
  };

  const handleRestoreDefault = () => {
    if (!editingItem) return;
    Modal.confirm({
      title: t('forward_rules.restore_confirm_title', '确认恢复默认？'),
      content: t('forward_rules.restore_confirm_content', '将重置厂商类型、分类、描述与 JSON 配置为系统默认值（保留 EID 与模型绑定），确认继续？'),
      okText: t('common.confirm', '确认'),
      cancelText: t('common.cancel', '取消'),
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          const resp = (await request.post(`/forward-rules/${editingItem.id}/restore-default`)) as unknown as ForwardRule;
          message.success(t('forward_rules.restore_success', '恢复默认成功'));
          hydrateForm(resp);
          onSaved(resp, true);
        } catch (e) {
          console.error(e);
        }
      },
    });
  };

  const isSystemRule = editingItem?.is_system === FORWARD_SOURCE.SYSTEM;
  const canRestoreDefault = Boolean(isSystemRule && editingItem?.has_default);

  return (
    <Modal
      title={editingItem ? t('forward_rules.modal_edit_title', '编辑高级规则') : t('forward_rules.modal_new_title', '新增规则引擎接入')}
      open={open}
      onCancel={onClose}
      width={860}
      footer={
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
          <div>
            {canRestoreDefault && (
              <Button danger onClick={handleRestoreDefault} disabled={saving}>
                {t('forward_rules.btn_restore_default', '恢复默认')}
              </Button>
            )}
          </div>
          <Space>
            <Button onClick={onClose} disabled={saving}>{t('common.cancel', '取消')}</Button>
            <Button type="primary" loading={saving} onClick={() => form.submit()}>{t('common.save', '保存')}</Button>
          </Space>
        </div>
      }
    >
      <Form form={form} layout="vertical" onFinish={handleSave}>
        <Form.Item
          name="name"
          label={t('forward_rules.field_name_label', '规则标识名称 (例如: Anthropic 原生转换)')}
          rules={[{ required: true }]}
          tooltip={isSystemRule ? t('forward_rules.system_name_locked_tip', '内置规则名称锁定，如需改名请先复制') : undefined}
        >
          <Input
            disabled={isSystemRule}
            placeholder={t('forward_rules.field_name_placeholder', '输入此规则的标记名称以便于检索')}
          />
        </Form.Item>

        <Form.Item name="rule_type" label={t('forward_rules.field_rule_type_label', '映射厂商及模式 (类型标识)')} rules={[{ required: true }]}>
          <Input placeholder={t('forward_rules.field_rule_type_placeholder', '如: openai, anthropic, gemini, kling, tencent, minimax, fal, passthrough')} />
        </Form.Item>

        <Form.Item name="category" label={t('forward_rules.field_category_label', '模型分类属类')} rules={[{ required: true }]} initialValue="视频">
          <Radio.Group options={categories.map((c) => ({ value: c, label: translateCategory(c) }))} />
        </Form.Item>

        <Form.Item name="description" label={t('forward_rules.field_description_label', '详细阐述')}>
          <Input.TextArea placeholder={t('forward_rules.field_description_placeholder', '用以描述该规则专门为了对接什么样的通道代理结构')} rows={2} />
        </Form.Item>

        <Form.Item name="sort_order" label={t('forward_rules.col_sort_order', '排序')} initialValue={0} tooltip={t('forward_rules.field_sort_tooltip', '数字越大排在越前面')}>
          <InputNumber min={0} style={{ width: '100%' }} placeholder={t('forward_rules.field_sort_placeholder', '请输入排序值（数字越大越靠前）')} />
        </Form.Item>

        <Form.Item name="poll_path" label={<Space>{t('forward_rules.field_poll_path_label', '异步任务轮询路径 (可选)')} <Popover content={t('forward_rules.field_poll_path_tip', '如果该模型是异步任务且上游查询路径非标准，请在此填写。例如：/v1/tasks/${task_id}')}><QuestionCircleOutlined /></Popover></Space>}>
          <Input placeholder={t('forward_rules.field_poll_path_placeholder', '例如: /v1/tasks/${task_id} 或 /v1/video/generations/${task_id}')} />
        </Form.Item>

        {isVideoCategory && (
          <>
            <Form.Item
              name="fast_response"
              label={
                <Space>
                  {t('forward_rules.field_fast_response_label', '优先快返')}
                  <Popover content={t('forward_rules.field_fast_response_tip', '开启后，视频等异步任务请求将优先快返 200 已受理状态及统一平台任务号（client_task_id），随后在后台独立执行素材转换与上游提交，客户端可立即开始轮询结果；未开启则保持同步等待上游响应后返回。')}>
                    <QuestionCircleOutlined />
                  </Popover>
                </Space>
              }
              valuePropName="checked"
              normalize={(v) => v === true || v === 1}
            >
              <Switch />
            </Form.Item>

            <Form.Item noStyle shouldUpdate={(prev, cur) => prev.config_json !== cur.config_json}>
              {({ getFieldValue }) =>
                isVolcNoExpiresConfig(getFieldValue('config_json')) ? (
                  <Form.Item
                    name="skip_content_safety"
                    label={
                      <Space>
                        {t('forward_rules.field_skip_content_safety_label', '跳过安全审核')}
                        <Popover content={t('forward_rules.field_skip_content_safety_tip', '开启自动传 skip_content_safety: true；关闭剥离该参数。')}>
                          <QuestionCircleOutlined />
                        </Popover>
                      </Space>
                    }
                    valuePropName="checked"
                    normalize={(v) => v === true || v === 1}
                  >
                    <Switch />
                  </Form.Item>
                ) : null
              }
            </Form.Item>

            {(hasVolcEnhance || hasTencentEnhance) && (
              <>
                <Form.Item
                  name="is_cascade"
                  label={<Space>{t('forward_rules.field_is_cascade_label', '级联封装')} <Popover content={t('forward_rules.field_is_cascade_tip', '二阶段级联（阶段二不额外扣费）。成功后按阶段一 tokens×倍率（无 usage 则底座费用×倍率）结算；阶段二完成后自动按序执行抽尾帧与 MOV 转码。')}><QuestionCircleOutlined /></Popover></Space>}
                  valuePropName="checked"
                  normalize={(v) => v === true || v === 1}
                >
                  <Switch
                    onChange={(checked) => {
                      if (checked) {
                        form.setFieldValue('fast_response', true);
                      }
                    }}
                  />
                </Form.Item>

                <Form.Item
                  noStyle
                  shouldUpdate={(prev, cur) =>
                    prev.is_cascade !== cur.is_cascade ||
                    prev.cascade_engine !== cur.cascade_engine ||
                    prev.cascade_token_mode !== cur.cascade_token_mode ||
                    prev.crop_480p !== cur.crop_480p ||
                    prev.crop_timing !== cur.crop_timing ||
                    prev.crop_16_9 !== cur.crop_16_9 ||
                    prev.crop_9_16 !== cur.crop_9_16 ||
                    activeTranscode480Ratios.some((r) => prev?.transcode_480p?.[r] !== cur?.transcode_480p?.[r]) ||
                    activeResKeys.some((k) => prev?.res_enhance?.[k] !== cur?.res_enhance?.[k]) ||
                    activeResKeys.some((k) => prev?.res_base?.[k] !== cur?.res_base?.[k]) ||
                    ['480p', '540p'].some((k) => prev?.res_enhance_enabled?.[k] !== cur?.res_enhance_enabled?.[k])
                  }
                >
                  {({ getFieldValue }) => {
                    if (!getFieldValue('is_cascade')) return null;
                    const isTencent = hasTencentEnhance && (getFieldValue('cascade_engine') === 'tencent' || !hasVolcEnhance);
                    const isPixelMode = getFieldValue('cascade_token_mode') === 'pixel';
                    const availableToAdd = RES_MUL_KEYS.filter((k) => !activeResKeys.includes(k));
                    const isDown = (k: string) => isDownscaleRes(k, getFieldValue(['res_base', k]) || getBaseOptions(k)[0]);
                    const is480Base720 = activeResKeys.includes('480p') && getFieldValue(['res_base', '480p']) === '720p';
                    const is720Base480 = activeResKeys.includes('720p') && (getFieldValue(['res_base', '720p']) || '480p') === '480p';
                    const hasAiEnhance = !isTencent && activeResKeys.some((k) => !isDown(k) && getFieldValue(['res_enhance', k]) === 'ai');
                    const renderTemplateStatusByKey = (key: string | null) => {
                      if (!isTencent) return null;
                      const defId = key ? tencentCropTemplates[key] : null;
                      return defId ? (
                        <Tag color="success" style={{ margin: 0 }}>{t('forward_rules.tpl_created', { key, id: defId, defaultValue: `${key} 已建 (#${defId})` })}</Tag>
                      ) : (
                        <Space size={4}>
                          <Text type="secondary" style={{ fontSize: 12 }}>{t('forward_rules.tpl_not_created', { key: key || t('forward_rules.current_spec', '当前规格'), defaultValue: `${key || '当前规格'}未建` })}</Text>
                          <Button
                            size="small"
                            type="link"
                            href={`/${adminPath}/plugins/tencent_enhance/config#te_config`}
                            target="_blank"
                            rel="noopener noreferrer"
                            style={{ padding: 0, fontSize: 12 }}
                          >
                            {t('forward_rules.tpl_go_create', '去创建')}
                          </Button>
                        </Space>
                      );
                    };
                    const renderRatioAdder = (currentRatios: string[], onAdd: (r: string) => void) => {
                      const available = DEFAULT_CASCADE_RATIOS.filter((r) => !currentRatios.includes(r));
                      return (
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', marginTop: 4 }}>
                          {available.length > 0 && (
                            <>
                              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.quick_add_ratio', '快捷添加比例:')}</span>
                              {available.map((r) => (
                                <Tag key={r} style={{ cursor: 'pointer', margin: 0, fontSize: 12 }} onClick={() => onAdd(r)}>
                                  +{r}
                                </Tag>
                              ))}
                            </>
                          )}
                          <Input
                            size="small"
                            placeholder={t('forward_rules.custom_ratio_placeholder', '+ 自定义比例回车 (如 2:3)')}
                            style={{ width: 160, height: 24, fontSize: 12 }}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') {
                                e.preventDefault();
                                e.stopPropagation();
                              }
                            }}
                            onPressEnter={(e) => {
                              e.preventDefault();
                              e.stopPropagation();
                              const inputEl = e.currentTarget as HTMLInputElement;
                              const val = (inputEl.value || '').trim();
                              if (val) {
                                onAdd(val);
                                inputEl.value = '';
                              }
                            }}
                          />
                        </div>
                      );
                    };
                    return (
                      <>
                        <div style={sectionDividerStyle}>
                          <Form.Item
                            label={<Space>{t('forward_rules.s2_engine_label', '阶段二引擎')} <Popover content={t('forward_rules.s2_engine_tip', '选择阶段二处理引擎（仅显示已启用插件）：火山 MediaKit（默认）或腾讯云媒体处理(MPS)，裁剪、转码、抽尾帧与 MOV 转码均跟随所选引擎。')}><QuestionCircleOutlined /></Popover></Space>}
                            style={{ marginBottom: 12 }}
                          >
                            <Space align="center" size="middle" wrap>
                              <Form.Item
                                name="cascade_engine"
                                noStyle
                                initialValue={hasVolcEnhance ? 'volc' : 'tencent'}
                              >
                                <Radio.Group
                                  buttonStyle="solid"
                                  onChange={(e) => syncCrop(e.target.value)}
                                >
                                  {hasVolcEnhance && <Radio.Button value="volc">{t('forward_rules.engine_volc', '火山 MediaKit')}</Radio.Button>}
                                  {hasTencentEnhance && <Radio.Button value="tencent">{t('forward_rules.engine_tencent', '腾讯云封装')}</Radio.Button>}
                                </Radio.Group>
                              </Form.Item>
                              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                                {isTencent
                                  ? t('forward_rules.engine_tencent_hint', '当前走腾讯云媒体处理(MPS)')
                                  : t('forward_rules.engine_volc_hint', '当前走火山 MediaKit（需配置封装模型与渠道）')}
                              </span>
                            </Space>
                          </Form.Item>
                          <Form.Item
                            label={<Space>{t('forward_rules.s2_retry_label', '阶段二容灾重提')} <Popover content={<div style={{ maxWidth: 340 }}><b>{t('forward_rules.s2_retry_tip_timeout_title', '运行超时')}</b>{t('forward_rules.s2_retry_tip_timeout_body', '：阶段二持续运行超该时长自动废弃并重提（最多 3 次，默认 20 分钟）。')}<br /><b>{t('forward_rules.s2_retry_tip_fail_title', '失败重提')}</b>{t('forward_rules.s2_retry_tip_fail_body', '：欠费/限流/5xx 时自动熔断新请求并按 15s~1h 阶梯退避后台重提，保底等待不小于 20 小时达上限才退款以保阶段一成本（默认 12 次，0=立即退款；日志点「同步」可手动重提）。')}</div>}><QuestionCircleOutlined /></Popover></Space>}
                            style={{ marginBottom: 0 }}
                          >
                            <Space align="center" size="small" wrap>
                              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.s2_timeout_prefix', '运行超时')}</span>
                              <Form.Item name="s2_timeout_mins" noStyle initialValue={20}>
                                <InputNumber min={1} max={180} precision={0} placeholder="20" style={{ width: 76 }} />
                              </Form.Item>
                              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.s2_timeout_suffix', '分钟重提（最多 3 次）')}</span>
                              <span style={{ color: 'var(--border-color)', margin: '0 4px' }}>|</span>
                              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.s2_fail_retry_prefix', '提交失败退避重提')}</span>
                              <Form.Item name="s2_fail_retry_max" noStyle initialValue={12}>
                                <InputNumber min={0} max={30} precision={0} placeholder="12" style={{ width: 76 }} />
                              </Form.Item>
                              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('redemptions.times_unit', '次')}</span>
                            </Space>
                          </Form.Item>
                        </div>

                        <div style={sectionDividerStyle}>
                          <Form.Item
                            label={t('forward_rules.cascade_token_mode', '用量计算')}
                            name="cascade_token_mode"
                            style={{ marginBottom: 8 }}
                          >
                            <Radio.Group
                              onChange={(e) => {
                                if (e.target.value === 'pixel') {
                                  form.setFieldsValue({ res_mul: Object.fromEntries(activeResKeys.map((k) => [k, 1])) });
                                }
                              }}
                            >
                              <Radio.Button value="mul">{t('forward_rules.cascade_token_mul', '倍率放大')}</Radio.Button>
                              <Radio.Button value="pixel">{t('forward_rules.cascade_token_pixel', '按分辨率算 Token')}</Radio.Button>
                            </Radio.Group>
                          </Form.Item>
                          {isPixelMode && (
                            <Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>
                              {t('forward_rules.cascade_token_pixel_hint', '同档用阶段一用量；480p~4K 按官方像素、其余测成片；含视频保底 ⌈2/3·输出⌉，乘倍率。')}
                            </Text>
                          )}
                          <Form.Item
                            label={<Space>{t('forward_rules.cascade_res_config_label', '级联分辨率配置')} <Popover content={<div style={{ maxWidth: 340 }}>{t('forward_rules.cascade_res_config_tip', '按目标分辨率配置计费倍率、阶段一底座及阶段二封装档位（默认标准版；大模型支持 720p/1080p/2k/4k）。480p/540p 关闭「封装开关」则阶段一直出原片，仍按该档倍率计费。')}</div>}><QuestionCircleOutlined /></Popover></Space>}
                            style={{ marginBottom: 0 }}
                          >
                            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                              {activeResKeys.map((k) => {
                                const isDownscale = isDown(k);
                                const hasEnhanceToggle = (k === '480p' || k === '540p') && !isDownscale;
                                const enhanceEnabled = hasEnhanceToggle
                                  ? getFieldValue(['res_enhance_enabled', k]) !== false
                                  : true;
                                const showEnhanceVersion = !isTencent && enhanceEnabled && !isDownscale;
                                return (
                                  <Space key={k} wrap size="middle" align="start">
                                    <Text strong style={{ width: 48, display: 'inline-block', lineHeight: '32px' }}>{k}</Text>
                                    <Form.Item
                                      name={['res_mul', k]}
                                      label={t('forward_rules.res_col_mul', '倍率')}
                                      style={{ marginBottom: 0 }}
                                      rules={[{ required: true }]}
                                    >
                                      <InputNumber min={0.001} step={0.1} precision={3} style={{ width: 88 }} />
                                    </Form.Item>
                                    {isPixelMode && (
                                      <Form.Item
                                        name={['res_pixel_src', k]}
                                        label={t('forward_rules.res_col_pixel_src', 'token 参考')}
                                        style={{ marginBottom: 0 }}
                                        initialValue="s2"
                                      >
                                        <Select
                                          style={{ width: 90 }}
                                          options={[
                                            { value: 's2', label: t('forward_rules.pixel_src_auto', '自动') },
                                            { value: 's1', label: t('forward_rules.pixel_src_s1', '阶段一') },
                                          ]}
                                        />
                                      </Form.Item>
                                    )}
                                    <Form.Item name={['res_base', k]} label={t('forward_rules.res_col_base', '底座')} style={{ marginBottom: 0 }} rules={[{ required: true }]}>
                                      <Select
                                        style={{ width: 96 }}
                                        disabled={getBaseOptions(k).length <= 1}
                                        options={getBaseOptions(k).map((b) => ({ value: b, label: b }))}
                                      />
                                    </Form.Item>
                                    {showEnhanceVersion && (
                                      <>
                                        <Form.Item name={['res_enhance', k]} label={t('forward_rules.res_col_enhance', '封装')} style={{ marginBottom: 0 }}>
                                          <Select style={{ width: 100 }} options={enhanceSelectOpts(k)} />
                                        </Form.Item>
                                        {getFieldValue(['res_enhance', k]) === 'standard' ? (
                                          <Form.Item name={['res_scene', k]} label={t('forward_rules.res_col_scene', '场景')} style={{ marginBottom: 0 }}>
                                            <Select style={{ width: 124 }} options={SCENE_SELECT} />
                                          </Form.Item>
                                        ) : null}
                                      </>
                                    )}
                                    {hasEnhanceToggle && (
                                      <Form.Item
                                        name={['res_enhance_enabled', k]}
                                        label={t('forward_rules.res_col_enhance_toggle', '封装开关')}
                                        valuePropName="checked"
                                        style={{ marginBottom: 0 }}
                                        tooltip={t('forward_rules.res_col_enhance_toggle_tip', '默认开启；关闭后阶段一直出原片不走阶段二，但消耗仍按上方倍率计算')}
                                      >
                                        <Switch checkedChildren={t('forward_rules.switch_on_short', '开')} unCheckedChildren={t('forward_rules.switch_off_short', '关')} />
                                      </Form.Item>
                                    )}
                                    <Tooltip title={t('forward_rules.remove_res_config', '移除此分辨率配置')}>
                                      <Button
                                        type="text"
                                        danger
                                        size="small"
                                        icon={<DeleteOutlined />}
                                        style={{ lineHeight: '32px', height: 32, padding: '0 4px' }}
                                        onClick={() => handleRemoveResKey(k)}
                                      />
                                    </Tooltip>
                                  </Space>
                                );
                              })}
                              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', marginTop: 4 }}>
                                {availableToAdd.length > 0 && (
                                  <>
                                    <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.quick_add_tier', '快捷添加档位:')}</span>
                                    {availableToAdd.map((k) => (
                                      <Tag
                                        key={k}
                                        style={{ cursor: 'pointer', margin: 0, fontSize: 12 }}
                                        onClick={() => handleAddResKey(k)}
                                      >
                                        +{k}
                                      </Tag>
                                    ))}
                                  </>
                                )}
                                <Input
                                  size="small"
                                  placeholder={t('forward_rules.custom_tier_placeholder', '+ 自定义档位回车')}
                                  style={{ width: 140, height: 24, fontSize: 12 }}
                                  onKeyDown={(e) => {
                                    if (e.key === 'Enter') {
                                      e.preventDefault();
                                      e.stopPropagation();
                                    }
                                  }}
                                  onPressEnter={(e) => {
                                    e.preventDefault();
                                    e.stopPropagation();
                                    const inputEl = e.currentTarget as HTMLInputElement;
                                    const val = (inputEl.value || '').trim();
                                    if (val) {
                                      handleAddResKey(val);
                                      inputEl.value = '';
                                    }
                                  }}
                                />
                              </div>
                            </div>
                          </Form.Item>
                        </div>

                        <div style={sectionDividerStyle}>
                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8, marginBottom: is720Base480 || is480Base720 ? 10 : 0 }}>
                            <Space size={6} wrap>
                              <span style={{ fontWeight: 500 }}>{t('forward_rules.canvas_preset_bar', '官方画布预设')}</span>
                              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                                {t('forward_rules.canvas_preset_hint', '同步裁剪、转码与短边（一致档自动关闭）')}
                              </span>
                            </Space>
                            <Space size={6} wrap>
                              {PRESET_KEYS.map((pk) => (
                                <Button
                                  key={pk}
                                  size="small"
                                  type={activePreset === pk ? 'primary' : 'default'}
                                  onClick={() => applySeedancePreset(pk)}
                                >
                                  {t('forward_rules.apply_preset_btn', { name: `Seedance ${pk}`, defaultValue: `套用 Seedance ${pk}` })}
                                </Button>
                              ))}
                            </Space>
                          </div>
                          {is720Base480 && (
                            <>
                              <Form.Item
                                label={
                                  <Space>
                                    {t('forward_rules.crop_720_480_label', '720p←480p 裁剪')}
                                    <Popover content={<div style={{ maxWidth: 320 }}>{t('forward_rules.crop_720_480_tip_1', '720p 底座为 480p（16:9/9:16）时，封装前居中裁剪（X1,Y1,X2,Y2）。')}<br /><b>2.0</b>：火山 <code>2, 6, 862, 490</code>｜腾讯 <code>0, 5, 864, 491</code><br /><b>2.5</b>：<code>10, 6, 842, 474</code> (16:9)｜<code>6, 10, 474, 842</code> (9:16)</div>}>
                                      <QuestionCircleOutlined />
                                    </Popover>
                                  </Space>
                                }
                                style={{ marginBottom: getFieldValue('crop_480p') !== false ? 10 : (is480Base720 ? 12 : 0) }}
                              >
                                <Form.Item name="crop_480p" valuePropName="checked" initialValue={true} noStyle>
                                  <Switch />
                                </Form.Item>
                              </Form.Item>
                              {getFieldValue('crop_480p') !== false && (
                                <Form.Item name="crop_timing" label="裁剪时机" initialValue="pre">
                                  <Radio.Group buttonStyle="solid" onChange={() => syncCrop(undefined, true)}>
                                    <Radio.Button value="pre">封装前 (480p)</Radio.Button>
                                    <Radio.Button value="post">封装后 (720p)</Radio.Button>
                                  </Radio.Group>
                                </Form.Item>
                              )}
                              {getFieldValue('crop_480p') !== false && (
                                <div style={{ display: 'flex', flexWrap: 'wrap', gap: '8px 20px', marginBottom: is480Base720 ? 14 : 0 }}>
                                  {(['16:9', '9:16'] as const).map((ratio) => {
                                    const field = ratio === '16:9' ? 'crop_16_9' : 'crop_9_16';
                                    return (
                                      <Space key={ratio} align="center" size={6}>
                                        <Tag color="cyan" style={{ fontSize: 12, padding: '1px 8px', fontWeight: 600, minWidth: 46, textAlign: 'center', margin: 0 }}>{ratio}</Tag>
                                        <Form.Item name={field} noStyle>
                                          <Input style={{ width: 170 }} placeholder={cropDefault(getFieldValue('cascade_engine'), ratio, activePreset, getFieldValue('crop_timing'))} />
                                        </Form.Item>
                                        {renderTemplateStatusByKey(cropCanvasKey(getFieldValue(field) || cropDefault('tencent', ratio, activePreset, getFieldValue('crop_timing'))))}
                                      </Space>
                                    );
                                  })}
                                </div>
                              )}
                            </>
                          )}

                          {is480Base720 && (
                            <div style={is720Base480 ? { paddingTop: 10, borderTop: '1px dashed var(--border-color, #f0f0f0)' } : undefined}>
                              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8, marginBottom: 8 }}>
                                <Space size={6} wrap>
                                  <span style={{ fontWeight: 500 }}>{t('forward_rules.transcode_480_label', '480p←720p 转码目标宽高 (宽×高)')}</span>
                                  <Popover content={<div style={{ maxWidth: 320 }}>{t('forward_rules.transcode_480_tip_1', '480p 底座为 720p 时直接按宽×高转码（免短边）；未配比例回退封装。')}<br /><b>2.0</b> <code>864x496</code>｜<b>2.5</b> <code>854x480</code>（16:9）；其余共用 <code>752x560 / 640x640 / 992x432</code></div>}>
                                    <QuestionCircleOutlined style={{ color: 'var(--text-secondary)', cursor: 'help' }} />
                                  </Popover>
                                </Space>
                              </div>
                              <div style={{ display: 'flex', flexWrap: 'wrap', gap: '8px 16px' }}>
                                {activeTranscode480Ratios.map((ratio) => {
                                  const defVal = transcode480Default(ratio, activePreset);
                                  const curVal = getFieldValue(['transcode_480p', ratio]) || defVal;
                                  return (
                                    <Space key={ratio} align="center" size={6}>
                                      <Tag color="cyan" style={{ fontSize: 12, padding: '1px 8px', fontWeight: 600, minWidth: 46, textAlign: 'center', margin: 0 }}>
                                        {ratio}
                                      </Tag>
                                      <Form.Item name={['transcode_480p', ratio]} noStyle>
                                        <Input style={{ width: 112 }} placeholder={defVal || t('forward_rules.wh_placeholder', '宽x高 (如 864x496)')} />
                                      </Form.Item>
                                      {renderTemplateStatusByKey(whCanvasKey(curVal))}
                                      <Tooltip title={t('forward_rules.remove_transcode_wh', { ratio, defaultValue: `移除 ${ratio} 转码宽高（移除后该比例回退 480p 封装增强）` })}>
                                        <Button
                                          type="text"
                                          danger
                                          size="small"
                                          icon={<DeleteOutlined />}
                                          style={{ padding: '0 4px' }}
                                          onClick={() => handleRemoveTranscode480Ratio(ratio)}
                                        />
                                      </Tooltip>
                                    </Space>
                                  );
                                })}
                              </div>
                              {renderRatioAdder(activeTranscode480Ratios, handleAddTranscode480Ratio)}
                            </div>
                          )}
                        </div>

                        <div style={sectionDividerStyle}>
                          <Form.Item
                            label={
                              <Space size="middle" style={{ width: '100%', justifyContent: 'space-between' }}>
                                <Space>
                                  {t('forward_rules.short_edge_limit_label', '比例短边限制')}
                                  <Popover
                                    content={
                                      <div style={{ maxWidth: 340 }}>
                                        <div>{t('forward_rules.short_edge_limit_tip_1', '填值按短边输出，留空走原生标准分辨率（一致档免填，不触发大模型回退）。')}</div>
                                        <div style={{ marginTop: 4 }}>
                                          <b>{t('forward_rules.note_prefix', '注：')}</b>{t('forward_rules.short_edge_limit_tip_2', '裁剪/转码托管及直出档自动免设。')}
                                        </div>
                                        <div style={{ marginTop: 6, paddingTop: 6, borderTop: '1px dashed var(--border-color, #e8e8e8)' }}>
                                          {t('forward_rules.official_pixel_ref', '官方像素对照：')}
                                          <a
                                            href="https://console.volcengine.com/ark/region:cn-beijing/tokenCalculator"
                                            target="_blank"
                                            rel="noopener noreferrer"
                                          >
                                            {t('forward_rules.volc_ark_calculator', '火山方舟 Token 计算器')}
                                          </a>
                                        </div>
                                      </div>
                                    }
                                  >
                                    <QuestionCircleOutlined />
                                  </Popover>
                                </Space>
                                <Button
                                  type="link"
                                  size="small"
                                  danger
                                  style={{ padding: '0 4px', fontSize: 12 }}
                                  onClick={() => replaceResLimits({})}
                                >
                                  {t('forward_rules.clear_all_limits', '清空')}
                                </Button>
                              </Space>
                            }
                            style={{ marginBottom: 0 }}
                          >
                            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                              {activeRatios.map((ratio) => (
                                <Space key={ratio} wrap size="middle" align="center" style={{ padding: '2px 0' }}>
                                  <Tag color="cyan" style={{ fontSize: 13, padding: '2px 8px', fontWeight: 600, minWidth: 46, textAlign: 'center' }}>
                                    {ratio}
                                  </Tag>
                                  {activeResKeys.map((res) => {
                                    const isDirectOut =
                                      (res === '480p' || res === '540p') &&
                                      !isDown(res) &&
                                      getFieldValue(['res_enhance_enabled', res]) === false;
                                    const isCropManaged =
                                      is720Base480 &&
                                      getFieldValue('crop_480p') !== false &&
                                      isCropManagedRatioRes(ratio, res);
                                    const isTranscodeManaged =
                                      res === '480p' &&
                                      is480Base720 &&
                                      activeTranscode480Ratios.includes(ratio) &&
                                      Boolean(parseWhInput(getFieldValue(['transcode_480p', ratio]) || transcode480Default(ratio, activePreset)));
                                    const managedPlaceholder = isDirectOut
                                      ? t('forward_rules.direct_out_managed', '直出免设')
                                      : isCropManaged
                                        ? t('forward_rules.crop_managed', '裁剪托管')
                                        : isTranscodeManaged
                                          ? t('forward_rules.transcode_managed', '转码托管')
                                          : null;
                                    const presetVal = getPresetLimit(ratio, res, activePreset);
                                    if (managedPlaceholder) {
                                      return (
                                        <Form.Item
                                          key={res}
                                          label={<span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{res}</span>}
                                          style={{ marginBottom: 0 }}
                                        >
                                          <Input
                                            disabled
                                            value=""
                                            placeholder={managedPlaceholder}
                                            style={{ width: 90 }}
                                          />
                                        </Form.Item>
                                      );
                                    }
                                    return (
                                      <Form.Item
                                        key={res}
                                        name={['res_limit', `${res}@${ratio}`]}
                                        label={<span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{res}</span>}
                                        style={{ marginBottom: 0 }}
                                      >
                                        <InputNumber
                                          min={128}
                                          max={4320}
                                          step={10}
                                          placeholder={presetVal ? t('forward_rules.off_with_preset', { val: presetVal, defaultValue: `关闭(${presetVal})` }) : t('redemptions.switch_off', '关闭')}
                                          style={{ width: 90 }}
                                        />
                                      </Form.Item>
                                    );
                                  })}
                                  <Tooltip title={t('forward_rules.remove_ratio_config', { ratio, defaultValue: `移除 ${ratio} 比例配置` })}>
                                    <Button
                                      type="text"
                                      danger
                                      size="small"
                                      icon={<DeleteOutlined />}
                                      onClick={() => handleRemoveRatio(ratio)}
                                    />
                                  </Tooltip>
                                </Space>
                              ))}
                              {renderRatioAdder(activeRatios, handleAddRatio)}
                            </div>
                          </Form.Item>
                          {hasAiEnhance && (
                            <div style={{ marginTop: 12, paddingTop: 10, borderTop: '1px dashed var(--border-color, #f0f0f0)' }}>
                              <Form.Item
                                label={<Space>{t('forward_rules.ai_fallback_tier_label', '大模型短边回退档位')} <Popover content={t('forward_rules.ai_fallback_tier_tip', '大模型封装(vve-gt)仅支持固定预设档位，不支持自定义短边像素；当命中短边限制时自动切换至此档位（极速版短边上限 2160，专业/标准版 4320）。')}><QuestionCircleOutlined /></Popover></Space>}
                                style={{ marginBottom: 0 }}
                              >
                                <Space align="center" size="middle" wrap>
                                  <Form.Item name="res_limit_fallback" noStyle initialValue="pro">
                                    <Select
                                      style={{ width: 320 }}
                                      options={[
                                        { value: 'pro', label: t('forward_rules.ai_fallback_pro', '专业版 (pro) [推荐 - 画质最高 / 上限 4320]') },
                                        { value: 'standard', label: t('forward_rules.ai_fallback_standard', '标准版 (standard) [均衡性价比 / 上限 4320]') },
                                        { value: 'fast', label: t('forward_rules.ai_fallback_fast', '极速版 (fast) [耗时最短 / 上限 2160]') },
                                      ]}
                                    />
                                  </Form.Item>
                                  <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                                    {t('forward_rules.ai_fallback_hint', '大模型(vve-gt)遇短边限制时自动回退至此档位')}
                                  </span>
                                </Space>
                              </Form.Item>
                            </div>
                          )}
                        </div>
                      </>
                    );
                  }}
                </Form.Item>
              </>
            )}
          </>
        )}

        {isImageCategory && (
          <>
            <Form.Item
              name="image_options"
              label={
                <Space>
                  {t('forward_rules.image_spec_label', '图片模型规格设置')}
                  <Popover content={t('forward_rules.image_spec_tip', '开启后，可对该规则转发的图片模型进行分辨率、画质白名单约束及参考图数量限制；未开启则默认不限制，透传所有请求。')}>
                    <QuestionCircleOutlined />
                  </Popover>
                </Space>
              }
              valuePropName="checked"
            >
              <Switch />
            </Form.Item>

            <Form.Item
              noStyle
              shouldUpdate={(prev, cur) =>
                prev.image_options !== cur.image_options ||
                prev.allowed_resolutions !== cur.allowed_resolutions ||
                prev.allowed_qualities !== cur.allowed_qualities ||
                prev.min_pixels !== cur.min_pixels ||
                prev.max_pixels !== cur.max_pixels ||
                prev.auto_downgrade !== cur.auto_downgrade ||
                prev.step !== cur.step ||
                prev.max_aspect_ratio !== cur.max_aspect_ratio
              }
            >
              {({ getFieldValue }) => {
                if (!getFieldValue('image_options')) return null;
                const curResolutions = (getFieldValue('allowed_resolutions') as string[] | undefined) || [];
                const curQualities = (getFieldValue('allowed_qualities') as string[] | undefined) || [];
                return (
                  <div style={sectionDividerStyle}>
                    <div style={{ marginBottom: 14, display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                      <span style={{ fontSize: 13, fontWeight: 500, color: 'var(--text-primary)' }}>{t('forward_rules.spec_quick_tpl_label', '规格快捷模版:')}</span>
                      <Tag
                        color="blue"
                        style={{ cursor: 'pointer', padding: '2px 10px', borderRadius: 4, fontSize: 12, margin: 0 }}
                        onClick={() => {
                          form.setFieldsValue({
                            allowed_resolutions: ['1024x1024'],
                            allowed_qualities: ['low'],
                            min_pixels: 0.5,
                            max_pixels: 1.6,
                            auto_downgrade: true,
                            step: 16,
                            max_aspect_ratio: 3,
                            max_ref_images: 5,
                          });
                        }}
                      >
                        {t('forward_rules.spec_quick_1k_tpl', '⚡ 一键套用 1K 标准模版 (1024x1024 / low / 限5张参考图 / 开启超限自动降级)')}
                      </Tag>
                    </div>

                    <TagBatchField
                      label={
                        <Space>
                          {t('forward_rules.supported_resolutions_label', '支持的分辨率 / 画幅')}
                          <Popover content={<div style={{ maxWidth: 320 }}>{t('forward_rules.supported_resolutions_tip_1', '同时兼容 size 与 resolution 字段。')}<br />• <b>{t('forward_rules.whitelist_match', '白名单匹配')}</b>{t('forward_rules.supported_resolutions_tip_2', '：支持 1k/2k/4k 档位与 1024x1024 等任意分辨率，请求不在列表中则直接抛错拦截；')}<br />• <b>{t('forward_rules.unset', '未设置')}</b>{t('forward_rules.supported_resolutions_tip_3', '：默认不限制，放行所有分辨率。')}</div>}>
                            <QuestionCircleOutlined />
                          </Popover>
                        </Space>
                      }
                      tooltip={t('forward_rules.tag_batch_res_tooltip', '点击快捷标签快速添加，或输入自定义档位回车添加；点击标签上的 × 即可快速移除')}
                      placeholder={t('forward_rules.res_unset_placeholder', '未设置，默认不限制（放行所有分辨率）')}
                      inputPlaceholder={t('forward_rules.custom_tier_placeholder', '+ 自定义档位回车')}
                      tagColor="blue"
                      values={curResolutions}
                      presets={PRESET_IMAGE_RESOLUTIONS}
                      onAdd={(val) => handleUpdateTag('allowed_resolutions', 'add', val)}
                      onRemove={(val) => handleUpdateTag('allowed_resolutions', 'remove', val)}
                    />

                    <Form.Item
                      label={
                        <Space>
                          {t('forward_rules.pixel_range_label', '总像素取值范围')}
                          <Popover content={<div style={{ maxWidth: 320 }}>{t('forward_rules.pixel_range_tip_1', '对生图宽高乘积（W × H）的百万像素范围限制。')}<br />• <b>{t('forward_rules.pixel_range_tip_2_title', '按档位一键设定')}</b>{t('forward_rules.pixel_range_tip_2_body', '：点击上方 1K/2K/4K 快捷标签，自动填充官方标准上下限；')}<br />• <b>{t('forward_rules.pixel_range_tip_3_title', '自动放行各比例')}</b>{t('forward_rules.pixel_range_tip_3_body', '：只要请求的宽高像素落在区间内，16:9、9:16、4:3、1:1 等任意画幅直接放行；')}<br />• <b>{t('forward_rules.leave_blank', '留空')}</b>{t('forward_rules.pixel_range_tip_4_body', '：默认不限制总像素。')}</div>}>
                            <QuestionCircleOutlined />
                          </Popover>
                        </Space>
                      }
                      tooltip={t('forward_rules.pixel_range_tooltip', '点击下方快捷档位可一键填入官方标准像素范围（单位：百万像素），自动放行该档位下的所有横竖画幅比例')}
                    >
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                        <Space wrap size={[6, 6]}>
                          <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.quick_tiers_label', '快捷档位:')}</span>
                          <Tag
                            style={{ cursor: 'pointer', margin: 0, fontSize: 12 }}
                            color="blue"
                            onClick={() => form.setFieldsValue({ min_pixels: 0.5, max_pixels: 1.6 })}
                          >
                            {t('forward_rules.range_1k', '1k 范围')}
                          </Tag>
                          <Tag
                            style={{ cursor: 'pointer', margin: 0, fontSize: 12 }}
                            color="geekblue"
                            onClick={() => form.setFieldsValue({ min_pixels: 0.5, max_pixels: 4.62 })}
                          >
                            {t('forward_rules.range_2k', '2k 范围')}
                          </Tag>
                          <Tag
                            style={{ cursor: 'pointer', margin: 0, fontSize: 12 }}
                            color="purple"
                            onClick={() => form.setFieldsValue({ min_pixels: 0.5, max_pixels: 8.5 })}
                          >
                            {t('forward_rules.range_4k', '4k 范围')}
                          </Tag>
                          <Tag
                            style={{ cursor: 'pointer', margin: 0, fontSize: 12 }}
                            onClick={() => form.setFieldsValue({ min_pixels: undefined, max_pixels: undefined })}
                          >
                            {t('forward_rules.clear_limit', '清空限制')}
                          </Tag>
                        </Space>

                        <Space align="center" size="small">
                          <Form.Item name="min_pixels" noStyle>
                            <InputNumber
                              min={0.01}
                              max={100}
                              step={0.1}
                              placeholder={t('forward_rules.min_pixels_placeholder', '最小 (如 0.5)')}
                              style={{ width: 140 }}
                            />
                          </Form.Item>
                          <span style={{ color: 'var(--text-secondary)' }}>~</span>
                          <Form.Item name="max_pixels" noStyle>
                            <InputNumber
                              min={0.01}
                              max={100}
                              step={0.1}
                              placeholder={t('forward_rules.max_pixels_placeholder', '最大 (如 1.6)')}
                              style={{ width: 140 }}
                            />
                          </Form.Item>
                          <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.megapixels_unit', '百万像素')}</span>
                        </Space>

                        <Space align="center" size="middle" style={{ marginTop: 2 }}>
                          <Space align="center" size={4}>
                            <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.step_divisible_label', '步长整除:')}</span>
                            <Form.Item name="step" noStyle>
                              <InputNumber
                                min={0}
                                max={128}
                                placeholder={t('forward_rules.default_16', '默认 16')}
                                style={{ width: 95 }}
                              />
                            </Form.Item>
                            <Popover content={t('forward_rules.step_divisible_tip', '图片宽度和高度必须能被此数值整除。主流扩散模型（GPT / SD / 火山）通用硬性要求为 16；填 0 或留空按默认 16 校验。')}>
                              <QuestionCircleOutlined style={{ fontSize: 12, color: 'var(--text-secondary)', cursor: 'pointer' }} />
                            </Popover>
                          </Space>

                          <span style={{ color: 'var(--border-color, #d9d9d9)' }}>|</span>

                          <Space align="center" size={4}>
                            <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{t('forward_rules.max_aspect_ratio_label', '最大长宽比:')}</span>
                            <Form.Item name="max_aspect_ratio" noStyle>
                              <InputNumber
                                min={1}
                                max={64}
                                placeholder={t('forward_rules.default_3', '默认 3')}
                                style={{ width: 95 }}
                              />
                            </Form.Item>
                            <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>: 1</span>
                            <Popover content={t('forward_rules.max_aspect_ratio_tip', '长边与短边的最大允许倍数。默认 3（即 [1/3, 3]，OpenAI 官方规范）；火山方舟等超宽全景图模型可配置为 16（即 [1/16, 16]）。')}>
                              <QuestionCircleOutlined style={{ fontSize: 12, color: 'var(--text-secondary)', cursor: 'pointer' }} />
                            </Popover>
                          </Space>
                        </Space>
                      </div>
                    </Form.Item>

                    <Form.Item
                      name="auto_downgrade"
                      valuePropName="checked"
                      label={
                        <Space>
                          {t('forward_rules.auto_downgrade_label', '超限参数自动降级兜底')}
                          <Popover content={
                            <div style={{ maxWidth: 320 }}>
                              {t('forward_rules.auto_downgrade_tip_intro', '开启后，请求参数超出规格时不报 400 错误，由网关自动原地降级适配：')}
                              <br />1. <strong>{t('forward_rules.auto_downgrade_tip_res_title', '分辨率')}</strong>{t('forward_rules.auto_downgrade_tip_res_body', '：未传自动按 1024x1024，超限等比例降级至 1K；')}
                              <br />2. <strong>{t('forward_rules.auto_downgrade_tip_qual_title', '画质')}</strong>{t('forward_rules.auto_downgrade_tip_qual_body', '：传入非白名单画质或未传时，自动兜底修正为允许的画质（如 low）；')}
                              <br />3. <strong>{t('forward_rules.auto_downgrade_tip_ref_title', '参考图')}</strong>{t('forward_rules.auto_downgrade_tip_ref_body', '：传入图片数超过上限（如 5 张）时，自动截取前 N 张，超出部分丢弃不传上游。')}
                              <br />{t('forward_rules.auto_downgrade_tip_off', '未开启时则严格按规则规格返回 400 拦截。')}
                            </div>
                          }>
                            <QuestionCircleOutlined />
                          </Popover>
                        </Space>
                      }
                    >
                      <Switch />
                    </Form.Item>

                    <TagBatchField
                      label={
                        <Space>
                          {t('forward_rules.supported_qualities_label', '支持的画质')}
                          <Popover content={t('forward_rules.supported_qualities_tip', '限制允许传入的 quality 参数（如 low, medium, high, auto 等）。不在列表中的画质将直接抛错拦截；未设置默认不限制。')}>
                            <QuestionCircleOutlined />
                          </Popover>
                        </Space>
                      }
                      tooltip={t('forward_rules.tag_batch_qual_tooltip', '点击快捷标签快速添加，或输入自定义画质回车添加；点击标签上的 × 即可快速移除')}
                      placeholder={t('forward_rules.qual_unset_placeholder', '未设置，默认不限制（允许所有画质）')}
                      inputPlaceholder={t('forward_rules.custom_qual_placeholder', '+ 自定义画质回车')}
                      tagColor="purple"
                      values={curQualities}
                      presets={PRESET_IMAGE_QUALITIES}
                      onAdd={(val) => handleUpdateTag('allowed_qualities', 'add', val)}
                      onRemove={(val) => handleUpdateTag('allowed_qualities', 'remove', val)}
                    />

                    <Form.Item
                      name="max_ref_images"
                      label={
                        <Space>
                          {t('forward_rules.max_ref_images_label', '参考图数量限制')}
                          <Popover content={t('forward_rules.max_ref_images_tip', '设置允许传入的最大参考图片张数。请求提交图片数超出时将在本地直接拦截 400，避免无效下载与成本消耗；留空或 0 为不限制。')}>
                            <QuestionCircleOutlined />
                          </Popover>
                        </Space>
                      }
                      tooltip={t('forward_rules.max_ref_images_tooltip', '留空或填 0 表示不限制参考图数量')}
                    >
                      <InputNumber min={0} max={100} style={{ width: 150 }} placeholder={t('forward_rules.default_unlimited', '默认不限制')} addonAfter={t('forward_rules.image_unit', '张')} />
                    </Form.Item>
                  </div>
                );
              }}
            </Form.Item>
          </>
        )}

        <Form.Item name="config_json" label={t('forward_rules.config_json_label', 'JSON 引擎路由协议参数配置 (核心)')} rules={[{ required: true }]}>
          <TextArea
            style={{ fontFamily: 'monospace', fontSize: 13, background: '#1e1e1e', color: '#d4d4d4', padding: 12 }}
            rows={10}
            placeholder={'{\n  "target_type": "minimax_video",\n  "path_rewrites": [\n    {"old": "/v1/video/generations", "new": "/minimax/v2/video_generation/tpl-3"}\n  ],\n  "auth_type": "bearer",\n  "poll_path": "/minimax/query/${task_id}"\n}'}
          />
        </Form.Item>

        <Form.Item name="is_active" label={t('common.status')} valuePropName="checked">
          <Switch />
        </Form.Item>
      </Form>
    </Modal>
  );
};

export const ForwardRuleNameTag: React.FC<{
  name: string;
  isNew?: boolean;
  badgeText?: string;
}> = ({ name, isNew, badgeText = '新' }) => (
  <span>
    <Text strong>{name}</Text>
    {isNew && (
      <Tag
        color="success"
        style={{ marginLeft: 6, marginInlineEnd: 0, fontSize: 11, lineHeight: '18px', padding: '0 5px' }}
      >
        {badgeText}
      </Tag>
    )}
  </span>
);

interface ForwardRuleFilterBarProps {
  isLight: boolean;
  isMobile?: boolean;
  categories: string[];
  categoryFilter: string;
  onCategoryChange: (val: string) => void;
  types: string[];
  typeFilter: string;
  onTypeChange: (val: string) => void;
  topRow?: React.ReactNode;
  style?: React.CSSProperties;
}

export const ForwardRuleFilterBar: React.FC<ForwardRuleFilterBarProps> = ({
  isLight,
  isMobile = false,
  categories,
  categoryFilter,
  onCategoryChange,
  types,
  typeFilter,
  onTypeChange,
  topRow,
  style,
}) => {
  const { t } = useTranslation();
  const translateCategory = useTranslateForwardCategory();
  const chipStyle = (selected: boolean) => getForwardFilterChipStyle(selected, isLight, isMobile);

  return (
    <div
      style={{
        backgroundColor: isLight ? 'rgba(0, 0, 0, 0.025)' : 'rgba(255, 255, 255, 0.03)',
        padding: '6px 10px',
        borderRadius: 8,
        border: isLight ? '1px solid rgba(0, 0, 0, 0.07)' : '1px solid rgba(255, 255, 255, 0.08)',
        display: 'flex',
        flexDirection: 'column',
        gap: 4,
        ...style,
      }}
    >
      {topRow}
      <div style={{ display: 'flex', alignItems: 'flex-start' }}>
        <Text type="secondary" style={FORWARD_FILTER_ROW_LABEL_STYLE}>
          {t('forward_rules.filter_category_label', '所属分类:')}
        </Text>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, flexGrow: 1, alignItems: 'center' }}>
          <div onClick={() => onCategoryChange('all')} style={chipStyle(categoryFilter === 'all')}>
            {t('forward_rules.filter_all_categories', '全部分类')}
          </div>
          {categories.map((c) => (
            <div key={c} onClick={() => onCategoryChange(c)} style={chipStyle(categoryFilter === c)}>
              {translateCategory(c)}
            </div>
          ))}
        </div>
      </div>
      {types.length > 0 && (
        <div style={{ display: 'flex', alignItems: 'flex-start' }}>
          <Text type="secondary" style={FORWARD_FILTER_ROW_LABEL_STYLE}>
            {t('forward_rules.filter_type_label', '类型:')}
          </Text>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, flexGrow: 1, alignItems: 'center' }}>
            <div onClick={() => onTypeChange('all')} style={chipStyle(typeFilter === 'all')}>
              {t('forward_rules.filter_all_types', '全部类型')}
            </div>
            {types.map((tp) => (
              <div key={tp} onClick={() => onTypeChange(tp)} style={chipStyle(typeFilter === tp)}>
                {tp}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};
