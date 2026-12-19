/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useRef } from 'react';
import { Modal, Button, Typography, Space, Row, Col, QRCode, message, Spin, Result, Input, InputNumber, Grid, Skeleton } from 'antd';
import { useTranslation } from 'react-i18next';
import { WalletOutlined, AlipayCircleOutlined, WechatOutlined, SafetyCertificateOutlined, LockOutlined, CreditCardOutlined, ThunderboltOutlined, GiftOutlined, ReloadOutlined } from '@ant-design/icons';
import LakalaIcon from '../../components/LakalaIcon';
import AntomIcon, { AntomMethodIcon, resolveAntomMethodIcon } from '../../components/AntomIcon';
import OfficialPayLogo from '../../components/OfficialPayLogo';
import request from '../../utils/request';
import PayNoticeBanner from './PayNoticeBanner';
import PayContactBar from './PayContactBar';
import { useThemeStore } from '../../store/theme';
import useSettingsStore from '../../store/settings';
import { isSiteMaintenanceMode } from '../../utils/siteMode';
import useAuthStore from '../../store/auth';
import type { MarketingSettings } from '../../types';
import {
  getAllinpayMethods,
  getLakalaSupportedLogos,
  orderByDisplayKeys,
  getChannelMeta,
  resolveChannelName,
  resolveChannelSubtitle,
  LAKALA_OFFICIAL_PAY_MODES,
  type PaymentChannelUiItem,
  type PaymentMethodId,
} from '../../constants/paymentChannels';
import {
  getActiveChannelCampaigns,
  matchActivePromotionForChannel,
  type RechargePromoCampaign,
  type ActivePromoCampaignInfo,
} from '../admin/RechargePromotionsTab';

const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

const ANTOM_METHOD_LABELS: Record<string, string> = {
  ALIPAY_CN: '支付宝',
  ALIPAY_HK: '支付宝香港',
  TNG: "Touch 'n Go",
  GCASH: 'GCash',
  TRUEMONEY: 'TrueMoney',
  RABBIT_LINE_PAY: 'Rabbit LINE Pay',
  BPI: 'BPI',
  BILLEASE: 'BillEase',
  KREDIVO_ID: 'Kredivo',
  BOOST: 'Boost',
  KPLUS: 'K PLUS',
  DANA: 'DANA',
};

function antomMethodLabel(code: string, name?: string): string {
  const trimmed = (name || '').trim();
  if (trimmed && trimmed !== code) return trimmed;
  return ANTOM_METHOD_LABELS[code] || trimmed || code;
}

function antomClientOs(): 'web' | 'ios' | 'android' {
  const ua = navigator.userAgent;
  if (/iPhone|iPad|iPod/i.test(ua)) return 'ios';
  if (/Android|webOS|IEMobile|Opera Mini/i.test(ua)) return 'android';
  return 'web';
}

type WalletChannel = PaymentChannelUiItem & { artsChannels?: string[] };

type AntomMethodItem = { paymentMethodType: string; name?: string; logoUrl?: string };

function positiveRechargeLimit(value: unknown, fallback: number): number {
  if (value === undefined || value === null || value === '') return fallback;
  const n = typeof value === 'number' ? value : parseFloat(String(value));
  return Number.isFinite(n) && n > 0 ? n : 0;
}

function resolveRechargeLimits(
  channel: PaymentChannelUiItem | undefined,
  globalMin: number,
  globalMax: number,
): { min: number; max: number } {
  if (channel?.recharge_limit_enabled) {
    return {
      min: positiveRechargeLimit(channel.min_recharge_amount, 0),
      max: positiveRechargeLimit(channel.max_recharge_amount, 0),
    };
  }
  return {
    min: positiveRechargeLimit(globalMin, 0),
    max: positiveRechargeLimit(globalMax, 0),
  };
}

interface RechargeModalProps {
  visible: boolean;
  onCancel: () => void;
  onSuccess: () => void;
  couponOrderNo?: string;
  fixedAmount?: number;
}

/** HyperBC：裸 usdt/usdc→ERC20；USDC@Tron→Tron (USDCOLD)，与官方收银台一致 */
const NETWORK_LABELS: Record<string, string> = {
  trc20: 'Tron (TRC20)',
  usdcold: 'Tron (USDCOLD)',
  erc20: 'Ethereum (ERC20)',
  bep20: 'BNB Smart Chain (BEP20)',
  solana: 'Solana',
  trx: 'Tron',
  eth: 'Ethereum',
  bnb: 'BNB Smart Chain',
  btc: 'Bitcoin',
};
const CURRENCY_ORDER = ['USDT', 'USDC'];

type HyperbcAddr = { coin: string; address: string; amount: string };
type HyperbcCoinDetails = { symbol: string; netKey: string; netKeyUpper: string; network: string };

const hyperbcDetails = (symbol: string, netKey: string): HyperbcCoinDetails => ({
  symbol,
  netKey,
  netKeyUpper: netKey.toUpperCase(),
  network: NETWORK_LABELS[netKey] || (netKey ? netKey.toUpperCase() : ''),
});

const getCoinDetails = (coinStr: string): HyperbcCoinDetails => {
  if (!coinStr) return hyperbcDetails('', '');
  const raw = coinStr.trim().toLowerCase();
  // usdcold → usdc_usdcold，与 usdc_trc20 归一同一路径
  const parts = (raw === 'usdcold' ? 'usdc_usdcold' : raw).split('_').filter(Boolean);
  const symbol = (parts[0] || '').toUpperCase();
  let netKey =
    parts.length >= 2
      ? parts.slice(1).join('_')
      : symbol === 'USDT' || symbol === 'USDC'
        ? 'erc20'
        : parts[0] || '';
  if (symbol === 'USDC' && (netKey === 'trc20' || netKey === 'trx')) netKey = 'usdcold';
  return hyperbcDetails(symbol, netKey);
};

const listHyperbcCurrencies = (addrs: HyperbcAddr[]) =>
  [...new Set(addrs.map((a) => getCoinDetails(a.coin).symbol).filter(Boolean))].sort((a, b) => {
    const ia = CURRENCY_ORDER.indexOf(a);
    const ib = CURRENCY_ORDER.indexOf(b);
    return (ia < 0 ? 99 : ia) - (ib < 0 ? 99 : ib) || a.localeCompare(b);
  });

/** 按币种过滤；顺序保持 addresses 出现序 */
const listHyperbcNetworks = (addrs: HyperbcAddr[], coin: string) => {
  const seen = new Map<string, string>();
  for (const a of addrs) {
    const d = getCoinDetails(a.coin);
    if (d.symbol === coin && d.netKey && !seen.has(d.netKey)) seen.set(d.netKey, d.network);
  }
  return [...seen.entries()].map(([netKey, label]) => ({
    keyUpper: netKey.toUpperCase(),
    label,
  }));
};

const findHyperbcAddress = (addrs: HyperbcAddr[], coin: string, netUpper: string) =>
  addrs.find((a) => {
    const d = getCoinDetails(a.coin);
    return d.symbol === coin && d.netKeyUpper === netUpper;
  }) || null;

const pickDefaultHyperbc = (addrs: HyperbcAddr[]) => {
  if (!addrs.length) return { coin: '', net: '', address: null as HyperbcAddr | null };
  const coin = listHyperbcCurrencies(addrs)[0] || getCoinDetails(addrs[0].coin).symbol;
  const net = listHyperbcNetworks(addrs, coin)[0]?.keyUpper || '';
  return { coin, net, address: findHyperbcAddress(addrs, coin, net) };
};

