/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Card, Col, DatePicker, Row, Select, Spin, Typography } from 'antd';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  LabelList,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import dayjs from 'dayjs';
import ErrorBoundary from '../../components/ErrorBoundary';
import useSettingsStore from '../../store/settings';
import { statsCalendarNow, toCalendarDateRangeParams } from '../../utils/dateRangeParams';
import { adminRequest as request } from '../../utils/request';

const { Title, Text } = Typography;

type RegRange = '30d' | 'current_month' | 'monthly' | '60d' | '90d';
type ModelRange = 'month' | 'today' | '30d' | 'all';
type ModelUserRange = '3d' | 'today' | '7d' | '30d';

interface DateCount {
  date: string;
  count: number;
}

interface RankItem {
  name: string;
  amount: number;
  user_id?: string;
}

interface UserAnalytics {
  daily_registrations: DateCount[];
  daily_new_arrears: DateCount[];
  daily_consumption_rank: RankItem[];
  monthly_consumption_rank: RankItem[];
  monthly_recharge_rank: RankItem[];
  total_recharge_rank: RankItem[];
  model_consumption_rank: RankItem[];
  model_user_rank: RankItem[];
  referral_user_rank: RankItem[];
}

const EMPTY: UserAnalytics = {
  daily_registrations: [],
  daily_new_arrears: [],
  daily_consumption_rank: [],
  monthly_consumption_rank: [],
  monthly_recharge_rank: [],
  total_recharge_rank: [],
  model_consumption_rank: [],
  model_user_rank: [],
  referral_user_rank: [],
};

const AXIS_TICK = { fontSize: 12, fill: 'var(--muted-foreground)' };

