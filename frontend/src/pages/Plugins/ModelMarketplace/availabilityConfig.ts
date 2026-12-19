/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export type AvailabilityOverrideMode = 'auto' | 'force_available' | 'force_unavailable';
export type AvailabilityStatus = 'normal' | 'busy' | 'degraded' | 'error' | 'unavailable';
export type AvailabilityBucketStatus = AvailabilityStatus | 'idle';
export type AvailabilityReason = 'none' | 'rate_limit' | 'timeout' | 'upstream_error' | 'manual';
export type SignalLevel = 'none' | 'occasional' | 'frequent';

export interface MarketplaceAvailabilityConfig {
  enabled: boolean;
  show_in_list: boolean;
  show_in_detail: boolean;
  show_status_filter: boolean;
  show_avg_latency: boolean;
  show_history_bar: boolean;
  window_minutes: 15 | 30 | 60;
  history_hours: 6 | 12 | 24;
  min_samples: number;
  healthy_min_rate: number;
  error_max_rate: number;
  rate_limit_busy_pct: number;
  manual_overrides: Record<string, 'force_available' | 'force_unavailable'>;
}

export interface PublicAvailabilitySummary {
  status: AvailabilityStatus;
  reason: AvailabilityReason;
  avg_latency_ms?: number | null;
  bars?: string;
}

export interface PublicAvailabilityHourBucket {
  hour_start: string;
  status: AvailabilityBucketStatus;
  reason: AvailabilityReason;
  avg_latency_ms?: number | null;
}

export interface PublicAvailabilityDetailVariant {
  mid: string;
  model_id: string;
  name: string;
  status: AvailabilityStatus;
  reason: AvailabilityReason;
  avg_latency_ms?: number | null;
  signals: {
    rate_limit: SignalLevel;
    timeout: SignalLevel;
    upstream_error: SignalLevel;
  };
  buckets: PublicAvailabilityHourBucket[];
}

const AVAILABILITY_RANK: Record<AvailabilityStatus, number> = {
  normal: 0,
  busy: 1,
  degraded: 2,
  error: 3,
  unavailable: 4,
};

export function normalizeAvailabilityConfig(
  raw?: Partial<MarketplaceAvailabilityConfig> | null,
): MarketplaceAvailabilityConfig {
  const wmRaw = Number(raw?.window_minutes);
  const window_minutes: 15 | 30 | 60 =
    Number.isFinite(wmRaw) && wmRaw > 0
      ? wmRaw <= 15
        ? 15
        : wmRaw <= 30
          ? 30
          : 60
      : 30;
  const hhRaw = Number(raw?.history_hours);
  const history_hours: 6 | 12 | 24 =
    Number.isFinite(hhRaw) && hhRaw > 0
      ? hhRaw <= 6
        ? 6
        : hhRaw <= 12
          ? 12
          : 24
      : 24;

  const healthyRaw = Number(raw?.healthy_min_rate);
  const healthy_min_rate = Number.isFinite(healthyRaw)
    ? Math.max(50, Math.min(99, Math.round(healthyRaw)))
    : 95;
  const errRaw = Number(raw?.error_max_rate);
  const error_max_rate = Number.isFinite(errRaw)
    ? Math.max(10, Math.min(healthy_min_rate - 1, Math.round(errRaw)))
    : Math.min(70, healthy_min_rate - 1);
  const minSamplesRaw = Number(raw?.min_samples);
  const min_samples = Number.isFinite(minSamplesRaw)
    ? Math.max(1, Math.min(100, Math.round(minSamplesRaw)))
    : 5;
  const rlRaw = Number(raw?.rate_limit_busy_pct);
  const rate_limit_busy_pct = Number.isFinite(rlRaw)
    ? Math.max(5, Math.min(80, Math.round(rlRaw)))
    : 15;

  const manual_overrides: Record<string, 'force_available' | 'force_unavailable'> = {};
  if (raw?.manual_overrides && typeof raw.manual_overrides === 'object') {
    for (const [k, v] of Object.entries(raw.manual_overrides)) {
      const mid = String(k).trim();
      if (!mid) continue;
      if (v === 'force_available' || v === 'force_unavailable') {
        manual_overrides[mid] = v;
      }
    }
  }

  return {
    enabled: Boolean(raw?.enabled),
    show_in_list: raw?.show_in_list !== false,
    show_in_detail: raw?.show_in_detail !== false,
    show_status_filter: raw?.show_status_filter !== false,
    show_avg_latency: raw?.show_avg_latency !== false,
    show_history_bar: raw?.show_history_bar !== false,
    window_minutes,
    history_hours,
    min_samples,
    healthy_min_rate,
    error_max_rate,
    rate_limit_busy_pct,
    manual_overrides,
  };
}

