/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Button, Segmented, Typography } from 'antd';
import { ArrowLeftOutlined, CheckOutlined } from '@ant-design/icons';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { useThemeStore } from '../../../store/theme';
import { formatCreditMoney } from '../money';
import PageHeader from '../../../components/PageHeader';
import { formatModelZhe, formatPlanCountLine, formatPlanModels, planSaleLimitSummary, type StorefrontPlan, useStorefrontPage } from './load';
import '../credits.css';
import '../campaignStorefront.css';

const { Text } = Typography;

type Cycle = 'month' | 'quarter' | 'year';

function cycleLabel(cycle: Cycle, t: TFunction) {
  if (cycle === 'quarter') return t('storefront.cycle_quarter');
  if (cycle === 'year') return t('storefront.cycle_year');
  return t('storefront.cycle_month');
}

function cycleUnit(cycle: Cycle, t: TFunction) {
  if (cycle === 'quarter') return t('storefront.per_quarter');
  if (cycle === 'year') return t('storefront.per_year');
  return t('storefront.per_month');
}

function cycleOffer(plan: StorefrontPlan, cycle: Cycle) {
  const sale = cycle === 'month' ? plan.price_month : cycle === 'quarter' ? plan.price_quarter : plan.price_year;
  const list = cycle === 'month' ? plan.list_price_month : cycle === 'quarter' ? plan.list_price_quarter : plan.list_price_year;
  const renew = cycle === 'month' ? plan.renew_price_month : cycle === 'quarter' ? plan.renew_price_quarter : plan.renew_price_year;
  const renewEnabled =
    cycle === 'month'
      ? plan.renew_enabled_month !== 0
      : cycle === 'quarter'
        ? plan.renew_enabled_quarter !== 0
        : plan.renew_enabled_year !== 0;
  if (sale == null) return null;
  const hasSub = !!plan.has_sub || !!plan.can_renew;
  const price = plan.can_renew && renewEnabled && renew != null ? renew : sale;
  return {
    price,
    list: list != null && list > price ? list : null,
    renew: !plan.can_renew && renewEnabled && renew != null && renew !== sale ? renew : null,
    renewEnabled,
    blockedByNoRenew: hasSub && !renewEnabled,
  };
}

function buyLabel(plan: StorefrontPlan, t: TFunction, price?: number, blockedByNoRenew?: boolean) {
  if (plan.action === 'sold_out') return t('storefront.action_sold_out');
  if (plan.action === 'limit') return t('storefront.action_limit');
  if (plan.action === 'no_renew' || blockedByNoRenew) {
    return t('storefront.action_no_renew', { defaultValue: '不支持续费' });
  }
  if (plan.action === 'none') return t('storefront.action_unavailable');
  if (plan.action === 'contact') return t('storefront.action_contact');
  if (plan.can_renew && plan.content_changed) return t('storefront.action_renew_updated');
  if (plan.can_renew) return t('storefront.action_renew_now');
  if (Number(price ?? plan.price) <= 0) return t('storefront.action_claim_free');
  return t('storefront.action_buy_now');
}

function benefitSpan(t: TFunction, mode?: string, days?: number, hours?: number, permanent?: string) {
  if (mode === 'cycle') return t('storefront.span_with_sub');
  if (mode === 'hours') return t('storefront.span_hours', { count: hours || 24 });
  if (mode === 'days') return t('storefront.span_days', { count: days || 30 });
  if (days && days > 0) return t('storefront.span_days', { count: days });
  if (hours && hours > 0) return t('storefront.span_hours', { count: hours });
  return permanent ?? t('storefront.span_permanent');
}

