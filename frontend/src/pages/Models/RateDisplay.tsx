/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Space, Tag, Typography, Tooltip } from 'antd';
import { useTranslation } from 'react-i18next';
import { resolveFreeImageCount } from '../../utils/billingFreeImages';
import { expandMerchantLegacySchedule, formatRate, formatWeekdayRange, isAllWeekdays, isFreeTimeMultiplier } from '../../utils/timeMultipliers';
import { sortResolutionKeys } from './discountSchedule';
import { getBillingRuleLabel } from './billingRuleMeta';

const ZH_WEEKDAY_LABELS = ['一', '二', '三', '四', '五', '六', '日'];
const EN_WEEKDAY_LABELS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const JA_WEEKDAY_LABELS = ['月', '火', '水', '木', '金', '土', '日'];
const KO_WEEKDAY_LABELS = ['월', '화', '수', '목', '금', '토', '일'];
const VI_WEEKDAY_LABELS = ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'];
const TH_WEEKDAY_LABELS = ['จ.', 'อ.', 'พ.', 'พฤ.', 'ศ.', 'ส.', 'อา.'];
const MS_WEEKDAY_LABELS = ['Isn', 'Sel', 'Rab', 'Kha', 'Jum', 'Sab', 'Ahd'];
const FR_WEEKDAY_LABELS = ['Lun', 'Mar', 'Mer', 'Jeu', 'Ven', 'Sam', 'Dim'];
const DE_WEEKDAY_LABELS = ['Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa', 'So'];
const ES_WEEKDAY_LABELS = ['Lun', 'Mar', 'Mié', 'Jue', 'Vie', 'Sáb', 'Dom'];
const PT_WEEKDAY_LABELS = ['Seg', 'Ter', 'Qua', 'Qui', 'Sex', 'Sáb', 'Dom'];
const RU_WEEKDAY_LABELS = ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс'];
const AR_WEEKDAY_LABELS = ['إثنين', 'ثلاثاء', 'أربعاء', 'خميس', 'جمعة', 'سبت', 'أحد'];

const getWeekdayLabels = (lang?: string) => {
  if (lang?.startsWith('zh')) return ZH_WEEKDAY_LABELS;
  if (lang?.startsWith('ja')) return JA_WEEKDAY_LABELS;
  if (lang?.startsWith('ko')) return KO_WEEKDAY_LABELS;
  if (lang?.startsWith('vi')) return VI_WEEKDAY_LABELS;
  if (lang?.startsWith('th')) return TH_WEEKDAY_LABELS;
  if (lang?.startsWith('ms')) return MS_WEEKDAY_LABELS;
  if (lang?.startsWith('fr')) return FR_WEEKDAY_LABELS;
  if (lang?.startsWith('de')) return DE_WEEKDAY_LABELS;
  if (lang?.startsWith('es')) return ES_WEEKDAY_LABELS;
  if (lang?.startsWith('pt')) return PT_WEEKDAY_LABELS;
  if (lang?.startsWith('ru')) return RU_WEEKDAY_LABELS;
  if (lang?.startsWith('ar')) return AR_WEEKDAY_LABELS;
  return EN_WEEKDAY_LABELS;
};

const { Text } = Typography;

interface BillingRuleInfo {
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
  extended_config: string | Record<string, any>;
  pricing_tiers?: string | any[];
}

interface RateDisplayProps {
  rule: BillingRuleInfo;
  currencySymbol: string;
  formatPrice?: (price: number | string | undefined | null) => string;
  siteDiscount?: number;
  siteDiscountEnabled?: number | boolean;
  priceFactor?: number;
  preciseTimeMultiplier?: boolean;
  lineHeight?: number;
  /** 聊天模型缓存读取独立折扣倍率（未传时优先读 rule.cache_read_global_discount，否则跟随 siteDiscount） */
  cacheReadSiteDiscount?: number;
  /** 隐藏计费规则名称（如「标准计费」），仅展示费率明细 */
  hideRuleLabel?: boolean;
}

/**
 * 判断计费规则是否包含显式缓存读取计费项（> 0），与后端 `pricing::billing_rule_has_cache_read` 同源
 */
export const billingRuleHasCacheRead = (rule: any): boolean => {
  if (!rule || rule.billing_type !== 'tokens') return false;
  let ext: Record<string, any> = {};
  if (typeof rule.extended_config === 'object' && rule.extended_config !== null) {
    ext = rule.extended_config;
  } else if (typeof rule.extended_config === 'string' && rule.extended_config.trim()) {
    try { ext = JSON.parse(rule.extended_config); } catch {}
  }
  let tiers: any[] = [];
  if (Array.isArray(rule.pricing_tiers)) {
    tiers = rule.pricing_tiers;
  } else if (typeof rule.pricing_tiers === 'string' && rule.pricing_tiers.trim()) {
    try {
      const parsed = JSON.parse(rule.pricing_tiers);
      if (Array.isArray(parsed)) tiers = parsed;
    } catch {}
  }
  switch (rule.billing_rule) {
    case 'tiered':
      return tiers.some((t: any) => Number(t?.cached_rate) > 0);
    case 'doubao_chat':
      return tiers.some((t: any) => (
        Number(t?.cached_rate) > 0
        || Number(t?.audio_cached_rate) > 0
        || Number(t?.fast_cached_rate) > 0
        || Number(t?.fast_audio_cached_rate) > 0
        || Number(t?.flex_cached_rate) > 0
        || Number(t?.flex_audio_cached_rate) > 0
      ));
    case 'claude':
      return tiers.length > 0
        ? tiers.some((t: any) => Number(t?.cached_rate) > 0)
        : (Number(rule.claude_cache_read_rate) > 0 || Number(rule.cached_rate) > 0 || Number(ext.claude_cache_read_rate) > 0);
    case 'gpt_chat':
      return tiers.length > 0
        ? tiers.some((t: any) => Number(t?.cached_rate) > 0)
        : Number(rule.cached_rate) > 0;
    case 'gemini':
      return tiers.length > 0
        ? tiers.some((t: any) => Number(t?.cached_rate) > 0 || Number(t?.audio_cached_rate) > 0)
        : (Number(rule.cached_rate) > 0 || Number(ext.audio_cached_rate) > 0);
    case 'kimi_chat':
    case 'glm_5_3':
      return Number(rule.cached_rate) > 0;
    case 'standard':
      return Number(rule.cached_rate) > 0 || Number(rule.claude_cache_read_rate) > 0 || Number(ext.claude_cache_read_rate) > 0;
    default:
      return false;
  }
};