function formatMoney(value: number, symbol: string): string {
  const n = Number(value) || 0;
  const abs = Math.abs(n);
  if (abs >= 1_000_000) return `${symbol}${(n / 1_000_000).toFixed(1)}M`;
  if (abs >= 10_000) return `${symbol}${(n / 1_000).toFixed(1)}K`;
  return `${symbol}${n.toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

function shortName(value: string): string {
  return value.length > 10 ? `${value.slice(0, 10)}…` : value;
}

function shortModelName(value: string): string {
  return value.length > 16 ? `${value.slice(0, 16)}…` : value;
}

function rankField(row: unknown, key: string): string {
  if (!row || typeof row !== 'object') return '';
  const obj = row as Record<string, unknown>;
  if (typeof obj[key] === 'string' && obj[key]) return obj[key];
  const payload = obj.payload;
  if (payload && typeof payload === 'object') {
    const nested = (payload as Record<string, unknown>)[key];
    if (typeof nested === 'string') return nested;
  }
  return '';
}

function rankNumber(row: unknown, key: string): number {
  if (!row || typeof row !== 'object') return 0;
  const obj = row as Record<string, unknown>;
  if (typeof obj[key] === 'number') return obj[key];
  const payload = obj.payload;
  if (payload && typeof payload === 'object') {
    const nested = (payload as Record<string, unknown>)[key];
    if (typeof nested === 'number') return nested;
  }
  return 0;
}

function ChartFrame({ children, className = '' }: { children: React.ReactElement; className?: string }) {
  return (
    <div className={`h-[280px] w-full [&_.recharts-cartesian-axis-tick_text]:fill-[var(--muted-foreground)] [&_.recharts-responsive-container]:outline-none [&_.recharts-surface]:outline-none [&_.recharts-wrapper]:outline-none [&_.recharts-wrapper:focus]:outline-none [&_.recharts-wrapper:focus-visible]:outline-none ${className}`}>
      <ResponsiveContainer width="100%" height="100%">
        {children}
      </ResponsiveContainer>
    </div>
  );
}

function ChartTooltip({
  active,
  payload,
  label,
  titleKey,
  formatValue,
}: {
  active?: boolean;
  payload?: ReadonlyArray<{ value?: number | string; payload?: Record<string, string> }>;
  label?: string | number;
  titleKey: 'date' | 'name';
  formatValue: (n: number) => string;
}) {
  if (!active || !payload?.length) return null;
  const row = payload[0];
  const title = row?.payload?.[titleKey] || (label != null ? String(label) : '');
  return (
    <div
      style={{
        background: 'var(--popover)',
        color: 'var(--popover-foreground)',
        border: '1px solid var(--border-custom)',
        borderRadius: 8,
        padding: '6px 10px',
        boxShadow: '0 8px 24px rgba(0,0,0,0.12)',
        fontSize: 12,
      }}
    >
      <div style={{ marginBottom: 2, color: 'var(--muted-foreground)' }}>{title}</div>
      <div style={{ fontWeight: 600 }}>{formatValue(Number(row?.value ?? 0))}</div>
    </div>
  );
}

function EmptyHint({ text }: { text: string }) {
  return (
    <div className="flex h-[280px] items-center justify-center">
      <Text type="secondary">{text}</Text>
    </div>
  );
}

function AnalyticsCard({
  title,
  desc,
  extra,
  loading,
  children,
}: {
  title: string;
  desc: string;
  extra?: React.ReactNode;
  loading?: boolean;
  children: React.ReactNode;
}) {
  return (
    <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '16px 12px 8px' } }}>
      <div className="flex items-start justify-between gap-2 px-2 pb-2">
        <div>
          <div style={{ fontSize: 14, fontWeight: 500 }}>{title}</div>
          <Text type="secondary" style={{ fontSize: 12 }}>{desc}</Text>
        </div>
        {extra}
      </div>
      <Spin spinning={!!loading}>
        <ErrorBoundary>{children}</ErrorBoundary>
      </Spin>
    </Card>
  );
}

const UserAnalytics: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '￥';
  const adminPath = settings?.site?.admin_path || localStorage.getItem('tokensbyte_admin_path') || 'admin1688';
  const [data, setData] = useState<UserAnalytics>(EMPTY);
  const [loading, setLoading] = useState(true);
  const [regLoading, setRegLoading] = useState(false);
  const [monthLoading, setMonthLoading] = useState(false);
  const [modelLoading, setModelLoading] = useState(false);
  const [modelUserLoading, setModelUserLoading] = useState(false);
  const [referralLoading, setReferralLoading] = useState(false);
  const [rankMonth, setRankMonth] = useState(() => dayjs().startOf('month'));
  const [regRange, setRegRange] = useState<RegRange>('30d');
  const [modelRange, setModelRange] = useState<ModelRange>('month');
  const [modelUserRange, setModelUserRange] = useState<ModelUserRange>('3d');
  const [referralRange, setReferralRange] = useState<ModelRange>('all');

  useEffect(() => {
    let cancelled = false;
    (async () => {
      setLoading(true);
      try {
        const res = (await request.get('/users/analytics', {
          params: {
            month: rankMonth.format('YYYY-MM'),
            reg_range: regRange,
            model_range: modelRange,
            model_user_range: modelUserRange,
            referral_range: referralRange,
          },
        })) as UserAnalytics;
        if (!cancelled && res) {
          setData({
            daily_registrations: res.daily_registrations || [],
            daily_new_arrears: res.daily_new_arrears || [],
            daily_consumption_rank: res.daily_consumption_rank || [],
            monthly_consumption_rank: res.monthly_consumption_rank || [],
            monthly_recharge_rank: res.monthly_recharge_rank || [],
            total_recharge_rank: res.total_recharge_rank || [],
            model_consumption_rank: res.model_consumption_rank || [],
            model_user_rank: res.model_user_rank || [],
            referral_user_rank: res.referral_user_rank || [],
          });
        }
      } catch (error) {
        console.error('Failed to fetch user analytics:', error);
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const handleRegRangeChange = async (nextRange: RegRange) => {
    setRegRange(nextRange);
    setRegLoading(true);
    try {
      const res = (await request.get('/users/analytics', {
        params: { reg_range: nextRange, scope: 'reg' },
      })) as UserAnalytics;
      if (res) {
        setData((prev) => ({
          ...prev,
          daily_registrations: res.daily_registrations || [],
        }));
      }
    } catch (error) {
      console.error('Failed to fetch registration analytics:', error);
    } finally {
      setRegLoading(false);
    }
  };

  const handleRankMonthChange = async (nextMonth: dayjs.Dayjs) => {
    const normalized = nextMonth.startOf('month');
    setRankMonth(normalized);
    setMonthLoading(true);
    try {
      const res = (await request.get('/users/analytics', {
        params: {
          month: normalized.format('YYYY-MM'),
          model_range: modelRange,
          referral_range: referralRange,
          scope: 'month',
        },
      })) as UserAnalytics;
      if (res) {
        setData((prev) => ({
          ...prev,
          monthly_consumption_rank: res.monthly_consumption_rank || [],
          monthly_recharge_rank: res.monthly_recharge_rank || [],
          ...(modelRange === 'month'
            ? { model_consumption_rank: res.model_consumption_rank || [] }
            : {}),
          ...(referralRange === 'month'
            ? { referral_user_rank: res.referral_user_rank || [] }
            : {}),
        }));
      }
    } catch (error) {
      console.error('Failed to fetch monthly rank analytics:', error);
    } finally {
      setMonthLoading(false);
    }
  };

  const handleModelRangeChange = async (nextRange: ModelRange) => {
    setModelRange(nextRange);
    setModelLoading(true);
    try {
      const res = (await request.get('/users/analytics', {
        params: { month: rankMonth.format('YYYY-MM'), model_range: nextRange, scope: 'model' },
      })) as UserAnalytics;
      if (res) {
        setData((prev) => ({
          ...prev,
          model_consumption_rank: res.model_consumption_rank || [],
        }));
      }
    } catch (error) {
      console.error('Failed to fetch model consumption rank analytics:', error);
    } finally {
      setModelLoading(false);
    }
  };

  const handleModelUserRangeChange = async (nextRange: ModelUserRange) => {
    setModelUserRange(nextRange);
    setModelUserLoading(true);
    try {
      const res = (await request.get('/users/analytics', {
        params: { model_user_range: nextRange, scope: 'model_user' },
      })) as UserAnalytics;
      if (res) {
        setData((prev) => ({
          ...prev,
          model_user_rank: res.model_user_rank || [],
        }));
      }
    } catch (error) {
      console.error('Failed to fetch model user rank analytics:', error);
    } finally {
      setModelUserLoading(false);
    }
  };

  const handleReferralRangeChange = async (nextRange: ModelRange) => {
    setReferralRange(nextRange);
    setReferralLoading(true);
    try {
      const res = (await request.get('/users/analytics', {
        params: { month: rankMonth.format('YYYY-MM'), referral_range: nextRange, scope: 'referral' },
      })) as UserAnalytics;
      if (res) {
        setData((prev) => ({
          ...prev,
          referral_user_rank: res.referral_user_rank || [],
        }));
      }
    } catch (error) {
      console.error('Failed to fetch referral user rank analytics:', error);
    } finally {
      setReferralLoading(false);
    }
  };

  const openRankUser = (row: unknown, nextRange: [dayjs.Dayjs, dayjs.Dayjs]) => {
    const userId = rankField(row, 'user_id');
    if (!userId) return;
    const name = rankField(row, 'name');
    const { start_date, end_date } = toCalendarDateRangeParams(nextRange);
    if (!start_date || !end_date) return;
    navigate(
      `/${adminPath}/users/analytics/usage?user_id=${encodeURIComponent(userId)}&start=${start_date}&end=${end_date}`,
      { state: { focusUser: { id: userId, username: name, uid: '', remark: '' } } },
    );
  };
  const openModelCustomers = (row: unknown, range: ModelRange | ModelUserRange) => {
    const model = rankField(row, 'name');
    if (!model) return;
    const params = new URLSearchParams({
      model,
      range,
      month: rankMonth.format('YYYY-MM'),
    });
    navigate(`/${adminPath}/users/analytics/model-customers?${params.toString()}`);
  };
  const openArrearsDay = (row: unknown) => {
    const date = rankField(row, 'date');
    if (!date || rankNumber(row, 'count') <= 0) return;
    navigate(`/${adminPath}/users/analytics/arrears?date=${encodeURIComponent(date)}`);
  };
  const people = (n: number) => t('user_analytics.people', { count: n, defaultValue: `${n} 人` });
  const money = (n: number) =>
    `${currencySymbol}${(Number(n) || 0).toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
  const empty = t('user_analytics.empty', '暂无数据');
  const regDescMap: Record<RegRange, string> = {
    '30d': t('user_analytics.daily_reg_desc', '最新30天新注册用户'),
    current_month: t('user_analytics.daily_reg_desc_current_month', '当月新注册用户'),
    monthly: t('user_analytics.daily_reg_desc_monthly', '最近12个月按月新注册用户'),
    '60d': t('user_analytics.daily_reg_desc_60d', '最新60天新注册用户'),
    '90d': t('user_analytics.daily_reg_desc_90d', '最新90天新注册用户'),
  };
  const modelDescMap: Record<ModelRange, string> = {
    month: `${rankMonth.format('YYYY-MM')} ${t('user_analytics.model_spend_desc_month', '模型消费前 10 名')}`,
    today: t('user_analytics.model_spend_desc_today', '今日模型消费前 10 名'),
    '30d': t('user_analytics.model_spend_desc_30d', '最近 30 天模型消费前 10 名'),
    all: t('user_analytics.model_spend_desc_all', '累计模型消费前 10 名'),
  };
  const modelUserDescMap: Record<ModelUserRange, string> = {
    '3d': t('user_analytics.model_user_rank_desc_3d', '最近 3 天模型调用用户数前 10 名'),
    today: t('user_analytics.model_user_rank_desc_today', '今日模型调用用户数前 10 名'),
    '7d': t('user_analytics.model_user_rank_desc_7d', '最近 7 天模型调用用户数前 10 名'),
    '30d': t('user_analytics.model_user_rank_desc_30d', '最近 30 天模型调用用户数前 10 名'),
  };
  const referralDescMap: Record<ModelRange, string> = {
    all: t('user_analytics.referral_rank_desc_all', '累计关联下级用户数前 10 名'),
    month: `${rankMonth.format('YYYY-MM')} ${t('user_analytics.referral_rank_desc_month', '新增关联用户数前 10 名')}`,
    '30d': t('user_analytics.referral_rank_desc_30d', '最近 30 天新增关联用户数前 10 名'),
    today: t('user_analytics.referral_rank_desc_today', '今日新增关联用户数前 10 名'),
  };

  return (
    <div>
      <div style={{ marginBottom: 16, display: 'flex', justifyContent: 'space-between', alignItems: 'flex-end', gap: 12, flexWrap: 'wrap' }}>
        <div>
          <Title level={4} style={{ margin: 0 }}>
            {t('menu.user_analytics', '用户数据分析')}
          </Title>
          <Text type="secondary">
            {t('user_analytics.subtitle', '每日注册与每日新增欠费展示最近 30 天，排行榜默认取前 10 名')}
          </Text>
        </div>
        <div>
          <div style={{ fontSize: 12, marginBottom: 4, color: 'var(--muted-foreground)' }}>
            {t('user_analytics.rank_month', '月排行')}
          </div>
          <DatePicker
            picker="month"
            value={rankMonth}
            allowClear={false}
            inputReadOnly
            disabledDate={(current) => !!current && current.isAfter(dayjs(), 'month')}
            onChange={(value) => {
              if (value) void handleRankMonthChange(value);
            }}
          />
        </div>
      </div>
      <Spin spinning={loading}>
        <Row gutter={[16, 16]}>
          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.daily_reg', '每日注册')}
              desc={regDescMap[regRange]}
              loading={regLoading}
              extra={
                <Select<RegRange>
                  size="small"
                  value={regRange}
                  onChange={(val) => void handleRegRangeChange(val)}
                  popupMatchSelectWidth={false}
                  options={[
                    { value: '30d', label: t('user_analytics.range_30d', '最近30天') },
                    { value: 'current_month', label: t('user_analytics.range_current_month', '当月') },
                    { value: 'monthly', label: t('user_analytics.range_monthly', '按月') },
                    { value: '60d', label: t('user_analytics.range_60d', '60天') },
                    { value: '90d', label: t('user_analytics.range_90d', '90天') },
                  ]}
                />
              }
            >
              <ChartFrame>
                <AreaChart data={data.daily_registrations} margin={{ left: 0, right: 12, top: 8 }} accessibilityLayer={false}>
                  <defs>
                    <linearGradient id="userRegFill" x1="0" y1="0" x2="0" y2="1">
                      <stop offset="5%" stopColor="var(--chart-1)" stopOpacity={0.8} />
                      <stop offset="95%" stopColor="var(--chart-1)" stopOpacity={0.05} />
                    </linearGradient>
                  </defs>
                  <CartesianGrid vertical={false} stroke="var(--border-custom)" />
                  <XAxis dataKey="date" tickLine={false} axisLine={false} tickMargin={8} tick={AXIS_TICK} tickFormatter={(v: string) => (v.length === 7 ? v.slice(2) : dayjs(v).format('MM-DD'))} />
                  <YAxis domain={[0, 'auto']} allowDecimals={false} tickLine={false} axisLine={false} width={36} tick={AXIS_TICK} />
                  <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="date" formatValue={people} />} />
                  <Area dataKey="count" type="monotone" baseValue={0} fill="url(#userRegFill)" stroke="var(--chart-1)" strokeWidth={2} />
                </AreaChart>
              </ChartFrame>
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.daily_arrears', '每日新增欠费用户')}
              desc={`${t('user_analytics.daily_arrears_desc', '最近30天，当天结束时新进入欠费的用户')} · ${t('user_analytics.click_arrears_users', '点击竖条查看欠费用户')}`}
            >
              <ChartFrame className="cursor-pointer">
                <BarChart data={data.daily_new_arrears} margin={{ left: 0, right: 12, top: 8 }} accessibilityLayer={false}>
                  <CartesianGrid vertical={false} stroke="var(--border-custom)" />
                  <XAxis dataKey="date" tickLine={false} axisLine={false} tickMargin={8} tick={AXIS_TICK} tickFormatter={(v: string) => dayjs(v).format('MM-DD')} />
                  <YAxis domain={[0, 'auto']} allowDecimals={false} tickLine={false} axisLine={false} width={36} tick={AXIS_TICK} />
                  <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="date" formatValue={people} />} />
                  <Bar
                    dataKey="count"
                    fill="var(--chart-2)"
                    radius={[4, 4, 0, 0]}
                    maxBarSize={28}
                    background={{ fill: 'transparent' }}
                    onClick={openArrearsDay}
                  />
                </BarChart>
              </ChartFrame>
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.daily_spend', '每日消费排行')}
              desc={`${t('user_analytics.daily_spend_desc', '今日平台消费前 10 名')} · ${t('user_analytics.click_model_usage', '点击用户查看模型消费')}`}
            >
              {data.daily_consumption_rank.length === 0 ? <EmptyHint text={empty} /> : (
                <ChartFrame className="cursor-pointer">
                  <BarChart data={data.daily_consumption_rank} layout="vertical" margin={{ left: 8, right: 84, top: 4, bottom: 4 }} accessibilityLayer={false}>
                    <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                    <XAxis type="number" tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={(v: number) => formatMoney(v, currencySymbol)} />
                    <YAxis type="category" dataKey="name" width={112} interval={0} tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={shortName} />
                    <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="name" formatValue={money} />} />
                    <Bar
                      dataKey="amount"
                      fill="var(--chart-3)"
                      radius={[0, 4, 4, 0]}
                      maxBarSize={18}
                      background={{ fill: 'transparent' }}
                      onClick={(row) => {
                        const today = statsCalendarNow();
                        openRankUser(row, [today.startOf('day'), today.endOf('day')]);
                      }}
                    >
                      <LabelList dataKey="amount" position="right" fill="var(--muted-foreground)" fontSize={12} formatter={(v) => money(Number(v))} />
                    </Bar>
                  </BarChart>
                </ChartFrame>
              )}
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.monthly_spend', '月平台消费前 10')}
              desc={`${rankMonth.format('YYYY-MM')} · ${t('user_analytics.click_model_usage', '点击用户查看模型消费')}`}
              loading={monthLoading}
            >
              {data.monthly_consumption_rank.length === 0 ? <EmptyHint text={empty} /> : (
                <ChartFrame className="cursor-pointer">
                  <BarChart data={data.monthly_consumption_rank} layout="vertical" margin={{ left: 8, right: 84, top: 4, bottom: 4 }} accessibilityLayer={false}>
                    <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                    <XAxis type="number" tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={(v: number) => formatMoney(v, currencySymbol)} />
                    <YAxis type="category" dataKey="name" width={112} interval={0} tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={shortName} />
                    <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="name" formatValue={money} />} />
                    <Bar
                      dataKey="amount"
                      fill="var(--chart-5)"
                      radius={[0, 4, 4, 0]}
                      maxBarSize={18}
                      background={{ fill: 'transparent' }}
                      onClick={(row) => openRankUser(row, [rankMonth.startOf('month'), rankMonth.endOf('month')])}
                    >
                      <LabelList dataKey="amount" position="right" fill="var(--muted-foreground)" fontSize={12} formatter={(v) => money(Number(v))} />
                    </Bar>
                  </BarChart>
                </ChartFrame>
              )}
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.monthly_recharge', '月充值金额前 10')}
              desc={rankMonth.format('YYYY-MM')}
              loading={monthLoading}
            >
              {data.monthly_recharge_rank.length === 0 ? <EmptyHint text={empty} /> : (
                <ChartFrame>
                  <BarChart data={data.monthly_recharge_rank} layout="vertical" margin={{ left: 8, right: 84, top: 4, bottom: 4 }} accessibilityLayer={false}>
                    <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                    <XAxis type="number" tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={(v: number) => formatMoney(v, currencySymbol)} />
                    <YAxis type="category" dataKey="name" width={112} interval={0} tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={shortName} />
                    <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="name" formatValue={money} />} />
                    <Bar dataKey="amount" fill="var(--chart-4)" radius={[0, 4, 4, 0]} maxBarSize={18}>
                      <LabelList dataKey="amount" position="right" fill="var(--muted-foreground)" fontSize={12} formatter={(v) => money(Number(v))} />
                    </Bar>
                  </BarChart>
                </ChartFrame>
              )}
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.total_recharge', '充值总和排行')}
              desc={`${t('user_analytics.total_recharge_desc', '累计充值金额前 10 名')} · ${t('user_analytics.click_model_usage', '点击用户查看模型消费')}`}
            >
              {data.total_recharge_rank.length === 0 ? <EmptyHint text={empty} /> : (
                <ChartFrame className="cursor-pointer">
                  <BarChart data={data.total_recharge_rank} layout="vertical" margin={{ left: 8, right: 84, top: 4, bottom: 4 }} accessibilityLayer={false}>
                    <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                    <XAxis type="number" tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={(v: number) => formatMoney(v, currencySymbol)} />
                    <YAxis type="category" dataKey="name" width={112} interval={0} tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={shortName} />
                    <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="name" formatValue={money} />} />
                    <Bar
                      dataKey="amount"
                      fill="var(--chart-2)"
                      radius={[0, 4, 4, 0]}
                      maxBarSize={18}
                      background={{ fill: 'transparent' }}
                      onClick={(row) => openRankUser(row, [rankMonth.startOf('month'), rankMonth.endOf('month')])}
                    >
                      <LabelList dataKey="amount" position="right" fill="var(--muted-foreground)" fontSize={12} formatter={(v) => money(Number(v))} />
                    </Bar>
                  </BarChart>
                </ChartFrame>
              )}
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.model_spend', '模型消费排行')}
              desc={`${modelDescMap[modelRange]} · ${t('user_analytics.click_model_customers', '点击模型查看前 20 客户')}`}
              loading={modelLoading || (modelRange === 'month' && monthLoading)}
              extra={
                <Select<ModelRange>
                  size="small"
                  value={modelRange}
                  onChange={(val) => void handleModelRangeChange(val)}
                  popupMatchSelectWidth={false}
                  options={[
                    { value: 'month', label: t('user_analytics.range_monthly', '按月') },
                    { value: 'today', label: t('user_analytics.range_today', '今日') },
                    { value: '30d', label: t('user_analytics.range_30d', '最近30天') },
                    { value: 'all', label: t('user_analytics.range_all', '累计') },
                  ]}
                />
              }
            >
              {data.model_consumption_rank.length === 0 ? <EmptyHint text={empty} /> : (
                <ChartFrame className="cursor-pointer">
                  <BarChart data={data.model_consumption_rank} layout="vertical" margin={{ left: 8, right: 84, top: 4, bottom: 4 }} accessibilityLayer={false}>
                    <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                    <XAxis type="number" tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={(v: number) => formatMoney(v, currencySymbol)} />
                    <YAxis type="category" dataKey="name" width={132} interval={0} tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={shortModelName} />
                    <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="name" formatValue={money} />} />
                    <Bar
                      dataKey="amount"
                      fill="var(--chart-1)"
                      radius={[0, 4, 4, 0]}
                      maxBarSize={18}
                      background={{ fill: 'transparent' }}
                      onClick={(row) => openModelCustomers(row, modelRange)}
                    >
                      <LabelList dataKey="amount" position="right" fill="var(--muted-foreground)" fontSize={12} formatter={(v) => money(Number(v))} />
                    </Bar>
                  </BarChart>
                </ChartFrame>
              )}
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.model_user_rank', '模型使用人数排行榜')}
              desc={`${modelUserDescMap[modelUserRange]} · ${t('user_analytics.click_model_customers', '点击模型查看前 20 客户')}`}
              loading={modelUserLoading}
              extra={
                <Select<ModelUserRange>
                  size="small"
                  value={modelUserRange}
                  onChange={(val) => void handleModelUserRangeChange(val)}
                  popupMatchSelectWidth={false}
                  options={[
                    { value: '3d', label: t('user_analytics.range_3d', '最近3天') },
                    { value: 'today', label: t('user_analytics.range_today_short', '今天') },
                    { value: '7d', label: t('user_analytics.range_7d', '7天') },
                    { value: '30d', label: t('user_analytics.range_30d_short', '30天') },
                  ]}
                />
              }
            >
              {data.model_user_rank.length === 0 ? <EmptyHint text={empty} /> : (
                <ChartFrame className="cursor-pointer">
                  <BarChart data={data.model_user_rank} layout="vertical" margin={{ left: 8, right: 84, top: 4, bottom: 4 }} accessibilityLayer={false}>
                    <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                    <XAxis type="number" allowDecimals={false} tickLine={false} axisLine={false} tick={AXIS_TICK} />
                    <YAxis type="category" dataKey="name" width={132} interval={0} tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={shortModelName} />
                    <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="name" formatValue={people} />} />
                    <Bar
                      dataKey="amount"
                      fill="var(--chart-2)"
                      radius={[0, 4, 4, 0]}
                      maxBarSize={18}
                      background={{ fill: 'transparent' }}
                      onClick={(row) => openModelCustomers(row, modelUserRange)}
                    >
                      <LabelList dataKey="amount" position="right" fill="var(--muted-foreground)" fontSize={12} formatter={(v) => people(Number(v))} />
                    </Bar>
                  </BarChart>
                </ChartFrame>
              )}
            </AnalyticsCard>
          </Col>

          <Col xs={24} md={12} xl={8}>
            <AnalyticsCard
              title={t('user_analytics.referral_rank', '推荐人关联用户数排行榜')}
              desc={referralDescMap[referralRange]}
              loading={referralLoading || (referralRange === 'month' && monthLoading)}
              extra={
                <Select<ModelRange>
                  size="small"
                  value={referralRange}
                  onChange={(val) => void handleReferralRangeChange(val)}
                  popupMatchSelectWidth={false}
                  options={[
                    { value: 'all', label: t('user_analytics.range_all', '累计') },
                    { value: 'month', label: t('user_analytics.range_monthly', '按月') },
                    { value: '30d', label: t('user_analytics.range_30d', '最近30天') },
                    { value: 'today', label: t('user_analytics.range_today', '今日') },
                  ]}
                />
              }
            >
              {data.referral_user_rank.length === 0 ? <EmptyHint text={empty} /> : (
                <ChartFrame>
                  <BarChart data={data.referral_user_rank} layout="vertical" margin={{ left: 8, right: 84, top: 4, bottom: 4 }} accessibilityLayer={false}>
                    <CartesianGrid horizontal={false} stroke="var(--border-custom)" />
                    <XAxis type="number" allowDecimals={false} tickLine={false} axisLine={false} tick={AXIS_TICK} />
                    <YAxis type="category" dataKey="name" width={112} interval={0} tickLine={false} axisLine={false} tick={AXIS_TICK} tickFormatter={shortName} />
                    <Tooltip cursor={false} content={(props) => <ChartTooltip active={props.active} payload={props.payload as never} label={props.label} titleKey="name" formatValue={people} />} />
                    <Bar dataKey="amount" fill="var(--chart-3)" radius={[0, 4, 4, 0]} maxBarSize={18}>
                      <LabelList dataKey="amount" position="right" fill="var(--muted-foreground)" fontSize={12} formatter={(v) => people(Number(v))} />
                    </Bar>
                  </BarChart>
                </ChartFrame>
              )}
            </AnalyticsCard>
          </Col>
        </Row>
      </Spin>
    </div>
  );
};

export default UserAnalytics;
