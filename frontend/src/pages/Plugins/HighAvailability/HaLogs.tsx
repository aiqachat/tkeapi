/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState, useCallback } from 'react';
import {
  Table,
  Input,
  Button,
  Space,
  Tag,
  Typography,
  App,
  DatePicker,
  Tooltip,
  Select,
  theme,
} from 'antd';
import {
  ReloadOutlined,
  SearchOutlined,
  CopyOutlined,
  CheckOutlined,
  ClockCircleOutlined,
} from '@ant-design/icons';
import type { ColumnsType, TableProps } from 'antd/es/table';
import dayjs from 'dayjs';
import { adminRequest as request } from '../../../utils/request';
import { formatApiDateTime } from '../../../utils/timedisplay';
import { useThemeStore } from '../../../store/theme';
import { copyToClipboard } from '../../../utils/clipboard';
import PluginLogRetentionCard from '../components/PluginLogRetentionCard';
import { logListPagination, useListPager } from '../../../components/ListPagination';

const { Text } = Typography;
const ASSET_DISABLE_CODE = '域名白名单关渠';

const ACTION_TYPE_OPTIONS = [
  { value: '视觉', label: '视觉 (图/视/媒体)' },
  { value: '图片', label: '图片' },
  { value: '视频', label: '视频' },
  { value: '媒体工具', label: '媒体工具' },
  { value: '聊天', label: '聊天' },
  { value: '音频', label: '音频' },
  { value: '向量', label: '向量' },
  { value: '排序', label: '排序' },
  { value: '其它', label: '其它' },
];

const ACTION_TAG_COLORS: Record<string, string> = {
  图片: 'magenta',
  视频: 'purple',
  媒体工具: 'geekblue',
  聊天: 'blue',
  音频: 'cyan',
  向量: 'gold',
  排序: 'lime',
  其它: 'default',
};

const RESULT_OPTIONS = [
  { value: 0, label: '仅失败' },
  { value: 1, label: '仅成功' },
];

const RETRY_MODE_OPTIONS = [
  { value: 'retried', label: '发生切渠 (≥2次)' },
  { value: 'single', label: '单次直出 (1次)' },
];

const STATUS_CODE_OPTIONS = [200, 400, 404, 429, 500, 502, 503].map((code) => ({
  value: code,
  label: String(code),
}));

const DATE_PRESETS: { label: string; value: () => [dayjs.Dayjs, dayjs.Dayjs] }[] = [
  { label: '今日', value: () => [dayjs().startOf('day'), dayjs().endOf('day')] },
  { label: '近3天', value: () => [dayjs().subtract(2, 'day').startOf('day'), dayjs().endOf('day')] },
  { label: '近7天', value: () => [dayjs().subtract(6, 'day').startOf('day'), dayjs().endOf('day')] },
  { label: '近30天', value: () => [dayjs().subtract(29, 'day').startOf('day'), dayjs().endOf('day')] },
];

interface HaLogFilters {
  keyword: string;
  attemptKeyword: string;
  actionType?: string;
  finalOk?: number;
  retryMode?: string;
  groupAid?: string;
  statusCode?: number;
  dateRange: [dayjs.Dayjs | null, dayjs.Dayjs | null];
}

const defaultFilters = (): HaLogFilters => ({
  keyword: '',
  attemptKeyword: '',
  dateRange: [dayjs().startOf('day'), dayjs().endOf('day')],
});

interface HaPool {
  bind: number;
  live: number;
  off?: number;
  melt?: number;
  demote?: number;
  quota?: number;
  rpm?: number;
  excl?: number;
  gone?: number;
  wait_ms?: number;
}

interface HaAttempt {
  n: number;
  yid?: string;
  name?: string;
  status: number;
  /** 上游业务错误码（如 MissingParameter）；n=0 时为未调度状态短标签 */
  code?: string;
  error?: string;
  url?: string;
  ms: number;
  wait_ms?: number;
  ok: number;
  /** 停切原因（写在末次 snap） */
  end?: string;
  /** 选该次子渠时的池快照 */
  pool?: HaPool;
}

