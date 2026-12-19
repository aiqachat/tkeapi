/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState } from 'react';
import { Button, Tooltip } from 'antd';
import {
  ArrowLeftOutlined,
  CheckCircleFilled,
  ClockCircleOutlined,
  ThunderboltFilled,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { useThemeStore } from '../../../store/theme';
import { formatCreditMoney } from '../money';
import PageHeader from '../../../components/PageHeader';
import { formatModelCountBadge, formatModelZhe, planSaleLimitSummary, type StorefrontPlan, useStorefrontPage } from './load';
import '../credits.css';
import '../campaignStorefront.css';

function buyLabel(plan: StorefrontPlan, t: TFunction) {
  if (plan.action === 'sold_out') return t('storefront.action_sold_out');
  if (plan.action === 'limit') return t('storefront.action_limit');
  if (plan.action === 'none') return t('storefront.action_unavailable');
  if (plan.action === 'contact') return t('storefront.action_contact');
  if (Number(plan.price) <= 0) return t('storefront.action_claim_free');
  return t('storefront.action_grab_now');
}

function benefitSpan(t: TFunction, mode?: string, days?: number, hours?: number, permanent?: string) {
  if (mode === 'cycle') return t('storefront.span_with_sub');
  if (mode === 'hours') return t('storefront.span_hours_valid', { count: hours || 24 });
  if (mode === 'days') return t('storefront.span_days_valid', { count: days || 30 });
  if (days && days > 0) return t('storefront.span_days_valid', { count: days });
  if (hours && hours > 0) return t('storefront.span_hours_valid', { count: hours });
  return permanent ?? t('storefront.span_long_term_valid');
}

function planValidityText(plan: StorefrontPlan, t: TFunction): string {
  if (plan.credit_enabled === 1) {
    return benefitSpan(t, plan.credit_duration_mode, plan.credit_duration_days, plan.credit_duration_hours, t('storefront.span_long_term_valid'));
  }
  if (plan.count_enabled === 1) {
    return benefitSpan(t, plan.count_duration_mode, plan.count_duration_days, plan.count_duration_hours, t('storefront.span_long_term_valid'));
  }
  if (plan.space_enabled === 1) {
    return benefitSpan(t, plan.space_duration_mode, plan.space_duration_days, plan.space_duration_hours, t('storefront.span_permanent_valid'));
  }
  if (plan.tier_enabled === 1) {
    return benefitSpan(t, plan.tier_duration_mode, plan.tier_duration_days, plan.tier_duration_hours, t('storefront.span_long_term_valid'));
  }
  return t('storefront.span_long_term_valid');
}

function planLimitText(plan: StorefrontPlan, t: TFunction): string {
  const parts: string[] = [];
  if (plan.limit_mode && plan.limit_mode !== 'none' && plan.limit_count) {
    const count = plan.purchased_count ?? 0;
    if (plan.limit_mode === 'lifetime') {
      parts.push(t('storefront.limit_account', { count, limit: plan.limit_count }));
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
  return parts.length > 0 ? parts.join(' · ') : t('storefront.limit_unlimited_stackable');
}

function primaryFaceValue(plan: StorefrontPlan, symbol: string, t: TFunction) {
  if (plan.credit_enabled === 1) {
    const hasModels = (plan.model_ids || []).length > 0;
    const worth = Number(plan.credit_worth || 0);
    const face = Number(plan.credit_amount || 0);
    return {
      caption: hasModels ? t('storefront.face_caption_model_specific') : t('storefront.face_caption_universal'),
      headline: formatCreditMoney(symbol, face),
      worthText: worth > face ? t('storefront.worth_text', { amount: formatCreditMoney(symbol, worth) }) : null,
    };
  }
  if (plan.count_enabled === 1) {
    const hasModels = (plan.count_model_ids || []).length > 0;
    const count = Number(plan.count_amount || 0);
    return {
      caption: hasModels ? t('storefront.face_caption_count_model_specific') : t('storefront.face_caption_count_universal'),
      headline: t('storefront.count_headline', { count }),
      worthText: null,
    };
  }
  if (plan.space_enabled === 1) {
    return {
      caption: t('storefront.face_caption_space'),
      headline: `+${plan.space_mb || 0} MB`,
      worthText: null,
    };
  }
  if (plan.tier_enabled === 1 && plan.target_group_key) {
    return {
      caption: t('storefront.face_caption_tier'),
      headline: plan.target_group_key,
      worthText: null,
    };
  }
  return {
    caption: t('storefront.face_caption_special'),
    headline: Number(plan.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, plan.price),
    worthText: null,
  };
}

function savingsPillText(plan: StorefrontPlan, symbol: string, t: TFunction): string | null {
  if (plan.credit_enabled === 1 && (plan.credit_worth || 0) > (plan.credit_amount || 0)) {
    return t('storefront.pill_worth', { amount: formatCreditMoney(symbol, plan.credit_worth || 0) });
  }
  if (plan.list_price != null && plan.list_price > plan.price && plan.list_price > 0) {
    const pct = Math.round(((plan.list_price - plan.price) / plan.list_price) * 100);
    if (pct > 0 && pct < 100) {
      return `-${pct}%`;
    }
    const diff = Number((plan.list_price - plan.price).toFixed(2));
    if (diff > 0) return t('storefront.pill_save', { amount: formatCreditMoney(symbol, diff) });
  }
  if (plan.credit_enabled === 1 && (plan.credit_amount || 0) > plan.price) {
    const bonus = Number(((plan.credit_amount || 0) - plan.price).toFixed(2));
    if (bonus > 0) return t('storefront.pill_bonus', { amount: formatCreditMoney(symbol, bonus) });
  }
  return null;
}

function extraBenefits(plan: StorefrontPlan, symbol: string, t: TFunction): string[] {
  const lines: string[] = [...(plan.features || [])];
  if (plan.credit_enabled === 1) {
    const worth = Number(plan.credit_worth || 0);
    const face = Number(plan.credit_amount || 0);
    if (worth > face) {
      lines.push(t('storefront.extra_worth_face', { worth: formatCreditMoney(symbol, worth), face: formatCreditMoney(symbol, face) }));
    }
    const baseD = Number(plan.credit_discount ?? 1);
    const rate = baseD > 0 && baseD < 1 ? formatModelZhe(baseD) : null;
    if ((plan.model_ids || []).length === 0 && rate) {
      lines.push(t('storefront.extra_discount_in_validity', { rate }));
    }
  }
  if (plan.credit_enabled === 1 && plan.count_enabled === 1 && (plan.count_amount || 0) > 0) {
    const countSpan = benefitSpan(t, plan.count_duration_mode, plan.count_duration_days, plan.count_duration_hours, t('storefront.span_long_term_valid'));
    const countModels = (plan.count_model_ids || []).map((m) => {
      const badge = formatModelCountBadge(plan.count_model_amounts?.[m]);
      return badge ? `${m} (${badge})` : m;
    });
    const countScope = countModels.length > 0 ? countModels.join(t('storefront.list_sep')) : t('storefront.all_models_universal');
    lines.push(t('storefront.extra_count_voucher', { count: plan.count_amount, span: countSpan, scope: countScope }));
  }
  if ((plan.credit_enabled === 1 || plan.count_enabled === 1) && plan.space_enabled === 1 && (plan.space_mb || 0) > 0) {
    const span = benefitSpan(t, plan.space_duration_mode, plan.space_duration_days, plan.space_duration_hours, t('storefront.span_permanent_valid'));
    lines.push(t('storefront.extra_space', { mb: plan.space_mb, span }));
  }
  if (plan.space_enabled === 1 && (plan.gift_space_mb || 0) > 0) {
    const giftSpan = benefitSpan(
      t,
      plan.gift_space_duration_mode || (plan.offer_kind === 'subscription' ? 'cycle' : 'permanent'),
      plan.gift_space_duration_days,
      plan.gift_space_duration_hours,
      t('storefront.span_permanent_valid'),
    );
    lines.push(t('storefront.extra_gift_space', { mb: plan.gift_space_mb, span: giftSpan }));
  }
  if (plan.tier_enabled === 1 && plan.target_group_key && (plan.credit_enabled === 1 || plan.count_enabled === 1 || plan.space_enabled === 1)) {
    const tierSpan = benefitSpan(t, plan.tier_duration_mode, plan.tier_duration_days, plan.tier_duration_hours, t('storefront.span_long_term_valid'));
    lines.push(t('storefront.extra_upgrade_tier', { tier: plan.target_group_key, span: tierSpan }));
  }
  return lines;
}

const TkeCouponOffersPage: React.FC = () => {
  const { t } = useTranslation('marketing_membership');
  const { campaign, missing, leave, buy, symbol, unit, copyright } = useStorefrontPage('tke_coupon');
  const { themeMode } = useThemeStore();
  const [buyingId, setBuyingId] = useState<number | null>(null);

  const packs = (campaign?.plans || []).filter((plan) => plan.offer_kind !== 'subscription');

  const open = (plan: StorefrontPlan) => {
    if (plan.action !== 'buy' || buyingId !== null) return;
    setBuyingId(plan.id);
    window.setTimeout(() => {
      buy(plan);
    }, 320);
  };

  return (
    <div className="order-standalone coupon-storefront">
      <Button className="order-standalone-back" type="text" icon={<ArrowLeftOutlined />} onClick={leave}>
        {t('storefront.back')}
      </Button>
      {missing && <div className="credits-note">{t('storefront.campaign_missing')}</div>}
      {campaign && (
        <div className={`credits-page tke-coupon-offers${themeMode === 'light' ? ' light' : ''}`}>
          <PageHeader
            title={campaign.headline || t('storefront.coupon_default_title')}
            description={
              campaign.subtitle ||
              t('storefront.coupon_default_subtitle')
            }
            marginBottom={campaign.description ? 22 : 44}
            style={{ textAlign: 'center', marginTop: 28 }}
            titleStyle={{ textAlign: 'center' }}
            descriptionStyle={{ textAlign: 'center', marginTop: 10 }}
          />
          {campaign.description ? (
            <div className="text-xs text-muted-foreground whitespace-pre-line text-center mt-5 mb-10 max-w-3xl mx-auto leading-relaxed">
              {campaign.description}
            </div>
          ) : null}

          {packs.length > 0 ? (
            <div className="tke-coupon-grid">
              {packs.map((plan) => {
                const face = primaryFaceValue(plan, symbol, t);
                const faceLen = face.headline.length;
                const faceFontSize = faceLen >= 11 ? 18 : faceLen >= 9 ? 22 : faceLen >= 8 ? 24 : 26;
                const savings = savingsPillText(plan, symbol, t);
                const validity = planValidityText(plan, t);
                const limitText = planLimitText(plan, t);
                const models = plan.model_ids || [];
                const modelDiscounts = plan.credit_model_discounts || {};
                const discountedModels = Object.keys(modelDiscounts).filter(
                  (m) => formatModelZhe(modelDiscounts[m]) !== null,
                );
                const previewModels = Array.from(
                  new Set([...models.slice(0, 3), ...models.filter((m) => formatModelZhe(modelDiscounts[m]) !== null)]),
                );
                const restModelCount = Math.max(0, models.length - previewModels.length);
                const listSep = t('storefront.list_sep');
                const tooltipModelsText = models
                  .map((m) => {
                    const zhe = formatModelZhe(modelDiscounts[m] ?? plan.credit_discount);
                    return zhe ? `${m} (${zhe})` : m;
                  })
                  .join(listSep);
                const extras = extraBenefits(plan, symbol, t);
                const hasListPrice = plan.list_price != null && plan.list_price > plan.price;

                return (
                  <article
                    key={plan.id}
                    className={`tke-coupon-ticket accent-${plan.accent || 'plain'}${plan.action !== 'buy' ? ' is-disabled' : ''}`}
                  >
                    {/* Left Stub: Face Value & Pricing */}
                    <div className="tke-coupon-stub">
                      <div className="tke-coupon-face-caption">
                        <ThunderboltFilled />
                        <span>{face.caption}</span>
                      </div>
                      <div className="tke-coupon-face-value" style={{ fontSize: faceFontSize }}>
                        {face.headline}
                      </div>
                      {savings && (
                        <div className="tke-coupon-savings-pill">
                          <span>{savings}</span>
                        </div>
                      )}
                      <div className="tke-coupon-price-box">
                        {hasListPrice && (
                          <div className="tke-coupon-list-price">
                            {t('storefront.list_price_prefix', { price: formatCreditMoney(symbol, plan.list_price || 0) })}
                          </div>
                        )}
                        <div className="tke-coupon-sale-price">
                          <span className="tke-coupon-sale-label">{t('storefront.sale_price_label')}</span>
                          <span className="tke-coupon-sale-amount">{Number(plan.price) <= 0 ? t('storefront.free_price') : formatCreditMoney(symbol, plan.price)}</span>
                          {unit && Number(plan.price) > 0 ? <span className="tke-coupon-sale-unit">{unit}</span> : null}
                        </div>
                      </div>
                    </div>

                    {/* Perforation Divider with Top/Bottom Notches */}
                    <div className="tke-coupon-divider" aria-hidden="true">
                      <span className="tke-coupon-notch tke-coupon-notch-top" />
                      <span className="tke-coupon-perforation" />
                      <span className="tke-coupon-notch tke-coupon-notch-bottom" />
                    </div>

                    {/* Right Body: Details, Model Scope & CTA */}
                    <div className="tke-coupon-body">
                      <div className="tke-coupon-main">
                        <div className="tke-coupon-title-row">
                          <div className="tke-coupon-title-group">
                            <h3 className="tke-coupon-name">{plan.name}</h3>
                            {plan.badge ? <span className="tke-coupon-badge">{plan.badge}</span> : null}
                          </div>
                          <span className="tke-coupon-validity">
                            <ClockCircleOutlined />
                            <span>{validity}</span>
                          </span>
                        </div>

                        {(plan.subtitle || plan.description) && (
                          <div className="tke-coupon-subtitle">{plan.subtitle || plan.description}</div>
                        )}

                        {plan.credit_enabled === 1 && (
                          <div className="tke-coupon-scope">
                            <span className="tke-coupon-scope-label">{t('storefront.scope_models_label')}</span>
                            {models.length === 0 ? (
                              <div className="tke-coupon-model-list">
                                <span className="tke-coupon-model-tag is-all">{t('storefront.all_platform_models')}</span>
                                {discountedModels.map((modelId) => {
                                  const zhe = formatModelZhe(modelDiscounts[modelId]);
                                  return (
                                    <span key={modelId} className="tke-coupon-model-tag">
                                      <span>{modelId}</span>
                                      {zhe && <span className="tke-coupon-model-zhe">{zhe}</span>}
                                    </span>
                                  );
                                })}
                              </div>
                            ) : (
                              <div className="tke-coupon-model-list">
                                {previewModels.map((modelId) => {
                                  const zhe = formatModelZhe(modelDiscounts[modelId] ?? plan.credit_discount);
                                  return (
                                    <span key={modelId} className="tke-coupon-model-tag">
                                      <span>{modelId}</span>
                                      {zhe && <span className="tke-coupon-model-zhe">{zhe}</span>}
                                    </span>
                                  );
                                })}
                                {restModelCount > 0 && (
                                  <Tooltip title={tooltipModelsText}>
                                    <span className="tke-coupon-model-tag is-more">{t('storefront.more_models_count', { count: restModelCount })}</span>
                                  </Tooltip>
                                )}
                              </div>
                            )}
                          </div>
                        )}

                        {plan.credit_enabled !== 1 && plan.count_enabled === 1 && (
                          <div className="tke-coupon-scope">
                            <span className="tke-coupon-scope-label">{t('storefront.scope_models_label')}</span>
                            {(plan.count_model_ids || []).length === 0 ? (
                              <div className="tke-coupon-model-list">
                                <span className="tke-coupon-model-tag is-all">{t('storefront.all_platform_models')}</span>
                              </div>
                            ) : (
                              <div className="tke-coupon-model-list">
                                {(plan.count_model_ids || []).slice(0, 3).map((modelId) => {
                                  const countBadge = formatModelCountBadge(plan.count_model_amounts?.[modelId]);
                                  return (
                                    <span key={modelId} className="tke-coupon-model-tag">
                                      <span>{modelId}</span>
                                      {countBadge && <span className="tke-coupon-model-zhe">{countBadge}</span>}
                                    </span>
                                  );
                                })}
                                {(plan.count_model_ids || []).length > 3 && (
                                  <Tooltip
                                    title={(plan.count_model_ids || [])
                                      .map((m) => {
                                        const countBadge = formatModelCountBadge(plan.count_model_amounts?.[m]);
                                        return countBadge ? `${m} (${countBadge})` : m;
                                      })
                                      .join(listSep)}
                                  >
                                    <span className="tke-coupon-model-tag is-more">{t('storefront.more_models_count', { count: (plan.count_model_ids || []).length - 3 })}</span>
                                  </Tooltip>
                                )}
                              </div>
                            )}
                          </div>
                        )}

                        {extras.length > 0 && (
                          <ul className="tke-coupon-benefits">
                            {extras.map((line) => (
                              <li key={line}>
                                <CheckCircleFilled />
                                <span>{line}</span>
                              </li>
                            ))}
                          </ul>
                        )}
                      </div>

                      <div className="tke-coupon-footer">
                        <span className="tke-coupon-limit">{limitText}</span>
                        <Button
                          type="primary"
                          className="tke-coupon-buy-btn"
                          loading={buyingId === plan.id}
                          disabled={plan.action !== 'buy' || (buyingId !== null && buyingId !== plan.id)}
                          onClick={() => open(plan)}
                        >
                          {buyLabel(plan, t)}
                        </Button>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          ) : (
            <div className="credits-note">{t('storefront.empty_coupon_packs')}</div>
          )}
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

export default TkeCouponOffersPage;
