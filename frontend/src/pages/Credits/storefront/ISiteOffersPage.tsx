/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Button } from 'antd';
import { ArrowLeftOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { formatCreditMoney } from '../money';
import { formatPlanCountLine, formatPlanModels, type StorefrontPlan, useStorefrontPage } from './load';
import '../credits.css';
import '../campaignStorefront.css';

function shownPrice(plan: StorefrontPlan, t: TFunction): { price: number; unit: string } {
  if (plan.offer_kind !== 'subscription') {
    return { price: plan.price, unit: t('storefront.unit_once') };
  }
  const renewing = !!plan.can_renew;
  const cycles: Array<[number | null | undefined, number | null | undefined, string]> = [
    [plan.price_month, plan.renew_price_month, t('storefront.unit_month')],
    [plan.price_quarter, plan.renew_price_quarter, t('storefront.unit_quarter')],
    [plan.price_year, plan.renew_price_year, t('storefront.unit_year')],
  ];
  for (const [sale, renew, unit] of cycles) {
    if (sale == null) continue;
    return { price: renewing && renew != null ? renew : sale, unit };
  }
  return { price: plan.price, unit: t('storefront.unit_month') };
}

function buyLabel(plan: StorefrontPlan, t: TFunction, price?: number) {
  if (plan.action === 'sold_out') return t('storefront.action_sold_out');
  if (plan.action === 'limit') return t('storefront.action_limit');
  if (plan.action === 'no_renew') return t('storefront.action_no_renew', { defaultValue: '不支持续费' });
  if (plan.action === 'none') return t('storefront.action_unavailable');
  if (plan.action === 'contact') return t('storefront.action_contact');
  if (plan.can_renew && plan.content_changed) return t('storefront.action_renew_updated');
  if (plan.can_renew) return t('storefront.action_renew_now');
  if (Number(price ?? plan.price) <= 0) return t('storefront.action_claim_free');
  return t('storefront.action_buy_now');
}

const ISiteOffersPage: React.FC = () => {
  const { t } = useTranslation('marketing_membership');
  const { campaign, missing, leave, buy, symbol, copyright } = useStorefrontPage('i_site');
  const plans = campaign?.plans || [];

  return (
    <div className="order-standalone coupon-storefront is-dark">
      <Button className="order-standalone-back" type="text" icon={<ArrowLeftOutlined />} onClick={leave}>
        {t('storefront.back')}
      </Button>
      {missing && <div className="credits-note">{t('storefront.campaign_missing')}</div>}
      {campaign && (
        <div className="pg-ig-iplan">
          <h2 className="pg-ig-iplan-title">{campaign.headline || t('storefront.default_headline_hot')}</h2>
          {campaign.subtitle ? <p className="pg-ig-iplan-sub">{campaign.subtitle}</p> : null}
          {campaign.description ? (
            <p className="pg-ig-iplan-sub" style={{ whiteSpace: 'pre-line', opacity: 0.8, marginTop: 18 }}>
              {campaign.description}
            </p>
          ) : null}
          <div className="pg-ig-iplan-grid">
            {plans.map((plan, index) => {
              const display = shownPrice(plan, t);
              return (
                <article key={plan.id} className={`pg-ig-iplan-card${index === plans.length - 1 ? ' is-last' : ''}`}>
                  <div className="pg-ig-iplan-name">{plan.name}</div>
                  {plan.badge ? <div className="pg-ig-iplan-badge">{plan.badge}</div> : null}
                  <div className="pg-ig-iplan-price">
                    {Number(display.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, display.price)}
                    <span>{`/ ${display.unit}`}</span>
                  </div>
                  <div className="pg-ig-iplan-note">{plan.subtitle || plan.description}</div>
                  <button type="button" className="pg-ig-iplan-buy" disabled={plan.action !== 'buy'} onClick={() => buy(plan)}>
                    {buyLabel(plan, t, display.price)}
                  </button>
                  {(plan.features?.length || (plan.credit_enabled === 1 && plan.model_ids?.length) || (plan.count_enabled === 1 && (plan.count_amount || 0) > 0)) ? (
                    <ul className="pg-ig-iplan-features">
                      {(plan.features || []).map((line) => <li key={line}>{line}</li>)}
                      {plan.credit_enabled === 1 && plan.model_ids?.length ? (
                        <li>{t('storefront.applicable_models', { models: formatPlanModels(plan) })}</li>
                      ) : null}
                      {plan.count_enabled === 1 && formatPlanCountLine(plan) ? (
                        <li>{formatPlanCountLine(plan)}</li>
                      ) : null}
                    </ul>
                  ) : null}
                </article>
              );
            })}
          </div>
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

export default ISiteOffersPage;
