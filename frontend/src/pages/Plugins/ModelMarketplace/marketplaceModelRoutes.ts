/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export interface MarketplaceModel {
  id: number | string;
  mid: string;
  name: string;
  model_id: string;
  original_id?: string;
  provider_id: number | string;
  provider_name: string;
  provider_name_en?: string;
  provider_logo?: string;
  type_id: number | string;
  type_name: string;
  type_name_en?: string;
  type_logo?: string;
  logo?: string;
  sort_order: number;
  description: string;
  description_en?: string;
  model_description?: string;
  global_discount?: number;
  cache_read_global_discount?: number;
  global_discount_enabled?: number | boolean;
  base_global_discount?: number;
  user_model_discount?: number;
  user_model_cache_read_discount?: number;
  user_model_resolution_discounts?: Record<string, number>;
  user_model_discount_end_at?: string;
  site_floor_discount?: number;
  site_floor_cache_read_discount?: number;
  site_floor_resolution_discounts?: Record<string, number>;
  discount_schedule?: string;
  price_factor?: number;
  resolution_discounts?: Record<string, number>;
  limited_discount_active?: boolean;
  limited_discount_end_at?: string;
  billing: any;
  /** 未挂计费模板或模板已停用/删除：调用会被拒绝，展示计费失效 */
  billing_invalid?: boolean;
  created_at: string;
  has_ha?: boolean;
  variant_count?: number;
  variants?: MarketplaceModel[];
  feature_attributes?: string | string[];
}

export function getMarketplacePrimaryMid(model: MarketplaceModel): string {
  const mid = model.mid || model.variants?.find((v) => v.mid)?.mid || '';
  if (mid && String(mid).trim()) {
    return String(mid).trim();
  }
  if (model.id !== undefined && model.id !== null && String(model.id).trim() !== '' && !String(model.id).includes('/')) {
    return String(model.id).trim();
  }
  return '';
}

export function getMarketplacePrimaryCallModelId(model: MarketplaceModel): string {
  const variantModelId =
    model.variants && model.variants.length > 0 ? model.variants[0]?.model_id : '';
  const raw = variantModelId || model.model_id || model.original_id || model.name || '';
  return String(raw).trim();
}

/** 生成规范双键详情路径 `/models/{mid}/{model_id}`（与后端 `canonical_model_detail_path` 严格逐段一致） */
export function buildMarketplaceModelPath(basePath: string, model: MarketplaceModel): string {
  const mid = getMarketplacePrimaryMid(model);
  const callId = getMarketplacePrimaryCallModelId(model);
  const encMid = mid ? encodeURIComponent(mid) : '';
  const encCallSegs = callId
    .split('/')
    .map((s) => s.trim())
    .filter(Boolean)
    .map(encodeURIComponent)
    .join('/');
  if (!encMid) {
    return encCallSegs ? `${basePath}/${encCallSegs}` : basePath;
  }
  return encCallSegs ? `${basePath}/${encMid}/${encCallSegs}` : `${basePath}/${encMid}`;
}

/** Live quotes links always open the owning group's primary variant. */
export function marketplaceQuoteGroupResolver(groupedModels: MarketplaceModel[]) {
  const groupByVariantId = new Map<number, MarketplaceModel>();
  const groupByMid = new Map<string, MarketplaceModel>();
  const groupByOrigAndType = new Map<string, MarketplaceModel>();
  const groupByOrigOrKey = new Map<string, MarketplaceModel>();
  const setFirst = (map: Map<string, MarketplaceModel>, key: string, val: MarketplaceModel) => {
    if (key && !map.has(key)) map.set(key, val);
  };
  function indexVariant(v: MarketplaceModel, g: MarketplaceModel) {
    const id = Number(v.id);
    if (Number.isFinite(id) && id > 0) groupByVariantId.set(id, g);
    if (v.mid) groupByMid.set(String(v.mid).toLowerCase(), g);
  }
  for (const g of groupedModels) {
    indexVariant(g, g);
    const typeTokens = [
      g.type_id !== undefined && g.type_id !== null ? String(g.type_id).toLowerCase() : '',
      g.type_name ? String(g.type_name).toLowerCase() : '',
    ].filter(Boolean);
    if (g.original_id) {
      const origKey = String(g.original_id).toLowerCase();
      setFirst(groupByOrigOrKey, origKey, g);
      for (const tt of typeTokens) setFirst(groupByOrigAndType, `${origKey}::${tt}`, g);
    }
    if (g.model_id) {
      const modelKey = String(g.model_id).toLowerCase();
      setFirst(groupByOrigOrKey, modelKey, g);
      for (const tt of typeTokens) setFirst(groupByOrigAndType, `${modelKey}::${tt}`, g);
    }
    if (Array.isArray(g.variants)) {
      for (const v of g.variants) {
        indexVariant(v, g);
      }
    }
  }
  function byOriginal(key: string | undefined, typeHint: string) {
    if (!key) return undefined;
    const name = key.toLowerCase();
    return groupByOrigAndType.get(`${name}::${typeHint}`) || groupByOrigOrKey.get(name);
  }
  return (variant?: MarketplaceModel | null, event?: { mid?: string; original_id?: string; model_key?: string; type_name?: string }) => {
    const typeHint = String(variant?.type_id ?? (event ? event.type_name : variant?.type_name) ?? '').toLowerCase();
    return groupByVariantId.get(Number(variant?.id))
      || (event?.mid ? groupByMid.get(event.mid.toLowerCase()) : undefined)
      || (variant?.mid ? groupByMid.get(variant.mid.toLowerCase()) : undefined)
      || byOriginal(event ? event.original_id : variant?.original_id, typeHint)
      || byOriginal(event?.model_key, typeHint)
      || variant;
  };
}
