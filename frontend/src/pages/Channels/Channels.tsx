/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useRef, useState } from 'react';
import ModelSelector from '../../components/ModelSelector';
import { Button, Space, Tag, Form, Input, InputNumber, message, Popconfirm, Card, Typography, Select, Row, Col, Switch, Grid, Segmented, Tooltip, Divider, Alert, Checkbox, Spin, Radio, Popover, Modal } from 'antd';
import { useListPager } from '../../components/ListPagination';
import BatchExitButton from '../../components/BatchExitButton';
import BatchToolbarCollapse from '../../components/BatchToolbarCollapse';
import { PlusOutlined, EditOutlined, DeleteOutlined, ArrowLeftOutlined, ArrowRightOutlined, CloseOutlined, DownOutlined, UnorderedListOutlined, AppstoreOutlined, ApartmentOutlined, SettingOutlined, StopOutlined, ExperimentOutlined, CalculatorOutlined, CheckSquareOutlined, CheckCircleOutlined, LockOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useNavigate, useLocation, useParams, useSearchParams, Navigate, Link } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import { DISC_SITE_FLOOR, decodeUserLevelDiscountMask } from '../../utils/userLevelDiscount';
import useSettingsStore from '../../store/settings';
import type { Channel, ChannelCategory } from '../../types';
import { useThemeStore } from '../../store/theme';
import ChannelCategoryManager from '../../components/Channels/ChannelCategoryManager';
import {
  buildCategorySelectOptions,
  formatCategoryDisplayName,
  getCategoryScopeIds,
  splitChannelCategories,
} from '../../utils/channelCategory';
import { BoundModelsModal, BoundModelsTrigger, type BoundModelInfo } from './components/BoundModelsModal';
import { ChannelBillingSimulator } from './components/ChannelBillingSimulator';
import { ChannelListView } from './components/ChannelListView';
import { ChannelMappingPanel } from './components/ChannelMappingPanel';
import { ChannelUpstreamPanel, QuickEditScheduleModal } from './components/ChannelUpstreamPanel';
import { channelAnalysisPath, channelEditPath, channelListPath, channelNewPath } from './channelPaths';
import {
  STORAGE_PROVIDERS,
  getStorageProvider,
  isKnownStorageProvider,
  parseSiteStorageBrief,
  resolveActiveSiteStorageProfile,
  type SiteStorageBrief,
  type SiteStorageProfileBrief,
} from '../../components/Storage';
import {
  parseQuotaLimitInput,
  formatQuotaLimitDisplay,
  validateQuotaHierarchy,
} from '../../utils/quotaPeriod';
import {
  COMFYUI_DISPATCH_DEFAULT,
  channelBoundModels,
  cleanHaDisabledSubs,
  cleanHaModelMapping,
  cleanResModelMapping,
  computeEffectiveUpstreamSchedule,
  countFilled,
  dropRecordKeys,
  formatMeltdownRemain,
  getChannelDisabledDisplay,
  getGroupDisabledDisplay,
  isFilled,
  isTkeapiManagedResource,
  locateChannelIdsByModel,
  parseChannelConfig,
  parseComfyuiServerIds,
  rekeyMappingToModelId,
  rekeyMappingToSelection,
  resScopeKey,
  selectionModelId,
  resolveChannelStorageStatus,
  tkeapiModelSourcePluginPath,
  type ResModelMapping,
} from './utils/channelHelpers';

const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

