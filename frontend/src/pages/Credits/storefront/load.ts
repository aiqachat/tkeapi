/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { useEffect, useRef, useState } from 'react';
import { useLocation, useNavigate, useParams } from 'react-router-dom';
import i18n from '../../../i18n';
import request from '../../../utils/request';
import useSettingsStore from '../../../store/settings';
import {
  clearOfferReturn,
  couponCampaignPath,
  getRememberedCampaignRouteKey,
  offerReturnFromState,
  offerReturnState,
  resolveRememberedCampaignId,
  safeOfferReturnPath,
} from './path';

export type StorefrontPlan = {
  id: number;
  name: string;
  subtitle: string;
  description: string;
  price: number;
  accent?: string;
  badge?: string;
  features?: string[];
  action: string;
  tier_enabled?: number;
  target_group_key?: string;
  target_group_name?: string;
  tier_duration_mode?: string;
  tier_duration_days?: number;
  tier_duration_hours?: number;
  credit_enabled?: number;
  credit_amount?: number;
  credit_worth?: number;
  credit_discount?: number;
  credit_model_discounts?: Record<string, number>;
  credit_model_sorts?: Record<string, number>;
  credit_duration_mode?: string;
  credit_duration_days?: number;
  credit_duration_hours?: number;
  model_ids?: string[];
  count_enabled?: number;
  count_amount?: number;
  count_total_unlimited?: number;
  count_model_amounts?: Record<string, number>;
  count_duration_mode?: string;
  count_duration_days?: number;
  count_duration_hours?: number;
  count_grant_mode?: string;
  count_model_ids?: string[];
  count_model_sorts?: Record<string, number>;
  space_enabled?: number;
  space_mb?: number;
  space_duration_mode?: string;
  space_duration_days?: number;
  space_duration_hours?: number;
  gift_space_mb?: number;
  gift_space_duration_mode?: string;
  gift_space_duration_days?: number;
  gift_space_duration_hours?: number;
  limit_mode?: string;
  limit_count?: number;
  limit_window_days?: number;
  limit_window_hours?: number;
  purchased_count?: number;
  sale_limit_total?: number;
  sale_limit_daily?: number;
  sale_limit_window_days?: number;
  sale_limit_window_count?: number;
  sold_total_count?: number;
  sold_daily_count?: number;
  sold_window_count?: number;
  sale_limit_reason?: string | null;
  offer_kind?: string;
  can_renew?: boolean;
  has_sub?: boolean;
  content_changed?: boolean;
  price_month?: number | null;
  price_quarter?: number | null;
  price_year?: number | null;
  list_price?: number | null;
  list_price_month?: number | null;
  list_price_quarter?: number | null;
  list_price_year?: number | null;
  renew_enabled_month?: number;
  renew_enabled_quarter?: number;
  renew_enabled_year?: number;
  renew_price_month?: number | null;
  renew_price_quarter?: number | null;
  renew_price_year?: number | null;
  sort_order?: number;
};

export function formatModelZhe(d?: number): string | null {
  const n = Number(d);
  if (!Number.isFinite(n) || n <= 0 || n >= 1) return null;
  const isZh = (i18n.language || 'zh').toLowerCase().startsWith('zh');
  return isZh
    ? i18n.t('storefront.discount_zhe', { ns: 'marketing_membership', zhe: Number((n * 10).toFixed(2)) })
    : i18n.t('storefront.discount_off', { ns: 'marketing_membership', pct: Number(((1 - n) * 100).toFixed(1)) });
}

export function formatPlanModelLabel(plan: StorefrontPlan, modelId: string): string {
  const baseD = Number(plan.credit_discount ?? 1);
  const rawD = plan.credit_model_discounts?.[modelId] ?? (baseD > 0 && baseD < 1 ? baseD : undefined);
  const zhe = formatModelZhe(rawD);
  return zhe ? `${modelId} (${zhe})` : modelId;
}