/**
 * 判断计费规则是否为 Claude 规则（支持新独立的 claude 规则与历史配置了 Claude 费率的老规则）
 */
export const isClaudeRule = (rule: any): boolean => {
  if (!rule) return false;
  if (rule.billing_rule === 'claude') return true;
  if (rule.billing_rule === 'standard') {
    let ext: any = {};
    if (typeof rule.extended_config === 'object' && rule.extended_config !== null) {
      ext = rule.extended_config;
    } else if (typeof rule.extended_config === 'string') {
      try { ext = JSON.parse(rule.extended_config); } catch {}
    }
    const cc = Number(rule.claude_cache_creation_rate) || Number(ext.claude_cache_creation_rate) || 0;
    const cr = Number(rule.claude_cache_read_rate) || Number(ext.claude_cache_read_rate) || 0;
    const cc1h = Number(ext.claude_cache_creation_1h_rate) || 0;
    return cc > 0 || cr > 0 || cc1h > 0;
  }
  return false;
};

/**
 * 统一费率展示组件：计费名 → 子规则标签 → 费率明细
 * 用于 Models 列表和 BillingRules 列表
 */
const RateDisplay: React.FC<RateDisplayProps> = ({ rule, currencySymbol, formatPrice, siteDiscount, siteDiscountEnabled, cacheReadSiteDiscount, priceFactor, preciseTimeMultiplier, hideRuleLabel, lineHeight = 1.2 }) => {
  const { t, i18n } = useTranslation();
  const isZh = i18n.language?.startsWith('zh');
  const siteDiscountActive = !!(priceFactor === undefined && siteDiscountEnabled && siteDiscount !== undefined && siteDiscount !== null && siteDiscount >= 0 && siteDiscount < 1);
  const fpWithDiscount = (val: number | string | undefined | null, disc?: number) => {
    if (val === undefined || val === null || val === '') return '-';
    if (priceFactor !== undefined && Number.isFinite(Number(val))) {
      val = Number(val) * priceFactor;
      if (!formatPrice && Number.isFinite(val)) val = Number(val.toPrecision(12));
    }
    let origStr = formatPrice ? formatPrice(val) : `${currencySymbol}${val}`;
    const effDisc = disc !== undefined ? disc : siteDiscount;
    const isActive = !!(priceFactor === undefined && siteDiscountEnabled && effDisc !== undefined && effDisc !== null && effDisc >= 0 && effDisc < 1);
    if (isActive) {
      const num = Number(val);
      if (!isNaN(num)) {
         const dNum = num * effDisc!;
         const dStr = formatPrice ? formatPrice(Number.parseFloat(dNum.toFixed(6))) : `${currencySymbol}${Number.parseFloat(dNum.toFixed(6))}`;
         return <><Text delete type="secondary" style={{ fontSize: 'inherit', opacity: 0.65 }}>{origStr}</Text> <Text type="danger" style={{ fontSize: 'inherit', fontWeight: 500 }}>{dStr}</Text></>;
      }
    }
    return origStr;
  };
  const fp = (val: number | string | undefined | null) => fpWithDiscount(val);
  const resolvedCacheReadDisc = (() => {
    const candidate = cacheReadSiteDiscount !== undefined
      ? cacheReadSiteDiscount
      : (rule as any).cache_read_global_discount !== undefined
        ? Number((rule as any).cache_read_global_discount)
        : undefined;
    return candidate !== undefined && Number.isFinite(candidate) ? candidate : siteDiscount;
  })();
  const fpCacheRead = (val: number | string | undefined | null) => fpWithDiscount(val, resolvedCacheReadDisc);

  const getRuleLabel = (billingRule: string): string => {
    if (billingRule === 'standard' && isClaudeRule(rule)) {
      return getBillingRuleLabel(t, 'claude', 'tokens');
    }
    if (billingRule === 'volcengine') {
      return t('rate_display.volcengine', '火山多模态(旧)');
    }
    return getBillingRuleLabel(t, billingRule, rule.billing_type);
  };

  const ruleLabel = getRuleLabel(rule.billing_rule);
  const weekdayLabels = getWeekdayLabels(i18n.language);
  const s = { fontSize: '11px', lineHeight } as const;
  const extraDividerStyle = { ...s, marginTop: 3, paddingTop: 3, borderTop: '1px dashed rgba(128, 128, 128, 0.28)' } as const;

  const discountLabel = isZh
    ? `${Number.parseFloat((siteDiscount! * 10).toFixed(2))}折`
    : `${Number(((1 - siteDiscount!) * 100).toFixed(1))}% OFF`;

  const discountTag = siteDiscountActive 
    ? <Tag color="error" variant="filled" style={{ margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '14px', marginLeft: 6 }}>{discountLabel}</Tag> 
    : null;

  // 解析 extended_config
  let ext: Record<string, any> = {};
  try {
    if (typeof rule.extended_config === 'object' && rule.extended_config !== null) {
      ext = rule.extended_config;
    } else if (typeof rule.extended_config === 'string') {
      ext = JSON.parse(rule.extended_config);
    }
  } catch { }

  // 统一解析 pricing_tiers 数组
  const tiers = (() => {
    try {
      if (Array.isArray(rule.pricing_tiers)) {
        return rule.pricing_tiers;
      }
      if (typeof rule.pricing_tiers === 'string') {
        const parsed = JSON.parse(rule.pricing_tiers);
        if (Array.isArray(parsed)) return parsed;
      }
    } catch {}
    return [];
  })();

  const isDurationPerMinute = (rule.billing_rule === 'standard' || rule.billing_rule === 'video_quality') && ext.duration_unit === 'minute';
  const durationUnitLabel = isDurationPerMinute ? t('rate_display.per_minute', '/分钟') : t('rate_display.per_second', '/秒');
  const isRequestPer1k = (rule.billing_rule === 'standard' || rule.billing_rule === 'fixed' || !rule.billing_rule) && ext.request_unit === 'per_1k';

  // 查表类计费摘要（vidu_image / vidu_video / volc_enhance_cascade 共用）
  const renderPriceTableSummary = (unit: string, extra?: React.ReactNode) => {
    const pt = ext.price_table || {};
    const disabledKeys: string[] = Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : [];
    const activeValues = Object.entries(pt).filter(([k]) => !disabledKeys.includes(k)).map(([, v]) => v as number).filter(v => typeof v === 'number');
    if (activeValues.length > 0) {
      const min = Math.min(...activeValues);
      const max = Math.max(...activeValues);
      const unitLabel = unit === '张'
        ? t('rate_display.per_image', '/ 张').replace(/^\/\s*/, '')
        : unit === 's'
          ? t('rate_display.per_second', '/秒').replace(/^\/\s*/, '')
          : unit;
      return (
        <Space vertical size={0}>
          <Text type="secondary" style={s}>
            {t('rate_display.table_summary', '查表')}: {fp(min)}~{fp(max)}/{unitLabel} ({t('rate_display.table_attr_res', '属性×分辨率')})
          </Text>
          {extra}
        </Space>
      );
    }
    return <Text type="secondary" style={s}>{t('rate_display.table_empty', '查表 (无有效条目)')}</Text>;
  };

  // 扁平键值价格表渲染（volc_image_enhance / volc_audio_gen 共用）
  const renderKeyedPriceTable = (entries: [string, string][], unitLabel: string) => {
    const pt = ext.price_table || {};
    const disabledKeys: string[] = Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : [];
    const labels = new Map<string, string>(entries);
    const orderedKeys = [...labels.keys(), ...Object.keys(pt).filter(k => !labels.has(k))]
      .filter(k => !disabledKeys.includes(k) && typeof pt[k] === 'number' && Number.isFinite(pt[k]));
    if (orderedKeys.length === 0) {
      return <Text type="secondary" style={s}>{t('rate_display.table_empty', '查表 (无有效条目)')}</Text>;
    }
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
        {orderedKeys.map(k => (
          <Text key={k} type="secondary" style={s}>
            {labels.get(k) ?? k}: {fp(pt[k])}{unitLabel}
          </Text>
        ))}
      </div>
    );
  };

  // 输入参考图费率摘要（volc_seedream_pro / minimax_h3 / video_seconds_io / video_seconds_ref 共用；免费张数为 0 时直接展示单张价格）
  const renderInputImageRateLine = () => {
    if (Number(rule.prompt_rate) <= 0) return null;
    const freeCount = resolveFreeImageCount(ext.free_image_count, rule.billing_rule);
    return (
      <Text type="secondary" style={s}>
        {freeCount > 0
          ? t('rate_display.free_within_prefix', { count: freeCount, defaultValue: `前 ${freeCount} 张免费，超出部分` })
          : t('rate_display.image_p', '图片输入')}{' '}
        {fp(rule.prompt_rate)}{t('rate_display.per_image', '/张')}
      </Text>
    );
  };

  const renderDetails = () => {
    if (rule.billing_type === 'tokens') {
      const isInputTieredChat = (rule.billing_rule === 'gpt_chat' || rule.billing_rule === 'claude' || rule.billing_rule === 'gemini') && tiers.length > 0;
      if (rule.billing_rule === 'tiered' || isInputTieredChat) {
        if (tiers.length === 0) return <Text type="secondary" style={s}>{t('rate_display.tiered_empty', '阶梯定价 (无配置)')}</Text>;

        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {tiers.map((tierItem, idx) => (
              <Text key={idx} type="secondary" style={s}>
                {tierItem.max_prompt_tokens ? `≤${tierItem.max_prompt_tokens}k` : t('rate_display.unlimited', '不限')}{t('rate_display.in', '入')}
                {isInputTieredChat ? '' : ` | ${tierItem.max_completion_tokens ? `≤${tierItem.max_completion_tokens}k` : t('rate_display.unlimited', '不限')}${t('rate_display.out', '出')}`} : {t('rate_display.input_label', '输入')} {fp(tierItem.prompt_rate)}/1M {t('rate_display.output_label', '输出')} {fp(tierItem.completion_rate)}/1M
                {tierItem.cached_rate > 0 ? <> {t('rate_display.read', '读缓')} {fpCacheRead(tierItem.cached_rate)}/1M</> : null}
                {tierItem.cache_write_rate > 0 ? <> {rule.billing_rule === 'gpt_chat' ? t('billing_rules.cache_write_30m_short', '写缓(30m)') : rule.billing_rule === 'claude' ? t('rate_display.cache_write_5m', '写缓(5m)') : t('rate_display.write', '写缓')} {fp(tierItem.cache_write_rate)}/1M</> : null}
                {tierItem.cache_write_1h_rate > 0 ? <> {t('rate_display.cache_write_1h', '写缓(1h)')} {fp(tierItem.cache_write_1h_rate)}/1M</> : null}
                {tierItem.cache_write_12h_rate > 0 ? <> {t('billing_rules.cache_write_12h_short', '写缓(12h)')} {fp(tierItem.cache_write_12h_rate)}/1M</> : null}
                {rule.billing_rule === 'gemini' && tierItem.audio_prompt_rate > 0 ? <> {t('rate_display.audio_p', '音频输入')} {fp(tierItem.audio_prompt_rate)}/1M</> : null}
                {rule.billing_rule === 'gemini' && tierItem.audio_cached_rate > 0 ? <> {t('rate_display.audio_cache', '音频读缓')} {fpCacheRead(tierItem.audio_cached_rate)}/1M</> : null}
              </Text>
            ))}
          </div>
        );
      }
      if (rule.billing_rule === 'doubao_chat') {
        if (tiers.length === 0) return <Text type="secondary" style={s}>{t('rate_display.doubao_empty', '豆包聊天阶梯 (无配置)')}</Text>;
        const subModes = [
          {
            prefix: 'fast',
            pLabel: t('rate_display.fast_p', '极速输入'),
            cLabel: t('rate_display.fast_c', '极速输出'),
            cacheLabel: t('rate_display.fast_cache', '极速读缓'),
            audPLabel: t('rate_display.fast_audio_p', '极速音频输入'),
            audCLabel: t('rate_display.fast_audio_cache', '极速音频读缓'),
          },
          {
            prefix: 'flex',
            pLabel: t('rate_display.flex_p', '低优输入'),
            cLabel: t('rate_display.flex_c', '低优输出'),
            cacheLabel: t('rate_display.flex_cache', '低优读缓'),
            audPLabel: t('rate_display.flex_audio_p', '低优音频输入'),
            audCLabel: t('rate_display.flex_audio_cache', '低优音频读缓'),
          },
        ].filter((m) => tiers.some((tierItem: any) =>
          ['prompt_rate', 'completion_rate', 'cached_rate', 'audio_prompt_rate', 'audio_cached_rate']
            .some((k) => Number(tierItem?.[`${m.prefix}_${k}`]) > 0)
        ));
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {tiers.map((tierItem: any, idx: number) => {
              const range = tierItem.max_prompt_tokens ? `≤${tierItem.max_prompt_tokens}k` : t('rate_display.unlimited', '无限制');
              return (
                <Text key={idx} type="secondary" style={s}>
                  {range} | {t('rate_display.input_label', '输入')}:{fp(tierItem.prompt_rate)}/1M {t('rate_display.output_label', '输出')}:{fp(tierItem.completion_rate)}/1M
                  {tierItem.cached_rate > 0 ? <> {t('rate_display.cache_read', '读缓')}:{fpCacheRead(tierItem.cached_rate)}/1M</> : null}
                  {tierItem.audio_prompt_rate > 0 ? <> {t('rate_display.audio_p', '音频输入')}:{fp(tierItem.audio_prompt_rate)}/1M</> : null}
                  {tierItem.audio_cached_rate > 0 ? <> {t('rate_display.audio_cache', '音频读缓')}:{fpCacheRead(tierItem.audio_cached_rate)}/1M</> : null}
                  {subModes.map((m) => (
                    <React.Fragment key={m.prefix}>
                      {' | '}{m.pLabel}:{fp(tierItem[`${m.prefix}_prompt_rate`] || tierItem.prompt_rate)}/1M {m.cLabel}:{fp(tierItem[`${m.prefix}_completion_rate`] || tierItem.completion_rate)}/1M
                      {tierItem[`${m.prefix}_cached_rate`] > 0 ? <> {m.cacheLabel}:{fpCacheRead(tierItem[`${m.prefix}_cached_rate`])}/1M</> : null}
                      {tierItem[`${m.prefix}_audio_prompt_rate`] > 0 ? <> {m.audPLabel}:{fp(tierItem[`${m.prefix}_audio_prompt_rate`])}/1M</> : null}
                      {tierItem[`${m.prefix}_audio_cached_rate`] > 0 ? <> {m.audCLabel}:{fpCacheRead(tierItem[`${m.prefix}_audio_cached_rate`])}/1M</> : null}
                    </React.Fragment>
                  ))}
                </Text>
              );
            })}
          </div>
        );
      }
      if (rule.billing_rule === 'seedance2.0') {
        const rates = ext.resolution_rates || {};
        const activeRes = sortResolutionKeys(Object.keys(rates));
        const resDiscMap = (rule as any).resolution_discounts && typeof (rule as any).resolution_discounts === 'object'
          ? (rule as any).resolution_discounts as Record<string, number>
          : null;
        const baseDisc = (rule as any).base_global_discount !== undefined
          ? Number((rule as any).base_global_discount)
          : siteDiscount;

        if (activeRes.length === 0) {
          return <Text type="secondary" style={s}>{t('rate_display.seedance_fallback', '无独立分辨率设置(自动兜底计费)')}</Text>;
        }

        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {activeRes.map(r => {
              const rDisc = resDiscMap
                ? (resDiscMap[r.toLowerCase()] !== undefined ? Number(resDiscMap[r.toLowerCase()]) : baseDisc)
                : siteDiscount;
              return (
                <Text key={r} type="secondary" style={s}>
                  {r}: {fpWithDiscount(rates[r].without_video, rDisc)}({t('rate_display.without_video', '无视')}) / {fpWithDiscount(rates[r].with_video, rDisc)}({t('rate_display.with_video', '含视')})
                </Text>
              );
            })}
          </div>
        );
      }
      if (rule.billing_rule === 'seedance1.5pro') {
        const discountStr = ext.offline_discount !== undefined ? `(${t('rate_display.offline_discount', '离线折扣')}: ${ext.offline_discount})` : '';
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            <Text type="secondary" style={s}>{t('rate_display.with_audio', '含语音')}: {fp(ext.audio_rate)}/1M {discountStr}</Text>
            <Text type="secondary" style={s}>{t('rate_display.without_audio', '无语音')}: {fp(ext.base_rate)}/1M {discountStr}</Text>
          </div>
        );
      }
      if (rule.billing_rule === 'seedance1.0') {
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            <Text type="secondary" style={s}>{t('rate_display.online', '在线')}: {fp(ext.online_rate)}/1M</Text>
            <Text type="secondary" style={s}>{t('rate_display.offline', '离线')}: {fp(ext.offline_rate)}/1M</Text>
          </div>
        );
      }
      if (rule.billing_rule === 'volcengine') {
        const lines: React.ReactNode[] = [];
        if (ext.volc_video_enabled) lines.push(<Text key="v" type="secondary" style={s}>{t('rate_display.with_video_full', '含视频')}: {fp(ext.volc_video_rate)}/1M</Text>);
        if (ext.volc_audio_enabled) lines.push(<Text key="a" type="secondary" style={s}>{t('rate_display.with_audio_full', '含音频')}: {fp(ext.volc_audio_rate)}/1M</Text>);
        if (ext.volc_base_enabled) lines.push(<Text key="b" type="secondary" style={s}>{t('rate_display.text_only', '纯文本')}: {fp(ext.volc_base_rate)}/1M</Text>);
        return <>{lines}</>;
      }
      if (rule.billing_rule === 'gpt_billing') {
        const gptConfig = (ext && typeof ext.gpt_config === 'object' && ext.gpt_config !== null) ? ext.gpt_config : {};
        const items = [
          { key: 'input_text', label: t('rate_display.gpt_input_text', '文输') },
          { key: 'cached_input_text', label: t('rate_display.gpt_cached_input_text', '文缓') },
          { key: 'input_image', label: t('rate_display.gpt_input_image', '图输') },
          { key: 'cached_input_image', label: t('rate_display.gpt_cached_input_image', '图缓') },
          { key: 'output_image', label: t('rate_display.gpt_output_image', '图出') },
        ];
        const lines: React.ReactNode[] = [];
        items.forEach(item => {
          const cfg = gptConfig[item.key];
          if (cfg && cfg.enabled) {
            lines.push(
              <Text key={item.key} type="secondary" style={s}>
                {item.label}: {fp(cfg.rate)}/1M
              </Text>
            );
          }
        });
        if (lines.length === 0) {
          return <Text type="secondary" style={s}>{t('rate_display.gpt_no_items', 'GPT图片计费(未启用计费项)')}</Text>;
        }
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {lines}
          </div>
        );
      }
      if (rule.billing_rule === 'multimodal') {
        const imgRate = ext.image_prompt_rate || 0;
        const imgCompRate = ext.image_completion_rate || 0;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            <Text type="secondary" style={s}>{t('rate_display.text_p', '文本输入')}: {fp(rule.prompt_rate)}/1M  {t('rate_display.image_p', '图片输入')}: {fp(imgRate)}/1M</Text>
            {(rule.completion_rate > 0 || imgCompRate > 0) && (
              <Text type="secondary" style={s}>{t('rate_display.text_c', '文本输出')}: {fp(rule.completion_rate)}/1M  {t('rate_display.image_c', '图片输出')}: {fp(imgCompRate)}/1M</Text>
            )}
          </div>
        );
      }
      // standard / kimi_chat / gpt_chat / claude / gemini / glm 5.3 (统一标准与缓存 Tokens 渲染，仅 >0 显式配置才展示)
      const isGptChat = rule.billing_rule === 'gpt_chat';
      const isGemini = rule.billing_rule === 'gemini';
      const isClaude = isClaudeRule(rule);
      const isKimi = rule.billing_rule === 'kimi_chat';
      const readRate = isClaude
        ? (Number((rule as any).claude_cache_read_rate) || Number(ext.claude_cache_read_rate) || 0)
        : (Number(rule.cached_rate) || 0);
      const write5m = isClaude
        ? (Number((rule as any).claude_cache_creation_rate) || Number(ext.claude_cache_creation_rate) || 0)
        : (isKimi || isGptChat || isGemini ? (Number(ext.cache_write_rate) || 0) : 0);
      const write1h = isClaude
        ? (Number(ext.claude_cache_creation_1h_rate) || 0)
        : (isGptChat ? (Number(ext.cache_write_12h_rate) || 0) : (isKimi ? (Number(ext.cache_write_1h_rate) || 0) : 0));
      const writeShortLabel = isGptChat ? t('billing_rules.cache_write_30m_short', '写缓(30m)') : (isClaude || isKimi) ? t('rate_display.cache_write_5m', '写缓(5m)') : t('rate_display.write', '写缓');
      const writeLongLabel = isGptChat ? t('billing_rules.cache_write_12h_short', '写缓(12h)') : t('rate_display.cache_write_1h', '写缓(1h)');
      const audioInRate = isGemini ? (Number(ext.audio_prompt_rate) || 0) : 0;
      const audioCacheRate = isGemini ? (Number(ext.audio_cached_rate) || 0) : 0;
      const imgOutRate = isGemini ? (Number(ext.image_completion_rate) || 0) : 0;

      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
          <Text type="secondary" style={s}>
            {t('rate_display.input_label', '输入')}: {fp(rule.prompt_rate)}/1M  {t('rate_display.output_label', '输出')}: {fp(rule.completion_rate)}/1M
            {readRate > 0 ? <> {t('rate_display.cache_read', '读缓')}: {fpCacheRead(readRate)}/1M</> : null}
          </Text>
          {(write5m > 0 || write1h > 0 || imgOutRate > 0) && (
            <Text type="secondary" style={s}>
              {write5m > 0 && <>{writeShortLabel}: {fp(write5m)}/1M</>}
              {write5m > 0 && write1h > 0 && '  '}
              {write1h > 0 && <>{writeLongLabel}: {fp(write1h)}/1M</>}
              {(write5m > 0 || write1h > 0) && imgOutRate > 0 && '  '}
              {imgOutRate > 0 && <>{t('rate_display.image_c', '图片输出')}: {fp(imgOutRate)}/1M</>}
            </Text>
          )}
          {(audioInRate > 0 || audioCacheRate > 0) && (
            <Text type="secondary" style={s}>
              {audioInRate > 0 && <>{t('rate_display.audio_p', '音频输入')}: {fp(audioInRate)}/1M</>}
              {audioInRate > 0 && audioCacheRate > 0 && '  '}
              {audioCacheRate > 0 && <>{t('rate_display.audio_cache', '音频读缓')}: {fpCacheRead(audioCacheRate)}/1M</>}
            </Text>
          )}
        </div>
      );
    }

    if (rule.billing_type === 'requests') {
      const imgRefStr = ext.image_ref_multiplier && ext.image_ref_multiplier !== 1 ? `${t('rate_display.img2img_mult', '图生图×')}${ext.image_ref_multiplier}` : '';
      const promptExtStr = ext.prompt_extend_multiplier && ext.prompt_extend_multiplier !== 1 ? `${t('rate_display.prompt_extend_mult', '扩写×')}${ext.prompt_extend_multiplier}` : '';
      const tierImgRef = (m: any) => Number(m) > 0 && Number(m) !== 1 ? ` (${t('rate_display.img2img_mult', '图生图×')}${m})` : '';
      // 合并倍率摘要（过滤空值，用空格分隔）
      const multiplierParts = [imgRefStr, promptExtStr].filter(Boolean);
      const multiplierStr = multiplierParts.length > 0 ? ` (${multiplierParts.join(' ')})` : '';
      const renderTierMultiplierLine = () => multiplierParts.length > 0 ? (
        <Text type="secondary" style={extraDividerStyle}>
          <span style={{ fontWeight: 500 }}>{t('rate_display.extra_multipliers_all_specs', '通用倍率')}:</span> {multiplierParts.join(' · ')}
        </Text>
      ) : null;
      if (rule.billing_rule === 'image_resolution') {
        const activeTiers = tiers.filter((item: any) => item.enabled !== false);
        if (activeTiers.length === 0) return <Text type="secondary" style={s}>{t('rate_display.resolution_k_empty', '按分辨率K (无有效配置)')}{multiplierStr}</Text>;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {activeTiers.map((tierItem: any, idx: number) => (
              <Text key={idx} type="secondary" style={s}>
                {tierItem.resolution}: {fp(tierItem.rate)} {t('rate_display.per_image', '/ 张')}{tierImgRef(tierItem.image_ref_multiplier)}
              </Text>
            ))}
            {renderTierMultiplierLine()}
          </div>
        );
      }
      if (rule.billing_rule === 'image_resolution_io') {
        const activeTiers = tiers.filter((item: any) => item.enabled !== false);
        if (activeTiers.length === 0) return <Text type="secondary" style={s}>{t('rate_display.resolution_k_io_empty', '按分辨率K(输入/生成) (无有效配置)')}</Text>;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {activeTiers.map((tierItem: any, idx: number) => (
              <Text key={idx} type="secondary" style={s}>
                {tierItem.resolution}: {t('rate_display.input_label', '输入')} {fp(tierItem.input_rate)} {t('rate_display.per_image', '/ 张')} · {t('rate_display.gen_label', '生成')} {fp(tierItem.rate)} {t('rate_display.per_image', '/ 张')}
              </Text>
            ))}
          </div>
        );
      }
      if (rule.billing_rule === 'image_size_pixel') {
        const activeTiers = tiers.filter((item: any) => item.enabled !== false);
        if (activeTiers.length === 0) return <Text type="secondary" style={s}>{t('rate_display.resolution_pixel_empty', '按分辨率像素 (无有效配置)')}{multiplierStr}</Text>;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {activeTiers.map((tierItem: any, idx: number) => (
              <Text key={idx} type="secondary" style={s}>
                {tierItem.size}: {tierItem.quality_pricing
                  ? <>{t('rate_display.quality_low', '低')}{fp(tierItem.rate_low)} {t('rate_display.quality_med', '中')}{fp(tierItem.rate_medium)} {t('rate_display.quality_high', '高')}{fp(tierItem.rate_high)} {t('rate_display.per_image', '/ 张')}</>
                  : <>{fp(tierItem.rate)} {t('rate_display.per_image', '/ 张')}</>}{tierImgRef(tierItem.image_ref_multiplier)}
              </Text>
            ))}
            {renderTierMultiplierLine()}
          </div>
        );
      }
      if (rule.billing_rule === 'volc_seedream_pro') {
        const activeTiers = tiers.filter((item: any) => item.enabled !== false);
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {renderInputImageRateLine()}
            {activeTiers.map((tierItem: any, idx: number) => (
              <Text key={idx} type="secondary" style={s}>
                {Number(tierItem.layer_rate) > 0 ? (
                  <>{t('rate_display.output_wan_pixels', { count: tierItem.max_pixels_wan, defaultValue: `输出 <= ${tierItem.max_pixels_wan}万像素` })}: {t('rate_display.single_image', '单图')} {fp(tierItem.rate)} {t('rate_display.per_image', '/ 张')} · {t('rate_display.layer', '图层')} {fp(tierItem.layer_rate)} {t('rate_display.per_image', '/ 张')}</>
                ) : (
                  <>{t('rate_display.output_wan_pixels', { count: tierItem.max_pixels_wan, defaultValue: `输出 <= ${tierItem.max_pixels_wan}万像素` })}: {fp(tierItem.rate)} {t('rate_display.per_image', '/ 张')}</>
                )}
              </Text>
            ))}
          </div>
        );
      }
      if (rule.billing_rule === 'per_image') return <Text type="secondary" style={s}>{fp(rule.fixed_rate)} {t('rate_display.per_image', '/ 张')}{multiplierStr}</Text>;
      if (rule.billing_rule === 'vidu_image') {
        return renderPriceTableSummary('张');
      }
      if (rule.billing_rule === 'volc_image_enhance') {
        return renderKeyedPriceTable(
          [
            ['standard', t('billing_rules.volc_img_standard', '标准版 (standard)')],
            ['professional', t('billing_rules.volc_img_professional', '专业版 (professional)')],
            ['max', t('billing_rules.volc_img_max', '大模型增强版 (max)')],
          ],
          t('rate_display.per_1k_requests', '/千次'),
        );
      }
      // 按字符计费（语音合成等），billing_rule = "characters"
      if (rule.billing_rule === 'characters') {
        return <Text type="secondary" style={s}>{fp(rule.fixed_rate)} {t('rate_display.per_10k_chars', '/ 万字符')}</Text>;
      }
      return <Text type="secondary" style={s}>{fp(rule.fixed_rate)} {isRequestPer1k ? t('rate_display.per_1k_requests', '/千次') : t('rate_display.per_request', '/ 请求')}</Text>;
    }

    // duration
    if (rule.billing_rule === 'video_resolution') {
        const activeTiers = tiers.filter((item: any) => item.enabled !== false);
        if (activeTiers.length === 0) return <Text type="secondary" style={s}>{t('rate_display.video_duration_res_empty', '按视频时长及生成分辨率计费 (无有效配置)')}</Text>;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            <Text type="secondary" style={s}>{t('rate_display.video_duration_res', '按视频时长及生成分辨率计费')}</Text>
            {activeTiers.map((tierItem: any, idx: number) => (
              <Text key={idx} type="secondary" style={s}>{tierItem.resolution} {fp(tierItem.rate)}{t('rate_display.per_second', '/秒')}</Text>
            ))}
          </div>
        );
    }
    if (rule.billing_rule === 'minimax_h3') {
      const activeTiers = tiers.filter((item: any) => item.enabled !== false);
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
          {renderInputImageRateLine()}
          <Text type="secondary" style={s}>{t('rate_display.video_duration_res', '按视频时长及生成分辨率计费')}</Text>
          {activeTiers.map((tierItem: any, idx: number) => (
            <Text key={idx} type="secondary" style={s}>{tierItem.resolution} {fp(tierItem.rate)}{t('rate_display.per_second', '/秒')}</Text>
          ))}
        </div>
      );
    }
    if (rule.billing_rule === 'video_seconds_io' || rule.billing_rule === 'video_seconds_ref') {
      const activeTiers = tiers.filter((item: any) => item.enabled !== false);
      const isRefSplit = rule.billing_rule === 'video_seconds_ref' && ext.enable_video_ref !== false;
      const sec = t('rate_display.per_second', '/秒');
      const inLbl = t('rate_display.input_label', '输入');
      const outLbl = t('rate_display.output_label', '输出');
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
          {renderInputImageRateLine()}
          <Text type="secondary" style={s}>
            {isRefSplit
              ? t('rate_display.video_seconds_ref_title', '无参考按输出时长；有参考按输入、输出视频时长分别计算')
              : t('rate_display.video_seconds_io_title', '输入与输出视频时长分别计算')}
          </Text>
          {activeTiers.map((tierItem: any, idx: number) => (
            <Text key={idx} type="secondary" style={s}>
              {isRefSplit
                ? <>{tierItem.resolution} {t('rate_display.no_ref', '无参考')}:{fp(tierItem.rate_no_ref ?? tierItem.rate)}{sec} | {t('rate_display.has_ref', '有参考')}({inLbl}:{fp(tierItem.input_rate_ref ?? tierItem.input_rate ?? 0)}{sec} {outLbl}:{fp(tierItem.rate_ref ?? tierItem.rate)}{sec})</>
                : <>{tierItem.resolution} {inLbl}:{fp(tierItem.input_rate ?? 0)}{sec} {outLbl}:{fp(tierItem.rate)}{sec}</>}
            </Text>
          ))}
        </div>
      );
    }
    if (rule.billing_rule === 'fal_ref_video') {
      const freeTokens = ext.free_ref_tokens ?? 4096;
      const refRatePer1k = ext.ref_token_rate_per_1k ?? 0.02;
      const merchantView = preciseTimeMultiplier || priceFactor !== undefined;
      const merchantRates = ext.merchant_output_rates;
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
          {merchantView && merchantRates ? (['480p', '768p', '1080p'] as const).map((resolution) => <Text key={resolution} type="secondary" style={s}>{resolution.toUpperCase()}：{fp(merchantRates[resolution])}{t('rate_display.per_second', '/秒')}</Text>) : <Text type="secondary" style={s}>{t('rate_display.video_output_gen', '成片生成')}{merchantView ? ' (768p)' : ''}：{fp(rule.duration_rate)}{t('rate_display.per_second', '/秒')}</Text>}
          <Text type="secondary" style={s}>
            {t('rate_display.ref_assets', '参考素材')}：{t('rate_display.free_tokens', { tokens: freeTokens, defaultValue: `免 ${freeTokens} Token` })}，{t('rate_display.extra', '超出')} {fp(refRatePer1k)}{t('rate_display.per_1k_tokens', '/千Token')}
          </Text>
        </div>
      );
    }
    if (rule.billing_rule === 'video_quality') {
        const activeTiers = tiers.filter((item: any) => item.enabled !== false);
        if (activeTiers.length === 0) return <Text type="secondary" style={s}>{t('rate_display.video_quality_empty', '按视频画质及帧率阶梯 (无有效配置)')}</Text>;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {activeTiers.map((tierItem: any, idx: number) => (
              <Text key={idx} type="secondary" style={s}>
                {tierItem.resolution} | {({ '<=30': '≤30fps', '30-60': '30~60fps', '>60': '>60fps', '>30': '>30fps' } as Record<string, string>)[tierItem.fps_range] ?? tierItem.fps_range}: {fp(tierItem.rate)}{durationUnitLabel}
              </Text>
            ))}
          </div>
        );
    }
    if (rule.billing_rule === 'kling_video') {
      const pt = ext.price_table || {};
      const ptKeys = Object.keys(pt);
      if (ptKeys.length > 0) {
        // 精确查表模式：根据 enable 开关 + 逐条启用状态过滤
        const eMode = ext.enable_mode !== false;
        const eSound = ext.enable_sound !== false;
        const eVideo = ext.enable_video_ref === true;
        const disabledKeys: string[] = Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : [];
        const activeKeys = ptKeys.filter(key => {
          if (disabledKeys.includes(key)) return false;
          const parts = key.split('|');
          if (!eMode && parts[0] !== 'std') return false;
          if (!eSound && parts[1] !== 'off') return false;
          if (!eVideo && parts[2] !== 'no') return false;
          return true;
        });
        const activeValues = activeKeys.map(k => pt[k]).filter((v): v is number => typeof v === 'number');
        if (activeValues.length > 0) {
          const min = Math.min(...activeValues);
          const max = Math.max(...activeValues);
          const dims: string[] = [];
          if (eMode) dims.push(t('rate_display.dim_mode', '模式'));
          if (eSound) dims.push(t('rate_display.dim_sound', '音频'));
          if (eVideo) dims.push(t('rate_display.dim_video', '参考视频'));
          return (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
              <Text type="secondary" style={s}>{t('rate_display.exact_table', '精确查表')}: {fp(min)}~{fp(max)}{t('rate_display.per_second', '/秒')}</Text>
              {dims.length > 0 && <Text type="secondary" style={s}>{t('rate_display.dimensions', '维度')}: {dims.join('+')}</Text>}
            </div>
          );
        }
        return <Text type="secondary" style={s}>{t('rate_display.exact_table_empty', '精确查表 (无有效条目)')}</Text>;
      }
      const mm = ext.mode_multipliers || {};
      const sm = ext.sound_multipliers || {};
      const vm = ext.video_ref_multipliers || {};
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
          <Text type="secondary" style={s}>{t('rate_display.base_rate', '基准')}: {fp(rule.duration_rate)}{t('rate_display.per_second', '/秒')}</Text>
          <Text type="secondary" style={s}>mode: {t('rate_display.mode_std', '标准')}×{mm.std ?? 1} / {t('rate_display.mode_pro', '高品质')}×{mm.pro ?? 1.33} / 2k×{mm['2k'] ?? 1.5} / 4k×{mm['4k'] ?? 2}</Text>
          <Text type="secondary" style={s}>sound: off×{sm.off ?? 1} / on×{sm.on ?? 1.5}</Text>
          <Text type="secondary" style={s}>{t('rate_display.dim_video', '参考视频')}: {t('rate_display.without_video', '无视')}×{vm.no ?? 1} / {t('rate_display.with_video', '含视')}×{vm.yes ?? 1.5}</Text>
        </div>
      );
    }
    if (rule.billing_rule === 'kling4_video' || rule.billing_rule === 'video_res_ref') {
      const resRates = ext.resolution_rates || {};
      const entries = Object.entries(resRates);
      if (entries.length > 0) {
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
            {entries.map(([res, rates]: [string, any]) => (
              <Text key={res} type="secondary" style={s}>
                {res.toUpperCase()}: {fp(priceFactor !== undefined && typeof rates?.no_input !== 'number' ? 1 : rates?.no_input ?? 0)}({t('rate_display.without_video', '无视')}) / {fp(priceFactor !== undefined && typeof rates?.with_input !== 'number' ? 0.6 : rates?.with_input ?? 0)}({t('rate_display.with_video', '含视')}){t('rate_display.per_second', '/秒')}
                {rule.billing_rule === 'kling4_video' && Number(rates?.hdr_rate) > 0
                  ? ` (+HDR ${fp(rates.hdr_rate)}${t('rate_display.per_second', '/秒')})`
                  : ''}
              </Text>
            ))}
          </div>
        );
      }
      if (rule.billing_rule === 'kling4_video' && priceFactor !== undefined) {
        return <Text type="secondary" style={s}>720P: {fp(1)}({t('rate_display.without_video', '无视')}) / {fp(0.6)}({t('rate_display.with_video', '含视')}){t('rate_display.per_second', '/秒')}</Text>;
      }
      return (
        <Text type="secondary" style={s}>
          {rule.billing_rule === 'kling4_video'
            ? t('rate_display.kling4_default', '720P: 1.0(无视)/0.6(含视) /秒')
            : t('rate_display.video_duration_res_empty', '按视频时长及生成分辨率计费 (无有效配置)')}
        </Text>
      );
    }
    if (rule.billing_rule === 'vidu_video') {
      const discount = ext.offpeak_discount;
      const extraNode = discount !== undefined && discount !== 1
        ? <Text type="secondary" style={s}>{t('rate_display.offpeak', '错峰')}: ×{discount}</Text>
        : undefined;
      return renderPriceTableSummary('s', extraNode);
    }
    if (rule.billing_rule === 'volc_enhance_cascade') {
      return renderPriceTableSummary('s');
    }
    if (rule.billing_rule === 'volc_audio_gen') {
      return renderKeyedPriceTable(
        [
          ['text', t('billing_rules.volc_audio_text', '文生音频')],
          ['ref_no_video', t('billing_rules.volc_audio_ref_no_video', '多模态参考(无视频)')],
          ['ref_video', t('billing_rules.volc_audio_ref_video', '多模态参考(含视频)')],
          ['dubbing', t('billing_rules.volc_audio_dubbing', '视频翻配')],
          ['separate', t('billing_rules.volc_audio_separate', '音频分轨')],
        ],
        ext.duration_unit === 'second' ? t('rate_display.per_second', '/秒') : t('rate_display.per_minute', '/分钟'),
      );
    }
    return <Text type="secondary" style={s}>{fp(rule.duration_rate)}{durationUnitLabel}</Text>;
  };

  const hasTimeMultipliers = ext?.enable_time_multipliers && Array.isArray(ext.time_multipliers) && ext.time_multipliers.length > 0;
  const preciseTime = preciseTimeMultiplier || priceFactor !== undefined;
  const timeRate = (value: number) => preciseTime && Number.isFinite(value) && Number(formatRate(value)) !== value ? String(value) : formatRate(value);
  const timeFree = (value: number) => preciseTime ? value === 0 : isFreeTimeMultiplier(value);
  const invertRemainder = Number(ext?.invert_remainder_multiplier);
  const invertRemainderOk = ext?.invert_remainder_multiplier != null && (!preciseTime || ext.invert_remainder_multiplier !== '') && Number.isFinite(invertRemainder) && invertRemainder >= 0;
  const legacySchedule = preciseTime && ext?.invert_time_multipliers && !invertRemainderOk;
  const displayTimeMultipliers = hasTimeMultipliers && legacySchedule ? expandMerchantLegacySchedule(ext.time_multipliers) : ext?.time_multipliers;
  const titleLabel = hideRuleLabel ? t('rate_display.billing_title', '计费') : ruleLabel;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 0 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
        <span style={{ fontSize: '11px', lineHeight, margin: 0, color: 'var(--text-secondary, #595959)' }}>{titleLabel}</span>
        {discountTag}
        {hasTimeMultipliers && (
          <Tooltip title={
            <div>
              <div style={{ fontWeight: 600, marginBottom: 4 }}>
                {t('rate_display.time_multiplier_title', { count: ext.time_multipliers.length, defaultValue: `已启用时段倍率 (共 ${ext.time_multipliers.length} 条，相对上方默认价)` })}
                {invertRemainderOk ? (
                  timeFree(invertRemainder)
                    ? t('rate_display.invert_remainder_free', { defaultValue: ' · 未规划 免费' })
                    : t('rate_display.invert_remainder', { ratio: timeRate(invertRemainder), defaultValue: ` · 未规划 ${timeRate(invertRemainder)} 倍` })
                ) : ''}
              </div>
              {displayTimeMultipliers.map((tm: any, i: number) => {
                const daysText = isAllWeekdays(tm.days) ? t('rate_display.every_day', '每天') : formatWeekdayRange(tm.days, weekdayLabels);
                const ratio = Number(tm.multiplier);
                const allDay = !!tm.all_day;
                const timesUnit = t('rate_display.times', '倍');
                const ratioLabel = timeFree(ratio) ? t('rate_display.free', '免费') : `${timeRate(ratio)}${timesUnit}`;
                return (
                  <div key={i} style={{ fontSize: 11 }}>
                    {allDay ? t('rate_display.all_day', '全天') : `${tm.start} - ${tm.end}`} {daysText}: <b>{ratioLabel}</b>
                    {allDay && !legacySchedule ? t('rate_display.all_day_override', '（可被更细时段覆盖）') : ''}
                  </div>
                );
              })}
            </div>
          }>
            <Tag color="volcano" style={{ margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '14px' }}>
              {t('rate_display.time_multiplier_tag', '时段倍率')}
            </Tag>
          </Tooltip>
        )}
      </div>
      {renderDetails()}
      {rule.billing_type === 'tokens' && (() => {
        const isTokenTiered = tiers.length > 0 && ['tiered', 'doubao_chat', 'gpt_chat', 'claude', 'gemini'].includes(rule.billing_rule);
        const extras: React.ReactNode[] = [];
        if (isTokenTiered && rule.billing_rule === 'gemini' && Number(ext.image_completion_rate) > 0) {
          extras.push(<React.Fragment key="img_out">{t('rate_display.image_c', '图片输出')}: {fp(ext.image_completion_rate)}/1M</React.Fragment>);
        }
        if (['claude', 'gpt_chat', 'gemini'].includes(rule.billing_rule)) {
          const defFast = rule.billing_rule === 'gemini' ? 1.8 : 2;
          const fastM = Number(ext.service_tier_fast_multiplier) > 0 ? Number(ext.service_tier_fast_multiplier) : defFast;
          if (fastM !== 1) extras.push(`${rule.billing_rule === 'claude' ? t('rate_display.fast_tier', 'Fast 极速') : 'Priority'}: ×${fastM}`);
          const flexM = (rule.billing_rule === 'gpt_chat' || rule.billing_rule === 'gemini') ? (Number(ext.service_tier_flex_multiplier) > 0 ? Number(ext.service_tier_flex_multiplier) : 0.5) : 1;
          if (flexM !== 1) extras.push(`Flex: ×${flexM}`);
        }
        if (rule.billing_rule !== 'glm_5_3' && Number(ext.web_search_rate) > 0) {
          extras.push(<React.Fragment key="ws">{t('rate_display.web_search', '联网搜索')}: {fp(ext.web_search_rate)}{t('rate_display.per_1k_queries', '/千次')}</React.Fragment>);
        }
        if (extras.length === 0) return null;
        const extraPrefix = isTokenTiered
          ? t('rate_display.extra_fees_all_tiers', '附加(全阶梯)')
          : t('rate_display.extra_fees', '附加');
        return (
          <Text type="secondary" style={extraDividerStyle}>
            <span style={{ fontWeight: 500 }}>{extraPrefix}:</span>{' '}
            {extras.map((node, i) => <React.Fragment key={i}>{i > 0 ? ' · ' : ''}{node}</React.Fragment>)}
          </Text>
        );
      })()}
    </div>
  );
};

export default RateDisplay;
