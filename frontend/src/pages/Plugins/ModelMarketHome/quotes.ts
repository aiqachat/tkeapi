import type { TFunction } from 'i18next';
import { featureKindFromTypeName } from '../components/scheme/modelFeatures';
import type { SavedPortalConfig } from './portalConfig';
import { formatMarketplaceAmount, getEffectiveMarketplaceDiscount, getMarketplaceCardPrices } from '../ModelMarketplace/marketplaceCardPrices';
import { buildMarketplaceModelPath, marketplaceQuoteGroupResolver, type MarketplaceModel } from '../ModelMarketplace/marketplaceModelRoutes';
import { liveQuoteTrend, type MarketplaceLiveQuotes } from '../ModelMarketplace/liveQuoteTrend';

interface OverviewPayload {
  portal?: SavedPortalConfig;
  liveQuotes?: MarketplaceLiveQuotes;
  marketplace_status: 'available' | 'disabled' | 'login_required' | 'forbidden';
  models: MarketplaceModel[];
  grouped_models: MarketplaceModel[];
  as_of: number;
  window_start: number;
  day_start: number;
  history_enabled: boolean;
  current_discounts: Record<string, number>;
  baselines: Array<{ model_id: number; created_at: number; discount: number }>;
  history: Array<{
    id: number;
    model_id: number;
    created_at: number;
    previous_discount: number;
    current_discount: number;
  }>;
}

export interface MarketQuote {
  key: string;
  name: string;
  callId: string;
  category: 'video' | 'chat' | 'image' | null;
  provider: string;
  detailPath: string;
  currentPrice: string;
  discount: number | null;
  delta: number | null;
  baseline24h: number | null;
  trend?: ReturnType<typeof liveQuoteTrend>;
}

export interface MarketEvent {
  quote: MarketQuote;
  time: number;
  previous: number;
  current: number;
  id: number;
}

export function formatMarketDiscount(value: number | null, t: TFunction) {
  if (value == null) return '—';
  if (value === 0) return t('discount.free');
  return t('discount.rate', { fold: Number((value * 10).toFixed(4)), percent: Number((value * 100).toFixed(3)) });
}

/** Compare rates only within a single billing unit, keeping supplemental charges separate. */
function quotePrice(model: MarketplaceModel, currencySymbol: string, t: (key: string) => string) {
  const { status, items } = getMarketplaceCardPrices(model, t, true);
  const discount = getEffectiveMarketplaceDiscount(model) ?? 1;
  const minima = new Map<string, { amount: number; label?: string; unit: string; startsAt: boolean }>();
  for (const item of items) {
    if (item.rate == null || !item.unit) continue;
    const amount = Number(item.rate) * (item.discount ?? discount);
    if (!Number.isFinite(amount) || amount < 0) continue;
    const key = (item.supplement ? '+' : '') + item.unit;
    const prev = minima.get(key);
    if (!prev || amount < prev.amount) {
      minima.set(key, { amount, label: item.label, unit: item.unit, startsAt: Boolean(item.startsAt || prev) });
    } else {
      prev.startsAt = true;
    }
  }
  if (!minima.size) {
    const statusKey = { invalid: 'billing_invalid', free: 'free', details: 'price_details_col', priced: 'unconfigured' }[status];
    return items.find(line => !line.label && line.text)?.text ?? t(statusKey);
  }
  return Array.from(minima.values(), item => {
    const price = formatMarketplaceAmount(item.amount, currencySymbol, model.price_factor !== undefined, 6);
    const unit = item.unit === '/1M' ? '/1M tokens' : item.unit;
    return [item.label?.trim(), item.startsAt ? t('starts_at') : '', price + unit].filter(Boolean).join(' ');
  }).join(' · ');
}

export function projectMarketOverview(payload: OverviewPayload, currencySymbol: string, t: (key: string) => string) {
  const asOf = payload.as_of;
  const rows: MarketQuote[] = [];
  const events: MarketEvent[] = [];
  if (payload.marketplace_status !== 'available') return { rows, events, asOf };

  const resolveGroup = marketplaceQuoteGroupResolver(payload.grouped_models);
  const byId = new Map<string, MarketQuote>();
  const latest = new Map<string, MarketplaceLiveQuotes['items'][number]>();
  for (const event of payload.liveQuotes?.items ?? []) {
    const id = String(event.model_id);
    if (!latest.has(id)) latest.set(id, event);
  }
  for (const model of payload.models) {
    const key = String(model.id);
    const discount = payload.current_discounts[key] ?? null;
    const kind = featureKindFromTypeName(model.type_name) ?? (model.type_name_en || model.type_name || '').trim().toLowerCase();
    const quote: MarketQuote = {
      key,
      name: model.name || model.original_id || model.model_id,
      callId: model.model_id || model.original_id || '',
      category: kind === 'video' || kind === 'chat' || kind === 'image' ? kind : null,
      provider: model.provider_name || model.provider_name_en || '',
      detailPath: buildMarketplaceModelPath('/models', resolveGroup(model) ?? model) + '?tab=quotes',
      currentPrice: quotePrice(model, currencySymbol, t),
      discount,
      baseline24h: null,
      delta: null,
      trend: payload.liveQuotes?.enabled && discount != null && model.base_global_discount === undefined
        ? liveQuoteTrend(payload.liveQuotes.sparklines[key], latest.get(key) ?? discount)
        : undefined,
    };
    rows.push(quote);
    byId.set(key, quote);
  }
  if (!payload.history_enabled) return { rows, events, asOf };

  // A matching pair of observations proves the unchanged rate across the 24h cutoff.
  const cutoff = payload.day_start;
  const observations = new Map<string, { time: number; value: number }>();
  for (const baseline of payload.baselines) {
    if (baseline.created_at > asOf) continue;
    const key = String(baseline.model_id);
    const quote = byId.get(key);
    if (!quote) continue;
    observations.set(key, { time: baseline.created_at, value: baseline.discount });
    if (baseline.created_at === cutoff) quote.baseline24h = baseline.discount;
  }

  for (const item of payload.history) {
    const quote = byId.get(String(item.model_id));
    const time = item.created_at;
    if (!quote || time < payload.window_start || time > asOf) continue;
    const previous = observations.get(quote.key);
    if (previous && time >= previous.time) {
      if (previous.time < cutoff && time > cutoff && previous.value === item.previous_discount) {
        quote.baseline24h = previous.value;
      }
      observations.set(quote.key, { time, value: item.current_discount });
    }
    // An isolated jump proves its new rate at that instant only. Database order resolves ties.
    if (time === cutoff) quote.baseline24h = item.current_discount;
    events.push({ quote, id: item.id, time, previous: item.previous_discount, current: item.current_discount });
  }

  for (const quote of rows) {
    const current = quote.discount;
    if (current == null) continue;
    const last = observations.get(quote.key);
    if (last && last.time < cutoff && last.value === current) quote.baseline24h = current;
    if (quote.baseline24h != null && quote.baseline24h > 0) {
      quote.delta = Number((((current - quote.baseline24h) / quote.baseline24h) * 100).toFixed(8));
    }
  }
  events.reverse();
  return { rows, events, asOf };
}