function formatHaPool(p?: HaPool): string | null {
  if (!p) return null;
  const why = [
    p.demote && `软降级${p.demote}`,
    p.melt && `硬熔断${p.melt}`,
    p.rpm && `RPM限流${p.rpm}`,
    p.off && `禁用${p.off}`,
    p.quota && `额度${p.quota}`,
    p.excl && `本轮已排除${p.excl}`,
    p.gone && `库中缺失${p.gone}`,
  ].filter(Boolean);
  const filtered = Math.max(0, p.bind - (p.live || 0));
  const head = `绑定 ${p.bind} · 可调度 ${p.live} · 过滤 ${filtered}`;
  return why.length ? `${head}（${why.join(' · ')}）` : head;
}

interface HaLog {
  log_id: number;
  biz_log_id?: string;
  group_aid?: string;
  action_type?: string;
  attempt_count: number;
  final_ok: number;
  final_status_code: number;
  attempts: HaAttempt[];
  created_at: string;
  user_uid?: string;
  user_nickname?: string;
  channel_name?: string;
  model?: string;
  status_code?: number;
}

interface HaGroupOption {
  group_aid: string;
  name: string;
}

/** 紧凑复制标签组件 */
const CopyTag: React.FC<{
  text: string;
  label?: React.ReactNode;
  title?: string;
  style?: React.CSSProperties;
}> = ({ text, label, title, style }) => {
  const [copied, setCopied] = useState(false);

  const handleCopy = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!text) return;
    const ok = await copyToClipboard(text);
    if (ok) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    }
  };

  if (!text) return <span style={{ opacity: 0.4 }}>-</span>;

  return (
    <Tooltip title={copied ? '已复制' : (title || `点击复制: ${text}`)}>
      <span
        onClick={handleCopy}
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 4,
          cursor: 'pointer',
          fontFamily: 'SFMono-Regular, Consolas, "Liberation Mono", Menlo, monospace',
          fontSize: 12,
          padding: '1px 6px',
          borderRadius: 4,
          background: 'rgba(128, 128, 128, 0.08)',
          border: '1px solid rgba(128, 128, 128, 0.2)',
          transition: 'all 0.15s ease',
          ...style,
        }}
      >
        <span>{label ?? text}</span>
        {copied ? (
          <CheckOutlined style={{ fontSize: 11, color: '#52c41a', flexShrink: 0 }} />
        ) : (
          <CopyOutlined style={{ fontSize: 11, opacity: 0.5, flexShrink: 0 }} />
        )}
      </span>
    </Tooltip>
  );
};

