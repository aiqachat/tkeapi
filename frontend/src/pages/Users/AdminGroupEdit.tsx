/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import {
  Button,
  Card,
  Checkbox,
  Col,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Space,
  Spin,
  Tag,
  Tooltip,
  Typography,
  message,
  theme,
} from 'antd';
import {
  ArrowLeftOutlined,
  SaveOutlined,
  SafetyCertificateOutlined,
  DashboardOutlined,
  KeyOutlined,
  HistoryOutlined,
  ScheduleOutlined,
  ControlOutlined,
  AppstoreOutlined,
  NotificationOutlined,
  TeamOutlined,
  WalletOutlined,
  SettingOutlined,
  AppstoreAddOutlined,
  CheckOutlined,
  EyeOutlined,
  EditOutlined,
  ClearOutlined,
  InfoCircleOutlined,
  LockOutlined,
  SearchOutlined,
  CopyOutlined,
  ThunderboltOutlined,
  GlobalOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../utils/request';
import { fetchActivePlugins } from '../../utils/activePlugins';
import { useNavigate, useParams } from 'react-router-dom';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import { useTranslation } from 'react-i18next';
import { solidAccent } from '../../theme/tokens';
import type { AdminGroup } from '../../types';
import {
  ADMIN_MENU_PERMISSIONS,
  expandLegacyAdminMenuPermissions,
  expandLegacyPluginPermissions,
  flattenAdminMenuPermissions,
  flattenEditableAdminMenuPermissions,
  getEditableChildren,
  isAdminMenuViewOnly,
  isSuperAdminAccount,
  normalizeAdminEditPermissions,
  normalizeAdminMenuPermissions,
  parseAdminGroupPermissions,
  type AdminMenuPermChild,
  type AdminMenuPermNode,
} from '../../constants/adminMenuPermissions';

const { Text, Title } = Typography;

const ALL_BASIC_PERMISSION_VALUES = flattenAdminMenuPermissions();
const ALL_EDITABLE_BASIC_PERMISSION_VALUES = flattenEditableAdminMenuPermissions();
const PLUGINS_FEATURE_ENABLED = import.meta.env.VITE_ENABLE_PLUGINS === 'true';

const PLUGIN_CATEGORIES = [
  {
    key: 'user',
    titleKey: 'plugins_page.cat_user',
    fallbackTitle: '用户增强插件',
    descKey: 'plugins_page.cat_user_desc',
    lightColor: '#2563eb',
    darkColor: '#60a5fa',
    icon: <AppstoreOutlined />,
  },
  {
    key: 'system',
    titleKey: 'plugins_page.cat_system',
    fallbackTitle: '系统增强插件',
    descKey: 'plugins_page.cat_system_desc',
    lightColor: '#d97706',
    darkColor: '#fbbf24',
    icon: <ThunderboltOutlined />,
  },
  {
    key: 'system_builtin',
    titleKey: 'plugins_page.cat_system_builtin',
    fallbackTitle: '系统内置',
    descKey: 'plugins_page.cat_system_builtin_desc',
    lightColor: '#059669',
    darkColor: '#34d399',
    icon: <GlobalOutlined />,
  },
] as const;

const MENU_ICON_MAP: Record<string, React.ReactNode> = {
  dashboard: <DashboardOutlined />,
  tokens: <KeyOutlined />,
  'logs.usage': <HistoryOutlined />,
  'logs.tasks': <ScheduleOutlined />,
  channels: <ControlOutlined />,
  models: <AppstoreOutlined />,
  marketing: <NotificationOutlined />,
  users: <TeamOutlined />,
  finance: <WalletOutlined />,
  settings: <SettingOutlined />,
};

const AdminGroupEdit: React.FC = () => {
  const { token } = theme.useToken();
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const solid = solidAccent(themeMode);
  const isDark = themeMode === 'dark';
  const muted = isDark ? '#a1a1aa' : '#71717a';

  const { actionId } = useParams<{ actionId: string }>();
  const navigate = useNavigate();
  const currentUser = useAuthStore((s) => s.user);
  const canEdit = isSuperAdminAccount(currentUser);
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const isAdd = actionId === 'new';

  const [form] = Form.useForm();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [allPlugins, setAllPlugins] = useState<any[]>([]);
  const [existingGroups, setExistingGroups] = useState<AdminGroup[]>([]);
  const [pluginSearch, setPluginSearch] = useState('');

  const permissionsWatch: string[] = Form.useWatch('permissions', form) || [];
  const editPermissionsWatch: string[] = Form.useWatch('edit_permissions', form) || [];
  const pluginPermissionsWatch: string[] = Form.useWatch('plugin_permissions', form) || [];

  const applyPolicyToForm = (rawPermissions?: string | null, pluginNames?: string[]) => {
    const policy = parseAdminGroupPermissions(rawPermissions);
    const basicView = normalizeAdminMenuPermissions(
      expandLegacyAdminMenuPermissions(
        policy.view.filter((p) => !p.startsWith('plugin:')),
      ),
    );
    const names = pluginNames ?? allPlugins.map((p) => p.name);
    const pluginPerms = expandLegacyPluginPermissions(policy.view, names);
    const basicEdit = normalizeAdminEditPermissions(
      basicView,
      expandLegacyAdminMenuPermissions(
        policy.edit.filter((p) => !p.startsWith('plugin:')),
      ),
    );
    const pluginEdit = expandLegacyPluginPermissions(policy.edit, names).filter((p) =>
      pluginPerms.includes(p),
    );
    form.setFieldsValue({
      permissions: basicView,
      edit_permissions: [...basicEdit, ...pluginEdit],
      plugin_permissions: pluginPerms,
    });
  };

  // 加载数据（优先拉取全量已安装插件，避免停用插件无法配置或编辑保存时丢失权限）
  useEffect(() => {
    const load = async () => {
      setLoading(true);
      try {
        const [pluginsResult, groupsResult] = await Promise.allSettled([
          PLUGINS_FEATURE_ENABLED
            ? (request.get('/plugins', { skipErrorHandler: true } as any) as Promise<{ plugins?: any[] }>)
            : Promise.resolve({ plugins: [] }),
          request.get('/admin_groups') as Promise<{ data?: AdminGroup[] }>,
        ]);

        let loadedPlugins: any[] = [];
        if (PLUGINS_FEATURE_ENABLED) {
          if (pluginsResult.status === 'fulfilled' && Array.isArray(pluginsResult.value?.plugins)) {
            loadedPlugins = pluginsResult.value.plugins;
          } else {
            const fallbackResp = await fetchActivePlugins();
            loadedPlugins = fallbackResp.active_plugins || [];
          }
        }
        setAllPlugins(loadedPlugins);

        const groupsList: AdminGroup[] =
          groupsResult.status === 'fulfilled' && Array.isArray(groupsResult.value?.data)
            ? groupsResult.value.data
            : [];
        setExistingGroups(groupsList);

        if (isAdd) {
          if (!canEdit) {
            message.warning(t('admin_perm.super_only', '仅超级管理员可执行此操作'));
            navigate(`/${adminPath}/user-levels?tab=admins`, { replace: true });
            return;
          }
          form.setFieldsValue({
            name: '',
            description: '',
            sort_order: 0,
            permissions: [],
            edit_permissions: [],
            plugin_permissions: [],
          });
          return;
        }

        const group = groupsList.find((g) => String(g.id) === actionId);
        if (!group) {
          message.error(t('admin_groups.not_found', '未找到对应管理员等级'));
          navigate(`/${adminPath}/user-levels?tab=admins`);
          return;
        }

        form.setFieldsValue({
          name: group.name,
          description: group.description,
          sort_order: group.sort_order || 0,
        });
        applyPolicyToForm(group.permissions, loadedPlugins.map((p) => p.name));
      } catch (e) {
        console.error(e);
      } finally {
        setLoading(false);
      }
    };
    load();
  }, [actionId, adminPath, canEdit, form, isAdd, navigate, t]);

  // 权限同步辅助
  const commitViewEdit = (view: string[], edit: string[]) => {
    form.setFieldsValue({
      permissions: view,
      edit_permissions: normalizeAdminEditPermissions(
        [...view, ...pluginPermissionsWatch],
        edit,
      ),
    });
  };

  const toggleEditKey = (key: string, checked: boolean) => {
    if (!canEdit || isAdminMenuViewOnly(key)) return;
    const next = checked
      ? Array.from(new Set([...editPermissionsWatch, key]))
      : editPermissionsWatch.filter((p) => p !== key);
    commitViewEdit(permissionsWatch, next);
  };

  const toggleParent = (
    parentValue: string,
    children: { value: string; viewOnly?: boolean }[] | undefined,
    checked: boolean,
  ) => {
    if (!canEdit) return;
    const childValues = children?.map((c) => c.value) || [];
    const related = [parentValue, ...childValues];
    const editableRelated = related.filter((k) => !isAdminMenuViewOnly(k));
    if (checked) {
      commitViewEdit(
        Array.from(new Set([...permissionsWatch, ...related])),
        Array.from(new Set([...editPermissionsWatch, ...editableRelated])),
      );
    } else {
      commitViewEdit(
        permissionsWatch.filter((p) => !related.includes(p)),
        editPermissionsWatch.filter((p) => !related.includes(p)),
      );
    }
  };

  const toggleChild = (
    parentValue: string,
    childValue: string,
    allChildren: string[],
    checked: boolean,
  ) => {
    if (!canEdit) return;
    let next = checked
      ? Array.from(new Set([...permissionsWatch, childValue, parentValue]))
      : permissionsWatch.filter((p) => p !== childValue);

    const remainingChildren = allChildren.filter((c) => next.includes(c));
    if (remainingChildren.length === 0) {
      next = next.filter((p) => p !== parentValue);
    } else if (!next.includes(parentValue)) {
      next = [...next, parentValue];
    }
    const nextEdit = checked
      ? isAdminMenuViewOnly(childValue)
        ? editPermissionsWatch
        : Array.from(new Set([...editPermissionsWatch, childValue]))
      : editPermissionsWatch.filter(
          (p) => p !== childValue && (remainingChildren.length > 0 || p !== parentValue),
        );
    commitViewEdit(next, nextEdit);
  };

  const toggleGroupEdit = (group: AdminMenuPermNode, checked: boolean) => {
    if (!canEdit) return;
    const keys = group.children?.length
      ? [group.value, ...getEditableChildren(group).map((c) => c.value)].filter(
          (k) => permissionsWatch.includes(k) && !isAdminMenuViewOnly(k),
        )
      : !group.viewOnly && permissionsWatch.includes(group.value)
        ? [group.value]
        : [];
    if (keys.length === 0) return;
    const next = checked
      ? Array.from(new Set([...editPermissionsWatch, ...keys]))
      : editPermissionsWatch.filter((p) => !keys.includes(p));
    commitViewEdit(permissionsWatch, next);
  };

  // 统计数据
  const allBasicVisible = useMemo(
    () => ALL_BASIC_PERMISSION_VALUES.every((v) => permissionsWatch.includes(v)),
    [permissionsWatch],
  );

  const basicFullAccessChecked = useMemo(
    () =>
      allBasicVisible &&
      ALL_EDITABLE_BASIC_PERMISSION_VALUES.every((v) => editPermissionsWatch.includes(v)),
    [allBasicVisible, editPermissionsWatch],
  );

  const basicReadOnlyChecked = useMemo(
    () =>
      allBasicVisible &&
      editPermissionsWatch.every((v) => v.startsWith('plugin:')),
    [allBasicVisible, editPermissionsWatch],
  );

  const selectedMenuCount = useMemo(() => {
    let count = 0;
    for (const group of ADMIN_MENU_PERMISSIONS) {
      if (!group.children?.length) {
        if (permissionsWatch.includes(group.value)) count += 1;
      } else {
        count += group.children.filter((c) => permissionsWatch.includes(c.value)).length;
      }
    }
    return count;
  }, [permissionsWatch]);

  const selectedEditCount = useMemo(() => {
    let count = 0;
    for (const group of ADMIN_MENU_PERMISSIONS) {
      if (!group.children?.length) {
        if (
          !group.viewOnly &&
          permissionsWatch.includes(group.value) &&
          editPermissionsWatch.includes(group.value)
        ) {
          count += 1;
        }
      } else {
        count += getEditableChildren(group).filter(
          (c) =>
            permissionsWatch.includes(c.value) && editPermissionsWatch.includes(c.value),
        ).length;
      }
    }
    return count;
  }, [permissionsWatch, editPermissionsWatch]);

  const totalMenuCount = useMemo(() => {
    let count = 0;
    for (const group of ADMIN_MENU_PERMISSIONS) {
      count += group.children?.length || 1;
    }
    return count;
  }, []);

  // 基础菜单快捷操作
  const handleBasicSelectAll = () => {
    if (!canEdit) return;
    form.setFieldsValue({
      permissions: [...ALL_BASIC_PERMISSION_VALUES],
      edit_permissions: Array.from(
        new Set([
          ...editPermissionsWatch.filter((p) => p.startsWith('plugin:')),
          ...ALL_EDITABLE_BASIC_PERMISSION_VALUES,
        ]),
      ),
    });
  };

  const handleBasicReadOnly = () => {
    if (!canEdit) return;
    form.setFieldsValue({
      permissions: [...ALL_BASIC_PERMISSION_VALUES],
      edit_permissions: editPermissionsWatch.filter((p) => p.startsWith('plugin:')),
    });
  };

  const handleBasicAllEditable = () => {
    if (!canEdit) return;
    const keep = editPermissionsWatch.filter((p) => p.startsWith('plugin:'));
    form.setFieldsValue({
      edit_permissions: normalizeAdminEditPermissions(
        [...permissionsWatch, ...pluginPermissionsWatch],
        Array.from(new Set([...keep, ...permissionsWatch])),
      ),
    });
  };

  const handleBasicClearAll = () => {
    if (!canEdit) return;
    form.setFieldsValue({
      permissions: [],
      edit_permissions: editPermissionsWatch.filter((p) => p.startsWith('plugin:')),
    });
  };

  // 插件筛选与快捷操作
  const allPluginKeys = useMemo(() => allPlugins.map((p) => `plugin:${p.name}`), [allPlugins]);

  const selectedPluginCount = useMemo(
    () => allPluginKeys.filter((k) => pluginPermissionsWatch.includes(k)).length,
    [allPluginKeys, pluginPermissionsWatch],
  );

  const selectedPluginEditCount = useMemo(
    () =>
      allPluginKeys.filter(
        (k) => pluginPermissionsWatch.includes(k) && editPermissionsWatch.includes(k),
      ).length,
    [allPluginKeys, pluginPermissionsWatch, editPermissionsWatch],
  );

  const allPluginsVisible =
    allPluginKeys.length > 0 && selectedPluginCount === allPluginKeys.length;
  const pluginFullAccessChecked =
    allPluginsVisible && selectedPluginEditCount === allPluginKeys.length;
  const pluginReadOnlyChecked = allPluginsVisible && selectedPluginEditCount === 0;

  const filteredPlugins = useMemo(() => {
    const kw = pluginSearch.trim().toLowerCase();
    if (!kw) return allPlugins;
    return allPlugins.filter((p) => {
      const title = String(t(`plugin_titles.${p.name}`, { defaultValue: p.title || p.name })).toLowerCase();
      return title.includes(kw) || String(p.name || '').toLowerCase().includes(kw);
    });
  }, [allPlugins, pluginSearch, t]);

  const groupedFilteredPlugins = useMemo(() => {
    const buckets: Record<string, any[]> = {};
    for (const p of filteredPlugins) {
      const cat = p.category || 'user';
      if (!buckets[cat]) buckets[cat] = [];
      buckets[cat].push(p);
    }
    const knownKeys = new Set<string>(PLUGIN_CATEGORIES.map((c) => c.key));
    const ordered = PLUGIN_CATEGORIES.filter((c) => buckets[c.key]?.length).map((c) => ({
      ...c,
      plugins: buckets[c.key],
    }));
    const extra = Object.keys(buckets)
      .filter((k) => !knownKeys.has(k) && buckets[k].length > 0)
      .map((k) => ({
        key: k,
        titleKey: '',
        fallbackTitle: k,
        descKey: '',
        lightColor: '#52525b',
        darkColor: '#a1a1aa',
        icon: <AppstoreOutlined />,
        plugins: buckets[k],
      }));
    return [...ordered, ...extra];
  }, [filteredPlugins]);

  const togglePluginCategoryView = (categoryPlugins: any[], checked: boolean) => {
    if (!canEdit) return;
    const keys = categoryPlugins.map((p) => `plugin:${p.name}`);
    const nextView = checked
      ? Array.from(new Set([...pluginPermissionsWatch, ...keys]))
      : pluginPermissionsWatch.filter((k) => !keys.includes(k));
    const nextEdit = checked
      ? Array.from(new Set([...editPermissionsWatch, ...keys]))
      : editPermissionsWatch.filter((k) => !keys.includes(k));
    form.setFieldsValue({
      plugin_permissions: nextView,
      edit_permissions: nextEdit,
    });
  };

  const togglePluginCategoryEdit = (categoryPlugins: any[], checked: boolean) => {
    if (!canEdit) return;
    const visibleKeys = categoryPlugins
      .map((p) => `plugin:${p.name}`)
      .filter((k) => pluginPermissionsWatch.includes(k));
    if (visibleKeys.length === 0) return;
    const nextEdit = checked
      ? Array.from(new Set([...editPermissionsWatch, ...visibleKeys]))
      : editPermissionsWatch.filter((k) => !visibleKeys.includes(k));
    form.setFieldsValue({ edit_permissions: nextEdit });
  };

  const copyableGroups = useMemo(
    () => existingGroups.filter((g) => isAdd || String(g.id) !== actionId),
    [existingGroups, isAdd, actionId],
  );

  const handleCopyFromGroup = (sourceGroupId: number) => {
    if (!canEdit) return;
    const target = existingGroups.find((g) => g.id === sourceGroupId);
    if (!target) return;
    applyPolicyToForm(target.permissions);
    message.success(
      t('admin_groups.copy_perms_success', '已套用「{{name}}」的权限配置', { name: target.name }),
    );
  };

  const handlePluginSelectAll = () => {
    if (!canEdit) return;
    form.setFieldsValue({
      plugin_permissions: allPluginKeys,
      edit_permissions: Array.from(new Set([...editPermissionsWatch, ...allPluginKeys])),
    });
  };

  const handlePluginReadOnly = () => {
    if (!canEdit) return;
    form.setFieldsValue({
      plugin_permissions: allPluginKeys,
      edit_permissions: editPermissionsWatch.filter((p) => !p.startsWith('plugin:')),
    });
  };

  const handlePluginAllEditable = () => {
    if (!canEdit) return;
    form.setFieldsValue({
      edit_permissions: Array.from(
        new Set([...editPermissionsWatch, ...pluginPermissionsWatch]),
      ),
    });
  };

  const handlePluginClearAll = () => {
    if (!canEdit) return;
    form.setFieldsValue({
      plugin_permissions: [],
      edit_permissions: editPermissionsWatch.filter((p) => !p.startsWith('plugin:')),
    });
  };

  // 提交保存
  const handleSave = async () => {
    if (!canEdit) return;
    try {
      const values = await form.validateFields();
      setSaving(true);
      const basicPerms = normalizeAdminMenuPermissions(values.permissions || []);
      const viewPerms = [...basicPerms, ...(values.plugin_permissions || [])];
      const payload = {
        name: String(values.name || '').trim(),
        description: values.description,
        sort_order: values.sort_order ?? 0,
        permissions: viewPerms,
        edit_permissions: normalizeAdminEditPermissions(
          viewPerms,
          values.edit_permissions || [],
        ),
      };

      if (isAdd) {
        await request.post('/admin_groups', payload);
        message.success(t('admin_groups.create_success', '创建成功'));
      } else {
        await request.put(`/admin_groups/${actionId}`, payload);
        message.success(t('admin_groups.save_success', '保存成功'));
      }
      navigate(`/${adminPath}/user-levels?tab=admins`);
    } catch (e) {
      console.error(e);
    } finally {
      setSaving(false);
    }
  };

  // 徽标指示器
  const renderCountBadge = (
    selected: number,
    total: number,
    active: boolean,
    editCount?: number,
  ) => {
    const isFull = selected === total && total > 0;
    return (
      <span
        style={{
          fontSize: 11,
          fontWeight: 600,
          lineHeight: '18px',
          padding: '1px 7px',
          borderRadius: 10,
          whiteSpace: 'nowrap',
          display: 'inline-flex',
          alignItems: 'center',
          gap: 4,
          color: isFull ? solid.color : active ? token.colorPrimary : muted,
          background: isFull
            ? solid.background
            : active
              ? isDark
                ? 'rgba(255, 255, 255, 0.08)'
                : 'rgba(0, 0, 0, 0.05)'
              : isDark
                ? 'rgba(255, 255, 255, 0.04)'
                : 'rgba(0, 0, 0, 0.03)',
          border: `1px solid ${
            isFull
              ? 'transparent'
              : active
                ? isDark
                  ? 'rgba(255, 255, 255, 0.15)'
                  : 'rgba(0, 0, 0, 0.1)'
                : 'transparent'
          }`,
        }}
      >
        <span>{selected}/{total}</span>
        {editCount !== undefined && editCount > 0 && (
          <span style={{ opacity: 0.85, fontSize: 10 }}>
            ({editCount} {t('admin_perm.editable')})
          </span>
        )}
      </span>
    );
  };

  // 单个模块卡片渲染
  const renderMenuGroupCard = (group: AdminMenuPermNode) => {
    const childValues = group.children?.map((c) => c.value) || [];
    const hasChildren = childValues.length > 0;

    const selectedChildren = childValues.filter((v) => permissionsWatch.includes(v));
    const parentChecked = hasChildren
      ? selectedChildren.length === childValues.length
      : permissionsWatch.includes(group.value);
    const parentIndeterminate =
      hasChildren &&
      selectedChildren.length > 0 &&
      selectedChildren.length < childValues.length;
    const isActive = parentChecked || parentIndeterminate;

    const childSelectedCount = hasChildren ? selectedChildren.length : parentChecked ? 1 : 0;
    const childTotalCount = hasChildren ? childValues.length : 1;

    const editableChildren = getEditableChildren(group);
    const editableChildValues = editableChildren.map((c) => c.value);
    const supportsEdit = hasChildren ? editableChildValues.length > 0 : !group.viewOnly;

    const groupEditKeys = hasChildren
      ? editableChildValues.filter((v) => permissionsWatch.includes(v))
      : supportsEdit && parentChecked
        ? [group.value]
        : [];
    const groupEditSelectedCount = hasChildren
      ? editableChildValues.filter(
          (v) => permissionsWatch.includes(v) && editPermissionsWatch.includes(v),
        ).length
      : supportsEdit && parentChecked && editPermissionsWatch.includes(group.value)
        ? 1
        : 0;
    const groupEditAll =
      groupEditKeys.length > 0 &&
      groupEditKeys.every((k) => editPermissionsWatch.includes(k));
    const groupEditSome =
      groupEditKeys.some((k) => editPermissionsWatch.includes(k)) && !groupEditAll;

    const moduleIcon = MENU_ICON_MAP[group.value] || <SettingOutlined />;

    return (
      <Col xs={24} sm={12} lg={8} key={group.value}>
        <div
          style={{
            borderRadius: 8,
            border: `1px solid ${
              isActive
                ? isDark
                  ? 'rgba(255, 255, 255, 0.16)'
                  : 'rgba(0, 0, 0, 0.14)'
                : token.colorBorderSecondary
            }`,
            background: token.colorBgContainer,
            overflow: 'hidden',
            display: 'flex',
            flexDirection: 'column',
            height: '100%',
            transition: 'all 0.2s ease',
            boxShadow: isActive
              ? isDark
                ? '0 2px 8px rgba(0, 0, 0, 0.25)'
                : '0 2px 8px rgba(0, 0, 0, 0.04)'
              : 'none',
          }}
        >
          {/* 卡片头部 */}
          <div
            style={{
              padding: '8px 12px',
              background: isDark ? 'rgba(255, 255, 255, 0.03)' : 'rgba(0, 0, 0, 0.02)',
              borderBottom: `1px solid ${token.colorBorderSecondary}`,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 8,
            }}
          >
            <Checkbox
              checked={parentChecked}
              indeterminate={parentIndeterminate}
              disabled={!canEdit}
              onChange={(e) =>
                toggleParent(group.value, group.children, e.target.checked)
              }
              style={{ minWidth: 0, flex: 1 }}
            >
              <Space size={6} style={{ minWidth: 0 }}>
                <span
                  style={{
                    fontSize: 14,
                    color: isActive ? token.colorPrimary : muted,
                    display: 'inline-flex',
                  }}
                >
                  {moduleIcon}
                </span>
                <Text strong style={{ fontSize: 13, whiteSpace: 'nowrap' }}>
                  {t(group.labelKey, group.label)}
                </Text>
              </Space>
            </Checkbox>

            <Space size={6} align="center">
              {supportsEdit ? (
                <Checkbox
                  checked={groupEditAll}
                  indeterminate={groupEditSome}
                  disabled={!canEdit || groupEditKeys.length === 0}
                  onChange={(e) => toggleGroupEdit(group, e.target.checked)}
                >
                  <span
                    style={{
                      fontSize: 11,
                      color: groupEditKeys.length > 0 ? undefined : muted,
                      userSelect: 'none',
                    }}
                  >
                    {t('admin_perm.editable')}
                  </span>
                </Checkbox>
              ) : (
                <span
                  style={{
                    fontSize: 11,
                    color: muted,
                    opacity: 0.8,
                    userSelect: 'none',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {t('admin_perm.view_only_tag', '仅浏览')}
                </span>
              )}
              {renderCountBadge(
                childSelectedCount,
                childTotalCount,
                isActive,
                supportsEdit ? groupEditSelectedCount : undefined,
              )}
            </Space>
          </div>

          {/* 卡片内容：多子项列表或单项控制 */}
          <div style={{ padding: hasChildren ? '4px 6px' : '10px 12px', flex: 1 }}>
            {hasChildren ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                {group.children!.map((child: AdminMenuPermChild) => {
                  const visible = permissionsWatch.includes(child.value);
                  const editable = !child.viewOnly && visible && editPermissionsWatch.includes(child.value);

                  return (
                    <div
                      key={child.value}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        padding: '5px 8px',
                        borderRadius: 6,
                        background: visible
                          ? isDark
                            ? 'rgba(255, 255, 255, 0.04)'
                            : 'rgba(0, 0, 0, 0.02)'
                          : 'transparent',
                        transition: 'background 0.15s ease',
                      }}
                      className="admin-perm-item-row"
                    >
                      <Checkbox
                        checked={visible}
                        disabled={!canEdit}
                        onChange={(e) =>
                          toggleChild(
                            group.value,
                            child.value,
                            childValues,
                            e.target.checked,
                          )
                        }
                        style={{ marginInlineEnd: 0, flex: 1, minWidth: 0 }}
                      >
                        <span
                          style={{
                            fontSize: 12,
                            color: visible ? undefined : muted,
                            fontWeight: visible ? 500 : 400,
                          }}
                        >
                          {t(child.labelKey, child.label)}
                        </span>
                      </Checkbox>

                      {child.viewOnly ? (
                        child.superOnlyEdit ? (
                          <Tooltip title={t('admin_perm.super_only_edit_tip', '仅超级管理员可新增、修改或删除管理员等级，子管理员仅可查看')}>
                            <span
                              style={{
                                fontSize: 11,
                                color: muted,
                                opacity: 0.85,
                                userSelect: 'none',
                                whiteSpace: 'nowrap',
                                display: 'inline-flex',
                                alignItems: 'center',
                                gap: 3,
                                cursor: 'help',
                              }}
                            >
                              <LockOutlined style={{ fontSize: 10 }} />
                              {t('admin_perm.super_only_edit_tag', '仅超管可改')}
                            </span>
                          </Tooltip>
                        ) : (
                          <span
                            style={{
                              fontSize: 11,
                              color: muted,
                              opacity: 0.75,
                              userSelect: 'none',
                              whiteSpace: 'nowrap',
                            }}
                          >
                            {t('admin_perm.view_only_tag', '仅浏览')}
                          </span>
                        )
                      ) : (
                        <Checkbox
                          checked={editable}
                          disabled={!canEdit || !visible}
                          onChange={(e) => toggleEditKey(child.value, e.target.checked)}
                        >
                          <span
                            style={{
                              fontSize: 11,
                              color: visible ? (editable ? undefined : muted) : muted,
                              userSelect: 'none',
                            }}
                          >
                            {t('admin_perm.editable')}
                          </span>
                        </Checkbox>
                      )}
                    </div>
                  );
                })}
              </div>
            ) : (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '4px 2px',
                }}
              >
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {parentChecked ? t('admin_groups.single_perm_granted', '已授予该单页功能访问权限') : t('admin_groups.single_perm_denied', '未开启该功能访问权限')}
                </Text>
                {group.viewOnly ? (
                  <span
                    style={{
                      fontSize: 11,
                      color: muted,
                      opacity: 0.75,
                      userSelect: 'none',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {t('admin_perm.view_only_tag', '仅浏览')}
                  </span>
                ) : (
                  <Checkbox
                    checked={parentChecked && editPermissionsWatch.includes(group.value)}
                    disabled={!canEdit || !parentChecked}
                    onChange={(e) => toggleEditKey(group.value, e.target.checked)}
                  >
                    <span
                      style={{
                        fontSize: 11,
                        color: parentChecked ? undefined : muted,
                        userSelect: 'none',
                      }}
                    >
                      {t('admin_perm.editable')}
                    </span>
                  </Checkbox>
                )}
              </div>
            )}
          </div>
        </div>
      </Col>
    );
  };

  if (loading) {
    return (
      <div style={{ textAlign: 'center', marginTop: 100 }}>
        <Spin size="large" />
      </div>
    );
  }

  return (
    <div style={{ maxWidth: 1120, margin: '0 auto', paddingBottom: 24 }}>
      <Card
        size="small"
        bordered={false}
        styles={{
          body: { padding: '16px 20px 10px' },
          header: { minHeight: 48, padding: '8px 20px' },
        }}
        title={
          <Space size={10} align="center">
            <Button
              size="small"
              icon={<ArrowLeftOutlined />}
              onClick={() => navigate(`/${adminPath}/user-levels?tab=admins`)}
            />
            <SafetyCertificateOutlined style={{ fontSize: 16, color: token.colorPrimary }} />
            <span style={{ fontWeight: 600, fontSize: 15 }}>
              {!canEdit
                ? t('admin_groups.view_group', '查看管理员等级')
                : isAdd
                  ? t('admin_groups.add_group', '添加管理员等级')
                  : t('admin_groups.edit_group', '编辑管理员等级')}
            </span>
            {!canEdit && (
              <Tag icon={<EyeOutlined />} style={{ margin: 0 }}>
                {t('admin_perm.readonly_mode', '只读查看')}
              </Tag>
            )}
          </Space>
        }
        extra={
          <Space size={8}>
            <Button size="small" onClick={() => navigate(`/${adminPath}/user-levels?tab=admins`)}>
              {canEdit ? t('common.cancel', '取消') : t('common.back', '返回')}
            </Button>
            {canEdit && (
              <Button
                size="small"
                type="primary"
                icon={<SaveOutlined />}
                loading={saving}
                onClick={handleSave}
              >
                {t('common.save', '保存')}
              </Button>
            )}
          </Space>
        }
      >
        <Form form={form} layout="vertical" size="small" requiredMark="optional" disabled={!canEdit}>
          <Form.Item name="permissions" initialValue={[]} hidden>
            <Checkbox.Group options={[]} />
          </Form.Item>
          <Form.Item name="edit_permissions" initialValue={[]} hidden>
            <Checkbox.Group options={[]} />
          </Form.Item>
          <Form.Item name="plugin_permissions" initialValue={[]} hidden>
            <Checkbox.Group options={[]} />
          </Form.Item>

          {/* 基本信息 */}
          <div
            style={{
              padding: '12px 16px',
              borderRadius: 8,
              border: `1px solid ${token.colorBorderSecondary}`,
              background: isDark ? 'rgba(255, 255, 255, 0.02)' : 'rgba(0, 0, 0, 0.01)',
              marginBottom: 16,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8, marginBottom: 10 }}>
              <Title level={5} style={{ margin: 0, fontSize: 13, fontWeight: 600 }}>
                {t('profile.basic_info', '基本信息')}
              </Title>
              {canEdit && copyableGroups.length > 0 && (
                <Space size={6} align="center">
                  <CopyOutlined style={{ fontSize: 12, color: muted }} />
                  <Select
                    size="small"
                    value={null}
                    placeholder={t('admin_groups.copy_perms_placeholder', '套用已有等级权限...')}
                    style={{ width: 185 }}
                    options={copyableGroups.map((g) => ({ value: g.id, label: g.name }))}
                    onSelect={(val) => {
                      if (typeof val === 'number') handleCopyFromGroup(val);
                    }}
                  />
                </Space>
              )}
            </div>
            <Row gutter={[12, 0]}>
              <Col xs={24} sm={10} md={8}>
                <Form.Item
                  name="name"
                  label={<span style={{ fontWeight: 500 }}>{t('models.group_name', '分组名称')}</span>}
                  style={{ marginBottom: 4 }}
                  rules={[
                    { required: true, whitespace: true, message: t('admin_groups.err_name_required', '请输入分组名称') },
                  ]}
                >
                  <Input placeholder={t('admin_groups.name_placeholder', '例如：高级运营、客服主管')} maxLength={64} />
                </Form.Item>
              </Col>
              <Col xs={12} sm={6} md={4}>
                <Form.Item
                  name="sort_order"
                  label={<span style={{ fontWeight: 500 }}>{t('admin_groups.col_sort', '排序')}</span>}
                  tooltip={t('admin_groups.sort_tooltip', '数字越大在列表中越靠前')}
                  initialValue={0}
                  style={{ marginBottom: 4 }}
                >
                  <InputNumber style={{ width: '100%' }} placeholder="0" />
                </Form.Item>
              </Col>
              <Col xs={24} sm={8} md={12}>
                <Form.Item
                  name="description"
                  label={<span style={{ fontWeight: 500 }}>{t('admin_groups.description_label', '描述说明')}</span>}
                  style={{ marginBottom: 4 }}
                >
                  <Input placeholder={t('admin_groups.description_placeholder', '说明该管理员等级的适用场景与职责范围')} maxLength={200} />
                </Form.Item>
              </Col>
            </Row>
          </div>

          {/* 可见基础菜单 */}
          <div style={{ marginBottom: 18 }}>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                flexWrap: 'wrap',
                gap: 10,
                padding: '10px 14px',
                borderRadius: 8,
                background: isDark ? 'rgba(255, 255, 255, 0.03)' : 'rgba(0, 0, 0, 0.02)',
                border: `1px solid ${token.colorBorderSecondary}`,
                marginBottom: 12,
              }}
            >
              <Space size={8} align="center" wrap>
                <Title level={5} style={{ margin: 0, fontSize: 14, fontWeight: 600 }}>
                  {t('admin_perm.basic_menus')}
                </Title>
                {renderCountBadge(
                  selectedMenuCount,
                  totalMenuCount,
                  selectedMenuCount > 0,
                  selectedEditCount,
                )}
                <Tooltip title={t('admin_groups.menu_tooltip', '勾选菜单可进入查看；再勾选「可编辑」才能保存、添加或删除相关配置')}>
                  <span style={{ fontSize: 12, color: muted, display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                    <InfoCircleOutlined />
                    {t('admin_perm.menu_hint')}
                  </span>
                </Tooltip>
              </Space>

              {/* 快捷批量设置按钮组 */}
              {canEdit && (
                <Space size={6} wrap>
                  <span style={{ fontSize: 12, color: muted, marginRight: 2 }}>
                    {t('admin_perm.quick_presets', '快捷操作')}:
                  </span>
                  <Button
                    size="small"
                    icon={<CheckOutlined />}
                    onClick={handleBasicSelectAll}
                    type={basicFullAccessChecked ? 'dashed' : 'default'}
                  >
                    {t('admin_perm.full_access', '全选所有')}
                  </Button>
                  <Button
                    size="small"
                    icon={<EyeOutlined />}
                    onClick={handleBasicReadOnly}
                    type={basicReadOnlyChecked ? 'dashed' : 'default'}
                  >
                    {t('admin_perm.readonly_only', '仅只读')}
                  </Button>
                  <Button
                    size="small"
                    icon={<EditOutlined />}
                    disabled={permissionsWatch.length === 0}
                    onClick={handleBasicAllEditable}
                  >
                    {t('admin_perm.all_editable', '全部可编辑')}
                  </Button>
                  <Button
                    size="small"
                    icon={<ClearOutlined />}
                    disabled={permissionsWatch.length === 0}
                    onClick={handleBasicClearAll}
                  >
                    {t('admin_perm.clear_all', '清空')}
                  </Button>
                </Space>
              )}
            </div>

            <Row gutter={[10, 10]}>{ADMIN_MENU_PERMISSIONS.map(renderMenuGroupCard)}</Row>
          </div>

          {/* 插件权限 */}
          {allPlugins.length > 0 && (
            <div
              style={{
                marginBottom: 14,
                borderRadius: 8,
                border: `1px solid ${token.colorBorderSecondary}`,
                background: token.colorBgContainer,
                overflow: 'hidden',
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  flexWrap: 'wrap',
                  gap: 8,
                  padding: '8px 12px',
                  background: isDark ? 'rgba(255, 255, 255, 0.03)' : 'rgba(0, 0, 0, 0.02)',
                  borderBottom: `1px solid ${token.colorBorderSecondary}`,
                }}
              >
                <Space size={8} align="center" wrap>
                  <AppstoreAddOutlined style={{ fontSize: 14, color: token.colorPrimary }} />
                  <Title level={5} style={{ margin: 0, fontSize: 13, fontWeight: 600 }}>
                    {t('admin_perm.plugin_perms')}
                  </Title>
                  {renderCountBadge(
                    selectedPluginCount,
                    allPlugins.length,
                    selectedPluginCount > 0,
                    selectedPluginEditCount,
                  )}
                  <Input
                    size="small"
                    allowClear
                    disabled={false}
                    prefix={<SearchOutlined style={{ color: muted, fontSize: 12 }} />}
                    placeholder={t('admin_perm.search_plugins', '搜索插件名称或标识...')}
                    value={pluginSearch}
                    onChange={(e) => setPluginSearch(e.target.value)}
                    style={{ width: 170 }}
                  />
                </Space>

                {canEdit && (
                  <Space size={6} wrap>
                    <Button
                      size="small"
                      icon={<CheckOutlined />}
                      onClick={handlePluginSelectAll}
                      type={pluginFullAccessChecked ? 'dashed' : 'default'}
                    >
                      {t('admin_perm.select_all')}
                    </Button>
                    <Button
                      size="small"
                      icon={<EyeOutlined />}
                      onClick={handlePluginReadOnly}
                      type={pluginReadOnlyChecked ? 'dashed' : 'default'}
                    >
                      {t('admin_perm.readonly_only', '仅只读')}
                    </Button>
                    <Button
                      size="small"
                      icon={<EditOutlined />}
                      disabled={selectedPluginCount === 0}
                      onClick={handlePluginAllEditable}
                    >
                      {t('admin_perm.all_editable')}
                    </Button>
                    <Button
                      size="small"
                      icon={<ClearOutlined />}
                      disabled={selectedPluginCount === 0}
                      onClick={handlePluginClearAll}
                    >
                      {t('admin_perm.clear_all', '清空')}
                    </Button>
                  </Space>
                )}
              </div>

              <div style={{ padding: '8px 10px' }}>
                {filteredPlugins.length === 0 ? (
                  <div style={{ textAlign: 'center', padding: '14px 0', color: muted, fontSize: 12 }}>
                    {t('plugins.search_empty_title', '未找到匹配的插件')}
                  </div>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                    {groupedFilteredPlugins.map((cat) => {
                      const catKeys = cat.plugins.map((p) => `plugin:${p.name}`);
                      const catVisibleKeys = catKeys.filter((k) => pluginPermissionsWatch.includes(k));
                      const catEditKeys = catVisibleKeys.filter((k) => editPermissionsWatch.includes(k));
                      const catAllChecked = catKeys.length > 0 && catVisibleKeys.length === catKeys.length;
                      const catIndeterminate = catVisibleKeys.length > 0 && catVisibleKeys.length < catKeys.length;
                      const catAllEditable = catVisibleKeys.length > 0 && catEditKeys.length === catVisibleKeys.length;
                      const catSomeEditable = catEditKeys.length > 0 && !catAllEditable;
                      const accent = isDark ? cat.darkColor : cat.lightColor;

                      return (
                        <div key={cat.key}>
                          <div
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              gap: 8,
                              marginBottom: 6,
                              padding: '0 2px',
                            }}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, flex: 1 }}>
                              <Checkbox
                                checked={catAllChecked}
                                indeterminate={catIndeterminate}
                                disabled={!canEdit}
                                onChange={(e) => togglePluginCategoryView(cat.plugins, e.target.checked)}
                                style={{ marginInlineEnd: 0 }}
                              >
                                <span
                                  style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    gap: 4,
                                    fontSize: 12,
                                    fontWeight: 600,
                                    color: accent,
                                    whiteSpace: 'nowrap',
                                  }}
                                >
                                  <span style={{ fontSize: 12, display: 'inline-flex' }}>{cat.icon}</span>
                                  <span>{cat.titleKey ? t(cat.titleKey, cat.fallbackTitle) : cat.fallbackTitle}</span>
                                </span>
                              </Checkbox>
                              <span style={{ fontSize: 11, color: muted, whiteSpace: 'nowrap' }}>
                                {catVisibleKeys.length}/{catKeys.length}
                              </span>
                              {cat.descKey && (
                                <span
                                  style={{
                                    fontSize: 11,
                                    color: muted,
                                    opacity: 0.8,
                                    whiteSpace: 'nowrap',
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                  }}
                                >
                                  {t(cat.descKey, '')}
                                </span>
                              )}
                              <div
                                style={{
                                  flex: 1,
                                  height: 1,
                                  background: token.colorBorderSecondary,
                                  marginLeft: 4,
                                  minWidth: 16,
                                }}
                              />
                            </div>
                            <Checkbox
                              checked={catAllEditable}
                              indeterminate={catSomeEditable}
                              disabled={!canEdit || catVisibleKeys.length === 0}
                              onChange={(e) => togglePluginCategoryEdit(cat.plugins, e.target.checked)}
                              style={{ marginInlineEnd: 0, flexShrink: 0 }}
                            >
                              <span
                                style={{
                                  fontSize: 11,
                                  color: catVisibleKeys.length > 0 ? undefined : muted,
                                  userSelect: 'none',
                                  whiteSpace: 'nowrap',
                                }}
                              >
                                {t('admin_perm.editable')}
                              </span>
                            </Checkbox>
                          </div>

                          <div
                            style={{
                              display: 'grid',
                              gridTemplateColumns: 'repeat(auto-fill, minmax(235px, 1fr))',
                              gap: 6,
                            }}
                          >
                            {cat.plugins.map((p) => {
                              const value = `plugin:${p.name}`;
                              const visible = pluginPermissionsWatch.includes(value);
                              const editable = visible && editPermissionsWatch.includes(value);
                              const isDisabledPlugin = p.is_enabled === 0;
                              const pluginTitle = String(
                                t(`plugin_titles.${p.name}`, {
                                  defaultValue: p.title || p.name,
                                }),
                              );
                              const disabledLabel = t('common.disabled', '未启用');

                              return (
                                <div
                                  key={p.name}
                                  title={isDisabledPlugin ? `${pluginTitle}（${disabledLabel}）` : pluginTitle}
                                  style={{
                                    height: 30,
                                    borderRadius: 6,
                                    border: `1px solid ${
                                      visible
                                        ? isDark
                                          ? 'rgba(255, 255, 255, 0.16)'
                                          : 'rgba(0, 0, 0, 0.14)'
                                        : token.colorBorderSecondary
                                    }`,
                                    background: visible
                                      ? isDark
                                        ? 'rgba(255, 255, 255, 0.04)'
                                        : 'rgba(0, 0, 0, 0.02)'
                                      : 'transparent',
                                    padding: '0 8px',
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'space-between',
                                    gap: 6,
                                    minWidth: 0,
                                    opacity: isDisabledPlugin && !visible ? 0.68 : 1,
                                    transition: 'all 0.15s ease',
                                  }}
                                >
                                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, flex: 1, minWidth: 0 }}>
                                    <Checkbox
                                      className="admin-perm-plugin-cb"
                                      checked={visible}
                                      disabled={!canEdit}
                                      onChange={(e) => {
                                        if (!canEdit) return;
                                        const set = new Set(pluginPermissionsWatch);
                                        if (e.target.checked) set.add(value);
                                        else set.delete(value);
                                        form.setFieldsValue({
                                          plugin_permissions: Array.from(set),
                                          edit_permissions: e.target.checked
                                            ? Array.from(new Set([...editPermissionsWatch, value]))
                                            : editPermissionsWatch.filter((k) => k !== value),
                                        });
                                      }}
                                      style={{ marginInlineEnd: 0, flex: 1, minWidth: 0, overflow: 'hidden' }}
                                    >
                                      <span
                                        style={{
                                          fontSize: 12,
                                          fontWeight: visible ? 500 : 400,
                                          color: visible ? undefined : muted,
                                          whiteSpace: 'nowrap',
                                          overflow: 'hidden',
                                          textOverflow: 'ellipsis',
                                          display: 'block',
                                        }}
                                      >
                                        {pluginTitle}
                                      </span>
                                    </Checkbox>
                                    {isDisabledPlugin && (
                                      <span
                                        style={{
                                          fontSize: 10,
                                          lineHeight: '14px',
                                          padding: '0 3px',
                                          borderRadius: 3,
                                          color: muted,
                                          background: isDark ? 'rgba(255,255,255,0.06)' : 'rgba(0,0,0,0.05)',
                                          flexShrink: 0,
                                          whiteSpace: 'nowrap',
                                        }}
                                      >
                                        {disabledLabel}
                                      </span>
                                    )}
                                  </div>

                                  <Checkbox
                                    checked={editable}
                                    disabled={!canEdit || !visible}
                                    onChange={(e) => toggleEditKey(value, e.target.checked)}
                                    style={{ marginInlineEnd: 0, flexShrink: 0 }}
                                  >
                                    <span
                                      style={{
                                        fontSize: 11,
                                        color: visible ? (editable ? undefined : muted) : muted,
                                        userSelect: 'none',
                                        whiteSpace: 'nowrap',
                                      }}
                                    >
                                      {t('admin_perm.editable')}
                                    </span>
                                  </Checkbox>
                                </div>
                              );
                            })}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* 底部保存条 */}
          <div
            style={{
              marginTop: 16,
              paddingTop: 12,
              paddingBottom: 4,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 10,
              position: 'sticky',
              bottom: 0,
              background: token.colorBgContainer,
              borderTop: `1px solid ${token.colorBorderSecondary}`,
              zIndex: 10,
            }}
          >
            <Text type="secondary" style={{ fontSize: 12 }}>
              {t('admin_perm.summary_footer', {
                menuSelected: selectedMenuCount,
                menuTotal: totalMenuCount,
                menuEdit: selectedEditCount,
                pluginSelected: selectedPluginCount,
                pluginTotal: allPlugins.length,
                pluginEdit: selectedPluginEditCount,
                defaultValue: `已选基础菜单 ${selectedMenuCount}/${totalMenuCount}（${selectedEditCount} 可编辑）${allPlugins.length > 0 ? ` · 插件 ${selectedPluginCount}/${allPlugins.length}（${selectedPluginEditCount} 可编辑）` : ''}`,
              })}
            </Text>
            <Space size={10}>
              <Button size="middle" onClick={() => navigate(`/${adminPath}/user-levels?tab=admins`)}>
                {canEdit ? t('common.cancel', '取消') : t('common.back', '返回')}
              </Button>
              {canEdit && (
                <Button
                  size="middle"
                  type="primary"
                  icon={<SaveOutlined />}
                  loading={saving}
                  onClick={handleSave}
                >
                  {t('admin_groups.save_config', '保存配置')}
                </Button>
              )}
            </Space>
          </div>
        </Form>
      </Card>
    </div>
  );
};

export default AdminGroupEdit;
