/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Button, Typography, message } from 'antd';
import { ArrowLeftOutlined, CheckOutlined } from '@ant-design/icons';
import { useNavigate, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import request from '../../utils/request';
import { couponCampaignPath, offerReturnFromState, rememberedOfferReturn } from './storefront/path';
import { formatModelCountBadge, formatModelZhe } from './storefront/load';
import useSettingsStore from '../../store/settings';
import { isSiteMaintenanceMode } from '../../utils/siteMode';
import { useThemeStore } from '../../store/theme';
import { formatCreditMoney } from './money';
import PageHeader from '../../components/PageHeader';
import './credits.css';

const { Title, Paragraph, Text } = Typography;

type Plan = {
  id: number;
  name: string;
  subtitle: string;
  description: string;
  price: number;
  card_role: string;
  accent: string;
  badge: string;
  contact_url: string;
  features: string[];
  action: string;
  is_current: boolean;
  tier_enabled: number;
  target_group_key: string;
  tier_duration_mode: string;
  tier_duration_days: number;
  tier_duration_hours: number;
  credit_enabled: number;
  credit_amount: number;
  credit_worth?: number;
  credit_discount?: number;
  credit_model_discounts?: Record<string, number>;
  credit_duration_mode: string;
  credit_duration_days: number;
  credit_duration_hours: number;
  model_ids: string[];
  count_enabled?: number;
  count_amount?: number;
  count_total_unlimited?: number;
  count_model_amounts?: Record<string, number>;
  count_duration_mode?: string;
  count_duration_days?: number;
  count_duration_hours?: number;
  count_model_ids?: string[];
  limit_mode: string;
  limit_count: number;
  limit_window_days: number;
  limit_window_hours: number;
  sale_limit_total?: number;
  sale_limit_daily?: number;
  sale_limit_window_days?: number;
  sale_limit_window_count?: number;
  sold_total_count?: number;
  sold_daily_count?: number;
  sold_window_count?: number;
  space_enabled: number;
  space_mb: number;
  space_duration_mode: string;
  space_duration_days: number;
  space_duration_hours: number;
  gift_space_mb?: number;
  gift_space_duration_mode?: string;
  gift_space_duration_days?: number;
  gift_space_duration_hours?: number;
  purchased_count: number;
  offer_kind?: string;
  billing_cycle?: string;
  can_renew?: boolean;
  content_changed?: boolean;
  price_month?: number | null;
  price_quarter?: number | null;
  price_year?: number | null;
  list_price?: number | null;
  list_price_month?: number | null;
  list_price_quarter?: number | null;
  list_price_year?: number | null;
  renew_price_month?: number | null;
  renew_price_quarter?: number | null;
  renew_price_year?: number | null;
};

const CreditsTiers: React.FC = () => {
  const { t } = useTranslation('marketing_membership');
  const navigate = useNavigate();
  const location = useLocation();
  const { settings } = useSettingsStore();
  const { themeMode } = useThemeStore();
  const symbol = settings?.currency?.currency_symbol || '$';
  const unit = settings?.currency?.currency_unit || '';
  const [plans, setPlans] = useState<Plan[]>([]);
  const [pageTitle, setPageTitle] = useState('');
  const [pageSubtitle, setPageSubtitle] = useState('');
  const [levelName, setLevelName] = useState('');
  const [balance, setBalance] = useState(0);
  const [buyingId, setBuyingId] = useState<number | null>(null);

  const loadCatalog = async () => {
    const [placed, catalog] = await Promise.all([
      request.get('/plugins/marketing_membership/placements/console_nav_coupon') as Promise<{
        campaigns?: Array<{ id?: number; route_key?: string; template_key?: string; headline?: string; subtitle?: string; plans?: Plan[] }>;
      }>,
      request.get('/plugins/marketing_membership/catalog') as Promise<{
        level_name: string;
        balance: number;
      }>,
    ]);
    const campaigns = placed.campaigns || [];
    const target = campaigns.find((row) => row?.id);
    if (target?.id) {
      const from = offerReturnFromState(location.state) || rememberedOfferReturn();
      navigate(couponCampaignPath(target.template_key, target.route_key || target.id), {
        replace: true,
        state: from ? { from } : undefined,
      });
      return;
    }
    const seen = new Set<number>();
    const next: Plan[] = [];
    for (const campaign of campaigns) {
      for (const plan of campaign.plans || []) {
        if (seen.has(plan.id)) continue;
        seen.add(plan.id);
        next.push(plan);
      }
    }
    setPlans(next);
    setPageTitle(campaigns.length === 1 ? (campaigns[0].headline || '') : '');
    setPageSubtitle(campaigns.length === 1 ? (campaigns[0].subtitle || '') : '');
    setLevelName(catalog.level_name || '');
    setBalance(catalog.balance || 0);
  };

  useEffect(() => {
    loadCatalog();
  }, []);

  const cards = plans.filter((plan) => plan.card_role !== 'banner');
  const banners = plans.filter((plan) => plan.card_role === 'banner');

  const buttonLabel = (plan: Plan) => {
    if (plan.action === 'current') return t('storefront.action_current_plan');
    if (plan.action === 'sold_out') return t('storefront.action_sold_out');
    if (plan.action === 'limit') return t('storefront.action_limit_reached');
    if (plan.action === 'no_renew') return t('storefront.action_no_renew', { defaultValue: '不支持续费' });
    if (plan.action === 'none') return t('storefront.action_unavailable_short');
    if (plan.action === 'contact') return t('storefront.action_contact');
    if (plan.can_renew && plan.content_changed) return t('storefront.action_renew_updated_named', { name: plan.name });
    if (plan.can_renew) return t('storefront.action_renew_named', { name: plan.name });
    const subs = plan.offer_kind === 'subscription' ? subscriptionPrices(plan) : [];
    const effectivePrice = subs.length > 0 ? Math.min(...subs.map((item) => Number(item.price))) : Number(plan.price);
    if (effectivePrice <= 0) return t('storefront.action_claim_free');
    return t('storefront.action_choose_named', { name: plan.name });
  };

  const pricePeriod = (plan: Plan) => {
    if (plan.card_role === 'payg') return t('storefront.per_no_monthly_fee');
    return t('storefront.per_once');
  };

  const subscriptionPrices = (plan: Plan) => {
    const rows: { key: string; label: string; price: number; list?: number | null; renew?: number | null }[] = [];
    const renewing = !!plan.can_renew;
    const push = (
      key: string,
      label: string,
      sale?: number | null,
      list?: number | null,
      renew?: number | null,
    ) => {
      if (sale == null) return;
      const price = renewing && renew != null ? renew : sale;
      rows.push({
        key,
        label,
        price,
        list: list != null && list > price ? list : null,
        renew: !renewing && renew != null && renew !== sale ? renew : null,
      });
    };
    push('month', t('storefront.per_month'), plan.price_month, plan.list_price_month, plan.renew_price_month);
    push('quarter', t('storefront.per_quarter'), plan.price_quarter, plan.list_price_quarter, plan.renew_price_quarter);
    push('year', t('storefront.per_year'), plan.price_year, plan.list_price_year, plan.renew_price_year);
    return rows;
  };

  const durationText = (mode: string, days: number, hours = 0, permanent = t('storefront.span_long_term')) => {
    if (mode === 'cycle') return t('storefront.duration_by_cycle');
    if (mode === 'hours') return t('storefront.span_hours', { count: hours || 24 });
    if (mode === 'days') return t('storefront.span_days', { count: days || 30 });
    if (days && days > 0) return t('storefront.span_days', { count: days });
    if (hours && hours > 0) return t('storefront.span_hours', { count: hours });
    return permanent;
  };

  const windowLimitText = (plan: Plan) => {
    const hours = plan.limit_window_hours || 0;
    const days = plan.limit_window_days || 0;
    const span = hours > 0
      ? t('storefront.span_hours', { count: hours })
      : t('storefront.span_days', { count: days });
    return t('storefront.limit_window_short', {
      span,
      count: plan.purchased_count,
      limit: plan.limit_count,
    });
  };

  const leave = () => {
    if (window.history.length > 1) {
      navigate(-1);
      return;
    }
    navigate('/dashboard');
  };

  return (
    <div className="order-standalone">
    <Button className="order-standalone-back" type="text" icon={<ArrowLeftOutlined />} onClick={leave}>
      {t('storefront.back')}
    </Button>
    <div className={`credits-page${themeMode === 'light' ? ' light' : ''}`}>
      <PageHeader
        title={pageTitle || t('storefront.tke_default_title')}
        description={
          pageSubtitle
            || t('storefront.tke_default_subtitle')
        }
        extra={
          <div className="flex items-center gap-2 text-sm text-muted-foreground font-mono">
            <span>{t('storefront.current_tier_label', { tier: levelName || '—' })}</span>
            <span>·</span>
            <span>{t('storefront.balance_label', { amount: `${formatCreditMoney(symbol, balance)} ${unit}`.trim() })}</span>
          </div>
        }
        marginBottom={24}
      />
      <div className="credits-grid">
        {cards.map((plan) => (
          <article key={plan.id} className={`credits-card accent-${plan.accent || 'plain'}`}>
            {plan.accent !== 'plain' && <div className="credits-art" />}
            <div className="credits-card-body">
              <div className="credits-name">{plan.name}</div>
              <div className="credits-sub">{plan.subtitle || plan.description}</div>
              {plan.offer_kind === 'subscription' && subscriptionPrices(plan).length > 0 ? (
                <div className="credits-price" style={{ fontSize: 22, lineHeight: 1.45 }}>
                  {subscriptionPrices(plan).map((item) => (
                    <div key={item.key}>
                      {item.list != null && item.list > item.price ? (
                        <span style={{ textDecoration: 'line-through', marginRight: 8 }}>{formatCreditMoney(symbol, item.list)}</span>
                      ) : null}
                      {Number(item.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, item.price)}
                      <span>{Number(item.price) <= 0 ? '' : unit}{item.label}</span>
                      {item.renew != null ? (
                        <div style={{ fontSize: 12, fontWeight: 500, opacity: 0.75 }}>
                          {t('storefront.renew_price', { price: Number(item.renew) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, item.renew) })}
                        </div>
                      ) : null}
                    </div>
                  ))}
                </div>
              ) : (
                <div className="credits-price">
                  {plan.list_price != null && plan.list_price > plan.price ? (
                    <span style={{ textDecoration: 'line-through', marginRight: 8 }}>{formatCreditMoney(symbol, plan.list_price)}</span>
                  ) : null}
                  {plan.card_role !== 'payg' && Number(plan.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, plan.price)}
                  <span>{plan.card_role !== 'payg' && Number(plan.price) <= 0 ? '' : unit}{plan.offer_kind === 'subscription' ? t('storefront.per_month') : pricePeriod(plan)}</span>
                </div>
              )}
              {plan.badge ? <Text style={{ color: 'inherit', opacity: 0.85 }}>{plan.badge}</Text> : null}
              <Button
                block
                loading={buyingId === plan.id}
                disabled={(plan.action !== 'buy' && plan.action !== 'contact') || (buyingId !== null && buyingId !== plan.id)}
                onClick={() => {
                  if (plan.action === 'contact' && plan.contact_url) {
                    window.open(plan.contact_url, '_blank', 'noopener,noreferrer');
                    return;
                  }
                  if (plan.action === 'buy' && buyingId === null) {
                    if (isSiteMaintenanceMode(settings)) {
                      message.warning(t('wallet.maintenance_recharge_disabled', '站点当前处于关站维护模式，暂不支持充值与套餐购买'));
                      return;
                    }
                    setBuyingId(plan.id);
                    window.setTimeout(() => {
                      navigate(`/orders/checkout/${plan.id}`);
                    }, 320);
                  }
                }}
              >
                {buttonLabel(plan)}
              </Button>
              <div className="credits-includes">{t('storefront.plan_includes')}</div>
              <ul className="credits-features">
                {(plan.features || []).map((line) => (
                  <li key={line}><CheckOutlined /> <span>{line}</span></li>
                ))}
                {plan.tier_enabled === 1 && (
                  <li>
                    <CheckOutlined />
                    <span>
                      {(() => {
                        let displayLevel = plan.target_group_key;
                        try {
                          const cached = localStorage.getItem('mkt_level_names_cache');
                          if (cached) {
                            const parsed = JSON.parse(cached);
                            if (parsed && parsed[plan.target_group_key]) {
                              displayLevel = parsed[plan.target_group_key];
                            }
                          }
                        } catch {
                          // ignore
                        }
                        return t('storefront.upgrade_to_tier', { tier: displayLevel });
                      })()}
                      {' · '}
                      {durationText(plan.tier_duration_mode, plan.tier_duration_days, plan.tier_duration_hours)}
                    </span>
                  </li>
                )}
                {plan.credit_enabled === 1 && (
                  <li>
                    <CheckOutlined />
                    <span>
                      {t('storefront.credit_amount_prefix', { amount: formatCreditMoney(symbol, plan.credit_amount) })}
                      {(plan.credit_worth || 0) > plan.credit_amount
                        ? t('storefront.worth_paren_short', { amount: formatCreditMoney(symbol, plan.credit_worth || 0) })
                        : ''}
                      {' · '}
                      {durationText(plan.credit_duration_mode, plan.credit_duration_days, plan.credit_duration_hours)}
                      {plan.model_ids?.length
                        ? ` · ${t('storefront.applicable_models', {
                            models: plan.model_ids
                              .map((m) => {
                                const rawD =
                                  plan.credit_model_discounts?.[m] ??
                                  (plan.credit_discount != null && plan.credit_discount > 0 && plan.credit_discount < 1
                                    ? plan.credit_discount
                                    : undefined);
                                const rate = formatModelZhe(rawD);
                                return rate ? `${m} (${rate})` : m;
                              })
                              .join(t('storefront.list_sep')),
                          })}`
                        : ` · ${t('storefront.all_models_short')}`}
                      {!plan.model_ids?.length && plan.credit_discount != null && plan.credit_discount > 0 && plan.credit_discount < 1
                        ? ` · ${t('storefront.enjoy_discount_short', { rate: formatModelZhe(plan.credit_discount) })}`
                        : ''}
                    </span>
                  </li>
                )}
                {plan.count_enabled === 1 && (plan.count_amount || 0) > 0 && (
                  <li>
                    <CheckOutlined />
                    <span>
                      {t('storefront.count_line_universal', { count: plan.count_amount })}
                      {' · '}
                      {durationText(plan.count_duration_mode || 'permanent', plan.count_duration_days || 0, plan.count_duration_hours || 0)}
                      {plan.count_model_ids?.length
                        ? ` · ${t('storefront.applicable_models', {
                            models: plan.count_model_ids
                              .map((m) => {
                                const badge = formatModelCountBadge(plan.count_model_amounts?.[m]);
                                return badge ? `${m} (${badge})` : m;
                              })
                              .join(t('storefront.list_sep')),
                          })}`
                        : ''}
                    </span>
                  </li>
                )}
                {plan.space_enabled === 1 && (
                  <li>
                    <CheckOutlined />
                    <span>
                      {t('storefront.creative_space_add', {
                        mb: plan.space_mb,
                        span:
                          (plan.space_duration_mode || (plan.offer_kind === 'subscription' ? 'cycle' : 'permanent')) === 'cycle'
                            ? t('storefront.span_with_sub')
                            : durationText(plan.space_duration_mode || 'permanent', plan.space_duration_days || 0, plan.space_duration_hours || 0, t('storefront.span_permanent')),
                      })}
                    </span>
                  </li>
                )}
                {(plan.gift_space_mb || 0) > 0 && (
                  <li>
                    <CheckOutlined />
                    <span>
                      {t('storefront.gift_space_add', {
                        mb: plan.gift_space_mb,
                        span:
                          (plan.gift_space_duration_mode || (plan.offer_kind === 'subscription' ? 'cycle' : 'permanent')) === 'cycle'
                            ? t('storefront.span_with_sub')
                            : durationText(plan.gift_space_duration_mode || 'permanent', plan.gift_space_duration_days || 0, plan.gift_space_duration_hours || 0, t('storefront.span_permanent')),
                      })}
                    </span>
                  </li>
                )}
                {plan.limit_mode === 'lifetime' && (
                  <li><CheckOutlined /><span>{t('storefront.limit_lifetime_short', { count: plan.purchased_count, limit: plan.limit_count })}</span></li>
                )}
                {plan.limit_mode === 'window' && (
                  <li><CheckOutlined /><span>{windowLimitText(plan)}</span></li>
                )}
                {(plan.sale_limit_daily || 0) > 0 && (
                  <li><CheckOutlined /><span>{t('storefront.sale_limit_daily', { sold: plan.sold_daily_count ?? 0, limit: plan.sale_limit_daily })}</span></li>
                )}
                {(plan.sale_limit_window_days || 0) > 0 && (plan.sale_limit_window_count || 0) > 0 && (
                  <li><CheckOutlined /><span>{t('storefront.sale_limit_window', { days: plan.sale_limit_window_days, sold: plan.sold_window_count ?? 0, limit: plan.sale_limit_window_count })}</span></li>
                )}
                {(plan.sale_limit_total || 0) > 0 && (
                  <li><CheckOutlined /><span>{t('storefront.sale_limit_total', { sold: plan.sold_total_count ?? 0, limit: plan.sale_limit_total })}</span></li>
                )}
              </ul>
            </div>
          </article>
        ))}
      </div>

      {banners.map((plan) => (
        <div key={plan.id} className="credits-banner">
          <div>
            <div className="credits-name">{plan.name}</div>
            <div>{plan.subtitle || plan.description}</div>
          </div>
          <Button
            disabled={!plan.contact_url}
            onClick={() => plan.contact_url && window.open(plan.contact_url, '_blank', 'noopener,noreferrer')}
          >
            {t('storefront.action_contact')}
          </Button>
        </div>
      ))}

      {!cards.length && (
        <div className="credits-note">
          {t('storefront.empty_campaign_page')}
        </div>
      )}

      <div className="credits-note">
        {t('storefront.tiers_footer_note')}
      </div>

    </div>
    </div>
  );
};

export default CreditsTiers;
