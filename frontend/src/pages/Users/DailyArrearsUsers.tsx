/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import { Button, Card, Col, DatePicker, Row, Space, Spin, Table, Tag, Tooltip, Typography } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { ArrowLeftOutlined, BarChartOutlined, ReloadOutlined, UserOutlined } from '@ant-design/icons';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import dayjs, { type Dayjs } from 'dayjs';
import useSettingsStore from '../../store/settings';
import { statsCalendarNow } from '../../utils/dateRangeParams';
import { adminRequest as request } from '../../utils/request';

const { Title, Text } = Typography;

interface ArrearsUserItem {
  user_id: string;
  name: string;
  username: string;
  uid: string;
  remark: string;
  day_end_arrears: number;
  day_end_balance: number;
  day_end_credit_limit: number;
  current_arrears: number;
  current_balance: number;
  current_credit_limit: number;
  still_in_arrears: boolean;
}

interface DailyArrearsUsersResponse {
  date: string;
  min_date: string;
  max_date: string;
  total_users: number;
  still_in_arrears_users: number;
  total_day_end_arrears: number;
  total_current_arrears: number;
  users: ArrearsUserItem[];
}

function parseDateParam(raw: string | null): Dayjs {
  if (raw && /^\d{4}-\d{2}-\d{2}$/.test(raw)) {
    const parsed = dayjs(raw);
    if (parsed.isValid()) return parsed.startOf('day');
  }
  return statsCalendarNow().startOf('day');
}

