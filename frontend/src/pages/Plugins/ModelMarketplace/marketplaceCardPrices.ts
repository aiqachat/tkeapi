/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { resolveFreeImageCount } from '../../../utils/billingFreeImages';
import { isClaudeRule } from '../../Models/RateDisplay';
import { sortResolutionKeys } from '../../Models/discountSchedule';
import type { MarketplaceModel } from './marketplaceModelRoutes';

// 智能兜底计费规则生成
export const getFallbackBilling = (variant: any) => {
  if (variant.billing) return variant.billing;
  const mid = variant.mid || '';
  const typeName = variant.type_name || '';

  // 1. 火山引擎画质增强与字幕擦除预置模型兜底
  if (mid.startsWith('vve-') || mid.startsWith('vvs-')) {
    const isErase = mid.startsWith('vvs-');
    return {
      billing_type: 'duration',
      billing_rule: isErase ? 'standard' : 'video_quality',
      fixed_rate: 0,
      duration_rate: 0,
      pricing_tiers: '[]',
      extended_config: '{"duration_unit":"minute"}',
      name: isErase ? '火山字幕擦除默认规则' : '火山画质增强默认规则',
    };
  }

  // 2. 图像/生图/视频等其它模型按类型智能推断
  if (typeName.includes('图') || typeName.includes('媒体工具') || typeName.includes('Image') || typeName.includes('image')) {
    return {
      billing_type: 'requests',
      billing_rule: 'per_image',
      fixed_rate: 0,
      pricing_tiers: '[]',
      extended_config: '{}',
      name: '图片按张计费默认规则',
    };
  }

  if (typeName.includes('视频') || typeName.includes('Video') || typeName.includes('video')) {
    return {
      billing_type: 'duration',
      billing_rule: 'video_resolution',
      fixed_rate: 0,
      duration_rate: 0,
      pricing_tiers: '[]',
      extended_config: '{}',
      name: '视频按秒计费默认规则',
    };
  }

  // 3. 默认兜底为 tokens
  return {
    billing_type: 'tokens',
    billing_rule: 'standard',
    prompt_rate: 0,
    completion_rate: 0,
    pricing_tiers: '[]',
    extended_config: '{}',
    name: 'Tokens计费默认规则',
  };
};

export type ResolutionDiscountItem = {
  resolution: string;
  discount: number;
  isDiscounted: boolean;
};

type ResolutionDiscountInfo = {
  items: ResolutionDiscountItem[];
  discountedItems: ResolutionDiscountItem[];
  hasDifferentRates: boolean;
  minDiscount: number;
  discountMap: Record<string, number>;
  baseDiscount: number;
};

export const getEffectiveMarketplaceDiscount = (m?: MarketplaceModel | null): number | null => {
  if (!m) return null;
  if (m.price_factor !== undefined) return m.price_factor !== 1 ? m.price_factor : null;
  const hasGlobal = Number(m.global_discount_enabled) === 1 && m.global_discount !== undefined && m.global_discount !== null;
  if (!hasGlobal) return null;
  const g = Number(m.global_discount);
  if (Number.isFinite(g) && g >= 0) {
    return Math.abs(g - 1) > 1e-6 ? g : null;
  }
  return null;
};

export function formatMarketplaceAmount(value: number, symbol: string, merchant: boolean, digits: number): string {
  const amount = merchant
    ? (value > 0 && value < 0.0005 ? '<0.001' : value.toFixed(3))
    : parseFloat(value.toFixed(digits));
  return `${symbol}${amount}`;
}

