/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo } from 'react';
import {
  Button,
  Card,
  Checkbox,
  List,
  Popconfirm,
  Popover,
  Progress,
  Space,
  Switch,
  Table,
  Tag,
  Tooltip,
  Typography,
} from 'antd';
import {
  CalculatorOutlined,
  ClearOutlined,
  DeleteOutlined,
  EditOutlined,
  ExperimentOutlined,
  ExportOutlined,
  LockOutlined,
  PlayCircleOutlined,
  ReloadOutlined,
  StopOutlined,
  ThunderboltOutlined,
} from '@ant-design/icons';
import MobileCardList, { CardActions, CardRow, MobileCard } from '../../../components/MobileCardList';
import { listPagination } from '../../../components/ListPagination';
import { TableStickyHorizontalScroll } from '../../../components/TableStickyHorizontalScroll';
import type { Channel } from '../../../types';
import { quotaPeriodItems, quotaRingPercent } from '../../../utils/quotaPeriod';
import { getStorageProvider, type SiteStorageBrief } from '../../../components/Storage';
import {
  channelBoundModels,
  computeEffectiveUpstreamSchedule,
  formatMeltdownRemain,
  getChannelDisabledDisplay,
  getGroupDisabledDisplay,
  isTkeapiManagedResource,
  parseChannelConfig,
  resolveChannelStorageStatus,
} from '../utils/channelHelpers';

const { Text } = Typography;

interface ChannelListViewProps {
  isLight: boolean;
  isXs: boolean;
  viewMode: 'list' | 'card';
  loading: boolean;
  filteredChannels: Channel[];
  currentPageChannels: Channel[];
  currentPage: number;
  pageSize: number;
  onPageChange: (page: number, pageSize: number) => void;
  isBatchEditMode: boolean;
  selectedRowKeys: React.Key[];
  setSelectedRowKeys: React.Dispatch<React.SetStateAction<React.Key[]>>;
  batchChecked: (id: number) => boolean;
  toggleBatchKey: (id: number, checked: boolean) => void;
  presets: any[];
  activePlugins: Record<string, boolean>;
  meltdownMap: Record<number, any>;
  meltdownLoading: Record<number, boolean>;
  subMeltLoading: Record<string, boolean>;
  currencySymbol: string;
  quotaTz: string;
  t: any;
  resolveUserLevelMeta: (rawKey: string) => any;
  resolveCategoryName: (categoryId?: number | null) => string | null;
  resolveVolcEnhanceUpstream: (record: Channel) => { credId?: any; name: string; baseUrl: string };
  resolveComfyuiUpstream: (record: Channel) => { name: string; baseUrl: string };
  renderBoundModels: (record: Channel, compact?: boolean) => React.ReactNode;
  hasChannelMeltdown: (channelId: number) => boolean;
  handleToggleStatus: (record: Channel) => void;
  handleConvertToManualDisable: (record: Channel) => void;
  handleResetMeltdown: (channelId: number) => void;
  handleTest: (record: Channel) => void;
  setSimulatingChannel: (record: Channel | null) => void;
  handleResetQuota: (channelId: number) => void;
  handleEdit: (record: Channel) => void;
  handleDelete: (id: number) => void;
  handleUpdateSortOrder: (id: number, sort_order: number) => void;
  handleToggleSubChannelStatus: (channelId: number | undefined, configId: number, enabled: boolean) => void;
  siteStorage: SiteStorageBrief | null;
  onOpenStorageSettings: () => void;
  onOpenTkeapiPlugin: () => void;
}

