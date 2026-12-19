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

const TONES = ['starter', 'plus', 'ultra', 'teams'];

function cycleLines(plan: StorefrontPlan, t: TFunction) {
  const renewing = !!plan.can_renew;
  const rows: { key: string; label: string; price: number }[] = [];
  const push = (key: string, label: string, sale?: number | null, renew?: number | null) => {
    if (sale == null) return;
    rows.push({ key, label, price: renewing && renew != null ? renew : sale });
  };
  push('month', t('storefront.per_month'), plan.price_month, plan.renew_price_month);
  push('quarter', t('storefront.per_quarter'), plan.price_quarter, plan.renew_price_quarter);
  push('year', t('storefront.per_year'), plan.price_year, plan.renew_price_year);
  return rows;
}

function buyLabel(plan: StorefrontPlan, t: TFunction) {
  if (plan.action === 'sold_out') return t('storefront.action_sold_out');
  if (plan.action === 'limit') return t('storefront.action_limit');
  if (plan.action === 'no_renew') return t('storefront.action_no_renew', { defaultValue: '不支持续费' });
  if (plan.action === 'none') return t('storefront.action_unavailable');
  if (plan.action === 'contact') return t('storefront.action_contact');
  if (plan.can_renew && plan.content_changed) return t('storefront.action_renew_updated');
  if (plan.can_renew) return t('storefront.action_renew_now');
  const lines = cycleLines(plan, t);
  const effectivePrice = lines.length > 0 ? Math.min(...lines.map((item) => Number(item.price))) : Number(plan.price);
  if (effectivePrice <= 0) return t('storefront.action_claim_free');
  return t('storefront.action_buy_now');
}

const HSiteOffersPage: React.FC = () => {
  const { t } = useTranslation('marketing_membership');
  const { campaign, missing, leave, buy, symbol, copyright } = useStorefrontPage('h_site');
  const plans = campaign?.plans || [];

  return (
    <div className="order-standalone coupon-storefront is-dark">
      <Button className="order-standalone-back" type="text" icon={<ArrowLeftOutlined />} onClick={leave}>
        {t('storefront.back')}
      </Button>
      {missing && <div className="credits-note">{t('storefront.campaign_missing')}</div>}
      {campaign && (
        <div className="pg-ig-hplan">
          <h2 className="pg-ig-hplan-title">{campaign.headline || t('storefront.default_headline_hot')}</h2>
          {campaign.subtitle ? <p className="pg-ig-hplan-sub">{campaign.subtitle}</p> : null}
          {campaign.description ? (
            <p className="pg-ig-hplan-sub" style={{ whiteSpace: 'pre-line', opacity: 0.8, marginTop: 18 }}>
              {campaign.description}
            </p>
          ) : null}
          <div className="pg-ig-hplan-grid">
            {plans.map((plan, index) => (
              <article key={plan.id} className={`pg-ig-hplan-card is-${TONES[index % TONES.length]}`}>
                <div className="pg-ig-hplan-head">
                  <div className="pg-ig-hplan-name">{plan.name}</div>
                  {plan.badge ? <span className="pg-ig-hplan-badge">{plan.badge}</span> : null}
                </div>
                <div className="pg-ig-hplan-desc">{plan.subtitle || plan.description}</div>
                {(plan.features?.length || (plan.credit_enabled === 1 && plan.model_ids?.length) || (plan.count_enabled === 1 && (plan.count_amount || 0) > 0)) ? (
                  <ul className="pg-ig-hplan-features">
                    {(plan.features || []).map((line) => <li key={line}>{line}</li>)}
                    {plan.credit_enabled === 1 && plan.model_ids?.length ? (
                      <li>{t('storefront.applicable_models', { models: formatPlanModels(plan) })}</li>
                    ) : null}
                    {plan.count_enabled === 1 && formatPlanCountLine(plan) ? (
                      <li>{formatPlanCountLine(plan)}</li>
                    ) : null}
                  </ul>
                ) : null}
                <div className="pg-ig-hplan-price">
                  {cycleLines(plan, t).length
                    ? cycleLines(plan, t).map((item) => <div key={item.key}>{Number(item.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, item.price)}{item.label}</div>)
                    : Number(plan.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, plan.price)}
                </div>
                <button type="button" className="pg-ig-hplan-buy" disabled={plan.action !== 'buy'} onClick={() => buy(plan)}>
                  {buyLabel(plan, t)}
                </button>
              </article>
            ))}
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

export default HSiteOffersPage;