const HaLogs: React.FC = () => {
  const { message } = App.useApp();
  const { token } = theme.useToken();
  const { themeMode } = useThemeStore();
  const isDark = themeMode === 'dark';

  const [logs, setLogs] = useState<HaLog[]>([]);
  const [haGroups, setHaGroups] = useState<HaGroupOption[]>([]);
  const [loading, setLoading] = useState(false);
  const [total, setTotal] = useState(0);
  const { page, pageSize, setPage, setPageSize } = useListPager();
  const [filters, setFilters] = useState<HaLogFilters>(defaultFilters);
  const [sortBy, setSortBy] = useState<string | undefined>(undefined);
  const [sortOrder, setSortOrder] = useState<'asc' | 'desc'>('desc');

  const fetchLogs = useCallback(
    async (opt?: {
      p?: number;
      size?: number;
      filters?: HaLogFilters;
      sb?: string;
      so?: 'asc' | 'desc';
      includeGroups?: boolean;
    }) => {
      const p = opt?.p ?? page;
      const size = opt?.size ?? pageSize;
      const f = opt?.filters ?? filters;
      const sb = opt && 'sb' in opt ? opt.sb : sortBy;
      const so = opt?.so ?? sortOrder;

      try {
        setLoading(true);
        const res = (await request.get('/plugins/high_availability_channel/ha-logs', {
          params: {
            page: p,
            page_size: size,
            keyword: f.keyword.trim() || undefined,
            attempt_keyword: f.attemptKeyword.trim() || undefined,
            action_type: f.actionType || undefined,
            final_ok: f.finalOk,
            retry_mode: f.retryMode || undefined,
            group_aid: f.groupAid || undefined,
            status_code: f.statusCode,
            date_from: f.dateRange[0] ? f.dateRange[0].format('YYYY-MM-DD') : undefined,
            date_to: f.dateRange[1] ? f.dateRange[1].format('YYYY-MM-DD') : undefined,
            sort_by: sb,
            sort_order: so,
            include_groups: opt?.includeGroups ? 1 : undefined,
          },
        })) as {
          logs?: HaLog[];
          total?: number;
          page?: number;
          page_size?: number;
          groups?: HaGroupOption[];
        };
        setLogs(res?.logs || []);
        setTotal(res?.total || 0);
        setPage(res?.page || p);
        setPageSize(res?.page_size || size);
        if (Array.isArray(res?.groups)) {
          setHaGroups(res.groups);
        }
      } catch (e: any) {
        message.error(e?.message || '加载高可用日志失败');
      } finally {
        setLoading(false);
      }
    },
    [page, pageSize, filters, sortBy, sortOrder, message]
  );

  useEffect(() => {
    fetchLogs({ p: 1, so: 'desc', includeGroups: true });
  }, []);

  const applyFilter = (patch: Partial<HaLogFilters>) => {
    const next = { ...filters, ...patch };
    setFilters(next);
    fetchLogs({ p: 1, filters: next });
  };

  const handleSearch = () => {
    fetchLogs({ p: 1 });
  };

  const handleReset = () => {
    const next = defaultFilters();
    setFilters(next);
    fetchLogs({ p: 1, filters: next });
  };

  const handleTableChange: TableProps<HaLog>['onChange'] = (pag, _filters, sorter, extra) => {
    const s = Array.isArray(sorter) ? sorter[0] : sorter;
    const sb = s?.order ? (s.field as string) : undefined;
    const so: 'asc' | 'desc' = s?.order === 'ascend' ? 'asc' : 'desc';
    const nextSize = pag.pageSize ?? pageSize;
    const nextPage = extra.action === 'sort' ? 1 : (pag.current ?? 1);
    setSortBy(sb);
    setSortOrder(so);
    fetchLogs({ p: nextPage, size: nextSize, sb, so });
  };

  const columns: ColumnsType<HaLog> = [
    {
      title: '时间',
      dataIndex: 'created_at',
      width: 175,
      render: (v: string) => (
        <span
          style={{
            fontFamily: 'SFMono-Regular, Consolas, monospace',
            fontSize: 12,
            whiteSpace: 'nowrap',
          }}
        >
          {formatApiDateTime(v)}
        </span>
      ),
    },
    {
      title: '类型',
      dataIndex: 'action_type',
      width: 86,
      render: (t?: string) =>
        t ? (
          <Tag color={ACTION_TAG_COLORS[t] || 'default'} style={{ margin: 0, fontSize: 12 }}>
            {t}
          </Tag>
        ) : (
          <span style={{ opacity: 0.4 }}>-</span>
        ),
    },
    {
      title: '结果',
      width: 90,
      render: (_: unknown, r: HaLog) => {
        const isOk = Boolean(
          r.final_ok === 1 || (r.status_code && r.status_code >= 200 && r.status_code < 300)
        );
        const code = r.final_status_code || r.status_code || (isOk ? 200 : 500);
        return (
          <Tag
            color={isOk ? 'success' : 'error'}
            style={{ margin: 0, fontWeight: 600, fontSize: 12 }}
          >
            {code} {isOk ? '成功' : '失败'}
          </Tag>
        );
      },
    },
    {
      title: (
        <Tooltip title="本请求实际打到的子渠次数，不是规则里的「最大尝试」；展开可看停切原因">
          实际尝试
        </Tooltip>
      ),
      dataIndex: 'attempt_count',
      width: 95,
      sorter: true,
      render: (count: number, r: HaLog) => {
        const c = count || 1;
        const attempts = Array.isArray(r.attempts) ? r.attempts : [];
        const lastReal = [...attempts].reverse().find((a) => a.n > 0) || attempts[attempts.length - 1];
        const stop = lastReal?.end;
        const stopPrefix = lastReal?.code === ASSET_DISABLE_CODE ? '策略' : '停因';
        const poolTip = formatHaPool(lastReal?.pool);
        const tip = [
          stop ? `实际 ${c} 次 · ${stopPrefix}：${stop}` : `实际尝试 ${c} 次（非配置上限）`,
          poolTip,
        ]
          .filter(Boolean)
          .join(' · ');
        return (
          <Tooltip title={tip}>
            <Tag
              color={c > 1 ? 'warning' : 'default'}
              style={{ margin: 0, fontWeight: c > 1 ? 600 : undefined, fontSize: 12, opacity: c > 1 ? undefined : 0.85 }}
            >
              {c} 次
            </Tag>
          </Tooltip>
        );
      },
    },
    {
      title: '请求模型',
      dataIndex: 'model',
      width: 250,
      render: (m?: string) =>
        m ? (
          <span
            style={{
              fontFamily: 'SFMono-Regular, Consolas, monospace',
              fontSize: 12,
              wordBreak: 'break-all',
            }}
          >
            {m}
          </span>
        ) : (
          <span style={{ opacity: 0.4 }}>-</span>
        ),
    },
    {
      title: '命中渠道 / 组',
      width: 210,
      render: (_: unknown, r: HaLog) => (
        <div style={{ lineHeight: 1.35 }}>
          <div style={{ fontSize: 12, fontWeight: 500 }}>
            {r.channel_name || '-'}
          </div>
          {r.group_aid ? (
            <div
              style={{
                fontSize: 11,
                opacity: 0.65,
                fontFamily: 'SFMono-Regular, Consolas, monospace',
                marginTop: 2,
              }}
            >
              组: {r.group_aid}
            </div>
          ) : null}
        </div>
      ),
    },
    {
      title: '调用用户',
      width: 120,
      render: (_: unknown, r: HaLog) => {
        const name = r.user_nickname || r.user_uid || '-';
        const uid = r.user_uid;
        return (
          <div style={{ lineHeight: 1.35 }}>
            <div style={{ fontSize: 12, fontWeight: 500 }}>{name}</div>
            {uid && uid !== name ? (
              <div style={{ marginTop: 2 }}>
                <CopyTag text={uid} label={uid} style={{ fontSize: 10, padding: '0 4px' }} />
              </div>
            ) : null}
          </div>
        );
      },
    },
    {
      title: '业务日志 ID',
      width: 220,
      render: (_: unknown, r: HaLog) => {
        const bid = r.biz_log_id || (r.log_id ? `ID #${r.log_id}` : '');
        return bid ? <CopyTag text={r.biz_log_id || String(r.log_id)} label={bid} /> : <span style={{ opacity: 0.4 }}>-</span>;
      },
    },
  ];

  return (
    <div>
      <PluginLogRetentionCard pluginName="high_availability_channel" title="高可用日志保留天数" />
      {/* 顶部搜索与操作栏 */}
      <div
        style={{
          marginBottom: 12,
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: 8,
        }}
      >
        <Space wrap size={8}>
          <Select
            allowClear
            placeholder="全部类型"
            value={filters.actionType}
            options={ACTION_TYPE_OPTIONS}
            onChange={(actionType) => applyFilter({ actionType })}
            style={{ width: 145 }}
          />
          <Select
            allowClear
            placeholder="全部结果"
            value={filters.finalOk}
            options={RESULT_OPTIONS}
            onChange={(finalOk) => applyFilter({ finalOk })}
            style={{ width: 105 }}
          />
          <Select
            allowClear
            placeholder="全部调度"
            value={filters.retryMode}
            options={RETRY_MODE_OPTIONS}
            onChange={(retryMode) => applyFilter({ retryMode })}
            style={{ width: 145 }}
          />
          <Select
            allowClear
            showSearch
            optionFilterProp="label"
            placeholder="高可用组"
            value={filters.groupAid}
            options={haGroups.map((g) => ({
              value: g.group_aid,
              label: `${g.name} (${g.group_aid})`,
            }))}
            onChange={(groupAid) => applyFilter({ groupAid })}
            style={{ width: 185 }}
          />
          <Select
            allowClear
            placeholder="状态码"
            value={filters.statusCode}
            options={STATUS_CODE_OPTIONS}
            onChange={(statusCode) => applyFilter({ statusCode })}
            style={{ width: 95 }}
          />
          <Input
            allowClear
            placeholder="日志ID / UID / 模型 / 状态码"
            value={filters.keyword}
            onChange={(e) => setFilters((prev) => ({ ...prev, keyword: e.target.value }))}
            onPressEnter={handleSearch}
            style={{ width: 225 }}
            prefix={<SearchOutlined style={{ opacity: 0.5 }} />}
          />
          <Input
            allowClear
            placeholder="子渠 / YID / 报错"
            value={filters.attemptKeyword}
            onChange={(e) => setFilters((prev) => ({ ...prev, attemptKeyword: e.target.value }))}
            onPressEnter={handleSearch}
            style={{ width: 165 }}
            prefix={<SearchOutlined style={{ opacity: 0.5 }} />}
          />
          <DatePicker.RangePicker
            value={filters.dateRange}
            presets={DATE_PRESETS}
            onChange={(v) => applyFilter({ dateRange: v ? [v[0], v[1]] : [null, null] })}
            style={{ width: 230 }}
            placeholder={['开始日期', '结束日期']}
            allowClear
          />
          <Button type="primary" onClick={handleSearch} loading={loading}>
            查询
          </Button>
          <Button onClick={handleReset}>
            重置
          </Button>
          <Button icon={<ReloadOutlined />} onClick={() => fetchLogs()} loading={loading}>
            刷新
          </Button>
        </Space>

        <Text type="secondary" style={{ fontSize: 12 }}>
          共 <strong style={{ color: token.colorText }}>{total}</strong> 条高可用调用记录
        </Text>
      </div>

      {/* 高可用日志表格 */}
      <Table
        rowKey="log_id"
        loading={loading}
        dataSource={logs}
        columns={columns}
        size="small"
        scroll={{ x: 'max-content' }}
        onChange={handleTableChange}
        expandable={{
          columnWidth: 40,
          expandedRowRender: (row: HaLog) => {
            const attempts = Array.isArray(row.attempts) ? row.attempts : [];
            const realAttempts = attempts.filter((a) => a.n > 0);
            const lastReal = realAttempts[realAttempts.length - 1] || attempts[attempts.length - 1];
            const stop = lastReal?.end;
            const poolText = formatHaPool(lastReal?.pool);
            return (
              <div
                style={{
                  padding: '10px 14px',
                  background: isDark ? 'rgba(255, 255, 255, 0.02)' : '#fafafa',
                  borderRadius: 8,
                  border: `1px solid ${token.colorBorderSecondary}`,
                }}
              >
                {/* 链路标题与摘要：全部紧凑靠左依次排列 */}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    flexWrap: 'wrap',
                    gap: 12,
                    marginBottom: 8,
                    paddingBottom: 6,
                    borderBottom: `1px solid ${token.colorBorderSecondary}`,
                  }}
                >
                  <span style={{ fontWeight: 600, fontSize: 13 }}>高可用调度链路轨迹</span>
                  <Tag color={realAttempts.length > 1 ? 'warning' : 'blue'} style={{ margin: 0 }}>
                    共调度 {realAttempts.length} 次上游
                  </Tag>
                  {stop ? (
                    <Tag color="orange" style={{ margin: 0, maxWidth: '100%', whiteSpace: 'normal' }}>
                      {lastReal?.code === ASSET_DISABLE_CODE ? '策略' : '停因'}：{stop}
                    </Tag>
                  ) : null}
                  {poolText ? (
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {poolText}
                    </Text>
                  ) : null}
                  {row.biz_log_id ? (
                    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 12, opacity: 0.85 }}>
                      <span>业务日志:</span>
                      <CopyTag text={row.biz_log_id} />
                    </div>
                  ) : null}
                </div>

                {/* 调度轨迹节点 */}
                {!attempts.length ? (
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    无子渠尝试明细数据
                  </Text>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                    {attempts.map((a, idx) => {
                      const isSkip = !a.n;
                      const isFirst = a.n === 1;
                      const isSuccess = Boolean(
                        a.ok === 1 || (a.status >= 200 && a.status < 300)
                      );
                      const isDomainGuard = a.code === ASSET_DISABLE_CODE;
                      const tone = isDomainGuard ? '#fa8c16' : '#ff4d4f';
                      return (
                        <div
                          key={a.n || `skip-${a.yid || idx}`}
                          style={{
                            padding: '8px 12px',
                            borderRadius: 6,
                            background: isSkip
                              ? isDark
                                ? 'rgba(255, 255, 255, 0.02)'
                                : 'rgba(0, 0, 0, 0.015)'
                              : isDark
                                ? '#1a1a1a'
                                : '#ffffff',
                            border: isSkip
                              ? `1px dashed ${token.colorBorder}`
                              : `1px solid ${
                                  isSuccess
                                    ? isDark
                                      ? 'rgba(82, 196, 26, 0.3)'
                                      : '#b7eb8f'
                                    : isDark
                                      ? 'rgba(255, 77, 79, 0.3)'
                                      : '#ffa39e'
                                }`,
                          }}
                        >
                          {/* 节点第一行：状态、渠道、耗时依次排列 */}
                          <div
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              flexWrap: 'wrap',
                              gap: 8,
                            }}
                          >
                            <Tag
                              color={isSkip ? 'default' : isFirst ? 'blue' : 'purple'}
                              style={{ margin: 0, fontWeight: 600 }}
                            >
                              {isSkip ? '未调度' : isFirst ? '#1 首选尝试' : `#${a.n} 容灾切换`}
                            </Tag>
                            <Tag
                              color={
                                isSkip
                                  ? a.code === '健康待命'
                                    ? 'default'
                                    : a.code === '硬熔断隔离'
                                      ? 'error'
                                      : 'warning'
                                  : isSuccess
                                    ? 'success'
                                    : 'error'
                              }
                              style={{ margin: 0, fontWeight: 600 }}
                            >
                              {isSkip ? a.code || '已跳过' : `${a.status} ${isSuccess ? '成功' : '失败'}`}
                            </Tag>
                            <Text strong style={{ fontSize: 13 }}>
                              {a.name || '未命名渠道'}
                            </Text>
                            {a.yid ? (
                              <Text
                                type="secondary"
                                style={{
                                  fontSize: 12,
                                  fontFamily: 'SFMono-Regular, Consolas, monospace',
                                }}
                              >
                                (YID: {a.yid})
                              </Text>
                            ) : null}
                            {isSkip ? (
                              <Text type="secondary" style={{ fontSize: 12 }}>
                                {a.error}
                              </Text>
                            ) : (
                              <span
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 4,
                                  opacity: 0.75,
                                  fontSize: 12,
                                  fontFamily: 'SFMono-Regular, Consolas, monospace',
                                  marginLeft: 4,
                                }}
                              >
                                <ClockCircleOutlined style={{ fontSize: 11 }} />
                                {a.ms ?? 0} ms
                              </span>
                            )}
                            {a.wait_ms ? (
                              <Tag color="gold" style={{ margin: 0, fontSize: 11 }}>
                                RPM排队 {a.wait_ms} ms
                              </Tag>
                            ) : null}
                          </div>

                          {/* 节点报错或策略关渠提示 */}
                          {!isSkip && (a.code || a.error) ? (
                            <div
                              style={{
                                marginTop: 6,
                                padding: '6px 10px',
                                background: isDomainGuard
                                  ? isDark ? 'rgba(250, 140, 22, 0.12)' : '#fffbe6'
                                  : isDark ? 'rgba(255, 77, 79, 0.1)' : '#fff1f0',
                                border: isDomainGuard
                                  ? '1px solid rgba(250, 140, 22, 0.35)'
                                  : '1px solid rgba(255, 77, 79, 0.2)',
                                borderRadius: 4,
                                display: 'flex',
                                alignItems: 'center',
                                flexWrap: 'wrap',
                                gap: 8,
                              }}
                            >
                              {a.code ? (
                                <Tag color={isDomainGuard ? 'warning' : 'error'} style={{ margin: 0, fontFamily: 'SFMono-Regular, Consolas, monospace' }}>
                                  {a.code}
                                </Tag>
                              ) : null}
                              {a.error ? (
                                <div
                                  style={{
                                    color: tone,
                                    fontSize: 12,
                                    wordBreak: 'break-all',
                                    fontFamily: 'SFMono-Regular, Consolas, monospace',
                                    lineHeight: 1.4,
                                  }}
                                >
                                  {a.error}
                                </div>
                              ) : null}
                              <CopyTag
                                text={[a.code, a.error].filter(Boolean).join(': ')}
                                label={isDomainGuard ? '复制详情' : '复制错误'}
                                style={{
                                  color: tone,
                                  borderColor: isDomainGuard ? 'rgba(250, 140, 22, 0.4)' : 'rgba(255, 77, 79, 0.35)',
                                  background: 'transparent',
                                }}
                              />
                            </div>
                          ) : null}

                          {/* 上游请求 URL */}
                          {a.url ? (
                            <div style={{ marginTop: 4 }}>
                              <Text
                                type="secondary"
                                style={{
                                  fontSize: 11,
                                  fontFamily: 'SFMono-Regular, Consolas, monospace',
                                  wordBreak: 'break-all',
                                }}
                              >
                                {a.url}
                              </Text>
                            </div>
                          ) : null}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            );
          },
        }}
        pagination={logListPagination({
          current: page,
          pageSize,
          total,
        })}
      />
    </div>
  );
};

export default HaLogs;