// Seedance 2.0 按分辨率限时折扣解析：合并 resolution_rates 全部活跃档位与未命中回退折扣，输出有序明细与最低折扣
export const getVariantResolutionDiscounts = (m?: MarketplaceModel | null): ResolutionDiscountInfo | null => {
  if (!m || Number(m.global_discount_enabled) !== 1) return null;
  const billing = m.billing || getFallbackBilling(m);
  if (billing?.billing_rule !== 'seedance2.0') return null;
  const rawMap = m.resolution_discounts;
  if (!rawMap || typeof rawMap !== 'object') return null;
  const discountMap: Record<string, number> = {};
  Object.entries(rawMap).forEach(([k, v]) => {
    const norm = k.trim().toLowerCase();
    const num = Number(v);
    if (norm && Number.isFinite(num) && num >= 0) {
      discountMap[norm] = num;
    }
  });
  const mapKeys = Object.keys(discountMap);
  if (mapKeys.length === 0) return null;
  const baseDiscount = m.base_global_discount != null && Number.isFinite(Number(m.base_global_discount))
    ? Math.max(0, Number(m.base_global_discount))
    : 1;
  const ext = safeParseJson(billing.extended_config);
  const rateKeys = ext?.resolution_rates && typeof ext.resolution_rates === 'object'
    ? Object.keys(ext.resolution_rates)
    : [];
  const orderedKeys = sortResolutionKeys(rateKeys.length > 0 ? rateKeys : mapKeys);
  const items: ResolutionDiscountItem[] = orderedKeys.map((rawKey) => {
    const norm = rawKey.trim().toLowerCase();
    const discount = discountMap[norm] !== undefined ? discountMap[norm] : baseDiscount;
    return {
      resolution: rawKey,
      discount,
      isDiscounted: Math.abs(discount - 1) > 1e-6,
    };
  });
  const discountedItems = items.filter((item) => item.isDiscounted);
  if (discountedItems.length === 0) return null;
  const hasDifferentRates = items.some((item) => Math.abs(item.discount - items[0].discount) > 1e-6);
  const minDiscount = Math.min(...discountedItems.map((item) => item.discount));
  return { items, discountedItems, hasDifferentRates, minDiscount, discountMap, baseDiscount };
};

export const isPriceTableKeyEnabled = (key: string, rule: string | undefined, ext: any, disabledKeys: string[]) => {
  if (disabledKeys.includes(key)) return false;
  if (rule !== 'kling_video') return true;
  const parts = key.split('|');
  return (ext.enable_mode !== false || parts[0] === 'std')
    && (ext.enable_sound !== false || parts[1] === 'off')
    && (ext.enable_video_ref === true || parts[2] === 'no');
};

const getActivePriceTableEntries = (rule: string | undefined, ext: any) => {
  const pt = ext.price_table || {};
  const disabledKeys: string[] = Array.isArray(ext.price_table_disabled) ? ext.price_table_disabled : [];
  return Object.entries(pt as Record<string, number>).filter(([k]) => isPriceTableKeyEnabled(k, rule, ext, disabledKeys));
};

export const buildStandardTokenItems = (billing: any, ext: any, tp: any) => {
  const isGptChat = billing.billing_rule === 'gpt_chat';
  const isGemini = billing.billing_rule === 'gemini';
  const isClaude = isClaudeRule(billing);
  const pRate = Number(billing.prompt_rate) || 0;
  const cRate = Number(billing.completion_rate) || 0;
  let readRate = Number(billing.cached_rate) || 0;
  let writeShort = 0;
  let writeLong = 0;
  if (billing.billing_rule === 'kimi_chat' || isGptChat || isGemini) {
    writeShort = Number(ext.cache_write_rate) || 0;
    writeLong = isGemini ? 0 : (Number(isGptChat ? ext.cache_write_12h_rate : ext.cache_write_1h_rate) || 0);
  } else if (isClaude) {
    readRate = readRate || Number(billing.claude_cache_read_rate) || Number(ext.claude_cache_read_rate) || 0;
    writeShort = Number(billing.claude_cache_creation_rate) || Number(ext.claude_cache_creation_rate) || 0;
    writeLong = Number(ext.claude_cache_creation_1h_rate) || 0;
  }
  const items: TierPrice[] = [];
  if (pRate > 0) items.push({ label: tp('input', '输入'), price: pRate, unit: '/ 1M' });
  if (cRate > 0) items.push({ label: tp('output', '输出'), price: cRate, unit: '/ 1M' });
  if (readRate > 0) items.push({ label: tp('cache_read_short', '读缓'), price: readRate, unit: '/ 1M', isCacheRead: true });
  if (writeShort > 0) {
    items.push({
      label: isGptChat ? tp('cache_write_30m_short', '写缓(30m)') : ((isClaude || billing.billing_rule === 'kimi_chat') ? tp('cache_write_5m_short', '写缓(5m)') : tp('cache_write_short', '写缓')),
      price: writeShort,
      unit: '/ 1M',
    });
  }
  if (writeLong > 0) {
    items.push({ label: isGptChat ? tp('cache_write_12h_short', '写缓(12h)') : tp('cache_write_1h_short', '写缓(1h)'), price: writeLong, unit: '/ 1M' });
  }
  if (isGemini) {
    const audIn = Number(ext.audio_prompt_rate) || 0;
    const audCache = Number(ext.audio_cached_rate) || 0;
    const imgOut = Number(ext.image_completion_rate) || 0;
    if (audIn > 0) items.push({ label: tp('audio_input', '音频输入'), price: audIn, unit: '/ 1M' });
    if (audCache > 0) items.push({ label: tp('audio_cache', '音频读缓'), price: audCache, unit: '/ 1M', isCacheRead: true });
    if (imgOut > 0) items.push({ label: tp('image_output', '图片输出'), price: imgOut, unit: '/ 1M' });
  }
  return items;
};

