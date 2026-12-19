/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { Card, Typography, Row, Col, Table, Button, Tag, Grid, Tabs, Input, InputNumber, Modal, message, Space, Tooltip } from 'antd';
import {
  SwapOutlined,
  HistoryOutlined,
  CopyOutlined,
  TeamOutlined,
  GiftOutlined,
  WalletOutlined,
  PlusOutlined,
  TagOutlined,
  SearchOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import request from '../../utils/request';
import useSettingsStore from '../../store/settings';
import useAuthStore from '../../store/auth';
import { isSiteMaintenanceMode } from '../../utils/siteMode';
import { listPagination } from '../../components/ListPagination';
import { useThemeStore } from '../../store/theme';
import type { WalletStats, RechargeRecord } from '../../types';
import dayjs from 'dayjs';

import RechargeModal from './RechargeModal';
import { rechargeTypeFilters, rechargeTypeLabel, extractOrderNo, cleanRemark } from '../../utils/rechargeType';
import { copyWithFeedback } from '../../utils/clipboard';
import { formatApiDateTime } from '../../utils/timedisplay';
import { formatShortEndAt, orderedResolutionEntries } from '../Users/userModelDiscounts';
import PageHeader from '../../components/PageHeader';

const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

interface AffiliateSummary {
  total_referred: number;
  active_referred: number;
  today_referred: number;
  month_referred: number;
  commission_clawback: number;
  commission_net: number;
  signup_reward: number;
}

interface AffiliateReferral {
  uid: string;
  username: string;
  is_active: number;
  created_at: string;
  recharge_total: number;
  commission_net: number;
}

interface AffiliateLedgerItem {
  id: number;
  created_at: string;
  from_username: string;
  from_uid: string;
  source: string;
  ratio: number;
  amount: number;
  order_no?: string;
}

interface AffiliatePage<T> {
  total: number;
  page: number;
  page_size: number;
  items: T[];
}

interface AffiliateOverview {
  daily_invite_limit: number;
  link_clicks: number;
  summary: AffiliateSummary;
  referrals: AffiliatePage<AffiliateReferral>;
  ledger: AffiliatePage<AffiliateLedgerItem>;
}

const Wallet: React.FC = () => {
  const { t } = useTranslation();
  const { settings } = useSettingsStore();
  const { user } = useAuthStore();
  const maintenanceMode = user?.role !== 'admin' && isSiteMaintenanceMode(settings);
  const screens = useBreakpoint();

  const currencySymbol = settings?.currency?.currency_symbol || '$';
  const currencyUnit = settings?.currency?.currency_unit || t('common.currency_unit', '元');

  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';

  const subText = isLight ? '#71717a' : '#a1a1aa';
  const mainText = isLight ? '#09090b' : '#fafafa';
  const cardBg = isLight ? '#ffffff' : '#09090b';
  const statCardBg = isLight ? '#ffffff' : '#141414';
  const cardBorder = `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`;
  const neutralBg = isLight ? '#f4f4f5' : '#27272a';

  const [rechargeModalVisible, setRechargeModalVisible] = useState(false);
  const [stats, setStats] = useState<WalletStats | null>(null);
  const [records, setRecords] = useState<RechargeRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [transferring, setTransferring] = useState(false);
  const [transferOpen, setTransferOpen] = useState(false);
  const [transferAmount, setTransferAmount] = useState<number | null>(null);

  // 邀请返利与流水数据
  const [affiliateData, setAffiliateData] = useState<AffiliateOverview | null>(null);
  const [affiliateLoading, setAffiliateLoading] = useState(false);
  const [referralPage, setReferralPage] = useState(1);
  const [referralPageSize, setReferralPageSize] = useState(20);
  const [ledgerPage, setLedgerPage] = useState(1);
  const [ledgerPageSize, setLedgerPageSize] = useState(20);

  const [searchParams, setSearchParams] = useSearchParams();
  const paymentTimerRef = useRef<number | undefined>(undefined);
  const currentTab = searchParams.get('tab') || 'records';

  const fetchAffiliate = useCallback(async (refPage = referralPage, refPageSize = referralPageSize, ledPage = ledgerPage, ledPageSize = ledgerPageSize) => {
    setAffiliateLoading(true);
    try {
      const resp = await (request.get('/user/affiliate/overview', {
        params: {
          referral_page: refPage,
          referral_page_size: refPageSize,
          ledger_page: ledPage,
          ledger_page_size: ledPageSize,
        },
      }) as unknown as Promise<AffiliateOverview>);
      setAffiliateData(resp);
    } catch (e) {
      console.error(e);
    } finally {
      setAffiliateLoading(false);
    }
  }, [referralPage, referralPageSize, ledgerPage, ledgerPageSize]);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const [statsResp, recordsResp] = await Promise.all([
        request.get('/user/wallet') as unknown as Promise<WalletStats>,
        request.get('/user/recharge_records') as unknown as Promise<RechargeRecord[]>,
      ]);
      setStats(statsResp);
      setRecords(recordsResp || []);

      const affOn = Boolean(
        statsResp?.marketing_enabled ||
        (statsResp?.commission_ratio ?? 0) > 0 ||
        (statsResp?.commission_balance ?? 0) > 0
      );
      if (affOn) {
        fetchAffiliate(referralPage, referralPageSize, ledgerPage, ledgerPageSize);
      }
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  }, [fetchAffiliate, referralPage, referralPageSize, ledgerPage, ledgerPageSize]);

  const handleTransferCommission = async () => {
    const balance = stats?.commission_balance || 0;
    const minAmt = stats?.commission_transfer_min || 0;
    const maxAmt = stats?.commission_transfer_max || 0;
    const amount = Number(transferAmount);
    if (transferring || !(amount > 0)) {
      message.warning(t('wallet.transfer_enter_amount_warn'));
      return Promise.reject(new Error('invalid'));
    }
    if (minAmt > 0 && (balance < minAmt || amount < minAmt)) {
      message.warning(t('wallet.transfer_min_warn', { amount: `${currencySymbol}${minAmt}` }));
      return Promise.reject(new Error('invalid'));
    }
    if (maxAmt > 0 && amount > maxAmt) {
      message.warning(t('wallet.transfer_max_warn', { amount: `${currencySymbol}${maxAmt}` }));
      return Promise.reject(new Error('invalid'));
    }
    if (amount > balance) {
      message.warning(t('wallet.transfer_exceed_warn'));
      return Promise.reject(new Error('invalid'));
    }
    setTransferring(true);
    try {
      const resp = await (request.post('/user/affiliate/transfer', { amount }) as any);
      const transferred = Number(resp?.amount ?? amount);
      message.success(t('wallet.transfer_success_msg', { amount: `${currencySymbol}${transferred.toFixed(6)}` }));
      setTransferAmount(null);
      setTransferOpen(false);
      await Promise.all([
        fetchData(),
        fetchAffiliate(referralPage, referralPageSize, ledgerPage, ledgerPageSize),
      ]);
    } catch (e) {
      console.error(e);
      throw e;
    } finally {
      setTransferring(false);
    }
  };

  const inviteLink = `${window.location.origin}/register?aff=${user?.uid || ''}`;

  const copyInviteLink = async () => {
    await copyWithFeedback(inviteLink, t('wallet.copy_invite_link_success', '邀请链接已复制到剪贴板'), t('wallet.copy_failed', '复制失败，请手动选择复制'));
  };

  useEffect(() => {
    fetchData();
  }, []);

  useEffect(() => () => window.clearTimeout(paymentTimerRef.current), []);

  useEffect(() => {
    const payment = searchParams.get('payment');
    if (payment === 'success') {
      message.success(t('wallet.payment_success'));
      setSearchParams((prev) => {
        const next = new URLSearchParams(prev);
        next.delete('payment');
        return next;
      }, { replace: true });
      window.clearTimeout(paymentTimerRef.current);
      paymentTimerRef.current = window.setTimeout(() => void fetchData(), 3000);
    } else if (payment === 'cancelled') {
      message.info(t('wallet.payment_cancelled'));
      setSearchParams((prev) => {
        const next = new URLSearchParams(prev);
        next.delete('payment');
        return next;
      }, { replace: true });
    }
  }, [searchParams]);

  const handleTabChange = (key: string) => {
    setSearchParams((prev) => {
      const next = new URLSearchParams(prev);
      if (key === 'records') {
        next.delete('tab');
      } else {
        next.set('tab', key);
      }
      return next;
    }, { replace: true });
  };

  const columns: any[] = [
    {
      title: t('wallet.order_no', { defaultValue: '订单号' }),
      key: 'order_no',
      align: 'left' as const,
      onHeaderCell: () => ({ style: { paddingLeft: 15 } }),
      onCell: () => ({ style: { paddingLeft: 15 } }),
      render: (_: unknown, record: RechargeRecord) => {
        const orderNo = extractOrderNo(record);
        if (orderNo) {
          return (
            <Text style={{ fontFamily: 'monospace', fontSize: 12, color: mainText }}>
              {orderNo}
            </Text>
          );
        }
        return <Text style={{ color: subText }}>-</Text>;
      },
    },
    {
      title: t('wallet.col_fund_type'),
      dataIndex: 'recharge_type',
      key: 'recharge_type',
      align: 'center' as const,
      filters: rechargeTypeFilters(records.map((r) => r.recharge_type)),
      onFilter: (value: string | number | boolean, record: RechargeRecord) =>
        record.recharge_type === value,
      render: (type: string, record: RechargeRecord) => (
        <Tag
          bordered={false}
          style={{
            margin: 0,
            fontSize: 12,
            fontFamily: 'monospace',
            background: isLight ? '#f4f4f5' : '#27272a',
            color: mainText,
            border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
          }}
        >
          {rechargeTypeLabel(type, record.wallet_type, record.arts_channel)}
        </Tag>
      ),
    },
    {
      title: t('wallet.amount', { defaultValue: `金额 (${currencyUnit})`, unit: currencyUnit }),
      dataIndex: 'amount',
      key: 'amount',
      align: 'right' as const,
      filters: [
        { text: t('wallet.filter_increase'), value: 'positive' },
        { text: t('wallet.filter_decrease'), value: 'negative' },
      ],
      onFilter: (value: string | number | boolean, record: RechargeRecord) => {
        if (value === 'positive') return record.amount > 0;
        if (value === 'negative') return record.amount < 0;
        return true;
      },
      render: (amount: number, record: RechargeRecord) => {
        const safeAmt = Math.abs(Number(amount) || 0) < 0.0000005 ? 0 : (Number(amount) || 0);
        const feeAmt = Math.max(0, Math.abs(Number(record.fee_amount) || 0) < 0.005 ? 0 : (Number(record.fee_amount) || 0));
        return (
          <>
            <Text style={{ color: mainText, fontWeight: 500 }}>
              {safeAmt > 0 ? '+' : safeAmt < 0 ? '-' : ''}{currencySymbol}{Math.abs(safeAmt).toFixed(6)}
            </Text>
            {feeAmt > 0 && (
              <div>
                <Text style={{ color: subText, fontSize: 12 }}>
                  {t('wallet.payment_fee', { amount: `${currencySymbol}${feeAmt.toFixed(2)}` })}
                </Text>
              </div>
            )}
          </>
        );
      },
    },
    {
      title: t('wallet.time'),
      dataIndex: 'created_at',
      key: 'created_at',
      align: 'left' as const,
      render: (text: string) => <Text style={{ color: subText }}>{dayjs(text).format('YYYY/MM/DD HH:mm:ss')}</Text>,
    },
    {
      title: t('wallet.remark', { defaultValue: '备注' }),
      dataIndex: 'remark',
      key: 'remark',
      align: 'left' as const,
      render: (_: unknown, record: RechargeRecord) => {
        const cleaned = cleanRemark(record.remark, record.order_no);
        return <Text style={{ color: cleaned ? mainText : subText }}>{cleaned || '-'}</Text>;
      },
    },
  ];

  const commissionSourceLabel = (source: string) => {
    if (source === 'consumption') return t('affiliate_page.source_consumption', '消费返佣');
    if (source === 'recharge') return t('affiliate_page.source_recharge', '充值返佣');
    if (source === 'video') return t('affiliate_page.source_video', '视频消费返佣');
    if (source === 'refund') return t('affiliate_page.source_refund', '退款回冲');
    return t('affiliate_page.source_other', '其他');
  };

  const commissionSourceFilters = () => [
    { text: t('affiliate_page.source_consumption'), value: 'consumption' },
    { text: t('affiliate_page.source_recharge'), value: 'recharge' },
    { text: t('affiliate_page.source_video'), value: 'video' },
    { text: t('affiliate_page.source_refund'), value: 'refund' },
  ];

  const ledgerColumns: any[] = [
    {
      title: t('wallet.order_no', { defaultValue: '订单号' }),
      key: 'order_no',
      align: 'left' as const,
      onHeaderCell: () => ({ style: { paddingLeft: 15 } }),
      onCell: () => ({ style: { paddingLeft: 15 } }),
      render: (_: unknown, record: AffiliateLedgerItem) => {
        const orderNo = extractOrderNo(record);
        if (orderNo) {
          return (
            <Text style={{ fontFamily: 'monospace', fontSize: 12, color: mainText }}>
              {orderNo}
            </Text>
          );
        }
        return <Text style={{ color: subText }}>-</Text>;
      },
    },
    {
      title: t('wallet.col_fund_type'),
      dataIndex: 'source',
      key: 'source',
      align: 'center' as const,
      filters: commissionSourceFilters(),
      onFilter: (value: string | number | boolean, record: AffiliateLedgerItem) =>
        record.source === value,
      render: (source: string) => (
        <Tag
          bordered={false}
          style={{
            margin: 0,
            fontSize: 12,
            background: isLight ? '#f4f4f5' : '#27272a',
            color: mainText,
            border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
          }}
        >
          {commissionSourceLabel(source)}
        </Tag>
      ),
    },
    {
      title: t('wallet.amount', { defaultValue: `金额 (${currencyUnit})`, unit: currencyUnit }),
      dataIndex: 'amount',
      key: 'amount',
      align: 'right' as const,
      filters: [
        { text: t('wallet.filter_increase'), value: 'positive' },
        { text: t('wallet.filter_decrease'), value: 'negative' },
      ],
      onFilter: (value: string | number | boolean, record: AffiliateLedgerItem) => {
        if (value === 'positive') return record.amount > 0;
        if (value === 'negative') return record.amount < 0;
        return true;
      },
      render: (amount: number) => {
        const safeAmt = Math.abs(Number(amount) || 0) < 0.0000005 ? 0 : (Number(amount) || 0);
        return (
          <Text style={{ color: mainText, fontWeight: 500 }}>
            {safeAmt > 0 ? '+' : safeAmt < 0 ? '-' : ''}{currencySymbol}{Math.abs(safeAmt).toFixed(6)}
          </Text>
        );
      },
    },
    {
      title: t('wallet.time', { defaultValue: '时间' }),
      dataIndex: 'created_at',
      key: 'created_at',
      align: 'left' as const,
      render: (text: string) => <Text style={{ color: subText }}>{dayjs(text).format('YYYY/MM/DD HH:mm:ss')}</Text>,
    },
    {
      title: t('wallet.remark', { defaultValue: '备注' }),
      key: 'remark',
      align: 'left' as const,
      render: (_: unknown, record: AffiliateLedgerItem) => {
        const userLabel = record.from_username || record.from_uid || '-';
        const ratioStr = record.ratio > 0 ? `${Math.round(record.ratio * 100)}%` : '';
        return (
          <Text style={{ color: mainText }}>
            {t('wallet.from_user_prefix')}
            <span style={{ fontWeight: 500 }}>{userLabel}</span>
            {record.from_uid && record.from_username ? (
              <Text style={{ color: subText, fontSize: 12, marginLeft: 4 }}>({record.from_uid})</Text>
            ) : null}
            {ratioStr ? (
              <Tag bordered={false} style={{ marginLeft: 6, fontSize: 11, padding: '0 4px' }}>
                {t('wallet.rate_tag', { rate: ratioStr })}
              </Tag>
            ) : null}
          </Text>
        );
      },
    },
  ];

  const referralColumns: any[] = [
    {
      title: t('affiliate_page.col_user', '用户'),
      dataIndex: 'username',
      key: 'username',
      onHeaderCell: () => ({ style: { paddingLeft: 15 } }),
      onCell: () => ({ style: { paddingLeft: 15 } }),
      render: (_: string, row: AffiliateReferral) => (
        <div>
          <div style={{ color: mainText, fontWeight: 500 }}>{row.username || row.uid}</div>
          <Text style={{ color: subText, fontSize: 12 }}>{row.uid}</Text>
        </div>
      ),
    },
    {
      title: t('affiliate_page.col_status', '状态'),
      dataIndex: 'is_active',
      key: 'is_active',
      width: 100,
      render: (active: number) => (
        <Tag
          bordered={false}
          style={{
            margin: 0,
            fontSize: 12,
            background: active === 1 ? (isLight ? '#18181b' : '#fafafa') : (isLight ? '#f4f4f5' : '#27272a'),
            color: active === 1 ? (isLight ? '#fafafa' : '#18181b') : subText,
            border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
          }}
        >
          {active === 1 ? t('affiliate_page.active', '有效') : t('affiliate_page.inactive', '普通')}
        </Tag>
      ),
    },
    {
      title: t('affiliate_page.col_joined', '注册时间'),
      dataIndex: 'created_at',
      key: 'created_at',
      width: 180,
      render: (value: string) => <span style={{ whiteSpace: 'nowrap' }}>{formatApiDateTime(value)}</span>,
    },
    {
      title: t('affiliate_page.col_recharge', '累计充值'),
      dataIndex: 'recharge_total',
      key: 'recharge_total',
      align: 'right' as const,
      render: (value: number) => {
        const v = Math.max(0, Math.abs(Number(value) || 0) < 0.0000005 ? 0 : (Number(value) || 0));
        return `${currencySymbol}${v.toFixed(6)}`;
      },
    },
    {
      title: t('affiliate_page.col_commission', '累计返佣'),
      dataIndex: 'commission_net',
      key: 'commission_net',
      align: 'right' as const,
      render: (value: number) => {
        const v = Math.abs(Number(value) || 0) < 0.0000005 ? 0 : (Number(value) || 0);
        return (
          <span style={{ color: v < 0 ? (isLight ? '#dc2626' : '#f87171') : mainText, fontWeight: 500 }}>
            {currencySymbol}{v.toFixed(6)}
          </span>
        );
      },
    },
  ];

  const modelDiscountData = stats?.discounted_models || [];
  const [modelSearchKeyword, setModelSearchKeyword] = useState('');

  const filteredModelDiscountData = useMemo(() => {
    const list = stats?.discounted_models || [];
    const kw = modelSearchKeyword.trim().toLowerCase();
    if (!kw) return list;
    return list.filter((item) => {
      const mid = String(item.mid ?? '').toLowerCase();
      const name = String(item.name ?? '').toLowerCase();
      const modelId = String(item.model_id ?? '').toLowerCase();
      return mid.includes(kw) || name.includes(kw) || modelId.includes(kw);
    });
  }, [stats?.discounted_models, modelSearchKeyword]);

  const modelColumns = [
    {
      title: t('wallet.col_model_mid'),
      dataIndex: 'mid',
      key: 'mid',
      onHeaderCell: () => ({ style: { paddingLeft: 15 } }),
      onCell: () => ({ style: { paddingLeft: 15 } }),
      render: (text: string) => <Text style={{ color: subText, fontSize: 13, fontFamily: 'monospace' }}>{text}</Text>,
    },
    {
      title: t('wallet.col_model_name'),
      dataIndex: 'name',
      key: 'name',
      render: (text: string, record: (typeof modelDiscountData)[number]) => {
        const mutedTagStyle: React.CSSProperties = {
          borderRadius: 4,
          margin: 0,
          padding: '0 4px',
          fontSize: 10,
          lineHeight: '18px',
          marginLeft: 6,
          background: isLight ? '#f4f4f5' : '#27272a',
          color: isLight ? '#71717a' : '#a1a1aa',
          border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
        };
        return (
          <span>
            <Text style={{ color: (record.delisted || record.is_disabled) ? subText : mainText, fontWeight: 500 }}>{text}</Text>
            {record.delisted && <Tag style={mutedTagStyle}>{t('wallet.tag_unlisted')}</Tag>}
            {record.is_disabled && <Tag style={mutedTagStyle}>{t('wallet.tag_disabled')}</Tag>}
          </span>
        );
      },
    },
    {
      title: t('wallet.col_request_id'),
      dataIndex: 'model_id',
      key: 'model_id',
      render: (text: string) => (
        <Text 
          copyable={!!text && text !== '-' ? { text: String(text) } : false} 
          style={{ color: subText, fontSize: 13, fontFamily: 'monospace' }}
        >
          {text || '-'}
        </Text>
      ),
    },
    {
      title: t('wallet.col_exclusive_discount'),
      dataIndex: 'actual_discount',
      key: 'discount',
      align: 'right' as const,
      render: (_: number, record: (typeof modelDiscountData)[number]) => {
        const resEntries = orderedResolutionEntries(record.resolution_discounts);
        return (
          <Space size={6} wrap style={{ justifyContent: 'flex-end' }}>
            {resEntries.length > 0 ? (
              resEntries.map(([resKey, rate]) => (
                <Tag key={resKey} color="green" style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                  {resKey}: {rate}x
                </Tag>
              ))
            ) : record.actual_discount > 0 ? (
              <Text style={{ color: mainText }}>
                {record.actual_discount}x
              </Text>
            ) : null}
            {record.limit != null && (
              <Tooltip title={t('wallet.floor_price_tooltip', { discount: record.discount, limit: record.limit })}>
                <Tag color="orange" style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 4px' }}>
                  {t('wallet.floor_price_tag', { limit: record.limit })}
                </Tag>
              </Tooltip>
            )}
            {record.cache_read_discount != null && (
              record.cache_read_limit != null ? (
                <Tooltip title={t('wallet.cache_read_floor_tooltip', {
                  discount: record.cache_read_raw_discount ?? record.cache_read_discount,
                  limit: record.cache_read_limit,
                  defaultValue: `原配置读缓 ${record.cache_read_raw_discount ?? record.cache_read_discount}x，受读缓限价 ${record.cache_read_limit}x 保底`,
                })}>
                  <Tag color="cyan" style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                    {t('wallet.cache_read_discount_tag', {
                      rate: record.cache_read_discount,
                      defaultValue: `读缓 ${record.cache_read_discount}x`,
                    })}
                  </Tag>
                </Tooltip>
              ) : (
                <Tag color="cyan" style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                  {t('wallet.cache_read_discount_tag', {
                    rate: record.cache_read_discount,
                    defaultValue: `读缓 ${record.cache_read_discount}x`,
                  })}
                </Tag>
              )
            )}
          </Space>
        );
      },
    },
    {
      title: t('wallet.col_discount_validity', '有效期'),
      dataIndex: 'end_at',
      key: 'end_at',
      align: 'right' as const,
      render: (endAt?: string) => {
        const shortEnd = formatShortEndAt(endAt);
        return (
          <Text style={{ color: subText, fontSize: 12, whiteSpace: 'nowrap' }}>
            {shortEnd
              ? t('profile.discount_valid_until', '有效期至 {{end}}', { end: shortEnd })
              : t('redemptions.permanent', '长期有效')}
          </Text>
        );
      },
    },
  ];

  const hasAffiliate = Boolean(
    stats?.marketing_enabled ||
    (stats?.commission_ratio ?? 0) > 0 ||
    (stats?.commission_balance ?? 0) > 0
  );

  const normalizeZero = (v: number) => (Math.abs(v) < 0.0000005 ? 0 : v);
  const giftBalance = Math.max(0, normalizeZero(stats?.gift_balance || 0));
  const systemBalance = normalizeZero(stats?.balance || 0);
  const creditLimit = Math.max(0, normalizeZero(stats?.credit_limit || 0));
  const totalConsumption = Math.max(0, normalizeZero(stats?.total_consumption || 0));
  const systemUsed = Math.max(0, normalizeZero(stats?.used_quota || 0));
  const giftUsed = Math.max(0, normalizeZero(stats?.gift_used_quota || 0));
  const commissionBalance = Math.max(0, normalizeZero(stats?.commission_balance || 0));
  const commissionNet = normalizeZero(affiliateData?.summary?.commission_net || 0);
  const commissionClawback = Math.max(0, normalizeZero(affiliateData?.summary?.commission_clawback || 0));
  const signupReward = Math.max(0, normalizeZero(affiliateData?.summary?.signup_reward || 0));
  const totalAvailable = normalizeZero(systemBalance + creditLimit + giftBalance).toFixed(6);

  const tabItems = [
    ...(stats?.merchant_models ? [{
      key: 'merchant-models',
      label: <span style={{ fontSize: 14, fontWeight: 500 }}><TagOutlined style={{ marginRight: 6 }} />{t('wallet.merchant_models', '商户模型')}</span>,
      children: <div style={{ borderRadius: 8, border: cardBorder, overflow: 'hidden', background: cardBg }}>
        <div style={{ padding: 16 }}><Text type="secondary">{t('wallet.merchant_price_note', '倍率按当前时段计算，详细费率请查看模型广场。')} </Text><a href="/home/models">{t('wallet.merchant_price_link', '查看详细费率')}</a></div>
        <Table dataSource={stats.merchant_models} rowKey="mid" pagination={listPagination()} size="middle" scroll={{ x: 'max-content' }} columns={[
          { title: t('wallet.col_model_mid'), dataIndex: 'mid' },
          { title: t('wallet.col_model_name'), dataIndex: 'name' },
          { title: t('wallet.col_request_id'), dataIndex: 'model_id' },
          { title: t('wallet.merchant_price_factor', '当前价格倍率'), dataIndex: 'price_factor', render: (value: number) => `${value}x` },
        ]} />
      </div>,
    }] : []),
    {
      key: 'records',
      label: (
        <span style={{ fontSize: 14, fontWeight: 500 }}>
          <HistoryOutlined style={{ marginRight: 6 }} />
          {t('wallet.recharge_records', '充值记录')}
        </span>
      ),
      children: (
        <div style={{ borderRadius: 8, border: cardBorder, overflow: 'hidden', background: cardBg }}>
          <Table
            dataSource={records}
            columns={columns}
            rowKey="id"
            loading={loading}
            pagination={listPagination()}
            size="middle"
            scroll={{ x: 'max-content' }}
            style={{ margin: 0 }}
          />
        </div>
      ),
    },
    ...(hasAffiliate ? [
      {
        key: 'referrals',
        label: (
          <span style={{ fontSize: 14, fontWeight: 500 }}>
            <TeamOutlined style={{ marginRight: 6 }} />
            {t('affiliate_page.tab_referrals', '邀请用户')}
            {(affiliateData?.referrals?.total || 0) > 0 && (
              <Tag bordered={false} style={{ marginLeft: 6, borderRadius: 10, fontSize: 11, padding: '0 6px' }}>
                {affiliateData?.referrals?.total}
              </Tag>
            )}
          </span>
        ),
        children: (
          <div style={{ borderRadius: 8, border: cardBorder, overflow: 'hidden', background: cardBg }}>
            <Table<AffiliateReferral>
              rowKey="uid"
              loading={affiliateLoading}
              dataSource={affiliateData?.referrals?.items || []}
              pagination={listPagination({
                current: referralPage,
                pageSize: referralPageSize,
                total: affiliateData?.referrals?.total || 0,
                onChange: (page, pageSize) => {
                  const newPage = pageSize !== referralPageSize ? 1 : page;
                  setReferralPage(newPage);
                  setReferralPageSize(pageSize);
                  fetchAffiliate(newPage, pageSize, ledgerPage, ledgerPageSize);
                },
              })}
              size="middle"
              scroll={{ x: 'max-content' }}
              style={{ margin: 0 }}
              locale={{ emptyText: t('affiliate_page.empty_referrals', '暂无邀请用户') }}
              columns={referralColumns}
            />
          </div>
        ),
      },
      {
        key: 'ledger',
        label: (
          <span style={{ fontSize: 14, fontWeight: 500 }}>
            <WalletOutlined style={{ marginRight: 6 }} />
            {t('affiliate_page.tab_ledger', '返佣流水')}
            {(affiliateData?.ledger?.total || 0) > 0 && (
              <Tag bordered={false} style={{ marginLeft: 6, borderRadius: 10, fontSize: 11, padding: '0 6px' }}>
                {affiliateData?.ledger?.total}
              </Tag>
            )}
          </span>
        ),
        children: (
          <div style={{ borderRadius: 8, border: cardBorder, overflow: 'hidden', background: cardBg }}>
            <Table<AffiliateLedgerItem>
              rowKey="id"
              loading={affiliateLoading}
              dataSource={affiliateData?.ledger?.items || []}
              pagination={listPagination({
                current: ledgerPage,
                pageSize: ledgerPageSize,
                total: affiliateData?.ledger?.total || 0,
                onChange: (page, pageSize) => {
                  const newPage = pageSize !== ledgerPageSize ? 1 : page;
                  setLedgerPage(newPage);
                  setLedgerPageSize(pageSize);
                  fetchAffiliate(referralPage, referralPageSize, newPage, pageSize);
                },
              })}
              size="middle"
              scroll={{ x: 'max-content' }}
              style={{ margin: 0 }}
              locale={{ emptyText: t('affiliate_page.empty_ledger', '暂无返佣流水') }}
              columns={ledgerColumns}
            />
          </div>
        ),
      }
    ] : []),
    ...(modelDiscountData.length > 0 ? [
      {
        key: 'models',
        label: (
          <span style={{ fontSize: 14, fontWeight: 500 }}>
            <TagOutlined style={{ marginRight: 6 }} />
            {t('wallet.tab_discounted_models', { count: modelDiscountData.length })}
          </span>
        ),
        children: (
          <div>
            <div style={{ marginBottom: 8 }}>
              <Input
                allowClear
                prefix={<SearchOutlined style={{ color: subText }} />}
                placeholder={t('wallet.search_discounted_models_placeholder', '搜索模型 MID / 模型名称 / 请求模型ID')}
                value={modelSearchKeyword}
                onChange={(e) => setModelSearchKeyword(e.target.value)}
                style={{ width: screens.xs ? '100%' : 320 }}
              />
            </div>
            <div style={{ borderRadius: 8, border: cardBorder, overflow: 'hidden', background: cardBg }}>
              <Table
                dataSource={filteredModelDiscountData}
                columns={modelColumns}
                rowKey="mid"
                pagination={listPagination()}
                size="middle"
                scroll={{ x: 'max-content' }}
                style={{ margin: 0 }}
              />
            </div>
          </div>
        ),
      }
    ] : [])
  ];

  const validTabKeys = tabItems.map((item) => item.key);
  const activeTabKey = validTabKeys.includes(currentTab) ? currentTab : 'records';

  return (
    <div style={{ maxWidth: 1200, margin: '0 auto', padding: screens.md ? '10px 0 32px 0' : '8px 0 20px 0' }}>
      {/* 统一标准页面头部 */}
      <PageHeader
        title={t('wallet.wallet_and_account', '钱包与账户')}
        description={t('wallet.page_desc')}
        marginBottom={14}
      />

      {/* Main Balances Grid */}
      <Row gutter={[10, 10]} style={{ marginBottom: 8 }}>
        <Col xs={24} sm={12} lg={8}>
          <Card 
            style={{ borderRadius: 8, height: '100%', border: cardBorder, background: statCardBg, boxShadow: '0 1px 2px 0 rgba(0, 0, 0, 0.05)' }}
            styles={{ body: { padding: '20px' } }}
            bordered={false}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
              <Text style={{ color: subText, fontSize: 13, fontWeight: 500 }}>{t('wallet.total_available')}</Text>
              <SwapOutlined style={{ color: subText }} />
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 14, flexWrap: 'wrap' }}>
              <div style={{ fontSize: 26, fontWeight: 700, color: mainText, letterSpacing: '-0.025em', lineHeight: 1.1, wordBreak: 'break-word' }}>
                {currencySymbol}{totalAvailable}
              </div>
              {(!loading && stats?.pay_enabled !== false) && (
                <Tooltip title={maintenanceMode ? t('wallet.maintenance_recharge_disabled', '站点维护中，暂不支持在线充值') : undefined}>
                  <Button
                    type="primary"
                    className="wallet-recharge-action-btn"
                    disabled={maintenanceMode}
                    onClick={() => {
                      if (maintenanceMode) {
                        message.warning(t('wallet.maintenance_recharge_disabled', '站点维护中，暂不支持在线充值'));
                        return;
                      }
                      setRechargeModalVisible(true);
                    }}
                    style={{
                      borderRadius: 8,
                      padding: '0 16px',
                      height: 34,
                      margin: '-3px 0',
                      fontSize: 13.5,
                      fontWeight: 600,
                      letterSpacing: '0.01em',
                      background: isLight
                        ? 'linear-gradient(180deg, #27272a 0%, #09090b 100%)'
                        : 'linear-gradient(180deg, #ffffff 0%, #e4e4e7 100%)',
                      color: isLight ? '#fafafa' : '#09090b',
                      border: isLight ? '1px solid #09090b' : '1px solid rgba(255, 255, 255, 0.9)',
                      boxShadow: isLight
                        ? '0 2px 8px rgba(9, 9, 11, 0.2), inset 0 1px 0 rgba(255, 255, 255, 0.16)'
                        : '0 2px 10px rgba(255, 255, 255, 0.12), inset 0 1px 0 #ffffff',
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 6,
                      flexShrink: 0,
                      opacity: maintenanceMode ? 0.5 : 1,
                    }}
                  >
                    <PlusOutlined style={{ fontSize: 13 }} /> {t('wallet.online_recharge', '在线充值')}
                  </Button>
                </Tooltip>
              )}
            </div>
            <div style={{ marginTop: 8 }}>
              <Text style={{ color: subText, fontSize: 12 }}>
                {t('wallet.spent_prefix')}{currencySymbol}{totalConsumption.toFixed(6)}
              </Text>
            </div>
          </Card>
        </Col>

        <Col xs={24} sm={12} lg={8}>
          <Card 
            style={{ borderRadius: 8, height: '100%', border: cardBorder, background: statCardBg, boxShadow: '0 1px 2px 0 rgba(0, 0, 0, 0.05)' }}
            styles={{ body: { padding: '20px' } }}
            bordered={false}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
              <Text style={{ color: subText, fontSize: 13, fontWeight: 500 }}>{t('wallet.system_balance', '系统总余额')}</Text>
              <WalletOutlined style={{ color: subText }} />
            </div>
            <div style={{ fontSize: 26, fontWeight: 700, color: mainText, letterSpacing: '-0.025em', lineHeight: 1.1 }}>
              {currencySymbol}{systemBalance.toFixed(6)}
            </div>
            <div style={{ marginTop: 8 }}>
              {creditLimit > 0 ? (
                <Text style={{ color: subText, fontSize: 12 }}>
                  {t('wallet.credit_limit_prefix')}{currencySymbol}{creditLimit.toFixed(6)} · {t('wallet.spent_prefix')}{currencySymbol}{systemUsed.toFixed(6)}
                </Text>
              ) : (
                <Text style={{ color: subText, fontSize: 12 }}>
                  {t('wallet.spent_prefix')}{currencySymbol}{systemUsed.toFixed(6)}
                </Text>
              )}
            </div>
          </Card>
        </Col>

        <Col xs={24} sm={12} lg={8}>
          <Card 
            style={{ borderRadius: 8, height: '100%', border: cardBorder, background: statCardBg, boxShadow: '0 1px 2px 0 rgba(0, 0, 0, 0.05)' }}
            styles={{ body: { padding: '20px' } }}
            bordered={false}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
              <Text style={{ color: subText, fontSize: 13, fontWeight: 500 }}>{t('wallet.gift_balance', '赠送金余额')}</Text>
              <GiftOutlined style={{ color: subText }} />
            </div>
            <div style={{ fontSize: 26, fontWeight: 700, color: mainText, letterSpacing: '-0.025em', lineHeight: 1.1 }}>
              {currencySymbol}{giftBalance.toFixed(6)}
            </div>
            <div style={{ marginTop: 8 }}>
              <Text style={{ color: subText, fontSize: 12 }}>
                {t('wallet.priority_deduction', '优先扣除')} · {t('wallet.spent_prefix')}{currencySymbol}{giftUsed.toFixed(6)}
              </Text>
            </div>
          </Card>
        </Col>
      </Row>

      {/* 邀请好友获返利：简洁整合卡片（含佣金钱包数据与划转） */}
      {hasAffiliate && (
        <Card
          style={{
            marginBottom: 8,
            borderRadius: 8,
            border: cardBorder,
            background: cardBg,
            boxShadow: '0 1px 2px 0 rgba(0, 0, 0, 0.05)',
          }}
          styles={{ body: { padding: '16px 20px' } }}
          bordered={false}
        >
          <div style={{
            display: 'flex',
            flexDirection: screens.lg ? 'row' : 'column',
            alignItems: screens.lg ? 'center' : 'stretch',
            justifyContent: 'space-between',
            gap: 16,
            marginBottom: 12,
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
              <div style={{
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 32,
                height: 32,
                borderRadius: 6,
                background: neutralBg,
                color: mainText,
              }}>
                <TeamOutlined style={{ fontSize: 16 }} />
              </div>
              <div>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <Text style={{ fontSize: 15, fontWeight: 600, color: mainText }}>
                    {t('wallet.invite_friends', '邀请好友获返利')}
                  </Text>
                  {stats?.marketing_enabled ? (
                    <Tag bordered={false} style={{ margin: 0, fontSize: 12 }}>
                      {stats?.commission_basis === 'recharge' ? t('affiliate_page.basis_recharge', '按充值') : t('affiliate_page.basis_consumption', '按实际消费')}
                      {' · '}
                      {Math.round((stats?.commission_ratio || 0) * 100)}%
                    </Tag>
                  ) : (
                    <Tag bordered={false} style={{ margin: 0, fontSize: 12, background: neutralBg, color: subText }}>
                      {t('affiliate_page.awards_paused', '已停止发放')}
                    </Tag>
                  )}
                  {(affiliateData?.daily_invite_limit || 0) > 0 && (
                    <Tag bordered={false} style={{ margin: 0, fontSize: 12 }}>
                      {t('affiliate_page.daily_limit', '每日限额')}: {affiliateData?.summary?.today_referred || 0}/{affiliateData?.daily_invite_limit}
                    </Tag>
                  )}
                </div>
              </div>
            </div>

            <div style={{
              display: 'flex',
              gap: 8,
              alignItems: 'center',
              maxWidth: screens.lg ? 560 : '100%',
              width: screens.lg ? 'auto' : '100%',
              flex: screens.lg ? '1 1 auto' : undefined,
              justifyContent: screens.lg ? 'flex-end' : 'stretch',
            }}>
              <div style={{
                background: neutralBg,
                padding: '6px 12px',
                borderRadius: 6,
                border: cardBorder,
                flex: 1,
                minWidth: 0,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}>
                <Text style={{
                  color: mainText,
                  fontSize: 12,
                  fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                }}>
                  {inviteLink}
                </Text>
              </div>
              <Button
                icon={<CopyOutlined />}
                onClick={copyInviteLink}
                style={{
                  height: 32,
                  borderRadius: 6,
                  fontSize: 13,
                  flexShrink: 0,
                }}
              >
                {t('affiliate_page.copy', '复制链接')}
              </Button>
            </div>
          </div>

          <div style={{
            display: 'flex',
            flexWrap: 'wrap',
            gap: screens.md ? '16px 28px' : '12px 16px',
            paddingTop: 12,
            borderTop: `1px dashed ${isLight ? '#f4f4f5' : '#27272a'}`,
            alignItems: 'center',
            fontSize: 13,
          }}>
            {/* 佣金钱包余额与划转 */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
              <div>
                <Text style={{ color: subText }}>{t('wallet.commission_wallet_label')}: </Text>
                <Text style={{ color: mainText, fontWeight: 700, fontSize: 14 }}>
                  {currencySymbol}{commissionBalance.toFixed(6)}
                </Text>
              </div>
              <Tooltip title={maintenanceMode ? t('wallet.maintenance_transfer_disabled', '站点维护中，暂不支持余额转入操作') : undefined}>
                <Button
                  size="small"
                  disabled={maintenanceMode}
                  onClick={() => {
                    if (maintenanceMode) {
                      message.warning(t('wallet.maintenance_transfer_disabled', '站点维护中，暂不支持余额转入操作'));
                      return;
                    }
                    setTransferAmount(null);
                    setTransferOpen(true);
                  }}
                  style={{
                    fontSize: 12,
                    height: 24,
                    padding: '0 8px',
                    borderRadius: 4,
                  }}
                >
                  {t('wallet.commission_transfer_btn')}
                </Button>
              </Tooltip>
            </div>

            {/* 累计净返佣 */}
            <div>
              <Text style={{ color: subText }}>{t('affiliate_page.net', '累计净返佣')}: </Text>
              <Text style={{ color: mainText, fontWeight: 600 }}>
                {currencySymbol}{commissionNet.toFixed(6)}
              </Text>
              {commissionClawback > 0 && (
                <Text style={{ color: subText, fontSize: 12 }}>
                  {' '}({t('affiliate_page.clawback', '回冲')}: {currencySymbol}{commissionClawback.toFixed(6)})
                </Text>
              )}
            </div>

            {/* 累计邀请 */}
            <div>
              <Text style={{ color: subText }}>{t('affiliate_page.referred', '累计邀请')}: </Text>
              <Text style={{ color: mainText, fontWeight: 600 }}>{affiliateData?.summary?.total_referred ?? (stats?.total_referred || 0)}</Text>
              <Text style={{ color: subText, fontSize: 12 }}>
                {' '}({t('affiliate_page.today_referred', '今日')}: {affiliateData?.summary?.today_referred || 0} · {t('affiliate_page.month_referred', '本月')}: {affiliateData?.summary?.month_referred || 0} · {t('affiliate_page.active_referred', '有效')}: {affiliateData?.summary?.active_referred || 0})
              </Text>
            </div>

            {/* 推广点击 */}
            {(affiliateData?.link_clicks || 0) > 0 && (
              <div>
                <Text style={{ color: subText }}>{t('affiliate_page.clicks', '推广点击')}: </Text>
                <Text style={{ color: mainText, fontWeight: 600 }}>{affiliateData?.link_clicks}</Text>
              </div>
            )}

            {/* 注册奖励 */}
            {signupReward > 0 && (
              <div>
                <Text style={{ color: subText }}>{t('affiliate_page.signup_reward', '注册奖励')}: </Text>
                <Text style={{ color: mainText, fontWeight: 600 }}>{currencySymbol}{signupReward.toFixed(6)}</Text>
              </div>
            )}
          </div>
        </Card>
      )}



      {/* Tabs for Records, Referrals, Ledger & Models */}
      <div className="wallet-tab-table-wrapper">
        <style>{`
          .wallet-tab-table-wrapper .ant-table-thead > tr > th:first-child,
          .wallet-tab-table-wrapper .ant-table-tbody > tr:not(.ant-table-measure-row) > td:first-child {
            padding-left: 15px !important;
          }
          @keyframes walletRechargeShimmer {
            0% { transform: translateX(-140%) skewX(-22deg); }
            35%, 100% { transform: translateX(240%) skewX(-22deg); }
          }
          .wallet-recharge-action-btn.ant-btn {
            position: relative !important;
            overflow: hidden !important;
            outline: none !important;
            transition: transform 0.22s cubic-bezier(0.34, 1.56, 0.64, 1), box-shadow 0.25s ease, filter 0.22s ease !important;
          }
          .wallet-recharge-action-btn.ant-btn::after {
            content: '';
            position: absolute;
            top: 0;
            left: 0;
            width: 45%;
            height: 100%;
            background: linear-gradient(
              90deg,
              rgba(255, 255, 255, 0) 0%,
              rgba(255, 255, 255, ${isLight ? '0.28' : '0.65'}) 50%,
              rgba(255, 255, 255, 0) 100%
            );
            transform: translateX(-140%) skewX(-22deg);
            animation: walletRechargeShimmer 3.4s ease-in-out infinite;
            pointer-events: none;
          }
          .wallet-recharge-action-btn.ant-btn:hover {
            transform: translateY(-1.5px) !important;
            box-shadow: ${
              isLight
                ? '0 6px 16px rgba(9, 9, 11, 0.26), inset 0 1px 0 rgba(255, 255, 255, 0.22)'
                : '0 6px 18px rgba(255, 255, 255, 0.22), 0 0 0 1px rgba(255, 255, 255, 0.25), inset 0 1px 0 #ffffff'
            } !important;
          }
          .wallet-recharge-action-btn.ant-btn:hover .anticon {
            transform: scale(1.12) rotate(90deg);
            transition: transform 0.25s cubic-bezier(0.34, 1.56, 0.64, 1);
          }
          .wallet-recharge-action-btn.ant-btn:active {
            transform: translateY(0) scale(0.98) !important;
          }
        `}</style>
        <Tabs
          activeKey={activeTabKey}
          onChange={handleTabChange}
          tabBarStyle={{ borderBottom: cardBorder, marginBottom: 10 }}
          items={tabItems}
        />
      </div>

      <Modal
        title={t('wallet.transfer_modal_title')}
        open={transferOpen}
        onCancel={() => {
          if (!transferring) setTransferOpen(false);
        }}
        onOk={handleTransferCommission}
        okText={t('wallet.transfer_confirm_btn')}
        confirmLoading={transferring}
        cancelText={t('common.cancel')}
        destroyOnHidden
      >
        <div style={{ marginBottom: 12 }}>
          <Text style={{ color: subText }}>
            {t('wallet.commission_wallet_balance_prefix')}
          </Text>
          <Text strong>{currencySymbol}{commissionBalance.toFixed(6)}</Text>
        </div>
        <InputNumber
          value={transferAmount}
          onChange={(value) => setTransferAmount(typeof value === 'number' ? value : null)}
          min={0}
          step={1}
          precision={6}
          placeholder={t('wallet.transfer_input_placeholder')}
          status={(stats?.commission_transfer_min || 0) > 0 && transferAmount != null && transferAmount > 0 && transferAmount < (stats?.commission_transfer_min || 0) ? 'error' : undefined}
          style={{ width: '100%' }}
          autoFocus
        />
        {(stats?.commission_transfer_min || 0) > 0 && transferAmount != null && transferAmount > 0 && transferAmount < (stats?.commission_transfer_min || 0) ? (
          <Text style={{ color: isLight ? '#dc2626' : '#f87171', fontSize: 12, display: 'block', marginTop: 8 }}>
            {t('wallet.transfer_below_min_error', { min: `${currencySymbol}${(stats?.commission_transfer_min || 0).toFixed(6)}` })}
          </Text>
        ) : (
          <Text style={{ color: subText, fontSize: 12, display: 'block', marginTop: 8 }}>
            {(stats?.commission_transfer_min || 0) > 0
              ? t('wallet.transfer_min_limit', { amount: `${currencySymbol}${stats?.commission_transfer_min}` })
              : t('wallet.transfer_no_min')}
            {' · '}
            {(stats?.commission_transfer_max || 0) > 0
              ? t('wallet.transfer_max_limit', { amount: `${currencySymbol}${stats?.commission_transfer_max}` })
              : t('wallet.transfer_no_max')}
          </Text>
        )}
      </Modal>

      <RechargeModal 
        visible={rechargeModalVisible}
        onCancel={() => setRechargeModalVisible(false)}
        onSuccess={() => {
          setRechargeModalVisible(false);
          fetchData();
        }}
      />
    </div>
  );
};

export default Wallet;
