/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState, useMemo } from 'react';
import {
  Table,
  Tag,
  Tooltip,
  Input,
  Space,
  Button,
  Segmented,
  Typography,
  Modal,
  Checkbox,
  Grid,
  message,
} from 'antd';
import {
  SaveOutlined,
  ThunderboltOutlined,
  VideoCameraOutlined,
  PictureOutlined,
  SettingOutlined,
  SearchOutlined,
  EditOutlined,
  AppstoreOutlined,
  SafetyCertificateOutlined,
  CloseCircleFilled,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { invalidateCoalesce } from '../../../utils/coalesceAsync';
import { listPagination, useListPager } from '../../../components/ListPagination';
import { modelMatchesKeyword } from '../../../utils/modelKeywordMatch';
import { buildCrossDimStats, matchesClassId } from '../../../utils/classificationParams';
import ClassificationFilter, { type ModelSourceFilterValue } from '../../../components/Models/ClassificationFilter';
import InlineSortOrderCell from '../components/InlineSortOrderCell';
import PlaygroundModelNameCell from '../components/PlaygroundModelNameCell';
import {
  MpLevelSelectCell,
  MP_GUEST_LEVEL_ID,
  MP_GUEST_LEVEL_NAME,
  MP_SUPER_ADMIN_LEVEL_ID,
  MP_SUPER_ADMIN_LEVEL_NAME,
  encodeMpAdminGroupLevelId,
  normalizeMpLevelId,
  resolveMpOpenAllLevelIds,
} from '../shared/MpLevelSelectCell';
import type { ClassificationCount, UserLevel } from '../../../types';

const { Text } = Typography;

type BatchMpStatusMode = 'all_open' | 'all_exclude' | 'include' | 'exclude' | 'closed';
type BatchScopeMode = 'selected' | 'filtered' | 'all';

interface MarketplaceModelsTabProps {
  mpModels: any[];
  setMpModels: React.Dispatch<React.SetStateAction<any[]>>;
  pgModels?: any[];
  setPgModels?: React.Dispatch<React.SetStateAction<any[]>>;
  providersStats?: ClassificationCount[];
  apiProvidersStats?: ClassificationCount[];
  typesStats?: ClassificationCount[];
  levels: UserLevel[];
  adminGroups?: { id: number; name: string; description?: string }[];
  pgSchemes?: any[];
  mpOpenAllLevelIds?: (number | string)[];
  mpDisplayMode: 'blacklist' | 'whitelist';
  setMpDisplayMode: (v: 'blacklist' | 'whitelist') => void;
  mpShowHaChannelPricing: boolean;
  setMpShowHaChannelPricing: (v: boolean) => void;
  savingMarketplace: boolean;
  onSaveMarketplaceConfig: () => Promise<void>;
  onSortChange: (id: number | string, sort: number) => void;
  onDescChange: (id: number | string, desc: string, language?: 'zh' | 'en') => void;
  onOpenAllLevelIdsChange?: (levelIds: (number | string)[]) => Promise<void> | void;
  _isLight: boolean;
  pluginName?: string;
}

export default function MarketplaceModelsTab({
  mpModels,
  setMpModels,
  pgModels = [],
  setPgModels,
  providersStats = [],
  apiProvidersStats = [],
  typesStats = [],
  levels,
  adminGroups = [],
  pgSchemes = [],
  mpOpenAllLevelIds,
  mpDisplayMode,
  setMpDisplayMode,
  mpShowHaChannelPricing,
  setMpShowHaChannelPricing,
  savingMarketplace,
  onSaveMarketplaceConfig,
  onSortChange,
  onDescChange,
  onOpenAllLevelIdsChange,
  _isLight,
  pluginName = 'model_marketplace',
}: MarketplaceModelsTabProps) {
  const [selectedProvider, setSelectedProvider] = useState<number | null>(null);
  const [selectedApiProvider, setSelectedApiProvider] = useState<number | null>(null);
  const [selectedType, setSelectedType] = useState<number | null>(null);
  const [tkeapiSourceFilter, setTkeapiSourceFilter] = useState<ModelSourceFilterValue>('all');
  const [statusFilter, setStatusFilter] = useState<'all' | 'enabled' | 'disabled'>('all');
  const [modelActiveFilter, setModelActiveFilter] = useState<'all' | 'active' | 'inactive'>('all');
  const [searchKeyword, setSearchKeyword] = useState('');
  const [editingSortModelId, setEditingSortModelId] = useState<number | string | null>(null);

  // 「不受限制查看等级」Modal 状态（支持普通用户等级 + 管理员用户等级）
  const [openAllModalOpen, setOpenAllModalOpen] = useState(false);
  const [openAllSearchKw, setOpenAllSearchKw] = useState('');
  const [openAllDraftIds, setOpenAllDraftIds] = useState<(number | string)[]>([]);

  // 「高级展示配置」Modal 状态（新增模型自动展示/不自动展示、重置所有模型展示/不展示、详情页多渠道/HA 倍率展示）
  const [advancedDisplayModalOpen, setAdvancedDisplayModalOpen] = useState(false);
  const [draftDisplayMode, setDraftDisplayMode] = useState<'blacklist' | 'whitelist'>('blacklist');
  const [draftShowHaChannelPricing, setDraftShowHaChannelPricing] = useState<boolean>(true);
  const [draftResetAction, setDraftResetAction] = useState<'none' | 'open_all' | 'close_all'>('none');
  const [submittingAdvancedDisplay, setSubmittingAdvancedDisplay] = useState(false);

  // 批量选择与「选择勾选编辑」Modal 状态
  const [selectedRowKeys, setSelectedRowKeys] = useState<React.Key[]>([]);
  const [batchModalOpen, setBatchModalOpen] = useState(false);
  const [batchScope, setBatchScope] = useState<BatchScopeMode>('selected');
  const [batchStatusMode, setBatchStatusMode] = useState<BatchMpStatusMode>('all_open');
  const [batchSearchKw, setBatchSearchKw] = useState('');
  const [batchDraftIds, setBatchDraftIds] = useState<(number | string)[]>([]);
  const [submittingBatch, setSubmittingBatch] = useState(false);

  const { page, pageSize, setPage, setPageSize } = useListPager();
  const screens = Grid.useBreakpoint();
  const isMobile = !screens.md;

  const validLevelIdSet = useMemo(() => {
    const set = new Set<string>([
      String(MP_GUEST_LEVEL_ID),
      String(MP_SUPER_ADMIN_LEVEL_ID),
    ]);
    adminGroups.forEach((ag) => set.add(String(encodeMpAdminGroupLevelId(ag.id))));
    levels.forEach((lv) => set.add(String(lv.id)));
    return set;
  }, [adminGroups, levels]);

  const effectiveOpenAllIds = useMemo(
    () =>
      resolveMpOpenAllLevelIds(true, mpOpenAllLevelIds, adminGroups).filter((v) =>
        validLevelIdSet.has(String(normalizeMpLevelId(v))),
      ),
    [mpOpenAllLevelIds, adminGroups, validLevelIdSet],
  );

  const adminLevelOptions = useMemo(
    () => [
      { label: MP_SUPER_ADMIN_LEVEL_NAME, value: MP_SUPER_ADMIN_LEVEL_ID, badge: '超级管理员' },
      ...adminGroups.map((ag) => ({
        label: ag.name,
        value: encodeMpAdminGroupLevelId(ag.id),
        badge: '管理员等级',
      })),
    ],
    [adminGroups],
  );

  const userLevelOptions = useMemo(
    () => [
      { label: MP_GUEST_LEVEL_NAME, value: MP_GUEST_LEVEL_ID, badge: '游客' },
      ...levels.map((lv) => ({ label: lv.name, value: lv.id, badge: '' })),
    ],
    [levels],
  );

  const allOptionValues = useMemo(
    () => [...userLevelOptions, ...adminLevelOptions].map((opt) => opt.value),
    [userLevelOptions, adminLevelOptions],
  );

  const optionLabelMap = useMemo(() => {
    const map = new Map<string, { label: string; isAdmin: boolean }>();
    adminLevelOptions.forEach((o) => map.set(String(o.value), { label: o.label, isAdmin: true }));
    userLevelOptions.forEach((o) => map.set(String(o.value), { label: o.label, isAdmin: false }));
    return map;
  }, [adminLevelOptions, userLevelOptions]);

  const filteredOpenAllAdminOptions = useMemo(() => {
    const kw = openAllSearchKw.trim().toLowerCase();
    if (!kw) return adminLevelOptions;
    return adminLevelOptions.filter((opt) => opt.label.toLowerCase().includes(kw) || '管理员'.includes(kw));
  }, [adminLevelOptions, openAllSearchKw]);

  const filteredOpenAllUserOptions = useMemo(() => {
    const kw = openAllSearchKw.trim().toLowerCase();
    if (!kw) return userLevelOptions;
    return userLevelOptions.filter((opt) => opt.label.toLowerCase().includes(kw));
  }, [userLevelOptions, openAllSearchKw]);

  const openOpenAllModal = () => {
    const baseIds =
      Array.isArray(mpOpenAllLevelIds)
        ? mpOpenAllLevelIds
            .map(normalizeMpLevelId)
            .filter((v) => validLevelIdSet.has(String(v)))
        : [
            MP_SUPER_ADMIN_LEVEL_ID,
            ...adminGroups.map((g) => encodeMpAdminGroupLevelId(g.id)),
          ];
    setOpenAllDraftIds(baseIds);
    setOpenAllSearchKw('');
    setOpenAllModalOpen(true);
  };

  const toggleDraftId = (val: number | string) => {
    const norm = normalizeMpLevelId(val);
    setOpenAllDraftIds((prev) =>
      prev.some((x) => String(x) === String(norm))
        ? prev.filter((x) => String(x) !== String(norm))
        : [...prev, norm],
    );
  };

  const selectGroupOptions = (options: { value: number | string }[]) => {
    const visibleValues = options.map((o) => normalizeMpLevelId(o.value));
    setOpenAllDraftIds((prev) => {
      const next = [...prev];
      for (const v of visibleValues) {
        if (!next.some((x) => String(x) === String(v))) next.push(v);
      }
      return next;
    });
  };

  const clearGroupOptions = (options: { value: number | string }[]) => {
    const removeSet = new Set(options.map((o) => String(normalizeMpLevelId(o.value))));
    setOpenAllDraftIds((prev) => prev.filter((x) => !removeSet.has(String(x))));
  };

  const handleSelectAllVisible = () => {
    selectGroupOptions([...filteredOpenAllAdminOptions, ...filteredOpenAllUserOptions]);
  };

  const handleSaveOpenAllModal = () => {
    onOpenAllLevelIdsChange?.(openAllDraftIds);
    setOpenAllModalOpen(false);
  };

  const openAllSummaryText = useMemo(() => {
    if (effectiveOpenAllIds.length === 0) return '未设置';
    if (effectiveOpenAllIds.length === allOptionValues.length) {
      return `全部等级 (${allOptionValues.length})`;
    }
    const adminCount = effectiveOpenAllIds.filter((id) =>
      adminLevelOptions.some((o) => String(o.value) === String(id)),
    ).length;
    const userCount = effectiveOpenAllIds.length - adminCount;
    return `用户 ${userCount} · 管理员 ${adminCount}`;
  }, [effectiveOpenAllIds, allOptionValues.length, adminLevelOptions]);

  const openAllTooltipTitle = useMemo(() => {
    if (effectiveOpenAllIds.length === 0) {
      return '当前未勾选任何不受限制查看等级（点击可配置普通用户等级与管理员用户等级）';
    }
    return (
      <div style={{ maxWidth: 340, padding: '2px 0' }}>
        <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6, color: 'rgba(255,255,255,0.95)' }}>
          不受限制查看等级（已选 {effectiveOpenAllIds.length} 项）：
        </div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, maxHeight: 180, overflowY: 'auto' }}>
          {effectiveOpenAllIds.map((id) => {
            const info = optionLabelMap.get(String(id));
            if (!info) return null;
            return (
              <Tag
                key={String(id)}
                color={info.isAdmin ? 'purple' : 'blue'}
                style={{ margin: 0, fontSize: 11, lineHeight: '20px', padding: '0 6px', borderRadius: 4 }}
              >
                {info.label}
              </Tag>
            );
          })}
        </div>
      </div>
    );
  }, [effectiveOpenAllIds, optionLabelMap]);

  const getValidModelLevelIds = (m: any): (number | string)[] => {
    if (!Array.isArray(m.mp_level_ids)) return [];
    const seen = new Set<string>();
    const out: (number | string)[] = [];
    for (const rawId of m.mp_level_ids) {
      const norm = normalizeMpLevelId(rawId);
      const key = String(norm);
      if (validLevelIdSet.has(key) && !seen.has(key)) {
        seen.add(key);
        out.push(norm);
      }
    }
    return out;
  };

  const isModelDisplayed = (m: any): boolean => {
    if (Number(m.is_active) !== 1) return false;
    const enabled = Boolean(m.mp_enabled);
    const configuredIds = getValidModelLevelIds(m).map((id) => String(id));
    if (!enabled) {
      return configuredIds.length > 0;
    }
    if (m.mp_level_mode === 'include') {
      return true;
    }
    const excludedSet = new Set(configuredIds);
    return allOptionValues.some((v) => !excludedSet.has(String(v)));
  };

  // 三维交叉计数（排除自身、保留其他两维），与创作中心2026 / 模型列表管理实时一致
  const modelsForProviderStats = mpModels.filter(
    (m) => matchesClassId(m.api_provider_id, selectedApiProvider) && matchesClassId(m.type_id, selectedType),
  );
  const modelsForApiProviderStats = mpModels.filter(
    (m) => matchesClassId(m.provider_id, selectedProvider) && matchesClassId(m.type_id, selectedType),
  );
  const modelsForTypeStats = mpModels.filter(
    (m) =>
      matchesClassId(m.provider_id, selectedProvider) &&
      matchesClassId(m.api_provider_id, selectedApiProvider),
  );

  const computedProvidersStats = buildCrossDimStats(providersStats, modelsForProviderStats, 'provider_id');
  const computedApiProvidersStats = buildCrossDimStats(
    apiProvidersStats,
    modelsForApiProviderStats,
    'api_provider_id',
  );
  const computedTypesStats = buildCrossDimStats(typesStats, modelsForTypeStats, 'type_id');

  // 当前分类筛选下的模型集合，用于「模型来源」角标计数
  const classFilteredModels = mpModels.filter(
    (m) =>
      matchesClassId(m.provider_id, selectedProvider) &&
      matchesClassId(m.api_provider_id, selectedApiProvider) &&
      matchesClassId(m.type_id, selectedType),
  );
  const tkeapiModelCount = classFilteredModels.filter(
    (m) => Array.isArray(m.tkeapi_sources) && m.tkeapi_sources.length > 0,
  ).length;

  useEffect(() => {
    if (tkeapiSourceFilter !== 'all' && tkeapiModelCount === 0) {
      setTkeapiSourceFilter('all');
      setSelectedRowKeys([]);
      setPage(1);
    }
  }, [tkeapiModelCount, tkeapiSourceFilter, setPage]);

  const filteredModels = classFilteredModels.filter((m) => {
    if (tkeapiSourceFilter === 'tkeapi_model_source') {
      if (!Array.isArray(m.tkeapi_sources) || m.tkeapi_sources.length === 0) return false;
    } else if (tkeapiSourceFilter === 'site') {
      if (Array.isArray(m.tkeapi_sources) && m.tkeapi_sources.length > 0) return false;
    }
    if (searchKeyword.trim()) {
      const kw = searchKeyword.trim().toLowerCase();
      if (!modelMatchesKeyword(m, searchKeyword) && !(m.provider_name || '').toLowerCase().includes(kw)) {
        return false;
      }
    }
    if (statusFilter === 'enabled' && !isModelDisplayed(m)) return false;
    if (statusFilter === 'disabled' && isModelDisplayed(m)) return false;
    if (modelActiveFilter === 'active' && Number(m.is_active) !== 1) return false;
    if (modelActiveFilter === 'inactive' && Number(m.is_active) === 1) return false;
    return true;
  });

  const enabledCount = mpModels.filter((m) => isModelDisplayed(m)).length;
  const isSubset = filteredModels.length > 0 && filteredModels.length !== mpModels.length;

  // ====== 高级展示配置：选择后点击「保存」統一提交 ======
  const openAdvancedDisplayModal = () => {
    setDraftDisplayMode(mpDisplayMode);
    setDraftShowHaChannelPricing(mpShowHaChannelPricing);
    setDraftResetAction('none');
    setAdvancedDisplayModalOpen(true);
  };

  const handleSaveAdvancedDisplayModal = async () => {
    const prevMode = mpDisplayMode;
    const prevShowHaChannelPricing = mpShowHaChannelPricing;
    const prevModels = mpModels;
    const prevPgModels = pgModels;

    if (draftResetAction === 'open_all' || draftResetAction === 'close_all') {
      const enabled = draftResetAction === 'open_all';
      const targetIds = mpModels.map((m) => m.id);
      setMpDisplayMode(draftDisplayMode);
      setMpShowHaChannelPricing(draftShowHaChannelPricing);
      setMpModels((prev) =>
        prev.map((m) => ({
          ...m,
          mp_enabled: enabled,
          mp_level_ids: [],
          mp_level_mode: 'exclude',
          mp_priority_mode: null,
        })),
      );
      if (setPgModels) {
        setPgModels((prev) =>
          prev.map((m) => ({
            ...m,
            mp_enabled: enabled,
            mp_level_ids: [],
            mp_level_mode: 'exclude',
            mp_priority_mode: null,
          })),
        );
      }

      try {
        setSubmittingAdvancedDisplay(true);
        await request.post(`/plugins/${pluginName}/marketplace-models/batch-toggle`, {
          ids: targetIds,
          enabled,
          level_ids: [],
          level_mode: 'exclude',
          mp_priority_mode: 'global',
          display_mode: draftDisplayMode,
          show_ha_channel_pricing: draftShowHaChannelPricing,
        });
        invalidateCoalesce('pg2026:public-config-and-user-configs');
        setAdvancedDisplayModalOpen(false);
      } catch (e) {
        console.error(e);
        message.error('保存高级展示配置失败');
        setMpDisplayMode(prevMode);
        setMpShowHaChannelPricing(prevShowHaChannelPricing);
        setMpModels(prevModels);
        if (setPgModels) setPgModels(prevPgModels);
      } finally {
        setSubmittingAdvancedDisplay(false);
      }
      return;
    }

    const modeChanged = draftDisplayMode !== mpDisplayMode;
    const haPricingChanged = draftShowHaChannelPricing !== mpShowHaChannelPricing;
    if (!modeChanged && !haPricingChanged) {
      setAdvancedDisplayModalOpen(false);
      return;
    }

    if (modeChanged) setMpDisplayMode(draftDisplayMode);
    if (haPricingChanged) setMpShowHaChannelPricing(draftShowHaChannelPricing);
    try {
      setSubmittingAdvancedDisplay(true);
      await request.post(`/plugins/${pluginName}/marketplace-models`, {
        ...(modeChanged ? { display_mode: draftDisplayMode } : {}),
        ...(haPricingChanged ? { show_ha_channel_pricing: draftShowHaChannelPricing } : {}),
      });
      invalidateCoalesce('pg2026:public-config-and-user-configs');
      setAdvancedDisplayModalOpen(false);
    } catch (e) {
      console.error(e);
      message.error('保存高级展示配置失败');
      setMpDisplayMode(prevMode);
      setMpShowHaChannelPricing(prevShowHaChannelPricing);
    } finally {
      setSubmittingAdvancedDisplay(false);
    }
  };

  // ====== 选择勾选编辑逻辑 ======
  // 搜索词或任意筛选条件变化时立即清空已勾选模型并回到第 1 页，杜绝隐藏的跨筛选旧勾选被误改
  const updateFilterAndClearSelection = <T,>(
    current: T,
    next: T,
    setter: React.Dispatch<React.SetStateAction<T>>,
  ) => {
    if (current === next) return;
    setter(next);
    setSelectedRowKeys([]);
    setPage(1);
  };

  // 严格限定有效已选项必须在当前筛选结果内（防止筛选或状态变更后带出隐藏行）
  const validSelectedIds =
    selectedRowKeys.length === 0
      ? selectedRowKeys
      : (() => {
          const visibleIdSet = new Set(filteredModels.map((m) => String(m.id)));
          return selectedRowKeys.filter((k) => visibleIdSet.has(String(k)));
        })();

  const filteredBatchAdminOptions = useMemo(() => {
    const kw = batchSearchKw.trim().toLowerCase();
    if (!kw) return adminLevelOptions;
    return adminLevelOptions.filter((opt) => opt.label.toLowerCase().includes(kw) || '管理员'.includes(kw));
  }, [adminLevelOptions, batchSearchKw]);

  const filteredBatchUserOptions = useMemo(() => {
    const kw = batchSearchKw.trim().toLowerCase();
    if (!kw) return userLevelOptions;
    return userLevelOptions.filter((opt) => opt.label.toLowerCase().includes(kw));
  }, [userLevelOptions, batchSearchKw]);

  const resolveBatchTargetModels = (scope: BatchScopeMode): any[] => {
    if (scope === 'selected') {
      const set = new Set(validSelectedIds.map((k) => String(k)));
      return filteredModels.filter((m) => set.has(String(m.id)));
    }
    if (scope === 'filtered') {
      return filteredModels;
    }
    return mpModels;
  };

  const resolveBatchTargetIds = (scope: BatchScopeMode): (number | string)[] =>
    resolveBatchTargetModels(scope).map((m) => m.id);

  const deriveBatchStateFromModels = (
    targetModels: any[],
    preferredMode?: BatchMpStatusMode,
  ): { mode: BatchMpStatusMode; levelIds: (number | string)[] } => {
    if (preferredMode === 'closed' || preferredMode === 'all_open' || preferredMode === 'all_exclude') {
      return {
        mode: preferredMode,
        levelIds: preferredMode === 'all_exclude' ? [...allOptionValues] : [],
      };
    }

    const isModelClosed = (m: any) => !m.mp_enabled && getValidModelLevelIds(m).length === 0;
    const isModelAllOpen = (m: any) => Boolean(m.mp_enabled) && getValidModelLevelIds(m).length === 0;
    const isModelAllExclude = (m: any) => {
      const validIds = getValidModelLevelIds(m);
      if (!m.mp_enabled || m.mp_level_mode === 'include' || validIds.length === 0 || allOptionValues.length === 0) {
        return false;
      }
      const set = new Set(validIds.map((id) => String(id)));
      return allOptionValues.every((v) => set.has(String(v)));
    };
    const isModelExcludeWithIds = (m: any) => {
      const validIds = getValidModelLevelIds(m);
      return Boolean(m.mp_enabled) && m.mp_level_mode !== 'include' && validIds.length > 0 && !isModelAllExclude(m);
    };
    const isModelIncludeMode = (m: any) => {
      const validIds = getValidModelLevelIds(m);
      return (!m.mp_enabled && validIds.length > 0) || (Boolean(m.mp_enabled) && m.mp_level_mode === 'include' && validIds.length > 0);
    };

    const mode: BatchMpStatusMode =
      preferredMode ??
      (targetModels.length > 0 && targetModels.every(isModelClosed)
        ? 'closed'
        : targetModels.length > 0 && targetModels.every(isModelAllOpen)
          ? 'all_open'
          : targetModels.length > 0 && targetModels.every(isModelAllExclude)
            ? 'all_exclude'
            : targetModels.filter(isModelIncludeMode).length > 0 &&
                targetModels.filter(isModelIncludeMode).length >= targetModels.filter(isModelExcludeWithIds).length
              ? 'include'
              : targetModels.filter(isModelExcludeWithIds).length > 0
                ? 'exclude'
                : 'all_open');

    if (mode === 'closed' || mode === 'all_open') {
      return { mode, levelIds: [] };
    }
    if (mode === 'all_exclude') {
      return { mode, levelIds: [...allOptionValues] };
    }

    const seen = new Set<string>();
    const levelIds: (number | string)[] = [];
    const addLevelId = (norm: number | string) => {
      const key = String(norm);
      if (!seen.has(key)) {
        seen.add(key);
        levelIds.push(norm);
      }
    };

    if (mode === 'include') {
      for (const m of targetModels) {
        if (isModelIncludeMode(m)) {
          for (const id of getValidModelLevelIds(m)) addLevelId(id);
        }
      }
    } else if (mode === 'exclude') {
      for (const m of targetModels) {
        if (isModelExcludeWithIds(m)) {
          for (const id of getValidModelLevelIds(m)) addLevelId(id);
        }
      }
    }
    return { mode, levelIds };
  };

  const openBatchEditModal = (preferredScope?: BatchScopeMode) => {
    const nextScope: BatchScopeMode =
      preferredScope ??
      (validSelectedIds.length > 0 ? 'selected' : isSubset ? 'filtered' : 'all');
    const targetModels = resolveBatchTargetModels(nextScope);
    const { mode, levelIds } = deriveBatchStateFromModels(targetModels);
    setBatchScope(nextScope);
    setBatchStatusMode(mode);
    setBatchDraftIds(levelIds);
    setBatchSearchKw('');
    setBatchModalOpen(true);
  };

  const handleBatchStatusModeChange = (nextMode: BatchMpStatusMode) => {
    const targetModels = resolveBatchTargetModels(batchScope);
    const { levelIds } = deriveBatchStateFromModels(targetModels, nextMode);
    setBatchStatusMode(nextMode);
    setBatchDraftIds(levelIds);
  };

  const toggleBatchDraftId = (val: number | string) => {
    const norm = normalizeMpLevelId(val);
    setBatchDraftIds((prev) =>
      prev.some((x) => String(x) === String(norm))
        ? prev.filter((x) => String(x) !== String(norm))
        : [...prev, norm],
    );
  };

  const selectBatchGroupOptions = (options: { value: number | string }[]) => {
    const visibleValues = options.map((o) => normalizeMpLevelId(o.value));
    setBatchDraftIds((prev) => {
      const next = [...prev];
      for (const v of visibleValues) {
        if (!next.some((x) => String(x) === String(v))) next.push(v);
      }
      return next;
    });
  };

  const clearBatchGroupOptions = (options: { value: number | string }[]) => {
    const removeSet = new Set(options.map((o) => String(normalizeMpLevelId(o.value))));
    setBatchDraftIds((prev) => prev.filter((x) => !removeSet.has(String(x))));
  };

  const handleBatchSelectAllVisible = () => {
    selectBatchGroupOptions([...filteredBatchAdminOptions, ...filteredBatchUserOptions]);
  };

  const applyBatchMarketplaceUpdate = async (
    targetIds: (number | string)[],
    enabled: boolean,
    levelIds: (number | string)[],
    levelMode: 'include' | 'exclude',
  ) => {
    if (targetIds.length === 0) {
      message.warning('请先选择要编辑的模型');
      return false;
    }
    const normalizedIds = levelIds.map(normalizeMpLevelId);
    const prevModels = mpModels;
    const prevPgModels = pgModels;
    const targetSet = new Set(targetIds.map((id) => String(id)));

    setMpModels((prev) =>
      prev.map((m) =>
        targetSet.has(String(m.id))
          ? {
              ...m,
              mp_enabled: enabled,
              mp_level_ids: normalizedIds,
              mp_level_mode: levelMode,
              mp_priority_mode: null,
            }
          : m,
      ),
    );
    if (setPgModels) {
      setPgModels((prev) =>
        prev.map((m) =>
          targetSet.has(String(m.id))
            ? {
                ...m,
                mp_enabled: enabled,
                mp_level_ids: normalizedIds,
                mp_level_mode: levelMode,
                mp_priority_mode: null,
              }
            : m,
        ),
      );
    }

    try {
      setSubmittingBatch(true);
      await request.post(`/plugins/${pluginName}/marketplace-models/batch-toggle`, {
        ids: targetIds,
        enabled,
        level_ids: normalizedIds,
        level_mode: levelMode,
      });
      invalidateCoalesce('pg2026:public-config-and-user-configs');
      return true;
    } catch (e) {
      console.error(e);
      message.error('批量更新模型广场展示配置失败');
      setMpModels(prevModels);
      if (setPgModels) setPgModels(prevPgModels);
      return false;
    } finally {
      setSubmittingBatch(false);
    }
  };

  const handleApplyBatchEdit = async () => {
    const targetIds = resolveBatchTargetIds(batchScope);
    if (batchStatusMode === 'all_open') {
      const ok = await applyBatchMarketplaceUpdate(targetIds, true, [], 'exclude');
      if (ok) setBatchModalOpen(false);
      return;
    }
    if (batchStatusMode === 'all_exclude') {
      const ok = await applyBatchMarketplaceUpdate(targetIds, true, allOptionValues, 'exclude');
      if (ok) setBatchModalOpen(false);
      return;
    }
    if (batchStatusMode === 'closed') {
      const ok = await applyBatchMarketplaceUpdate(targetIds, false, [], 'exclude');
      if (ok) setBatchModalOpen(false);
      return;
    }
    if (batchStatusMode === 'include') {
      if (batchDraftIds.length === 0) {
        message.warning('请至少勾选一个要展示的等级，或选择「全部等级不展示 / 关闭展示」');
        return;
      }
      const ok = await applyBatchMarketplaceUpdate(targetIds, true, batchDraftIds, 'include');
      if (ok) setBatchModalOpen(false);
      return;
    }
    if (batchDraftIds.length === 0) {
      message.warning('请至少勾选一个不展示的等级，或选择「全部等级展示」');
      return;
    }
    const ok = await applyBatchMarketplaceUpdate(targetIds, true, batchDraftIds, 'exclude');
    if (ok) {
      setBatchModalOpen(false);
    }
  };

  const renderOptionGrid = (
    options: { label: string; value: number | string; badge?: string }[],
    selectedIds: (number | string)[],
    onToggleItem: (val: number | string) => void,
    tagColor?: string,
    emptyText?: string,
    highlightTone?: 'blue' | 'purple' | 'orange',
  ) => {
    if (options.length === 0) {
      return <div style={{ fontSize: 12, color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', padding: '6px 0' }}>{emptyText}</div>;
    }
    return (
      <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : 'repeat(2, minmax(0, 1fr))', gap: 8 }}>
        {options.map((opt) => {
          const checked = selectedIds.some((x) => String(x) === String(opt.value));
          const tone = highlightTone || (tagColor === 'purple' ? 'purple' : 'blue');
          return (
            <div
              key={String(opt.value)}
              onClick={() => onToggleItem(opt.value)}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                padding: '7px 10px',
                borderRadius: 6,
                cursor: 'pointer',
                border: checked
                  ? tone === 'orange'
                    ? '1px solid rgba(250,140,22,0.55)'
                    : tone === 'purple'
                      ? '1px solid rgba(114,46,209,0.5)'
                      : '1px solid rgba(22,119,255,0.5)'
                  : _isLight
                    ? '1px solid rgba(0,0,0,0.08)'
                    : '1px solid rgba(255,255,255,0.1)',
                background: checked
                  ? _isLight
                    ? tone === 'orange'
                      ? 'rgba(250,140,22,0.06)'
                      : tone === 'purple'
                        ? 'rgba(114,46,209,0.06)'
                        : 'rgba(22,119,255,0.06)'
                    : tone === 'orange'
                      ? 'rgba(250,140,22,0.15)'
                      : tone === 'purple'
                        ? 'rgba(114,46,209,0.15)'
                        : 'rgba(22,119,255,0.14)'
                  : _isLight
                    ? '#fafafa'
                    : 'rgba(255,255,255,0.02)',
                transition: 'all 0.15s',
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                <Checkbox checked={checked} />
                <span style={{ fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{opt.label}</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
                {opt.badge && (
                  <Tag color={tagColor} style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px', borderRadius: 4 }}>
                    {opt.badge}
                  </Tag>
                )}
              </div>
            </div>
          );
        })}
      </div>
    );
  };

  const columns = [
    {
      title: '模型名称',
      dataIndex: 'name',
      key: 'name',
      width: 300,
      render: (nameVal: string, record: any) => {
        const scheme = pgSchemes.find((s) => s.id === record.pg_scheme_id);
        const disabled = record.is_active !== 1;
        return (
          <PlaygroundModelNameCell
            name={nameVal}
            mid={record.mid}
            remark={record.remark}
            modelId={record.model_id}
            isLight={_isLight}
            remarkPlacement="bottom"
            dimmed={disabled}
            nameExtra={
              <>
                {disabled && (
                  <Tooltip title="该模型在模型管理中已被禁用，即使开启广场展示也不会在模型广场中显示">
                    <Tag color="error" style={{ fontSize: 10, lineHeight: '16px', padding: '0 4px', margin: 0, borderRadius: 4 }}>禁用</Tag>
                  </Tooltip>
                )}
                {record.plugin_source && (
                  <Tag color="purple" icon={<AppstoreOutlined />} style={{ fontSize: 10, lineHeight: '16px', padding: '0 5px', margin: 0, borderRadius: 4 }}>
                    来源于 {record.plugin_source.plugin_title}
                  </Tag>
                )}
                {scheme && <span style={{ fontSize: 11, color: '#1677ff' }}>(已挂载流：{scheme.name})</span>}
              </>
            }
          />
        );
      },
    },
    {
      title: '供应商',
      dataIndex: 'provider_name',
      key: 'provider_name',
      width: 100,
      render: (p: string) => p ? <Tag style={{ borderRadius: 4 }}>{p}</Tag> : <Text type="secondary">-</Text>,
    },
    {
      title: '类型',
      dataIndex: 'type_name',
      key: 'type_name',
      width: 100,
      render: (t: string) => t ? (
        <Tag style={{ borderRadius: 4 }}>
          {t.includes('媒体工具') ? <ThunderboltOutlined style={{ marginRight: 4 }} /> : t.includes('视频') ? <VideoCameraOutlined style={{ marginRight: 4 }} /> : t.includes('图片') ? <PictureOutlined style={{ marginRight: 4 }} /> : null}
          {t}
        </Tag>
      ) : <Text type="secondary">-</Text>,
    },
    {
      title: '模型状态',
      key: 'model_status',
      width: 90,
      render: (_: any, record: any) =>
        Number(record.is_active) === 1 ? (
          <Tag color="success" style={{ borderRadius: 4, margin: 0 }}>激活</Tag>
        ) : (
          <Tooltip title="模型在模型管理中被禁用，不会出现在模型广场">
            <Tag color="error" style={{ borderRadius: 4, margin: 0 }}>禁用</Tag>
          </Tooltip>
        ),
    },
    {
      title: (
        <Tooltip title="显示当前模型是否在模型广场展示，以及普通用户等级与管理员等级的展示情况（鼠标悬停可查看各等级明细）。">
          <span style={{ cursor: 'help' }}>模型广场展示</span>
        </Tooltip>
      ),
      key: 'mp_level_ids',
      width: 240,
      render: (_: any, record: any) => (
        <MpLevelSelectCell
          record={record}
          levels={levels}
          adminGroups={adminGroups}
          _isLight={_isLight}
          showInactiveWarning
        />
      ),
    },
    {
      title: (
        <Tooltip title="与模型列表「页面排序」同步，数值越大越靠前">
          <span>页面排序</span>
        </Tooltip>
      ),
      key: 'mp_sort_order',
      width: 120,
      sorter: (a: any, b: any) => (Number(a.mp_sort_order) || 0) - (Number(b.mp_sort_order) || 0),
      render: (_: any, record: any) => (
        <InlineSortOrderCell
          value={Number(record.mp_sort_order) || 0}
          isLight={_isLight}
          isEditing={editingSortModelId === record.id}
          onStartEdit={() => setEditingSortModelId(record.id)}
          onCancelEdit={() => setEditingSortModelId(null)}
          onSave={(sort) => {
            setEditingSortModelId(null);
            onSortChange(record.id, sort);
          }}
        />
      ),
    },
    {
      title: '广场描述',
      key: 'mp_description',
      width: 300,
      render: (_: any, record: any) => (
        <Space vertical size={4} style={{ width: '100%' }}>
          <Input
            size="small"
            value={record.mp_description || ''}
            onChange={(e) => onDescChange(record.id, e.target.value, 'zh')}
            placeholder="中文简短描述..."
          />
          <Input
            size="small"
            value={record.mp_description_en || ''}
            onChange={(e) => onDescChange(record.id, e.target.value, 'en')}
            placeholder="English short description..."
          />
        </Space>
      ),
    },
  ];

  const batchTargetModels = resolveBatchTargetModels(batchScope);
  const batchTargetCount = batchTargetModels.length;

  return (
    <div>
      <div style={{ background: _isLight ? '#fff' : '#141414', borderRadius: 8, padding: isMobile ? 12 : 20, border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)' }}>
        <div style={{ display: 'flex', justifyContent: 'flex-start', alignItems: 'center', marginBottom: 10, gap: 10, flexWrap: 'wrap' }}>
          {/* 1. 选择勾选编辑（未勾选时置灰不可点，已勾选时末尾自带关闭取消选择按钮） */}
          <Button
            type={validSelectedIds.length > 0 ? 'primary' : 'default'}
            danger={validSelectedIds.length > 0}
            disabled={validSelectedIds.length === 0}
            icon={<EditOutlined />}
            onClick={() => openBatchEditModal('selected')}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 6,
              height: 32,
              padding: '0 12px',
              borderRadius: 6,
              fontSize: 13,
              fontWeight: 500,
              ...(validSelectedIds.length > 0
                ? {
                    background: '#ff4d4f',
                    borderColor: '#ff4d4f',
                    color: '#ffffff',
                  }
                : {}),
            }}
          >
            <span>
              {validSelectedIds.length > 0
                ? `编辑模型展示 (已选 ${validSelectedIds.length})`
                : '选择模型编辑展示'}
            </span>
            {validSelectedIds.length > 0 && (
              <Tooltip title="取消选择">
                <CloseCircleFilled
                  onClick={(e) => {
                    e.stopPropagation();
                    setSelectedRowKeys([]);
                  }}
                  style={{
                    fontSize: 14,
                    marginLeft: 2,
                    color: 'rgba(255,255,255,0.88)',
                    cursor: 'pointer',
                  }}
                />
              </Tooltip>
            )}
          </Button>

          {validSelectedIds.length > 0 && (
            <>
              <Button
                type="primary"
                icon={<EditOutlined />}
                onClick={() => openBatchEditModal('selected')}
                style={{
                  height: 32,
                  padding: '0 12px',
                  borderRadius: 6,
                  fontSize: 13,
                  fontWeight: 500,
                }}
              >
                广场展示编辑
              </Button>
              <Button
                onClick={() => setSelectedRowKeys([])}
                style={{
                  height: 32,
                  padding: '0 12px',
                  borderRadius: 6,
                  fontSize: 13,
                  fontWeight: 500,
                  background: '#ffffff',
                  borderColor: _isLight ? '#d9d9d9' : '#ffffff',
                  color: '#1f2937',
                }}
              >
                取消选择
              </Button>
            </>
          )}

          {/* 右侧操作区：高级展示配置 + 不受限制查看等级（桌面端排在最右边，手机端自动换行对齐） */}
          <div style={{ marginLeft: isMobile ? 0 : 'auto', width: isMobile ? '100%' : undefined, display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <Button
              icon={<SettingOutlined />}
              onClick={openAdvancedDisplayModal}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                height: 32,
                padding: '0 10px',
                borderRadius: 6,
                fontSize: 13,
                fontWeight: 500,
                maxWidth: '100%',
              }}
            >
              <span>高级展示配置</span>
              <span
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 4,
                  padding: '0 6px',
                  borderRadius: 4,
                  fontSize: 11,
                  lineHeight: '18px',
                  color: mpDisplayMode === 'blacklist' ? (_isLight ? '#1677ff' : '#69b1ff') : (_isLight ? 'rgba(0,0,0,0.55)' : 'rgba(255,255,255,0.55)'),
                  background: mpDisplayMode === 'blacklist'
                    ? (_isLight ? 'rgba(22,119,255,0.08)' : 'rgba(22,119,255,0.18)')
                    : (_isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)'),
                  border: mpDisplayMode === 'blacklist' ? '1px solid rgba(22,119,255,0.28)' : '1px solid transparent',
                }}
              >
                {mpDisplayMode === 'blacklist' ? '新增模型自动展示' : '新增模型不自动展示'}
              </span>
            </Button>

            <Tooltip title={openAllTooltipTitle} placement="bottomRight" {...(openAllModalOpen ? { open: false } : {})}>
              <Button
                icon={<SafetyCertificateOutlined style={{ color: '#722ed1' }} />}
                onClick={openOpenAllModal}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 6,
                  height: 32,
                  padding: '0 10px',
                  borderRadius: 6,
                  fontSize: 13,
                  fontWeight: 500,
                  maxWidth: '100%',
                }}
              >
                <span>不受限制查看等级</span>
                <span
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 4,
                    padding: '0 6px',
                    borderRadius: 4,
                    fontSize: 11,
                    lineHeight: '18px',
                    color: _isLight ? '#722ed1' : '#b37feb',
                    background: _isLight ? 'rgba(114,46,209,0.08)' : 'rgba(114,46,209,0.18)',
                    border: '1px solid rgba(114,46,209,0.28)',
                  }}
                >
                  <span>{openAllSummaryText}</span>
                  <SettingOutlined style={{ fontSize: 10 }} />
                </span>
              </Button>
            </Tooltip>
          </div>
        </div>

        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            marginBottom: 10,
            flexWrap: 'wrap',
            gap: 10,
          }}
        >
          <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12 }}>
            已展示 {enabledCount} / {mpModels.length}（激活 {mpModels.filter((m) => Number(m.is_active) === 1).length} 个）
          </Text>
          <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap', width: isMobile ? '100%' : undefined }}>
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <Text type="secondary" style={{ fontSize: 12, whiteSpace: 'nowrap' }}>广场</Text>
              <Segmented
                value={statusFilter}
                onChange={(val) =>
                  updateFilterAndClearSelection(
                    statusFilter,
                    val as 'all' | 'enabled' | 'disabled',
                    setStatusFilter,
                  )
                }
                options={[
                  { label: '全部', value: 'all' },
                  { label: '已展示', value: 'enabled' },
                  { label: '未展示', value: 'disabled' },
                ]}
              />
            </div>
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <Text type="secondary" style={{ fontSize: 12, whiteSpace: 'nowrap' }}>模型状态</Text>
              <Segmented
                value={modelActiveFilter}
                onChange={(val) =>
                  updateFilterAndClearSelection(
                    modelActiveFilter,
                    val as 'all' | 'active' | 'inactive',
                    setModelActiveFilter,
                  )
                }
                options={[
                  { label: '全部', value: 'all' },
                  { label: '激活', value: 'active' },
                  { label: '禁用', value: 'inactive' },
                ]}
              />
            </div>
            <Input
              placeholder="搜索模型名称 / ID..."
              value={searchKeyword}
              onChange={(e) => updateFilterAndClearSelection(searchKeyword, e.target.value, setSearchKeyword)}
              style={{ width: isMobile ? '100%' : 220 }}
              allowClear
              prefix={
                <SearchOutlined
                  style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)' }}
                />
              }
            />
          </div>
        </div>

        <div style={{ marginBottom: 8 }}>
          <ClassificationFilter
            compact
            providers={computedProvidersStats}
            apiProviders={computedApiProvidersStats}
            types={computedTypesStats}
            selectedProvider={selectedProvider}
            selectedApiProvider={selectedApiProvider}
            selectedType={selectedType}
            onProviderChange={(id) =>
              updateFilterAndClearSelection(selectedProvider, id, setSelectedProvider)
            }
            onApiProviderChange={(id) =>
              updateFilterAndClearSelection(selectedApiProvider, id, setSelectedApiProvider)
            }
            onTypeChange={(id) => updateFilterAndClearSelection(selectedType, id, setSelectedType)}
            modelSource={{
              value: tkeapiSourceFilter,
              totalCount: classFilteredModels.length,
              tkeapiCount: tkeapiModelCount,
              onChange: (val) =>
                updateFilterAndClearSelection(tkeapiSourceFilter, val, setTkeapiSourceFilter),
            }}
          />
        </div>

        <Table
          dataSource={filteredModels}
          columns={columns}
          rowKey="id"
          size="small"
          scroll={{ x: 1350 }}
          rowSelection={{
            selectedRowKeys: validSelectedIds,
            columnWidth: 72,
            columnTitle: (checkboxNode) => (
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, whiteSpace: 'nowrap' }}>
                {checkboxNode}
                <span>选择</span>
              </span>
            ),
            onChange: (keys) => setSelectedRowKeys(keys),
          }}
          pagination={listPagination({
            current: page,
            pageSize,
            onChange: (p, s) => { setPage(p); setPageSize(s); },
          })}
          style={{ marginBottom: 16 }}
        />

        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <Button type="primary" block={isMobile} loading={savingMarketplace} onClick={onSaveMarketplaceConfig} icon={<SaveOutlined />}>
            保存全部配置
          </Button>
        </div>
      </div>

      {/* 「高级展示配置」Modal */}
      <Modal
        open={advancedDisplayModalOpen}
        title="模型广场高级展示配置"
        onCancel={() => setAdvancedDisplayModalOpen(false)}
        onOk={handleSaveAdvancedDisplayModal}
        confirmLoading={submittingAdvancedDisplay}
        okText="保存"
        cancelText="取消"
        width={isMobile ? 'calc(100vw - 24px)' : 520}
        destroyOnHidden
        styles={{ body: { paddingTop: 10 } }}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          {/* 1. 新增模型自动展示配置 */}
          <div
            style={{
              padding: '12px 14px',
              borderRadius: 8,
              background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.03)',
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.1)',
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div>
              <div style={{ fontSize: 13, fontWeight: 600 }}>1. 新增模型默认展示策略</div>
              <div style={{ fontSize: 12, color: _isLight ? 'rgba(0,0,0,0.5)' : 'rgba(255,255,255,0.5)', marginTop: 2 }}>
                控制后续在模型管理中新添加的模型是否自动在模型广场展示（不影响现有已配置模型）
              </div>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: 10 }}>
              <Button
                type={draftDisplayMode === 'blacklist' ? 'primary' : 'default'}
                onClick={() => setDraftDisplayMode('blacklist')}
                style={{ height: 36, fontWeight: 500 }}
              >
                新增模型自动展示
              </Button>
              <Button
                type={draftDisplayMode === 'whitelist' ? 'primary' : 'default'}
                onClick={() => setDraftDisplayMode('whitelist')}
                style={{ height: 36, fontWeight: 500 }}
              >
                新增模型不自动展示
              </Button>
            </div>
          </div>

          {/* 2. 重置所有模型展示状态 */}
          <div
            style={{
              padding: '12px 14px',
              borderRadius: 8,
              background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.03)',
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.1)',
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
              <div>
                <div style={{ fontSize: 13, fontWeight: 600 }}>
                  2. 重置所有模型展示状态（共 {mpModels.length} 个模型）
                </div>
                <div style={{ fontSize: 12, color: _isLight ? 'rgba(0,0,0,0.5)' : 'rgba(255,255,255,0.5)', marginTop: 2 }}>
                  选中后点击右下角「保存」，将所有模型重置为全部展示或全部不展示（再次点击可取消选中）
                </div>
              </div>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: 10 }}>
              <Button
                type={draftResetAction === 'open_all' ? 'primary' : 'default'}
                onClick={() =>
                  setDraftResetAction((prev) => (prev === 'open_all' ? 'none' : 'open_all'))
                }
                style={{ height: 36, fontWeight: 500 }}
              >
                重置所有模型展示
              </Button>
              <Button
                type={draftResetAction === 'close_all' ? 'primary' : 'default'}
                danger={draftResetAction === 'close_all'}
                onClick={() =>
                  setDraftResetAction((prev) => (prev === 'close_all' ? 'none' : 'close_all'))
                }
                style={{ height: 36, fontWeight: 500 }}
              >
                重置所有模型不展示
              </Button>
            </div>
          </div>

          {/* 3. 详情页高可用 / 多渠道倍率展示 */}
          <div
            style={{
              padding: '12px 14px',
              borderRadius: 8,
              background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.03)',
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.1)',
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div>
              <div style={{ fontSize: 13, fontWeight: 600 }}>3. 详情页高可用 / 多渠道倍率展示</div>
              <div style={{ fontSize: 12, color: _isLight ? 'rgba(0,0,0,0.5)' : 'rgba(255,255,255,0.5)', marginTop: 2 }}>
                关闭后，模型详情页隐藏多渠道 / 高可用倍率明细及「默认定价」「HA」徽标，仅展示默认定价（不影响实际路由与计费）
              </div>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: 10 }}>
              <Button
                type={draftShowHaChannelPricing ? 'primary' : 'default'}
                onClick={() => setDraftShowHaChannelPricing(true)}
                style={{ height: 36, fontWeight: 500 }}
              >
                展示多渠道 / HA 倍率
              </Button>
              <Button
                type={!draftShowHaChannelPricing ? 'primary' : 'default'}
                onClick={() => setDraftShowHaChannelPricing(false)}
                style={{ height: 36, fontWeight: 500 }}
              >
                隐藏多渠道 / HA 倍率
              </Button>
            </div>
          </div>
        </div>
      </Modal>

      {/* 「不受限制查看等级」配置 Modal */}
      <Modal
        open={openAllModalOpen}
        title="不受限制查看等级"
        onCancel={() => setOpenAllModalOpen(false)}
        onOk={handleSaveOpenAllModal}
        okText="保存"
        cancelText="取消"
        width={isMobile ? 'calc(100vw - 24px)' : 600}
        destroyOnHidden
        styles={{ body: { paddingTop: 8 } }}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
            <Input
              prefix={<SearchOutlined style={{ color: 'rgba(128,128,128,0.6)' }} />}
              placeholder="搜索普通用户等级或管理员等级..."
              value={openAllSearchKw}
              onChange={(e) => setOpenAllSearchKw(e.target.value)}
              allowClear
              size="small"
              style={{ width: isMobile ? '100%' : 220 }}
            />
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <span style={{ fontSize: 12, color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)' }}>
                已选择 <strong style={{ color: '#722ed1' }}>{openAllDraftIds.length}</strong> / {allOptionValues.length}
              </span>
              <Button type="link" size="small" style={{ padding: '0 4px', fontSize: 12 }} onClick={handleSelectAllVisible}>
                全选全部
              </Button>
              <Button type="link" size="small" danger style={{ padding: '0 4px', fontSize: 12 }} onClick={() => setOpenAllDraftIds([])}>
                清空全部
              </Button>
            </div>
          </div>

          <div style={{ maxHeight: 340, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 14, paddingRight: 2 }}>
            <div>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8, flexWrap: 'wrap', gap: 4 }}>
                <span style={{ fontSize: 12, fontWeight: 600, color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }}>
                  普通用户等级（含未登录游客）
                </span>
                <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                  <Button
                    type="link"
                    size="small"
                    style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                    onClick={() => selectGroupOptions(filteredOpenAllUserOptions)}
                  >
                    全选
                  </Button>
                  <Button
                    type="link"
                    size="small"
                    danger
                    style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                    onClick={() => clearGroupOptions(filteredOpenAllUserOptions)}
                  >
                    取消全选
                  </Button>
                </div>
              </div>
              {renderOptionGrid(filteredOpenAllUserOptions, openAllDraftIds, toggleDraftId, undefined, '无匹配的用户等级', 'blue')}
            </div>

            <div>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8, flexWrap: 'wrap', gap: 4 }}>
                <span style={{ fontSize: 12, fontWeight: 600, color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }}>
                  管理员用户等级（含超级管理员与管理员组）
                </span>
                <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                  <Button
                    type="link"
                    size="small"
                    style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                    onClick={() => selectGroupOptions(filteredOpenAllAdminOptions)}
                  >
                    全选
                  </Button>
                  <Button
                    type="link"
                    size="small"
                    danger
                    style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                    onClick={() => clearGroupOptions(filteredOpenAllAdminOptions)}
                  >
                    取消全选
                  </Button>
                </div>
              </div>
              {renderOptionGrid(filteredOpenAllAdminOptions, openAllDraftIds, toggleDraftId, 'purple', '无匹配的管理员等级', 'purple')}
            </div>
          </div>
        </div>
      </Modal>

      {/* 「编辑模型展示」Modal */}
      <Modal
        open={batchModalOpen}
        title={
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span>编辑模型展示</span>
            <Tag color="blue" style={{ margin: 0, borderRadius: 4, fontWeight: 'normal' }}>
              已选 {batchTargetCount} 个模型
            </Tag>
          </div>
        }
        onCancel={() => setBatchModalOpen(false)}
        onOk={handleApplyBatchEdit}
        confirmLoading={submittingBatch}
        okButtonProps={{ disabled: batchTargetCount === 0 }}
        okText={`应用到 ${batchTargetCount} 个模型`}
        cancelText="取消"
        width={isMobile ? 'calc(100vw - 24px)' : 640}
        destroyOnHidden
        styles={{ body: { paddingTop: 8 } }}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          <div
            style={{
              padding: '8px 10px',
              borderRadius: 8,
              background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.03)',
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.1)',
              display: 'flex',
              flexDirection: 'column',
              gap: 6,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
              <Text style={{ fontSize: 12, fontWeight: 600 }}>
                本次修改模型（共 {batchTargetCount} 个）：
              </Text>
              {batchScope === 'selected' && batchTargetCount > 0 && (
                <Text style={{ fontSize: 11, color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)' }}>
                  点击标签 × 可移除
                </Text>
              )}
            </div>
            {batchTargetModels.length === 0 ? (
              <div style={{ fontSize: 12, color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', padding: '2px 0' }}>
                当前未选择任何模型
              </div>
            ) : (
              <div
                style={{
                  display: 'flex',
                  flexWrap: 'wrap',
                  gap: 6,
                  maxHeight: 112,
                  overflowY: 'auto',
                  paddingRight: 2,
                }}
              >
                {batchTargetModels.map((m) => {
                  const displayName = m.name || m.model_id || `#${m.id}`;
                  const hasMid = m.mid !== undefined && m.mid !== null && String(m.mid).trim() !== '';
                  const metaParts = [
                    m.model_id && m.model_id !== displayName ? m.model_id : '',
                    hasMid ? `MID: ${m.mid}` : '',
                    m.provider_name || '',
                    Number(m.is_active) !== 1 ? '已禁用' : '',
                  ].filter(Boolean);
                  const tooltipTitle = metaParts.length > 0 ? `${displayName}（${metaParts.join(' · ')}）` : displayName;
                  return (
                    <Tooltip key={String(m.id)} title={tooltipTitle}>
                      <Tag
                        closable={batchScope === 'selected'}
                        onClose={(e) => {
                          e.preventDefault();
                          setSelectedRowKeys((prev) => prev.filter((k) => String(k) !== String(m.id)));
                        }}
                        style={{
                          margin: 0,
                          borderRadius: 4,
                          fontSize: 12,
                          lineHeight: '20px',
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 4,
                          maxWidth: '100%',
                          opacity: Number(m.is_active) !== 1 ? 0.65 : 1,
                        }}
                      >
                        <span
                          style={{
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                            maxWidth: isMobile ? 200 : 240,
                          }}
                        >
                          {displayName}
                        </span>
                        {hasMid && (
                          <span
                            style={{
                              fontSize: 10,
                              fontFamily: 'monospace',
                              color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)',
                              flexShrink: 0,
                            }}
                          >
                            #{m.mid}
                          </span>
                        )}
                      </Tag>
                    </Tooltip>
                  );
                })}
              </div>
            )}
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <Text style={{ fontSize: 12, fontWeight: 600 }}>展示状态与模式：</Text>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
              {[
                { label: '全部等级展示', value: 'all_open' as const },
                { label: '全部等级不展示', value: 'all_exclude' as const },
                { label: '指定等级展示', value: 'include' as const },
                { label: '指定等级不展示', value: 'exclude' as const },
                { label: '关闭展示', value: 'closed' as const, danger: true },
              ].map((opt) => {
                const active = batchStatusMode === opt.value;
                return (
                  <Button
                    key={opt.value}
                    size="small"
                    type={active ? 'primary' : 'default'}
                    danger={Boolean(active && opt.danger)}
                    onClick={() => handleBatchStatusModeChange(opt.value)}
                    style={{
                      height: 30,
                      padding: '0 12px',
                      borderRadius: 6,
                      fontSize: 12,
                      fontWeight: active ? 600 : 400,
                    }}
                  >
                    {opt.label}
                  </Button>
                );
              })}
            </div>
          </div>

          {(batchStatusMode === 'include' || batchStatusMode === 'exclude') && (
            <>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
                <Input
                  prefix={<SearchOutlined style={{ color: 'rgba(128,128,128,0.6)' }} />}
                  placeholder="搜索普通用户等级或管理员等级..."
                  value={batchSearchKw}
                  onChange={(e) => setBatchSearchKw(e.target.value)}
                  allowClear
                  size="small"
                  style={{ width: isMobile ? '100%' : 220 }}
                />
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                  <span style={{ fontSize: 12, color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)' }}>
                    已选择 <strong style={{ color: batchStatusMode === 'exclude' ? '#fa8c16' : '#1677ff' }}>{batchDraftIds.length}</strong> 项
                  </span>
                  <Button type="link" size="small" style={{ padding: '0 4px', fontSize: 12 }} onClick={handleBatchSelectAllVisible}>
                    全选全部
                  </Button>
                  <Button type="link" size="small" danger style={{ padding: '0 4px', fontSize: 12 }} onClick={() => setBatchDraftIds([])}>
                    清空全部
                  </Button>
                </div>
              </div>

              <div style={{ maxHeight: 320, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 14, paddingRight: 2 }}>
                <div>
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8, flexWrap: 'wrap', gap: 4 }}>
                    <span style={{ fontSize: 12, fontWeight: 600, color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }}>
                      普通用户等级（含未登录游客）— {batchStatusMode === 'include' ? '勾选展示' : '勾选不展示'}
                    </span>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                      <Button
                        type="link"
                        size="small"
                        style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                        onClick={() => selectBatchGroupOptions(filteredBatchUserOptions)}
                      >
                        全选
                      </Button>
                      <Button
                        type="link"
                        size="small"
                        danger
                        style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                        onClick={() => clearBatchGroupOptions(filteredBatchUserOptions)}
                      >
                        取消全选
                      </Button>
                    </div>
                  </div>
                  {renderOptionGrid(
                    filteredBatchUserOptions,
                    batchDraftIds,
                    toggleBatchDraftId,
                    undefined,
                    '无匹配的用户等级',
                    batchStatusMode === 'exclude' ? 'orange' : 'blue',
                  )}
                </div>

                <div>
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8, flexWrap: 'wrap', gap: 4 }}>
                    <span style={{ fontSize: 12, fontWeight: 600, color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }}>
                      管理员用户等级（含超级管理员与管理员组）— {batchStatusMode === 'include' ? '勾选展示' : '勾选不展示'}
                    </span>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                      <Button
                        type="link"
                        size="small"
                        style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                        onClick={() => selectBatchGroupOptions(filteredBatchAdminOptions)}
                      >
                        全选
                      </Button>
                      <Button
                        type="link"
                        size="small"
                        danger
                        style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                        onClick={() => clearBatchGroupOptions(filteredBatchAdminOptions)}
                      >
                        取消全选
                      </Button>
                    </div>
                  </div>
                  {renderOptionGrid(
                    filteredBatchAdminOptions,
                    batchDraftIds,
                    toggleBatchDraftId,
                    'purple',
                    '无匹配的管理员等级',
                    batchStatusMode === 'exclude' ? 'orange' : 'purple',
                  )}
                </div>
              </div>
            </>
          )}
        </div>
      </Modal>
    </div>
  );
}
