/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useMemo } from 'react';
import { Table, Button, Space, message, Card, Typography, Grid, Popconfirm, Input, Checkbox, Tooltip } from 'antd';
import MobileCardList, { MobileCard, CardRow, CardActions } from '../../components/MobileCardList';
import BatchExitButton from '../../components/BatchExitButton';
import BatchToolbarCollapse from '../../components/BatchToolbarCollapse';
import { PlusOutlined, EditOutlined, EyeOutlined, DeleteOutlined, SafetyCertificateOutlined, CheckSquareOutlined } from '@ant-design/icons';
import { useNavigate } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import { fetchActivePlugins } from '../../utils/activePlugins';
import { formatApiDateTime } from '../../utils/timedisplay';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { useTranslation } from 'react-i18next';
import type { AdminGroup } from '../../types';
import {
  ADMIN_MENU_PERMISSIONS,
  expandLegacyAdminMenuPermissions,
  expandLegacyPluginPermissions,
  flattenAdminMenuPermissions,
  getAdminMenuPermissionLabel,
  getEditableChildren,
  isSuperAdminAccount,
  parseAdminGroupPermissions,
} from '../../constants/adminMenuPermissions';

const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

const ALL_BASIC_PERMISSION_VALUES = flattenAdminMenuPermissions();
const PLUGINS_FEATURE_ENABLED = import.meta.env.VITE_ENABLE_PLUGINS === 'true';

interface AdminGroupsProps {
  embedded?: boolean;
  keyword?: string;
  isBatchEditMode?: boolean;
  onBatchEditModeChange?: (active: boolean) => void;
}

