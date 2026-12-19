/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Button,
  Checkbox,
  Col,
  Divider,
  Empty,
  Form,
  Input,
  Modal,
  Popconfirm,
  Radio,
  Row,
  Select,
  Space,
  Table,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import {
  ApiOutlined,
  CheckCircleFilled,
  CloseCircleFilled,
  DeleteOutlined,
  EditOutlined,
  LinkOutlined,
  PlusOutlined,
  StarFilled,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { useThemeStore } from '../../store/theme';
import useSettingsStore from '../../store/settings';
import { adminRequest as request } from '../../utils/request';
import MaskedSecretInput from '../MaskedSecretInput';
import { usePlainTokenAction } from '../usePlainTokenAction';
import { RegionFlagSvg } from '../../pages/admin/CurrencySettingsTab';
import {
  SITE_STORAGE_DIRS,
  formatStorageProfileName,
  getStorageProvider,
  isPluginStorageProvider,
  isStorageProfileConfigured,
} from './providers';
import { useAvailableStorageProviders } from './useAvailableStorageProviders';
import type {
  ListedStorageBucket,
  SiteStorageSettingsData,
  StorageProfile,
  StorageProviderMeta,
  TestConnectionResult,
} from './types';

const { Text } = Typography;

export interface SiteStorageListPanelProps {
  storage: SiteStorageSettingsData;
  onSave: (next: SiteStorageSettingsData) => Promise<void>;
}

const endpointUrl = (host?: string) => {
  const bare = (host || '').trim().replace(/^https?:\/\//, '').replace(/\/$/, '');
  return bare ? `https://${bare}` : '';
};

const toDir = (raw?: string) => {
  const p = String(raw ?? '').trim().replace(/^\/+|\/+$/g, '');
  return p ? `${p}/` : '';
};

function generateProfileId(provider: string): string {
  const prefix = getStorageProvider(provider).key;
  const rand =
    typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
      ? crypto.randomUUID().replace(/-/g, '').slice(0, 10)
      : `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
  return `${prefix}_${rand}`;
}

export const SiteStorageListPanel: React.FC<SiteStorageListPanelProps> = ({
  storage,
  onSave,
}) => {
  const { t } = useTranslation('playground_2026');
  const { themeMode } = useThemeStore();
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const isLight = themeMode === 'light';
  const { requestSettingSecret, totpModal } = usePlainTokenAction();
  const {
    builtinProviders,
    enabledPluginProviders,
    availableProviders,
    isProviderEnabled,
  } = useAvailableStorageProviders();

  const availableVendorNames = useMemo(
    () => availableProviders.map((p) => t(`storage_provider_${p.key}_name`, p.name)).join('、'),
    [availableProviders, t],
  );

  const profiles = storage.profiles || [];
  const defaultProfileId = storage.default_profile_id || '';
  const defaultProfile = useMemo(
    () => profiles.find((p) => p.id === defaultProfileId && isStorageProfileConfigured(p)) || null,
    [profiles, defaultProfileId],
  );

  const [saving, setSaving] = useState(false);
  const [testingRowId, setTestingRowId] = useState<string | null>(null);
  const [rowTestResults, setRowTestResults] = useState<Record<string, TestConnectionResult>>({});

  // 新增 / 编辑弹窗状态
  const [modalOpen, setModalOpen] = useState(false);
  const [editingProfile, setEditingProfile] = useState<StorageProfile | null>(null);
  const [modalForm] = Form.useForm();
  const [networkType, setNetworkType] = useState<'external' | 'internal'>('external');
  const [buckets, setBuckets] = useState<ListedStorageBucket[]>([]);
  const [listingBuckets, setListingBuckets] = useState(false);
  const [modalTesting, setModalTesting] = useState(false);
  const [modalTestResult, setModalTestResult] = useState<TestConnectionResult | null>(null);

  const watchedProvider = Form.useWatch('provider', modalForm) || 'tos';
  const watchedBucket = Form.useWatch('bucket', modalForm);
  const watchedRegion = Form.useWatch('region', modalForm);
  const watchedEndpoint = Form.useWatch('endpoint', modalForm);
  const watchedPrefix = Form.useWatch('path_prefix', modalForm);

  const activeVendor = useMemo(() => getStorageProvider(watchedProvider), [watchedProvider]);
  const editingDisabledPlugin = Boolean(
    editingProfile &&
      isPluginStorageProvider(editingProfile.provider) &&
      !isProviderEnabled(editingProfile.provider),
  );
  const modalPluginProviders = useMemo<StorageProviderMeta[]>(() => {
    if (!editingProfile || !isPluginStorageProvider(editingProfile.provider)) {
      return enabledPluginProviders;
    }
    const currentMeta = getStorageProvider(editingProfile.provider);
    if (enabledPluginProviders.some((p) => p.key === currentMeta.key)) {
      return enabledPluginProviders;
    }
    return [...enabledPluginProviders, currentMeta];
  }, [editingProfile, enabledPluginProviders]);

  const persistStorage = async (nextProfiles: StorageProfile[], nextDefaultId: string) => {
    setSaving(true);
    try {
      const activeDef = nextProfiles.find((p) => p.id === nextDefaultId);
      await onSave({
        default_profile_id: activeDef ? activeDef.id : '',
        profiles: nextProfiles,
        default_provider: activeDef ? activeDef.provider : 'none',
      });
    } finally {
      setSaving(false);
    }
  };

  useEffect(() => {
    if (!modalOpen) return;
    modalForm.resetFields();
    if (editingProfile) {
      const editVendor = getStorageProvider(editingProfile.provider);
      modalForm.setFieldsValue({
        provider: editingProfile.provider,
        name: editingProfile.name,
        access_key: editingProfile.access_key,
        secret_key: editingProfile.secret_key,
        bucket: editingProfile.bucket,
        region: editVendor.normalizeRegion
          ? editVendor.normalizeRegion(editingProfile.region)
          : editingProfile.region,
        endpoint: editingProfile.endpoint,
        path_prefix: editingProfile.path_prefix,
        custom_domain: editingProfile.custom_domain,
        set_as_default: editingProfile.id === defaultProfileId,
      });
    } else {
      const defaultVendor = builtinProviders[0] || getStorageProvider('tos');
      modalForm.setFieldsValue({
        provider: defaultVendor.key,
        name: '',
        access_key: '',
        secret_key: '',
        bucket: '',
        region: '',
        endpoint: defaultVendor.defaultEndpoint || '',
        path_prefix: '',
        custom_domain: '',
        set_as_default: profiles.length === 0,
      });
    }
    // 仅在弹窗打开或切换编辑对象时初始化表单，避免编辑过程中被外部刷新覆盖
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [modalOpen, editingProfile]);

  useEffect(() => {
    if (!modalOpen || typeof watchedEndpoint !== 'string' || !watchedEndpoint.trim()) return;
    setNetworkType(activeVendor.detectNetworkType(watchedEndpoint));
  }, [modalOpen, watchedEndpoint, activeVendor]);

  const openAddModal = () => {
    setEditingProfile(null);
    setBuckets([]);
    setModalTestResult(null);
    setNetworkType('external');
    setModalOpen(true);
  };

  const openEditModal = (record: StorageProfile) => {
    const vendor = getStorageProvider(record.provider);
    setEditingProfile(record);
    setBuckets([]);
    setModalTestResult(null);
    setNetworkType(vendor.detectNetworkType(record.endpoint));
    setModalOpen(true);
  };

  const closeModal = () => {
    setModalOpen(false);
    setEditingProfile(null);
    setModalTestResult(null);
    setBuckets([]);
  };

  const handleVendorSwitch = (nextVendorKey: string) => {
    if (editingProfile || nextVendorKey === watchedProvider || !isProviderEnabled(nextVendorKey)) {
      return;
    }
    setBuckets([]);
    setModalTestResult(null);
    setNetworkType('external');
    modalForm.setFieldsValue({
      provider: nextVendorKey,
      bucket: '',
      region: '',
      endpoint: getStorageProvider(nextVendorKey).defaultEndpoint || '',
    });
  };

  const applyBucket = (bucket: ListedStorageBucket, netOverride?: 'external' | 'internal') => {
    const targetNet = netOverride || networkType;
    setNetworkType(targetNet);
    const host = targetNet === 'internal' ? bucket.intranet_endpoint : bucket.extranet_endpoint;
    const regionVal = activeVendor.fieldKeys.regionOptional
      ? ''
      : activeVendor.normalizeRegion
        ? activeVendor.normalizeRegion(bucket.location)
        : bucket.location;
    const ep =
      endpointUrl(host) || activeVendor.resolveEndpoint(regionVal, targetNet, host);
    modalForm.setFieldsValue({
      bucket: bucket.name,
      ...(regionVal ? { region: regionVal } : {}),
      ...(ep ? { endpoint: ep } : {}),
    });
  };

  const handleListBuckets = async () => {
    const values = modalForm.getFieldsValue(true);
    const ak = String(values.access_key || '').trim();
    const sk = String(values.secret_key || '').trim();
    if (!ak || !sk) {
      message.warning(
        t('storage_fill_keys_first', {
          defaultValue: '请先填写 {{idLabel}} 和 {{secretLabel}}',
          idLabel: activeVendor.fieldKeys.keyIdLabel,
          secretLabel: activeVendor.fieldKeys.keySecretLabel,
        }),
      );
      return;
    }
    setListingBuckets(true);
    try {
      const res = await (request.post('/settings/storage/buckets', {
        profile_id: editingProfile?.id,
        provider: activeVendor.key,
        access_key: ak,
        secret_key: sk,
        endpoint: String(values.endpoint || '').trim(),
      }) as Promise<{
        success?: boolean;
        message?: string;
        buckets?: ListedStorageBucket[];
      }>);
      if (!res?.success) {
        message.error(res?.message || t('storage_list_buckets_failed', '获取存储桶失败'));
        return;
      }
      const list = Array.isArray(res.buckets) ? res.buckets : [];
      setBuckets(list);
      if (list.length === 0) {
        message.warning(t('storage_no_buckets', '该账号下没有存储桶'));
        return;
      }
      message.success(
        t('storage_list_buckets_succ', {
          defaultValue: '已获取 {{count}} 个存储桶，请点击选择',
          count: list.length,
        }),
      );
    } catch (error: any) {
      message.error(
        error?.response?.data?.error?.message ||
          error?.message ||
          t('storage_list_buckets_failed', '获取存储桶失败'),
      );
    } finally {
      setListingBuckets(false);
    }
  };

  const handleNetworkTypeChange = (nextNet: 'external' | 'internal') => {
    setNetworkType(nextNet);
    const curBucket = String(modalForm.getFieldValue('bucket') || '').trim();
    const found = buckets.find((b) => b.name === curBucket);
    if (found) {
      const host = nextNet === 'internal' ? found.intranet_endpoint : found.extranet_endpoint;
      const ep =
        endpointUrl(host) || activeVendor.resolveEndpoint(found.location, nextNet, host);
      if (ep) {
        modalForm.setFieldValue('endpoint', ep);
        return;
      }
    }
    const curRegion = String(modalForm.getFieldValue('region') || '').trim();
    const curEndpoint = String(modalForm.getFieldValue('endpoint') || '').trim();
    if (curRegion || activeVendor.defaultEndpoint) {
      const ep = activeVendor.resolveEndpoint(curRegion, nextNet, curEndpoint);
      if (ep) {
        modalForm.setFieldValue('endpoint', ep);
      }
    }
  };

  const handleRegionChange = (optionVal: string) => {
    const matched = activeVendor.allRegions.find(
      (r) => (r.id ?? r.region) === optionVal || r.region === optionVal,
    );
    const ep = matched
      ? networkType === 'internal'
        ? matched.endpointInternal
        : matched.endpointExternal
      : activeVendor.resolveEndpoint(optionVal, networkType);
    if (ep) {
      modalForm.setFieldValue('endpoint', ep);
    }
  };

  const handleTestModal = async () => {
    const values = modalForm.getFieldsValue(true);
    setModalTesting(true);
    setModalTestResult(null);
    try {
      const res = await (request.post('/settings/storage/test', {
        profile_id: editingProfile?.id,
        provider: values.provider || 'tos',
        access_key: String(values.access_key || '').trim(),
        secret_key: String(values.secret_key || '').trim(),
        endpoint: String(values.endpoint || '').trim(),
        region: String(values.region || '').trim(),
        bucket: String(values.bucket || '').trim(),
        path_prefix: String(values.path_prefix || '').trim(),
        custom_domain: String(values.custom_domain || '').trim(),
      }) as Promise<TestConnectionResult>);
      setModalTestResult(res);
    } catch (error: any) {
      setModalTestResult({
        success: false,
        message:
          error?.response?.data?.error?.message ||
          error?.message ||
          t('storage_test_failed', '连接测试失败'),
      });
    } finally {
      setModalTesting(false);
    }
  };

  const handleTestRow = async (record: StorageProfile) => {
    setTestingRowId(record.id);
    try {
      const res = await (request.post('/settings/storage/test', {
        profile_id: record.id,
        provider: record.provider,
        access_key: record.access_key,
        secret_key: record.secret_key,
        endpoint: record.endpoint,
        region: record.region,
        bucket: record.bucket,
        path_prefix: record.path_prefix,
        custom_domain: record.custom_domain,
      }) as Promise<TestConnectionResult>);
      setRowTestResults((prev) => ({ ...prev, [record.id]: res }));
      if (res?.success) {
        message.success(res.message || t('storage_test_succ', '连接测试成功'));
      } else {
        message.error(res?.message || t('storage_test_failed', '连接测试失败'));
      }
    } catch (error: any) {
      const errMsg =
        error?.response?.data?.error?.message ||
        error?.message ||
        t('storage_test_failed', '连接测试失败');
      setRowTestResults((prev) => ({ ...prev, [record.id]: { success: false, message: errMsg } }));
      message.error(errMsg);
    } finally {
      setTestingRowId(null);
    }
  };

  const handleSubmitModal = async () => {
    try {
      const values = await modalForm.validateFields();
      const vendorMeta = getStorageProvider(values.provider);
      const providerKey = vendorMeta.key;
      const id = editingProfile?.id || generateProfileId(providerKey);
      const nextItem: StorageProfile = {
        id,
        name: String(values.name || '').trim(),
        provider: providerKey,
        access_key: String(values.access_key || '').trim(),
        secret_key: String(values.secret_key || '').trim(),
        endpoint: String(values.endpoint || '').trim(),
        region: vendorMeta.normalizeRegion
          ? vendorMeta.normalizeRegion(values.region)
          : String(values.region || '').trim(),
        bucket: String(values.bucket || '').trim(),
        path_prefix: String(values.path_prefix || '').trim(),
        custom_domain: String(values.custom_domain || '').trim(),
      };

      const exists = profiles.some((p) => p.id === id);
      const nextProfiles = exists
        ? profiles.map((p) => (p.id === id ? nextItem : p))
        : [...profiles, nextItem];

      let nextDefaultId = defaultProfileId;
      if (values.set_as_default) {
        nextDefaultId = id;
      } else if (editingProfile && editingProfile.id === defaultProfileId) {
        nextDefaultId = '';
      }

      await persistStorage(nextProfiles, nextDefaultId);
      setRowTestResults((prev) => {
        const copy = { ...prev };
        delete copy[id];
        return copy;
      });
      closeModal();
    } catch {
      // 表单校验失败或接口异常由全局拦截器提示
    }
  };

  const handleSetDefault = async (record: StorageProfile) => {
    if (!isStorageProfileConfigured(record)) {
      message.warning('请先补全该存储的完整凭证后再设为默认');
      return;
    }
    try {
      await persistStorage(profiles, record.id);
    } catch {
      // 错误提示由全局请求拦截器处理
    }
  };

  const handleUnsetDefault = async () => {
    try {
      await persistStorage(profiles, '');
    } catch {
      // 错误提示由全局请求拦截器处理
    }
  };

  const handleDelete = async (record: StorageProfile) => {
    const nextProfiles = profiles.filter((p) => p.id !== record.id);
    const nextDefaultId = defaultProfileId === record.id ? '' : defaultProfileId;
    try {
      await persistStorage(nextProfiles, nextDefaultId);
    } catch {
      // 存在渠道引用拦截或权限异常时由全局请求拦截器展示明确报错
    }
  };

  const regionSelectValue = activeVendor.resolveRegionOptionId
    ? activeVendor.resolveRegionOptionId(
        typeof watchedRegion === 'string' ? watchedRegion : undefined,
        typeof watchedEndpoint === 'string' ? watchedEndpoint : undefined,
      )
    : watchedRegion || undefined;

  const modalPrefixDir = toDir(watchedPrefix);
  const activeGuidePrefixDir = toDir(defaultProfile?.path_prefix);

  const columns: ColumnsType<StorageProfile> = [
    {
      title: t('storage_col_name_vendor', '名称 / 服务商'),
      key: 'name',
      render: (_, record) => {
        const vendor = getStorageProvider(record.provider);
        const isDefault = record.id === defaultProfileId;
        const configured = isStorageProfileConfigured(record);
        const displayName = formatStorageProfileName(record);
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 160 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <Text strong style={{ fontSize: 13, color: isLight ? '#09090b' : '#fafafa' }}>
                {displayName}
              </Text>
              {isDefault && (
                <span
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 3,
                    fontSize: 11,
                    padding: '1px 6px',
                    borderRadius: 4,
                    background: isLight ? '#18181b' : '#fafafa',
                    color: isLight ? '#fafafa' : '#18181b',
                    fontWeight: 600,
                    lineHeight: '16px',
                  }}
                >
                  <StarFilled style={{ fontSize: 10 }} />
                  {t('storage_badge_site_default', '站点默认')}
                </span>
              )}
              {!configured && (
                <Tag color="warning" style={{ margin: 0, fontSize: 11, lineHeight: '16px' }}>
                  {t('storage_incomplete', '配置不完整')}
                </Tag>
              )}
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 12, flexWrap: 'wrap' }}>
              <span
                style={{
                  width: 6,
                  height: 6,
                  borderRadius: '50%',
                  background: vendor.brandColor || '#1677ff',
                  flexShrink: 0,
                }}
              />
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t(`storage_provider_${vendor.key}_name`, vendor.name)}
              </Text>
              {isPluginStorageProvider(vendor) ? (
                <>
                  <Tooltip title={t('storage_source_plugin_tip', { defaultValue: '由「{{plugin}}」插件提供', plugin: vendor.pluginTitle || '第三方存储' })}>
                    <Tag color="gold" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px' }}>
                      {t('storage_source_plugin', '插件内置')}
                    </Tag>
                  </Tooltip>
                  {!isProviderEnabled(vendor.key) && (
                    <Tooltip
                      title={t('storage_plugin_disabled_row_tip', {
                        defaultValue: '「{{plugin}}」插件当前未启用，开启后可编辑或设为默认',
                        plugin: vendor.pluginTitle || '第三方存储',
                      })}
                    >
                      <Tag color="warning" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px' }}>
                        {t('storage_plugin_disabled_badge', '插件未启用')}
                      </Tag>
                    </Tooltip>
                  )}
                </>
              ) : (
                <Tag style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px' }}>
                  {t('storage_source_system', '系统内置')}
                </Tag>
              )}
            </div>
          </div>
        );
      },
    },
    {
      title: t('storage_col_bucket_region', '存储桶 / 地域'),
      key: 'bucket',
      render: (_, record) => {
        const vendor = getStorageProvider(record.provider);
        const net = vendor.detectNetworkType(record.endpoint);
        const regionOptId = vendor.resolveRegionOptionId
          ? vendor.resolveRegionOptionId(record.region, record.endpoint)
          : record.region;
        const regionMeta = vendor.allRegions.find(
          (r) => (r.id ?? r.region) === regionOptId || r.region === record.region,
        );
        const netTip = vendor.networkBadgeTips
          ? vendor.networkBadgeTips[net]
          : net === 'internal'
            ? t(
                'storage_net_internal_badge_tip',
                '服务端上传/删除走内网省流量，对外链接、客户端直传与站点读取统一使用外网地址（或自定义域名）',
              )
            : t('storage_net_external_badge_tip', '上传与读取均走公网地址');
        const netLabel =
          net === 'internal'
            ? vendor.fieldKeys.networkInternalLabel || t('storage_net_internal_upload', '内网上传')
            : vendor.fieldKeys.networkExternalLabel || t('storage_net_external', '公网');
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 180 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <Text code style={{ fontSize: 12 }}>
                {record.bucket || '—'}
              </Text>
              {record.endpoint && (
                <Tooltip title={netTip}>
                  <Tag
                    style={{
                      margin: 0,
                      fontSize: 11,
                      lineHeight: '16px',
                      borderRadius: 4,
                    }}
                  >
                    {netLabel}
                  </Tag>
                </Tooltip>
              )}
            </div>
            <Text type="secondary" style={{ fontSize: 12 }}>
              {regionMeta
                ? `${regionMeta.label} (${record.region})`
                : record.region || vendor.emptyRegionDisplay || '—'}
            </Text>
          </div>
        );
      },
    },
    {
      title: t('storage_col_prefix_domain', '路径前缀 / 域名'),
      key: 'prefix',
      render: (_, record) => {
        const prefix = toDir(record.path_prefix);
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3, maxWidth: 220 }}>
            <div>
              <Text code style={{ fontSize: 12 }}>
                {prefix || t('storage_bucket_root', '存储桶根目录/')}
              </Text>
            </div>
            {record.custom_domain ? (
              <Tooltip title={record.custom_domain}>
                <Text type="secondary" ellipsis style={{ fontSize: 11, maxWidth: 210 }}>
                  {record.custom_domain}
                </Text>
              </Tooltip>
            ) : (
              <Text type="secondary" style={{ fontSize: 11 }}>
                {t('storage_official_domain', '使用官方默认域名')}
              </Text>
            )}
          </div>
        );
      },
    },
    {
      title: t('storage_col_status', '状态'),
      key: 'status',
      width: 110,
      render: (_, record) => {
        const testRes = rowTestResults[record.id];
        if (testRes) {
          return (
            <Tooltip title={testRes.message}>
              <span
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 4,
                  fontSize: 12,
                  color: testRes.success ? '#16a34a' : '#dc2626',
                  whiteSpace: 'nowrap',
                }}
              >
                {testRes.success ? <CheckCircleFilled /> : <CloseCircleFilled />}
                {testRes.success
                  ? t('storage_status_ok', '连通正常')
                  : t('storage_status_err', '测试失败')}
              </span>
            </Tooltip>
          );
        }
        const configured = isStorageProfileConfigured(record);
        return (
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 6,
              fontSize: 12,
              whiteSpace: 'nowrap',
              color: configured
                ? isLight
                  ? '#18181b'
                  : '#fafafa'
                : isLight
                  ? '#d97706'
                  : '#fbbf24',
            }}
          >
            <span
              style={{
                width: 6,
                height: 6,
                borderRadius: '50%',
                background: configured ? '#22c55e' : '#f59e0b',
              }}
            />
            {configured
              ? t('storage_configured', '已配置')
              : t('storage_unconfigured', '未配置')}
          </span>
        );
      },
    },
    {
      title: t('common_actions', '操作'),
      key: 'actions',
      width: 196,
      align: 'right',
      render: (_, record) => {
        const isDefault = record.id === defaultProfileId;
        const configured = isStorageProfileConfigured(record);
        const rowVendor = getStorageProvider(record.provider);
        const rowPluginTitle = rowVendor.pluginTitle || '第三方存储';
        const providerEnabled = isProviderEnabled(record.provider);
        return (
          <Space size={4}>
            {isDefault ? (
              <Button
                size="small"
                type="text"
                disabled={saving}
                onClick={handleUnsetDefault}
                style={{
                  fontSize: 12,
                  color: isLight ? '#71717a' : '#a1a1aa',
                  padding: '0 6px',
                }}
              >
                {t('storage_unset_default', '取消默认')}
              </Button>
            ) : (
              <Tooltip
                title={
                  !providerEnabled
                    ? t('storage_plugin_disabled_default_tip', {
                        defaultValue: '请先在插件中心开启「{{plugin}}」插件后再设为默认',
                        plugin: rowPluginTitle,
                      })
                    : configured
                      ? t('storage_set_default_tip', '设为站点默认对象存储')
                      : t('storage_complete_before_default', '请先补全凭证后再设为默认')
                }
              >
                <Button
                  size="small"
                  disabled={!configured || !providerEnabled || saving}
                  onClick={() => handleSetDefault(record)}
                  style={{ fontSize: 12, borderRadius: 4, padding: '0 8px' }}
                >
                  {t('storage_set_default', '设为默认')}
                </Button>
              </Tooltip>
            )}
            <Tooltip
              title={
                providerEnabled
                  ? t('storage_test_btn', '测试连接')
                  : t('storage_plugin_disabled_test_tip', {
                      defaultValue: '请先在插件中心开启「{{plugin}}」插件',
                      plugin: rowPluginTitle,
                    })
              }
            >
              <Button
                type="text"
                size="small"
                icon={<ApiOutlined />}
                disabled={!providerEnabled}
                loading={testingRowId === record.id}
                onClick={() => handleTestRow(record)}
              />
            </Tooltip>
            <Tooltip title={t('common_edit', '编辑')}>
              <Button
                type="text"
                size="small"
                icon={<EditOutlined />}
                onClick={() => openEditModal(record)}
              />
            </Tooltip>
            <Popconfirm
              title={
                isDefault
                  ? t('storage_delete_default_confirm', '确定移除当前默认对象存储？')
                  : t('storage_delete_confirm', '确定移除该对象存储？')
              }
              description={
                isDefault
                  ? t(
                      'storage_delete_default_desc',
                      '移除后站点默认存储将停用，已上传到存储桶的历史文件不会被删除。',
                    )
                  : t(
                      'storage_delete_desc',
                      '仅移除站点绑定记录，不会删除存储桶内已上传的历史文件。',
                    )
              }
              okText={t('common_remove', '移除')}
              okButtonProps={{ danger: true }}
              cancelText={t('common_cancel', '取消')}
              onConfirm={() => handleDelete(record)}
            >
              <Tooltip title={t('common_delete', '删除')}>
                <Button
                  type="text"
                  size="small"
                  danger
                  icon={<DeleteOutlined />}
                  disabled={saving}
                />
              </Tooltip>
            </Popconfirm>
          </Space>
        );
      },
    },
  ];

  return (
    <div style={{ maxWidth: 960 }}>
      {/* 顶部：默认存储状态栏 + 添加按钮 */}
      <div
        style={{
          background: isLight ? '#fafafa' : '#18181b',
          border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
          borderRadius: 8,
          padding: '12px 16px',
          marginBottom: 16,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 12,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
          <Text style={{ fontSize: 13, color: isLight ? '#71717a' : '#a1a1aa' }}>
            {t('storage_site_default_label', '站点默认存储')}
          </Text>
          {defaultProfile ? (
            <>
              <span
                style={{
                  fontSize: 12,
                  padding: '2px 8px',
                  borderRadius: 6,
                  background: isLight ? '#18181b' : '#fafafa',
                  color: isLight ? '#fafafa' : '#18181b',
                  fontWeight: 600,
                }}
              >
                {formatStorageProfileName(defaultProfile)}
              </span>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {getStorageProvider(defaultProfile.provider).shortName} ·{' '}
                <Text code style={{ fontSize: 12 }}>
                  {defaultProfile.bucket}
                </Text>
              </Text>
              <Button
                size="small"
                type="text"
                disabled={saving}
                onClick={handleUnsetDefault}
                style={{
                  fontSize: 12,
                  height: 24,
                  color: isLight ? '#71717a' : '#a1a1aa',
                  padding: '0 8px',
                }}
              >
                {t('storage_unset_default', '取消默认')}
              </Button>
            </>
          ) : (
            <span
              style={{
                fontSize: 12,
                padding: '2px 8px',
                borderRadius: 6,
                background: isLight ? '#f4f4f5' : '#27272a',
                color: isLight ? '#71717a' : '#a1a1aa',
                border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
                fontWeight: 500,
              }}
            >
              {t('storage_default_none', '未设置 (停用对象存储)')}
            </span>
          )}
        </div>

        <Button
          type="primary"
          icon={<PlusOutlined />}
          onClick={openAddModal}
          disabled={saving}
        >
          {t('storage_add_btn', '添加对象存储')}
        </Button>
      </div>

      {/* 已绑定对象存储列表 */}
      <div
        style={{
          border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
          borderRadius: 8,
          background: isLight ? '#ffffff' : '#09090b',
          overflow: 'hidden',
        }}
      >
        {profiles.length === 0 ? (
          <div style={{ padding: '40px 16px' }}>
            <Empty
              description={
                <span style={{ color: isLight ? '#71717a' : '#a1a1aa', fontSize: 13 }}>
                  {t('storage_empty_desc_dynamic', {
                    defaultValue: '暂未绑定对象存储。支持绑定多个 {{vendors}} 实例，并自由切换站点默认存储。',
                    vendors: availableVendorNames,
                  })}
                </span>
              }
            >
              <Button type="primary" icon={<PlusOutlined />} onClick={openAddModal}>
                {t('storage_add_first_btn', '立即添加对象存储')}
              </Button>
            </Empty>
          </div>
        ) : (
          <Table<StorageProfile>
            rowKey="id"
            size="middle"
            loading={saving}
            columns={columns}
            dataSource={profiles}
            pagination={
              profiles.length > 20 ? { pageSize: 20, showSizeChanger: false } : false
            }
            scroll={{ x: 760 }}
          />
        )}
      </div>

      <div
        style={{
          marginTop: 8,
          fontSize: 12,
          color: isLight ? '#71717a' : '#a1a1aa',
        }}
      >
        {t('storage_multi_profile_tip_dynamic', {
          defaultValue:
            '支持同一厂商绑定多个对象存储（如多个 {{vendors}}）。标记为「站点默认」的实例用于全站文件上传与跟随站点存储的插件；渠道转存可在渠道编辑页单独指定任一已绑定的对象存储。',
          vendors: availableVendorNames,
        })}
      </div>

      {/* 存储目录说明 */}
      <div
        style={{
          marginTop: 16,
          border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
          borderRadius: 8,
          background: isLight ? '#ffffff' : '#09090b',
          padding: '14px 16px',
        }}
      >
        <Text strong style={{ fontSize: 13, color: isLight ? '#09090b' : '#fafafa' }}>
          {t('storage_dir_guide_title', '存储目录说明')}
        </Text>
        <div style={{ fontSize: 12, color: isLight ? '#71717a' : '#a1a1aa', margin: '4px 0 12px' }}>
          <span>
            {t(
              'storage_dir_guide_site_1',
              '站点存储按以下默认文件夹归类保存，目录前会自动带上路径前缀 ',
            )}
            {activeGuidePrefixDir ? (
              <Text code>{activeGuidePrefixDir}</Text>
            ) : (
              t('storage_dir_guide_no_prefix', '（当前未填，即存储桶根目录）')
            )}
            {t(
              'storage_dir_guide_2',
              '。规则对新上传的文件生效，此前上传的文件保留在原路径，照常可访问。',
            )}
          </span>
        </div>
        {SITE_STORAGE_DIRS.map((item, idx) => {
          const localizedDir =
            item.dir === 'channel_cache/{渠道ID}/'
              ? t('translation:storage.dir_channel_cache_path', 'channel_cache/{渠道ID}/')
              : item.dir === 'plugins/{插件名}/'
                ? t('translation:storage.dir_plugins_path', 'plugins/{插件名}/')
                : item.dir;
          const displayDir = `${activeGuidePrefixDir}${localizedDir}`;
          return (
            <div
              key={item.dir}
              style={{
                display: 'grid',
                gridTemplateColumns: 'minmax(180px, 240px) 1fr',
                gap: 12,
                padding: '8px 0',
                borderTop: idx === 0 ? 'none' : `1px solid ${isLight ? '#f4f4f5' : '#1f1f23'}`,
                fontSize: 12,
                lineHeight: 1.7,
              }}
            >
              <Text code style={{ wordBreak: 'break-all' }}>
                {displayDir}
              </Text>
              <span style={{ color: isLight ? '#3f3f46' : '#d4d4d8' }}>
                {t(item.descKey, item.desc)}
              </span>
            </div>
          );
        })}
      </div>

      {/* 添加 / 编辑对象存储弹窗 */}
      <Modal
        open={modalOpen}
        width={680}
        destroyOnHidden
        maskClosable={false}
        onCancel={closeModal}
        title={
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', paddingRight: 28 }}>
            <span>
              {editingProfile
                ? t('storage_modal_edit_title', '编辑对象存储')
                : t('storage_modal_add_title', '添加对象存储')}
            </span>
            {activeVendor.docUrl && (
              <a
                href={activeVendor.docUrl}
                target="_blank"
                rel="noreferrer"
                style={{
                  fontSize: 12,
                  fontWeight: 400,
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 4,
                  color: isLight ? '#71717a' : '#a1a1aa',
                }}
              >
                <LinkOutlined /> {t('storage_console_link', '控制台')}
              </a>
            )}
          </div>
        }
        footer={
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
            <Button
              icon={<ApiOutlined />}
              loading={modalTesting}
              disabled={editingDisabledPlugin}
              onClick={handleTestModal}
            >
              {t('storage_test_btn', '测试连接')}
            </Button>
            <Space>
              <Button onClick={closeModal}>{t('common_cancel', '取消')}</Button>
              <Button
                type="primary"
                loading={saving}
                disabled={editingDisabledPlugin}
                onClick={handleSubmitModal}
              >
                {t('storage_save_btn', '保存配置')}
              </Button>
            </Space>
          </div>
        }
      >
        {modalTestResult && (
          <Alert
            type={modalTestResult.success ? 'success' : 'error'}
            showIcon
            closable
            onClose={() => setModalTestResult(null)}
            style={{ marginBottom: 14, borderRadius: 6 }}
            message={
              modalTestResult.success
                ? t('storage_test_succ', '连接测试成功')
                : t('storage_test_failed', '连接测试失败')
            }
            description={modalTestResult.message}
          />
        )}

        <Form form={modalForm} layout="vertical" requiredMark="optional" autoComplete="off">
          {/* 1. 服务商选择与自定义名称（区分系统内置与插件内置） */}
          <Form.Item
            label={t('storage_vendor_select_label', '存储服务商')}
            name="provider"
            rules={[{ required: true }]}
            extra={
              editingProfile ? (
                <span style={{ fontSize: 11, color: isLight ? '#71717a' : '#a1a1aa' }}>
                  {t('storage_vendor_locked_edit_hint', '已有存储配置不可更改服务商，如需切换厂商请新建一项。')}
                </span>
              ) : undefined
            }
          >
            {(() => {
              const renderVendorCard = (p: StorageProviderMeta) => {
                const selected = watchedProvider === p.key;
                const disabledPlugin = isPluginStorageProvider(p) && !isProviderEnabled(p.key);
                const locked = (Boolean(editingProfile) && !selected) || (disabledPlugin && !selected);
                return (
                  <div
                    key={p.key}
                    onClick={() => handleVendorSwitch(p.key)}
                    style={{
                      border: selected
                        ? isLight
                          ? '2px solid #18181b'
                          : '2px solid #fafafa'
                        : isLight
                          ? '1px solid #e4e4e7'
                          : '1px solid #27272a',
                      background: selected
                        ? isLight
                          ? '#fafafa'
                          : '#18181b'
                        : isLight
                          ? '#ffffff'
                          : '#09090b',
                      borderRadius: 8,
                      padding: '10px 12px',
                      cursor: locked ? 'not-allowed' : editingProfile ? 'default' : 'pointer',
                      opacity: locked ? 0.45 : 1,
                      transition: 'all 0.15s ease',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                        <span
                          style={{
                            width: 8,
                            height: 8,
                            borderRadius: '50%',
                            background: p.brandColor || '#1677ff',
                            flexShrink: 0,
                          }}
                        />
                        <Text strong style={{ fontSize: 13 }}>
                          {t(`storage_provider_${p.key}_name`, p.name)}
                        </Text>
                      </div>
                      {isPluginStorageProvider(p) ? (
                        <Tag
                          color={disabledPlugin ? 'warning' : 'gold'}
                          style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px', flexShrink: 0 }}
                        >
                          {disabledPlugin
                            ? t('storage_plugin_disabled_badge', '插件未启用')
                            : t('storage_source_plugin', '插件内置')}
                        </Tag>
                      ) : (
                        <Tag style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px', flexShrink: 0 }}>
                          {t('storage_source_system', '系统内置')}
                        </Tag>
                      )}
                    </div>
                    <div
                      style={{
                        fontSize: 11,
                        color: isLight ? '#71717a' : '#a1a1aa',
                        marginTop: 4,
                        paddingLeft: 16,
                      }}
                    >
                      {t(`storage_provider_${p.key}_brand`, p.brand)}
                    </div>
                  </div>
                );
              };

              return (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 6 }}>
                      <Text type="secondary" style={{ fontSize: 11, fontWeight: 500 }}>
                        {t('storage_source_system', '系统内置')}
                      </Text>
                    </div>
                    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 10 }}>
                      {builtinProviders.map(renderVendorCard)}
                    </div>
                  </div>
                  {modalPluginProviders.length > 0 && (
                    <div>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 6, flexWrap: 'wrap' }}>
                        <Text type="secondary" style={{ fontSize: 11, fontWeight: 500 }}>
                          {t('storage_source_plugin', '插件内置')}
                        </Text>
                        {Array.from(
                          new Set(modalPluginProviders.map((p) => p.pluginTitle || '第三方存储')),
                        ).map((title) => (
                          <Tag
                            key={title}
                            color="gold"
                            style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px' }}
                          >
                            {title}
                          </Tag>
                        ))}
                      </div>
                      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 10 }}>
                        {modalPluginProviders.map(renderVendorCard)}
                      </div>
                    </div>
                  )}
                </div>
              );
            })()}
          </Form.Item>

          {editingDisabledPlugin && (
            <Alert
              type="warning"
              showIcon
              style={{ marginBottom: 14, borderRadius: 6, fontSize: 12 }}
              title={t('storage_editing_disabled_plugin_title', {
                defaultValue: '「{{plugin}}」插件当前未启用',
                plugin: activeVendor.pluginTitle || '第三方存储',
              })}
              description={t('storage_editing_disabled_plugin_desc', {
                defaultValue: '请先前往插件中心开启「{{plugin}}」插件，再测试连接或保存修改。',
                plugin: activeVendor.pluginTitle || '第三方存储',
              })}
              action={
                <Link
                  to={`/${adminPath}/plugins/${activeVendor.pluginName || 'third_party_storage'}/config`}
                  onClick={closeModal}
                  style={{ fontSize: 12, fontWeight: 500, whiteSpace: 'nowrap' }}
                >
                  {t('storage_goto_enable_plugin', '去开启插件 →')}
                </Link>
              }
            />
          )}

          <Form.Item
            label={t('storage_profile_name_label', '配置名称（选填）')}
            name="name"
            extra={
              <span style={{ fontSize: 11, color: isLight ? '#71717a' : '#a1a1aa' }}>
                {t(
                  'storage_profile_name_hint',
                  '用于区分同厂商的多个存储实例，如「火山北京主桶」「腾讯香港备桶」；留空则自动以厂商与存储桶命名',
                )}
              </span>
            }
          >
            <Input
              maxLength={60}
              placeholder={t('storage_profile_name_ph', '例如：火山北京主桶')}
            />
          </Form.Item>

          <Divider style={{ margin: '10px 0 14px' }} />

          {/* 2. 访问凭证 */}
          <Row gutter={14}>
            <Col xs={24} sm={12}>
              <Form.Item
                label={activeVendor.fieldKeys.keyIdLabel}
                name="access_key"
                rules={[
                  {
                    required: true,
                    whitespace: true,
                    message: `请填写 ${activeVendor.fieldKeys.keyIdLabel}`,
                  },
                ]}
              >
                <Input
                  placeholder={t(
                    `storage_${activeVendor.key}_key_id_ph`,
                    activeVendor.fieldKeys.keyIdPlaceholder,
                  )}
                />
              </Form.Item>
            </Col>
            <Col xs={24} sm={12}>
              <Form.Item
                label={activeVendor.fieldKeys.keySecretLabel}
                name="secret_key"
                rules={[
                  {
                    required: true,
                    whitespace: true,
                    message: `请填写 ${activeVendor.fieldKeys.keySecretLabel}`,
                  },
                ]}
              >
                <MaskedSecretInput
                  placeholder={t(
                    `storage_${activeVendor.key}_key_secret_ph`,
                    activeVendor.fieldKeys.keySecretPlaceholder,
                  )}
                  onRequestPlain={
                    editingProfile?.id
                      ? requestSettingSecret('storage', 'secret_key', editingProfile.id)
                      : undefined
                  }
                />
              </Form.Item>
            </Col>
          </Row>

          {/* 获取存储桶快捷选择器 */}
          <div style={{ marginBottom: 14 }}>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                marginBottom: 8,
              }}
            >
              <Text strong style={{ fontSize: 13 }}>
                {activeVendor.fieldKeys.bucketLabel || t('storage_bucket_title', '存储桶')}
              </Text>
              <Button
                size="small"
                loading={listingBuckets}
                disabled={editingDisabledPlugin}
                onClick={handleListBuckets}
              >
                {activeVendor.fieldKeys.listBucketsBtn || t('storage_fetch_buckets_btn', '获取存储桶')}
              </Button>
            </div>
            {buckets.length > 0 && (
              <div
                style={{
                  maxHeight: 152,
                  overflow: 'auto',
                  border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
                  borderRadius: 8,
                  padding: 8,
                  marginBottom: 8,
                  background: isLight ? '#fafafa' : '#09090b',
                }}
              >
                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: 'repeat(auto-fill, minmax(190px, 1fr))',
                    gap: 8,
                  }}
                >
                  {buckets.map((b) => {
                    const selected = watchedBucket === b.name;
                    return (
                      <Button
                        key={b.name}
                        type="text"
                        onClick={() => applyBucket(b)}
                        style={{
                          width: '100%',
                          height: 34,
                          padding: '0 10px',
                          display: 'flex',
                          justifyContent: 'flex-start',
                          overflow: 'hidden',
                          borderRadius: 6,
                          border: `1px solid ${
                            selected
                              ? isLight
                                ? '#18181b'
                                : '#fafafa'
                              : isLight
                                ? '#e4e4e7'
                                : '#27272a'
                          }`,
                          background: selected
                            ? isLight
                              ? '#18181b'
                              : '#fafafa'
                            : isLight
                              ? '#ffffff'
                              : '#18181b',
                          color: selected
                            ? isLight
                              ? '#fafafa'
                              : '#18181b'
                            : isLight
                              ? '#18181b'
                              : '#fafafa',
                        }}
                      >
                        <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {b.name}
                          {b.location ? ` (${b.location})` : ''}
                        </span>
                      </Button>
                    );
                  })}
                </div>
              </div>
            )}

            <Row gutter={14}>
              <Col xs={24} sm={12}>
                <Form.Item
                  label={activeVendor.fieldKeys.bucketLabel || t('storage_bucket_name_label', '存储桶名称 (Bucket)')}
                  name="bucket"
                  rules={[
                    {
                      required: true,
                      whitespace: true,
                      message: activeVendor.fieldKeys.bucketRequiredMessage || '请选择或填写存储桶名称',
                    },
                    ...(activeVendor.fieldKeys.bucketPattern
                      ? [
                          {
                            pattern: activeVendor.fieldKeys.bucketPattern,
                            message: activeVendor.fieldKeys.bucketPatternMessage || '格式无效',
                          },
                        ]
                      : []),
                  ]}
                  extra={
                    activeVendor.fieldKeys.bucketExtra ? (
                      <span style={{ fontSize: 11, color: isLight ? '#71717a' : '#a1a1aa' }}>
                        {activeVendor.fieldKeys.bucketExtra}
                      </span>
                    ) : undefined
                  }
                >
                  <Input
                    placeholder={
                      activeVendor.fieldKeys.bucketPlaceholder ||
                      t('storage_bucket_name_ph', '点击「获取存储桶」选择或手动填写')
                    }
                  />
                </Form.Item>
              </Col>
              <Col xs={24} sm={12}>
                <Form.Item
                  label={activeVendor.fieldKeys.networkLabel || t('storage_network_type', '网络类型')}
                  extra={
                    <span style={{ fontSize: 11, color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {activeVendor.fieldKeys.networkHint ||
                        t(
                          'storage_internal_net_hint_generic',
                          '选内网时须同地域：服务端上传/删除走内网省流量，对外链接、直传与站点读取统一走外网地址（或自定义域名）。',
                        )}
                    </span>
                  }
                >
                  <Radio.Group
                    value={networkType}
                    optionType="button"
                    buttonStyle="solid"
                    style={{ width: '100%', display: 'flex' }}
                    onChange={(e) => handleNetworkTypeChange(e.target.value)}
                  >
                    <Radio.Button value="external" style={{ flex: 1, textAlign: 'center' }}>
                      {activeVendor.fieldKeys.networkExternalLabel || t('storage_net_external', '公网')}
                    </Radio.Button>
                    <Radio.Button value="internal" style={{ flex: 1, textAlign: 'center' }}>
                      {activeVendor.fieldKeys.networkInternalLabel || t('storage_net_internal', '内网')}
                    </Radio.Button>
                  </Radio.Group>
                </Form.Item>
              </Col>
              <Col xs={24} sm={12}>
                <Form.Item
                  label={activeVendor.fieldKeys.regionLabel || t('storage_data_region', '数据地域')}
                  name="region"
                  rules={
                    activeVendor.fieldKeys.regionOptional
                      ? []
                      : [{ required: true, whitespace: true, message: '请选择数据地域' }]
                  }
                  getValueProps={() => ({ value: regionSelectValue })}
                  getValueFromEvent={(optionVal: string) => {
                    const matched = activeVendor.allRegions.find(
                      (r) => (r.id ?? r.region) === optionVal || r.region === optionVal,
                    );
                    return matched ? matched.region : String(optionVal || '').replace(/^byteplus:/, '');
                  }}
                >
                  <Select
                    allowClear={Boolean(activeVendor.fieldKeys.regionOptional)}
                    placeholder={
                      activeVendor.fieldKeys.regionPlaceholder ||
                      t('storage_select_region_ph', '选择存储桶后自动填入，或手动选择地域')
                    }
                    showSearch
                    optionFilterProp="label"
                    onChange={handleRegionChange}
                  >
                    {regionSelectValue &&
                      !activeVendor.allRegions.some(
                        (r) =>
                          (r.id ?? r.region) === regionSelectValue ||
                          r.region === regionSelectValue,
                      ) && (
                        <Select.Option
                          key={regionSelectValue}
                          value={regionSelectValue}
                          label={regionSelectValue}
                        >
                          {regionSelectValue}
                        </Select.Option>
                      )}
                    {activeVendor.regionGroups.map((g) => (
                      <Select.OptGroup
                        key={g.group}
                        label={
                          <span
                            style={{
                              fontWeight: 600,
                              fontSize: 12,
                              display: 'inline-flex',
                              alignItems: 'center',
                              gap: 5,
                            }}
                          >
                            {g.group.startsWith('🇨🇳') ? <RegionFlagSvg code="CNY" /> : null}
                            <span>{g.group.replace(/^🇨🇳\s*/, '')}</span>
                          </span>
                        }
                      >
                        {g.regions.map((r) => {
                          const presetHost = (
                            networkType === 'internal' ? r.endpointInternal : r.endpointExternal
                          ).replace(/^https?:\/\//, '');
                          const optionValue = r.id ?? r.region;
                          return (
                            <Select.Option
                              key={optionValue}
                              value={optionValue}
                              label={`${r.label} ${r.region} ${presetHost}`}
                            >
                              <div
                                style={{
                                  display: 'flex',
                                  justifyContent: 'space-between',
                                  alignItems: 'center',
                                  gap: 8,
                                }}
                              >
                                <span>
                                  {r.label}
                                  <span
                                    style={{
                                      marginLeft: 6,
                                      color: isLight ? '#a1a1aa' : '#52525b',
                                      fontSize: 11,
                                    }}
                                  >
                                    {r.region}
                                  </span>
                                </span>
                                <span
                                  style={{
                                    color: isLight ? '#a1a1aa' : '#52525b',
                                    fontSize: 11,
                                  }}
                                >
                                  {presetHost}
                                </span>
                              </div>
                            </Select.Option>
                          );
                        })}
                      </Select.OptGroup>
                    ))}
                  </Select>
                </Form.Item>
              </Col>
              <Col xs={24} sm={12}>
                <Form.Item
                  label={activeVendor.fieldKeys.endpointLabel || t('storage_endpoint_label', '网络请求地址')}
                  name="endpoint"
                  rules={[{ required: true, whitespace: true, message: '请填写网络请求地址' }]}
                  extra={
                    <span style={{ fontSize: 11, color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {t('storage_endpoint_auto_hint', '由存储桶与网络类型自动填入，支持按需微调')}
                    </span>
                  }
                >
                  <Input
                    placeholder={
                      activeVendor.fieldKeys.endpointPlaceholder ||
                      activeVendor.defaultEndpoint ||
                      'https://storage-endpoint.example.com'
                    }
                  />
                </Form.Item>
              </Col>
            </Row>
            {activeVendor.noticeAlert && (
              <Alert
                type="info"
                showIcon
                style={{ marginTop: 4, fontSize: 12, padding: '8px 12px', borderRadius: 6 }}
                message={activeVendor.noticeAlert}
              />
            )}
          </div>

          <Divider style={{ margin: '6px 0 14px' }} />

          {/* 3. 域名与路径 */}
          <Row gutter={14}>
            <Col xs={24} sm={12}>
              <Form.Item
                label={activeVendor.fieldKeys.pathPrefixLabel || t('storage_path_prefix_label', '路径前缀')}
                name="path_prefix"
                extra={
                  <span style={{ fontSize: 11, color: isLight ? '#71717a' : '#a1a1aa' }}>
                    {t('storage_prefix_hint_site', {
                      defaultValue: '所有文件存放在 {{dir}} 下，目录用途见列表下方说明',
                      dir: modalPrefixDir || t('storage_bucket_root', '存储桶根目录/'),
                    })}
                  </span>
                }
              >
                <Input placeholder={t('storage_path_prefix_ph', '如 assets/')} />
              </Form.Item>
            </Col>
            <Col xs={24} sm={12}>
              <Form.Item
                label={activeVendor.fieldKeys.customDomainLabel || t('storage_custom_domain_label', '自定义域名 / CDN')}
                name="custom_domain"
              >
                <Input placeholder={t('storage_custom_domain_ph', '如 https://cdn.example.com')} />
              </Form.Item>
            </Col>
          </Row>

          <Form.Item name="set_as_default" valuePropName="checked" style={{ marginBottom: 0 }}>
            <Checkbox>
              {t('storage_set_as_site_default_checkbox', '保存后设为站点默认对象存储')}
            </Checkbox>
          </Form.Item>
        </Form>
      </Modal>
      {totpModal}
    </div>
  );
};
