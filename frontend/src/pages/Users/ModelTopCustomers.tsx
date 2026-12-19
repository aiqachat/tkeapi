/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import { Button, Card, Col, DatePicker, Empty, Progress, Row, Select, Spin, Table, Tag, Tooltip, Typography } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { ArrowLeftOutlined, BarChartOutlined, ReloadOutlined } from '@ant-design/icons';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import {
  Bar,
  BarChart,
  CartesianGrid,
  LabelList,
  ResponsiveContainer,
  Tooltip as RechartsTooltip,
  XAxis,
  YAxis,
} from 'recharts';
import dayjs, { type Dayjs } from 'dayjs';
import ErrorBoundary from '../../components/ErrorBoundary';
import useSettingsStore from '../../store/settings';
import { adminRequest as request } from '../../utils/request';

const { Title, Text } = Typography;

type ModelRange = 'month' | 'today' | '3d' | '7d' | '30d' | 'all';

interface ModelCustomerItem {
  user_id: string;
  name: string;
  username: string;
  uid: string;
  remark: string;
  requests: number;
  tokens: number;
  cost: number;
  share: number;
}

interface ModelCustomersResponse {
  model: string;
  range: ModelRange;
  month: string;
  start_date?: string | null;
  end_date?: string | null;
  total_cost: number;
  total_requests: number;
  total_tokens: number;
  total_users: number;
  top_cost: number;
  top_share: number;
  customers: ModelCustomerItem[];
}

const AXIS_TICK = { fontSize: 12, fill: 'var(--muted-foreground)' };

function parseRange(raw: string | null): ModelRange {
  if (raw === 'today' || raw === '3d' || raw === '7d' || raw === '30d' || raw === 'all' || raw === 'month') {
    return raw;
  }
  return 'month';
}

function parseMonth(raw: string | null): Dayjs {
  if (raw && /^\d{4}-\d{2}$/.test(raw)) {
    const parsed = dayjs(`${raw}-01`);
    if (parsed.isValid()) return parsed.startOf('month');
  }
  return dayjs().startOf('month');
}

