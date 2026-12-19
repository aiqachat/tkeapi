/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState, useMemo } from 'react';
import { Table, Button, Space, Input, Tooltip, message, Popconfirm, Card, Typography, Grid, Checkbox } from 'antd';
import MobileCardList, { MobileCard, CardRow, CardActions } from '../../components/MobileCardList';
import BatchExitButton from '../../components/BatchExitButton';
import BatchToolbarCollapse from '../../components/BatchToolbarCollapse';
import { PlusOutlined, EditOutlined, DeleteOutlined, TrophyOutlined, CheckSquareOutlined, EyeOutlined, EyeInvisibleOutlined, ShoppingOutlined, StopOutlined, TeamOutlined, InfoCircleOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { canEditAdminMenu } from '../../constants/adminMenuPermissions';
import { formatApiDateTime } from '../../utils/timedisplay';
import { formatRate } from '../../utils/timeMultipliers';
import { DISC_SITE_FLOOR, decodeUserLevelDiscountMask } from '../../utils/userLevelDiscount';
import type { UserLevel } from '../../types';

const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

interface UserLevelsProps {
  embedded?: boolean;
  keyword?: string;
  isBatchEditMode?: boolean;
  onBatchEditModeChange?: (active: boolean) => void;
}

const UserLevels: React.FC<UserLevelsProps> = ({
  embedded = false,
  keyword,
  isBatchEditMode: controlledBatchEdit,
  onBatchEditModeChange,
}) => {
  const { t } = useTranslation();
  const screens = useBreakpoint();
  const navigate = useNavigate();
  const currentUser = useAuthStore((s) => s.user);
  const canEdit = canEditAdminMenu(currentUser, 'users', 'users.levels');
  const { settings, fetchSettings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  // 发票模式已统一收口至全局支付设置（settings.invoices.invoice_mode），不再读取 user_levels 遗留列
  const invoiceModeLabel =
    settings?.invoices?.invoice_mode === 'china'
      ? t('user_levels.invoice_mode_china', '境内模式')
      : t('user_levels.invoice_mode_intl', '国际模式');
  const [levels, setLevels] = useState<UserLevel[]>([]);
  const [loading, setLoading] = useState(true);
  const [searchKeyword, setSearchKeyword] = useState('');
  const [internalBatchEdit, setInternalBatchEdit] = useState(false);
  const [selectedRowKeys, setSelectedRowKeys] = useState<React.Key[]>([]);
  const [batchLoading, setBatchLoading] = useState(false);

  const isBatchEditMode = canEdit && (controlledBatchEdit !== undefined ? controlledBatchEdit : internalBatchEdit);
  const setBatchEditMode = (val: boolean) => {
    if (onBatchEditModeChange) {
      onBatchEditModeChange(val);
    } else {
      setInternalBatchEdit(val);
    }
  };

  useEffect(() => {
    if (!isBatchEditMode) {
      setSelectedRowKeys([]);
    }
  }, [isBatchEditMode]);

  const fetchLevels = async () => {
    setLoading(true);
    try {
      const resp = await (request.get('/user_levels') as unknown as Promise<{ data: UserLevel[] }>);
      setLevels(resp.data);
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchSettings();
    fetchLevels();
  }, [fetchSettings]);

  const activeKeyword = keyword !== undefined ? keyword : searchKeyword;

  const filteredLevels = useMemo(() => {
    if (!activeKeyword.trim()) return levels;
    const kw = activeKeyword.trim().toLowerCase();
    return levels.filter((lvl) => {
      const matchName = lvl.name?.toLowerCase().includes(kw);
      const matchId = lvl.id?.toString().includes(kw);
      const matchUlid = `ulid: ${lvl.id.toString().padStart(4, '0')}`.toLowerCase().includes(kw) ||
                        lvl.id.toString().padStart(4, '0').includes(kw);
      const matchKey = lvl.group_key?.toLowerCase().includes(kw);
      const matchDesc = lvl.description?.toLowerCase().includes(kw);
      return matchName || matchId || matchUlid || matchKey || matchDesc;
    });
  }, [levels, activeKeyword]);

  const handleAdd = () => {
    navigate(`/${adminPath}/user-levels/new`);
  };

  const handleEdit = (record: UserLevel) => {
    navigate(`/${adminPath}/user-levels/${record.id}`);
  };

  const handleDelete = async (id: number) => {
    try {
      await request.delete(`/user_levels/${id}`);
      message.success(t('user_levels.success'));
      setSelectedRowKeys((prev) => prev.filter((k) => k !== id));
      fetchLevels();
    } catch (e: any) {
      console.error(e);
    }
  };

  type BatchToggleField = 'allow_view_log_details' | 'purchasable' | 'team_enabled';

  const batchToggleLabels: Record<BatchToggleField, string> = {
    purchasable: t('user_levels.toggle_purchasable', '购买权限'),
    allow_view_log_details: t('user_levels.toggle_log_details', '详细日志'),
    team_enabled: t('users.team_feature_label', '团队功能'),
  };

  const handleBatchToggleField = async (field: BatchToggleField, allow: 0 | 1) => {
    if (selectedRowKeys.length === 0) return;
    const selectedKeySet = new Set(selectedRowKeys.map((k) => Number(k)));
    const targetLevels = levels.filter((l) => selectedKeySet.has(l.id));
    if (targetLevels.length === 0) return;
    setBatchLoading(true);
    try {
      await Promise.all(
        targetLevels.map((l) =>
          request.put(`/user_levels/${l.id}`, { [field]: allow })
        )
      );
      message.success(
        allow === 1
          ? t('user_levels.batch_enable_success', '已成功批量开启 {{count}} 个等级的{{feature}}', { count: targetLevels.length, feature: batchToggleLabels[field] })
          : t('user_levels.batch_disable_success', '已成功批量关闭 {{count}} 个等级的{{feature}}', { count: targetLevels.length, feature: batchToggleLabels[field] })
      );
      setLevels((prev) =>
        prev.map((l) => (selectedKeySet.has(l.id) ? { ...l, [field]: allow } : l))
      );
    } catch (e: unknown) {
      console.error(e);
      const errMsg = (e as { message?: string })?.message;
      message.error(errMsg || t('user_levels.batch_action_failed', '批量操作失败'));
      fetchLevels();
    } finally {
      setBatchLoading(false);
    }
  };

  const isProtectedDefaultLevel = (l: UserLevel) => l.group_key === 'default' || l.is_default === 1;

  const handleBatchDelete = async () => {
    if (selectedRowKeys.length === 0) return;
    const selectedKeySet = new Set(selectedRowKeys.map((k) => Number(k)));
    const targetLevels = levels.filter((l) => selectedKeySet.has(l.id) && !isProtectedDefaultLevel(l));
    const skippedDefault = levels.some((l) => selectedKeySet.has(l.id) && isProtectedDefaultLevel(l));

    if (targetLevels.length === 0) {
      message.warning(t('user_levels.default_protected_warn', '选中的等级为默认注册等级，默认等级不可删除'));
      return;
    }
    setBatchLoading(true);
    try {
      await Promise.all(
        targetLevels.map((l) => request.delete(`/user_levels/${l.id}`))
      );
      if (skippedDefault) {
        message.success(t('user_levels.batch_delete_skipped_default', '已删除 {{count}} 个会员等级（默认等级已自动保留）', { count: targetLevels.length }));
      } else {
        message.success(t('user_levels.batch_delete_success', '已成功删除 {{count}} 个会员等级', { count: targetLevels.length }));
      }
      setSelectedRowKeys((prev) => prev.filter((k) => !targetLevels.some((tl) => tl.id === k)));
      fetchLevels();
    } catch (e: any) {
      console.error(e);
      message.error(e?.message || t('admin_groups.batch_delete_failed', '批量删除失败'));
      fetchLevels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleUpdateSortOrder = async (id: number, sort_order: number) => {
    // 乐观更新：本地状态立刻变更，瞬时生效
    setLevels((prev) => prev.map((m) => (m.id === id ? { ...m, sort_order } : m)));
    try {
      await request.put(`/user_levels/${id}`, { sort_order });
    } catch (e: any) {
      console.error(e);
      message.error(e?.message || t('user_levels.sort_update_failed', '修改排序失败'));
      fetchLevels();
    }
  };



  const columns = [
    {
      title: t('user_levels.col_ulid', '用户等级ULID'),
      dataIndex: 'id',
      key: 'id',
      width: 170,
      sorter: (a: UserLevel, b: UserLevel) => a.id - b.id,
      render: (_: any, record: UserLevel) => (
        <div className="flex flex-col gap-0.5 items-start">
          <span className="inline-flex items-center text-[11px] font-semibold px-1 py-0 rounded border border-border bg-muted/80 text-foreground leading-tight">
            ULID: {record.id.toString().padStart(4, '0')}
          </span>
          <div style={{ maxWidth: 200, display: 'flex' }}>
            <Text
              type="secondary"
              style={{
                fontSize: 11,
                lineHeight: '16px',
                width: '100%',
                color: record.description ? undefined : 'var(--text-tertiary, #8c8c8c)',
                cursor: canEdit ? 'pointer' : 'default',
              }}
              ellipsis={{ tooltip: record.description || (canEdit ? t('admin_groups.add_remark_placeholder', '添加说明备注') : undefined) }}
              editable={canEdit ? {
                text: record.description || '',
                onChange: async (val) => {
                  if (val === record.description) return;
                  try {
                    await request.put(`/user_levels/${record.id}`, { description: val });
                    setLevels((prev) => prev.map((l) => (l.id === record.id ? { ...l, description: val } : l)));
                    message.success(t('admin_groups.remark_updated', '说明备注已更新'));
                  } catch (e: any) {
                    console.error(e);
                    message.error(t('admin_groups.remark_update_failed', '修改说明备注失败'));
                  }
                },
                tooltip: t('admin_groups.click_edit_remark', '点击修改说明备注'),
                triggerType: ['icon', 'text'],
              } : false}
            >
              {record.description || (canEdit ? <span style={{ opacity: 0.5, fontStyle: 'italic' }}>{t('admin_groups.add_remark_placeholder', '添加说明备注')}</span> : '-')}
            </Text>
          </div>
        </div>
      ),
    },
    {
      title: t('user_levels.name'),
      dataIndex: 'name',
      key: 'name',
      sorter: (a: UserLevel, b: UserLevel) => a.name.localeCompare(b.name, 'zh'),
      render: (text: string, record: UserLevel) => (
        <div className="flex flex-col gap-0.5 items-start">
          <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
            <TrophyOutlined className="text-muted-foreground text-xs" />
            <Text strong style={{ fontSize: 13, lineHeight: '18px' }}>{text}</Text>
          </div>
          {record.is_default === 1 && (
            <span className="inline-flex items-center text-[10px] px-1 py-0 rounded font-medium border border-border bg-foreground text-background leading-tight">
              {t('user_levels.default_reg_tag', '默认注册')}
            </span>
          )}
        </div>
      ),
    },
    {
      title: t('admin_groups.col_user_count', '用户数'),
      dataIndex: 'user_count',
      key: 'user_count',
      sorter: (a: UserLevel, b: UserLevel) => (a.user_count || 0) - (b.user_count || 0),
      render: (val: number, record: UserLevel) => (
        <span
          className="inline-flex items-center text-xs px-2 py-0 rounded-full border border-border bg-muted/60 text-foreground font-medium hover:bg-muted transition-colors cursor-pointer select-none leading-5"
          onClick={(e) => {
            e.stopPropagation();
            navigate(`/${adminPath}/users?group=${encodeURIComponent(record.group_key)}`);
          }}
        >
          {val || 0}
        </span>
      ),
    },
    {
      title: (
        <Space size={4}>
          <span>{t('user_levels.discount')}</span>
          <Tooltip title={t('user_levels.discount_rule_tooltip', '计费规则：在已勾选的折扣维度中「取最低值」（不是连乘），若低于模型设置的折扣限价则按限价保底；时段倍率与卡券单独叠加或优先。')}>
            <InfoCircleOutlined className="text-muted-foreground cursor-help" style={{ fontSize: 12 }} />
          </Tooltip>
        </Space>
      ),
      dataIndex: 'discount',
      key: 'discount',
      sorter: (a: UserLevel, b: UserLevel) => (a.discount || 0) - (b.discount || 0),
      render: (val: number, record: UserLevel) => renderDiscountCell(val, record.discount_type),
    },
    {
      title: t('user_levels.col_purchasable', '等级购买'),
      dataIndex: 'purchasable',
      key: 'purchasable',
      sorter: (a: UserLevel, b: UserLevel) => (a.purchasable || 0) - (b.purchasable || 0),
      render: (val: number | undefined) => (
        val === 1 ? (
          <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium leading-tight">{t('common.enabled', '已开启')}</span>
        ) : (
          <span className="inline-flex items-center text-[11px] px-1 py-0.5 text-muted-foreground/60 leading-tight">{t('user_levels.status_off', '已关闭')}</span>
        )
      ),
    },
    {
      title: t('user_levels.col_marketing', '等级营销推广'),
      key: 'marketing_enabled',
      sorter: (a: UserLevel, b: UserLevel) => (a.marketing_enabled || 0) - (b.marketing_enabled || 0) || (a.commission_ratio || 0) - (b.commission_ratio || 0),
      render: (_: any, record: UserLevel) => {
        const percent = Math.round((record.commission_ratio || 0) * 100);
        const basis = record.commission_basis === 'recharge' ? t('user_levels.basis_recharge_short', '充值') : t('user_levels.basis_consumption_short', '消费');
        if (record.marketing_enabled !== 1) {
          return (
            <span className="inline-flex items-center text-[11px] px-1 py-0.5 text-muted-foreground/60 leading-tight">{t('user_levels.status_off', '已关闭')}</span>
          );
        }
        const targetLvl = record.invite_target_group_key
          ? levels.find((l) => l.group_key === record.invite_target_group_key)
          : undefined;
        const targetDurText =
          record.invite_target_duration_mode === 'days' && (record.invite_target_duration_days || 0) > 0
            ? t('redemptions.gen_preset_days_fmt', '{{count}}天', { count: record.invite_target_duration_days })
            : record.invite_target_duration_mode === 'hours' && (record.invite_target_duration_hours || 0) > 0
              ? t('orders.duration_hours', '{{count}}小时', { count: record.invite_target_duration_hours })
              : t('user_levels.duration_permanent_short', '永久');
        return (
          <div className="flex flex-col gap-0.5 items-start">
            <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium leading-tight">{t('common.enabled', '已开启')}</span>
            <span className="inline-flex items-center text-[10px] px-1 py-0 rounded border border-border bg-muted/40 text-muted-foreground leading-tight">{percent}% · {basis}</span>
            {record.invite_target_group_key && (
              <span className="inline-flex items-center text-[10px] px-1 py-0 rounded border border-border bg-muted/40 text-muted-foreground leading-tight">
                {t('user_levels.invite_target_level', '受邀等级:')} {targetLvl ? targetLvl.name : record.invite_target_group_key} · {targetDurText}
              </span>
            )}
            {(record.invite_allow_username_reg === 1 || record.invite_allow_email_reg === 1) && (
              <span className="inline-flex items-center text-[10px] px-1 py-0 rounded border border-border bg-muted/40 text-muted-foreground leading-tight">
                {t('user_levels.exclusive_reg', '专属注册:')} {[record.invite_allow_username_reg === 1 ? t('login.username', '用户名') : '', record.invite_allow_email_reg === 1 ? t('users.email', '邮箱') : ''].filter(Boolean).join(' / ')}
              </span>
            )}
          </div>
        );
      },
    },
    {
      title: t('user_levels.toggle_log_details', '详细日志'),
      dataIndex: 'allow_view_log_details',
      key: 'allow_view_log_details',
      sorter: (a: UserLevel, b: UserLevel) => (a.allow_view_log_details || 0) - (b.allow_view_log_details || 0),
      render: (val: number) => (
        val === 0 ? (
          <span className="inline-flex items-center text-[11px] px-1 py-0.5 text-muted-foreground/60 leading-tight">{t('user_levels.status_off', '已关闭')}</span>
        ) : (
          <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium leading-tight">{t('common.enabled', '已开启')}</span>
        )
      ),
    },
    {
      title: t('user_levels.col_invoice', '发票&收据'),
      dataIndex: 'invoice_enabled',
      key: 'invoice_enabled',
      sorter: (a: UserLevel, b: UserLevel) => (a.invoice_enabled || 0) - (b.invoice_enabled || 0),
      render: (val: number) => (
        val === 1 ? (
          <div className="flex flex-col gap-0.5 items-start">
            <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium leading-tight">{t('common.enabled', '已开启')}</span>
            <span className="inline-flex items-center text-[10px] px-1 py-0 rounded border border-border bg-muted/40 text-muted-foreground leading-tight">
              {invoiceModeLabel}
            </span>
          </div>
        ) : (
          <span className="inline-flex items-center text-[11px] px-1 py-0.5 text-muted-foreground/60 leading-tight">{t('user_levels.status_off', '已关闭')}</span>
        )
      ),
    },
    {
      title: t('users.team_feature_label', '团队功能'),
      dataIndex: 'team_enabled',
      key: 'team_enabled',
      sorter: (a: UserLevel, b: UserLevel) => (a.team_enabled || 0) - (b.team_enabled || 0),
      render: (val: number | undefined) => (
        val === 1 ? (
          <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium leading-tight">{t('common.enabled', '已开启')}</span>
        ) : (
          <span className="inline-flex items-center text-[11px] px-1 py-0.5 text-muted-foreground/60 leading-tight">{t('user_levels.status_off', '已关闭')}</span>
        )
      ),
    },
    {
      title: t('user_levels.col_page_sort', '页面排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 80,
      align: 'center' as const,
      sorter: (a: UserLevel, b: UserLevel) => (a.sort_order || 0) - (b.sort_order || 0),
      render: (_: any, record: UserLevel) => {
        const order = record.sort_order ?? 0;
        return (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
            <Text
              editable={canEdit ? {
                tooltip: false,
                text: String(order),
                onChange: (newVal) => {
                  const num = parseInt(newVal.trim(), 10);
                  handleUpdateSortOrder(record.id, isNaN(num) ? 0 : num);
                },
              } : false}
              style={{
                fontSize: 12,
                fontWeight: 600,
                padding: '2px 8px',
                borderRadius: 6,
                background: order > 0 ? 'rgba(59, 130, 246, 0.08)' : 'rgba(128, 128, 128, 0.06)',
                color: order > 0 ? '#2563eb' : 'var(--text-secondary, #8c8c8c)',
                border: order > 0 ? '1px solid rgba(59, 130, 246, 0.2)' : '1px solid rgba(128, 128, 128, 0.15)',
                cursor: canEdit ? 'pointer' : 'default',
                transition: 'all 0.2s',
              }}
            >
              {order}
            </Text>
          </div>
        );
      },
    },
    {
      title: t('user_levels.created_at'),
      dataIndex: 'created_at',
      key: 'created_at',
      sorter: (a: UserLevel, b: UserLevel) => {
        const timeA = a.created_at ? new Date(a.created_at).getTime() : 0;
        const timeB = b.created_at ? new Date(b.created_at).getTime() : 0;
        return timeA - timeB;
      },
      render: (text: string) => <span className="text-xs text-muted-foreground">{formatApiDateTime(text, 'YYYY-MM-DD')}</span>,
    },
    {
      title: t('common.actions'),
      key: 'actions',
      render: (_: any, record: UserLevel) => (
        <Space size={2}>
          <Tooltip title={canEdit ? t('common.edit', '编辑') : t('common.view', '查看')}>
            <Button
              type="text"
              size="small"
              icon={canEdit ? <EditOutlined className="text-muted-foreground" /> : <EyeOutlined className="text-muted-foreground" />}
              onClick={() => handleEdit(record)}
            />
          </Tooltip>
          {canEdit && (
            <Popconfirm 
              title={t('user_levels.delete_confirm')} 
              onConfirm={() => handleDelete(record.id)}
              disabled={isProtectedDefaultLevel(record)}
            >
              <Button type="text" size="small" icon={<DeleteOutlined />} danger disabled={isProtectedDefaultLevel(record)} />
            </Popconfirm>
          )}
        </Space>
      ),
    },
  ];

  const renderDiscountCell = (val: number, discountType?: number) => {
    const rateText = formatRate(val);
    const off = Number(((1 - val) * 100).toFixed(1));
    const up = Number(((val - 1) * 100).toFixed(1));
    const mask = decodeUserLevelDiscountMask(discountType);
    const isSiteFloorOnly = mask === DISC_SITE_FLOOR;
    const hasLevelDisc = (mask & 1) !== 0;
    const levelSourceLabel = t('user_levels.disc_src_level', '本等级');
    const sources = [
      hasLevelDisc ? levelSourceLabel : '',
      (mask & 2) ? t('user_levels.disc_src_user_model', '用户模型') : '',
      (mask & 4) ? t('user_levels.disc_src_site_model', '模型全站') : '',
      (mask & 8) ? t('user_levels.disc_src_channel', '渠道倍率') : '',
    ].filter(Boolean);

    const isLockedLevelOnly = mask === 1;
    // 加价倍率与「全站折扣/渠道倍率」同勾时，因取最低机制通常会被 1.00x 或更低值拉低
    const hasLowerRiskOnSurcharge = hasLevelDisc && up > 0 && (mask & (4 | 8)) !== 0;

    let ruleSummary = '';
    if (isSiteFloorOnly) {
      ruleSummary = t('user_levels.disc_summary_site_floor', '仅按模型站点折扣限价');
    } else if (mask === 0) {
      ruleSummary = t('user_levels.disc_summary_none', '不享受折扣 · 固定 1.00x 原价');
    } else if (isLockedLevelOnly) {
      ruleSummary = t('user_levels.disc_summary_locked', '锁定仅按本等级（忽略全站/用户/渠道折扣）');
    } else if (sources.length === 1) {
      ruleSummary = t('user_levels.disc_summary_single', '仅按「{{source}}」（无配置则 1.00x 原价）', { source: sources[0] });
    } else {
      ruleSummary = t('user_levels.disc_summary_multi', '{{count}}项取最低：{{sources}}', { count: sources.length, sources: sources.join(' / ') });
    }

    const rateBadge = (isSiteFloorOnly || !hasLevelDisc)
      ? null
      : off > 0
          ? (
            <span className="inline-flex items-center text-[10px] px-1.5 py-0 rounded border border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400 font-medium leading-4">
              {t('user_levels.badge_discount_off', '优惠 {{pct}}%', { pct: off })}
            </span>
          )
          : up > 0
            ? (
              <span className="inline-flex items-center text-[10px] px-1.5 py-0 rounded border border-amber-500/30 bg-amber-500/10 text-amber-600 dark:text-amber-400 font-medium leading-4">
                {t('user_levels.badge_surcharge_up', '加价 {{pct}}%', { pct: up })}
              </span>
            )
            : (
              <span className="inline-flex items-center text-[10px] px-1.5 py-0 rounded border border-border bg-muted/60 text-muted-foreground font-medium leading-4">
                {t('user_levels.badge_original_price', '原价')}
              </span>
            );

    return (
      <div className="flex flex-col gap-0.5 items-start">
        <div className="flex items-center gap-1.5 flex-wrap">
          {isSiteFloorOnly ? (
            <span className="text-xs font-semibold text-primary leading-tight">
              {t('user_levels.site_floor_rate_tag', '按站点折扣限价')}
            </span>
          ) : hasLevelDisc ? (
            <span className="text-xs font-semibold text-foreground leading-tight">{rateText}x</span>
          ) : (
            <span className="text-xs text-muted-foreground leading-tight">
              <span className="line-through">{rateText}x</span>
              <span className="ml-1 text-[10px]">{t('user_levels.level_rate_disabled', '(等级倍率未启用)')}</span>
            </span>
          )}
          {rateBadge}
        </div>
        <span
          className={`text-[11px] leading-tight ${
            isLockedLevelOnly || isSiteFloorOnly ? 'text-primary font-medium' : 'text-muted-foreground'
          }`}
        >
          {ruleSummary}
        </span>
        {hasLowerRiskOnSurcharge && (
          <span className="text-[10px] text-amber-600 dark:text-amber-400 leading-tight">
            {t('user_levels.surcharge_lower_warn_short', '⚠ 含渠道/全站，加价可能被拉低至 1.00x')}
          </span>
        )}
      </div>
    );
  };

  const body = (
    <>
      {!embedded && (
      <div style={{ display: 'flex', flexDirection: screens.xs ? 'column' : 'row', justifyContent: 'space-between', marginBottom: 12, gap: 12 }}>
        <Title level={screens.xs ? 4 : 2} style={{ margin: 0 }}>{t('user_levels.title')}</Title>
        <Space wrap>
          <Input.Search
            placeholder={t('user_levels.search_placeholder', '搜索等级名称 / 等级 ID')}
            allowClear
            value={searchKeyword}
            onChange={(e) => setSearchKeyword(e.target.value)}
            onSearch={(val) => setSearchKeyword(val)}
            style={{ width: screens.xs ? '100%' : 220 }}
          />
          {canEdit && (
            <>
              <Button
                icon={<CheckSquareOutlined />}
                type={isBatchEditMode ? 'primary' : 'default'}
                danger={isBatchEditMode}
                onClick={() => setBatchEditMode(!isBatchEditMode)}
              >
                {isBatchEditMode ? t('user_levels.exit_select', '退出选择') : t('user_levels.select_edit', '选择编辑')}
              </Button>
              <Button type="primary" icon={<PlusOutlined />} onClick={handleAdd}>{t('user_levels.add_level')}</Button>
            </>
          )}
        </Space>
      </div>
      )}

      {/* 批量操作工具条 */}
      <BatchToolbarCollapse open={isBatchEditMode} marginBottom={8}>
        <div className="flex items-center justify-between flex-wrap gap-2 px-3 py-1.5 rounded-lg border border-border bg-muted/40">
          <Space wrap size={8} align="center" styles={{ item: { display: 'inline-flex', alignItems: 'center' } }}>
            <Button
              size="small"
              onClick={() => {
                const selectableKeys = filteredLevels.map((l) => l.id);
                setSelectedRowKeys(selectableKeys);
              }}
            >
              {t('common.select_all', '全选')}
            </Button>
            <Button
              size="small"
              disabled={selectedRowKeys.length === 0}
              onClick={() => setSelectedRowKeys([])}
            >
              {t('assets.cancel_selection', '取消选择')}
            </Button>
            <span className="inline-flex items-center gap-1 h-6 leading-none text-xs text-foreground font-medium ml-1">
              <span>{t('admin_groups.selected_count_prefix', '已选择')}</span>
              <strong className="font-semibold text-foreground leading-none">{selectedRowKeys.length}</strong>
              <span>{t('admin_groups.selected_count_suffix', '项')}</span>
            </span>
            <BatchExitButton
              title={t('user_levels.exit_select', '退出选择')}
              onClick={() => setBatchEditMode(false)}
            />
          </Space>

          <Space wrap size={8}>
            {[
              { field: 'purchasable' as const, value: 1 as const, icon: <ShoppingOutlined />, label: t('user_levels.batch_enable_purchasable', '开启等级购买') },
              { field: 'purchasable' as const, value: 0 as const, icon: <StopOutlined />, label: t('user_levels.batch_disable_purchasable', '关闭等级购买') },
              { field: 'allow_view_log_details' as const, value: 1 as const, icon: <EyeOutlined />, label: t('user_levels.batch_enable_log_details', '开启详细日志') },
              { field: 'allow_view_log_details' as const, value: 0 as const, icon: <EyeInvisibleOutlined />, label: t('user_levels.batch_disable_log_details', '关闭详细日志') },
              { field: 'team_enabled' as const, value: 1 as const, icon: <TeamOutlined />, label: t('user_levels.batch_enable_team', '开启团队功能') },
              { field: 'team_enabled' as const, value: 0 as const, icon: <StopOutlined />, label: t('user_levels.batch_disable_team', '关闭团队功能') },
            ].map((btn) => (
              <Button
                key={`${btn.field}-${btn.value}`}
                size="small"
                icon={btn.icon}
                onClick={() => handleBatchToggleField(btn.field, btn.value)}
                disabled={selectedRowKeys.length === 0 || batchLoading}
                loading={batchLoading}
              >
                {btn.label}
              </Button>
            ))}
            <Popconfirm
              title={t('user_levels.batch_delete_confirm_title', '确定要批量删除选中的会员等级吗？')}
              description={t('user_levels.batch_delete_confirm_desc', '将删除选中的 {{count}} 个等级（默认等级受保护不可删除）。此操作不可撤销。', { count: selectedRowKeys.length })}
              onConfirm={handleBatchDelete}
              okText={t('admin_groups.confirm_delete_btn', '确认删除')}
              cancelText={t('common.cancel', '取消')}
              okButtonProps={{ danger: true, loading: batchLoading }}
              disabled={selectedRowKeys.length === 0 || batchLoading}
            >
              <Button
                size="small"
                danger
                type="primary"
                icon={<DeleteOutlined />}
                disabled={selectedRowKeys.length === 0}
                loading={batchLoading}
              >
                {t('assets.batch_delete', '批量删除')}
              </Button>
            </Popconfirm>
          </Space>
        </div>
      </BatchToolbarCollapse>

      {screens.xs ? (
        <MobileCardList
          compact
          dataSource={filteredLevels}
          loading={loading}
          rowKey="id"
          pagination={false}
          renderCard={(record: any) => {
            const commPercent = Math.round((record.commission_ratio || 0) * 100);
            const commBasis = record.commission_basis === 'recharge' ? t('user_levels.basis_recharge_short', '充值') : t('user_levels.basis_consumption_short', '消费');
            return (
              <MobileCard
                compact
                title={
                  <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                    {isBatchEditMode && (
                      <Checkbox
                        checked={selectedRowKeys.includes(record.id)}
                        onClick={(e) => e.stopPropagation()}
                        style={{ marginTop: 2 }}
                        onChange={(e) => {
                          if (e.target.checked) {
                            setSelectedRowKeys((prev) => [...prev, record.id]);
                          } else {
                            setSelectedRowKeys((prev) => prev.filter((k) => k !== record.id));
                          }
                        }}
                      />
                    )}
                    <Space vertical size={3} align="start">
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                        <TrophyOutlined className="text-muted-foreground text-xs" />
                        <Text strong style={{ fontSize: 13 }}>{record.name}</Text>
                      </div>
                      <span className="inline-flex items-center text-[11px] font-semibold px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground">
                        ULID: {record.id.toString().padStart(4, '0')}
                      </span>
                      {record.is_default === 1 && (
                        <span className="inline-flex items-center text-[10px] px-1.5 py-0.5 rounded font-medium border border-border bg-foreground text-background">
                          {t('user_levels.default_reg_tag', '默认注册')}
                        </span>
                      )}
                    </Space>
                  </div>
                }
                extra={null}
              >
                <CardRow label={t('admin_groups.col_user_count', '用户数')}>
                  <span
                    className="inline-flex items-center text-xs px-2 py-0.5 rounded-full border border-border bg-muted/60 text-foreground font-medium hover:bg-muted transition-colors cursor-pointer select-none"
                    onClick={(e) => {
                      e.stopPropagation();
                      navigate(`/${adminPath}/users?group=${encodeURIComponent(record.group_key)}`);
                    }}
                  >
                    {record.user_count || 0}
                  </span>
                </CardRow>
                <CardRow label={t('user_levels.discount', '用户等级折扣倍率')}>
                  {renderDiscountCell(record.discount, record.discount_type)}
                </CardRow>
                <CardRow label={t('user_levels.col_purchasable', '等级购买')}>
                  {record.purchasable === 1 ? (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium">{t('common.enabled', '已开启')}</span>
                  ) : (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-transparent text-muted-foreground/60">{t('user_levels.status_off', '已关闭')}</span>
                  )}
                </CardRow>
                <CardRow label={t('user_levels.col_marketing', '等级营销推广')}>
                  {record.marketing_enabled === 1 ? (
                    <Space vertical size={3} align="start">
                      <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium">{t('common.enabled', '已开启')}</span>
                      <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/40 text-muted-foreground">{commPercent}% · {commBasis}</span>
                      {record.invite_target_group_key && (
                        <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/40 text-muted-foreground">
                          {t('user_levels.invite_target_level', '受邀等级:')} {levels.find((l) => l.group_key === record.invite_target_group_key)?.name || record.invite_target_group_key} ·{' '}
                          {record.invite_target_duration_mode === 'days' && (record.invite_target_duration_days || 0) > 0
                            ? t('redemptions.gen_preset_days_fmt', '{{count}}天', { count: record.invite_target_duration_days })
                            : record.invite_target_duration_mode === 'hours' && (record.invite_target_duration_hours || 0) > 0
                              ? t('orders.duration_hours', '{{count}}小时', { count: record.invite_target_duration_hours })
                              : t('user_levels.duration_permanent_short', '永久')}
                        </span>
                      )}
                      {(record.invite_allow_username_reg === 1 || record.invite_allow_email_reg === 1) && (
                        <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/40 text-muted-foreground">
                          {t('user_levels.exclusive_reg', '专属注册:')} {[record.invite_allow_username_reg === 1 ? t('login.username', '用户名') : '', record.invite_allow_email_reg === 1 ? t('users.email', '邮箱') : ''].filter(Boolean).join(' / ')}
                        </span>
                      )}
                    </Space>
                  ) : (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-transparent text-muted-foreground/60">{t('user_levels.status_off', '已关闭')}</span>
                  )}
                </CardRow>
                <CardRow label={t('user_levels.toggle_log_details', '详细日志')}>
                  {record.allow_view_log_details === 0 ? (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-transparent text-muted-foreground/60">{t('user_levels.status_off', '已关闭')}</span>
                  ) : (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium">{t('common.enabled', '已开启')}</span>
                  )}
                </CardRow>
                <CardRow label={t('user_levels.col_invoice', '发票&收据')}>
                  {record.invoice_enabled === 1 ? (
                    <Space vertical size={3} align="start">
                      <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium">{t('common.enabled', '已开启')}</span>
                      <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/40 text-muted-foreground">
                        {invoiceModeLabel}
                      </span>
                    </Space>
                  ) : (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-transparent text-muted-foreground/60">{t('user_levels.status_off', '已关闭')}</span>
                  )}
                </CardRow>
                <CardRow label={t('users.team_feature_label', '团队功能')}>
                  {record.team_enabled === 1 ? (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground font-medium">{t('common.enabled', '已开启')}</span>
                  ) : (
                    <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-transparent text-muted-foreground/60">{t('user_levels.status_off', '已关闭')}</span>
                  )}
                </CardRow>
                <CardRow label={t('admin_groups.col_remark', '说明备注')}>
                  <Text
                    type="secondary"
                    style={{ fontSize: 12, cursor: canEdit ? 'pointer' : 'default' }}
                    editable={canEdit ? {
                      text: record.description || '',
                      onChange: async (val) => {
                        if (val === record.description) return;
                        try {
                          await request.put(`/user_levels/${record.id}`, { description: val });
                          setLevels((prev) => prev.map((l) => (l.id === record.id ? { ...l, description: val } : l)));
                          message.success(t('admin_groups.remark_updated', '说明备注已更新'));
                        } catch (e: any) {
                          console.error(e);
                          message.error(t('admin_groups.remark_update_failed', '修改说明备注失败'));
                        }
                      },
                      tooltip: t('admin_groups.click_edit_remark', '点击修改说明备注'),
                      triggerType: ['icon', 'text'],
                    } : false}
                  >
                    {record.description || (canEdit ? <span style={{ opacity: 0.5, fontStyle: 'italic' }}>{t('admin_groups.add_remark_placeholder', '添加说明备注')}</span> : '-')}
                  </Text>
                </CardRow>
                <CardRow label={t('user_levels.col_page_sort', '页面排序')}>
                  <div style={{ display: 'flex', alignItems: 'center' }}>
                    <Text
                      editable={canEdit ? {
                        tooltip: false,
                        text: String(record.sort_order ?? 0),
                        onChange: (val) => {
                          const num = parseInt(val.trim(), 10);
                          handleUpdateSortOrder(record.id, isNaN(num) ? 0 : num);
                        },
                      } : false}
                      style={{
                        fontSize: 12,
                        fontWeight: 600,
                        color: (record.sort_order ?? 0) > 0 ? '#1677ff' : undefined,
                      }}
                    >
                      {record.sort_order ?? 0}
                    </Text>
                  </div>
                </CardRow>
                <CardRow label={t('user_levels.created_at', '创建时间')}><span className="text-xs text-muted-foreground">{formatApiDateTime(record.created_at, 'YYYY-MM-DD')}</span></CardRow>
                <CardActions>
                  <Tooltip title={canEdit ? t('common.edit', '编辑') : t('common.view', '查看')}>
                    <Button
                      type="text"
                      size="small"
                      icon={canEdit ? <EditOutlined className="text-muted-foreground" /> : <EyeOutlined className="text-muted-foreground" />}
                      onClick={() => handleEdit(record)}
                    />
                  </Tooltip>
                  {canEdit && (
                    <Popconfirm title={t('user_levels.delete_confirm')} onConfirm={() => handleDelete(record.id)} disabled={isProtectedDefaultLevel(record)}>
                      <Button type="text" size="small" icon={<DeleteOutlined />} danger disabled={isProtectedDefaultLevel(record)} />
                    </Popconfirm>
                  )}
                </CardActions>
              </MobileCard>
            );
          }}
        />
      ) : (
        <Table
          className="[&_.ant-table-tbody>tr>td]:!py-1.5 [&_.ant-table-thead>tr>th]:!py-1.5"
          dataSource={filteredLevels}
          columns={columns}
          rowKey="id"
          loading={loading}
          pagination={false}
          size="small"
          scroll={{ x: 'max-content' }}
          showSorterTooltip={false}
          rowSelection={isBatchEditMode ? {
            selectedRowKeys,
            onChange: (keys: React.Key[]) => setSelectedRowKeys(keys),
          } : undefined}
        />
      )}
    </>
  );

  if (embedded) return body;
  return <Card bordered={false}>{body}</Card>;
};

export default UserLevels;
