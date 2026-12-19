/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { artsPaymentLabel } from '../../constants/paymentChannels';
import React, { useCallback, useEffect, useState } from 'react';
import { Table, Card, Typography, Space, Input, Button, Tag, Grid, List, Select } from 'antd';
import { ShoppingOutlined, SyncOutlined, SearchOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import type { Dayjs } from 'dayjs';
import { adminRequest as request } from '../../utils/request';
import useSettingsStore from '../../store/settings';
import { formatApiDateTime } from '../../utils/timedisplay';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { toTimeRangeParams } from '../../utils/dateRangeParams';
import LogDateTimeRangePicker from '../../components/LogDateTimeRangePicker';
import { listPagination, useListPager } from '../../components/ListPagination';

const { Title, Text } = Typography;

interface PurchaseOrder {
  id: number;
  order_no: string;
  kind: string;
  username: string;
  uid: string;
  plan_name: string;
  price_paid: number;
  pay_method: string;
  arts_channel?: string | null;
  payment_no?: string;
  status: string;
  tier_applied: number;
  tier_reverted: number;
  tier_note: string;
  tier_expires_at: string | null;
  face_value: number | null;
  credit_remaining: number | null;
  credit_status: string | null;
  created_at: string;
}

const mono: React.CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  whiteSpace: 'nowrap',
  fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
  fontSize: 11,
  letterSpacing: '-0.2px',
};