export function formatPlanModels(plan: StorefrontPlan, sep?: string): string {
  const actualSep = sep ?? i18n.t('storefront.list_sep', { ns: 'marketing_membership' });
  return (plan.model_ids || []).map((m) => formatPlanModelLabel(plan, m)).join(actualSep);
}

export function formatModelCountBadge(c?: number): string | null {
  const n = Number(c);
  if (!Number.isFinite(n) || n <= 0) return null;
  const isZh = (i18n.language || 'zh').toLowerCase().startsWith('zh');
  return isZh ? `${Math.round(n)}次` : `${Math.round(n)}x`;
}

export function formatPlanCountLine(plan: StorefrontPlan, sep?: string): string | null {
  if (plan.count_enabled !== 1 || !(plan.count_amount && plan.count_amount > 0)) return null;
  const actualSep = sep ?? i18n.t('storefront.list_sep', { ns: 'marketing_membership' });
  const countModels = plan.count_model_ids || [];
  if (countModels.length > 0) {
    const formattedModels = countModels.map((m) => {
      const badge = formatModelCountBadge(plan.count_model_amounts?.[m]);
      return badge ? `${m} (${badge})` : m;
    });
    return i18n.t('storefront.count_line_models', {
      ns: 'marketing_membership',
      count: plan.count_amount,
      models: formattedModels.join(actualSep),
    });
  }
  return i18n.t('storefront.count_line_universal', {
    ns: 'marketing_membership',
    count: plan.count_amount,
  });
}

export function planSaleLimitSummary(plan: StorefrontPlan): string | null {
  const parts: string[] = [];
  if ((plan.sale_limit_daily || 0) > 0) {
    parts.push(
      i18n.t('storefront.sale_limit_daily', {
        ns: 'marketing_membership',
        sold: plan.sold_daily_count ?? 0,
        limit: plan.sale_limit_daily,
      }),
    );
  }
  if ((plan.sale_limit_window_days || 0) > 0 && (plan.sale_limit_window_count || 0) > 0) {
    parts.push(
      i18n.t('storefront.sale_limit_window', {
        ns: 'marketing_membership',
        days: plan.sale_limit_window_days,
        sold: plan.sold_window_count ?? 0,
        limit: plan.sale_limit_window_count,
      }),
    );
  }
  if ((plan.sale_limit_total || 0) > 0) {
    parts.push(
      i18n.t('storefront.sale_limit_total', {
        ns: 'marketing_membership',
        sold: plan.sold_total_count ?? 0,
        limit: plan.sale_limit_total,
      }),
    );
  }
  return parts.length > 0 ? parts.join(' · ') : null;
}

type StorefrontCampaign = {
  id: number;
  headline: string;
  subtitle: string;
  description?: string;
  disclaimer?: string;
  template_key: string;
  route_key?: string;
  plan_select_mode?: string;
  plan_sort_orders?: Record<string, number>;
  plans: StorefrontPlan[];
  level_name?: string;
  balance?: number;
};

