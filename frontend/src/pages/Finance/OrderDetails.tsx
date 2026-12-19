/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { artsPaymentLabel } from '../../constants/paymentChannels';
import React, { useCallback, useEffect, useState } from 'react';
import {
  Table,
  Card,
  Typography,
  Space,
  Input,
  Button,
  Tag,
  Select,
  Grid,
  List,
  Modal,
  Drawer,
  Empty,
  Spin,
  Popconfirm,
  Tooltip,
  Alert,
  message,
  theme,
} from 'antd';
import { hasMerchantPayPlugin, MerchantPayLedger } from '../../plugins-registry';
import { listPagination, useListPager } from '../../components/ListPagination';
import {
  SyncOutlined,
  SearchOutlined,
  BarChartOutlined,
  CheckCircleOutlined,
  ExclamationCircleOutlined,
  FileTextOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { adminRequest as request } from '../../utils/request';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { canEditAdminMenu } from '../../constants/adminMenuPermissions';
import { formatApiDateTime } from '../../utils/timedisplay';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { defaultMonthRange, toTimeRangeParams } from '../../utils/dateRangeParams';
import LogDateTimeRangePicker from '../../components/LogDateTimeRangePicker';
import {
  isChannelDetailSupported,
  parseOrderChannelDetail,
} from './utils/orderChannelDetailMapper';
import type { Dayjs } from 'dayjs';

const { Title, Text } = Typography;

interface OrderRecord {
  id: number;
  out_trade_no: string;
  user_id: string;
  username: string;
  uid: string;
  payment_method: string;
  arts_channel?: string | null;
  amount: number;
  /** 支付手续费（默认货币），已含在实付里，不入余额 */
  fee_amount: number;
  /** 渠道实付金额（收款币种）；旧订单为空时等于 amount */
  pay_amount?: number | null;
  pay_currency?: string | null;
  status: string;
  trade_no: string | null;
  created_at: string;
  paid_at: string | null;
  audit_remark?: string | null;
  audited_by?: string | null;
  last_polled_at?: string | null;
  channel_detail_json?: string | null;
}

const methodOrder = [
  'wechat',
  'alipay',
  'lakala',
  'lakala_wechat',
  'lakala_alipay',
  'lakala_unionpay',
  'lakala_dcpay',
  'lakala_bestpay',
  'lakala_unioncard',
  'allinpay_wechat',
  'allinpay_alipay',
  'antom',
  'stripe',
  'anyway',
  'infini',
  'hyperbc',
  'bonuspay',
];

const formatOrderTime = (
  timeStr: string | null,
  _refTimeStr: string | null,
  _outTradeNo: string,
  _isCreatedAt: boolean
): string => {
  if (!timeStr) return '';
  return formatApiDateTime(timeStr);
};

const formatPaidAmount = (record: OrderRecord, currencySymbol: string): string => {
  const paid = (record.pay_amount ?? record.amount).toFixed(2);
  return `${currencySymbol}${paid}`;
};

const OrderDetails: React.FC = () => {
  const { token } = theme.useToken();
  const { t } = useTranslation();
  const [artsLedger, setArtsLedger] = useState(false);

  const statusMap: Record<string, { color: string; label: string }> = {
    pending: { color: 'processing', label: t('orders.status_unpaid', '待支付') },
    third_party_paid: { color: 'warning', label: t('finance.order_status_third_party_paid', '机构已支付(未入账)') },
    paid: { color: 'success', label: t('invoices_page.paid_badge', '已支付') },
    expired: { color: 'default', label: t('redemptions.ucp_status_expired', '已过期') },
    closed: { color: 'default', label: t('orders.status_closed', '已关闭') },
    cancelled: { color: 'default', label: t('invoices_page.status_cancelled', '已取消') },
  };

  const methodMap: Record<string, { color: string; label: string }> = {
    artsapi_pay: { color: '#154f86', label: 'ArtsAPI' },
    wechat: { color: '#07c160', label: t('recharge.wechat_pay', '微信支付') },
    alipay: { color: '#1677ff', label: t('recharge.alipay', '支付宝') },
    stripe: { color: '#635bff', label: 'Stripe' },
    infini: { color: '#0f766e', label: 'Infini' },
    anyway: { color: '#0f766e', label: 'Anyway' },
    antom: { color: '#0284c7', label: 'Antom' },
    bonuspay: { color: '#ff6a00', label: 'BonusPay' },
    hyperbc: { color: '#8b5cf6', label: 'HyperBC' },
    allinpay: { color: '#1677ff', label: t('recharge.channel_allinpay_name', '通联支付') },
    allinpay_wechat: { color: '#07c160', label: t('orders.pay_method_allinpay_wechat', '通联微信') },
    'allinpay wechat': { color: '#07c160', label: t('orders.pay_method_allinpay_wechat', '通联微信') },
    allinpay_alipay: { color: '#1677ff', label: t('orders.pay_method_allinpay_alipay', '通联支付宝') },
    'allinpay alipay': { color: '#1677ff', label: t('orders.pay_method_allinpay_alipay', '通联支付宝') },
    lakala: { color: '#3b82f6', label: t('orders.pay_method_lakala', '拉卡拉支付') },
    lakala_wechat: { color: '#07c160', label: t('orders.pay_method_lakala_wechat', '拉卡拉微信') },
    'lakala wechat': { color: '#07c160', label: t('orders.pay_method_lakala_wechat', '拉卡拉微信') },
    lakala_alipay: { color: '#1677ff', label: t('orders.pay_method_lakala_alipay', '拉卡拉支付宝') },
    'lakala alipay': { color: '#1677ff', label: t('orders.pay_method_lakala_alipay', '拉卡拉支付宝') },
    lakala_unionpay: { color: '#e11d48', label: t('orders.pay_method_lakala_unionpay', '拉卡拉云闪付') },
    lakala_dcpay: { color: '#dc2626', label: t('finance.pay_lakala_dcpay', '拉卡拉数币') },
    lakala_bestpay: { color: '#ea580c', label: t('orders.pay_method_lakala_bestpay', '拉卡拉翼支付') },
    lakala_unioncard: { color: '#2563eb', label: t('finance.pay_lakala_unioncard', '拉卡拉刷卡') },
  };

  const resolveOrderMethodMeta = (method: string, record?: OrderRecord): { color: string; label: string } => {
    if (method === 'artsapi_pay' && record) return { ...methodMap[method], label: artsPaymentLabel(record.arts_channel) };
    if (methodMap[method]) return methodMap[method];
    if (method?.startsWith('lakala_')) return { color: '#3b82f6', label: t('orders.pay_method_lakala', '拉卡拉支付') };
    if (method?.startsWith('allinpay_')) return { color: '#1677ff', label: t('recharge.channel_allinpay_name', '通联支付') };
    return { color: 'default', label: method || '-' };
  };
  const screens = Grid.useBreakpoint();
  const currentUser = useAuthStore((s) => s.user);
  const canEdit = canEditAdminMenu(currentUser, 'finance', 'finance.orders');
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '¥';
  const [data, setData] = useState<OrderRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [total, setTotal] = useState(0);
  const [totalAmount, setTotalAmount] = useState<number>(0);
  const [totalFee, setTotalFee] = useState<number>(0);
  const [paymentMethods, setPaymentMethods] = useState<string[]>([]);
  const { page, pageSize, setPage, onChange } = useListPager();
  const [search, setSearch] = useState('');
  const debouncedSearch = useDebouncedValue(search, 300);
  const [statusFilter, setStatusFilter] = useState<string | undefined>();
  const [methodFilter, setMethodFilter] = useState<string | undefined>();
  const [dateRange, setDateRange] = useState<[Dayjs, Dayjs] | null>(() => defaultMonthRange());

  // 操作状态
  const [actionLoadingId, setActionLoadingId] = useState<string | null>(null);
  const [settledModalOpen, setSettledModalOpen] = useState(false);
  const [settlingRecord, setSettlingRecord] = useState<OrderRecord | null>(null);
  const [settledRemark, setSettledRemark] = useState('');
  const [submittingSettled, setSubmittingSettled] = useState(false);

  // 渠道详情状态
  const [detailRecord, setDetailRecord] = useState<OrderRecord | null>(null);
  const [batchSyncingNos, setBatchSyncingNos] = useState<Set<string>>(() => new Set());
  const [refreshingDetail, setRefreshingDetail] = useState(false);

  const syncMissingChannelDetails = useCallback(
    async (records: OrderRecord[], forceRefresh = false) => {
      const targetNos = records
        .filter(
          (r) =>
            isChannelDetailSupported(r.payment_method) &&
            (forceRefresh || !r.channel_detail_json || !r.channel_detail_json.trim())
        )
        .map((r) => r.out_trade_no);

      if (targetNos.length === 0) return;

      setBatchSyncingNos((prev) => {
        const next = new Set(prev);
        targetNos.forEach((no) => next.add(no));
        return next;
      });

      try {
        const resp = await (request.post('/finance/orders/batch-details', {
          out_trade_nos: targetNos,
          force_refresh: forceRefresh,
        }) as unknown as Promise<{ details?: Record<string, string> }>);
        const detailsMap = resp?.details || {};
        if (Object.keys(detailsMap).length > 0) {
          setData((prev) =>
            prev.map((item) =>
              detailsMap[item.out_trade_no]
                ? { ...item, channel_detail_json: detailsMap[item.out_trade_no] }
                : item
            )
          );
          setDetailRecord((prev) =>
            prev && detailsMap[prev.out_trade_no]
              ? { ...prev, channel_detail_json: detailsMap[prev.out_trade_no] }
              : prev
          );
        }
      } catch (err) {
        console.error('批量补拉支付渠道详情失败:', err);
      } finally {
        setBatchSyncingNos((prev) => {
          const next = new Set(prev);
          targetNos.forEach((no) => next.delete(no));
          return next;
        });
      }
    },
    []
  );

  const handleRefreshSingleDetail = async (record: OrderRecord) => {
    setRefreshingDetail(true);
    try {
      await syncMissingChannelDetails([record], true);
      message.success(t('finance.order_detail_refreshed', '已从支付渠道更新最新详情'));
    } finally {
      setRefreshingDetail(false);
    }
  };

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const resp = await (request.get('/finance/orders', {
        params: {
          page,
          per_page: pageSize,
          user_id: debouncedSearch || undefined,
          status: statusFilter,
          payment_method: methodFilter,
          ...toTimeRangeParams(dateRange),
        },
      }) as unknown as Promise<{
        data: OrderRecord[];
        total: number;
        total_amount: number;
        total_fee_amount?: number;
        payment_methods?: string[];
      }>);
      const list = resp.data || [];
      setData(list);
      setTotal(resp.total);
      setTotalAmount(resp.total_amount || 0);
      setTotalFee(resp.total_fee_amount || 0);
      if (Array.isArray(resp.payment_methods)) {
        setPaymentMethods(resp.payment_methods);
      } else if (!methodFilter) {
        setPaymentMethods(
          Array.from(new Set(list.map((r) => r.payment_method).filter(Boolean)))
        );
      }
      void syncMissingChannelDetails(list, false);
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  }, [page, pageSize, debouncedSearch, statusFilter, methodFilter, dateRange, syncMissingChannelDetails]);

  const handleQueryRemote = async (record: OrderRecord) => {
    setActionLoadingId(record.out_trade_no);
    try {
      const resp: any = await request.post(`/finance/orders/${record.out_trade_no}/query-remote`);
      const status = resp?.data?.status;
      const msg = resp?.data?.message || t('finance.order_query_done', '查单完成');
      if (status === 'third_party_paid') {
        message.warning(msg);
      } else if (status === 'paid') {
        message.success(msg);
      } else {
        message.info(msg);
      }
      fetchData();
    } catch (err: any) {
      message.error(err?.response?.data?.message || err?.message || t('finance.order_query_failed', '向支付机构查单失败'));
    } finally {
      setActionLoadingId(null);
    }
  };

  const handleConfirmCredit = async (record: OrderRecord) => {
    setActionLoadingId(record.out_trade_no);
    try {
      await request.post(`/finance/orders/${record.out_trade_no}/confirm-credit`, {});
      message.success(t('finance.order_confirm_credit_success', '已成功确认入账并充值至用户钱包'));
      fetchData();
    } catch (err: any) {
      message.error(err?.response?.data?.message || err?.message || t('finance.order_confirm_credit_failed', '确认入账失败'));
    } finally {
      setActionLoadingId(null);
    }
  };

  const openMarkSettledModal = (record: OrderRecord) => {
    setSettlingRecord(record);
    setSettledRemark('');
    setSettledModalOpen(true);
  };

  const handleConfirmMarkSettled = async () => {
    if (!settlingRecord) return;
    setSubmittingSettled(true);
    try {
      await request.post(`/finance/orders/${settlingRecord.out_trade_no}/mark-settled`, {
        remark: settledRemark.trim() || undefined,
      });
      message.success(t('finance.order_mark_settled_success', '已标记平账（未向用户钱包增加余额，已防重复到账）'));
      setSettledModalOpen(false);
      setSettlingRecord(null);
      fetchData();
    } catch (err: any) {
      message.error(err?.response?.data?.message || err?.message || t('finance.order_mark_settled_failed', '标记平账失败'));
    } finally {
      setSubmittingSettled(false);
    }
  };

  const methodOptions = React.useMemo(() => {
    const normalizeMethod = (m: string) => {
      if (m === 'allinpay wechat') return 'allinpay_wechat';
      if (m === 'allinpay alipay') return 'allinpay_alipay';
      return m;
    };
    const seen = new Set<string>();
    const list: string[] = [];
    for (const raw of paymentMethods) {
      const m = normalizeMethod(raw);
      if (m && !seen.has(m)) {
        seen.add(m);
        list.push(m);
      }
    }
    list.sort((a, b) => {
      const idxA = methodOrder.indexOf(a);
      const idxB = methodOrder.indexOf(b);
      if (idxA !== -1 && idxB !== -1) return idxA - idxB;
      if (idxA !== -1) return -1;
      if (idxB !== -1) return 1;
      return a.localeCompare(b);
    });
    return list.map((m) => ({
      label: resolveOrderMethodMeta(m).label,
      value: m,
    }));
  }, [paymentMethods]);

  useEffect(() => {
    fetchData();
  }, [fetchData]);

  const renderActionButtons = (record: OrderRecord) => {
    const isBusy = actionLoadingId === record.out_trade_no;
    const canQueryRemote = record.status === 'pending';
    const canAuditThirdPartyPaid = record.status === 'third_party_paid';
    const canViewDetail = isChannelDetailSupported(record.payment_method);

    return (
      <Space size={4} style={{ whiteSpace: 'nowrap' }}>
        {record.audited_by && (
          <Tooltip title={t('finance.order_audit_tooltip', '处理人: {{by}} | 说明: {{remark}}', { by: record.audited_by || '-', remark: record.audit_remark || '-' })}>
            <Tag color="cyan" style={{ cursor: 'pointer', margin: 0 }}>
              {t('finance.order_audit_settled_tag', '已审计平账')}
            </Tag>
          </Tooltip>
        )}
        {canEdit && (
          <>
            <Button
              size="small"
              type="link"
              style={{ padding: '0 4px', fontSize: 12 }}
              icon={<SyncOutlined spin={canQueryRemote && isBusy} />}
              disabled={!canQueryRemote || isBusy}
              onClick={() => handleQueryRemote(record)}
            >
              {t('finance.order_btn_query_remote', '核单')}
            </Button>
            <Popconfirm
              title={t('finance.order_confirm_credit_title', '确认入账充值到用户钱包？')}
              description={t('finance.order_confirm_credit_desc', '确认将 {{amount}} 充值到用户 [{{user}}] 的钱包余额吗？', { amount: `${currencySymbol}${record.amount.toFixed(2)}`, user: record.username || record.user_id })}
              okText={t('finance.order_confirm_credit_ok', '确认充值入账')}
              cancelText={t('common.cancel', '取消')}
              disabled={!canAuditThirdPartyPaid || isBusy}
              onConfirm={() => handleConfirmCredit(record)}
            >
              <Button
                size="small"
                type="link"
                style={{
                  padding: '0 4px',
                  fontSize: 12,
                  color: canAuditThirdPartyPaid && !isBusy ? '#52c41a' : undefined,
                }}
                loading={canAuditThirdPartyPaid && isBusy}
                disabled={!canAuditThirdPartyPaid || isBusy}
              >
                {t('finance.order_btn_confirm_credit', '确认入账')}
              </Button>
            </Popconfirm>
            <Button
              size="small"
              type="link"
              style={{ padding: '0 4px', fontSize: 12 }}
              loading={canAuditThirdPartyPaid && isBusy}
              disabled={!canAuditThirdPartyPaid || isBusy}
              onClick={() => openMarkSettledModal(record)}
            >
              {t('finance.order_btn_mark_settled', '仅平账')}
            </Button>
          </>
        )}
        <Button
          size="small"
          type="link"
          style={{ padding: '0 4px', fontSize: 12 }}
          icon={<FileTextOutlined />}
          disabled={!canViewDetail}
          onClick={() => setDetailRecord(record)}
        >
          {t('logs.detail', '详情')}
        </Button>
      </Space>
    );
  };

  const columns = [
    {
      title: t('finance.order_no', { defaultValue: '订单号' }),
      dataIndex: 'out_trade_no',
      key: 'out_trade_no',
      width: 220,
      render: (text: string) => (
        <Text
          copyable
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            whiteSpace: 'nowrap',
            fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
            fontSize: 11,
            letterSpacing: '-0.2px',
          }}
        >
          {text}
        </Text>
      ),
    },
    {
      title: t('finance.user_info'),
      key: 'user',
      width: 150,
      render: (_: unknown, record: OrderRecord) => (
        <Space vertical size={0}>
          <Text strong>{record.username || '-'}</Text>
          <Text type="secondary" style={{ fontSize: 12 }}>
            {record.uid ? `UID: ${record.uid}` : '-'}
          </Text>
        </Space>
      ),
    },
    {
      title: t('recharge.payment_method', '支付方式'),
      dataIndex: 'payment_method',
      key: 'payment_method',
      width: 100,
      render: (method: string, record: OrderRecord) => {
        const m = resolveOrderMethodMeta(method, record);
        return <Tag color={m.color}>{m.label}</Tag>;
      },
    },
    {
      title: t('finance.col_actual_paid', '实付'),
      key: 'pay_amount',
      width: 130,
      render: (_: unknown, record: OrderRecord) => (
        <Text style={{ color: '#ff4d4f', whiteSpace: 'nowrap' }}>
          {formatPaidAmount(record, currencySymbol)}
        </Text>
      ),
    },
    {
      title: t('finance.col_credited_amount', '到账金额'),
      dataIndex: 'amount',
      key: 'amount',
      width: 140,
      render: (val: number) => (
        <Text strong style={{ color: '#ff4d4f', whiteSpace: 'nowrap' }}>
          {currencySymbol}
          {val.toFixed(6)}
        </Text>
      ),
    },
    {
      title: t('finance.fee_amount', '手续费'),
      dataIndex: 'fee_amount',
      key: 'fee_amount',
      width: 100,
      render: (val: number) =>
        val > 0 ? (
          <Text style={{ color: '#ff4d4f', whiteSpace: 'nowrap' }}>
            {currencySymbol}
            {val.toFixed(2)}
          </Text>
        ) : (
          <Text type="secondary">-</Text>
        ),
    },
    {
      title: t('finance.status'),
      dataIndex: 'status',
      key: 'status',
      width: 150,
      render: (status: string) => {
        const s = statusMap[status] || { color: 'default', label: status };
        if (status === 'third_party_paid') {
          return (
            <Tooltip title={t('finance.order_third_party_paid_tip', '第三方支付机构已扣款成功，但系统未收到回调通知。请核实是否已手动给用户加款后再行处理。')}>
              <Tag color={s.color} style={{ cursor: 'help' }}>
                <ExclamationCircleOutlined style={{ marginRight: 4 }} />
                {s.label}
              </Tag>
            </Tooltip>
          );
        }
        return <Tag color={s.color}>{s.label}</Tag>;
      },
    },
    {
      title: t('finance.col_third_party_trade_no', '第三方交易号'),
      dataIndex: 'trade_no',
      key: 'trade_no',
      render: (text: string | null) =>
        text ? (
          <Text
            copyable
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              whiteSpace: 'nowrap',
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
              fontSize: 11,
              letterSpacing: '-0.2px',
            }}
          >
            {text}
          </Text>
        ) : (
          <Text type="secondary" style={{ fontSize: 11 }}>
            -
          </Text>
        ),
    },
    {
      title: t('orders.col_created_at', '创建时间'),
      dataIndex: 'created_at',
      key: 'created_at',
      width: 170,
      render: (text: string, record: OrderRecord) =>
        formatOrderTime(text, record.paid_at, record.out_trade_no, true),
    },
    {
      title: t('orders.paid_time_label', '支付时间'),
      dataIndex: 'paid_at',
      key: 'paid_at',
      width: 170,
      render: (text: string | null, record: OrderRecord) =>
        text ? (
          formatOrderTime(text, record.created_at, record.out_trade_no, false)
        ) : (
          <Text type="secondary">-</Text>
        ),
    },
    {
      title: t('finance.col_actions_audit', '操作 / 审计'),
      key: 'action',
      width: 280,
      fixed: 'right' as const,
      render: (_: unknown, record: OrderRecord) => renderActionButtons(record),
    },
  ];

  return (
    <Card bordered={false}>
      {hasMerchantPayPlugin && (
        <Modal title="ArtsAPI 收款与退款台账" open={artsLedger} footer={null} onCancel={() => setArtsLedger(false)} width="92vw" destroyOnHidden>
          <React.Suspense fallback={null}>
            <MerchantPayLedger local canRefund={canEdit} />
          </React.Suspense>
        </Modal>
      )}
      <div
        style={{
          display: 'flex',
          flexDirection: screens.xs ? 'column' : 'row',
          flexWrap: 'wrap',
          justifyContent: 'space-between',
          marginBottom: 12,
          alignItems: screens.xs ? 'flex-start' : 'center',
          gap: 16,
        }}
      >
        <Space size="small" align="center" wrap>
          {hasMerchantPayPlugin && <Button onClick={() => setArtsLedger(true)}>ArtsAPI 收款与退款</Button>}
          <BarChartOutlined style={{ fontSize: 24, color: '#52c41a' }} />
          <Title level={2} style={{ margin: 0, fontSize: screens.xs ? 20 : 24 }}>
            {t('finance.order_title')}
          </Title>
          <Text type="secondary" style={{ marginLeft: screens.xs ? 0 : 8 }}>
            {t('finance.paid_total_label', '(已支付) 合计:')}{' '}
            <Text strong style={{ color: '#52c41a', fontSize: 16 }}>
              {currencySymbol}
              {totalAmount.toFixed(6)}
            </Text>
            <span style={{ marginLeft: 12 }}>
              {t('finance.total_fee_label', '手续费合计:')}{' '}
              <Text strong style={{ color: '#52c41a', fontSize: 16 }}>
                {currencySymbol}
                {totalFee.toFixed(2)}
              </Text>
            </span>
          </Text>
        </Space>
        <Space wrap style={{ width: screens.xs ? '100%' : 'auto' }}>
          <LogDateTimeRangePicker
            value={dateRange}
            onChange={setDateRange}
            isAdmin
            className="font-size-12"
          />
          <Select
            placeholder={t('invoices_page.col_payment', '支付状态')}
            allowClear
            value={statusFilter}
            onChange={setStatusFilter}
            style={{ width: 145 }}
            options={[
              { label: t('orders.status_unpaid', '待支付'), value: 'pending' },
              { label: t('finance.order_status_third_party_paid', '机构已支付(未入账)'), value: 'third_party_paid' },
              { label: t('invoices_page.paid_badge', '已支付'), value: 'paid' },
              { label: t('redemptions.ucp_status_expired', '已过期'), value: 'expired' },
              { label: t('orders.status_closed', '已关闭'), value: 'closed' },
            ]}
          />
          <Select
            placeholder={t('recharge.payment_method', '支付方式')}
            allowClear
            value={methodFilter}
            onChange={setMethodFilter}
            style={{ width: 120 }}
            options={methodOptions}
          />
          <Input
            placeholder={t('finance.search_order_trade_placeholder', '搜索 用户名 / UID / 订单号 / 第三方交易号')}
            prefix={<SearchOutlined />}
            value={search}
            onChange={(e) => { setSearch(e.target.value); setPage(1); }}
            onPressEnter={fetchData}
            style={{ width: 260 }}
          />
          <Button icon={<SyncOutlined />} onClick={fetchData}>
            {t('common.refresh')}
          </Button>
        </Space>
      </div>

      {screens.xs ? (
        <List
          dataSource={data}
          loading={loading}
          pagination={listPagination({
            total,
            current: page,
            pageSize,
            onChange,
            size: 'small',
          })}
          renderItem={(record) => {
            const statusInfo = statusMap[record.status] || {
              color: 'default',
              label: record.status,
            };
            const methodInfo = resolveOrderMethodMeta(record.payment_method, record);
            return (
              <List.Item style={{ padding: '0 0 8px 0', border: 'none' }}>
                <Card
                  size="small"
                  style={{
                    width: '100%',
                    borderRadius: 8,
                    boxShadow: '0 1px 2px rgba(0,0,0,0.05)',
                  }}
                  title={<Text strong>{record.username || '-'}</Text>}
                  extra={<Tag color={statusInfo.color}>{statusInfo.label}</Tag>}
                >
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      marginBottom: 4,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('finance.order_no', '订单号')}
                    </Text>
                    <Text
                      copyable
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        whiteSpace: 'nowrap',
                        fontFamily:
                          'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                        fontSize: 11,
                        letterSpacing: '-0.2px',
                      }}
                    >
                      {record.out_trade_no}
                    </Text>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      marginBottom: 4,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      UID
                    </Text>
                    <Text style={{ fontSize: 12 }}>{record.uid || '-'}</Text>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      marginBottom: 4,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('recharge.payment_method', '支付方式')}
                    </Text>
                    <Tag color={methodInfo.color} style={{ margin: 0 }}>
                      {methodInfo.label}
                    </Tag>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      marginBottom: 4,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('finance.col_actual_paid', '实付')}
                    </Text>
                    <Text style={{ fontSize: 12, color: '#ff4d4f' }}>
                      {formatPaidAmount(record, currencySymbol)}
                    </Text>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      marginBottom: 4,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('finance.col_credited_amount', '到账金额')}
                    </Text>
                    <Text strong style={{ color: '#ff4d4f' }}>
                      {currencySymbol}
                      {record.amount.toFixed(6)}
                    </Text>
                  </div>
                  {record.fee_amount > 0 && (
                    <div
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        marginBottom: 4,
                      }}
                    >
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        {t('finance.fee_amount', '手续费')}
                      </Text>
                      <Text style={{ fontSize: 12, color: '#ff4d4f' }}>
                        {currencySymbol}
                        {record.fee_amount.toFixed(2)}
                      </Text>
                    </div>
                  )}
                  {record.trade_no && (
                    <div
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'center',
                        marginBottom: 4,
                      }}
                    >
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        {t('finance.col_third_party_trade_no', '第三方交易号')}
                      </Text>
                      <Text
                        copyable
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          whiteSpace: 'nowrap',
                          fontFamily:
                            'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                          fontSize: 11,
                          letterSpacing: '-0.2px',
                        }}
                      >
                        {record.trade_no}
                      </Text>
                    </div>
                  )}
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      marginBottom: 4,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('orders.col_created_at', '创建时间')}
                    </Text>
                    <Text style={{ fontSize: 12 }}>
                      {formatOrderTime(
                        record.created_at,
                        record.paid_at,
                        record.out_trade_no,
                        true
                      )}
                    </Text>
                  </div>
                  {record.paid_at && (
                    <div
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        marginBottom: 4,
                      }}
                    >
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        {t('orders.paid_time_label', '支付时间')}
                      </Text>
                      <Text style={{ fontSize: 12 }}>
                        {formatOrderTime(
                          record.paid_at,
                          record.created_at,
                          record.out_trade_no,
                          false
                        )}
                      </Text>
                    </div>
                  )}
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      marginTop: 8,
                      paddingTop: 8,
                      borderTop: `1px dashed ${token.colorBorderSecondary}`,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('common.actions', '操作')}
                    </Text>
                    <div>{renderActionButtons(record)}</div>
                  </div>
                </Card>
              </List.Item>
            );
          }}
        />
      ) : (
        <Table
          dataSource={data}
          columns={columns}
          rowKey="id"
          className="compact-table"
          loading={loading}
          pagination={listPagination({
            total,
            current: page,
            pageSize,
            onChange,
          })}
          size="small"
          scroll={{ x: 'max-content' }}
        />
      )}

      {/* 仅平账确认弹窗（防重复充值） */}
      <Modal
        title={
          <Space size={6}>
            <CheckCircleOutlined style={{ color: token.colorPrimary }} />
            <span>{t('finance.order_mark_settled_modal_title', '确认仅平账（不加用户钱包余额）')}</span>
          </Space>
        }
        open={settledModalOpen}
        onCancel={() => {
          if (!submittingSettled) {
            setSettledModalOpen(false);
            setSettlingRecord(null);
          }
        }}
        onOk={handleConfirmMarkSettled}
        confirmLoading={submittingSettled}
        okText={t('finance.order_mark_settled_ok', '确认平账并置为已支付')}
        cancelText={t('common.cancel', '取消')}
        destroyOnClose
      >
        <Space vertical size={12} style={{ width: '100%', marginTop: 8 }}>
          <Alert
            type="warning"
            showIcon
            message={t('finance.order_mark_settled_alert_title', '财务平账说明')}
            description={t('finance.order_mark_settled_alert_desc', '仅将订单状态变更为【已支付】完成对账，不会向用户钱包增加余额，避免重复入账。')}
          />
          {settlingRecord && (
            <div
              style={{
                background: token.colorFillAlter,
                border: `1px solid ${token.colorBorderSecondary}`,
                borderRadius: token.borderRadiusSM,
                padding: '8px 12px',
                fontSize: 12,
                display: 'flex',
                flexDirection: 'column',
                gap: 4,
              }}
            >
              <div>
                <Text type="secondary">{t('orders.order_no_colon', '订单号：')}</Text>
                <Text strong>{settlingRecord.out_trade_no}</Text>
              </div>
              <div>
                <Text type="secondary">{t('finance.order_recharge_user_colon', '充值用户：')}</Text>
                <Text strong>{settlingRecord.username || settlingRecord.user_id}</Text>
              </div>
              <div>
                <Text type="secondary">{t('finance.order_amount_colon', '订单金额：')}</Text>
                <Text strong style={{ color: token.colorError }}>
                  {currencySymbol}{settlingRecord.amount.toFixed(2)}
                </Text>
              </div>
            </div>
          )}
          <div>
            <Text type="secondary" style={{ fontSize: 12 }}>
              {t('finance.order_mark_settled_remark_label', '平账备注（可选）：')}
            </Text>
            <Input.TextArea
              rows={3}
              placeholder={t('finance.order_mark_settled_remark_placeholder', '选填，例如：线下已收款或已补款，仅做平账对齐')}
              value={settledRemark}
              onChange={(e) => setSettledRemark(e.target.value)}
              maxLength={200}
              showCount
              style={{ marginTop: 4 }}
            />
          </div>
        </Space>
      </Modal>

      {/* 支付渠道扩展详情抽屉 */}
      <Drawer
        title={
          <Space size={8}>
            <FileTextOutlined style={{ color: token.colorPrimary }} />
            <span>{t('finance.order_channel_drawer_title', '支付订单渠道详情')}</span>
            {detailRecord && (
              <Tag color={(methodMap[detailRecord.payment_method] || {}).color || 'default'}>
                {resolveOrderMethodMeta(detailRecord.payment_method, detailRecord).label}
              </Tag>
            )}
          </Space>
        }
        open={Boolean(detailRecord)}
        onClose={() => setDetailRecord(null)}
        width={screens.xs ? '100%' : 520}
        extra={
          detailRecord && isChannelDetailSupported(detailRecord.payment_method) ? (
            <Button
              size="small"
              icon={
                <SyncOutlined
                  spin={
                    refreshingDetail || batchSyncingNos.has(detailRecord.out_trade_no)
                  }
                />
              }
              disabled={refreshingDetail || batchSyncingNos.has(detailRecord.out_trade_no)}
              onClick={() => handleRefreshSingleDetail(detailRecord)}
            >
              {t('finance.order_refetch_channel', '重新从渠道拉取')}
            </Button>
          ) : null
        }
      >
        {detailRecord && (() => {
          const isSyncing =
            refreshingDetail || batchSyncingNos.has(detailRecord.out_trade_no);
          const parsed = parseOrderChannelDetail(
            detailRecord.payment_method,
            detailRecord.channel_detail_json,
            currencySymbol
          );
          const stInfo = statusMap[detailRecord.status] || {
            color: 'default',
            label: detailRecord.status,
          };

          return (
            <Space vertical size={16} style={{ width: '100%' }}>
              {/* 系统订单基础信息 */}
              <div
                style={{
                  background: token.colorFillAlter,
                  border: `1px solid ${token.colorBorderSecondary}`,
                  borderRadius: token.borderRadiusLG,
                  padding: '12px 14px',
                }}
              >
                <div
                  style={{
                    fontSize: 13,
                    fontWeight: 600,
                    marginBottom: 10,
                    color: token.colorText,
                  }}
                >
                  {t('finance.order_system_summary', '系统订单摘要')}
                </div>
                <div
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 8,
                    fontSize: 13,
                  }}
                >
                  <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                    <Text type="secondary">{t('finance.order_system_no', '系统订单号')}</Text>
                    <Text
                      copyable
                      style={{
                        fontFamily:
                          'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                        fontSize: 12,
                      }}
                    >
                      {detailRecord.out_trade_no}
                    </Text>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                    <Text type="secondary">{t('finance.order_recharge_user', '充值用户')}</Text>
                    <Text strong>
                      {detailRecord.username || '-'}
                      {detailRecord.uid ? ` (UID: ${detailRecord.uid})` : ''}
                    </Text>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                    <Text type="secondary">{t('finance.order_system_status', '系统订单状态')}</Text>
                    <Tag color={stInfo.color} style={{ margin: 0 }}>
                      {stInfo.label}
                    </Tag>
                  </div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                    <Text type="secondary">{t('finance.order_paid_credited_label', '实付 / 到账金额')}</Text>
                    <Text strong style={{ color: '#ff4d4f' }}>
                      {formatPaidAmount(detailRecord, currencySymbol)} / {currencySymbol}
                      {detailRecord.amount.toFixed(6)}
                    </Text>
                  </div>
                  {(detailRecord.audit_remark || detailRecord.audited_by) && (
                    <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                      <Text type="secondary">{t('finance.order_audit_remark', '审计备注')}</Text>
                      <Text>
                        {detailRecord.audited_by ? `[${detailRecord.audited_by}] ` : ''}
                        {detailRecord.audit_remark || '-'}
                      </Text>
                    </div>
                  )}
                </div>
              </div>

              {/* 第三方支付渠道返回的详细信息（中文映射） */}
              {isSyncing && !detailRecord.channel_detail_json ? (
                <div style={{ padding: '40px 0', textAlign: 'center' }}>
                  <Spin tip={t('finance.order_fetching_channel_detail', '正在从支付渠道拉取订单详情...')} />
                </div>
              ) : parsed.isEmptyRecord ? (
                <div
                  style={{
                    border: `1px dashed ${token.colorBorderSecondary}`,
                    borderRadius: token.borderRadiusLG,
                    padding: '28px 16px',
                  }}
                >
                  <Empty
                    image={Empty.PRESENTED_IMAGE_SIMPLE}
                    description={parsed.emptyMessage || t('finance.order_no_channel_extra', '暂无渠道扩展详情')}
                  />
                </div>
              ) : (
                parsed.groups.map((group) => (
                  <div
                    key={group.title}
                    style={{
                      background: token.colorBgContainer,
                      border: `1px solid ${token.colorBorderSecondary}`,
                      borderRadius: token.borderRadiusLG,
                      padding: '12px 14px',
                    }}
                  >
                    <div
                      style={{
                        fontSize: 13,
                        fontWeight: 600,
                        marginBottom: 10,
                        paddingBottom: 8,
                        borderBottom: `1px solid ${token.colorSplit}`,
                        color: token.colorText,
                      }}
                    >
                      {group.title}
                    </div>
                    <div
                      style={{
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 8,
                        fontSize: 13,
                      }}
                    >
                      {group.items.map((item) => (
                        <div
                          key={`${group.title}-${item.label}`}
                          style={{
                            display: 'flex',
                            justifyContent: 'space-between',
                            alignItems: 'flex-start',
                            gap: 12,
                          }}
                        >
                          <Text type="secondary" style={{ flexShrink: 0 }}>
                            {item.label}
                          </Text>
                          {item.tagColor ? (
                            <Tag color={item.tagColor} style={{ margin: 0 }}>
                              {item.value}
                            </Tag>
                          ) : (
                            <Text
                              copyable={item.copyable}
                              strong={item.highlight}
                              style={{
                                textAlign: 'right',
                                wordBreak: 'break-all',
                                color: item.highlight ? '#ff4d4f' : undefined,
                                fontFamily: item.copyable
                                  ? 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace'
                                  : undefined,
                                fontSize: item.copyable ? 12 : 13,
                              }}
                            >
                              {item.value}
                            </Text>
                          )}
                        </div>
                      ))}
                    </div>
                  </div>
                ))
              )}
            </Space>
          );
        })()}
      </Drawer>
    </Card>
  );
};

export default OrderDetails;
