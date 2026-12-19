/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export interface RemoteModelBilling {
  billing_type?: string;
  billing_rule?: string;
  prompt_rate?: number;
  completion_rate?: number;
  cached_rate?: number;
  claude_cache_creation_rate?: number;
  claude_cache_read_rate?: number;
  fixed_rate?: number;
  duration_rate?: number;
  pricing_tiers?: unknown;
  extended_config?: unknown;
}

export interface RemoteModelDiscounts {
  global_discount_enabled?: number;
  global_discount?: number;
  cache_read_global_discount?: number | null;
  cache_read_effective_discount?: number | null;
  base_global_discount?: number | null;
  discount_schedule?: string | null;
  effective_discount_schedule?: string | null;
  resolution_discounts?: Record<string, number> | null;
  user_level_discount?: number;
  user_model_discount?: number | null;
  user_model_cache_read_discount?: number | null;
  user_model_discount_limited?: boolean;
  user_model_resolution_discounts?: Record<string, number> | null;
  user_model_discount_end_at?: string | null;
  effective_discount?: number;
  regular_effective_discount?: number;
  peak_effective_discount?: number;
  site_timezone?: string | null;
}

export interface ParsedDiscountScheduleSlot {
  all_day: boolean;
  start: string;
  end: string;
  days: number[];
  global_discount: number;
  public_discount?: number;
}

export interface UpstreamDiscountProfileSummary {
  currentRate: number;
  regularRate: number;
  peakRate: number;
  currentPublicRate: number;
  regularPublicRate: number;
  peakPublicRate: number;
  hasDynamicSchedule: boolean;
  scheduleKind: 'slots' | 'limited' | 'none';
  slots: ParsedDiscountScheduleSlot[];
  limitedDiscount: number | null;
  limitedPublicDiscount: number | null;
  limitedResolutions: Array<{ resolution: string; rate: number; publicRate: number }>;
  endAt: string;
}

