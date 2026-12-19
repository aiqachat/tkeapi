/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import request from '../../../utils/request';

const SEGMENTS: Record<string, string> = {
  cards: 'cards',
  h_site: 'hsite',
  i_site: 'isite',
  tke: 'tke',
  tke_coupon: 'tkecoupon',
};

export function couponCampaignPath(templateKey: string | undefined, campaignKey: number | string) {
  const segment = SEGMENTS[templateKey || ''] || 'cards';
  return `/offers/${segment}/${campaignKey}`;
}

const OFFER_RETURN_KEY = 'mkt_offer_return_path';

export function safeOfferReturnPath(raw: string | null | undefined) {
  if (!raw || !raw.startsWith('/') || raw.startsWith('//') || raw.includes('\\') || raw.includes('://')) return '';
  if (raw.startsWith('/offers') || raw.startsWith('/login') || raw.startsWith('/register') || raw.startsWith('/orders')) return '';
  return raw;
}

export function offerReturnState(fromPath: string) {
  const from = safeOfferReturnPath(fromPath);
  if (!from) return undefined;
  try {
    sessionStorage.setItem(OFFER_RETURN_KEY, from);
  } catch {
    /* 隐私模式写不进会话存储时，仍靠路由 state 返回 */
  }
  return { from };
}

export function offerReturnFromState(state: unknown) {
  if (!state || typeof state !== 'object') return '';
  return safeOfferReturnPath((state as { from?: string }).from);
}

export function rememberedOfferReturn() {
  try {
    return safeOfferReturnPath(sessionStorage.getItem(OFFER_RETURN_KEY));
  } catch {
    return '';
  }
}

export function clearOfferReturn() {
  try {
    sessionStorage.removeItem(OFFER_RETURN_KEY);
  } catch {
    /* 清不掉也不影响这次返回 */
  }
}

const ROUTE_MAP_KEY = 'mkt_campaign_route_map';
const PLACEMENTS_MAP_KEY = 'mkt_campaign_placements_map';
const RESOLVED_PLACEMENT_MAP_KEY = 'mkt_placement_resolved_map_v1';
const NAV_PLACEMENT_KEYS = ['console_nav_coupon', 'model_marketplace_nav', 'docs_api_nav'] as const;

type PlacementCouponCampaign = {
  id: number;
  route_key?: string;
  template_key?: string;
};

const memoryPlacementCache = new Map<string, PlacementCouponCampaign | null>();
const inFlightPlacementPromises = new Map<string, Promise<PlacementCouponCampaign | null>>();
const unsupportedPlacementKeys = new Set<string>();

function currentAuthScope(): string {
  try {
    const token = sessionStorage.getItem('token') || localStorage.getItem('token') || '';
    return token ? token.slice(-16) : 'guest';
  } catch {
    return 'guest';
  }
}

function scopedPlacementCacheKey(placementKey: string): string {
  return `${currentAuthScope()}:${placementKey}`;
}

function writeResolvedPlacement(placementKey: string, value: PlacementCouponCampaign | null) {
  const cacheKey = scopedPlacementCacheKey(placementKey);
  memoryPlacementCache.set(cacheKey, value);
  try {
    const raw = localStorage.getItem(RESOLVED_PLACEMENT_MAP_KEY);
    const map: Record<string, PlacementCouponCampaign | null> = raw ? JSON.parse(raw) : {};
    map[cacheKey] = value;
    localStorage.setItem(RESOLVED_PLACEMENT_MAP_KEY, JSON.stringify(map));
  } catch {
    /* ignore */
  }
}

export function invalidatePlacementCouponCampaignCache() {
  memoryPlacementCache.clear();
  inFlightPlacementPromises.clear();
  try {
    localStorage.removeItem(RESOLVED_PLACEMENT_MAP_KEY);
  } catch {
    /* ignore */
  }
}

export function peekPlacementCouponCampaign(
  placementKey: string,
): PlacementCouponCampaign | null | undefined {
  const cacheKey = scopedPlacementCacheKey(placementKey);
  if (memoryPlacementCache.has(cacheKey)) {
    const cached = memoryPlacementCache.get(cacheKey) ?? null;
    if (!cached) return null;
    return {
      ...cached,
      route_key: cached.route_key || getRememberedCampaignRouteKey(cached.id) || undefined,
    };
  }
  try {
    const raw = localStorage.getItem(RESOLVED_PLACEMENT_MAP_KEY);
    if (raw) {
      const map = JSON.parse(raw) as Record<string, PlacementCouponCampaign | null>;
      if (Object.prototype.hasOwnProperty.call(map, cacheKey)) {
        const val = map[cacheKey] ?? null;
        memoryPlacementCache.set(cacheKey, val);
        if (!val) return null;
        return {
          ...val,
          route_key: val.route_key || getRememberedCampaignRouteKey(val.id) || undefined,
        };
      }
    }
  } catch {
    /* ignore */
  }
  return undefined;
}

export function rememberCampaignRouteKey(id: number | string, routeKey: string) {
  const cleanId = String(id || '').trim();
  const cleanKey = (routeKey || '').trim().toLowerCase();
  if (!cleanId || !cleanKey) return;
  try {
    localStorage.setItem(`mkt_campaign_route_${cleanId}`, cleanKey);
    const raw = localStorage.getItem(ROUTE_MAP_KEY);
    const map: Record<string, string> = raw ? JSON.parse(raw) : {};
    map[cleanKey] = cleanId;
    localStorage.setItem(ROUTE_MAP_KEY, JSON.stringify(map));
  } catch {
    /* ignore */
  }
  invalidatePlacementCouponCampaignCache();
}