function planLimitText(plan: StorefrontPlan, t: TFunction): string | null {
  const parts: string[] = [];
  if (plan.limit_mode && plan.limit_mode !== 'none' && plan.limit_count) {
    const count = plan.purchased_count ?? 0;
    if (plan.limit_mode === 'lifetime') {
      parts.push(t('storefront.limit_lifetime', { count, limit: plan.limit_count }));
    } else if (plan.limit_mode === 'window') {
      const hours = plan.limit_window_hours || 0;
      const days = plan.limit_window_days || 0;
      const span = hours > 0 ? t('storefront.span_hours', { count: hours }) : t('storefront.span_days', { count: days });
      parts.push(t('storefront.limit_window', { span, count, limit: plan.limit_count }));
    }
  }
  const saleSummary = planSaleLimitSummary(plan);
  if (saleSummary) {
    parts.push(saleSummary);
  }
  return parts.length > 0 ? parts.join(' · ') : null;
}

function formatPlanCreditLine(plan: StorefrontPlan, symbol: string, t: TFunction): string {
  const face = Number(plan.credit_amount || 0);
  const worth = Number(plan.credit_worth || 0);
  const baseD = Number(plan.credit_discount ?? 1);
  const worthPart = worth > face ? t('storefront.credit_worth_paren', { amount: formatCreditMoney(symbol, worth) }) : '';
  const models = plan.model_ids || [];
  if (models.length > 0) {
    return t('storefront.credit_line_models', {
      amount: formatCreditMoney(symbol, face),
      worth: worthPart,
      models: formatPlanModels(plan),
    });
  }
  const discountedEntries = Object.entries(plan.credit_model_discounts || {})
    .map(([m, v]) => {
      const zhe = formatModelZhe(v);
      return zhe ? `${m} (${zhe})` : null;
    })
    .filter((v): v is string => Boolean(v));
  const listSep = t('storefront.list_sep');
  const modelPart =
    discountedEntries.length > 0
      ? ` · ${t('storefront.all_models_with_discounts', { list: discountedEntries.join(listSep) })}`
      : ` · ${t('storefront.all_models_universal')}`;
  const rate = baseD > 0 && baseD < 1 ? formatModelZhe(baseD) : null;
  const discountPart = rate ? ` · ${t('storefront.credit_enjoy_discount', { rate })}` : '';
  return `${t('storefront.credit_amount_prefix', { amount: formatCreditMoney(symbol, face) })}${worthPart}${modelPart}${discountPart}`;
}

function packLines(plan: StorefrontPlan, symbol: string, t: TFunction) {
  const lines = [...(plan.features || [])];
  if (plan.tier_enabled === 1 && plan.target_group_key) {
    lines.push(t('storefront.upgrade_to_tier', { tier: plan.target_group_key }));
  }
  if (plan.credit_enabled === 1) lines.push(formatPlanCreditLine(plan, symbol, t));
  if (plan.count_enabled === 1) {
    const countLine = formatPlanCountLine(plan);
    if (countLine) lines.push(countLine);
  }
  if (plan.space_enabled === 1) {
    const span = benefitSpan(t, plan.space_duration_mode, plan.space_duration_days, plan.space_duration_hours, t('storefront.span_permanent'));
    lines.push(t('storefront.creative_space_add', { mb: plan.space_mb, span }));
    if ((plan.gift_space_mb || 0) > 0) {
      const gift = benefitSpan(t, plan.gift_space_duration_mode, plan.gift_space_duration_days, plan.gift_space_duration_hours, t('storefront.span_permanent'));
      lines.push(t('storefront.gift_space_add', { mb: plan.gift_space_mb, span: gift }));
    }
  }
  const limit = planLimitText(plan, t);
  if (limit) lines.push(limit);
  return lines;
}