export function resolveUpstreamDiscountProfile(
  d?: RemoteModelDiscounts | null,
): UpstreamDiscountProfileSummary {
  const currentRate = asFiniteNum(d?.effective_discount) ?? 1.0;
  const userLevel = asFiniteNum(d?.user_level_discount);
  const userModel = asFiniteNum(d?.user_model_discount);
  const baseGlobal = asFiniteNum(d?.base_global_discount);
  const globalDisc = asFiniteNum(d?.global_discount);
  const globalEnabled = d?.global_discount_enabled === 1;
  const currentPublicRate = globalEnabled ? (globalDisc ?? 1.0) : 1.0;
  const regularPublicRate = globalEnabled ? (baseGlobal ?? globalDisc ?? 1.0) : 1.0;
  const pubResMap = normalizeDiscountMap(d?.resolution_discounts);
  const pubSlots = parseDiscountScheduleSlots(d?.discount_schedule);

  let scheduleKind: 'slots' | 'limited' | 'none' = 'none';
  let slots: ParsedDiscountScheduleSlot[] = [];
  let limitedDiscount: number | null = null;
  let limitedPublicDiscount: number | null = null;
  let limitedResolutions: Array<{ resolution: string; rate: number; publicRate: number }> = [];
  let endAt = '';

  const effRec = parseJsonRecord(d?.effective_discount_schedule);
  if (effRec) {
    const rawLim = effRec.limited as Record<string, unknown> | undefined;
    if (rawLim && typeof rawLim === 'object' && rawLim.enabled === true) {
      const ld = asFiniteNum(rawLim.discount);
      if (ld !== null && ld >= 0) {
        limitedDiscount = ld;
        limitedPublicDiscount = currentPublicRate;
      }
      const resObj = rawLim.resolution_discounts;
      if (resObj && typeof resObj === 'object' && !Array.isArray(resObj)) {
        limitedResolutions = Object.entries(resObj as Record<string, unknown>)
          .map(([k, v]) => {
            const normKey = k.trim().toLowerCase();
            const rate = asFiniteNum(v);
            const pubR = pubResMap[normKey] ?? regularPublicRate;
            return { resolution: normKey, rate, publicRate: Math.round(pubR * 10000) / 10000 };
          })
          .filter(
            (x): x is { resolution: string; rate: number; publicRate: number } =>
              Boolean(x.resolution) && x.rate !== null && x.rate >= 0,
          );
      }
      if (typeof rawLim.end_at === 'string') endAt = rawLim.end_at.trim();
      if (limitedDiscount !== null || limitedResolutions.length > 0) {
        scheduleKind = 'limited';
      }
    } else if (effRec.enabled === true && Array.isArray(effRec.slots)) {
      const effSlots = parseDiscountScheduleSlots(d?.effective_discount_schedule);
      slots = effSlots.map((s, idx) => {
        const matchedPub =
          pubSlots.find(
            (ps) =>
              ps.all_day === s.all_day &&
              ps.start.trim() === s.start.trim() &&
              ps.end.trim() === s.end.trim() &&
              ps.days.join(',') === s.days.join(','),
          ) ||
          (pubSlots[idx] &&
          pubSlots[idx].all_day === s.all_day &&
          pubSlots[idx].start.trim() === s.start.trim() &&
          pubSlots[idx].end.trim() === s.end.trim()
            ? pubSlots[idx]
            : undefined);
        return {
          ...s,
          public_discount: Math.round((matchedPub?.global_discount ?? regularPublicRate) * 10000) / 10000,
        };
      });
      if (typeof effRec.end_at === 'string') endAt = effRec.end_at.trim();
      if (slots.length > 0) scheduleKind = 'slots';
    }
  } else {
    // 兼容旧版上游，或新版上游本账号恒定专属折扣（effective_discount_schedule 为空）但存在公开分时段折扣
    const explicitRegEff = asFiniteNum(d?.regular_effective_discount);
    if (pubSlots.length > 0) {
      slots = pubSlots.map((s) => {
        let rate = s.global_discount;
        if (explicitRegEff !== null) {
          rate = explicitRegEff;
        } else {
          if (userLevel !== null && userLevel > 0) rate = Math.min(rate, userLevel);
          if (userModel !== null && userModel >= 0) rate = Math.min(rate, userModel);
        }
        return {
          ...s,
          global_discount: Math.round(rate * 10000) / 10000,
          public_discount: Math.round(s.global_discount * 10000) / 10000,
        };
      });
      const pubRec = parseJsonRecord(d?.discount_schedule);
      if (pubRec && typeof pubRec.end_at === 'string') endAt = pubRec.end_at.trim();
      scheduleKind = 'slots';
    } else {
      const resMap = new Map<string, number>();
      for (const src of [d?.resolution_discounts, d?.user_model_resolution_discounts]) {
        if (src && typeof src === 'object') {
          for (const [k, v] of Object.entries(src)) {
            const rk = k.trim().toLowerCase();
            const n = asFiniteNum(v);
            if (rk && n !== null && n >= 0) {
              const effR = userLevel !== null && userLevel > 0 ? Math.min(n, userLevel) : n;
              const prev = resMap.get(rk);
              resMap.set(rk, prev !== undefined ? Math.min(prev, effR) : effR);
            }
          }
        }
      }
      if (resMap.size > 0) {
        limitedResolutions = Array.from(resMap.entries()).map(([resolution, rate]) => ({
          resolution,
          rate: Math.round(rate * 10000) / 10000,
          publicRate: Math.round((pubResMap[resolution] ?? regularPublicRate) * 10000) / 10000,
        }));
        endAt = d?.user_model_discount_end_at?.trim() || '';
        scheduleKind = 'limited';
      }
    }
  }

  let regularRate = asFiniteNum(d?.regular_effective_discount);
  if (regularRate === null) {
    if (baseGlobal !== null) {
      let reg = baseGlobal;
      if (userLevel !== null && userLevel > 0) reg = Math.min(reg, userLevel);
      if (userModel !== null && userModel >= 0) reg = Math.min(reg, userModel);
      regularRate = Math.max(reg, currentRate);
    } else if (slots.length > 0 && globalEnabled) {
      let reg = globalDisc ?? 1.0;
      if (userLevel !== null && userLevel > 0) reg = Math.min(reg, userLevel);
      if (userModel !== null && userModel >= 0) reg = Math.min(reg, userModel);
      regularRate = Math.max(reg, currentRate);
    } else {
      regularRate = currentRate;
    }
  }

  let peakRate = asFiniteNum(d?.peak_effective_discount);
  if (peakRate === null) {
    peakRate = Math.max(currentRate, regularRate);
    for (const s of slots) peakRate = Math.max(peakRate, s.global_discount);
    if (limitedDiscount !== null) peakRate = Math.max(peakRate, limitedDiscount);
    for (const r of limitedResolutions) peakRate = Math.max(peakRate, r.rate);
  }

  let peakPublicRate = Math.max(currentPublicRate, regularPublicRate);
  for (const s of slots) {
    peakPublicRate = Math.max(peakPublicRate, s.public_discount ?? regularPublicRate);
  }
  if (limitedPublicDiscount !== null) {
    peakPublicRate = Math.max(peakPublicRate, limitedPublicDiscount);
  }
  for (const r of limitedResolutions) {
    peakPublicRate = Math.max(peakPublicRate, r.publicRate);
  }

  return {
    currentRate: Math.round(currentRate * 10000) / 10000,
    regularRate: Math.round(regularRate * 10000) / 10000,
    peakRate: Math.round(peakRate * 10000) / 10000,
    currentPublicRate: Math.round(currentPublicRate * 10000) / 10000,
    regularPublicRate: Math.round(regularPublicRate * 10000) / 10000,
    peakPublicRate: Math.round(peakPublicRate * 10000) / 10000,
    hasDynamicSchedule: scheduleKind !== 'none',
    scheduleKind,
    slots,
    limitedDiscount,
    limitedPublicDiscount,
    limitedResolutions,
    endAt,
  };
}

