/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useMemo, useRef } from 'react';
import { Card, Table, Button, Space, Form, Input, Switch, message, Popconfirm, Tag, Radio, InputNumber, Row, Col, Typography, Grid, Tooltip, Select, Modal, TimePicker, Alert, Segmented } from 'antd';
import MobileCardList, { MobileCard, CardRow, CardActions } from '../../components/MobileCardList';
import { listPagination, useListPager } from '../../components/ListPagination';
import { PlusOutlined, EditOutlined, DeleteOutlined, DeleteTwoTone, CopyOutlined, SearchOutlined, DownOutlined, UpOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import useSettingsStore from '../../store/settings';
import RateDisplay, { isClaudeRule } from './RateDisplay';
import TimeMultiplierChart from './TimeMultiplierChart';
import { useThemeStore } from '../../store/theme';
import { formDefaultFreeImageCount, resolveFreeImageCount } from '../../utils/billingFreeImages';
import { parseBillingTaxMeta } from '../../utils/billingTax';
import {
  ALL_WEEKDAYS,
  expandTimeMultiplierIntervals,
  findOverlappingAllDayDays,
  findOverlappingTimeMultipliers,
  formatRate,
  formatWeekdayRange,
  hasExplicitRemainder,
  invertRemainderFromExt,
  isAllDayMultiplier,
  isAllWeekdays,
  isFreeTimeMultiplier,
  migrateLegacyInvertItems,
  normalizeWeekdays,
  resolveTimeMultiplierAt,
} from '../../utils/timeMultipliers';
import { formatWallClock } from '../../utils/timedisplay';
import { convertScheduleSlots, scheduleInputTzName, type ScheduleTzMode } from './scheduleTzConvert';
import dayjs from 'dayjs';
import utc from 'dayjs/plugin/utc';
import timezone from 'dayjs/plugin/timezone';

dayjs.extend(utc);
dayjs.extend(timezone);
import { type ModelProvider, type ModelType } from '../../types';
import ClassificationFilter from '../../components/Models/ClassificationFilter';
import { unclassifiedChip } from '../../utils/classificationParams';
import { fetchActivePlugins } from '../../utils/activePlugins';
import { billingRulesEditPath, billingRulesListPath, billingRulesNewPath } from './modelPaths';
import {
  BILLING_RULE_GUIDE_META,
  getBillingRuleItemHint,
  getBillingRuleItemLabel,
  getBillingRuleLabel,
} from './billingRuleMeta';
const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

const GPT_BILLING_ITEMS = [
  { key: 'input_text', labelKey: 'billing_rules.gpt_item_input_text', fallback: '输入文本 (Text Input)' },
  { key: 'input_image', labelKey: 'billing_rules.gpt_item_input_image', fallback: '输入图片 (Image Input)' },
  { key: 'output_image', labelKey: 'billing_rules.gpt_item_output_image', fallback: '输出图片 (Image Output)' },
  { key: 'cached_input_text', labelKey: 'billing_rules.gpt_item_cached_input_text', fallback: '输入文本缓存 (Text Cached Input)' },
  { key: 'cached_input_image', labelKey: 'billing_rules.gpt_item_cached_input_image', fallback: '输入图片缓存 (Image Cached Input)' },
];

/** 使用 pricing_tiers 持久化阶梯配置的 billing_rule；未列入的规则保存时清空阶梯，避免脏数据串模式 */
const RULES_WITH_PRICING_TIERS = new Set([
  'tiered',
  'gpt_chat',
  'claude',
  'gemini',
  'doubao_chat',
  'image_resolution',
  'image_resolution_io',
  'image_size_pixel',
  'video_resolution',
  'video_quality',
  'volc_seedream_pro',
  'minimax_h3',
  'video_seconds_io',
  'video_seconds_ref',
]);

const DOUBAO_TIER_RATE_KEYS = ['prompt_rate', 'completion_rate', 'cached_rate', 'audio_prompt_rate', 'audio_cached_rate'] as const;

const isResRefVideoRule = (rule?: string) => rule === 'kling4_video' || rule === 'video_res_ref';

const defaultResRefTiers = (rule?: string) => {
  if (rule === 'video_res_ref') {
    return [
      { resolution: '720p', enabled: true, no_input: 1.0, with_input: 1.5 },
      { resolution: '1080p', enabled: true, no_input: 1.5, with_input: 2.25 },
    ];
  }
  return [
    { resolution: '720p', enabled: true, no_input: 1.0, with_input: 0.6, hdr_rate: 0 },
    { resolution: '1080p', enabled: true, no_input: 1.5, with_input: 0.9, hdr_rate: 0.3 },
    { resolution: '4k', enabled: true, no_input: 3.5, with_input: 2.1, hdr_rate: 0.5 },
  ];
};

const VIDU_VIDEO_ATTRS = [
  { value: 'text', labelKey: 'billing_rules.vidu_attr_text', fallback: '文生视频' },
  { value: 'image', labelKey: 'billing_rules.vidu_attr_image', fallback: '图生视频 (含首尾帧)' },
  { value: 'ref', labelKey: 'billing_rules.vidu_attr_ref', fallback: '参考生视频 (主体/音频)' },
];
const VIDU_VIDEO_RESOLUTIONS = ['540p', '720p', '1080p', '2k', '4k'];

const VOLC_AUDIO_GEN_TASKS: { key: string; labelKey: string; fallback: string; def: number }[] = [
  { key: 'text', labelKey: 'billing_rules.volc_audio_text', fallback: '文生音频', def: 1.0 },
  { key: 'ref_no_video', labelKey: 'billing_rules.volc_audio_ref_no_video', fallback: '多模态参考（无视频）', def: 1.0 },
  { key: 'ref_video', labelKey: 'billing_rules.volc_audio_ref_video', fallback: '多模态参考（含视频）', def: 6.0 },
  { key: 'dubbing', labelKey: 'billing_rules.volc_audio_dubbing', fallback: '视频翻配', def: 4.0 },
  { key: 'separate', labelKey: 'billing_rules.volc_audio_separate', fallback: '音频分轨', def: 0.35 },
];
const VOLC_AUDIO_GEN_DEFAULT_PRICES: Record<string, number> = Object.fromEntries(
  VOLC_AUDIO_GEN_TASKS.map((t) => [t.key, t.def]),
);

const VOLC_IMAGE_ENHANCE_VERSIONS: readonly [string, string, string, number][] = [
  ['standard', 'billing_rules.volc_img_standard', '标准版 (standard)', 6],
  ['professional', 'billing_rules.volc_img_professional', '专业版 (professional)', 36],
  ['max', 'billing_rules.volc_img_max', '大模型增强版 (max)', 240],
];
const VOLC_IMAGE_ENHANCE_DEFAULT_PRICES: Record<string, number> = { standard: 6, professional: 36, max: 240 };

const maxActiveTableRate = (table: Record<string, number>, disabled: string[], fallback: number): number => {
  const activeRates = Object.entries(table)
    .filter(([k]) => !disabled.includes(k))
    .map(([, v]) => Number(v))
    .filter((v) => Number.isFinite(v) && v >= 0);
  return activeRates.length > 0 ? Math.max(...activeRates) : fallback;
};

interface RuleContainerProps {
  isLight: boolean;
  title?: React.ReactNode;
  description?: React.ReactNode;
  extra?: React.ReactNode;
  children: React.ReactNode;
  padding?: string | number;
}

const RuleContainer: React.FC<RuleContainerProps> = ({ isLight, title, description, extra, children, padding = '14px 16px' }) => {
  return (
    <div style={{
      background: isLight ? '#fff' : '#141414',
      padding: typeof padding === 'number' ? `${padding}px` : padding,
      borderRadius: '12px',
      marginBottom: 12,
      border: isLight ? '1px solid #e8e8e8' : '1px solid #303030'
    }}>
      {(title || description || extra) && (
        <div style={{ marginBottom: 10 }}>
          <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 12, marginBottom: description ? 4 : 0 }}>
            {title && (
              typeof title === 'string' ? (
                <Title level={5} style={{ margin: 0, fontSize: '14px', color: isLight ? 'rgba(0,0,0,0.85)' : 'rgba(255,255,255,0.85)' }}>
                  {title}
                </Title>
              ) : title
            )}
            {extra}
          </div>
          {description && (
            typeof description === 'string' ? (
              <Text type="secondary" style={{ fontSize: '12px', display: 'block', lineHeight: '1.5' }}>
                {description}
              </Text>
            ) : description
          )}
        </div>
      )}
      {children}
    </div>
  );
};

const WebSearchRateControl: React.FC<{
  isLight: boolean;
  currencyUnit: string;
  span?: number;
  hideWebSearch?: boolean;
  children?: React.ReactNode;
}> = ({ isLight, currencyUnit, span = 12, hideWebSearch, children }) => {
  const { t } = useTranslation();
  return (
    <div style={{ marginTop: 16, paddingTop: 16, borderTop: `1px dashed ${isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)'}` }}>
      <Row gutter={16}>
        {children}
        {!hideWebSearch && (
          <Col span={span}>
            <Form.Item
              name={['extended_config', 'web_search_rate']}
              label={t('billing_rules.web_search_rate_label', { unit: currencyUnit, defaultValue: `联网搜索单价 (Web Search, ${currencyUnit}/千次)` })}
              initialValue={0}
              style={{ marginBottom: 0 }}
            >
              <InputNumber style={{ width: '100%' }} precision={6} min={0} addonAfter={t('rate_display.per_1k_queries', '/千次')} placeholder={t('billing_rules.default_zero_placeholder', '默认 0')} />
            </Form.Item>
          </Col>
        )}
      </Row>
    </div>
  );
};

interface PriceTableRowProps {
  label: string;
  value: number;
  isDisabled: boolean;
  precision?: number;
  step?: number;
  addonAfter: string;
  onChange: (val: number) => void;
  onActiveChange: (active: boolean) => void;
}

const PriceTableRow: React.FC<PriceTableRowProps> = ({
  label,
  value,
  isDisabled,
  precision = 6,
  step = 0.001,
  addonAfter,
  onChange,
  onActiveChange
}) => {
  return (
    <Row gutter={12} align="middle" style={{ marginBottom: 8, opacity: isDisabled ? 0.45 : 1 }}>
      <Col span={9}>
        <Text style={{ fontSize: 13 }}>{label}</Text>
      </Col>
      <Col span={10}>
        <InputNumber
          style={{ width: '100%' }}
          precision={precision}
          step={step}
          min={0}
          addonAfter={addonAfter}
          disabled={isDisabled}
          value={value}
          onChange={(val) => onChange(val ?? 0)}
        />
      </Col>
      <Col span={5} style={{ textAlign: 'right' }}>
        <Switch
          size="small"
          checked={!isDisabled}
          onChange={onActiveChange}
        />
      </Col>
    </Row>
  );
};

interface BillingRuleData {
  id: number;
  name: string;
  billing_type: string;
  billing_rule: string;
  prompt_rate: number;
  completion_rate: number;
  cached_rate?: number;
  claude_cache_creation_rate?: number;
  claude_cache_read_rate?: number;
  fixed_rate: number;
  duration_rate: number;
  pricing_tiers: string;
  extended_config: string;
  pid?: string;
  provider_id?: number;
  type_id?: number;
  pricing_type: string;
  is_active: number;
  is_system: number;
  managed_by_plugin?: string;
  managed_source_name?: string;
  sort_order?: number;
  created_at: string;
  updated_at: string;
}

const WEEKDAY_CHIP_KEYS = [
  { v: 1, key: 'billing_rules.weekday_short_1', fallback: '一' },
  { v: 2, key: 'billing_rules.weekday_short_2', fallback: '二' },
  { v: 3, key: 'billing_rules.weekday_short_3', fallback: '三' },
  { v: 4, key: 'billing_rules.weekday_short_4', fallback: '四' },
  { v: 5, key: 'billing_rules.weekday_short_5', fallback: '五' },
  { v: 6, key: 'billing_rules.weekday_short_6', fallback: '六' },
  { v: 7, key: 'billing_rules.weekday_short_7', fallback: '日' },
];
const WEEKDAY_FULL_KEYS = [
  ['billing_rules.weekday_mon', '周一'],
  ['billing_rules.weekday_tue', '周二'],
  ['billing_rules.weekday_wed', '周三'],
  ['billing_rules.weekday_thu', '周四'],
  ['billing_rules.weekday_fri', '周五'],
  ['billing_rules.weekday_sat', '周六'],
  ['billing_rules.weekday_sun', '周日'],
] as const;

const WeekdayPicker: React.FC<{
  value?: number[];
  onChange?: (v: number[]) => void;
}> = ({ value, onChange }) => {
  const { t } = useTranslation();
  const selected = normalizeWeekdays(value);
  const toggle = (day: number) => {
    const next = selected.includes(day)
      ? selected.filter((d) => d !== day)
      : [...selected, day].sort((a, b) => a - b);
    if (next.length === 0) return;
    onChange?.(next);
  };
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
      {WEEKDAY_CHIP_KEYS.map((chip) => {
        const checked = selected.includes(chip.v);
        return (
          <Tag.CheckableTag
            key={chip.v}
            checked={checked}
            onChange={() => toggle(chip.v)}
            style={{
              border: '1px solid',
              borderColor: checked ? 'transparent' : 'var(--border-color, rgba(128,128,128,0.2))',
              padding: '0 8px',
              fontSize: 12,
              lineHeight: '22px',
              marginInlineEnd: 0,
            }}
          >
            {t(chip.key, chip.fallback)}
          </Tag.CheckableTag>
        );
      })}
      <Button type="link" size="small" style={{ padding: '0 4px' }} onClick={() => onChange?.([...ALL_WEEKDAYS])}>{t('rate_display.every_day', '每天')}</Button>
      <Button type="link" size="small" style={{ padding: '0 4px' }} onClick={() => onChange?.([1, 2, 3, 4, 5])}>{t('billing_rules.workdays', '工作日')}</Button>
      <Button type="link" size="small" style={{ padding: '0 4px' }} onClick={() => onChange?.([6, 7])}>{t('billing_rules.weekends', '周末')}</Button>
    </div>
  );
};

function multiplierPhrase(rate: number, freeLabel: string, timesUnit: string): string {
  return isFreeTimeMultiplier(rate) ? freeLabel : `${formatRate(rate)} ${timesUnit}`;
}

const MultiplierInput: React.FC<{
  value?: number | null;
  onChange?: (value: number | null) => void;
  placeholder?: string;
  style?: React.CSSProperties;
  addonBefore?: React.ReactNode;
}> = ({ value, onChange, placeholder, style, addonBefore }) => {
  const { t } = useTranslation();
  const freeLabel = t('rate_display.free', '免费');
  const [editing, setEditing] = useState(false);
  const hasValue = value != null && (value as unknown) !== '';
  const numeric = hasValue ? Number(value) : NaN;
  const showFree = !editing && isFreeTimeMultiplier(numeric);
  return (
    <InputNumber
      value={value ?? undefined}
      onChange={(next) => {
        if (next == null || (next as unknown) === '') {
          onChange?.(null);
          return;
        }
        const n = Number(next);
        onChange?.(Number.isFinite(n) ? n : null);
      }}
      placeholder={placeholder}
      min={0}
      precision={3}
      step={0.1}
      style={style}
      addonBefore={addonBefore}
      addonAfter={showFree ? undefined : t('rate_display.times', '倍')}
      onFocus={() => setEditing(true)}
      onBlur={() => setEditing(false)}
      formatter={(raw, info) => {
        if (info?.userTyping) return info.input;
        if (raw == null || (raw as unknown) === '') return '';
        const n = Number(raw);
        if (isFreeTimeMultiplier(n)) return editing ? '0' : freeLabel;
        return String(raw);
      }}
      parser={(raw) => {
        const str = String(raw ?? '');
        if (str.includes('免费') || (freeLabel && str.includes(freeLabel))) return 0;
        const text = str.trim();
        if (text === '' || text === '.') return '' as unknown as number;
        const n = Number(text);
        return Number.isFinite(n) ? n : ('' as unknown as number);
      }}
    />
  );
};

const RealTimeClock: React.FC<{
  defaultTz: string;
  label?: string;
  enabled?: boolean;
  items?: any[];
  remainder?: number;
}> = ({ defaultTz, label, enabled, items, remainder }) => {
  const { t } = useTranslation();
  const [time, setTime] = useState(dayjs());

  useEffect(() => {
    const timer = setInterval(() => {
      setTime(dayjs());
    }, 1000);
    return () => clearInterval(timer);
  }, []);

  let displayTime = time;
  try {
    if (defaultTz) {
      if (defaultTz.startsWith('UTC') || defaultTz.match(/^[+-]\d/)) {
        displayTime = time.utcOffset(defaultTz.replace('UTC', ''));
      } else {
        displayTime = time.tz(defaultTz);
      }
    }
  } catch (e) {
    // Ignore invalid timezone
  }

  const weekday = displayTime.day() === 0 ? 7 : displayTime.day();
  const minutes = displayTime.hour() * 60 + displayTime.minute();
  const currentRate = enabled
    ? resolveTimeMultiplierAt(items, true, weekday, minutes, remainder)
    : 1;

  return (
    <Text type="secondary" style={{ fontSize: 12 }}>
      {label || t('billing_rules.operation_time', '运营时间')}: {formatWallClock(defaultTz || 'UTC')} · {defaultTz}
      {enabled
        ? (isFreeTimeMultiplier(currentRate)
          ? ` · ${t('billing_rules.now_free', '此刻 免费')}`
          : ` · ${t('billing_rules.now_multiplier', { rate: formatRate(currentRate), defaultValue: `此刻 ${formatRate(currentRate)} 倍` })}`)
        : ''}
    </Text>
  );
};