export const getTokenServiceMultipliers = (rule: string | undefined, ext: any, tp: any): { label: string; mult: number }[] => {
  const res: { label: string; mult: number }[] = [];
  if (rule === 'claude' || rule === 'gpt_chat' || rule === 'gemini') {
    const defFast = rule === 'gemini' ? 1.8 : 2;
    const fastM = Number(ext.service_tier_fast_multiplier) > 0 ? Number(ext.service_tier_fast_multiplier) : defFast;
    if (fastM !== 1) res.push({ label: rule === 'claude' ? tp('fast_tier', 'Fast 极速') : 'Priority', mult: fastM });
    const flexM = (rule === 'gpt_chat' || rule === 'gemini') ? (Number(ext.service_tier_flex_multiplier) > 0 ? Number(ext.service_tier_flex_multiplier) : 0.5) : 1;
    if (flexM !== 1) res.push({ label: 'Flex', mult: flexM });
  }
  return res;
};

export const isImageBillingRule = (rule?: string, typeName?: string) =>
  ['per_image', 'vidu_image', 'image_resolution', 'image_size_pixel', 'volc_seedream_pro'].includes(rule || '') ||
  (rule || '').includes('image') || (typeName || '').includes('图片') || (typeName || '').includes('图像') || (typeName || '').includes('Image');

export const safeParseJson = (str: any, fb: any = {}): any => {
  if (!str) return fb;
  try {
    const r = typeof str === 'string' ? JSON.parse(str) : str;
    return Array.isArray(fb) && !Array.isArray(r) ? fb : (r || fb);
  } catch {
    return fb;
  }
};

type TierPrice = { label: string; price: number; unit: string; isCacheRead?: boolean };