export function useStorefrontPage(expectedTemplate: string) {
  const { campaignId } = useParams<{ campaignId: string }>();
  const navigate = useNavigate();
  const location = useLocation();
  const returnPath = useRef('');
  returnPath.current = offerReturnFromState(location.state)
    || safeOfferReturnPath(new URLSearchParams(location.search).get('from'));
  const { settings, fetchSettings } = useSettingsStore();
  const symbol = settings?.currency?.currency_symbol || '¥';
  const unit = settings?.currency?.currency_unit || '';
  const copyright = settings?.site?.copyright?.trim() || '';
  const [campaign, setCampaign] = useState<StorefrontCampaign | null>(null);
  const [missing, setMissing] = useState(false);

  useEffect(() => {
    if (!settings) {
      void fetchSettings();
    }
  }, [settings, fetchSettings]);

  useEffect(() => {
    let dead = false;
    setMissing(false);
    setCampaign(null);
    const fallbackId = resolveRememberedCampaignId(campaignId);
    const fetchCampaign = fallbackId && fallbackId !== campaignId
      ? (request.get(`/plugins/marketing_membership/storefront/${campaignId}`, { skipErrorHandler: true } as any) as Promise<StorefrontCampaign>)
          .catch(() => request.get(`/plugins/marketing_membership/storefront/${fallbackId}`) as Promise<StorefrontCampaign>)
      : (request.get(`/plugins/marketing_membership/storefront/${campaignId}`) as Promise<StorefrontCampaign>);
    Promise.all([
      fetchCampaign,
      (request.get('/marketplace/public', { skipErrorHandler: true } as any) as Promise<{
        models?: Array<{ mid?: string; model_id?: string; name?: string }>;
      }>).catch(() => ({ models: [] })),
    ])
      .then(([res, mpRes]) => {
        if (dead) return;
        const template = res.template_key || 'cards';
        if (template !== expectedTemplate) {
          const from = returnPath.current;
          const nextRouteKey =
            res.route_key ||
            (campaignId && !/^\d+$/.test(campaignId) ? campaignId : '') ||
            getRememberedCampaignRouteKey(res.id) ||
            res.id ||
            campaignId ||
            '';
          navigate(couponCampaignPath(template, nextRouteKey), {
            replace: true,
            state: from ? { from } : undefined,
          });
          return;
        }
        let levelMap: Record<string, string> = {};
        try {
          const cachedLevels = localStorage.getItem('mkt_level_names_cache');
          if (cachedLevels) {
            const parsed = JSON.parse(cachedLevels);
            if (parsed && typeof parsed === 'object') levelMap = { ...parsed };
          }
        } catch {
          // ignore
        }
        const nameMap: Record<string, string> = {};
        (mpRes?.models || []).forEach((item) => {
          const displayName = (item.name || '').trim() || (item.model_id || '').trim();
          if (!displayName) return;
          const mid = (item.mid || '').trim();
          const modelId = (item.model_id || '').trim();
          if (mid && !nameMap[mid]) nameMap[mid] = displayName;
          if (modelId && !nameMap[modelId]) nameMap[modelId] = displayName;
        });
        const resolvedPlans = (res.plans || []).map((plan) => {
          let resolvedModelSorts: Record<string, number> = plan.credit_model_sorts || {};
          if (Object.keys(resolvedModelSorts).length === 0) {
            try {
              const cached = localStorage.getItem(`mkt_plan_model_sorts_${plan.id}`);
              if (cached) {
                const parsed = JSON.parse(cached);
                if (parsed && typeof parsed === 'object') resolvedModelSorts = parsed;
              }
            } catch {
              // ignore
            }
          }
          const rawModels = (plan.model_ids || [])
            .map((m, idx) => ({ m: m.trim(), idx }))
            .filter((x) => Boolean(x.m))
            .sort((a, b) => {
              const sa = Number(resolvedModelSorts[a.m] ?? 0) || 0;
              const sb = Number(resolvedModelSorts[b.m] ?? 0) || 0;
              if (sb !== sa) return sb - sa;
              return a.idx - b.idx;
            })
            .map((x) => x.m);
          const modelIds = Array.from(
            new Set(
              rawModels.map((m) => nameMap[m] || m),
            ),
          );
          const rawDiscounts = plan.credit_model_discounts || {};
          const resolvedDiscounts: Record<string, number> = {};
          Object.entries(rawDiscounts).forEach(([k, v]) => {
            const key = nameMap[k.trim()] || k.trim();
            if (!key) return;
            if (resolvedDiscounts[key] === undefined || v < resolvedDiscounts[key]) {
              resolvedDiscounts[key] = v;
            }
          });
          const rawGroupKey = (plan.target_group_key || '').trim();
          const resolvedGroupName = levelMap[rawGroupKey] || (plan.target_group_name || '').trim() || rawGroupKey;
          const resolvedCountModelSorts: Record<string, number> = plan.count_model_sorts || {};
          const rawCountModels = (plan.count_model_ids || [])
            .map((m, idx) => ({ m: m.trim(), idx }))
            .filter((x) => Boolean(x.m))
            .sort((a, b) => {
              const sa = Number(resolvedCountModelSorts[a.m] ?? 0) || 0;
              const sb = Number(resolvedCountModelSorts[b.m] ?? 0) || 0;
              if (sb !== sa) return sb - sa;
              return a.idx - b.idx;
            })
            .map((x) => x.m);
          const countModelIds = Array.from(
            new Set(
              rawCountModels.map((m) => nameMap[m] || m),
            ),
          );
          const rawCountAmounts = plan.count_model_amounts || {};
          const resolvedCountAmounts: Record<string, number> = {};
          Object.entries(rawCountAmounts).forEach(([k, v]) => {
            const key = nameMap[k.trim()] || k.trim();
            const num = Number(v);
            if (!key || !Number.isFinite(num) || num <= 0) return;
            if (resolvedCountAmounts[key] === undefined || num > resolvedCountAmounts[key]) {
              resolvedCountAmounts[key] = Math.round(num);
            }
          });
          return {
            ...plan,
            target_group_key: resolvedGroupName,
            target_group_name: resolvedGroupName,
            model_ids: modelIds,
            credit_model_discounts: resolvedDiscounts,
            count_model_ids: countModelIds,
            count_model_amounts: resolvedCountAmounts,
          };
        });
        let planSorts: Record<string, number> = res.plan_sort_orders || {};
        if (Object.keys(planSorts).length === 0) {
          try {
            const cachedSorts = localStorage.getItem(`mkt_campaign_plan_sorts_${res.id || campaignId}`);
            if (cachedSorts) {
              const parsed = JSON.parse(cachedSorts);
              if (parsed && typeof parsed === 'object') planSorts = parsed;
            }
          } catch {
            /* ignore */
          }
        }
        const isAllEnabled = res.plan_select_mode === 'all_enabled';
        const sortedPlans = [...resolvedPlans].sort((a, b) => {
          const sa =
            !isAllEnabled && planSorts[String(a.id)] !== undefined
              ? Number(planSorts[String(a.id)]) || 0
              : (a.sort_order ?? 0);
          const sb =
            !isAllEnabled && planSorts[String(b.id)] !== undefined
              ? Number(planSorts[String(b.id)]) || 0
              : (b.sort_order ?? 0);
          if (sa !== sb) return sb - sa;
          return (b.sort_order ?? 0) - (a.sort_order ?? 0) || a.id - b.id;
        });
        let desc = res.description || '';
        if (!desc) {
          try {
            desc = localStorage.getItem(`mkt_campaign_desc_${res.id || campaignId}`) || '';
          } catch {
            /* ignore */
          }
        }
        let disclaimer = res.disclaimer || '';
        if (!disclaimer) {
          try {
            disclaimer = localStorage.getItem(`mkt_campaign_disclaimer_${res.id || campaignId}`) || '';
          } catch {
            /* ignore */
          }
        }
        setCampaign({ ...res, description: desc, disclaimer, plans: sortedPlans });
      })
      .catch(() => {
        if (!dead) {
          setMissing(true);
          navigate('/dashboard', { replace: true });
        }
      });
    return () => {
      dead = true;
    };
  }, [campaignId, expectedTemplate, navigate]);

  useEffect(() => {
    const params = new URLSearchParams(location.search);
    const queryFrom = safeOfferReturnPath(params.get('from'));
    if (!queryFrom) return;
    params.delete('from');
    const search = params.toString();
    offerReturnState(queryFrom);
    navigate(
      { pathname: location.pathname, search: search ? `?${search}` : '' },
      { replace: true, state: { from: queryFrom } },
    );
  }, [location.pathname, location.search, navigate]);

  const leave = () => {
    const target = returnPath.current;
    if (target) {
      clearOfferReturn();
      navigate(target, { replace: true });
      return;
    }
    if (location.key !== 'default') {
      navigate(-1);
      return;
    }
    navigate('/dashboard', { replace: true });
  };

  const buy = (plan: StorefrontPlan) => {
    if (plan.action !== 'buy') return;
    navigate(`/orders/checkout/${plan.id}`);
  };

  return { campaign, missing, leave, buy, symbol, unit, copyright };
}