export function getRememberedCampaignRouteKey(id: number | string): string {
  try {
    return (localStorage.getItem(`mkt_campaign_route_${id}`) || '').trim().toLowerCase();
  } catch {
    return '';
  }
}

export function resolveRememberedCampaignId(key: string | undefined): string {
  const cleanKey = (key || '').trim().toLowerCase();
  if (!cleanKey || /^\d+$/.test(cleanKey)) return '';
  try {
    const raw = localStorage.getItem(ROUTE_MAP_KEY);
    if (!raw) return '';
    const map = JSON.parse(raw) as Record<string, string>;
    return map[cleanKey] || '';
  } catch {
    return '';
  }
}

export function rememberCampaignPlacements(id: number | string, placements: string[]) {
  const cleanId = String(id || '').trim();
  if (!cleanId) return;
  const cleanList = Array.from(new Set((placements || []).map((k) => k.trim()).filter(Boolean)));
  try {
    localStorage.setItem(`mkt_campaign_placements_${cleanId}`, JSON.stringify(cleanList));
    const raw = localStorage.getItem(PLACEMENTS_MAP_KEY);
    const map: Record<string, string[]> = raw ? JSON.parse(raw) : {};
    if (cleanList.length > 0) {
      map[cleanId] = cleanList;
    } else {
      delete map[cleanId];
    }
    localStorage.setItem(PLACEMENTS_MAP_KEY, JSON.stringify(map));
  } catch {
    /* ignore */
  }
  invalidatePlacementCouponCampaignCache();
}

export function getRememberedCampaignPlacements(id: number | string): string[] | null {
  const cleanId = String(id || '').trim();
  if (!cleanId) return null;
  try {
    const raw = localStorage.getItem(`mkt_campaign_placements_${cleanId}`);
    if (raw === null) return null;
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === 'string' && !!item) : null;
  } catch {
    return null;
  }
}

function resolveRememberedPlacementCampaignId(placementKey: string): string {
  try {
    const raw = localStorage.getItem(PLACEMENTS_MAP_KEY);
    if (!raw) return '';
    const map = JSON.parse(raw) as Record<string, string[]>;
    const matchedIds = Object.entries(map)
      .filter(([, list]) => Array.isArray(list) && list.includes(placementKey))
      .map(([cid]) => Number(cid))
      .filter((n) => Number.isFinite(n) && n > 0)
      .sort((a, b) => a - b);
    return matchedIds.length > 0 ? String(matchedIds[0]) : '';
  } catch {
    return '';
  }
}

async function loadPlacementCouponCampaignFromServer(
  placementKey: string,
): Promise<PlacementCouponCampaign | null> {
  const fallbackCid = resolveRememberedPlacementCampaignId(placementKey);
  const fetchFallback = async (): Promise<PlacementCouponCampaign | null> => {
    if (!fallbackCid) return null;
    try {
      const res: any = await request.get(`/plugins/marketing_membership/storefront/${fallbackCid}`, {
        skipErrorHandler: true,
      } as any);
      if (res?.id && res?.is_enabled !== 0 && Array.isArray(res?.plans) && res.plans.length > 0) {
        return {
          id: res.id,
          route_key: res.route_key || getRememberedCampaignRouteKey(res.id) || undefined,
          template_key: res.template_key,
        };
      }
    } catch {
      /* ignore */
    }
    return null;
  };

  if (unsupportedPlacementKeys.has(placementKey)) {
    return fetchFallback();
  }

  try {
    const res: any = await request.get(`/plugins/marketing_membership/placements/${placementKey}`, {
      skipErrorHandler: true,
    } as any);
    const listed = Array.isArray(res?.campaigns) ? res.campaigns : [];
    const first = listed.find((row: any) => {
      if (!row?.id || !(row?.plans || []).length) return false;
      const remembered = getRememberedCampaignPlacements(row.id);
      return !remembered || remembered.includes(placementKey);
    });
    if (first?.id) {
      return {
        id: first.id,
        route_key: first.route_key || getRememberedCampaignRouteKey(first.id) || undefined,
        template_key: first.template_key,
      };
    }
  } catch {
    unsupportedPlacementKeys.add(placementKey);
  }

  return fetchFallback();
}

export async function fetchPlacementCouponCampaign(
  placementKey: string,
): Promise<PlacementCouponCampaign | null> {
  const cacheKey = scopedPlacementCacheKey(placementKey);
  const existing = inFlightPlacementPromises.get(cacheKey);
  if (existing) return existing;

  const task = loadPlacementCouponCampaignFromServer(placementKey)
    .then((result) => {
      writeResolvedPlacement(placementKey, result);
      return result;
    })
    .finally(() => {
      inFlightPlacementPromises.delete(cacheKey);
    });

  inFlightPlacementPromises.set(cacheKey, task);
  return task;
}

export function prefetchNavCouponCampaigns(): void {
  for (const key of NAV_PLACEMENT_KEYS) {
    if (peekPlacementCouponCampaign(key) === undefined) {
      void fetchPlacementCouponCampaign(key);
    }
  }
}