export function parseDiscountScheduleSlots(
  raw?: string | null,
): ParsedDiscountScheduleSlot[] {
  const rec = parseJsonRecord(raw);
  if (!rec || rec.enabled !== true || !Array.isArray(rec.slots)) return [];
  const out: ParsedDiscountScheduleSlot[] = [];
  for (const s of rec.slots) {
    if (!s || typeof s !== 'object') continue;
    const item = s as Record<string, unknown>;
    const disc = asFiniteNum(item.global_discount);
    if (disc === null || disc < 0) continue;
    const days = Array.isArray(item.days)
      ? item.days.map((d) => Number(d)).filter((d) => Number.isInteger(d))
      : [];
    out.push({
      all_day: item.all_day === true,
      start: typeof item.start === 'string' ? item.start : '',
      end: typeof item.end === 'string' ? item.end : '',
      days,
      global_discount: disc,
    });
  }
  return out;
}

export interface ParsedPriceEntry {
  label: string;
  rawPrice: number;
  unit: string;
  effectiveDiscount: number;
  resolutionTag?: string;
}

interface ParsedBillingSummary {
  ruleLabel: string;
  entries: ParsedPriceEntry[];
  hasExtraJson: boolean;
  parsedExtended: Record<string, unknown> | null;
  parsedTiers: unknown[];
}

function parseJsonRecord(raw: unknown): Record<string, unknown> | null {
  if (!raw) return null;
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if (!trimmed || trimmed === '{}' || trimmed === 'null') return null;
    try {
      const parsed: unknown = JSON.parse(trimmed);
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        return parsed as Record<string, unknown>;
      }
      return null;
    } catch {
      return null;
    }
  }
  if (typeof raw === 'object' && !Array.isArray(raw)) {
    const rec = raw as Record<string, unknown>;
    return Object.keys(rec).length > 0 ? rec : null;
  }
  return null;
}