const Channels: React.FC = () => {
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const { t } = useTranslation();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '$';
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const quotaTz = settings?.site?.default_timezone || 'Asia/Shanghai';
  const [channels, setChannels] = useState<Channel[]>([]);
  const [viewMode, setViewMode] = useState<'list' | 'card'>(() => {
    return (localStorage.getItem('channels_view_mode') as 'list' | 'card') || 'card';
  });
  const { page: currentPage, pageSize, setPage: setCurrentPage, setPageSize, onChange: onPageChange } = useListPager(
    (localStorage.getItem('channels_view_mode') as 'list' | 'card') === 'list' ? 20 : 24
  );
  const [availableModels, setAvailableModels] = useState<any[]>([]);
  const [unlistedModels, setUnlistedModels] = useState<any[]>([]);
  const [unlistedModelsLoaded, setUnlistedModelsLoaded] = useState(false);
  const [availableUserLevels, setAvailableUserLevels] = useState<any[]>([]);
  const [presets, setPresets] = useState<any[]>([]);
  const [activePlugins, setActivePlugins] = useState<Record<string, boolean>>({});
  const [loading, setLoading] = useState(true);
  const [editingChannel, setEditingChannel] = useState<Channel | null>(null);
  const [form] = Form.useForm();
  const navigate = useNavigate();
  const location = useLocation();
  const { id: routeParamId } = useParams<{ id?: string }>();
  const [searchParams] = useSearchParams();
  const normalizedPath = location.pathname.replace(/\/$/, '');
  const isNewRoute = /\/channels\/new$/.test(normalizedPath);
  const isEditRoute = /\/channels\/edit\/[^/]+$/.test(normalizedPath);
  const routeEditId = isEditRoute ? routeParamId : undefined;
  const isEditorOpen = isNewRoute || isEditRoute;
  const editQueryId = searchParams.get('edit');

  const handleCloseModal = () => {
    if (location.state && (location.state as { from?: string }).from === 'model-display') {
      navigate(`/${adminPath}/channels/model-display`);
    } else {
      navigate(channelListPath(adminPath));
    }
  };
  const [showMapping, setShowMapping] = useState(false);
  const [activeMappingInputs, setActiveMappingInputs] = useState<string[]>([]);
  const [modelMappingState, setModelMappingState] = useState<Record<string, string>>({});
  // 高可用渠道组：编辑态按已选 mid 存 { mid: { sub_channel_id: alias } }，保存时写成 model_id
  const [haModelMappingState, setHaModelMappingState] = useState<Record<string, Record<string, string>>>({});
  // 高可用渠道组：按模型禁用指定子渠道 { mid: [sub_channel_id, ...] }，保存时写成 model_id
  const [haModelDisabledSubsState, setHaModelDisabledSubsState] = useState<Record<string, number[]>>({});
  // 分辨率映射：编辑态 { mid: { "default"|subId: { "480p"|"1k": alias } } }
  const [resModelMappingState, setResModelMappingState] = useState<ResModelMapping>({});
  const [expandedHaModels, setExpandedHaModels] = useState<string[]>([]);
  // 展开的分辨率高级面板 key：`${modelId}:${scopeKey}`
  const [expandedResScopes, setExpandedResScopes] = useState<string[]>([]);
  // 用户动态添加的分辨率项：{ `${modelId}:${scope}`: ['540p', '1024x1024'] }
  const [customResScopes, setCustomResScopes] = useState<Record<string, string[]>>({});
  const [submitting, setSubmitting] = useState(false);
  const screens = useBreakpoint();
  const [isExcludeMode, setIsExcludeMode] = useState(false);
  const [activeRightPanel, setActiveRightPanel] = useState<'models' | 'levels' | 'mapping' | 'presets'>('models');
  const [presetSearchText, setPresetSearchText] = useState('');
  /** 选择上游渠道 / 高可用绑定物理上游：全部 | 激活 | 禁用 */
  const [upstreamStatusFilter, setUpstreamStatusFilter] = useState<'all' | 1 | 0>('all');
  const [enableQuota, setEnableQuota] = useState(false);
  const [upstreamTab, setUpstreamTab] = useState<'preset' | 'volcengine_enhance' | 'comfyui'>('preset');
  const [volcengineEnhanceKeys, setVolcengineEnhanceKeys] = useState<any[]>([]);
  const [comfyuiServers, setComfyuiServers] = useState<any[]>([]);
  const [comfyuiDispatchRules, setComfyuiDispatchRules] = useState<any[]>([]);
  /** 模型选择的桥接状态，同步 form store 与 ModelSelector 双向数据 */
  const [channelModelMids, setChannelModelMids] = useState<string[]>([]);
  const [selectedSubChannelAids, setSelectedSubChannelAids] = useState<any[]>([]);
  const [hideDisabledSubChannels, setHideDisabledSubChannels] = useState(false);
  const [haRules, setHaRules] = useState<{ id: string; name: string; retries: number }[]>([]);
  const [haDef, setHaDef] = useState('');
  // 熔断状态 Map: { channelId: { channel_meltdown, sub_channels } }
  const [meltdownMap, setMeltdownMap] = useState<Record<number, any>>({});
  const [meltdownLoading, setMeltdownLoading] = useState<Record<number, boolean>>({});
  const [subMeltLoading, setSubMeltLoading] = useState<Record<string, boolean>>({});

  // 计费全链路模拟仿真状态
  const [simulatingChannel, setSimulatingChannel] = useState<Channel | null>(null);

  // 快速编辑上游渠道在当前渠道分组下的优先级、权重
  const [quickEditModalOpen, setQuickEditModalOpen] = useState(false);
  const [quickEditTarget, setQuickEditTarget] = useState<any>(null);
  const [quickEditLoading, setQuickEditLoading] = useState(false);
  const [quickEditForm] = Form.useForm();

  const renderUpstreamScheduleTags = (
    preset: any,
    size: 'xs' | 'sm' = 'sm',
    onlyRate = false,
  ) => {
    const sched = computeEffectiveUpstreamSchedule(preset, configObj);
    const baseStyle: React.CSSProperties = size === 'xs'
      ? { margin: 0, fontSize: 10, lineHeight: '14px', height: 16, padding: '0 4px', borderRadius: 2 }
      : { margin: 0, fontSize: 11, borderRadius: 4, padding: '0 4px', lineHeight: '18px' };
    const defaultTagStyle: React.CSSProperties = {
      ...baseStyle,
      background: isLight ? '#f4f4f5' : '#27272a',
      color: isLight ? '#18181b' : '#f4f4f5',
      border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
    };
    const isDisplayUpstream =
      preset?.upstream_system === 'newapi' &&
      Boolean((preset?.upstream_group || '').trim()) &&
      preset?.upstream_sync_mode === 'display' &&
      preset?.upstream_synced_rate !== null &&
      preset?.upstream_synced_rate !== undefined &&
      Number.isFinite(Number(preset.upstream_synced_rate));
    const rateTag = (
      <>
        <Tooltip title={t('channels.upstream_rate_global_tip', '上游渠道倍率 {{rate}}x（全局统一）', { rate: sched.rate })}>
          <Tag style={defaultTagStyle}>
            {t('channels.rate_label', '倍率')}: {sched.rate}x
          </Tag>
        </Tooltip>
        {isDisplayUpstream && (
          <Tooltip title={t('channels.display_mode_tag_tip_title', '展示上游倍率（不修改渠道倍率）')}>
            <Tag color="cyan" style={baseStyle}>
              ({t('channels.upstream_short', '上游')} {Number(preset.upstream_synced_rate)}x)
            </Tag>
          </Tooltip>
        )}
      </>
    );
    if (onlyRate) return rateTag;

    const customTagStyle: React.CSSProperties = {
      ...baseStyle,
      background: isLight ? '#e6f4ff' : 'rgba(22,119,255,0.16)',
      color: isLight ? '#0958d9' : '#69b1ff',
      border: `1px solid ${isLight ? '#91caff' : 'rgba(22,119,255,0.45)'}`,
      fontWeight: 600,
    };

    return (
      <>
        {rateTag}
        <Tooltip
          title={
            sched.customPriority !== undefined
              ? t('channels.custom_priority_tip', '当前渠道分组独立优先级 {{priority}}（预设默认: {{def}}）', { priority: sched.priority, def: sched.defaultPriority })
              : t('channels.follow_default_priority_tip', '跟随上游预设默认优先级 {{def}}', { def: sched.defaultPriority })
          }
        >
          <Tag style={sched.customPriority !== undefined ? customTagStyle : defaultTagStyle}>
            {t('channels.priority', '优先级')}: {sched.priority}
          </Tag>
        </Tooltip>
        <Tooltip
          title={
            sched.customWeight !== undefined
              ? t('channels.custom_weight_tip', '当前渠道分组独立权重 {{weight}}（预设默认: {{def}}）', { weight: sched.weight, def: sched.defaultWeight })
              : t('channels.follow_default_weight_tip', '跟随上游预设默认权重 {{def}}', { def: sched.defaultWeight })
          }
        >
          <Tag style={sched.customWeight !== undefined ? customTagStyle : defaultTagStyle}>
            {t('channels.weight', '权重')}: {sched.weight}
          </Tag>
        </Tooltip>
        {sched.rpmLimit > 0 && (
          <Tooltip title={t('channels.custom_rpm_tip', '当前渠道分组限制每分钟最多 {{rpm}} 次请求（满额自动切同组备选，不计入故障熔断）', { rpm: sched.rpmLimit })}>
            <Tag style={customTagStyle}>
              RPM: {sched.rpmLimit}{t('channels.per_minute_unit', '/分')}
            </Tag>
          </Tooltip>
        )}
      </>
    );
  };

  const handleQuickEditPreset = (target: any) => {
    if (!target || target.id === -99) return;
    const sched = computeEffectiveUpstreamSchedule(target, configObj);
    setQuickEditTarget(target);
    quickEditForm.setFieldsValue({
      rate: sched.rate,
      priority: sched.priority,
      weight: sched.weight,
      rpm_limit: sched.rpmLimit,
    });
    setQuickEditModalOpen(true);
  };

  const upsertChannelInState = (id: number, patch: Partial<Channel>, prependIfMissing = false) => {
    setChannels((prev) => {
      const exists = prev.some((c) => c.id === id);
      if (exists) return prev.map((c) => (c.id === id ? { ...c, ...patch } : c));
      return prependIfMissing ? [patch as Channel, ...prev] : prev;
    });
    if (editingChannel?.id === id) {
      setEditingChannel((prev) => (prev ? { ...prev, ...patch } : prev));
    }
  };

  const updateOverridesInConfig = (
    baseCfg: Record<string, any>,
    targetKey: string,
    buildEntry: (prevEntry: Record<string, any>) => Record<string, any>,
  ) => {
    const nextOverrides: Record<string, Record<string, any>> = { ...(baseCfg.upstream_overrides || {}) };
    const entry = buildEntry({ ...(nextOverrides[targetKey] || {}) });
    if (Object.keys(entry).length > 0) nextOverrides[targetKey] = entry;
    else delete nextOverrides[targetKey];
    const nextCfg: Record<string, any> = { ...baseCfg };
    if (Object.keys(nextOverrides).length > 0) nextCfg.upstream_overrides = nextOverrides;
    else delete nextCfg.upstream_overrides;
    return nextCfg;
  };

  const applyQuickEditSchedule = async (newPriority: number, newWeight: number, newRpmLimit: number = 0) => {
    if (!quickEditTarget?.id) return;
    setQuickEditLoading(true);
    try {
      const defaultPriority = Number(quickEditTarget.priority ?? 0);
      const defaultWeight = Number(quickEditTarget.weight ?? 1);
      const targetKey = String(quickEditTarget.id);
      const buildEntry = (prevOv: Record<string, any>) => {
        const entry: Record<string, any> = {};
        if (newPriority !== defaultPriority) entry.priority = newPriority;
        if (newWeight !== defaultWeight) entry.weight = newWeight;
        if (newRpmLimit > 0) entry.rpm_limit = newRpmLimit;
        if (prevOv.status === 0) {
          entry.status = 0;
          if (prevOv.disable_reason) entry.disable_reason = prevOv.disable_reason;
        }
        return entry;
      };
      const nextConfigObj = updateOverridesInConfig(configObj, targetKey, buildEntry);
      const hasCustom = Boolean(nextConfigObj.upstream_overrides?.[targetKey]);
      setConfigObj(nextConfigObj);

      if (editingChannel?.id) {
        const persistedConfig = updateOverridesInConfig(parseChannelConfig(editingChannel), targetKey, buildEntry);
        const saved: any = await request.put(`/channels/${editingChannel.id}`, { config: persistedConfig });
        const updatedChannel = (saved?.data || saved) as Channel;
        if (updatedChannel?.id) upsertChannelInState(updatedChannel.id, updatedChannel);
      }

      message.success(
        hasCustom
          ? t('channels.saved_group_schedule', '已保存当前渠道分组的独立调度参数')
          : t('channels.restored_default_schedule', '已恢复跟随上游预设默认调度参数'),
      );
      setQuickEditModalOpen(false);
      setQuickEditTarget(null);
    } catch (err: any) {
      console.error('更新当前分组上游调度配置失败:', err);
      message.error(err?.message || t('channels.update_group_schedule_failed', '更新当前分组上游调度配置失败'));
    } finally {
      setQuickEditLoading(false);
    }
  };

  const handleSaveQuickEdit = async () => {
    try {
      const values = await quickEditForm.validateFields();
      if (!quickEditTarget?.id) return;
      const newPriority = Math.round(Number(values.priority ?? 0));
      const newWeight = Math.max(1, Math.round(Number(values.weight ?? 1)));
      const newRpmLimit = Math.max(0, Math.round(Number(values.rpm_limit ?? 0)));
      await applyQuickEditSchedule(newPriority, newWeight, newRpmLimit);
    } catch (err: any) {
      if (err?.errorFields) return;
    }
  };

  const handleResetQuickEdit = async () => {
    if (!quickEditTarget?.id) return;
    const defaultRate = Number(quickEditTarget.rate ?? 1.0);
    const defaultPriority = Number(quickEditTarget.priority ?? 0);
    const defaultWeight = Number(quickEditTarget.weight ?? 1);
    quickEditForm.setFieldsValue({
      rate: defaultRate,
      priority: defaultPriority,
      weight: defaultWeight,
      rpm_limit: 0,
    });
    await applyQuickEditSchedule(defaultPriority, defaultWeight, 0);
  };

  // useRef to hold reliable copies of models/levels/category outside AntD form store
  // (form store gets corrupted when model_mapping Form.Items are registered)
  const modelsRef = useRef<string[]>([]);
  const levelsRef = useRef<string[]>([]);
  const categoryIdRef = useRef<number | null>(null);
  const hydratedEditIdRef = useRef<string | null>(null);
  const newFormReadyRef = useRef(false);
  const saveIntentRef = useRef<'stay' | 'exit'>('exit');
  const keepEditorIdRef = useRef<string | null>(null);

  const [statusFilter, setStatusFilter] = useState<number | 'all'>(1);
  const [categoryFilter, setCategoryFilter] = useState<number | 'all' | 'unclassified'>('all');
  const [subCategoryFilter, setSubCategoryFilter] = useState<number | 'all' | 'direct'>('all');
  const [typeFilter, setTypeFilter] = useState<'all' | 'default' | 'volcengine' | 'ha' | 'comfyui' | 'tkeapi_model_source'>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [modelLocateQuery, setModelLocateQuery] = useState('');
  const [configObj, setConfigObj] = useState<Record<string, any>>({});
  /** 站点存储状态摘要（由 /channels 列表下发，无任何密钥信息） */
  const [siteStorage, setSiteStorage] = useState<SiteStorageBrief | null>(null);
  const siteStorageProfiles = useMemo<SiteStorageProfileBrief[]>(() => {
    if (!siteStorage) return [];
    if (Array.isArray(siteStorage.profiles)) return siteStorage.profiles;
    return STORAGE_PROVIDERS.filter((p) => siteStorage.configured_providers?.includes(p.key)).map((p) => ({
      id: p.key,
      name: p.name,
      provider: p.key,
      bucket: '',
      region: '',
      is_default: siteStorage.default_provider === p.key,
    }));
  }, [siteStorage]);
  const activeSiteProfile = resolveActiveSiteStorageProfile(siteStorage);
  const hasSiteStorage = siteStorageProfiles.length > 0;
  const editStorageStatus = resolveChannelStorageStatus(configObj, siteStorage);
  const readyStorageKey = editStorageStatus ? editStorageStatus.providerKey : (activeSiteProfile?.provider || null);
  const readyStorageLabel = editStorageStatus
    ? (editStorageStatus.profileName || (editStorageStatus.providerKey ? getStorageProvider(editStorageStatus.providerKey).shortName : null))
    : (activeSiteProfile?.name || (activeSiteProfile ? getStorageProvider(activeSiteProfile.provider).shortName : null));
  const haMaxRetries = haRules.find(r => r.id === (configObj.rule || haDef))?.retries || 3;
  const [categories, setCategories] = useState<ChannelCategory[]>([]);
  const [isCategoryManagerVisible, setIsCategoryManagerVisible] = useState(false);
  const [viewingBoundChannelId, setViewingBoundChannelId] = useState<number | null>(null);

  // 清除媒体封装凭证关联（取消选择时复用）
  const clearVolcengineEnhance = () => {
    setUpstreamTab('preset');
    form.setFieldsValue({ provider_type: 'custom' });
    setConfigObj(prev => {
      const { volcengine_enhance_credential_id, ...rest } = prev;
      return rest;
    });
  };

  const clearComfyui = () => {
    setUpstreamTab('preset');
    form.setFieldsValue({ provider_type: 'custom' });
    setConfigObj(prev => {
      const { comfyui_workflow_id, comfyui_server_id, comfyui_server_ids, comfyui_dispatch, ...rest } = prev;
      return rest;
    });
  };

  const getChannelTypeKey = (c: Channel): 'default' | 'volcengine' | 'ha' | 'comfyui' | 'tkeapi_model_source' => {
    if (isTkeapiManagedResource(c)) return 'tkeapi_model_source';
    if (c.provider_type === 'high_availability_group') return 'ha';
    if (c.provider_type === 'volcengine') return 'volcengine';
    if (c.provider_type === 'comfyui') return 'comfyui';
    return 'default';
  };

  const modelLocateIds = useMemo(
    () => locateChannelIdsByModel(modelLocateQuery, availableModels, unlistedModels, channels),
    [modelLocateQuery, availableModels, unlistedModels, channels],
  );

  const presetByIdMap = useMemo(() => {
    const map = new Map<number, any>();
    for (const p of presets) {
      if (p?.id !== undefined && p?.id !== null) {
        map.set(Number(p.id), p);
      }
    }
    return map;
  }, [presets]);

  const filteredChannels = channels.filter(c => {
    if (modelLocateIds && !modelLocateIds.has(c.id)) return false;
    if (statusFilter !== 'all' && c.status !== statusFilter) return false;
    if (searchQuery.trim()) {
      const q = searchQuery.trim().toLowerCase();
      let matched =
        Boolean(c.name?.toLowerCase().includes(q)) ||
        Boolean(c.group_aid?.toLowerCase().includes(q)) ||
        Boolean(c.base_url?.toLowerCase().includes(q)) ||
        Boolean(c.api_key?.toLowerCase().includes(q));
      if (!matched) {
        const linkedPresetIds: number[] = [];
        if (c.preset_id) linkedPresetIds.push(Number(c.preset_id));
        const cfgObj =
          typeof c.config === 'string'
            ? (() => {
                try {
                  return JSON.parse(c.config);
                } catch {
                  return null;
                }
              })()
            : c.config;
        if (Array.isArray(cfgObj?.sub_channels)) {
          for (const sid of cfgObj.sub_channels) {
            const num = Number(sid);
            if (Number.isFinite(num)) linkedPresetIds.push(num);
          }
        }
        matched = linkedPresetIds.some((pid) => {
          const p = presetByIdMap.get(pid);
          if (!p) return false;
          return (
            Boolean(p.base_url?.toLowerCase().includes(q)) ||
            (Array.isArray(p.backup_base_urls) &&
              p.backup_base_urls.some((u: string) => String(u).toLowerCase().includes(q))) ||
            Boolean(p.api_key?.toLowerCase().includes(q))
          );
        });
      }
      if (!matched) return false;
    }
    if (categoryFilter === 'unclassified' && c.category_id) return false;
    if (typeof categoryFilter === 'number') {
      if (subCategoryFilter === 'direct') {
        if (c.category_id !== categoryFilter) return false;
      } else if (typeof subCategoryFilter === 'number') {
        if (c.category_id !== subCategoryFilter) return false;
      } else {
        const scopeIds = getCategoryScopeIds(categories, categoryFilter);
        if (!c.category_id || !scopeIds.has(c.category_id)) return false;
      }
    }
    if (typeFilter !== 'all' && getChannelTypeKey(c) !== typeFilter) return false;
    return true;
  });

  // ===== 当前页渠道列表（全选时仅全选当前页） =====
  const currentPageChannels = useMemo(() => {
    const startIndex = (currentPage - 1) * pageSize;
    return filteredChannels.slice(startIndex, startIndex + pageSize);
  }, [filteredChannels, currentPage, pageSize]);

  useEffect(() => {
    setCurrentPage(1);
  }, [searchQuery, modelLocateQuery, statusFilter, categoryFilter, subCategoryFilter, typeFilter]);

  useEffect(() => {
    const maxPage = Math.ceil(filteredChannels.length / pageSize);
    if (maxPage > 0 && currentPage > maxPage) {
      setCurrentPage(maxPage);
    }
  }, [filteredChannels.length, pageSize, currentPage]);

  const fetchChannels = async () => {
    setLoading(true);
    try {
      const resp = await (request.get('/channels') as unknown as Promise<{
        data: Channel[];
        meltdown_map?: Record<number, any>;
        site_storage?: SiteStorageBrief;
      }>);
      setChannels(resp.data || []);
      if (resp.site_storage) {
        setSiteStorage(resp.site_storage);
      } else {
        // 兼容未重启的本地旧后端进程：/channels 尚未下发 site_storage 时自动降级读取 /settings/full
        request.get('/settings/full')
          .then((s: any) => setSiteStorage(parseSiteStorageBrief(s?.storage)))
          .catch(() => setSiteStorage({ default_provider: 'none', configured_providers: [] }));
      }
      if (resp.meltdown_map && typeof resp.meltdown_map === 'object') {
        setMeltdownMap(prev => ({ ...prev, ...resp.meltdown_map }));
      }
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  const {
    level1: level1Categories,
    childrenByParent: subCategoriesByParent,
    byId: categoryById,
  } = useMemo(() => splitChannelCategories(categories), [categories]);

  const fetchCategories = async () => {
    try {
      const resp = await (request.get('/channel-categories') as any);
      const list: ChannelCategory[] = Array.isArray(resp) ? resp : [];
      setCategories(list);
      if (typeof categoryFilter === 'number' && !list.some(c => c.id === categoryFilter && !c.parent_id)) {
        setCategoryFilter('all');
        setSubCategoryFilter('all');
      } else if (
        typeof subCategoryFilter === 'number'
        && !list.some(c => c.id === subCategoryFilter && c.parent_id === categoryFilter)
      ) {
        setSubCategoryFilter('all');
      }
    } catch (e) {
      console.error(e);
    }
  };

  const resolveCategoryName = (categoryId?: number | null) =>
    formatCategoryDisplayName(categories, categoryId);

  const findUserLevel = (key: string, levelsList: any[] = availableUserLevels) =>
    levelsList.find(
      (l: any) =>
        String(l.id) === key ||
        String(l.id).padStart(4, '0') === key ||
        l.group_key === key ||
        l.name === key,
    );

  const resolveUserLevelMeta = (rawKey: string) => {
    const idStr = String(rawKey ?? '').trim();
    const lv = findUserLevel(idStr);
    const isNumeric = /^\d+$/.test(idStr);
    if (!lv) {
      const ulid = isNumeric ? idStr.padStart(4, '0') : idStr;
      const baseLabel = isNumeric ? `ULID:${ulid}` : idStr;
      return {
        level: null as any,
        exists: false,
        isDisabled: false,
        hasLevelDisc: false,
        ulid,
        isNumeric,
        name: isNumeric ? `ULID: ${ulid}` : idStr,
        tagText: `${baseLabel} (${t('channels.deleted_tag', '已删除')})`,
        statusTag: t('channels.deleted_tag', '已删除'),
        discountText: '',
      };
    }
    const ulid = String(lv.id).padStart(4, '0');
    const mask = decodeUserLevelDiscountMask(lv.discount_type);
    const isSiteFloorOnly = mask === DISC_SITE_FLOOR;
    const hasLevelDisc = (mask & 1) !== 0;
    const isDisabled = lv.status === 0 || lv.is_active === 0 || lv.enabled === false;
    const statusTag = isDisabled
      ? t('common.disabled', '已禁用')
      : isSiteFloorOnly
        ? t('user_levels.site_floor_rate_tag', '按站点折扣限价')
        : (!hasLevelDisc ? t('channels.rate_not_enabled', '倍率未启用') : null);
    return {
      level: lv,
      exists: true,
      isDisabled,
      hasLevelDisc,
      ulid,
      isNumeric: true,
      name: lv.name,
      tagText: isDisabled ? `${lv.name} (${t('common.disabled', '已禁用')})` : lv.name,
      statusTag,
      discountText: isSiteFloorOnly ? t('user_levels.site_floor_rate_tag', '按站点折扣限价') : `${lv.discount}x`,
    };
  };

  const normalizeLevelIds = (rawIds: string[], levelsList: any[] = availableUserLevels) => {
    if (!Array.isArray(rawIds) || rawIds.length === 0) return [];
    const out: string[] = [];
    for (const val of rawIds) {
      const key = String(val ?? '').trim();
      if (!key) continue;
      const match = findUserLevel(key, levelsList);
      const resolved = match ? String(match.id) : key;
      if (!out.includes(resolved)) out.push(resolved);
    }
    return out;
  };

  const unlistedByKey = useMemo(() => {
    const map = new Map<string, any>();
    for (const m of unlistedModels) {
      if (m.mid) map.set(String(m.mid), m);
      if (m.model_id && !map.has(String(m.model_id))) map.set(String(m.model_id), m);
    }
    return map;
  }, [unlistedModels]);

  // 合并上架与已下架模型（上架优先），供映射 key 读写与汇总标签统一解析真实 model_id
  const allKnownModels = useMemo(
    () => [...availableModels, ...unlistedModels],
    [availableModels, unlistedModels],
  );

  const presetMap = useMemo(() => {
    const map = new Map<number, any>();
    for (const p of presets) {
      map.set(Number(p.id), p);
    }
    return map;
  }, [presets]);

  const modelByKey = useMemo(() => {
    const map = new Map<string, BoundModelInfo>();
    for (const m of availableModels) {
      const info: BoundModelInfo = {
        modelId: m.model_id || m.name || m.mid,
        mid: m.mid || '',
        modelIdAlias: String(m.model_id_alias || '').trim(),
        isActive: m.is_active !== 0 && m.is_active !== false,
        listed: true,
      };
      if (m.mid) map.set(String(m.mid), info);
      if (m.model_id) map.set(String(m.model_id), info);
    }
    for (const m of unlistedModels) {
      const info: BoundModelInfo = {
        modelId: m.model_id || m.name || m.mid,
        mid: m.mid || '',
        modelIdAlias: String(m.model_id_alias || '').trim(),
        isActive: false,
        listed: false,
      };
      if (m.mid && !map.has(String(m.mid))) map.set(String(m.mid), info);
      if (m.model_id && !map.has(String(m.model_id))) map.set(String(m.model_id), info);
    }
    return map;
  }, [availableModels, unlistedModels]);

  const notifyManagedChannelReadonly = () => {
    message.info(
      t(
        'channels.tkeapi_managed_group_readonly_msg',
        '该模型渠道分组由「TKEAPI模型源运营」插件自动托管，仅支持查看状态，如需调整请前往插件管理',
      ),
    );
  };

  const renderBoundModels = (record: Channel, compact = false) => (
    <BoundModelsTrigger
      record={record}
      compact={compact}
      isLight={isLight}
      modelByKey={modelByKey}
      onOpen={(ch) => setViewingBoundChannelId(ch.id)}
    />
  );

  const activeBoundChannel = useMemo(
    () => (viewingBoundChannelId !== null ? channels.find((c) => c.id === viewingBoundChannelId) || null : null),
    [viewingBoundChannelId, channels],
  );

  const fetchPluginsAndPools = async () => {
    try {
      const resp = await (request.get('/plugins') as unknown as Promise<{ plugins: any[] }>);
      const plugins = resp.plugins || [];
      const activeMap: Record<string, boolean> = {};
      let hasVolcengineEnhance = false;
      let hasComfyui = false;

      plugins.forEach(p => {
        if (p.is_enabled === 1) {
          activeMap[p.name] = true;
          if (p.name === 'volcengine_enhance') hasVolcengineEnhance = true;
          if (p.name === 'comfyui_bridge') hasComfyui = true;
        }
      });
      setActivePlugins(activeMap);

      if (hasVolcengineEnhance) {
        request.get('/plugins/volcengine_enhance/volcengine-enhance-config').then((r: any) => {
          if (r && r.keys) {
            setVolcengineEnhanceKeys(r.keys);
          }
        }).catch(() => {});
      }
      if (hasComfyui) {
        request.get('/plugins/comfyui_bridge/servers').then((r: any) => {
          setComfyuiServers(r?.servers || []);
        }).catch(() => {});
        request.get('/plugins/comfyui_bridge/dispatch-rules').then((r: any) => {
          setComfyuiDispatchRules(r?.rules || []);
        }).catch(() => {});
      }
    } catch (e) {
      console.error(e);
    }
  };


  const hasChannelMeltdown = (channelId: number) => Boolean(
    meltdownMap[channelId]?.channel_meltdown?.is_melted
    || meltdownMap[channelId]?.sub_channels?.some((s: any) => s.is_melted)
  );

  // 手动重置单个渠道的熔断
  const handleResetMeltdown = async (channelId: number) => {
    const target = channels.find(c => c.id === channelId);
    if (isTkeapiManagedResource(target)) {
      notifyManagedChannelReadonly();
      return;
    }
    setMeltdownLoading(prev => ({ ...prev, [channelId]: true }));
    try {
      const resp = await request.post(`/channels/${channelId}/meltdown/reset`) as any;
      message.success(t('channels.reset_meltdown_success', '已重置熔断状态，清除了 {{count}} 条记录', { count: resp.cleared_count || 0 }));
      await refreshChannelMeltdown(channelId);
    } catch (e) {
      console.error(e);
    } finally {
      setMeltdownLoading(prev => ({ ...prev, [channelId]: false }));
    }
  };

  const refreshChannelMeltdown = async (channelId: number) => {
    try {
      const updated = await request.get(`/channels/${channelId}/meltdown`) as any;
      setMeltdownMap(prev => ({ ...prev, [channelId]: updated }));
    } catch { /* ignore */ }
  };

  const handleToggleSubChannelStatus = async (
    channelId: number | undefined,
    configId: number,
    enabled: boolean,
  ) => {
    const targetKey = String(configId);
    const buildEntry = (entry: Record<string, any>) => {
      if (enabled) delete entry.status;
      else entry.status = 0;
      delete entry.disable_reason;
      return entry;
    };

    if (!channelId) {
      setConfigObj((prev) => updateOverridesInConfig(prev, targetKey, buildEntry));
      message.success(
        enabled
          ? t('channels.sub_enabled_unsaved', '已在当前渠道分组启用该上游（保存后生效）')
          : t('channels.sub_disabled_unsaved', '已在当前渠道分组关闭该上游（不参与调用，保存后生效）'),
      );
      return;
    }

    const loadKey = `${channelId}-${configId}`;
    setSubMeltLoading((prev) => ({ ...prev, [loadKey]: true }));
    try {
      const targetChannel =
        editingChannel?.id === channelId
          ? editingChannel
          : channels.find((c) => c.id === channelId);
      if (!targetChannel) return;
      if (isTkeapiManagedResource(targetChannel)) {
        notifyManagedChannelReadonly();
        return;
      }
      const basePersisted =
        editingChannel?.id === channelId
          ? { ...parseChannelConfig(editingChannel), ...configObj }
          : parseChannelConfig(targetChannel);
      const prevOv = basePersisted?.upstream_overrides?.[targetKey];
      const wasQuotaAutoClosed =
        prevOv?.status === 0 &&
        typeof prevOv?.disable_reason === 'string' &&
        prevOv.disable_reason.startsWith('quota_exhausted');
      const persistedConfig = updateOverridesInConfig(basePersisted, targetKey, buildEntry);

      const saved: any = await request.put(`/channels/${channelId}`, {
        config: persistedConfig,
      });
      const updatedChannel = (saved?.data || saved) as Channel;
      if (updatedChannel?.id) {
        upsertChannelInState(updatedChannel.id, updatedChannel);
        if (editingChannel?.id === channelId) {
          setEditingChannel(updatedChannel);
          setConfigObj(parseChannelConfig(updatedChannel));
          form.setFieldsValue({ status: updatedChannel.status ?? 1 });
        }
      }
      const nextCfg = updatedChannel?.id ? parseChannelConfig(updatedChannel) : null;
      const becameHaAllPaused =
        updatedChannel?.id &&
        targetChannel.status === 1 &&
        updatedChannel.status === 0 &&
        nextCfg?.disable_reason === 'quota_exhausted:ha_all';
      const becameHaRestored =
        updatedChannel?.id &&
        targetChannel.status === 0 &&
        updatedChannel.status === 1;
      if (becameHaAllPaused) {
        message.warning(
          t('channels.ha_all_exhausted_auto_paused_msg', '已关闭该上游；由于当前高可用分组已无可用上游，分组已自动暂时禁用'),
        );
      } else if (becameHaRestored) {
        message.success(
          t('channels.ha_group_auto_restored_msg', '已在当前渠道分组启用该上游，高可用渠道分组已自动恢复启用'),
        );
      } else if (!enabled && wasQuotaAutoClosed) {
        message.success(
          t('channels.sub_converted_manual_disabled_msg', '已转为手动永久关闭（后续该上游额度恢复也不会自动开启）'),
        );
      } else {
        message.success(
          enabled
            ? t('channels.sub_enabled_saved', '已在当前渠道分组启用该上游（熔断遵循高可用策略）')
            : t('channels.sub_disabled_saved', '已在当前渠道分组关闭该上游（不参与上游调用）'),
        );
      }
      await refreshChannelMeltdown(channelId);
    } catch (e) {
      console.error(e);
    } finally {
      setSubMeltLoading((prev) => ({ ...prev, [loadKey]: false }));
    }
  };

  // 手动清零渠道已用额度（总/日/月）
  const handleResetQuota = async (channelId: number) => {
    const target = channels.find(c => c.id === channelId);
    if (isTkeapiManagedResource(target)) {
      notifyManagedChannelReadonly();
      return;
    }
    try {
      await request.post(`/channels/${channelId}/quota/reset`);
      message.success(t('channels.reset_quota_success', '已清零渠道已用额度'));
      fetchChannels();
    } catch (e) {
      console.error(e);
      Modal.warning({ title: '清零结果未确认', content: '结果未确认，请先核对，不要直接重复清零；刷新不能证明上次是否提交。' });
    }
  };

  useEffect(() => {
    fetchChannels();
    fetchCategories();
    fetchPluginsAndPools();
    request.get('/models').then((r: any) => setAvailableModels(r?.data || [])).catch(console.error);
    request.get('/models', { params: { source: 'library' } }).then((r: any) => {
      const rows = Array.isArray(r?.data) ? r.data : [];
      setUnlistedModels(rows.filter((m: any) => m.library_kind === 'unlisted'));
    }).catch(console.error).finally(() => setUnlistedModelsLoaded(true));
    request.get('/user_levels').then((r: any) => setAvailableUserLevels(r?.data || [])).catch(console.error);
    request.get('/channel-configs').then((r: any) => {
      setPresets([
        { id: -99, name: t('channels.ha_virtual_group_name', '高可用虚拟渠道组'), provider_type: 'high_availability_group', yid: 'HA', rate: 1.0 },
        ...(r?.data || []),
      ]);
    }).catch(console.error);
    request.get('/plugins/high_availability_channel/ha-config', { skipErrorHandler: true } as any).then((res: any) => {
      const rules = Array.isArray(res?.rules) ? res.rules : [];
      setHaRules(rules.map((r: any) => ({ id: r.id, name: r.name, retries: r.retries || 3 })));
      setHaDef(res?.def || rules[0]?.id || '');
    }).catch(() => {});
  }, []);

  // 编辑高可用组时，熔断倒计时每秒递减
  useEffect(() => {
    if (!editingChannel || editingChannel.provider_type !== 'high_availability_group') return;
    const channelId = editingChannel.id;
    const timer = setInterval(() => {
      setMeltdownMap(prev => {
        const cur = prev[channelId];
        const subs = cur?.sub_channels;
        if (!subs?.some((s: any) => s.is_melted && (s.remaining_seconds || 0) > 0)) return prev;
        return {
          ...prev,
          [channelId]: {
            ...cur,
            sub_channels: subs.map((s: any) => {
              if (!s.is_melted || (s.remaining_seconds || 0) <= 0) return s;
              const remaining = Math.max(0, (s.remaining_seconds || 0) - 1);
              return remaining <= 0 && !s.is_demoted
                ? { ...s, is_melted: false, remaining_seconds: 0 }
                : { ...s, remaining_seconds: remaining };
            }),
          },
        };
      });
    }, 1000);
    return () => clearInterval(timer);
  }, [editingChannel?.id, editingChannel?.provider_type]);

  // 选中的渠道类型在列表中已不存在时，回退到「全部」
  useEffect(() => {
    if (typeFilter === 'all') return;
    const stillExists = channels.some((ch) => getChannelTypeKey(ch) === typeFilter);
    if (!stillExists) setTypeFilter('all');
  }, [channels, typeFilter]);

  const initNewChannelForm = () => {
    setEditingChannel(null);
    setEnableQuota(false);
    form.resetFields();
    setConfigObj({});
    setSelectedSubChannelAids([]);
    setShowMapping(false);
    setActiveMappingInputs([]);
    setModelMappingState({});
    setHaModelMappingState({});
    setHaModelDisabledSubsState({});
    setResModelMappingState({});
    setExpandedHaModels([]);
    setExpandedResScopes([]);
    setCustomResScopes({});
    setIsExcludeMode(false);
    setChannelModelMids([]);
    setActiveRightPanel('models');
    setPresetSearchText('');
    setUpstreamStatusFilter('all');
    setUpstreamTab('preset');
    modelsRef.current = [];
    levelsRef.current = [];
    const stateCategoryId = (location.state as { categoryId?: number | null } | null)?.categoryId;
    const activeFilterCategoryId = typeof subCategoryFilter === 'number'
      ? subCategoryFilter
      : (typeof categoryFilter === 'number' ? categoryFilter : null);
    const defaultCategoryId = typeof stateCategoryId === 'number'
      ? stateCategoryId
      : activeFilterCategoryId;
    categoryIdRef.current = defaultCategoryId;

    setTimeout(() => {
      form.setFieldsValue({
        name: '',
        provider_type: 'custom',
        base_url: '',
        api_key: '',
        sort_order: 0,
        category_id: defaultCategoryId,
        priority: 0,
        status: 1,
        weight: 1,
        rate: 1.0,
        max_rps: 0,
        quota_limit: -1,
        quota_used: 0,
        daily_quota_limit: -1,
        weekly_quota_limit: -1,
        monthly_quota_limit: -1,
        quota_billing_mode: 0,
        preset_id: null,
        model_mapping: {},
        models: [],
        level_select: [],
      });
    }, 0);
  };

  const handleAdd = () => {
    const activeFilterCategoryId = typeof subCategoryFilter === 'number'
      ? subCategoryFilter
      : (typeof categoryFilter === 'number' ? categoryFilter : null);
    navigate(channelNewPath(adminPath), {
      state: { categoryId: activeFilterCategoryId },
    });
  };

  useEffect(() => {
    if (!isNewRoute) {
      newFormReadyRef.current = false;
      return;
    }
    if (newFormReadyRef.current) return;
    newFormReadyRef.current = true;
    initNewChannelForm();
  }, [isNewRoute]);

  const hydrateChannelEditor = (record: Channel) => {
    setEditingChannel(record);
    const isHaRecord = record.provider_type === 'high_availability_group';
    if (isHaRecord) {
      void refreshChannelMeltdown(record.id);
    }
    let mapping: Record<string, string> = {};
    if (!isHaRecord) {
      try {
        mapping = typeof record.model_mapping === 'string' ? JSON.parse(record.model_mapping) : (record.model_mapping || {});
      } catch (e) {}
    }

    // models 兼容处理：新格式存 mid，旧格式存 model_id，需要统一转为 mid
    const rawModels = Array.isArray(record.models) ? record.models : [];
    const modelsForForm = rawModels.map((val: string) => {
      const key = String(val);
      if (allKnownModels.find(m => String(m.mid) === key)) return key;
      const match = allKnownModels.find(m => String(m.model_id) === key);
      return match ? String(match.mid) : key;
    });
    const mappingBySel = rekeyMappingToSelection(mapping, modelsForForm, allKnownModels);

    const rawLevelIds = (record.exclude_user_groups && record.exclude_user_groups.length > 0)
      ? record.exclude_user_groups
      : (record.user_groups || []);
    const levelIds = normalizeLevelIds(rawLevelIds, availableUserLevels);

    // Sync refs (reliable source of truth for save)
    modelsRef.current = modelsForForm;
    levelsRef.current = levelIds;
    categoryIdRef.current = record.category_id || null;
    setChannelModelMids(modelsForForm);

    const hasMapping = !isHaRecord && Object.values(mapping).some(v => v && String(v).trim());
    setShowMapping(hasMapping);
    const q = record.quota_limit ?? -1;
    const dq = record.daily_quota_limit ?? -1;
    const wq = record.weekly_quota_limit ?? -1;
    const mq = record.monthly_quota_limit ?? -1;
    setEnableQuota(q >= 0 || dq >= 0 || wq >= 0 || mq >= 0);
    setModelMappingState(mappingBySel);
    setActiveMappingInputs(Object.keys(mappingBySel).filter(k => mappingBySel[k] && String(mappingBySel[k]).trim()));
    setIsExcludeMode(!!record.exclude_user_groups && record.exclude_user_groups.length > 0);
    setActiveRightPanel('models');
    setPresetSearchText('');
    setUpstreamStatusFilter('all');
    setUpstreamTab(
      !record.preset_id && record.provider_type === 'volcengine'
        ? 'volcengine_enhance'
        : (!record.preset_id && record.provider_type === 'comfyui' ? 'comfyui' : 'preset'),
    );


    // 解析 config JSON 初始化存储设置状态
    const parsedConfig = parseChannelConfig(record);
    setConfigObj(parsedConfig);
    const subAids = parsedConfig.sub_channels || [];
    const subAidNums = subAids.map((id: any) => Number(id));
    setSelectedSubChannelAids(subAids);

    // 恢复高可用子渠道独立映射（必须在 parsedConfig 解析之后，仅保留当前仍绑定子渠道）
    const haMapping = rekeyMappingToSelection<Record<string, string>>(
      isHaRecord ? cleanHaModelMapping(parsedConfig?.ha_model_mapping, subAidNums) : {},
      modelsForForm,
      allKnownModels,
    );
    setHaModelMappingState(haMapping);
    // 恢复高可用按模型禁用子渠道列表（仅保留当前仍绑定子渠道）
    const haDisabledSubs = rekeyMappingToSelection<number[]>(
      isHaRecord ? cleanHaDisabledSubs(parsedConfig?.ha_model_disabled_subs, subAidNums) : {},
      modelsForForm,
      allKnownModels,
    );
    setHaModelDisabledSubsState(haDisabledSubs);
    // 恢复分辨率映射（读入时按当前模式规范化 key 与作用域，与后端命中规则一致），再按已选 mid 回挂
    const resMapping = rekeyMappingToSelection(
      cleanResModelMapping(parsedConfig?.res_model_mapping, isHaRecord ? subAidNums : [], isHaRecord),
      modelsForForm,
      allKnownModels,
    );
    setResModelMappingState(resMapping);
    // 自动展开：有明文 HA 映射、按模型禁用子渠或分辨率映射的模型 + 已配置的分辨率高级面板
    const resExpanded = Object.entries(resMapping).flatMap(([mid, scopes]) =>
      Object.entries(scopes || {})
        .filter(([, map]) => countFilled(map) > 0)
        .map(([scope]) => resScopeKey(mid, scope)),
    );
    setExpandedResScopes(resExpanded);
    setCustomResScopes({});
    setExpandedHaModels(Array.from(new Set([
      ...Object.keys(haMapping).filter(k => countFilled(haMapping[k]) > 0),
      ...Object.keys(haDisabledSubs).filter(k => (haDisabledSubs[k]?.length || 0) > 0),
      ...Object.keys(resMapping).filter(mid =>
        Object.values(resMapping[mid] || {}).some(m => countFilled(m) > 0),
      ),
    ])));
    const resConfiguredModelIds = !isHaRecord
      ? Object.keys(resMapping).filter(mid => countFilled(resMapping[mid]?.default) > 0)
      : [];
    if (resConfiguredModelIds.length > 0) {
      setActiveMappingInputs(prev => Array.from(new Set([...prev, ...resConfiguredModelIds])));
    }
    if (
      resExpanded.length > 0 ||
      (isHaRecord && (
        Object.values(haMapping).some(sub => countFilled(sub as Record<string, unknown>) > 0) ||
        Object.values(haDisabledSubs).some(arr => Array.isArray(arr) && arr.length > 0)
      ))
    ) {
      setShowMapping(true);
    }

    const singlePreset =
      record.provider_type !== 'high_availability_group' && record.preset_id
        ? presets.find((p) => Number(p.id) === Number(record.preset_id))
        : null;
    const effSched = singlePreset ? computeEffectiveUpstreamSchedule(singlePreset, parsedConfig) : null;

    setTimeout(() => {
      form.setFieldsValue({
        name: record.name,
        provider_type: record.provider_type || 'custom',
        base_url: record.base_url,
        api_key: (record as any).api_key || '',
        sort_order: record.sort_order || 0,
        category_id: record.category_id || null,
        priority: effSched ? effSched.priority : (record.priority ?? 0),
        status: record.status ?? 1,
        weight: effSched ? effSched.weight : (record.weight ?? 1),
        rate: effSched ? effSched.rate : (record.rate ?? 1.0),
        max_rps: (record as any).max_rps || 0,
        quota_limit: record.quota_limit ?? -1,
        quota_used: record.quota_used || 0,
        daily_quota_limit: record.daily_quota_limit ?? -1,
        weekly_quota_limit: record.weekly_quota_limit ?? -1,
        monthly_quota_limit: record.monthly_quota_limit ?? -1,
        quota_billing_mode: record.quota_billing_mode === 1 ? 1 : 0,
        preset_id: record.preset_id || null,
        model_mapping: mapping,
        models: modelsForForm,
        level_select: levelIds,
      });
    }, 0);
  };

  const handleEdit = (record: Channel) => {
    if (isTkeapiManagedResource(record)) {
      notifyManagedChannelReadonly();
      return;
    }
    navigate(channelEditPath(adminPath, record.id));
  };

  useEffect(() => {
    if (!routeEditId) {
      if (!keepEditorIdRef.current) hydratedEditIdRef.current = null;
      return;
    }
    if (keepEditorIdRef.current === routeEditId || hydratedEditIdRef.current === routeEditId) {
      hydratedEditIdRef.current = routeEditId;
      keepEditorIdRef.current = null;
      return;
    }
    if (channels.length === 0 || availableModels.length === 0 || !unlistedModelsLoaded) return;
    const channelId = parseInt(routeEditId, 10);
    const ch = channels.find(c => c.id === channelId);
    if (ch) {
      if (isTkeapiManagedResource(ch)) {
        notifyManagedChannelReadonly();
        navigate(channelListPath(adminPath), { replace: true });
        return;
      }
      hydratedEditIdRef.current = routeEditId;
      hydrateChannelEditor(ch);
    } else if (!loading) {
      message.error(t('channels.test_channel_not_found', '渠道并未找到，请检查！'));
      navigate(channelListPath(adminPath));
    }
  }, [channels, availableModels, unlistedModelsLoaded, routeEditId, loading]);

  useEffect(() => {
    if (!editingChannel || availableUserLevels.length === 0) return;
    const current: string[] = form.getFieldValue('level_select') || levelsRef.current || [];
    if (current.length === 0) return;
    const normalized = normalizeLevelIds(current, availableUserLevels);
    if (normalized.length !== current.length || normalized.some((v, idx) => v !== current[idx])) {
      levelsRef.current = normalized;
      form.setFieldsValue({ level_select: normalized });
    }
  }, [availableUserLevels, editingChannel?.id]);

  const handleDelete = async (id: number) => {
    const target = channels.find(c => c.id === id);
    if (isTkeapiManagedResource(target)) {
      notifyManagedChannelReadonly();
      return;
    }
    try {
      await request.delete(`/channels/${id}`);
      message.success(t('common.success'));
      fetchChannels();
    } catch (e) {
      console.error(e);
    }
  };

  const handleToggleStatus = async (record: Channel) => {
    if (isTkeapiManagedResource(record)) {
      notifyManagedChannelReadonly();
      return;
    }
    try {
      const newStatus = record.status === 1 ? 0 : 1;
      if (newStatus === 1 && record.provider_type === 'high_availability_group' && !activePlugins['high_availability_channel']) {
        message.warning(t('channels.ha_plugin_disabled_cannot_enable', '高可用上游渠道系统插件未开启，无法启用此渠道'));
        return;
      }
      const saved: any = await request.put(`/channels/${record.id}`, { status: newStatus });
      const updatedChannel = (saved?.data || saved) as Channel;
      if (updatedChannel?.id) {
        upsertChannelInState(updatedChannel.id, updatedChannel);
      } else {
        upsertChannelInState(record.id, { status: newStatus });
      }
      message.success(newStatus === 1 ? t('channels.channel_enabled_msg', '已启用渠道') : t('channels.channel_disabled_msg', '已禁用渠道'));
    } catch (e) {
      console.error(e);
    }
  };

  const handleConvertToManualDisable = async (record: Channel) => {
    if (isTkeapiManagedResource(record)) {
      notifyManagedChannelReadonly();
      return;
    }
    try {
      const saved: any = await request.put(`/channels/${record.id}`, {
        status: 0,
        clear_auto_disable_reason: true,
      });
      const updatedChannel = (saved?.data || saved) as Channel;
      if (updatedChannel?.id) {
        upsertChannelInState(updatedChannel.id, updatedChannel);
        if (editingChannel?.id === updatedChannel.id) {
          setEditingChannel(updatedChannel);
          setConfigObj((prev) => {
            if (!prev || !('disable_reason' in prev)) return prev;
            const next = { ...prev };
            delete next.disable_reason;
            return next;
          });
          form.setFieldsValue({ status: updatedChannel.status ?? 0 });
        }
      }
      message.success(
        t('channels.converted_manual_disable_msg', '已转为手动永久禁用（后续额度恢复也不会自动启用）'),
      );
    } catch (e) {
      console.error(e);
    }
  };

  const [isBatchEditMode, setIsBatchEditMode] = useState(false);
  const [selectedRowKeys, setSelectedRowKeys] = useState<React.Key[]>([]);
  const [batchLoading, setBatchLoading] = useState(false);
  const [batchCategoryKey, setBatchCategoryKey] = useState(0);

  const batchChecked = (id: number) => selectedRowKeys.some(k => Number(k) === id);

  const toggleBatchKey = (id: number, checked: boolean) => {
    setSelectedRowKeys(prev => {
      const has = prev.some(k => Number(k) === id);
      if (checked) return has ? prev : [...prev, id];
      return prev.filter(k => Number(k) !== id);
    });
  };

  const handleBatchChangeStatus = async (status: number) => {
    const targets = channels.filter(c => batchChecked(c.id) && !isTkeapiManagedResource(c));
    if (targets.length === 0) return;
    const skipped = status === 1
      ? targets.filter(c => c.provider_type === 'high_availability_group' && !activePlugins['high_availability_channel'])
      : [];
    const skippedIds = new Set(skipped.map(c => c.id));
    const actionable = targets.filter(c => !skippedIds.has(c.id));
    if (actionable.length === 0) {
      message.warning(t('channels.ha_plugin_disabled_cannot_enable_selected', '高可用上游渠道系统插件未开启，无法启用所选渠道'));
      return;
    }
    setBatchLoading(true);
    try {
      const results = await Promise.allSettled(
        actionable.map((c) => request.put(`/channels/${c.id}`, { status }).then((saved: any) => (saved?.data || saved) as Channel)),
      );
      const updatedById = new Map<number, Channel>();
      let failedCount = 0;
      for (const r of results) {
        if (r.status === 'fulfilled' && r.value?.id) {
          updatedById.set(r.value.id, r.value);
        } else {
          failedCount += 1;
        }
      }
      if (updatedById.size > 0) {
        setChannels(prev => prev.map(c => updatedById.get(c.id) || c));
        message.success(status === 1
          ? t('channels.batch_activated_count', '已激活 {{count}} 个渠道分组', { count: updatedById.size })
          : t('channels.batch_disabled_count', '已禁用 {{count}} 个渠道分组', { count: updatedById.size }));
      }
      if (failedCount > 0) {
        fetchChannels();
      }
      if (skipped.length > 0) {
        message.warning(t('channels.batch_skipped_ha_count', '已跳过 {{count}} 个高可用渠道（插件未开启）', { count: skipped.length }));
      }
    } catch (e) {
      console.error(e);
      fetchChannels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleBatchChangeCategory = async (categoryId: number | null) => {
    const targets = channels.filter(c => batchChecked(c.id) && !isTkeapiManagedResource(c));
    if (targets.length === 0) return;
    setBatchLoading(true);
    try {
      await Promise.all(targets.map(c => request.put(`/channels/${c.id}`, { category_id: categoryId })));
      const done = new Set(targets.map(c => c.id));
      setChannels(prev => prev.map(c => done.has(c.id) ? { ...c, category_id: categoryId } : c));
      const name = categoryId == null
        ? t('channels.unclassified', '未分类')
        : (resolveCategoryName(categoryId) || t('channels.selected_category', '所选分类'));
      message.success(t('channels.batch_changed_category', '已将 {{count}} 个渠道分组改为「{{name}}」', { count: targets.length, name }));
    } catch (e) {
      console.error(e);
      fetchChannels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleBatchDelete = async () => {
    const ids = channels.filter(c => batchChecked(c.id) && !isTkeapiManagedResource(c)).map(c => c.id);
    if (ids.length === 0) return;
    setBatchLoading(true);
    try {
      await Promise.all(ids.map(id => request.delete(`/channels/${id}`)));
      message.success(t('channels.batch_deleted_count', '已删除 {{count}} 个渠道分组', { count: ids.length }));
      setSelectedRowKeys([]);
      setChannels(prev => prev.filter(c => !ids.includes(c.id)));
    } catch (e) {
      console.error(e);
      fetchChannels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleTest = (record: Channel) => {
    navigate(channelAnalysisPath(adminPath, record.id));
  };

  const handleOpenEditorAnalysis = async (e?: React.MouseEvent) => {
    e?.stopPropagation();
    e?.preventDefault();
    if (submitting) return;
    let values: any;
    try {
      values = await form.validateFields();
    } catch {
      return;
    }
    setSubmitting(true);
    try {
      const prevSnapshot = editingChannel;
      const saved = await performSaveChannel(values);
      if (!saved?.id) return;
      notifySaveQuotaOutcome(saved, prevSnapshot);
      upsertChannelInState(saved.id, saved, true);
      setEditingChannel(saved);
      hydratedEditIdRef.current = String(saved.id);
      keepEditorIdRef.current = String(saved.id);
      navigate(channelAnalysisPath(adminPath, saved.id, 'edit'), {
        state: { from: 'edit', origin: (location.state as { from?: string } | null)?.from },
      });
    } finally {
      setSubmitting(false);
    }
  };

  const handleModelsChange = (nextModels: string[]) => {
    const nextSet = new Set(nextModels.map(String));
    const removed = new Set(modelsRef.current.map(String).filter(id => !nextSet.has(id)));
    for (const mid of [...removed]) {
      const modelId = selectionModelId(allKnownModels, mid);
      if (modelId !== mid) removed.add(modelId);
    }

    form.setFieldsValue({ models: nextModels });
    modelsRef.current = nextModels;
    setChannelModelMids(nextModels);

    if (removed.size === 0) return;

    // 只删掉这次取消勾选的模型，模型请求 ID 变化不会把仍选中的别名清掉
    setModelMappingState(prev => dropRecordKeys(prev, removed));
    setActiveMappingInputs(prev => prev.filter(id => !removed.has(id)));
    setHaModelMappingState(prev => dropRecordKeys(prev, removed));
    setHaModelDisabledSubsState(prev => dropRecordKeys(prev, removed));
    setResModelMappingState(prev => dropRecordKeys(prev, removed));
    setExpandedHaModels(prev => prev.filter(id => !removed.has(id)));
    setExpandedResScopes(prev => prev.filter(k => !removed.has(k.split(':')[0])));
  };

  const performSaveChannel = async (values: any): Promise<Channel | null> => {
    const isHaGroup = values.provider_type === 'high_availability_group';
    const finalMapping: Record<string, string> = {};
    if (!isHaGroup && showMapping) {
      const currentModelMapping = rekeyMappingToModelId(modelMappingState, allKnownModels, modelsRef.current);
      if (currentModelMapping) {
        for (const [k, v] of Object.entries(currentModelMapping)) {
          if (v && String(v).trim()) {
            finalMapping[k] = String(v).trim();
          }
        }
      }
    }

    // Read models and levels from refs (immune to form store corruption)
    const reliableModels = modelsRef.current;
    const reliableLevels = levelsRef.current;
    const reliableCategoryId = categoryIdRef.current;

    const name = String(values.name || '').trim();
    if (!name) {
      message.error(t('channels.enter_channel_name', '请填写渠道名称'));
      return null;
    }

    const comfyServerIds = parseComfyuiServerIds(configObj);
    const comfyServerId = comfyServerIds[0];
    const hasVolcCred = Boolean(
      configObj.volcengine_enhance_credential_id &&
        String(configObj.volcengine_enhance_credential_id).trim(),
    );

    // Ensure only one upstream is used and others are explicitly cleared
    let { preset_id } = values;
    const isVolcEnhance =
      (upstreamTab === 'volcengine_enhance' || (!preset_id && values.provider_type === 'volcengine')) &&
      hasVolcCred;
    const isComfyui =
      (upstreamTab === 'comfyui' || (!preset_id && values.provider_type === 'comfyui')) &&
      comfyServerIds.length > 0;
    if (isHaGroup || isVolcEnhance || isComfyui) {
      preset_id = null;
    }

    // 校验必须选中上游渠道
    const hasUpstream = isHaGroup
      ? selectedSubChannelAids.length > 0
      : upstreamTab === 'volcengine_enhance'
        ? hasVolcCred
        : upstreamTab === 'comfyui'
          ? comfyServerIds.length > 0
          : isVolcEnhance || isComfyui || Boolean(preset_id && Number(preset_id) > 0);

    if (!hasUpstream) {
      message.error(t('channels.select_upstream_required', '请选择上游渠道'));
      return null;
    }

    const boundSubIdNums = selectedSubChannelAids.map(Number);

    // 构建 HA 子渠道独立映射（只保留有实际值的条目）
    let finalHaModelMapping: Record<string, Record<string, string>> | undefined;
    if (isHaGroup && showMapping) {
      const cleaned = cleanHaModelMapping(
        rekeyMappingToModelId(haModelMappingState, allKnownModels, modelsRef.current),
        boundSubIdNums,
      );
      if (Object.keys(cleaned).length > 0) {
        finalHaModelMapping = cleaned;
      }
    }

    // 构建 HA 按模型禁用子渠道列表（只保留仍绑定的子渠道 ID）
    let finalHaModelDisabledSubs: Record<string, number[]> | undefined;
    if (isHaGroup && showMapping) {
      const cleaned = cleanHaDisabledSubs(
        rekeyMappingToModelId(haModelDisabledSubsState, allKnownModels, modelsRef.current),
        boundSubIdNums,
      );
      if (Object.keys(cleaned).length > 0) {
        finalHaModelDisabledSubs = cleaned;
      }
    }

    // 构建分辨率映射（HA 仅保留仍绑定的子渠作用域；非 HA 仅保留 default 作用域）
    let finalResModelMapping: ResModelMapping | undefined;
    if (showMapping) {
      const cleaned = cleanResModelMapping(
        rekeyMappingToModelId(resModelMappingState, allKnownModels, modelsRef.current),
        isHaGroup ? boundSubIdNums : [],
        isHaGroup,
      );
      if (Object.keys(cleaned).length > 0) {
        finalResModelMapping = cleaned;
      }
    }

    // 清理并构建分组内独立上游调度覆盖参数 (upstream_overrides，优先级、权重、本组启用状态与 RPM 限制)
    const cleanedUpstreamOverrides: Record<string, Record<string, any>> = {};
    const singlePresetTarget = !isHaGroup && preset_id ? presets.find((p) => Number(p.id) === Number(preset_id)) : null;
    if (isHaGroup) {
      for (const tid of selectedSubChannelAids) {
        const targetPreset = presets.find((p) => Number(p.id) === Number(tid));
        if (!targetPreset) continue;
        const sched = computeEffectiveUpstreamSchedule(targetPreset, configObj);
        if (sched.hasCustom) {
          const entry: Record<string, any> = {};
          if (sched.customPriority !== undefined) entry.priority = sched.customPriority;
          if (sched.customWeight !== undefined) entry.weight = sched.customWeight;
          if (sched.customRpmLimit !== undefined && sched.customRpmLimit > 0) entry.rpm_limit = sched.customRpmLimit;
          if (sched.customStatus === 0) {
            entry.status = 0;
            if (sched.disableReason) entry.disable_reason = sched.disableReason;
          }
          if (Object.keys(entry).length > 0) cleanedUpstreamOverrides[String(tid)] = entry;
        }
      }
    } else if (singlePresetTarget) {
      const entry: Record<string, number> = {};
      const numP = Number(values.priority ?? 0);
      const numW = Math.max(1, Number(values.weight ?? 1));
      if (numP !== Number(singlePresetTarget.priority ?? 0)) entry.priority = numP;
      if (numW !== Math.max(1, Number(singlePresetTarget.weight ?? 1))) entry.weight = numW;
      if (Object.keys(entry).length > 0) cleanedUpstreamOverrides[String(preset_id)] = entry;
    }
    const hasUpstreamOverrides = Object.keys(cleanedUpstreamOverrides).length > 0;

    const rawTosProvider = String(configObj.tos_storage_provider || '').trim();
    const tosProvider =
      configObj.tos_storage_enabled && rawTosProvider
        ? rawTosProvider
        : undefined;

    const finalConfig = isHaGroup 
      ? {
          ...configObj,
          tos_storage_provider: tosProvider,
          sub_channels: selectedSubChannelAids,
          volcengine_enhance_credential_id: undefined,
          comfyui_workflow_id: undefined,
          comfyui_server_id: undefined,
          comfyui_server_ids: undefined,
          comfyui_dispatch: undefined,
          ...(finalHaModelMapping ? { ha_model_mapping: finalHaModelMapping } : { ha_model_mapping: undefined }),
          ...(finalHaModelDisabledSubs ? { ha_model_disabled_subs: finalHaModelDisabledSubs } : { ha_model_disabled_subs: undefined }),
          ...(finalResModelMapping ? { res_model_mapping: finalResModelMapping } : { res_model_mapping: undefined }),
          ...(hasUpstreamOverrides ? { upstream_overrides: cleanedUpstreamOverrides } : { upstream_overrides: undefined }),
        }
      : {
          tos_storage_enabled: configObj.tos_storage_enabled,
          tos_storage_days: configObj.tos_storage_days,
          tos_storage_b64_enabled: configObj.tos_storage_b64_enabled !== false,
          ...(tosProvider ? { tos_storage_provider: tosProvider } : {}),
          // 媒体封装/画质增强凭证关联：通过凭证 ID 实时查询最新密钥，保证数据一致性
          ...((isVolcEnhance || (values.provider_type === 'volcengine' && configObj.volcengine_enhance_credential_id))
            ? { volcengine_enhance_credential_id: configObj.volcengine_enhance_credential_id }
            : {}),
          ...(isComfyui && comfyServerId
            ? {
                comfyui_server_id: comfyServerId,
                comfyui_server_ids: comfyServerIds,
                comfyui_dispatch: configObj.comfyui_dispatch || COMFYUI_DISPATCH_DEFAULT,
              }
            : {}),
          ...(finalResModelMapping ? { res_model_mapping: finalResModelMapping } : {}),
          ...(hasUpstreamOverrides ? { upstream_overrides: cleanedUpstreamOverrides } : {}),
          ...(!values.status && typeof configObj.disable_reason === 'string' && configObj.disable_reason && editingChannel && Number(preset_id) === Number(editingChannel.preset_id)
            ? { disable_reason: configObj.disable_reason }
            : {}),
        };

    const normQuota = (v: unknown) => (!enableQuota || v === undefined || v === null ? -1 : Number(v));
    const data = {
      ...values,
      name,
      models: reliableModels,
      provider_type: isHaGroup
        ? 'high_availability_group'
        : isVolcEnhance
          ? 'volcengine'
          : isComfyui
            ? 'comfyui'
            : (values.provider_type || 'custom'),
      model_mapping: finalMapping,
      user_groups: isExcludeMode ? [] : reliableLevels,
      exclude_user_groups: isExcludeMode ? reliableLevels : [],
      config: finalConfig,
      sort_order: values.sort_order || 0,
      category_id: reliableCategoryId,
      priority: values.priority || 0,
      weight: values.weight || 1,
      rate: singlePresetTarget ? Number(singlePresetTarget.rate ?? 1.0) : (typeof values.rate === 'number' ? values.rate : 1.0),
      quota_limit: normQuota(values.quota_limit),
      daily_quota_limit: normQuota(values.daily_quota_limit),
      weekly_quota_limit: normQuota(values.weekly_quota_limit),
      monthly_quota_limit: normQuota(values.monthly_quota_limit),
      quota_billing_mode: Number(values.quota_billing_mode) === 1 ? 1 : 0,
      preset_id,
    };
    if (enableQuota) {
      const hierarchyErr = validateQuotaHierarchy(data);
      if (hierarchyErr) {
        message.error(hierarchyErr);
        return null;
      }
    }
    delete data.level_select;
    data.models = reliableModels;

    // 插件上游不落库密钥/基址，选渠时按凭证或服务节点实时覆盖
    if (data.provider_type === 'volcengine' || data.provider_type === 'comfyui') {
      data.api_key = '';
      data.base_url = '';
    }

    try {
      let saved: any;
      if (editingChannel) {
        // 密钥未修改（与加载时原值相同）或为空时不提交，防止覆盖（插件上游例外：必须清空）
        if (data.provider_type !== 'volcengine' && data.provider_type !== 'comfyui' && (!data.api_key || data.api_key === (editingChannel as any).api_key)) {
          delete data.api_key;
        }
        saved = await request.put(`/channels/${editingChannel.id}`, data);
      } else {
        saved = await request.post('/channels', data);
      }
      return (saved?.data || saved) as Channel;
    } catch (e) {
      console.error(e);
      return null;
    }
  };

  const notifySaveQuotaOutcome = (saved: Channel, prev: Channel | null) => {
    const savedCfg = parseChannelConfig(saved);
    const savedAutoDisabled = saved.status === 0
      ? getChannelDisabledDisplay(t, savedCfg?.disable_reason)
      : null;
    if (
      saved.status === 1 &&
      prev?.status === 0 &&
      parseChannelConfig(prev)?.disable_reason === 'quota_exhausted:ha_all'
    ) {
      message.success(
        t('channels.saved_ha_group_auto_restored_msg', '已保存：当前高可用分组已有可用上游，分组已自动恢复启用'),
      );
      return;
    }
    if (savedAutoDisabled && (!prev || prev.status !== 0 || parseChannelConfig(prev)?.disable_reason !== savedCfg?.disable_reason)) {
      message.warning(
        savedAutoDisabled.isHaAll
          ? t('channels.saved_ha_all_exhausted_warning', '已保存：由于绑定的上游预设均已耗尽或不可用，该高可用分组已自动暂时禁用')
          : t('channels.saved_preset_exhausted_warning', '已保存：由于绑定的上游预设额度已耗尽，该渠道分组已自动暂时禁用'),
      );
      return;
    }
    if (saved.provider_type === 'high_availability_group') {
      const countQuotaClosed = (cfg: any) => {
        const subs: any[] = Array.isArray(cfg?.sub_channels) ? cfg.sub_channels : [];
        return subs.filter((id: any) => {
          const ov = cfg?.upstream_overrides?.[String(id)];
          return ov?.status === 0 && typeof ov?.disable_reason === 'string' && ov.disable_reason.startsWith('quota_exhausted');
        }).length;
      };
      const nextCount = countQuotaClosed(savedCfg);
      const prevCount = prev ? countQuotaClosed(parseChannelConfig(prev)) : 0;
      if (nextCount > prevCount) {
        message.warning(
          t('channels.saved_ha_sub_exhausted_warning', '已保存：有 {{count}} 个绑定上游预设额度已耗尽，已在当前分组自动关闭', { count: nextCount }),
        );
        return;
      }
    }
    message.success(t('common.success'));
  };

  const handleSave = async (values: any) => {
    if (submitting) return;
    const stay = saveIntentRef.current === 'stay';
    saveIntentRef.current = 'exit';
    setSubmitting(true);
    try {
      const prevSnapshot = editingChannel;
      const saved = await performSaveChannel(values);
      if (!saved?.id) return;
      notifySaveQuotaOutcome(saved, prevSnapshot);
      upsertChannelInState(saved.id, saved, true);
      if (stay) {
        setEditingChannel(saved);
        setConfigObj(parseChannelConfig(saved));
        form.setFieldsValue({ status: saved.status ?? 1 });
        hydratedEditIdRef.current = String(saved.id);
        if (!routeEditId || String(saved.id) !== routeEditId) {
          keepEditorIdRef.current = String(saved.id);
          navigate(channelEditPath(adminPath, saved.id), { replace: true, state: location.state });
        }
        fetchChannels();
      } else {
        handleCloseModal();
        fetchChannels();
      }
    } finally {
      setSubmitting(false);
    }
  };

  const handleUpdateSortOrder = async (id: number, sort_order: number) => {
    const target = channels.find(c => c.id === id);
    if (isTkeapiManagedResource(target)) {
      notifyManagedChannelReadonly();
      return;
    }
    setChannels(prev =>
      prev
        .map(c => (c.id === id ? { ...c, sort_order } : c))
        .sort(
          (a, b) =>
            (b.status ?? 1) - (a.status ?? 1) ||
            (b.sort_order ?? 0) - (a.sort_order ?? 0) ||
            (b.priority ?? 0) - (a.priority ?? 0) ||
            b.id - a.id,
        ),
    );
    try {
      await request.put(`/channels/${id}`, { sort_order });
    } catch (e) {
      console.error(e);
      fetchChannels();
    }
  };

  /** 媒体封装上游：凭证名称与基址 */
  const resolveVolcEnhanceUpstream = (record: Channel) => {
    const cfg = parseChannelConfig(record);
    const credId = cfg.volcengine_enhance_credential_id;
    const cred = volcengineEnhanceKeys.find((k) => k.id === credId);
    return {
      credId,
      name: cred?.name || (credId ? t('channels.cred_hash', '凭证 #{{id}}', { id: credId }) : t('channels.unbound_cred', '未绑定凭证')),
      baseUrl: cred?.base_url || '',
    };
  };

  const resolveComfyuiUpstream = (record: Channel) => {
    const cfg = parseChannelConfig(record);
    const ids = parseComfyuiServerIds(cfg);
    if (ids.length > 1) {
      const names = ids.map((id) => comfyuiServers.find((s) => s.id === id)?.name || `#${id}`);
      const dispatch = comfyuiDispatchRules.find((r) => r.code === cfg.comfyui_dispatch)?.name
        || cfg.comfyui_dispatch
        || t('channels.weight_first_dispatch', '权重优先');
      return { name: t('channels.nodes_dispatch_summary', '{{count}} 个节点 · {{dispatch}}', { count: ids.length, dispatch }), baseUrl: names.join('、') };
    }
    const sid = ids[0];
    const server = comfyuiServers.find((s) => s.id === sid);
    if (server) {
      return { name: server.name, baseUrl: server.base_url || '' };
    }
    return {
      name: sid ? t('channels.node_hash', '节点 #{{id}}', { id: sid }) : t('channels.unbound_service_node', '未绑定服务节点'),
      baseUrl: '',
    };
  };

  if (editQueryId && !isEditRoute) {
    return <Navigate to={channelEditPath(adminPath, editQueryId)} replace state={location.state} />;
  }

  const navCardStyle = (isActive: boolean, marginBottom = 0): React.CSSProperties => ({
    padding: '12px 16px',
    borderRadius: 8,
    border: isActive ? '1px solid var(--text)' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'),
    background: isActive ? (isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)') : (isLight ? '#fff' : 'rgba(255,255,255,0.02)'),
    cursor: 'pointer',
    transition: 'all 0.2s',
    ...(marginBottom ? { marginBottom } : {}),
  });

  const mutedTagStyle: React.CSSProperties = {
    borderRadius: 4,
    margin: 0,
    padding: '0 4px',
    fontSize: 10,
    lineHeight: '18px',
    marginLeft: 6,
    background: isLight ? '#f4f4f5' : '#27272a',
    color: isLight ? '#71717a' : '#a1a1aa',
    border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
  };

  return (
    <Card variant="borderless" styles={{ body: { padding: screens.xs ? 10 : '12px 14px' } }}>
      <style>{`
        .channel-name-form-item .ant-form-item-label { width: 100%; }
        .channel-name-form-item .ant-form-item-label > label { width: 100%; max-width: 100%; display: flex; }
        .channel-name-form-item .channel-name-label-row { flex: 1; min-width: 0; width: 100%; }
        .ha-sub-channel-row:hover { background: ${isLight ? 'rgba(0,0,0,0.025)' : 'rgba(255,255,255,0.04)'}; }
      `}</style>
      {!isEditorOpen ? (
        <div style={{ width: '100%' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', marginBottom: 8, gap: '6px 10px' }}>
            <Title level={4} style={{ margin: 0, fontSize: screens.xs ? 17 : 18, fontWeight: 600, whiteSpace: 'nowrap', flexShrink: 0 }}>{t('channels.title')}</Title>
            <Space wrap size={4}>
              <Segmented
                options={[
                  { label: `${t('common.all', '全部')} (${channels.length})`, value: 'all' },
                  { label: `${t('common.active', '激活')} (${channels.filter(c => c.status === 1).length})`, value: '1' },
                  { label: `${t('common.disabled', '已禁用')} (${channels.filter(c => c.status === 0).length})`, value: '0' },
                ]}
                value={statusFilter === 'all' ? 'all' : statusFilter.toString()}
                onChange={(val) => setStatusFilter(val === 'all' ? 'all' : parseInt(val as string, 10))}
              />
              <Segmented
                options={[
                  { value: 'card', icon: <AppstoreOutlined /> },
                  { value: 'list', icon: <UnorderedListOutlined /> }
                ]}
                value={viewMode}
                onChange={(val) => {
                  const nextMode = val as 'list' | 'card';
                  setViewMode(nextMode);
                  localStorage.setItem('channels_view_mode', val as string);
                  setCurrentPage(1);
                  setPageSize(nextMode === 'card' ? 24 : 20);
                }}
              />
              <Input.Search
                placeholder={t('channels.search_aid_or_name', 'AID/名称/密钥/Base URL')}
                allowClear
                onSearch={setSearchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                style={{ width: screens.xs ? '100%' : 210 }}
              />
              <Input.Search
                placeholder={t('channels.search_model_placeholder', '模型名称/模型ID/MID')}
                allowClear
                value={modelLocateQuery}
                onChange={(e) => setModelLocateQuery(e.target.value)}
                style={{ width: screens.xs ? '100%' : 185 }}
              />
              <Button
                icon={<CheckSquareOutlined />}
                type={isBatchEditMode ? 'primary' : 'default'}
                danger={isBatchEditMode}
                onClick={() => {
                  setIsBatchEditMode(!isBatchEditMode);
                  if (isBatchEditMode) setSelectedRowKeys([]);
                }}
              >
                {isBatchEditMode ? t('channels.exit_select', '退出选择') : t('channels.select_edit', '选择编辑')}
              </Button>
              <Button type="default" icon={<ApartmentOutlined />} onClick={() => navigate(`/${adminPath}/channels/model-display`)}>{t('channels.model_channels_display_btn', '模型渠道显示')}</Button>
              <Button type="primary" icon={<PlusOutlined />} onClick={handleAdd}>{t('channels.add_channel')}</Button>
            </Space>
          </div>

          {(() => {
            const filterRowLabelStyle: React.CSSProperties = {
              width: 64,
              flexShrink: 0,
              fontSize: 12,
              fontWeight: 500,
              lineHeight: '22px',
              whiteSpace: 'nowrap',
            };
            const renderFilterPill = (
              key: string,
              label: string,
              count: number,
              selected: boolean,
              onClick: () => void,
              accentPlugin = false,
            ) => (
              <div
                key={key}
                onClick={onClick}
                style={{
                  padding: '1px 7px',
                  borderRadius: 8,
                  fontSize: 12,
                  lineHeight: '18px',
                  fontWeight: selected ? 500 : 400,
                  backgroundColor: selected
                    ? (accentPlugin ? '#0891b2' : (isLight ? '#18181b' : '#f4f4f5'))
                    : (accentPlugin ? (isLight ? '#ecfeff' : 'rgba(6, 182, 212, 0.14)') : (isLight ? '#ffffff' : '#141414')),
                  color: selected
                    ? (accentPlugin ? '#ffffff' : (isLight ? '#ffffff' : '#09090b'))
                    : (accentPlugin ? (isLight ? '#0e7490' : '#67e8f9') : (isLight ? '#52525b' : 'rgba(255, 255, 255, 0.72)')),
                  border: selected
                    ? (accentPlugin ? '1px solid #0891b2' : (isLight ? '1px solid #18181b' : '1px solid #f4f4f5'))
                    : (accentPlugin ? (isLight ? '1px solid #a5f3fc' : '1px solid rgba(103, 232, 249, 0.35)') : (isLight ? '1px solid rgba(0, 0, 0, 0.09)' : '1px solid rgba(255, 255, 255, 0.11)')),
                  cursor: 'pointer',
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 3,
                  whiteSpace: 'nowrap',
                  transition: 'all 0.15s ease',
                  userSelect: 'none',
                }}
              >
                {accentPlugin && <LockOutlined style={{ fontSize: 11 }} />}
                {label}
                <span style={{ opacity: selected ? 0.75 : 0.6, fontSize: 11, fontVariantNumeric: 'tabular-nums' }}>{count}</span>
              </div>
            );
            const typeCounts = {
              default: channels.filter(ch => getChannelTypeKey(ch) === 'default').length,
              volcengine: channels.filter(ch => getChannelTypeKey(ch) === 'volcengine').length,
              ha: channels.filter(ch => getChannelTypeKey(ch) === 'ha').length,
              comfyui: channels.filter(ch => getChannelTypeKey(ch) === 'comfyui').length,
              tkeapi_model_source: channels.filter(ch => getChannelTypeKey(ch) === 'tkeapi_model_source').length,
            };
            const typeOptions = (
              [
                { key: 'all' as const, label: t('common.all', '全部'), count: channels.length },
                { key: 'default' as const, label: t('channels.preset_short_tag', '预设'), count: typeCounts.default },
                { key: 'volcengine' as const, label: t('logs.type_encapsulation', '封装'), count: typeCounts.volcengine },
                { key: 'comfyui' as const, label: 'ComfyUI', count: typeCounts.comfyui },
                { key: 'ha' as const, label: t('channels.ha_short', '高可用'), count: typeCounts.ha },
                { key: 'tkeapi_model_source' as const, label: t('channels.tkeapi_model_source_tag', 'TKEAPI模型源'), count: typeCounts.tkeapi_model_source, accentPlugin: true },
              ] as { key: 'all' | 'default' | 'volcengine' | 'ha' | 'comfyui' | 'tkeapi_model_source'; label: string; count: number; accentPlugin?: boolean }[]
            ).filter((item) => item.key === 'all' || item.count > 0);

            return (
              <div style={{
                backgroundColor: isLight ? 'rgba(0, 0, 0, 0.025)' : 'rgba(255, 255, 255, 0.03)',
                padding: '6px 10px',
                borderRadius: 8,
                marginBottom: 8,
                border: isLight ? '1px solid rgba(0, 0, 0, 0.07)' : '1px solid rgba(255, 255, 255, 0.08)',
                display: 'flex',
                flexDirection: 'column',
                gap: 4,
              }}>
                <div style={{ display: 'flex', alignItems: 'flex-start', padding: 0 }}>
                  <Text type="secondary" style={filterRowLabelStyle}>{t('channels.col_category', '渠道分类')}</Text>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px 4px', flexGrow: 1, alignItems: 'center' }}>
                    {([
                      { key: 'all' as const, label: t('common.all', '全部'), count: channels.length },
                      ...level1Categories.map(c => {
                        const scopeIds = getCategoryScopeIds(categories, c.id);
                        return {
                          key: c.id,
                          label: c.name,
                          count: channels.filter(ch => ch.category_id != null && scopeIds.has(ch.category_id)).length,
                        };
                      }),
                      {
                        key: 'unclassified' as const,
                        label: t('channels.unclassified', '未分类'),
                        count: channels.filter(ch => !ch.category_id).length,
                      },
                    ] as { key: number | 'all' | 'unclassified'; label: string; count: number }[]).map(item =>
                      renderFilterPill(String(item.key), item.label, item.count, categoryFilter === item.key, () => {
                        setCategoryFilter(item.key);
                        setSubCategoryFilter('all');
                      })
                    )}
                    <Tooltip title={t('common.manage', '管理')}>
                      <Button
                        type="text"
                        size="small"
                        icon={<SettingOutlined style={{ color: isLight ? '#71717a' : '#a1a1aa', fontSize: 12.5 }} />}
                        onClick={() => setIsCategoryManagerVisible(true)}
                        style={{ padding: 0, height: 22, width: 22, minWidth: 22, borderRadius: 8, display: 'inline-flex', alignItems: 'center', justifyContent: 'center' }}
                      />
                    </Tooltip>
                  </div>
                </div>

                {typeof categoryFilter === 'number' && (() => {
                  const subCats = subCategoriesByParent.get(categoryFilter) ?? [];
                  if (subCats.length === 0) return null;
                  const scopeIds = getCategoryScopeIds(categories, categoryFilter);
                  const totalInParent = channels.filter(ch => ch.category_id != null && scopeIds.has(ch.category_id)).length;
                  const directCount = channels.filter(ch => ch.category_id === categoryFilter).length;
                  const subOptions: { key: number | 'all' | 'direct'; label: string; count: number }[] = [
                    { key: 'all', label: t('common.all', '全部'), count: totalInParent },
                    ...subCats.map(sub => ({
                      key: sub.id,
                      label: sub.name,
                      count: channels.filter(ch => ch.category_id === sub.id).length,
                    })),
                    ...(directCount > 0
                      ? [{ key: 'direct' as const, label: t('channels.unclassified_sub', '未分二级'), count: directCount }]
                      : []),
                  ];
                  return (
                    <div style={{ display: 'flex', alignItems: 'flex-start', padding: 0 }}>
                      <Text type="secondary" style={filterRowLabelStyle}>{t('channels.sub_category', '二级分类')}</Text>
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px 4px', flexGrow: 1, alignItems: 'center' }}>
                        {subOptions.map(item =>
                          renderFilterPill(`sub-${String(item.key)}`, item.label, item.count, subCategoryFilter === item.key, () => setSubCategoryFilter(item.key))
                        )}
                      </div>
                    </div>
                  );
                })()}

                {typeOptions.length > 1 && (
                  <div style={{ display: 'flex', alignItems: 'flex-start', padding: 0 }}>
                    <Text type="secondary" style={filterRowLabelStyle}>{t('channels.channel_type_label', '渠道类型')}</Text>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: '4px 4px', flexGrow: 1, alignItems: 'center' }}>
                      {typeOptions.map((item) =>
                        renderFilterPill(item.key, item.label, item.count, typeFilter === item.key, () => setTypeFilter(item.key), Boolean(item.accentPlugin))
                      )}
                    </div>
                  </div>
                )}
              </div>
            );
          })()}

          <BatchToolbarCollapse open={isBatchEditMode}>
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 8,
              padding: '8px 14px',
              borderRadius: 8,
              backgroundColor: isLight ? '#e6f4ff' : '#111b26',
              border: isLight ? '1px solid #91caff' : '1px solid #154173',
            }}>
              <Space wrap size={10} align="center" styles={{ item: { display: 'inline-flex', alignItems: 'center' } }}>
                <Button
                  size="small"
                  onClick={() => {
                    const ids = currentPageChannels.filter(c => !isTkeapiManagedResource(c)).map(c => c.id);
                    setSelectedRowKeys(prev => Array.from(new Set([...prev.map(k => Number(k)), ...ids])));
                  }}
                >
                  {t('common.select_all', '全选')}
                </Button>
                <Button size="small" disabled={selectedRowKeys.length === 0} onClick={() => setSelectedRowKeys([])}>
                  {t('channels.deselect_all', '取消选择')}
                </Button>
                <Text
                  strong
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 4,
                    height: 24,
                    lineHeight: 1,
                    fontSize: 13,
                    color: isLight ? '#0958d9' : '#1677ff',
                    marginLeft: 4,
                  }}
                >
                  <span>{t('channels.selected_count_prefix', '已选择')}</span>
                  <span style={{ fontSize: 15, fontWeight: 700, lineHeight: 1 }}>{selectedRowKeys.length}</span>
                  <span>{t('channels.selected_count_suffix', '项')}</span>
                </Text>
                <BatchExitButton
                  title={t('channels.exit_select', '退出选择')}
                  onClick={() => {
                    setIsBatchEditMode(false);
                    setSelectedRowKeys([]);
                  }}
                />
              </Space>
              <Space wrap size={8}>
                <Select
                  key={batchCategoryKey}
                  size="small"
                  placeholder={t('channels.change_category', '修改分类')}
                  style={{ width: 170 }}
                  disabled={selectedRowKeys.length === 0 || batchLoading}
                  options={[
                    { label: t('channels.unclassified', '未分类'), value: 0 },
                    ...buildCategorySelectOptions(categories, c => !!c.is_active),
                  ]}
                  onChange={(value) => {
                    handleBatchChangeCategory(value === 0 ? null : value);
                    setBatchCategoryKey(k => k + 1);
                  }}
                />
                <Button size="small" type="primary" icon={<CheckCircleOutlined />} disabled={selectedRowKeys.length === 0} loading={batchLoading} onClick={() => handleBatchChangeStatus(1)}>
                  {t('common.active', '激活')}
                </Button>
                <Button size="small" icon={<StopOutlined />} disabled={selectedRowKeys.length === 0} loading={batchLoading} onClick={() => handleBatchChangeStatus(0)}>
                  {t('channels.status_disabled', '禁用')}
                </Button>
                <Popconfirm
                  title={t('channels.confirm_batch_delete_title', '确定要批量删除选中的渠道分组吗？')}
                  description={t('channels.confirm_batch_delete_desc', '将一次性删除选中的 {{count}} 个渠道分组，此操作不可撤销。', { count: selectedRowKeys.length })}
                  onConfirm={handleBatchDelete}
                  okText={t('channels.confirm_delete_btn', '确认删除')}
                  cancelText={t('common.cancel', '取消')}
                  okButtonProps={{ danger: true, loading: batchLoading }}
                  disabled={selectedRowKeys.length === 0}
                >
                  <Button size="small" danger type="primary" icon={<DeleteOutlined />} disabled={selectedRowKeys.length === 0} loading={batchLoading}>
                    {t('channels.batch_delete', '批量删除')}
                  </Button>
                </Popconfirm>
              </Space>
            </div>
          </BatchToolbarCollapse>

          <ChannelListView
            isLight={isLight}
            isXs={!!screens.xs}
            viewMode={viewMode}
            loading={loading}
            filteredChannels={filteredChannels}
            currentPageChannels={currentPageChannels}
            currentPage={currentPage}
            pageSize={pageSize}
            onPageChange={onPageChange}
            isBatchEditMode={isBatchEditMode}
            selectedRowKeys={selectedRowKeys}
            setSelectedRowKeys={setSelectedRowKeys}
            batchChecked={batchChecked}
            toggleBatchKey={toggleBatchKey}
            presets={presets}
            activePlugins={activePlugins}
            meltdownMap={meltdownMap}
            meltdownLoading={meltdownLoading}
            subMeltLoading={subMeltLoading}
            currencySymbol={currencySymbol}
            quotaTz={quotaTz}
            t={t}
            resolveUserLevelMeta={resolveUserLevelMeta}
            resolveCategoryName={resolveCategoryName}
            resolveVolcEnhanceUpstream={resolveVolcEnhanceUpstream}
            resolveComfyuiUpstream={resolveComfyuiUpstream}
            renderBoundModels={renderBoundModels}
            hasChannelMeltdown={hasChannelMeltdown}
            handleToggleStatus={handleToggleStatus}
            handleConvertToManualDisable={handleConvertToManualDisable}
            handleResetMeltdown={handleResetMeltdown}
            handleTest={handleTest}
            setSimulatingChannel={setSimulatingChannel}
            handleResetQuota={handleResetQuota}
            handleEdit={handleEdit}
            handleDelete={handleDelete}
            handleUpdateSortOrder={handleUpdateSortOrder}
            handleToggleSubChannelStatus={handleToggleSubChannelStatus}
            siteStorage={siteStorage}
            onOpenStorageSettings={() => navigate(`/${adminPath}/settings?tab=database&subtab=storage`)}
            onOpenTkeapiPlugin={() => navigate(tkeapiModelSourcePluginPath(adminPath))}
          />
        </div>
      ) : (
        <div style={{ animation: 'fadeIn 0.3s' }}>
          <div style={{ display: 'flex', alignItems: 'center', marginBottom: 24, gap: 16 }}>
            <Button icon={<ArrowLeftOutlined />} onClick={() => handleCloseModal()}>{t('common.back', '返回')}</Button>
            <Title level={3} style={{ margin: 0 }}>
              {editingChannel ? t('channels.edit_channel') : t('channels.add_channel')}
            </Title>
            {editingChannel && (
              <Button
                icon={<CalculatorOutlined />}
                onClick={() => setSimulatingChannel(editingChannel)}
                style={{ marginLeft: 'auto' }}
              >
                {t('channels.simulate_billing_short', '计费模拟')}
              </Button>
            )}
          </div>
          <div style={{ maxWidth: 1600, width: '100%' }}>
            <Spin spinning={isEditRoute && !editingChannel} size="large">
              <Form
                form={form}
                layout="vertical"
                onFinish={handleSave}
                onFinishFailed={(info) => {
                  const nameErr = info.errorFields?.find((f) => f.name?.[0] === 'name');
                  if (nameErr) message.error(nameErr.errors?.[0] || t('channels.enter_name', '请填写名称'));
                }}
                preserve={true}
              >
              <Row gutter={24}>
                {/* 左侧基本配置栏 */}
                <Col xs={24} md={10} xl={10}>
                  <div style={{ padding: 16, background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)', borderRadius: 8, height: '100%', position: 'sticky', top: 24 }}>
                    <Form.Item
                      name="name"
                      className="channel-name-form-item"
                      colon={false}
                      labelCol={{ style: { width: '100%' } }}
                      label={
                        <div className="channel-name-label-row" style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', width: '100%', gap: 8 }}>
                          <Space size={8}>
                            <Text strong>{t('channels.name')}</Text>
                            {editingChannel?.group_aid && (
                              <Text type="secondary" style={{ fontSize: 12 }}>AID: {editingChannel.group_aid}</Text>
                            )}
                          </Space>
                          <Button
                            size="small"
                            htmlType="button"
                            icon={<ExperimentOutlined />}
                            loading={submitting}
                            onClick={handleOpenEditorAnalysis}
                            style={{
                              height: 24,
                              padding: '0 8px',
                              fontSize: 12,
                              display: 'inline-flex',
                              alignItems: 'center',
                              borderRadius: 4,
                              marginLeft: 'auto',
                              flexShrink: 0,
                            }}
                          >
                            {t('common.test', '测试')}
                          </Button>
                        </div>
                      }
                      rules={[{ required: true, whitespace: true, message: t('channels.enter_name', '请填写名称') }]}
                    >
                      <Input placeholder="e.g. OpenAI Primary" />
                    </Form.Item>

                    <Row gutter={16}>
                      <Col span={8}>
                        <Form.Item name="sort_order" label={<Text strong>{t('channels.col_sort_order', '页面排序')}</Text>} initialValue={0}>
                          <InputNumber min={0} max={9999} style={{ width: '100%' }} placeholder={t('channels.sort_order_placeholder', '越大越靠前')} />
                        </Form.Item>
                      </Col>
                      <Col span={10}>
                        <Form.Item name="category_id" hidden><Input /></Form.Item>
                        <Form.Item label={<Text strong>{t('channels.col_category', '渠道分类')}</Text>} shouldUpdate={(prev, curr) => prev.category_id !== curr.category_id}>
                          {() => {
                            const rawCatId = form.getFieldValue('category_id');
                            const currentCatId = rawCatId != null && rawCatId !== '' ? Number(rawCatId) : null;
                            const currentCat = currentCatId ? categoryById.get(currentCatId) : undefined;
                            const selectedLevel1Id = currentCat ? (currentCat.parent_id ?? currentCat.id) : currentCatId;
                            return (
                              <Select
                                allowClear
                                value={selectedLevel1Id ?? undefined}
                                placeholder={t('channels.select_category', '选择分类')}
                                onChange={(v) => {
                                  const nextId = v ?? null;
                                  categoryIdRef.current = nextId;
                                  form.setFieldsValue({ category_id: nextId });
                                }}
                                options={level1Categories
                                  .filter(c => !!c.is_active || c.id === selectedLevel1Id)
                                  .map(c => ({ label: c.name, value: c.id }))}
                                dropdownRender={(menu) => (
                                  <>
                                    {menu}
                                    <Divider style={{ margin: '8px 0' }} />
                                    <Button
                                      type="link"
                                      icon={<SettingOutlined />}
                                      onClick={() => setIsCategoryManagerVisible(true)}
                                      style={{ width: '100%' }}
                                    >
                                      {t('channels.manage_categories_btn', '管理分类')}
                                    </Button>
                                  </>
                                )}
                              />
                            );
                          }}
                        </Form.Item>
                      </Col>
                      <Col span={6}>
                        <Form.Item
                          name="status"
                          label={<Text strong>{t('common.status', '状态')}</Text>}
                          valuePropName="checked"
                          getValueProps={(value) => ({ checked: (value ?? 1) === 1 })}
                          getValueFromEvent={(checked: boolean) => (checked ? 1 : 0)}
                          normalize={(value) => (value ? 1 : 0)}
                          initialValue={1}
                        >
                          <Switch checkedChildren={t('channels.status_enabled', '启用')} unCheckedChildren={t('channels.status_disabled', '禁用')} style={{ marginTop: 4 }} />
                        </Form.Item>
                      </Col>
                    </Row>

                    {editingChannel && editingChannel.status === 0 && (() => {
                      const autoDisabled = getChannelDisabledDisplay(t, configObj?.disable_reason);
                      if (!autoDisabled) return null;
                      return (
                        <Alert
                          type="warning"
                          showIcon
                          style={{ marginBottom: 14, fontSize: 12 }}
                          title={autoDisabled.label}
                          description={autoDisabled.tooltip}
                          action={
                            <Popconfirm
                              title={t('channels.confirm_convert_manual_disable', '转为手动永久禁用？')}
                              description={t('channels.convert_manual_disable_desc', '转为手动禁用后，即使后续额度重置、调高或跨周期刷新也不会自动恢复启用')}
                              onConfirm={() => handleConvertToManualDisable(editingChannel)}
                              okText={t('common.confirm', '确定')}
                              cancelText={t('common.cancel', '取消')}
                            >
                              <Button size="small" icon={<LockOutlined />}>
                                {t('channels.convert_manual_disable_btn', '转为手动禁用')}
                              </Button>
                            </Popconfirm>
                          }
                        />
                      );
                    })()}

                    <Form.Item shouldUpdate={(prev, curr) => prev.category_id !== curr.category_id} noStyle>
                      {() => {
                        const rawCatId = form.getFieldValue('category_id');
                        const currentCatId = rawCatId != null && rawCatId !== '' ? Number(rawCatId) : null;
                        const currentCat = currentCatId ? categoryById.get(currentCatId) : undefined;
                        const selectedLevel1Id = currentCat ? (currentCat.parent_id ?? currentCat.id) : null;
                        const selectedLevel2Id = currentCat?.parent_id ? currentCat.id : undefined;
                        const subOptions = selectedLevel1Id
                          ? (subCategoriesByParent.get(selectedLevel1Id) ?? [])
                              .filter(c => !!c.is_active || c.id === currentCatId || c.id === editingChannel?.category_id)
                              .map(c => ({ label: c.name, value: c.id }))
                          : [];
                        if (subOptions.length === 0) return null;
                        return (
                          <Form.Item label={<Text strong>{t('channels.sub_category', '二级分类')}</Text>}>
                            <Select
                              allowClear
                              value={selectedLevel2Id}
                              placeholder={t('channels.select_sub_category', '可选：选择二级分类（不选归属一级分类）')}
                              onChange={(v) => {
                                const nextId = v ?? selectedLevel1Id;
                                categoryIdRef.current = nextId;
                                form.setFieldsValue({ category_id: nextId });
                              }}
                              options={subOptions}
                            />
                          </Form.Item>
                        );
                      }}
                    </Form.Item>

                    <Form.Item name="provider_type" style={{ display: 'none' }}><Input /></Form.Item>
                    <Form.Item name="preset_id" style={{ display: 'none' }}><Input /></Form.Item>
                    <Form.Item name="api_key" style={{ display: 'none' }}><Input /></Form.Item>
                    <Form.Item name="base_url" style={{ display: 'none' }}><Input /></Form.Item>

                    <Form.Item shouldUpdate={(prev, curr) => 
                      prev.preset_id !== curr.preset_id || 
                      prev.provider_type !== curr.provider_type ||
                      prev.api_key !== curr.api_key
                    } noStyle>
                      {() => {
                        const providerType = form.getFieldValue('provider_type');
                        const currentPreset = form.getFieldValue('preset_id');
                        const isActive = activeRightPanel === 'presets';

                        let displayType: string | null = null;
                        let displayName: React.ReactNode = t('channels.not_selected', '未选择');
                        let displayDetail: React.ReactNode = '';
                        let displayRate: React.ReactNode = null;

                        const renderUpstreamUrlBadge = (baseUrl?: unknown, backupUrls?: unknown) => {
                          const url = typeof baseUrl === 'string' ? baseUrl.trim() : '';
                          if (!url) return null;
                          const backups = Array.isArray(backupUrls)
                            ? backupUrls.filter((u): u is string => typeof u === 'string' && Boolean(u.trim()))
                            : [];
                          return (
                            <>
                              <Tooltip
                                title={
                                  backups.length > 0 ? (
                                    <Space vertical size={2}>
                                      <span>{t('channels.primary_domain_tip', '主地址：{{url}}', { url })}</span>
                                      {backups.map((b, i) => (
                                        <span key={`${b}-${i}`}>
                                          {t('channels.backup_domain_tip', '备用 {{idx}}：{{url}}', { idx: i + 1, url: b })}
                                        </span>
                                      ))}
                                    </Space>
                                  ) : (
                                    url
                                  )
                                }
                              >
                                <span
                                  style={{
                                    fontSize: 11,
                                    lineHeight: '16px',
                                    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                                    color: 'var(--text-secondary)',
                                    background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.06)',
                                    border: isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.08)',
                                    borderRadius: 4,
                                    padding: '0 5px',
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                    whiteSpace: 'nowrap',
                                    minWidth: 0,
                                    flex: '0 1 auto',
                                  }}
                                >
                                  {url}
                                </span>
                              </Tooltip>
                              {backups.length > 0 && (
                                <Tag
                                  color="cyan"
                                  style={{ margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '14px', height: 16, borderRadius: 3, flexShrink: 0 }}
                                >
                                  +{backups.length}备
                                </Tag>
                              )}
                            </>
                          );
                        };

                        if (providerType === 'high_availability_group') {
                          displayType = t('channels.ha_group_short', '高可用组');
                          const currentHaRule = haRules.find(r => r.id === (configObj.rule || haDef));
                          const defaultLabel = t('channels.default_label', '默认');
                          const defaultPrefix = !configObj.rule && currentHaRule?.name !== defaultLabel ? `${defaultLabel} · ` : '';
                          const haStrategyLabel = currentHaRule
                            ? `${currentHaRule.name}（${defaultPrefix}${t('channels.switch_retries_count', '切换 {{count}} 次', { count: currentHaRule.retries })}）`
                            : (configObj.rule || defaultLabel);
                          displayName = (
                            <Tag
                              style={{
                                margin: 0,
                                fontSize: 11,
                                lineHeight: '18px',
                                padding: '0 6px',
                                borderRadius: 4,
                                maxWidth: '100%',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                background: isLight ? '#e6f4ff' : 'rgba(22,119,255,0.16)',
                                color: isLight ? '#0958d9' : '#69b1ff',
                                border: `1px solid ${isLight ? '#91caff' : 'rgba(22,119,255,0.45)'}`,
                                fontWeight: 500,
                              }}
                            >
                              {t('channels.strategy_colon', '策略:')} {haStrategyLabel}
                            </Tag>
                          );
                          displayDetail = t('channels.bound_channels_count', '已绑定 {{count}} 个渠道', { count: selectedSubChannelAids.length });
                        } else if (currentPreset) {
                          const preset = presets.find(p => p.id === currentPreset);
                          const hasPresetUrl = Boolean(typeof preset?.base_url === 'string' && preset.base_url.trim());
                          displayType = t('channels.preset_channel_tag', '预设渠道');
                          displayName = preset ? (
                            <span style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, width: '100%' }}>
                              <span
                                style={{
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                  whiteSpace: 'nowrap',
                                  flexShrink: hasPresetUrl ? 0 : 1,
                                  maxWidth: hasPresetUrl ? '45%' : undefined,
                                }}
                                title={preset.name}
                              >
                                {preset.name}
                              </span>
                              {renderUpstreamUrlBadge(preset.base_url, preset.backup_base_urls)}
                            </span>
                          ) : t('channels.unknown_preset', '未知预设');
                          displayDetail = preset?.yid ? `YID: ${preset.yid}` : `ID: ${currentPreset}`;
                          if (preset) {
                            displayRate = (
                              <Space size={4} style={{ alignItems: 'center' }}>
                                {(preset.status ?? 1) !== 1 && <Tag style={{ margin: 0, borderRadius: 4, fontSize: 10, padding: '0 4px', lineHeight: '18px', background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#71717a' : '#a1a1aa', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('common.disabled', '已禁用')}</Tag>}
                                {renderUpstreamScheduleTags(preset, 'xs', true)}
                              </Space>
                            );
                          }
                        } else if (providerType === 'volcengine') {
                          displayType = t('logs.type_encapsulation', '封装');
                          const credId = configObj.volcengine_enhance_credential_id;
                          const cred = volcengineEnhanceKeys.find(k => k.id === credId);
                          displayName = cred ? cred.name : t('channels.encap_key_fallback', '封装密钥');
                          displayDetail = cred ? t('channels.base_url_prefix', '基址: {{url}}', { url: cred.base_url || '-' }) : '';
                        } else if (providerType === 'comfyui') {
                          displayType = 'ComfyUI';
                          const comfyIds = parseComfyuiServerIds(configObj);
                          const dispatchName = comfyuiDispatchRules.find((r) => r.code === (configObj.comfyui_dispatch || COMFYUI_DISPATCH_DEFAULT))?.name
                            || t('channels.weight_first_dispatch', '权重优先');
                          if (comfyIds.length > 1) {
                            displayName = t('channels.selected_nodes_count', '已选 {{count}} 个服务节点', { count: comfyIds.length });
                            displayDetail = dispatchName;
                          } else {
                            const sid = comfyIds[0];
                            const server = comfyuiServers.find(s => s.id === sid);
                            displayName = server ? server.name : (sid ? t('channels.node_hash', '节点 #{{id}}', { id: sid }) : t('channels.not_selected_service_node', '未选择服务节点'));
                            displayDetail = server?.base_url ? t('channels.base_url_prefix', '基址: {{url}}', { url: server.base_url }) : (sid ? dispatchName : '');
                          }
                        }

                        return (
                          <div 
                            onClick={() => setActiveRightPanel('presets')} 
                            style={navCardStyle(isActive, 12)}
                          >
                            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                              <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit' }}>
                                <span style={{ color: '#ff4d4f', marginRight: 4, fontFamily: 'SimSun, sans-serif' }}>*</span>
                                {t('channels.select_upstream_title', '选择上游渠道')}
                              </Text>
                              <span style={{ fontSize: 12, color: isActive ? 'var(--text)' : 'var(--text-secondary)' }}>
                                {displayType ? (
                                  <Tag
                                    style={{
                                      margin: 0,
                                      borderRadius: 4,
                                      background: isLight ? '#f4f4f5' : '#27272a',
                                      color: isLight ? '#18181b' : '#f4f4f5',
                                      border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`
                                    }}
                                  >
                                    {displayType}
                                  </Tag>
                                ) : t('channels.not_selected', '未选择')}
                                <ArrowRightOutlined style={{ marginLeft: 4 }} />
                              </span>
                            </div>
                            {displayType && (
                              <>
                                <div
                                  style={{
                                    marginTop: 8,
                                    padding: '6px 8px',
                                    background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.05)',
                                    borderRadius: 6,
                                    display: 'flex',
                                    flexWrap: 'wrap',
                                    justifyContent: 'space-between',
                                    alignItems: 'center',
                                    rowGap: 4,
                                    columnGap: 8,
                                  }}
                                >
                                  <span style={{ fontSize: 12, fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', minWidth: 0, flex: '1 1 auto' }}>
                                    {displayName}
                                  </span>
                                  <Space size={6} style={{ flexShrink: 0, alignItems: 'center', marginLeft: 'auto' }}>
                                    {displayRate}
                                    <span style={{ fontSize: 11, color: 'var(--text-secondary)', whiteSpace: 'nowrap' }}>{displayDetail}</span>
                                    <Tooltip title={t('common.clear', '清空')}>
                                      <Button
                                        type="text"
                                        size="small"
                                        icon={<CloseOutlined style={{ fontSize: 10 }} />}
                                        style={{ width: 20, height: 20, minWidth: 20, display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'var(--text-secondary)', margin: 0, padding: 0 }}
                                        onClick={(e) => {
                                          e.stopPropagation();
                                          setSelectedSubChannelAids([]);
                                          form.setFieldsValue({ preset_id: null });
                                          clearVolcengineEnhance();
                                          clearComfyui();
                                        }}
                                      />
                                    </Tooltip>
                                  </Space>
                                </div>
                                {providerType === 'high_availability_group' && selectedSubChannelAids.length > 0 && (() => {
                                  // 排序规则：本组启用的排前面，本组关闭的自动沉底排到最末尾；组内按生效优先级降序、权重降序、ID 升序
                                  const boundSubItems = presets
                                    .filter(p => selectedSubChannelAids.includes(p.id))
                                    .map(p => ({ p, eff: computeEffectiveUpstreamSchedule(p, configObj) }))
                                    .sort((a, b) => {
                                      const aOff = a.eff.isGroupEnabled ? 0 : 1;
                                      const bOff = b.eff.isGroupEnabled ? 0 : 1;
                                      if (aOff !== bOff) return aOff - bOff;
                                      if (b.eff.priority !== a.eff.priority) return b.eff.priority - a.eff.priority;
                                      if (b.eff.weight !== a.eff.weight) return b.eff.weight - a.eff.weight;
                                      return a.p.id - b.p.id;
                                    });
                                  const enabledSubItems = boundSubItems.filter(item => item.eff.isGroupEnabled);
                                  const disabledSubItems = boundSubItems.filter(item => !item.eff.isGroupEnabled);
                                  const dividerBorder = isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)';

                                  const renderHaSubRow = (
                                    { p, eff }: { p: any; eff: ReturnType<typeof computeEffectiveUpstreamSchedule> },
                                    isLast: boolean,
                                  ) => {
                                    const isGroupEnabled = eff.isGroupEnabled;
                                    const isConfigDisabled = (p.status ?? 1) !== 1;
                                    const disabledDisplay = !isGroupEnabled ? getGroupDisabledDisplay(t, eff.disableReason) : null;
                                    const meltInfo = editingChannel
                                      ? (meltdownMap[editingChannel.id]?.sub_channels || []).find((s: any) => Number(s.config_id) === p.id)
                                      : undefined;
                                    const isMelted = isGroupEnabled && !!meltInfo?.is_melted;
                                    const isDemoted = isMelted && !!meltInfo?.is_demoted;
                                    const remain = Number(meltInfo?.remaining_seconds || 0);
                                    const loadKey = editingChannel ? `${editingChannel.id}-${p.id}` : '';
                                    const hasBaseUrl = Boolean(typeof p.base_url === 'string' && p.base_url.trim());
                                    const dotColor = isMelted
                                      ? (isDemoted ? '#fa8c16' : '#ff4d4f')
                                      : (isConfigDisabled || !isGroupEnabled ? (isLight ? '#a1a1aa' : '#52525b') : '#52c41a');

                                    return (
                                      <div
                                        key={p.id}
                                        className={isMelted ? undefined : 'ha-sub-channel-row'}
                                        style={{
                                          padding: '7px 10px',
                                          borderBottom: isLast ? 'none' : dividerBorder,
                                          background: isMelted
                                            ? (isDemoted
                                                ? (isLight ? 'rgba(250, 140, 22, 0.08)' : 'rgba(250, 140, 22, 0.12)')
                                                : (isLight ? 'rgba(255, 77, 79, 0.08)' : 'rgba(255, 77, 79, 0.12)'))
                                            : (!isGroupEnabled
                                                ? (isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.015)')
                                                : undefined),
                                          boxShadow: isMelted
                                            ? (isDemoted ? 'inset 3px 0 0 #fa8c16' : 'inset 3px 0 0 #ff4d4f')
                                            : undefined,
                                          opacity: isConfigDisabled || !isGroupEnabled ? 0.65 : 1,
                                          transition: 'background 0.15s',
                                        }}
                                      >
                                        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                                          <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, flex: 1 }}>
                                            <span style={{ width: 6, height: 6, borderRadius: '50%', flexShrink: 0, background: dotColor }} />
                                            <span
                                              style={{
                                                fontSize: 12,
                                                fontWeight: 500,
                                                lineHeight: '18px',
                                                overflow: 'hidden',
                                                textOverflow: 'ellipsis',
                                                whiteSpace: 'nowrap',
                                                flexShrink: hasBaseUrl ? 0 : 1,
                                                maxWidth: hasBaseUrl ? '45%' : undefined,
                                                color: isMelted
                                                  ? (isDemoted ? '#fa8c16' : '#ff4d4f')
                                                  : (!isGroupEnabled ? 'var(--text-secondary)' : undefined),
                                              }}
                                              title={p.name}
                                            >
                                              {p.name}
                                            </span>
                                            {renderUpstreamUrlBadge(p.base_url, p.backup_base_urls)}
                                            {isConfigDisabled && (
                                              <Tag style={{ margin: 0, fontSize: 10, lineHeight: '14px', height: 16, padding: '0 4px', borderRadius: 3, flexShrink: 0, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#71717a' : '#a1a1aa', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>
                                                {t('common.disabled', '已禁用')}
                                              </Tag>
                                            )}
                                            {disabledDisplay && (
                                              <Tooltip title={disabledDisplay.tooltip}>
                                                <Tag color={disabledDisplay.color} style={{ margin: 0, fontSize: 10, lineHeight: '14px', height: 16, padding: '0 4px', borderRadius: 3, flexShrink: 0 }}>
                                                  {disabledDisplay.label}
                                                </Tag>
                                              </Tooltip>
                                            )}
                                            {isMelted && (
                                              <Tag color={isDemoted ? 'warning' : 'error'} style={{ margin: 0, fontSize: 10, lineHeight: '14px', height: 16, padding: '0 4px', borderRadius: 3, flexShrink: 0 }}>
                                                {isDemoted
                                                  ? (remain > 0 ? `${t('channels.demoted_short', '降级')} ${formatMeltdownRemain(remain)}` : t('channels.demoted_pending_probe', '降级待探'))
                                                  : `${t('channels.melted_short', '熔断')} ${formatMeltdownRemain(remain)}`}
                                              </Tag>
                                            )}
                                          </div>
                                          <div style={{ display: 'flex', alignItems: 'center', gap: 2, flexShrink: 0 }}>
                                            {!isGroupEnabled && eff.disableReason?.startsWith('quota_exhausted') && editingChannel?.id && (
                                              <Popconfirm
                                                title={t('channels.confirm_convert_sub_manual_disable', '转为手动永久关闭？')}
                                                description={t('channels.convert_sub_manual_disable_desc', '转为手动关闭后，即使后续该上游额度恢复也不会自动重新开启')}
                                                onConfirm={() => handleToggleSubChannelStatus(editingChannel.id, p.id, false)}
                                                okText={t('common.confirm', '确定')}
                                                cancelText={t('common.cancel', '取消')}
                                              >
                                                <Tooltip title={t('channels.convert_sub_manual_disable_tip', '转为手动关闭（后续额度恢复也不自动开启）')}>
                                                  <Button
                                                    type="link"
                                                    size="small"
                                                    loading={!!subMeltLoading[loadKey]}
                                                    style={{ padding: '0 4px', height: 18, fontSize: 10, color: '#fa541c' }}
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
                                                loading={!!subMeltLoading[loadKey]}
                                                style={{ transform: 'scale(0.8)', transformOrigin: 'center' }}
                                                onChange={(checked) => handleToggleSubChannelStatus(editingChannel?.id, p.id, checked)}
                                              />
                                            </Tooltip>
                                            <Tooltip title={t('common.edit', '编辑')}>
                                              <Button
                                                type="text"
                                                size="small"
                                                icon={<EditOutlined style={{ fontSize: 11 }} />}
                                                style={{ width: 20, height: 20, minWidth: 20, display: 'inline-flex', alignItems: 'center', justifyContent: 'center', margin: 0, padding: 0, color: 'var(--text-secondary)' }}
                                                onClick={(e) => {
                                                  e.stopPropagation();
                                                  handleQuickEditPreset(p);
                                                }}
                                              />
                                            </Tooltip>
                                            <Tooltip title={t('common.delete', '删除')}>
                                              <Button
                                                type="text"
                                                size="small"
                                                danger
                                                icon={<CloseOutlined style={{ fontSize: 10 }} />}
                                                style={{ width: 20, height: 20, minWidth: 20, display: 'inline-flex', alignItems: 'center', justifyContent: 'center', margin: 0, padding: 0 }}
                                                onClick={(e) => {
                                                  e.stopPropagation();
                                                  const next = selectedSubChannelAids.filter((id: number) => id !== p.id);
                                                  setSelectedSubChannelAids(next);
                                                  setConfigObj(prev => ({ ...prev, sub_channels: next }));
                                                }}
                                              />
                                            </Tooltip>
                                          </div>
                                        </div>
                                        <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 4, marginTop: 4, paddingLeft: 12 }}>
                                          {p.yid && (
                                            <span
                                              style={{
                                                fontSize: 10,
                                                lineHeight: '16px',
                                                fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                                                color: 'var(--text-secondary)',
                                                marginRight: 2,
                                                flexShrink: 0,
                                              }}
                                            >
                                              YID {p.yid}
                                            </span>
                                          )}
                                          {renderUpstreamScheduleTags(p, 'xs')}
                                        </div>
                                      </div>
                                    );
                                  };

                                  if (boundSubItems.length === 0) return null;

                                  return (
                                    <div
                                      style={{
                                        marginTop: 8,
                                        borderRadius: 6,
                                        border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.08)',
                                        background: isLight ? '#fff' : 'rgba(255,255,255,0.02)',
                                        maxHeight: 380,
                                        overflowY: 'auto',
                                      }}
                                      onClick={(e) => e.stopPropagation()}
                                    >
                                      {enabledSubItems.map((item, idx) =>
                                        renderHaSubRow(item, idx === enabledSubItems.length - 1 && disabledSubItems.length === 0)
                                      )}
                                      {disabledSubItems.length > 0 && (
                                        <>
                                          <div
                                            onClick={() => setHideDisabledSubChannels(prev => !prev)}
                                            style={{
                                              display: 'flex',
                                              alignItems: 'center',
                                              justifyContent: 'space-between',
                                              padding: '5px 10px',
                                              fontSize: 11,
                                              color: 'var(--text-secondary)',
                                              background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.035)',
                                              borderTop: enabledSubItems.length > 0 ? (isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)') : 'none',
                                              borderBottom: !hideDisabledSubChannels ? dividerBorder : 'none',
                                              cursor: 'pointer',
                                              userSelect: 'none',
                                            }}
                                          >
                                            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                                              <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#d97706', flexShrink: 0 }} />
                                              <span>{t('channels.group_disabled_tag', '本组已关')} ({disabledSubItems.length})</span>
                                            </span>
                                            <DownOutlined
                                              style={{
                                                fontSize: 10,
                                                transform: hideDisabledSubChannels ? 'rotate(-90deg)' : 'rotate(0deg)',
                                                transition: 'transform 0.15s',
                                              }}
                                            />
                                          </div>
                                          {!hideDisabledSubChannels && disabledSubItems.map((item, idx) =>
                                            renderHaSubRow(item, idx === disabledSubItems.length - 1)
                                          )}
                                        </>
                                      )}
                                    </div>
                                  );
                                })()}
                                {providerType === 'comfyui' && parseComfyuiServerIds(configObj).length > 0 && (
                                  <div style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 4 }} onClick={(e) => e.stopPropagation()}>
                                    {parseComfyuiServerIds(configObj).map((id) => {
                                      const s = comfyuiServers.find((x) => x.id === id);
                                      return (
                                        <div
                                          key={id}
                                          style={{
                                            display: 'flex',
                                            justifyContent: 'space-between',
                                            alignItems: 'center',
                                            gap: 8,
                                            padding: '4px 8px',
                                            background: isLight ? 'rgba(0,0,0,0.015)' : 'rgba(255,255,255,0.015)',
                                            borderRadius: 4,
                                            border: isLight ? '1px dashed rgba(0,0,0,0.06)' : '1px dashed rgba(255,255,255,0.06)',
                                            opacity: s && s.is_active !== 1 ? 0.75 : 1,
                                          }}
                                        >
                                          <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, flex: 1 }}>
                                            <span
                                              style={{
                                                fontSize: 11,
                                                fontWeight: 500,
                                                overflow: 'hidden',
                                                textOverflow: 'ellipsis',
                                                whiteSpace: 'nowrap',
                                                flexShrink: s?.base_url?.trim() ? 0 : 1,
                                                maxWidth: s?.base_url?.trim() ? '45%' : undefined,
                                              }}
                                            >
                                              {s?.name || t('channels.node_hash', '节点 #{{id}}', { id })}
                                            </span>
                                            {renderUpstreamUrlBadge(s?.base_url)}
                                          </div>
                                          <Space size={4} style={{ flexShrink: 0, alignItems: 'center' }}>
                                            <Tag style={{ margin: 0, fontSize: 10, lineHeight: '14px', height: 16, padding: '0 4px', borderRadius: 2, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('channels.priority_colon', '优先级: {{val}}', { val: s?.priority ?? 0 })}</Tag>
                                            <Tag style={{ margin: 0, fontSize: 10, lineHeight: '14px', height: 16, padding: '0 4px', borderRadius: 2, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('channels.weight_colon', '权重: {{val}}', { val: s?.weight ?? 1 })}</Tag>
                                            <Tooltip title={t('channels.remove_node_tip', '移除此节点')}>
                                              <Button
                                                type="text"
                                                size="small"
                                                danger
                                                icon={<CloseOutlined style={{ fontSize: 10 }} />}
                                                style={{ width: 20, height: 20, minWidth: 20, display: 'flex', alignItems: 'center', justifyContent: 'center', margin: 0, padding: 0 }}
                                                onClick={(e) => {
                                                  e.stopPropagation();
                                                  const next = parseComfyuiServerIds(configObj).filter((x) => x !== id);
                                                  form.setFieldsValue({
                                                    preset_id: null,
                                                    provider_type: next.length ? 'comfyui' : 'custom',
                                                  });
                                                  setConfigObj(prev => {
                                                    const { volcengine_enhance_credential_id, comfyui_workflow_id, comfyui_server_id, comfyui_server_ids, ...rest } = prev;
                                                    return {
                                                      ...rest,
                                                      comfyui_server_ids: next,
                                                      comfyui_server_id: next[0],
                                                      comfyui_dispatch: prev.comfyui_dispatch || COMFYUI_DISPATCH_DEFAULT,
                                                    };
                                                  });
                                                }}
                                              />
                                            </Tooltip>
                                          </Space>
                                        </div>
                                      );
                                    })}
                                  </div>
                                )}
                              </>
                            )}
                          </div>
                        );
                      }}
                    </Form.Item>


                    <Form.Item label={<Text strong>{t('channels.routing_scope_config', '路由与范围配置')}</Text>} style={{ marginBottom: 0 }}>
                      <Space direction="vertical" style={{ width: '100%' }} size={12}>
                        {/* Models */}
                        <Form.Item shouldUpdate={(prev, curr) => prev.models !== curr.models} noStyle>
                           {() => {
                            const m = form.getFieldValue('models') || [];
                            const isActive = activeRightPanel === 'models';

                            return (
                              <div onClick={() => setActiveRightPanel('models')} style={navCardStyle(isActive)}>
                                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: m.length > 0 ? 8 : 0 }}>
                                  <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit' }}>{t('channels.models', '选择模型')}</Text>
                                  <span style={{ fontSize: 12, color: isActive ? 'var(--text)' : 'var(--text-secondary)' }}>{t('channels.selected_models_count', '已选 {{count}} 个', { count: m.length })} <ArrowRightOutlined style={{ marginLeft: 4 }} /></span>
                                </div>
                                {m.length > 0 && (
                                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6, maxHeight: 300, overflowY: 'auto', paddingRight: 4 }}>
                                    {m.map((mid: string) => {
                                      const match = availableModels.find((model: any) => model.mid === mid);
                                      const archived = match ? undefined : unlistedByKey.get(String(mid));
                                      const delisted = !match;
                                      const label = match ? match.name : (archived?.model_id || archived?.name || mid);
                                      const remark = match?.remark || archived?.remark;
                                      const shownMid = match?.mid || archived?.mid || mid;
                                      const modelIdAlias = String(match?.model_id_alias || archived?.model_id_alias || '').trim();
                                      return (
                                        <div key={mid} style={{ padding: '6px 8px', background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.05)', borderRadius: 4, display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                                          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 0, marginRight: 8 }}>
                                            <span
                                              title={remark ? `${label} (${remark})` : label}
                                              style={{ fontSize: 12, fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', minWidth: 0, flex: '0 1 auto', color: delisted ? 'var(--text-secondary)' : undefined }}
                                            >
                                              {label}
                                              {remark ? <span style={{ color: 'var(--text-secondary)', fontWeight: 'normal', marginLeft: 4 }}>({remark})</span> : null}
                                            </span>
                                            {modelIdAlias && (
                                              <Tooltip title={`${t('model_selector.id_alias_prefix', 'ID别名:')} ${modelIdAlias}`}>
                                                <span
                                                  style={{
                                                    fontSize: 11,
                                                    lineHeight: '16px',
                                                    color: 'var(--text-secondary)',
                                                    background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.06)',
                                                    border: isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.08)',
                                                    borderRadius: 4,
                                                    padding: '0 5px',
                                                    overflow: 'hidden',
                                                    textOverflow: 'ellipsis',
                                                    whiteSpace: 'nowrap',
                                                    minWidth: 0,
                                                    flexShrink: 0,
                                                    maxWidth: '50%',
                                                  }}
                                                >
                                                  {t('model_selector.id_alias_prefix', 'ID别名:')}{' '}
                                                  <span style={{ fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace' }}>
                                                    {modelIdAlias}
                                                  </span>
                                                </span>
                                              </Tooltip>
                                            )}
                                            {delisted && <Tag style={{ ...mutedTagStyle, marginLeft: 0, flexShrink: 0 }}>{t('models.unlisted_tag', '已下架')}</Tag>}
                                            {match && match.is_active === 0 && <Tag style={{ ...mutedTagStyle, marginLeft: 0, flexShrink: 0 }}>{t('common.disabled', '已禁用')}</Tag>}
                                          </div>
                                          <Space size={4} style={{ flexShrink: 0 }}>
                                            <span style={{ fontSize: 11, color: 'var(--text-secondary)' }}>MID: {shownMid}</span>
                                            <Button 
                                              type="text" 
                                              size="small" 
                                              icon={<CloseOutlined style={{ fontSize: 10 }} />} 
                                              style={{ width: 20, height: 20, minWidth: 20, display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'var(--text-secondary)', margin: 0, padding: 0 }}
                                              onClick={(e) => {
                                                e.stopPropagation();
                                                const next = m.filter((id: string) => id !== mid);
                                                handleModelsChange(next);
                                              }}
                                            />
                                          </Space>
                                        </div>
                                      );
                                    })}
                                  </div>
                                )}
                              </div>
                            );
                          }}
                        </Form.Item>

                        {/* Model Mapping */}
                        <Form.Item shouldUpdate noStyle>
                          {() => {
                            const mapping = modelMappingState || {};
                            const isActive = activeRightPanel === 'mapping';
                            const providerType = form.getFieldValue('provider_type');
                            const isHaMode = providerType === 'high_availability_group';
                            const mappedEntries = isHaMode
                              ? []
                              : Object.entries(mapping).filter(([_, v]) => v && String(v).trim());
                            const boundSubIdSet = new Set(selectedSubChannelAids.map(String));
                            // 统计 HA 子渠道独立映射数量（仅统计当前已绑定的子渠道）
                            const haMappingCount = isHaMode
                              ? Object.values(haModelMappingState).reduce(
                                  (sum, subMap) =>
                                    sum +
                                    Object.entries(subMap || {}).filter(
                                      ([sid, v]) => boundSubIdSet.has(sid) && isFilled(v),
                                    ).length,
                                  0,
                                )
                              : 0;
                            const haDisabledSubCount = isHaMode
                              ? Object.values(haModelDisabledSubsState).reduce(
                                  (sum, subIds) =>
                                    sum +
                                    (subIds || []).filter(sid => boundSubIdSet.has(String(sid))).length,
                                  0,
                                )
                              : 0;
                            const resMappingCount = Object.values(resModelMappingState).reduce(
                              (sum, scopes) =>
                                sum +
                                Object.entries(scopes || {}).reduce((s, [scopeKey, m]) => {
                                  if (isHaMode) {
                                    return boundSubIdSet.has(scopeKey) ? s + countFilled(m) : s;
                                  }
                                  return scopeKey === 'default' ? s + countFilled(m) : s;
                                }, 0),
                              0,
                            );
                            const primaryCount = isHaMode ? haMappingCount : mappedEntries.length;
                            return (
                              <div onClick={() => setActiveRightPanel('mapping')} style={navCardStyle(isActive)}>
                                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: (showMapping && (primaryCount > 0 || resMappingCount > 0 || haDisabledSubCount > 0)) ? 8 : 0 }}>
                                  <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit' }}>{t('channels.mapping_panel_title', '模型映射与子渠道')}</Text>
                                  <span style={{ fontSize: 12, color: isActive ? 'var(--text)' : 'var(--text-secondary)' }}>
                                    {showMapping ? <span style={{ fontWeight: 500 }}>{t('channels.switch_enabled_short', '已开启')} {(primaryCount + resMappingCount + haDisabledSubCount) > 0 ? `(${primaryCount}${resMappingCount > 0 ? `+R${resMappingCount}` : ''}${haDisabledSubCount > 0 ? `·${t('channels.disabled_char', '禁')}${haDisabledSubCount}` : ''})` : ''}</span> : <span>{t('common.not_enabled', '未开启')}</span>} <ArrowRightOutlined style={{ marginLeft: 4 }} />
                                  </span>
                                </div>
                                {showMapping && mappedEntries.length > 0 && (
                                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                                    {mappedEntries.slice(0, 8).map(([k, v]) => {
                                      const label = selectionModelId(allKnownModels, k);
                                      return (
                                      <div key={k} style={{ padding: '6px 8px', background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.05)', borderRadius: 4, display: 'flex', alignItems: 'center' }}>
                                        <span style={{ fontSize: 12, fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1, marginRight: 8 }} title={label}>{label}</span>
                                        <span style={{ fontSize: 11, color: 'var(--text-secondary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1, marginRight: 8, textAlign: 'right' }} title={String(v)}>➔ {String(v)}</span>
                                        <Button 
                                          type="text" 
                                          size="small" 
                                          icon={<CloseOutlined style={{ fontSize: 10 }} />} 
                                          style={{ width: 20, height: 20, minWidth: 20, display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'var(--text-secondary)', margin: 0, padding: 0, flexShrink: 0 }}
                                          onClick={(e) => {
                                            e.stopPropagation();
                                            setActiveMappingInputs(prev => prev.filter(id => id !== k));
                                            setModelMappingState(prev => {
                                              const next = { ...prev };
                                              delete next[k];
                                              form.setFieldsValue({ model_mapping: next });
                                              return next;
                                            });
                                          }}
                                        />
                                      </div>
                                      );
                                    })}
                                    {mappedEntries.length > 8 && <div style={{ fontSize: 11, color: 'var(--text-secondary)', textAlign: 'center', marginTop: 2 }}>{t('channels.more_items_count', '...还有 {{count}} 个', { count: mappedEntries.length - 8 })}</div>}
                                  </div>
                                )}
                                {showMapping && ([
                                  isHaMode && haMappingCount > 0 ? { key: 'ha', icon: <ApartmentOutlined style={{ fontSize: 11, color: isLight ? '#18181b' : '#f4f4f5' }} />, text: t('channels.ha_sub_mapping_summary', '子渠道独立映射: {{count}} 条', { count: haMappingCount }) } : null,
                                  resMappingCount > 0 ? { key: 'res', icon: <SettingOutlined style={{ fontSize: 11, color: isLight ? '#18181b' : '#f4f4f5' }} />, text: t('channels.res_mapping_summary', '分辨率映射: {{count}} 档', { count: resMappingCount }) } : null,
                                  isHaMode && haDisabledSubCount > 0 ? { key: 'dis', icon: <StopOutlined style={{ fontSize: 11, color: isLight ? '#d97706' : '#fbbf24' }} />, text: t('channels.disabled_subs_summary', '按模型禁用子渠: {{count}} 处', { count: haDisabledSubCount }) } : null,
                                ].filter(Boolean) as { key: string; icon: React.ReactNode; text: string }[]).map((item, idx) => (
                                  <div key={item.key} style={{ padding: '6px 8px', background: isLight ? '#f4f4f5' : '#27272a', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`, borderRadius: 4, marginTop: (mappedEntries.length > 0 || idx > 0) ? 6 : 0, display: 'flex', alignItems: 'center', gap: 4 }}>
                                    {item.icon}
                                    <span style={{ fontSize: 11, color: isLight ? '#18181b' : '#f4f4f5', fontWeight: 500 }}>{item.text}</span>
                                  </div>
                                ))}
                              </div>
                            );
                          }}
                        </Form.Item>

                        {/* User Levels */}
                        <Form.Item shouldUpdate={(prev, curr) => prev.level_select !== curr.level_select} noStyle>
                          {() => {
                            const levels = form.getFieldValue('level_select') || [];
                            const isActive = activeRightPanel === 'levels';
                            return (
                              <div onClick={() => setActiveRightPanel('levels')} style={navCardStyle(isActive)}>
                                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: levels.length > 0 ? 8 : 0 }}>
                                  <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit' }}>{isExcludeMode ? t('channels.unsupported_user_levels', '不支持用户等级') : t('channels.supported_user_levels', '支持用户等级')}</Text>
                                  <span style={{ fontSize: 12, color: isActive ? 'var(--text)' : 'var(--text-secondary)' }}>
                                    <Tag style={{ marginRight: 4, border: 'none', background: isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.1)', color: 'var(--text)' }}>{isExcludeMode ? t('channels.exclude_mode', '排除模式') : t('channels.allow_mode', '允许模式')}</Tag>
                                    <ArrowRightOutlined />
                                  </span>
                                </div>
                                {levels.length > 0 ? (
                                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                                    {levels.slice(0, 8).map((idStr: string) => {
                                      const meta = resolveUserLevelMeta(idStr);
                                      const isInvalid = !meta.exists || meta.isDisabled;
                                      return (
                                      <div key={idStr} style={{ padding: '6px 8px', background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.05)', borderRadius: 4, display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                                        <span style={{ fontSize: 12, fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1, marginRight: 8, color: isInvalid ? 'var(--text-secondary)' : undefined }}>
                                          {meta.exists ? `${meta.name} (${meta.discountText})` : meta.name}
                                          {!meta.exists && <Tag style={mutedTagStyle}>{t('channels.deleted_tag', '已删除')}</Tag>}
                                          {meta.exists && meta.isDisabled && <Tag style={mutedTagStyle}>{t('common.disabled', '已禁用')}</Tag>}
                                          {meta.exists && !meta.isDisabled && !meta.hasLevelDisc && <Tag style={mutedTagStyle}>{t('channels.rate_not_enabled', '倍率未启用')}</Tag>}
                                        </span>
                                        <Space size={4} style={{ flexShrink: 0 }}>
                                          <span style={{ fontSize: 11, color: 'var(--text-secondary)' }}>{meta.isNumeric ? `ULID: ${meta.ulid}` : `${t('channels.identifier_prefix', '标识:')} ${idStr}`}</span>
                                          <Button 
                                            type="text" 
                                            size="small" 
                                            icon={<CloseOutlined style={{ fontSize: 10 }} />} 
                                            style={{ width: 20, height: 20, minWidth: 20, display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'var(--text-secondary)', margin: 0, padding: 0 }}
                                            onClick={(e) => {
                                              e.stopPropagation();
                                              const next = levels.filter((id: string) => id !== idStr);
                                              form.setFieldsValue({ level_select: next });
                                              levelsRef.current = next;
                                            }}
                                          />
                                        </Space>
                                      </div>
                                      );
                                    })}
                                    {levels.length > 8 && <div style={{ fontSize: 11, color: 'var(--text-secondary)', textAlign: 'center', marginTop: 2 }}>{t('channels.more_items_count', '...还有 {{count}} 个', { count: levels.length - 8 })}</div>}
                                  </div>
                                ) : (
                                  <Text type="secondary" style={{ fontSize: 12 }}>{isExcludeMode ? t('channels.none_excluded_all_allowed', '未排除任何等级 (全部允许)') : t('channels.all_levels_allowed_desc', '当前全部用户等级允许')}</Text>
                                )}
                              </div>
                            );
                          }}
                        </Form.Item>
                      </Space>
                    </Form.Item>

                    <div style={{ marginTop: 24 }}>
                      <Text strong style={{ display: 'block', marginBottom: 12 }}>{t('channels.schedule_strategy_title', '调度策略')}</Text>
                      <Row gutter={12}>
                        <Col span={12}>
                          <Form.Item name="priority" label={t('channels.priority', '优先级')} initialValue={0}>
                            <InputNumber style={{ width: '100%' }} />
                          </Form.Item>
                        </Col>
                        <Col span={12}>
                          <Form.Item name="weight" label={t('channels.weight', '权重')} initialValue={1}>
                            <InputNumber min={1} style={{ width: '100%' }} />
                          </Form.Item>
                        </Col>
                        <Col span={24}>
                          <Form.Item label={t('channels.quota_config_label', '额度配置')} style={{ marginBottom: 10 }}>
                            <Switch 
                              checked={enableQuota}
                              onChange={(checked) => {
                                setEnableQuota(checked);
                                form.setFieldsValue({
                                  quota_limit: -1,
                                  daily_quota_limit: -1,
                                  weekly_quota_limit: -1,
                                  monthly_quota_limit: -1,
                                });
                              }}
                              checkedChildren={t('channels.quota_enabled_switch', '已开启限额')}
                              unCheckedChildren={t('channels.quota_unlimited_switch', '默认不限额')}
                            />
                          </Form.Item>
                        </Col>
                        <Col span={24}>
                          <Form.Item
                            name="quota_billing_mode"
                            initialValue={0}
                            style={{ marginBottom: 12 }}
                            label={
                              <Space size={4}>
                                <span>{t('channels.quota_billing_mode_label', '额度统计方式')}</span>
                                <Tooltip
                                  title={t(
                                    'channels.quota_billing_mode_tip',
                                    '选择该模型渠道分组的已用额度与限额按站点实际给用户折扣计价后的金额统计（默认），还是按模型计费规则不打折的原价统计',
                                  )}
                                >
                                  <span style={{ cursor: 'pointer', color: 'var(--text-secondary)', fontSize: 12 }}>ⓘ</span>
                                </Tooltip>
                              </Space>
                            }
                          >
                            <Segmented
                              size="small"
                              options={[
                                {
                                  label: t('channels.quota_mode_discounted', '折后实付价（默认）'),
                                  value: 0,
                                },
                                {
                                  label: t('channels.quota_mode_original', '模型原价（不打折）'),
                                  value: 1,
                                },
                              ]}
                            />
                          </Form.Item>
                        </Col>
                        {enableQuota && (
                          <Col span={24}>
                            <Form.Item
                              noStyle
                              shouldUpdate={(prev, curr) =>
                                prev.quota_limit !== curr.quota_limit ||
                                prev.daily_quota_limit !== curr.daily_quota_limit ||
                                prev.weekly_quota_limit !== curr.weekly_quota_limit ||
                                prev.monthly_quota_limit !== curr.monthly_quota_limit
                              }
                            >
                              {() => {
                                const quotaDeps = ['quota_limit', 'daily_quota_limit', 'weekly_quota_limit', 'monthly_quota_limit'] as const;
                                const quotaFields: { name: typeof quotaDeps[number]; label: string }[] = [
                                  { name: 'quota_limit', label: t('channels.csv_col_quota_limit', '总额度') },
                                  { name: 'monthly_quota_limit', label: t('channels.csv_col_monthly_quota', '月额度') },
                                  { name: 'weekly_quota_limit', label: t('channels.csv_col_weekly_quota', '周额度') },
                                  { name: 'daily_quota_limit', label: t('channels.csv_col_daily_quota', '日额度') },
                                ];
                                const fieldValidator = (field: typeof quotaDeps[number]) => ({
                                  validator: async (_: unknown, value: number | null) => {
                                    if (value != null && Number(value) < -1) {
                                      throw new Error(t('channels.quota_min_err', '额度不能小于 -1'));
                                    }
                                    const err = validateQuotaHierarchy({
                                      ...form.getFieldsValue([...quotaDeps]),
                                      [field]: value,
                                    });
                                    if (err) throw new Error(err);
                                  },
                                });
                                return (
                                  <Row gutter={12}>
                                    {quotaFields.map(({ name, label }) => (
                                      <Col span={12} key={name}>
                                        <Form.Item
                                          name={name}
                                          label={label}
                                          initialValue={-1}
                                          dependencies={quotaDeps as unknown as string[]}
                                          validateTrigger={['onChange', 'onBlur']}
                                          rules={[fieldValidator(name)]}
                                        >
                                          <InputNumber
                                            min={-1}
                                            style={{ width: '100%' }}
                                            formatter={formatQuotaLimitDisplay}
                                            parser={parseQuotaLimitInput}
                                          />
                                        </Form.Item>
                                      </Col>
                                    ))}
                                  </Row>
                                );
                              }}
                            </Form.Item>
                          </Col>
                        )}
                      </Row>
                      <Form.Item name="rate" initialValue={1.0} style={{ display: 'none' }}><InputNumber /></Form.Item>

                      {/* ─── 存储设置 ─── */}
                      <Divider style={{ margin: '12px 0 8px' }}>{t('channels.storage_settings_title', '存储设置')}</Divider>
                      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                        <div>
                          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                            <Text strong style={{ fontSize: 13 }}>{t('channels.enable_oss_relay', '开启对象存储转存')}</Text>
                            {siteStorage && (
                              readyStorageKey ? (
                                <Tag
                                  color={editStorageStatus?.pinnedMissing ? 'warning' : 'success'}
                                  style={{ margin: 0, fontSize: 11, lineHeight: '18px' }}
                                >
                                  {editStorageStatus?.isCustomPinned
                                    ? t('channels.storage_badge_pinned', '指定 · {{provider}}', {
                                        provider: readyStorageLabel || getStorageProvider(readyStorageKey).shortName,
                                      })
                                    : editStorageStatus?.pinnedMissing
                                      ? t('channels.storage_badge_fallback_default', '已回退默认 · {{provider}}', {
                                          provider: readyStorageLabel || getStorageProvider(readyStorageKey).shortName,
                                        })
                                      : t('channels.storage_badge_ready', '已配置 · {{provider}}', {
                                          provider: readyStorageLabel || getStorageProvider(readyStorageKey).shortName,
                                        })}
                                </Tag>
                              ) : (
                                <Tag color="warning" style={{ margin: 0, fontSize: 11, lineHeight: '18px' }}>
                                  {siteStorageProfiles.length > 0
                                    ? t('channels.storage_badge_disabled', '默认存储已停用')
                                    : t('channels.storage_badge_unconfigured', '未配置存储桶')}
                                </Tag>
                              )
                            )}
                          </div>
                          <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                            {t('channels.enable_oss_relay_desc', '开启后，图片/视频响应资源自动上传到对象存储并返回永久 URL')}
                          </div>
                        </div>
                        <Switch
                          checked={configObj.tos_storage_enabled || false}
                          onChange={(v) => setConfigObj({
                            ...configObj,
                            tos_storage_enabled: v,
                            tos_storage_days: configObj.tos_storage_days ?? 1,
                            ...(v ? {} : { tos_storage_provider: undefined }),
                          })}
                        />
                      </div>
                      {configObj.tos_storage_enabled && (
                        <div style={{ marginTop: 8 }}>
                          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10, padding: '6px 0', borderBottom: isLight ? '1px dashed #f0f0f0' : '1px dashed rgba(255,255,255,0.08)' }}>
                            <div>
                              <Text strong style={{ fontSize: 13 }}>{t('channels.base64_relay_title', 'Base64 数据转存')}</Text>
                              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                                {t('channels.base64_relay_desc', '开启后 Base64 转存至对象存储返回 URL，关闭则直接原样返回（若用户请求参数显式指定 response_format 则优先遵循用户意图）')}
                              </div>
                            </div>
                            <Switch
                              checked={configObj.tos_storage_b64_enabled !== false}
                              onChange={(v) => setConfigObj({
                                ...configObj,
                                tos_storage_b64_enabled: v,
                              })}
                            />
                          </div>
                          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8, flexWrap: 'wrap' }}>
                            <Text style={{ fontSize: 13, whiteSpace: 'nowrap' }}>{t('channels.storage_ttl_label', '存储有效期')}</Text>
                            <InputNumber
                              min={0} max={365}
                              value={configObj.tos_storage_days ?? 1}
                              onChange={(v) => setConfigObj({ ...configObj, tos_storage_days: v ?? 1 })}
                              addonAfter={t('common.days', '天')}
                              style={{ width: 140 }}
                            />
                            <Text type="secondary" style={{ fontSize: 11 }}>{t('channels.storage_ttl_forever_hint', '0 = 永久保留')}</Text>
                          </div>
                          {hasSiteStorage && (
                            <div style={{ marginBottom: 8 }}>
                              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 6 }}>
                                <Text style={{ fontSize: 13 }}>{t('channels.storage_target_label', '指定对象存储')}</Text>
                                <Text type="secondary" style={{ fontSize: 11 }}>
                                  {t('channels.storage_target_optional_hint', '不指定则自动跟随站点默认存储')}
                                </Text>
                              </div>
                              <Select
                                style={{ width: '100%' }}
                                value={(() => {
                                  const raw = String(configObj.tos_storage_provider || '').trim();
                                  if (!raw) return '';
                                  const exact =
                                    siteStorageProfiles.find((p) => p.id === raw) ||
                                    siteStorageProfiles.find((p) => p.id.toLowerCase() === raw.toLowerCase());
                                  if (exact) return exact.id;
                                  const lower = raw.toLowerCase();
                                  if (isKnownStorageProvider(lower)) {
                                    const matched =
                                      (activeSiteProfile && activeSiteProfile.provider === lower ? activeSiteProfile : null) ||
                                      siteStorageProfiles.find((p) => p.provider === lower);
                                    if (matched) return matched.id;
                                  }
                                  return raw;
                                })()}
                                onChange={(val) => setConfigObj({ ...configObj, tos_storage_provider: val || undefined })}
                                options={[
                                  {
                                    value: '',
                                    label: activeSiteProfile
                                      ? t('channels.storage_follow_site_default', '跟随站点默认（{{name}}）', {
                                          name: `${activeSiteProfile.name} · ${getStorageProvider(activeSiteProfile.provider).shortName}`,
                                        })
                                      : t('channels.storage_follow_site_default_unset', '跟随站点默认（当前站点默认已停用）'),
                                  },
                                  ...(editStorageStatus?.pinnedMissing && editStorageStatus.rawPinnedRef
                                    ? [
                                        {
                                          value: editStorageStatus.rawPinnedRef,
                                          label: t('channels.storage_pinned_missing_opt', '原指定存储已失效（{{id}}）· 自动回退站点默认', {
                                            id: editStorageStatus.rawPinnedRef,
                                          }),
                                        },
                                      ]
                                    : []),
                                  ...siteStorageProfiles.map((p) => ({
                                    value: p.id,
                                    label: `${p.name} · ${getStorageProvider(p.provider).shortName}${p.bucket ? ` (${p.bucket})` : ''}${p.region ? ` · ${p.region}` : ''}${p.is_default ? t('channels.default_paren', '（站点默认）') : ''}`,
                                  })),
                                ]}
                              />
                            </div>
                          )}
                          <Alert
                            type={
                              editStorageStatus?.pinnedMissing || (editStorageStatus && !editStorageStatus.providerKey)
                                ? 'warning'
                                : 'info'
                            }
                            showIcon
                            style={{ fontSize: 12, padding: '6px 12px' }}
                            message={
                              editStorageStatus?.pinnedMissing
                                ? editStorageStatus.providerKey
                                  ? t(
                                      'channels.storage_pinned_missing_fallback_hint',
                                      '原指定对象存储（{{id}}）已从站点存储设置中移除或配置不完整，当前已自动回退站点默认「{{provider}}」；请在上方重新选择或切为「跟随站点默认」。',
                                      {
                                        id: editStorageStatus.rawPinnedRef,
                                        provider:
                                          editStorageStatus.profileName ||
                                          getStorageProvider(editStorageStatus.providerKey).name,
                                      },
                                    )
                                  : t(
                                      'channels.storage_pinned_missing_disabled_hint',
                                      '原指定对象存储（{{id}}）已移除，且站点默认存储未启用，当前转存不会生效；请在上方重新指定存储或前往站点设置启用默认存储。',
                                      { id: editStorageStatus.rawPinnedRef },
                                    )
                                : !editStorageStatus || editStorageStatus.providerKey
                                  ? editStorageStatus?.isCustomPinned
                                    ? t(
                                        'channels.storage_pinned_active_hint',
                                        '已单独指定使用站点存储「{{provider}}」，不受站点默认存储切换影响；切回「跟随站点默认」即可自动随默认项生效。',
                                        {
                                          provider:
                                            editStorageStatus.profileName ||
                                            getStorageProvider(editStorageStatus.providerKey || 'tos').name,
                                        },
                                      )
                                    : t(
                                        'channels.storage_follow_default_active_hint',
                                        '未单独指定存储，将自动跟随站点默认「{{provider}}」（可在上方下拉框指定其它已绑定的站点对象存储）。',
                                        {
                                          provider:
                                            activeSiteProfile?.name ||
                                            editStorageStatus?.profileName ||
                                            getStorageProvider(editStorageStatus?.providerKey || 'tos').name,
                                        },
                                      )
                                  : editStorageStatus.defaultDisabled
                                    ? t(
                                        'channels.storage_default_disabled_hint',
                                        '站点默认存储已停用，转存不会生效；可在上方直接指定一个已绑定的对象存储，或前往站点设置开启默认存储。',
                                      )
                                    : t('channels.storage_unconfigured_hint', '站点未配置对象存储，当前转存不会生效。')
                            }
                            action={
                              editStorageStatus && (!editStorageStatus.providerKey || editStorageStatus.pinnedMissing) ? (
                                <Link
                                  to={`/${adminPath}/settings?tab=database&subtab=storage`}
                                  style={{ fontSize: 12, fontWeight: 500, whiteSpace: 'nowrap' }}
                                >
                                  {t('channels.goto_storage_settings', '去配置存储 →')}
                                </Link>
                              ) : undefined
                            }
                          />
                        </div>
                      )}
                    </div>
                  </div>
                </Col>

                {/* 右侧动态面板 */}
                <Col xs={24} md={14} xl={14}>
                  <div style={{ padding: 24, background: isLight ? '#fff' : 'rgba(255,255,255,0.02)', border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)', borderRadius: 8, minHeight: 600 }}>
                    <Form.Item name="models" style={{ marginBottom: 0 }} hidden>
                      <Select mode="multiple" />
                    </Form.Item>
                    <Form.Item name="level_select" style={{ marginBottom: 0 }} hidden>
                      <Select mode="multiple" />
                    </Form.Item>

                    {activeRightPanel === 'models' && (
                      <div style={{ animation: 'fadeIn 0.2s' }}>
                        <ModelSelector
                          selectedMids={channelModelMids}
                          onSelectionChange={handleModelsChange}
                          onModelsLoaded={(models) => setAvailableModels(models)}
                          allowDuplicateModelId={false}
                          isLightTheme={isLight}
                          title={t('channels.models', '选择模型')}
                        />
                      </div>
                    )}

                    {activeRightPanel === 'presets' && (
                      <ChannelUpstreamPanel
                        isLight={isLight}
                        form={form}
                        activePlugins={activePlugins}
                        upstreamTab={upstreamTab}
                        setUpstreamTab={setUpstreamTab}
                        presetSearchText={presetSearchText}
                        setPresetSearchText={setPresetSearchText}
                        upstreamStatusFilter={upstreamStatusFilter}
                        setUpstreamStatusFilter={setUpstreamStatusFilter}
                        presets={presets}
                        volcengineEnhanceKeys={volcengineEnhanceKeys}
                        comfyuiServers={comfyuiServers}
                        comfyuiDispatchRules={comfyuiDispatchRules}
                        haRules={haRules}
                        haDef={haDef}
                        haMaxRetries={haMaxRetries}
                        configObj={configObj}
                        setConfigObj={setConfigObj}
                        selectedSubChannelAids={selectedSubChannelAids}
                        setSelectedSubChannelAids={setSelectedSubChannelAids}
                        channelModelMids={channelModelMids}
                        categoryIdRef={categoryIdRef}
                        editingChannel={editingChannel}
                        subMeltLoading={subMeltLoading}
                        setModelMappingState={setModelMappingState}
                        setActiveMappingInputs={setActiveMappingInputs}
                        setHaModelMappingState={setHaModelMappingState}
                        setHaModelDisabledSubsState={setHaModelDisabledSubsState}
                        setExpandedHaModels={setExpandedHaModels}
                        setResModelMappingState={setResModelMappingState}
                        clearComfyui={clearComfyui}
                        clearVolcengineEnhance={clearVolcengineEnhance}
                        renderUpstreamScheduleTags={renderUpstreamScheduleTags}
                        handleToggleSubChannelStatus={handleToggleSubChannelStatus}
                        handleQuickEditPreset={handleQuickEditPreset}
                      />
                    )}

                    {activeRightPanel === 'levels' && (
                      <div style={{ animation: 'fadeIn 0.2s' }}>
                        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12, flexWrap: 'wrap', gap: 12 }}>
                          <Space size={16} align="center" wrap>
                            <Title level={4} style={{ margin: 0, whiteSpace: 'nowrap' }}>{isExcludeMode ? t('channels.unsupported_user_levels', '不支持用户等级') : t('channels.supported_user_levels', '支持用户等级')}</Title>
                            <Form.Item shouldUpdate={(prev, curr) => prev.level_select !== curr.level_select} noStyle>
                              {() => {
                                const selected = form.getFieldValue('level_select') || [];
                                const allLevelIds = availableUserLevels.map(l => l.id.toString());
                                return (
                                  <Space>
                                    <Button onClick={() => { levelsRef.current = allLevelIds; form.setFieldsValue({ level_select: allLevelIds }); }}>{t('common.select_all', '全选')}</Button>
                                    <Button onClick={() => { levelsRef.current = []; form.setFieldsValue({ level_select: [] }); }} disabled={selected.length === 0}>
                                      {t('common.clear', '清空')}
                                    </Button>
                                  </Space>
                                );
                              }}
                            </Form.Item>
                          </Space>
                          <Space size={4} align="center">
                            <Text type="secondary" style={{ fontSize: 13, display: screens.xs ? 'none' : 'inline-block' }}>{t('channels.access_control_mode_label', '访问控制模式：')}</Text>
                            <Segmented
                              options={[
                                { label: t('channels.allow_mode', '允许模式'), value: 'allow' },
                                { label: t('channels.exclude_mode', '排除模式'), value: 'exclude' },
                              ]}
                              value={isExcludeMode ? 'exclude' : 'allow'}
                              onChange={(val) => setIsExcludeMode(val === 'exclude')}
                            />
                          </Space>
                        </div>
                        <div style={{ marginBottom: 24 }}>
                          <Text type="secondary" style={{ fontSize: 13 }}>
                            {isExcludeMode ? t('channels.exclude_mode_hint', '选中排除的等级将【不可】使用该渠道。') : t('channels.allow_mode_hint', '选中允许的等级才【可以】使用该渠道。')}
                          </Text>
                        </div>

                        <Form.Item shouldUpdate={(prev, curr) => prev.level_select !== curr.level_select} noStyle>
                          {() => {
                            const selectedLevels: string[] = form.getFieldValue('level_select') || [];
                            const orphanIds = selectedLevels.filter((id: string) => !resolveUserLevelMeta(id).exists);
                            const renderLevelCard = (
                              key: string,
                              titleNode: React.ReactNode,
                              subText: string,
                              isSelected: boolean,
                              isOrphan: boolean,
                              isDisabled: boolean,
                              onClick: () => void,
                            ) => (
                              <Col xs={24} sm={12} lg={12} key={key}>
                                <div
                                  onClick={onClick}
                                  style={{
                                    padding: '8px 12px',
                                    borderRadius: 6,
                                    border: isOrphan
                                      ? (isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46')
                                      : (isSelected ? '1px solid var(--text)' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)')),
                                    background: isOrphan
                                      ? (isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.04)')
                                      : (isSelected ? (isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)') : 'transparent'),
                                    opacity: isOrphan ? 0.75 : (isDisabled ? 0.72 : 1),
                                    cursor: 'pointer',
                                    display: 'flex',
                                    alignItems: 'center',
                                    transition: 'all 0.2s',
                                  }}
                                >
                                  <div style={{ flex: 1, minWidth: 0 }}>
                                    <div style={{ fontWeight: 500, fontSize: 14, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis', color: isOrphan ? 'var(--text-secondary)' : (isSelected ? 'var(--text)' : 'inherit') }}>
                                      {titleNode}
                                    </div>
                                    <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>{subText}</div>
                                  </div>
                                </div>
                              </Col>
                            );
                            return (
                              <div style={{ maxHeight: 600, overflowY: 'auto', paddingRight: 8 }}>
                                <Row gutter={[12, 12]}>
                                  {availableUserLevels.map((l) => {
                                    const idStr = l.id.toString();
                                    const meta = resolveUserLevelMeta(idStr);
                                    const matchKeys = [idStr, String(l.id).padStart(4, '0'), l.group_key, l.name].filter(Boolean);
                                    const isSelected = selectedLevels.some((k: string) => matchKeys.includes(String(k)));
                                    return renderLevelCard(
                                      idStr,
                                      <>
                                        {l.name} ({l.discount}x)
                                        {meta.isDisabled && <Tag style={mutedTagStyle}>{t('common.disabled', '已禁用')}</Tag>}
                                        {!meta.isDisabled && !meta.hasLevelDisc && <Tag style={mutedTagStyle}>{t('channels.rate_not_enabled', '倍率未启用')}</Tag>}
                                      </>,
                                      `ULID: ${idStr.padStart(4, '0')} | ${l.group_key}`,
                                      isSelected,
                                      false,
                                      meta.isDisabled,
                                      () => {
                                        const filtered = selectedLevels.filter((id: string) => !matchKeys.includes(String(id)));
                                        const next = isSelected ? filtered : [...filtered, idStr];
                                        levelsRef.current = next;
                                        form.setFieldsValue({ level_select: next });
                                      },
                                    );
                                  })}
                                  {orphanIds.map((idStr: string) => {
                                    const meta = resolveUserLevelMeta(idStr);
                                    return renderLevelCard(
                                      `orphan-${idStr}`,
                                      <>{meta.name}<Tag style={mutedTagStyle}>{t('channels.deleted_tag', '已删除')}</Tag></>,
                                      `${meta.isNumeric ? `ULID: ${meta.ulid}` : `${t('channels.identifier_prefix', '标识:')} ${idStr}`} · ${t('channels.click_remove_invalid_binding', '点击移除失效绑定')}`,
                                      false,
                                      true,
                                      false,
                                      () => {
                                        const next = selectedLevels.filter((id: string) => id !== idStr);
                                        levelsRef.current = next;
                                        form.setFieldsValue({ level_select: next });
                                      },
                                    );
                                  })}
                                </Row>
                              </div>
                            );
                          }}
                        </Form.Item>
                      </div>
                    )}

                    {activeRightPanel === 'mapping' && (
                      <ChannelMappingPanel
                        isLight={isLight}
                        showMapping={showMapping}
                        setShowMapping={setShowMapping}
                        form={form}
                        channelModelMids={channelModelMids}
                        presets={presets}
                        selectedSubChannelAids={selectedSubChannelAids}
                        resolveCategoryName={resolveCategoryName}
                        availableModels={availableModels}
                        unlistedByKey={unlistedByKey}
                        configObj={configObj}
                        activeMappingInputs={activeMappingInputs}
                        setActiveMappingInputs={setActiveMappingInputs}
                        modelMappingState={modelMappingState}
                        setModelMappingState={setModelMappingState}
                        haModelMappingState={haModelMappingState}
                        setHaModelMappingState={setHaModelMappingState}
                        haModelDisabledSubsState={haModelDisabledSubsState}
                        setHaModelDisabledSubsState={setHaModelDisabledSubsState}
                        resModelMappingState={resModelMappingState}
                        setResModelMappingState={setResModelMappingState}
                        expandedHaModels={expandedHaModels}
                        setExpandedHaModels={setExpandedHaModels}
                        expandedResScopes={expandedResScopes}
                        setExpandedResScopes={setExpandedResScopes}
                        customResScopes={customResScopes}
                        setCustomResScopes={setCustomResScopes}
                      />
                    )}
                  </div>
                </Col>
              </Row>

              <div style={{ marginTop: 24, paddingTop: 24, borderTop: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)', display: 'flex', justifyContent: 'flex-end', gap: 12 }}>
                <Button size="large" onClick={() => handleCloseModal()}>{t('common.cancel', '取消')}</Button>
                <Button
                  size="large"
                  htmlType="button"
                  loading={submitting}
                  onClick={async () => {
                    saveIntentRef.current = 'stay';
                    try {
                      const values = await form.validateFields();
                      await handleSave(values);
                    } catch (err: any) {
                      saveIntentRef.current = 'exit';
                      const nameErr = err?.errorFields?.find((f: { name?: (string | number)[] }) => f.name?.[0] === 'name');
                      if (nameErr) message.error(nameErr.errors?.[0] || t('channels.enter_name', '请填写名称'));
                    }
                  }}
                >
                  {t('channels.save_and_stay', '保存更新')}
                </Button>
                <Button
                  size="large"
                  type="primary"
                  htmlType="submit"
                  loading={submitting}
                  onClick={() => { saveIntentRef.current = 'exit'; }}
                  style={{ minWidth: 120 }}
                >
                  {t('channels.save_and_exit', '保存退出')}
                </Button>
              </div>
            </Form>
          </Spin>
        </div>
        </div>
      )}

      <ChannelCategoryManager
        visible={isCategoryManagerVisible}
        onClose={() => setIsCategoryManagerVisible(false)}
        onUpdate={() => {
          fetchCategories();
          fetchChannels();
        }}
      />

      <QuickEditScheduleModal
        isLight={isLight}
        open={quickEditModalOpen}
        loading={quickEditLoading}
        target={quickEditTarget}
        form={quickEditForm}
        onCancel={() => {
          if (!quickEditLoading) {
            setQuickEditModalOpen(false);
            setQuickEditTarget(null);
          }
        }}
        onReset={handleResetQuickEdit}
        onSave={handleSaveQuickEdit}
      />

      <ChannelBillingSimulator
        open={!!simulatingChannel}
        onClose={() => setSimulatingChannel(null)}
        channelId={simulatingChannel?.id || 0}
        channelName={simulatingChannel?.name}
        channelData={simulatingChannel}
      />

      <BoundModelsModal
        record={activeBoundChannel}
        open={Boolean(activeBoundChannel)}
        isLight={isLight}
        presetMap={presetMap}
        modelByKey={modelByKey}
        onClose={() => setViewingBoundChannelId(null)}
      />

    </Card>
  );
};

export default Channels;