const RechargeModal: React.FC<RechargeModalProps> = ({ visible, onCancel, onSuccess, couponOrderNo, fixedAmount }) => {
  const { t, i18n } = useTranslation();
  const { user } = useAuthStore();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '¥';
  const currencyUnit = settings?.currency?.currency_unit || t('common.currency_unit', '元');

  const amounts = settings?.currency?.quick_amounts || [20, 50, 100, 500, 1000, 5000];
  const allowCustomAmount = settings?.currency?.allow_custom_recharge_amount !== false;

  const [selectedAmount, setSelectedAmount] = useState<number | null>(null);
  const [customAmount, setCustomAmount] = useState<number | null>(null);
  const [isCustom, setIsCustom] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [redeemCode, setRedeemCode] = useState('');
  const [redeeming, setRedeeming] = useState(false);

  useEffect(() => {
    if (!allowCustomAmount && isCustom) {
      setIsCustom(false);
      setCustomAmount(null);
    }
    if (amounts.length > 0 && (selectedAmount === null || !amounts.includes(selectedAmount)) && (!isCustom || !allowCustomAmount)) {
      const defaultSel = amounts.includes(50) ? 50 : amounts[0];
      setSelectedAmount(defaultSel);
    }
  }, [amounts, isCustom, allowCustomAmount]);
  const [paymentMethod, setPaymentMethod] = useState<PaymentMethodId>('alipay');
  const [selectedChannel, setSelectedChannel] = useState<string>('alipay');
  const [loading, setLoading] = useState(false);

  const [paymentChannels, setPaymentChannels] = useState<WalletChannel[]>([]);
  const [pickedArtsChannel, setPickedArtsChannel] = useState('');
  const [artsDiscoveryFailed, setArtsDiscoveryFailed] = useState(false);
  const [paymentDisplayOrder, setPaymentDisplayOrder] = useState<string[]>([]);
  const [rechargePromotions, setRechargePromotions] = useState<RechargePromoCampaign[]>([]);
  const [upgradeRules, setUpgradeRules] = useState<NonNullable<MarketingSettings['recharge_upgrade_rules']>>([]);
  const [userCumulativeRecharge, setUserCumulativeRecharge] = useState<number>(0);
  const [fetchingSettings, setFetchingSettings] = useState(true);

  const [qrCodeUrl, setQrCodeUrl] = useState<string>('');
  const [antomQrImage, setAntomQrImage] = useState('');
  const [antomMethods, setAntomMethods] = useState<AntomMethodItem[]>([]);
  const [antomMethod, setAntomMethod] = useState('');
  const [antomPickerOpen, setAntomPickerOpen] = useState(false);
  const [antomPhase, setAntomPhase] = useState<'wait' | 'processing'>('wait');
  const [antomCatalogLoading, setAntomCatalogLoading] = useState(false);
  const [outTradeNo, setOutTradeNo] = useState<string>('');
  const [payStatus, setPayStatus] = useState<'idle' | 'paying' | 'success'>('idle');
  const [qrLeft, setQrLeft] = useState<number | null>(null);
  const [qrRefreshing, setQrRefreshing] = useState(false);
  const [hyperbcData, setHyperbcData] = useState<{ addresses?: HyperbcAddr[] } | null>(null);
  const [selectedAddress, setSelectedAddress] = useState<HyperbcAddr | null>(null);
  
  // HyperBC 界面状态
  const [hyperbcStep, setHyperbcStep] = useState<'select' | 'pay'>('select');
  const [hyperbcNetwork, setHyperbcNetwork] = useState<string>('');
  const [hyperbcCoin, setHyperbcCoin] = useState<string>('');
  const [timeLeft, setTimeLeft] = useState(900);

  const timerRef = useRef<any>(null);
  const settingsFetchSeqRef = useRef(0);
  const redeemLockRef = useRef(false);
  const qrRotateLockRef = useRef(false);

  const finalAmount = couponOrderNo ? Number(fixedAmount || 0) : (allowCustomAmount && isCustom ? (customAmount || 0) : (selectedAmount || 0));

  useEffect(() => {
    if (!antomPickerOpen) return;
    let cancelled = false;
    setAntomCatalogLoading(true);
    setAntomMethod('');
    setErrorMessage(null);
    (async () => {
      try {
        const res = await (request.get('/finance/pay/antom/methods', {
          params: { client_os: antomClientOs() },
          skipErrorHandler: true,
        } as any) as any);
        if (cancelled) return;
        setAntomMethods(Array.isArray(res?.methods) ? res.methods : []);
      } catch {
        if (!cancelled) setAntomMethods([]);
      } finally {
        if (!cancelled) setAntomCatalogLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [antomPickerOpen]);

  // 渠道不收默认货币时按公开汇率预估应付金额（向上取整，与后端下单口径一致；以下单返回为准）
  const defaultCurrencyCode = String(settings?.currency?.default_currency || '').toUpperCase();
  const selectedPayChannel = paymentChannels.find((c) => c.id === selectedChannel);
  const artsGrants = selectedPayChannel?.artsChannels;
  const artsChannel = artsGrants?.includes(pickedArtsChannel) ? pickedArtsChannel : artsGrants?.[0];
  const amountColor = selectedPayChannel?.amount_color === 'green' ? '#10b981' : '#ef4444';
  const payCurrency = selectedPayChannel?.pay_currency;
  const payDecimals = selectedPayChannel?.pay_decimals ?? 2;
  const payRate = selectedPayChannel?.pay_rate;
  const needsConversion = !!payCurrency && payCurrency !== defaultCurrencyCode && !!payRate;
  const payScale = 10 ** payDecimals;
  // 手续费只加在应付上、到账不变；与后端 channel_fee 同口径（所有在线支付均先充值入系统钱包，统一按渠道费率计收）
  const feePercent = selectedPayChannel?.fee_percent || 0;
  const feeScale = 10 ** (paymentMethod === 'stripe' ? payDecimals : 2);
  const feeAmount = feePercent > 0 && finalAmount > 0
    ? Math.ceil(finalAmount * (feePercent / 100) * feeScale - 1e-6) / feeScale
    : 0;
  const payableAmount = feeAmount > 0
    ? Math.round((finalAmount + feeAmount) * feeScale) / feeScale
    : finalAmount;
  const payPreview = needsConversion
    ? Math.ceil(payableAmount * (payRate as number) * payScale - 1e-6) / payScale
    : payableAmount;
  const paySymbol = selectedPayChannel?.pay_currency_symbol || payCurrency || '';
  const [orderPay, setOrderPay] = useState<{ currency: string; amount: number } | null>(null);
  const paidLabel = orderPay && orderPay.currency !== defaultCurrencyCode
    ? `${paySymbol} ${orderPay.amount.toFixed(payDecimals)}`
    : `${currencySymbol} ${(orderPay?.amount ?? payableAmount).toFixed(2)}`;

  const currentPromoHit = !couponOrderNo
    ? matchActivePromotionForChannel(rechargePromotions, paymentMethod, finalAmount)
    : null;
  const activeCampaigns = !couponOrderNo
    ? getActiveChannelCampaigns(rechargePromotions, paymentMethod)
    : [];

  const matchedUpgradeRule = !couponOrderNo && upgradeRules.length > 0 && finalAmount > 0
    ? upgradeRules
        .filter((r) => {
          const amt = r.rule_type === 'cumulative' ? userCumulativeRecharge + finalAmount : finalAmount;
          return amt + 1e-9 >= r.min_amount;
        })
        .sort((a, b) => {
          const da = typeof a.target_discount === 'number' && a.target_discount > 0 ? a.target_discount : 1;
          const db = typeof b.target_discount === 'number' && b.target_discount > 0 ? b.target_discount : 1;
          if (Math.abs(da - db) > 1e-9) return da - db;
          return b.min_amount - a.min_amount;
        })[0] || null
    : null;
  const authUserGroup = useAuthStore((s) => s.user?.user_group);
  const willUpgradeLevel = matchedUpgradeRule && authUserGroup !== matchedUpgradeRule.target_group_key
    ? matchedUpgradeRule
    : null;

  useEffect(() => {
    if (visible) {
      fetchPaymentSettings();
      resetState();
    } else {
      clearTimer();
    }
    return () => clearTimer();
  }, [visible]);

  const resetState = () => {
    clearTimer();
    setPickedArtsChannel('');
    setQrCodeUrl('');
    setAntomQrImage('');
    setOutTradeNo('');
    setOrderPay(null);
    setPayStatus('idle');
    setHyperbcData(null);
    setSelectedAddress(null);
    setHyperbcStep('select');
    setHyperbcNetwork('');
    setHyperbcCoin('');
    setTimeLeft(900);
    const defaultSel = amounts.includes(50) ? 50 : (amounts[0] || null);
    setSelectedAmount(defaultSel);
    setCustomAmount(null);
    setIsCustom(false);
    setRedeemCode('');
    setQrLeft(null);
    setQrRefreshing(false);
    setErrorMessage(null);
  };

  const clearTimer = () => {
    if (timerRef.current) {
      clearInterval(timerRef.current);
      timerRef.current = null;
    }
  };

  const hyperbcAddresses: HyperbcAddr[] = hyperbcData?.addresses || [];
  const hyperbcCurrencies = listHyperbcCurrencies(hyperbcAddresses);
  const hyperbcNetworksForCoin = listHyperbcNetworks(hyperbcAddresses, hyperbcCoin);

  const handleCoinChange = (coin: string) => {
    setHyperbcCoin(coin);
    const nets = listHyperbcNetworks(hyperbcAddresses, coin).map((n) => n.keyUpper);
    const nextNet = nets.includes(hyperbcNetwork) ? hyperbcNetwork : (nets[0] || '');
    setHyperbcNetwork(nextNet);
    setSelectedAddress(findHyperbcAddress(hyperbcAddresses, coin, nextNet));
  };

  const handleNetworkChange = (net: string) => {
    setHyperbcNetwork(net);
    setSelectedAddress(findHyperbcAddress(hyperbcAddresses, hyperbcCoin, net));
  };

  // 倒计时控制
  useEffect(() => {
    let interval: any = null;
    if (payStatus === 'paying' && paymentMethod === 'hyperbc' && hyperbcStep === 'pay') {
      setTimeLeft(900);
      interval = setInterval(() => {
        setTimeLeft((prev) => {
          if (prev <= 1) {
            clearInterval(interval);
            return 0;
          }
          return prev - 1;
        });
      }, 1000);
    }
    return () => {
      if (interval) clearInterval(interval);
    };
  }, [payStatus, paymentMethod, hyperbcStep]);

  const formatTimeLeft = (seconds: number) => {
    const m = Math.floor(seconds / 60).toString().padStart(2, '0');
    const s = (seconds % 60).toString().padStart(2, '0');
    return `${m}:${s}`;
  };

  const applyChannelSelection = (
    channel: PaymentChannelUiItem,
    resolvedAntomMethods: AntomMethodItem[] = antomMethods,
  ) => {
    setErrorMessage(null);
    setSelectedChannel(channel.id);
    if (channel.id === 'allinpay') {
      setAntomMethod('');
      const methods = getAllinpayMethods(channel);
      if (methods.length >= 1) {
        setPaymentMethod(methods[0]);
      }
      return;
    }
    if (channel.id === 'lakala') {
      setAntomMethod('');
      if (channel.lakala_show_sub_channels && channel.lakala_show_parent === false) {
        const first = getLakalaSupportedLogos(channel)[0];
        if (first) {
          setPaymentMethod(`lakala_${first}` as PaymentMethodId);
          return;
        }
      }
      setPaymentMethod('lakala');
      return;
    }
    if (channel.id === 'antom') {
      if (channel.antom_show_sub_channels && channel.antom_show_parent === false) {
        const firstAntom = (resolvedAntomMethods[0]?.paymentMethodType || '').trim();
        setAntomMethod(firstAntom);
      } else {
        setAntomMethod('');
      }
      setPaymentMethod('antom');
      return;
    }
    setAntomMethod('');
    setPaymentMethod(channel.id as PaymentMethodId);
  };

  const fetchPaymentSettings = async (silent = false) => {
    const seq = ++settingsFetchSeqRef.current;
    if (!silent) {
      setFetchingSettings(true);
    }
    try {
      const res = await (request.get('/settings') as any);
      if (seq !== settingsFetchSeqRef.current) return;
      setRechargePromotions(Array.isArray(res?.recharge_promotions) ? res.recharge_promotions : []);
      const mkt = res?.marketing;
      setUpgradeRules(
        mkt?.enable_recharge_level_upgrade && Array.isArray(mkt?.recharge_upgrade_rules)
          ? mkt.recharge_upgrade_rules
          : []
      );
      setUserCumulativeRecharge(
        typeof mkt?.user_cumulative_recharge === 'number' && Number.isFinite(mkt.user_cumulative_recharge)
          ? mkt.user_cumulative_recharge
          : 0
      );
      const channels = Array.isArray(res?.payment_channels) ? res.payment_channels : [];
      setPaymentDisplayOrder(Array.isArray(res?.payment_display_order) ? res.payment_display_order : []);
      // 兼容旧公开接口：仅有 payment.*_enabled 时回退
      const payment = res?.payment;
      const fallback: PaymentChannelUiItem[] = [
        { id: 'alipay', enabled: !!payment?.alipay_enabled, sort_order: 70 },
        { id: 'wechat', enabled: !!payment?.wechat_enabled, sort_order: 60 },
        {
          id: 'allinpay',
          enabled: !!payment?.allinpay_enabled,
          sort_order: 50,
          allinpay_methods: payment?.allinpay_enabled
            ? ['allinpay_wechat', 'allinpay_alipay']
            : [],
        },
        { id: 'stripe', enabled: !!payment?.stripe_enabled, sort_order: 30 },
        { id: 'hyperbc', enabled: !!payment?.hyperbc_enabled, sort_order: 10 },
      ];
      const list: WalletChannel[] = (channels.length ? channels : fallback)
        .filter((c: any) => c && c.id)
        // 旧公开数据若仍拆成两个通联渠道，合并展示
        .reduce((acc: PaymentChannelUiItem[], c: any) => {
          if (c.id === 'allinpay_wechat' || c.id === 'allinpay_alipay') {
            let ap = acc.find((x) => x.id === 'allinpay');
            if (!ap) {
              ap = {
                id: 'allinpay',
                enabled: false,
                sort_order: c.sort_order || 50,
                allinpay_methods: [],
              };
              acc.push(ap);
            }
            if (c.enabled) {
              ap.enabled = true;
              const methods = ap.allinpay_methods || [];
              if (!methods.includes(c.id)) methods.push(c.id);
              ap.allinpay_methods = methods;
              ap.sort_order = Math.max(ap.sort_order || 0, c.sort_order || 0);
            }
            return acc;
          }
          acc.push(c);
          return acc;
        }, [])
        .sort((a: any, b: any) => (b.sort_order || 0) - (a.sort_order || 0) || String(a.id).localeCompare(String(b.id)));

      // 若启用了需要异步拉取子渠道列表的渠道（如 Antom 平铺子渠道），在结束 loading 前拉取完毕，避免先闪父卡片再替换
      const antomNeedsFlatFetch = list.some(c => c.id === 'antom' && c.enabled && c.antom_show_sub_channels);
      const arts = list.find(c => c.id === 'artsapi_pay' && c.enabled);
      const [nextAntomMethods, grants] = await Promise.all([
        antomNeedsFlatFetch ? request.get<never, { methods: AntomMethodItem[] }>('/finance/pay/antom/methods', {
          params: { client_os: antomClientOs() }, skipErrorHandler: true,
        } as any).then(res => Array.isArray(res.methods) ? res.methods : []).catch(() => []) : [],
        arts ? request.get<never, string[]>('/finance/pay/artsapi/channels', { skipErrorHandler: true } as any)
          .then(res => Array.isArray(res) ? res : null).catch(() => null) : [],
      ]);
      if (seq !== settingsFetchSeqRef.current) return;
      setArtsDiscoveryFailed(!!arts && grants === null);
      if (arts) {
        arts.artsChannels = grants ?? [];
        arts.enabled = arts.artsChannels.length > 0;
      }

      setAntomMethods(nextAntomMethods);
      setPaymentChannels(list);
      const currentStillEnabled = silent && list.some((c: any) => c.id === selectedChannel && c.enabled);
      if (!currentStillEnabled) {
        const firstEnabled = list.find((c: any) => c.enabled);
        if (firstEnabled) {
          applyChannelSelection(firstEnabled, nextAntomMethods);
        }
      }
    } catch (e) {
      console.error(e);
    } finally {
      if (!silent && seq === settingsFetchSeqRef.current) {
        setFetchingSettings(false);
      }
    }
  };

  const startPolling = (tradeNo: string) => {
    clearTimer();
    timerRef.current = setInterval(async () => {
      try {
        const res = await (request.get(`/finance/pay/status/${tradeNo}`) as any);
        if (res?.phase === 'processing') {
          setAntomPhase('processing');
        }
        if (res?.status === 'expired') {
          clearTimer();
          setQrLeft(0);
        }
        if (res?.status === 'paid') {
          clearTimer();
          setQrLeft(null);
          setPayStatus('success');
          message.success(couponOrderNo ? t('recharge.coupon_paid_success') : t('recharge.recharge_success'));
          request.get('/user/profile').then((u: any) => {
            if (u?.id) {
              useAuthStore.getState().setUser(u, Boolean(sessionStorage.getItem('token')));
            }
          }).catch(() => {});
          setTimeout(() => { onSuccess(); }, 2000);
        }
      } catch (err) {
        console.error('Polling error', err);
      }
    }, 3000);
  };

  const globalMinRecharge = settings?.currency?.min_recharge_amount !== undefined
    ? parseFloat(String(settings.currency.min_recharge_amount))
    : 5;
  const globalMaxRecharge = settings?.currency?.max_recharge_amount !== undefined
    ? parseFloat(String(settings.currency.max_recharge_amount))
    : 10000;
  const rechargeLimits = resolveRechargeLimits(
    paymentChannels.find((c) => c.id === selectedChannel),
    globalMinRecharge,
    globalMaxRecharge,
  );

  const handleCreateOrder = async () => {
    const minRechargeLimit = rechargeLimits.min;
    const maxRechargeLimit = rechargeLimits.max;

    if (selectedChannel === 'allinpay') {
      const ap = paymentChannels.find((c) => c.id === 'allinpay');
      const methods = ap ? getAllinpayMethods(ap) : [];
      if (!methods.includes(paymentMethod)) {
        setErrorMessage(methods.length > 1
          ? t('recharge.allinpay_pick_error', '请选择通联支付方式（微信或支付宝）')
          : t('recharge.allinpay_unavailable', '通联支付暂不可用'));
        return;
      }
    }

    if (selectedChannel === 'lakala') {
      const lkl = paymentChannels.find((c) => c.id === 'lakala');
      if (!lkl || !lkl.enabled) {
        setErrorMessage(t('recharge.lakala_unavailable', '拉卡拉支付暂不可用'));
        message.warning(t('recharge.lakala_unavailable', '拉卡拉支付暂不可用'));
        return;
      }
      // 非 lakala_* 子渠道时，缺省使用聚合支付 lakala
      if (!paymentMethod.startsWith('lakala_')) {
        setPaymentMethod('lakala');
      }
    }

    if (!couponOrderNo && minRechargeLimit > 0 && finalAmount < minRechargeLimit) {
      const msg = t('recharge.min_amount_error', { 
        defaultValue: `充值金额不能小于 ${minRechargeLimit} ${currencyUnit}`, 
        unit: currencyUnit, 
        limit: minRechargeLimit 
      });
      setErrorMessage(msg);
      message.warning(msg);
      return;
    }
    if (!couponOrderNo && maxRechargeLimit > 0 && finalAmount > maxRechargeLimit) {
      const msg = t('recharge.max_amount_error', {
        defaultValue: `充值金额不能大于 ${maxRechargeLimit} ${currencyUnit}`,
        unit: currencyUnit,
        limit: maxRechargeLimit
      });
      setErrorMessage(msg);
      message.warning(msg);
      return;
    }
    if (isSiteMaintenanceMode(settings)) {
      const msg = t('wallet.maintenance_recharge_disabled', '站点当前处于关站维护模式，暂不支持在线充值');
      setErrorMessage(msg);
      message.warning(msg);
      return;
    }
    if (finalAmount < 0.01) {
      const msg = t('recharge.min_amount_error', { 
        defaultValue: `充值金额不能小于 0.01 ${currencyUnit}`, 
        unit: currencyUnit, 
        limit: 0.01 
      });
      setErrorMessage(msg);
      message.warning(msg);
      return;
    }
    if (paymentMethod === 'stripe' && (payCurrency || currencyUnit).toUpperCase() === 'USD' && payPreview < 0.5) {
      setErrorMessage(t('recharge.stripe_min_amount_error', {
        defaultValue: 'Stripe 支付单笔金额不能小于 0.50 USD',
      }));
      return;
    }
    setErrorMessage(null);
    setLoading(true);
    const clientOs = antomClientOs();
    const isMobile = clientOs !== 'web';
    const attemptKey = 'artsapi-recharge:' + user?.id + ':' + (couponOrderNo || 'wallet') + ':' + artsChannel + ':' + finalAmount + ':' + (currentPromoHit?.campaign?.id || '');
    try {
      const reqBody: any = {
        amount: finalAmount,
        payment_method: paymentMethod,
        is_mobile: isMobile,
        coupon_order_no: couponOrderNo || undefined,
        promo_campaign_id: currentPromoHit?.campaign?.id || undefined,
        antom_method: paymentMethod === 'antom' ? antomMethod : undefined,
        arts_channel: paymentMethod === 'artsapi_pay' ? artsChannel : undefined,
        client_os: clientOs,
      };
      if (paymentMethod === 'artsapi_pay') {
        const previous = sessionStorage.getItem(attemptKey + ':order');
        if (previous) {
          const orderPath = '/finance/pay/artsapi/' + encodeURIComponent(previous);
          const order = await request.get<never, { status: string }>(orderPath);
          if (order.status === 'pending') {
            const checkout = await request.post<never, { checkout_url: string }>(orderPath);
            window.location.assign(checkout.checkout_url);
            return;
          }
          if (order.status === 'third_party_paid' || (couponOrderNo && order.status === 'paid')) {
            window.location.assign('/orders?merchant_order_no=' + encodeURIComponent(previous));
            return;
          }
          sessionStorage.removeItem(attemptKey);
          sessionStorage.removeItem(attemptKey + ':order');
        }
        reqBody.request_id = sessionStorage.getItem(attemptKey) || crypto.randomUUID();
        sessionStorage.setItem(attemptKey, reqBody.request_id);
      }
      const res = await (request.post('/finance/pay/create', reqBody, { skipErrorHandler: true } as any) as any);
      
      setAntomPickerOpen(false);
      setAntomPhase('wait');
      setOutTradeNo(res.out_trade_no);
      if (typeof res.qr_expires_in === 'number' && res.qr_expires_in > 0) {
        setQrLeft(res.qr_expires_in);
      } else {
        setQrLeft(null);
      }
      if (res.pay_currency && typeof res.pay_amount === 'number') {
        setOrderPay({ currency: String(res.pay_currency).toUpperCase(), amount: res.pay_amount });
      }
      
      if (paymentMethod === 'artsapi_pay') {
        sessionStorage.setItem(attemptKey + ':order', res.out_trade_no);
        window.location.assign(res.payment_url);
        return;
      }
      if (paymentMethod === 'alipay') {
        window.location.href = res.payment_url;
        return;
      } else if (paymentMethod === 'antom') {
        setPayStatus('paying');
        setAntomQrImage('');
        setQrCodeUrl('');
        if (res.antom_qr_image) {
          setAntomQrImage(String(res.antom_qr_image));
          setQrCodeUrl('');
        } else if (res.antom_qr) {
          setAntomQrImage('');
          setQrCodeUrl(String(res.antom_qr));
        } else if (isMobile) {
          window.location.href = res.payment_url;
          return;
        } else {
          window.open(res.payment_url, '_blank');
        }
        startPolling(res.out_trade_no);
      } else if (paymentMethod === 'stripe' || paymentMethod === 'anyway' || paymentMethod === 'infini') {
        if (paymentMethod === 'infini' && isMobile) {
          window.location.assign(res.payment_url);
          return;
        }
        setPayStatus('paying');
        const checkout = window.open(res.payment_url, '_blank');
        if (paymentMethod === 'infini' && !checkout) {
          window.location.assign(res.payment_url);
          return;
        }
        startPolling(res.out_trade_no);
      } else if (paymentMethod === 'wechat') {
        setPayStatus('paying');
        setQrCodeUrl(res.payment_url);
        startPolling(res.out_trade_no);
      } else if (paymentMethod === 'allinpay_wechat' || paymentMethod === 'allinpay_alipay') {
        if (isMobile) {
          window.location.href = res.payment_url;
          return;
        } else {
          setPayStatus('paying');
          setQrCodeUrl(res.payment_url);
          startPolling(res.out_trade_no);
        }
      } else if (paymentMethod === 'lakala' || paymentMethod.startsWith('lakala_')) {
        if (isMobile) {
          window.location.href = res.payment_url;
          return;
        } else {
          setPayStatus('paying');
          setQrCodeUrl(res.payment_url);
          startPolling(res.out_trade_no);
        }
      } else if (paymentMethod === 'hyperbc') {
        setPayStatus('paying');
        // HyperBC: 不再跳转收银台，而是记录返回的地址列表，展示在弹窗中并启动轮询
        if (res.hyperbc_data) {
          setHyperbcData(res.hyperbc_data);
          const picked = pickDefaultHyperbc(res.hyperbc_data.addresses || []);
          setHyperbcCoin(picked.coin);
          setHyperbcNetwork(picked.net);
          setSelectedAddress(picked.address);
        }
        setHyperbcStep('select');
        startPolling(res.out_trade_no);
      }
    } catch (err: any) {
      const detail = err.response?.data?.error;
      if (paymentMethod === 'artsapi_pay' && (detail?.error_code === 'arts_order_finished' || detail?.error_code === 'arts_coupon_changed')) {
        sessionStorage.removeItem(attemptKey);
        sessionStorage.removeItem(attemptKey + ':order');
        window.location.assign(detail.error_code === 'arts_coupon_changed'
          ? '/orders/' + encodeURIComponent(detail.coupon_order_no)
          : '/orders?merchant_order_no=' + encodeURIComponent(detail.merchant_order_no));
        return;
      }
      let rawMsg = err.response?.data?.error?.message || err.response?.data?.error || err.message || t('recharge.pay_info_fail', '获取支付信息失败');
      let errMsgStr = typeof rawMsg === 'object' ? JSON.stringify(rawMsg) : String(rawMsg);
      if (errMsgStr.includes('<html') || errMsgStr.includes('<!DOCTYPE') || errMsgStr.includes('<body')) {
        errMsgStr = t('recharge.gateway_error', '支付网关响应异常，请稍后重试');
      } else if (errMsgStr.startsWith('{') && errMsgStr.endsWith('}')) {
        try {
          const parsed = JSON.parse(errMsgStr);
          errMsgStr = parsed?.error?.message || parsed?.message || errMsgStr;
        } catch (_) {}
      }
      if (
        errMsgStr.includes('充值金额不能小于') ||
        errMsgStr.includes('金额必须大于') ||
        errMsgStr.includes('min_amount_error') ||
        errMsgStr.includes('金额不能小于')
      ) {
        setErrorMessage(errMsgStr);
      } else {
        message.error(errMsgStr);
        // 若下单报错触发了渠道自动熔断下线与备用渠道启用，静默刷新可用支付渠道列表
        fetchPaymentSettings(true);
      }
    } finally {
      setLoading(false);
    }
  };

  const rotateQr = async () => {
    if (qrRotateLockRef.current || payStatus === 'success') return;
    qrRotateLockRef.current = true;
    setQrRefreshing(true);
    try {
      await handleCreateOrder();
    } finally {
      qrRotateLockRef.current = false;
      setQrRefreshing(false);
    }
  };

  useEffect(() => {
    if (payStatus !== 'paying' || qrLeft == null || qrLeft <= 0) return;
    const timer = window.setTimeout(() => setQrLeft((left) => (left == null ? left : left - 1)), 1000);
    return () => window.clearTimeout(timer);
  }, [payStatus, qrLeft]);

  const handlePresetClick = (amt: number) => {
    setSelectedAmount(amt);
    setIsCustom(false);
    setCustomAmount(null);
    setErrorMessage(null);
  };

  const handleCustomFocus = () => {
    setIsCustom(true);
    setSelectedAmount(null);
    setErrorMessage(null);
  };

  const handleRedeem = async () => {
    if (isSiteMaintenanceMode(settings)) {
      const msg = t('wallet.maintenance_redeem_disabled', '站点当前处于关站维护模式，暂不支持兑换码充值');
      setErrorMessage(msg);
      message.warning(msg);
      return;
    }
    if (redeemLockRef.current || redeeming) return;
    const code = redeemCode.trim();
    if (!code) return;
    redeemLockRef.current = true;
    setRedeeming(true);
    setErrorMessage(null);
    try {
      const res = (await request.post('/redemptions/redeem', { code }, {
        skipErrorHandler: true,
      } as any)) as any;
      if (!res?.success) {
        setErrorMessage(t('coupon_records.redeem_failed_fallback', '兑换失败，请稍后重试'));
        return;
      }
      const amount = Number(res.quota_added || 0);
      const giftAmount = Number(res.gift_quota_added || 0);
      const isVoucher = res.code_type === 'model_voucher';
      const isVoucherCount = res.code_type === 'model_voucher_count';
      const isSpace = res.code_type === 'playground_space';
      const spaceMb = Math.round(Number(res.space_mb || amount || 0));
      const desc = typeof res.description === 'string' ? res.description.trim() : '';
      const balanceMsg = amount > 0 && giftAmount > 0
        ? t('coupon_records.redeem_success_both', {
          sys: `${currencySymbol}${amount.toFixed(2)}`,
          gift: `${currencySymbol}${giftAmount.toFixed(2)}`,
        })
        : giftAmount > 0
          ? t('coupon_records.redeem_success_gift', {
            gift: `${currencySymbol}${giftAmount.toFixed(2)}`,
          })
          : t('coupon_records.redeem_success_sys', {
            amount: `${currencySymbol}${amount.toFixed(2)}`,
          });
      const baseMsg = isSpace
        ? t('coupon_records.redeem_success_space', { mb: spaceMb })
        : isVoucherCount
          ? t('coupon_records.redeem_success_voucher_count', { count: Math.round(amount) })
          : isVoucher
            ? t('coupon_records.redeem_success_voucher', { amount: `${currencySymbol}${amount.toFixed(2)}` })
            : balanceMsg;
      message.success(desc ? `${baseMsg} · ${desc}` : baseMsg);
      setRedeemCode('');
      onSuccess();
    } catch (e: any) {
      const data = e?.response?.data;
      let serverMsg =
        data?.error?.message ||
        data?.message ||
        (typeof data?.error === 'string' ? data.error : undefined) ||
        (typeof data === 'string' ? data : undefined);
      if (serverMsg === 'Invalid or already used redemption code') {
        serverMsg = t('redemptions.err_invalid_or_used', '兑换码无效或已被使用');
      }
      setErrorMessage(serverMsg || t('coupon_records.redeem_failed_fallback', '兑换失败，请稍后重试'));
    } finally {
      setRedeeming(false);
      redeemLockRef.current = false;
    }
  };

  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const screens = useBreakpoint();
  const isMobile = !screens.md;

  const modalStyles = {
    content: {
      background: isLight ? '#ffffff' : '#09090b',
      border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
      borderRadius: isMobile ? 16 : 20,
      padding: 0,
      boxShadow: isLight
        ? '0 20px 45px -10px rgba(0, 0, 0, 0.12)'
        : '0 25px 50px -12px rgba(0, 0, 0, 0.75)',
      overflow: 'hidden',
      maxWidth: isMobile ? 'calc(100vw - 24px)' : undefined,
    },
    body: { padding: 0 },
    header: { display: 'none' as const },
    mask: { backgroundColor: 'rgba(0, 0, 0, 0.65)', backdropFilter: 'blur(4px)' },
  };

  const borderIdle = isLight ? '#e4e4e7' : '#27272a';
  const bgIdle = isLight ? '#fcfcfd' : '#141417';
  const labelColor = isLight ? '#09090b' : '#f4f4f5';
  const descColor = isLight ? '#52525b' : '#a1a1aa';
  const subColor = isLight ? '#71717a' : '#a1a1aa';
  const qrMask = qrRefreshing || qrLeft === 0;
  const wrapQr = (node: React.ReactNode) => (
    <div style={{
      position: 'relative',
      padding: 14,
      background: '#ffffff',
      borderRadius: 14,
      boxShadow: '0 8px 30px rgba(0, 0, 0, 0.15)',
      border: isLight ? '1px solid #e5e7eb' : '1px solid rgba(255, 255, 255, 0.15)',
      lineHeight: 0,
    }}>
      <div style={{ filter: qrMask ? 'grayscale(1)' : 'none', opacity: qrMask ? 0.45 : 1, pointerEvents: qrMask ? 'none' : 'auto' }}>{node}</div>
      {qrMask && (
        <button
          type="button"
          aria-label={t('recharge.qr_refresh', '刷新二维码')}
          disabled={qrRefreshing}
          onClick={() => { void rotateQr(); }}
          style={{
            position: 'absolute',
            top: '50%',
            left: '50%',
            transform: 'translate(-50%, -50%)',
            width: 44,
            height: 44,
            borderRadius: '50%',
            border: 'none',
            background: '#18181b',
            color: '#ffffff',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            cursor: qrRefreshing ? 'default' : 'pointer',
            boxShadow: '0 6px 16px rgba(0, 0, 0, 0.28)',
          }}
        >
          <ReloadOutlined spin={qrRefreshing} style={{ fontSize: 18 }} />
        </button>
      )}
    </div>
  );
  const qrClock = qrLeft == null ? null : (
    <div style={{ marginTop: 10 }}>
      <Text style={{ fontSize: 12, color: qrMask ? '#f87171' : subColor }}>
        {qrRefreshing
          ? t('recharge.qr_refreshing', '正在生成新的支付二维码')
          : qrLeft === 0
            ? t('recharge.qr_expired_hint', '二维码已失效，点击刷新后继续支付')
            : t('recharge.qr_ttl', { defaultValue: '二维码 {{sec}} 秒后失效', sec: qrLeft })}
      </Text>
    </div>
  );
  const summaryBg = isLight ? '#f4f4f5' : '#18181b';
  const summaryBorder = isLight ? '#e4e4e7' : '#27272a';
  const titleColor = isLight ? '#09090b' : '#ffffff';
  const accent = isLight ? '#18181b' : '#fafafa';

  useEffect(() => {
    const lakala = paymentChannels.find((c) => c.id === 'lakala' && c.enabled);
    if (
      lakala?.lakala_show_sub_channels
      && lakala.lakala_show_parent === false
      && selectedChannel === 'lakala'
      && paymentMethod === 'lakala'
    ) {
      const first = getLakalaSupportedLogos(lakala)[0];
      if (first) setPaymentMethod(`lakala_${first}` as PaymentMethodId);
    }
    const antom = paymentChannels.find((c) => c.id === 'antom' && c.enabled);
    const firstAntom = (antomMethods[0]?.paymentMethodType || '').trim();
    if (
      antom?.antom_show_sub_channels
      && antom.antom_show_parent === false
      && selectedChannel === 'antom'
      && !antomMethod
      && firstAntom
    ) {
      setAntomMethod(firstAntom);
    }
  }, [paymentChannels, antomMethods, selectedChannel, paymentMethod, antomMethod]);

  if (fetchingSettings) {
    return (
      <Modal open={visible} footer={null} closable={false} centered styles={modalStyles}>
        <div style={{ textAlign: 'center', padding: '50px 0' }}><Spin size="large" /></div>
      </Modal>
    );
  }

  if (!paymentChannels.some((c) => c.enabled)) {
    return (
      <Modal open={visible} footer={null} onCancel={onCancel} centered styles={modalStyles}>
        <Result
          status="warning"
          title={t('recharge.not_available', '在线充值暂不可用')}
          subTitle={artsDiscoveryFailed ? t('recharge.pay_info_fail', '获取支付信息失败') : t('recharge.not_available_desc', '管理员尚未开启或正确配置在线支付功能')}
          extra={artsDiscoveryFailed && <Button onClick={() => fetchPaymentSettings()}>{t('common.retry', '重试')}</Button>}
        />
      </Modal>
    );
  }

  const defaultIcon = (id: string) => {
    const color = getChannelMeta(id)?.accent || '#666';
    if (id === 'alipay' || id === 'allinpay_alipay' || id === 'lakala_alipay') return <AlipayCircleOutlined style={{ fontSize: 22, color: '#1677ff' }} />;
    if (id === 'wechat' || id === 'allinpay_wechat' || id === 'lakala_wechat') return <WechatOutlined style={{ fontSize: 22, color: '#07c160' }} />;
    if (id.startsWith('lakala_')) {
      const mode = id.replace('lakala_', '');
      return <OfficialPayLogo mode={mode} size={22} />;
    }
    if (id === 'allinpay') return <ThunderboltOutlined style={{ fontSize: 22, color }} />;
    if (id === 'lakala') return <LakalaIcon style={{ fontSize: 22, color }} />;
    if (id === 'antom') return <AntomIcon style={{ fontSize: 22 }} />;
    if (id === 'stripe' || id === 'anyway' || id === 'infini') return <CreditCardOutlined style={{ fontSize: 22, color }} />;
    if (id === 'hyperbc') return <span style={{ fontSize: 20, fontWeight: 'bold', color, display: 'inline-block', lineHeight: 1 }}>₿</span>;
    return <WalletOutlined style={{ fontSize: 22, color }} />;
  };

  // 多支付渠道选项数据结构
  interface PaymentOptionItem {
    key: string;
    method: PaymentMethodId;
    channel: PaymentChannelUiItem;
    /** 仅 Antom 平级卡片：下单仍传 payment_method=antom，这个值进 antom_method */
    antomType?: string;
    artsChannel?: string;
    name: string;
    badge?: string | null;
    badgeBg?: string;
    badgeColor?: string;
    icon: React.ReactNode;
    activeBorderColor: string;
    activeBg: string;
  }

  // 多支付渠道：按后台排序与展示配置渲染（支持拉卡拉子渠道平级展示）
  const paymentOptions: PaymentOptionItem[] = paymentChannels
    .filter((c) => c.enabled)
    .flatMap((c) => {
      const item = c as PaymentChannelUiItem;
      const meta = getChannelMeta(c.id);
      const accent = meta?.accent || '#1677ff';
      const logoUrl = (c.logo_url || '').trim();

      const mainOption: PaymentOptionItem = {
        key: c.id,
        method: (c.id === 'lakala' ? 'lakala' : c.id === 'allinpay' ? (getAllinpayMethods(item)[0] || 'allinpay_wechat') : (c.id as PaymentMethodId)),
        channel: item,
        name: resolveChannelName(item, i18n.language),
        badge: resolveChannelSubtitle(item, i18n.language),
        badgeBg: isLight ? `${accent}1a` : `${accent}33`,
        badgeColor: accent,
        icon: logoUrl
          ? <img src={logoUrl} alt="" style={{ width: 22, height: 22, objectFit: 'contain', borderRadius: 4 }} />
          : defaultIcon(c.id),
        activeBorderColor: accent,
        activeBg: isLight ? `${accent}0f` : `${accent}26`,
      };

      if (c.id === 'artsapi_pay') {
        return (c.artsChannels ?? []).map(authorized => ({
          ...mainOption,
          key: `artsapi_pay:${authorized}`,
          artsChannel: authorized,
          name: resolveChannelName({ id: authorized }, i18n.language),
          badge: mainOption.name,
          icon: defaultIcon(authorized),
        }));
      }

      // 拉卡拉开启平级展示子渠道卡片（动态展示后台勾选的全部官方支付模式，如微信、支付宝、云闪付等）
      if (c.id === 'lakala' && item.lakala_show_sub_channels) {
        const showParent = item.lakala_show_parent !== false;
        const subOptions: PaymentOptionItem[] = showParent ? [mainOption] : [];
        const activeLogos = getLakalaSupportedLogos(item);
        for (const modeKey of activeLogos) {
          const modeDef = LAKALA_OFFICIAL_PAY_MODES.find((m) => m.key === modeKey) || {
            key: modeKey,
            label: modeKey,
            code: modeKey.toUpperCase(),
            accent: '#1677ff',
            description: '',
          };
          const subMethod = `lakala_${modeKey}` as PaymentMethodId;
          const subAccent = modeDef.accent || '#1677ff';
          subOptions.push({
            key: subMethod,
            method: subMethod,
            channel: item,
            name: modeDef.label,
            badge: t('recharge.lakala_channel_tag', '拉卡拉'),
            badgeBg: isLight ? `${subAccent}1a` : `${subAccent}33`,
            badgeColor: subAccent,
            icon: modeKey === 'wechat'
              ? <WechatOutlined style={{ fontSize: 22, color: subAccent }} />
              : modeKey === 'alipay'
                ? <AlipayCircleOutlined style={{ fontSize: 22, color: subAccent }} />
                : <OfficialPayLogo mode={modeKey} size={22} />,
            activeBorderColor: subAccent,
            activeBg: isLight ? `${subAccent}0f` : `${subAccent}26`,
          });
        }
        return subOptions.length > 0 ? subOptions : [mainOption];
      }

      if (c.id === 'antom' && item.antom_show_sub_channels && antomMethods.length > 0) {
        const showParent = item.antom_show_parent !== false;
        const subOptions: PaymentOptionItem[] = showParent ? [mainOption] : [];
        for (const mode of antomMethods) {
          const code = (mode.paymentMethodType || '').trim();
          if (!code) continue;
          const logo = mode.logoUrl && mode.logoUrl.startsWith('https://') ? mode.logoUrl : '';
          subOptions.push({
            key: `antom:${code}`,
            method: 'antom',
            antomType: code,
            channel: item,
            name: antomMethodLabel(code, mode.name),
            badge: t('recharge.antom_channel_tag', 'Antom'),
            badgeBg: isLight ? '#0284c71a' : '#0284c733',
            badgeColor: '#0284c7',
            icon: <AntomMethodIcon code={code} fallbackUrl={logo} size={26} />,
            activeBorderColor: '#0284c7',
            activeBg: isLight ? '#0284c70f' : '#0284c726',
          });
        }
        return subOptions.length > 0 ? subOptions : [mainOption];
      }

      return [mainOption];
    });
  const orderedPaymentOptions = orderByDisplayKeys(paymentOptions, paymentDisplayOrder.flatMap(key =>
    key === 'artsapi_pay' ? paymentOptions.filter(option => option.artsChannel).map(option => option.key) : [key]
  ));

  const isOptionActive = (opt: PaymentOptionItem) => {
    if (opt.artsChannel) return selectedChannel === 'artsapi_pay' && artsChannel === opt.artsChannel;
    if (opt.key === 'lakala') {
      return selectedChannel === 'lakala' && paymentMethod === 'lakala';
    }
    if (opt.key.startsWith('lakala_')) {
      return selectedChannel === 'lakala' && paymentMethod === opt.key;
    }
    if (opt.key === 'antom' || opt.key.startsWith('antom:')) {
      return selectedChannel === 'antom' && (opt.antomType || '') === antomMethod;
    }
    if (opt.key === 'allinpay') {
      return selectedChannel === 'allinpay';
    }
    return selectedChannel === opt.key;
  };

  const handleSelectOption = (opt: PaymentOptionItem) => {
    setErrorMessage(null);
    setAntomMethod(opt.antomType || '');
    if (opt.artsChannel) setPickedArtsChannel(opt.artsChannel);
    setSelectedChannel(opt.channel.id);
    setPaymentMethod(opt.method);
  };

  const selectedAllinpay = paymentChannels.find((c) => c.id === 'allinpay' && c.enabled);
  const allinpayMethods = selectedChannel === 'allinpay' && selectedAllinpay
    ? getAllinpayMethods(selectedAllinpay)
    : [];
  const showAllinpaySubPicker = allinpayMethods.length > 1;


  const getPayButtonBackground = (method: string) => {
    switch (method) {
      case 'alipay':
      case 'allinpay_alipay':
      case 'lakala_alipay':
        return 'linear-gradient(135deg, #1677ff, #0958d9)';
      case 'wechat':
      case 'allinpay_wechat':
      case 'lakala_wechat':
        return 'linear-gradient(135deg, #07c160, #059669)';
      case 'lakala_unionpay':
      case 'lakala_unioncard':
        return 'linear-gradient(135deg, #dc2626, #b91c1c)';
      case 'lakala_dcpay':
        return 'linear-gradient(135deg, #e11d48, #be123c)';
      case 'lakala_bestpay':
        return 'linear-gradient(135deg, #ea580c, #c2410c)';
      case 'lakala':
        return 'linear-gradient(135deg, #3b82f6, #2563eb)';
      case 'stripe':
        return 'linear-gradient(135deg, #635bff, #4b45c6)';
      case 'hyperbc':
        return 'linear-gradient(135deg, #8b5cf6, #6d28d9)';
      case 'infini':
      case 'anyway':
        return 'linear-gradient(135deg, #0f766e, #115e59)';
      case 'antom':
        return 'linear-gradient(135deg, #002b49, #0284c7)';
      default:
        return isLight ? '#18181b' : '#fafafa';
    }
  };

  const getPayButtonShadow = (method: string) => {
    switch (method) {
      case 'alipay':
      case 'allinpay_alipay':
      case 'lakala_alipay':
        return '0 4px 16px rgba(22, 119, 255, 0.35)';
      case 'wechat':
      case 'allinpay_wechat':
      case 'lakala_wechat':
        return '0 4px 16px rgba(7, 193, 96, 0.35)';
      case 'lakala_unionpay':
      case 'lakala_unioncard':
        return '0 4px 16px rgba(220, 38, 38, 0.35)';
      case 'lakala_dcpay':
        return '0 4px 16px rgba(225, 29, 72, 0.35)';
      case 'lakala_bestpay':
        return '0 4px 16px rgba(234, 88, 12, 0.35)';
      case 'lakala':
        return '0 4px 16px rgba(59, 130, 246, 0.35)';
      case 'stripe':
        return '0 4px 16px rgba(99, 91, 255, 0.35)';
      case 'hyperbc':
        return '0 4px 16px rgba(139, 92, 246, 0.35)';
      case 'infini':
      case 'anyway':
        return '0 4px 16px rgba(15, 118, 110, 0.35)';
      case 'antom':
        return '0 4px 16px rgba(0, 43, 73, 0.35)';
      default:
        return isLight ? '0 4px 16px rgba(24, 24, 27, 0.2)' : '0 4px 16px rgba(0, 0, 0, 0.4)';
    }
  };

  // 暗色下默认按钮是浅底，字必须用深色；品牌色渐变按钮保持白字
  const getPayButtonForeground = (method: string) => {
    if (method.startsWith('lakala')) {
      return '#ffffff';
    }
    switch (method) {
      case 'alipay':
      case 'allinpay_alipay':
      case 'wechat':
      case 'allinpay_wechat':
      case 'stripe':
      case 'hyperbc':
      case 'infini':
      case 'anyway':
      case 'antom':
        return '#ffffff';
      default:
        return isLight ? '#ffffff' : '#18181b';
    }
  };
  const payButtonFg = getPayButtonForeground(paymentMethod);
  const redemptionEnabled = !!settings?.marketing?.enable_redemption && !couponOrderNo;
  const redeemMode = redemptionEnabled && redeemCode.trim().length > 0;

  return (
    <>
      <Modal
      open={visible}
      destroyOnClose
      className="recharge-modal"
      width={isMobile ? '100%' : (payStatus === 'paying' ? 520 : 840)}
      title={null}
      footer={null}
      onCancel={onCancel}
      styles={modalStyles}
      centered
    >
      <style>{`
        @keyframes rechargePayShimmer {
          0% { transform: translateX(-140%) skewX(-22deg); }
          35%, 100% { transform: translateX(240%) skewX(-22deg); }
        }
        .recharge-pay-btn.ant-btn {
          position: relative;
          overflow: hidden;
          transition: transform 0.22s cubic-bezier(0.34, 1.56, 0.64, 1), box-shadow 0.25s ease, filter 0.22s ease !important;
        }
        .recharge-pay-btn.ant-btn,
        .recharge-pay-btn.ant-btn:hover,
        .recharge-pay-btn.ant-btn:focus,
        .recharge-pay-btn.ant-btn > span,
        .recharge-pay-btn .anticon {
          color: ${payButtonFg} !important;
        }
        .recharge-pay-btn.ant-btn:not(:disabled)::after {
          content: '';
          position: absolute;
          top: 0;
          left: 0;
          width: 42%;
          height: 100%;
          background: linear-gradient(
            90deg,
            rgba(255, 255, 255, 0) 0%,
            rgba(255, 255, 255, 0.22) 50%,
            rgba(255, 255, 255, 0) 100%
          );
          transform: translateX(-140%) skewX(-22deg);
          animation: rechargePayShimmer 3.6s ease-in-out infinite;
          pointer-events: none;
        }
        .recharge-pay-btn.ant-btn:hover:not(:disabled) {
          transform: translateY(-2px) scale(1.01);
          filter: brightness(1.08);
        }
        .recharge-pay-btn.ant-btn:hover:not(:disabled) .anticon:not(.anticon-spin) {
          transform: scale(1.12);
          transition: transform 0.22s cubic-bezier(0.34, 1.56, 0.64, 1);
        }
        .recharge-pay-btn.ant-btn:active:not(:disabled) {
          transform: translateY(0) scale(0.985);
          filter: brightness(0.97);
        }
        .recharge-modal .ant-modal-container {
          padding: ${isMobile ? '12px 14px 14px' : '16px 22px 14px'} !important;
        }
        .recharge-modal .ant-modal-close {
          top: 12px;
          inset-inline-end: 16px;
        }
        .recharge-plain-field .ant-input,
        .recharge-plain-field .ant-input-number,
        .recharge-plain-field .ant-input-number-input,
        .recharge-plain-field .ant-input-affix-wrapper,
        .recharge-plain-field .ant-input:hover,
        .recharge-plain-field .ant-input:focus,
        .recharge-plain-field .ant-input:focus-visible,
        .recharge-plain-field .ant-input-focused,
        .recharge-plain-field .ant-input-number:hover,
        .recharge-plain-field .ant-input-number:focus,
        .recharge-plain-field .ant-input-number:focus-visible,
        .recharge-plain-field .ant-input-number:has(input:focus-visible),
        .recharge-plain-field .ant-input-number-focused,
        .recharge-plain-field .ant-input-number:focus-within {
          border: none !important;
          outline: none !important;
          box-shadow: none !important;
          background: transparent !important;
        }
      `}</style>
      {/* 顶栏 Header */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        borderBottom: `1px solid ${borderIdle}`,
        paddingBottom: isMobile ? 6 : 8,
        marginBottom: isMobile ? 8 : 10,
        paddingRight: isMobile ? 28 : 36,
        gap: 8,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: isMobile ? 8 : 12, minWidth: 0, flex: 1 }}>
          <div style={{
            width: isMobile ? 32 : 36,
            height: isMobile ? 32 : 36,
            borderRadius: 10,
            background: isLight ? '#18181b' : '#fafafa',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: isLight ? '#ffffff' : '#18181b',
            boxShadow: isLight ? '0 4px 12px rgba(24, 24, 27, 0.15)' : '0 4px 12px rgba(0, 0, 0, 0.4)',
            flexShrink: 0,
          }}>
            <WalletOutlined style={{ fontSize: isMobile ? 16 : 18 }} />
          </div>
          <div style={{ minWidth: 0 }}>
            <Title level={4} style={{ margin: 0, color: titleColor, fontSize: isMobile ? 15 : 16, fontWeight: 700, lineHeight: 1.2 }}>
              {couponOrderNo ? t('recharge.pay_coupon_order_title') : t('recharge.title')}
            </Title>
            {!isMobile && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 2 }}>
                <LockOutlined style={{ fontSize: 11, color: subColor }} />
                <Text style={{ fontSize: 12, color: subColor }}>{t('recharge.secure_channel', '256-bit 安全加密支付通道')}</Text>
              </div>
            )}
          </div>
        </div>

        <div style={{
          display: 'flex',
          alignItems: 'center',
          gap: 4,
          background: summaryBg,
          padding: isMobile ? '4px 8px' : '6px 14px',
          borderRadius: 10,
          border: `1px solid ${summaryBorder}`,
          flexShrink: 0,
          maxWidth: isMobile ? '42%' : undefined,
        }}>
          <Text style={{ fontSize: isMobile ? 10 : 12, color: subColor, whiteSpace: 'nowrap' }}>UID</Text>
          <Text strong style={{
            fontSize: isMobile ? 11 : 13,
            color: labelColor,
            fontFamily: 'monospace',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}>
            {user?.uid || user?.id || 'User'}
          </Text>
        </div>
      </div>

      {payStatus === 'success' ? (
        <Result
          status="success"
          title={t('recharge.success_title', '支付成功！')}
          subTitle={
            couponOrderNo
              ? t('recharge.coupon_paid_subtitle', '已充值至系统钱包并自动完成订单余额支付')
              : t('recharge.success_subtitle', '您的钱包余额已经更新')
          }
          extra={[
            <Button type="primary" key="done" onClick={onSuccess} style={{ borderRadius: 10, height: 42, paddingLeft: 24, paddingRight: 24 }}>
              {t('recharge.done', '完成')}
            </Button>
          ]}
        />
      ) : payStatus === 'paying' && (paymentMethod === 'lakala' || paymentMethod.startsWith('lakala_')) ? (
        <div style={{
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          padding: '16px 0 8px',
          maxWidth: 420,
          margin: '0 auto',
          textAlign: 'center',
        }}>
          {/* 图 3 风格：顶部大字居中金额 */}
          <div style={{
            fontSize: isMobile ? 30 : 36,
            fontWeight: 700,
            letterSpacing: '-0.5px',
            color: titleColor,
            marginBottom: 20,
            lineHeight: 1.1,
            fontFamily: 'system-ui, -apple-system, sans-serif',
          }}>
            {paidLabel}
          </div>

          {wrapQr(<QRCode value={qrCodeUrl} size={isMobile ? 180 : 200} color="#000000" bordered={false} />)}
          {qrClock}

          {/* 图 3 风格：二维码正下方紧跟引导与已选官方 Logo 组（纯净排布，无杂乱背景） */}
          {(() => {
            const lakalaLogos = getLakalaSupportedLogos(selectedPayChannel);
            const isSub = paymentMethod.startsWith('lakala_');
            const subModeKey = isSub ? paymentMethod.replace('lakala_', '') : '';
            const displayLogos = isSub && subModeKey ? [subModeKey] : lakalaLogos;
            const subModeDef = isSub ? LAKALA_OFFICIAL_PAY_MODES.find((m) => m.key === subModeKey) : null;
            return (
              <div style={{
                marginTop: 16,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 6,
                fontSize: 13,
                color: subColor,
                fontWeight: 400,
              }}>
                <span>{t('recharge.open_app_scan', '打开')}</span>
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, margin: '0 2px' }}>
                  {displayLogos.map((modeKey) => (
                    <OfficialPayLogo key={modeKey} mode={modeKey} size={19} />
                  ))}
                </div>
                <span>
                  {subModeDef
                    ? t('recharge.scan_sub_to_pay', {
                        defaultValue: '{{name}}扫码支付',
                        name: subModeDef.label,
                      })
                    : t('recharge.scan_to_pay', '扫码支付')}
                </span>
              </div>
            );
          })()}


          {/* 订单信息与返回修改 */}
          <div style={{ marginTop: 18 }}>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', opacity: 0.75 }}>
              {t('recharge.order_no', '订单号: ')}{outTradeNo}
            </Text>
            <Button
              type="link"
              size="small"
              onClick={resetState}
              style={{
                marginTop: 6,
                color: subColor,
                fontSize: 12,
                height: 'auto',
                padding: '2px 8px',
              }}
            >
              {t('recharge.return_modify', '返回修改金额')}
            </Button>
          </div>
        </div>
      ) : payStatus === 'paying' && (paymentMethod === 'wechat' || paymentMethod === 'allinpay_wechat' || paymentMethod === 'allinpay_alipay') ? (
        <div style={{
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          padding: '16px 0 8px',
          maxWidth: 420,
          margin: '0 auto',
          textAlign: 'center',
        }}>
          <div style={{
            fontSize: isMobile ? 30 : 36,
            fontWeight: 700,
            letterSpacing: '-0.5px',
            color: titleColor,
            marginBottom: 20,
            lineHeight: 1.1,
            fontFamily: 'system-ui, -apple-system, sans-serif',
          }}>
            {paidLabel}
          </div>
          {wrapQr(<QRCode value={qrCodeUrl} size={isMobile ? 180 : 200} color="#000000" bordered={false} />)}
          {qrClock}
          <div style={{
            marginTop: 16,
            fontSize: 13,
            color: subColor,
            fontWeight: 400,
          }}>
            {paymentMethod === 'allinpay_alipay'
              ? t('recharge.alipay_scan', '请使用支付宝扫一扫支付')
              : t('recharge.wechat_scan', '请使用微信扫一扫支付')}
          </div>
          <div style={{ marginTop: 18 }}>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', opacity: 0.75 }}>
              {t('recharge.order_no', '订单号: ')}{outTradeNo}
            </Text>
            <Button
              type="link"
              size="small"
              onClick={resetState}
              style={{
                marginTop: 6,
                color: subColor,
                fontSize: 12,
                height: 'auto',
                padding: '2px 8px',
              }}
            >
              {t('recharge.return_modify', '返回修改金额')}
            </Button>
          </div>
        </div>
      ) : payStatus === 'paying' && paymentMethod === 'antom' && (antomQrImage || qrCodeUrl) ? (
        <div style={{
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          padding: '16px 0 8px',
          maxWidth: 420,
          margin: '0 auto',
          textAlign: 'center',
        }}>
          <div style={{
            fontSize: isMobile ? 30 : 36,
            fontWeight: 700,
            letterSpacing: '-0.5px',
            color: titleColor,
            marginBottom: 8,
            lineHeight: 1.1,
          }}>
            {paidLabel}
          </div>
          <Text style={{ color: subColor, marginBottom: 16 }}>
            {antomMethodLabel(antomMethod, antomMethods.find((item) => item.paymentMethodType === antomMethod)?.name)}
          </Text>
          {wrapQr(antomQrImage ? (
            <img src={antomQrImage} alt="" width={isMobile ? 180 : 200} height={isMobile ? 180 : 200} style={{ objectFit: 'contain' }} />
          ) : (
            <QRCode value={qrCodeUrl} size={isMobile ? 180 : 200} color="#000000" bordered={false} />
          ))}
          {qrClock}
          <div style={{ marginTop: 16, fontSize: 13, color: subColor, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8 }}>
            {antomPhase === 'processing' ? <Spin size="small" /> : null}
            {antomPhase === 'processing'
              ? t('recharge.antom_processing', '请使用对应 App 扫码支付，等待支付确认…')
              : t('recharge.antom_scan', '请使用对应 App 扫码支付')}
          </div>
          <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 12, opacity: 0.75 }}>
            {t('recharge.order_no', '订单号: ')}{outTradeNo}
          </Text>
        </div>
      ) : payStatus === 'paying' && (paymentMethod === 'stripe' || paymentMethod === 'anyway' || paymentMethod === 'infini' || paymentMethod === 'antom') ? (
        <div style={{ textAlign: 'center', padding: '10px 0' }}>
          <div style={{
            display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
            width: 64, height: 64, borderRadius: 16,
            background: paymentMethod === 'antom'
              ? 'linear-gradient(135deg, #002b49, #0284c7)'
              : paymentMethod === 'anyway' || paymentMethod === 'infini'
              ? 'linear-gradient(135deg, #0f766e, #115e59)'
              : 'linear-gradient(135deg, #635bff, #4b45c6)',
            marginBottom: 20,
            boxShadow: paymentMethod === 'antom'
              ? '0 8px 24px rgba(0, 43, 73, 0.3)'
              : paymentMethod === 'anyway' || paymentMethod === 'infini'
              ? '0 8px 24px rgba(15, 118, 110, 0.3)'
              : '0 8px 24px rgba(99, 91, 255, 0.3)',
          }}>
            {paymentMethod === 'antom' ? (
              <AntomIcon style={{ fontSize: 36 }} />
            ) : (
              <CreditCardOutlined style={{ fontSize: 32, color: '#fff' }} />
            )}
          </div>
          <Title level={4} style={{ color: titleColor, margin: '0 0 8px 0' }}>
            {paymentMethod === 'antom'
              ? t('recharge.antom_waiting', '等待 Antom 支付完成')
              : paymentMethod === 'infini'
              ? t('recharge.infini_waiting')
              : paymentMethod === 'anyway'
              ? t('recharge.anyway_waiting', '等待 Anyway 支付完成')
              : t('recharge.stripe_waiting', '等待 Stripe 支付完成')}
          </Title>
          <Text type="secondary" style={{ display: 'block', marginBottom: 20 }}>
            {t('recharge.stripe_desc', '请在新打开的页面完成支付，支付成功后此页面将自动更新')}
          </Text>
          <Spin size="large" />
          <div style={{ marginTop: 20 }}>
            <Title level={3} style={{ color: amountColor, margin: 0, fontWeight: 800 }}>{paidLabel}</Title>
            <Text type="secondary" style={{ fontSize: 13 }}>{t('recharge.order_no', '订单号: ')}{outTradeNo}</Text>
          </div>
          <Button style={{ marginTop: 20, borderRadius: 10, height: 40 }} onClick={resetState}>{t('recharge.return_modify', '返回修改')}</Button>
        </div>
      ) : payStatus === 'paying' && paymentMethod === 'hyperbc' ? (
        hyperbcStep === 'select' ? (
          <div style={{ textAlign: 'left', maxWidth: 520, margin: '0 auto' }}>
            <Title level={4} style={{ color: titleColor, textAlign: 'center', margin: '0 0 6px 0', fontWeight: 700 }}>
              {t('recharge.hyperbc_account', 'HyperBC 账户充值')}
            </Title>
            <Text type="secondary" style={{ display: 'block', textAlign: 'center', marginBottom: 24, fontSize: 13 }}>
              {t('recharge.hyperbc_select_pay', '请选择支付币种与网络')}
            </Text>

            {/* 1. 币种 */}
            <div style={{ marginBottom: 20 }}>
              <Text style={{ color: descColor, fontSize: 13, fontWeight: 500, display: 'block', marginBottom: 10 }}>
                {t('recharge.select_pay_currency', '选择支付币种')}
              </Text>
              <div style={{
                display: 'grid',
                gridTemplateColumns: hyperbcCurrencies.length === 1 ? '1fr' : 'repeat(2, minmax(0, 1fr))',
                gap: 12,
              }}>
                {hyperbcCurrencies.map((coin) => {
                  const isSel = hyperbcCoin === coin;
                  const accentColor = coin === 'USDC' ? '#2775CA' : '#26A17B';
                  return (
                    <div
                      key={coin}
                      onClick={() => handleCoinChange(coin)}
                      style={{
                        height: 50,
                        borderRadius: 12,
                        cursor: 'pointer',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        gap: 8,
                        border: `2px solid ${isSel ? '#8b5cf6' : borderIdle}`,
                        background: isSel ? (isLight ? 'rgba(139, 92, 246, 0.08)' : 'rgba(139, 92, 246, 0.16)') : bgIdle,
                        boxShadow: isSel ? '0 4px 14px rgba(139, 92, 246, 0.18)' : 'none',
                        transition: 'all 0.2s ease',
                      }}
                    >
                      <span style={{
                        width: 22, height: 22, borderRadius: '50%', background: accentColor,
                        color: '#fff', fontSize: 12, fontWeight: 700, lineHeight: 1,
                        display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
                        flexShrink: 0,
                      }}>
                        {coin === 'USDC' ? '$' : '₮'}
                      </span>
                      <Text strong style={{ color: isSel ? (isLight ? '#6d28d9' : '#ffffff') : labelColor, fontSize: 15, lineHeight: 1 }}>
                        {coin}
                      </Text>
                    </div>
                  );
                })}
              </div>
            </div>

            {/* 2. 网络 */}
            <div style={{ marginBottom: 20 }}>
              <Text style={{ color: descColor, fontSize: 13, fontWeight: 500, display: 'block', marginBottom: 10 }}>
                {t('recharge.select_network', '选择网络')}
              </Text>
              {hyperbcNetworksForCoin.length === 0 ? (
                <div style={{
                  border: `1px solid ${borderIdle}`,
                  borderRadius: 12,
                  padding: '14px 16px',
                  background: bgIdle,
                  textAlign: 'center',
                }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('recharge.no_network', '暂无可用网络')}</Text>
                </div>
              ) : (
                <div style={{
                  display: 'grid',
                  gridTemplateColumns: hyperbcNetworksForCoin.length === 1 || isMobile ? '1fr' : 'repeat(2, minmax(0, 1fr))',
                  gap: 12,
                }}>
                  {hyperbcNetworksForCoin.map((net) => {
                    const isSel = hyperbcNetwork === net.keyUpper;
                    return (
                      <div
                        key={net.keyUpper}
                        onClick={() => handleNetworkChange(net.keyUpper)}
                        style={{
                          height: 48,
                          padding: '0 14px',
                          borderRadius: 12,
                          cursor: 'pointer',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          border: `2px solid ${isSel ? '#8b5cf6' : borderIdle}`,
                          background: isSel ? (isLight ? 'rgba(139, 92, 246, 0.08)' : 'rgba(139, 92, 246, 0.16)') : bgIdle,
                          boxShadow: isSel ? '0 4px 14px rgba(139, 92, 246, 0.18)' : 'none',
                          color: isSel ? (isLight ? '#6d28d9' : '#ffffff') : labelColor,
                          fontWeight: isSel ? 600 : 500,
                          fontSize: 14,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          transition: 'all 0.2s ease',
                        }}
                      >
                        {net.label}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            {/* 金额显示 */}
            <div style={{ marginBottom: 22 }}>
              <Text style={{ color: descColor, fontSize: 13, fontWeight: 500, display: 'block', marginBottom: 10 }}>
                {t('recharge.payable_amount', '支付金额')}
              </Text>
              <div style={{
                background: bgIdle,
                border: `1px solid ${borderIdle}`,
                borderRadius: 12,
                height: 54,
                padding: '0 16px',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
              }}>
                <div style={{ display: 'flex', alignItems: 'baseline', gap: 6 }}>
                  <span style={{ color: subColor, fontSize: 16, fontWeight: 600 }}>$</span>
                  <Text style={{ color: labelColor, fontSize: 22, fontWeight: 700, fontVariantNumeric: 'tabular-nums', lineHeight: 1 }}>
                    {selectedAddress ? parseFloat(selectedAddress.amount).toFixed(2) : payableAmount.toFixed(2)}
                  </Text>
                </div>
                <Text style={{ color: subColor, fontWeight: 600, fontSize: 14 }}>{hyperbcCoin}</Text>
              </div>
            </div>

            <Button
              type="primary"
              block
              className="recharge-pay-btn"
              disabled={!selectedAddress || !hyperbcCoin || !hyperbcNetwork}
              onClick={() => setHyperbcStep('pay')}
              style={{
                height: 48,
                borderRadius: 12,
                background: 'linear-gradient(135deg, #8b5cf6, #6d28d9)',
                color: '#ffffff',
                border: 'none',
                fontWeight: 600,
                fontSize: 16,
                boxShadow: '0 4px 16px rgba(139, 92, 246, 0.35)',
              }}
            >
              {t('recharge.go_pay_now', '前往支付 ➔')}
            </Button>

            <div style={{ marginTop: 12, textAlign: 'center' }}>
              <Button type="text" size="small" onClick={resetState} style={{ color: subColor }}>
                {t('recharge.return_modify_amount', '返回修改充值金额')}
              </Button>
            </div>
          </div>
        ) : (
          <div style={{ textAlign: 'center', maxWidth: 560, margin: '0 auto' }}>
            {selectedAddress && (() => {
              const details = getCoinDetails(selectedAddress.coin);
              const amtStr = selectedAddress.amount || '0.00';
              const dotIdx = amtStr.indexOf('.');
              const integerPart = dotIdx !== -1 ? amtStr.substring(0, dotIdx) : amtStr;
              const decimalPart = dotIdx !== -1 ? amtStr.substring(dotIdx) : '';

              return (
                <div>
                  <Text type="secondary" style={{ fontSize: 13, display: 'block', marginBottom: 4 }}>
                    {t('recharge.amount_due', '待支付总额')}
                  </Text>
                  <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'center', marginBottom: 4 }}>
                    <span style={{ fontSize: 32, fontWeight: 800, color: labelColor }}>{integerPart}</span>
                    <span style={{ fontSize: 22, fontWeight: 700, color: amountColor }}>{decimalPart}</span>
                    <span style={{ fontSize: 16, fontWeight: 600, color: subColor, marginLeft: 6 }}>{details.symbol}</span>
                  </div>
                  <div style={{ color: '#ef4444', fontSize: 12, fontWeight: 500, marginBottom: 16 }}>
                    ⚠️ {t('recharge.pay_exact_network', '请通过此网络支付精确金额：')}<span style={{ textDecoration: 'underline' }}>{details.network}</span>
                  </div>

                  <div style={{
                    padding: 14,
                    background: '#fff',
                    borderRadius: 14,
                    display: 'inline-block',
                    boxShadow: '0 4px 20px rgba(0,0,0,0.12)',
                    marginBottom: 16
                  }}>
                    <QRCode value={selectedAddress.address} size={160} color="#000000" bordered={false} />
                  </div>

                  {/* 收款地址卡片 */}
                  <div style={{ textAlign: 'left', marginBottom: 16 }}>
                    <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 4 }}>
                      {t('recharge.receive_address', { defaultValue: '收款地址 ({{network}})', network: details.network })}
                    </Text>
                    <Typography.Paragraph
                      copyable={{ text: selectedAddress.address }}
                      style={{
                        color: labelColor,
                        fontSize: 13,
                        background: summaryBg,
                        padding: '10px 12px',
                        borderRadius: 10,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        border: `1px solid ${summaryBorder}`,
                        margin: 0,
                      }}
                    >
                      <span style={{ fontFamily: 'monospace', wordBreak: 'break-all', paddingRight: 8 }}>
                        {selectedAddress.address}
                      </span>
                    </Typography.Paragraph>
                  </div>

                  <div style={{
                    background: isLight ? 'rgba(250, 173, 20, 0.08)' : 'rgba(250, 173, 20, 0.12)',
                    border: '1px solid rgba(250, 173, 20, 0.3)',
                    borderRadius: 10,
                    padding: '10px 12px',
                    textAlign: 'left',
                    marginBottom: 16,
                    color: isLight ? '#d48806' : '#faad14',
                    fontSize: 12,
                    lineHeight: 1.5
                  }}>
                    ⚠️ {t('recharge.exchange_withdraw_tip', '交易所提币提示：如使用 币安、OKX 等交易所提币，请手动加上提现手续费，确保到账金额完全一致。')}
                  </div>

                  <div style={{ marginBottom: 16 }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
                      <Text type="secondary" style={{ fontSize: 12 }}>{t('recharge.waiting_payment', '等待支付中')}</Text>
                      <Text style={{ fontSize: 12, fontFamily: 'monospace', fontWeight: 'bold', color: labelColor }}>
                        {formatTimeLeft(timeLeft)}
                      </Text>
                    </div>
                    <div style={{
                      width: '100%',
                      height: 5,
                      background: borderIdle,
                      borderRadius: 3,
                      overflow: 'hidden'
                    }}>
                      <div style={{
                        width: `${(timeLeft / 900) * 100}%`,
                        height: '100%',
                        background: '#3b82f6',
                        transition: 'width 1s linear'
                      }} />
                    </div>
                  </div>

                  <div style={{ display: 'flex', justifyContent: 'center', gap: 12 }}>
                    <Button style={{ borderRadius: 10 }} onClick={() => setHyperbcStep('select')}>
                      {t('recharge.change_coin_network', '修改币种网络')}
                    </Button>
                    <Button style={{ borderRadius: 10 }} onClick={resetState}>
                      {t('recharge.change_amount', '修改充值金额')}
                    </Button>
                  </div>
                </div>
              );
            })()}
          </div>
        )
      ) : (
        /* 主选择界面：横版双列 (Left: 金额选择，Right: 支付方式) */
        <>
        <PayNoticeBanner />
        <Row gutter={isMobile ? [0, 12] : [24, 20]} style={{ margin: 0 }}>
          {/* 左侧 Column：选择支付金额 */}
          <Col
            xs={24}
            md={11}
            style={{
              padding: isMobile ? 0 : '0 12px 0 0',
              display: 'flex',
              flexDirection: 'column',
              gap: isMobile ? 10 : 16,
            }}
          >
                {!couponOrderNo && (<>
                <div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: isMobile ? 6 : 8 }}>
                    <Text strong style={{ fontSize: isMobile ? 13 : 14, color: labelColor }}>
                      {t('recharge.select_amount', { defaultValue: `选择充值金额 (${currencyUnit})`, unit: currencyUnit })}
                    </Text>
                    <Text style={{ fontSize: 11, color: subColor }}>{t('recharge.quick_select', '点击快捷选择')}</Text>
                  </div>
                  
                  {/* 快捷金额卡片网格 */}
                  <Row gutter={[8, 8]} style={redeemMode ? { opacity: 0.45, pointerEvents: 'none' } : undefined}>
                    {amounts.map((amt: number) => {
                      const isSelected = !isCustom && selectedAmount === amt;
                      return (
                        <Col span={8} key={amt}>
                          <div
                            onClick={() => { if (!redeemMode) handlePresetClick(amt); }}
                            style={{
                              border: `2px solid ${isSelected ? (isLight ? '#18181b' : '#3b82f6') : borderIdle}`,
                              borderRadius: isMobile ? 10 : 12,
                              padding: isMobile ? '10px 0' : '14px 0',
                              textAlign: 'center',
                              cursor: redeemMode ? 'default' : 'pointer',
                              background: isSelected
                                ? (isLight ? '#18181b' : 'rgba(59, 130, 246, 0.15)')
                                : bgIdle,
                              transition: 'all 0.2s cubic-bezier(0.4, 0, 0.2, 1)',
                              boxShadow: isSelected ? (isLight ? '0 4px 14px rgba(24, 24, 27, 0.12)' : '0 4px 14px rgba(59, 130, 246, 0.25)') : 'none',
                              position: 'relative',
                            }}
                          >
                            <div style={{
                              fontSize: isMobile ? 15 : 18,
                              fontWeight: 700,
                              color: isSelected ? (isLight ? '#ffffff' : '#60a5fa') : labelColor,
                              lineHeight: 1.2
                            }}>
                              {amt}
                            </div>
                          </div>
                        </Col>
                      );
                    })}
                  </Row>

                  {/* 当前渠道生效中的充值营销活动 */}
                  {activeCampaigns.length > 0 && (
                    <div style={{ marginTop: 10, display: 'flex', flexDirection: 'column', gap: 6 }}>
                      {activeCampaigns.map((camp) => {
                        const isLoop = camp.matchMode === 'loop';
                        const isExact = camp.matchMode === 'exact';
                        const modeBadgeText = isLoop
                          ? t('recharge.promo_mode_loop', '⚡ 循环加赠')
                          : isExact
                            ? t('recharge.promo_mode_exact', '💎 定额加赠')
                            : t('recharge.promo_mode_tier', '🔥 阶梯满赠');

                        return (
                          <div
                            key={camp.id}
                            style={{
                              padding: '8px 12px',
                              borderRadius: 10,
                              background: bgIdle,
                              border: `1px solid ${borderIdle}`,
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              gap: 8,
                            }}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                              <span
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  justifyContent: 'center',
                                  padding: '2px 8px',
                                  borderRadius: 5,
                                  fontSize: 11,
                                  fontWeight: 800,
                                  fontStyle: 'italic',
                                  lineHeight: 1.3,
                                  letterSpacing: '0.03em',
                                  background: 'radial-gradient(circle at 50% 50%, #ff3b94 0%, #ff005c 72%, #e60052 100%)',
                                  color: '#ffffff',
                                  boxShadow: '0 2px 12px rgba(255, 0, 92, 0.42)',
                                  transform: 'skewX(-10deg)',
                                  flexShrink: 0,
                                  userSelect: 'none',
                                  whiteSpace: 'nowrap',
                                }}
                              >
                                {modeBadgeText}
                              </span>
                              <span
                                style={{
                                  fontSize: 12,
                                  fontWeight: 600,
                                  color: labelColor,
                                  whiteSpace: 'nowrap',
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                }}
                              >
                                {camp.name || t('recharge.promo_default_name', '限时充值加赠')}
                              </span>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                {/* 自定义金额输入卡片 */}
                {allowCustomAmount && (
                <div>
                  <Text strong style={{ fontSize: isMobile ? 12 : 13, color: labelColor, display: 'block', marginBottom: isMobile ? 6 : 8 }}>
                    {t('recharge.custom_amount', '或输入自定义金额')}
                  </Text>
                  <div
                    className="recharge-plain-field"
                    onClick={() => { if (!redeemMode) handleCustomFocus(); }}
                    style={{
                      border: `2px solid ${isCustom ? (isLight ? '#18181b' : '#3b82f6') : borderIdle}`,
                      borderRadius: isMobile ? 10 : 12,
                      padding: isMobile ? '6px 12px' : '8px 14px',
                      background: isCustom ? (isLight ? 'rgba(24, 24, 27, 0.04)' : 'rgba(59, 130, 246, 0.1)') : bgIdle,
                      transition: 'all 0.2s ease',
                      display: 'flex',
                      alignItems: 'center',
                      gap: 8,
                      opacity: redeemMode ? 0.45 : 1,
                      pointerEvents: redeemMode ? 'none' : 'auto',
                    }}
                  >
                    <Text strong style={{ color: isCustom ? (isLight ? '#18181b' : '#60a5fa') : descColor, fontSize: 16 }}>{currencySymbol}</Text>
                    <InputNumber
                      min={0.01}
                      max={rechargeLimits.max > 0 ? rechargeLimits.max : 50000}
                      precision={2}
                      placeholder={t('recharge.input_amount', '输入金额')}
                      value={customAmount}
                      disabled={redeemMode}
                      onChange={(val) => { if (redeemMode) return; setCustomAmount(val); setIsCustom(true); setSelectedAmount(null); setErrorMessage(null); }}
                      onFocus={() => { if (!redeemMode) handleCustomFocus(); }}
                      controls={false}
                      variant="borderless"
                      style={{ flex: 1, background: 'transparent', fontSize: 15 }}
                    />
                    <Text style={{ color: subColor, fontSize: 13 }}>{currencyUnit}</Text>
                  </div>
                </div>
                )}

                {redemptionEnabled && (
                <div>
                  <Text strong style={{ fontSize: isMobile ? 12 : 13, color: labelColor, display: 'block', marginBottom: isMobile ? 6 : 8 }}>
                    {t('recharge.redeem_code_label', '或输入兑换码')}
                  </Text>
                  <div
                    className="recharge-plain-field"
                    style={{
                      border: `2px solid ${redeemMode ? (isLight ? '#18181b' : '#3b82f6') : borderIdle}`,
                      borderRadius: isMobile ? 10 : 12,
                      padding: isMobile ? '6px 12px' : '8px 14px',
                      background: redeemMode ? (isLight ? 'rgba(24, 24, 27, 0.04)' : 'rgba(59, 130, 246, 0.1)') : bgIdle,
                      transition: 'all 0.2s ease',
                      display: 'flex',
                      alignItems: 'center',
                    }}
                  >
                    <Input
                      value={redeemCode}
                      maxLength={32}
                      placeholder={t('recharge.redeem_code_placeholder', '输入兑换码')}
                      variant="borderless"
                      autoComplete="off"
                      spellCheck={false}
                      onChange={(e) => {
                        setRedeemCode(e.target.value);
                        if (errorMessage) setErrorMessage(null);
                      }}
                      onPressEnter={() => { void handleRedeem(); }}
                      style={{ flex: 1, background: 'transparent', fontSize: 15, padding: 0, color: labelColor }}
                    />
                  </div>
                </div>
                )}

                </>)}

                {couponOrderNo && (
                  <div
                    style={{
                      padding: isMobile ? '8px 10px' : '10px 12px',
                      borderRadius: 10,
                      background: bgIdle,
                      border: `1px solid ${borderIdle}`,
                      fontSize: 12,
                      color: descColor,
                      lineHeight: 1.5,
                    }}
                  >
                    {t('recharge.coupon_flow_hint', {
                      defaultValue: '将先在线充值 {{amount}} 至系统钱包（充值记录可查），到账后自动由系统余额完成该订单支付。',
                      amount: `${currencySymbol}${finalAmount.toFixed(2)}`,
                    })}
                  </div>
                )}

                {/* 支付手续费：渠道开启手续费时统一透明展示 */}
                {feeAmount > 0 && (
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '0 4px' }}>
                    <Text style={{ fontSize: isMobile ? 12 : 13, color: descColor }}>
                      {t('recharge.fee_label', { defaultValue: '支付手续费（{{percent}}%）', percent: feePercent })}
                    </Text>
                    <Text style={{ fontSize: isMobile ? 12 : 13, color: amountColor, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
                      +{currencySymbol} {feeAmount.toFixed(2)}
                    </Text>
                  </div>
                )}

                {/* 应付金额汇总卡片 */}
                <div style={{
                  marginTop: isMobile ? 0 : 'auto',
                  padding: isMobile ? '10px 12px' : '14px 18px',
                  background: summaryBg,
                  borderRadius: isMobile ? 10 : 14,
                  border: `1px solid ${summaryBorder}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                }}>
                  <div>
                    <Text type="secondary" style={{ fontSize: isMobile ? 11 : 12, display: 'block' }}>
                      {t('recharge.payable_amount', '支付金额')}
                    </Text>
                  </div>
                  <div style={{ textAlign: 'right' }}>
                    <div style={{ fontSize: isMobile ? 20 : 24, fontWeight: 800, color: amountColor, lineHeight: 1 }}>
                      {needsConversion
                        ? `${paySymbol} ${payPreview.toFixed(payDecimals)}`
                        : `${currencySymbol} ${payableAmount.toFixed(2)}`}
                    </div>
                    {(needsConversion || feeAmount > 0) && (
                      <Text style={{ fontSize: 11, color: subColor, display: 'block', marginTop: 4 }}>
                        {t(needsConversion ? 'recharge.fx_pay_hint' : 'recharge.credit_hint', {
                          defaultValue: needsConversion ? '到账 {{credit}} · 1 {{from}} ≈ {{rate}} {{to}}' : '到账 {{credit}}',
                          credit: '__credit_amount__',
                          from: defaultCurrencyCode,
                          rate: needsConversion ? Number((payRate as number).toPrecision(6)) : undefined,
                          to: payCurrency,
                        }).split('__credit_amount__').map((part, index) => (
                          <React.Fragment key={index}>
                            {index > 0 && <span style={{ color: amountColor }}>{currencySymbol} {finalAmount.toFixed(2)}</span>}
                            {part}
                          </React.Fragment>
                        ))}
                      </Text>
                    )}
                    {currentPromoHit && (
                      <Text
                        style={{
                          fontSize: 11,
                          color: isLight ? '#d97706' : '#fbbf24',
                          fontWeight: 600,
                          display: 'block',
                          marginTop: 4,
                        }}
                      >
                        +{currencySymbol} {currentPromoHit.giftAmount.toFixed(2)} {t('recharge.promo_gift_unit', '赠送金')}
                        {Boolean(
                          currentPromoHit.campaign.max_gift_cap &&
                          currentPromoHit.campaign.max_gift_cap > 0 &&
                          currentPromoHit.giftAmount >= currentPromoHit.campaign.max_gift_cap
                        ) && (
                          <span style={{ fontSize: 10, opacity: 0.85, marginLeft: 4, fontWeight: 500 }}>
                            {t('recharge.promo_cap_reached', '(已达单笔最高封顶)')}
                          </span>
                        )}
                      </Text>
                    )}
                    {willUpgradeLevel && (
                      <Text
                        style={{
                          fontSize: 11,
                          color: isLight ? '#1677ff' : '#60a5fa',
                          fontWeight: 600,
                          display: 'block',
                          marginTop: 4,
                        }}
                      >
                        {t('recharge.level_upgrade_hit', {
                          defaultValue: '达标直升 {{name}}',
                          name: willUpgradeLevel.target_level_name || willUpgradeLevel.target_group_key,
                        })}
                        {typeof willUpgradeLevel.target_discount === 'number' && willUpgradeLevel.target_discount < 1
                          ? ` (${willUpgradeLevel.target_discount}x)`
                          : ''}
                      </Text>
                    )}
                  </div>
                </div>
          </Col>

          {/* 右侧 Column：选择支付方式 */}
          <Col xs={24} md={13} style={{
            padding: isMobile ? 0 : '0 0 0 12px',
            borderLeft: isMobile ? 'none' : `1px solid ${borderIdle}`,
            borderTop: isMobile ? `1px solid ${borderIdle}` : 'none',
            paddingTop: isMobile ? 12 : 0,
            display: 'flex',
            flexDirection: 'column',
            gap: isMobile ? 10 : 14,
          }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <Text strong style={{ fontSize: isMobile ? 13 : 14, color: labelColor }}>
                {t('recharge.payment_method', '选择支付方式')}
              </Text>
              <Text style={{ fontSize: 11, color: subColor }}>
                {redeemMode ? t('recharge.redeem_code_ready', '兑换码兑换') : (
                  <>
                    {t('recharge.selected', {
                      defaultValue: '已选 {{name}}',
                      name: orderedPaymentOptions.find((o) => isOptionActive(o))?.name || t('recharge.payment_method', '支付方式'),
                    })}
                    {selectedChannel === 'allinpay' && paymentMethod === 'allinpay_wechat' ? ` · ${t('recharge.wechat_short', '微信')}` : ''}
                    {selectedChannel === 'allinpay' && paymentMethod === 'allinpay_alipay' ? ` · ${t('recharge.alipay_short', '支付宝')}` : ''}
                  </>
                )}
              </Text>
            </div>

            {/* 多支付方式网格列表（带自适应滚动容器） */}
            <div style={{
              maxHeight: isMobile ? undefined : 250,
              overflowY: isMobile ? 'visible' : 'auto',
              paddingRight: isMobile ? 0 : 4,
              opacity: redeemMode ? 0.45 : 1,
              pointerEvents: redeemMode ? 'none' : 'auto',
            }}>
              <Row gutter={[8, 8]}>
                {orderedPaymentOptions.map((opt) => {
                  const isSel = isOptionActive(opt);
                  return (
                    <Col span={12} key={opt.key}>
                      <div
                        onClick={() => { if (!redeemMode) handleSelectOption(opt); }}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          padding: isMobile ? '8px 10px' : '10px 12px',
                          height: isMobile ? 46 : 52,
                          borderRadius: isMobile ? 10 : 12,
                          cursor: 'pointer',
                          border: `2px solid ${isSel ? opt.activeBorderColor : borderIdle}`,
                          background: isSel ? opt.activeBg : bgIdle,
                          transition: 'all 0.2s cubic-bezier(0.4, 0, 0.2, 1)',
                          position: 'relative',
                        }}
                      >
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, overflow: 'hidden' }}>
                          {opt.icon}
                          <div style={{ display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
                            <Text strong style={{
                              color: labelColor,
                              fontSize: isMobile ? 12 : 13,
                              lineHeight: 1.2,
                              whiteSpace: 'nowrap',
                              textOverflow: 'ellipsis',
                              overflow: 'hidden'
                            }}>
                              {opt.name}
                            </Text>
                            {opt.badge && (
                              <span style={{
                                fontSize: 10,
                                color: opt.badgeColor,
                                fontWeight: 600,
                                marginTop: 2,
                                lineHeight: 1,
                              }}>
                                {opt.badge}
                              </span>
                            )}
                          </div>
                        </div>
                      </div>
                    </Col>
                  );
                })}
              </Row>
            </div>

            {showAllinpaySubPicker && (
              <div style={{
                padding: 12,
                borderRadius: 12,
                border: `1px solid ${borderIdle}`,
                background: bgIdle,
                opacity: redeemMode ? 0.45 : 1,
                pointerEvents: redeemMode ? 'none' : 'auto',
              }}>
                <Text style={{ fontSize: 12, color: subColor, display: 'block', marginBottom: 8 }}>
                  {t('recharge.allinpay_pick', '请选择通联支付方式')}
                </Text>
                <Row gutter={[10, 10]}>
                  {allinpayMethods.map((method) => {
                    const isSel = paymentMethod === method;
                    const isWechat = method === 'allinpay_wechat';
                    const accent = isWechat ? '#07c160' : '#1677ff';
                    return (
                      <Col span={12} key={method}>
                        <div
                          onClick={() => { if (!redeemMode) setPaymentMethod(method); }}
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 8,
                            padding: '10px 12px',
                            borderRadius: 10,
                            cursor: 'pointer',
                            border: `2px solid ${isSel ? accent : borderIdle}`,
                            background: isSel ? (isLight ? `${accent}0f` : `${accent}26`) : 'transparent',
                          }}
                        >
                          {isWechat
                            ? <WechatOutlined style={{ fontSize: 20, color: accent }} />
                            : <AlipayCircleOutlined style={{ fontSize: 20, color: accent }} />}
                          <Text strong style={{ color: labelColor, fontSize: 13 }}>
                            {isWechat ? t('recharge.wechat_pay', '微信支付') : t('recharge.alipay', '支付宝')}
                          </Text>
                        </div>
                      </Col>
                    );
                  })}
                </Row>
              </div>
            )}

            {errorMessage && !antomPickerOpen && (
              <div style={{
                padding: '8px 12px',
                background: 'rgba(239, 68, 68, 0.08)',
                border: '1px solid rgba(239, 68, 68, 0.2)',
                borderRadius: 10,
                textAlign: 'center',
              }}>
                <Text type="danger" style={{ fontSize: 12, fontWeight: 500 }}>⚠️ {errorMessage}</Text>
              </div>
            )}

            {/* 支付触发主按钮 */}
            <Button
              type="primary"
              block
              size="large"
              loading={redeemMode ? redeeming : loading}
              onClick={() => {
                if (redeemMode) {
                  void handleRedeem();
                  return;
                }
                if (paymentMethod === 'antom' && !antomMethod) {
                  setAntomPickerOpen(true);
                  return;
                }
                handleCreateOrder();
              }}
              disabled={redeemMode ? redeeming : finalAmount < 0.01}
              className="recharge-pay-btn"
              style={{
                marginTop: isMobile ? 4 : 'auto',
                borderRadius: 12,
                height: isMobile ? 44 : 48,
                fontSize: isMobile ? 14 : 15,
                fontWeight: 600,
                background: getPayButtonBackground(paymentMethod),
                color: payButtonFg,
                border: 'none',
                boxShadow: getPayButtonShadow(paymentMethod),
                transition: 'all 0.25s ease',
              }}
            >
              {(() => {
                const btnFg = { color: payButtonFg };
                if (redeemMode) {
                  return <Space style={btnFg}><GiftOutlined style={btnFg} />{t('recharge.redeem_code_btn', '兑换码兑换')}</Space>;
                }
                if (paymentMethod === 'hyperbc') {
                  return <Space style={btnFg}><span style={btnFg}>₿</span>{t('recharge.go_hyperbc', '去 HyperBC 支付')}</Space>;
                }
                if (paymentMethod === 'stripe') {
                  return <Space style={btnFg}><CreditCardOutlined style={btnFg} />{t('recharge.go_stripe', '去 Stripe 支付')}</Space>;
                }
                if (paymentMethod === 'infini') {
                  return <Space style={btnFg}><CreditCardOutlined style={btnFg} />{t('recharge.go_antom_method', { name: 'Infini' })}</Space>;
                }
                if (paymentMethod === 'anyway') {
                  return <Space style={btnFg}><CreditCardOutlined style={btnFg} />{t('recharge.go_anyway', '去 Anyway 支付')}</Space>;
                }
                if (paymentMethod === 'antom') {
                  const pickedItem = antomMethod
                    ? antomMethods.find((item) => item.paymentMethodType === antomMethod)
                    : undefined;
                  const pickedName = antomMethod
                    ? antomMethodLabel(antomMethod, pickedItem?.name)
                    : '';
                  const pickedLogo = resolveAntomMethodIcon(antomMethod, pickedItem?.logoUrl);
                  return (
                    <Space style={btnFg}>
                      {pickedLogo ? (
                        <span
                          style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            height: 22,
                            padding: '2px 5px',
                            borderRadius: 5,
                            background: 'rgba(255, 255, 255, 0.92)',
                          }}
                        >
                          <img
                            src={pickedLogo}
                            alt=""
                            style={{ height: 16, width: 'auto', maxWidth: 42, objectFit: 'contain', display: 'block' }}
                          />
                        </span>
                      ) : (
                        <AntomIcon style={btnFg} />
                      )}
                      {pickedName
                        ? t('recharge.go_antom_method', { defaultValue: '去 {{name}} 支付', name: pickedName })
                        : t('recharge.go_antom', '去 Antom 支付')}
                    </Space>
                  );
                }
                if (paymentMethod === 'alipay' || paymentMethod === 'allinpay_alipay') {
                  return (
                    <Space style={btnFg}>
                      <AlipayCircleOutlined style={btnFg} />
                      {paymentMethod === 'alipay'
                        ? t('recharge.go_alipay', '去支付宝支付')
                        : t('recharge.gen_alipay_qr', '生成支付宝支付码')}
                    </Space>
                  );
                }
                if (paymentMethod === 'wechat' || paymentMethod === 'allinpay_wechat') {
                  return <Space style={btnFg}><WechatOutlined style={btnFg} />{t('recharge.gen_wechat_qr', '生成微信支付码')}</Space>;
                }
                if (paymentMethod.startsWith('lakala_')) {
                  const modeKey = paymentMethod.replace('lakala_', '');
                  const modeDef = LAKALA_OFFICIAL_PAY_MODES.find((m) => m.key === modeKey);
                  const modeLabel = modeDef?.label || modeKey;
                  return (
                    <Space style={btnFg}>
                      {modeKey === 'wechat' ? (
                        <WechatOutlined style={btnFg} />
                      ) : modeKey === 'alipay' ? (
                        <AlipayCircleOutlined style={btnFg} />
                      ) : (
                        <OfficialPayLogo mode={modeKey} size={18} />
                      )}
                      <span>
                        {t('recharge.gen_sub_qr', {
                          defaultValue: '生成{{name}}码',
                          name: modeLabel,
                        })}
                      </span>
                    </Space>
                  );
                }
                if (paymentMethod === 'lakala') {
                  const channelName = selectedPayChannel
                    ? resolveChannelName(selectedPayChannel)
                    : t('recharge.channel_lakala_name', '拉卡拉支付');
                  return (
                    <Space style={btnFg}>
                      {selectedPayChannel?.logo_url ? (
                        <img
                          src={selectedPayChannel.logo_url}
                          alt=""
                          style={{ width: 18, height: 18, objectFit: 'contain', verticalAlign: 'middle' }}
                        />
                      ) : (
                        <LakalaIcon style={btnFg} />
                      )}
                      <span>
                        {t('recharge.gen_lakala_qr', {
                          defaultValue: '生成{{name}}码',
                          name: channelName,
                        })}
                      </span>
                    </Space>
                  );
                }
                return <Space style={btnFg}><WalletOutlined style={btnFg} />{t('recharge.go_pay', '去支付')}</Space>;
              })()}
            </Button>

            {/* 安全验证 Footer */}
            <div style={{ textAlign: 'center', display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6 }}>
              <SafetyCertificateOutlined style={{ fontSize: 12, color: '#10b981' }} />
              <Text type="secondary" style={{ fontSize: 11 }}>
                {t('recharge.trust_badge', '资金安全保障 · 充值后即时到账 · 正规支付渠道')}
              </Text>
            </div>
          </Col>
        </Row>
        <PayContactBar />
        </>
      )}
    </Modal>
    <Modal
      open={antomPickerOpen}
      title={antomCatalogLoading || antomMethods.length === 0 ? null : t('recharge.antom_methods', '选择支付方式')}
      centered
      width={480}
      onCancel={() => setAntomPickerOpen(false)}
      footer={antomCatalogLoading || antomMethods.length === 0 ? null : undefined}
      okText={t('recharge.go_antom', '去 Antom 支付')}
      cancelText={t('common.cancel', '取消')}
      okButtonProps={{ disabled: !antomMethod, loading }}
      onOk={handleCreateOrder}
      destroyOnClose
    >
      {antomCatalogLoading ? (
        <Skeleton active paragraph={{ rows: 4 }} />
      ) : antomMethods.length === 0 ? (
        <Text type="secondary">
          {t('recharge.antom_no_methods', '没有可用的支付方式')}
        </Text>
      ) : (
        <Row gutter={[8, 8]}>
          {antomMethods.map((item) => {
            const code = item.paymentMethodType;
            const active = antomMethod === code;
            const logo = item.logoUrl && item.logoUrl.startsWith('https://') ? item.logoUrl : '';
            return (
              <Col key={code} span={12}>
                <div
                  onClick={() => setAntomMethod(code)}
                  style={{
                    cursor: 'pointer',
                    borderRadius: 10,
                    padding: '10px 12px',
                    display: 'flex',
                    alignItems: 'center',
                    gap: 8,
                    border: active ? '1px solid #0284c7' : '1px solid rgba(148, 163, 184, 0.35)',
                    background: active ? 'rgba(2, 132, 199, 0.12)' : 'transparent',
                  }}
                >
                  <AntomMethodIcon code={code} fallbackUrl={logo} size={32} radius={7} />
                  <Text strong style={{ fontSize: 13 }}>{antomMethodLabel(code, item.name)}</Text>
                </div>
              </Col>
            );
          })}
        </Row>
      )}
      {errorMessage && (
        <Text type="danger" style={{ display: 'block', marginTop: 12, fontSize: 12 }}>
          {errorMessage}
        </Text>
      )}
    </Modal>
    </>
  );
};

export default RechargeModal;
