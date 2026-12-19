/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Button,
  Modal,
  Popover,
  Typography,
  message,
} from 'antd';
import {
  GiftOutlined,
  WalletOutlined,
  AppstoreOutlined,
  CheckOutlined,
  CloseOutlined,
  CopyOutlined,
  InfoCircleOutlined,
  CrownOutlined,
  SearchOutlined,
  ThunderboltOutlined,
  HistoryOutlined,
  CloudOutlined,
  TagOutlined,
} from '@ant-design/icons';
import { useNavigate, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import request from '../../utils/request';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { isSiteMaintenanceMode } from '../../utils/siteMode';
import { fetchActivePlugins } from '../../utils/activePlugins';
import { formatApiDateTime } from '../../utils/timedisplay';
import { formatCreditMoney } from './money';
import { couponCampaignPath, offerReturnState } from './storefront/path';
import PageHeader from '../../components/PageHeader';
import './couponRecords.css';

type Credit = {
  id: number;
  plan_name: string;
  voucher_type?: 'amount' | 'count' | string;
  face_value: number;
  worth_value?: number;
  credit_discount?: number;
  model_discounts?: Record<string, number>;
  total_unlimited?: number;
  model_counts?: Record<string, number>;
  model_remaining?: Record<string, number>;
  remaining: number;
  model_ids: string[];
  expires_at: string | null;
  status: string;
  created_at: string;
  updated_at?: string | null;
  offer_kind?: string;
  plan_id?: number;
  billing_cycle?: string;
};

type SpaceGrant = {
  id: number;
  plan_name: string;
  space_mb: number;
  expires_at: string | null;
  status: string;
  created_at: string;
  updated_at?: string | null;
  offer_kind?: string;
  plan_id?: number;
  billing_cycle?: string;
  order_no?: string;
};

type MemberSub = {
  plan_id: number;
  name: string;
  status: string;
  expires_at: string | null;
  billing_cycle: string;
  renew_cycle: string;
  renew_state: string;
  content_changed?: boolean;
  credit_remaining: number;
  credit_face: number;
  credit_worth?: number;
  credit_discount?: number;
  model_discounts?: Record<string, number>;
  models: string[];
  count_remaining?: number;
  count_face?: number;
  count_total_unlimited?: number;
  count_model_counts?: Record<string, number>;
  count_model_amounts?: Record<string, number>;
  count_model_remaining?: Record<string, number>;
  count_models?: string[];
  space_mb: number;
  next_space_mb?: number | null;
  next_space_at?: string | null;
  next_credit_face?: number | null;
  next_credit_at?: string | null;
  next_count_face?: number | null;
  next_count_at?: string | null;
};

type Voucher = {
  id: number;
  name: string;
  description?: string;
  face_value: number;
  worth_value?: number;
  credit_discount?: number;
  model_discounts?: Record<string, number>;
  total_unlimited?: number;
  model_counts?: Record<string, number>;
  model_remaining?: Record<string, number>;
  system_amount?: number;
  gift_amount?: number;
  remaining: number;
  allowed_models: string[];
  expires_at: string | null;
  redeemed_at: string;
  status: string;
  code?: string;
  source?: 'redeem' | 'balance' | 'playground_space';
  voucher_type?: 'amount' | 'count' | string;
  space_mb?: number;
  updated_at?: string | null;
};

type CardRow = {
  key: string;
  source: 'subscription' | 'pack' | 'redeem' | 'balance' | 'playground_space';
  card_type?: 'credit' | 'space';
  voucher_type?: 'amount' | 'count' | string;
  name: string;
  description?: string;
  face_value: number;
  worth_value?: number;
  credit_discount?: number;
  model_discounts?: Record<string, number>;
  total_unlimited?: number;
  model_counts?: Record<string, number>;
  model_remaining?: Record<string, number>;
  system_amount?: number;
  gift_amount?: number;
  remaining: number;
  models: string[];
  expires_at: string | null;
  status: string;
  created_at: string;
  updated_at?: string | null;
  serial?: string;
  plan_id?: number;
  billing_cycle?: string;
  space_mb?: number;
};

const THREE_DAYS_MS = 3 * 24 * 60 * 60 * 1000;

function isCardActive(card: CardRow, nowMs: number = Date.now()): boolean {
  if (card.status !== 'active') return false;
  if (card.expires_at) {
    const exp = new Date(card.expires_at).getTime();
    if (!isNaN(exp) && exp <= nowMs) {
      return false;
    }
  }
  return true;
}

function isCardRecentExpiredOrExhausted(card: CardRow, nowMs: number = Date.now()): boolean {
  // 1. 已失效判定（status 为 expired/voided/returned，或 status 为 active 但实际 expires_at 已超时）
  const isExpired =
    card.status === 'expired' ||
    card.status === 'voided' ||
    card.status === 'returned' ||
    (card.status === 'active' && !!card.expires_at && new Date(card.expires_at).getTime() <= nowMs);

  if (isExpired) {
    if (card.expires_at) {
      const exp = new Date(card.expires_at).getTime();
      if (!isNaN(exp) && exp <= nowMs && nowMs - exp <= THREE_DAYS_MS) {
        return true;
      }
    }
    const rec = card.updated_at ? new Date(card.updated_at).getTime() : new Date(card.created_at).getTime();
    if (!isNaN(rec) && nowMs - rec >= 0 && nowMs - rec <= THREE_DAYS_MS) {
      return true;
    }
  }

  // 2. 已耗尽判定（status 为 exhausted 或 credited）
  const isExhausted = card.status === 'exhausted' || card.status === 'credited';
  if (isExhausted) {
    const rec = card.updated_at ? new Date(card.updated_at).getTime() : new Date(card.created_at).getTime();
    if (!isNaN(rec) && nowMs - rec >= 0 && nowMs - rec <= THREE_DAYS_MS) {
      return true;
    }
    if (card.expires_at) {
      const exp = new Date(card.expires_at).getTime();
      if (!isNaN(exp) && exp <= nowMs && nowMs - exp <= THREE_DAYS_MS) {
        return true;
      }
    }
  }

  return false;
}

function membershipVisible(plugin: any, user: { role?: string; user_group?: string; level_id?: number | string | null } | null) {
  if (!plugin) return false;
  if (plugin.allowed_levels === 'all' || user?.role === 'admin') return true;
  const allowed = String(plugin.allowed_levels || '').split(',');
  const userGroup = user?.user_group || '';
  const levelId = user?.level_id != null ? String(user.level_id) : '';
  return allowed.includes(userGroup) || (levelId !== '' && allowed.includes(levelId));
}

/**
 * 卡券明细行卡片组件（统一遵循站点左侧栏灰度与 shadcn 字号规范）
 */
const formatDiscountRate = (d: number | undefined, t: (key: string, opts?: any) => string): string | null => {
  const n = Number(d);
  if (!Number.isFinite(n) || n <= 0 || n >= 1) return null;
  return t('coupon_records.discount_off', { zhe: Number((n * 10).toFixed(2)), pct: Number(((1 - n) * 100).toFixed(1)) });
};

const formatModelWithDiscount = (
  model: string,
  modelDiscounts: Record<string, number> | undefined,
  creditDiscount: number | undefined,
  t: (key: string, opts?: any) => string,
): string => {
  const rate = formatDiscountRate(modelDiscounts?.[model], t) || formatDiscountRate(creditDiscount, t);
  return rate ? `${model} (${rate})` : model;
};

const formatModelWithCount = (
  model: string,
  modelCounts: Record<string, number> | undefined,
  modelRemaining: Record<string, number> | undefined,
  t: (key: string, opts?: any) => string,
): string => {
  const cap = modelCounts?.[model];
  if (cap != null && cap > 0) {
    const rem = modelRemaining?.[model] != null ? Math.max(0, Math.round(modelRemaining[model])) : Math.round(cap);
    return `${model} (${rem}/${Math.round(cap)} ${t('redemptions.times_unit')})`;
  }
  return model;
};

const CouponCard: React.FC<{
  card: CardRow;
  symbol: string;
  onNavigateWallet: () => void;
}> = ({ card, symbol, onNavigateWallet }) => {
  const { t } = useTranslation();
  const isBalance = card.source === 'balance';
  const isSubscription = card.source === 'subscription';
  const isPack = card.source === 'pack';
  const isSpace = card.card_type === 'space';
  const isCountVoucher = card.voucher_type === 'count';

  // 状态判定：active(可用/生效中)，credited(已入账至钱包，视为已使用/已失效)
  const isCredited = card.status === 'credited';
  const isExpiredByTime = !!card.expires_at && new Date(card.expires_at).getTime() <= Date.now();
  const isActive = card.status === 'active' && !isExpiredByTime;
  const isVoidedOrReturned = card.status === 'voided' || card.status === 'returned';
  const isRecentlyInactive = !isActive && isCardRecentExpiredOrExhausted(card);

  // 剩余百分比（空血条判定：余额券已全额划转进钱包、退还作废、已耗尽、已过期等均为空血条 0%）
  const percentRemaining = (() => {
    if (isBalance || isVoidedOrReturned || card.status === 'exhausted' || card.status === 'expired' || !isActive) {
      return 0;
    }
    if (card.face_value > 0) {
      return Math.min(100, Math.max(0, Math.round((card.remaining / card.face_value) * 100)));
    }
    return 0;
  })();

  const isExpiringSoon = (() => {
    if (!card.expires_at || !isActive) return false;
    const diff = new Date(card.expires_at).getTime() - Date.now();
    return diff > 0 && diff <= 3 * 24 * 3600 * 1000;
  })();

  const sourceMeta = (() => {
    const iconCls = 'text-[12px] opacity-80';
    if (isSpace) {
      return card.source === 'playground_space'
        ? { label: t('coupon_records.source_creative_space'), icon: <CloudOutlined className={iconCls} /> }
        : { label: t('coupon_records.source_storage_pack'), icon: <CloudOutlined className={iconCls} /> };
    }
    if (isBalance) return { label: t('coupon_records.source_balance_voucher'), icon: <WalletOutlined className={iconCls} /> };
    if (isSubscription) return { label: t('coupon_records.source_membership'), icon: <CrownOutlined className={iconCls} /> };
    if (isPack) return { label: t('coupon_records.source_fuel_pack'), icon: <ThunderboltOutlined className={iconCls} /> };
    if (isCountVoucher) return { label: t('coupon_records.source_model_voucher_count'), icon: <GiftOutlined className={iconCls} /> };
    return { label: t('coupon_records.source_model_voucher'), icon: <GiftOutlined className={iconCls} /> };
  })();

  return (
    <div
      className={`cr-row py-2.5 px-3.5 sm:py-2.5 sm:px-4 flex flex-col lg:flex-row lg:items-center justify-between gap-2 select-none ${
        isActive ? 'cr-row--active' : 'cr-row--inactive'
      }`}
    >
      {/* 1. 左侧主要信息区：来源药丸、名称、状态胶囊、卡号/订单号、模型/空间范围、有效期限 */}
      <div className="space-y-0.5 flex-1 min-w-0">
        <div className="flex items-center gap-2 flex-wrap">
          <span className="cr-hint inline-flex items-center gap-1.5 font-medium">
            {sourceMeta.icon}
            <span>{sourceMeta.label}</span>
          </span>

          <span className="cr-item-title truncate">
            {card.name}
          </span>

          {isCredited ? (
            <span className="cr-badge cr-badge--muted">
              <span className="cr-badge-dot cr-badge-dot--muted" />
              {t('coupon_records.status_credited')}
            </span>
          ) : isActive ? (
            <span className="cr-badge cr-badge--active">
              <span className="cr-badge-dot cr-badge-dot--active" />
              {t('coupon_records.status_active')}
            </span>
          ) : (
            <span className="cr-badge cr-badge--muted">
              <span className="cr-badge-dot cr-badge-dot--muted" />
              {card.status === 'exhausted'
                ? t('coupon_records.status_exhausted')
                : card.status === 'returned'
                ? t('coupon_records.status_returned')
                : isVoidedOrReturned
                ? (card.source === 'playground_space'
                  ? t('coupon_records.status_revoked')
                  : t('coupon_records.status_voided'))
                : t('coupon_records.status_expired')}
            </span>
          )}

          {isRecentlyInactive && (
            <span className="cr-badge cr-badge--muted">
              {t('coupon_records.past_3_days_tag')}
            </span>
          )}

          {isExpiringSoon && (
            <span className="cr-badge cr-badge--warn">
              {t('coupon_records.expiring_soon_tag')}
            </span>
          )}
        </div>

        {card.description && card.description.trim() && (
          <div className="cr-desc break-words">
            {card.description.trim()}
          </div>
        )}

        {/* 辅助属性行 1：卡号（普通卡券展示卡号，空间加油包不展示订单号）、适用范围/模型 */}
        <div className="cr-hint flex flex-wrap items-center gap-x-3.5 gap-y-0.5">
          {(!isSpace || card.source === 'playground_space') && card.serial && (
            <div className="flex items-center gap-1">
              <span>{t('coupon_records.code_label')}</span>
              <Typography.Text
                copyable={{
                  text: card.serial,
                  icon: [
                    <CopyOutlined key="copy" className="cr-copy-icon" />,
                    <CheckOutlined key="copied" className="text-[12px] text-emerald-500 dark:text-emerald-400" />,
                  ],
                }}
                style={{ color: 'inherit', fontSize: 12 }}
                className="tracking-wider cr-hint-strong"
              >
                {card.serial.length > 16 ? `${card.serial.slice(0, 6)}••••${card.serial.slice(-4)}` : card.serial}
              </Typography.Text>
            </div>
          )}

          {isSpace ? (
            <div className="flex items-center gap-1">
              <span>{t('coupon_records.scope_label')}</span>
              <span className="cr-hint-strong">{t('coupon_records.creative_center_storage')}</span>
            </div>
          ) : card.models && card.models.length > 0 ? (
            <div className="flex items-center gap-1">
              <span>{t('coupon_records.models_label')}</span>
              {isCountVoucher && card.total_unlimited === 1 && (
                <span className="cr-chip py-0 px-1.5">
                  {t('coupon_records.unlimited_total_count_tag', { defaultValue: '独立计次' })}
                </span>
              )}
              <Popover
                classNames={{ container: 'cr-popover-surface' }}
                title={<span className="cr-item-title">{t('coupon_records.applicable_models_title')}</span>}
                content={
                  <div className="max-w-xs max-h-48 overflow-y-auto flex flex-wrap gap-1.5 p-1">
                    {card.models.map((m) => (
                      <span key={m} className="cr-chip">
                        {isCountVoucher
                          ? formatModelWithCount(m, card.model_counts, card.model_remaining, t)
                          : formatModelWithDiscount(m, card.model_discounts, card.credit_discount, t)}
                      </span>
                    ))}
                  </div>
                }
              >
                <span className="cr-hint-link">
                  {card.models.length <= 2
                    ? card.models
                        .map((m) =>
                          isCountVoucher
                            ? formatModelWithCount(m, card.model_counts, card.model_remaining, t)
                            : formatModelWithDiscount(m, card.model_discounts, card.credit_discount, t),
                        )
                        .join(', ')
                    : `${
                        isCountVoucher
                          ? formatModelWithCount(card.models[0], card.model_counts, card.model_remaining, t)
                          : formatModelWithDiscount(card.models[0], card.model_discounts, card.credit_discount, t)
                      } +${card.models.length - 1}`}
                </span>
              </Popover>
            </div>
          ) : (
            <div className="flex items-center gap-1">
              <span>{t('coupon_records.models_label')}</span>
              <span className="cr-hint-strong">{t('coupon_records.all_models')}</span>
            </div>
          )}

          {!isSpace && !isBalance && (!card.models || card.models.length === 0) && card.credit_discount != null && card.credit_discount > 0 && card.credit_discount < 1 && (
            <div className="flex items-center gap-1">
              <span>{t('coupon_records.discount_label')}</span>
              <span className="cr-hint-strong">
                {formatDiscountRate(card.credit_discount, t)}
              </span>
            </div>
          )}
        </div>

        {/* 辅助属性行 2：时间信息（独立换行：发放时间排前面，有效期排后面，时间文字大小规格完全一致） */}
        <div className="cr-hint flex flex-wrap items-center gap-x-3.5 gap-y-0.5">
          <div className="flex items-center gap-1">
            <span>{t('coupon_records.issued_label')}</span>
            <span className="tabular-nums">{formatApiDateTime(card.created_at, 'YYYY-MM-DD')}</span>
          </div>

          <div className="flex items-center gap-1">
            <span>{isBalance ? t('coupon_records.redeemed_time_label') : t('coupon_records.expires_label')}</span>
            <span className={`tabular-nums ${isExpiringSoon ? 'text-amber-600 dark:text-amber-400 font-medium' : ''}`}>
              {card.expires_at
                ? formatApiDateTime(card.expires_at, 'YYYY-MM-DD HH:mm')
                : isBalance
                ? formatApiDateTime(card.created_at, 'YYYY-MM-DD HH:mm')
                : t('coupon_records.permanent')}
            </span>
          </div>
        </div>
      </div>

      {/* 2. 右侧额度/空间数据区与进度条 */}
      <div className="cr-divider-top cr-coupon-quota-col shrink-0 flex flex-col justify-center min-w-[200px] sm:min-w-[260px] pt-1.5 lg:pt-0">
        <div className="flex items-baseline justify-between gap-3 mb-1">
          {/* 面值 / 扩容量 / 总次数 */}
          <div className="cr-hint flex items-baseline gap-1 flex-wrap">
            <span>
              {isSpace ? t('coupon_records.storage_label') : isCountVoucher ? t('coupon_records.count_value_label') : t('coupon_records.value_label')}
            </span>
            <span className={`tabular-nums ${!isActive ? '' : 'cr-hint-strong'}`}>
              {isSpace
                ? `+${card.space_mb || 0} MB`
                : isCountVoucher
                ? `${Math.round(card.face_value)} ${t('redemptions.times_unit')}`
                : formatCreditMoney(symbol, card.face_value)}
            </span>
            {!isSpace && !isCountVoucher && (card.worth_value || 0) > card.face_value && (
              <span className="cr-hint">
                {t('coupon_records.worth_paren', { amount: formatCreditMoney(symbol, card.worth_value || 0) })}
              </span>
            )}
          </div>

          <div className="cr-hint text-right">
            {isVoidedOrReturned ? (
              <span className="font-medium">
                {card.status === 'returned' ? t('coupon_records.status_returned') : t('coupon_records.status_voided')}
              </span>
            ) : isSpace ? (
              !isActive && (
                <span className="font-medium">
                  {card.status === 'expired' ? t('coupon_records.status_expired_time') : t('coupon_records.status_inactive')}
                </span>
              )
            ) : isBalance ? (
              <span className="cr-hint-strong inline-flex items-center gap-1">
                <span>{t('coupon_records.credited_to_wallet')}</span>
                <Popover
                  classNames={{ container: 'cr-popover-surface' }}
                  title={<span className="cr-item-title">{t('coupon_records.balance_voucher_details_title')}</span>}
                  content={
                    <div className="max-w-xs space-y-2 py-1">
                      <div className="cr-desc" style={{ color: 'var(--cr-text-secondary)' }}>
                        {(() => {
                          const sysAmt = Number(card.system_amount || 0);
                          const giftAmt = Number(card.gift_amount || 0);
                          if (sysAmt > 0 && giftAmt > 0) {
                            return t('coupon_records.balance_desc_both', {
                              sys: formatCreditMoney(symbol, sysAmt),
                              gift: formatCreditMoney(symbol, giftAmt),
                            });
                          }
                          if (giftAmt > 0) {
                            return t('coupon_records.balance_desc_gift', {
                              gift: formatCreditMoney(symbol, giftAmt),
                            });
                          }
                          return t('coupon_records.balance_desc_sys', {
                            amount: formatCreditMoney(symbol, card.face_value),
                          });
                        })()}
                      </div>
                      <div className="cr-hint">{t('coupon_records.balance_desc_auto_deduct')}</div>
                      <button type="button" className="cr-btn-secondary" onClick={onNavigateWallet}>
                        {t('coupon_records.view_wallet_ledger')}
                      </button>
                    </div>
                  }
                >
                  <InfoCircleOutlined className="cursor-pointer opacity-70 hover:opacity-100 transition-opacity text-[12px]" />
                </Popover>
              </span>
            ) : card.status === 'exhausted' ? (
              <span className="font-medium">{t('coupon_records.status_exhausted')}</span>
            ) : card.status === 'expired' ? (
              <span className="font-medium">{t('coupon_records.status_expired_time')}</span>
            ) : (
              /* 剩余可用金额或次数 */
              <div className="flex items-baseline gap-1">
                <span className="cr-hint">{t('coupon_records.rem_label')}</span>
                <span className="cr-rem-value">
                  {isCountVoucher
                    ? `${Math.round(card.remaining)} ${t('redemptions.times_unit')}`
                    : formatCreditMoney(symbol, card.remaining)}
                </span>
              </div>
            )}
          </div>
        </div>

        {/* 面值/扩容量进度条（shadcn 4px 纤细单色高对比进度条） */}
        <div className="cr-progress-track cr-progress-track--item">
          {isSpace ? (
            isActive && (
              <div
                className="cr-progress-fill"
                style={{ width: '100%' }}
              />
            )
          ) : (
            percentRemaining > 0 && (
              <div
                className="cr-progress-fill"
                style={{ width: `${percentRemaining}%` }}
              />
            )
          )}
        </div>
      </div>
    </div>
  );
};

const CouponRecords: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const location = useLocation();
  const { user } = useAuthStore();
  const { settings } = useSettingsStore();
  const symbol = settings?.currency?.currency_symbol || '$';

  const [membershipOn, setMembershipOn] = useState(false);
  const [credits, setCredits] = useState<Credit[]>([]);
  const [memberPlans, setMemberPlans] = useState<MemberSub[] | null>(null);
  const [spaceGrants, setSpaceGrants] = useState<SpaceGrant[]>([]);
  const [vouchers, setVouchers] = useState<Voucher[]>([]);
  const [walletBalance, setWalletBalance] = useState<number | null>(null);

  // 筛选与视图状态 (默认展示“可用/已入账”分类，默认包含近3天失效/耗尽卡券)
  const [search, setSearch] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | 'active' | 'exhausted' | 'expired'>('active');
  const [includeRecentInactive, setIncludeRecentInactive] = useState(true);
  const [sourceFilter, setSourceFilter] = useState<'all' | 'pack' | 'space' | 'redeem' | 'count' | 'balance'>('all');

  // 新增：规则说明弹窗状态
  const [learnMoreOpen, setLearnMoreOpen] = useState(false);
  // 新增：首选生效营销活动
  const [activeCampaign, setActiveCampaign] = useState<{ id: number; route_key?: string; template_key?: string } | null>(null);
  const [modelNameMap, setModelNameMap] = useState<Record<string, string>>({});

  // 兑换功能状态（支持弹窗与页面内联快速兑换）
  const [redeemModalOpen, setRedeemModalOpen] = useState(false);
  const [redeemCode, setRedeemCode] = useState('');
  const [redeeming, setRedeeming] = useState(false);
  const [redeemCooldown, setRedeemCooldown] = useState(0);
  const [redeemFeedback, setRedeemFeedback] = useState<{ type: 'success' | 'error' | 'warning'; text: string } | null>(null);
  const redeemLockRef = useRef(false);
  const redeemInputRef = useRef<HTMLInputElement>(null);
  const redemptionEnabled = settings?.marketing?.enable_redemption !== false;

  useEffect(() => {
    if (redeemCooldown <= 0) return;
    const timer = setTimeout(() => setRedeemCooldown((s) => s - 1), 1000);
    return () => clearTimeout(timer);
  }, [redeemCooldown]);

  const loadData = useCallback(async () => {
    try {
      const plugins = await fetchActivePlugins().catch(() => null);
      const matched = (plugins?.active_plugins || []).find((p: any) => p.name === 'marketing_membership');
      const pluginOn = !!matched;
      setMembershipOn(membershipVisible(matched, user));

      const tasks: Promise<void>[] = [
        // 拉取兑换卡券（包含模型卡券与余额卡券）
        (request.get('/user/model-vouchers', { skipErrorHandler: true } as any) as Promise<Voucher[]>)
          .then((rows) => setVouchers(Array.isArray(rows) ? rows : []))
          .catch(() => setVouchers([])),
        // 拉取钱包实时余额
        (request.get('/user/wallet', { skipErrorHandler: true } as any) as Promise<any>)
          .then((res) => {
            if (res?.balance != null) setWalletBalance(Number(res.balance));
          })
          .catch(() => {}),
        // 拉取用户端公开模型广场列表以将当前可见 MID/Model ID 映射为模型名称（不与管理后台 /models 共用）
        (request.get('/marketplace/public', { skipErrorHandler: true } as any) as Promise<{ models?: Array<{ mid?: string; model_id?: string; name?: string }> }>)
          .then((res) => {
            const map: Record<string, string> = {};
            (res?.models || []).forEach((item) => {
              const displayName = (item.name || '').trim() || (item.model_id || '').trim();
              if (!displayName) return;
              const mid = (item.mid || '').trim();
              const modelId = (item.model_id || '').trim();
              if (mid && !map[mid]) map[mid] = displayName;
              if (modelId && !map[modelId]) map[modelId] = displayName;
            });
            setModelNameMap(map);
          })
          .catch(() => {}),
      ];

      if (pluginOn) {
        tasks.push(
          (request.get('/plugins/marketing_membership/records', { skipErrorHandler: true } as any) as Promise<any>)
            .then((res) => {
              setCredits(res?.credits || []);
              setSpaceGrants(res?.space_grants || []);
              setMemberPlans(Array.isArray(res?.subscriptions) ? res.subscriptions : null);
            })
            .catch(() => {
              setCredits([]);
              setSpaceGrants([]);
              setMemberPlans(null);
            }),
        );
        tasks.push(
          (request.get('/plugins/marketing_membership/placements/console_nav_coupon', { skipErrorHandler: true } as any) as Promise<any>)
            .then((res) => {
              const list = Array.isArray(res?.campaigns) ? res.campaigns : (res?.campaign ? [res.campaign] : []);
              const first = list.find((row: any) => row?.id && (row?.plans || []).length > 0) || list.find((row: any) => row?.id);
              if (first?.id) {
                setActiveCampaign({ id: first.id, route_key: first.route_key, template_key: first.template_key });
              }
            })
            .catch(() => {}),
        );
      } else {
        setCredits([]);
        setSpaceGrants([]);
      }

      await Promise.all(tasks);
    } finally {
      // noop
    }
  }, [user]);

  useEffect(() => {
    loadData();
  }, [loadData]);

  // 合并购买与兑换的全部卡券（包含余额卡券、专属模型卡券、创作中心空间加油包与会员订阅）
  const resolveModelsList = useCallback(
    (list?: string[]) =>
      Array.from(
        new Set(
          (list || [])
            .map((m) => m.trim())
            .filter(Boolean)
            .map((m) => modelNameMap[m] || m),
        ),
      ),
    [modelNameMap],
  );

  const resolveModelDiscounts = useCallback(
    (raw?: Record<string, number>) => {
      if (!raw) return undefined;
      const out: Record<string, number> = {};
      Object.entries(raw).forEach(([k, v]) => {
        const trimmed = k.trim();
        const num = Number(v);
        if (!trimmed || !Number.isFinite(num) || num <= 0 || num >= 1) return;
        const key = modelNameMap[trimmed] || trimmed;
        if (out[key] === undefined || num < out[key]) {
          out[key] = num;
        }
      });
      return out;
    },
    [modelNameMap],
  );

  const resolveModelCountMap = useCallback(
    (raw?: Record<string, number>) => {
      if (!raw) return undefined;
      const out: Record<string, number> = {};
      Object.entries(raw).forEach(([k, v]) => {
        const trimmed = k.trim();
        const num = Math.round(Number(v));
        if (!trimmed || !Number.isFinite(num) || num < 0) return;
        const key = modelNameMap[trimmed] || trimmed;
        if (out[key] === undefined || num > out[key]) {
          out[key] = num;
        }
      });
      return Object.keys(out).length > 0 ? out : undefined;
    },
    [modelNameMap],
  );

  const cards = useMemo<CardRow[]>(() => {
    const purchased: CardRow[] = credits.map((row) => {
      const isSub = row.offer_kind === 'subscription' || (!row.offer_kind && /订阅|subscription|包月|包季|包年|month|year/i.test(row.plan_name));
      return {
        key: `purchase-${row.id}`,
        source: isSub ? 'subscription' : 'pack',
        card_type: 'credit',
        voucher_type: row.voucher_type || 'amount',
        name: row.plan_name,
        face_value: row.face_value,
        worth_value: row.worth_value,
        credit_discount: row.credit_discount,
        model_discounts: resolveModelDiscounts(row.model_discounts),
        total_unlimited: row.total_unlimited,
        model_counts: resolveModelCountMap(row.model_counts),
        model_remaining: resolveModelCountMap(row.model_remaining),
        remaining: row.remaining,
        models: resolveModelsList(row.model_ids),
        expires_at: row.expires_at,
        status: row.status,
        created_at: row.created_at,
        updated_at: row.updated_at || row.created_at,
        plan_id: row.plan_id,
        billing_cycle: row.billing_cycle,
      };
    });

    const spaces: CardRow[] = [];
    spaceGrants.forEach((row) => {
      const isSub = row.offer_kind === 'subscription' || (!row.offer_kind && /订阅|subscription|包月|包季|包年|month|year/i.test(row.plan_name));
      if (isSub) {
        const matched = purchased.find((p) => p.source === 'subscription' && p.plan_id === row.plan_id);
        if (matched) {
          matched.space_mb = (matched.space_mb || 0) + row.space_mb;
          return;
        }
      }
      spaces.push({
        key: `space-${row.id}`,
        source: isSub ? 'subscription' : 'pack',
        card_type: 'space',
        name: row.plan_name,
        face_value: 0,
        remaining: 0,
        space_mb: row.space_mb,
        models: [],
        expires_at: row.expires_at,
        status: row.status,
        created_at: row.created_at,
        updated_at: row.updated_at || row.created_at,
        serial: row.order_no || '',
        plan_id: row.plan_id,
        billing_cycle: row.billing_cycle,
      });
    });

    const redeemed: CardRow[] = vouchers.map((row) => {
      if (row.source === 'playground_space') {
        return {
          key: `playground-space-${row.id}`,
          source: 'playground_space',
          card_type: 'space',
          name: row.name || t('coupon_records.default_space_redeem_name'),
          description: row.description || '',
          face_value: 0,
          remaining: 0,
          space_mb: row.space_mb || 0,
          models: [],
          expires_at: row.expires_at,
          status: row.status,
          created_at: row.redeemed_at,
          updated_at: row.updated_at || row.redeemed_at,
          serial: row.code || '',
        };
      }
      const isBalance = row.source === 'balance';
      const isCount = row.voucher_type === 'count';
      return {
        key: `${row.source || 'redeem'}-${row.id}`,
        source: isBalance ? 'balance' : 'redeem',
        card_type: 'credit',
        voucher_type: row.voucher_type || 'amount',
        name: row.name || (isBalance ? t('coupon_records.default_balance_voucher_name') : isCount ? t('coupon_records.source_model_voucher_count') : t('coupon_records.default_model_voucher_name')),
        description: row.description || '',
        face_value: row.face_value,
        worth_value: row.worth_value,
        credit_discount: row.credit_discount,
        model_discounts: resolveModelDiscounts(row.model_discounts),
        total_unlimited: row.total_unlimited,
        model_counts: resolveModelCountMap(row.model_counts),
        model_remaining: resolveModelCountMap(row.model_remaining),
        system_amount: row.system_amount,
        gift_amount: row.gift_amount,
        remaining: row.remaining,
        models: resolveModelsList(row.allowed_models),
        expires_at: row.expires_at,
        status: row.status,
        created_at: row.redeemed_at,
        updated_at: row.updated_at || row.redeemed_at,
        serial: row.code || '',
      };
    });

    return [...purchased, ...spaces, ...redeemed].sort((a, b) => String(b.created_at).localeCompare(String(a.created_at)));
  }, [credits, spaceGrants, vouchers, t, resolveModelsList, resolveModelDiscounts, resolveModelCountMap]);

  // 会员订阅列表（置于顶部“订阅方案”直接列表展示）
  const memberSubscriptions = useMemo(() => {
    if (memberPlans) {
      return memberPlans.map((sub) => ({
        ...sub,
        model_discounts: resolveModelDiscounts(sub.model_discounts),
        models: resolveModelsList(sub.models),
        count_model_counts: resolveModelCountMap(sub.count_model_counts || sub.count_model_amounts),
        count_model_remaining: resolveModelCountMap(sub.count_model_remaining),
        count_models: resolveModelsList(sub.count_models),
      }));
    }
    return cards
      .filter((c) => c.source === 'subscription')
      .map((card): MemberSub => {
        const isCount = card.voucher_type === 'count';
        return {
          plan_id: card.plan_id || 0,
          name: card.name,
          status: card.status === 'active' || card.status === 'credited' ? 'active' : 'expired',
          expires_at: card.expires_at,
          billing_cycle: card.billing_cycle || 'month',
          renew_cycle: card.billing_cycle || 'month',
          renew_state: 'renew',
          credit_remaining: isCount ? 0 : card.remaining,
          credit_face: isCount ? 0 : card.face_value,
          credit_worth: isCount ? 0 : card.worth_value,
          credit_discount: card.credit_discount,
          model_discounts: isCount ? undefined : card.model_discounts,
          models: isCount ? [] : card.models,
          count_remaining: isCount ? card.remaining : 0,
          count_face: isCount ? card.face_value : 0,
          count_total_unlimited: isCount ? card.total_unlimited : 0,
          count_model_counts: isCount ? card.model_counts : undefined,
          count_model_remaining: isCount ? card.model_remaining : undefined,
          count_models: isCount ? card.models : [],
          space_mb: card.space_mb || 0,
        };
      });
  }, [cards, memberPlans, resolveModelsList, resolveModelDiscounts, resolveModelCountMap]);

  // 卡券与加油包明细列表（排除会员订阅，在下方卡券明细中展示）
  const couponCards = useMemo(() => {
    return cards.filter((c) => c.source !== 'subscription');
  }, [cards]);

  // 统计指标（全局可用卡券与特权统计，严格排除已充入钱包的余额券、存储空间扩容券以及已失效/已用完的卡券）
  const activeCards = useMemo(
    () => cards.filter((c) => isCardActive(c) && c.source !== 'balance' && c.card_type !== 'space' && (c.remaining || 0) > 0),
    [cards],
  );

  // 卡券明细区专用状态统计（排除会员订阅；已使用兑换的余额卡券归入已耗尽）
  const couponActiveCards = useMemo(() => couponCards.filter((c) => isCardActive(c)), [couponCards]);
  const couponExhaustedCards = useMemo(() => couponCards.filter((c) => c.status === 'exhausted' || c.status === 'credited'), [couponCards]);
  const couponExpiredCards = useMemo(
    () => couponCards.filter((c) => c.status === 'expired' || c.status === 'voided' || c.status === 'returned' || (c.expires_at && new Date(c.expires_at).getTime() <= Date.now())),
    [couponCards],
  );
  const recentInactiveCount = useMemo(() => {
    return couponCards.filter((c) => !isCardActive(c) && isCardRecentExpiredOrExhausted(c)).length;
  }, [couponCards]);

  // 卡券明细区来源分类计数（加油包、空间券、专属模型面额券、模型按次券、余额券）
  const sourceCounts = useMemo(() => {
    let pack = 0;
    let space = 0;
    let redeem = 0;
    let count = 0;
    let balance = 0;
    couponCards.forEach((c) => {
      if (c.card_type === 'space') {
        space++;
        if (c.source === 'pack') pack++;
      } else if (c.source === 'pack') {
        pack++;
        if (c.voucher_type === 'count') count++;
      } else if (c.source === 'redeem') {
        if (c.voucher_type === 'count') count++;
        else redeem++;
      } else if (c.source === 'balance') {
        balance++;
      }
    });
    return { pack, space, redeem, count, balance };
  }, [couponCards]);

  // 可用模型卡券剩余额度（仅统计面额类卡券，排除按次卡券）
  const totalModelRemaining = useMemo(() => {
    return activeCards.reduce((acc, c) => (c.voucher_type === 'count' ? acc : acc + (c.remaining || 0)), 0);
  }, [activeCards]);

  // 当前有效可用卡券总额度（仅统计当前可正常使用的专属模型面额券、加油包与订阅；失效或用完的卡券自动从总额度中扣除）
  const totalFaceValue = useMemo(() => {
    return activeCards.reduce((acc, c) => (c.voucher_type === 'count' ? acc : acc + (c.face_value || 0)), 0);
  }, [activeCards]);

  // 可用模型按次卡券剩余次数与总次数统计
  const totalCountRemaining = useMemo(() => {
    return activeCards.reduce((acc, c) => (c.voucher_type === 'count' ? acc + Math.round(c.remaining || 0) : acc), 0);
  }, [activeCards]);

  const totalCountFaceValue = useMemo(() => {
    return activeCards.reduce((acc, c) => (c.voucher_type === 'count' ? acc + Math.round(c.face_value || 0) : acc), 0);
  }, [activeCards]);

  const countCreditsPercent = useMemo(() => {
    if (totalCountFaceValue > 0) {
      return Math.min(100, Math.max(0, Math.round((totalCountRemaining / totalCountFaceValue) * 100)));
    }
    return 0;
  }, [totalCountFaceValue, totalCountRemaining]);

  const activeCountCoveredModels = useMemo(() => {
    const set = new Set<string>();
    let hasAllModels = false;
    activeCards.forEach((c) => {
      if (c.voucher_type !== 'count' || (c.remaining || 0) <= 0) return;
      const list = (c.models || []).map((m) => m.trim()).filter(Boolean);
      if (list.length === 0) {
        hasAllModels = true;
      } else {
        list.forEach((m) => {
          const limit = c.model_counts?.[m];
          if (limit !== undefined && limit > 0) {
            const rem = c.model_remaining?.[m] ?? limit;
            if (rem <= 0) return;
          }
          set.add(m);
        });
      }
    });
    const out = Array.from(set);
    if (hasAllModels) {
      out.unshift(t('coupon_records.all_models_universal'));
    }
    return out;
  }, [activeCards, t]);

  // 累计有效创作中心额外空间配额 (MB)
  const totalActiveSpaceMb = useMemo(() => {
    const now = Date.now();
    const purchased = spaceGrants
      .filter((g) => g.status === 'active' && (!g.expires_at || new Date(g.expires_at).getTime() > now))
      .reduce((acc, g) => acc + (g.space_mb || 0), 0);
    const redeemed = cards
      .filter((c) => c.source === 'playground_space' && c.card_type === 'space' && isCardActive(c))
      .reduce((acc, c) => acc + (c.space_mb || 0), 0);
    return purchased + redeemed;
  }, [spaceGrants, cards]);

  // 收集当前活跃额度卡券中覆盖的模型范围（含全模型通用卡券）
  const activeCoveredModels = useMemo(() => {
    const set = new Set<string>();
    let hasAllModels = false;
    activeCards.forEach((c) => {
      if (c.card_type === 'space' || c.source === 'balance' || (c.remaining || 0) <= 0) {
        return;
      }
      const list = (c.models || []).map((m) => m.trim()).filter(Boolean);
      if (list.length === 0) {
        hasAllModels = true;
      } else {
        list.forEach((m) => set.add(m));
      }
    });
    const out = Array.from(set);
    if (hasAllModels) {
      out.unshift(t('coupon_records.all_models_universal'));
    }
    return out;
  }, [activeCards, t]);

  // 额度进度百分比
  const creditsPercent = useMemo(() => {
    if (totalFaceValue > 0) {
      return Math.min(100, Math.max(0, Math.round((totalModelRemaining / totalFaceValue) * 100)));
    }
    return 0;
  }, [totalFaceValue, totalModelRemaining]);

  const handleUpgrade = () => {
    if (activeCampaign?.id) {
      navigate(couponCampaignPath(activeCampaign.template_key, activeCampaign.route_key || activeCampaign.id), {
        state: offerReturnState(`${location.pathname}${location.search}${location.hash}`),
      });
    } else {
      navigate('/credits', {
        state: offerReturnState(`${location.pathname}${location.search}${location.hash}`),
      });
    }
  };

  // 直接执行订阅周期的续费操作，跳转至专属结账单
  const handleRenew = (sub: MemberSub) => {
    const cycle = sub.renew_cycle || sub.billing_cycle || 'month';
    if (sub.plan_id && sub.renew_state !== 'off_shelf' && sub.renew_state !== 'unavailable') {
      navigate(`/orders/checkout/${sub.plan_id}?cycle=${cycle}`, {
        state: offerReturnState(`${location.pathname}${location.search}${location.hash}`),
      });
    } else {
      handleUpgrade();
    }
  };

  // 过滤后的卡券（仅从 couponCards 中筛选，不含会员订阅）
  const filteredCards = useMemo(() => {
    const list = couponCards.filter((card) => {
      if (statusFilter !== 'all') {
        if (statusFilter === 'active') {
          const isAct = isCardActive(card);
          const isRecent = includeRecentInactive && isCardRecentExpiredOrExhausted(card);
          if (!isAct && !isRecent) return false;
        } else if (statusFilter === 'exhausted') {
          if (!(card.status === 'exhausted' || card.status === 'credited')) return false;
        } else if (statusFilter === 'expired') {
          const isExp =
            card.status === 'expired' ||
            card.status === 'voided' ||
            card.status === 'returned' ||
            (card.expires_at && new Date(card.expires_at).getTime() <= Date.now());
          if (!isExp) return false;
        }
      }
      if (sourceFilter !== 'all') {
        if (sourceFilter === 'space') {
          if (card.card_type !== 'space') return false;
        } else if (sourceFilter === 'pack') {
          if (card.source !== 'pack') return false;
        } else if (sourceFilter === 'count') {
          if (card.voucher_type !== 'count') return false;
        } else if (sourceFilter === 'redeem') {
          if (card.source !== 'redeem' || card.voucher_type === 'count') return false;
        } else if (card.source !== sourceFilter) {
          return false;
        }
      }
      if (search.trim()) {
        const query = search.trim().toLowerCase();
        const matchName = card.name.toLowerCase().includes(query);
        const matchSerial = (card.serial || '').toLowerCase().includes(query);
        const matchModels = card.models.some((m) => m.toLowerCase().includes(query));
        const matchSpace = card.space_mb != null && (
          `${card.space_mb}`.includes(query) ||
          `${card.space_mb}mb`.includes(query) ||
          '创作空间'.includes(query) ||
          '空间'.includes(query) ||
          'storage'.includes(query) ||
          t('coupon_records.source_creative_space').toLowerCase().includes(query) ||
          t('coupon_records.source_storage_pack').toLowerCase().includes(query) ||
          t('coupon_records.creative_center_storage').toLowerCase().includes(query)
        );
        if (!matchName && !matchSerial && !matchModels && !matchSpace) return false;
      }
      return true;
    });

    if (statusFilter === 'active') {
      // 可用筛选下：生效中的卡券优先置顶，近3天已失效/耗尽的卡券排在下方，各自按最新时间倒序
      return list.sort((a, b) => {
        const aAct = isCardActive(a) ? 1 : 0;
        const bAct = isCardActive(b) ? 1 : 0;
        if (aAct !== bAct) return bAct - aAct;
        return String(b.created_at).localeCompare(String(a.created_at));
      });
    }

    return list;
  }, [couponCards, statusFilter, sourceFilter, search, includeRecentInactive, t]);

  // 聚焦快速兑换输入框并平滑滚动
  const focusRedeemInput = () => {
    const el = document.getElementById('coupon-redeem-section');
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
      setTimeout(() => redeemInputRef.current?.focus(), 250);
    } else {
      setRedeemModalOpen(true);
    }
  };

  // 执行兑换
  const handleRedeem = async () => {
    if (isSiteMaintenanceMode(settings)) {
      setRedeemFeedback({
        type: 'warning',
        text: t('wallet.maintenance_redeem_disabled', '站点当前处于关站维护模式，暂不支持兑换码充值'),
      });
      return;
    }
    if (redeemLockRef.current || redeeming || redeemCooldown > 0) return;
    const code = redeemCode.trim();
    if (!code) {
      setRedeemFeedback({
        type: 'warning',
        text: t('coupon_records.enter_code_warning'),
      });
      return;
    }
    redeemLockRef.current = true;
    setRedeeming(true);
    setRedeemFeedback(null);
    try {
      const res = (await request.post('/redemptions/redeem', { code }, {
        skipErrorHandler: true,
      } as any)) as any;
      if (res?.success) {
        const amount = Number(res.quota_added || 0);
        const giftAmount = Number(res.gift_quota_added || 0);
        const isVoucher = res.code_type === 'model_voucher';
        const isVoucherCount = res.code_type === 'model_voucher_count';
        const isSpace = res.code_type === 'playground_space';
        const spaceMb = Math.round(Number(res.space_mb || amount || 0));
        const desc = typeof res.description === 'string' ? res.description.trim() : '';
        const balanceMsg = amount > 0 && giftAmount > 0
          ? t('coupon_records.redeem_success_both', {
            sys: `${symbol}${amount.toFixed(2)}`,
            gift: `${symbol}${giftAmount.toFixed(2)}`,
          })
          : giftAmount > 0
            ? t('coupon_records.redeem_success_gift', {
              gift: `${symbol}${giftAmount.toFixed(2)}`,
            })
            : t('coupon_records.redeem_success_sys', {
              amount: `${symbol}${amount.toFixed(2)}`,
            });
        const baseMsg = isSpace
          ? t('coupon_records.redeem_success_space', { mb: spaceMb })
          : isVoucherCount
          ? t('coupon_records.redeem_success_voucher_count', { count: Math.round(amount) })
          : isVoucher
          ? t('coupon_records.redeem_success_voucher', { amount: `${symbol}${amount.toFixed(2)}` })
          : balanceMsg;
        const fullMsg = desc ? `${baseMsg} · ${desc}` : baseMsg;
        message.success(fullMsg);
        setRedeemFeedback({
          type: 'success',
          text: fullMsg,
        });
        setRedeemModalOpen(false);
        setRedeemCode('');
        await loadData();
      }
    } catch (e: any) {
      const data = e?.response?.data;
      let serverMsg =
        data?.error?.message ||
        data?.message ||
        (typeof data?.error === 'string' ? data.error : undefined) ||
        (typeof data === 'string' ? data : undefined);
      if (serverMsg === 'Invalid or already used redemption code') {
        serverMsg = t('redemptions.err_invalid_or_used');
      }
      setRedeemFeedback({
        type: 'error',
        text: serverMsg || t('coupon_records.redeem_failed_fallback'),
      });
    } finally {
      setRedeeming(false);
      setRedeemCooldown(3);
      setTimeout(() => {
        redeemLockRef.current = false;
      }, 300);
    }
  };

  return (
    <div className="coupon-records-page w-full max-w-[1200px] mx-auto px-0 pt-[8px] pb-[20px] md:pt-[10px] md:pb-[32px]">
      {/* 页面主标题区 (统一遵循个人中心/用户中心 PageHeader 规范) */}
      <PageHeader
        title={t('coupon_records.page_title')}
        description={t('coupon_records.page_desc')}
        marginBottom={14}
      />

      {/* 页面四大主模块（上下间距统一调整为紧凑的 8px） */}
      <div className="space-y-2">
        {/* 1. Subscription Card (订阅方案及全部会员订阅列表，仅在启用营销卡券会员插件或存在订阅记录时展示) */}
        {(membershipOn || memberSubscriptions.length > 0) && (
        <div className="cr-card">
        <div className="flex items-center justify-between py-2.5 px-3.5 sm:py-3 sm:px-4">
          <div className="cr-section-title">
            <svg className="w-[15px] h-[15px] cr-section-icon" viewBox="0 0 24 24" fill="currentColor">
              <path d="M12 2L2 9l10 13 10-13-10-7z" />
            </svg>
            <span>{t('coupon_records.section_subscription')}</span>
            {memberSubscriptions.length > 0 && (
              <span className="cr-count-pill">
                {memberSubscriptions.length}
              </span>
            )}
          </div>
        </div>

        {/* 订阅方案列表展示 */}
        {memberSubscriptions.length === 0 ? (
          <div className="cr-divider-top py-2.5 px-3.5 sm:py-3 sm:px-4 flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
            <span className="cr-item-title">
              {t('coupon_records.free_plan')}
            </span>
            <span className="cr-desc">
              {t('coupon_records.no_active_subscriptions')}
            </span>
          </div>
        ) : (
          <div className="cr-divider-top">
            {memberSubscriptions.map((sub) => {
              const isActive = sub.status === 'active';
              const offShelf = sub.renew_state === 'off_shelf';
              const canContinue = sub.renew_state === 'renew' || sub.renew_state === 'reopen' || sub.renew_state === 'cycle_gone';
              const isExpiringSoon = (() => {
                if (!sub.expires_at || !isActive) return false;
                const diff = new Date(sub.expires_at).getTime() - Date.now();
                return diff > 0 && diff <= 3 * 24 * 3600 * 1000;
              })();
              const renewLabel = sub.renew_state === 'reopen'
                ? t('coupon_records.renew_reopen')
                : sub.renew_state === 'cycle_gone'
                  ? t('coupon_records.renew_change_cycle')
                  : sub.content_changed
                    ? t('coupon_records.renew_new_plan')
                    : t('coupon_records.renew_btn');

              return (
                <div
                  key={sub.plan_id}
                  className={`cr-row py-2.5 px-3.5 sm:py-3 sm:px-4 flex flex-col gap-1.5 ${
                    isActive ? 'cr-row--active' : 'cr-row--inactive'
                  }`}
                >
                  <div className="flex flex-col md:flex-row md:items-center justify-between gap-2">
                  <div className="space-y-0.5 flex-1 min-w-0">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="cr-hint inline-flex items-center gap-1.5 font-medium">
                        <CrownOutlined className="text-[12px] opacity-80" />
                        <span>{t('coupon_records.sub_membership_badge')}</span>
                      </span>
                      <span className="cr-item-title truncate">
                        {sub.name}
                      </span>
                      {offShelf ? (
                        <span className="cr-badge cr-badge--muted">
                          {t('coupon_records.sub_off_shelf')}
                        </span>
                      ) : null}
                      {isActive ? (
                        <span className="cr-badge cr-badge--active">
                          <span className="cr-badge-dot cr-badge-dot--active" />
                          {t('coupon_records.status_active')}
                        </span>
                      ) : (
                        <span className="cr-badge cr-badge--muted">
                          <span className="cr-badge-dot cr-badge-dot--muted" />
                          {t('coupon_records.status_expired')}
                        </span>
                      )}
                      {isExpiringSoon && (
                        <span className="cr-badge cr-badge--warn">
                          {t('coupon_records.expiring_soon_tag')}
                        </span>
                      )}
                    </div>

                    <div className="cr-hint flex flex-wrap items-center gap-x-3.5 gap-y-0.5">
                      <div>
                        {t('coupon_records.expires_label')}{' '}
                        <span className={`tabular-nums ${isExpiringSoon ? 'text-amber-600 dark:text-amber-400 font-medium' : 'cr-hint-strong'}`}>
                          {sub.expires_at ? formatApiDateTime(sub.expires_at, 'YYYY-MM-DD HH:mm') : t('coupon_records.permanent')}
                        </span>
                      </div>
                      {sub.credit_face > 0 && (
                        <div>
                          {t('coupon_records.sub_credits_label')}{' '}
                          <span className="cr-hint-strong tabular-nums">
                            {formatCreditMoney(symbol, sub.credit_remaining)} / {formatCreditMoney(symbol, sub.credit_face)}
                          </span>
                          {(sub.credit_worth || 0) > sub.credit_face && (
                            <span className="ml-1">
                              {t('coupon_records.worth_paren', { amount: formatCreditMoney(symbol, sub.credit_worth || 0) })}
                            </span>
                          )}
                          {(!sub.models || sub.models.length === 0) && sub.credit_discount != null && sub.credit_discount > 0 && sub.credit_discount < 1 && (
                            <span className="ml-1 cr-hint-strong">
                              {`· ${formatDiscountRate(sub.credit_discount, t)}`}
                            </span>
                          )}
                        </div>
                      )}
                      {(sub.count_face || 0) > 0 && (
                        <div className="flex items-center gap-1 flex-wrap">
                          <span>{t('coupon_records.sub_count_credits_label', { defaultValue: '模型次数券：' })}</span>
                          <span className="cr-hint-strong tabular-nums">
                            {sub.count_total_unlimited
                              ? t('coupon_records.sub_count_unlimited_remaining', {
                                  count: Math.round(sub.count_remaining || 0),
                                  defaultValue: `剩余 ${Math.round(sub.count_remaining || 0)} 次（不限总次数）`,
                                })
                              : `${Math.round(sub.count_remaining || 0)} / ${Math.round(sub.count_face || 0)} ${t('redemptions.times_unit')}`}
                          </span>
                          {sub.count_models && sub.count_models.length > 0 && (
                            <Popover
                              classNames={{ container: 'cr-popover-surface' }}
                              title={<span className="cr-item-title">{t('coupon_records.applicable_models_title')}</span>}
                              content={
                                <div className="max-w-xs max-h-48 overflow-y-auto flex flex-wrap gap-1.5 p-1">
                                  {sub.count_models.map((m) => (
                                    <span key={m} className="cr-chip">
                                      {formatModelWithCount(m, sub.count_model_counts, sub.count_model_remaining, t)}
                                    </span>
                                  ))}
                                </div>
                              }
                            >
                              <span className="cr-hint-link">
                                ({sub.count_models.length <= 2
                                  ? sub.count_models.map((m) => formatModelWithCount(m, sub.count_model_counts, sub.count_model_remaining, t)).join(', ')
                                  : `${formatModelWithCount(sub.count_models[0], sub.count_model_counts, sub.count_model_remaining, t)} +${sub.count_models.length - 1}`})
                              </span>
                            </Popover>
                          )}
                        </div>
                      )}
                      {sub.space_mb > 0 ? (
                        <div className="flex items-center gap-1">
                          <span>{t('coupon_records.sub_storage_label')}</span>
                          <span className="cr-hint-strong tabular-nums">
                            +{sub.space_mb} MB
                          </span>
                        </div>
                      ) : null}
                      {sub.models && sub.models.length > 0 ? (
                        <Popover
                          classNames={{ container: 'cr-popover-surface' }}
                          title={<span className="cr-item-title">{t('coupon_records.applicable_models_title')}</span>}
                          content={
                            <div className="max-w-xs max-h-48 overflow-y-auto flex flex-wrap gap-1.5 p-1">
                              {sub.models.map((m) => (
                                <span key={m} className="cr-chip">
                                  {formatModelWithDiscount(m, sub.model_discounts, sub.credit_discount, t)}
                                </span>
                              ))}
                            </div>
                          }
                        >
                          <span className="cr-hint-link">
                            {t('coupon_records.sub_models_label')}{' '}
                            {sub.models.length <= 2
                              ? sub.models.map((m) => formatModelWithDiscount(m, sub.model_discounts, sub.credit_discount, t)).join(', ')
                              : `${formatModelWithDiscount(sub.models[0], sub.model_discounts, sub.credit_discount, t)} +${sub.models.length - 1}`}
                          </span>
                        </Popover>
                      ) : null}
                    </div>
                  </div>

                  <div className="shrink-0 flex items-center gap-2 self-start md:self-auto">
                    {canContinue ? (
                      <button
                        type="button"
                        onClick={() => handleRenew(sub)}
                        className="cr-btn-secondary cr-btn-renew"
                      >
                        {renewLabel}
                      </button>
                    ) : (
                      <span className="cr-hint">
                        {sub.renew_state === 'unavailable'
                          ? t('coupon_records.sub_no_cycle_on_sale')
                          : t('coupon_records.sub_renewal_closed')}
                      </span>
                    )}
                  </div>
                  </div>
                  {offShelf ? (
                    <div className="cr-hint">
                      {isActive
                        ? t('coupon_records.sub_off_shelf_active_desc')
                        : t('coupon_records.sub_off_shelf_expired_desc')}
                    </div>
                  ) : null}
                  {sub.renew_state === 'cycle_gone' ? (
                    <div className="cr-hint text-amber-600 dark:text-amber-400">
                      {t('coupon_records.sub_cycle_gone_desc')}
                    </div>
                  ) : null}
                  {sub.next_credit_face != null && sub.next_credit_at ? (
                    <div className="cr-hint">
                      {t('coupon_records.sub_next_credit_desc', {
                        time: formatApiDateTime(sub.next_credit_at, 'YYYY-MM-DD HH:mm'),
                        amount: formatCreditMoney(symbol, sub.next_credit_face),
                      })}
                    </div>
                  ) : null}
                  {sub.next_count_face != null && sub.next_count_at ? (
                    <div className="cr-hint">
                      {t('coupon_records.sub_next_count_desc', {
                        defaultValue: '下期次数券将于 {{time}} 发放（{{count}} 次）',
                        time: formatApiDateTime(sub.next_count_at, 'YYYY-MM-DD HH:mm'),
                        count: Math.round(sub.next_count_face),
                      })}
                    </div>
                  ) : null}
                  {sub.next_space_mb != null && sub.next_space_at ? (
                    <div className="cr-hint">
                      {t('coupon_records.sub_next_space_desc', {
                        time: formatApiDateTime(sub.next_space_at, 'YYYY-MM-DD HH:mm'),
                        nextMb: sub.next_space_mb,
                        curMb: sub.space_mb,
                      })}
                    </div>
                  ) : null}
                  {sub.content_changed && canContinue ? (
                    <div className="cr-hint">
                      <div>{t('coupon_records.sub_plan_updated_desc')}</div>
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        )}
      </div>
        )}

      {/* 2. 兑换码充值卡片 (从我的钱包迁移至卡券额度上方) */}
      {redemptionEnabled && (
        <div
          id="coupon-redeem-section"
          className="cr-card py-2.5 px-3.5 sm:py-2.5 sm:px-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2.5">
            <div className="flex flex-wrap items-center gap-2.5">
              <div className="cr-section-title shrink-0">
                <TagOutlined className="cr-section-icon" />
                <span>{t('coupon_records.redeem_card_title')}</span>
              </div>

              <div className="flex items-center gap-2 flex-wrap">
                <input
                  ref={redeemInputRef}
                  type="text"
                  value={redeemCode}
                  onChange={(e) => {
                    setRedeemCode(e.target.value.trim());
                    if (redeemFeedback) setRedeemFeedback(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') handleRedeem();
                  }}
                  placeholder={t('coupon_records.redeem_input_placeholder')}
                  className="cr-input cr-input--compact w-56 sm:w-64"
                />
                <Button
                  type="primary"
                  loading={redeeming}
                  disabled={redeeming || redeemCooldown > 0 || !redeemCode.trim()}
                  onClick={handleRedeem}
                  className="cr-btn-primary cr-btn-primary--compact shrink-0"
                >
                  {redeemCooldown > 0
                    ? t('coupon_records.redeem_wait_cooldown', { seconds: redeemCooldown })
                    : t('coupon_records.redeem_btn')}
                </Button>
              </div>
            </div>

            {redeemFeedback && (
              <span
                className={`text-[12px] leading-[18px] font-medium ${
                  redeemFeedback.type === 'success'
                    ? 'text-emerald-600 dark:text-emerald-400'
                    : redeemFeedback.type === 'warning'
                    ? 'text-amber-600 dark:text-amber-400'
                    : 'text-red-500 dark:text-red-400'
                }`}
              >
                {redeemFeedback.text}
              </span>
            )}
          </div>
        </div>
      )}

      {/* 3. Credits Card */}
      <div className="cr-card">
        <div className="flex items-center justify-between py-2.5 px-3.5 sm:py-3 sm:px-4">
          <div className="cr-section-title">
            <svg className="w-[15px] h-[15px] cr-section-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <circle cx="9" cy="9" r="6" />
              <path d="M15 9a6 6 0 1 1-6 6" />
            </svg>
            <span>{t('coupon_records.section_credits')}</span>
          </div>
          <button
            type="button"
            onClick={() => setLearnMoreOpen(true)}
            className="cr-btn-outline"
          >
            {t('coupon_records.learn_more_btn')}
          </button>
        </div>

        <div className={`cr-divider-top grid grid-cols-1 ${(sourceCounts.count > 0 || totalCountFaceValue > 0) ? 'md:grid-cols-2' : ''}`}>
          {/* 左面板：卡券面额额度 */}
          <div className="py-3 px-3.5 sm:py-3.5 sm:px-4 flex flex-col justify-between">
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
              <div>
                <div className="cr-metric-label">
                  {t('coupon_records.available_credits')}
                </div>
                <div className="mt-0.5 flex items-baseline gap-x-1.5 gap-y-0.5 flex-wrap">
                  <span className="cr-metric-value">
                    {formatCreditMoney(symbol, totalModelRemaining)}
                  </span>
                  <span className="cr-metric-hint">
                    ({t('coupon_records.available_quota_label')})
                  </span>
                  <span className="cr-metric-total">
                    / {formatCreditMoney(symbol, totalFaceValue)}
                  </span>
                  <span className="cr-metric-hint">
                    ({t('coupon_records.total_quota_label')})
                  </span>
                </div>
                {totalActiveSpaceMb > 0 && (
                  <div className="mt-1.5 cr-hint flex items-center gap-1.5 flex-wrap">
                    <CloudOutlined className="text-[12px] opacity-80" />
                    <span>{t('coupon_records.creative_storage_label')}</span>
                    <span className="cr-hint-strong tabular-nums">+{totalActiveSpaceMb} MB</span>
                    <button
                      type="button"
                      className="cr-hint cr-hint-link bg-transparent border-0 p-0 ml-1"
                      onClick={() => navigate('/playground-2026')}
                    >
                      {t('coupon_records.open_playground_btn')}
                    </button>
                  </div>
                )}
              </div>
            </div>

            <div className="mt-2.5 w-full">
              <div className="cr-progress-track cr-progress-track--summary">
                {creditsPercent > 0 && (
                  <div
                    className="cr-progress-fill"
                    style={{
                      width: `${creditsPercent}%`,
                    }}
                  />
                )}
              </div>
            </div>
          </div>

          {/* 右面板：模型按次卡券额度（仅当用户持有或已兑换过按次卡券时展示） */}
          {(sourceCounts.count > 0 || totalCountFaceValue > 0) && (
          <div className="cr-split-col py-3 px-3.5 sm:py-3.5 sm:px-4 flex flex-col justify-between">
            <div>
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <div className="cr-metric-label">
                  {t('coupon_records.available_count_vouchers')}
                </div>
                <span className="cr-badge cr-badge--muted">
                  {t('coupon_records.count_billing_badge')}
                </span>
              </div>
              <div className="mt-0.5 flex items-baseline gap-x-1.5 gap-y-0.5 flex-wrap">
                <span className="cr-metric-value">
                  {totalCountRemaining} {t('redemptions.times_unit')}
                </span>
                <span className="cr-metric-hint">
                  ({t('coupon_records.available_count_label')})
                </span>
                <span className="cr-metric-total">
                  / {totalCountFaceValue} {t('redemptions.times_unit')}
                </span>
                <span className="cr-metric-hint">
                  ({t('coupon_records.total_count_label')})
                </span>
              </div>
              {activeCountCoveredModels.length > 0 ? (
                <div className="mt-1.5 cr-hint flex items-center gap-1.5 flex-wrap">
                  <span>{t('coupon_records.count_covered_models_label')}</span>
                  {activeCountCoveredModels.slice(0, 3).map((m) => (
                    <span key={m} className="cr-chip">
                      {m}
                    </span>
                  ))}
                  {activeCountCoveredModels.length > 3 && (
                    <span className="cr-hint">
                      +{activeCountCoveredModels.length - 3}
                    </span>
                  )}
                </div>
              ) : (
                <div className="mt-1.5 cr-hint">
                  {t('coupon_records.no_active_count_vouchers')}
                </div>
              )}
            </div>

            <div className="mt-2.5 w-full">
              <div className="cr-progress-track cr-progress-track--summary">
                {countCreditsPercent > 0 && (
                  <div
                    className="cr-progress-fill"
                    style={{
                      width: `${countCreditsPercent}%`,
                    }}
                  />
                )}
              </div>
            </div>
          </div>
          )}
        </div>
      </div>

      {/* 3. Active Covered Models Card */}
      <div className="cr-card">
        <div className="cr-section-title py-2.5 px-3.5 sm:py-3 sm:px-4">
          <AppstoreOutlined className="cr-section-icon" />
          <span>{t('coupon_records.section_covered_models')}</span>
          {activeCoveredModels.length > 0 && (
            <span className="cr-count-pill">
              {activeCoveredModels.length}
            </span>
          )}
        </div>

        {/* Empty or Active Models State */}
        <div className="cr-divider-top py-2.5 px-3.5 sm:py-3 sm:px-4">
          {activeCoveredModels.length === 0 ? (
            <div className="py-1.5 flex items-center justify-center gap-2 text-center">
              <svg className="w-4 h-4 shrink-0" style={{ color: 'var(--cr-text-subtle)' }} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="22 12 16 12 14 15 10 15 8 12 2 12" />
                <path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z" />
              </svg>
              <div className="cr-desc font-medium">
                {t('coupon_records.no_active_model_credits')}
              </div>
            </div>
          ) : (
            <div className="flex flex-wrap gap-1.5">
              {activeCoveredModels.map((m) => (
                <span key={m} className="cr-chip">
                  <span className="cr-chip-dot" />
                  {m}
                </span>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* 4. 卡券明细记录卡片（直接默认展示） */}
      <div id="coupon-history-section" className="cr-card">
          {/* 卡片头部 */}
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 py-2.5 px-3.5 sm:py-3 sm:px-4">
            <div className="cr-section-title">
              <HistoryOutlined className="cr-section-icon" />
              <span>{t('coupon_records.section_history')}</span>
              <span className="cr-count-pill">
                {filteredCards.length} / {couponCards.length}
              </span>
            </div>

            {/* 右侧工具：搜索框 */}
            <div className="flex items-center gap-2">
              <div className="cr-input-wrap">
                <SearchOutlined className="cr-input-icon" />
                <input
                  type="text"
                  placeholder={t('coupon_records.search_vouchers_placeholder')}
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  className={`cr-input cr-input--compact cr-input--with-icon ${search ? 'cr-input--clearable' : ''} w-48 sm:w-60`}
                />
                {search && (
                  <button
                    type="button"
                    onClick={() => setSearch('')}
                    className="cr-input-clear"
                    aria-label={t('common.clear', { defaultValue: 'Clear' })}
                  >
                    <CloseOutlined />
                  </button>
                )}
              </div>
            </div>
          </div>

          {/* 筛选标签条（分段胶囊式） */}
          <div className="cr-divider-top flex flex-wrap items-center justify-between gap-1.5 py-2 px-3.5 sm:py-2.5 sm:px-4">
            <div className="flex flex-wrap items-center gap-1.5">
              {/* 1. 卡券类型/来源筛选 (不含会员订阅，支持加油包、空间券、模型券、余额券) */}
              <div className="cr-seg-group">
                {[
                  { label: `${t('coupon_records.filter_all')} (${couponCards.length})`, value: 'all' },
                  ...(membershipOn || sourceCounts.pack > 0
                    ? [{ label: `${t('coupon_records.filter_fuel_packs')} (${sourceCounts.pack})`, value: 'pack' }]
                    : []),
                  ...(membershipOn || sourceCounts.space > 0
                    ? [{ label: `${t('coupon_records.filter_storage')} (${sourceCounts.space})`, value: 'space' }]
                    : []),
                  { label: `${t('coupon_records.filter_models')} (${sourceCounts.redeem})`, value: 'redeem' },
                  ...(sourceCounts.count > 0
                    ? [{ label: `${t('coupon_records.filter_model_count')} (${sourceCounts.count})`, value: 'count' }]
                    : []),
                  { label: `${t('coupon_records.filter_balance')} (${sourceCounts.balance})`, value: 'balance' },
                ].map((item) => {
                  const isSelected = sourceFilter === item.value;
                  return (
                    <button
                      key={item.value}
                      type="button"
                      onClick={() => setSourceFilter(item.value as any)}
                      className={`cr-seg-btn ${isSelected ? 'is-active' : ''}`}
                    >
                      {item.label}
                    </button>
                  );
                })}
              </div>

              {/* 2. 状态筛选 */}
              <div className="cr-seg-group">
                {[
                  { label: `${t('coupon_records.filter_all')} (${couponCards.length})`, value: 'all' },
                  { label: `${t('coupon_records.filter_status_active')} (${couponActiveCards.length})`, value: 'active' },
                  { label: `${t('coupon_records.filter_status_used')} (${couponExhaustedCards.length})`, value: 'exhausted' },
                  { label: `${t('coupon_records.filter_status_expired')} (${couponExpiredCards.length})`, value: 'expired' },
                ].map((item) => {
                  const isSelected = statusFilter === item.value;
                  return (
                    <button
                      key={item.value}
                      type="button"
                      onClick={() => setStatusFilter(item.value as any)}
                      className={`cr-seg-btn ${isSelected ? 'is-active' : ''}`}
                    >
                      {item.label}
                    </button>
                  );
                })}
              </div>

              {/* 当选中“可用”筛选时，展示“含近3天失效/耗尽”选项（默认勾选开启） */}
              {statusFilter === 'active' && (
                <label className={`cr-check-pill ${includeRecentInactive ? 'is-checked' : ''}`}>
                  <input
                    type="checkbox"
                    checked={includeRecentInactive}
                    onChange={(e) => setIncludeRecentInactive(e.target.checked)}
                    className="sr-only"
                  />
                  <span className="cr-check-box" aria-hidden="true">
                    <CheckOutlined className="text-[9px]" />
                  </span>
                  <span>
                    {t('coupon_records.include_past_3_days', { count: recentInactiveCount })}
                  </span>
                </label>
              )}
            </div>
          </div>

          {/* 卡券明细列表 */}
          <div className="cr-divider-top">
            {filteredCards.length === 0 ? (
              <div className="py-7 px-4 flex flex-col items-center justify-center text-center">
                <svg className="w-7 h-7 mb-1.5" style={{ color: 'var(--cr-text-subtle)' }} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
                  <polyline points="22 12 16 12 14 15 10 15 8 12 2 12" />
                  <path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z" />
                </svg>
                <div className="cr-desc font-medium mb-2.5">
                  {t('coupon_records.no_coupon_records')}
                </div>
                <Button
                  type="primary"
                  size="small"
                  icon={<GiftOutlined />}
                  onClick={focusRedeemInput}
                  className="cr-btn-primary"
                >
                  {t('coupon_records.redeem_voucher_btn')}
                </Button>
              </div>
            ) : (
              <div>
                {filteredCards.map((card) => (
                  <CouponCard
                    key={card.key}
                    card={card}
                    symbol={symbol}
                    onNavigateWallet={() => navigate('/wallet')}
                  />
                ))}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* 规则说明弹窗 */}
      <Modal
        open={learnMoreOpen}
        onCancel={() => setLearnMoreOpen(false)}
        classNames={{ container: 'cr-modal-surface', header: 'cr-modal-header' }}
        footer={[
          <Button
            key="close"
            type="primary"
            onClick={() => setLearnMoreOpen(false)}
            className="cr-btn-primary"
          >
            {t('coupon_records.got_it_btn')}
          </Button>,
        ]}
        title={
          <div className="cr-section-title">
            <InfoCircleOutlined className="cr-section-icon" />
            <span>{membershipOn ? t('coupon_records.rules_title_with_sub') : t('coupon_records.rules_title_no_sub')}</span>
          </div>
        }
        centered
        width={480}
      >
        <div className="py-2">
          <div className="cr-modal-list">
            {membershipOn && (
              <div className="cr-row p-3.5">
                <h4 className="cr-item-title mb-1 mt-0 flex items-center gap-1.5">
                  <CrownOutlined className="text-[13px] opacity-80" />
                  <span>{t('coupon_records.rule_sub_title')}</span>
                </h4>
                <p className="cr-desc m-0 leading-relaxed">
                  {t('coupon_records.rule_sub_desc')}
                </p>
              </div>
            )}

            <div className="cr-row p-3.5">
              <h4 className="cr-item-title mb-1 mt-0 flex items-center gap-1.5">
                <GiftOutlined className="text-[13px] opacity-80" />
                <span>{t('coupon_records.rule_count_title')}</span>
              </h4>
              <p className="cr-desc m-0 leading-relaxed">
                {t('coupon_records.rule_count_desc')}
              </p>
            </div>

            <div className="cr-row p-3.5">
              <h4 className="cr-item-title mb-1 mt-0 flex items-center gap-1.5">
                <ThunderboltOutlined className="text-[13px] opacity-80" />
                <span>{membershipOn ? t('coupon_records.rule_priority_title_2') : t('coupon_records.rule_priority_title_1')}</span>
              </h4>
              <p className="cr-desc m-0 leading-relaxed">
                {t('coupon_records.rule_priority_desc')}
              </p>
            </div>

            <div className="cr-row p-3.5">
              <h4 className="cr-item-title mb-1 mt-0 flex items-center gap-1.5">
                <WalletOutlined className="text-[13px] opacity-80" />
                <span>{membershipOn ? t('coupon_records.rule_balance_title_3') : t('coupon_records.rule_balance_title_2')}</span>
              </h4>
              <p className="cr-desc m-0 leading-relaxed">
                {t('coupon_records.rule_balance_desc')}
              </p>
            </div>

            {membershipOn && (
              <div className="cr-row p-3.5">
                <h4 className="cr-item-title mb-1 mt-0 flex items-center gap-1.5">
                  <CloudOutlined className="text-[13px] opacity-80" />
                  <span>{t('coupon_records.rule_storage_title')}</span>
                </h4>
                <p className="cr-desc m-0 leading-relaxed">
                  {t('coupon_records.rule_storage_desc')}
                </p>
              </div>
            )}
          </div>
        </div>
      </Modal>

      {/* 快捷兑换卡券弹窗 (shadcn 规范原生 Modal) */}
      <Modal
        open={redeemModalOpen}
        onCancel={() => {
          setRedeemModalOpen(false);
          setRedeemCode('');
          setRedeemFeedback(null);
        }}
        classNames={{ container: 'cr-modal-surface', header: 'cr-modal-header' }}
        footer={null}
        destroyOnHidden
        centered
        width={420}
        title={
          <div className="flex items-center gap-2 pb-0.5">
            <div className="cr-icon-badge w-7 h-7 flex items-center justify-center">
              <GiftOutlined className="text-[14px]" style={{ color: 'var(--cr-text-secondary)' }} />
            </div>
            <div className="cr-section-title">
              {t('coupon_records.modal_redeem_title')}
            </div>
          </div>
        }
      >
        <div className="pt-2.5 space-y-3.5">
          {redeemFeedback && (
            <Alert
              type={redeemFeedback.type}
              showIcon
              message={redeemFeedback.text}
              closable
              onClose={() => setRedeemFeedback(null)}
            />
          )}

          <div className="space-y-1">
            <input
              type="text"
              placeholder={t('coupon_records.modal_redeem_placeholder')}
              value={redeemCode}
              onChange={(e) => setRedeemCode(e.target.value.trim())}
              onKeyDown={(e) => {
                if (e.key === 'Enter') handleRedeem();
              }}
              disabled={redeeming}
              autoFocus
              className="cr-input w-full"
            />
          </div>

          <div className="cr-divider-top flex items-center justify-end gap-2 pt-3">
            <Button
              onClick={() => {
                setRedeemModalOpen(false);
                setRedeemCode('');
                setRedeemFeedback(null);
              }}
              size="middle"
              className="cr-btn-outline"
            >
              {t('common.cancel')}
            </Button>
            <Button
              type="primary"
              loading={redeeming}
              disabled={redeeming || redeemCooldown > 0 || !redeemCode.trim()}
              onClick={handleRedeem}
              icon={<CheckOutlined />}
              size="middle"
              className="cr-btn-primary"
            >
              {t('coupon_records.modal_redeem_submit')}
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
};

export default CouponRecords;
