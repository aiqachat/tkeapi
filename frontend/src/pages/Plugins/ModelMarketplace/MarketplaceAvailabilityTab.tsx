/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useCallback } from 'react';
import {
  Switch,
  Typography,
  Divider,
  Button,
  InputNumber,
  Input,
  Select,
  Table,
  Tag,
  Space,
  Tooltip,
  message,
} from 'antd';
import {
  SaveOutlined,
  SyncOutlined,
  SearchOutlined,
  ReloadOutlined,
  ClockCircleOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { formatApiDateTime } from '../../../utils/timedisplay';
import { useThemeStore } from '../../../store/theme';
import {
  formatAvailabilityLatency,
  normalizeAvailabilityConfig,
  type AvailabilityOverrideMode,
  type AvailabilityStatus,
  type MarketplaceAvailabilityConfig,
} from './availabilityConfig';

const { Text } = Typography;

interface MarketplaceAvailabilityTabProps {
  config?: Partial<MarketplaceAvailabilityConfig>;
  onChange: (config: MarketplaceAvailabilityConfig) => void;
  onSave: () => void | Promise<void>;
  saving?: boolean;
  pluginName?: string;
}

interface AdminAvailabilityItem {
  id: number;
  mid: string;
  name: string;
  model_id: string;
  provider_name: string;
  type_name: string;
  has_active_channel: boolean;
  billing_invalid: boolean;
  total_count: number;
  success_count: number;
  success_rate: number | null;
  rate_limit_count: number;
  timeout_count: number;
  upstream_error_count: number;
  avg_latency_ms: number | null;
  auto_status: AvailabilityStatus;
  effective_status: AvailabilityStatus;
  reason: string;
  override_mode: AvailabilityOverrideMode;
}

interface AdminAvailabilitySummary {
  total: number;
  normal: number;
  busy: number;
  degraded: number;
  error: number;
  unavailable: number;
  forced_unavailable: number;
}

const MarketplaceAvailabilityTab: React.FC<MarketplaceAvailabilityTabProps> = ({
  config,
  onChange,
  onSave,
  saving,
  pluginName = 'model_marketplace',
}) => {
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';

  const [cfg, setCfg] = useState<MarketplaceAvailabilityConfig>(() =>
    normalizeAvailabilityConfig(config),
  );
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [updatingMid, setUpdatingMid] = useState<string | null>(null);

  const [items, setItems] = useState<AdminAvailabilityItem[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [keyword, setKeyword] = useState('');
  const [statusFilter, setStatusFilter] = useState('all');
  const [overrideFilter, setOverrideFilter] = useState('all');
  const [lastSyncAt, setLastSyncAt] = useState<string | null>(null);
  const [summary, setSummary] = useState<AdminAvailabilitySummary>({
    total: 0,
    normal: 0,
    busy: 0,
    degraded: 0,
    error: 0,
    unavailable: 0,
    forced_unavailable: 0,
  });

  useEffect(() => {
    if (config) {
      setCfg(normalizeAvailabilityConfig(config));
    }
  }, [config]);

  const fetchAvailabilityList = useCallback(
    async (
      targetPage = page,
      targetPageSize = pageSize,
      kw = keyword,
      st = statusFilter,
      ov = overrideFilter,
    ) => {
      try {
        setLoading(true);
        const res = await (request.get(`/plugins/${pluginName}/availability`, {
          params: {
            page: targetPage,
            page_size: targetPageSize,
            keyword: kw.trim() || undefined,
            status: st === 'all' ? undefined : st,
            override_mode: ov === 'all' ? undefined : ov,
          },
        }) as Promise<any>);
        if (res) {
          setItems(Array.isArray(res.items) ? res.items : []);
          setTotal(Number(res.total) || 0);
          setLastSyncAt(res.last_sync_at || null);
          if (res.summary) {
            setSummary({
              total: Number(res.summary.total) || 0,
              normal: Number(res.summary.normal) || 0,
              busy: Number(res.summary.busy) || 0,
              degraded: Number(res.summary.degraded) || 0,
              error: Number(res.summary.error) || 0,
              unavailable: Number(res.summary.unavailable) || 0,
              forced_unavailable: Number(res.summary.forced_unavailable) || 0,
            });
          }
        }
      } catch (e) {
        console.error('获取模型可用度监控数据失败', e);
      } finally {
        setLoading(false);
      }
    },
    [pluginName, page, pageSize, keyword, statusFilter, overrideFilter],
  );

  useEffect(() => {
    fetchAvailabilityList(1, pageSize, keyword, statusFilter, overrideFilter);
  }, []);

  const updateCfg = (patch: Partial<MarketplaceAvailabilityConfig>) => {
    const next = normalizeAvailabilityConfig({ ...cfg, ...patch });
    setCfg(next);
    onChange(next);
  };

  const handleTriggerRefresh = async (backfill24h: boolean) => {
    try {
      setRefreshing(true);
      const res = await (request.post(`/plugins/${pluginName}/availability/refresh`, {
        backfill_24h: backfill24h,
      }) as Promise<any>);
      const rows = Number(res?.bucket_rows) || 0;
      message.success(
        backfill24h
          ? `24 小时分时汇总回填完成（更新 ${rows} 个分桶）`
          : `增量汇总已刷新（更新 ${rows} 个分桶）`,
      );
      if (res?.refreshed_at) {
        setLastSyncAt(res.refreshed_at);
      }
      await fetchAvailabilityList(page, pageSize, keyword, statusFilter, overrideFilter);
    } catch (e) {
      console.error(e);
      message.error('刷新模型可用度汇总失败');
    } finally {
      setRefreshing(false);
    }
  };

  const handleSaveAndReload = async () => {
    await onSave();
    // 配置生效（如判定窗口或阈值调整）后刷新监控表，避免表头与表格数据口径不一致
    await fetchAvailabilityList(page, pageSize, keyword, statusFilter, overrideFilter);
  };

  const handleOverrideChange = async (mid: string, mode: AvailabilityOverrideMode) => {
    try {
      setUpdatingMid(mid);
      const res = await (request.post(`/plugins/${pluginName}/availability/override`, {
        mid,
        mode,
      }) as Promise<any>);
      const nextOverrides = { ...cfg.manual_overrides };
      if (mode === 'auto') {
        delete nextOverrides[mid];
      } else {
        nextOverrides[mid] = mode;
      }
      const nextCfg = normalizeAvailabilityConfig(
        res?.availability_config
          ? { ...cfg, ...res.availability_config }
          : { ...cfg, manual_overrides: nextOverrides },
      );
      setCfg(nextCfg);
      onChange(nextCfg);
      message.success('已更新人工状态覆盖');
      await fetchAvailabilityList(page, pageSize, keyword, statusFilter, overrideFilter);
    } catch (e) {
      console.error(e);
      message.error('更新人工覆盖状态失败');
    } finally {
      setUpdatingMid(null);
    }
  };

  const renderStatusTag = (status: AvailabilityStatus, reason?: string) => {
    switch (status) {
      case 'normal':
        return <Tag color="success">正常</Tag>;
      case 'busy':
        return <Tag color="warning">繁忙 · 429</Tag>;
      case 'degraded':
        return (
          <Tag color="gold">
            {reason === 'timeout' ? '波动 · 超时' : '波动'}
          </Tag>
        );
      case 'error':
        return (
          <Tag color="error">
            {reason === 'timeout'
              ? '异常 · 超时'
              : reason === 'rate_limit'
                ? '异常 · 429'
                : '异常'}
          </Tag>
        );
      case 'unavailable':
      default:
        return (
          <Tag color={reason === 'manual' ? 'error' : 'default'}>
            {reason === 'manual' ? '强制不可用' : '无可用渠道'}
          </Tag>
        );
    }
  };

  const panelBg = isLight ? '#f9fafb' : 'rgba(255,255,255,0.025)';
  const panelBorder = isLight ? '#e5e7eb' : 'rgba(255,255,255,0.08)';
  const subLabelColor = isLight ? '#4b5563' : 'rgba(255,255,255,0.65)';

  const columns = [
    {
      title: '模型',
      key: 'model',
      width: 240,
      render: (_: any, rec: AdminAvailabilityItem) => (
        <div style={{ minWidth: 0 }}>
          <div style={{ fontWeight: 500, fontSize: 13, lineHeight: 1.4 }}>{rec.name}</div>
          <div style={{ fontSize: 11.5, color: subLabelColor, fontFamily: 'monospace' }}>
            {rec.model_id} · {rec.mid}
          </div>
          {(rec.provider_name || rec.type_name) && (
            <div style={{ fontSize: 11.5, color: subLabelColor }}>
              {[rec.provider_name, rec.type_name].filter(Boolean).join(' / ')}
            </div>
          )}
        </div>
      ),
    },
    {
      title: '当前展示态',
      key: 'effective_status',
      width: 120,
      render: (_: any, rec: AdminAvailabilityItem) => (
        <Space vertical size={2}>
          {renderStatusTag(rec.effective_status, rec.reason)}
          {rec.override_mode !== 'auto' && rec.auto_status !== rec.effective_status && (
            <Text type="secondary" style={{ fontSize: 11 }}>
              自动判定：{rec.auto_status}
            </Text>
          )}
        </Space>
      ),
    },
    {
      title: `近 ${cfg.window_minutes}m 调用`,
      key: 'total_count',
      width: 110,
      render: (_: any, rec: AdminAvailabilityItem) => (
        <span style={{ fontSize: 12.5, fontVariantNumeric: 'tabular-nums' }}>
          {rec.total_count} 次
        </span>
      ),
    },
    {
      title: '成功率',
      key: 'success_rate',
      width: 96,
      render: (_: any, rec: AdminAvailabilityItem) =>
        rec.success_rate === null ? (
          <Text type="secondary" style={{ fontSize: 12 }}>
            -
          </Text>
        ) : (
          <Text
            style={{
              fontSize: 12.5,
              fontWeight: 500,
              fontVariantNumeric: 'tabular-nums',
              color:
                rec.success_rate >= cfg.healthy_min_rate
                  ? '#10b981'
                  : rec.success_rate < cfg.error_max_rate
                    ? '#ef4444'
                    : '#f59e0b',
            }}
          >
            {rec.success_rate.toFixed(1)}%
          </Text>
        ),
    },
    {
      title: '429 / 超时 / 异常',
      key: 'errors',
      width: 150,
      render: (_: any, rec: AdminAvailabilityItem) => (
        <Space size={6} style={{ fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>
          <Tooltip title="429 限流次数">
            <span style={{ color: rec.rate_limit_count > 0 ? '#f59e0b' : subLabelColor }}>
              429:{rec.rate_limit_count}
            </span>
          </Tooltip>
          <Tooltip title="408/504/524 超时次数">
            <span style={{ color: rec.timeout_count > 0 ? '#eab308' : subLabelColor }}>
              超时:{rec.timeout_count}
            </span>
          </Tooltip>
          <Tooltip title="其余 5xx 及上游 401/402 次数">
            <span style={{ color: rec.upstream_error_count > 0 ? '#ef4444' : subLabelColor }}>
              异常:{rec.upstream_error_count}
            </span>
          </Tooltip>
        </Space>
      ),
    },
    {
      title: '平均总耗时',
      key: 'avg_latency_ms',
      width: 105,
      render: (_: any, rec: AdminAvailabilityItem) => (
        <span style={{ fontSize: 12.5, fontVariantNumeric: 'tabular-nums' }}>
          {formatAvailabilityLatency(rec.avg_latency_ms) || '-'}
        </span>
      ),
    },
    {
      title: '人工干预',
      key: 'override_mode',
      width: 145,
      render: (_: any, rec: AdminAvailabilityItem) => (
        <Select
          size="small"
          value={rec.override_mode}
          loading={updatingMid === rec.mid}
          disabled={!rec.has_active_channel || rec.billing_invalid}
          style={{ width: 126 }}
          onChange={(val) => handleOverrideChange(rec.mid, val as AvailabilityOverrideMode)}
          options={[
            { label: '自动统计', value: 'auto' },
            { label: '强制可用', value: 'force_available' },
            { label: '强制不可用', value: 'force_unavailable' },
          ]}
        />
      ),
    },
  ];

  return (
    <div style={{ paddingBottom: 32 }}>
      {/* 顶部配置区 */}
      <div style={{ maxWidth: 920 }}>
        <div style={{ display: 'flex', alignItems: 'center', marginBottom: 16, flexWrap: 'wrap', gap: 8 }}>
          <Text strong style={{ width: 160, fontSize: 14 }}>
            开启模型可用度展示
          </Text>
          <Switch checked={cfg.enabled} onChange={(val) => updateCfg({ enabled: val })} />
          <Text type="secondary" style={{ marginLeft: 8, fontSize: 13 }}>
            默认关闭；开启后，后台每 60 秒按 5 分钟分桶增量汇总真实调用结果，并在用户端模型广场列表与详情页以克制方式展示当前模型可用性
          </Text>
        </div>

        <div
          style={{
            marginBottom: 18,
            padding: '14px 16px',
            borderRadius: 8,
            background: panelBg,
            border: `1px solid ${panelBorder}`,
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))',
            gap: '12px 20px',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
            <Text style={{ fontSize: 13 }}>列表卡片/行显示状态徽标</Text>
            <Switch
              size="small"
              checked={cfg.show_in_list}
              onChange={(val) => updateCfg({ show_in_list: val })}
            />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
            <Text style={{ fontSize: 13 }}>列表工具栏显示状态筛选</Text>
            <Switch
              size="small"
              checked={cfg.show_status_filter}
              onChange={(val) => updateCfg({ show_status_filter: val })}
            />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
            <Text style={{ fontSize: 13 }}>详情页定价表展示可用度图形</Text>
            <Switch
              size="small"
              checked={cfg.show_in_detail}
              onChange={(val) => updateCfg({ show_in_detail: val })}
            />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
            <Text style={{ fontSize: 13 }}>展示端到端平均总耗时</Text>
            <Switch
              size="small"
              checked={cfg.show_avg_latency}
              onChange={(val) => updateCfg({ show_avg_latency: val })}
            />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
            <Text style={{ fontSize: 13 }}>列表与详情展示分时图形条</Text>
            <Switch
              size="small"
              checked={cfg.show_history_bar}
              onChange={(val) => updateCfg({ show_history_bar: val })}
            />
          </div>
        </div>

        <div
          style={{
            marginBottom: 18,
            padding: '14px 16px',
            borderRadius: 8,
            background: panelBg,
            border: `1px solid ${panelBorder}`,
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
            gap: '12px 20px',
          }}
        >
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <Text style={{ fontSize: 12.5, color: subLabelColor }}>实时状态判定窗口</Text>
            <Select
              value={cfg.window_minutes}
              onChange={(val) => updateCfg({ window_minutes: val })}
              options={[
                { label: '最近 15 分钟', value: 15 },
                { label: '最近 30 分钟（默认）', value: 30 },
                { label: '最近 60 分钟', value: 60 },
              ]}
            />
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <Text style={{ fontSize: 12.5, color: subLabelColor }}>历史健康条跨度</Text>
            <Select
              value={cfg.history_hours}
              onChange={(val) => updateCfg({ history_hours: val })}
              options={[
                { label: '近 6 小时（6 格）', value: 6 },
                { label: '近 12 小时（12 格）', value: 12 },
                { label: '近 24 小时（24 格，默认）', value: 24 },
              ]}
            />
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <Text style={{ fontSize: 12.5, color: subLabelColor }}>
              最小样本门槛（低于此值默认展示正常）
            </Text>
            <InputNumber
              min={1}
              max={100}
              precision={0}
              value={cfg.min_samples}
              onChange={(v) => updateCfg({ min_samples: Number(v) || 5 })}
              suffix="次"
              style={{ width: '100%' }}
            />
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <Text style={{ fontSize: 12.5, color: subLabelColor }}>正常状态最低成功率</Text>
            <InputNumber
              min={50}
              max={99}
              precision={0}
              value={cfg.healthy_min_rate}
              onChange={(v) => updateCfg({ healthy_min_rate: Number(v) || 95 })}
              suffix="%"
              style={{ width: '100%' }}
            />
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <Text style={{ fontSize: 12.5, color: subLabelColor }}>异常状态最高成功率</Text>
            <InputNumber
              min={10}
              max={Math.max(10, cfg.healthy_min_rate - 1)}
              precision={0}
              value={cfg.error_max_rate}
              onChange={(v) => updateCfg({ error_max_rate: Number(v) || 70 })}
              suffix="%"
              style={{ width: '100%' }}
            />
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <Text style={{ fontSize: 12.5, color: subLabelColor }}>429 繁忙触发占比</Text>
            <InputNumber
              min={5}
              max={80}
              precision={0}
              value={cfg.rate_limit_busy_pct}
              onChange={(v) => updateCfg({ rate_limit_busy_pct: Number(v) || 15 })}
              suffix="%"
              style={{ width: '100%' }}
            />
          </div>
        </div>

        <Space size={10} wrap>
          <Button type="primary" icon={<SaveOutlined />} loading={saving} onClick={handleSaveAndReload}>
            保存配置
          </Button>
          <Button
            icon={<SyncOutlined spin={refreshing} />}
            loading={refreshing}
            onClick={() => handleTriggerRefresh(false)}
          >
            立即增量刷新
          </Button>
          <Button
            disabled={refreshing}
            onClick={() => handleTriggerRefresh(true)}
          >
            回填近 24 小时
          </Button>
          {lastSyncAt && (
            <Text type="secondary" style={{ fontSize: 12.5, marginLeft: 4 }}>
              <ClockCircleOutlined style={{ marginRight: 4 }} />
              上次汇总：{formatApiDateTime(lastSyncAt)}
            </Text>
          )}
        </Space>
      </div>

      <Divider style={{ margin: '22px 0 18px' }} />

      {/* 底部实时监控与人工三态干预表 */}
      <div style={{ marginBottom: 14, display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
        <Space size={8} wrap>
          <Tag>全部 {summary.total}</Tag>
          <Tag color="success">正常 {summary.normal}</Tag>
          <Tag color="warning">繁忙 {summary.busy}</Tag>
          <Tag color="gold">波动 {summary.degraded}</Tag>
          <Tag color="error">异常 {summary.error}</Tag>
          {summary.forced_unavailable > 0 && (
            <Tag color="magenta">人工不可用 {summary.forced_unavailable}</Tag>
          )}
        </Space>

        <Space size={8} wrap>
          <Input
            placeholder="搜索模型名称 / ID / MID"
            prefix={<SearchOutlined />}
            allowClear
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            onPressEnter={() => {
              setPage(1);
              fetchAvailabilityList(1, pageSize, keyword, statusFilter, overrideFilter);
            }}
            style={{ width: 220 }}
          />
          <Select
            value={statusFilter}
            style={{ width: 124 }}
            onChange={(val) => {
              setStatusFilter(val);
              setPage(1);
              fetchAvailabilityList(1, pageSize, keyword, val, overrideFilter);
            }}
            options={[
              { label: '全部状态', value: 'all' },
              { label: '正常', value: 'normal' },
              { label: '繁忙', value: 'busy' },
              { label: '波动', value: 'degraded' },
              { label: '异常', value: 'error' },
              { label: '不可用', value: 'unavailable' },
            ]}
          />
          <Select
            value={overrideFilter}
            style={{ width: 132 }}
            onChange={(val) => {
              setOverrideFilter(val);
              setPage(1);
              fetchAvailabilityList(1, pageSize, keyword, statusFilter, val);
            }}
            options={[
              { label: '全部干预态', value: 'all' },
              { label: '自动统计', value: 'auto' },
              { label: '强制可用', value: 'force_available' },
              { label: '强制不可用', value: 'force_unavailable' },
            ]}
          />
          <Button
            icon={<ReloadOutlined />}
            loading={loading}
            onClick={() => fetchAvailabilityList(page, pageSize, keyword, statusFilter, overrideFilter)}
          >
            刷新
          </Button>
        </Space>
      </div>

      <Table<AdminAvailabilityItem>
        rowKey={(rec) => rec.mid || String(rec.id)}
        loading={loading}
        dataSource={items}
        columns={columns}
        size="small"
        scroll={{ x: 960 }}
        pagination={{
          current: page,
          pageSize,
          total,
          showSizeChanger: true,
          showTotal: (t) => `共 ${t} 个上架模型`,
          onChange: (p, ps) => {
            setPage(p);
            setPageSize(ps);
            fetchAvailabilityList(p, ps, keyword, statusFilter, overrideFilter);
          },
        }}
      />
    </div>
  );
};

export default MarketplaceAvailabilityTab;