const TkeOffersPage: React.FC = () => {
  const { t } = useTranslation('marketing_membership');
  const navigate = useNavigate();
  const { campaign, missing, leave, buy, symbol, unit, copyright } = useStorefrontPage('tke');
  const { themeMode } = useThemeStore();
  const plans = campaign?.plans || [];
  const subscriptions = plans.filter((plan) => plan.offer_kind === 'subscription');
  const packs = plans.filter((plan) => plan.offer_kind !== 'subscription');
  const cycles = (['month', 'quarter', 'year'] as Cycle[]).filter((cycle) =>
    subscriptions.some((plan) => cycleOffer(plan, cycle)),
  );
  const [cycle, setCycle] = useState<Cycle>('month');
  const [buyingId, setBuyingId] = useState<number | null>(null);

  const cycleKey = cycles.join(',');
  useEffect(() => {
    if (!cycleKey) return;
    const next = cycleKey.split(',') as Cycle[];
    if (!next.includes(cycle)) setCycle(next[0]);
  }, [cycleKey, cycle]);

  const open = (plan: StorefrontPlan) => {
    if (plan.action !== 'buy' || buyingId !== null) return;
    setBuyingId(plan.id);
    window.setTimeout(() => {
      if (plan.offer_kind === 'subscription') {
        navigate(`/orders/checkout/${plan.id}?cycle=${cycle}`);
        return;
      }
      buy(plan);
    }, 320);
  };

  const visibleSubs = subscriptions.filter((plan) => cycleOffer(plan, cycle));

  return (
    <div className="order-standalone coupon-storefront">
      <Button className="order-standalone-back" type="text" icon={<ArrowLeftOutlined />} onClick={leave}>
        {t('storefront.back')}
      </Button>
      {missing && <div className="credits-note">{t('storefront.campaign_missing')}</div>}
      {campaign && (
        <div className={`credits-page tke-offers${themeMode === 'light' ? ' light' : ''}`}>
          <PageHeader
            title={campaign.headline || t('storefront.tke_default_title')}
            description={campaign.subtitle || t('storefront.tke_default_subtitle')}
            marginBottom={campaign.description ? 22 : 40}
            style={{ marginTop: 28 }}
          />
          {campaign.description ? (
            <div className="text-xs text-muted-foreground whitespace-pre-line mt-5 mb-10 leading-relaxed">
              {campaign.description}
            </div>
          ) : null}

          {subscriptions.length > 0 && (
            <section className="tke-block">
              <div className="tke-block-title">{t('storefront.section_subscriptions')}</div>
              {cycles.length > 0 && (
                <div className="tke-cycle-switch">
                  <Segmented
                    value={cycle}
                    onChange={(value) => setCycle(value as Cycle)}
                    options={cycles.map((item) => ({ label: cycleLabel(item, t), value: item }))}
                  />
                </div>
              )}
              <div className="tke-sub-row">
                {visibleSubs.map((plan) => {
                  const offer = cycleOffer(plan, cycle);
                  const subPrice = offer?.price ?? plan.price;
                  const isFreeSub = Number(subPrice) <= 0;
                  const subLimit = planLimitText(plan, t);
                  return (
                    <article key={plan.id} className={`credits-card accent-${plan.accent || 'plain'}`}>
                      {plan.accent && plan.accent !== 'plain' && <div className="credits-art" />}
                      <div className="credits-card-body">
                        <div className="credits-name">{plan.name}</div>
                        <div className="credits-sub">{plan.subtitle || plan.description}</div>
                        <div className="credits-price">
                          {offer?.list != null && (
                            <span style={{ textDecoration: 'line-through', marginRight: 8, fontSize: 16 }}>{formatCreditMoney(symbol, offer.list)}</span>
                          )}
                          {isFreeSub ? t('storefront.free_price') : formatCreditMoney(symbol, subPrice)}
                          <span>{isFreeSub ? '' : unit}{cycleUnit(cycle, t)}</span>
                          {!offer?.renewEnabled ? (
                            <div style={{ fontSize: 12, fontWeight: 500, opacity: 0.75, marginTop: 6 }}>
                              {t('storefront.no_renew_hint', { defaultValue: '仅限首次订阅，不支持续费' })}
                            </div>
                          ) : offer?.renew != null ? (
                            <div style={{ fontSize: 12, fontWeight: 500, opacity: 0.75, marginTop: 6 }}>{t('storefront.renew_price', { price: Number(offer.renew) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, offer.renew) })}</div>
                          ) : null}
                        </div>
                        {plan.badge ? <Text style={{ color: 'inherit', opacity: 0.85 }}>{plan.badge}</Text> : null}
                        <Button
                          block
                          loading={buyingId === plan.id}
                          disabled={
                            plan.action !== 'buy' ||
                            Boolean(offer?.blockedByNoRenew) ||
                            (buyingId !== null && buyingId !== plan.id)
                          }
                          onClick={() => open(plan)}
                        >
                          {buyLabel(plan, t, subPrice, offer?.blockedByNoRenew)}
                        </Button>
                        <div className="credits-includes">{t('storefront.plan_includes')}</div>
                        <ul className="credits-features">
                          {(plan.features || []).map((line) => (
                            <li key={line}><CheckOutlined /> <span>{line}</span></li>
                          ))}
                          {plan.tier_enabled === 1 && <li><CheckOutlined /><span>{t('storefront.upgrade_to_tier', { tier: plan.target_group_key })}</span></li>}
                          {plan.credit_enabled === 1 && <li><CheckOutlined /><span>{formatPlanCreditLine(plan, symbol, t)}</span></li>}
                          {plan.count_enabled === 1 && formatPlanCountLine(plan) && <li><CheckOutlined /><span>{formatPlanCountLine(plan)}</span></li>}
                          {plan.space_enabled === 1 && (
                            <li>
                              <CheckOutlined />
                              <span>
                                {t('storefront.creative_space_add', {
                                  mb: plan.space_mb,
                                  span: benefitSpan(t, plan.space_duration_mode || 'cycle', plan.space_duration_days, plan.space_duration_hours, t('storefront.span_permanent')),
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
                                  span: benefitSpan(t, plan.gift_space_duration_mode || 'cycle', plan.gift_space_duration_days, plan.gift_space_duration_hours, t('storefront.span_permanent')),
                                })}
                              </span>
                            </li>
                          )}
                          {subLimit && (
                            <li>
                              <CheckOutlined />
                              <span>{subLimit}</span>
                            </li>
                          )}
                        </ul>
                      </div>
                    </article>
                  );
                })}
              </div>
              {!visibleSubs.length && <div className="credits-note">{t('storefront.empty_cycle_subs')}</div>}
            </section>
          )}

          {packs.length > 0 && (
            <section className="tke-block">
              <div className="tke-block-title">{t('storefront.section_packs')}</div>
              <div className="tke-pack-list">
                {packs.map((plan) => {
                  const lines = packLines(plan, symbol, t);
                  return (
                    <article key={plan.id} className={`tke-pack accent-${plan.accent || 'plain'}`}>
                      {plan.badge ? <div className="tke-pack-badge">{plan.badge}</div> : null}
                      <div className="tke-pack-stub">
                        {plan.list_price != null && plan.list_price > plan.price && (
                          <div className="tke-pack-list-price">{formatCreditMoney(symbol, plan.list_price)}</div>
                        )}
                        <div className="tke-pack-price">{Number(plan.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, plan.price)}</div>
                      </div>
                      <div className="tke-pack-main">
                        <div className="tke-pack-copy">
                          <div className="tke-pack-name">{plan.name}</div>
                          {(plan.subtitle || plan.description) && (
                            <div className="tke-pack-sub">{plan.subtitle || plan.description}</div>
                          )}
                          {lines.length > 0 && (
                            <ul className="tke-pack-features">
                              {lines.map((line) => <li key={line}>{line}</li>)}
                            </ul>
                          )}
                        </div>
                        <Button
                          loading={buyingId === plan.id}
                          disabled={plan.action !== 'buy' || (buyingId !== null && buyingId !== plan.id)}
                          onClick={() => open(plan)}
                        >
                          {buyLabel(plan, t, plan.price)}
                        </Button>
                      </div>
                    </article>
                  );
                })}
              </div>
            </section>
          )}

          {!plans.length && <div className="credits-note">{t('storefront.empty_plans')}</div>}
          {campaign.disclaimer ? (
            <div className="coupon-storefront-disclaimer">
              <div className="coupon-storefront-disclaimer-title">{t('storefront.disclaimer_title')}</div>
              <div className="coupon-storefront-disclaimer-body">{campaign.disclaimer}</div>
            </div>
          ) : null}
        </div>
      )}
      {copyright ? <div className="coupon-storefront-copyright">{copyright}</div> : null}
    </div>
  );
};

export default TkeOffersPage;