export function marketplaceTokenTierPrices(tier: any, idx: number, br: string, tp: any, imageOutputRate = 0) {
  const pLabel = tier.max_prompt_tokens ? `≤${tier.max_prompt_tokens}k` : tp('unlimited');
  const cLabel = tier.max_completion_tokens ? `≤${tier.max_completion_tokens}k` : tp('unlimited');
  let title = `${tp('tier')} ${idx + 1}: ${tp('input')} ${pLabel}`;
  if (tier.max_completion_tokens) {
    title += ` | ${tp('output')} ${cLabel}`;
  }
  const items: TierPrice[] = [];
  items.push({ label: tp('text_input'), price: tier.prompt_rate, unit: '/ 1M' });
  items.push({ label: tp('text_output'), price: tier.completion_rate, unit: '/ 1M' });
  if (tier.audio_prompt_rate > 0) items.push({ label: tp('audio_input'), price: tier.audio_prompt_rate, unit: '/ 1M' });
  if (tier.cached_rate > 0) items.push({ label: tp('cache_read'), price: tier.cached_rate, unit: '/ 1M', isCacheRead: true });
  if (tier.cache_write_rate > 0) {
    const writeLabel = br === 'gpt_chat'
      ? tp('cache_write_30m_short', '写缓(30m)')
      : br === 'claude' ? tp('cache_write_5m_short', '写缓(5m)') : tp('cache_write');
    items.push({ label: writeLabel, price: tier.cache_write_rate, unit: '/ 1M' });
  }
  if (tier.cache_write_1h_rate > 0) items.push({ label: tp('cache_write_1h_short', '写缓(1h)'), price: tier.cache_write_1h_rate, unit: '/ 1M' });
  if (tier.cache_write_12h_rate > 0) items.push({ label: tp('cache_write_12h_short', '写缓(12h)'), price: tier.cache_write_12h_rate, unit: '/ 1M' });
  if (tier.audio_cached_rate > 0) items.push({ label: tp('audio_cache'), price: tier.audio_cached_rate, unit: '/ 1M', isCacheRead: true });
  if (imageOutputRate > 0) items.push({ label: tp('image_output', '图片输出'), price: imageOutputRate, unit: '/ 1M' });
  if (br === 'doubao_chat') {
    const subItems: [string, string, boolean?][] = [
      ['fast_prompt_rate', tp('low_latency_prompt')],
      ['fast_completion_rate', tp('low_latency_completion')],
      ['fast_cached_rate', tp('low_latency_cache'), true],
      ['fast_audio_prompt_rate', tp('low_latency_audio_prompt')],
      ['fast_audio_cached_rate', tp('low_latency_audio_cache'), true],
      ['flex_prompt_rate', tp('flex_prompt', '低优输入')],
      ['flex_completion_rate', tp('flex_completion', '低优输出')],
      ['flex_cached_rate', tp('flex_cache', '低优缓存'), true],
      ['flex_audio_prompt_rate', tp('flex_audio_prompt', '低优音频输入')],
      ['flex_audio_cached_rate', tp('flex_audio_cache', '低优音频缓存'), true],
    ];
    subItems.forEach(([k, label, isCacheRead]) => {
      if (tier[k] > 0) items.push({ label, price: tier[k], unit: '/ 1M', ...(isCacheRead ? { isCacheRead: true } : {}) });
    });
  }
  return { title, items };
}

export function marketplaceMediaTierPrices(enabledTiers: any[], br: string, ext: any, unit: string, tp: any) {
  const items: TierPrice[] = [];
  enabledTiers.forEach((tier: any) => {
    let label = tp('specification');
    if (tier.resolution && tier.fps_range) {
      label = `${tier.resolution} | ${({ '<=30': '≤30fps', '30-60': '30~60fps', '>60': '>60fps', '>30': '>30fps' } as Record<string, string>)[tier.fps_range] ?? tier.fps_range}`;
    } else if (tier.resolution) {
      label = tier.resolution;
    } else if (tier.size) {
      label = tier.size;
    } else if (tier.max_pixels_wan !== undefined) {
      label = `${tp('output_total_pixels')} <= ${tier.max_pixels_wan}${tp('ten_thousand_suffix')}`;
    }
    const tierRefSuffix = (br === 'image_resolution' || br === 'image_size_pixel') && Number(tier.image_ref_multiplier) > 0 && Number(tier.image_ref_multiplier) !== 1
      ? ` (${tp('img2img', '图生图')}×${tier.image_ref_multiplier})`
      : '';
    if (tier.quality_pricing) {
      items.push({ label: `${label} (${tp('quality_low')})${tierRefSuffix}`, price: tier.rate_low, unit });
      items.push({ label: `${label} (${tp('quality_medium')})${tierRefSuffix}`, price: tier.rate_medium, unit });
      items.push({ label: `${label} (${tp('quality_high')})${tierRefSuffix}`, price: tier.rate_high, unit });
    } else if (br === 'image_resolution_io') {
      items.push({ label: `${label} ${tp('image_input')}`, price: tier.input_rate, unit });
      items.push({ label: `${label} ${tp('image_generation')}`, price: tier.rate, unit });
    } else if (br === 'video_seconds_io') {
      items.push({ label: `${label} ${tp('video_input')}`, price: tier.input_rate, unit });
      items.push({ label: `${label} ${tp('video_generation')}`, price: tier.rate, unit });
    } else if (br === 'video_seconds_ref') {
      if (ext.enable_video_ref !== false) {
        items.push({ label: `${label} ${tp('no_ref_generation', '无参考-输出')}`, price: tier.rate_no_ref ?? tier.rate, unit });
        items.push({ label: `${label} ${tp('with_ref_input', '有参考-输入')}`, price: tier.input_rate_ref ?? tier.input_rate, unit });
        items.push({ label: `${label} ${tp('with_ref_generation', '有参考-输出')}`, price: tier.rate_ref ?? tier.rate, unit });
      } else {
        items.push({ label: `${label} ${tp('video_input')}`, price: tier.input_rate, unit });
        items.push({ label: `${label} ${tp('video_generation')}`, price: tier.rate, unit });
      }
    } else {
      items.push({ label: `${label}${tierRefSuffix}`, price: tier.rate, unit });
      if (br === 'volc_seedream_pro' && Number(tier.layer_rate) > 0) {
        items.push({ label: `${label} ${tp('layer_suffix', '(图层)')}`, price: tier.layer_rate, unit });
      }
    }
  });
  return items;
}

