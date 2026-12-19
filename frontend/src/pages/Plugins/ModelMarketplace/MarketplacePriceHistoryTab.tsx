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
  Popconfirm,
  Modal,
  message,
} from 'antd';
import {
  SaveOutlined,
  SyncOutlined,
  SearchOutlined,
  DeleteOutlined,
  ClearOutlined,
  EyeOutlined,
  ReloadOutlined,
  ClockCircleOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { formatApiDateTime } from '../../../utils/timedisplay';
import { useThemeStore } from '../../../store/theme';
import { normalizePriceHistoryConfig, type PriceHistoryConfig } from './priceHistoryConfig';

const { Text } = Typography;

interface MarketplacePriceHistoryTabProps {
  config?: Partial<PriceHistoryConfig>;
  onChange: (config: PriceHistoryConfig) => void;
  onSave: () => void;
  saving?: boolean;
  pluginName?: string;
}

const INTERVAL_PRESETS = [1, 6, 12, 24, 48, 72];

const MarketplacePriceHistoryTab: React.FC<MarketplacePriceHistoryTabProps> = ({
  config,
  onChange,
  onSave,
  saving,
  pluginName = 'model_marketplace',
}) => {
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';

  const [cfg, setCfg] = useState<PriceHistoryConfig>(() => normalizePriceHistoryConfig(config));

  const [loading, setLoading] = useState<boolean>(false);
  const [recording, setRecording] = useState<boolean>(false);
  const [clearing, setClearing] = useState<boolean>(false);
  const [items, setItems] = useState<any[]>([]);
  const [total, setTotal] = useState<number>(0);
  const [page, setPage] = useState<number>(1);
  const [pageSize, setPageSize] = useState<number>(20);
  const [keyword, setKeyword] = useState<string>('');
  const [changeType, setChangeType] = useState<string>('all');
  const [lastCheckAt, setLastCheckAt] = useState<string | null>(null);
  const [detailRecord, setDetailRecord] = useState<any | null>(null);

  useEffect(() => {
    if (config) {
      setCfg(normalizePriceHistoryConfig(config));
    }
  }, [config]);

  const fetchHistoryList = useCallback(
    async (targetPage = page, targetPageSize = pageSize, kw = keyword, ct = changeType) => {
      try {
        setLoading(true);
        const res = await (request.get(`/plugins/${pluginName}/price-history`, {
          params: {
            page: targetPage,
            page_size: targetPageSize,
            keyword: kw.trim() || undefined,
            change_type: ct === 'all' ? undefined : ct,
          },
        }) as Promise<any>);
        if (res) {
          setItems(Array.isArray(res.items) ? res.items : []);
          setTotal(Number(res.total) || 0);
          setLastCheckAt(res.last_check_at || null);
        }
      } catch (e) {
        console.error('获取模型价格变动历史失败', e);
      } finally {
        setLoading(false);
      }
    },
    [pluginName, page, pageSize, keyword, changeType],
  );

  useEffect(() => {
    fetchHistoryList(1, pageSize, keyword, changeType);
  }, []);

  const updateCfg = (patch: Partial<PriceHistoryConfig>) => {
    const next = normalizePriceHistoryConfig({ ...cfg, ...patch });
    setCfg(next);
    onChange(next);
  };

  const handleIntervalChange = (val: number | null) => {
    const next = Math.max(1, Math.min(720, Math.round(Number(val) || 12)));
    updateCfg({ interval_hours: next });
  };

  const handleTriggerRecord = async () => {
    try {
      setRecording(true);
      const res = await (request.post(`/plugins/${pluginName}/price-history/record`) as Promise<any>);
      const checked = Number(res?.checked_count) || 0;
      const changed = Number(res?.changed_count) || 0;
      if (changed > 0) {
        message.success(
          `检测完成：共巡检 ${checked} 个上架模型，检测到并记录价格变动 ${changed} 条`,
        );
      } else {
        message.success(
          `检测完成：共巡检 ${checked} 个上架模型，当前价格均无变化（无需记录）`,
        );
      }
      if (res?.last_check_at) {
        setLastCheckAt(res.last_check_at);
      }
      await fetchHistoryList(1, pageSize, keyword, changeType);
      setPage(1);
    } catch (e) {
      console.error(e);
      message.error('执行价格变动检测失败');
    } finally {
      setRecording(false);
    }
  };

  const handleDeleteRecord = async (id: number) => {
    try {
      await request.delete(`/plugins/${pluginName}/price-history/${id}`);
      message.success('已删除该条价格变动记录');
      fetchHistoryList(page, pageSize, keyword, changeType);
    } catch (e) {
      console.error(e);
      message.error('删除失败');
    }
  };

  const handleClearAll = async () => {
    try {
      setClearing(true);
      await request.post(`/plugins/${pluginName}/price-history/clear`, {});
      message.success('已清空全部模型价格变动记录');
      setPage(1);
      fetchHistoryList(1, pageSize, keyword, changeType);
    } catch (e) {
      console.error(e);
      message.error('清空失败');
    } finally {
      setClearing(false);
    }
  };

  const renderChangeTypeTag = (type: string) => {
    switch (type) {
      case 'down':
        return <Tag color="success">↓ 价格下调</Tag>;
      case 'up':
        return <Tag color="error">↑ 价格上调</Tag>;
      case 'changed':
        return <Tag color="processing">⇄ 计费调整</Tag>;
      case 'initial':
      default:
        return <Tag>● 初始收录</Tag>;
    }
  };

  const formatSnapshotPreview = (snap: any) => {
    if (!snap || typeof snap !== 'object') return '无记录';
    const rawDisc =
      snap.discount !== undefined && snap.discount !== null && Number.isFinite(Number(snap.discount))
        ? Number(snap.discount)
        : Number(snap.global_discount_enabled) === 1 && Number.isFinite(Number(snap.global_discount))
          ? Number(snap.global_discount)
          : 1;
    const disc = Math.max(0, rawDisc);
    if (disc <= 0) {
      return '平台折扣: 免费 (0x)';
    }
    if (Math.abs(disc - 1) <= 1e-6) {
      return '平台折扣: 原价 (10折 / 1x)';
    }
    if (disc < 1) {
      return `平台折扣: ${Number((disc * 10).toFixed(2))}折 (${Number(disc.toFixed(4))}x)`;
    }
    return `平台倍率: ${Number(disc.toFixed(4))}x`;
  };

  const columns = [
    {
      title: '记录时间',
      dataIndex: 'created_at',
      key: 'created_at',
      width: 170,
      render: (val: string) => (
        <span className="whitespace-nowrap" style={{ fontSize: 12.5 }}>
          {val ? formatApiDateTime(val, 'YYYY-MM-DD HH:mm:ss') : '-'}
        </span>
      ),
    },
    {
      title: '模型名称 / ID',
      key: 'model',
      width: 240,
      render: (_: any, record: any) => (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <Text strong style={{ fontSize: 13 }}>
            {record.model_name || record.original_id || record.model_key}
          </Text>
          <Space size={4} wrap>
            <Text type="secondary" style={{ fontSize: 12, fontFamily: 'monospace' }}>
              {record.model_key}
            </Text>
            {record.provider_name && (
              <Tag variant="filled" style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                {record.provider_name}
              </Tag>
            )}
            {record.type_name && (
              <Tag variant="filled" style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                {record.type_name}
              </Tag>
            )}
          </Space>
        </div>
      ),
    },
    {
      title: '变动类型',
      dataIndex: 'change_type',
      key: 'change_type',
      width: 120,
      render: (val: string) => renderChangeTypeTag(val),
    },
    {
      title: '价格变动详情',
      dataIndex: 'change_summary',
      key: 'change_summary',
      render: (val: string) => (
        <Text style={{ fontSize: 12.5 }}>{val || '-'}</Text>
      ),
    },
    {
      title: '操作',
      key: 'action',
      width: 100,
      align: 'center' as const,
      render: (_: any, record: any) => (
        <Space size={2}>
          <Tooltip title="查看前后价格快照对比">
            <Button
              type="text"
              size="small"
              icon={<EyeOutlined />}
              onClick={() => setDetailRecord(record)}
            />
          </Tooltip>
          <Popconfirm
            title="确定删除这条价格变动记录？"
            onConfirm={() => handleDeleteRecord(record.id)}
            okText="删除"
            cancelText="取消"
          >
            <Tooltip title="删除">
              <Button type="text" size="small" danger icon={<DeleteOutlined />} />
            </Tooltip>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  return (
    <div style={{ paddingBottom: 32 }}>
      {/* 顶部配置区 */}
      <div style={{ maxWidth: 880 }}>
        <div style={{ display: 'flex', alignItems: 'center', marginBottom: 18, flexWrap: 'wrap', gap: 8 }}>
          <Text strong style={{ width: 160, fontSize: 14 }}>
            开启价格历史展示
          </Text>
          <Switch checked={cfg.enabled} onChange={(val) => updateCfg({ enabled: val })} />
          <Text type="secondary" style={{ marginLeft: 8, fontSize: 13 }}>
            开启后，在用户端模型广场「模型详细页面 - 定价信息区域」默认展示定价信息，并新增「价格历史」Tab 供用户查看历史价格变动
          </Text>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', marginBottom: 18, flexWrap: 'wrap', gap: 8 }}>
          <Text strong style={{ width: 160, fontSize: 14 }}>
            价格变动记录频率
          </Text>
          <Space size={8} wrap>
            <span>每</span>
            <InputNumber
              min={1}
              max={720}
              precision={0}
              value={cfg.interval_hours}
              onChange={handleIntervalChange}
              style={{ width: 96 }}
            />
            <span>小时自动巡检记录一次（默认每 12 小时）</span>
            <Space size={4}>
              {INTERVAL_PRESETS.map((h) => (
                <Button
                  key={h}
                  size="small"
                  type={cfg.interval_hours === h ? 'primary' : 'default'}
                  ghost={cfg.interval_hours === h}
                  onClick={() => handleIntervalChange(h)}
                >
                  {h}h
                </Button>
              ))}
            </Space>
          </Space>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', marginBottom: cfg.live_quotes_enabled ? 14 : 18, flexWrap: 'wrap', gap: 8 }}>
          <Text strong style={{ width: 160, fontSize: 14 }}>
            开启实时报价页面
          </Text>
          <Switch
            checked={cfg.live_quotes_enabled}
            onChange={(val) => updateCfg({ live_quotes_enabled: val })}
          />
          <Text type="secondary" style={{ marginLeft: 8, fontSize: 13 }}>
            开启后，在用户端模型广场左侧顶部菜单（「热门推荐」下方）展示「实时报价」页面，汇总最新模型价格变动
          </Text>
        </div>

        {cfg.live_quotes_enabled && (
          <div
            style={{
              marginBottom: 18,
              padding: '14px 16px',
              borderRadius: 8,
              background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.025)',
              border: `1px solid ${isLight ? '#e5e7eb' : 'rgba(255,255,255,0.08)'}`,
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fit, minmax(250px, 1fr))',
              gap: '12px 20px',
            }}
          >
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <Text style={{ fontSize: 12.5, color: isLight ? '#4b5563' : 'rgba(255,255,255,0.65)' }}>
                汇总时间范围
              </Text>
              <Select
                value={cfg.live_quotes_days}
                onChange={(val) => updateCfg({ live_quotes_days: val })}
                options={[
                  { label: '近 7 天变动', value: 7 },
                  { label: '近 14 天变动', value: 14 },
                  { label: '近 30 天变动（默认）', value: 30 },
                  { label: '近 90 天变动', value: 90 },
                  { label: '近 180 天变动', value: 180 },
                  { label: '全部历史变动', value: 0 },
                ]}
              />
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <Text style={{ fontSize: 12.5, color: isLight ? '#4b5563' : 'rgba(255,255,255,0.65)' }}>
                展示变动类型范围
              </Text>
              <Select
                value={cfg.live_quotes_change_scope}
                onChange={(val) => updateCfg({ live_quotes_change_scope: val })}
                options={[
                  { label: '全部变动（含下调 / 上调 / 调整）', value: 'all' },
                  { label: '仅展示价格下调（降价优惠）', value: 'down_only' },
                ]}
              />
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <Text style={{ fontSize: 12.5, color: isLight ? '#4b5563' : 'rgba(255,255,255,0.65)' }}>
                同模型多次变动展示
              </Text>
              <Select
                value={cfg.live_quotes_dedup_model ? 'latest' : 'timeline'}
                onChange={(val) => updateCfg({ live_quotes_dedup_model: val === 'latest' })}
                options={[
                  { label: '按时间流水展示全部记录（默认）', value: 'timeline' },
                  { label: '同模型仅合并展示最新一条', value: 'latest' },
                ]}
              />
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <Text style={{ fontSize: 12.5, color: isLight ? '#4b5563' : 'rgba(255,255,255,0.65)' }}>
                默认展示布局
              </Text>
              <Select
                value={cfg.live_quotes_default_view}
                onChange={(val) => updateCfg({ live_quotes_default_view: val })}
                options={[
                  { label: '行情盘口列表（默认）', value: 'list' },
                  { label: '行情卡片网格', value: 'card' },
                ]}
              />
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <Text style={{ fontSize: 12.5, color: isLight ? '#4b5563' : 'rgba(255,255,255,0.65)' }}>
                页面最大汇总条数
              </Text>
              <Select
                value={cfg.live_quotes_limit}
                onChange={(val) => updateCfg({ live_quotes_limit: val })}
                options={[
                  { label: '最多 20 条', value: 20 },
                  { label: '最多 50 条（默认）', value: 50 },
                  { label: '最多 100 条', value: 100 },
                  { label: '最多 150 条', value: 150 },
                  { label: '最多 200 条', value: 200 },
                ]}
              />
            </div>
          </div>
        )}

        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 12 }}>
          <Space size={10} wrap>
            <Button
              type="primary"
              icon={<SaveOutlined />}
              loading={saving}
              onClick={onSave}
            >
              保存价格变动配置
            </Button>
            <Button
              icon={<SyncOutlined spin={recording} />}
              loading={recording}
              onClick={handleTriggerRecord}
            >
              立即检测并记录
            </Button>
          </Space>
          <Text type="secondary" style={{ fontSize: 12.5 }}>
            <ClockCircleOutlined style={{ marginRight: 4 }} />
            最近巡检时间：{lastCheckAt ? formatApiDateTime(lastCheckAt, 'YYYY-MM-DD HH:mm:ss') : '尚未巡检'}
          </Text>
        </div>
      </div>

      <Divider style={{ margin: '20px 0' }} />

      {/* 历史变动记录管理表 */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 14, flexWrap: 'wrap', gap: 10 }}>
        <Space size={10} wrap>
          <Input
            placeholder="搜索模型名称、模型ID..."
            prefix={<SearchOutlined style={{ color: '#9ca3af' }} />}
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            onPressEnter={() => {
              setPage(1);
              fetchHistoryList(1, pageSize, keyword, changeType);
            }}
            allowClear
            style={{ width: 240 }}
          />
          <Select
            value={changeType}
            onChange={(val) => {
              setChangeType(val);
              setPage(1);
              fetchHistoryList(1, pageSize, keyword, val);
            }}
            style={{ width: 140 }}
            options={[
              { label: '全部变动类型', value: 'all' },
              { label: '↓ 价格下调', value: 'down' },
              { label: '↑ 价格上调', value: 'up' },
              { label: '⇄ 计费调整', value: 'changed' },
            ]}
          />
          <Button
            icon={<SearchOutlined />}
            onClick={() => {
              setPage(1);
              fetchHistoryList(1, pageSize, keyword, changeType);
            }}
          >
            查询
          </Button>
          <Button
            icon={<ReloadOutlined />}
            onClick={() => fetchHistoryList(page, pageSize, keyword, changeType)}
          >
            刷新
          </Button>
        </Space>

        <Popconfirm
          title="确定清空全部价格变动历史记录？清空后下次巡检将重新建立初始基准。"
          onConfirm={handleClearAll}
          okText="确认清空"
          cancelText="取消"
        >
          <Button danger icon={<ClearOutlined />} loading={clearing} disabled={total === 0}>
            清空记录
          </Button>
        </Popconfirm>
      </div>

      <Table
        rowKey="id"
        loading={loading}
        columns={columns}
        dataSource={items}
        size="small"
        pagination={{
          current: page,
          pageSize,
          total,
          showSizeChanger: true,
          showTotal: (t) => `共 ${t} 条记录`,
          onChange: (nextPage, nextSize) => {
            setPage(nextPage);
            setPageSize(nextSize);
            fetchHistoryList(nextPage, nextSize, keyword, changeType);
          },
        }}
      />

      <Modal
        title={
          detailRecord
            ? `价格变动快照对比 — ${detailRecord.model_name || detailRecord.model_key}`
            : '价格变动快照对比'
        }
        open={!!detailRecord}
        onCancel={() => setDetailRecord(null)}
        footer={null}
        width={680}
      >
        {detailRecord && (
          <Space vertical size="middle" className="w-full">
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
              <Space size={8}>
                {renderChangeTypeTag(detailRecord.change_type)}
                <Text type="secondary" style={{ fontSize: 12.5 }}>
                  记录时间：{formatApiDateTime(detailRecord.created_at, 'YYYY-MM-DD HH:mm:ss')}
                </Text>
              </Space>
              <Text code style={{ fontSize: 12 }}>
                {detailRecord.model_key}
              </Text>
            </div>
            <div>
              <Text type="secondary" style={{ fontSize: 12 }}>
                变动摘要：
              </Text>
              <Text strong style={{ fontSize: 13 }}>
                {detailRecord.change_summary}
              </Text>
            </div>
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: detailRecord.previous_snapshot ? '1fr 1fr' : '1fr',
                gap: 12,
              }}
            >
              {detailRecord.previous_snapshot && (
                <div
                  style={{
                    padding: 12,
                    borderRadius: 8,
                    background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.03)',
                    border: `1px solid ${isLight ? '#e5e7eb' : 'rgba(255,255,255,0.08)'}`,
                  }}
                >
                  <div style={{ fontWeight: 600, fontSize: 12.5, marginBottom: 6, color: '#6b7280' }}>
                    变更前价格快照
                  </div>
                  <pre
                    style={{
                      margin: 0,
                      fontSize: 12,
                      whiteSpace: 'pre-wrap',
                      wordBreak: 'break-all',
                      fontFamily: 'monospace',
                    }}
                  >
                    {formatSnapshotPreview(detailRecord.previous_snapshot)}
                  </pre>
                </div>
              )}
              <div
                style={{
                  padding: 12,
                  borderRadius: 8,
                  background: isLight ? '#f0fdf4' : 'rgba(34,197,94,0.06)',
                  border: `1px solid ${isLight ? '#bbf7d0' : 'rgba(34,197,94,0.2)'}`,
                }}
              >
                <div style={{ fontWeight: 600, fontSize: 12.5, marginBottom: 6, color: '#16a34a' }}>
                  {detailRecord.previous_snapshot ? '变更后价格快照' : '初始收录价格快照'}
                </div>
                <pre
                  style={{
                    margin: 0,
                    fontSize: 12,
                    whiteSpace: 'pre-wrap',
                    wordBreak: 'break-all',
                    fontFamily: 'monospace',
                  }}
                >
                  {formatSnapshotPreview(detailRecord.current_snapshot)}
                </pre>
              </div>
            </div>
          </Space>
        )}
      </Modal>
    </div>
  );
};

export default MarketplacePriceHistoryTab;
