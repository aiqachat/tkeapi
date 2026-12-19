/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export interface PriceHistoryConfig {
  enabled: boolean;
  interval_hours: number;
  live_quotes_enabled: boolean;
  live_quotes_days: number;
  live_quotes_limit: number;
  live_quotes_change_scope: 'all' | 'down_only';
  live_quotes_dedup_model: boolean;
  live_quotes_default_view: 'list' | 'card';
}

export function normalizePriceHistoryConfig(
  raw?: Partial<PriceHistoryConfig> | null,
): PriceHistoryConfig {
  const daysRaw = Number(raw?.live_quotes_days);
  const limitRaw = Number(raw?.live_quotes_limit);
  return {
    enabled: raw?.enabled !== false,
    interval_hours: Math.max(1, Math.min(720, Math.round(Number(raw?.interval_hours) || 12))),
    live_quotes_enabled: Boolean(raw?.live_quotes_enabled),
    live_quotes_days: Number.isFinite(daysRaw)
      ? Math.max(0, Math.min(365, Math.round(daysRaw)))
      : 30,
    live_quotes_limit:
      Number.isFinite(limitRaw) && limitRaw > 0
        ? Math.max(10, Math.min(200, Math.round(limitRaw)))
        : 50,
    live_quotes_change_scope: raw?.live_quotes_change_scope === 'down_only' ? 'down_only' : 'all',
    live_quotes_dedup_model: Boolean(raw?.live_quotes_dedup_model),
    live_quotes_default_view: raw?.live_quotes_default_view === 'card' ? 'card' : 'list',
  };
}