const AdminGroups: React.FC<AdminGroupsProps> = ({
  embedded = false,
  keyword,
  isBatchEditMode: controlledBatchEdit,
  onBatchEditModeChange,
}) => {
  const [groups, setGroups] = useState<AdminGroup[]>([]);
  const [loading, setLoading] = useState(false);
  const [activePlugins, setActivePlugins] = useState<any[]>([]);
  const [searchKeyword, setSearchKeyword] = useState('');
  const [internalBatchEdit, setInternalBatchEdit] = useState(false);
  const [selectedRowKeys, setSelectedRowKeys] = useState<React.Key[]>([]);
  const [batchLoading, setBatchLoading] = useState(false);
  const screens = useBreakpoint();
  const navigate = useNavigate();
  const { t } = useTranslation();
  const currentUser = useAuthStore((s) => s.user);
  const canEdit = isSuperAdminAccount(currentUser);
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';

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

  const fetchGroups = async () => {
    setLoading(true);
    try {
      const response = await (request.get('/admin_groups') as any);
      setGroups(response.data);
    } catch (error) {
      console.error(error);
    } finally {
      setLoading(false);
    }
  };

  const loadAllPlugins = async () => {
    if (!PLUGINS_FEATURE_ENABLED) return;
    try {
      const resp = (await request.get('/plugins', { skipErrorHandler: true } as any)) as { plugins?: any[] };
      if (Array.isArray(resp?.plugins)) {
        setActivePlugins(resp.plugins);
        return;
      }
      const fallback = await fetchActivePlugins();
      if (fallback.active_plugins) {
        setActivePlugins(fallback.active_plugins);
      }
    } catch (error) {
      console.error('获取插件失败', error);
    }
  };

  useEffect(() => {
    fetchGroups();
    loadAllPlugins();
  }, []);

  const activeKeyword = keyword !== undefined ? keyword : searchKeyword;

  const filteredGroups = useMemo(() => {
    if (!activeKeyword.trim()) return groups;
    const kw = activeKeyword.trim().toLowerCase();
    return groups.filter((g) => {
      const matchName = g.name?.toLowerCase().includes(kw);
      const matchId = g.id?.toString().includes(kw);
      const matchUlid = `ulid: ${g.id.toString().padStart(4, '0')}`.toLowerCase().includes(kw) ||
                         g.id.toString().padStart(4, '0').includes(kw);
      const matchDesc = g.description?.toLowerCase().includes(kw);
      return matchName || matchId || matchUlid || matchDesc;
    });
  }, [groups, activeKeyword]);

  const handleCreate = () => {
    navigate(`/${adminPath}/admin-groups/new`);
  };

  const handleEdit = (group: AdminGroup) => {
    navigate(`/${adminPath}/admin-groups/${group.id}`);
  };

  const handleDelete = async (id: number) => {
    try {
      await request.delete(`/admin_groups/${id}`);
      message.success(t('admin_groups.delete_success', '删除成功'));
      setSelectedRowKeys((prev) => prev.filter((k) => k !== id));
      fetchGroups();
    } catch (error: any) {
      console.error(error);
      message.error(error?.message || t('tokens.delete_failed', '删除失败'));
    }
  };

  const handleBatchDelete = async () => {
    if (selectedRowKeys.length === 0) return;
    const selectedKeySet = new Set(selectedRowKeys.map((k) => Number(k)));
    const targetGroups = groups.filter((g) => selectedKeySet.has(g.id) && (g.user_count || 0) === 0);
    if (targetGroups.length === 0) {
      message.warning(t('admin_groups.batch_delete_has_admins_warn', '选中的等级下仍有管理员，无法删除'));
      return;
    }
    setBatchLoading(true);
    try {
      await Promise.all(
        targetGroups.map((g) => request.delete(`/admin_groups/${g.id}`))
      );
      message.success(t('admin_groups.batch_delete_success', '已成功删除 {{count}} 个管理员等级', { count: targetGroups.length }));
      setSelectedRowKeys([]);
      fetchGroups();
    } catch (e: any) {
      console.error(e);
      message.error(e?.message || t('admin_groups.batch_delete_failed', '批量删除失败'));
      fetchGroups();
    } finally {
      setBatchLoading(false);
    }
  };

  const renderPermissionsTags = (permissionsStr?: string) => {
    const policy = parseAdminGroupPermissions(permissionsStr);
    const perms = policy.view;
    const pluginNames = activePlugins.map((ap) => ap.name);
    const pluginPerms = expandLegacyPluginPermissions(perms, pluginNames);
    const pluginEditPerms = expandLegacyPluginPermissions(policy.edit, pluginNames);
    const basicPerms = perms.filter((p) => !p.startsWith('plugin:'));
    const expandedBasic = expandLegacyAdminMenuPermissions(basicPerms);
    const hasAllBasic = ALL_BASIC_PERMISSION_VALUES.every((item) => expandedBasic.includes(item));
    const hasAllPlugins =
      activePlugins.length === 0 ||
      activePlugins.every((plugin) => pluginPerms.includes(`plugin:${plugin.name}`));

    const expandedEditBasic = expandLegacyAdminMenuPermissions(
      policy.edit.filter((p) => !p.startsWith('plugin:')),
    );
    const effectiveEditSet = new Set([
      ...expandedEditBasic,
      ...pluginEditPerms,
    ]);
    const editableLeafPerms = [
      ...ADMIN_MENU_PERMISSIONS.flatMap((group) => {
        if (!group.children?.length) {
          return !group.viewOnly && expandedBasic.includes(group.value) ? [group.value] : [];
        }
        return getEditableChildren(group)
          .filter((c) => expandedBasic.includes(c.value))
          .map((c) => c.value);
      }),
      ...pluginPerms,
    ];
    const hasFullEdit =
      editableLeafPerms.length === 0 ||
      editableLeafPerms.every((p) => effectiveEditSet.has(p));
    const hasZeroEdit =
      editableLeafPerms.length > 0 &&
      editableLeafPerms.every((p) => !effectiveEditSet.has(p));
    if (hasAllBasic && hasAllPlugins) {
      return (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px' }}>
          <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-foreground text-background font-medium">
            {t('admin_perm.all_features')}
          </span>
          {!hasFullEdit && (
            <span className="inline-flex items-center text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/40 text-muted-foreground">
              {hasZeroEdit ? t('admin_perm.readonly_only', '仅只读') : t('admin_perm.partial_readonly')}
            </span>
          )}
        </div>
      );
    }

    type PermTagItem = { key: string; label: string; readonly: boolean };
    const items: PermTagItem[] = [];
    for (const group of ADMIN_MENU_PERMISSIONS) {
      if (!group.children?.length) {
        if (expandedBasic.includes(group.value)) {
          items.push({
            key: group.value,
            label: getAdminMenuPermissionLabel(group.value, t),
            readonly: !group.viewOnly && !effectiveEditSet.has(group.value),
          });
        }
        continue;
      }
      const selectedChildren = group.children.filter((c) => expandedBasic.includes(c.value));
      if (selectedChildren.length === 0) continue;
      if (selectedChildren.length === group.children.length) {
        const editableChildren = getEditableChildren(group);
        const allEditableOn = editableChildren.every((c) => effectiveEditSet.has(c.value));
        const allEditableOff = editableChildren.every((c) => !effectiveEditSet.has(c.value));
        if (editableChildren.length === 0 || allEditableOn || allEditableOff) {
          items.push({
            key: group.value,
            label: getAdminMenuPermissionLabel(group.value, t),
            readonly: editableChildren.length > 0 && allEditableOff,
          });
          continue;
        }
      }
      selectedChildren.forEach((c) => {
        items.push({
          key: c.value,
          label: getAdminMenuPermissionLabel(c.value, t),
          readonly: !c.viewOnly && !effectiveEditSet.has(c.value),
        });
      });
    }
    pluginPerms.forEach((p) => {
        const pName = p.substring(7);
        const foundPlugin = activePlugins.find((ap) => ap.name === pName);
        items.push({
          key: p,
          label: `${t('admin_perm.plugin_prefix')}${foundPlugin ? t(`plugin_titles.${pName}`, foundPlugin.title || pName) : pName}`,
          readonly: !effectiveEditSet.has(p),
        });
      });

    if (items.length === 0) {
      return <Text type="secondary" style={{ fontSize: '11px' }}>{t('admin_perm.none')}</Text>;
    }

    const readonlyShort = t('admin_perm.readonly_short', '只读');
    return (
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px' }}>
        {items.map((item) => (
          <span
            key={item.key}
            className="inline-flex items-center gap-1 text-[11px] px-1.5 py-0.5 rounded border border-border bg-muted/40 text-muted-foreground"
          >
            <span>{item.label}</span>
            {item.readonly && (
              <span className="text-[10px] px-1 rounded bg-background/80 border border-border/70 text-muted-foreground/90">
                {readonlyShort}
              </span>
            )}
          </span>
        ))}
      </div>
    );
  };

  const columns = [
    {
      title: t('admin_groups.col_ulid', '管理员等级ULID'),
      dataIndex: 'id',
      key: 'id',
      width: 170,
      sorter: (a: AdminGroup, b: AdminGroup) => a.id - b.id,
      render: (_: any, record: AdminGroup) => (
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
                    await request.put(`/admin_groups/${record.id}`, { description: val });
                    setGroups((prev) => prev.map((g) => (g.id === record.id ? { ...g, description: val } : g)));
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
      title: t('common.name', '名称'), 
      dataIndex: 'name', 
      key: 'name', 
      width: 160, 
      sorter: (a: AdminGroup, b: AdminGroup) => a.name.localeCompare(b.name, 'zh'),
      render: (text: string) => (
        <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
          <SafetyCertificateOutlined className="text-muted-foreground text-xs" />
          <Text strong style={{ fontSize: 13, lineHeight: '18px' }}>{text}</Text>
        </div>
      ),
    },
    {
      title: t('admin_groups.col_user_count', '用户数'),
      dataIndex: 'user_count',
      key: 'user_count',
      width: 80,
      sorter: (a: AdminGroup, b: AdminGroup) => (a.user_count || 0) - (b.user_count || 0),
      render: (val: number, record: AdminGroup) => (
        <span
          className="inline-flex items-center text-xs px-2 py-0.5 rounded-full border border-border bg-muted/60 text-foreground font-medium hover:bg-muted transition-colors cursor-pointer select-none"
          onClick={(e) => {
            e.stopPropagation();
            navigate(`/${adminPath}/admins?group=${record.id}`);
          }}
        >
          {val || 0}
        </span>
      ),
    },
    { 
      title: t('admin_groups.col_permissions_detail', '权限详细'), 
      key: 'permissions_detail', 
      width: 500,
      render: (_: any, record: AdminGroup) => renderPermissionsTags(record.permissions)
    },
    {
      title: t('admin_groups.col_sort', '排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 80,
      sorter: (a: AdminGroup, b: AdminGroup) => (a.sort_order || 0) - (b.sort_order || 0),
      render: (val: number) => <span className="text-xs text-muted-foreground">{val || 0}</span>,
    },
    { 
      title: t('user_levels.created_at', '创建时间'), 
      dataIndex: 'created_at', 
      key: 'created_at', 
      width: 120,
      sorter: (a: AdminGroup, b: AdminGroup) => {
        const timeA = a.created_at ? new Date(a.created_at).getTime() : 0;
        const timeB = b.created_at ? new Date(b.created_at).getTime() : 0;
        return timeA - timeB;
      },
      render: (text: string) => <span className="text-xs text-muted-foreground">{formatApiDateTime(text, 'YYYY-MM-DD')}</span>,
    },
    { 
      title: t('common.actions', '操作'), 
      key: 'action', 
      width: 90,
      render: (_: any, record: AdminGroup) => (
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
              title={t('admin_groups.delete_confirm', '确认删除该管理员等级？')}
              onConfirm={() => handleDelete(record.id)}
              disabled={(record.user_count || 0) > 0}
            >
              <Button
                type="text"
                size="small"
                icon={<DeleteOutlined />}
                danger
                disabled={(record.user_count || 0) > 0}
              />
            </Popconfirm>
          )}
        </Space>
      ),
    },
  ];

  const body = (
    <>
      {!embedded && (
      <div style={{ display: 'flex', flexDirection: screens.xs ? 'column' : 'row', justifyContent: 'space-between', marginBottom: 12, gap: 12 }}>
        <Title level={screens.xs ? 4 : 2} style={{ margin: 0 }}>{t('menu.admin_groups', '管理员等级')}</Title>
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
              <Button type="primary" icon={<PlusOutlined />} onClick={handleCreate}>
                {t('admin_groups.add_group', '添加管理员等级')}
              </Button>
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
                const selectableKeys = filteredGroups
                  .filter((g) => !g.user_count || g.user_count === 0)
                  .map((g) => g.id);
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
            <Popconfirm
              title={t('admin_groups.batch_delete_confirm_title', '确定要批量删除选中的管理员等级吗？')}
              description={t('admin_groups.batch_delete_confirm_desc', '将一次性删除选中的 {{count}} 个管理员等级，此操作不可撤销。有管理员绑定的等级不可删除。', { count: selectedRowKeys.length })}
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
          dataSource={filteredGroups}
          loading={loading}
          rowKey="id"
          pagination={false}
          renderCard={(record: any) => (
            <MobileCard
              compact
              title={
                <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                  {isBatchEditMode && (
                    <Checkbox
                      checked={selectedRowKeys.includes(record.id)}
                      disabled={(record.user_count || 0) > 0}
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
                      <SafetyCertificateOutlined className="text-muted-foreground text-xs" />
                      <Text strong style={{ fontSize: 13 }}>{record.name}</Text>
                    </div>
                    <span className="inline-flex items-center text-[11px] font-semibold px-1.5 py-0.5 rounded border border-border bg-muted/80 text-foreground">
                      ULID: {record.id.toString().padStart(4, '0')}
                    </span>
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
                    navigate(`/${adminPath}/admins?group=${record.id}`);
                  }}
                >
                  {record.user_count || 0}
                </span>
              </CardRow>
              <CardRow label={t('admin_groups.col_permissions_detail', '权限详细')}>{renderPermissionsTags(record.permissions)}</CardRow>
              <CardRow label={t('admin_groups.col_remark', '说明备注')}>
                <Text
                  type="secondary"
                  style={{ fontSize: 12, cursor: canEdit ? 'pointer' : 'default' }}
                  editable={canEdit ? {
                    text: record.description || '',
                    onChange: async (val) => {
                      if (val === record.description) return;
                      try {
                        await request.put(`/admin_groups/${record.id}`, { description: val });
                        setGroups((prev) => prev.map((g) => (g.id === record.id ? { ...g, description: val } : g)));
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
              <CardRow label={t('admin_groups.col_sort', '排序')}><span className="text-xs text-muted-foreground">{record.sort_order || 0}</span></CardRow>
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
                  <Popconfirm
                    title={t('admin_groups.delete_confirm', '确认删除该管理员等级？')}
                    onConfirm={() => handleDelete(record.id)}
                    disabled={(record.user_count || 0) > 0}
                  >
                    <Button
                      type="text"
                      size="small"
                      icon={<DeleteOutlined />}
                      danger
                      disabled={(record.user_count || 0) > 0}
                    />
                  </Popconfirm>
                )}
              </CardActions>
            </MobileCard>
          )}
        />
      ) : (
        <Table 
          className="[&_.ant-table-tbody>tr>td]:!py-1.5 [&_.ant-table-thead>tr>th]:!py-1.5"
          columns={columns} 
          dataSource={filteredGroups} 
          rowKey="id" 
          loading={loading}
          pagination={false}
          size="small"
          scroll={{ x: 'max-content' }}
          showSorterTooltip={false}
          rowSelection={isBatchEditMode ? {
            selectedRowKeys,
            onChange: (keys: React.Key[]) => setSelectedRowKeys(keys),
            getCheckboxProps: (record: AdminGroup) => ({
              disabled: (record.user_count || 0) > 0,
            }),
          } : undefined}
        />
      )}
    </>
  );

  if (embedded) return body;
  return <Card bordered={false}>{body}</Card>;
};

export default AdminGroups;