function parseJsonArray(raw: unknown): unknown[] {
  if (!raw) return [];
  if (Array.isArray(raw)) return raw;
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if (!trimmed || trimmed === '[]' || trimmed === 'null') return [];
    try {
      const parsed: unknown = JSON.parse(trimmed);
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }
  return [];
}

function asFiniteNum(v: unknown): number | null {
  if (v === null || v === undefined || v === '') return null;
  const n = Number(v);
  return Number.isFinite(n) ? n : null;
}

function sortResolutionKeys(keys: string[]): string[] {
  const rank = (k: string): number => {
    const low = k.trim().toLowerCase();
    const pMatch = low.match(/^(\d+)p$/);
    if (pMatch) return Number(pMatch[1]);
    const kMatch = low.match(/^(\d+(?:\.\d+)?)k$/);
    if (kMatch) return Math.round(Number(kMatch[1]) * 1000);
    return 999999;
  };
  return [...keys].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

function normalizeDiscountMap(
  raw: Record<string, number> | null | undefined,
): Record<string, number> {
  const out: Record<string, number> = {};
  if (!raw || typeof raw !== 'object') return out;
  for (const [k, v] of Object.entries(raw)) {
    const norm = k.trim().toLowerCase();
    const num = asFiniteNum(v);
    if (norm && num !== null && num >= 0) {
      out[norm] = num;
    }
  }
  return out;
}

function resolveSeedanceResolutionDiscount(
  resKey: string,
  discounts: RemoteModelDiscounts | null | undefined,
): number {
  const fallback = asFiniteNum(discounts?.effective_discount) ?? 1;
  if (!discounts) return fallback;
  const norm = resKey.trim().toLowerCase();

  // 优先采用上游已结合账号等级与底价算好的有效分辨率限时折扣
  const effRec = parseJsonRecord(discounts.effective_discount_schedule);
  const effLim = effRec?.limited as Record<string, unknown> | undefined;
  if (effLim && typeof effLim === 'object' && effLim.enabled === true) {
    const effResMap = normalizeDiscountMap(
      effLim.resolution_discounts as Record<string, number> | null | undefined,
    );
    if (effResMap[norm] !== undefined) {
      return effResMap[norm];
    }
  }

  const siteResMap = normalizeDiscountMap(discounts.resolution_discounts);
  const userResMap = normalizeDiscountMap(discounts.user_model_resolution_discounts);

  const candidates: number[] = [];
  if (userResMap[norm] !== undefined) {
    candidates.push(userResMap[norm]);
  } else {
    const umd = asFiniteNum(discounts.user_model_discount);
    if (umd !== null && umd >= 0) candidates.push(umd);
  }
  if (discounts.global_discount_enabled === 1) {
    if (siteResMap[norm] !== undefined) {
      candidates.push(siteResMap[norm]);
    } else {
      const g = asFiniteNum(discounts.global_discount);
      if (g !== null && g >= 0) candidates.push(g);
    }
  }
  const lvl = asFiniteNum(discounts.user_level_discount);
  if (lvl !== null && lvl > 0) {
    candidates.push(lvl);
  }
  if (candidates.length === 0) return fallback;
  // 若该分辨率存在独立折扣则取最优，同时不低于无分辨率区分时的兜底逻辑
  if (siteResMap[norm] !== undefined || userResMap[norm] !== undefined) {
    return Math.min(...candidates);
  }
  return fallback;
}

const RULE_LABELS: Record<string, string> = {
  'seedance2.0': 'Seedance 2.0 (分辨率/1M)',
  'seedance1.5pro': 'Seedance 1.5 Pro (1M)',
  'seedance1.0': 'Seedance 1.0 (1M)',
  kling4_video: '可灵 4.0 视频 (按秒)',
  video_res_ref: '分辨率+参考视频 (按秒)',
  kling_video: '可灵视频 (按秒)',
  vidu_video: 'Vidu 视频 (按秒)',
  vidu_image: 'Vidu 图像 (按张)',
  volc_enhance_cascade: '火山画质增强 (按秒)',
  volc_audio_gen: '火山音频生成 1.5 (按分钟)',
  volc_image_enhance: '火山图像画质增强 (按千次)',
  fal_ref_video: 'Fal 参考视频 (按秒)',
  volcengine: '火山多模态 (1M)',
  volc_seedream_pro: 'Seedream Pro (按张)',
  minimax_h3: 'MiniMax 视频 (按秒)',
  video_resolution: '视频分辨率 (按秒)',
  video_seconds_io: '视频输入/输出 (按秒)',
  video_seconds_ref: '视频参考生成 (按秒)',
  video_quality: '视频画质档位 (按秒)',
  image_resolution: '图像分辨率 (按张)',
  image_resolution_io: '图像输入/输出 (按张)',
  image_size_pixel: '图像像素档位 (按张)',
  per_image: '按张计费',
  per_second: '按秒计费',
  tiered: '上下文阶梯 (1M)',
  doubao_chat: '双维阶梯 (1M)',
  gpt_chat: '阶梯缓存 30m/12h (1M)',
  glm_5_3: 'GLM 5.3 阶梯 (1M)',
  claude: '阶梯缓存 5m/1h (1M)',
  gemini: '多模态阶梯缓存 (1M)',
  kimi_chat: '上下文缓存 (1M)',
  gpt_billing: '图片分项 (1M)',
  multimodal: '多模态 Token (1M)',
  characters: '按字符计费 (/万字)',
  standard: '标准按量 (1M)',
};

function resolveBillingRuleLabel(
  billing?: RemoteModelBilling | null,
): string {
  if (!billing) return '未配置';
  const br = (billing.billing_rule || '').trim();
  const bt = (billing.billing_type || '').toLowerCase();
  const ext = parseJsonRecord(billing.extended_config);
  const isPerMin = (bt === 'duration' || bt === 'second' || bt === 'seconds')
    && (br === 'standard' || br === 'video_quality' || !br)
    && ext?.duration_unit === 'minute';
  const isPer1k = (bt === 'requests' || bt === 'fixed' || bt === 'per_call' || bt === 'times')
    && (br === 'standard' || br === 'fixed' || !br)
    && ext?.request_unit === 'per_1k';
  if (br === 'video_quality' && isPerMin) return '视频画质档位 (按分钟)';
  if (isPerMin) return '按分钟计费';
  if (isPer1k) return '按千次计费';
  if (br && RULE_LABELS[br]) return RULE_LABELS[br];
  if (bt === 'tokens' || bt === 'token') return '按量 (1M Tokens)';
  if (bt === 'requests' || bt === 'fixed' || bt === 'per_call' || bt === 'times') return '按次 / 按张';
  if (bt === 'duration' || bt === 'second' || bt === 'seconds') return '按秒';
  return br || billing.billing_type || '未配置';
}

export function parseRemoteModelBilling(
  billing: RemoteModelBilling | null | undefined,
  discounts: RemoteModelDiscounts | null | undefined,
  category?: string,
): ParsedBillingSummary {
  const ruleLabel = resolveBillingRuleLabel(billing);
  if (!billing) {
    return {
      ruleLabel,
      entries: [],
      hasExtraJson: false,
      parsedExtended: null,
      parsedTiers: [],
    };
  }

  const br = (billing.billing_rule || '').trim();
  const bt = (billing.billing_type || '').toLowerCase();
  const isTokens = bt === 'tokens' || bt === 'token';
  const isRequests = bt === 'requests' || bt === 'fixed' || bt === 'per_call' || bt === 'times';
  const isDuration = bt === 'duration' || bt === 'second' || bt === 'seconds';
  const isCharacters = br === 'characters';
  const isImageCat = (category || '').toLowerCase().includes('image') || (category || '').includes('图');
  const ext = parseJsonRecord(billing.extended_config);
  const isDurationPerMinute =
    isDuration &&
    (br === 'volc_audio_gen' ||
      ((br === 'standard' || br === 'video_quality' || !br) && ext?.duration_unit === 'minute'));
  const isRequestPer1k = isRequests && (br === 'volc_image_enhance' || ((br === 'standard' || br === 'fixed' || !br) && ext?.request_unit === 'per_1k'));
  const durUnit = isDurationPerMinute ? '/分钟' : '/秒';
  const defaultUnit = isDuration
    ? durUnit
    : isCharacters
      ? '/万字'
      : isRequests
        ? isRequestPer1k
          ? '/千次'
          : isImageCat
            ? '/张'
            : '/次'
        : '/1M';
  const baseEff = asFiniteNum(discounts?.effective_discount) ?? 1;
  const isChatCat = (category || '').toLowerCase().includes('chat') || (category || '').includes('聊天');
  const cacheReadEff = isChatCat
    ? (asFiniteNum(discounts?.cache_read_effective_discount) ?? baseEff)
    : baseEff;

  const tiers = parseJsonArray(billing.pricing_tiers);
  const hasExtraJson = Boolean(ext || tiers.length > 0);
  const entries: ParsedPriceEntry[] = [];

  const pushEntry = (
    label: string,
    raw: unknown,
    unit: string,
    eff = baseEff,
    resolutionTag?: string,
  ) => {
    const num = asFiniteNum(raw);
    if (num !== null && num >= 0) {
      entries.push({ label, rawPrice: num, unit, effectiveDiscount: eff, resolutionTag });
    }
  };

  // 1. Seedance 2.0：extended_config.resolution_rates（按分辨率 × 含/无视频输入，每百万 Token）
  if (br === 'seedance2.0' && ext?.resolution_rates && typeof ext.resolution_rates === 'object') {
    const rates = ext.resolution_rates as Record<string, Record<string, unknown>>;
    for (const resKey of sortResolutionKeys(Object.keys(rates))) {
      const item = rates[resKey];
      if (!item || typeof item !== 'object') continue;
      const resEff = resolveSeedanceResolutionDiscount(resKey, discounts);
      const upper = resKey.toUpperCase();
      if (item.without_video !== undefined) {
        pushEntry(`${upper} 无视频`, item.without_video, '/1M', resEff, upper);
      }
      if (item.with_video !== undefined) {
        pushEntry(`${upper} 含视频`, item.with_video, '/1M', resEff, upper);
      }
    }
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }

  // 2. 可灵 4.0 视频 / 通用分辨率+参考视频：extended_config.resolution_rates（no_input / with_input，按秒）
  if ((br === 'kling4_video' || br === 'video_res_ref') && ext?.resolution_rates && typeof ext.resolution_rates === 'object') {
    const rates = ext.resolution_rates as Record<string, Record<string, unknown>>;
    for (const resKey of sortResolutionKeys(Object.keys(rates))) {
      const item = rates[resKey];
      if (!item || typeof item !== 'object') continue;
      const upper = resKey.toUpperCase();
      if (item.no_input !== undefined) pushEntry(`${upper} 无视频输入`, item.no_input, '/秒');
      if (item.with_input !== undefined) pushEntry(`${upper} 含视频输入`, item.with_input, '/秒');
      if (br === 'kling4_video' && asFiniteNum(item.hdr_rate) && Number(item.hdr_rate) > 0) {
        pushEntry(`${upper} HDR 附加`, item.hdr_rate, '/秒');
      }
    }
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }

  // 3. 阶梯定价（pricing_tiers）
  if (tiers.length > 0) {
    if (isTokens && (br === 'tiered' || br === 'doubao_chat' || br === 'gpt_chat' || br === 'claude' || br === 'gemini')) {
      tiers.forEach((rawTier, idx) => {
        if (!rawTier || typeof rawTier !== 'object') return;
        const tier = rawTier as Record<string, unknown>;
        const pCap = tier.max_prompt_tokens ? `≤${String(tier.max_prompt_tokens)}k` : '不限';
        const prefix = tiers.length > 1 ? `阶梯${idx + 1}(${pCap}) ` : '';
        pushEntry(`${prefix}输入`, tier.prompt_rate, '/1M');
        pushEntry(`${prefix}输出`, tier.completion_rate, '/1M');
        if (asFiniteNum(tier.cached_rate) && Number(tier.cached_rate) > 0) {
          pushEntry(`${prefix}缓存`, tier.cached_rate, '/1M', cacheReadEff);
        }
      });
      if (entries.length > 0) {
        return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
      }
    } else {
      const tierUnit = isDuration ? durUnit : isRequests ? '/张' : '/次';
      for (const rawTier of tiers) {
        if (!rawTier || typeof rawTier !== 'object') continue;
        const tier = rawTier as Record<string, unknown>;
        if (tier.enabled === false) continue;
        let label = '规格';
        if (tier.resolution && tier.fps_range) {
          label = `${String(tier.resolution)} ${String(tier.fps_range)}`;
        } else if (tier.resolution) {
          label = String(tier.resolution);
        } else if (tier.size) {
          label = String(tier.size);
        } else if (tier.max_pixels_wan !== undefined) {
          label = `≤${String(tier.max_pixels_wan)}万像素`;
        }
        if (tier.quality_pricing) {
          pushEntry(`${label} 低`, tier.rate_low, tierUnit);
          pushEntry(`${label} 中`, tier.rate_medium, tierUnit);
          pushEntry(`${label} 高`, tier.rate_high, tierUnit);
        } else if (br === 'image_resolution_io' || br === 'video_seconds_io') {
          pushEntry(`${label} 输入`, tier.input_rate, tierUnit);
          pushEntry(`${label} 生成`, tier.rate, tierUnit);
        } else if (br === 'video_seconds_ref') {
          if (tier.rate_no_ref !== undefined || tier.rate_ref !== undefined) {
            pushEntry(`${label} 无参考`, tier.rate_no_ref ?? tier.rate, tierUnit);
            pushEntry(`${label} 有参考`, tier.rate_ref ?? tier.rate, tierUnit);
          } else {
            pushEntry(`${label} 输入`, tier.input_rate, tierUnit);
            pushEntry(`${label} 生成`, tier.rate, tierUnit);
          }
        } else {
          pushEntry(label, tier.rate, tierUnit);
          if (br === 'volc_seedream_pro' && (asFiniteNum(tier.layer_rate) ?? 0) > 0) {
            pushEntry(`${label} 图层`, tier.layer_rate, tierUnit);
          }
        }
      }
      if (entries.length > 0) {
        return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
      }
    }
  }

  // 4. 自定义价格表（price_table / resolution_rates）
  const pt = (ext?.price_table || ext?.resolution_rates) as Record<string, unknown> | undefined;
  if (pt && typeof pt === 'object' && !Array.isArray(pt)) {
    const disabledSet = new Set(
      Array.isArray(ext?.price_table_disabled)
        ? (ext.price_table_disabled as unknown[]).map((k) => String(k))
        : [],
    );
    const audioTaskLabels: Record<string, string> = br === 'volc_audio_gen'
      ? { text: '文生音频', ref_no_video: '多模态参考(无视频)', ref_video: '多模态参考(含视频)', dubbing: '视频翻配', separate: '音频分轨' }
      : br === 'volc_image_enhance'
        ? { standard: '标准版', professional: '专业版', max: '大模型增强版' }
        : {};
    const traverse = (obj: Record<string, unknown>, prefix = '') => {
      for (const [key, val] of Object.entries(obj)) {
        if (disabledSet.has(key)) continue;
        const displayKey = audioTaskLabels[key] || key;
        const label = prefix ? `${prefix} · ${displayKey}` : displayKey;
        if (typeof val === 'number') {
          pushEntry(label, val, defaultUnit);
        } else if (val && typeof val === 'object' && !Array.isArray(val)) {
          const rec = val as Record<string, unknown>;
          if (rec.with_video !== undefined || rec.without_video !== undefined) {
            if (rec.without_video !== undefined) pushEntry(`${label} 无视频`, rec.without_video, '/1M');
            if (rec.with_video !== undefined) pushEntry(`${label} 含视频`, rec.with_video, '/1M');
          } else {
            traverse(rec, label);
          }
        }
      }
    };
    traverse(pt);
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }

  // 5. 专项 Token / 视频规则（seedance1.5pro / seedance1.0 / volcengine / gpt_billing / multimodal / fal_ref_video）
  if (br === 'gpt_billing' && ext?.gpt_config && typeof ext.gpt_config === 'object') {
    const gc = ext.gpt_config as Record<string, { enabled?: boolean; rate?: number }>;
    const defs: [string, string][] = [
      ['input_text', '文本入'],
      ['cached_input_text', '文本缓存'],
      ['input_image', '图片入'],
      ['cached_input_image', '图片缓存'],
      ['output_image', '图片出'],
    ];
    for (const [k, lbl] of defs) {
      if (gc[k]?.enabled) pushEntry(lbl, gc[k]?.rate, '/1M');
    }
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }
  if (br === 'multimodal' && ext) {
    if ((billing.prompt_rate ?? 0) > 0) pushEntry('文本入', billing.prompt_rate, '/1M');
    if ((asFiniteNum(ext.image_prompt_rate) ?? 0) > 0) pushEntry('图片入', ext.image_prompt_rate, '/1M');
    if ((billing.completion_rate ?? 0) > 0) pushEntry('文本出', billing.completion_rate, '/1M');
    if ((asFiniteNum(ext.image_completion_rate) ?? 0) > 0) pushEntry('图片出', ext.image_completion_rate, '/1M');
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }
  if (br === 'seedance1.5pro' && ext) {
    pushEntry('有声视频', ext.audio_rate, '/1M');
    pushEntry('无声视频', ext.base_rate, '/1M');
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }
  if (br === 'seedance1.0' && ext) {
    pushEntry('在线推理', ext.online_rate, '/1M');
    pushEntry('离线推理', ext.offline_rate, '/1M');
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }
  if (br === 'volcengine' && ext) {
    if (ext.volc_video_enabled) pushEntry('含视频', ext.volc_video_rate, '/1M');
    if (ext.volc_audio_enabled) pushEntry('含音频', ext.volc_audio_rate, '/1M');
    if (ext.volc_base_enabled) pushEntry('纯文本', ext.volc_base_rate, '/1M');
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }
  if (br === 'fal_ref_video') {
    pushEntry('成片生成', billing.duration_rate, '/秒');
    if (ext?.ref_token_rate_per_1k !== undefined) {
      pushEntry('参考素材', ext.ref_token_rate_per_1k, '/千Token');
    }
    if (entries.length > 0) {
      return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
    }
  }

  // 6. 标准兜底（按字符 / 按次 / 按千次 / 按秒 / 按分钟 / 按量 Token）
  if (isCharacters) {
    pushEntry('字符单价', billing.fixed_rate ?? 0, '/万字');
  } else if (isRequests) {
    pushEntry(
      isRequestPer1k ? '每千次' : (isImageCat ? '单张' : '单次'),
      billing.fixed_rate ?? 0,
      isRequestPer1k ? '/千次' : (isImageCat ? '/张' : '/次'),
    );
  } else if (isDuration) {
    pushEntry('基础单价', billing.duration_rate ?? 0, durUnit);
  } else {
    pushEntry('输入', billing.prompt_rate ?? 0, '/1M');
    pushEntry('输出', billing.completion_rate ?? 0, '/1M');
    if ((billing.cached_rate ?? 0) > 0) pushEntry('缓存读', billing.cached_rate, '/1M', cacheReadEff);
    if ((billing.claude_cache_creation_rate ?? 0) > 0) {
      pushEntry('写缓存', billing.claude_cache_creation_rate, '/1M');
    }
    if ((billing.claude_cache_read_rate ?? 0) > 0) {
      pushEntry('读缓存', billing.claude_cache_read_rate, '/1M', cacheReadEff);
    }
  }

  return { ruleLabel, entries, hasExtraJson, parsedExtended: ext, parsedTiers: tiers };
}