export const ChannelListView: React.FC<ChannelListViewProps> = ({
  isLight,
  isXs,
  viewMode,
  loading,
  filteredChannels,
  currentPageChannels,
  currentPage,
  pageSize,
  onPageChange,
  isBatchEditMode,
  selectedRowKeys,
  setSelectedRowKeys,
  batchChecked,
  toggleBatchKey,
  presets,
  activePlugins,
  meltdownMap,
  meltdownLoading,
  subMeltLoading,
  currencySymbol,
  quotaTz,
  t,
  resolveUserLevelMeta,
  resolveCategoryName,
  resolveVolcEnhanceUpstream,
  resolveComfyuiUpstream,
  renderBoundModels,
  hasChannelMeltdown,
  handleToggleStatus,
  handleConvertToManualDisable,
  handleResetMeltdown,
  handleTest,
  setSimulatingChannel,
  handleResetQuota,
  handleEdit,
  handleDelete,
  handleUpdateSortOrder,
  handleToggleSubChannelStatus,
  siteStorage,
  onOpenStorageSettings,
  onOpenTkeapiPlugin,
}) => {
  const presetMap = useMemo(() => {
    const map = new Map<number, any>();
    for (const p of presets) {
      map.set(Number(p.id), p);
    }
    return map;
  }, [presets]);

  const renderQuotaRings = (record: Channel, compact = false) => {
    const fmt = (n: number) => (Number.isInteger(n) ? String(n) : n.toFixed(6));
    const items = quotaPeriodItems(record, quotaTz);
    const hasAnyConfigured = items.some((item) => item.limit >= 0);

    const slotWidth = compact ? 28 : 40;
    const ringSize = compact ? 24 : 36;
    const ringStroke = compact ? 5 : 10;
    const slotStyle: React.CSSProperties = {
      width: slotWidth,
      display: 'flex',
      flexDirection: 'column',
      alignItems: 'center',
      gap: compact ? 1 : 2,
      cursor: 'default',
    };
    const labelStyle: React.CSSProperties = {
      fontSize: compact ? 9 : 10,
      color: isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.45)',
      lineHeight: 1,
      transform: compact ? 'scale(0.92)' : undefined,
    };

    return (
      <div
        className="channel-quota-rings"
        style={{
          display: 'grid',
          gridTemplateColumns: `repeat(4, ${slotWidth}px)`,
          gap: compact ? 3 : 4,
          alignItems: 'center',
          justifyContent: 'start',
          width: compact ? 122 : 172,
        }}
      >
        {items.map((item, index) => {
          const configured = item.limit >= 0;
          const showUnlimited = !hasAnyConfigured && index === 0;
          const showRing = configured || showUnlimited;

          if (!showRing) {
            return (
              <div key={item.key} style={{ ...slotStyle, visibility: 'hidden' }} aria-hidden>
                <div style={{ width: ringSize, height: ringSize }} />
                <span style={labelStyle}>{item.label}</span>
              </div>
            );
          }

          const pct = configured ? quotaRingPercent(item.used, item.limit) : 0;
          const modeSuffix = record.quota_billing_mode === 1
            ? ` · ${t('channels.quota_mode_original_tag', '按模型原价统计')}`
            : '';
          const tip = (showUnlimited
            ? t('channels.quota_unlimited_tip', '额度：{{used}} / ∞（无限）', { used: `${currencySymbol}${fmt(item.used)}` })
            : t('channels.quota_used_tip', '{{label}}额度：{{used}} / {{limit}}（{{pct}}%）', {
                label: item.label,
                used: `${currencySymbol}${fmt(item.used)}`,
                limit: `${currencySymbol}${fmt(Number(item.limit))}`,
                pct,
              })) + modeSuffix;
          const stroke = showUnlimited
            ? (isLight ? '#d4d4d8' : 'rgba(255,255,255,0.2)')
            : (pct >= 100 ? (isLight ? '#71717a' : '#a1a1aa') : (isLight ? '#18181b' : '#f4f4f5'));

          return (
            <Tooltip key={item.key} title={tip}>
              <div style={slotStyle}>
                <Progress
                  type="circle"
                  percent={showUnlimited ? 100 : pct}
                  size={ringSize}
                  strokeWidth={ringStroke}
                  strokeColor={stroke}
                  trailColor={isLight ? '#e4e4e7' : 'rgba(255,255,255,0.12)'}
                  format={() => (
                    <span
                      style={{
                        fontSize: compact ? (showUnlimited ? 9 : 8) : (showUnlimited ? 11 : 10),
                        fontWeight: 600,
                        color: isLight ? 'rgba(0,0,0,0.72)' : 'rgba(255,255,255,0.88)',
                        lineHeight: 1,
                      }}
                    >
                      {showUnlimited ? '∞' : `${pct}%`}
                    </span>
                  )}
                />
                <span style={labelStyle}>{showUnlimited ? t('channels.unlimited_short', '无限') : item.label}</span>
              </div>
            </Tooltip>
          );
        })}
      </div>
    );
  };

  const fmtChannelTime = (raw?: string | null) => {
    if (!raw) return '-';
    const d = new Date(raw);
    return Number.isNaN(d.getTime())
      ? raw
      : d.toLocaleString('zh-CN', { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' });
  };

  const renderStorageRelayBadge = (record: Channel) => {
    const cfg = parseChannelConfig(record);
    const st = resolveChannelStorageStatus(cfg, siteStorage);
    if (!st) return null;
    const badgeStyle: React.CSSProperties = {
      margin: 0, padding: '0 5px', fontSize: 10, height: 18, lineHeight: '16px', borderRadius: 4, flexShrink: 0,
    };
    if (!st.providerKey) {
      const tip = st.defaultDisabled
        ? t('channels.relay_badge_disabled_tip', '站点默认存储已停用，转存未生效（点击配置）')
        : t('channels.relay_badge_unconfigured_tip', '站点未配置存储桶，转存未生效（点击配置）');
      return (
        <Tooltip title={tip}>
          <Tag
            color="warning"
            onClick={(e) => { e.stopPropagation(); onOpenStorageSettings(); }}
            style={{ ...badgeStyle, cursor: 'pointer' }}
          >
            {t('channels.relay_badge_missing', '转存未配桶')}
          </Tag>
        </Tooltip>
      );
    }
    const provider = getStorageProvider(st.providerKey);
    const displayLabel = st.profileName
      ? `${st.profileName} (${provider.shortName}${st.bucket ? ` · ${st.bucket}` : ''})`
      : provider.name;
    const days = Number(cfg.tos_storage_days ?? 1);
    const ttlText = days === 0
      ? t('channels.ttl_forever_short', '永久保留')
      : t('channels.ttl_days_short', '保留 {{days}} 天', { days });
    const shortTag =
      st.isCustomPinned && st.profileName && st.profileName !== provider.name
        ? st.profileName.length > 10
          ? `${st.profileName.slice(0, 10)}…`
          : st.profileName
        : provider.shortName;
    const tipText = st.pinnedMissing
      ? t('channels.relay_badge_fallback_tip', '原指定存储已移除，当前自动回退站点默认（{{provider}} · {{ttl}}）', {
          provider: displayLabel,
          ttl: ttlText,
        })
      : st.isCustomPinned
        ? t('channels.relay_badge_pinned_tip', '已开启转存 · 指定存储：{{provider}} · {{ttl}}', {
            provider: displayLabel,
            ttl: ttlText,
          })
        : t('channels.relay_badge_default_tip', '已开启转存 · 跟随站点默认：{{provider}} · {{ttl}}', {
            provider: displayLabel,
            ttl: ttlText,
          });
    return (
      <Tooltip title={tipText}>
        <Tag
          color={st.pinnedMissing ? 'warning' : undefined}
          style={
            st.pinnedMissing
              ? badgeStyle
              : {
                  ...badgeStyle,
                  background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)',
                  color: isLight ? '#52525b' : '#d4d4d8',
                  border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.12)',
                }
          }
        >
          {t('channels.relay_badge_ready', '转存 · {{short}}', { short: shortTag })}
        </Tag>
      </Tooltip>
    );
  };

  const renderSortOrderPill = (record: Channel, mode: 'table' | 'card' | 'mobile') => {
    const order = record.sort_order ?? 0;
    const managed = isTkeapiManagedResource(record);
    return (
      <Text
        editable={
          managed
            ? false
            : {
                tooltip: false,
                text: String(order),
                onChange: (newVal) => {
                  const num = parseInt(newVal.trim(), 10);
                  handleUpdateSortOrder(record.id, isNaN(num) ? 0 : num);
                },
              }
        }
        style={
          mode === 'mobile'
            ? { fontFamily: 'monospace', fontSize: 12, fontWeight: 600, color: order > 0 ? '#1677ff' : undefined }
            : {
                fontFamily: 'monospace',
                fontSize: mode === 'card' ? 11 : 12,
                fontWeight: 600,
                padding: mode === 'card' ? '0 5px' : '2px 8px',
                borderRadius: mode === 'card' ? 4 : 6,
                whiteSpace: 'nowrap',
                background: order > 0 ? 'rgba(59, 130, 246, 0.08)' : 'rgba(128, 128, 128, 0.06)',
                color: order > 0 ? '#2563eb' : 'var(--text-secondary, #8c8c8c)',
                border: order > 0 ? '1px solid rgba(59, 130, 246, 0.2)' : '1px solid rgba(128, 128, 128, 0.15)',
                cursor: managed ? 'default' : 'pointer',
                ...(mode === 'card' ? { lineHeight: '16px' } : { transition: 'all 0.2s' }),
              }
        }
      >
        {order}
      </Text>
    );
  };

  const renderActionButtons = (
    record: Channel,
    btnClassName?: string,
    includeToggle = true,
    iconFontSize?: number,
  ) => {
    const iconStyle = iconFontSize ? { fontSize: iconFontSize } : undefined;
    if (isTkeapiManagedResource(record)) {
      return (
        <Space size={4}>
          <Tooltip title={t('common.test', '测试')}>
            <Button
              type="text"
              size="small"
              className={btnClassName}
              icon={<ExperimentOutlined style={iconStyle} />}
              onClick={() => handleTest(record)}
            />
          </Tooltip>
          <Tooltip
            title={t(
              'channels.tkeapi_managed_group_readonly_tip',
              '由「TKEAPI模型源运营」插件自动托管，支持渠道测试，如需调整配置请前往插件管理',
            )}
          >
            <Tag icon={<LockOutlined />} style={{ margin: 0, fontSize: includeToggle ? 11 : 10, borderRadius: 4 }}>
              {t('channels.readonly_tag', '只读')}
            </Tag>
          </Tooltip>
          <Tooltip title={t('channels.go_tkeapi_model_source', '前往 TKEAPI模型源运营 管理')}>
            <Button
              type="link"
              size="small"
              icon={<ExportOutlined style={iconStyle} />}
              style={{ padding: '0 4px', fontSize: includeToggle ? 12 : 11, height: 22 }}
              onClick={onOpenTkeapiPlugin}
            >
              {includeToggle ? t('channels.manage_in_plugin', '插件管理') : t('channels.plugin_short', '插件')}
            </Button>
          </Tooltip>
        </Space>
      );
    }
    const autoDisabled = record.status === 0
      ? getChannelDisabledDisplay(t, parseChannelConfig(record)?.disable_reason)
      : null;
    return (
      <>
        {includeToggle && (
          <Tooltip title={record.status === 1 ? t('channels.click_to_disable', '点击禁用') : t('channels.click_to_enable', '点击启用')}>
            <Button
              type="text"
              size="small"
              className={btnClassName}
              icon={record.status === 1
                ? <PlayCircleOutlined style={{ ...iconStyle, color: isLight ? '#18181b' : '#f4f4f5' }} />
                : <StopOutlined style={{ ...iconStyle, color: autoDisabled ? '#fa541c' : (isLight ? '#a1a1aa' : '#71717a') }} />}
              onClick={() => handleToggleStatus(record)}
            />
          </Tooltip>
        )}
        {autoDisabled && (
          <Popconfirm
            title={t('channels.confirm_convert_manual_disable', '转为手动永久禁用？')}
            description={t('channels.convert_manual_disable_desc', '转为手动禁用后，即使后续额度重置、调高或跨周期刷新也不会自动恢复启用')}
            onConfirm={() => handleConvertToManualDisable(record)}
            okText={t('common.confirm', '确定')}
            cancelText={t('common.cancel', '取消')}
          >
            <Tooltip title={t('channels.convert_manual_disable_tip', '转为手动永久禁用（不再随额度恢复自动启用）')}>
              <Button
                type="text"
                size="small"
                className={btnClassName}
                icon={<LockOutlined style={{ ...iconStyle, color: '#fa541c' }} />}
              />
            </Tooltip>
          </Popconfirm>
        )}
        {(record.provider_type === 'high_availability_group' || hasChannelMeltdown(record.id)) && (
          <Tooltip title={t('channels.reset_meltdown', '重置熔断')}>
            <Button
              type="text"
              size="small"
              className={btnClassName}
              icon={<ReloadOutlined style={{ ...iconStyle, color: isLight ? '#52525b' : '#a1a1aa' }} />}
              onClick={() => handleResetMeltdown(record.id)}
              loading={meltdownLoading[record.id]}
            />
          </Tooltip>
        )}
        <Tooltip title={t('common.test', '测试')}>
          <Button
            type="text"
            size="small"
            className={btnClassName}
            icon={<ExperimentOutlined style={iconStyle} />}
            onClick={() => handleTest(record)}
          />
        </Tooltip>
        <Tooltip title={t('channels.simulate_billing_short', '计费模拟')}>
          <Button
            type="text"
            size="small"
            className={btnClassName}
            icon={<CalculatorOutlined style={iconStyle} />}
            onClick={() => setSimulatingChannel(record)}
          />
        </Tooltip>
        <Popconfirm title={t('channels.confirm_reset_quota', '确定清零该渠道的总/日/周/月已用额度吗？')} onConfirm={() => handleResetQuota(record.id)}>
          <Tooltip title={t('channels.reset_quota', '清零额度')}>
            <Button type="text" size="small" className={btnClassName} icon={<ClearOutlined style={iconStyle} />} />
          </Tooltip>
        </Popconfirm>
        <Tooltip title={t('common.edit', '编辑')}>
          <Button type="text" size="small" className={btnClassName} icon={<EditOutlined style={iconStyle} />} onClick={() => handleEdit(record)} />
        </Tooltip>
        <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
          <Tooltip title={t('common.delete', '删除')}>
            <Button type="text" size="small" className={btnClassName} icon={<DeleteOutlined style={iconStyle} />} danger />
          </Tooltip>
        </Popconfirm>
      </>
    );
  };

  const columns = [
    {
      title: t('channels.col_group_name', '渠道分组名称'),
      key: 'name_and_aid',
      width: 210,
      render: (_: any, record: Channel) => {
        const managed = isTkeapiManagedResource(record);
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 120 }}>
            <Text strong style={{ fontSize: 13, lineHeight: 1.25 }}>{record.name}</Text>
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
              <Text type="secondary" style={{ fontSize: 11, lineHeight: 1.2, fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace', opacity: 0.75 }}>
                AID: {record.group_aid || '-'}
              </Text>
              {managed && (
                <Tooltip
                  title={t(
                    'channels.tkeapi_managed_group_tag_tip',
                    '由「TKEAPI模型源运营」插件自动创建并托管（源：{{source}}），仅支持查看状态，不可在此编辑',
                    { source: record.managed_source_name || record.name },
                  )}
                >
                  <Tag
                    color="cyan"
                    icon={<LockOutlined />}
                    style={{ margin: 0, padding: '0 5px', fontSize: 10, height: 18, lineHeight: '16px', borderRadius: 4 }}
                  >
                    {t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')}
                  </Tag>
                </Tooltip>
              )}
              {renderStorageRelayBadge(record)}
            </div>
          </div>
        );
      },
    },
    {
      title: t('common.status', '状态'),
      dataIndex: 'status',
      key: 'status',
      width: 112,
      render: (status: number, record: Channel) => {
        const autoDisabled = status === 0
          ? getChannelDisabledDisplay(t, parseChannelConfig(record)?.disable_reason)
          : null;
        if (autoDisabled) {
          return (
            <Tooltip title={autoDisabled.tooltip}>
              <Space size={5} style={{ color: '#d4380d' }}>
                <div style={{ width: 6, height: 6, borderRadius: '50%', backgroundColor: '#fa541c', flexShrink: 0 }} />
                <span style={{ fontSize: 12, fontWeight: 500, whiteSpace: 'nowrap' }}>{autoDisabled.label}</span>
              </Space>
            </Tooltip>
          );
        }
        return (
          <Space size={6} style={{ color: status === 1 ? (isLight ? '#18181b' : '#f4f4f5') : (isLight ? '#a1a1aa' : '#71717a') }}>
            <div style={{ width: 6, height: 6, borderRadius: '50%', backgroundColor: status === 1 ? (isLight ? '#18181b' : '#f4f4f5') : (isLight ? '#d4d4d8' : '#3f3f46') }} />
            <span style={{ fontSize: 12, fontWeight: status === 1 ? 500 : 400 }}>{status === 1 ? t('channels.status_enabled', '启用') : t('channels.status_disabled', '禁用')}</span>
          </Space>
        );
      },
    },
    {
      title: t('channels.col_bound_models', '绑定模型'),
      key: 'bound_models',
      width: 105,
      align: 'center' as const,
      sorter: (a: Channel, b: Channel) => channelBoundModels(a).length - channelBoundModels(b).length,
      render: (_: unknown, record: Channel) => renderBoundModels(record),
    },
    {
      title: t('channels.priority', '优先级'),
      dataIndex: 'priority',
      key: 'priority',
      width: 75,
      sorter: (a: Channel, b: Channel) => (a.priority || 0) - (b.priority || 0),
      render: (priority: number) => <Text type="secondary" style={{ fontSize: 12 }}>{priority || 0}</Text>,
    },
    {
      title: t('channels.col_supported_levels', '支持等级'),
      key: 'user_groups',
      width: 150,
      render: (_: any, record: Channel) => {
        const groups = record.user_groups || [];
        const excludeGroups = record.exclude_user_groups || [];
        const isExclude = excludeGroups.length > 0;
        const list = isExclude ? excludeGroups : groups;
        const tagStyle: React.CSSProperties = { borderRadius: 4, margin: 0, padding: '0 5px', fontSize: 11, height: 19, lineHeight: '17px' };
        if (list.length === 0) {
          return <Tag style={{ ...tagStyle, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#18181b' : '#f4f4f5', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)', fontWeight: 500 }}>{t('channels.all_levels', '全部等级')}</Tag>;
        }
        const visible = list.slice(0, 2);
        const hiddenCount = list.length - visible.length;
        const allNames = list.map((id: string) => resolveUserLevelMeta(id).tagText).join(', ');
        return (
          <div style={{ display: 'flex', flexWrap: 'nowrap', gap: 3, alignItems: 'center' }}>
            {isExclude && (
              <Tag style={{ ...tagStyle, background: isLight ? '#18181b' : '#f4f4f5', color: isLight ? '#ffffff' : '#18181b', border: 'none', fontWeight: 600 }}>{t('channels.exclude_tag', '排除')}</Tag>
            )}
            {visible.map((id: string) => {
              const meta = resolveUserLevelMeta(id);
              const isInvalid = !meta.exists || meta.isDisabled;
              const style: React.CSSProperties = isInvalid
                ? { ...tagStyle, background: 'transparent', color: isLight ? '#a1a1aa' : '#71717a', border: isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46' }
                : isExclude
                  ? { ...tagStyle, background: 'transparent', color: isLight ? '#71717a' : '#a1a1aa', border: isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46' }
                  : { ...tagStyle, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#27272a' : '#e4e4e7', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)' };
              const tip = !meta.exists
                ? t('channels.level_deleted_tip', '该用户等级已删除 ({{name}})', { name: meta.name })
                : meta.isDisabled
                  ? t('channels.level_disabled_tip', '{{name}} (ULID: {{ulid}} · 已禁用)', { name: meta.name, ulid: meta.ulid })
                  : `${meta.name} (ULID: ${meta.ulid} · ${meta.discountText}${meta.hasLevelDisc ? '' : ` ${t('channels.rate_not_enabled', '倍率未启用')}`})`;
              return (
                <Tooltip key={id} title={tip}>
                  <Tag style={style}>{meta.tagText}</Tag>
                </Tooltip>
              );
            })}
            {hiddenCount > 0 && (
              <Tooltip title={`${isExclude ? t('channels.exclude_levels_label', '排除等级') : t('channels.allow_levels_label', '允许等级')}: ${allNames}`}>
                <Tag style={{ ...tagStyle, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#71717a' : '#a1a1aa', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)', cursor: 'pointer' }}>+{hiddenCount}</Tag>
              </Tooltip>
            )}
          </div>
        );
      },
    },
    {
      title: t('channels.col_quota', '消耗 / 额度'),
      key: 'quota',
      width: 140,
      render: (_: any, record: Channel) => renderQuotaRings(record, true),
    },
    {
      title: t('channels.col_upstream', '使用上游'),
      key: 'upstream',
      width: 240,
      filters: [
        { text: t('channels.preset_channel_tag', '预设渠道'), value: 'preset' },
        { text: t('channels.ha_channel_filter', '高可用渠道'), value: 'ha' },
        { text: t('channels.tkeapi_model_source_tag', 'TKEAPI模型源'), value: 'tkeapi_model_source' },
      ],
      onFilter: (value: any, record: Channel) => {
        if (value === 'tkeapi_model_source') {
          return isTkeapiManagedResource(record);
        }
        if (value === 'preset') {
          return !isTkeapiManagedResource(record) && record.provider_type !== 'high_availability_group' && !!record.preset_id;
        }
        if (value === 'ha') {
          return record.provider_type === 'high_availability_group';
        }
        return true;
      },
      render: (_: any, record: Channel) => {
        const tagStyle: React.CSSProperties = {
          borderRadius: 4,
          margin: 0,
          padding: '0 5px',
          fontSize: 10,
          height: 18,
          lineHeight: '16px',
          flexShrink: 0,
          background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)',
          color: isLight ? '#18181b' : '#f4f4f5',
          border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)',
        };
        if (record.provider_type === 'high_availability_group') {
          const parsed = parseChannelConfig(record);
          const subIds: any[] = Array.isArray(parsed.sub_channels) ? parsed.sub_channels : [];
          const subCount = subIds.length;
          const meltdown = meltdownMap[record.id];
          const meltedSubs = (meltdown?.sub_channels || []).filter((s: any) => s.is_melted);
          const totalSubs = (meltdown?.sub_channels || []).length || subCount;
          const quotaClosedSubs = subIds.filter((id: any) => {
            const ov = parsed?.upstream_overrides?.[String(id)];
            return ov?.status === 0 && typeof ov?.disable_reason === 'string' && ov.disable_reason.startsWith('quota_exhausted');
          }).length;
          return (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                <Popover
                  placement="bottom"
                  trigger={['hover', 'click']}
                  title={
                    <div style={{ fontSize: 12, fontWeight: 600, paddingBottom: 4 }}>
                      {t('channels.bound_upstreams_count', '已绑定的上游渠道 ({{count}})', { count: subCount })}
                    </div>
                  }
                  content={
                    subCount > 0 ? (
                      <div style={{ maxHeight: 260, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 6, minWidth: 280, maxWidth: 420 }}>
                        {subIds.map((id: any) => {
                          const p = presetMap.get(Number(id));
                          const disabled = p && (p.status ?? 1) !== 1;
                          const eff = p ? computeEffectiveUpstreamSchedule(p, parsed) : null;
                          const rawOv = parsed?.upstream_overrides?.[String(id)];
                          const isGroupEnabled = eff ? eff.isGroupEnabled : rawOv?.status !== 0;
                          const rawDisableReason = eff ? eff.disableReason : rawOv?.disable_reason;
                          const isQuotaAutoClosed = !isGroupEnabled && typeof rawDisableReason === 'string' && rawDisableReason.startsWith('quota_exhausted');
                          const disabledDisplay = !isGroupEnabled ? getGroupDisabledDisplay(t, rawDisableReason) : null;
                          const subMelt = (meltdown?.sub_channels || []).find((s: any) => Number(s.config_id) === Number(id));
                          const isSubMelted = isGroupEnabled && Boolean(subMelt?.is_melted);
                          const isSubDemoted = isSubMelted && Boolean(subMelt?.is_demoted);
                          const subRemaining = subMelt?.remaining_seconds || 0;
                          const loadKey = `${record.id}-${id}`;
                          return (
                            <div
                              key={id}
                              style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 8,
                                padding: '5px 8px',
                                borderRadius: 6,
                                background: isSubMelted
                                  ? (isSubDemoted
                                      ? (isLight ? 'rgba(250,140,22,0.06)' : 'rgba(250,140,22,0.12)')
                                      : (isLight ? 'rgba(255,77,79,0.06)' : 'rgba(255,77,79,0.12)'))
                                  : (isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)'),
                                border: isSubMelted
                                  ? (isSubDemoted ? '1px solid rgba(250,140,22,0.35)' : '1px solid rgba(255,77,79,0.35)')
                                  : (isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.08)'),
                                opacity: disabled || !isGroupEnabled ? 0.72 : 1,
                              }}
                            >
                              <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, flex: 1 }}>
                                <span
                                  style={{
                                    fontSize: 12,
                                    fontWeight: 500,
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                    whiteSpace: 'nowrap',
                                    color: disabled || !isGroupEnabled ? 'var(--text-secondary, #8c8c8c)' : undefined,
                                  }}
                                  title={p ? p.name : t('channels.unknown_channel_id', '未知渠道 (ID: {{id}})', { id })}
                                >
                                  {p ? p.name : t('channels.unknown_channel_id', '未知渠道 (ID: {{id}})', { id })}
                                </span>
                                {disabled && (
                                  <Tag style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '14px', height: 16, borderRadius: 2, flexShrink: 0, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#71717a' : '#a1a1aa', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>
                                    {t('common.disabled', '已禁用')}
                                  </Tag>
                                )}
                                {disabledDisplay && (
                                  <Tooltip title={disabledDisplay.tooltip}>
                                    <Tag color={disabledDisplay.color} style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '14px', height: 16, borderRadius: 2, flexShrink: 0 }}>
                                      {disabledDisplay.label}
                                    </Tag>
                                  </Tooltip>
                                )}
                                {isSubMelted && (
                                  <Tooltip
                                    title={
                                      isSubDemoted
                                        ? t('channels.sub_demoted_tip', '连续软故障已自动降级（排在正常渠道之后兜底；冷却到期后单飞探测连续 2 次成功自动恢复正常优先级）')
                                        : t('channels.sub_hard_melted_tip', '鉴权/余额硬熔断或手动熔断隔离中')
                                    }
                                  >
                                    <Tag color={isSubDemoted ? 'warning' : 'error'} style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '14px', height: 16, borderRadius: 2, flexShrink: 0 }}>
                                      {isSubDemoted ? (subRemaining > 0 ? t('channels.demoted_seconds', '降级 {{sec}}s', { sec: subRemaining }) : t('channels.demoted_pending_probe', '降级待探')) : t('channels.melted_seconds', '熔断 {{sec}}s', { sec: subRemaining })}
                                    </Tag>
                                  </Tooltip>
                                )}
                              </div>
                              <Space size={4} style={{ flexShrink: 0, alignItems: 'center' }}>
                                {eff && (
                                  <Tag
                                    color={eff.customPriority !== undefined || eff.customWeight !== undefined || eff.customRpmLimit !== undefined ? 'blue' : undefined}
                                    style={{
                                      margin: 0,
                                      fontSize: 10,
                                      padding: '0 4px',
                                      lineHeight: '14px',
                                      height: 16,
                                      borderRadius: 2,
                                      fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                                    }}
                                  >
                                    P:{eff.priority} W:{eff.weight}{eff.rpmLimit > 0 ? ` RPM:${eff.rpmLimit}` : ''} {eff.rate}x
                                  </Tag>
                                )}
                                <Text
                                  type="secondary"
                                  style={{
                                    fontSize: 11,
                                    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                                    flexShrink: 0,
                                  }}
                                >
                                  {p?.yid ? `YID: ${p.yid}` : `ID: ${id}`}
                                </Text>
                                {isQuotaAutoClosed && !isTkeapiManagedResource(record) && (
                                  <Popconfirm
                                    title={t('channels.confirm_convert_sub_manual_disable', '转为手动永久关闭？')}
                                    description={t('channels.convert_sub_manual_disable_desc', '转为手动关闭后，即使后续该上游额度恢复也不会自动重新开启')}
                                    onConfirm={() => handleToggleSubChannelStatus(record.id, Number(id), false)}
                                    okText={t('common.confirm', '确定')}
                                    cancelText={t('common.cancel', '取消')}
                                  >
                                    <Tooltip title={t('channels.convert_sub_manual_disable_tip', '转为手动关闭（后续额度恢复也不自动开启）')}>
                                      <Button
                                        type="link"
                                        size="small"
                                        loading={Boolean(subMeltLoading[loadKey])}
                                        style={{ padding: 0, height: 18, fontSize: 11, color: '#fa541c' }}
                                      >
                                        {t('channels.convert_manual_short', '转手动关')}
                                      </Button>
                                    </Tooltip>
                                  </Popconfirm>
                                )}
                                <Tooltip title={isGroupEnabled ? t('channels.group_upstream_enabled_tip', '当前分组已启用该上游（熔断遵循高可用策略），点击关闭后不参与本组调用') : t('channels.group_upstream_disabled_tip', '当前分组已关闭该上游（不参与调用），点击在当前分组启用')}>
                                  <Switch
                                    size="small"
                                    checked={isGroupEnabled}
                                    disabled={isTkeapiManagedResource(record)}
                                    loading={Boolean(subMeltLoading[loadKey])}
                                    onChange={(checked) => handleToggleSubChannelStatus(record.id, Number(id), checked)}
                                  />
                                </Tooltip>
                              </Space>
                            </div>
                          );
                        })}
                      </div>
                    ) : (
                      <Text type="secondary" style={{ fontSize: 12 }}>{t('channels.no_bound_upstream', '未绑定上游渠道')}</Text>
                    )
                  }
                >
                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, cursor: 'pointer' }}>
                    <Tag style={{
                      ...tagStyle,
                      background: activePlugins['high_availability_channel'] ? (isLight ? '#18181b' : '#f4f4f5') : 'transparent',
                      color: activePlugins['high_availability_channel'] ? (isLight ? '#ffffff' : '#18181b') : (isLight ? '#71717a' : '#a1a1aa'),
                      border: activePlugins['high_availability_channel'] ? 'none' : (isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46'),
                      fontWeight: 600,
                      cursor: 'pointer',
                    }}>
                      {activePlugins['high_availability_channel'] ? t('channels.ha_short', '高可用') : t('channels.ha_not_enabled', '高可用未开启')}
                    </Tag>
                    <Tag style={{ ...tagStyle, fontWeight: 600, cursor: 'pointer' }}>HA {subCount}</Tag>
                  </span>
                </Popover>
                {quotaClosedSubs > 0 && (
                  <Tooltip title={t('channels.ha_quota_closed_count_tip', '有 {{count}} 个上游因额度耗尽已自动关闭', { count: quotaClosedSubs })}>
                    <Tag
                      color="volcano"
                      style={{
                        margin: 0,
                        padding: '0 5px',
                        fontSize: 10,
                        height: 18,
                        lineHeight: '16px',
                        borderRadius: 4,
                        fontWeight: 500,
                      }}
                    >
                      {t('channels.group_disabled_quota_short', '额度关')} {quotaClosedSubs}/{totalSubs}
                    </Tag>
                  </Tooltip>
                )}
                {meltedSubs.length > 0 && (() => {
                  const allDemoted = meltedSubs.every((s: any) => s.is_demoted);
                  return (
                    <Tag
                      color={allDemoted ? 'warning' : 'error'}
                      style={{
                        margin: 0,
                        padding: '0 5px',
                        fontSize: 10,
                        height: 18,
                        lineHeight: '16px',
                        borderRadius: 4,
                        fontWeight: 500,
                      }}
                    >
                      {allDemoted ? t('channels.demoted_short', '降级') : t('channels.melted_short', '熔断')} {meltedSubs.length}/{totalSubs}
                    </Tag>
                  );
                })()}
              </div>
            </div>
          );
        }
        const chMelt = meltdownMap[record.id]?.channel_meltdown;
        const chMeltTag = chMelt?.is_melted ? (
          <Tag color="error" style={{ ...tagStyle, border: undefined, fontWeight: 500 }}>
            {t('channels.melted_short', '熔断')} {formatMeltdownRemain(chMelt.remaining_seconds || 0)}
          </Tag>
        ) : null;
        if (record.provider_type === 'volcengine' || record.provider_type === 'comfyui') {
          const isVolc = record.provider_type === 'volcengine';
          const { name, baseUrl } = isVolc ? resolveVolcEnhanceUpstream(record) : resolveComfyuiUpstream(record);
          return (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 1, maxWidth: 260 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                <Tag style={tagStyle}>{isVolc ? t('logs.type_encapsulation', '封装') : 'ComfyUI'}</Tag>
                <Text strong style={{ fontSize: 12, lineHeight: 1.25 }} ellipsis={{ tooltip: name }}>{name}</Text>
                {chMeltTag}
              </div>
              {baseUrl ? (
                <Text type="secondary" style={{ fontSize: 11, lineHeight: 1.2 }} ellipsis={{ tooltip: baseUrl }}>
                  {baseUrl}
                </Text>
              ) : null}
            </div>
          );
        }
        if (record.preset_id) {
          const preset = presetMap.get(Number(record.preset_id));
          const presetDisabled = preset && (preset.status ?? 1) !== 1;
          const managed = isTkeapiManagedResource(record);
          return (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                {managed ? (
                  <Tag color="cyan" icon={<LockOutlined />} style={{ margin: 0, padding: '0 5px', fontSize: 10, height: 18, lineHeight: '16px', borderRadius: 4, flexShrink: 0 }}>
                    {t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')}
                  </Tag>
                ) : (
                  <Tag style={tagStyle}>{t('channels.preset_channel_tag', '预设渠道')}</Tag>
                )}
                <Tag style={{ ...tagStyle, fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace' }}>
                  {preset?.yid ? `YID: ${preset.yid}` : `ID: ${record.preset_id}`}
                </Tag>
                {presetDisabled && (
                  <Tag style={{ ...tagStyle, background: 'transparent', color: isLight ? '#a1a1aa' : '#71717a', border: isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46' }}>
                    {t('common.disabled', '已禁用')}
                  </Tag>
                )}
                {chMeltTag}
              </div>
              <Text strong style={{ fontSize: 12, lineHeight: 1.25 }}>{preset ? preset.name : t('channels.unknown_preset', '未知预设')}</Text>
            </div>
          );
        }
        return <Text type="secondary" style={{ fontSize: 12 }}>-</Text>;
      },
    },
    {
      title: t('channels.col_category', '渠道分类'),
      dataIndex: 'category_id',
      key: 'category_id',
      width: 120,
      render: (categoryId: number | null) => {
        const name = resolveCategoryName(categoryId);
        return name ? (
          <Tag title={name} style={{ margin: 0, padding: '0 5px', fontSize: 11, height: 19, lineHeight: '17px', borderRadius: 4, maxWidth: '100%', overflow: 'hidden', textOverflow: 'ellipsis', verticalAlign: 'middle' }}>
            {name}
          </Tag>
        ) : <Text type="secondary" style={{ fontSize: 12 }}>-</Text>;
      },
    },
    {
      title: t('channels.col_updated_used_time', '修改使用时间'),
      dataIndex: 'updated_at',
      key: 'updated_at',
      width: 225,
      sorter: (a: Channel, b: Channel) => {
        const ta = a.updated_at || a.created_at || '';
        const tb = b.updated_at || b.created_at || '';
        return ta.localeCompare(tb);
      },
      render: (timeVal: string, record: Channel) => {
        const modTime = timeVal || record.created_at;
        const usedTime = record.last_used_at;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
            <Text type="secondary" style={{ fontSize: 12, lineHeight: 1.25, whiteSpace: 'nowrap' }}>
              {t('channels.modified_prefix', '修改:')} {modTime ? fmtChannelTime(modTime) : '-'}
            </Text>
            <Text type="secondary" style={{ fontSize: 12, lineHeight: 1.25, whiteSpace: 'nowrap' }}>
              {t('channels.used_prefix', '使用:')} {usedTime ? fmtChannelTime(usedTime) : t('channels.never_used', '未使用')}
            </Text>
          </div>
        );
      },
    },
    {
      title: t('channels.col_sort_order', '页面排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 90,
      align: 'center' as const,
      sorter: (a: Channel, b: Channel) => (a.sort_order || 0) - (b.sort_order || 0),
      render: (_sort_order: number, record: Channel) => (
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          {renderSortOrderPill(record, 'table')}
        </div>
      ),
    },
    {
      title: t('common.actions', '操作'),
      key: 'actions',
      align: 'center' as const,
      width: 190,
      fixed: 'right' as const,
      render: (_: unknown, record: Channel) => (
        <Space size={2} style={{ justifyContent: 'center', width: '100%' }}>
          {renderActionButtons(record, 'channel-table-action-btn', true)}
        </Space>
      ),
    },
  ];

  const listStyles = (
    <style>{`
      .channel-card-disabled { opacity: 0.62; filter: grayscale(18%); }
      .channels-grid-list .ant-list-items { display: grid !important; grid-template-columns: repeat(auto-fill, minmax(max(248px, calc(100% / 6)), 1fr)) !important; gap: 10px !important; }
      .channels-grid-list .ant-list-item { margin: 0 !important; padding: 0 !important; width: 100% !important; border-block-end: none !important; }
      .channel-dash-card { transition: border-color 0.15s ease, box-shadow 0.15s ease, transform 0.15s ease; cursor: default; }
      .channel-dash-card:hover { border-color: ${isLight ? 'rgba(22,119,255,0.35)' : 'rgba(105,177,255,0.35)'} !important; box-shadow: ${isLight ? '0 4px 14px rgba(15,23,42,0.08)' : '0 4px 16px rgba(0,0,0,0.35)'} !important; transform: translateY(-1px); }
      .channel-dash-card .channel-dash-actions { opacity: 0.72; transition: opacity 0.15s ease; }
      .channel-dash-card:hover .channel-dash-actions { opacity: 1; }
      .channel-dash-card .channel-dash-action-btn { width: 24px !important; height: 24px !important; min-width: 24px !important; padding: 0 !important; display: inline-flex !important; align-items: center; justify-content: center; border-radius: 6px !important; }
      .channel-dash-card .channel-dash-action-btn:hover, .channel-table-action-btn:hover { background: ${isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.08)'} !important; }
      @keyframes meltdownPulse { 0%, 100% { opacity: 1; box-shadow: 0 0 0 0 rgba(255, 77, 79, 0.5); } 50% { opacity: 0.6; box-shadow: 0 0 0 4px rgba(255, 77, 79, 0); } }
      .meltdown-pulse-dot { animation: meltdownPulse 1.5s ease-in-out infinite; }
      .channel-groups-table .ant-table, .channel-groups-table .ant-table-container, .channel-groups-table .ant-table-content, .channel-groups-table table { border-collapse: collapse !important; border-spacing: 0 !important; }
      .channel-groups-table .ant-table-content { overflow-x: auto !important; scrollbar-width: none !important; }
      .channel-groups-table .ant-table-content::-webkit-scrollbar, .channel-groups-table .ant-table-thead > tr > th::before { display: none !important; height: 0 !important; }
      .channel-groups-table .ant-table-thead, .channel-groups-table .ant-table-thead > tr { height: 28px !important; background: ${isLight ? '#f9fafb' : '#18181b'} !important; }
      .channel-groups-table .ant-table-thead > tr > th, .channel-groups-table .ant-table-thead > tr > th.ant-table-cell { padding: 3px 8px !important; height: 28px !important; line-height: 20px !important; font-size: 12px !important; font-weight: 600 !important; white-space: nowrap !important; background: ${isLight ? '#f9fafb' : '#18181b'} !important; border-bottom: 1px solid ${isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.08)'} !important; color: ${isLight ? '#64748b' : '#a1a1aa'} !important; }
      .channel-groups-table .ant-table-thead .ant-table-column-sorters { padding: 0 !important; margin: 0 !important; height: 20px !important; display: inline-flex !important; align-items: center !important; }
      .channel-groups-table .ant-table-thead .ant-table-column-title { line-height: 20px !important; font-size: 12px !important; font-weight: 600 !important; }
      .channel-groups-table .ant-table-thead .ant-table-column-sorter { margin-inline-start: 3px !important; font-size: 9px !important; }
      .channel-groups-table .ant-table-tbody { margin: 0 !important; padding: 0 !important; }
      .channel-groups-table .ant-table-tbody > tr { margin: 0 !important; background: transparent !important; }
      .channel-groups-table .ant-table-tbody > tr > td { padding: 4px 8px !important; font-size: 12px !important; border-bottom: 1px solid ${isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.05)'} !important; vertical-align: middle !important; line-height: 1.3 !important; }
      .channel-groups-table .ant-table-tbody > tr:first-child > td { border-top: none !important; }
      .channel-groups-table .ant-table-measure-row, .channel-groups-table .ant-table-measure-row td, .channel-groups-table .ant-table-measure-row th, .channel-groups-table tr.ant-table-measure-row, .channel-groups-table tr.ant-table-measure-row td, .channel-groups-table tr.ant-table-measure-row th, .channel-groups-table tr.ant-table-measure-row .ant-table-cell { padding: 0 !important; height: 0 !important; font-size: 0 !important; line-height: 0 !important; border: none !important; visibility: hidden !important; }
      .channel-groups-table .ant-table-tbody > tr > td.ant-table-cell-fix-left, .channel-groups-table .ant-table-tbody > tr > td.ant-table-cell-fix-right { background: ${isLight ? '#ffffff' : '#141414'} !important; }
      .channel-groups-table .ant-table-tbody > tr:hover > td, .channel-groups-table .ant-table-tbody > tr:hover > td.ant-table-cell-fix-left, .channel-groups-table .ant-table-tbody > tr:hover > td.ant-table-cell-fix-right { background: ${isLight ? '#fafafa' : '#1d1d1d'} !important; }
      .channel-groups-table .ant-table-pagination.ant-pagination { margin: 10px 0 0 0 !important; }
      .channel-table-action-btn { width: 22px !important; height: 22px !important; min-width: 22px !important; padding: 0 !important; display: inline-flex !important; align-items: center; justify-content: center; border-radius: 4px !important; font-size: 12px !important; }
    `}</style>
  );

  if (isXs) {
    return (
      <>
        {listStyles}
        <MobileCardList
        dataSource={currentPageChannels}
        loading={loading}
        rowKey="id"
        pagination={listPagination({
          current: currentPage,
          pageSize,
          total: filteredChannels.length,
          onChange: onPageChange,
        })}
        renderCard={(record: any) => {
          const groups = record.user_groups;
          const excludeGroups = record.exclude_user_groups;
          const managed = isTkeapiManagedResource(record);
          return (
            <MobileCard
              title={
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                  {isBatchEditMode && (
                    <Checkbox
                      checked={batchChecked(record.id)}
                      disabled={managed}
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => toggleBatchKey(record.id, e.target.checked)}
                    />
                  )}
                  <Text strong>{record.name}</Text>
                  {managed && (
                    <Tag color="cyan" icon={<LockOutlined />} style={{ margin: 0, fontSize: 10, padding: '0 5px', borderRadius: 4 }}>
                      {t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')}
                    </Tag>
                  )}
                  {renderStorageRelayBadge(record)}
                </div>
              }
              extra={(() => {
                const mobileAutoDisabled = record.status === 0
                  ? getChannelDisabledDisplay(t, parseChannelConfig(record)?.disable_reason, true)
                  : null;
                if (mobileAutoDisabled) {
                  return (
                    <Tooltip title={mobileAutoDisabled.tooltip}>
                      <Space size={5} style={{ color: '#d4380d' }}>
                        <div style={{ width: 6, height: 6, borderRadius: '50%', backgroundColor: '#fa541c' }} />
                        <span style={{ fontSize: 12, fontWeight: 500 }}>{mobileAutoDisabled.label}</span>
                      </Space>
                    </Tooltip>
                  );
                }
                return (
                  <Space size={6} style={{ color: record.status === 1 ? (isLight ? '#18181b' : '#f4f4f5') : (isLight ? '#a1a1aa' : '#71717a') }}>
                    <div style={{ width: 6, height: 6, borderRadius: '50%', backgroundColor: record.status === 1 ? (isLight ? '#18181b' : '#f4f4f5') : (isLight ? '#d4d4d8' : '#3f3f46') }} />
                    <span style={{ fontSize: 12 }}>{record.status === 1 ? t('common.active') : t('common.disabled')}</span>
                  </Space>
                );
              })()}
            >
              {record.group_aid && <CardRow label="AID"><Text type="secondary">{record.group_aid}</Text></CardRow>}
              <CardRow label={t('channels.col_supported_levels', '支持等级')}>
                {(excludeGroups && excludeGroups.length > 0) || (groups && groups.length > 0) ? (
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, alignItems: 'center' }}>
                    {excludeGroups && excludeGroups.length > 0 && (
                      <Tag style={{ borderRadius: 4, margin: 0, fontSize: 11, background: isLight ? '#18181b' : '#f4f4f5', color: isLight ? '#ffffff' : '#18181b', border: 'none', fontWeight: 600 }}>{t('channels.exclude_tag', '排除')}</Tag>
                    )}
                    {(excludeGroups && excludeGroups.length > 0 ? excludeGroups : groups).map((id: string) => {
                      const meta = resolveUserLevelMeta(id);
                      const isEx = Boolean(excludeGroups && excludeGroups.length > 0);
                      const isInvalid = !meta.exists || meta.isDisabled;
                      return (
                        <Tag
                          key={id}
                          style={{
                            borderRadius: 4,
                            margin: 0,
                            fontSize: 11,
                            background: isEx || isInvalid ? 'transparent' : (isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)'),
                            color: isInvalid ? (isLight ? '#a1a1aa' : '#71717a') : (isEx ? (isLight ? '#71717a' : '#a1a1aa') : (isLight ? '#27272a' : '#e4e4e7')),
                            border: isEx || isInvalid ? (isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46') : (isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)'),
                          }}
                        >
                          {meta.tagText}
                        </Tag>
                      );
                    })}
                  </div>
                ) : (
                  <Tag style={{ borderRadius: 4, margin: 0, fontSize: 11, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#18181b' : '#f4f4f5', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)', fontWeight: 500 }}>{t('channels.all_levels', '全部等级')}</Tag>
                )}
              </CardRow>
              <CardRow label={t('channels.col_bound_models', '绑定模型')}>
                {renderBoundModels(record)}
              </CardRow>
              <CardRow label={t('channels.mobile_quota_label', '已用/额度')}>
                {renderQuotaRings(record)}
              </CardRow>
              <CardRow label={t('channels.col_upstream', '使用上游')}>
                {record.provider_type === 'high_availability_group' ? (
                  (() => {
                    const parsed = parseChannelConfig(record);
                    const subIds: any[] = Array.isArray(parsed.sub_channels) ? parsed.sub_channels : [];
                    const subCount = subIds.length;
                    const quotaClosedSubs = subIds.filter((id: any) => {
                      const ov = parsed?.upstream_overrides?.[String(id)];
                      return ov?.status === 0 && typeof ov?.disable_reason === 'string' && ov.disable_reason.startsWith('quota_exhausted');
                    }).length;
                    return (
                      <Space size={4} wrap>
                        <Tag style={{
                          borderRadius: 4,
                          margin: 0,
                          fontSize: 10,
                          background: activePlugins['high_availability_channel'] ? (isLight ? '#18181b' : '#f4f4f5') : 'transparent',
                          color: activePlugins['high_availability_channel'] ? (isLight ? '#ffffff' : '#18181b') : (isLight ? '#71717a' : '#a1a1aa'),
                          border: activePlugins['high_availability_channel'] ? 'none' : (isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46'),
                          fontWeight: 600,
                        }}>
                          {activePlugins['high_availability_channel'] ? t('channels.ha_short', '高可用') : t('channels.ha_plugin_not_enabled', '高可用插件未开启')}
                        </Tag>
                        <Text style={{ fontSize: 12 }}>
                          {t('channels.ha_group_bound_count', '高可用虚拟渠道组 (已绑定 {{count}} 个渠道)', { count: subCount })}
                        </Text>
                        {quotaClosedSubs > 0 && (
                          <Tooltip title={t('channels.ha_quota_closed_count_tip', '有 {{count}} 个上游因额度耗尽已自动关闭', { count: quotaClosedSubs })}>
                            <Tag color="volcano" style={{ margin: 0, fontSize: 10, padding: '0 5px', borderRadius: 4 }}>
                              {t('channels.group_disabled_quota_short', '额度关')} {quotaClosedSubs}/{subCount}
                            </Tag>
                          </Tooltip>
                        )}
                      </Space>
                    );
                  })()
                ) : record.provider_type === 'volcengine' || record.provider_type === 'comfyui' ? (
                  (() => {
                    const isVolc = record.provider_type === 'volcengine';
                    const { name, baseUrl } = isVolc ? resolveVolcEnhanceUpstream(record) : resolveComfyuiUpstream(record);
                    return (
                      <Space size={4} wrap>
                        <Tag style={{ borderRadius: 4, margin: 0, fontSize: 10, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#18181b' : '#f4f4f5', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)' }}>{isVolc ? t('logs.type_encapsulation', '封装') : 'ComfyUI'}</Tag>
                        <Text style={{ fontSize: 12 }}>
                          {name}{baseUrl ? ` (${baseUrl})` : ''}
                        </Text>
                      </Space>
                    );
                  })()
                ) : record.preset_id ? (
                  (() => {
                    const preset = presetMap.get(Number(record.preset_id));
                    const presetDisabled = preset && (preset.status ?? 1) !== 1;
                    return (
                      <Space size={4} wrap>
                        {managed ? (
                          <Tag color="cyan" icon={<LockOutlined />} style={{ borderRadius: 4, margin: 0, fontSize: 10 }}>
                            {t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')}
                          </Tag>
                        ) : (
                          <Tag style={{ borderRadius: 4, margin: 0, fontSize: 10, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#18181b' : '#f4f4f5', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)' }}>{t('channels.preset_short_tag', '预设')}</Tag>
                        )}
                        {presetDisabled && <Tag style={{ borderRadius: 4, margin: 0, fontSize: 10, background: 'transparent', color: isLight ? '#a1a1aa' : '#71717a', border: isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46' }}>{t('channels.upstream_disabled_tag', '上游已禁用')}</Tag>}
                        <Text style={{ fontSize: 12 }}>
                          {preset?.name || t('channels.unknown_preset', '未知预设')} ({preset?.yid ? `YID: ${preset.yid}` : `ID: ${record.preset_id}`})
                        </Text>
                      </Space>
                    );
                  })()
                ) : (
                  <Text type="secondary">-</Text>
                )}
              </CardRow>
              <CardRow label={t('channels.col_sort_order', '页面排序')}>
                <div style={{ display: 'flex', alignItems: 'center' }}>
                  {renderSortOrderPill(record, 'mobile')}
                </div>
              </CardRow>
              <CardRow label={t('channels.col_category', '渠道分类')}>
                {resolveCategoryName(record.category_id) ? (
                  <Tag style={{ margin: 0 }}>{resolveCategoryName(record.category_id)}</Tag>
                ) : (
                  <Text type="secondary">-</Text>
                )}
              </CardRow>
              <CardRow label={t('channels.priority', '优先级')}>
                <Text type="secondary">{record.priority || 0}</Text>
              </CardRow>

              <CardRow label={t('channels.col_updated_used_time', '修改使用时间')}>
                <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 1 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('channels.modified_prefix', '修改:')} {fmtChannelTime(record.updated_at || record.created_at)}</Text>
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('channels.used_prefix', '使用:')} {record.last_used_at ? fmtChannelTime(record.last_used_at) : t('channels.never_used', '未使用')}</Text>
                </div>
              </CardRow>

              {hasChannelMeltdown(record.id) && (() => {
                const meltdown = meltdownMap[record.id];
                const meltedSubs = (meltdown?.sub_channels || []).filter((s: any) => s.is_melted);
                const totalSubs = (meltdown?.sub_channels || []).length;
                const isHaGroup = record.provider_type === 'high_availability_group' && totalSubs > 0;
                const chRemain = meltdown?.channel_meltdown?.remaining_seconds || 0;
                return (
                  <div style={{
                    background: isLight ? 'rgba(255, 77, 79, 0.04)' : 'rgba(255, 77, 79, 0.08)',
                    borderRadius: 6,
                    padding: '8px 10px',
                    margin: '4px 0',
                    border: isLight ? '1px solid rgba(255, 77, 79, 0.12)' : '1px solid rgba(255, 77, 79, 0.2)',
                  }}>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: isHaGroup ? 6 : 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                        <div className="meltdown-pulse-dot" style={{ width: 7, height: 7, borderRadius: '50%', backgroundColor: '#ff4d4f', flexShrink: 0 }} />
                        <Text style={{ fontSize: 12, color: '#ff4d4f', fontWeight: 500 }}>
                          <ThunderboltOutlined style={{ marginRight: 3 }} />
                          {isHaGroup ? t('channels.melting_subs_count', '熔断中 {{melted}}/{{total}} 个子渠道', { melted: meltedSubs.length, total: totalSubs }) : t('channels.melted_remain_prefix', '熔断 · 剩余 {{remain}}', { remain: formatMeltdownRemain(chRemain) })}
                        </Text>
                      </div>
                      {!managed && (
                        <Popconfirm
                          title={t('channels.confirm_reset_all_meltdown', '确定要重置所有熔断状态吗？')}
                          description={t('channels.reset_meltdown_desc', '重置后将立即恢复可用')}
                          onConfirm={() => handleResetMeltdown(record.id)}
                          okText={t('logs.reset', '重置')}
                          cancelText={t('common.cancel', '取消')}
                        >
                          <Button
                            type="link"
                            size="small"
                            danger
                            loading={meltdownLoading[record.id]}
                            icon={<ReloadOutlined />}
                            style={{ padding: 0, fontSize: 12, height: 20 }}
                          >
                            {t('channels.reset_meltdown', '重置熔断')}
                          </Button>
                        </Popconfirm>
                      )}
                    </div>
                    {meltedSubs.map((sub: any) => (
                      <div key={sub.config_id} style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 12, padding: '2px 0' }}>
                        <Text style={{ fontSize: 12, color: isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }} ellipsis>
                          {sub.name}
                        </Text>
                        <Tag style={{ borderRadius: 4, margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '16px', background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>
                          {t('channels.remain_seconds', '剩余 {{sec}}s', { sec: sub.remaining_seconds })}
                        </Tag>
                      </div>
                    ))}
                  </div>
                );
              })()}

              <CardActions>
                {renderActionButtons(record, undefined, true)}
              </CardActions>
            </MobileCard>
          );
        }}
      />
      </>
    );
  }

  if (viewMode === 'list') {
    return (
      <>
        {listStyles}
        <TableStickyHorizontalScroll isLight={isLight}>
        <Table
          className="channel-groups-table compact-table"
          size="small"
          dataSource={filteredChannels}
          columns={columns}
          rowKey="id"
          loading={loading}
          pagination={listPagination({
            current: currentPage,
            pageSize,
            total: filteredChannels.length,
            onChange: onPageChange,
          })}
          scroll={{ x: 1560 }}
          rowSelection={isBatchEditMode ? {
            selectedRowKeys,
            preserveSelectedRowKeys: true,
            getCheckboxProps: (record: Channel) => ({
              disabled: isTkeapiManagedResource(record),
            }),
            onChange: (keys) => setSelectedRowKeys(keys),
          } : undefined}
        />
      </TableStickyHorizontalScroll>
      </>
    );
  }

  return (
    <>
      {listStyles}
      <List
      className="channels-grid-list"
      dataSource={filteredChannels}
      loading={loading}
      pagination={listPagination({
        current: currentPage,
        pageSize,
        total: filteredChannels.length,
        pageSizeOptions: ['24', '48', '72', '96'],
        size: 'small',
        onChange: onPageChange,
      })}
      renderItem={(record: Channel) => {
        const groups = record.user_groups || [];
        const excludeGroups = record.exclude_user_groups || [];
        const resolveName = (idStr: string) => resolveUserLevelMeta(idStr).tagText;
        const levelIds = excludeGroups.length > 0 ? excludeGroups : groups;
        const levelMode = excludeGroups.length > 0 ? 'exclude' : (!groups.length ? 'all' : 'allow');
        const visibleLevels = levelIds.slice(0, 2);
        const moreLevels = levelIds.length - visibleLevels.length;

        const isHa = record.provider_type === 'high_availability_group';
        const managed = isTkeapiManagedResource(record);
        const hasMeltdown = hasChannelMeltdown(record.id);
        const categoryName = resolveCategoryName(record.category_id);

        let upstreamTag: React.ReactNode = (
          <Tag style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4 }}>{t('channels.no_upstream_tag', '无上游')}</Tag>
        );
        const cardAutoDisabled = record.status === 0
          ? getChannelDisabledDisplay(t, parseChannelConfig(record)?.disable_reason, true)
          : null;
        let cardHaQuotaTag: React.ReactNode = null;
        if (isHa) {
          const parsed = parseChannelConfig(record);
          const subIds = parsed.sub_channels || [];
          let quotaClosedSubs = 0;
          const boundChannels = subIds.map((id: any) => {
            const p = presetMap.get(Number(id));
            const ov = parsed?.upstream_overrides?.[String(id)];
            const isQuotaClosed = ov?.status === 0 && typeof ov?.disable_reason === 'string' && ov.disable_reason.startsWith('quota_exhausted');
            if (isQuotaClosed) quotaClosedSubs += 1;
            const suffix = isQuotaClosed ? ` [${t('channels.group_disabled_quota_tag', '额度已满已关')}]` : '';
            return p
              ? `- ${p.name} (YID: ${p.yid || t('logs.none', '无')})${suffix}`
              : `- ${t('channels.unknown_channel_id', '未知渠道 (ID: {{id}})', { id })}${suffix}`;
          });
          const tip = boundChannels.length > 0
            ? `${t('channels.ha_group_bound_tip_prefix', '高可用虚拟渠道组，已绑定:')}\n${boundChannels.join('\n')}`
            : t('channels.ha_group_unbound_tip', '高可用虚拟渠道组 (未绑定上游)');
          if (quotaClosedSubs > 0) {
            cardHaQuotaTag = (
              <Tooltip title={t('channels.ha_quota_closed_count_tip', '有 {{count}} 个上游因额度耗尽已自动关闭', { count: quotaClosedSubs })}>
                <Tag color="volcano" style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, fontWeight: 500 }}>
                  {t('channels.group_disabled_quota_short', '额度关')} {quotaClosedSubs}/{subIds.length}
                </Tag>
              </Tooltip>
            );
          }
          upstreamTag = (
            <Tooltip title={<div style={{ whiteSpace: 'pre-wrap' }}>{tip}</div>}>
              <Tag style={{
                margin: 0,
                padding: '0 5px',
                fontSize: 10,
                lineHeight: '18px',
                borderRadius: 4,
                background: activePlugins['high_availability_channel'] ? (isLight ? '#18181b' : '#f4f4f5') : 'transparent',
                color: activePlugins['high_availability_channel'] ? (isLight ? '#ffffff' : '#18181b') : (isLight ? '#71717a' : '#a1a1aa'),
                border: activePlugins['high_availability_channel'] ? 'none' : (isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46'),
                fontWeight: 600,
              }}>
                {activePlugins['high_availability_channel'] ? `${t('channels.ha_short', '高可用')} · ${subIds.length}` : t('channels.ha_not_enabled', '高可用未开启')}
              </Tag>
            </Tooltip>
          );
        } else if (record.provider_type === 'volcengine' || record.provider_type === 'comfyui') {
          const isVolc = record.provider_type === 'volcengine';
          const label = isVolc ? t('logs.type_encapsulation', '封装') : 'ComfyUI';
          const { name, baseUrl } = isVolc ? resolveVolcEnhanceUpstream(record) : resolveComfyuiUpstream(record);
          upstreamTag = (
            <Tooltip title={<div style={{ whiteSpace: 'pre-wrap' }}>{baseUrl ? `${label}: ${name}\n${baseUrl}` : `${label}: ${name}`}</div>}>
              <Tag style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#18181b' : '#f4f4f5', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)' }}>{label}</Tag>
            </Tooltip>
          );
        } else if (record.preset_id) {
          const preset = presetMap.get(Number(record.preset_id));
          const presetDisabled = preset && (preset.status ?? 1) !== 1;
          if (managed) {
            upstreamTag = (
              <Tooltip
                title={
                  preset
                    ? `${t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')}: ${preset.name} (YID: ${preset.yid || t('logs.none', '无')})${presetDisabled ? ` · ${t('common.disabled', '已禁用')}` : ''}`
                    : t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')
                }
              >
                <Tag
                  color="cyan"
                  icon={<LockOutlined />}
                  style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4 }}
                >
                  {presetDisabled ? `${t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')} · ${t('common.disabled', '已禁用')}` : t('channels.tkeapi_model_source_tag', 'TKEAPI模型源')}
                </Tag>
              </Tooltip>
            );
          } else {
            upstreamTag = (
              <Tooltip title={preset ? `${t('channels.preset_short_tag', '预设')}: ${preset.name} (YID: ${preset.yid || t('logs.none', '无')})${presetDisabled ? ` · ${t('common.disabled', '已禁用')}` : ''}` : t('channels.unknown_preset', '未知预设')}>
                <Tag style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, background: presetDisabled ? 'transparent' : (isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)'), color: presetDisabled ? (isLight ? '#a1a1aa' : '#71717a') : (isLight ? '#18181b' : '#f4f4f5'), border: presetDisabled ? (isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46') : (isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)') }}>
                  {presetDisabled ? t('channels.upstream_disabled_tag', '上游已禁用') : t('channels.preset_short_tag', '预设')}
                </Tag>
              </Tooltip>
            );
          }
        }

        return (
          <List.Item style={{ height: '100%', marginBottom: 0, width: '100%' }}>
            <Card
              className={`channel-dash-card${record.status === 0 ? ' channel-card-disabled' : ''}`}
              onDoubleClick={() => { if (!isBatchEditMode && !managed) handleEdit(record); }}
              style={{
                background: isLight ? '#fff' : '#1a1a1a',
                borderRadius: 8,
                border: isLight ? '1px solid #d4d4d8' : '1px solid rgba(255, 255, 255, 0.1)',
                boxShadow: 'none',
                display: 'flex',
                flexDirection: 'column',
                width: '100%',
                height: '100%',
                ...(hasMeltdown ? { borderLeft: '3px solid #ff4d4f' } : {}),
              }}
              styles={{ body: { padding: '10px 12px', display: 'flex', flexDirection: 'column', gap: 6, flex: 1 } }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, minHeight: 24 }}>
                {isBatchEditMode && (
                  <Checkbox
                    checked={batchChecked(record.id)}
                    disabled={managed}
                    onClick={(e) => e.stopPropagation()}
                    onChange={(e) => toggleBatchKey(record.id, e.target.checked)}
                  />
                )}
                {managed ? (
                  <Tooltip title={`${record.status === 1 ? t('channels.status_enabled', '启用') : t('channels.status_disabled', '禁用')} · ${t('channels.plugin_readonly_short', '插件只读')}`}>
                    <span
                      style={{
                        width: 8,
                        height: 8,
                        borderRadius: '50%',
                        flexShrink: 0,
                        backgroundColor: record.status === 1 ? (isLight ? '#18181b' : '#f4f4f5') : (isLight ? '#d1d5db' : 'rgba(255,255,255,0.28)'),
                      }}
                    />
                  </Tooltip>
                ) : (() => {
                  const autoDisabled = record.status === 0
                    ? getChannelDisabledDisplay(t, parseChannelConfig(record)?.disable_reason, true)
                    : null;
                  return (
                    <Tooltip
                      title={
                        autoDisabled
                          ? autoDisabled.tooltip
                          : record.status === 1
                            ? t('channels.click_to_disable', '点击禁用')
                            : t('channels.click_to_enable', '点击启用')
                      }
                    >
                      <button
                        type="button"
                        onClick={(e) => { e.stopPropagation(); handleToggleStatus(record); }}
                        style={{
                          width: 8,
                          height: 8,
                          borderRadius: '50%',
                          border: 'none',
                          padding: 0,
                          flexShrink: 0,
                          cursor: 'pointer',
                          backgroundColor: autoDisabled
                            ? '#fa541c'
                            : record.status === 1
                              ? (isLight ? '#18181b' : '#f4f4f5')
                              : (isLight ? '#d1d5db' : 'rgba(255,255,255,0.28)'),
                        }}
                        aria-label={autoDisabled ? autoDisabled.label : record.status === 1 ? t('channels.status_disabled', '禁用') : t('channels.status_enabled', '启用')}
                      />
                    </Tooltip>
                  );
                })()}
                <Tooltip
                  title={
                    managed
                      ? `${record.name}${record.group_aid ? ` · AID ${record.group_aid}` : ''}（${t('channels.plugin_readonly_short', '插件只读')}）`
                      : `${record.name}${record.group_aid ? ` · AID ${record.group_aid}` : ''}${t('channels.double_click_edit_suffix', '（双击编辑）')}`
                  }
                >
                  <Text
                    strong
                    onClick={managed ? undefined : () => handleEdit(record)}
                    style={{
                      flex: 1,
                      minWidth: 0,
                      fontSize: 13,
                      lineHeight: '20px',
                      whiteSpace: 'nowrap',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      color: isLight ? '#111827' : '#f3f4f6',
                      cursor: managed ? 'default' : 'pointer',
                    }}
                  >
                    {record.name}
                  </Text>
                </Tooltip>
              </div>

              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap', minHeight: 20 }}>
                {cardAutoDisabled && (
                  <Tooltip title={cardAutoDisabled.tooltip}>
                    <Tag color={cardAutoDisabled.color} style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, fontWeight: 500 }}>
                      {cardAutoDisabled.label}
                    </Tag>
                  </Tooltip>
                )}
                {upstreamTag}
                {cardHaQuotaTag}
                {renderBoundModels(record, true)}
                {renderStorageRelayBadge(record)}
                {levelMode === 'all' ? (
                  <Tag style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#18181b' : '#f4f4f5', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)' }}>{t('channels.all_levels', '全部等级')}</Tag>
                ) : (
                  <>
                    {levelMode === 'exclude' && (
                      <Tag style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, background: isLight ? '#18181b' : '#f4f4f5', color: isLight ? '#ffffff' : '#18181b', border: 'none', fontWeight: 600 }}>{t('channels.exclude_tag', '排除')}</Tag>
                    )}
                    {visibleLevels.map((id: string) => {
                      const meta = resolveUserLevelMeta(id);
                      const isInvalid = !meta.exists || meta.isDisabled;
                      return (
                        <Tooltip key={id} title={meta.tagText}>
                          <Tag
                            style={{
                              margin: 0,
                              padding: '0 5px',
                              fontSize: 10,
                              lineHeight: '18px',
                              borderRadius: 4,
                              maxWidth: isInvalid ? 110 : 72,
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              background: (levelMode === 'exclude' || isInvalid) ? 'transparent' : (isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)'),
                              color: isInvalid ? (isLight ? '#a1a1aa' : '#71717a') : (levelMode === 'exclude' ? (isLight ? '#71717a' : '#a1a1aa') : (isLight ? '#27272a' : '#e4e4e7')),
                              border: (levelMode === 'exclude' || isInvalid) ? (isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46') : (isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)'),
                            }}
                          >
                            {meta.tagText}
                          </Tag>
                        </Tooltip>
                      );
                    })}
                    {moreLevels > 0 && (
                      <Tooltip title={levelIds.slice(2).map(resolveName).join('、')}>
                        <Tag style={{ margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)', color: isLight ? '#71717a' : '#a1a1aa', border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)' }}>+{moreLevels}</Tag>
                      </Tooltip>
                    )}
                  </>
                )}
              </div>

              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  fontSize: 11,
                  color: isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)',
                  lineHeight: 1.2,
                  minHeight: 16,
                }}
              >
                <span>{t('channels.priority', '优先级')} {record.priority || 0}</span>
                <span style={{ opacity: 0.45 }}>·</span>
                <span
                  style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}
                  onClick={(e) => e.stopPropagation()}
                >
                  <span>{t('channels.sort_short', '排序')}</span>
                  {renderSortOrderPill(record, 'card')}
                </span>
                {categoryName && (
                  <>
                    <span style={{ opacity: 0.45 }}>·</span>
                    <span title={categoryName} style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: 110 }}>{categoryName}</span>
                  </>
                )}
              </div>

              {hasMeltdown && (() => {
                const meltdown = meltdownMap[record.id];
                const meltedSubs = (meltdown.sub_channels || []).filter((s: any) => s.is_melted);
                const totalSubs = (meltdown.sub_channels || []).length;
                return (
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 6,
                      background: isLight ? 'rgba(255,77,79,0.05)' : 'rgba(255,77,79,0.1)',
                      borderRadius: 6,
                      padding: '4px 8px',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
                      <div className="meltdown-pulse-dot" style={{ width: 6, height: 6, borderRadius: '50%', backgroundColor: '#ff4d4f', flexShrink: 0 }} />
                      <Text style={{ fontSize: 11, color: '#ff4d4f', fontWeight: 500 }} ellipsis>
                        {isHa && totalSubs > 0
                          ? `${t('channels.melted_short', '熔断')} ${meltedSubs.length}/${totalSubs}`
                          : t('channels.melted_remain_prefix', '熔断 · 剩余 {{remain}}', { remain: formatMeltdownRemain(meltdown.channel_meltdown?.remaining_seconds || 0) })}
                      </Text>
                    </div>
                    {!managed && (
                      <Popconfirm
                        title={t('channels.confirm_reset_meltdown_short', '确定重置所有熔断？')}
                        onConfirm={() => handleResetMeltdown(record.id)}
                        okText={t('logs.reset', '重置')}
                        cancelText={t('common.cancel', '取消')}
                      >
                        <Button type="link" size="small" danger loading={meltdownLoading[record.id]} style={{ padding: 0, height: 18, fontSize: 11 }}>
                          {t('logs.reset', '重置')}
                        </Button>
                      </Popconfirm>
                    )}
                  </div>
                );
              })()}

              <div style={{ marginTop: 'auto' }}>
                {renderQuotaRings(record)}
              </div>

              <div
                className="channel-dash-actions"
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 6,
                  marginTop: 2,
                  paddingTop: 6,
                  borderTop: isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.08)',
                }}
                onClick={(e) => e.stopPropagation()}
              >
                <Text
                  type="secondary"
                  style={{
                    flex: 1,
                    minWidth: 0,
                    fontSize: 11,
                    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                    opacity: 0.75,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    margin: 0,
                  }}
                >
                  {record.group_aid ? `AID ${record.group_aid}` : '—'}
                </Text>
                <div style={{ display: 'flex', alignItems: 'center', gap: 2, flexShrink: 0 }}>
                  {renderActionButtons(record, 'channel-dash-action-btn', false, 12)}
                </div>
              </div>
            </Card>
          </List.Item>
        );
      }}
    />
    </>
  );
};
