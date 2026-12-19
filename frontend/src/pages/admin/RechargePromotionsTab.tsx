/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import {
  Badge,
  Button,
  Col,
  DatePicker,
  Empty,
  Form,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Row,
  Space,
  Switch,
  Table,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd';
import {
  AlipayCircleOutlined,
  CheckCircleFilled,
  CheckOutlined,
  CopyOutlined,
  CreditCardOutlined,
  DeleteOutlined,
  EditOutlined,
  GiftOutlined,
  InfoCircleOutlined,
  PlusOutlined,
  ThunderboltOutlined,
  WechatOutlined,
} from '@ant-design/icons';
import dayjs, { type Dayjs } from 'dayjs';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import LakalaIcon from '../../components/LakalaIcon';
import { useThemeStore } from '../../store/theme';

const { Text } = Typography;
const { RangePicker } = DatePicker;

export interface RechargePromoTier {
  recharge_amount: number;
  gift_amount: number;
}

export interface RechargePromoCampaign {
  id: string;
  name: string;
  enabled: boolean;
  start_time: string;
  end_time: string;
  is_permanent?: boolean;
  channels: string[];
  match_mode: 'exact' | 'tier' | 'loop' | string;
  max_gift_cap?: number | null;
  limit_type: 'unlimited' | 'per_user_total' | 'per_user_daily' | string;
  max_times_per_user: number;
  tiers: RechargePromoTier[];
  granted_count?: number;
  granted_amount?: number;
}

interface ChannelOption {
  value: string;
  label: string;
  subLabel: string;
}

const getPromoChannelOptions = (t: TFunction): ChannelOption[] => [
  { value: 'alipay', label: t('settings.promo_ch_alipay', '支付宝'), subLabel: t('settings.promo_ch_alipay_sub', '当面付/扫码') },
  { value: 'wechat', label: t('settings.promo_ch_wechat', '微信支付'), subLabel: t('settings.promo_ch_wechat_sub', 'Native 扫码') },
  { value: 'lakala', label: t('settings.promo_ch_lakala', '拉卡拉'), subLabel: t('settings.promo_ch_lakala_sub', '聚合微信/支付宝') },
  { value: 'allinpay', label: t('settings.promo_ch_allinpay', '通联支付'), subLabel: t('settings.promo_ch_allinpay_sub', '聚合收银台') },
  { value: 'stripe', label: 'Stripe', subLabel: t('settings.promo_ch_stripe_sub', '国际卡/Alipay') },
  { value: 'anyway', label: 'Anyway', subLabel: t('settings.promo_ch_anyway_sub', '银行卡/Apple Pay') },
  { value: 'infini', label: 'Infini', subLabel: t('settings.pay_infini_checkout') },
  { value: 'hyperbc', label: 'HyperBC', subLabel: 'USDT / USDC' },
];

const getChannelMap = (t: TFunction): Record<string, ChannelOption> => {
  const opts = getPromoChannelOptions(t);
  return {
    ...Object.fromEntries(opts.map((item) => [item.value, item])),
    // 向下兼容历史活动中已保存的子渠道标识
    lakala_alipay: { value: 'lakala', label: t('settings.promo_ch_lakala', '拉卡拉'), subLabel: t('settings.promo_ch_lakala_sub', '聚合微信/支付宝') },
    lakala_wechat: { value: 'lakala', label: t('settings.promo_ch_lakala', '拉卡拉'), subLabel: t('settings.promo_ch_lakala_sub', '聚合微信/支付宝') },
    allinpay_alipay: { value: 'allinpay', label: t('settings.promo_ch_allinpay', '通联支付'), subLabel: t('settings.promo_ch_allinpay_sub', '聚合收银台') },
    allinpay_wechat: { value: 'allinpay', label: t('settings.promo_ch_allinpay', '通联支付'), subLabel: t('settings.promo_ch_allinpay_sub', '聚合收银台') },
  };
};

const getMatchModeCards = (t: TFunction): Array<{
  value: 'loop' | 'tier' | 'exact';
  title: string;
  badge: string;
  desc: string;
}> => [
  {
    value: 'loop',
    title: t('settings.promo_mode_loop_title', '每满循环加赠'),
    badge: t('settings.promo_mode_loop_badge', '推荐'),
    desc: t('settings.promo_mode_loop_desc', '按档位倍数向下取整叠加（如每满 100 送 1，充 310 送 3）'),
  },
  {
    value: 'tier',
    title: t('settings.promo_mode_tier_title', '满额阶梯匹配'),
    badge: t('settings.promo_mode_tier_badge', '阶梯最高'),
    desc: t('settings.promo_mode_tier_desc', '可配多档阶梯，单笔充值按已达成的最高档赠送'),
  },
  {
    value: 'exact',
    title: t('settings.promo_mode_exact_title', '指定额度匹配'),
    badge: t('settings.promo_mode_exact_badge', '定额触发'),
    desc: t('settings.promo_mode_exact_desc', '仅单笔充值恰好等于所配档位面额时触发赠送'),
  },
];

const getLimitTypeOptions = (t: TFunction): Array<{
  value: 'unlimited' | 'per_user_total' | 'per_user_daily';
  label: string;
  desc: string;
}> => [
  { value: 'unlimited', label: t('settings.promo_limit_unlimited', '不限次数'), desc: t('settings.promo_limit_unlimited_desc', '活动期内达标即送') },
  { value: 'per_user_total', label: t('settings.promo_limit_total', '累计限次'), desc: t('settings.promo_limit_total_desc', '活动周期内每人封顶次数') },
  { value: 'per_user_daily', label: t('settings.promo_limit_daily', '每日限次'), desc: t('settings.promo_limit_daily_desc', '按自然日重置每日上限') },
];

const getQuickNamePresets = (t: TFunction) => [
  t('settings.promo_preset_name_1', '限时充值特惠'),
  t('settings.promo_preset_name_2', '拉卡拉专享加赠'),
  t('settings.promo_preset_name_3', '周末多充多送'),
  t('settings.promo_preset_name_4', '充值返赠礼'),
];

function renderChannelSmallIcon(channelId: string, size = 15, color = 'currentColor') {
  if (channelId === 'alipay') return <AlipayCircleOutlined style={{ fontSize: size, color }} />;
  if (channelId === 'wechat') return <WechatOutlined style={{ fontSize: size, color }} />;
  if (channelId === 'lakala') return <LakalaIcon style={{ fontSize: size, color }} />;
  if (channelId === 'allinpay') return <ThunderboltOutlined style={{ fontSize: size, color }} />;
  if (channelId === 'stripe' || channelId === 'anyway' || channelId === 'infini') return <CreditCardOutlined style={{ fontSize: size, color }} />;
  if (channelId === 'hyperbc') {
    return (
      <span style={{ fontSize: size - 1, fontWeight: 700, color, lineHeight: 1, fontFamily: 'monospace' }}>
        ₿
      </span>
    );
  }
  return <GiftOutlined style={{ fontSize: size, color }} />;
}

function promoChannelMatches(configuredChannels: string[], paymentMethod: string): boolean {
  const pm = (paymentMethod || '').trim();
  if (!pm || !Array.isArray(configuredChannels)) return false;
  return configuredChannels.some((ch) => {
    const c = (ch || '').trim();
    return (
      c === pm ||
      (c === 'lakala' && pm.startsWith('lakala_')) ||
      (pm === 'lakala' && c.startsWith('lakala_')) ||
      (c === 'allinpay' && pm.startsWith('allinpay_')) ||
      (pm === 'allinpay' && c.startsWith('allinpay_'))
    );
  });
}

export function isPermanentPromo(campaign: RechargePromoCampaign | ActivePromoCampaignInfo): boolean {
  if ('is_permanent' in campaign && campaign.is_permanent) return true;
  if ('isPermanent' in campaign && campaign.isPermanent) return true;
  const et = ('end_time' in campaign ? campaign.end_time : campaign.endTime) || '';
  return !et.trim() || et.trim().startsWith('2099');
}

function isCampaignActiveNow(campaign: RechargePromoCampaign, nowMs = Date.now()): boolean {
  if (!campaign.enabled) return false;
  const startMs = dayjs(campaign.start_time).valueOf();
  if (!Number.isFinite(startMs)) return false;
  if (isPermanentPromo(campaign)) {
    return startMs <= nowMs;
  }
  const endMs = dayjs(campaign.end_time).valueOf();
  if (!Number.isFinite(endMs)) return false;
  return startMs <= nowMs && nowMs <= endMs;
}

function matchTierGift(campaign: RechargePromoCampaign, amount: number): number | null {
  if (!Number.isFinite(amount) || amount <= 0 || !Array.isArray(campaign.tiers) || campaign.tiers.length === 0) {
    return null;
  }
  const mode = campaign.match_mode || 'tier';

  // 1. 每满循环加赠（基准档位倍数向下取整，如每满 100 送 2，充 310 零头不跨档送 6）
  if (mode === 'loop') {
    const baseTier = campaign.tiers.find(
      (t) => Number(t.recharge_amount) > 0 && Number(t.gift_amount) > 0,
    );
    if (!baseTier) return null;
    const baseReq = Number(baseTier.recharge_amount);
    const baseGift = Number(baseTier.gift_amount);
    const count = Math.floor((amount + 1e-6) / baseReq);
    if (count < 1) return null;
    let totalGift = count * baseGift;
    const cap = Number(campaign.max_gift_cap);
    if (Number.isFinite(cap) && cap > 0 && totalGift > cap) {
      totalGift = cap;
    }
    return Math.round(totalGift * 100) / 100;
  }

  // 2. 满额阶梯 (tier) 或指定额度精准 (exact)
  const isTierMode = mode === 'tier';
  let best: RechargePromoTier | null = null;
  for (const tier of campaign.tiers) {
    const reqAmt = Number(tier.recharge_amount);
    const giftAmt = Number(tier.gift_amount);
    if (!Number.isFinite(reqAmt) || reqAmt <= 0 || !Number.isFinite(giftAmt) || giftAmt <= 0) {
      continue;
    }
    const matched = isTierMode ? amount + 1e-6 >= reqAmt : Math.abs(amount - reqAmt) < 0.005;
    if (matched) {
      if (
        !best ||
        giftAmt > best.gift_amount + 1e-6 ||
        (Math.abs(giftAmt - best.gift_amount) <= 1e-6 && reqAmt > best.recharge_amount)
      ) {
        best = { recharge_amount: reqAmt, gift_amount: giftAmt };
      }
    }
  }
  return best ? Math.round(best.gift_amount * 100) / 100 : null;
}

/**
 * 供用户端充值弹窗调用：计算指定渠道 + 指定充值金额当前可命中的最优活动及赠送金
 */
export function matchActivePromotionForChannel(
  campaigns: RechargePromoCampaign[] | undefined,
  paymentMethod: string,
  amount: number,
): { campaign: RechargePromoCampaign; giftAmount: number } | null {
  if (!Array.isArray(campaigns) || campaigns.length === 0 || !(amount > 0)) return null;
  const nowMs = Date.now();
  let best: { campaign: RechargePromoCampaign; giftAmount: number } | null = null;

  for (const c of campaigns) {
    if (!isCampaignActiveNow(c, nowMs)) continue;
    if (!promoChannelMatches(c.channels, paymentMethod)) continue;
    const gift = matchTierGift(c, amount);
    if (gift && gift > 0) {
      if (!best || gift > best.giftAmount) {
        best = { campaign: c, giftAmount: gift };
      }
    }
  }
  return best;
}

/**
 * 供用户端充值弹窗调用：获取当前渠道所有生效中的营销活动完整对象列表（保留活动归属、封顶、限次等关键特性）
 */
export interface ActivePromoCampaignInfo {
  id: string;
  name: string;
  matchMode: string;
  maxGiftCap?: number | null;
  limitType: string;
  maxTimesPerUser: number;
  endTime: string;
  isPermanent?: boolean;
  tiers: Array<{ recharge_amount: number; gift_amount: number }>;
}

export function getActiveChannelCampaigns(
  campaigns: RechargePromoCampaign[] | undefined,
  paymentMethod: string,
): ActivePromoCampaignInfo[] {
  if (!Array.isArray(campaigns) || campaigns.length === 0) return [];
  const nowMs = Date.now();
  const list: ActivePromoCampaignInfo[] = [];

  for (const c of campaigns) {
    if (!isCampaignActiveNow(c, nowMs)) continue;
    if (!promoChannelMatches(c.channels, paymentMethod)) continue;
    const validTiers = (c.tiers || [])
      .map((t) => ({
        recharge_amount: Number(t.recharge_amount) || 0,
        gift_amount: Number(t.gift_amount) || 0,
      }))
      .filter((t) => t.recharge_amount > 0 && t.gift_amount > 0);
    if (validTiers.length === 0) continue;

    list.push({
      id: c.id,
      name: c.name,
      matchMode: c.match_mode || 'tier',
      maxGiftCap: c.max_gift_cap,
      limitType: c.limit_type || 'unlimited',
      maxTimesPerUser: c.max_times_per_user || 1,
      endTime: c.end_time,
      isPermanent: isPermanentPromo(c),
      tiers: validTiers.sort((a, b) => a.recharge_amount - b.recharge_amount),
    });
  }
  return list;
}

/**
 * 供用户端充值弹窗调用：获取当前渠道所有生效中的活动档位列表（按充值门槛升序去重取最高赠金）
 */
export function getActiveChannelPromoTiers(
  campaigns: RechargePromoCampaign[] | undefined,
  paymentMethod: string,
): Array<{ recharge_amount: number; gift_amount: number; campaignName: string; matchMode: string }> {
  if (!Array.isArray(campaigns) || campaigns.length === 0) return [];
  const nowMs = Date.now();
  const map = new Map<string, { recharge_amount: number; gift_amount: number; campaignName: string; matchMode: string }>();

  for (const c of campaigns) {
    if (!isCampaignActiveNow(c, nowMs)) continue;
    if (!promoChannelMatches(c.channels, paymentMethod)) continue;
    for (const t of c.tiers || []) {
      const rAmt = Number(t.recharge_amount);
      const gAmt = Number(t.gift_amount);
      if (!(rAmt > 0 && gAmt > 0)) continue;
      const key = rAmt.toFixed(2);
      const prev = map.get(key);
      if (!prev || gAmt > prev.gift_amount) {
        map.set(key, {
          recharge_amount: rAmt,
          gift_amount: gAmt,
          campaignName: c.name,
          matchMode: c.match_mode || 'tier',
        });
      }
    }
  }
  return Array.from(map.values()).sort((a, b) => a.recharge_amount - b.recharge_amount);
}

interface RechargePromotionsTabProps {
  campaigns: RechargePromoCampaign[];
  currencySymbol: string;
  onSave: (nextCampaigns: RechargePromoCampaign[]) => Promise<void>;
}

const RechargePromotionsTab: React.FC<RechargePromotionsTabProps> = ({
  campaigns,
  currencySymbol,
  onSave,
}) => {
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';

  const promoChannelOptions = useMemo(() => getPromoChannelOptions(t), [t]);
  const channelMap = useMemo(() => getChannelMap(t), [t]);
  const matchModeCards = useMemo(() => getMatchModeCards(t), [t]);
  const limitTypeOptions = useMemo(() => getLimitTypeOptions(t), [t]);
  const quickNamePresets = useMemo(() => getQuickNamePresets(t), [t]);

  const [modalOpen, setModalOpen] = useState(false);
  const [editingCampaign, setEditingCampaign] = useState<RechargePromoCampaign | null>(null);
  const [saving, setSaving] = useState(false);
  const [togglingId, setTogglingId] = useState<string | null>(null);
  const [tiers, setTiers] = useState<RechargePromoTier[]>([{ recharge_amount: 100, gift_amount: 1 }]);
  const [isPermanent, setIsPermanent] = useState(false);
  const [statusFilter, setStatusFilter] = useState<'all' | 'active' | 'pending' | 'inactive'>('all');
  const [showRuleDetail, setShowRuleDetail] = useState(false);

  const [form] = Form.useForm();
  const watchedLimitType = Form.useWatch('limit_type', form);
  const watchedMatchMode = Form.useWatch('match_mode', form);
  const watchedChannels: string[] = Form.useWatch('channels', form) || [];
  const watchedMaxGiftCap = Form.useWatch('max_gift_cap', form);

  const openCreateModal = () => {
    setEditingCampaign(null);
    setIsPermanent(false);
    const start = dayjs().startOf('minute');
    const end = dayjs().add(7, 'day').endOf('day');
    setTiers([{ recharge_amount: 100, gift_amount: 1 }]);
    form.setFieldsValue({
      name: '',
      enabled: true,
      time_range: [start, end],
      start_time: start,
      channels: ['alipay', 'wechat', 'lakala'],
      match_mode: 'loop',
      max_gift_cap: undefined,
      limit_type: 'per_user_total',
      max_times_per_user: 1,
    });
    setModalOpen(true);
  };

  const openEditModal = (record: RechargePromoCampaign) => {
    setEditingCampaign(record);
    const start = dayjs(record.start_time);
    const end = dayjs(record.end_time);
    const perm = isPermanentPromo(record);
    setIsPermanent(perm);
    setTiers(
      Array.isArray(record.tiers) && record.tiers.length > 0
        ? record.tiers.map((t) => ({
            recharge_amount: Number(t.recharge_amount) || 0,
            gift_amount: Number(t.gift_amount) || 0,
          }))
        : [{ recharge_amount: 100, gift_amount: 1 }],
    );

    const rawChannels = Array.isArray(record.channels) ? record.channels : [];
    const normalizedChannels = Array.from(
      new Set(
        rawChannels.map((c) => {
          if (c.startsWith('lakala')) return 'lakala';
          if (c.startsWith('allinpay')) return 'allinpay';
          return c;
        }),
      ),
    );

    form.setFieldsValue({
      name: record.name,
      enabled: record.enabled !== false,
      start_time: start.isValid() ? start : dayjs(),
      time_range: [
        start.isValid() ? start : dayjs(),
        end.isValid() && !perm ? end : dayjs().add(7, 'day').endOf('day'),
      ],
      channels: normalizedChannels.length > 0 ? normalizedChannels : rawChannels,
      match_mode: record.match_mode || 'tier',
      max_gift_cap: record.max_gift_cap ?? undefined,
      limit_type: record.limit_type || 'per_user_total',
      max_times_per_user: record.max_times_per_user || 1,
    });
    setModalOpen(true);
  };

  const handleDuplicate = (record: RechargePromoCampaign) => {
    setEditingCampaign(null);
    const start = dayjs().startOf('minute');
    const end = dayjs().add(7, 'day').endOf('day');
    const perm = isPermanentPromo(record);
    setIsPermanent(perm);
    setTiers(
      Array.isArray(record.tiers) && record.tiers.length > 0
        ? record.tiers.map((t) => ({
            recharge_amount: Number(t.recharge_amount) || 0,
            gift_amount: Number(t.gift_amount) || 0,
          }))
        : [{ recharge_amount: 100, gift_amount: 1 }],
    );
    const rawChannels = Array.isArray(record.channels) ? record.channels : [];
    const normalizedChannels = Array.from(
      new Set(
        rawChannels.map((c) => {
          if (c.startsWith('lakala')) return 'lakala';
          if (c.startsWith('allinpay')) return 'allinpay';
          return c;
        }),
      ),
    );
    form.setFieldsValue({
      name: `${record.name} ${t('settings.promo_copy_suffix', '(副本)')}`,
      enabled: true,
      start_time: start,
      time_range: [start, end],
      channels: normalizedChannels.length > 0 ? normalizedChannels : rawChannels,
      match_mode: record.match_mode || 'loop',
      max_gift_cap: record.max_gift_cap ?? undefined,
      limit_type: record.limit_type || 'per_user_total',
      max_times_per_user: record.max_times_per_user || 1,
    });
    setModalOpen(true);
  };

  const handleToggleEnabled = async (record: RechargePromoCampaign, enabled: boolean) => {
    setTogglingId(record.id);
    try {
      const next = campaigns.map((c) => (c.id === record.id ? { ...c, enabled } : c));
      await onSave(next);
      message.success(enabled ? t('settings.promo_enabled_toast', '活动已开启') : t('settings.promo_disabled_toast', '活动已停用'));
    } catch (e) {
      console.error(e);
    } finally {
      setTogglingId(null);
    }
  };

  const handleDelete = async (id: string) => {
    setSaving(true);
    try {
      const next = campaigns.filter((c) => c.id !== id);
      await onSave(next);
      message.success(t('settings.promo_deleted_toast', '营销活动已删除'));
    } catch (e) {
      console.error(e);
    } finally {
      setSaving(false);
    }
  };

  const applyTimePreset = (days: number | 'month_end' | 'permanent') => {
    const currentRange = form.getFieldValue('time_range');
    const currentStart: Dayjs =
      (isPermanent ? form.getFieldValue('start_time') : currentRange?.[0]) || dayjs();
    const validStart = currentStart.isValid() ? currentStart : dayjs();

    if (days === 'permanent') {
      setIsPermanent(true);
      form.setFieldValue('start_time', validStart);
      return;
    }
    setIsPermanent(false);
    const end =
      days === 'month_end'
        ? validStart.endOf('month')
        : validStart.add(days, 'day').endOf('day');
    form.setFieldValue('time_range', [validStart, end]);
  };

  const handleSaveModal = async () => {
    try {
      const values = await form.validateFields();
      let startTimeIso = '';
      let endTimeIso = '';

      if (isPermanent) {
        const startVal = values.start_time as Dayjs | undefined;
        if (!startVal || !startVal.isValid()) {
          message.warning(t('settings.promo_start_time_required', '请选择活动生效起始时间'));
          return;
        }
        startTimeIso = startVal.toISOString();
        endTimeIso = '2099-12-31T23:59:59.000Z';
      } else {
        const range = values.time_range as [Dayjs, Dayjs] | undefined;
        if (!range || !range[0] || !range[1]) {
          message.warning(t('settings.promo_time_range_required', '请选择活动起止时间'));
          return;
        }
        if (!range[1].isAfter(range[0])) {
          message.warning(t('settings.promo_end_after_start_warn', '活动结束时间必须晚于开始时间'));
          return;
        }
        startTimeIso = range[0].toISOString();
        endTimeIso = range[1].toISOString();
      }

      const effectiveTiers = values.match_mode === 'loop' ? tiers.slice(0, 1) : tiers;
      if (!Array.isArray(effectiveTiers) || effectiveTiers.length === 0) {
        message.warning(t('settings.promo_tiers_required', '请至少配置一个充值赠金档位'));
        return;
      }
      const normalizedTiers: RechargePromoTier[] = [];
      for (let i = 0; i < effectiveTiers.length; i++) {
        const r = Number(effectiveTiers[i].recharge_amount);
        const g = Number(effectiveTiers[i].gift_amount);
        if (!Number.isFinite(r) || r < 0.01) {
          message.warning(t('settings.promo_tier_recharge_min', '第 {{index}} 个档位的充值额度必须大于或等于 0.01', { index: i + 1 }));
          return;
        }
        if (!Number.isFinite(g) || g < 0.01) {
          message.warning(t('settings.promo_tier_gift_min', '第 {{index}} 个档位的赠送金数量必须大于或等于 0.01', { index: i + 1 }));
          return;
        }
        if (normalizedTiers.some((prev) => Math.abs(prev.recharge_amount - r) < 0.005)) {
          message.warning(t('settings.promo_tier_duplicate', '存在重复的充值额度档位：{{symbol}}{{amount}}', { symbol: currencySymbol, amount: r }));
          return;
        }
        normalizedTiers.push({
          recharge_amount: Math.round(r * 100) / 100,
          gift_amount: Math.round(g * 100) / 100,
        });
      }
      normalizedTiers.sort((a, b) => a.recharge_amount - b.recharge_amount);

      const rawCap = Number(values.max_gift_cap);
      const maxGiftCap =
        values.match_mode === 'loop' && Number.isFinite(rawCap) && rawCap > 0 ? rawCap : undefined;

      const nextItem: RechargePromoCampaign = {
        id: editingCampaign?.id || `promo_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
        name: String(values.name || '').trim(),
        enabled: !!values.enabled,
        start_time: startTimeIso,
        end_time: endTimeIso,
        is_permanent: isPermanent,
        channels: values.channels || [],
        match_mode: values.match_mode || 'tier',
        max_gift_cap: maxGiftCap,
        limit_type: values.limit_type || 'per_user_total',
        max_times_per_user:
          values.limit_type === 'unlimited' ? 1 : Math.max(1, Math.round(Number(values.max_times_per_user) || 1)),
        tiers: normalizedTiers,
        granted_count: editingCampaign?.granted_count || 0,
        granted_amount: editingCampaign?.granted_amount || 0,
      };

      const nextList = editingCampaign
        ? campaigns.map((c) => (c.id === editingCampaign.id ? nextItem : c))
        : [nextItem, ...campaigns];

      setSaving(true);
      await onSave(nextList);
      message.success(editingCampaign ? t('settings.promo_updated_toast', '营销活动已保存更新') : t('settings.promo_created_toast', '营销活动已创建'));
      setModalOpen(false);
    } catch (e) {
      if ((e as { errorFields?: unknown })?.errorFields) return;
      console.error(e);
    } finally {
      setSaving(false);
    }
  };

  const getCampaignLifecycle = (record: RechargePromoCampaign): 'active' | 'pending' | 'inactive' => {
    if (!record.enabled) return 'inactive';
    const now = Date.now();
    const start = dayjs(record.start_time).valueOf();
    if (now < start) return 'pending';
    if (!isPermanentPromo(record)) {
      const end = dayjs(record.end_time).valueOf();
      if (now > end) return 'inactive';
    }
    return 'active';
  };

  const monoTagStyle: React.CSSProperties = {
    margin: 0,
    fontSize: 11,
    fontWeight: 500,
    borderRadius: 5,
    padding: '1px 6px',
    background: isLight ? '#f4f4f5' : '#27272a',
    color: isLight ? '#18181b' : '#e4e4e7',
    border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
  };

  const renderCampaignStatus = (record: RechargePromoCampaign) => {
    if (!record.enabled) {
      return <Badge status="default" text={<Text type="secondary" style={{ fontSize: 12 }}>{t('settings.promo_status_disabled', '已停用')}</Text>} />;
    }
    const now = Date.now();
    const start = dayjs(record.start_time).valueOf();
    if (now < start) {
      return <Badge status="default" text={<Text style={{ fontSize: 12, fontWeight: 500 }}>{t('settings.promo_status_pending', '待开始')}</Text>} />;
    }
    const isPerm = isPermanentPromo(record);
    if (!isPerm) {
      const end = dayjs(record.end_time).valueOf();
      if (now > end) {
        return <Badge status="default" text={<Text type="secondary" style={{ fontSize: 12 }}>{t('settings.promo_status_ended', '已结束')}</Text>} />;
      }
    }
    return (
      <Badge
        color={isLight ? '#18181b' : '#fafafa'}
        text={<Text strong style={{ fontSize: 12 }}>{t('settings.promo_status_active', '进行中')}</Text>}
      />
    );
  };

  const activeCount = campaigns.filter((c) => isCampaignActiveNow(c)).length;
  const totalGrantedAmount = campaigns.reduce((acc, c) => acc + (Number(c.granted_amount) || 0), 0);
  const totalGrantedCount = campaigns.reduce((acc, c) => acc + (Number(c.granted_count) || 0), 0);

  const filteredCampaigns = useMemo(() => {
    if (statusFilter === 'all') return campaigns;
    return campaigns.filter((c) => getCampaignLifecycle(c) === statusFilter);
  }, [campaigns, statusFilter]);

  const cardSurfaceStyle: React.CSSProperties = {
    borderRadius: 10,
    border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
    background: isLight ? '#ffffff' : 'rgba(255, 255, 255, 0.02)',
  };

  const sectionBoxStyle: React.CSSProperties = {
    padding: '10px 12px',
    borderRadius: 8,
    border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
    background: isLight ? '#fafafa' : 'rgba(255, 255, 255, 0.02)',
    marginBottom: 8,
  };

  const columns = [
    {
      title: t('settings.promo_col_name', '活动名称'),
      key: 'name',
      width: 190,
      render: (_: unknown, record: RechargePromoCampaign) => (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <Text
              strong
              style={{ fontSize: 13, cursor: 'pointer' }}
              onClick={() => openEditModal(record)}
            >
              {record.name}
            </Text>
            <Tooltip title={t('settings.promo_edit_tooltip', '编辑活动')}>
              <Button
                type="text"
                size="small"
                icon={<EditOutlined style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)' }} />}
                onClick={() => openEditModal(record)}
                style={{ padding: '0 2px', height: 20, width: 20 }}
              />
            </Tooltip>
          </div>
          <Text type="secondary" style={{ fontSize: 11, fontFamily: 'monospace' }}>
            {record.id}
          </Text>
        </div>
      ),
    },
    {
      title: t('settings.promo_col_channels', '适用支付渠道'),
      key: 'channels',
      width: 210,
      render: (_: unknown, record: RechargePromoCampaign) => {
        const uniqueChannels = Array.from(
          new Map(
            (record.channels || []).map((ch) => {
              const meta = channelMap[ch] || {
                value: ch,
                label: ch,
                subLabel: '',
              };
              return [meta.value, meta];
            }),
          ).values(),
        );
        return (
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
            {uniqueChannels.map((meta) => (
              <span
                key={meta.value}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 4,
                  padding: '1px 6px',
                  borderRadius: 5,
                  fontSize: 11,
                  fontWeight: 500,
                  border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
                  background: isLight ? '#fafafa' : 'rgba(255,255,255,0.04)',
                  color: 'var(--ant-color-text)',
                }}
              >
                {renderChannelSmallIcon(meta.value, 12, 'var(--ant-color-text-secondary)')}
                <span>{meta.label}</span>
              </span>
            ))}
          </div>
        );
      },
    },
    {
      title: t('settings.promo_col_tiers', '充值赠金规则（入赠送金）'),
      key: 'tiers',
      width: 250,
      render: (_: unknown, record: RechargePromoCampaign) => (
        <Space vertical size={3}>
          <Space size={[4, 4]} wrap>
            {(record.tiers || []).map((tItem, idx) => (
              <Tag
                key={idx}
                bordered={false}
                style={{
                  ...monoTagStyle,
                  fontSize: 12,
                  fontWeight: 600,
                }}
              >
                {record.match_mode === 'loop'
                  ? t('settings.promo_tier_tag_loop', '每满 {{symbol}}{{req}} 送 {{symbol}}{{gift}}', {
                      symbol: currencySymbol,
                      req: Number(tItem.recharge_amount).toFixed(2).replace(/\.00$/, ''),
                      gift: Number(tItem.gift_amount).toFixed(2).replace(/\.00$/, ''),
                    })
                  : record.match_mode === 'tier'
                  ? t('settings.promo_tier_tag_tier', '满 {{symbol}}{{req}} 送 {{symbol}}{{gift}}', {
                      symbol: currencySymbol,
                      req: Number(tItem.recharge_amount).toFixed(2).replace(/\.00$/, ''),
                      gift: Number(tItem.gift_amount).toFixed(2).replace(/\.00$/, ''),
                    })
                  : t('settings.promo_tier_tag_exact', '充 {{symbol}}{{req}} 送 {{symbol}}{{gift}}', {
                      symbol: currencySymbol,
                      req: Number(tItem.recharge_amount).toFixed(2).replace(/\.00$/, ''),
                      gift: Number(tItem.gift_amount).toFixed(2).replace(/\.00$/, ''),
                    })}
                {record.match_mode === 'loop' && record.max_gift_cap
                  ? t('settings.promo_tier_tag_cap', ' · 封顶{{symbol}}{{cap}}', { symbol: currencySymbol, cap: record.max_gift_cap })
                  : ''}
              </Tag>
            ))}
          </Space>
          <Text type="secondary" style={{ fontSize: 11 }}>
            {record.match_mode === 'loop'
              ? t('settings.promo_mode_sub_loop', '每满循环 · 多充多送')
              : record.match_mode === 'tier'
              ? t('settings.promo_mode_sub_tier', '满额阶梯 · 按最高档')
              : t('settings.promo_mode_sub_exact', '指定额度 · 定额触发')}
          </Text>
        </Space>
      ),
    },
    {
      title: t('settings.promo_col_time', '有效期与状态'),
      key: 'time',
      width: 195,
      render: (_: unknown, record: RechargePromoCampaign) => {
        const isPerm = isPermanentPromo(record);
        return (
          <Space vertical size={2}>
            {renderCampaignStatus(record)}
            <Text type="secondary" style={{ fontSize: 11, fontFamily: 'monospace', whiteSpace: 'nowrap' }}>
              {t('settings.promo_time_start_prefix', '起：')}{dayjs(record.start_time).format('YYYY-MM-DD HH:mm')}
            </Text>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <Text type="secondary" style={{ fontSize: 11, fontFamily: 'monospace', whiteSpace: 'nowrap' }}>
                {t('settings.promo_time_end_prefix', '止：')}
              </Text>
              {isPerm ? (
                <Tag bordered={false} style={{ ...monoTagStyle, fontSize: 10, padding: '0 5px', lineHeight: '16px' }}>
                  {t('settings.promo_permanent_tag', '长期有效')}
                </Tag>
              ) : (
                <Text type="secondary" style={{ fontSize: 11, fontFamily: 'monospace', whiteSpace: 'nowrap' }}>
                  {dayjs(record.end_time).format('YYYY-MM-DD HH:mm')}
                </Text>
              )}
            </div>
          </Space>
        );
      },
    },
    {
      title: t('settings.promo_col_limit', '参与频次'),
      key: 'limit',
      width: 120,
      render: (_: unknown, record: RechargePromoCampaign) => {
        if (record.limit_type === 'per_user_total') {
          return (
            <Tag bordered={false} style={monoTagStyle}>
              {t('settings.promo_limit_total_tag', '累计 {{count}} 次', { count: record.max_times_per_user || 1 })}
            </Tag>
          );
        }
        if (record.limit_type === 'per_user_daily') {
          return (
            <Tag bordered={false} style={monoTagStyle}>
              {t('settings.promo_limit_daily_tag', '每日 {{count}} 次', { count: record.max_times_per_user || 1 })}
            </Tag>
          );
        }
        return (
          <Tag bordered={false} style={{ ...monoTagStyle, color: 'var(--ant-color-text-secondary)' }}>
            {t('settings.promo_limit_unlimited', '不限次数')}
          </Tag>
        );
      },
    },
    {
      title: t('settings.promo_col_stats', '发放统计'),
      key: 'stats',
      width: 125,
      render: (_: unknown, record: RechargePromoCampaign) => (
        <Space vertical size={1}>
          <Text style={{ fontSize: 12 }}>
            {t('settings.promo_stats_prefix', '已赠')} <Text strong>{record.granted_count || 0}</Text> {t('settings.promo_stats_unit', '笔')}
          </Text>
          <Text strong style={{ fontSize: 12, fontFamily: 'monospace' }}>
            {currencySymbol}
            {(Number(record.granted_amount) || 0).toFixed(2)}
          </Text>
        </Space>
      ),
    },
    {
      title: t('settings.promo_col_switch', '状态开关'),
      key: 'enabled',
      width: 76,
      align: 'center' as const,
      render: (_: unknown, record: RechargePromoCampaign) => (
        <Switch
          size="small"
          checked={record.enabled !== false}
          loading={togglingId === record.id}
          onChange={(checked) => handleToggleEnabled(record, checked)}
        />
      ),
    },
    {
      title: t('common.actions'),
      key: 'action',
      width: 130,
      align: 'right' as const,
      render: (_: unknown, record: RechargePromoCampaign) => {
        const hasGranted = (Number(record.granted_count) || 0) > 0;

        return (
          <Space size={4}>
            <Tooltip title={t('settings.promo_edit_config_tooltip', '编辑活动配置')}>
              <Button
                size="small"
                type="text"
                icon={<EditOutlined />}
                style={{ fontWeight: 500 }}
                onClick={() => openEditModal(record)}
              >
                {t('common.edit')}
              </Button>
            </Tooltip>
            <Tooltip title={t('settings.promo_duplicate_tooltip', '复制并新建相似活动')}>
              <Button
                size="small"
                type="text"
                icon={<CopyOutlined />}
                onClick={() => handleDuplicate(record)}
              />
            </Tooltip>
            {hasGranted ? (
              <Tooltip title={t('settings.promo_delete_locked_tooltip', '该活动已产生赠送金流水，为保障财务对账不可删除，可将其停用或修改')}>
                <span>
                  <Button
                    size="small"
                    type="text"
                    danger
                    disabled
                    icon={<DeleteOutlined />}
                  />
                </span>
              </Tooltip>
            ) : (
              <Popconfirm
                title={t('settings.promo_delete_confirm_title', '确定删除该充值营销活动？')}
                description={t('settings.promo_delete_confirm_desc', '删除后不再触发赠送，已发放的历史赠送金流水不受影响。')}
                okText={t('settings.promo_confirm_delete_btn', '确认删除')}
                cancelText={t('common.cancel')}
                okButtonProps={{ danger: true }}
                onConfirm={() => handleDelete(record.id)}
              >
                <Tooltip title={t('settings.promo_delete_tooltip', '删除活动')}>
                  <Button
                    size="small"
                    type="text"
                    danger
                    icon={<DeleteOutlined />}
                  />
                </Tooltip>
              </Popconfirm>
            )}
          </Space>
        );
      },
    },
  ];

  // 实时计算循环模式模拟预览
  const loopPreviewItems = useMemo(() => {
    const base = tiers[0];
    const req = Number(base?.recharge_amount) || 0;
    const gift = Number(base?.gift_amount) || 0;
    if (!(req > 0 && gift > 0)) return [];
    const cap = Number(watchedMaxGiftCap);
    const hasCap = Number.isFinite(cap) && cap > 0;

    return [1, 2, 5].map((mult) => {
      const sampleAmt = Math.round(req * mult * 100) / 100;
      let sampleGift = Math.round(gift * mult * 100) / 100;
      let capped = false;
      if (hasCap && sampleGift > cap) {
        sampleGift = cap;
        capped = true;
      }
      return { sampleAmt, sampleGift, capped };
    });
  }, [tiers, watchedMaxGiftCap]);

  const activeBorderColor = isLight ? '#18181b' : '#e4e4e7';
  const idleBorderColor = isLight ? '#e4e4e7' : '#27272a';
  const activeSurfaceBg = isLight ? '#f4f4f5' : 'rgba(255, 255, 255, 0.08)';
  const idleSurfaceBg = isLight ? '#ffffff' : 'rgba(255, 255, 255, 0.02)';

  return (
    <div style={{ maxWidth: 1160 }}>
      {/* 顶部统计指标卡 */}
      <Row gutter={[10, 10]} style={{ marginBottom: 12 }}>
        <Col xs={12} sm={6}>
          <div style={{ ...cardSurfaceStyle, padding: '10px 14px' }}>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 2 }}>
              {t('settings.promo_stat_total_campaigns', '配置活动总数')}
            </Text>
            <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between' }}>
              <span style={{ fontSize: 20, fontWeight: 700, lineHeight: 1.2 }}>{campaigns.length}</span>
              <Text type="secondary" style={{ fontSize: 11 }}>{t('settings.promo_stat_rules_unit', '项规则')}</Text>
            </div>
          </div>
        </Col>
        <Col xs={12} sm={6}>
          <div style={{ ...cardSurfaceStyle, padding: '10px 14px' }}>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 2 }}>
              {t('settings.promo_stat_active_campaigns', '当前生效进行中')}
            </Text>
            <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between' }}>
              <span style={{ fontSize: 20, fontWeight: 700, lineHeight: 1.2 }}>
                {activeCount}
              </span>
              <Badge
                color={activeCount > 0 ? (isLight ? '#18181b' : '#fafafa') : undefined}
                status={activeCount > 0 ? undefined : 'default'}
                text={<span style={{ fontSize: 11, color: 'var(--ant-color-text-tertiary)' }}>{activeCount > 0 ? t('settings.promo_stat_live', '实时生效') : t('settings.promo_stat_none_active', '暂无进行中')}</span>}
              />
            </div>
          </div>
        </Col>
        <Col xs={12} sm={6}>
          <div style={{ ...cardSurfaceStyle, padding: '10px 14px' }}>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 2 }}>
              {t('settings.promo_stat_granted_count', '累计触发赠送笔数')}
            </Text>
            <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between' }}>
              <span style={{ fontSize: 20, fontWeight: 700, lineHeight: 1.2 }}>{totalGrantedCount}</span>
              <Text type="secondary" style={{ fontSize: 11 }}>{t('settings.promo_stat_orders_unit', '笔订单')}</Text>
            </div>
          </div>
        </Col>
        <Col xs={12} sm={6}>
          <div style={{ ...cardSurfaceStyle, padding: '10px 14px' }}>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 2 }}>
              {t('settings.promo_stat_granted_amount', '累计发放赠送金总额')}
            </Text>
            <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between' }}>
              <span style={{ fontSize: 20, fontWeight: 700, lineHeight: 1.2, fontFamily: 'monospace' }}>
                {currencySymbol}{totalGrantedAmount.toFixed(2)}
              </span>
              <Text type="secondary" style={{ fontSize: 11 }}>{t('settings.promo_stat_gift_wallet', '入赠送金钱包')}</Text>
            </div>
          </div>
        </Col>
      </Row>

      {/* 精简说明条（可展开详情） */}
      <div
        style={{
          ...cardSurfaceStyle,
          padding: '8px 14px',
          marginBottom: 12,
          background: isLight ? '#fafafa' : 'rgba(255, 255, 255, 0.02)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
            <InfoCircleOutlined style={{ color: 'var(--ant-color-text-secondary)', fontSize: 13 }} />
            <Text style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)' }}>
              {t('settings.promo_notice_summary_prefix', '达标奖励自动发放至用户')}<strong style={{ color: 'var(--ant-color-text)' }}>{t('settings.promo_notice_gift_wallet', '「赠送金」钱包')}</strong>{t('settings.promo_notice_summary_suffix', '；按订单创建时间判定有效期，单笔自动命中最高档（不叠加、不计返佣与开票）。')}
            </Text>
          </div>
          <Button
            type="text"
            size="small"
            style={{ padding: '0 6px', height: 22, fontSize: 12, color: 'var(--ant-color-text-secondary)' }}
            onClick={() => setShowRuleDetail((prev) => !prev)}
          >
            {showRuleDetail ? t('settings.promo_collapse_rules', '收起细则') : t('settings.promo_expand_rules', '核算细则')}
          </Button>
        </div>
        {showRuleDetail && (
          <div
            style={{
              marginTop: 6,
              paddingTop: 6,
              borderTop: `1px dashed ${idleBorderColor}`,
              fontSize: 12,
              lineHeight: 1.7,
              color: 'var(--ant-color-text-secondary)',
            }}
          >
            <div>1. <strong>{t('settings.promo_rule_detail_1_title', '入账与对账')}</strong>：{t('settings.promo_rule_detail_1_desc', '支付成功后自动发放至「赠送金」钱包，并在「财务管理 → 赠送金明细」生成关联订单号与活动 ID 的流水。')}</div>
            <div>2. <strong>{t('settings.promo_rule_detail_2_title', '时间锚定')}</strong>：{t('settings.promo_rule_detail_2_desc', '以充值订单创建时间判定资格，回调延迟或次日人工核单入账均正常履约。')}</div>
            <div>3. <strong>{t('settings.promo_rule_detail_3_title', '零亏损隔离')}</strong>：{t('settings.promo_rule_detail_3_desc', '单笔订单最多触发一个最优活动；手续费与购卡券不计入活动本金；赠送金不计返佣与开票。')}</div>
          </div>
        )}
      </div>

      {/* 列表主卡片：顶栏筛选 + 操作栏 + 表格 */}
      <div style={{ ...cardSurfaceStyle, overflow: 'hidden' }}>
        <div
          style={{
            padding: '10px 14px',
            borderBottom: `1px solid ${idleBorderColor}`,
            display: 'flex',
            flexWrap: 'wrap',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 10,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <GiftOutlined style={{ color: 'var(--ant-color-text)', fontSize: 15 }} />
              <Text strong style={{ fontSize: 14 }}>
                {t('settings.promo_list_title', '充值营销活动列表')}
              </Text>
            </div>

            {/* 分段状态筛选胶囊 */}
            <div
              style={{
                display: 'inline-flex',
                padding: 2,
                borderRadius: 7,
                background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.05)',
                border: `1px solid ${idleBorderColor}`,
              }}
            >
              {(
                [
                  { key: 'all', label: t('settings.promo_filter_all', '全部 ({{count}})', { count: campaigns.length }) },
                  { key: 'active', label: t('settings.promo_filter_active', '进行中 ({{count}})', { count: activeCount }) },
                  { key: 'pending', label: t('settings.promo_status_pending', '待开始') },
                  { key: 'inactive', label: t('settings.promo_filter_inactive', '已停用/结束') },
                ] as const
              ).map((tab) => {
                const active = statusFilter === tab.key;
                return (
                  <button
                    key={tab.key}
                    type="button"
                    onClick={() => setStatusFilter(tab.key)}
                    style={{
                      border: 'none',
                      outline: 'none',
                      cursor: 'pointer',
                      padding: '2px 10px',
                      borderRadius: 5,
                      fontSize: 12,
                      fontWeight: active ? 600 : 400,
                      background: active
                        ? isLight
                          ? '#ffffff'
                          : '#27272a'
                        : 'transparent',
                      color: active ? 'var(--ant-color-text)' : 'var(--ant-color-text-secondary)',
                      boxShadow: active ? '0 1px 2px rgba(0,0,0,0.08)' : 'none',
                      transition: 'all 0.15s ease',
                    }}
                  >
                    {tab.label}
                  </button>
                );
              })}
            </div>
          </div>

          <Button type="primary" size="small" icon={<PlusOutlined />} onClick={openCreateModal} style={{ borderRadius: 6, height: 28, padding: '0 12px' }}>
            {t('settings.promo_create_btn', '新建营销活动')}
          </Button>
        </div>

        <Table
          rowKey="id"
          dataSource={filteredCampaigns}
          columns={columns}
          pagination={false}
          size="small"
          scroll={{ x: 'max-content' }}
          locale={{
            emptyText: (
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description={
                  statusFilter === 'all'
                    ? t('settings.promo_empty_all', '暂未配置充值营销活动，点击右上角「新建营销活动」开始配置')
                    : t('settings.promo_empty_filtered', '当前筛选状态下暂无营销活动')
                }
              />
            ),
          }}
        />
      </div>

      {/* 新建 / 编辑充值营销活动 Modal（黑白灰极简紧凑版） */}
      <Modal
        title={
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <div
              style={{
                width: 28,
                height: 28,
                borderRadius: 7,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                background: isLight ? '#f4f4f5' : '#27272a',
                border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
              }}
            >
              <GiftOutlined style={{ color: isLight ? '#18181b' : '#fafafa', fontSize: 14 }} />
            </div>
            <div>
              <div style={{ fontSize: 14, fontWeight: 600, lineHeight: 1.25 }}>
                {editingCampaign ? t('settings.promo_modal_edit_title', '编辑充值营销活动') : t('settings.promo_modal_create_title', '新建充值营销活动')}
              </div>
              <div style={{ fontSize: 11, fontWeight: 400, color: 'var(--ant-color-text-tertiary)' }}>
                {editingCampaign
                  ? t('settings.promo_modal_edit_desc', '修改「{{name}}」，保存后对后续新订单生效', { name: editingCampaign.name })
                  : t('settings.promo_modal_create_desc', '按支付渠道配置充值满赠或每满循环加赠规则')}
              </div>
            </div>
          </div>
        }
        open={modalOpen}
        onCancel={() => setModalOpen(false)}
        onOk={handleSaveModal}
        confirmLoading={saving}
        okText={editingCampaign ? t('settings.save_changes', '保存修改') : t('settings.promo_save_btn', '保存活动')}
        cancelText={t('common.cancel')}
        width={680}
        destroyOnHidden
      >
        <Form form={form} layout="vertical" style={{ marginTop: 10 }}>
          {/* 模块 1：活动名称 + 启用状态 */}
          <div style={sectionBoxStyle}>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                flexWrap: 'wrap',
                marginBottom: 6,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                <span style={{ fontWeight: 600, fontSize: 12 }}>
                  <span style={{ color: '#ff4d4f', marginRight: 3 }}>*</span>
                  {t('settings.promo_col_name', '活动名称')}
                </span>
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                  {quickNamePresets.map((preset) => (
                    <span
                      key={preset}
                      onClick={() => form.setFieldValue('name', preset)}
                      style={{
                        fontSize: 11,
                        padding: '0 6px',
                        lineHeight: '18px',
                        borderRadius: 4,
                        cursor: 'pointer',
                        border: `1px solid ${idleBorderColor}`,
                        background: idleSurfaceBg,
                        color: 'var(--ant-color-text-secondary)',
                      }}
                    >
                      {preset}
                    </span>
                  ))}
                </div>
              </div>
            </div>

            <Row gutter={10} align="middle">
              <Col xs={24} sm={17}>
                <Form.Item
                  name="name"
                  rules={[{ required: true, whitespace: true, message: t('settings.promo_name_required', '请输入活动名称') }]}
                  style={{ marginBottom: 0 }}
                >
                  <Input
                    placeholder={t('settings.promo_name_placeholder', '如：拉卡拉双十一特惠、周末充值加赠')}
                    maxLength={48}
                    allowClear
                  />
                </Form.Item>
              </Col>
              <Col xs={24} sm={7}>
                <div
                  style={{
                    height: 32,
                    padding: '0 10px',
                    borderRadius: 6,
                    border: `1px solid ${idleBorderColor}`,
                    background: idleSurfaceBg,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                  }}
                >
                  <span style={{ fontSize: 12, fontWeight: 500 }}>{t('settings.promo_enabled_label', '启用状态')}</span>
                  <Form.Item name="enabled" valuePropName="checked" noStyle>
                    <Switch size="small" />
                  </Form.Item>
                </div>
              </Col>
            </Row>
          </div>

          {/* 模块 2：生效时间范围 + 快捷预设 */}
          <div style={sectionBoxStyle}>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                flexWrap: 'wrap',
                gap: 6,
                marginBottom: 6,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <span style={{ fontWeight: 600, fontSize: 12 }}>
                  <span style={{ color: '#ff4d4f', marginRight: 3 }}>*</span>
                  {isPermanent ? t('settings.promo_effective_time_perm', '生效时间（长期有效）') : t('settings.promo_effective_time_range', '生效时间范围')}
                </span>
                <span style={{ fontSize: 11, color: 'var(--ant-color-text-tertiary)' }}>
                  {isPermanent ? t('settings.promo_effective_hint_perm', '自起始时间起持续生效') : t('settings.promo_effective_hint_range', '按订单创建时间判定')}
                </span>
              </div>

              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                {(
                  [
                    { label: t('settings.promo_preset_7d', '7天'), val: 7 as const },
                    { label: t('settings.promo_preset_15d', '15天'), val: 15 as const },
                    { label: t('settings.promo_preset_30d', '30天'), val: 30 as const },
                    { label: t('settings.promo_preset_month_end', '本月底'), val: 'month_end' as const },
                  ]
                ).map((item) => (
                  <button
                    key={item.label}
                    type="button"
                    onClick={() => applyTimePreset(item.val)}
                    style={{
                      fontSize: 11,
                      padding: '1px 7px',
                      borderRadius: 4,
                      cursor: 'pointer',
                      border: `1px solid ${idleBorderColor}`,
                      background: !isPermanent ? idleSurfaceBg : 'transparent',
                      color: 'var(--ant-color-text-secondary)',
                    }}
                  >
                    {item.label}
                  </button>
                ))}

                <button
                  type="button"
                  onClick={() => {
                    if (isPermanent) {
                      applyTimePreset(7);
                    } else {
                      applyTimePreset('permanent');
                    }
                  }}
                  style={{
                    fontSize: 11,
                    fontWeight: isPermanent ? 600 : 400,
                    padding: '1px 8px',
                    borderRadius: 4,
                    cursor: 'pointer',
                    border: `1px solid ${isPermanent ? activeBorderColor : idleBorderColor}`,
                    background: isPermanent
                      ? isLight
                        ? '#18181b'
                        : '#fafafa'
                      : idleSurfaceBg,
                    color: isPermanent
                      ? isLight
                        ? '#ffffff'
                        : '#09090b'
                      : 'var(--ant-color-text-secondary)',
                  }}
                >
                  {isPermanent ? t('settings.promo_permanent_checked', '✓ 长期有效') : t('settings.promo_permanent_tag', '长期有效')}
                </button>
              </div>
            </div>

            {isPermanent ? (
              <Form.Item
                name="start_time"
                noStyle
                rules={[{ required: true, message: t('settings.promo_start_time_required', '请选择活动生效起始时间') }]}
              >
                <DatePicker
                  showTime
                  format="YYYY-MM-DD HH:mm:ss"
                  style={{ width: '100%' }}
                  placeholder={t('settings.promo_start_time_placeholder', '选择活动生效起始时间')}
                />
              </Form.Item>
            ) : (
              <Form.Item
                name="time_range"
                noStyle
                rules={[{ required: true, message: t('settings.promo_range_picker_required', '请选择活动开始与结束时间') }]}
              >
                <RangePicker
                  showTime
                  format="YYYY-MM-DD HH:mm:ss"
                  style={{ width: '100%' }}
                  placeholder={[t('settings.promo_range_start_placeholder', '开始时间'), t('settings.promo_range_end_placeholder', '结束时间')]}
                />
              </Form.Item>
            )}
          </div>

          {/* 模块 3：指定支付渠道（4列紧凑黑白灰多选） */}
          <div style={sectionBoxStyle}>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                flexWrap: 'wrap',
                gap: 6,
                marginBottom: 6,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <span style={{ fontWeight: 600, fontSize: 12 }}>
                  <span style={{ color: '#ff4d4f', marginRight: 3 }}>*</span>
                  {t('settings.promo_channels_section_title', '指定支付渠道')}
                </span>
                <span
                  style={{
                    fontSize: 11,
                    padding: '0 6px',
                    lineHeight: '18px',
                    borderRadius: 4,
                    background: isLight ? '#e4e4e7' : '#27272a',
                    color: 'var(--ant-color-text-secondary)',
                  }}
                >
                  {t('settings.promo_channels_selected_count', '已选 {{selected}}/{{total}}', { selected: watchedChannels.length, total: promoChannelOptions.length })}
                </span>
              </div>
              <Space size={2}>
                <Button
                  type="text"
                  size="small"
                  style={{ fontSize: 11, height: 22, padding: '0 6px' }}
                  onClick={() =>
                    form.setFieldValue(
                      'channels',
                      promoChannelOptions.map((o) => o.value),
                    )
                  }
                >
                  {t('common.select_all')}
                </Button>
                <Button
                  type="text"
                  size="small"
                  style={{ fontSize: 11, height: 22, padding: '0 6px' }}
                  onClick={() => form.setFieldValue('channels', ['alipay', 'wechat', 'lakala'])}
                >
                  {t('settings.promo_channels_mainstream_qr', '主流扫码')}
                </Button>
                <Button
                  type="text"
                  size="small"
                  style={{ fontSize: 11, height: 22, padding: '0 6px' }}
                  onClick={() => form.setFieldValue('channels', [])}
                >
                  {t('common.clear')}
                </Button>
              </Space>
            </div>

            <Form.Item
              name="channels"
              style={{ marginBottom: 0 }}
              rules={[{ required: true, message: t('settings.promo_channels_required', '请至少选择一个适用支付渠道') }]}
            >
              <Input type="hidden" />
            </Form.Item>
            <Row gutter={[6, 6]}>
              {promoChannelOptions.map((opt) => {
                const checked = watchedChannels.includes(opt.value);
                return (
                  <Col xs={12} sm={6} key={opt.value}>
                    <div
                      onClick={() => {
                        const current: string[] = form.getFieldValue('channels') || [];
                        const next = current.includes(opt.value)
                          ? current.filter((v) => v !== opt.value)
                          : [...current, opt.value];
                        form.setFieldValue('channels', next);
                        form.validateFields(['channels']).catch(() => {});
                      }}
                      style={{
                        padding: '6px 8px',
                        borderRadius: 6,
                        cursor: 'pointer',
                        userSelect: 'none',
                        display: 'flex',
                        alignItems: 'center',
                        gap: 7,
                        border: checked
                          ? `1.5px solid ${activeBorderColor}`
                          : `1px solid ${idleBorderColor}`,
                        background: checked ? activeSurfaceBg : idleSurfaceBg,
                        transition: 'all 0.12s ease',
                      }}
                    >
                      <span
                        style={{
                          width: 14,
                          height: 14,
                          borderRadius: 3,
                          flexShrink: 0,
                          display: 'inline-flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          border: checked
                            ? `1px solid ${isLight ? '#18181b' : '#fafafa'}`
                            : `1px solid ${isLight ? '#d4d4d8' : '#52525b'}`,
                          background: checked ? (isLight ? '#18181b' : '#fafafa') : 'transparent',
                          color: isLight ? '#ffffff' : '#09090b',
                        }}
                      >
                        {checked && <CheckOutlined style={{ fontSize: 9 }} />}
                      </span>
                      {renderChannelSmallIcon(
                        opt.value,
                        15,
                        checked ? 'var(--ant-color-text)' : 'var(--ant-color-text-secondary)',
                      )}
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div style={{ fontSize: 12, fontWeight: checked ? 600 : 500, lineHeight: 1.2 }}>
                          {opt.label}
                        </div>
                        <div
                          style={{
                            fontSize: 10,
                            color: 'var(--ant-color-text-tertiary)',
                            whiteSpace: 'nowrap',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                          }}
                        >
                          {opt.subLabel}
                        </div>
                      </div>
                    </div>
                  </Col>
                );
              })}
            </Row>
          </div>

          {/* 模块 4：充值额度匹配方式（3列紧凑单色卡片） */}
          <div style={sectionBoxStyle}>
            <div style={{ fontWeight: 600, fontSize: 12, marginBottom: 6 }}>
              {t('settings.promo_match_mode_title', '额度匹配方式')}
            </div>
            <Form.Item name="match_mode" noStyle>
              <Input type="hidden" />
            </Form.Item>
            <Row gutter={[8, 8]}>
              {matchModeCards.map((card) => {
                const selected = (watchedMatchMode || 'loop') === card.value;
                return (
                  <Col xs={24} sm={8} key={card.value}>
                    <div
                      onClick={() => {
                        form.setFieldValue('match_mode', card.value);
                        if (card.value === 'loop' && tiers.length > 1) {
                          setTiers((prev) => [prev[0]]);
                        }
                      }}
                      style={{
                        height: '100%',
                        padding: '7px 10px',
                        borderRadius: 6,
                        cursor: 'pointer',
                        userSelect: 'none',
                        border: selected
                          ? `1.5px solid ${activeBorderColor}`
                          : `1px solid ${idleBorderColor}`,
                        background: selected ? activeSurfaceBg : idleSurfaceBg,
                        transition: 'all 0.12s ease',
                      }}
                    >
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 4,
                          marginBottom: 3,
                        }}
                      >
                        <span style={{ fontSize: 12, fontWeight: 600 }}>{card.title}</span>
                        {selected ? (
                          <CheckCircleFilled style={{ color: isLight ? '#18181b' : '#fafafa', fontSize: 13 }} />
                        ) : (
                          <span
                            style={{
                              fontSize: 10,
                              padding: '0 5px',
                              borderRadius: 4,
                              background: isLight ? '#f4f4f5' : '#27272a',
                              color: 'var(--ant-color-text-tertiary)',
                            }}
                          >
                            {card.badge}
                          </span>
                        )}
                      </div>
                      <div style={{ fontSize: 11, color: 'var(--ant-color-text-secondary)', lineHeight: 1.35 }}>
                        {card.desc}
                      </div>
                    </div>
                  </Col>
                );
              })}
            </Row>
          </div>

          {/* 模块 5：参与次数限制 + 单笔封顶控制（单行紧凑排版） */}
          <div style={sectionBoxStyle}>
            <Row gutter={12} align="middle">
              <Col xs={24} sm={watchedMatchMode === 'loop' ? 15 : 24}>
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    marginBottom: 6,
                  }}
                >
                  <span style={{ fontWeight: 600, fontSize: 12 }}>{t('settings.promo_user_limit_title', '单用户参与限制')}</span>
                  <span style={{ fontSize: 11, color: 'var(--ant-color-text-tertiary)' }}>
                    {limitTypeOptions.find((o) => o.value === (watchedLimitType || 'per_user_total'))?.desc}
                  </span>
                </div>
                <Form.Item name="limit_type" noStyle>
                  <Input type="hidden" />
                </Form.Item>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'nowrap' }}>
                  <div
                    style={{
                      display: 'inline-flex',
                      padding: 2,
                      borderRadius: 6,
                      background: isLight ? '#f4f4f5' : '#18181b',
                      border: `1px solid ${idleBorderColor}`,
                    }}
                  >
                    {limitTypeOptions.map((opt) => {
                      const active = (watchedLimitType || 'per_user_total') === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          onClick={() => form.setFieldValue('limit_type', opt.value)}
                          style={{
                            border: 'none',
                            outline: 'none',
                            padding: '4px 10px',
                            borderRadius: 4,
                            cursor: 'pointer',
                            fontSize: 12,
                            fontWeight: active ? 600 : 400,
                            background: active
                              ? isLight
                                ? '#18181b'
                                : '#fafafa'
                              : 'transparent',
                            color: active
                              ? isLight
                                ? '#ffffff'
                                : '#09090b'
                              : 'var(--ant-color-text-secondary)',
                            transition: 'all 0.12s ease',
                          }}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>

                  {watchedLimitType && watchedLimitType !== 'unlimited' && (
                    <Form.Item
                      name="max_times_per_user"
                      noStyle
                      rules={[{ required: true, message: t('settings.promo_max_times_required', '请输入次数上限') }]}
                    >
                      <InputNumber
                        min={1}
                        max={10000}
                        precision={0}
                        style={{ width: 96 }}
                        suffix={t('settings.promo_times_unit', '次')}
                      />
                    </Form.Item>
                  )}
                </div>
              </Col>

              {watchedMatchMode === 'loop' && (
                <Col xs={24} sm={9}>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      marginBottom: 6,
                    }}
                  >
                    <span style={{ fontWeight: 600, fontSize: 12 }}>
                      {t('settings.promo_single_cap_label', '单笔封顶 ({{symbol}})', { symbol: currencySymbol })}
                    </span>
                    <span style={{ fontSize: 11, color: 'var(--ant-color-text-tertiary)' }}>
                      {t('settings.promo_no_cap_short', '留空不封顶')}
                    </span>
                  </div>
                  <Form.Item name="max_gift_cap" style={{ marginBottom: 0 }}>
                    <InputNumber
                      min={0}
                      precision={2}
                      prefix={currencySymbol}
                      placeholder={t('settings.promo_no_cap_placeholder', '留空或 0 不封顶')}
                      style={{ width: '100%' }}
                    />
                  </Form.Item>
                </Col>
              )}
            </Row>
          </div>

          {/* 模块 6：档位配置与实时预览（黑白灰单色风） */}
          <div style={{ ...sectionBoxStyle, marginBottom: 2 }}>
            {watchedMatchMode === 'loop' ? (
              <>
                <div
                  style={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    flexWrap: 'wrap',
                    gap: 6,
                    marginBottom: 6,
                  }}
                >
                  <span style={{ fontWeight: 600, fontSize: 12 }}>
                    {t('settings.promo_loop_base_tier_title', '循环基准档位（单位：{{symbol}}）', { symbol: currencySymbol })}
                  </span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                    <Text type="secondary" style={{ fontSize: 11 }}>{t('settings.promo_quick_prefix', '快捷：')}</Text>
                    {[
                      { r: 100, g: 1, label: t('settings.promo_preset_tier_100_1', '满100送1') },
                      { r: 100, g: 2, label: t('settings.promo_preset_tier_100_2', '满100送2') },
                      { r: 100, g: 5, label: t('settings.promo_preset_tier_100_5', '满100送5') },
                      { r: 100, g: 10, label: t('settings.promo_preset_tier_100_10', '满100送10') },
                    ].map((preset) => (
                      <span
                        key={preset.label}
                        onClick={() => setTiers([{ recharge_amount: preset.r, gift_amount: preset.g }])}
                        style={{
                          fontSize: 11,
                          padding: '0 6px',
                          lineHeight: '18px',
                          borderRadius: 4,
                          cursor: 'pointer',
                          border: `1px solid ${idleBorderColor}`,
                          background: idleSurfaceBg,
                          color: 'var(--ant-color-text-secondary)',
                        }}
                      >
                        {preset.label}
                      </span>
                    ))}
                  </div>
                </div>

                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 8,
                    flexWrap: 'wrap',
                    padding: '7px 10px',
                    borderRadius: 6,
                    background: idleSurfaceBg,
                    border: `1px solid ${idleBorderColor}`,
                  }}
                >
                  <Tag bordered={false} style={{ ...monoTagStyle, fontWeight: 600 }}>
                    {t('settings.promo_loop_base_tag', '循环基准')}
                  </Tag>
                  <Text style={{ fontSize: 12 }}>{t('settings.promo_single_every_full', '单笔每满')}</Text>
                  <InputNumber
                    min={0.01}
                    step={10}
                    precision={2}
                    prefix={currencySymbol}
                    value={tiers[0]?.recharge_amount ?? 100}
                    style={{ width: 130 }}
                    placeholder={t('settings.promo_recharge_base_placeholder', '充值基数')}
                    onChange={(val) =>
                      setTiers([{
                        recharge_amount: Number(val) || 0,
                        gift_amount: Number(tiers[0]?.gift_amount) || 0,
                      }])
                    }
                  />
                  <Text style={{ fontSize: 12 }}>{t('settings.promo_gift_verb', '送赠金')}</Text>
                  <InputNumber
                    min={0.01}
                    step={1}
                    precision={2}
                    prefix={currencySymbol}
                    value={tiers[0]?.gift_amount ?? 1}
                    style={{ width: 130 }}
                    placeholder={t('settings.promo_gift_amount_placeholder', '赠送金额')}
                    onChange={(val) =>
                      setTiers([{
                        recharge_amount: Number(tiers[0]?.recharge_amount) || 0,
                        gift_amount: Number(val) || 0,
                      }])
                    }
                  />
                  {Number(tiers[0]?.recharge_amount) > 0 && Number(tiers[0]?.gift_amount) > 0 && (
                    <Tag bordered={false} style={{ ...monoTagStyle, fontFamily: 'monospace' }}>
                      +{((Number(tiers[0].gift_amount) / Number(tiers[0].recharge_amount)) * 100).toFixed(1)}%
                    </Tag>
                  )}
                </div>

                {loopPreviewItems.length > 0 && (
                  <div
                    style={{
                      marginTop: 6,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 6,
                      flexWrap: 'wrap',
                      fontSize: 11,
                      color: 'var(--ant-color-text-secondary)',
                    }}
                  >
                    <span>{t('settings.promo_preview_prefix', '预览：')}</span>
                    {loopPreviewItems.map((item, idx) => (
                      <span
                        key={idx}
                        style={{
                          padding: '0 6px',
                          lineHeight: '18px',
                          borderRadius: 4,
                          border: `1px solid ${idleBorderColor}`,
                          background: idleSurfaceBg,
                          color: 'var(--ant-color-text)',
                          fontFamily: 'monospace',
                        }}
                      >
                        {t('settings.promo_preview_item', '充 {{symbol}}{{amt}} 送 {{symbol}}{{gift}}', {
                          symbol: currencySymbol,
                          amt: item.sampleAmt,
                          gift: item.sampleGift,
                        })}
                        {item.capped ? t('settings.promo_preview_capped', ' (封顶)') : ''}
                      </span>
                    ))}
                  </div>
                )}
              </>
            ) : (
              <>
                <div
                  style={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    flexWrap: 'wrap',
                    gap: 6,
                    marginBottom: 6,
                  }}
                >
                  <span style={{ fontWeight: 600, fontSize: 12 }}>
                    {t('settings.promo_tier_config_title', '档位配置（单位：{{symbol}}）', { symbol: currencySymbol })}
                  </span>
                  <Space size={6}>
                    <Button
                      size="small"
                      type="text"
                      style={{ fontSize: 11, height: 22, padding: '0 6px' }}
                      onClick={() =>
                        setTiers([
                          { recharge_amount: 100, gift_amount: 5 },
                          { recharge_amount: 500, gift_amount: 30 },
                          { recharge_amount: 1000, gift_amount: 80 },
                        ])
                      }
                    >
                      {t('settings.promo_standard_three_tiers', '标准三档')}
                    </Button>
                    <Button
                      size="small"
                      type="dashed"
                      icon={<PlusOutlined />}
                      style={{ fontSize: 11, height: 22, padding: '0 8px' }}
                      onClick={() =>
                        setTiers((prev) => [
                          ...prev,
                          {
                            recharge_amount:
                              prev.length > 0
                                ? Math.round((Number(prev[prev.length - 1].recharge_amount) || 100) * 2)
                                : 100,
                            gift_amount:
                              prev.length > 0
                                ? Math.round((Number(prev[prev.length - 1].gift_amount) || 10) * 2)
                                : 10,
                          },
                        ])
                      }
                    >
                      {t('settings.promo_add_tier', '添加档位')}
                    </Button>
                  </Space>
                </div>

                <Space vertical size={6} style={{ width: '100%' }}>
                  {tiers.map((tier, index) => {
                    const ratio =
                      Number(tier.recharge_amount) > 0 && Number(tier.gift_amount) > 0
                        ? ((Number(tier.gift_amount) / Number(tier.recharge_amount)) * 100).toFixed(1)
                        : null;
                    return (
                      <div
                        key={index}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          flexWrap: 'wrap',
                          padding: '6px 10px',
                          borderRadius: 6,
                          background: idleSurfaceBg,
                          border: `1px solid ${idleBorderColor}`,
                        }}
                      >
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                          <Tag bordered={false} style={{ ...monoTagStyle, fontWeight: 600 }}>
                            {t('settings.promo_tier_index', '档位 {{index}}', { index: index + 1 })}
                          </Tag>
                          <Text style={{ fontSize: 12 }}>
                            {watchedMatchMode === 'tier' ? t('settings.promo_single_full', '单笔满') : t('settings.promo_single_exact', '单笔充')}
                          </Text>
                          <InputNumber
                            min={0.01}
                            step={10}
                            precision={2}
                            prefix={currencySymbol}
                            value={tier.recharge_amount}
                            style={{ width: 130 }}
                            placeholder={t('settings.promo_tier_recharge_placeholder', '充值额度')}
                            onChange={(val) =>
                              setTiers((prev) =>
                                prev.map((item, idx) =>
                                  idx === index ? { ...item, recharge_amount: Number(val) || 0 } : item,
                                ),
                              )
                            }
                          />
                          <Text style={{ fontSize: 12 }}>{t('settings.promo_gift_verb', '送赠金')}</Text>
                          <InputNumber
                            min={0.01}
                            step={1}
                            precision={2}
                            prefix={currencySymbol}
                            value={tier.gift_amount}
                            style={{ width: 130 }}
                            placeholder={t('settings.promo_gift_amount_placeholder', '赠送金额')}
                            onChange={(val) =>
                              setTiers((prev) =>
                                prev.map((item, idx) =>
                                  idx === index ? { ...item, gift_amount: Number(val) || 0 } : item,
                                ),
                              )
                            }
                          />
                          {ratio && (
                            <Tag bordered={false} style={{ ...monoTagStyle, fontFamily: 'monospace' }}>
                              +{ratio}%
                            </Tag>
                          )}
                        </div>
                        <Button
                          size="small"
                          type="text"
                          danger
                          icon={<DeleteOutlined />}
                          disabled={tiers.length <= 1}
                          onClick={() => setTiers((prev) => prev.filter((_, idx) => idx !== index))}
                        />
                      </div>
                    );
                  })}
                </Space>
              </>
            )}
          </div>
        </Form>
      </Modal>
    </div>
  );
};

export default RechargePromotionsTab;