const PurchaseOrders: React.FC = () => {
  const { t } = useTranslation();

  const kindMap: Record<string, { color?: string; label: string }> = {
    coupon_pack: { color: 'purple', label: t('finance.recharge_type_coupon_pack', '卡券加油包') },
    coupon_subscription: { color: 'blue', label: t('finance.recharge_type_coupon_subscription', '卡券会员订阅') },
    game_ticket: { color: 'gold', label: t('plugin_titles.marketing_games', '营销小游戏') },
    membership: { label: t('finance.kind_membership', '会员卡券') },
  };

  const payMap: Record<string, string> = {
    balance: t('finance.pay_cash_balance', '现金余额'),
    wechat: t('recharge.wechat_short', '微信'),
    alipay: t('recharge.alipay_short', '支付宝'),
    stripe: 'Stripe',
    anyway: 'Anyway',
    infini: 'Infini',
    antom: 'Antom',
    hyperbc: 'HyperBC',
    bonuspay: 'BonusPay',
    allinpay: t('recharge.channel_allinpay_name', '通联支付'),
    allinpay_wechat: t('orders.pay_method_allinpay_wechat', '通联微信'),
    allinpay_alipay: t('orders.pay_method_allinpay_alipay', '通联支付宝'),
    lakala: t('orders.pay_method_lakala', '拉卡拉支付'),
    lakala_wechat: t('orders.pay_method_lakala_wechat', '拉卡拉微信'),
    lakala_alipay: t('orders.pay_method_lakala_alipay', '拉卡拉支付宝'),
    lakala_unionpay: t('orders.pay_method_lakala_unionpay', '拉卡拉云闪付'),
    lakala_dcpay: t('finance.pay_lakala_dcpay', '拉卡拉数币'),
    lakala_bestpay: t('orders.pay_method_lakala_bestpay', '拉卡拉翼支付'),
    lakala_unioncard: t('finance.pay_lakala_unioncard', '拉卡拉刷卡'),
    admin: t('finance.pay_admin_grant', '管理员发放'),
  };

  const formatPayMethod = (method: string | null | undefined, status?: string, artsChannel?: string | null): string => {
    if (method === 'artsapi_pay' || method === 'balance+artsapi_pay') return artsPaymentLabel(artsChannel, method.startsWith('balance+'));
    if (!method || status === 'unpaid') return '—';
    if (payMap[method]) return payMap[method];
    if (method.startsWith('balance+')) {
      const sub = method.slice('balance+'.length);
      return `${payMap.balance} + ${payMap[sub] || sub}`;
    }
    if (method.startsWith('lakala_')) return payMap.lakala;
    if (method.startsWith('allinpay_')) return payMap.allinpay;
    return method;
  };

  const orderStatusMap: Record<string, { color: string; label: string }> = {
    unpaid: { color: 'warning', label: t('finance.order_status_unpaid', '未付款') },
    paid: { color: 'success', label: t('orders.status_paid', '已付款') },
    refunded: { color: 'default', label: t('finance.order_status_refunded', '已退回') },
    closed: { color: 'default', label: t('orders.status_closed', '已关闭') },
  };

  const creditStatusMap: Record<string, string> = {
    active: t('redemptions.ucp_status_active', '可用'),
    scheduled: t('finance.credit_status_scheduled', '待生效'),
    exhausted: t('redemptions.ucp_status_exhausted', '已用完'),
    expired: t('redemptions.ucp_status_expired', '已过期'),
    voided: t('finance.credit_status_voided', '已销毁'),
    refunded: t('finance.credit_status_refunded', '已退款销毁'),
  };

  const tierText = (row: PurchaseOrder): string => {
    if (row.kind === 'game_ticket') return '—';
    if (row.tier_applied !== 1) return row.tier_note || t('finance.tier_unchanged', '等级未变更');
    if (row.tier_reverted === 1) return t('finance.tier_ended', '等级已结束');
    const expiry = row.tier_expires_at ? formatApiDateTime(row.tier_expires_at, 'YYYY-MM-DD') : t('orders.duration_no_expiry', '长期');
    return row.tier_note || t('finance.tier_changed_expiry', '已变更，{{expiry}}', { expiry });
  };

  const creditText = (row: PurchaseOrder): string => {
    if (row.face_value == null) return '—';
    const status = creditStatusMap[row.credit_status || ''] || row.credit_status || '';
    if (row.kind === 'game_ticket') {
      const remain = row.credit_remaining == null ? '—' : Math.round(row.credit_remaining);
      const totalVal = Math.round(row.face_value);
      return `${remain} / ${totalVal} ${t('finance.ticket_unit', '张')}${status ? ` ${status}` : ''}`;
    }
    const remain = row.credit_remaining == null ? '—' : row.credit_remaining.toFixed(2);
    return `${remain} / ${row.face_value.toFixed(2)}${status ? ` ${status}` : ''}`;
  };

  const screens = Grid.useBreakpoint();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '¥';
  const [data, setData] = useState<PurchaseOrder[]>([]);
  const [loading, setLoading] = useState(true);
  const [total, setTotal] = useState(0);
  const [totalAmount, setTotalAmount] = useState(0);
  const { page, pageSize, setPage, onChange } = useListPager();
  const [search, setSearch] = useState('');
  const debouncedSearch = useDebouncedValue(search, 300);
  const [kindFilter, setKindFilter] = useState<string>('');
  const [dateRange, setDateRange] = useState<[Dayjs, Dayjs] | null>(null);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const resp = await (request.get('/finance/purchase-orders', {
        params: {
          page,
          per_page: pageSize,
          user_id: debouncedSearch || undefined,
          kind: kindFilter || undefined,
          ...toTimeRangeParams(dateRange),
        },
        skipErrorHandler: true,
      } as any) as unknown as Promise<{ data: PurchaseOrder[]; total: number; total_amount: number }>);
      setData(resp?.data || []);
      setTotal(resp?.total || 0);
      setTotalAmount(resp?.total_amount || 0);
    } catch {
      setData([]);
      setTotal(0);
      setTotalAmount(0);
    } finally {
      setLoading(false);
    }
  }, [page, pageSize, debouncedSearch, kindFilter, dateRange]);

  useEffect(() => {
    fetchData();
  }, [fetchData]);

  const columns = [
    {
      title: t('finance.order_no', { defaultValue: '订单号' }),
      dataIndex: 'order_no',
      width: 220,
      render: (text: string, row: PurchaseOrder) => (
        <Space vertical size={0}>
          <Text copyable style={mono}>{text || '—'}</Text>
          {row.payment_no ? (
            <Text type="secondary" copyable={{ text: row.payment_no }} style={{ ...mono, fontSize: 10 }}>
              {t('orders.recharge_order_no_short', '充值单')}: {row.payment_no}
            </Text>
          ) : null}
        </Space>
      ),
    },
    {
      title: t('finance.user_info'),
      width: 150,
      render: (_: unknown, row: PurchaseOrder) => (
        <Space vertical size={0}>
          <Text strong>{row.username || '—'}</Text>
          <Text type="secondary" style={{ fontSize: 12 }}>{row.uid ? `UID: ${row.uid}` : '—'}</Text>
        </Space>
      ),
    },
    {
      title: t('finance.col_type', '类型'),
      dataIndex: 'kind',
      width: 120,
      render: (kind: string) => {
        const item = kindMap[kind];
        return <Tag color={item?.color}>{item?.label || kind}</Tag>;
      },
    },
    { title: t('finance.col_product', '商品'), dataIndex: 'plan_name', width: 160 },
    {
      title: t('finance.col_pay', '支付'),
      dataIndex: 'pay_method',
      width: 100,
      render: (method: string, row: PurchaseOrder) => formatPayMethod(method, row.status, row.arts_channel),
    },
    {
      title: t('finance.amount', '金额'),
      dataIndex: 'price_paid',
      width: 120,
      render: (val: number) => (
        <Text strong style={{ color: '#ff4d4f' }}>{currencySymbol}{Number(val || 0).toFixed(6)}</Text>
      ),
    },
    {
      title: t('common.status', '状态'),
      dataIndex: 'status',
      width: 90,
      render: (status: string) => {
        const item = orderStatusMap[status];
        return <Tag color={item?.color || 'default'}>{item?.label || status}</Tag>;
      },
    },
    { title: t('finance.col_tier', '等级'), width: 220, render: (_: unknown, row: PurchaseOrder) => tierText(row) },
    { title: t('redemptions.ucp_detail_remaining_face_label', '剩余 / 面值'), width: 160, render: (_: unknown, row: PurchaseOrder) => creditText(row) },
    {
      title: t('logs.time', '时间'),
      dataIndex: 'created_at',
      width: 170,
      render: (value: string) => formatApiDateTime(value),
    },
  ];

  return (
    <Card bordered={false}>
      <div style={{ display: 'flex', flexDirection: screens.xs ? 'column' : 'row', flexWrap: 'wrap', justifyContent: 'space-between', marginBottom: 12, alignItems: screens.xs ? 'flex-start' : 'center', gap: 16 }}>
        <Space size="small" align="center" wrap>
          <ShoppingOutlined style={{ fontSize: 24, color: '#1677ff' }} />
          <Title level={2} style={{ margin: 0, fontSize: screens.xs ? 20 : 24 }}>
            {t('finance.purchase_order_title', { defaultValue: '订单明细' })}
          </Title>
          <Text type="secondary" style={{ marginLeft: screens.xs ? 0 : 8 }}>
            {t('finance.actual_paid_total_label', '实付合计:')} <Text strong style={{ color: '#1677ff', fontSize: 16 }}>{currencySymbol}{totalAmount.toFixed(6)}</Text>
          </Text>
        </Space>
        <Space wrap style={{ width: screens.xs ? '100%' : 'auto' }}>
          <LogDateTimeRangePicker value={dateRange} onChange={setDateRange} isAdmin className="font-size-12" />
          <Select
            allowClear
            placeholder={t('finance.filter_by_type', '按类型筛选')}
            value={kindFilter || undefined}
            onChange={(val) => setKindFilter(val || '')}
            style={{ width: 140 }}
            options={[
              { value: 'coupon_pack', label: t('finance.recharge_type_coupon_pack', '卡券加油包') },
              { value: 'coupon_subscription', label: t('finance.recharge_type_coupon_subscription', '卡券会员订阅') },
              { value: 'game_ticket', label: t('plugin_titles.marketing_games', '营销小游戏') },
            ]}
          />
          <Input
            placeholder={t('finance.search_purchase_placeholder', '搜索 用户名 / UID / 订单号 / 商品')}
            prefix={<SearchOutlined />}
            value={search}
            onChange={(e) => { setSearch(e.target.value); setPage(1); }}
            onPressEnter={fetchData}
            style={{ width: 260 }}
          />
          <Button icon={<SyncOutlined />} onClick={fetchData}>{t('common.refresh')}</Button>
        </Space>
      </div>
      <Text type="secondary" style={{ display: 'block', marginBottom: 12 }}>
        {t('finance.purchase_orders_desc', '站点内消费订单统一由系统余额支付（在线下单或组合支付均先充值入系统钱包再扣款）。在线充值在「在线充值明细」，系统资金流水在「系统资金明细」，兑换码核销不是订单。')}
      </Text>
      {screens.xs ? (
        <List
          dataSource={data}
          loading={loading}
          pagination={listPagination({ total, current: page, pageSize, onChange, size: 'small' })}
          renderItem={(row) => (
            <List.Item style={{ padding: '0 0 8px 0', border: 'none' }}>
              <Card
                size="small"
                style={{ width: '100%', borderRadius: 8 }}
                title={<Text strong>{row.plan_name}</Text>}
                extra={<Tag color={orderStatusMap[row.status]?.color || 'default'}>{orderStatusMap[row.status]?.label || row.status}</Tag>}
              >
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('finance.col_type', '类型')}</Text>
                  <Tag color={kindMap[row.kind]?.color} style={{ margin: 0 }}>{kindMap[row.kind]?.label || row.kind}</Tag>
                </div>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('finance.order_no', '订单号')}</Text>
                  <Text copyable style={mono}>{row.order_no}</Text>
                </div>
                {row.payment_no ? (
                  <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                    <Text type="secondary" style={{ fontSize: 12 }}>{t('orders.recharge_order_no_label', '关联充值单号')}</Text>
                    <Text copyable style={mono}>{row.payment_no}</Text>
                  </div>
                ) : null}
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('finance.col_pay', '支付')}</Text>
                  <Text style={{ fontSize: 12 }}>{formatPayMethod(row.pay_method, row.status, row.arts_channel)}</Text>
                </div>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('logs.user', '用户')}</Text>
                  <Text style={{ fontSize: 12 }}>{row.username || '—'} {row.uid ? `· ${row.uid}` : ''}</Text>
                </div>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('finance.amount', '金额')}</Text>
                  <Text strong>{currencySymbol}{Number(row.price_paid || 0).toFixed(6)}</Text>
                </div>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 4 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('finance.col_tier', '等级')}</Text>
                  <Text style={{ fontSize: 12 }}>{tierText(row)}</Text>
                </div>
                <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('logs.time', '时间')}</Text>
                  <Text style={{ fontSize: 12 }}>{formatApiDateTime(row.created_at)}</Text>
                </div>
              </Card>
            </List.Item>
          )}
        />
      ) : (
        <Table
          rowKey={(row) => `${row.kind}_${row.id}`}
          className="compact-table"
          loading={loading}
          dataSource={data}
          columns={columns}
          size="small"
          scroll={{ x: 'max-content' }}
          pagination={listPagination({ total, current: page, pageSize, onChange })}
        />
      )}
    </Card>
  );
};

export default PurchaseOrders;