function formatAxisMoney(value: number, symbol: string): string {
  const n = Number(value) || 0;
  const abs = Math.abs(n);
  if (abs >= 1_000_000) return `${symbol}${(n / 1_000_000).toFixed(1)}M`;
  if (abs >= 10_000) return `${symbol}${(n / 1_000).toFixed(1)}K`;
  return `${symbol}${n.toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

function formatCompactCount(value: number): string {
  const n = Number(value) || 0;
  if (n >= 1_000_000_000) return `${(n / 1_000_000_000).toFixed(2)}B`;
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 10_000) return `${(n / 1_000).toFixed(1)}K`;
  return n.toLocaleString('zh-CN');
}

function shortCustomerName(value: string): string {
  return value.length > 14 ? `${value.slice(0, 14)}…` : value;
}

function extractCustomerRow(row: unknown): ModelCustomerItem | null {
  if (!row || typeof row !== 'object') return null;
  const obj = row as Record<string, unknown>;
  if (typeof obj.user_id === 'string' && obj.user_id) {
    return obj as unknown as ModelCustomerItem;
  }
  if (obj.payload && typeof obj.payload === 'object') {
    const nested = obj.payload as Record<string, unknown>;
    if (typeof nested.user_id === 'string' && nested.user_id) {
      return nested as unknown as ModelCustomerItem;
    }
  }
  return null;
}

function CustomerTooltip({
  active,
  payload,
  money,
  requestsLabel,
  shareLabel,
}: {
  active?: boolean;
  payload?: ReadonlyArray<{ payload?: ModelCustomerItem }>;
  money: (n: number) => string;
  requestsLabel: string;
  shareLabel: string;
}) {
  if (!active || !payload?.length) return null;
  const item = payload[0]?.payload;
  if (!item) return null;
  return (
    <div
      style={{
        background: 'var(--popover)',
        color: 'var(--popover-foreground)',
        border: '1px solid var(--border-custom)',
        borderRadius: 8,
        padding: '8px 12px',
        boxShadow: '0 8px 24px rgba(0,0,0,0.12)',
        fontSize: 12,
      }}
    >
      <div style={{ fontWeight: 600, marginBottom: 4 }}>{item.name}</div>
      {item.uid && (
        <div style={{ color: 'var(--muted-foreground)', marginBottom: 2 }}>UID: {item.uid}</div>
      )}
      <div style={{ fontWeight: 600 }}>{money(item.cost)}</div>
      <div style={{ color: 'var(--muted-foreground)', marginTop: 2 }}>
        {requestsLabel}: {item.requests.toLocaleString('zh-CN')} · {shareLabel}: {item.share.toFixed(1)}%
      </div>
    </div>
  );
}

const ModelTopCustomers: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '￥';
  const adminPath = settings?.site?.admin_path || localStorage.getItem('tokensbyte_admin_path') || 'admin1688';

  const model = (searchParams.get('model') || '').trim();
  const range = parseRange(searchParams.get('range'));
  const monthValue = useMemo(() => parseMonth(searchParams.get('month')), [searchParams]);
  const monthStr = monthValue.format('YYYY-MM');

  const [data, setData] = useState<ModelCustomersResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [reloadToken, setReloadToken] = useState(0);

  useEffect(() => {
    if (!model) {
      setData(null);
      return;
    }
    let cancelled = false;
    (async () => {
      setLoading(true);
      try {
        const res = (await request.get('/users/analytics/model-customers', {
          params: {
            model,
            model_range: range,
            month: monthStr,
          },
        })) as ModelCustomersResponse;
        if (!cancelled) {
          setData(res || null);
        }
      } catch (error) {
        console.error('Failed to fetch model top customers:', error);
        if (!cancelled) setData(null);
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [model, range, monthStr, reloadToken]);

  const money = (n: number) =>
    `${currencySymbol}${(Number(n) || 0).toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;

  const updateParams = (nextRange: ModelRange, nextMonth: string) => {
    const next = new URLSearchParams(searchParams);
    next.set('model', model);
    next.set('range', nextRange);
    next.set('month', nextMonth);
    setSearchParams(next, { replace: true });
  };

  const openCustomerUsage = (item: ModelCustomerItem) => {
    if (!item.user_id) return;
    const params = new URLSearchParams({ user_id: item.user_id });
    if (data?.start_date && data?.end_date) {
      params.set('start', data.start_date);
      params.set('end', data.end_date);
    }
    navigate(`/${adminPath}/users/analytics/usage?${params.toString()}`, {
      state: {
        focusUser: {
          id: item.user_id,
          username: item.username || item.name,
          uid: item.uid || '',
          remark: item.remark || '',
        },
      },
    });
  };

  const rangeDescMap: Record<ModelRange, string> = {
    month: `${data?.month || monthStr} ${t('user_analytics.model_customers_desc_month', '模型消费前 20 位调用客户')}`,
    today: t('user_analytics.model_customers_desc_today', '今日模型消费前 20 位调用客户'),
    '3d': t('user_analytics.model_customers_desc_3d', '最近 3 天模型消费前 20 位调用客户'),
    '7d': t('user_analytics.model_customers_desc_7d', '最近 7 天模型消费前 20 位调用客户'),
    '30d': t('user_analytics.model_customers_desc_30d', '最近 30 天模型消费前 20 位调用客户'),
    all: t('user_analytics.model_customers_desc_all', '累计模型消费前 20 位调用客户'),
  };

  const customers = data?.customers || [];
  const showRequestsChart = (data?.total_cost || 0) <= 0 && customers.some((c) => c.requests > 0);
  const chartHeight = Math.max(240, customers.length * 32 + 36);

  const columns: ColumnsType<ModelCustomerItem> = [
    {
      title: t('user_analytics.rank_col', '排名'),
      key: 'rank',
      width: 72,
      align: 'center',
      render: (_value, _record, index) => {
        const rank = index + 1;
        if (rank === 1) return <Tag color="gold">#{rank}</Tag>;
        if (rank === 2) return <Tag color="blue">#{rank}</Tag>;
        if (rank === 3) return <Tag color="cyan">#{rank}</Tag>;
        return <Text type="secondary">#{rank}</Text>;
      },
    },
    {
      title: t('user_analytics.customer_col', '客户'),
      key: 'customer',
      minWidth: 200,
      render: (_value, record) => {
        const metaParts = [
          record.username && record.username !== record.name ? record.username : '',
          record.uid ? `UID: ${record.uid}` : '',
          record.remark || '',
        ].filter(Boolean);
        return (
          <div>
            <div style={{ fontWeight: 500 }}>{record.name}</div>
            {metaParts.length > 0 && (
              <Text type="secondary" style={{ fontSize: 12 }}>
                {metaParts.join(' · ')}
              </Text>
            )}
          </div>
        );
      },
    },
    {
      title: t('user_analytics.spend_col', '消费金额'),
      dataIndex: 'cost',
      key: 'cost',
      width: 140,
      align: 'right',
      render: (value: number) => (
        <span style={{ fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>{money(value)}</span>
      ),
    },
    {
      title: t('user_analytics.share_col', '消费占比'),
      dataIndex: 'share',
      key: 'share',
      width: 160,
      render: (value: number) => (
        <div className="flex items-center gap-2">
          <Progress
            percent={Number(value.toFixed(1))}
            showInfo={false}
            size="small"
            strokeColor="var(--chart-1)"
            style={{ width: 72, margin: 0 }}
          />
          <Text type="secondary" style={{ fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>
            {value.toFixed(1)}%
          </Text>
        </div>
      ),
    },
    {
      title: t('user_analytics.requests_col', '调用次数'),
      dataIndex: 'requests',
      key: 'requests',
      width: 120,
      align: 'right',
      render: (value: number) => (
        <span style={{ fontVariantNumeric: 'tabular-nums' }}>{(Number(value) || 0).toLocaleString('zh-CN')}</span>
      ),
    },
    {
      title: t('user_analytics.tokens_col', 'Token 用量'),
      dataIndex: 'tokens',
      key: 'tokens',
      width: 130,
      align: 'right',
      render: (value: number) => (
        <Tooltip title={(Number(value) || 0).toLocaleString('zh-CN')}>
          <span style={{ fontVariantNumeric: 'tabular-nums' }}>{formatCompactCount(value)}</span>
        </Tooltip>
      ),
    },
    {
      title: t('common.actions', '操作'),
      key: 'action',
      width: 84,
      align: 'center',
      render: (_value, record) => (
        <Tooltip title={t('user_analytics.view_customer_model_usage', '查看该客户模型消费')}>
          <Button
            type="text"
            size="small"
            icon={<BarChartOutlined />}
            onClick={() => openCustomerUsage(record)}
          />
        </Tooltip>
      ),
    },
  ];

  return (
    <div>
      <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <Button icon={<ArrowLeftOutlined />} onClick={() => navigate(`/${adminPath}/users/analytics`)}>
          {t('user_analytics.model_usage_back', '返回用户数据分析')}
        </Button>
        <div className="flex flex-wrap items-center gap-2">
          <Select<ModelRange>
            value={range}
            onChange={(val) => updateParams(val, monthStr)}
            popupMatchSelectWidth={false}
            options={[
              { value: 'month', label: t('user_analytics.range_monthly', '按月') },
              { value: 'today', label: t('user_analytics.range_today', '今日') },
              { value: '3d', label: t('user_analytics.range_3d', '最近3天') },
              { value: '7d', label: t('user_analytics.range_7d', '7天') },
              { value: '30d', label: t('user_analytics.range_30d', '最近30天') },
              { value: 'all', label: t('user_analytics.range_all', '累计') },
            ]}
          />
          {range === 'month' && (
            <DatePicker
              picker="month"
              value={monthValue}
              allowClear={false}
              inputReadOnly
              disabledDate={(current) => !!current && current.isAfter(dayjs(), 'month')}
              onChange={(val) => {
                if (val) updateParams('month', val.startOf('month').format('YYYY-MM'));
              }}
            />
          )}
          <Button icon={<ReloadOutlined />} onClick={() => setReloadToken((n) => n + 1)}>
            {t('common.refresh', '刷新')}
          </Button>
        </div>
      </div>

      {!model ? (
        <Card variant="borderless" style={{ borderRadius: 12 }}>
          <Empty description={t('user_analytics.model_customers_missing', '未指定模型名称')} />
        </Card>
      ) : (
        <Spin spinning={loading}>
          <div className="mb-4">
            <Title level={4} style={{ margin: 0, wordBreak: 'break-all' }}>
              {model}
            </Title>
            <Text type="secondary">
              {rangeDescMap[range]}
              {data?.start_date && data?.end_date ? `（${data.start_date} ~ ${data.end_date}）` : ''}
            </Text>
          </div>

          <Row gutter={[16, 16]} className="mb-4">
            <Col xs={12} md={6}>
              <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('user_analytics.model_total_spend', '模型总消费')}
                </Text>
                <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, fontVariantNumeric: 'tabular-nums' }}>
                  {money(data?.total_cost || 0)}
                </div>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('user_analytics.top20_share', '前 20 占比')} {(data?.top_share || 0).toFixed(1)}%
                </Text>
              </Card>
            </Col>
            <Col xs={12} md={6}>
              <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('user_analytics.model_total_users', '调用客户数')}
                </Text>
                <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, fontVariantNumeric: 'tabular-nums' }}>
                  {(data?.total_users || 0).toLocaleString('zh-CN')}
                </div>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('user_analytics.showing_top_n', {
                    count: customers.length,
                    defaultValue: `展示前 ${customers.length} 位`,
                  })}
                </Text>
              </Card>
            </Col>
            <Col xs={12} md={6}>
              <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('user_analytics.model_total_requests', '总调用次数')}
                </Text>
                <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, fontVariantNumeric: 'tabular-nums' }}>
                  {(data?.total_requests || 0).toLocaleString('zh-CN')}
                </div>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('user_analytics.all_callers_scope', '含全部调用客户')}
                </Text>
              </Card>
            </Col>
            <Col xs={12} md={6}>
              <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('user_analytics.model_total_tokens', '总 Token 用量')}
                </Text>
                <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, fontVariantNumeric: 'tabular-nums' }}>
                  {formatCompactCount(data?.total_tokens || 0)}
                </div>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {(data?.total_tokens || 0).toLocaleString('zh-CN')}
                </Text>
              </Card>
            </Col>
          </Row>

          <Card
            variant="borderless"
            style={{ borderRadius: 12, marginBottom: 16 }}
            styles={{ body: { padding: '16px 12px 8px' } }}
          >
            <div className="px-2 pb-2">
              <div style={{ fontSize: 14, fontWeight: 500 }}>
                {t('user_analytics.model_top20_chart_title', '前 20 调用客户消费分布')}
              </div>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.click_model_usage', '点击用户查看模型消费')}
              </Text>
            </div>
            <ErrorBoundary>
              {customers.length === 0 ? (
                <div className="flex h-[220px] items-center justify-center">
                  <Text type="secondary">{t('user_analytics.empty', '暂无数据')}</Text>
                </div>
              ) : (
                <div
                  style={{ height: chartHeight }}
                  className="w-full cursor-pointer [&_.recharts-cartesian-axis-tick_text]:fill-[var(--muted-foreground)] [&_.recharts-responsive-container]:outline-none [&_.recharts-surface]:outline-none [&_.recharts-wrapper]:outline-none [&_.recharts-wrapper:focus]:outline-none [&_.recharts-wrapper:focus-visible]:outline-none"
                >
                  <ResponsiveContainer width="100%" height="100%">
                    <BarChart
                      data={customers}
                      layout="vertical"
                      margin={{ left: 8, right: 92, top: 4, bottom: 4 }}
                      accessibilityLayer={false}
                    >
                      <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                      <XAxis
                        type="number"
                        allowDecimals={!showRequestsChart}
                        tickLine={false}
                        axisLine={false}
                        tick={AXIS_TICK}
                        tickFormatter={(v: number) =>
                          showRequestsChart ? formatCompactCount(v) : formatAxisMoney(v, currencySymbol)
                        }
                      />
                      <YAxis
                        type="category"
                        dataKey="name"
                        width={140}
                        interval={0}
                        tickLine={false}
                        axisLine={false}
                        tick={AXIS_TICK}
                        tickFormatter={shortCustomerName}
                      />
                      <RechartsTooltip
                        cursor={false}
                        content={(props) => (
                          <CustomerTooltip
                            active={props.active}
                            payload={props.payload as never}
                            money={money}
                            requestsLabel={t('user_analytics.requests_col', '调用次数')}
                            shareLabel={t('user_analytics.share_col', '消费占比')}
                          />
                        )}
                      />
                      <Bar
                        dataKey={showRequestsChart ? 'requests' : 'cost'}
                        fill="var(--chart-1)"
                        radius={[0, 4, 4, 0]}
                        maxBarSize={18}
                        background={{ fill: 'transparent' }}
                        onClick={(row) => {
                          const item = extractCustomerRow(row);
                          if (item) openCustomerUsage(item);
                        }}
                      >
                        <LabelList
                          dataKey={showRequestsChart ? 'requests' : 'cost'}
                          position="right"
                          fill="var(--muted-foreground)"
                          fontSize={12}
                          formatter={(v) =>
                            showRequestsChart ? Number(v).toLocaleString('zh-CN') : money(Number(v))
                          }
                        />
                      </Bar>
                    </BarChart>
                  </ResponsiveContainer>
                </div>
              )}
            </ErrorBoundary>
          </Card>

          <Card
            variant="borderless"
            style={{ borderRadius: 12 }}
            styles={{ body: { padding: '16px 16px 8px' } }}
          >
            <div className="mb-3 flex items-center justify-between gap-2">
              <div style={{ fontSize: 14, fontWeight: 500 }}>
                {t('user_analytics.model_top20_table_title', '前 20 调用客户明细')}
              </div>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.top20_subtotal', '前 20 合计')} {money(data?.top_cost || 0)}
              </Text>
            </div>
            <Table<ModelCustomerItem>
              rowKey="user_id"
              columns={columns}
              dataSource={customers}
              pagination={false}
              size="middle"
              scroll={{ x: 760 }}
              locale={{ emptyText: t('user_analytics.empty', '暂无数据') }}
            />
          </Card>
        </Spin>
      )}
    </div>
  );
};

export default ModelTopCustomers;