export function marketplaceReferenceTokenPrice(ext: any, tp: any): TierPrice {
  const freeTokens = ext.free_ref_tokens ?? 4096;
  return {
    label: `${tp('ref_assets', '参考素材')} (${tp('free_tokens_prefix', { tokens: freeTokens, defaultValue: `免 ${freeTokens} Token，超出` })})`,
    price: ext.ref_token_rate_per_1k ?? 0.02,
    unit: tp('unit_per_1k_tokens', '/千Token'),
  };
}

type CardPriceItem = {
  rate?: number;
  unit?: string;
  label?: string;
  text?: string;
  startsAt?: boolean;
  supplement?: boolean;
  discount?: number;
};

export function getMarketplaceCardPrices(model: MarketplaceModel, tp: (key: string, fallback?: any) => string, overview = false): {
  status: 'invalid' | 'free' | 'details' | 'priced';
  items: CardPriceItem[];
} {
  if (model.billing_invalid) return { status: 'invalid', items: [] };
  const billing = model.billing || getFallbackBilling(model);
  const { billing_type, prompt_rate, completion_rate, fixed_rate, duration_rate, billing_rule, extended_config, pricing_tiers } = billing;

  const ext = safeParseJson(extended_config);
  const tiers = safeParseJson(pricing_tiers, []);

  const items: CardPriceItem[] = [];
  const durationUnit = billing_rule === 'volc_audio_gen' || (!billing_rule || billing_rule === 'standard' || billing_rule === 'video_quality') && ext.duration_unit === 'minute'
    ? tp('unit_per_minute', '/分钟') : tp('unit_per_second');
  const addPrice = (rate: number, unit: string, label?: string, supplement = false, cacheRead = false) => {
    const discount = cacheRead && model.price_factor === undefined && model.type_name?.includes('聊天') && Number(model.global_discount_enabled) === 1 ? model.cache_read_global_discount ?? 1 : undefined;
    items.push({ rate, unit, label, supplement, discount });
  };
  let isFree = false;
  let merchantZeroTier = false;

  const pushMinPrice = (rates: (number | undefined | null)[], unit: string, labels?: string[]) => {
    if (model.price_factor !== undefined && rates.some(r => r === 0)) merchantZeroTier = true;
    const activeRates = rates.map(r => Number(r)).filter(r => !isNaN(r) && r > 0);
    if (activeRates.length > 0) {
      const rate = Math.min(...activeRates);
      const label = overview && labels ? labels[rates.findIndex(r => Number(r) === rate)] : undefined;
      items.push({ rate, unit, label, startsAt: true });
    }
  };

  function addPriceTableMinimum(unit: string) {
    const entries = getActivePriceTableEntries(billing_rule, ext);
    pushMinPrice(entries.map(([, rate]) => rate), unit, entries.map(([key]) => key));
  }

  // The overview needs the actual tariff label and unit. Use the same tier rows as native details.
  const mediaTierRules = ['image_resolution', 'image_resolution_io', 'image_size_pixel', 'volc_seedream_pro',
    'video_resolution', 'minimax_h3', 'video_seconds_io', 'video_seconds_ref', 'video_quality'];
  if (overview && Array.isArray(tiers) && tiers.length > 0 && mediaTierRules.includes(billing_rule)) {
    const unit = billing_type === 'duration' ? durationUnit : tp('unit_per_image');
    for (const item of marketplaceMediaTierPrices(tiers.filter(t => t.enabled !== false), billing_rule, ext, unit, tp)) {
      if (item.price > 0) addPrice(item.price, item.unit, item.label);
      if (model.price_factor !== undefined && item.price === 0) merchantZeroTier = true;
    }
  } else if (billing_type === 'tokens') {
    if ((billing_rule === 'tiered' || billing_rule === 'doubao_chat' || billing_rule === 'gpt_chat' || billing_rule === 'claude' || billing_rule === 'gemini') && Array.isArray(tiers) && tiers.length > 0) {
      if (overview) {
        tiers.forEach((tier, idx) => {
          const group = marketplaceTokenTierPrices(tier, idx, billing_rule, tp, billing_rule === 'gemini' ? Number(ext.image_completion_rate) : 0);
          for (const item of group.items) {
            if (item.price > 0) addPrice(item.price, '/1M', `${group.title} · ${item.label}`, false, item.isCacheRead);
          }
        });
        isFree = items.length === 0;
      } else {
        const firstTier = tiers[0];
        const pRate = firstTier.prompt_rate !== undefined && firstTier.prompt_rate !== null ? Number(firstTier.prompt_rate) : 0;
        const cRate = firstTier.completion_rate !== undefined && firstTier.completion_rate !== null ? Number(firstTier.completion_rate) : 0;
        if (pRate === 0 && cRate === 0) isFree = true;
        if (pRate > 0) addPrice(pRate, '/1M', tp('input'));
        if (cRate > 0) addPrice(cRate, '/1M', tp('output'));
      }
    }
    else if (billing_rule === 'gpt_billing') {
      const gptConfig = (ext && typeof ext.gpt_config === 'object' && ext.gpt_config !== null) ? ext.gpt_config : {};
      const configItems = [
        { key: 'input_text', label: tp('input_text_short') },
        { key: 'cached_input_text', label: tp('cached_input_text_short') },
        { key: 'input_image', label: tp('input_image_short') },
        { key: 'cached_input_image', label: tp('cached_input_image_short') },
        { key: 'output_image', label: tp('output_image_short') },
      ];
      const enabledItems = configItems.filter(item => gptConfig[item.key]?.enabled);
      if (enabledItems.length === 0) {
         items.push({ text: tp('gpt_billing_disabled') });
      } else {
         enabledItems.forEach(item => {
           addPrice(gptConfig[item.key].rate, '/1M', item.label);
         });
      }
    }
    else if (billing_rule === 'multimodal') {
      const pRate = prompt_rate !== undefined && prompt_rate !== null ? Number(prompt_rate) : 0;
      const imgRate = ext.image_prompt_rate !== undefined && ext.image_prompt_rate !== null ? Number(ext.image_prompt_rate) : 0;
      const cRate = completion_rate !== undefined && completion_rate !== null ? Number(completion_rate) : 0;
      const imgCompRate = ext.image_completion_rate !== undefined && ext.image_completion_rate !== null ? Number(ext.image_completion_rate) : 0;
      if (pRate === 0 && imgRate === 0 && cRate === 0 && imgCompRate === 0) isFree = true;
      if (pRate > 0) addPrice(pRate, '/1M', tp('text_prompt_short'));
      if (imgRate > 0) addPrice(imgRate, '/1M', tp('image_prompt_short'));
      if (cRate > 0) addPrice(cRate, '/1M', tp('text_completion_short', '文本出'));
      if (imgCompRate > 0) addPrice(imgCompRate, '/1M', tp('image_completion_short', '图片出'));
    }
    else if (billing_rule === 'seedance2.0' && ext.resolution_rates) {
      const rates = ext.resolution_rates || {};
      const resInfo = getVariantResolutionDiscounts(model);
      let best: CardPriceItem | undefined;
      let lowest = Infinity;
      const keys = resInfo ? sortResolutionKeys(Object.keys(rates)) : Object.keys(rates);
      for (const key of keys) {
        const discount = resInfo?.discountMap[key.trim().toLowerCase()] ?? resInfo?.baseDiscount;
        for (const mode of ['with_video', 'without_video'] as const) {
          const raw = rates[key]?.[mode];
          if (model.price_factor !== undefined && raw === 0) merchantZeroTier = true;
          const rate = Number(raw);
          const effective = rate * (discount ?? 1);
          if (rate > 0 && effective < lowest) {
            lowest = effective;
            best = { rate, discount, unit: '/1M', startsAt: true,
              label: overview ? `${key} · ${tp(mode)}` : undefined };
          }
        }
      }
      if (best) items.push(best);
    }
    else if (billing_rule === 'seedance1.5pro') {
      pushMinPrice([ext.base_rate, ext.audio_rate], '/1M', [tp('without_audio'), tp('with_audio')]);
    }
    else if (billing_rule === 'seedance1.0') {
      pushMinPrice([ext.online_rate, ext.offline_rate], '/1M', [tp('online'), tp('offline')]);
    }
    else if (billing_rule === 'volcengine') {
      const modes = ['base', 'audio', 'video'];
      const rates = modes.map(mode => overview && ext[`volc_${mode}_enabled`] === false ? undefined : ext[`volc_${mode}_rate`]);
      pushMinPrice(rates, '/1M', [tp('text_only'), tp('with_audio'), tp('with_video')]);
    }
  } else if (billing_type === 'requests') {
    if (billing_rule === 'image_resolution' && Array.isArray(tiers) && tiers.length > 0) {
      pushMinPrice(tiers.filter(t => t.enabled !== false).map(t => t.rate), tp('unit_per_image'));
    }
    else if (billing_rule === 'image_resolution_io' && Array.isArray(tiers) && tiers.length > 0) {
      pushMinPrice(tiers.filter(t => t.enabled !== false).flatMap(t => [t.input_rate, t.rate]), tp('unit_per_image'));
    }
    else if (billing_rule === 'image_size_pixel' && Array.isArray(tiers) && tiers.length > 0) {
      const rates: number[] = [];
      tiers.filter(t => t.enabled !== false).forEach(t => {
        rates.push(t.quality_pricing ? t.rate_low : t.rate);
      });
      pushMinPrice(rates, tp('unit_per_image'));
    }
    else if (billing_rule === 'volc_seedream_pro' && Array.isArray(tiers) && tiers.length > 0) {
      const rates = tiers.filter(t => t.enabled !== false).flatMap(t => [t.rate, t.layer_rate]).filter(r => r !== undefined && r !== null && r !== '').map(Number).filter(r => !isNaN(r) && (r > 0 || (model.price_factor !== undefined && r === 0)));
      pushMinPrice(rates, tp('unit_per_image'));
    }
    else if (billing_rule === 'vidu_image') {
      addPriceTableMinimum(tp('unit_per_image'));
    }
    else if (billing_rule === 'characters') {
      const fRate = fixed_rate !== undefined && fixed_rate !== null ? Number(fixed_rate) : 0;
      if (fRate === 0) isFree = true;
      else addPrice(fRate, tp('unit_per_10k_chars'));
    }
  } else if (billing_type === 'duration') {
    if ((billing_rule === 'video_resolution' || billing_rule === 'minimax_h3') && Array.isArray(tiers) && tiers.length > 0) {
      pushMinPrice(tiers.filter(t => t.enabled !== false).map(t => t.rate), tp('unit_per_second'));
    }
    else if ((billing_rule === 'video_seconds_io' || billing_rule === 'video_seconds_ref') && Array.isArray(tiers) && tiers.length > 0) {
      pushMinPrice(
        tiers.filter(t => t.enabled !== false).flatMap(t => [
          t.input_rate,
          t.rate,
          t.rate_no_ref,
          t.rate_ref,
          t.input_rate_ref,
        ].filter((p): p is number => typeof p === 'number' && (p > 0 || (model.price_factor !== undefined && p === 0)))),
        tp('unit_per_second')
      );
    }
    else if (billing_rule === 'kling_video' || billing_rule === 'vidu_video' || billing_rule === 'volc_enhance_cascade') {
      addPriceTableMinimum(tp('unit_per_second'));
    }
    else if (billing_rule === 'volc_audio_gen') {
      addPriceTableMinimum(durationUnit);
    }
    else if (billing_rule === 'kling4_video' || billing_rule === 'video_res_ref') {
      const rates = ext.resolution_rates || {};
      const values: number[] = [];
      const labels: string[] = [];
      const resolutions = Object.keys(rates);
      if (billing_rule === 'kling4_video' && !resolutions.length && model.price_factor !== undefined) resolutions.push('720p');
      for (const key of resolutions) {
        for (const mode of ['with_input', 'no_input'] as const) {
          const raw = rates[key]?.[mode];
          if (raw === undefined && (billing_rule === 'video_res_ref' || model.price_factor === undefined)) continue;
          const rate = model.price_factor !== undefined && typeof raw !== 'number' ? (mode === 'with_input' ? 0.6 : 1) : raw;
          values.push(rate);
          if (overview) labels.push(`${key} · ${tp(mode === 'with_input' ? 'with_video_input' : 'without_video_input')}`);
        }
      }
      pushMinPrice(values, tp('unit_per_second'), labels);
    }
    else if (billing_rule === 'video_quality' && Array.isArray(tiers) && tiers.length > 0) {
      pushMinPrice(tiers.filter(t => t.enabled !== false).map(t => t.rate), durationUnit);
    }
    else if (billing_rule === 'fal_ref_video') {
      const rates = model?.price_factor !== undefined ? ext.merchant_output_rates : undefined;
      if (rates) pushMinPrice([rates['480p'], rates['768p'], rates['1080p']], tp('unit_per_second'), ['480p', '768p', '1080p']);
      else {
        const dRate = duration_rate !== undefined && duration_rate !== null ? Number(duration_rate) : 0;
        if (dRate > 0) addPrice(dRate, tp('unit_per_second'));
      }
    }
  }

  if (items.length === 0 && !isFree) {
    if (billing_type === 'tokens') {
      const tokenItems = buildStandardTokenItems(billing, ext, tp);
      if (tokenItems.length === 0) isFree = true;
      else {
        tokenItems.forEach(it => addPrice(it.price, '/1M', it.label, false, it.isCacheRead));
      }
    } else if (billing_type === 'requests') {
      const fRate = fixed_rate !== undefined && fixed_rate !== null ? Number(fixed_rate) : 0;
      if (fRate === 0) isFree = true;
      else {
        const unit = (!billing_rule || billing_rule === 'standard' || billing_rule === 'fixed') && ext.request_unit === 'per_1k'
          ? tp('unit_per_1k_requests', '/千次') : isImageBillingRule(billing_rule, model.type_name) ? tp('unit_per_image') : tp('unit_per_request');
        addPrice(fRate, unit);
      }
    } else if (billing_type === 'duration') {
      const dRate = duration_rate !== undefined && duration_rate !== null ? Number(duration_rate) : 0;
      if (dRate === 0) isFree = true;
      else {
        addPrice(dRate, durationUnit);
      }
    }
  }

  if (billing_type === 'tokens') {
    getTokenServiceMultipliers(billing_rule, ext, tp).forEach(m => items.push({ label: m.label, text: `×${m.mult}` }));
    if (billing_rule !== 'glm_5_3' && Number(ext.web_search_rate) > 0) {
      isFree = false;
      addPrice(Number(ext.web_search_rate), tp('unit_per_1k_queries', '/千次'), tp('web_search', '联网搜索'));
    }
  }

  if (overview && ['volc_seedream_pro', 'minimax_h3', 'video_seconds_io', 'video_seconds_ref'].includes(billing_rule) && Number(prompt_rate) > 0) {
    const freeCount = resolveFreeImageCount(ext.free_image_count, billing_rule);
    addPrice(Number(prompt_rate), tp('unit_per_image'), freeCount > 0 ? tp('free_images_then_extra', { n: freeCount }) : tp('input_image'), true);
    isFree = false;
  }
  if (overview && billing_rule === 'fal_ref_video') {
    const ref = marketplaceReferenceTokenPrice(ext, tp);
    if (ref.price > 0) {
      addPrice(ref.price, ref.unit, ref.label);
      isFree = false;
    }
  }
  if (merchantZeroTier || (isFree && model.price_factor !== undefined && !(billing_type === 'requests' && billing_rule === 'fixed' && fixed_rate !== undefined && fixed_rate !== null && Number(fixed_rate) === 0))) {
    return { status: 'details', items: [] };
  }
  return { status: isFree ? 'free' : 'priced', items };
}