/**
 * 多变体列表卡片聚合：按「最优变体状态」展示（normal > busy > degraded > error > unavailable）。
 * 若卡片有绑定可用渠道但尚无摘要条目，默认返回 normal。
 */
export function pickBestVariantAvailability(
  variants: Array<{ mid?: string; ha_subchannels?: unknown[]; billing_invalid?: boolean }>,
  availMap: Record<string, PublicAvailabilitySummary>,
): PublicAvailabilitySummary {
  let best: PublicAvailabilitySummary | null = null;
  for (const v of variants) {
    const hasChannel = Array.isArray(v?.ha_subchannels) && v.ha_subchannels.length > 0;
    const mid = v?.mid ? String(v.mid).trim() : '';
    const candidate: PublicAvailabilitySummary =
      !hasChannel || v?.billing_invalid
        ? { status: 'unavailable', reason: 'none' }
        : (mid && availMap[mid]) || { status: 'normal', reason: 'none' };

    if (!best) {
      best = candidate;
      continue;
    }
    const bestRank = AVAILABILITY_RANK[best.status] ?? 99;
    const candRank = AVAILABILITY_RANK[candidate.status] ?? 99;
    if (candRank < bestRank) {
      best = candidate;
    } else if (
      candRank === bestRank &&
      best.avg_latency_ms == null &&
      candidate.avg_latency_ms != null
    ) {
      best = candidate;
    }
  }
  return best || { status: 'normal', reason: 'none' };
}

export function formatAvailabilityLatency(ms?: number | null): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) return '';
  if (ms < 1000) return `${Math.round(ms)}ms`;
  const secs = ms / 1000;
  if (secs < 10) return `${secs.toFixed(1)}s`;
  return `${Math.round(secs)}s`;
}

const BAR_CHAR_MAP: Record<string, AvailabilityBucketStatus> = {
  n: 'normal',
  b: 'busy',
  d: 'degraded',
  e: 'error',
  i: 'normal',
};

const BUCKET_BEST_RANK: Record<AvailabilityBucketStatus, number> = {
  normal: 0,
  busy: 1,
  degraded: 2,
  error: 3,
  idle: 4,
  unavailable: 5,
};

export function decodeAvailabilityBars(bars?: string): AvailabilityBucketStatus[] {
  if (!bars) return [];
  const out: AvailabilityBucketStatus[] = [];
  for (let i = 0; i < bars.length; i += 1) {
    out.push(BAR_CHAR_MAP[bars[i]] || 'normal');
  }
  return out;
}

/**
 * 多变体列表卡片的逐小时图形条合成：按「最优变体优先」逐小时取最优状态（normal > busy > degraded > error）。
 * 无数据默认绿色可用；若卡片所有变体均不可用（无渠道/计费失效/人工强置不可用），返回空数组不画健康条。
 */
export function mergeBestVariantBars(
  variants: Array<{ mid?: string; ha_subchannels?: unknown[]; billing_invalid?: boolean }>,
  availMap: Record<string, PublicAvailabilitySummary>,
  expectedLen: number,
): AvailabilityBucketStatus[] {
  if (expectedLen <= 0) return [];
  const decodedList: AvailabilityBucketStatus[][] = [];
  let anyUsable = false;

  for (const v of variants) {
    const hasChannel = Array.isArray(v?.ha_subchannels) && v.ha_subchannels.length > 0;
    if (!hasChannel || v?.billing_invalid) continue;
    const mid = v?.mid ? String(v.mid).trim() : '';
    const summary = mid ? availMap[mid] : undefined;
    if (summary?.status === 'unavailable') continue;
    anyUsable = true;
    const decoded = decodeAvailabilityBars(summary?.bars);
    if (decoded.length > 0) {
      decodedList.push(decoded);
    }
  }

  if (!anyUsable) return [];
  if (decodedList.length === 0) {
    return Array.from({ length: expectedLen }, () => 'normal' as AvailabilityBucketStatus);
  }

  const out: AvailabilityBucketStatus[] = new Array(expectedLen);
  for (let idx = 0; idx < expectedLen; idx += 1) {
    let best: AvailabilityBucketStatus = 'error';
    let bestRank = 99;
    for (const arr of decodedList) {
      const st = arr[idx] ?? 'normal';
      const rank = BUCKET_BEST_RANK[st] ?? 9;
      if (rank < bestRank) {
        best = st;
        bestRank = rank;
      }
    }
    out[idx] = bestRank === 99 ? 'normal' : best;
  }
  return out;
}