const DailyArrearsUsers: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '￥';
  const adminPath = settings?.site?.admin_path || localStorage.getItem('tokensbyte_admin_path') || 'admin1688';

  const dateValue = useMemo(() => parseDateParam(searchParams.get('date')), [searchParams]);
  const dateStr = dateValue.format('YYYY-MM-DD');

  const [data, setData] = useState<DailyArrearsUsersResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [reloadToken, setReloadToken] = useState(0);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      setLoading(true);
      try {
        const res = (await request.get('/users/analytics/arrears-users', {
          params: { date: dateStr },
        })) as DailyArrearsUsersResponse;
        if (!cancelled) {
          setData(res || null);
        }
      } catch (error) {
        console.error('Failed to fetch daily arrears users:', error);
        if (!cancelled) setData(null);
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [dateStr, reloadToken]);

  const money = (n: number) => {
    const v = Number(n) || 0;
    const sign = v < 0 ? '-' : '';
    return `${sign}${currencySymbol}${Math.abs(v).toLocaleString('zh-CN', {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    })}`;
  };

  const minBound = useMemo(() => {
    if (data?.min_date) return dayjs(data.min_date).startOf('day');
    return statsCalendarNow().startOf('day').subtract(29, 'day');
  }, [data?.min_date]);

  const maxBound = useMemo(() => {
    if (data?.max_date) return dayjs(data.max_date).startOf('day');
    return statsCalendarNow().startOf('day');
  }, [data?.max_date]);

  const updateDate = (next: Dayjs) => {
    const nextParams = new URLSearchParams(searchParams);
    nextParams.set('date', next.format('YYYY-MM-DD'));
    setSearchParams(nextParams, { replace: true });
  };

  const openCustomerUsage = (item: ArrearsUserItem) => {
    if (!item.user_id) return;
    const params = new URLSearchParams({
      user_id: item.user_id,
      start: dateStr,
      end: dateStr,
    });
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

  const users = data?.users || [];
  const totalUsers = data?.total_users || 0;
  const stillCount = data?.still_in_arrears_users || 0;
  const settledCount = Math.max(0, totalUsers - stillCount);

  const columns: ColumnsType<ArrearsUserItem> = [
    {
      title: t('user_analytics.customer_col', '客户'),
      key: 'customer',
      minWidth: 210,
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
      title: t('user_analytics.day_end_arrears_col', '当日欠费金额'),
      dataIndex: 'day_end_arrears',
      key: 'day_end_arrears',
      width: 170,
      align: 'right',
      render: (value: number, record) => (
        <div>
          <span style={{ fontWeight: 600, color: '#ff4d4f', fontVariantNumeric: 'tabular-nums' }}>
            {money(value)}
          </span>
          <div style={{ fontSize: 11, color: 'var(--muted-foreground)', fontVariantNumeric: 'tabular-nums' }}>
            {t('user_analytics.day_end_wallet_hint', '余额')} {money(record.day_end_balance)}
            {record.day_end_credit_limit > 0
              ? ` / ${t('user_analytics.credit_short', '信控')} ${money(record.day_end_credit_limit)}`
              : ''}
          </div>
        </div>
      ),
    },
    {
      title: t('user_analytics.current_arrears_col', '当前欠费金额'),
      dataIndex: 'current_arrears',
      key: 'current_arrears',
      width: 150,
      align: 'right',
      render: (value: number, record) =>
        record.still_in_arrears ? (
          <span style={{ fontWeight: 600, color: '#ff4d4f', fontVariantNumeric: 'tabular-nums' }}>
            {money(value)}
          </span>
        ) : (
          <Text type="secondary" style={{ fontVariantNumeric: 'tabular-nums' }}>
            {money(0)}
          </Text>
        ),
    },
    {
      title: t('user_analytics.current_balance_col', '当前余额'),
      dataIndex: 'current_balance',
      key: 'current_balance',
      width: 140,
      align: 'right',
      render: (value: number) => (
        <span style={{ fontVariantNumeric: 'tabular-nums', color: value < 0 ? '#ff4d4f' : undefined }}>
          {money(value)}
        </span>
      ),
    },
    {
      title: t('user_analytics.current_credit_col', '信控额度'),
      dataIndex: 'current_credit_limit',
      key: 'current_credit_limit',
      width: 130,
      align: 'right',
      render: (value: number) => (
        <span style={{ fontVariantNumeric: 'tabular-nums' }}>{money(value)}</span>
      ),
    },
    {
      title: t('user_analytics.arrears_status_col', '当前状态'),
      dataIndex: 'still_in_arrears',
      key: 'still_in_arrears',
      width: 110,
      align: 'center',
      render: (still: boolean) =>
        still ? (
          <Tag color="error">{t('user_analytics.status_in_arrears', '仍欠费')}</Tag>
        ) : (
          <Tag color="success">{t('user_analytics.status_settled', '已结清')}</Tag>
        ),
    },
    {
      title: t('common.actions', '操作'),
      key: 'action',
      width: 100,
      align: 'center',
      render: (_value, record) => (
        <Space size={2}>
          <Tooltip title={t('user_analytics.view_day_model_usage', '查看当日模型消费')}>
            <Button
              type="text"
              size="small"
              icon={<BarChartOutlined />}
              onClick={() => openCustomerUsage(record)}
            />
          </Tooltip>
          <Tooltip title={t('user_analytics.view_user_detail', '查看客户详情')}>
            <Button
              type="text"
              size="small"
              icon={<UserOutlined />}
              onClick={() => navigate(`/${adminPath}/users/edit/${encodeURIComponent(record.user_id)}`)}
            />
          </Tooltip>
        </Space>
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
          <DatePicker
            value={dateValue}
            allowClear={false}
            inputReadOnly
            disabledDate={(current) =>
              !!current && (current.isBefore(minBound, 'day') || current.isAfter(maxBound, 'day'))
            }
            onChange={(val) => {
              if (val) updateDate(val.startOf('day'));
            }}
          />
          <Button icon={<ReloadOutlined />} onClick={() => setReloadToken((n) => n + 1)}>
            {t('common.refresh', '刷新')}
          </Button>
        </div>
      </div>

      <Spin spinning={loading}>
        <div className="mb-4">
          <Title level={4} style={{ margin: 0 }}>
            {dateStr} {t('user_analytics.daily_arrears_page_title', '新增欠费用户')}
          </Title>
          <Text type="secondary">
            {t(
              'user_analytics.daily_arrears_page_desc',
              '当天结束时由未欠费转入欠费的用户列表与欠费金额（现金余额 + 信控额度 < 0）',
            )}
          </Text>
        </div>

        <Row gutter={[16, 16]} className="mb-4">
          <Col xs={12} md={6}>
            <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.arrears_new_users_count', '当日新增欠费人数')}
              </Text>
              <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, fontVariantNumeric: 'tabular-nums' }}>
                {totalUsers.toLocaleString('zh-CN')}
              </div>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.still_in_arrears_hint', {
                  count: stillCount,
                  defaultValue: `当前仍欠费 ${stillCount} 人`,
                })}
              </Text>
            </Card>
          </Col>
          <Col xs={12} md={6}>
            <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.day_end_arrears_total', '当日日终欠费合计')}
              </Text>
              <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, color: '#ff4d4f', fontVariantNumeric: 'tabular-nums' }}>
                {money(data?.total_day_end_arrears || 0)}
              </div>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.day_end_snapshot_hint', '截至当日 24:00 欠费口径')}
              </Text>
            </Card>
          </Col>
          <Col xs={12} md={6}>
            <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.current_arrears_total', '当前仍欠费合计')}
              </Text>
              <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, color: (data?.total_current_arrears || 0) > 0 ? '#ff4d4f' : undefined, fontVariantNumeric: 'tabular-nums' }}>
                {money(data?.total_current_arrears || 0)}
              </div>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.current_snapshot_hint', '上述用户当前实时欠费合计')}
              </Text>
            </Card>
          </Col>
          <Col xs={12} md={6}>
            <Card variant="borderless" style={{ borderRadius: 12 }} styles={{ body: { padding: '14px 16px' } }}>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.settled_users_count', '已结清人数')}
              </Text>
              <div style={{ fontSize: 22, fontWeight: 600, marginTop: 4, fontVariantNumeric: 'tabular-nums' }}>
                {settledCount.toLocaleString('zh-CN')}
              </div>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('user_analytics.settled_hint', '后续已充值或调额脱欠')}
              </Text>
            </Card>
          </Col>
        </Row>

        <Card
          variant="borderless"
          style={{ borderRadius: 12 }}
          styles={{ body: { padding: '16px 16px 8px' } }}
        >
          <div className="mb-3 flex items-center justify-between gap-2">
            <div style={{ fontSize: 14, fontWeight: 500 }}>
              {t('user_analytics.arrears_users_table_title', '欠费用户明细')}
            </div>
            <Text type="secondary" style={{ fontSize: 12 }}>
              {t('user_analytics.people', { count: totalUsers, defaultValue: `${totalUsers} 人` })}
            </Text>
          </div>
          <Table<ArrearsUserItem>
            rowKey="user_id"
            columns={columns}
            dataSource={users}
            pagination={false}
            size="middle"
            scroll={{ x: 920 }}
            locale={{ emptyText: t('user_analytics.empty', '暂无数据') }}
          />
        </Card>
      </Spin>
    </div>
  );
};

export default DailyArrearsUsers;
