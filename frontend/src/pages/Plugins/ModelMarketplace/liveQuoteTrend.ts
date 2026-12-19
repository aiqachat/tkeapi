import request from '../../../utils/request';

interface DiscountSnapshot {
  discount?: number;
  global_discount_enabled?: number;
  global_discount?: number;
}

interface LiveQuoteEvent {
  model_id: number;
  previous_discount?: number;
  current_discount?: number;
  previous_snapshot?: DiscountSnapshot;
  current_snapshot?: DiscountSnapshot;
}

export interface MarketplaceLiveQuotes {
  enabled: boolean;
  items: LiveQuoteEvent[];
  sparklines: Record<string, number[]>;
  last_check_at: string | null;
}

export async function fetchMarketplaceLiveQuotes(signal?: AbortSignal, previewLevelId?: number | null, limit?: number): Promise<MarketplaceLiveQuotes> {
  // 缺省 limit 时服务端采用同一实时报价配置上限。
  const config = { params: { scope: 'live_quotes', preview_level_id: previewLevelId ?? undefined, limit }, signal, skipErrorHandler: true };
  const data = await request.get<unknown, MarketplaceLiveQuotes>('/marketplace/public/price-history', config);
  return {
    enabled: data.enabled,
    items: Array.isArray(data.items) ? data.items : [],
    sparklines: data.sparklines ?? {},
    last_check_at: data.last_check_at ?? null,
  };
}

function extractRecordDiscount(item: LiveQuoteEvent, field: 'previous' | 'current'): number {
  const directVal = field === 'previous' ? item?.previous_discount : item?.current_discount;
  if (directVal !== undefined && directVal !== null && Number.isFinite(Number(directVal))) {
    return Math.max(0, Number(directVal));
  }
  const snap = field === 'previous' ? item?.previous_snapshot : item?.current_snapshot;
  if (!snap || typeof snap !== 'object') return 1;
  if (
    snap.discount !== undefined &&
    snap.discount !== null &&
    Number.isFinite(Number(snap.discount))
  ) {
    return Math.max(0, Number(snap.discount));
  }
  if (
    Number(snap.global_discount_enabled) === 1 &&
    snap.global_discount !== undefined &&
    snap.global_discount !== null
  ) {
    const g = Number(snap.global_discount);
    if (Number.isFinite(g) && g >= 0) return g;
  }
  return 1;
}

export function liveQuoteTrend(series: number[] | undefined, source: number | LiveQuoteEvent) {
  const recorded = Array.isArray(series) && series.length >= 2 ? series : undefined;
  const currDisc = typeof source === 'number' ? source : extractRecordDiscount(source, 'current');
  const prevDisc = typeof source === 'number' ? recorded?.at(-2) ?? currDisc : extractRecordDiscount(source, 'previous');
  const changeDirection: 'down' | 'up' | 'steady' =
    currDisc < prevDisc - 1e-6 ? 'down' : currDisc > prevDisc + 1e-6 ? 'up' : 'steady';
  return { sparkPoints: recorded ?? [prevDisc, currDisc], prevDisc, currDisc, changeDirection };
}