const BillingRules: React.FC = () => {
  const { themeMode } = useThemeStore();
  const _isLight = themeMode === 'light';
  const { t } = useTranslation();
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const operationTz = settings?.site?.default_timezone?.trim() || 'Asia/Shanghai';
  const adminTz = settings?.site?.admin_display_timezone?.trim() || operationTz;
  const navigate = useNavigate();
  const location = useLocation();
  const { id: routeParamId } = useParams<{ id?: string }>();
  const [searchParams] = useSearchParams();
  const normalizedPath = location.pathname.replace(/\/$/, '');
  const isNewRoute = /\/billing-rules\/new$/.test(normalizedPath);
  const isEditRoute = /\/billing-rules\/edit\/[^/]+$/.test(normalizedPath);
  const routeEditId = isEditRoute ? routeParamId : undefined;
  const isEditorOpen = isNewRoute || isEditRoute;
  const currencySymbol = settings?.currency?.currency_symbol || '$';
  const currencyUnit = settings?.currency?.currency_unit || t('common.currency_unit', '元');
  const perImageSuffix = `${currencyUnit}${t('rate_display.per_image', '/ 张').replace(/\s+/g, '')}`;
  const perSecondSuffix = `${currencyUnit}${t('rate_display.per_second', '/秒')}`;
  const renderInputImagePriceField = (defaultFree: number) => (
    <Form.Item noStyle dependencies={['free_image_count']}>
      {({ getFieldValue: gfv }) => {
        const isZeroFree = Number(gfv('free_image_count') ?? defaultFree) <= 0;
        return (
          <Form.Item
            name="prompt_rate"
            label={isZeroFree ? t('billing_rules.input_img_rate_label', '输入图单价') : t('billing_rules.input_img_extra_rate_label', '输入图额外单价')}
            rules={[{ required: true, message: isZeroFree ? t('billing_rules.err_input_img_rate_required', '请输入输入图单价') : t('billing_rules.err_input_img_extra_rate_required', '请输入输入图额外单价') }]}
            style={{ marginBottom: 0 }}
          >
            <InputNumber
              placeholder={isZeroFree ? t('billing_rules.input_img_rate_placeholder', '每张输入图价格') : t('billing_rules.input_img_extra_rate_placeholder', '超出免费张数后每张价格')}
              style={{ width: '100%' }}
              precision={6}
              min={0}
              addonAfter={perImageSuffix}
            />
          </Form.Item>
        );
      }}
    </Form.Item>
  );

  const auxiliaryCurrencies = useMemo(() => {
    const list = settings?.currency?.auxiliary_currencies;
    return Array.isArray(list) ? list.filter(c => c.enabled) : [];
  }, [settings?.currency?.auxiliary_currencies]);
  const [selectedCurrencyCode, setSelectedCurrencyCode] = useState<string>('');

  const formatPrice = (price: number | string | undefined | null) => {
    if (price === undefined || price === null || price === '') return '-';
    const num = Number(price);
    if (isNaN(num)) return String(price);
    if (selectedCurrencyCode === '') {
      return `${currencySymbol}${num}`;
    }
    const curr = auxiliaryCurrencies.find(c => c.code === selectedCurrencyCode);
    if (curr) {
      return `${curr.symbol}${(num * curr.exchange_rate).toFixed(6).replace(/\.?0+$/, '')}`;
    }
    return `${currencySymbol}${num}`;
  };

  const [items, setItems] = useState<BillingRuleData[]>([]);
  const [filterType, setFilterType] = useState('all');
  const [filterPricingType, setFilterPricingType] = useState('all');
  const [filterTaxMode, setFilterTaxMode] = useState<'all' | 'included' | 'excluded' | 'none'>('all');
  const [filterTaxRate, setFilterTaxRate] = useState<number | null>(null);
  const [searchText, setSearchText] = useState('');
  const [loading, setLoading] = useState(true);
  const { page: currentPage, pageSize, setPage: setCurrentPage, onChange } = useListPager();
  const [saving, setSaving] = useState(false);
  const [editingItem, setEditingItem] = useState<BillingRuleData | null>(null);
  const [copySource, setCopySource] = useState<BillingRuleData | null>(null);
  const [copyName, setCopyName] = useState('');
  const [copying, setCopying] = useState(false);
  const [billingType, setBillingType] = useState('tokens');
  const [form] = Form.useForm();
  const screens = useBreakpoint();
  // 精确查表模式：使用独立 state 管理价格表（form store 无法触发 re-render）
  const [klingPriceTable, setKlingPriceTable] = useState<Record<string, number>>({});
  const [klingDisabledKeys, setKlingDisabledKeys] = useState<string[]>([]);

  // 腾讯云 Vidu 视频/图片精确查表 state
  const [viduVideoPriceTable, setViduVideoPriceTable] = useState<Record<string, number>>({});
  const [viduVideoDisabledKeys, setViduVideoDisabledKeys] = useState<string[]>([]);
  const [viduActiveAttr, setViduActiveAttr] = useState<string>('text');
  const [viduImagePriceTable, setViduImagePriceTable] = useState<Record<string, number>>({});
  const [viduImageDisabledKeys, setViduImageDisabledKeys] = useState<string[]>([]);
  // 火山引擎级联增强精确查表 state
  const [volcCascadePriceTable, setVolcCascadePriceTable] = useState<Record<string, number>>({});
  const [volcCascadeDisabledKeys, setVolcCascadeDisabledKeys] = useState<string[]>([]);
  // 火山方舟音频生成 1.5 按任务类型查表 state（元/分钟）
  const [volcAudioGenPriceTable, setVolcAudioGenPriceTable] = useState<Record<string, number>>(() => ({ ...VOLC_AUDIO_GEN_DEFAULT_PRICES }));
  const [volcAudioGenDisabledKeys, setVolcAudioGenDisabledKeys] = useState<string[]>([]);
  // 火山 MediaKit 图像画质增强按 tool_version 查表 state（元/千次）
  const [volcImageEnhancePriceTable, setVolcImageEnhancePriceTable] = useState<Record<string, number>>(() => ({ ...VOLC_IMAGE_ENHANCE_DEFAULT_PRICES }));
  const [volcImageEnhanceDisabledKeys, setVolcImageEnhanceDisabledKeys] = useState<string[]>([]);
  const [allProviders, setAllProviders] = useState<ModelProvider[]>([]);
  const [allTypes, setAllTypes] = useState<ModelType[]>([]);
  const [filterProvider, setFilterProvider] = useState<number | null>(null);
  const [filterTypeSelect, setFilterTypeSelect] = useState<number | null>(null);
  const [hasVolcengineEnhance, setHasVolcengineEnhance] = useState(false);
  const [ruleSearchKeyword, setRuleSearchKeyword] = useState('');
  const [ruleCategoryFilter, setRuleCategoryFilter] = useState<'all' | 'general' | 'vendor'>('all');
  const [showAllRuleCards, setShowAllRuleCards] = useState(true);
  const [showBasicExtras, setShowBasicExtras] = useState(false);
  const tableContainerRef = useRef<HTMLDivElement>(null);
  const newFormReadyRef = useRef(false);
  const hydratedEditIdRef = useRef<string | null>(null);

  useEffect(() => {
    setCurrentPage(1);
  }, [filterType, filterPricingType, searchText, filterProvider, filterTypeSelect]);

  const fetchPlugins = async () => {
    try {
      const res = await fetchActivePlugins();
      const active = res?.active_plugins || [];
      setHasVolcengineEnhance(active.some((p: any) => p.name === 'volcengine_enhance'));
    } catch (e) {
      console.error(e);
    }
  };

  const fetchClassifications = async () => {
    try {
      const providers = await (request.get('/model-providers') as any);
      setAllProviders(Array.isArray(providers) ? providers.filter(p => p.is_active) : []);
      const types = await (request.get('/model-types') as any);
      setAllTypes(Array.isArray(types) ? types.filter(t => t.is_active) : []);
    } catch (e) {
      console.error(e);
    }
  };

  const fetchItems = async () => {
    setLoading(true);
    try {
      const resp = await (request.get('/billing-rules', {
        params: routeEditId ? { include_pid: routeEditId } : undefined,
      }) as any);
      const list = Array.isArray(resp) ? resp : [];
      list.sort((a: BillingRuleData, b: BillingRuleData) => {
        const timeA = a.updated_at ? dayjs(a.updated_at).valueOf() : 0;
        const timeB = b.updated_at ? dayjs(b.updated_at).valueOf() : 0;
        if (timeB !== timeA) {
          return timeB - timeA;
        }
        return (b.id || 0) - (a.id || 0);
      });
      setItems(list);
    } catch (e) {
      console.error(e);
      setItems([]);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchClassifications();
    fetchPlugins();
  }, []);

  useEffect(() => {
    fetchItems();
  }, [routeEditId]);

  // ===== PC端鼠标左键按下拖拽滚动表格功能 =====
  useEffect(() => {
    const tableEl = tableContainerRef.current;
    if (!tableEl) return;

    // 查找 Ant Design Table 内部实际滚动的容器
    const container = tableEl.querySelector('.ant-table-content') || tableEl.querySelector('.ant-table-body') as HTMLElement | null;
    if (!container) return;

    let isDown = false;
    let startX: number;
    let scrollLeft: number;

    const handleMouseDown = (e: MouseEvent) => {
      // 避开可操作性子项（按钮、链接、输入框等），以及选中文本的操作
      const target = e.target as HTMLElement;
      if (
        target.closest('button') || 
        target.closest('a') || 
        target.closest('input') || 
        target.closest('textarea') ||
        target.closest('.ant-typography-copy') ||
        target.closest('.ant-select') ||
        target.closest('.ant-table-filter-trigger') ||
        target.closest('.ant-popconfirm') ||
        target.closest('.ant-popover') ||
        window.getSelection()?.toString()
      ) {
        return;
      }

      isDown = true;
      startX = e.pageX - (container as HTMLElement).offsetLeft;
      scrollLeft = (container as HTMLElement).scrollLeft;
    };

    const handleMouseLeave = () => {
      isDown = false;
    };

    const handleMouseUp = () => {
      isDown = false;
    };

    const handleMouseMove = (e: MouseEvent) => {
      if (!isDown) return;
      e.preventDefault();
      const x = e.pageX - (container as HTMLElement).offsetLeft;
      const walk = (x - startX) * 1.5; // 滚动速度倍率
      (container as HTMLElement).scrollLeft = scrollLeft - walk;
    };

    // 默认保持系统默认指针，不显示手掌手势
    (container as HTMLElement).style.cursor = 'default';

    container.addEventListener('mousedown', handleMouseDown as any);
    container.addEventListener('mouseleave', handleMouseLeave as any);
    container.addEventListener('mouseup', handleMouseUp as any);
    container.addEventListener('mousemove', handleMouseMove as any);

    return () => {
      (container as HTMLElement).style.cursor = '';
      container.removeEventListener('mousedown', handleMouseDown as any);
      container.removeEventListener('mouseleave', handleMouseLeave as any);
      container.removeEventListener('mouseup', handleMouseUp as any);
      container.removeEventListener('mousemove', handleMouseMove as any);
    };
  }, [loading]);

  const handleAdd = () => {
    navigate(billingRulesNewPath(adminPath));
  };

  const TOKEN_RULE_DEFAULTS: Record<string, Record<string, any>> = {
    standard: { prompt_rate: 1, completion_rate: 2, cached_rate: null, enable_cached_rate: false },
    glm_5_3: { prompt_rate: 1, completion_rate: 2, cached_rate: null, enable_cached_rate: false },
    claude: { prompt_rate: 3, completion_rate: 15, claude_cache_read_rate: 0.3, claude_cache_creation_rate: 3.75, claude_cache_creation_1h_rate: 6, service_tier_fast_multiplier: 2 },
    gemini: { prompt_rate: 2, completion_rate: 12, cached_rate: 0.2, cache_write_rate: null, audio_prompt_rate: null, audio_cached_rate: null, image_completion_rate: null, service_tier_fast_multiplier: 1.8, service_tier_flex_multiplier: 0.5, grounding_billing_mode: 'per_query' },
    gpt_chat: { prompt_rate: 2.5, completion_rate: 10, cached_rate: 0.25, cache_write_rate: 3.125, cache_write_12h_rate: 6.25, service_tier_fast_multiplier: 2, service_tier_flex_multiplier: 0.5 },
    kimi_chat: { prompt_rate: 4, completion_rate: 16, cached_rate: 0.4, cache_write_rate: 4, cache_write_1h_rate: 8 },
    multimodal: { prompt_rate: 1, image_prompt_rate: 1, completion_rate: 2, image_completion_rate: 2 },
  };

  const initNewBillingForm = () => {
    setEditingItem(null);
    setBillingType('tokens');
    setShowBasicExtras(false);
    setKlingPriceTable({});
    setKlingDisabledKeys([]);
    setViduVideoPriceTable({});
    setViduVideoDisabledKeys([]);
    setViduActiveAttr('text');
    setViduImagePriceTable({});
    setViduImageDisabledKeys([]);
    setVolcCascadePriceTable({});
    setVolcCascadeDisabledKeys([]);
    setVolcAudioGenPriceTable({ ...VOLC_AUDIO_GEN_DEFAULT_PRICES });
    setVolcAudioGenDisabledKeys([]);
    setVolcImageEnhancePriceTable({ ...VOLC_IMAGE_ENHANCE_DEFAULT_PRICES });
    setVolcImageEnhanceDisabledKeys([]);
    form.resetFields();
    form.setFieldsValue({
      pid: '',
      billing_type: 'tokens',
      billing_rule: 'standard',
      pricing_type: 'custom',
      is_active: true,
      sort_order: 0,
      ...TOKEN_RULE_DEFAULTS.standard,
      image_prompt_rate: 1,
      image_completion_rate: 2,
      fixed_rate: 0,
      duration_rate: 0,
      duration_unit: 'second',
      request_unit: 'per_request',
      pricing_tiers: [],
      extended_config: {
        enable_time_multipliers: false,
        invert_time_multipliers: false,
        invert_remainder_multiplier: 1,
        time_input_tz: 'operation',
        time_multipliers: [],
        web_search_rate: 0,
      },
      sd2_resolutions: [
        { resolution: '480p', enabled: false, with_video: 0, without_video: 0 },
        { resolution: '720p', enabled: false, with_video: 0, without_video: 0 },
        { resolution: '1080p', enabled: false, with_video: 0, without_video: 0 },
        { resolution: '4k', enabled: false, with_video: 0, without_video: 0 },
      ],
      volc_audio_rate: 0, volc_base_rate: 0,
      volc_offline_discount: 0.5,
      s1_online_rate: 0, s1_offline_rate: 0,
      prompt_extend_multiplier: 1,
      image_ref_multiplier: 1,
      quality_pricing_enabled: false,
      doubao_fast_enabled: false,
      doubao_flex_enabled: false,
      layer_pricing_enabled: false,
      kling_mode_std: 1.0, kling_mode_pro: 1.33, kling_mode_2k: 1.5, kling_mode_4k: 2.0,
      kling_sound_off: 1.0, kling_sound_on: 1.5,
      kling_video_ref_no: 1.0, kling_video_ref_yes: 1.5,
      kling_enable_mode: true, kling_enable_sound: true, kling_enable_video_ref: false,
      kling_use_price_table: false,
      kling4_resolutions: defaultResRefTiers('kling4_video'),
      vidu_offpeak_discount: 1.0,
      gpt_chat_tiered: false,
      claude_tiered: false,
      gemini_tiered: false,
      audio_prompt_rate: null,
      audio_cached_rate: null,
      grounding_billing_mode: 'per_query',
      provider_id: null,
      type_id: null,
      supported_models: [],
      tax_mode: 'none',
      tax_rate: null,
      free_ref_tokens: 4096,
      ref_token_rate_per_1k: 0.02,
      image_tokens_default: 1024,
      merchant_fal_480p: undefined,
      merchant_fal_768p: undefined,
      merchant_fal_1080p: undefined,
      video_ref_tokens_480p: 2886,
      video_ref_tokens_768p: 7459,
      audio_ref_tokens_per_sec: 80,
      ...(() => {
        const gptDefaultValues: Record<string, any> = {};
        GPT_BILLING_ITEMS.forEach(it => {
          gptDefaultValues[`gpt_${it.key}_enabled`] = false;
          gptDefaultValues[`gpt_${it.key}_rate`] = 0;
        });
        return gptDefaultValues;
      })(),
    });
  };

    const hydrateBillingEditor = (item: BillingRuleData, asTemplate = false) => {
    let tiers: any[] = [];
    let ext: any = {};
    try {
      if (item.pricing_tiers) {
        const parsed = JSON.parse(item.pricing_tiers);
        if (Array.isArray(parsed)) {
          // image_size_pixel：旧表单曾误存 max_pixels，编辑时保留其余字段，需用户补全 size
          tiers.push(...parsed.map((t: any) => ({ ...t })));
        }
      }
      if (item.extended_config) {
        Object.assign(ext, JSON.parse(item.extended_config));
      }
    } catch (e) { }

    const keepName = asTemplate ? (form.getFieldValue('name') || '') : item.name;
    if (!asTemplate) {
      setEditingItem(item);
    }
    setBillingType(item.billing_type);
    setShowBasicExtras(false);
    // 可灵精确查表回显
    if (item.billing_rule === 'kling_video') {
      setKlingPriceTable(ext.price_table || {});
      setKlingDisabledKeys(Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : []);
    } else {
      setKlingPriceTable({});
      setKlingDisabledKeys([]);
    }
    // Vidu 视频/图片精确查表回显
    if (item.billing_rule === 'vidu_video') {
      setViduVideoPriceTable(ext.price_table || {});
      setViduVideoDisabledKeys(Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : []);
    } else {
      setViduVideoPriceTable({});
      setViduVideoDisabledKeys([]);
    }
    if (item.billing_rule === 'vidu_image') {
      setViduImagePriceTable(ext.price_table || {});
      setViduImageDisabledKeys(Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : []);
    } else {
      setViduImagePriceTable({});
      setViduImageDisabledKeys([]);
    }
    if (item.billing_rule === 'volc_enhance_cascade') {
      setVolcCascadePriceTable(ext.price_table || {});
      setVolcCascadeDisabledKeys(Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : []);
    } else {
      setVolcCascadePriceTable({});
      setVolcCascadeDisabledKeys([]);
    }
    if (item.billing_rule === 'volc_audio_gen') {
      setVolcAudioGenPriceTable(ext.price_table || { ...VOLC_AUDIO_GEN_DEFAULT_PRICES });
      setVolcAudioGenDisabledKeys(Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : []);
    } else {
      setVolcAudioGenPriceTable({ ...VOLC_AUDIO_GEN_DEFAULT_PRICES });
      setVolcAudioGenDisabledKeys([]);
    }
    const isImgEnh = item.billing_rule === 'volc_image_enhance';
    setVolcImageEnhancePriceTable(isImgEnh && ext.price_table ? ext.price_table : { ...VOLC_IMAGE_ENHANCE_DEFAULT_PRICES });
    setVolcImageEnhanceDisabledKeys(isImgEnh && Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : []);

    let timeMultipliers: any[] = [];
    const timeInputTz = ext.time_input_tz === 'admin_display' ? 'admin_display' : 'operation';
    if (Array.isArray(ext.time_multipliers)) {
      timeMultipliers = ext.time_multipliers.map((i: any) => ({
        start: i.start ? dayjs(i.start, 'HH:mm') : null,
        end: i.end ? dayjs(i.end, 'HH:mm') : null,
        multiplier: i.multiplier ?? 1.0,
        days: normalizeWeekdays(i.days),
        all_day: !!i.all_day,
      })).filter((i: any) => i.all_day || (i.start && i.end));
      if (ext.invert_time_multipliers && !hasExplicitRemainder(ext)) {
        timeMultipliers = migrateLegacyInvertItems(timeMultipliers);
      }
      timeMultipliers = convertScheduleSlots(
        timeMultipliers,
        operationTz,
        scheduleInputTzName(timeInputTz, operationTz, adminTz),
      );
    }

    const defaultSd2Keys = ['480p', '720p', '1080p', '4k'];
    let sd2_resolutions: any[] = [];
    if (ext.resolution_rates && typeof ext.resolution_rates === 'object') {
      const rateMap: Record<string, any> = {};
      Object.keys(ext.resolution_rates).forEach(res => {
        rateMap[res.trim().toLowerCase()] = ext.resolution_rates[res];
      });
      const seen = new Set<string>();
      defaultSd2Keys.forEach(res => {
        seen.add(res);
        const matched = rateMap[res];
        sd2_resolutions.push({
          resolution: res,
          enabled: !!matched,
          with_video: matched?.with_video || 0,
          without_video: matched?.without_video || 0,
        });
      });
      Object.keys(rateMap).forEach(res => {
        if (!seen.has(res)) {
          sd2_resolutions.push({
            resolution: res,
            enabled: true,
            with_video: rateMap[res]?.with_video || 0,
            without_video: rateMap[res]?.without_video || 0,
          });
        }
      });
    } else {
      sd2_resolutions = defaultSd2Keys.map(res => ({
        resolution: res,
        enabled: false,
        with_video: 0,
        without_video: 0,
      }));
    }

    const defaultTiers = defaultResRefTiers(item.billing_rule);
    const defaultMap = Object.fromEntries(defaultTiers.map(t => [t.resolution, t]));
    const savedRates = isResRefVideoRule(item.billing_rule) && typeof ext.resolution_rates === 'object' ? ext.resolution_rates : null;
    const rateMap = savedRates
      ? Object.fromEntries(Object.entries(savedRates).map(([k, v]) => [k.trim().toLowerCase(), v as any]))
      : null;
    const kling4_resolutions = rateMap
      ? Array.from(new Set([...defaultTiers.map(t => t.resolution), ...Object.keys(rateMap)])).map(res => {
          const r = rateMap[res];
          const def: any = defaultMap[res] ?? defaultTiers[defaultTiers.length - 1];
          return {
            resolution: res,
            enabled: !!r,
            no_input: r?.no_input ?? def.no_input,
            with_input: r?.with_input ?? def.with_input,
            hdr_rate: r ? (r.hdr_rate ?? 0) : (def.hdr_rate ?? 0),
          };
        })
      : defaultTiers;

    const isClaude = isClaudeRule(item);
    const targetRule = isClaude ? 'claude' : item.billing_rule;
    const posOrNull = (v: unknown) => (Number(v) > 0 ? Number(v) : null);
    const nonOneOrNull = (v: unknown, def: number) => {
      const n = Number(v) > 0 ? Number(v) : def;
      return n !== 1 ? n : null;
    };
    const cacheFields = item.billing_rule === 'gemini'
      ? ['cached_rate', 'cache_write_rate', 'cache_write_1h_rate', 'cache_write_12h_rate', 'audio_prompt_rate', 'audio_cached_rate']
      : item.billing_rule === 'doubao_chat'
        ? ['cached_rate', 'audio_prompt_rate', 'audio_cached_rate', ...DOUBAO_TIER_RATE_KEYS.flatMap((k) => [`fast_${k}`, `flex_${k}`])]
        : ['cached_rate', 'cache_write_rate', 'cache_write_1h_rate', 'cache_write_12h_rate'];
    if (item.billing_type === 'tokens') {
      tiers = tiers.map((t: any) => ({
        ...t,
        ...Object.fromEntries(cacheFields.map((f) => [f, posOrNull(t[f])])),
      }));
    }

      form.setFieldsValue({
      ...item,
      name: keepName,
      pid: asTemplate ? '' : (item.pid || ''),
      pricing_type: asTemplate ? 'custom' : (item.pricing_type || 'custom'),
      billing_rule: targetRule,
      duration_unit: ext.duration_unit === 'minute' ? 'minute' : 'second',
      request_unit: ext.request_unit === 'per_1k' ? 'per_1k' : 'per_request',
      pricing_tiers: tiers,
      sd2_resolutions,
      kling4_resolutions,
      volc_audio_rate: ext.audio_rate || 0,
      volc_base_rate: ext.base_rate || 0,
      volc_offline_discount: ext.offline_discount ?? 0.5,
      s1_online_rate: ext.online_rate || 0,
      s1_offline_rate: ext.offline_rate || 0,
      image_prompt_rate: ext.image_prompt_rate || 0,
      image_completion_rate: item.billing_rule === 'gemini' ? posOrNull(ext.image_completion_rate) : (ext.image_completion_rate || 0),
      prompt_extend_multiplier: ext.prompt_extend_multiplier || 1,
      image_ref_multiplier: ext.image_ref_multiplier ?? 1,
      free_image_count: resolveFreeImageCount(ext.free_image_count, item.billing_rule),
      free_ref_tokens: ext.free_ref_tokens ?? 4096,
      ref_token_rate_per_1k: ext.ref_token_rate_per_1k ?? 0.02,
      image_tokens_default: ext.image_tokens_default ?? 1024,
      merchant_fal_480p: ext.merchant_output_rates?.['480p'],
      merchant_fal_768p: ext.merchant_output_rates?.['768p'],
      merchant_fal_1080p: ext.merchant_output_rates?.['1080p'],
      video_ref_tokens_480p: ext.video_ref_tokens_per_sec?.['480p'] ?? 2886,
      video_ref_tokens_768p: ext.video_ref_tokens_per_sec?.['768p'] ?? 7459,
      audio_ref_tokens_per_sec: ext.audio_ref_tokens_per_sec ?? 80,
      quality_pricing_enabled: !!ext.quality_pricing_enabled
        || (item.billing_rule === 'image_size_pixel' && tiers.some((t: any) => t.quality_pricing)),
      doubao_fast_enabled: !!ext.doubao_fast_enabled || (item.billing_rule === 'doubao_chat' && tiers.some((t: any) => DOUBAO_TIER_RATE_KEYS.some((k) => Number(t?.[`fast_${k}`]) > 0))),
      doubao_flex_enabled: !!ext.doubao_flex_enabled || (item.billing_rule === 'doubao_chat' && tiers.some((t: any) => DOUBAO_TIER_RATE_KEYS.some((k) => Number(t?.[`flex_${k}`]) > 0))),
      layer_pricing_enabled: !!ext.layer_pricing_enabled
        || (item.billing_rule === 'volc_seedream_pro' && tiers.some((t: any) => Number(t.layer_rate) > 0)),
      kling_mode_std: ext.mode_multipliers?.std ?? 1.0,
      kling_mode_pro: ext.mode_multipliers?.pro ?? 1.33,
      kling_mode_4k: ext.mode_multipliers?.['4k'] ?? 2.0,
      kling_mode_2k: ext.mode_multipliers?.['2k'] ?? 1.5,
      kling_sound_off: ext.sound_multipliers?.off ?? 1.0,
      kling_sound_on: ext.sound_multipliers?.on ?? 1.5,
      kling_video_ref_no: ext.video_ref_multipliers?.no ?? 1.0,
      kling_video_ref_yes: ext.video_ref_multipliers?.yes ?? 1.5,
      kling_enable_mode: ext.enable_mode !== false,
      kling_enable_sound: ext.enable_sound !== false,
      kling_enable_video_ref: ext.enable_video_ref === true,
      enable_video_ref: ext.enable_video_ref !== false,
      kling_use_price_table: item.billing_rule === 'kling_video' && !!ext.price_table && Object.keys(ext.price_table).length > 0,
      vidu_offpeak_discount: ext.offpeak_discount ?? 1.0,
      enable_cached_rate: isClaude ? false : (item as any).cached_rate > 0,
      gpt_chat_tiered: item.billing_rule === 'gpt_chat' && tiers.length > 0,
      claude_tiered: isClaude && tiers.length > 0,
      gemini_tiered: item.billing_rule === 'gemini' && tiers.length > 0,
      cached_rate: posOrNull((item as any).cached_rate),
      claude_cache_creation_rate: posOrNull((item as any).claude_cache_creation_rate),
      claude_cache_read_rate: posOrNull((item as any).claude_cache_read_rate),
      cache_write_rate: posOrNull(ext.cache_write_rate),
      cache_write_1h_rate: posOrNull(ext.cache_write_1h_rate),
      cache_write_12h_rate: posOrNull(ext.cache_write_12h_rate),
      audio_prompt_rate: posOrNull(ext.audio_prompt_rate),
      audio_cached_rate: posOrNull(ext.audio_cached_rate),
      service_tier_flex_multiplier: nonOneOrNull(ext.service_tier_flex_multiplier, 0.5),
      service_tier_fast_multiplier: nonOneOrNull(ext.service_tier_fast_multiplier, item.billing_rule === 'gemini' ? 1.8 : 2.0),
      grounding_billing_mode: ext.grounding_billing_mode === 'per_prompt' ? 'per_prompt' : 'per_query',
      claude_cache_creation_1h_rate: posOrNull(ext.claude_cache_creation_1h_rate),
      is_active: asTemplate ? true : item.is_active === 1,
      provider_id: item.provider_id ?? null,
      type_id: item.type_id ?? null,
      supported_models: Array.isArray(ext.supported_models) ? ext.supported_models : [],
      tax_mode: ext.tax_mode === 'included' || ext.tax_mode === 'excluded' ? ext.tax_mode : 'none',
      tax_rate: ext.tax_mode === 'included'
        && ext.tax_rate !== undefined
        && ext.tax_rate !== null
        && Number.isFinite(Number(ext.tax_rate))
        ? Number(ext.tax_rate)
        : null,
      ...(() => {
        const gptConfig = ext.gpt_config || {};
        const gptValues: Record<string, any> = {};
        GPT_BILLING_ITEMS.forEach(it => {
          const cfg = gptConfig[it.key] || {};
          gptValues[`gpt_${it.key}_enabled`] = !!cfg.enabled;
          gptValues[`gpt_${it.key}_rate`] = cfg.rate ?? 0;
        });
        return gptValues;
      })(),
      extended_config: {
        enable_time_multipliers: !!ext.enable_time_multipliers,
        invert_time_multipliers: !!ext.invert_time_multipliers,
        invert_remainder_multiplier: invertRemainderFromExt(ext),
        time_input_tz: timeInputTz,
        time_multipliers: timeMultipliers,
        web_search_rate: ext.web_search_rate || 0,
      },
    });
  };

  const handleEdit = (item: BillingRuleData) => {
    navigate(billingRulesEditPath(adminPath, item.pid || item.id));
  };

  const handleCloseEditor = () => {
    navigate(billingRulesListPath(adminPath));
  };

  useEffect(() => {
    const legacyPid = searchParams.get('pid');
    const legacyId = searchParams.get('edit_id');
    const target = legacyPid || legacyId;
    if (target) {
      navigate(billingRulesEditPath(adminPath, target), { replace: true });
    }
  }, [searchParams, adminPath]);

  useEffect(() => {
    if (!isNewRoute) {
      newFormReadyRef.current = false;
      return;
    }
    if (newFormReadyRef.current) return;
    newFormReadyRef.current = true;
    initNewBillingForm();
  }, [isNewRoute]);

  useEffect(() => {
    if (!routeEditId) {
      // 新建页点「保存更新」会先短暂停在 /new 再跳编辑页；此时不要清掉刚写入的 id，否则列表尚未包含新规则时会被误踢回列表
      if (!isNewRoute) {
        hydratedEditIdRef.current = null;
      }
      return;
    }
    if (hydratedEditIdRef.current === routeEditId) return;
    if (loading) return;
    const target = items.find((item) => item.pid && String(item.pid) === String(routeEditId))
      || items.find((item) => String(item.id) === String(routeEditId));
    if (target) {
      hydratedEditIdRef.current = routeEditId;
      hydrateBillingEditor(target);
    } else if (editingItem && ((editingItem.pid && String(editingItem.pid) === String(routeEditId)) || String(editingItem.id) === String(routeEditId))) {
      hydratedEditIdRef.current = routeEditId;
    } else {
      message.error(t('billing_rules.not_found', '未找到指定计费规则'));
      handleCloseEditor();
    }
  }, [routeEditId, items, loading, isNewRoute, editingItem]);

  const handleDelete = async (id: number) => {
    try {
      await request.delete(`/billing-rules/${id}`);
      message.success(t('common.success'));
      fetchItems();
    } catch (e) {
      console.error(e);
    }
  };

  const openCopy = (record: BillingRuleData) => {
    setCopySource(record);
    setCopyName(`${record.name} ${t('forward_rules.copy_suffix', '副本')}`);
  };

  const parseBillingJson = (raw: string | undefined, fallback: unknown) => {
    if (raw == null || raw === '') return fallback;
    try {
      return JSON.parse(raw);
    } catch {
      return fallback;
    }
  };

  const commitCopy = async () => {
    if (!copySource || copying) return;
    const nameTrim = (copyName || '').trim();
    if (!nameTrim) {
      message.error(t('billing_rules.err_name_required', '请填写规则名称'));
      return;
    }
    if (items.some(i => i.name === nameTrim)) {
      message.error(t('billing_rules.err_name_exists', '该费用规则名称已存在'));
      return;
    }
    try {
      setCopying(true);
      await request.post('/billing-rules', {
        name: nameTrim,
        billing_type: copySource.billing_type,
        prompt_rate: copySource.prompt_rate || 0,
        completion_rate: copySource.completion_rate || 0,
        cached_rate: copySource.cached_rate || 0,
        claude_cache_creation_rate: copySource.claude_cache_creation_rate || 0,
        claude_cache_read_rate: copySource.claude_cache_read_rate || 0,
        fixed_rate: copySource.fixed_rate || 0,
        duration_rate: copySource.duration_rate || 0,
        billing_rule: copySource.billing_rule,
        pricing_tiers: parseBillingJson(copySource.pricing_tiers, []),
        extended_config: parseBillingJson(copySource.extended_config, {}),
        provider_id: copySource.provider_id || null,
        type_id: copySource.type_id || null,
        is_active: copySource.is_active ?? 1,
        pricing_type: copySource.pricing_type || 'custom',
        sort_order: copySource.sort_order || 0,
      });
      message.success(t('billing_rules.copy_success', '复制规则成功'));
      setCopySource(null);
      fetchItems();
    } catch (e) {
      console.error(e);
    } finally {
      setCopying(false);
    }
  };

  const handleSave = async (values: any, stayOnPage = false) => {
    setSaving(true);
    try {
      // 提取并校验时间段倍率设置
      const enableTimeMultipliers = form.getFieldValue(['extended_config', 'enable_time_multipliers']) === true;
      let timeMultipliers = form.getFieldValue(['extended_config', 'time_multipliers']) || [];

      if (enableTimeMultipliers) {
        if (!timeMultipliers.length) {
          message.error(t('billing_rules.err_tm_empty', '已开启时间段价格倍率，请至少添加一条时段或全天规则'));
          return;
        }
        const intervals = [];
        for (let i = 0; i < timeMultipliers.length; i++) {
          const item = timeMultipliers[i];
          if (item.multiplier === undefined || item.multiplier === null || item.multiplier === '' || !Number.isFinite(Number(item.multiplier)) || Number(item.multiplier) < 0) {
            message.error(t('billing_rules.err_tm_invalid_multiplier', { index: i + 1, defaultValue: `第 ${i + 1} 个规则的倍率无效` }));
            return;
          }

          const days = normalizeWeekdays(item.days);
          if (days.length === 0) {
            message.error(t('billing_rules.err_tm_need_weekday', { index: i + 1, defaultValue: `第 ${i + 1} 个规则请至少选择一个星期` }));
            return;
          }

          if (isAllDayMultiplier(item)) {
            continue;
          }

          if (!item.start || !item.end) {
            message.error(t('models.err_schedule_slot_time_required', '请完整填写所有时间段的起止时间'));
            return;
          }
          const startMin = item.start.hour() * 60 + item.start.minute();
          const endMin = item.end.hour() * 60 + item.end.minute();

          if (startMin === endMin) {
            message.error(t('models.err_schedule_slot_same_time', { index: i + 1, defaultValue: `第 ${i + 1} 个时间段的起止时间不能相同` }));
            return;
          }

          intervals.push(...expandTimeMultiplierIntervals(startMin, endMin, days, i));
        }

        const overlap = findOverlappingTimeMultipliers(intervals);
        if (overlap) {
          const [intA, intB] = overlap;
          const [wKey, wFallback] = WEEKDAY_FULL_KEYS[intA.day - 1];
          message.error(t('billing_rules.err_tm_overlap', {
            weekday: t(wKey, wFallback),
            left: intA.index + 1,
            right: intB.index + 1,
            defaultValue: `配置的时间段在${t(wKey, wFallback)}存在重叠，请修正（第 ${intA.index + 1} 组与第 ${intB.index + 1} 组）`,
          }));
          return;
        }
        const allDayOverlap = findOverlappingAllDayDays(timeMultipliers);
        if (allDayOverlap) {
          const [wKey, wFallback] = WEEKDAY_FULL_KEYS[allDayOverlap.day - 1];
          message.error(t('billing_rules.err_tm_all_day_overlap', {
            weekday: t(wKey, wFallback),
            left: allDayOverlap.a + 1,
            right: allDayOverlap.b + 1,
            defaultValue: `${t(wKey, wFallback)}全天被第 ${allDayOverlap.a + 1} 组与第 ${allDayOverlap.b + 1} 组重复设置，请合并为一条`,
          }));
          return;
        }
      }
      if (!RULES_WITH_PRICING_TIERS.has(values.billing_rule)) {
        values.pricing_tiers = [];
      }

      // 只有特定多模态规则才打包 extended_config，其他保持空对象
      let extConfig: Record<string, any> = {};
      if (values.billing_rule === 'seedance2.0') {
        let resRates: any = {};
        if (values.sd2_resolutions && Array.isArray(values.sd2_resolutions)) {
          values.sd2_resolutions.forEach((item: any) => {
            const key = String(item.resolution || '').trim().toLowerCase();
            if (item.enabled && key) {
              resRates[key] = {
                with_video: item.with_video || 0,
                without_video: item.without_video || 0
              };
            }
          });
        }
        extConfig = { resolution_rates: resRates };
      } else if (values.billing_rule === 'seedance1.5pro') {
        extConfig = {
          audio_rate: values.volc_audio_rate || 0,
          base_rate: values.volc_base_rate || 0,
          offline_discount: values.volc_offline_discount ?? 0.5,
        };
      } else if (values.billing_rule === 'seedance1.0') {
        extConfig = {
          online_rate: values.s1_online_rate || 0,
          offline_rate: values.s1_offline_rate || 0,
        };
      } else if (values.billing_rule === 'kling_video') {
        // 直接从 form store 读取（这些字段通过条件渲染挂载，onFinish values 中可能缺失）
        const enableMode = form.getFieldValue('kling_enable_mode') !== false;
        const enableSound = form.getFieldValue('kling_enable_sound') !== false;
        const enableVideoRef = form.getFieldValue('kling_enable_video_ref') === true;
        const usePriceTable = form.getFieldValue('kling_use_price_table');
        if (usePriceTable && Object.keys(klingPriceTable).length > 0) {
          // 精确查表模式——从 React state 读取
          extConfig = {
            price_table: klingPriceTable,
            price_table_disabled: klingDisabledKeys,
            enable_mode: enableMode,
            enable_sound: enableSound,
            enable_video_ref: enableVideoRef,
          };
        } else {
          // 倍率模式（兼容旧规则）
          extConfig = {
            mode_multipliers: { std: values.kling_mode_std ?? 1.0, pro: values.kling_mode_pro ?? 1.33, '2k': values.kling_mode_2k ?? 1.5, '4k': values.kling_mode_4k ?? 2.0 },
            sound_multipliers: { off: values.kling_sound_off ?? 1.0, on: values.kling_sound_on ?? 1.5 },
            video_ref_multipliers: { no: values.kling_video_ref_no ?? 1.0, yes: values.kling_video_ref_yes ?? 1.5 },
            enable_mode: enableMode,
            enable_sound: enableSound,
            enable_video_ref: enableVideoRef,
          };
        }
      } else if (isResRefVideoRule(values.billing_rule)) {
        let resRates: Record<string, { no_input: number; with_input: number; hdr_rate?: number }> = {};
        if (values.kling4_resolutions && Array.isArray(values.kling4_resolutions)) {
          values.kling4_resolutions.forEach((item: any) => {
            const key = String(item.resolution || '').trim().toLowerCase();
            if (item.enabled && key) {
              const hdr = values.billing_rule === 'kling4_video' ? Number(item.hdr_rate) : 0;
              resRates[key] = {
                no_input: item.no_input || 0,
                with_input: item.with_input || 0,
                ...(hdr > 0 ? { hdr_rate: hdr } : {}),
              };
            }
          });
        }
        extConfig = { resolution_rates: resRates };
      } else if (values.billing_rule === 'vidu_video') {
        extConfig = {
          price_table: Object.fromEntries(Object.entries(viduVideoPriceTable).filter(([k]) => !k.endsWith('|480p'))),
          price_table_disabled: viduVideoDisabledKeys.filter(k => !k.endsWith('|480p')),
          offpeak_discount: values.vidu_offpeak_discount ?? 1.0,
        };
      } else if (values.billing_rule === 'volc_enhance_cascade') {
        extConfig = {
          price_table: volcCascadePriceTable,
          price_table_disabled: volcCascadeDisabledKeys,
        };
      } else if (values.billing_rule === 'volc_audio_gen') {
        values.duration_rate = maxActiveTableRate(volcAudioGenPriceTable, volcAudioGenDisabledKeys, 6.0);
        extConfig = {
          duration_unit: 'minute',
          price_table: volcAudioGenPriceTable,
          price_table_disabled: volcAudioGenDisabledKeys,
        };
      } else if (values.billing_rule === 'vidu_image') {
        extConfig = {
          price_table: viduImagePriceTable,
          price_table_disabled: viduImageDisabledKeys,
        };
      } else if (values.billing_rule === 'volc_image_enhance') {
        values.fixed_rate = maxActiveTableRate(volcImageEnhancePriceTable, volcImageEnhanceDisabledKeys, 240.0);
        extConfig = {
          request_unit: 'per_1k',
          price_table: volcImageEnhancePriceTable,
          price_table_disabled: volcImageEnhanceDisabledKeys,
        };
      } else if (values.billing_rule === 'multimodal') {
        extConfig = {
          image_prompt_rate: values.image_prompt_rate || 0,
          image_completion_rate: values.image_completion_rate || 0,
        };
        values.completion_rate = values.completion_rate || 0;
      } else if (values.billing_rule === 'gpt_billing') {
        const gpt_config: Record<string, any> = {};
        GPT_BILLING_ITEMS.forEach(it => {
          gpt_config[it.key] = {
            enabled: !!values[`gpt_${it.key}_enabled`],
            rate: values[`gpt_${it.key}_rate`] || 0,
          };
        });

        extConfig = {
          gpt_config,
        };
        values.prompt_rate = values.gpt_input_text_rate || 0;
        values.completion_rate = values.gpt_output_image_rate || 0;
        values.cached_rate = 0;
        values.fixed_rate = 0;
        values.duration_rate = 0;
      } else if (values.billing_rule === 'kimi_chat') {
        extConfig = {
          ...extConfig,
          cache_write_rate: Number(values.cache_write_rate || 0),
          cache_write_1h_rate: Number(values.cache_write_1h_rate || 0),
        };
      } else if (values.billing_rule === 'gpt_chat' || values.billing_rule === 'claude' || values.billing_rule === 'gemini') {
        const isClaude = values.billing_rule === 'claude';
        const isGemini = values.billing_rule === 'gemini';
        const isTiered = form.getFieldValue(isClaude ? 'claude_tiered' : isGemini ? 'gemini_tiered' : 'gpt_chat_tiered') === true;
        if (isClaude) values.enable_cached_rate = false;
        if (!isTiered) {
          values.pricing_tiers = [];
          const r1h = Number(values.claude_cache_creation_1h_rate);
          if (isClaude && r1h > 0) extConfig.claude_cache_creation_1h_rate = r1h;
        } else {
          if (!Array.isArray(values.pricing_tiers) || values.pricing_tiers.length === 0) {
            message.error(t('billing_rules.err_tiered_empty', '已开启输入阶梯，请至少添加一档阶梯'));
            return;
          }
          values.pricing_tiers.sort((a: any, b: any) => Number(a?.max_prompt_tokens || 0) - Number(b?.max_prompt_tokens || 0));
          const t0 = values.pricing_tiers[0] || {};
          values.prompt_rate = Number(t0.prompt_rate || 0);
          values.completion_rate = Number(t0.completion_rate || 0);
          if (isClaude) {
            values.claude_cache_read_rate = Number(t0.cached_rate || 0);
            values.claude_cache_creation_rate = Number(t0.cache_write_rate || 0);
          } else {
            values.cached_rate = Number(t0.cached_rate || 0);
          }
        }
        const fastM = Number(values.service_tier_fast_multiplier);
        extConfig.service_tier_fast_multiplier = fastM > 0 ? fastM : 1;
        if (!isClaude) {
          extConfig.cache_write_rate = isTiered ? 0 : Number(values.cache_write_rate || 0);
          const flexM = Number(values.service_tier_flex_multiplier);
          extConfig.service_tier_flex_multiplier = flexM > 0 ? flexM : 1;
          if (isGemini) {
            extConfig.audio_prompt_rate = isTiered ? 0 : Number(values.audio_prompt_rate || 0);
            extConfig.audio_cached_rate = isTiered ? 0 : Number(values.audio_cached_rate || 0);
            extConfig.image_completion_rate = Number(values.image_completion_rate || 0);
            extConfig.grounding_billing_mode = values.grounding_billing_mode === 'per_prompt' ? 'per_prompt' : 'per_query';
          } else {
            extConfig.cache_write_12h_rate = isTiered ? 0 : Number(values.cache_write_12h_rate || 0);
          }
        }
      }

      // 图像模型特有：提示词扩写倍率（per_image 全局生效，image_resolution 仅保留扩写倍率，有图倍率已下沉到每个阶梯行）
      if (values.billing_rule === 'per_image') {
        extConfig = { ...extConfig, prompt_extend_multiplier: values.prompt_extend_multiplier || 1, image_ref_multiplier: values.image_ref_multiplier ?? 1 };
      } else if (values.billing_rule === 'image_resolution') {
        extConfig = { ...extConfig, prompt_extend_multiplier: values.prompt_extend_multiplier || 1 };
      } else if (values.billing_rule === 'image_size_pixel') {
        const qpEnabled = form.getFieldValue('quality_pricing_enabled') === true;
        extConfig = {
          ...extConfig,
          prompt_extend_multiplier: values.prompt_extend_multiplier || 1,
          quality_pricing_enabled: qpEnabled,
        };
      } else if (values.billing_rule === 'doubao_chat') {
        extConfig = {
          ...extConfig,
          doubao_fast_enabled: form.getFieldValue('doubao_fast_enabled') === true,
          doubao_flex_enabled: form.getFieldValue('doubao_flex_enabled') === true,
        };
      } else if (values.billing_rule === 'minimax_h3' || values.billing_rule === 'video_seconds_io' || values.billing_rule === 'video_seconds_ref' || values.billing_rule === 'volc_seedream_pro') {
        const freeDefault = formDefaultFreeImageCount(values.billing_rule);
        const freeCount = Number(values.free_image_count);
        extConfig = {
          ...extConfig,
          free_image_count: Number.isFinite(freeCount) && freeCount >= 0 ? freeCount : freeDefault,
        };
        if (values.billing_rule === 'video_seconds_ref') {
          extConfig.enable_video_ref = form.getFieldValue('enable_video_ref') !== false;
        }
        if (values.billing_rule === 'volc_seedream_pro') {
          extConfig.layer_pricing_enabled = form.getFieldValue('layer_pricing_enabled') === true;
        }
      } else if (values.billing_rule === 'fal_ref_video') {
        const merchantRates = [values.merchant_fal_480p, values.merchant_fal_768p, values.merchant_fal_1080p];
        if (merchantRates.some((rate) => rate != null) && merchantRates.some((rate) => rate == null)) {
          message.error('请完整填写商户三个分辨率的成片秒价');
          return;
        }
        extConfig = {
          ...extConfig,
          free_ref_tokens: Number(values.free_ref_tokens ?? 4096),
          ref_token_rate_per_1k: Number(values.ref_token_rate_per_1k ?? 0.02),
          image_tokens_default: Number(values.image_tokens_default ?? 1024),
          video_ref_tokens_per_sec: {
            '480p': Number(values.video_ref_tokens_480p ?? 2886),
            '768p': Number(values.video_ref_tokens_768p ?? 7459),
          },
          audio_ref_tokens_per_sec: Number(values.audio_ref_tokens_per_sec ?? 80),
          ...(merchantRates.every((rate) => rate != null) ? { merchant_output_rates: { '480p': Number(merchantRates[0]), '768p': Number(merchantRates[1]), '1080p': Number(merchantRates[2]) } } : {}),
        };
      }
      if (Array.isArray(values.supported_models) && values.supported_models.length > 0) {
        extConfig.supported_models = values.supported_models;
      }
      const effBillingType = values.billing_type || billingType;
      if (effBillingType === 'duration' && (values.billing_rule === 'standard' || values.billing_rule === 'video_quality')) {
        const durUnit = values.duration_unit ?? form.getFieldValue('duration_unit');
        if (durUnit === 'minute') {
          extConfig.duration_unit = 'minute';
        }
      }
      if (effBillingType === 'requests' && (values.billing_rule === 'standard' || values.billing_rule === 'fixed' || !values.billing_rule)) {
        const reqUnit = values.request_unit ?? form.getFieldValue('request_unit');
        if (reqUnit === 'per_1k') {
          extConfig.request_unit = 'per_1k';
        }
      }
      const taxMode = values.tax_mode ?? form.getFieldValue('tax_mode');
      if (taxMode === 'included') {
        const rawTaxRate = values.tax_rate ?? form.getFieldValue('tax_rate');
        const parsedTaxRate = rawTaxRate === undefined || rawTaxRate === null || rawTaxRate === '' ? NaN : Number(rawTaxRate);
        if (!Number.isFinite(parsedTaxRate) || parsedTaxRate < 0 || parsedTaxRate > 100) {
          message.error(t('billing_rules.err_tax_rate_range', '请填写 0~100 之间的有效 TAX 税率'));
          return;
        }
        extConfig.tax_mode = 'included';
        extConfig.tax_rate = Number(parsedTaxRate.toFixed(4));
      } else if (taxMode === 'excluded') {
        extConfig.tax_mode = 'excluded';
        delete extConfig.tax_rate;
      } else {
        delete extConfig.tax_mode;
        delete extConfig.tax_rate;
      }
      if (values.billing_rule !== 'glm_5_3') {
        const wsRate = values.extended_config?.web_search_rate ?? values.web_search_rate;
        if (wsRate !== undefined) extConfig.web_search_rate = wsRate;
      } else {
        delete extConfig.web_search_rate;
      }

      // 将时间段倍率配置序列化为 HH:mm 并写入 extConfig
      const invertRemainderField = form.getFieldValue(['extended_config', 'invert_remainder_multiplier']);
      const invertRemainderRaw = invertRemainderField == null || invertRemainderField === '' ? NaN : Number(invertRemainderField);
      if (enableTimeMultipliers && (!Number.isFinite(invertRemainderRaw) || invertRemainderRaw < 0)) {
        message.error(t('billing_rules.err_tm_remainder_required', '请填写未规划时段倍率'));
        return;
      }
      if (enableTimeMultipliers) {
        const timeInputTz = form.getFieldValue(['extended_config', 'time_input_tz']) === 'admin_display'
          ? 'admin_display'
          : 'operation';
        const storedMultipliers = convertScheduleSlots(
          timeMultipliers,
          scheduleInputTzName(timeInputTz, operationTz, adminTz),
          operationTz,
        );
        const storedIntervals = [];
        for (let i = 0; i < storedMultipliers.length; i++) {
          const item: any = storedMultipliers[i];
          const days = normalizeWeekdays(item.days);
          if (isAllDayMultiplier(item)) continue;
          if (!item.start || !item.end || typeof item.start.format !== 'function' || typeof item.end.format !== 'function') {
            message.error(t('billing_rules.err_tm_tz_invalid', { index: i + 1, defaultValue: `第 ${i + 1} 个时段折算到站点运营时区后无效，请改用运营时区填写或拆开全天规则` }));
            return;
          }
          const startMin = item.start.hour() * 60 + item.start.minute();
          const endMin = item.end.hour() * 60 + item.end.minute();
          if (startMin === endMin) {
            message.error(t('billing_rules.err_tm_tz_same_time', { index: i + 1, defaultValue: `第 ${i + 1} 个时段折算后起止时间相同，未写入，避免计费空窗` }));
            return;
          }
          storedIntervals.push(...expandTimeMultiplierIntervals(startMin, endMin, days, i));
        }
        if (findOverlappingTimeMultipliers(storedIntervals)) {
          message.error(t('billing_rules.err_tm_tz_overlap', '时段折算到站点运营时区后出现重叠，请改用运营时区填写或调整星期'));
          return;
        }
        const formattedMultipliers = storedMultipliers.map((item: any) => {
          const days = normalizeWeekdays(item.days);
          if (isAllDayMultiplier(item)) {
            return {
              all_day: true,
              multiplier: item.multiplier ?? 1.0,
              days,
            };
          }
          return {
            start: item.start.format("HH:mm"),
            end: item.end.format("HH:mm"),
            multiplier: item.multiplier ?? 1.0,
            days,
          };
        });
        extConfig = {
          ...extConfig,
          enable_time_multipliers: true,
          invert_time_multipliers: true,
          invert_remainder_multiplier: invertRemainderRaw,
          time_input_tz: timeInputTz,
          time_multipliers: formattedMultipliers,
        };
      } else {
        extConfig = {
          ...extConfig,
          enable_time_multipliers: false,
          invert_time_multipliers: false,
          time_multipliers: [],
        };
        delete extConfig.invert_remainder_multiplier;
      }

      // 清除表单中不应提交的临时字段
      delete values.sd2_resolutions;
      delete values.kling4_resolutions;
      delete values.volc_audio_rate; delete values.volc_base_rate; delete values.volc_offline_discount;
      delete values.s1_online_rate; delete values.s1_offline_rate;
      delete values.image_prompt_rate;
      delete values.prompt_extend_multiplier;
      delete values.image_ref_multiplier;
      delete values.kling_mode_std; delete values.kling_mode_pro; delete values.kling_mode_2k; delete values.kling_mode_4k;
      delete values.kling_sound_off; delete values.kling_sound_on;
      delete values.kling_video_ref_no; delete values.kling_video_ref_yes;
      delete values.supported_models;
      delete values.duration_unit;
      delete values.request_unit;
      delete values.tax_mode;
      delete values.tax_rate;
      delete values.kling_enable_mode; delete values.kling_enable_sound; delete values.kling_enable_video_ref;
      delete values.kling_use_price_table;
      delete values.quality_pricing_enabled;
      delete values.doubao_fast_enabled;
      delete values.doubao_flex_enabled;
      delete values.layer_pricing_enabled;
      delete values.vidu_offpeak_discount;
      delete values.free_image_count;
      delete values.enable_video_ref;
      delete values.gpt_chat_tiered;
      delete values.claude_tiered;
      delete values.gemini_tiered;
      delete values.cache_write_rate;
      delete values.cache_write_1h_rate;
      delete values.cache_write_12h_rate;
      delete values.audio_prompt_rate;
      delete values.audio_cached_rate;
      delete values.grounding_billing_mode;
      delete values.service_tier_flex_multiplier;
      delete values.service_tier_fast_multiplier;
      delete values.claude_cache_creation_1h_rate;
      // 开关关闭时清零对应费率，防止旧值残留（kimi_chat、gpt_chat、gemini 与 claude 直接按输入费率生效，不依赖布尔开关）
      if (!values.enable_cached_rate && values.billing_rule !== 'kimi_chat' && values.billing_rule !== 'gpt_chat' && values.billing_rule !== 'gemini') values.cached_rate = 0;
      delete values.enable_cached_rate;

      const isDoubao = values.billing_rule === 'doubao_chat';
      const doubaoFastOn = isDoubao && form.getFieldValue('doubao_fast_enabled') === true;
      const doubaoFlexOn = isDoubao && form.getFieldValue('doubao_flex_enabled') === true;
      const payload = {
        fixed_rate: 0,
        duration_rate: editingItem?.duration_rate || 0,
        ...values,
        prompt_rate: Number(values.prompt_rate || 0),
        completion_rate: Number(values.completion_rate || 0),
        provider_id: values.provider_id || null,
        type_id: values.type_id || null,
        cached_rate: values.cached_rate || 0,
        claude_cache_creation_rate: values.billing_rule === 'claude' ? Number(values.claude_cache_creation_rate || 0) : 0,
        claude_cache_read_rate: values.billing_rule === 'claude' ? Number(values.claude_cache_read_rate || 0) : 0,
        pricing_tiers: values.pricing_tiers?.map((tier: any) => {
          const t = {
            ...tier,
            cached_rate: tier.cached_rate || 0,
            cache_write_rate: tier.cache_write_rate || 0,
            cache_write_1h_rate: tier.cache_write_1h_rate || 0,
            cache_write_12h_rate: tier.cache_write_12h_rate || 0,
            ...(values.billing_rule === 'gemini' || isDoubao ? {
              audio_prompt_rate: tier.audio_prompt_rate || 0,
              audio_cached_rate: tier.audio_cached_rate || 0,
            } : {}),
            ...(isDoubao ? Object.fromEntries(DOUBAO_TIER_RATE_KEYS.flatMap((k): [string, number][] => [
              [`fast_${k}`, doubaoFastOn ? (tier[`fast_${k}`] || 0) : 0],
              [`flex_${k}`, doubaoFlexOn ? (tier[`flex_${k}`] || 0) : 0],
            ])) : {}),
          };
          t.enabled ??= true;
          if (values.billing_rule === 'image_size_pixel') {
            t.quality_pricing = form.getFieldValue('quality_pricing_enabled') === true;
          }
          if (values.billing_rule === 'volc_seedream_pro') {
            t.layer_rate = form.getFieldValue('layer_pricing_enabled') ? (Number(tier.layer_rate) || 0) : 0;
          }
          if (values.billing_rule === 'video_seconds_ref') {
            const isRefAware = form.getFieldValue('enable_video_ref') !== false;
            if (isRefAware) {
              t.rate_no_ref = Number(tier.rate_no_ref ?? tier.rate ?? 0);
              t.rate_ref = Number(tier.rate_ref ?? tier.rate ?? 0);
              t.input_rate_ref = Number(tier.input_rate_ref ?? tier.input_rate ?? 0);
              t.rate = t.rate_no_ref;
              t.input_rate = t.input_rate_ref;
            } else {
              t.rate = Number(tier.rate ?? 0);
              t.input_rate = Number(tier.input_rate ?? 0);
            }
          }
          return t;
        }) || [],
        extended_config: extConfig,
        is_active: 1,
      };
      // PID 由服务端按规则生成（手动 6xxxx），管理后台不提交、不改写
      delete payload.pid;

      const wasCreate = !editingItem;
      let saved: any;
      if (editingItem) {
        saved = await request.put(`/billing-rules/${editingItem.id}`, payload);
      } else {
        saved = await request.post('/billing-rules', payload);
      }
      message.success(t('common.success'));
      const rule = saved?.id ? saved : saved?.data;
      if (stayOnPage) {
        if (wasCreate && rule?.id) {
          hydrateBillingEditor(rule);
          hydratedEditIdRef.current = String(rule.pid || rule.id);
          navigate(billingRulesEditPath(adminPath, rule.pid || rule.id), { replace: true });
        }
      } else {
        handleCloseEditor();
      }
      fetchItems();
    } catch (e) {
      console.error(e);
    } finally {
      setSaving(false);
    }
  };

  const saveAndStay = async () => {
    try {
      const values = await form.validateFields();
      await handleSave(values, true);
    } catch {
      // 校验失败由表单项提示
    }
  };

  const handleRestoreDefault = async () => {
    if (!editingItem) return;
    Modal.confirm({
      title: t('billing_rules.restore_confirm_title', '确认恢复默认？'),
      content: t('billing_rules.restore_confirm_content', '此操作将覆盖当前计费规则下的所有费率、定价阶梯与配置，恢复为系统默认初始状态。此操作不可撤销，是否继续？'),
      okText: t('common.confirm', '确认'),
      cancelText: t('common.cancel', '取消'),
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          const resp = await (request.post(`/billing-rules/${editingItem.id}/restore-default`) as any);
          message.success(t('billing_rules.restore_success', '恢复默认成功'));
          // 更新表单回显与编辑状态
          hydrateBillingEditor(resp);
          // 刷新列表
          fetchItems();
        } catch (e: any) {
          console.error(e);
        }
      }
    });
  };

  const availableTaxRates = useMemo(() => {
    const rates = new Set<number>([1, 3, 6, 13]);
    items.forEach((it) => {
      const meta = parseBillingTaxMeta(it.extended_config);
      if (meta && meta.rate !== null) rates.add(meta.rate);
    });
    return Array.from(rates).sort((a, b) => a - b);
  }, [items]);

  const taxColumnFilterValue = useMemo(() => {
    if (filterTaxMode === 'none') return ['mode:none'];
    if (filterTaxMode === 'all' && filterTaxRate === null) return null;
    if (filterTaxMode === 'all' && filterTaxRate !== null) return [`rate:${filterTaxRate}`];
    if (filterTaxRate !== null) return [`exact:${filterTaxMode}:${filterTaxRate}`];
    return [`mode:${filterTaxMode}`];
  }, [filterTaxMode, filterTaxRate]);

  const taxColumnFilters = useMemo(() => {
    const base = [
      { text: t('billing_rules.tax_included', '含税'), value: 'mode:included' },
      { text: t('billing_rules.tax_excluded', '不含税'), value: 'mode:excluded' },
      { text: t('billing_rules.tax_none', '未标注'), value: 'mode:none' },
      ...availableTaxRates.map((r) => ({ text: t('billing_rules.tax_rate_option', { rate: r, defaultValue: `税率 ${r}%` }), value: `rate:${r}` })),
    ];
    if (filterTaxMode !== 'all' && filterTaxMode !== 'none' && filterTaxRate !== null) {
      const exactVal = `exact:${filterTaxMode}:${filterTaxRate}`;
      base.push({
        text: `${filterTaxMode === 'included' ? t('billing_rules.tax_included', '含税') : t('billing_rules.tax_excluded', '不含税')} ${filterTaxRate}%`,
        value: exactVal,
      });
    }
    return base;
  }, [availableTaxRates, filterTaxMode, filterTaxRate, t]);

  const matchesTaxPredicate = (record: BillingRuleData, predicate: string) => {
    const meta = parseBillingTaxMeta(record.extended_config);
    if (predicate === 'mode:none') return meta === null;
    if (predicate === 'mode:included') return meta?.mode === 'included';
    if (predicate === 'mode:excluded') return meta?.mode === 'excluded';
    if (predicate.startsWith('rate:')) {
      const rate = Number(predicate.slice(5));
      return meta !== null && meta.rate === rate;
    }
    if (predicate.startsWith('exact:')) {
      const [, mode, rateStr] = predicate.split(':');
      const rate = Number(rateStr);
      return meta?.mode === mode && meta.rate === rate;
    }
    return true;
  };

  const columns = [
    {
      title: t('billing_rules.col_pid', '计费 (PID)'),
      dataIndex: 'pid',
      key: 'pid',
      width: 120,
      render: (text: string, record: BillingRuleData) => (
        <Tag 
          color="blue" 
          style={{ cursor: 'pointer' }}
          onClick={() => handleEdit(record)}
          title={t('billing_rules.click_to_edit_tooltip', '点击编辑计费规则')}
        >
          {text || '-'}
        </Tag>
      )
    },
    {
      title: t('billing_rules.col_name', '计费策略集命名'),
      dataIndex: 'name',
      key: 'name',
      width: 200,
      render: (text: string, record: BillingRuleData) => (
        <Text 
          strong 
          style={{ cursor: 'pointer' }}
          onClick={() => handleEdit(record)}
          title={t('billing_rules.click_to_edit_tooltip', '点击编辑计费规则')}
        >
          {text}
        </Text>
      )
    },
    {
      title: t('billing_rules.col_attributes', '服务商 / 分类 / 计费'),
      key: 'attributes',
      width: 250,
      filters: taxColumnFilters,
      filterMultiple: false,
      filteredValue: taxColumnFilterValue,
      onFilter: (value: any, record: BillingRuleData) => matchesTaxPredicate(record, String(value)),
      render: (_: any, record: BillingRuleData) => {
        const p = allProviders.find(x => x.id === record.provider_id);
        const tObj = allTypes.find(x => x.id === record.type_id);
        const colors: Record<string, string> = { tokens: 'cyan', requests: 'orange', duration: 'purple' };
        const taxMeta = parseBillingTaxMeta(record.extended_config);

        return (
          <Space size={[4, 4]} wrap>
            {p && <Tag color="default" style={{ margin: 0 }}>{p.name}</Tag>}
            {tObj && <Tag color="processing" style={{ margin: 0 }}>{tObj.name}</Tag>}
            <Tag color={record.pricing_type === 'official' ? 'orange' : 'green'} style={{ margin: 0 }}>{record.pricing_type === 'official' ? t('billing_rules.pricing_official', '官方计费') : t('billing_rules.pricing_custom', '自定义计费')}</Tag>
            <Tag color={colors[record.billing_type]} style={{ margin: 0 }}>{t(`models.type_${record.billing_type}`)}</Tag>
            {taxMeta && (
              <Tag color={taxMeta.included ? 'geekblue' : 'gold'} style={{ margin: 0 }}>
                {taxMeta.label}
              </Tag>
            )}
          </Space>
        );
      }
    },
    {
      title: t('models.rates'),
      key: 'rates',
      width: 320,
      render: (_: any, record: BillingRuleData) => {
        return <RateDisplay rule={record} currencySymbol={currencySymbol} formatPrice={formatPrice} />;
      }
    },
    {
      title: t('billing_rules.col_source', '规则来源'),
      dataIndex: 'is_system',
      key: 'is_system',
      render: (isSystem: number, record: BillingRuleData) => {
        if (record.managed_by_plugin) {
          return (
            <Tooltip
              title={
                record.managed_source_name
                  ? `TKEAPI模型源（${record.managed_source_name}）自动同步镜像维护，只读防覆盖`
                  : 'TKEAPI模型源自动同步镜像维护，只读防覆盖'
              }
            >
              <Tag color="purple">
                {record.managed_source_name ? `模型源·${record.managed_source_name}` : '模型源同步'}
              </Tag>
            </Tooltip>
          );
        }
        const isSys = isSystem === 1;
        return (
          <Tag color={isSys ? 'blue' : 'orange'}>
            {isSys ? t('billing_rules.source_system', '系统规则') : t('billing_rules.source_manual', '手动添加')}
          </Tag>
        );
      },
      width: 120,
    },
    {
      title: t('forward_rules.col_sort_order', '排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 100,
      sorter: (a: BillingRuleData, b: BillingRuleData) => (a.sort_order || 0) - (b.sort_order || 0),
      render: (sort_order: number) => <Text type="secondary" style={{ fontSize: 13 }}>{sort_order || 0}</Text>,
    },
    {
      title: t('billing_rules.col_updated_at', '最后修改时间'),
      dataIndex: 'updated_at',
      key: 'updated_at',
      width: 170,
      sorter: (a: BillingRuleData, b: BillingRuleData) => {
        const timeA = a.updated_at ? dayjs(a.updated_at).valueOf() : 0;
        const timeB = b.updated_at ? dayjs(b.updated_at).valueOf() : 0;
        return timeA - timeB;
      },
      defaultSortOrder: 'descend' as const,
      render: (text: string) => <Text type="secondary" style={{ fontSize: 12 }}>{text ? dayjs(text).format('YYYY-MM-DD HH:mm:ss') : '-'}</Text>,
    },
    {
      title: t('common.actions'),
      key: 'actions',
      render: (_: any, record: BillingRuleData) => (
        <Space>
          <Button icon={<EditOutlined />} onClick={() => handleEdit(record)} size="small" />
          <Button icon={<CopyOutlined />} onClick={() => openCopy(record)} size="small" />
          {record.is_system === 1 || record.managed_by_plugin ? (
            <Tooltip
              title={
                record.managed_by_plugin
                  ? '该规则由「TKEAPI模型源运营」自动同步托管，不可手动删除'
                  : t('forward_rules.system_rule_no_delete', '系统内置规则，不可删除')
              }
            >
              <Button icon={<DeleteOutlined />} disabled size="small" />
            </Tooltip>
          ) : (
            <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
              <Button icon={<DeleteOutlined />} danger size="small" />
            </Popconfirm>
          )}
        </Space>
      ),
      width: 150,
    },
  ];

  const filteredItems = items.filter(item => {
    if (filterType !== 'all' && item.billing_type !== filterType) return false;
    if (filterPricingType === 'system' && item.is_system !== 1) return false;
    if (filterPricingType === 'manual' && item.is_system === 1) return false;
    if (searchText) {
      const lower = searchText.toLowerCase();
      if (!item.name?.toLowerCase().includes(lower) && !String(item.pid || '').toLowerCase().includes(lower)) {
        return false;
      }
    }
    if (filterProvider === 0 && item.provider_id) return false;
    if (filterProvider && item.provider_id !== filterProvider) return false;
    if (filterTypeSelect === 0 && item.type_id) return false;
    if (filterTypeSelect && item.type_id !== filterTypeSelect) return false;
    if (filterTaxMode !== 'all' || filterTaxRate !== null) {
      const taxMeta = parseBillingTaxMeta(item.extended_config);
      if (filterTaxMode === 'none') {
        if (taxMeta !== null) return false;
      } else {
        if (filterTaxMode !== 'all' && taxMeta?.mode !== filterTaxMode) return false;
        if (filterTaxRate !== null && taxMeta?.rate !== filterTaxRate) return false;
      }
    }
    return true;
  });

  const paginationConfig = listPagination({
    current: currentPage,
    pageSize,
    onChange,
  });

  return (
    <>
      {!isEditorOpen && (
        <Card variant="borderless" styles={{ body: { padding: screens.xs ? 10 : '12px 14px' } }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', marginBottom: 6, gap: '6px 10px' }}>
            <Typography.Title level={4} style={{ margin: 0, fontSize: screens.xs ? 17 : 18, fontWeight: 600, whiteSpace: 'nowrap' }}>
              {t('billing_rules.title', '计费规则管理')}
            </Typography.Title>
            <Space wrap size={4}>
              <Input.Search
                placeholder={t('billing_rules.search_placeholder', '搜索名称或PID')}
                allowClear
                value={searchText}
                onChange={e => setSearchText(e.target.value)}
                style={{ width: screens.xs ? '100%' : 190 }}
              />
              {auxiliaryCurrencies.length > 0 && (
                <Select
                  value={selectedCurrencyCode}
                  onChange={setSelectedCurrencyCode}
                  style={{ width: 126 }}
                  options={[
                    { value: '', label: t('models.default_currency_option', { symbol: currencySymbol, defaultValue: `默认货币 (${currencySymbol})` }) },
                    ...auxiliaryCurrencies.map(c => ({ value: c.code, label: `${c.code} (${c.symbol})` }))
                  ]}
                />
              )}
              <Button type="primary" icon={<PlusOutlined />} onClick={handleAdd}>
                {screens.xs ? t('billing_rules.btn_new_short', '新建') : t('billing_rules.btn_new', '新建计费策略类')}
              </Button>
            </Space>
          </div>
          {(() => {
            const getFilterChipStyle = (selected: boolean): React.CSSProperties => ({
              padding: screens.xs ? '2px 8px' : '1px 7px',
              borderRadius: 8,
              fontSize: screens.xs ? 13 : 12,
              lineHeight: '18px',
              fontWeight: selected ? 500 : 400,
              backgroundColor: selected ? (_isLight ? '#18181b' : '#f4f4f5') : (_isLight ? '#ffffff' : '#141414'),
              color: selected ? (_isLight ? '#ffffff' : '#09090b') : (_isLight ? '#52525b' : 'rgba(255, 255, 255, 0.72)'),
              border: selected
                ? (_isLight ? '1px solid #18181b' : '1px solid #f4f4f5')
                : (_isLight ? '1px solid rgba(0, 0, 0, 0.09)' : '1px solid rgba(255, 255, 255, 0.11)'),
              cursor: 'pointer',
              display: 'inline-flex',
              alignItems: 'center',
              whiteSpace: 'nowrap',
              transition: 'all 0.15s ease',
              userSelect: 'none',
            });
            const renderChipGroup = <T extends string>(
              options: { value: T; label: string }[],
              current: T,
              onSelect: (val: T) => void,
            ) => (
              <div style={{ display: 'inline-flex', flexWrap: 'wrap', gap: 4, alignItems: 'center' }}>
                {options.map(opt => (
                  <div
                    key={opt.value}
                    onClick={() => onSelect(opt.value)}
                    style={getFilterChipStyle(current === opt.value)}
                  >
                    {opt.label}
                  </div>
                ))}
              </div>
            );
            const labelStyle: React.CSSProperties = {
              fontSize: 12,
              fontWeight: 500,
              lineHeight: '22px',
              whiteSpace: 'nowrap',
            };
            return (
              <div style={{
                marginBottom: 6,
                padding: '6px 10px',
                borderRadius: 8,
                backgroundColor: _isLight ? 'rgba(0, 0, 0, 0.025)' : 'rgba(255, 255, 255, 0.03)',
                border: _isLight ? '1px solid rgba(0, 0, 0, 0.07)' : '1px solid rgba(255, 255, 255, 0.08)',
                display: 'flex',
                flexWrap: 'wrap',
                gap: '4px 12px',
                alignItems: 'center',
              }}>
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                  <Text type="secondary" style={labelStyle}>{t('billing_rules.filter_billing_type', '筛选计费类型：')}</Text>
                  {renderChipGroup(
                    [
                      { value: 'all', label: t('common.all', '全部') },
                      { value: 'tokens', label: t('models.type_tokens') },
                      { value: 'requests', label: t('models.type_requests') },
                      { value: 'duration', label: t('models.type_duration') },
                    ],
                    filterType,
                    setFilterType,
                  )}
                </div>
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                  <Text type="secondary" style={labelStyle}>{t('billing_rules.filter_source', '规则来源：')}</Text>
                  {renderChipGroup(
                    [
                      { value: 'all', label: t('common.all', '全部') },
                      { value: 'system', label: t('billing_rules.source_system', '系统规则') },
                      { value: 'manual', label: t('billing_rules.source_manual', '手动添加') },
                    ],
                    filterPricingType,
                    setFilterPricingType,
                  )}
                </div>
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                  <Text type="secondary" style={labelStyle}>{t('billing_rules.filter_tax', 'TAX税率：')}</Text>
                  {renderChipGroup(
                    [
                      { value: 'all', label: t('common.all', '全部') },
                      { value: 'included', label: t('billing_rules.tax_included', '含税') },
                      { value: 'excluded', label: t('billing_rules.tax_excluded', '不含税') },
                      { value: 'none', label: t('billing_rules.tax_none', '未标注') },
                    ],
                    filterTaxMode,
                    (val) => {
                      setFilterTaxMode(val);
                      if (val === 'none') setFilterTaxRate(null);
                    },
                  )}
                  <Select
                    size="small"
                    allowClear
                    placeholder={t('billing_rules.all_tax_rates', '全部税率')}
                    disabled={filterTaxMode === 'none'}
                    value={filterTaxRate}
                    onChange={val => setFilterTaxRate(val ?? null)}
                    style={{ width: 96, height: 22, fontSize: 12, borderRadius: 8 }}
                    options={availableTaxRates.map(r => ({ value: r, label: `${r}%` }))}
                  />
                </div>
              </div>
            );
          })()}

          <ClassificationFilter
            providers={[
              ...allProviders.map(p => ({
                ...p,
                count: items.filter(i => i.provider_id != null && Number(i.provider_id) === Number(p.id)).length
              })),
              unclassifiedChip(items.filter(i => !i.provider_id).length),
            ]}
            types={[
              ...allTypes.map(t => ({
                ...t,
                count: items.filter(i => i.type_id != null && Number(i.type_id) === Number(t.id)).length
              })),
              unclassifiedChip(items.filter(i => !i.type_id).length),
            ]}
            selectedProvider={filterProvider}
            selectedType={filterTypeSelect}
            onProviderChange={setFilterProvider}
            onTypeChange={setFilterTypeSelect}
          />

          {screens.xs ? (
            <MobileCardList
              dataSource={filteredItems}
              loading={loading}
              rowKey="id"
              pagination={paginationConfig}
              renderCard={(record: any) => {
                const colors: Record<string, string> = { tokens: 'cyan', requests: 'orange', duration: 'purple' };
                const taxMeta = parseBillingTaxMeta(record.extended_config);
                return (
                  <MobileCard
                    title={<Text strong>{record.name}</Text>}
                    extra={
                      record.managed_by_plugin ? (
                        <Tag color="purple" style={{ margin: 0 }}>
                          {record.managed_source_name ? `模型源·${record.managed_source_name}` : '模型源'}
                        </Tag>
                      ) : (
                        <Tag color={record.is_system === 1 ? 'blue' : 'orange'} style={{ margin: 0 }}>
                          {record.is_system === 1 ? t('billing_rules.source_system_short', '系统') : t('billing_rules.source_manual_short', '手动')}
                        </Tag>
                      )
                    }
                  >
                    <CardRow label={t('billing_rules.col_pid', '计费 (PID)')}><Tag color="blue">{record.pid || '-'}</Tag></CardRow>
                    <CardRow label={t('models.billing_type', '计费类型')}><Tag color={colors[record.billing_type]}>{t(`models.type_${record.billing_type}`)}</Tag></CardRow>
                    {taxMeta && (
                      <CardRow label={t('billing_rules.tax_rate_label', 'TAX税率')}>
                        <Tag color={taxMeta.included ? 'geekblue' : 'gold'} style={{ margin: 0 }}>{taxMeta.label}</Tag>
                      </CardRow>
                    )}
                    <CardRow label={t('models.rates', '费率')}><RateDisplay rule={record} currencySymbol={currencySymbol} formatPrice={formatPrice} /></CardRow>
                    <CardRow label={t('forward_rules.col_sort_order', '排序')}><Text type="secondary" style={{ fontSize: 13 }}>{record.sort_order || 0}</Text></CardRow>
                    <CardRow label={t('billing_rules.mobile_updated_at', '最后修改')}><Text type="secondary" style={{ fontSize: 12 }}>{record.updated_at ? dayjs(record.updated_at).format('YYYY-MM-DD HH:mm:ss') : '-'}</Text></CardRow>
                    <CardActions>
                      <Button size="small" icon={<EditOutlined />} onClick={() => handleEdit(record)} />
                      <Button size="small" icon={<CopyOutlined />} onClick={() => openCopy(record)} />
                      {record.is_system === 1 || record.managed_by_plugin ? (
                        <Tooltip
                          title={
                            record.managed_by_plugin
                              ? '该规则由「TKEAPI模型源运营」自动同步托管，不可手动删除'
                              : t('forward_rules.system_rule_no_delete', '系统内置规则，不可删除')
                          }
                        >
                          <Button size="small" icon={<DeleteOutlined />} disabled />
                        </Tooltip>
                      ) : (
                        <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
                          <Button size="small" icon={<DeleteOutlined />} danger />
                        </Popconfirm>
                      )}
                    </CardActions>
                  </MobileCard>
                );
              }}
            />
          ) : (
            <div ref={tableContainerRef}>
              <Table
                dataSource={filteredItems}
                columns={columns}
                rowKey="id"
                loading={loading}
                pagination={paginationConfig}
                size="middle"
                scroll={{ x: 'max-content' }}
                onChange={(_pagination, filters) => {
                  const raw = Array.isArray(filters?.attributes) && filters.attributes.length > 0
                    ? String(filters.attributes[0])
                    : null;
                  if (!raw) {
                    setFilterTaxMode('all');
                    setFilterTaxRate(null);
                  } else if (raw === 'mode:none') {
                    setFilterTaxMode('none');
                    setFilterTaxRate(null);
                  } else if (raw === 'mode:included' || raw === 'mode:excluded') {
                    setFilterTaxMode(raw === 'mode:included' ? 'included' : 'excluded');
                    setFilterTaxRate(null);
                  } else if (raw.startsWith('rate:')) {
                    const r = Number(raw.slice(5));
                    setFilterTaxMode('all');
                    setFilterTaxRate(Number.isFinite(r) ? r : null);
                  } else if (raw.startsWith('exact:')) {
                    const [, mode, rateStr] = raw.split(':');
                    const r = Number(rateStr);
                    setFilterTaxMode(mode === 'included' ? 'included' : 'excluded');
                    setFilterTaxRate(Number.isFinite(r) ? r : null);
                  }
                }}
              />
            </div>
          )}
        </Card>
      )}

      <Modal
        title={t('billing_rules.copy_modal_title', '复制计费规则')}
        open={!!copySource}
        onCancel={() => setCopySource(null)}
        onOk={commitCopy}
        confirmLoading={copying}
        okText={t('common.ok', '确定')}
        cancelText={t('common.cancel', '取消')}
        destroyOnHidden
      >
        <div style={{ marginBottom: 8 }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('billing_rules.copy_modal_hint', { name: copySource?.name, defaultValue: `将复制「${copySource?.name}」的全部计费参数，仅名称不同；新规则为手动添加，PID 自动生成` })}
          </Text>
        </div>
        <Input
          autoFocus
          placeholder={t('billing_rules.copy_name_placeholder', '请输入新规则名称')}
          value={copyName}
          onChange={e => setCopyName(e.target.value)}
          onPressEnter={commitCopy}
        />
      </Modal>

      {isEditorOpen && (
        <Card
          title={editingItem ? t('billing_rules.editor_edit_title', '编辑基础计费') : t('billing_rules.editor_new_title', '生成新的计费规则')}
          extra={
            <div style={{ display: 'flex', gap: '8px' }}>
              <Button onClick={handleCloseEditor} disabled={saving}>{t('common.cancel', '取消')}</Button>
              <Button type="primary" loading={saving} disabled={Boolean(editingItem?.managed_by_plugin)} onClick={saveAndStay}>{t('billing_rules.btn_save_stay', '保存更新')}</Button>
              {editingItem?.is_system === 1 && (
                <Button danger onClick={handleRestoreDefault} disabled={saving}>{t('billing_rules.btn_restore_default', '恢复默认')}</Button>
              )}
              <Button loading={saving} disabled={Boolean(editingItem?.managed_by_plugin)} onClick={() => form.submit()}>{t('billing_rules.btn_save_exit', '保存退出')}</Button>
            </div>
          }
        >
          <div style={{ maxWidth: 1400, margin: '0 auto' }}>
            {editingItem?.managed_by_plugin ? (
              <Alert
                type="info"
                showIcon
                style={{ marginBottom: 12 }}
                title={`该计费规则由「TKEAPI模型源运营」${editingItem.managed_source_name ? `（${editingItem.managed_source_name}）` : ''}自动同步镜像维护（只读），每次巡检将自动对齐上游原价；如需自定义费率，请返回列表点击「复制」生成独立模板后改绑至模型。`}
              />
            ) : null}
            <Form form={form} layout="vertical" onFinish={(values) => handleSave(values, false)}>
              <RuleContainer
                isLight={_isLight}
                title={t('billing_rules.basic_section_title', '基础与归属配置')}
                extra={
                  <Form.Item noStyle shouldUpdate={(p, c) => p.provider_id !== c.provider_id || p.type_id !== c.type_id || p.supported_models !== c.supported_models || p.sort_order !== c.sort_order}>
                    {({ getFieldValue }) => {
                      const extraCount = [
                        getFieldValue('provider_id') != null,
                        getFieldValue('type_id') != null,
                        (getFieldValue('supported_models')?.length || 0) > 0,
                        Number(getFieldValue('sort_order') || 0) > 0,
                      ].filter(Boolean).length;
                      return (
                        <Button
                          type="link"
                          size="small"
                          style={{ padding: 0, fontSize: 12 }}
                          icon={showBasicExtras ? <UpOutlined /> : <DownOutlined />}
                          onClick={() => setShowBasicExtras(v => !v)}
                        >
                          {t('billing_rules.basic_extras_toggle', '归属与标签')}
                          {extraCount > 0 ? ` (${extraCount})` : ''}
                        </Button>
                      );
                    }}
                  </Form.Item>
                }
              >
                <Row gutter={16}>
                  <Col xs={24} md={!editingItem && items.length > 0 ? 10 : 16}>
                    <Form.Item name="name" label={t('billing_rules.field_name_label', '计费模板名称')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                      <Input placeholder={t('billing_rules.field_name_placeholder', '输入模型名称，如：Claude 4 / 千问 4 / DeepSeek')} />
                    </Form.Item>
                  </Col>
                  <Col xs={12} md={!editingItem && items.length > 0 ? 6 : 8}>
                    <Form.Item name="pricing_type" label={t('billing_rules.field_pricing_type_label', '定价类型')} style={{ marginBottom: 0 }}>
                      <Radio.Group optionType="button" buttonStyle="solid" style={{ display: 'flex' }}>
                        <Radio value="custom" style={{ flex: 1, textAlign: 'center', paddingInline: 8 }}>{t('billing_rules.pricing_custom', '自定义计费')}</Radio>
                        <Radio value="official" style={{ flex: 1, textAlign: 'center', paddingInline: 8 }}>{t('billing_rules.pricing_official', '官方计费')}</Radio>
                      </Radio.Group>
                    </Form.Item>
                  </Col>
                  {!editingItem && items.length > 0 && (
                    <Col xs={12} md={8}>
                      <Form.Item label={t('billing_rules.apply_template_label', '套用已有规则 (选填)')} style={{ marginBottom: 0 }}>
                        <Select
                          showSearch
                          allowClear
                          optionFilterProp="label"
                          placeholder={t('billing_rules.apply_template_placeholder', '选择同系旧规则一键带入费率...')}
                          options={items.map(it => ({
                            value: it.id,
                            label: `${it.name} (${getBillingRuleLabel(t, it.billing_rule, it.billing_type)})`,
                          }))}
                          onChange={(tplId) => {
                            const tpl = items.find(it => it.id === tplId);
                            if (!tpl) return;
                            hydrateBillingEditor(tpl, true);
                            message.success(t('billing_rules.apply_template_success', { name: tpl.name, defaultValue: `已带入「${tpl.name}」的规则与费率` }));
                          }}
                        />
                      </Form.Item>
                    </Col>
                  )}
                </Row>

                <div style={{ display: showBasicExtras ? undefined : 'none', marginTop: 14 }}>
                  <Row gutter={16}>
                    <Col xs={24} md={14}>
                      <Form.Item
                        name="supported_models"
                        label={t('billing_rules.field_supported_models_label', '支持模型ID (非必填，仅作提示)')}
                        tooltip={t('billing_rules.field_supported_models_tip', '可输入多个模型 ID，按回车确认，用于提示哪些模型可以使用此计费规则')}
                        style={{ marginBottom: 14 }}
                      >
                        <Select mode="tags" open={false} placeholder={t('billing_rules.field_supported_models_placeholder', '输入模型 ID 回车确认，如: gpt-4o')} style={{ width: '100%' }} />
                      </Form.Item>
                    </Col>
                    <Col xs={12} md={6}>
                      <Form.Item
                        name="pid"
                        label={t('billing_rules.field_pid_label', '计费规则 PID')}
                        tooltip={editingItem ? t('billing_rules.field_pid_tip_edit', 'PID 由系统按规则生成，唯一且不可修改') : t('billing_rules.field_pid_tip_new', '无需填写。保存后自动生成：手动规则为 6 开头的 5 位数字')}
                        style={{ marginBottom: 14 }}
                      >
                        <Input placeholder={t('billing_rules.field_pid_placeholder', '自动生成')} disabled />
                      </Form.Item>
                    </Col>
                    <Col xs={12} md={4}>
                      <Form.Item name="sort_order" label={t('forward_rules.col_sort_order', '排序')} tooltip={t('billing_rules.field_sort_tip', '数字越大越靠前，默认 0')} style={{ marginBottom: 14 }}>
                        <InputNumber min={0} style={{ width: '100%' }} placeholder="0" />
                      </Form.Item>
                    </Col>
                  </Row>

                  <div
                    style={{
                      paddingTop: 12,
                      borderTop: `1px dashed ${_isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.08)'}`,
                    }}
                  >
                    <Row gutter={[20, 12]}>
                      <Col xs={24} lg={14}>
                        <Form.Item
                          name="provider_id"
                          label={<Text type="secondary" style={{ fontSize: 13 }}>{t('billing_rules.field_provider_label', '所属服务商 (选填，仅作筛选用)')}</Text>}
                          style={{ marginBottom: 0 }}
                        >
                          <Radio.Group size="small" optionType="button" buttonStyle="solid" style={{ display: 'flex', flexWrap: 'wrap', gap: '6px 8px' }}>
                            <Radio value={null}>{t('billing_rules.unbound_option', '无 (不绑定)')}</Radio>
                            {allProviders.map(p => (
                              <Radio key={p.id} value={p.id}>{p.name}</Radio>
                            ))}
                          </Radio.Group>
                        </Form.Item>
                      </Col>
                      <Col xs={24} lg={10}>
                        <Form.Item name="type_id" label={<Text type="secondary" style={{ fontSize: 13 }}>{t('billing_rules.field_type_label', '模型分类 (选填，仅作筛选用)')}</Text>} style={{ marginBottom: 0 }}>
                          <Radio.Group size="small" optionType="button" buttonStyle="solid" style={{ display: 'flex', flexWrap: 'wrap', gap: '6px 8px' }}>
                            <Radio value={null}>{t('billing_rules.unbound_option', '无 (不绑定)')}</Radio>
                            {allTypes.map(mt => (
                              <Radio key={mt.id} value={mt.id}>{mt.name}</Radio>
                            ))}
                          </Radio.Group>
                        </Form.Item>
                      </Col>
                    </Row>
                  </div>
                </div>
              </RuleContainer>

              <Form.Item name="billing_rule" hidden initialValue="standard" rules={[{ required: true, message: t('billing_rules.err_select_rule', '请选择计费规则') }]}>
                <Input />
              </Form.Item>

              <Form.Item noStyle shouldUpdate={(prev, curr) => prev.billing_rule !== curr.billing_rule || prev.billing_type !== curr.billing_type}>
                {({ getFieldValue }) => {
                  const currentRuleVal = getFieldValue('billing_rule') || (billingType === 'requests' ? 'fixed' : 'standard');
                  const normSearch = (s: string) => s.toLowerCase().replace(/[\s_-]+/g, '');
                  const kw = normSearch(ruleSearchKeyword.trim());
                  const canUseItem = (type: string, item: { value: string; pluginOnly?: boolean }) =>
                    !item.pluginOnly || hasVolcengineEnhance || (editingItem?.billing_rule === item.value && editingItem?.billing_type === type) || (type === billingType && currentRuleVal === item.value);
                  const rawRuleList = (BILLING_RULE_GUIDE_META[billingType] || []).filter(item => canUseItem(billingType, item));
                  const searchPool = kw
                    ? (['tokens', 'requests', 'duration'] as const).flatMap(type =>
                        (BILLING_RULE_GUIDE_META[type] || []).filter(item => canUseItem(type, item)).map(item => ({ type, item })),
                      )
                    : rawRuleList.map(item => ({ type: billingType, item }));
                  const filteredRules = searchPool.filter(({ item }) => {
                    if (!kw && ruleCategoryFilter !== 'all' && item.category !== ruleCategoryFilter) return false;
                    if (!kw) return true;
                    const label = normSearch(getBillingRuleItemLabel(t, item));
                    const hint = normSearch(getBillingRuleItemHint(t, item));
                    return (
                      label.includes(kw) ||
                      normSearch(item.value).includes(kw) ||
                      hint.includes(kw) ||
                      (item.keywords ? normSearch(item.keywords).includes(kw) : false)
                    );
                  });

                  // 确保已选中的规则在未搜索但折叠时始终可见
                  const maxCollapsedCards = 8;
                  const canCollapseCards = !kw && ruleCategoryFilter === 'all' && filteredRules.length > maxCollapsedCards;
                  const displayedRules = (!canCollapseCards || showAllRuleCards)
                    ? filteredRules
                    : filteredRules.filter((entry, idx) => idx < maxCollapsedCards || (entry.type === billingType && entry.item.value === currentRuleVal));

                  const ruleSectionLabel = billingType === 'tokens'
                    ? t('billing_rules.subrules_tokens_label', 'token计费规则')
                    : billingType === 'requests'
                      ? t('billing_rules.subrules_requests_label', '按次计费规则')
                      : t('billing_rules.subrules_duration_label', '时长计费规则');

                  return (
                    <RuleContainer
                      isLight={_isLight}
                      title={t('billing_rules.type_and_rule_title', '计费类型与计费规则')}
                    >
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'flex-end',
                          justifyContent: 'space-between',
                          flexWrap: 'wrap',
                          gap: 12,
                          paddingBottom: 12,
                          marginBottom: 12,
                          borderBottom: `1px dashed ${_isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.08)'}`,
                        }}
                      >
                        <div>
                          <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginBottom: 4, lineHeight: '18px' }}>
                            <span style={{ color: '#ff4d4f', marginRight: 3, fontFamily: 'SimSun, sans-serif' }}>*</span>
                            {t('models.billing_type')}
                          </div>
                          <Form.Item name="billing_type" rules={[{ required: true }]} noStyle>
                            <Radio.Group
                              size="small"
                              optionType="button"
                              buttonStyle="solid"
                              onChange={(e) => {
                                const type = e.target.value;
                                setBillingType(type);
                                if (type === 'tokens') form.setFieldsValue({ billing_rule: 'standard', ...(!editingItem ? TOKEN_RULE_DEFAULTS.standard : undefined) });
                                else if (type === 'requests') form.setFieldsValue({ billing_rule: 'fixed' });
                                else if (type === 'duration') form.setFieldsValue({ billing_rule: 'standard' });
                              }}
                            >
                              <Radio value="tokens">{t('models.type_tokens')}</Radio>
                              <Radio value="requests">{t('models.type_requests')}</Radio>
                              <Radio value="duration">{t('models.type_duration')}</Radio>
                            </Radio.Group>
                          </Form.Item>
                        </div>

                        <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
                          <Radio.Group
                            size="small"
                            optionType="button"
                            buttonStyle="solid"
                            value={ruleCategoryFilter}
                            onChange={e => setRuleCategoryFilter(e.target.value)}
                          >
                            <Radio.Button value="all">{t('common.all', '全部')} ({rawRuleList.length})</Radio.Button>
                            <Radio.Button value="general">{t('billing_rules.rule_cat_general', '通用规则')} ({rawRuleList.filter(r => r.category === 'general').length})</Radio.Button>
                            <Radio.Button value="vendor">{t('billing_rules.rule_cat_vendor', '模型专属')} ({rawRuleList.filter(r => r.category === 'vendor').length})</Radio.Button>
                          </Radio.Group>
                          <Input
                            allowClear
                            size="small"
                            prefix={<SearchOutlined style={{ color: 'var(--text-secondary)' }} />}
                            placeholder={t('billing_rules.search_rule_placeholder', '搜模型或规则，如：千问 4 / 可灵 4.0 / Seedream')}
                            value={ruleSearchKeyword}
                            onChange={e => setRuleSearchKeyword(e.target.value)}
                            style={{ width: 250 }}
                          />
                          {canCollapseCards && (
                            <Button
                              type="link"
                              size="small"
                              style={{ padding: 0, fontSize: 12 }}
                              icon={showAllRuleCards ? <UpOutlined /> : <DownOutlined />}
                              onClick={() => setShowAllRuleCards(prev => !prev)}
                            >
                              {showAllRuleCards
                                ? t('header.collapse_content', '收起')
                                : t('billing_rules.expand_all_count', { count: filteredRules.length, defaultValue: `展开全部 (${filteredRules.length})` })}
                            </Button>
                          )}
                        </div>
                      </div>

                      <div style={{ marginBottom: 6 }}>
                        <span style={{ fontSize: 12, color: 'var(--text-secondary)', lineHeight: '18px' }}>
                          <span style={{ color: '#ff4d4f', marginRight: 3, fontFamily: 'SimSun, sans-serif' }}>*</span>
                          {ruleSectionLabel}
                        </span>
                      </div>

                      {displayedRules.length > 0 ? (
                        <div
                          style={{
                            display: 'grid',
                            gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))',
                            gap: 8,
                          }}
                        >
                          {displayedRules.map(({ type: entryType, item }) => {
                            const selected = entryType === billingType && currentRuleVal === item.value;
                            const itemLabel = getBillingRuleItemLabel(t, item);
                            const itemHint = getBillingRuleItemHint(t, item);

                            return (
                              <div
                                key={`${entryType}:${item.value}`}
                                onClick={() => {
                                  const typeChanged = entryType !== billingType;
                                  if (typeChanged) {
                                    setBillingType(entryType);
                                    setRuleSearchKeyword('');
                                  }
                                  if (ruleCategoryFilter !== 'all' && item.category !== ruleCategoryFilter) {
                                    setRuleCategoryFilter('all');
                                  }
                                  form.setFieldsValue({
                                    billing_type: entryType,
                                    billing_rule: item.value,
                                    free_image_count: formDefaultFreeImageCount(item.value),
                                    ...(!editingItem && typeChanged ? { pricing_tiers: [] } : undefined),
                                    ...(!editingItem && entryType === 'tokens'
                                      ? { gpt_chat_tiered: false, claude_tiered: false, gemini_tiered: false, pricing_tiers: [], ...TOKEN_RULE_DEFAULTS[item.value] }
                                      : undefined),
                                    ...(!editingItem && isResRefVideoRule(item.value) ? { kling4_resolutions: defaultResRefTiers(item.value) } : undefined),
                                  });
                                }}
                                style={{
                                  cursor: 'pointer',
                                  padding: '7px 10px',
                                  borderRadius: 7,
                                  border: selected
                                    ? '1.5px solid #1677ff'
                                    : (_isLight ? '1px solid #e5e7eb' : '1px solid rgba(255,255,255,0.12)'),
                                  background: selected
                                    ? (_isLight ? '#e6f4ff' : 'rgba(22,119,255,0.16)')
                                    : (_isLight ? '#fafafa' : 'rgba(255,255,255,0.025)'),
                                  transition: 'all 0.18s',
                                  display: 'flex',
                                  flexDirection: 'column',
                                  gap: 4,
                                  minWidth: 0,
                                }}
                              >
                                <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                                  <span
                                    style={{
                                      width: 12,
                                      height: 12,
                                      borderRadius: '50%',
                                      border: selected
                                        ? '3.5px solid #1677ff'
                                        : (_isLight ? '1px solid #d9d9d9' : '1px solid rgba(255,255,255,0.28)'),
                                      background: selected ? '#fff' : 'transparent',
                                      flexShrink: 0,
                                    }}
                                  />
                                  <Text
                                    strong={selected}
                                    ellipsis={{ tooltip: { title: itemLabel, placement: 'top' } }}
                                    style={{
                                      fontSize: 12,
                                      color: selected ? '#1677ff' : undefined,
                                      flex: 1,
                                      minWidth: 0,
                                    }}
                                  >
                                    {itemLabel}
                                  </Text>
                                  {kw && (
                                    <Tag
                                      color={entryType === 'tokens' ? 'green' : entryType === 'requests' ? 'orange' : 'purple'}
                                      variant="filled"
                                      style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '16px', flexShrink: 0 }}
                                    >
                                      {entryType === 'tokens' ? t('models.type_tokens') : entryType === 'requests' ? t('models.type_requests') : t('models.type_duration')}
                                    </Tag>
                                  )}
                                </div>
                                <div style={{ paddingLeft: 18, minWidth: 0 }}>
                                  <Text
                                    ellipsis={{ tooltip: { title: itemHint, placement: 'bottomLeft' } }}
                                    style={{
                                      display: 'block',
                                      width: '100%',
                                      fontSize: 11,
                                      lineHeight: '16px',
                                      color: _isLight ? 'rgba(0,0,0,0.52)' : 'rgba(255,255,255,0.52)',
                                    }}
                                  >
                                    {itemHint}
                                  </Text>
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      ) : (
                        <div
                          style={{
                            padding: '16px',
                            textAlign: 'center',
                            borderRadius: 8,
                            background: _isLight ? '#fafafa' : 'rgba(255,255,255,0.02)',
                          }}
                        >
                          <Text type="secondary" style={{ fontSize: 12 }}>
                            {t('billing_rules.no_matching_rule', { keyword: ruleSearchKeyword, defaultValue: `未找到匹配「${ruleSearchKeyword}」的计费规则` })}
                          </Text>
                        </div>
                      )}
                    </RuleContainer>
                  );
                }}
              </Form.Item>

              {billingType === 'tokens' && (
                <>
                  <Form.Item noStyle shouldUpdate={(prev, curr) => prev.billing_rule !== curr.billing_rule}>
                    {({ getFieldValue }) => {
                      const rule = getFieldValue('billing_rule');
                      const unitLabel = t('models.prompt_rate');
                      const unitLabelComp = t('models.completion_rate');
                      const renderPromptCompRow = (mb = 16) => (
                        <Row gutter={16} style={mb ? { marginBottom: mb } : undefined}>
                          <Col span={12}>
                            <Form.Item name="prompt_rate" label={unitLabel} rules={[{ required: true, message: t('billing_rules.err_enter_prompt_rate', '请输入输入单价') }]} style={{ marginBottom: 0 }}>
                              <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={t('billing_rules.ph_std_prompt_rate', '标准输入单价')} />
                            </Form.Item>
                          </Col>
                          <Col span={12}>
                            <Form.Item name="completion_rate" label={unitLabelComp} rules={[{ required: true, message: t('billing_rules.err_enter_completion_rate', '请输入输出单价') }]} style={{ marginBottom: 0 }}>
                              <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={t('billing_rules.ph_completion_rate', '输出单价')} />
                            </Form.Item>
                          </Col>
                        </Row>
                      );

                      if (rule === 'gpt_billing') {
                        const items = [
                          { key: 'input_text', label: t('billing_rules.gpt_input_text', '输入文本 (Text Input)') },
                          { key: 'cached_input_text', label: t('billing_rules.gpt_cached_input_text', '输入文本缓存 (Text Cached Input)') },
                          { key: 'input_image', label: t('billing_rules.gpt_input_image', '输入图片 (Image Input)') },
                          { key: 'cached_input_image', label: t('billing_rules.gpt_cached_input_image', '输入图片缓存 (Image Cached Input)') },
                          { key: 'output_image', label: t('billing_rules.gpt_output_image', '输出图片 (Image Output)') },
                        ];

                        return (
                          <RuleContainer isLight={_isLight} title={getBillingRuleLabel(t, rule, billingType)} description={t('billing_rules.gpt_img_desc', '文本输入、图片输入、图片输出与缓存可分别独立开关与定价。')}>
                            <Row gutter={16}>
                              {items.map(item => (
                                <Col span={12} key={item.key}>
                                  <Form.Item noStyle dependencies={[`gpt_${item.key}_enabled`]}>
                                    {({ getFieldValue: gfv }) => {
                                      const enabled = gfv(`gpt_${item.key}_enabled`);
                                      return (
                                        <div style={{
                                          padding: '12px 16px',
                                          background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)',
                                          borderRadius: 8,
                                          marginBottom: 12,
                                          border: _isLight ? '1px solid #f0f0f0' : '1px solid #303030'
                                        }}>
                                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: enabled ? 12 : 0 }}>
                                            <span style={{ fontSize: 13, fontWeight: 500 }}>{item.label}</span>
                                            <Form.Item name={`gpt_${item.key}_enabled`} valuePropName="checked" style={{ margin: 0 }}>
                                              <Switch size="small" />
                                            </Form.Item>
                                          </div>
                                          {enabled && (
                                            <Form.Item name={`gpt_${item.key}_rate`} style={{ margin: 0 }} rules={[{ required: true, message: t('billing_rules.err_enter_price', '请输入价格') }]}>
                                              <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={t('billing_rules.ph_enter_price', '输入价格')} />
                                            </Form.Item>
                                          )}
                                        </div>
                                      );
                                    }}
                                  </Form.Item>
                                </Col>
                              ))}
                            </Row>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'multimodal') {
                        return (
                          <RuleContainer isLight={_isLight} title={t('models.rule_multimodal')}>
                            <Row gutter={16}>
                              <Col span={12}>
                                <Form.Item name="prompt_rate" label={t('models.text_input_rate')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                                  <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" />
                                </Form.Item>
                              </Col>
                              <Col span={12}>
                                <Form.Item name="image_prompt_rate" label={t('models.image_input_rate')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                                  <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" />
                                </Form.Item>
                              </Col>
                            </Row>
                            <Row gutter={16} style={{ marginTop: 16 }}>
                              <Col span={12}>
                                <Form.Item name="completion_rate" label={t('models.text_completion_rate', '文本/思考输出单价')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                                  <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" />
                                </Form.Item>
                              </Col>
                              <Col span={12}>
                                <Form.Item name="image_completion_rate" label={t('models.image_completion_rate', '图片输出单价')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                                  <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" />
                                </Form.Item>
                              </Col>
                            </Row>
                            <WebSearchRateControl isLight={_isLight} currencyUnit={currencyUnit} />
                          </RuleContainer>
                        );
                      }

                      if (rule === 'standard' || rule === 'glm_5_3') {
                        const isGlm53 = rule === 'glm_5_3';
                        return (
                          <RuleContainer isLight={_isLight} title={getBillingRuleLabel(t, rule, billingType)} description={isGlm53 ? t('billing_rules.glm53_desc', '按输入（含缓存）、输出与缓存命中拆账。') : undefined}>
                            {renderPromptCompRow(0)}
                            <WebSearchRateControl isLight={_isLight} currencyUnit={currencyUnit} hideWebSearch={isGlm53}>
                              <Col span={12}>
                                <Form.Item noStyle dependencies={['enable_cached_rate']}>
                                  {({ getFieldValue: gfv }) => {
                                    const cacheOn = !!gfv('enable_cached_rate');
                                    return (
                                      <Form.Item
                                        name="cached_rate"
                                        style={{ marginBottom: 0 }}
                                        label={
                                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                                            {t('billing_rules.cached_hit_rate', '缓存命中费率')}
                                            <span onClick={(e) => { e.preventDefault(); e.stopPropagation(); }} style={{ display: 'inline-flex' }}>
                                              <Form.Item name="enable_cached_rate" valuePropName="checked" noStyle><Switch size="small" /></Form.Item>
                                            </span>
                                          </span>
                                        }
                                      >
                                        <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" disabled={!cacheOn} placeholder={cacheOn ? t('billing_rules.ph_cached_hit_rate', '缓存命中单价') : t('billing_rules.ph_enable_switch_right', '开启右侧开关后生效')} />
                                      </Form.Item>
                                    );
                                  }}
                                </Form.Item>
                              </Col>
                            </WebSearchRateControl>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'claude' || rule === 'gpt_chat' || rule === 'gemini') {
                        const isClaude = rule === 'claude';
                        const isGemini = rule === 'gemini';
                        const tieredField = isClaude ? 'claude_tiered' : isGemini ? 'gemini_tiered' : 'gpt_chat_tiered';
                        const tierEx = isClaude || isGemini ? 200 : 272;
                        const defaultTier = isClaude
                          ? { max_prompt_tokens: 200, prompt_rate: 3, completion_rate: 15, cached_rate: 0.3, cache_write_rate: 3.75, cache_write_1h_rate: 6 }
                          : isGemini
                            ? { max_prompt_tokens: 200, prompt_rate: 2, completion_rate: 12, cached_rate: 0.2, cache_write_rate: null, audio_prompt_rate: null, audio_cached_rate: null }
                            : { max_prompt_tokens: 272, prompt_rate: 2.5, completion_rate: 10, cached_rate: 0.25, cache_write_rate: 3.125, cache_write_12h_rate: 6.25 };
                        const emptyAsInputPh = t('billing_rules.ph_empty_as_input', '空则按输入价');
                        const emptyAsOutputPh = t('billing_rules.ph_empty_as_output', '空则按输出价');
                        const tierCols: { f: string; span: number; head: string; ph: string; req?: boolean; isLimit?: boolean }[] = isGemini
                          ? [
                              { f: 'max_prompt_tokens', span: 3, head: t('billing_rules.col_input_limit_k', '输入上限 (K)'), ph: '200', req: true, isLimit: true },
                              { f: 'prompt_rate', span: 3, head: t('billing_rules.col_prompt_rate_1m', '输入 (/1M)'), ph: t('models.input_rate'), req: true },
                              { f: 'completion_rate', span: 3, head: t('billing_rules.col_comp_rate_1m', '输出 (/1M)'), ph: t('models.output_rate'), req: true },
                              { f: 'cached_rate', span: 3, head: t('billing_rules.col_cache_read_1m', '读缓 (/1M)'), ph: emptyAsInputPh },
                              { f: 'cache_write_rate', span: 3, head: t('billing_rules.col_cache_write_1m', '写缓 (/1M)'), ph: emptyAsInputPh },
                              { f: 'audio_prompt_rate', span: 4, head: t('billing_rules.col_audio_in_1m', '音频入 (/1M)'), ph: emptyAsInputPh },
                              { f: 'audio_cached_rate', span: 3, head: t('billing_rules.col_audio_cache_1m', '音频缓 (/1M)'), ph: emptyAsInputPh },
                            ]
                          : [
                              { f: 'max_prompt_tokens', span: 4, head: t('billing_rules.col_input_limit_k', '输入上限 (K)'), ph: t('billing_rules.ph_ex_val', { val: tierEx, defaultValue: '如 {{val}}' }), req: true, isLimit: true },
                              { f: 'prompt_rate', span: 4, head: t('billing_rules.col_prompt_rate_1m', '输入单价 (/1M)'), ph: t('models.input_rate'), req: true },
                              { f: 'completion_rate', span: 4, head: t('billing_rules.col_comp_rate_1m', '输出单价 (/1M)'), ph: t('models.output_rate'), req: true },
                              { f: 'cached_rate', span: 4, head: t('billing_rules.col_cache_read_1m', '缓存读取 (/1M)'), ph: emptyAsInputPh },
                              { f: 'cache_write_rate', span: 3, head: isClaude ? t('billing_rules.col_cache_write_5m_1m', '5m写缓 (/1M)') : t('billing_rules.col_cache_write_30m_1m', '30m写缓 (/1M)'), ph: emptyAsInputPh },
                              { f: isClaude ? 'cache_write_1h_rate' : 'cache_write_12h_rate', span: 3, head: isClaude ? t('billing_rules.col_cache_write_1h_1m', '1h写缓 (/1M)') : t('billing_rules.col_cache_write_12h_1m', '12h写缓 (/1M)'), ph: emptyAsInputPh },
                            ];
                        const flatExtraFields: readonly (readonly [string, string, string])[] = isClaude
                          ? [
                              ['claude_cache_read_rate', t('billing_rules.cache_read', '缓存读取'), emptyAsInputPh],
                              ['claude_cache_creation_rate', t('billing_rules.cache_write_5m', '5分钟写缓'), emptyAsInputPh],
                              ['claude_cache_creation_1h_rate', t('billing_rules.cache_write_1h', '1小时写缓'), emptyAsInputPh],
                            ]
                          : isGemini
                            ? [
                                ['cached_rate', t('billing_rules.cache_read', '缓存读取'), emptyAsInputPh],
                                ['cache_write_rate', t('billing_rules.cache_write', '缓存写入'), emptyAsInputPh],
                                ['image_completion_rate', t('billing_rules.image_output_optional', '图片输出 (Nano Banana)'), emptyAsOutputPh],
                              ]
                            : [
                                ['cached_rate', t('billing_rules.cache_read', '缓存读取'), emptyAsInputPh],
                                ['cache_write_rate', t('billing_rules.cache_write_30m', '30分钟写缓'), emptyAsInputPh],
                                ['cache_write_12h_rate', t('billing_rules.cache_write_12h', '12小时写缓'), emptyAsInputPh],
                              ];
                        const ctrlSpan = isClaude ? 12 : isGemini ? 6 : 8;
                        return (
                          <Form.Item key={rule} noStyle dependencies={[tieredField]}>
                            {({ getFieldValue: gfv }) => {
                              const isTiered = gfv(tieredField) === true;
                              return (
                                <RuleContainer
                                  isLight={_isLight}
                                  title={getBillingRuleLabel(t, rule, billingType)}
                                  description={isTiered
                                    ? (isClaude
                                      ? t('billing_rules.claude_tiered_desc', '按总输入(含缓存)分档(单位 K)，超上限按末档，缓存空按当档输入价。')
                                      : isGemini
                                        ? t('billing_rules.gemini_tiered_desc', '按总输入(含工具与缓存)分档(单位 K)，缓存/音频空按当档输入价。')
                                        : t('billing_rules.gpt_chat_tiered_desc', '按输入上限分档(单位 K)，超上限按末档，缓存空按当档输入价。'))
                                    : (isClaude
                                      ? t('billing_rules.claude_flat_desc', '支持输入阶梯、5m/1h 写缓与 Fast 倍率（缓存空按输入价，倍率空不启用）。')
                                      : isGemini
                                        ? t('billing_rules.gemini_flat_desc', '支持输入阶梯、读写缓、音频入、出图、档位倍率与搜索（未填按默认/不启用）。')
                                        : t('billing_rules.gpt_chat_flat_desc', '兼容 Chat/Responses，支持输入阶梯、30m/12h 写缓与档位倍率（缓存空按输入价，倍率空不启用）。'))}
                                  extra={
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                      <Text style={{ fontSize: 12 }}>{t('billing_rules.input_tiers_switch', '输入阶梯')}</Text>
                                      <Form.Item name={tieredField} valuePropName="checked" style={{ margin: 0 }}>
                                        <Switch
                                          size="small"
                                          onChange={(checked) => {
                                            if (checked && !(form.getFieldValue('pricing_tiers')?.length > 0)) {
                                              form.setFieldsValue({ pricing_tiers: [{ ...defaultTier }] });
                                            }
                                          }}
                                        />
                                      </Form.Item>
                                    </div>
                                  }
                                >
                                  {!isTiered ? (
                                    <>
                                      {renderPromptCompRow()}
                                      <Row gutter={16} style={isGemini ? { marginBottom: 12 } : undefined}>
                                        {flatExtraFields.map(([field, label, ph]) => (
                                          <Col key={field} span={8}>
                                            <Form.Item name={field} label={label} style={{ marginBottom: 0 }}>
                                              <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={ph} />
                                            </Form.Item>
                                          </Col>
                                        ))}
                                      </Row>
                                      {isGemini && (
                                        <Row gutter={16}>
                                          <Col span={12}>
                                            <Form.Item name="audio_prompt_rate" label={t('billing_rules.audio_input_optional', '音频输入 (可选)')} style={{ marginBottom: 0 }}>
                                              <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={emptyAsInputPh} />
                                            </Form.Item>
                                          </Col>
                                          <Col span={12}>
                                            <Form.Item name="audio_cached_rate" label={t('billing_rules.audio_cache_optional', '音频读缓 (可选)')} style={{ marginBottom: 0 }}>
                                              <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={t('billing_rules.ph_empty_as_audio_in', '空则按音频输入价')} />
                                            </Form.Item>
                                          </Col>
                                        </Row>
                                      )}
                                    </>
                                  ) : (
                                    <>
                                      <Form.List name="pricing_tiers" initialValue={[]}>
                                        {(fields, { add, remove }) => (
                                          <>
                                            {fields.length > 0 && (
                                              <Row gutter={isGemini ? 6 : 8} style={{ marginBottom: 6, opacity: 0.65, fontSize: 12 }}>
                                                {tierCols.map((c) => <Col key={c.f} span={c.span}>{c.head}</Col>)}
                                                <Col span={2} />
                                              </Row>
                                            )}
                                            {fields.map(({ key, name, ...restField }) => (
                                              <Row key={key} gutter={isGemini ? [6, 6] : [8, 8]} align="middle" style={{ marginBottom: 10 }}>
                                                {tierCols.map((c) => (
                                                  <Col key={c.f} span={c.span}>
                                                    <Form.Item {...restField} name={[name, c.f]} rules={c.req ? [{ required: true, message: '' }] : undefined} noStyle>
                                                      <InputNumber placeholder={c.ph} addonAfter={c.isLimit ? 'K' : undefined} min={c.isLimit ? 1 : undefined} precision={c.isLimit ? undefined : 6} style={{ width: '100%' }} />
                                                    </Form.Item>
                                                  </Col>
                                                ))}
                                                <Col span={2} style={{ textAlign: 'right' }}>
                                                  <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} />
                                                </Col>
                                              </Row>
                                            ))}
                                            <Button type="dashed" onClick={() => add({ ...defaultTier })} block icon={<PlusOutlined />} style={{ marginTop: 4, height: '38px' }}>
                                              {t('billing_rules.add_input_tier_btn', { val: tierEx, defaultValue: '添加输入阶梯 (上限 K，如 {{val}})' })}
                                            </Button>
                                          </>
                                        )}
                                      </Form.List>
                                      {isGemini && (
                                        <Row gutter={16} style={{ marginTop: 12 }}>
                                          <Col span={12}>
                                            <Form.Item name="image_completion_rate" label={t('billing_rules.image_output_optional', '图片输出 (Nano Banana)')} style={{ marginBottom: 0 }}>
                                              <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={emptyAsOutputPh} />
                                            </Form.Item>
                                          </Col>
                                        </Row>
                                      )}
                                    </>
                                  )}
                                  <WebSearchRateControl isLight={_isLight} currencyUnit={currencyUnit} span={ctrlSpan}>
                                    <Col span={ctrlSpan}>
                                      <Form.Item
                                        name="service_tier_fast_multiplier"
                                        label={isClaude ? t('billing_rules.fast_speed_mul', 'Fast 极速倍率') : isGemini ? t('billing_rules.gemini_priority_mul', 'Priority 倍率') : t('billing_rules.priority_fast_mul', 'Priority (fast) 倍率')}
                                        style={{ marginBottom: 0 }}
                                      >
                                        <InputNumber style={{ width: '100%' }} precision={3} min={0.1} step={0.1} addonAfter={t('rate_display.times', '倍')} placeholder={t('billing_rules.ph_empty_disabled', '空则不启用')} />
                                      </Form.Item>
                                    </Col>
                                    {!isClaude && (
                                      <Col span={ctrlSpan}>
                                        <Form.Item name="service_tier_flex_multiplier" label={t('billing_rules.flex_offline_mul', 'Flex (离线) 倍率')} style={{ marginBottom: 0 }}>
                                          <InputNumber style={{ width: '100%' }} precision={3} min={0.1} step={0.1} addonAfter={t('rate_display.times', '倍')} placeholder={t('billing_rules.ph_empty_disabled', '空则不启用')} />
                                        </Form.Item>
                                      </Col>
                                    )}
                                    {isGemini && (
                                      <Col span={ctrlSpan}>
                                        <Form.Item name="grounding_billing_mode" label={t('billing_rules.grounding_mode_label', 'Grounding 计次')} style={{ marginBottom: 0 }}>
                                          <Select
                                            options={[
                                              { value: 'per_query', label: t('billing_rules.grounding_per_query', '按查询次 (Gemini 3/4)') },
                                              { value: 'per_prompt', label: t('billing_rules.grounding_per_prompt', '按请求次 (Gemini 2.5)') },
                                            ]}
                                          />
                                        </Form.Item>
                                      </Col>
                                    )}
                                  </WebSearchRateControl>
                                </RuleContainer>
                              );
                            }}
                          </Form.Item>
                        );
                      }

                      if (rule === 'kimi_chat') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={getBillingRuleLabel(t, rule, billingType)}
                            description={t('billing_rules.kimi_chat_desc', '支持缓存读取与 5m/1h 缓存写入单价，按请求 ttl 自动匹配（默认 5m，缓存留空按输入价计费）。')}
                          >
                            {renderPromptCompRow()}
                            <Row gutter={16}>
                              {([
                                ['cached_rate', t('billing_rules.cache_read', '缓存读取')],
                                ['cache_write_rate', t('billing_rules.cache_write_5m', '5分钟写缓')],
                                ['cache_write_1h_rate', t('billing_rules.cache_write_1h', '1小时写缓')],
                              ] as const).map(([field, label]) => (
                                <Col key={field} span={8}>
                                  <Form.Item name={field} label={label} style={{ marginBottom: 0 }}>
                                    <InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" placeholder={t('billing_rules.ph_empty_as_input', '空则按输入价')} />
                                  </Form.Item>
                                </Col>
                              ))}
                            </Row>
                            <WebSearchRateControl isLight={_isLight} currencyUnit={currencyUnit} span={8} />
                          </RuleContainer>
                        );
                      }

                      if (rule === 'seedance2.0') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.seedance2_title', 'Seedance 2.0 计费配置')}
                            description={t('billing_rules.seedance2_desc', '按分辨率与是否含视频输入精确定价。未命中默认按 720p 兜底。')}
                          >
                            <Form.List name="sd2_resolutions" initialValue={[
                              { resolution: '480p', enabled: false, with_video: 0, without_video: 0 },
                              { resolution: '720p', enabled: false, with_video: 0, without_video: 0 },
                              { resolution: '1080p', enabled: false, with_video: 0, without_video: 0 },
                              { resolution: '4k', enabled: false, with_video: 0, without_video: 0 }
                            ]}>
                              {(fields, { add, remove }) => (
                                <>
                                  {fields.map(({ key, name, ...restField }) => (
                                    <div key={key} style={{ marginBottom: 16, padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: '8px' }}>
                                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                                          <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                            <Input placeholder={t('billing_rules.ph_ex_480_720', '如 480p, 720p')} style={{ width: 130 }} size="small" />
                                          </Form.Item>
                                          <Text strong style={{ fontSize: '13px' }}>{t('billing_rules.res_tier_label', '分辨率阶梯')}</Text>
                                        </div>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                                          <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ margin: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                          <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} size="small" />
                                        </div>
                                      </div>
                                      <Form.Item noStyle dependencies={[['sd2_resolutions', name, 'enabled']]}>
                                        {({ getFieldValue }) => {
                                          const isEnabled = getFieldValue(['sd2_resolutions', name, 'enabled']);
                                          const resValue = getFieldValue(['sd2_resolutions', name, 'resolution']) || t('billing_rules.this_resolution', '此分辨率');
                                          return isEnabled ? (
                                            <Row gutter={16} align="middle">
                                              <Col span={12}>
                                                <Form.Item {...restField} name={[name, 'with_video']} label={<Text style={{ fontSize: '12px' }}>{t('billing_rules.with_video_input_unit', { currency: currencyUnit, defaultValue: '含视频输入 ({{currency}}/百万)' })}</Text>} rules={[{ required: true, message: '' }]} style={{ marginBottom: 0 }}>
                                                  <InputNumber style={{ width: '100%' }} precision={6} min={0} />
                                                </Form.Item>
                                              </Col>
                                              <Col span={12}>
                                                <Form.Item {...restField} name={[name, 'without_video']} label={<Text style={{ fontSize: '12px' }}>{t('billing_rules.without_video_input_unit', { currency: currencyUnit, defaultValue: '无视频输入 ({{currency}}/百万)' })}</Text>} rules={[{ required: true, message: '' }]} style={{ marginBottom: 0 }}>
                                                  <InputNumber style={{ width: '100%' }} precision={6} min={0} />
                                                </Form.Item>
                                              </Col>
                                            </Row>
                                          ) : (
                                            <Text type="secondary" style={{ fontSize: '12px' }}>{t('billing_rules.res_disabled_hint', { res: resValue, defaultValue: '{{res}} 已停用，不参与计费。' })}</Text>
                                          );
                                        }}
                                      </Form.Item>
                                    </div>
                                  ))}
                                  <Button
                                    type="dashed"
                                    onClick={() => add({ resolution: '', enabled: true, with_video: 0, without_video: 0 })}
                                    block
                                    icon={<PlusOutlined />}
                                    style={{ marginTop: 8, height: '40px' }}
                                  >
                                    {t('billing_rules.add_res_tier_btn', '添加分辨率阶梯')}
                                  </Button>
                                </>
                              )}
                            </Form.List>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'seedance1.5pro') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            description={t('billing_rules.seedance15_desc', '支持包含/不含语音定价，以及离线推理 (flex) 折扣倍率。')}
                          >
                            <Row gutter={16} align="middle">
                              <Col span={8}><Form.Item name="volc_audio_rate" label={t('billing_rules.with_audio', '包含语音')} rules={[{ required: true }]} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" /></Form.Item></Col>
                              <Col span={8}><Form.Item name="volc_base_rate" label={t('billing_rules.without_audio', '不包含语音')} rules={[{ required: true }]} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" /></Form.Item></Col>
                              <Col span={8}><Form.Item name="volc_offline_discount" label={t('billing_rules.offline_flex_discount', '离线推理(flex)折扣倍率')} tooltip={t('billing_rules.offline_flex_discount_tip', '例如 0.5 即等于最终价格减半')} rules={[{ required: true }]} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} /></Form.Item></Col>
                            </Row>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'seedance1.0') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            description={t('billing_rules.seedance10_desc', '支持在线与离线 (flex) 双轨费率。')}
                          >
                            <Row gutter={16} align="middle">
                              <Col span={12}><Form.Item name="s1_online_rate" label={t('billing_rules.online_inference_rate', '在线推理定价')} rules={[{ required: true }]} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" /></Form.Item></Col>
                              <Col span={12}><Form.Item name="s1_offline_rate" label={t('billing_rules.offline_flex_rate', '离线推理(flex)定价')} rules={[{ required: true }]} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={6} addonAfter="/ 1M" /></Form.Item></Col>
                            </Row>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'tiered') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('models.pricing_tiers')}
                            description={t('billing_rules.tiered_desc', '上限单位 K（如 272 代表 ≤272K）。读写缓存选填，留空则按输入价计。')}
                          >
                            <Form.List name="pricing_tiers" initialValue={[]}>
                              {(fields, { add, remove }) => (
                                <>
                                  {fields.map(({ key, name, ...restField }) => (
                                    <Row key={key} gutter={[8, 8]} align="middle" style={{ marginBottom: 12 }}>
                                      <Col span={6}>
                                        <Space.Compact style={{ width: '100%' }}>
                                          <Form.Item {...restField} name={[name, 'max_prompt_tokens']} rules={[{ required: true, message: '' }]} noStyle>
                                            <InputNumber placeholder={t('billing_rules.ph_input_limit_k', '输入上限(K)')} style={{ width: '50%' }} />
                                          </Form.Item>
                                          <Form.Item {...restField} name={[name, 'max_completion_tokens']} noStyle>
                                            <InputNumber placeholder={t('billing_rules.ph_output_limit_k', '输出上限(K)')} style={{ width: '50%' }} />
                                          </Form.Item>
                                        </Space.Compact>
                                      </Col>
                                      <Col span={4}>
                                        <Form.Item {...restField} name={[name, 'prompt_rate']} rules={[{ required: true }]} noStyle>
                                          <InputNumber placeholder={t('models.input_rate')} style={{ width: '100%' }} precision={6} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={4}>
                                        <Form.Item {...restField} name={[name, 'completion_rate']} rules={[{ required: true }]} noStyle>
                                          <InputNumber placeholder={t('models.output_rate')} style={{ width: '100%' }} precision={6} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={4}>
                                        <Form.Item {...restField} name={[name, 'cached_rate']} noStyle>
                                          <InputNumber placeholder={t('billing_rules.ph_read_cache', '读缓存')} style={{ width: '100%' }} precision={6} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={4}>
                                        <Form.Item {...restField} name={[name, 'cache_write_rate']} noStyle>
                                          <InputNumber placeholder={t('billing_rules.ph_write_cache', '写缓存')} style={{ width: '100%' }} precision={6} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={2} style={{ textAlign: 'right' }}>
                                        <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} />
                                      </Col>
                                    </Row>
                                  ))}
                                  <Button
                                    type="dashed"
                                    onClick={() => add()}
                                    block
                                    icon={<PlusOutlined />}
                                    style={{ marginTop: 8, height: '40px' }}
                                  >
                                    {t('billing_rules.add_tier_btn', '添加阶梯')}
                                  </Button>
                                </>
                              )}
                            </Form.List>
                            <WebSearchRateControl isLight={_isLight} currencyUnit={currencyUnit} />
                          </RuleContainer>
                        );
                      }

                      if (rule === 'doubao_chat') {
                        return (
                          <Form.Item noStyle dependencies={['doubao_fast_enabled', 'doubao_flex_enabled']}>
                            {({ getFieldValue: gfv }) => {
                              const fastEnabled = gfv('doubao_fast_enabled');
                              const flexEnabled = gfv('doubao_flex_enabled');
                              const hasSubTier = fastEnabled || flexEnabled;
                              return (
                                <RuleContainer
                                  isLight={_isLight}
                                  title={getBillingRuleLabel(t, rule, billingType)}
                                  extra={
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
                                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                        <Text style={{ fontSize: 12 }}>{t('billing_rules.low_latency', '低延迟')}</Text>
                                        <Form.Item name="doubao_fast_enabled" valuePropName="checked" style={{ margin: 0 }}>
                                          <Switch size="small" />
                                        </Form.Item>
                                      </div>
                                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                        <Text style={{ fontSize: 12 }}>{t('billing_rules.flex_tier', '低优 (Flex)')}</Text>
                                        <Form.Item name="doubao_flex_enabled" valuePropName="checked" style={{ margin: 0 }}>
                                          <Switch size="small" />
                                        </Form.Item>
                                      </div>
                                    </div>
                                  }
                                  description={hasSubTier
                                    ? t('billing_rules.doubao_chat_desc_tiers', '上限单位 K，按入出 Token 联合匹配（出空为不限）。未填子档费率按常规费率计费。')
                                    : t('billing_rules.doubao_chat_desc', '上限单位 K，按入出 Token 联合匹配（出空为不限）。')}
                                >
                                  <Form.List name="pricing_tiers" initialValue={[]}>
                                    {(fields, { add, remove }) => (
                                      <>
                                        {/* 表头 */}
                                        <Row gutter={8} style={{ marginBottom: 6, opacity: 0.6, fontSize: 11, paddingLeft: hasSubTier ? '45px' : 0 }}>
                                          <Col span={4}>{t('billing_rules.col_context_range', '上下文区间')}</Col>
                                          <Col span={4}>{t('billing_rules.col_input_non_audio', '输入(非音频)')}</Col>
                                          <Col span={3}>{t('rate_display.output_label', '输出')}</Col>
                                          <Col span={4}>{t('billing_rules.col_cache_non_audio', '缓存(非音频)')}</Col>
                                          <Col span={4}>{t('billing_rules.col_input_audio', '输入(音频)')}</Col>
                                          <Col span={4}>{t('billing_rules.col_cache_audio', '缓存(音频)')}</Col>
                                          <Col span={1}></Col>
                                        </Row>
                                        {fields.map(({ key, name, ...restField }) => (
                                          <Row key={key} gutter={8} align="middle" style={{
                                            position: 'relative',
                                            paddingLeft: hasSubTier ? '45px' : 0,
                                            marginBottom: hasSubTier ? 16 : 10,
                                            paddingTop: hasSubTier ? '10px' : '4px',
                                            paddingBottom: hasSubTier ? '10px' : '4px',
                                            borderBottom: hasSubTier ? (_isLight ? '1px dashed #e8e8e8' : '1px dashed #303030') : 'none'
                                          }}>
                                            {hasSubTier && (
                                              <div style={{ position: 'absolute', left: 0, top: '10px', display: 'flex', flexDirection: 'column', gap: '8px', flexShrink: 0 }}>
                                                <div style={{ height: '32px', display: 'flex', alignItems: 'center' }}>
                                                  <Tag color="success" style={{ margin: 0, fontSize: '10px', padding: '0 4px', lineHeight: '18px' }}>{t('billing_rules.tag_normal', '常规')}</Tag>
                                                </div>
                                                {fastEnabled && (
                                                  <div style={{ height: '32px', display: 'flex', alignItems: 'center' }}>
                                                    <Tag color="warning" style={{ margin: 0, fontSize: '10px', padding: '0 4px', lineHeight: '18px' }}>{t('billing_rules.low_latency', '低延迟')}</Tag>
                                                  </div>
                                                )}
                                                {flexEnabled && (
                                                  <div style={{ height: '32px', display: 'flex', alignItems: 'center' }}>
                                                    <Tag color="blue" style={{ margin: 0, fontSize: '10px', padding: '0 4px', lineHeight: '18px' }}>{t('billing_rules.tag_flex', '低优')}</Tag>
                                                  </div>
                                                )}
                                              </div>
                                            )}
                                            {/* 第一列：上下文区间（两个输入框） */}
                                            <Col span={4}>
                                              <Space.Compact style={{ width: '100%' }}>
                                                <Form.Item {...restField} name={[name, 'max_prompt_tokens']} rules={[{ required: true, message: '' }]} noStyle>
                                                  <InputNumber placeholder={t('billing_rules.ph_input_k', '输入(K)')} style={{ width: '50%' }} />
                                                </Form.Item>
                                                <Form.Item {...restField} name={[name, 'max_completion_tokens']} noStyle>
                                                  <InputNumber placeholder={t('billing_rules.ph_output_k', '输出(K)')} style={{ width: '50%' }} />
                                                </Form.Item>
                                              </Space.Compact>
                                            </Col>
                                            {/* 第 2-6 列：常规 / 低延迟 / 低优费率 */}
                                            {[
                                              { span: 4, field: 'prompt_rate', ph: t('billing_rules.ph_normal_non_audio', '常规·非音频'), req: true, fastPh: t('billing_rules.ph_fast_non_audio', '低延迟·非音频'), flexPh: t('billing_rules.ph_flex_non_audio', '低优·非音频') },
                                              { span: 3, field: 'completion_rate', ph: t('billing_rules.ph_normal_output', '常规·输出'), req: true, fastPh: t('billing_rules.ph_fast_output', '低延迟·输出'), flexPh: t('billing_rules.ph_flex_output', '低优·输出') },
                                              { span: 4, field: 'cached_rate', ph: t('billing_rules.ph_normal_cache', '常规·缓存'), req: false, fastPh: t('billing_rules.ph_fast_cache', '低延迟·缓存'), flexPh: t('billing_rules.ph_flex_cache', '低优·缓存') },
                                              { span: 4, field: 'audio_prompt_rate', ph: t('billing_rules.ph_normal_audio', '常规·音频'), req: false, fastPh: t('billing_rules.ph_fast_audio', '低延迟·音频'), flexPh: t('billing_rules.ph_flex_audio', '低优·音频') },
                                              { span: 4, field: 'audio_cached_rate', ph: t('billing_rules.ph_normal_audio_cache', '常规·音频缓存'), req: false, fastPh: t('billing_rules.ph_fast_audio_cache', '低延迟·音频缓存'), flexPh: t('billing_rules.ph_flex_audio_cache', '低优·音频缓存') },
                                            ].map((col) => (
                                              <Col key={col.field} span={col.span}>
                                                <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                                                  <Form.Item {...restField} name={[name, col.field]} rules={col.req ? [{ required: true }] : undefined} noStyle>
                                                    <InputNumber placeholder={col.ph} style={{ width: '100%' }} precision={6} />
                                                  </Form.Item>
                                                  {fastEnabled && (
                                                    <Form.Item {...restField} name={[name, `fast_${col.field}`]} noStyle>
                                                      <InputNumber placeholder={col.fastPh} style={{ width: '100%', borderColor: _isLight ? '#ffe7ba' : '#874d00' }} precision={6} />
                                                    </Form.Item>
                                                  )}
                                                  {flexEnabled && (
                                                    <Form.Item {...restField} name={[name, `flex_${col.field}`]} noStyle>
                                                      <InputNumber placeholder={col.flexPh} style={{ width: '100%', borderColor: _isLight ? '#bae0ff' : '#15395b' }} precision={6} />
                                                    </Form.Item>
                                                  )}
                                                </div>
                                              </Col>
                                            ))}
                                            {/* 第七列：操作区（删除按钮） */}
                                            <Col span={1} style={{ textAlign: 'right' }}>
                                              <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} size="small" />
                                            </Col>
                                          </Row>
                                        ))}
                                        <Button
                                          type="dashed"
                                          onClick={() => add()}
                                          block
                                          icon={<PlusOutlined />}
                                          style={{ marginTop: 8, height: '40px' }}
                                        >
                                          {t('billing_rules.add_doubao_tier_btn', '添加一条豆包聊天阶梯')}
                                        </Button>
                                      </>
                                    )}
                                  </Form.List>
                                  <WebSearchRateControl isLight={_isLight} currencyUnit={currencyUnit} />
                                </RuleContainer>
                              );
                            }}
                          </Form.Item>
                        );
                      }

                      return null;
                    }}
                  </Form.Item>
                </>
              )}


              {billingType === 'requests' && (
                <>
                  <Form.Item noStyle shouldUpdate={(prev, curr) => prev.billing_rule !== curr.billing_rule}>
                    {({ getFieldValue }) => {
                      const rule = getFieldValue('billing_rule');

                      if (rule === 'image_resolution') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.img_res_k_title', '图片分辨率K计费配置')}
                            description={t('billing_rules.img_res_k_desc', '按分辨率 (1k/2k/4k) 匹配单张价格，支持图生图倍率。')}
                          >
                            <Form.List name="pricing_tiers" initialValue={[]}>
                              {(fields, { add, remove }) => (
                                <>
                                  <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                    <Col span={7}>{t('billing_rules.col_resolution', '分辨率')}</Col>
                                    <Col span={6}>{t('billing_rules.col_per_image_rate', '单张费率')}</Col>
                                    <Col span={5}>{t('billing_rules.col_img_ref_mul', '有图倍率 (图生图)')}</Col>
                                    <Col span={4}>{t('common.status', '状态')}</Col>
                                  </Row>
                                  {fields.map(({ key, name, ...restField }) => (
                                    <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                      <Col span={7}>
                                        <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                          <Input placeholder={t('billing_rules.ph_res_level_1k', '分辨率等级 (如: 1k)')} style={{ width: '100%' }} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={6}>
                                        <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                          <InputNumber placeholder={t('billing_rules.col_per_image_rate', '单张费率')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={5}>
                                        <Form.Item {...restField} name={[name, 'image_ref_multiplier']} noStyle>
                                          <InputNumber placeholder={t('billing_rules.ph_ref_mul', '参考图倍率')} style={{ width: '100%' }} precision={3} step={0.1} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={4}>
                                        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                          <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                          <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} style={{ marginLeft: 8 }} />
                                        </div>
                                      </Col>
                                    </Row>
                                  ))}
                                  <Button
                                    type="dashed"
                                    onClick={() => add({ resolution: '', rate: 0, image_ref_multiplier: 1.0, enabled: true })}
                                    block
                                    icon={<PlusOutlined />}
                                    style={{ marginTop: 8, height: '40px' }}
                                  >
                                    {t('billing_rules.add_res_option_btn', '添加分辨率档位')}
                                  </Button>
                                </>
                              )}
                            </Form.List>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'image_resolution_io') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.img_res_k_io_title', '图片分辨率K（输入/生成）')}
                            description={t('billing_rules.img_res_k_io_desc', '按 1k/2k/4k 分离配置输入图与生成图单张价格。')}
                          >
                            <Form.List name="pricing_tiers" initialValue={[]}>
                              {(fields, { add, remove }) => (
                                <>
                                  <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                    <Col span={5}>{t('billing_rules.col_resolution', '分辨率')}</Col>
                                    <Col span={7}>{t('billing_rules.col_input_per_img', '输入 / 张')}</Col>
                                    <Col span={7}>{t('billing_rules.col_gen_per_img', '生成 / 张')}</Col>
                                    <Col span={5}>{t('common.status', '状态')}</Col>
                                  </Row>
                                  {fields.map(({ key, name, ...restField }) => (
                                    <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                      <Col span={5}>
                                        <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                          <Input placeholder={t('billing_rules.ph_ex_1k', '如: 1k')} style={{ width: '100%' }} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={7}>
                                        <Form.Item {...restField} name={[name, 'input_rate']} rules={[{ required: true }]} noStyle>
                                          <InputNumber placeholder={t('rate_display.input_label', '输入')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={7}>
                                        <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                          <InputNumber placeholder={t('rate_display.gen_label', '生成')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={5}>
                                        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                          <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                          <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} style={{ marginLeft: 8 }} />
                                        </div>
                                      </Col>
                                    </Row>
                                  ))}
                                  <Button
                                    type="dashed"
                                    onClick={() => add({ resolution: '', input_rate: 0, rate: 0, enabled: true })}
                                    block
                                    icon={<PlusOutlined />}
                                    style={{ marginTop: 8, height: '40px' }}
                                  >
                                    {t('billing_rules.add_res_price_tier_btn', '增加一个分辨率价格档位')}
                                  </Button>
                                </>
                              )}
                            </Form.List>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'image_size_pixel') {
                        return (
                          <Form.Item noStyle dependencies={['quality_pricing_enabled']}>
                            {({ getFieldValue: gfv }) => {
                              const qpEnabled = gfv('quality_pricing_enabled') === true;
                              return (
                                <RuleContainer
                                  isLight={_isLight}
                                  title={t('billing_rules.img_size_pixel_title', '图片分辨率像素计费配置')}
                                  extra={
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                                      <Text style={{ fontSize: 12 }}>{t('billing_rules.quality_label', '画质')}</Text>
                                      <Form.Item name="quality_pricing_enabled" valuePropName="checked" style={{ margin: 0 }}>
                                        <Switch size="small" />
                                      </Form.Item>
                                    </div>
                                  }
                                  description={`${t('billing_rules.img_size_pixel_desc_base', '按像素宽高 (如 1024x1024) 计费的生图模型。')}${qpEnabled ? t('billing_rules.img_size_pixel_desc_qp_on', '已开启画质区分，按 low/medium/high 匹配不同画质费率。') : t('billing_rules.img_size_pixel_desc_qp_off', '按 size 参数匹配单张费率，支持图生图倍率。')}`}
                                >
                                  <Form.List name="pricing_tiers" initialValue={[]}>
                                    {(fields, { add, remove }) => (
                                      <>
                                        <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                          <Col span={qpEnabled ? 5 : 7}>{t('billing_rules.col_pixel_res', '像素分辨率')}</Col>
                                          {qpEnabled ? (
                                            <>
                                              <Col span={4}>{t('billing_rules.col_quality_low', '低画质')}</Col>
                                              <Col span={4}>{t('billing_rules.col_quality_med', '中画质')}</Col>
                                              <Col span={4}>{t('billing_rules.col_quality_high', '高画质')}</Col>
                                            </>
                                          ) : (
                                            <Col span={6}>{t('billing_rules.col_per_image_rate', '单张费率')}</Col>
                                          )}
                                          <Col span={qpEnabled ? 3 : 5}>{t('billing_rules.col_img_ref_mul', '有图倍率 (图生图)')}</Col>
                                          <Col span={3}>{t('common.status', '状态')}</Col>
                                        </Row>
                                        {fields.map(({ key, name, ...restField }) => (
                                          <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                            <Col span={qpEnabled ? 5 : 7}>
                                              <Form.Item {...restField} name={[name, 'size']} rules={[{ required: true }]} noStyle>
                                                <Input placeholder={t('billing_rules.ph_ex_1024', '如: 1024x1024')} style={{ width: '100%' }} />
                                              </Form.Item>
                                            </Col>
                                            {qpEnabled ? (
                                              <>
                                                <Col span={4}>
                                                  <Form.Item {...restField} name={[name, 'rate_low']} rules={[{ required: true, message: '' }]} noStyle>
                                                    <InputNumber placeholder={t('billing_rules.col_quality_low', '低画质')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                                  </Form.Item>
                                                </Col>
                                                <Col span={4}>
                                                  <Form.Item {...restField} name={[name, 'rate_medium']} rules={[{ required: true, message: '' }]} noStyle>
                                                    <InputNumber placeholder={t('billing_rules.col_quality_med', '中画质')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                                  </Form.Item>
                                                </Col>
                                                <Col span={4}>
                                                  <Form.Item {...restField} name={[name, 'rate_high']} rules={[{ required: true, message: '' }]} noStyle>
                                                    <InputNumber placeholder={t('billing_rules.col_quality_high', '高画质')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                                  </Form.Item>
                                                </Col>
                                              </>
                                            ) : (
                                              <Col span={6}>
                                                <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                                  <InputNumber placeholder={t('billing_rules.col_per_image_rate', '单张费率')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                                </Form.Item>
                                              </Col>
                                            )}
                                            <Col span={qpEnabled ? 3 : 5}>
                                              <Form.Item {...restField} name={[name, 'image_ref_multiplier']} noStyle>
                                                <InputNumber placeholder={t('billing_rules.image_ref_mul_label', '有图倍率')} style={{ width: '100%' }} precision={3} step={0.1} min={0} addonAfter="x" />
                                              </Form.Item>
                                            </Col>
                                            <Col span={3}>
                                              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                                <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                                  <Switch size="small" />
                                                </Form.Item>
                                                <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} style={{ marginLeft: 8 }} />
                                              </div>
                                            </Col>
                                          </Row>
                                        ))}
                                        <Button
                                          type="dashed"
                                          onClick={() => add(qpEnabled
                                            ? { size: '', rate: 0, rate_low: 0, rate_medium: 0, rate_high: 0, quality_pricing: true, enabled: true, image_ref_multiplier: 1.0 }
                                            : { size: '', rate: 0, enabled: true, image_ref_multiplier: 1.0 }
                                          )}
                                          block
                                          icon={<PlusOutlined />}
                                          style={{ marginTop: 8, height: '40px' }}
                                        >
                                          {t('billing_rules.add_pixel_tier_btn', '增加一个像素分辨率价格档位')}
                                        </Button>
                                      </>
                                    )}
                                  </Form.List>
                                  <div style={{ marginTop: 16, padding: '12px 16px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: 8 }}>
                                    <Form.Item name="prompt_extend_multiplier" label={t('billing_rules.prompt_extend_mul_label', '提示词扩写倍率')} tooltip={t('billing_rules.prompt_extend_mul_tier_tip', '当请求开启 prompt_extend 时，分辨率阶梯单价将乘以该倍率 (默认 1.0)')} style={{ marginBottom: 0 }}>
                                      <InputNumber style={{ width: '100%', maxWidth: 280 }} precision={3} step={0.1} min={0} addonAfter="x" />
                                    </Form.Item>
                                  </div>
                                </RuleContainer>
                              );
                            }}
                          </Form.Item>
                        );
                      }

                      if (rule === 'volc_seedream_pro') {
                        return (
                          <Form.Item noStyle dependencies={['layer_pricing_enabled']}>
                            {({ getFieldValue: gfv }) => {
                              const layerEnabled = gfv('layer_pricing_enabled') === true;
                              return (
                                <RuleContainer
                                  isLight={_isLight}
                                  title={t('billing_rules.volc_seedream_title', '火山Seedream 计费配置')}
                                  extra={
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                      <Text style={{ fontSize: 12 }}>{t('billing_rules.layer_split_label', '图层拆分')}</Text>
                                      <Form.Item name="layer_pricing_enabled" valuePropName="checked" style={{ margin: 0 }}>
                                        <Switch size="small" />
                                      </Form.Item>
                                    </div>
                                  }
                                  description={layerEnabled
                                    ? t('billing_rules.volc_seedream_desc_layer', '输入超免按张计（默认免 1 张），输出逐张按像素档累加。官方 ≤261万 0.30/图层 0.15，>261万 0.60/0.30（layer_decomposition=true 用图层价，空回退单图）。')
                                    : t('billing_rules.volc_seedream_desc', '输入超免按张计（默认免 1 张），输出逐张按像素档累加。官方 ≤261万 0.30，>261万 0.60。')}
                                >
                                  <Row gutter={16} style={{ marginBottom: 16 }}>
                                    <Col span={12}>
                                      {renderInputImagePriceField(1)}
                                    </Col>
                                    <Col span={12}>
                                      <Form.Item
                                        name="free_image_count"
                                        label={t('billing_rules.free_image_count_label', '输入图免费张数')}
                                        tooltip={t('billing_rules.free_image_count_tip_1', '不超过该数量的输入参考图不计费；默认 1 张，设 0 则每张均计费')}
                                        initialValue={1}
                                        rules={[{ required: true, message: t('billing_rules.err_free_image_count_required', '请输入免费张数') }]}
                                        style={{ marginBottom: 0 }}
                                      >
                                        <InputNumber style={{ width: '100%' }} precision={0} min={0} step={1} addonAfter={t('forward_rules.image_unit', '张')} />
                                      </Form.Item>
                                    </Col>
                                  </Row>

                                  <Form.Item label={t('billing_rules.output_pixel_tier_label', '输出图像素阶梯单价')} required style={{ marginBottom: 0 }}>
                                    <Form.List name="pricing_tiers" initialValue={[]}>
                                      {(fields, { add, remove }) => (
                                        <>
                                          <Row gutter={8} style={{ marginBottom: 6, opacity: 0.6, fontSize: 11, paddingLeft: layerEnabled ? 45 : 0 }}>
                                            <Col span={layerEnabled ? 8 : 10}>{t('billing_rules.col_max_pixels_wan', '总像素上限 (万像素)')}</Col>
                                            <Col span={layerEnabled ? 12 : 10}>{layerEnabled ? t('billing_rules.col_unit_price_per_img', { unit: currencyUnit, defaultValue: `单价 (${currencyUnit}/张)` }) : t('billing_rules.col_single_rate_per_img', { unit: currencyUnit, defaultValue: `单图费率 (${currencyUnit}/张)` })}</Col>
                                            <Col span={4}>{t('common.status', '状态')}</Col>
                                          </Row>
                                          {fields.map(({ key, name, ...restField }) => (
                                            <Row key={key} gutter={8} align="middle" style={{
                                              position: 'relative',
                                              paddingLeft: layerEnabled ? 45 : 0,
                                              marginBottom: layerEnabled ? 16 : 12,
                                              paddingTop: layerEnabled ? 10 : 0,
                                              paddingBottom: layerEnabled ? 10 : 0,
                                              borderBottom: layerEnabled ? (_isLight ? '1px dashed #e8e8e8' : '1px dashed #303030') : 'none',
                                            }}>
                                              {layerEnabled && (
                                                <div style={{ position: 'absolute', left: 0, top: 10, display: 'flex', flexDirection: 'column', gap: 8 }}>
                                                  <div style={{ height: 32, display: 'flex', alignItems: 'center' }}>
                                                    <Tag color="success" style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '18px' }}>{t('rate_display.single_image', '单图')}</Tag>
                                                  </div>
                                                  <div style={{ height: 32, display: 'flex', alignItems: 'center' }}>
                                                    <Tag color="warning" style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '18px' }}>{t('rate_display.layer', '图层')}</Tag>
                                                  </div>
                                                </div>
                                              )}
                                              <Col span={layerEnabled ? 8 : 10}>
                                                <Form.Item {...restField} name={[name, 'max_pixels_wan']} rules={[{ required: true, message: t('billing_rules.err_max_pixels_required', '像素上限') }]} noStyle>
                                                  <InputNumber placeholder={t('billing_rules.ph_ex_261', '例如: 261')} style={{ width: '100%' }} precision={2} />
                                                </Form.Item>
                                              </Col>
                                              <Col span={layerEnabled ? 12 : 10}>
                                                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                                                  <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true, message: t('billing_rules.err_single_rate_required', '单图费率') }]} noStyle>
                                                    <InputNumber placeholder={layerEnabled ? t('rate_display.single_image', '单图') : t('billing_rules.ph_ex_030', '例如: 0.30')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                                  </Form.Item>
                                                  {layerEnabled && (
                                                    <Form.Item {...restField} name={[name, 'layer_rate']} noStyle>
                                                      <InputNumber placeholder={t('billing_rules.ph_layer_fallback', '图层（空则回退单图）')} style={{ width: '100%', borderColor: _isLight ? '#ffe7ba' : '#874d00' }} precision={6} addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')} />
                                                    </Form.Item>
                                                  )}
                                                </div>
                                              </Col>
                                              <Col span={4}>
                                                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                                  <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                                    <Switch size="small" />
                                                  </Form.Item>
                                                  <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} />
                                                </div>
                                              </Col>
                                            </Row>
                                          ))}
                                          <Button
                                            type="dashed"
                                            onClick={() => add(layerEnabled
                                              ? { max_pixels_wan: 261, rate: 0.30, layer_rate: 0.15, enabled: true }
                                              : { max_pixels_wan: 261, rate: 0.30, enabled: true }
                                            )}
                                            block
                                            icon={<PlusOutlined />}
                                            style={{ marginTop: 8, height: 40 }}
                                          >
                                            {t('billing_rules.add_pixel_step_btn', '增加一个像素阶梯')}
                                          </Button>
                                        </>
                                      )}
                                    </Form.List>
                                  </Form.Item>
                                </RuleContainer>
                              );
                            }}
                          </Form.Item>
                        );
                      }

                      if (rule === 'vidu_image') {
                        // 腾讯云 Vidu 图片精确查表
                        const viduImgAttrs = ['text', 'img2img', 'ref_1_3', 'ref_4_7'];
                        const viduImgRes = ['1k', '2k', '4k'];
                        const viduImgAttrLabels: Record<string, string> = {
                          text: t('billing_rules.vidu_img_text', '文生图'),
                          img2img: t('billing_rules.vidu_img_img2img', '图生图'),
                          ref_1_3: t('billing_rules.vidu_img_ref_1_3', '参考生图 2~3张'),
                          ref_4_7: t('billing_rules.vidu_img_ref_4_7', '参考生图 4~7张'),
                        };
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.vidu_image_title', 'Vidu 图片价格表')}
                            description={t('billing_rules.vidu_image_desc', '适用腾讯云 Vidu 等生图模型，按文生图/图生图/参考生图及分辨率组合查表计费。')}
                          >
                            <div style={{ padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: 8 }}>
                              <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 12 }}>{t('billing_rules.exact_table_per_img', '精确价格表 (单价/张)')}</Text>
                              {viduImgAttrs.map(attr => viduImgRes.map(res => {
                                const key = `${attr}|${res}`;
                                const isDisabled = viduImageDisabledKeys.includes(key);
                                return (
                                  <PriceTableRow
                                    key={key}
                                    label={`${viduImgAttrLabels[attr] || attr} / ${res}`}
                                    value={viduImagePriceTable[key] ?? 0}
                                    isDisabled={isDisabled}
                                    step={0.01}
                                    addonAfter={t('rate_display.per_image', '/ 张').replace(/\s+/g, '')}
                                    onChange={(val) => setViduImagePriceTable(prev => ({ ...prev, [key]: val }))}
                                    onActiveChange={(checked) => setViduImageDisabledKeys(prev => checked ? prev.filter(k => k !== key) : [...prev, key])}
                                  />
                                );
                              })).flat()}
                            </div>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'volc_image_enhance') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.volc_image_enhance_title', '火山图像增强价格表')}
                            description={t('billing_rules.volc_image_enhance_desc', '按 tool_version 版本计千次单价（未关闭档位按最高价保底，请求拦截已关闭档位）。')}
                          >
                            <div style={{ padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: 8 }}>
                              <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 12 }}>
                                {t('billing_rules.exact_price_table_per_1k', '精确价格表 (单价/千次)')}
                              </Text>
                              {VOLC_IMAGE_ENHANCE_VERSIONS.map(([key, labelKey, fallback, def]) => (
                                <PriceTableRow
                                  key={key}
                                  label={t(labelKey, fallback)}
                                  value={volcImageEnhancePriceTable[key] ?? def}
                                  isDisabled={volcImageEnhanceDisabledKeys.includes(key)}
                                  step={0.1}
                                  addonAfter={t('rate_display.per_1k_requests', '/千次')}
                                  onChange={(val) => setVolcImageEnhancePriceTable(prev => ({ ...prev, [key]: val }))}
                                  onActiveChange={(checked) => setVolcImageEnhanceDisabledKeys(prev => checked ? prev.filter(k => k !== key) : [...prev, key])}
                                />
                              ))}
                            </div>
                          </RuleContainer>
                        );
                      }

                      const ruleLabels: Record<string, string> = {
                        fixed: t('billing_rules.fixed_rate_config_title', '固定费率配置'),
                        per_image: t('billing_rules.per_image_config_title', '按张收费配置'),
                        characters: t('billing_rules.characters_config_title', '字符计费配置'),
                      };
                      const supportsReqUnit = rule === 'standard' || rule === 'fixed' || !rule;
                      return (
                        <Form.Item noStyle shouldUpdate={(prev, curr) => prev.request_unit !== curr.request_unit}>
                          {({ getFieldValue: getReqField }) => {
                            const reqUnit = supportsReqUnit && getReqField('request_unit') === 'per_1k' ? 'per_1k' : 'per_request';
                            return (
                              <RuleContainer isLight={_isLight} title={ruleLabels[rule] || t('billing_rules.default_req_config_title', '常规计费配置')}>
                                <Row gutter={16}>
                                  <Col span={12}>
                                    <Form.Item
                                      name="fixed_rate"
                                      label={reqUnit === 'per_1k' ? t('billing_rules.fixed_rate_per_1k', '单价 (每千次)') : t('models.fixed_rate')}
                                      rules={[{ required: true }]}
                                      style={{ marginBottom: 0 }}
                                    >
                                      <InputNumber
                                        style={{ width: '100%' }}
                                        precision={6}
                                        addonAfter={
                                          rule === 'per_image'
                                            ? t('rate_display.per_image', '/ 张')
                                            : rule === 'characters'
                                              ? t('rate_display.per_10k_chars', '/ 万字符')
                                              : reqUnit === 'per_1k'
                                                ? t('rate_display.per_1k_requests', '/千次')
                                                : '/ Request'
                                        }
                                      />
                                    </Form.Item>
                                  </Col>
                                  {supportsReqUnit && (
                                    <Col span={6}>
                                      <Form.Item name="request_unit" label={t('billing_rules.billing_unit_label', '计费单位')} style={{ marginBottom: 0 }}>
                                        <Select>
                                          <Select.Option value="per_request">{t('billing_rules.unit_per_request', '按次 (/次)')}</Select.Option>
                                          <Select.Option value="per_1k">{t('billing_rules.unit_per_1k', '按千次 (/千次)')}</Select.Option>
                                        </Select>
                                      </Form.Item>
                                    </Col>
                                  )}
                                  {rule === 'per_image' && (
                                    <>
                                      <Col span={6}>
                                        <Form.Item name="prompt_extend_multiplier" label={t('billing_rules.prompt_extend_mul_label', '提示词扩写倍率')} tooltip={t('billing_rules.prompt_extend_mul_tip', '当请求开启 prompt_extend 时，单价将乘以该倍率 (默认 1.0)')} style={{ marginBottom: 0 }}>
                                          <InputNumber style={{ width: '100%' }} precision={3} step={0.1} min={0} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={6}>
                                        <Form.Item name="image_ref_multiplier" label={t('billing_rules.image_ref_mul_label', '有图倍率')} tooltip={t('billing_rules.image_ref_mul_tip', '当请求包含参考图（图生图）时，单价将乘以该倍率 (默认 1.0，不生效)')} style={{ marginBottom: 0 }}>
                                          <InputNumber style={{ width: '100%' }} precision={3} step={0.1} min={0} />
                                        </Form.Item>
                                      </Col>
                                    </>
                                  )}
                                </Row>
                              </RuleContainer>
                            );
                          }}
                        </Form.Item>
                      );
                    }}
                  </Form.Item>
                </>
              )}

              {billingType === 'duration' && (
                <>
                  <Form.Item noStyle shouldUpdate={(prev, curr) => prev.billing_rule !== curr.billing_rule || prev.duration_unit !== curr.duration_unit}>
                    {({ getFieldValue }) => {
                      const rule = getFieldValue('billing_rule');
                      const isPerMinute = getFieldValue('duration_unit') === 'minute';
                      const durAddon = isPerMinute ? t('rate_display.per_minute', '/分钟') : t('rate_display.per_second', '/秒');
                      const durColLabel = isPerMinute ? t('billing_rules.col_min_rate', '分钟单价') : t('billing_rules.col_sec_rate', '秒单价');

                      if (rule === 'video_quality') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.video_quality_title', '画质与帧率阶梯配置')}
                            description={
                              isPerMinute
                                ? t('billing_rules.video_quality_min_desc', '按分辨率（短边判定，支持 720p~8K）和帧率（≤30 / 30~60 / >60fps）定分钟单价，底层精确到毫秒折算。')
                                : t('billing_rules.video_quality_desc', '按分辨率和帧率（≤30 / 30~60 / >60fps）定秒单价。有参考视频时长则与输出时长相加，否则只算输出。')
                            }
                            extra={
                              <Form.Item name="duration_unit" style={{ marginBottom: 0 }}>
                                <Select size="small" style={{ width: 130 }}>
                                  <Select.Option value="second">{t('billing_rules.unit_second', '按秒 (/秒)')}</Select.Option>
                                  <Select.Option value="minute">{t('billing_rules.unit_minute', '按分钟 (/分钟)')}</Select.Option>
                                </Select>
                              </Form.Item>
                            }
                          >
                            <Form.List name="pricing_tiers" initialValue={[]}>
                              {(fields, { add, remove }) => (
                                <>
                                  <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                    <Col span={8}>{t('billing_rules.col_res_spec_1080p', '分辨率规格 (如: 1080p)')}</Col>
                                    <Col span={7}>{t('billing_rules.col_fps_range', '帧率范围')}</Col>
                                    <Col span={6}>{durColLabel}</Col>
                                    <Col span={3}>{t('common.status', '状态')}</Col>
                                  </Row>
                                  {fields.map(({ key, name, ...restField }) => (
                                    <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                      <Col span={8}>
                                        <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                          <Input placeholder={t('billing_rules.ph_ex_1080p_4k', '如: 720p, 1080p, 2k, 4k, 6k, 8k')} style={{ width: '100%' }} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={7}>
                                        <Form.Item {...restField} name={[name, 'fps_range']} rules={[{ required: true }]} noStyle>
                                          <Select placeholder={t('billing_rules.ph_select_fps_range', '选择帧率范围')} style={{ width: '100%' }}>
                                            <Select.Option value="<=30">≤30fps</Select.Option>
                                            <Select.Option value="30-60">30~60fps</Select.Option>
                                            <Select.Option value=">60">{">"}60fps</Select.Option>
                                            <Select.Option value=">30">{">"}30fps</Select.Option>
                                          </Select>
                                        </Form.Item>
                                      </Col>
                                      <Col span={6}>
                                        <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                          <InputNumber placeholder={durColLabel} style={{ width: '100%' }} precision={6} addonAfter={durAddon} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={3}>
                                        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                          <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                          <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} style={{ marginLeft: 8 }} />
                                        </div>
                                      </Col>
                                    </Row>
                                  ))}
                                  <Button type="dashed" onClick={() => add({ resolution: '1080p', fps_range: '<=30', rate: 0, enabled: true })} block icon={<PlusOutlined />} style={{ marginTop: 8, height: '40px' }}>
                                    {t('billing_rules.add_quality_tier_btn', '添加画质阶梯')}
                                  </Button>
                                </>
                              )}
                            </Form.List>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'video_resolution') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.video_res_title', '分辨率阶梯计费配置')}
                            description={t('billing_rules.video_res_desc', '按 720p/1080p/4k 等分辨率定秒单价。有参考视频时长则与输出时长相加，否则只算输出。')}
                          >
                            <Form.List name="pricing_tiers" initialValue={[]}>
                              {(fields, { add, remove }) => (
                                <>
                                  <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                    <Col span={7}>{t('billing_rules.col_resolution', '分辨率')}</Col>
                                    <Col span={7}>{t('billing_rules.col_sec_rate', '秒单价')}</Col>
                                    <Col span={5}>{t('common.status', '状态')}</Col>
                                  </Row>
                                  {fields.map(({ key, name, ...restField }) => (
                                    <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                      <Col span={7}>
                                        <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                          <Input placeholder={t('billing_rules.ph_ex_720p', '如: 720p')} style={{ width: '100%' }} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={7}>
                                        <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                          <InputNumber placeholder={t('billing_rules.col_sec_rate', '秒单价')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_second', '/秒')} />
                                        </Form.Item>
                                      </Col>
                                      <Col span={5}>
                                        <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                          <Switch size="small" />
                                        </Form.Item>
                                      </Col>
                                      <Col span={2} style={{ textAlign: 'right' }}>
                                        <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} />
                                      </Col>
                                    </Row>
                                  ))}
                                  <Button type="dashed" onClick={() => add({ resolution: '', rate: 0, enabled: true })} block icon={<PlusOutlined />} style={{ marginTop: 8, height: '40px' }}>
                                    {t('billing_rules.add_res_option_btn', '添加分辨率档位')}
                                  </Button>
                                </>
                              )}
                            </Form.List>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'minimax_h3') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.minimax_h3_title', 'MiniMax 视频 (秒价+参考图)')}
                            description={t('billing_rules.minimax_h3_desc', '按分辨率定秒单价，超额参考图按张另加。有参考视频时长则与输出时长相加，否则只算输出。')}
                          >
                            <Row gutter={16} style={{ marginBottom: 16 }}>
                              <Col span={12}>
                                {renderInputImagePriceField(5)}
                              </Col>
                              <Col span={12}>
                                <Form.Item
                                  name="free_image_count"
                                  label={t('billing_rules.free_image_count_label', '输入图免费张数')}
                                  tooltip={t('billing_rules.free_image_count_tip_5', '不超过该数量的输入参考图不计费；默认 5 张')}
                                  initialValue={5}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_free_count', '请输入免费张数') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} step={1} addonAfter={t('billing_rules.unit_sheet', '张')} />
                                </Form.Item>
                              </Col>
                            </Row>

                            <Form.Item label={t('billing_rules.video_res_sec_rate_label', '视频分辨率秒单价')} required style={{ marginBottom: 0 }}>
                              <Form.List name="pricing_tiers" initialValue={[]}>
                                {(fields, { add, remove }) => (
                                  <>
                                    <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                      <Col span={7}>{t('billing_rules.col_resolution', '分辨率')}</Col>
                                      <Col span={7}>{t('billing_rules.col_sec_rate', '秒单价')}</Col>
                                      <Col span={5}>{t('common.status', '状态')}</Col>
                                    </Row>
                                    {fields.map(({ key, name, ...restField }) => (
                                      <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                        <Col span={7}>
                                          <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                            <Input placeholder={t('billing_rules.ph_ex_2k_768p', '如: 2k / 768p')} style={{ width: '100%' }} />
                                          </Form.Item>
                                        </Col>
                                        <Col span={7}>
                                          <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                            <InputNumber placeholder={t('billing_rules.col_sec_rate', '秒单价')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_second', '/秒')} />
                                          </Form.Item>
                                        </Col>
                                        <Col span={5}>
                                          <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                        </Col>
                                        <Col span={2} style={{ textAlign: 'right' }}>
                                          <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} />
                                        </Col>
                                      </Row>
                                    ))}
                                    <Button
                                      type="dashed"
                                      onClick={() => add({ resolution: '2k', rate: 0.8, enabled: true })}
                                      block
                                      icon={<PlusOutlined />}
                                      style={{ marginTop: 8, height: '40px' }}
                                    >
                                      {t('billing_rules.add_res_price_tier_btn', '增加一个分辨率价格档位')}
                                    </Button>
                                  </>
                                )}
                              </Form.List>
                            </Form.Item>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'video_seconds_io') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.video_seconds_io_title', '双向秒价 + 参考图计费配置')}
                            description={t('billing_rules.video_seconds_io_desc', '输入参考时长与生成时长分别按秒计费，超额参考图按张累加。')}
                          >
                            <Row gutter={16} style={{ marginBottom: 16 }}>
                              <Col span={12}>
                                {renderInputImagePriceField(5)}
                              </Col>
                              <Col span={12}>
                                <Form.Item
                                  name="free_image_count"
                                  label={t('billing_rules.free_image_count_label', '输入图免费张数')}
                                  tooltip={t('billing_rules.free_image_count_tip_5', '不超过该数量的输入参考图不计费；默认 5 张')}
                                  initialValue={5}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_free_count', '请输入免费张数') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} step={1} addonAfter={t('billing_rules.unit_sheet', '张')} />
                                </Form.Item>
                              </Col>
                            </Row>

                            <Form.Item label={t('billing_rules.video_res_sec_io_label', '视频分辨率秒单价（输入参考 / 输出生成）')} required style={{ marginBottom: 0 }}>
                              <Form.List name="pricing_tiers" initialValue={[]}>
                                {(fields, { add, remove }) => (
                                  <>
                                    <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                      <Col span={5}>{t('billing_rules.col_resolution', '分辨率')}</Col>
                                      <Col span={7}>{t('billing_rules.col_input_sec_rate', '输入秒单价')}</Col>
                                      <Col span={7}>{t('billing_rules.col_gen_sec_rate', '生成秒单价')}</Col>
                                      <Col span={5}>{t('common.status', '状态')}</Col>
                                    </Row>
                                    {fields.map(({ key, name, ...restField }) => (
                                      <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                        <Col span={5}>
                                          <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                            <Input placeholder={t('billing_rules.ph_ex_2k_768p', '如: 2k / 768p')} style={{ width: '100%' }} />
                                          </Form.Item>
                                        </Col>
                                        <Col span={7}>
                                          <Form.Item {...restField} name={[name, 'input_rate']} rules={[{ required: true }]} noStyle>
                                            <InputNumber placeholder={t('models.input_rate')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_second', '/秒')} />
                                          </Form.Item>
                                        </Col>
                                        <Col span={7}>
                                          <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                            <InputNumber placeholder={t('billing_rules.ph_gen_rate', '生成单价')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_second', '/秒')} />
                                          </Form.Item>
                                        </Col>
                                        <Col span={5}>
                                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                            <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                              <Switch size="small" />
                                            </Form.Item>
                                            <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} style={{ marginLeft: 8 }} />
                                          </div>
                                        </Col>
                                      </Row>
                                    ))}
                                    <Button
                                      type="dashed"
                                      onClick={() => add({ resolution: '2k', input_rate: 0, rate: 0.8, enabled: true })}
                                      block
                                      icon={<PlusOutlined />}
                                      style={{ marginTop: 8, height: '40px' }}
                                    >
                                      {t('billing_rules.add_res_option_btn', '添加分辨率档位')}
                                    </Button>
                                  </>
                                )}
                              </Form.List>
                            </Form.Item>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'video_seconds_ref') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.video_seconds_ref_title', '双向秒价 + 参考视频计费配置')}
                            description={t('billing_rules.video_seconds_ref_desc', '区分有无参考视频的秒单价（支持开启/关闭），超额参考图按张累加。')}
                          >
                            <Row gutter={16} style={{ marginBottom: 16 }}>
                              <Col span={8}>
                                {renderInputImagePriceField(5)}
                              </Col>
                              <Col span={8}>
                                <Form.Item
                                  name="free_image_count"
                                  label={t('billing_rules.free_image_count_label', '输入图免费张数')}
                                  tooltip={t('billing_rules.free_image_count_tip_5', '不超过该数量的输入参考图不计费；默认 5 张')}
                                  initialValue={5}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_free_count', '请输入免费张数') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} step={1} addonAfter={t('billing_rules.unit_sheet', '张')} />
                                </Form.Item>
                              </Col>
                              <Col span={8}>
                                <Form.Item
                                  name="enable_video_ref"
                                  label={t('billing_rules.enable_video_ref_label', '区分有无参考视频定价')}
                                  tooltip={t('billing_rules.enable_video_ref_tip', '开启后可分别设置无参考视频与有参考视频的秒单价；关闭则使用统一的双向秒单价')}
                                  valuePropName="checked"
                                  initialValue={true}
                                  style={{ marginBottom: 0 }}
                                >
                                  <Switch checkedChildren={t('billing_rules.switch_on', '已开启')} unCheckedChildren={t('billing_rules.switch_off', '已关闭')} />
                                </Form.Item>
                              </Col>
                            </Row>

                            <Form.Item
                              noStyle
                              shouldUpdate={(prev, curr) => prev.enable_video_ref !== curr.enable_video_ref}
                            >
                              {({ getFieldValue: getRefVal }) => {
                                const isRefAware = getRefVal('enable_video_ref') !== false;
                                return (
                                  <Form.Item
                                    label={isRefAware ? t('billing_rules.video_res_sec_ref_label', '视频分辨率秒单价 (区分有/无参考视频)') : t('billing_rules.video_res_sec_io_label', '视频分辨率秒单价（输入参考 / 输出生成）')}
                                    required
                                    style={{ marginBottom: 0 }}
                                  >
                                    <Form.List name="pricing_tiers" initialValue={[]}>
                                      {(fields, { add, remove }) => (
                                        <>
                                          {isRefAware ? (
                                            <>
                                              <Row gutter={12} style={{ marginBottom: 8, opacity: 0.7, fontSize: 12, fontWeight: 500 }}>
                                                <Col span={6}>{t('billing_rules.col_resolution', '分辨率')}</Col>
                                                <Col span={5}>{t('billing_rules.col_no_ref_gen_rate', '无参考-生成单价')}</Col>
                                                <Col span={5}>{t('billing_rules.col_ref_input_rate', '有参考-输入单价')}</Col>
                                                <Col span={5}>{t('billing_rules.col_ref_gen_rate', '有参考-生成单价')}</Col>
                                                <Col span={3}>{t('billing_rules.col_status_action', '状态/操作')}</Col>
                                              </Row>
                                              {fields.map(({ key, name, ...restField }) => (
                                                <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                                  <Col span={6}>
                                                    <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true, message: t('billing_rules.err_fill_res', '请填分辨率') }]} noStyle>
                                                      <Input placeholder={t('billing_rules.ph_ex_720p', '如: 720p')} style={{ width: '100%' }} />
                                                    </Form.Item>
                                                  </Col>
                                                  <Col span={5}>
                                                    <Form.Item {...restField} name={[name, 'rate_no_ref']} rules={[{ required: true, message: t('billing_rules.err_fill_no_ref_gen', '请填无参考生成单价') }]} noStyle>
                                                      <InputNumber placeholder={t('billing_rules.ph_gen_rate', '生成单价')} style={{ width: '100%' }} precision={6} min={0} addonAfter={t('rate_display.per_second', '/秒')} />
                                                    </Form.Item>
                                                  </Col>
                                                  <Col span={5}>
                                                    <Form.Item {...restField} name={[name, 'input_rate_ref']} rules={[{ required: true, message: t('billing_rules.err_fill_ref_input', '请填有参考输入单价') }]} noStyle>
                                                      <InputNumber placeholder={t('models.input_rate')} style={{ width: '100%' }} precision={6} min={0} addonAfter={t('rate_display.per_second', '/秒')} />
                                                    </Form.Item>
                                                  </Col>
                                                  <Col span={5}>
                                                    <Form.Item {...restField} name={[name, 'rate_ref']} rules={[{ required: true, message: t('billing_rules.err_fill_ref_gen', '请填有参考生成单价') }]} noStyle>
                                                      <InputNumber placeholder={t('billing_rules.ph_gen_rate', '生成单价')} style={{ width: '100%' }} precision={6} min={0} addonAfter={t('rate_display.per_second', '/秒')} />
                                                    </Form.Item>
                                                  </Col>
                                                  <Col span={3}>
                                                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                                      <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                                        <Switch size="small" />
                                                      </Form.Item>
                                                      <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} style={{ marginLeft: 8 }} />
                                                    </div>
                                                  </Col>
                                                </Row>
                                              ))}
                                              <Button
                                                type="dashed"
                                                onClick={() => add({
                                                  resolution: '720p',
                                                  rate_no_ref: 1.188,
                                                  input_rate_ref: 0.74,
                                                  rate_ref: 0.74,
                                                  rate: 1.188,
                                                  input_rate: 0.74,
                                                  enabled: true
                                                })}
                                                block
                                                icon={<PlusOutlined />}
                                                style={{ marginTop: 8, height: '40px' }}
                                              >
                                                {t('billing_rules.add_res_option_btn', '添加分辨率档位')}
                                              </Button>
                                            </>
                                          ) : (
                                            <>
                                              <Row gutter={12} style={{ marginBottom: 8, opacity: 0.5, fontSize: 12 }}>
                                                <Col span={6}>{t('billing_rules.col_resolution', '分辨率')}</Col>
                                                <Col span={7}>{t('billing_rules.col_input_sec_rate', '输入秒单价')}</Col>
                                                <Col span={7}>{t('billing_rules.col_gen_sec_rate', '生成秒单价')}</Col>
                                                <Col span={4}>{t('common.status', '状态')}</Col>
                                              </Row>
                                              {fields.map(({ key, name, ...restField }) => (
                                                <Row key={key} gutter={12} align="middle" style={{ marginBottom: 12 }}>
                                                  <Col span={6}>
                                                    <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                                      <Input placeholder={t('billing_rules.ph_ex_720p', '如: 720p')} style={{ width: '100%' }} />
                                                    </Form.Item>
                                                  </Col>
                                                  <Col span={7}>
                                                    <Form.Item {...restField} name={[name, 'input_rate']} rules={[{ required: true }]} noStyle>
                                                      <InputNumber placeholder={t('models.input_rate')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_second', '/秒')} />
                                                    </Form.Item>
                                                  </Col>
                                                  <Col span={7}>
                                                    <Form.Item {...restField} name={[name, 'rate']} rules={[{ required: true }]} noStyle>
                                                      <InputNumber placeholder={t('billing_rules.ph_gen_rate', '生成单价')} style={{ width: '100%' }} precision={6} addonAfter={t('rate_display.per_second', '/秒')} />
                                                    </Form.Item>
                                                  </Col>
                                                  <Col span={4}>
                                                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                                                      <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ marginBottom: 0 }}>
                                                        <Switch size="small" />
                                                      </Form.Item>
                                                      <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} style={{ marginLeft: 8 }} />
                                                    </div>
                                                  </Col>
                                                </Row>
                                              ))}
                                              <Button
                                                type="dashed"
                                                onClick={() => add({ resolution: '720p', input_rate: 0, rate: 0.8, enabled: true })}
                                                block
                                                icon={<PlusOutlined />}
                                                style={{ marginTop: 8, height: '40px' }}
                                              >
                                                {t('billing_rules.add_res_option_btn', '添加分辨率档位')}
                                              </Button>
                                            </>
                                          )}
                                        </>
                                      )}
                                    </Form.List>
                                  </Form.Item>
                                );
                              }}
                            </Form.Item>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'fal_ref_video') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.fal_ref_video_title', 'fal H3-MAX 计费配置')}
                            description={t('billing_rules.fal_ref_video_desc', '成片按秒计费，参考素材（图/音/视）共享 Token 池超额扣费。')}
                          >
                            <Row gutter={16} style={{ marginBottom: 16 }}>
                              <Col span={12}>
                                <Form.Item
                                  name="duration_rate"
                                  label={t('billing_rules.fal_duration_rate_label', '成片生成秒单价')}
                                  tooltip={t('billing_rules.fal_duration_rate_tip', '每秒成片生成费用（官方原价 0.08 美元/秒，需自行折算为系统货币单位）')}
                                  initialValue={0.08}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_fal_duration_rate', '请输入成片生成秒单价') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={6} min={0} addonAfter={perSecondSuffix} />
                                </Form.Item>
                              </Col>
                              <Col span={12}>
                                <Form.Item
                                  name="free_ref_tokens"
                                  label={t('billing_rules.fal_free_ref_tokens_label', '参考素材免费 Token 额度')}
                                  tooltip={t('billing_rules.fal_free_ref_tokens_tip', '请求中所有图片、视频、音频参考素材共同折算为 Token，该额度内不计费，默认 4096')}
                                  initialValue={4096}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_free_token_quota', '请输入免费 Token 额度') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} step={1} addonAfter="Token" />
                                </Form.Item>
                              </Col>
                            </Row>

                            <Row gutter={16} style={{ marginBottom: 16 }}>
                              {(['480p', '768p', '1080p'] as const).map((resolution) => (
                                <Col span={8} key={resolution}>
                                  <Form.Item name={`merchant_fal_${resolution}`} label={`商户 ${resolution} 成片秒价`} tooltip="按系统货币填写全部三档；未配置时商户仅能使用原有 768p 单价。" style={{ marginBottom: 0 }}>
                                    <InputNumber style={{ width: '100%' }} precision={6} min={0} addonAfter={`${currencyUnit}/秒`} />
                                  </Form.Item>
                                </Col>
                              ))}
                            </Row>

                            <Row gutter={16} style={{ marginBottom: 16 }}>
                              <Col span={12}>
                                <Form.Item
                                  name="ref_token_rate_per_1k"
                                  label={t('billing_rules.fal_ref_excess_rate_label', '参考素材超额单价')}
                                  tooltip={t('billing_rules.fal_ref_excess_rate_tip', '超出免费额度后，每 1000 个参考 Token 的价格（官方原价 0.02 美元/千Token，需自行折算为系统货币单位）')}
                                  initialValue={0.02}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_excess_rate', '请输入超额单价') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={6} min={0} addonAfter={t('billing_rules.currency_per_1k_token', { currency: currencyUnit, defaultValue: '{{currency}}/千Token' })} />
                                </Form.Item>
                              </Col>
                              <Col span={12}>
                                <Form.Item
                                  name="image_tokens_default"
                                  label={t('billing_rules.fal_img_tokens_default_label', '默认图片 Token 数')}
                                  tooltip={t('billing_rules.fal_img_tokens_default_tip', '每张 1024x1024 参考图片折算 Token 数，默认 1024')}
                                  initialValue={1024}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_img_tokens', '请输入默认图片 Token 数') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} step={1} addonAfter={t('billing_rules.unit_token_per_sheet', 'Token/张')} />
                                </Form.Item>
                              </Col>
                            </Row>

                            <Row gutter={16} style={{ marginBottom: 16 }}>
                              <Col span={8}>
                                <Form.Item
                                  name="video_ref_tokens_480p"
                                  label={t('billing_rules.fal_480p_tokens_label', '480p 参考视频每秒 Token')}
                                  tooltip={t('billing_rules.fal_480p_tokens_tip', '生成 480p 分辨率时，参考视频每秒折算的 Token 数，默认 2886')}
                                  initialValue={2886}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_token_count', '请输入 Token 数') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} addonAfter="Token/s" />
                                </Form.Item>
                              </Col>
                              <Col span={8}>
                                <Form.Item
                                  name="video_ref_tokens_768p"
                                  label={t('billing_rules.fal_768p_tokens_label', '768p 参考视频每秒 Token')}
                                  tooltip={t('billing_rules.fal_768p_tokens_tip', '生成 768p 分辨率时，参考视频每秒折算的 Token 数，默认 7459')}
                                  initialValue={7459}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_token_count', '请输入 Token 数') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} addonAfter="Token/s" />
                                </Form.Item>
                              </Col>
                              <Col span={8}>
                                <Form.Item
                                  name="audio_ref_tokens_per_sec"
                                  label={t('billing_rules.fal_audio_tokens_label', '参考音频每秒 Token')}
                                  tooltip={t('billing_rules.fal_audio_tokens_tip', '参考音频每秒折算的 Token 数，默认 80')}
                                  initialValue={80}
                                  rules={[{ required: true, message: t('billing_rules.err_enter_token_count', '请输入 Token 数') }]}
                                  style={{ marginBottom: 0 }}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={0} min={0} addonAfter="Token/s" />
                                </Form.Item>
                              </Col>
                            </Row>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'kling_video') {
                        return (
                          <Form.Item noStyle dependencies={['kling_use_price_table', 'kling_enable_mode', 'kling_enable_sound', 'kling_enable_video_ref']}>
                            {({ getFieldValue }) => {
                              const usePT = getFieldValue('kling_use_price_table');
                              const eMode = getFieldValue('kling_enable_mode') !== false;
                              const eSound = getFieldValue('kling_enable_sound') !== false;
                              const eVideo = getFieldValue('kling_enable_video_ref') === true;

                              return (
                                <RuleContainer
                                  isLight={_isLight}
                                  title={t('billing_rules.kling_video_title', '可灵视频计费配置')}
                                  extra={
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                                      <Text style={{ fontSize: 12 }}>{t('billing_rules.exact_price_table_mode', '精确查表模式')}</Text>
                                      <Form.Item name="kling_use_price_table" valuePropName="checked" style={{ marginBottom: 0 }}>
                                        <Switch size="small" />
                                      </Form.Item>
                                    </div>
                                  }
                                  description={t('billing_rules.kling_video_desc', '适用可灵 1.5/2.0 等老版本模型，支持精确查表或倍率模式。')}
                                >
                                  {usePT ? (
                                    <>
                                      {/* 维度开关：控制精确价格表的维度组合 */}
                                      <div style={{ display: 'flex', gap: 24, flexWrap: 'wrap', marginBottom: 16, padding: '12px 16px', background: _isLight ? '#f5f5f5' : 'rgba(255,255,255,0.04)', borderRadius: 8 }}>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                          <Text style={{ fontSize: 12 }}>{t('billing_rules.kling_enable_mode_label', '生成模式区分计费')}</Text>
                                          <Form.Item name="kling_enable_mode" valuePropName="checked" style={{ margin: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                        </div>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                          <Text style={{ fontSize: 12 }}>{t('billing_rules.kling_enable_sound_label', '有声/无声区分计费')}</Text>
                                          <Form.Item name="kling_enable_sound" valuePropName="checked" style={{ margin: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                        </div>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                          <Text style={{ fontSize: 12 }}>{t('billing_rules.kling_enable_video_ref_label', '参考视频区分计费')}</Text>
                                          <Form.Item name="kling_enable_video_ref" valuePropName="checked" style={{ margin: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                        </div>
                                      </div>

                                      <div style={{ padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: 8 }}>
                                        <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 12 }}>{t('billing_rules.exact_price_table_sec', '精确价格表 (单价/秒)')}</Text>
                                        {(() => {
                                          const modes = eMode ? ['std', 'pro', '2k', '4k'] : ['std'];
                                          const sounds = eSound ? ['off', 'on'] : ['off'];
                                          const videos = eVideo ? ['no', 'yes'] : ['no'];
                                          const modeLabels: Record<string, string> = {
                                            std: t('billing_rules.kling_mode_std_name', '标准'),
                                            pro: t('billing_rules.kling_mode_pro_name', '高品质'),
                                            '2k': '2k',
                                            '4k': '4k',
                                          };
                                          const soundLabels: Record<string, string> = {
                                            off: t('billing_rules.kling_sound_off_name', '无声'),
                                            on: t('billing_rules.kling_sound_on_name', '有声'),
                                          };
                                          const videoLabels: Record<string, string> = {
                                            no: t('billing_rules.kling_no_video_ref', '无参考视频'),
                                            yes: t('billing_rules.kling_has_video_ref', '有参考视频'),
                                          };

                                          return modes.map(m => sounds.map(s => videos.map(v => {
                                            const key = `${m}|${s}|${v}`;
                                            const dimLabels = [modeLabels[m] || m];
                                            if (eSound) dimLabels.push(soundLabels[s] || s);
                                            if (eVideo) dimLabels.push(videoLabels[v] || v);
                                            const isDisabled = klingDisabledKeys.includes(key);
                                            return (
                                              <PriceTableRow
                                                key={key}
                                                label={dimLabels.join(' / ')}
                                                value={klingPriceTable[key] ?? 0}
                                                isDisabled={isDisabled}
                                                precision={2}
                                                step={0.1}
                                                addonAfter={t('rate_display.per_second', '/秒')}
                                                onChange={(val) => setKlingPriceTable(prev => ({ ...prev, [key]: val }))}
                                                onActiveChange={(checked) => setKlingDisabledKeys(prev => checked ? prev.filter(k => k !== key) : [...prev, key])}
                                              />
                                            );
                                          }))).flat(2);
                                        })()}
                                      </div>
                                    </>
                                  ) : (
                                    <>
                                      <Form.Item name="duration_rate" label={t('billing_rules.kling_base_sec_rate', '基准秒单价 (倍率模式基准)')} rules={[{ required: true }]} style={{ marginBottom: 16 }}>
                                        <InputNumber style={{ width: '200px' }} precision={6} addonAfter="/ s" />
                                      </Form.Item>
                                      <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 8 }}>{t('billing_rules.kling_mode_mul_heading', '生成模式 (mode) 倍率')}</Text>
                                      <Row gutter={16} style={{ marginBottom: 16 }}>
                                        <Col span={6}><Form.Item name="kling_mode_std" label={t('billing_rules.kling_mode_std_label', 'std (标准)')} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                        <Col span={6}><Form.Item name="kling_mode_pro" label={t('billing_rules.kling_mode_pro_label', 'pro (高品质)')} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                        <Col span={6}><Form.Item name="kling_mode_2k" label="2k (2k)" style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                        <Col span={6}><Form.Item name="kling_mode_4k" label="4k (4k)" style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                      </Row>
                                      <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 8 }}>{t('billing_rules.kling_sound_mul_heading', '声音 (sound) 倍率')}</Text>
                                      <Row gutter={16} style={{ marginBottom: 16 }}>
                                        <Col span={12}><Form.Item name="kling_sound_off" label={t('billing_rules.kling_sound_off_label', 'off (无声)')} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                        <Col span={12}><Form.Item name="kling_sound_on" label={t('billing_rules.kling_sound_on_label', 'on (有声)')} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                      </Row>
                                      <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 8 }}>{t('billing_rules.kling_video_ref_mul_heading', '参考视频 倍率')}</Text>
                                      <Row gutter={16}>
                                        <Col span={12}><Form.Item name="kling_video_ref_no" label={t('billing_rules.kling_no_video_ref', '无参考视频')} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                        <Col span={12}><Form.Item name="kling_video_ref_yes" label={t('billing_rules.kling_has_video_ref', '有参考视频')} style={{ marginBottom: 0 }}><InputNumber style={{ width: '100%' }} precision={3} step={0.1} addonAfter="x" /></Form.Item></Col>
                                      </Row>
                                    </>
                                  )}
                                </RuleContainer>
                              );
                            }}
                          </Form.Item>
                        );
                      }

                      if (isResRefVideoRule(rule)) {
                        const isKling4 = rule === 'kling4_video';
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={
                              isKling4
                                ? t('billing_rules.kling4_video_title', '可灵 4.0 视频计费配置')
                                : t('billing_rules.video_res_ref_title', '分辨率 + 参考视频计费配置')
                            }
                            description={
                              isKling4
                                ? t('billing_rules.kling4_video_desc', '适用可灵 4.0 官方与腾讯云。无视频输入按输出时长；含视频输入入≤出按输出×2，否则按输入+输出；开启 HDR 另按输出时长加收。')
                                : t('billing_rules.video_res_ref_desc', '按分辨率区分有无参考视频秒价，按输出时长取整秒计费。')
                            }
                          >
                            <Form.List name="kling4_resolutions" initialValue={defaultResRefTiers(rule)}>
                              {(fields, { add, remove }) => (
                                <>
                                  {fields.map(({ key, name, ...restField }) => (
                                    <div key={key} style={{ marginBottom: 16, padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: '8px' }}>
                                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                                          <Form.Item {...restField} name={[name, 'resolution']} rules={[{ required: true }]} noStyle>
                                            <Input placeholder={t('billing_rules.ph_ex_720_1080', '如 720p, 1080p, 4k')} style={{ width: 130 }} size="small" />
                                          </Form.Item>
                                          <Text strong style={{ fontSize: '13px' }}>{t('billing_rules.res_tier_label', '分辨率阶梯')}</Text>
                                        </div>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                                          <Form.Item {...restField} name={[name, 'enabled']} valuePropName="checked" style={{ margin: 0 }}>
                                            <Switch size="small" />
                                          </Form.Item>
                                          <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(name)} size="small" />
                                        </div>
                                      </div>
                                      <Form.Item noStyle dependencies={[['kling4_resolutions', name, 'enabled']]}>
                                        {({ getFieldValue }) => {
                                          const isEnabled = getFieldValue(['kling4_resolutions', name, 'enabled']);
                                          const resValue = getFieldValue(['kling4_resolutions', name, 'resolution']) || t('billing_rules.this_resolution', '此分辨率');
                                          return isEnabled ? (
                                            <Row gutter={12} align="middle">
                                              <Col span={isKling4 ? 8 : 12}>
                                                <Form.Item {...restField} name={[name, 'with_input']} label={<Text style={{ fontSize: '12px' }}>{t('billing_rules.with_video_input_sec', { currency: currencyUnit, defaultValue: '含视频输入 ({{currency}}/秒)' })}</Text>} rules={[{ required: true, message: '' }]} style={{ marginBottom: 0 }}>
                                                  <InputNumber style={{ width: '100%' }} precision={4} min={0} step={0.1} />
                                                </Form.Item>
                                              </Col>
                                              <Col span={isKling4 ? 8 : 12}>
                                                <Form.Item {...restField} name={[name, 'no_input']} label={<Text style={{ fontSize: '12px' }}>{t('billing_rules.without_video_input_sec', { currency: currencyUnit, defaultValue: '无视频输入 ({{currency}}/秒)' })}</Text>} rules={[{ required: true, message: '' }]} style={{ marginBottom: 0 }}>
                                                  <InputNumber style={{ width: '100%' }} precision={4} min={0} step={0.1} />
                                                </Form.Item>
                                              </Col>
                                              {isKling4 && (
                                                <Col span={8}>
                                                  <Form.Item {...restField} name={[name, 'hdr_rate']} label={<Text style={{ fontSize: '12px' }}>{t('billing_rules.hdr_extra_sec', { currency: currencyUnit, defaultValue: 'HDR 附加 (+{{currency}}/秒)' })}</Text>} style={{ marginBottom: 0 }}>
                                                    <InputNumber style={{ width: '100%' }} precision={4} min={0} step={0.1} placeholder="0" />
                                                  </Form.Item>
                                                </Col>
                                              )}
                                            </Row>
                                          ) : (
                                            <Text type="secondary" style={{ fontSize: '12px' }}>{t('billing_rules.res_disabled_hint', { res: resValue, defaultValue: '{{res}} 已停用，不参与计费。' })}</Text>
                                          );
                                        }}
                                      </Form.Item>
                                    </div>
                                  ))}
                                  <Button
                                    type="dashed"
                                    onClick={() => add({ resolution: '', enabled: true, no_input: 1.0, with_input: isKling4 ? 0.6 : 1.5, ...(isKling4 ? { hdr_rate: 0 } : {}) })}
                                    block
                                    icon={<PlusOutlined />}
                                    style={{ marginTop: 8, height: '40px' }}
                                  >
                                    {t('billing_rules.add_res_tier_btn', '添加分辨率阶梯')}
                                  </Button>
                                </>
                              )}
                            </Form.List>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'vidu_video') {
                        const activeAttrMeta = VIDU_VIDEO_ATTRS.find(a => a.value === viduActiveAttr) || VIDU_VIDEO_ATTRS[0];
                        const activeLabel = t(activeAttrMeta.labelKey, activeAttrMeta.fallback);

                        // 一键同步：将当前选中的分类价格与启用状态复制到所有其他生成类型
                        const copyCurrentToAll = () => {
                          setViduVideoPriceTable(prev => {
                            const next = { ...prev };
                            VIDU_VIDEO_RESOLUTIONS.forEach(r => {
                              const val = prev[`${viduActiveAttr}|${r}`] ?? 0;
                              VIDU_VIDEO_ATTRS.forEach(a => {
                                next[`${a.value}|${r}`] = val;
                              });
                            });
                            return next;
                          });

                          setViduVideoDisabledKeys(prev => {
                            const set = new Set(prev);
                            VIDU_VIDEO_RESOLUTIONS.forEach(r => {
                              const isCurDisabled = set.has(`${viduActiveAttr}|${r}`);
                              VIDU_VIDEO_ATTRS.forEach(a => {
                                if (isCurDisabled) set.add(`${a.value}|${r}`);
                                else set.delete(`${a.value}|${r}`);
                              });
                            });
                            return Array.from(set);
                          });

                          message.success(t('billing_rules.vidu_sync_success', { label: activeLabel, defaultValue: '已将【{{label}}】价格与状态同步至其他类型' }));
                        };

                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.vidu_video_title', 'Vidu 视频价格表')}
                            description={t('billing_rules.vidu_video_desc', '按类型和分辨率查秒单价，支持错峰。有参考视频时长则与输出时长相加，否则只算输出。')}
                          >
                            <Row gutter={16} align="middle" style={{ marginBottom: 12 }}>
                              <Col>
                                <Form.Item name="vidu_offpeak_discount" label={t('billing_rules.vidu_offpeak_discount_label', '错峰折扣率')} initialValue={1.0} style={{ marginBottom: 0 }}>
                                  <InputNumber style={{ width: '160px' }} precision={3} step={0.1} min={0} max={1} addonAfter="x" />
                                </Form.Item>
                              </Col>
                              <Col>
                                <Text type="secondary" style={{ fontSize: '12px' }}>
                                  {t('billing_rules.vidu_offpeak_tip', '💡 传入 off_peak: true 或 service_tier: flex 时自动执行错峰折扣；未声明分辨率默认按 540p 计费')}
                                </Text>
                              </Col>
                            </Row>

                            <div style={{ padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: 8 }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12, flexWrap: 'wrap', gap: 8 }}>
                                <Segmented
                                  value={viduActiveAttr}
                                  onChange={(val) => setViduActiveAttr(val as string)}
                                  options={VIDU_VIDEO_ATTRS.map(a => ({ value: a.value, label: t(a.labelKey, a.fallback) }))}
                                />
                                <Button
                                  type="dashed"
                                  size="small"
                                  icon={<CopyOutlined />}
                                  onClick={copyCurrentToAll}
                                >
                                  {t('billing_rules.vidu_sync_btn', { label: activeLabel, defaultValue: '将当前【{{label}}】价格与状态同步至其他类型' })}
                                </Button>
                              </div>

                              {VIDU_VIDEO_RESOLUTIONS.map(res => {
                                const key = `${viduActiveAttr}|${res}`;
                                const isDisabled = viduVideoDisabledKeys.includes(key);
                                return (
                                  <PriceTableRow
                                    key={key}
                                    label={`${res} ${res === '540p' ? t('billing_rules.default_baseline_paren', '(默认基准)') : ''}`}
                                    value={viduVideoPriceTable[key] ?? 0}
                                    isDisabled={isDisabled}
                                    step={0.01}
                                    addonAfter={t('rate_display.per_second', '/秒')}
                                    onChange={(val) => setViduVideoPriceTable(prev => ({ ...prev, [key]: val }))}
                                    onActiveChange={(checked) => setViduVideoDisabledKeys(prev => checked ? prev.filter(k => k !== key) : [...prev, key])}
                                  />
                                );
                              })}
                            </div>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'volc_enhance_cascade') {
                        // 覆盖极速版/标准版/专业版/大模型版全档位，与转发规则及计费查表一致
                        const volcVersions = ['fast', 'standard', 'pro', 'ai'];
                        const volcRes = ['720p', '1080p', '2k', '4k'];
                        const volcInputs = ['no', 'yes'];

                        const volcVersionLabels: Record<string, string> = {
                          fast: t('billing_rules.volc_ver_fast', '极速版 (fast)'),
                          standard: t('billing_rules.volc_ver_standard', '标准版 (standard)'),
                          pro: t('billing_rules.volc_ver_pro', '专业版 (pro)'),
                          ai: t('billing_rules.volc_ver_ai', '大模型封装版 (ai / vve-gt)'),
                        };
                        const volcInputLabels: Record<string, string> = {
                          no: t('billing_rules.volc_input_no', '无视频输入'),
                          yes: t('billing_rules.volc_input_yes', '有视频输入')
                        };

                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.volc_cascade_title', '火山级联封装价格表')}
                            description={t('billing_rules.volc_cascade_desc', '按版本、分辨率、有无参考视频查秒单价。有参考视频时长则与输出时长相加，否则只算输出。')}
                          >
                            <div style={{ padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: 8 }}>
                              <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 12 }}>{t('billing_rules.exact_price_table_sec', '精确价格表 (单价/秒)')}</Text>
                              {volcVersions.map(ver => volcRes.map(res => volcInputs.map(input => {
                                const key = `${ver}|${res}|${input}`;
                                const isDisabled = volcCascadeDisabledKeys.includes(key);
                                return (
                                  <PriceTableRow
                                    key={key}
                                    label={`${volcVersionLabels[ver]} / ${res} / ${volcInputLabels[input]}`}
                                    value={volcCascadePriceTable[key] ?? 0}
                                    isDisabled={isDisabled}
                                    step={0.001}
                                    addonAfter={t('rate_display.per_second', '/秒')}
                                    onChange={(val) => setVolcCascadePriceTable(prev => ({ ...prev, [key]: val }))}
                                    onActiveChange={(checked) => setVolcCascadeDisabledKeys(prev => checked ? prev.filter(k => k !== key) : [...prev, key])}
                                  />
                                );
                              }))).flat(2)}
                            </div>
                          </RuleContainer>
                        );
                      }

                      if (rule === 'volc_audio_gen') {
                        return (
                          <RuleContainer
                            isLight={_isLight}
                            title={t('billing_rules.volc_audio_gen_title', '火山音频生成 1.5 价格表')}
                            description={t('billing_rules.volc_audio_gen_desc', '按任务类型计分钟单价（整秒进位），未命中按最高价保底。')}
                          >
                            <div style={{ padding: '12px', background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', borderRadius: 8 }}>
                              <Text strong style={{ fontSize: '13px', display: 'block', marginBottom: 12 }}>
                                {t('billing_rules.exact_price_table_min', '精确价格表 (单价/分钟)')}
                              </Text>
                              {VOLC_AUDIO_GEN_TASKS.map(({ key, labelKey, fallback, def }) => (
                                <PriceTableRow
                                  key={key}
                                  label={t(labelKey, fallback)}
                                  value={volcAudioGenPriceTable[key] ?? def}
                                  isDisabled={volcAudioGenDisabledKeys.includes(key)}
                                  step={0.01}
                                  addonAfter={t('rate_display.per_minute', '/分钟')}
                                  onChange={(val) => setVolcAudioGenPriceTable(prev => ({ ...prev, [key]: val }))}
                                  onActiveChange={(checked) => setVolcAudioGenDisabledKeys(prev => checked ? prev.filter(k => k !== key) : [...prev, key])}
                                />
                              ))}
                            </div>
                          </RuleContainer>
                        );
                      }

                      return (
                        <RuleContainer
                          isLight={_isLight}
                          title={t('billing_rules.fixed_duration_title', '固定时长计费配置')}
                          description={
                            isPerMinute
                              ? t('billing_rules.fixed_duration_min_desc', '固定分钟单价，底层精确到毫秒折算。有参考视频时长则与输出时长相加，否则只算输出。')
                              : t('billing_rules.fixed_duration_desc', '固定秒单价。有参考视频时长则与输出时长相加，否则只算输出。')
                          }
                        >
                          <Row gutter={16}>
                            <Col span={14}>
                              <Form.Item
                                name="duration_rate"
                                label={isPerMinute ? t('billing_rules.duration_rate_min', '时长费率 (每分钟)') : t('models.duration_rate')}
                                rules={[{ required: true }]}
                                style={{ marginBottom: 0 }}
                              >
                                <InputNumber style={{ width: '100%' }} precision={6} addonAfter={isPerMinute ? t('rate_display.per_minute', '/分钟') : '/ s'} />
                              </Form.Item>
                            </Col>
                            <Col span={10}>
                              <Form.Item name="duration_unit" label={t('billing_rules.billing_unit_label', '计费单位')} style={{ marginBottom: 0 }}>
                                <Select>
                                  <Select.Option value="second">{t('billing_rules.unit_second', '按秒 (/秒)')}</Select.Option>
                                  <Select.Option value="minute">{t('billing_rules.unit_minute', '按分钟 (/分钟)')}</Select.Option>
                                </Select>
                              </Form.Item>
                            </Col>
                          </Row>
                        </RuleContainer>
                      );
                    }}
                  </Form.Item>
                </>
              )}

              {/* TAX 税率 */}
              <RuleContainer isLight={_isLight} padding="10px 16px" title={t('billing_rules.tax_rate_label', 'TAX税率')}>
                <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
                  <Form.Item noStyle dependencies={['tax_mode', 'tax_rate']}>
                    {({ getFieldValue }) => {
                      const taxMode = getFieldValue('tax_mode') || 'none';
                      const hasTaxRate = taxMode === 'included';
                      const currentTaxRate = getFieldValue('tax_rate');
                      return (
                        <>
                          <Form.Item name="tax_mode" initialValue="none" style={{ marginBottom: 0 }}>
                            <Radio.Group
                              size="small"
                              optionType="button"
                              buttonStyle="solid"
                              onChange={(e) => {
                                const nextMode = e.target.value;
                                if (nextMode === 'included') {
                                  const curr = form.getFieldValue('tax_rate');
                                  if (curr === undefined || curr === null || curr === '') {
                                    form.setFieldValue('tax_rate', 6);
                                  }
                                } else {
                                  form.setFields([{ name: 'tax_rate', value: null, errors: [] }]);
                                }
                              }}
                            >
                              <Radio.Button value="none">{t('billing_rules.tax_none', '未标注')}</Radio.Button>
                              <Radio.Button value="included">{t('billing_rules.tax_included', '含税')}</Radio.Button>
                              <Radio.Button value="excluded">{t('billing_rules.tax_excluded', '不含税')}</Radio.Button>
                            </Radio.Group>
                          </Form.Item>
                          <Form.Item
                            name="tax_rate"
                            rules={hasTaxRate ? [{ required: true, message: t('billing_rules.err_tax_rate_required', '请输入税率') }] : []}
                            style={{ marginBottom: 0 }}
                          >
                            <InputNumber
                              size="small"
                              style={{ width: 130 }}
                              min={0}
                              max={100}
                              precision={2}
                              step={1}
                              addonAfter="%"
                              disabled={!hasTaxRate}
                              placeholder={t('billing_rules.tax_rate_placeholder', '税率')}
                            />
                          </Form.Item>
                          <Space size={4}>
                            {[1, 3, 6, 13].map((rate) => {
                              const active = hasTaxRate && currentTaxRate !== undefined && currentTaxRate !== null && currentTaxRate !== '' && Number(currentTaxRate) === rate;
                              return (
                                <Button
                                  key={rate}
                                  size="small"
                                  type={active ? 'primary' : 'default'}
                                  disabled={!hasTaxRate}
                                  onClick={() => form.setFieldValue('tax_rate', rate)}
                                  style={{ paddingInline: 8 }}
                                >
                                  {rate}%
                                </Button>
                              );
                            })}
                          </Space>
                        </>
                      );
                    }}
                  </Form.Item>
                </div>
              </RuleContainer>

              {/* 按天规划时段倍率：上方默认价 × 当时倍率 */}
              <Form.Item
                noStyle
                shouldUpdate={(prev, cur) =>
                  prev?.extended_config?.enable_time_multipliers !== cur?.extended_config?.enable_time_multipliers
                  || prev?.extended_config?.invert_remainder_multiplier !== cur?.extended_config?.invert_remainder_multiplier
                  || prev?.extended_config?.time_multipliers !== cur?.extended_config?.time_multipliers
                  || prev?.extended_config?.time_input_tz !== cur?.extended_config?.time_input_tz
                }
              >
                {({ getFieldValue }) => {
                  const enabled = getFieldValue(['extended_config', 'enable_time_multipliers']);
                  const previewItems = getFieldValue(['extended_config', 'time_multipliers']) || [];
                  const remainderField = getFieldValue(['extended_config', 'invert_remainder_multiplier']);
                  const remainderRaw = remainderField == null || remainderField === '' ? NaN : Number(remainderField);
                  const remainder = Number.isFinite(remainderRaw) && remainderRaw >= 0
                    ? remainderRaw
                    : 1;
                  const timeInputTz = (getFieldValue(['extended_config', 'time_input_tz']) || 'operation') as ScheduleTzMode;
                  const clockTz = scheduleInputTzName(timeInputTz, operationTz, adminTz);
                  return (
                    <RuleContainer
                      isLight={_isLight}
                      title={t('billing_rules.time_multipliers_title', '按天规划时段倍率')}
                      extra={
                        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
                          <RealTimeClock
                            defaultTz={clockTz}
                            label={timeInputTz === 'admin_display' ? t('billing_rules.admin_time', '后台时间') : t('billing_rules.operation_time', '运营时间')}
                            enabled={enabled}
                            items={previewItems}
                            remainder={remainder}
                          />
                          <Form.Item name={['extended_config', 'enable_time_multipliers']} valuePropName="checked" style={{ margin: 0 }}>
                            <Switch size="small" />
                          </Form.Item>
                        </div>
                      }
                      description={t('billing_rules.time_multipliers_desc', '按时段应用不同倍率，未命中走「未规划」默认倍率。')}
                    >
                      {enabled && (
                        <>
                          <Form.Item name={['extended_config', 'time_input_tz']} initialValue="operation" style={{ marginBottom: 12 }}>
                            <Radio.Group
                              buttonStyle="solid"
                              size="small"
                              onChange={(e) => {
                                const next = e.target.value as ScheduleTzMode;
                                const fromTz = scheduleInputTzName(timeInputTz, operationTz, adminTz);
                                const toTz = scheduleInputTzName(next, operationTz, adminTz);
                                form.setFieldValue(
                                  ['extended_config', 'time_multipliers'],
                                  convertScheduleSlots(previewItems, fromTz, toTz),
                                );
                              }}
                            >
                              <Radio.Button value="operation">{t('billing_rules.tz_operation', '运营时区')}</Radio.Button>
                              <Radio.Button value="admin_display">{t('billing_rules.tz_admin_display', '后台时区')}</Radio.Button>
                            </Radio.Group>
                          </Form.Item>
                          <div style={{
                            display: 'flex',
                            alignItems: 'flex-start',
                            justifyContent: 'space-between',
                            gap: 16,
                            marginBottom: 16,
                            flexWrap: 'wrap',
                          }}>
                            <div style={{ flex: 1, minWidth: 240 }}>
                              <Text style={{ fontSize: 13, fontWeight: 500 }}>{t('billing_rules.unplanned_slot_mul_label', '未规划时段倍率')}</Text>
                              <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 4 }}>
                                {t('billing_rules.unplanned_slot_mul_desc', '当天有规划但没命中时用。1.00 = 默认价，0 = 免费。')}
                              </Text>
                            </div>
                            <Form.Item
                              name={['extended_config', 'invert_remainder_multiplier']}
                              style={{ margin: 0 }}
                              rules={[{ required: true, message: t('billing_rules.err_unplanned_mul', '未规划倍率') }]}
                            >
                              <MultiplierInput
                                style={{ width: 148 }}
                                addonBefore={t('billing_rules.unplanned_addon', '未规划')}
                              />
                            </Form.Item>
                          </div>
                          <Form.List name={['extended_config', 'time_multipliers']} initialValue={[]}>
                            {(fields, { add, remove }) => (
                              <>
                                {fields.map(({ key, name: listName, ...restField }) => {
                                  const row = previewItems[listName] || {};
                                  const allDay = isAllDayMultiplier(row);
                                  const ratio = Number(row.multiplier);
                                  const rowDays = normalizeWeekdays(row.days);
                                  const sharesAllDay = rowDays.some((d) =>
                                    (previewItems || []).some((item: any) =>
                                      isAllDayMultiplier(item) && normalizeWeekdays(item.days).includes(d),
                                    ),
                                  );
                                  const selectedRate = Number.isFinite(ratio) ? ratio : 1;
                                  const restRate = remainder;
                                  const everyDayLabel = t('rate_display.every_day', '每天');
                                  const daysLabel = isAllWeekdays(row.days)
                                    ? everyDayLabel
                                    : formatWeekdayRange(row.days, WEEKDAY_CHIP_KEYS.map((c) => t(c.key, c.fallback)), everyDayLabel);
                                  const freeLabel = t('rate_display.free', '免费');
                                  const timesUnit = t('rate_display.times', '倍');
                                  const selectedPhrase = multiplierPhrase(selectedRate, freeLabel, timesUnit);
                                  const restPhrase = multiplierPhrase(restRate, freeLabel, timesUnit);
                                  return (
                                    <div
                                      key={key}
                                      style={{
                                        marginBottom: 12,
                                        padding: '12px 12px 8px',
                                        borderRadius: 8,
                                        border: _isLight ? '1px solid #f0f0f0' : '1px solid #303030',
                                      }}
                                    >
                                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, marginBottom: 8 }}>
                                        <Form.Item
                                          {...restField}
                                          name={[listName, 'all_day']}
                                          initialValue={false}
                                          style={{ margin: 0 }}
                                        >
                                          <Radio.Group buttonStyle="solid" size="small">
                                            <Radio.Button value={false}>{t('billing_rules.slot_label', '时段')}</Radio.Button>
                                            <Radio.Button value={true}>{t('billing_rules.all_day_label', '全天')}</Radio.Button>
                                          </Radio.Group>
                                        </Form.Item>
                                        <Button
                                          type="text"
                                          danger
                                          icon={<DeleteOutlined />}
                                          onClick={() => remove(listName)}
                                          size="small"
                                        />
                                      </div>
                                      {!allDay && (
                                      <Row gutter={12} align="middle">
                                        <Col xs={24} sm={8}>
                                          <Form.Item
                                            {...restField}
                                            name={[listName, 'start']}
                                            rules={allDay ? [] : [{ required: true, message: t('billing_rules.select_start_time', '选择开始时间') }]}
                                            style={{ marginBottom: 8 }}
                                          >
                                            <TimePicker
                                              placeholder={t('billing_rules.start_time_placeholder', '开始时间')}
                                              format="HH:mm"
                                              style={{ width: '100%' }}
                                              allowClear={false}
                                              needConfirm={false}
                                            />
                                          </Form.Item>
                                        </Col>
                                        <Col xs={0} sm={1} style={{ textAlign: 'center', marginBottom: 8 }}>
                                          <Text style={{ opacity: 0.5 }}>{t('billing_rules.range_to', '至')}</Text>
                                        </Col>
                                        <Col xs={24} sm={8}>
                                          <Form.Item
                                            {...restField}
                                            name={[listName, 'end']}
                                            rules={allDay ? [] : [{ required: true, message: t('billing_rules.select_end_time', '选择结束时间') }]}
                                            style={{ marginBottom: 8 }}
                                          >
                                            <TimePicker
                                              placeholder={t('billing_rules.end_time_placeholder', '结束时间')}
                                              format="HH:mm"
                                              style={{ width: '100%' }}
                                              allowClear={false}
                                              needConfirm={false}
                                            />
                                          </Form.Item>
                                        </Col>
                                        <Col xs={24} sm={7}>
                                          <Form.Item
                                            {...restField}
                                            name={[listName, 'multiplier']}
                                            rules={[{ required: true, message: t('billing_rules.multiplier_label', '倍率') }]}
                                            style={{ marginBottom: 8 }}
                                            initialValue={1.0}
                                          >
                                            <MultiplierInput
                                              placeholder={t('billing_rules.multiplier_label', '倍率')}
                                              style={{ width: '100%' }}
                                            />
                                          </Form.Item>
                                        </Col>
                                      </Row>
                                      )}
                                      {allDay && (
                                        <Row gutter={12} align="middle">
                                          <Col xs={24} sm={10}>
                                            <Form.Item
                                              {...restField}
                                              name={[listName, 'multiplier']}
                                              rules={[{ required: true, message: t('billing_rules.multiplier_label', '倍率') }]}
                                              style={{ marginBottom: 8 }}
                                              initialValue={0.6}
                                            >
                                              <MultiplierInput
                                                placeholder={t('billing_rules.ph_all_day_mul', '全天倍率')}
                                                style={{ width: '100%' }}
                                              />
                                            </Form.Item>
                                          </Col>
                                          <Col xs={24} sm={14} style={{ marginBottom: 8 }}>
                                            <Text type="secondary" style={{ fontSize: 12 }}>{t('billing_rules.all_day_checked_hint', '勾选日 00:00–24:00 均按此倍率')}</Text>
                                          </Col>
                                        </Row>
                                      )}
                                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginBottom: 4 }}>
                                        <Text type="secondary" style={{ fontSize: 12, flexShrink: 0 }}>{t('billing_rules.weekday_label', '星期')}</Text>
                                        <Form.Item
                                          {...restField}
                                          name={[listName, 'days']}
                                          initialValue={[...ALL_WEEKDAYS]}
                                          style={{ marginBottom: 0, flex: 1 }}
                                        >
                                          <WeekdayPicker />
                                        </Form.Item>
                                      </div>
                                      <Text type="secondary" style={{ fontSize: 12 }}>
                                        {allDay
                                          ? t('billing_rules.all_day_mul_summary', { days: daysLabel, phrase: selectedPhrase, defaultValue: '{{days}}全天 {{phrase}}；同日更细时段会覆盖，不相乘' })
                                          : (sharesAllDay
                                            ? t('billing_rules.slot_override_summary', { days: daysLabel, phrase: selectedPhrase, defaultValue: '{{days}}：所选 {{phrase}}（覆盖全天）' })
                                            : t('billing_rules.slot_rest_summary', { days: daysLabel, phrase: selectedPhrase, restPhrase, defaultValue: '{{days}}：所选 {{phrase}}，未规划 {{restPhrase}}' }))}
                                      </Text>
                                    </div>
                                  );
                                })}
                                <div style={{ display: 'flex', gap: 8, marginTop: fields.length > 0 ? 8 : 0 }}>
                                  <Button
                                    type="dashed"
                                    onClick={() => add({ multiplier: 1.0, days: [...ALL_WEEKDAYS], all_day: false })}
                                    block
                                    icon={<PlusOutlined />}
                                  >
                                    {t('billing_rules.add_slot', '添加时段')}
                                  </Button>
                                  <Button
                                    type="dashed"
                                    onClick={() => {
                                      const used = new Set<number>();
                                      (previewItems || []).forEach((item: any) => {
                                        if (isAllDayMultiplier(item)) {
                                          normalizeWeekdays(item.days).forEach((d) => used.add(d));
                                        }
                                      });
                                      const nextDay = [6, 7, 1, 2, 3, 4, 5].find((d) => !used.has(d)) || 7;
                                      add({ multiplier: nextDay === 7 ? 0.7 : 0.6, days: [nextDay], all_day: true });
                                    }}
                                    block
                                    icon={<PlusOutlined />}
                                  >
                                    {t('billing_rules.add_weekday_all_day', '添加某天全天')}
                                  </Button>
                                </div>
                              </>
                            )}
                          </Form.List>
                          {previewItems.length > 0 && (
                            <TimeMultiplierChart items={previewItems} invert remainder={remainder} isLight={_isLight} />
                          )}
                        </>
                      )}
                    </RuleContainer>
                  );
                }}
              </Form.Item>

              {/* 始终启用，隐藏激活状态开关 */}

              <Form.Item style={{ marginTop: 12, marginBottom: 0, textAlign: 'right' }}>
                <Space size="middle">
                  <Button onClick={handleCloseEditor} disabled={saving}>{t('common.cancel', '取消')}</Button>
                  <Button type="primary" loading={saving} disabled={Boolean(editingItem?.managed_by_plugin)} onClick={saveAndStay}>{t('billing_rules.save_update', '保存更新')}</Button>
                  {editingItem?.is_system === 1 && (
                    <Button danger onClick={handleRestoreDefault} disabled={saving}>{t('billing_rules.restore_default', '恢复默认')}</Button>
                  )}
                  <Button htmlType="submit" loading={saving} disabled={Boolean(editingItem?.managed_by_plugin)} style={{ minWidth: 120 }}>{t('billing_rules.save_exit', '保存退出')}</Button>
                </Space>
              </Form.Item>
            </Form>
          </div>
        </Card>
      )}

    </>
  );
};

export default BillingRules;
